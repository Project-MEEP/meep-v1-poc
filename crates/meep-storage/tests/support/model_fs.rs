//! The in-memory persistence model behind the restore's file-system port (WDP-7c Revision 5
//! section 5, Revision 5.1 V10). It is the design's one assumption about the platform, written as
//! code so the restore can be checked against every state a power loss may leave:
//! - a file's content persists once the file is flushed;
//! - a name operation (create, link, remove, create or remove a folder) persists once its folder is
//!   flushed;
//! - name operations not yet flushed persist in ANY subset, in any order: per name, the outcome is
//!   the durable entry or the result of any one pending operation on that name;
//! - folder creation is a name operation, so the files inside a folder whose own name is lost vanish
//!   with it;
//! - an unflushed write persists as the old content, or as any mix of old and new whole sectors at
//!   the new length;
//! - a hard link and its source are one file, not two copies.
//!
//! A crash budget (`crash_after`) stops the code under test after a number of steps, counting each
//! step inside `write_new` (create, write, flush), `remove_empty_dir` (remove, flush) and
//! `rename_no_replace` (link, flush, remove, flush) apart, so a crash can fall between any two of
//! them. An injected failure (`fail_once_at`, 7c2b1 ruling 17: a full disk, a failed flush) makes one
//! step fail with an error kind and lets every later step run, so the code's own handling is seen.
//! Set-up helpers (`put`, `put_dir`)
//! create things directly and durably, as a test fixture, not through the port.
#![allow(dead_code)]

use meep_storage::restore::fs::{Moved, RestoreFs};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Component, Path, PathBuf};

/// The sector size of the torn-write rule (V10: whole-sector granularity).
pub const SECTOR: usize = 512;

type NodeId = usize;
type Entries = BTreeMap<String, NodeId>;
/// Name operations since a folder's last flush: the name and what it now points to.
type Pending = Vec<(String, Option<NodeId>)>;

#[derive(Clone, Debug)]
enum Node {
    File {
        /// What the running process reads.
        content: Vec<u8>,
        /// What a crash keeps for sure.
        durable: Vec<u8>,
        unflushed: bool,
    },
    Folder,
}

/// One step, by path relative to the model's root, in the order made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Op {
    Create(String),
    Write(String),
    FlushFile(String),
    Link(String, String),
    Remove(String),
    CreateDir(String),
    RemoveDir(String),
    FlushDir(String),
}

#[derive(Clone)]
pub struct ModelFs {
    root: PathBuf,
    nodes: RefCell<Vec<Node>>,
    live: RefCell<BTreeMap<NodeId, Entries>>,
    durable: RefCell<BTreeMap<NodeId, Entries>>,
    pending: RefCell<BTreeMap<NodeId, Pending>>,
    log: RefCell<Vec<Op>>,
    writes: RefCell<Vec<(String, Vec<u8>)>>,
    crash_after: Cell<Option<usize>>,
    steps: Cell<usize>,
    /// A step the crash budget refused: the process is gone from there on.
    refused: Cell<bool>,
    /// One step to fail, by its index from the last `crash_after` (or the start), and how.
    fail_at: Cell<Option<(usize, io::ErrorKind)>>,
    /// A file whose content the drive cannot read, by relative path.
    unreadable: RefCell<Option<String>>,
}

const ROOT: NodeId = 0;

fn crashed() -> io::Error {
    io::Error::other("model: crashed")
}

impl ModelFs {
    /// An empty, durable folder at `root`.
    pub fn new(root: &Path) -> ModelFs {
        ModelFs {
            root: root.to_path_buf(),
            nodes: RefCell::new(vec![Node::Folder]),
            live: RefCell::new(BTreeMap::from([(ROOT, Entries::new())])),
            durable: RefCell::new(BTreeMap::from([(ROOT, Entries::new())])),
            pending: RefCell::new(BTreeMap::new()),
            log: RefCell::new(Vec::new()),
            writes: RefCell::new(Vec::new()),
            crash_after: Cell::new(None),
            steps: Cell::new(0),
            refused: Cell::new(false),
            fail_at: Cell::new(None),
            unreadable: RefCell::new(None),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Stop every step after the next `steps` ones: they fail and change nothing.
    pub fn crash_after(&self, steps: usize) {
        self.steps.set(0);
        self.crash_after.set(Some(steps));
    }

    /// The steps made since `crash_after` was last set (or since the model was made).
    pub fn steps(&self) -> usize {
        self.steps.get()
    }

    /// Make step `index` (counted as `steps` counts) fail once with `kind`, changing nothing; every
    /// other step runs.
    pub fn fail_once_at(&self, index: usize, kind: io::ErrorKind) {
        self.steps.set(0);
        self.fail_at.set(Some((index, kind)));
    }

    /// From now on the drive cannot read the content of `rel`; with `None` it reads every file again.
    pub fn set_unreadable(&self, rel: Option<&str>) {
        *self.unreadable.borrow_mut() = rel.map(str::to_string);
    }

    /// Whether the crash budget has refused a step: the process is gone, so nothing else it holds (its
    /// keychain calls) runs either.
    pub fn crashed(&self) -> bool {
        self.refused.get()
    }

    /// The content of every file written through the port, by relative path, in the order written:
    /// what a test reads back to see, for example, each record generation's phase.
    pub fn written(&self) -> Vec<(String, Vec<u8>)> {
        self.writes.borrow().clone()
    }

    pub fn log(&self) -> Vec<Op> {
        self.log.borrow().clone()
    }

    pub fn clear_log(&self) {
        self.log.borrow_mut().clear();
    }

    /// Fixture: a durable file at `rel` (folders on the way must exist), created directly.
    pub fn put(&self, rel: &str, bytes: &[u8]) {
        let (parent, name) = self
            .split(&self.root.join(rel))
            .expect("put: parent folder");
        let id = self.add(Node::File {
            content: bytes.to_vec(),
            durable: bytes.to_vec(),
            unflushed: false,
        });
        self.live
            .borrow_mut()
            .get_mut(&parent)
            .unwrap()
            .insert(name.clone(), id);
        self.durable
            .borrow_mut()
            .get_mut(&parent)
            .unwrap()
            .insert(name, id);
    }

    /// Fixture: a durable, empty folder at `rel`, created directly.
    pub fn put_dir(&self, rel: &str) {
        let (parent, name) = self
            .split(&self.root.join(rel))
            .expect("put_dir: parent folder");
        let id = self.add(Node::Folder);
        self.live.borrow_mut().insert(id, Entries::new());
        self.durable.borrow_mut().insert(id, Entries::new());
        self.live
            .borrow_mut()
            .get_mut(&parent)
            .unwrap()
            .insert(name.clone(), id);
        self.durable
            .borrow_mut()
            .get_mut(&parent)
            .unwrap()
            .insert(name, id);
    }

    /// Every file and folder the running process sees, by relative path ('/'-separated; a folder
    /// ends in '/'), with each file's content: the "listing and bytes" of M10.
    pub fn tree(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        self.walk(ROOT, "", &self.live.borrow(), &mut out);
        out
    }

    fn walk(
        &self,
        folder: NodeId,
        prefix: &str,
        names: &BTreeMap<NodeId, Entries>,
        out: &mut BTreeMap<String, Vec<u8>>,
    ) {
        let nodes = self.nodes.borrow();
        for (name, id) in &names[&folder] {
            match &nodes[*id] {
                Node::File { content, .. } => {
                    out.insert(format!("{prefix}{name}"), content.clone());
                }
                Node::Folder => {
                    let path = format!("{prefix}{name}/");
                    out.insert(path.clone(), Vec::new());
                    self.walk(*id, &path, names, out);
                }
            }
        }
    }

    /// Every disk a power loss may leave now: each pending name operation kept or lost in any
    /// subset and order, and each unflushed write kept whole, lost, or torn by sectors. Each
    /// state is a fresh model with nothing pending, as the next start finds it.
    pub fn crash_states(&self) -> Vec<ModelFs> {
        let live = self.live.borrow();
        let durable = self.durable.borrow();
        let pending = self.pending.borrow();
        let nodes = self.nodes.borrow();
        // One choice point per (folder, name) with pending operations, and per unflushed file.
        let mut name_choices: Vec<(NodeId, String, Vec<Option<NodeId>>)> = Vec::new();
        for (folder, ops) in pending.iter() {
            let names: BTreeSet<&String> = ops.iter().map(|(n, _)| n).collect();
            for name in names {
                let mut options = vec![durable.get(folder).and_then(|d| d.get(name)).copied()];
                for (n, v) in ops {
                    if n == name && !options.contains(v) {
                        options.push(*v);
                    }
                }
                name_choices.push((*folder, name.clone(), options));
            }
        }
        let mut content_choices: Vec<(NodeId, Vec<Vec<u8>>)> = Vec::new();
        for (id, node) in nodes.iter().enumerate() {
            if let Node::File {
                content,
                durable,
                unflushed: true,
            } = node
            {
                content_choices.push((id, torn(durable, content)));
            }
        }
        let mut sizes: Vec<usize> = name_choices.iter().map(|c| c.2.len()).collect();
        sizes.extend(content_choices.iter().map(|c| c.1.len()));
        let total: usize = sizes.iter().product();
        assert!(
            total <= 1 << 20,
            "model: {total} crash states is too many to enumerate"
        );
        let mut states = Vec::with_capacity(total);
        for mut index in 0..total {
            let mut names_now: BTreeMap<NodeId, Entries> = durable.clone();
            for folder in live.keys() {
                names_now.entry(*folder).or_default();
            }
            for (folder, name, options) in &name_choices {
                let pick = options[index % options.len()];
                index /= options.len();
                let entries = names_now.entry(*folder).or_default();
                match pick {
                    Some(id) => {
                        entries.insert(name.clone(), id);
                    }
                    None => {
                        entries.remove(name);
                    }
                }
            }
            let mut nodes_now: Vec<Node> = nodes
                .iter()
                .map(|n| match n {
                    Node::File { durable, .. } => Node::File {
                        content: durable.clone(),
                        durable: durable.clone(),
                        unflushed: false,
                    },
                    Node::Folder => Node::Folder,
                })
                .collect();
            for (id, options) in &content_choices {
                let pick = options[index % options.len()].clone();
                index /= options.len();
                nodes_now[*id] = Node::File {
                    content: pick.clone(),
                    durable: pick,
                    unflushed: false,
                };
            }
            states.push(ModelFs {
                root: self.root.clone(),
                nodes: RefCell::new(nodes_now),
                live: RefCell::new(names_now.clone()),
                durable: RefCell::new(names_now),
                pending: RefCell::new(BTreeMap::new()),
                log: RefCell::new(Vec::new()),
                crash_after: Cell::new(None),
                steps: Cell::new(0),
                refused: Cell::new(false),
                fail_at: Cell::new(None),
                unreadable: RefCell::new(self.unreadable.borrow().clone()),
                writes: RefCell::new(Vec::new()),
            });
        }
        states
    }

    fn add(&self, node: Node) -> NodeId {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(node);
        nodes.len() - 1
    }

    fn rel(&self, path: &Path) -> io::Result<Vec<String>> {
        let rest = path
            .strip_prefix(&self.root)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "model: outside root"))?;
        rest.components()
            .map(|c| match c {
                Component::Normal(s) => Ok(s.to_string_lossy().into_owned()),
                _ => Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "model: bad path",
                )),
            })
            .collect()
    }

    fn rel_text(&self, path: &Path) -> String {
        self.rel(path).map(|p| p.join("/")).unwrap_or_default()
    }

    /// The node at `path` in the live view.
    fn lookup(&self, path: &Path) -> io::Result<Option<NodeId>> {
        let parts = self.rel(path)?;
        let live = self.live.borrow();
        let nodes = self.nodes.borrow();
        let mut at = ROOT;
        for part in parts {
            if !matches!(nodes[at], Node::Folder) {
                return Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    "model: not a folder",
                ));
            }
            match live[&at].get(&part) {
                Some(id) => at = *id,
                None => return Ok(None),
            }
        }
        Ok(Some(at))
    }

    /// The live folder holding `path`'s last name, and that name.
    fn split(&self, path: &Path) -> io::Result<(NodeId, String)> {
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "model: no name"))?
            .to_string_lossy()
            .into_owned();
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "model: no parent"))?;
        match self.lookup(parent)? {
            Some(id) if matches!(self.nodes.borrow()[id], Node::Folder) => Ok((id, name)),
            Some(_) => Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "model: not a folder",
            )),
            None => Err(io::Error::from(io::ErrorKind::NotFound)),
        }
    }

    fn step(&self, op: Op) -> io::Result<()> {
        if let Some(limit) = self.crash_after.get()
            && self.steps.get() >= limit
        {
            self.refused.set(true);
            return Err(crashed());
        }
        if let Some((index, kind)) = self.fail_at.get()
            && self.steps.get() == index
        {
            self.fail_at.set(None);
            return Err(io::Error::new(kind, "model: injected failure"));
        }
        self.steps.set(self.steps.get() + 1);
        self.log.borrow_mut().push(op);
        Ok(())
    }

    fn set_name(&self, folder: NodeId, name: &str, to: Option<NodeId>) {
        let mut live = self.live.borrow_mut();
        let entries = live.get_mut(&folder).expect("model: folder");
        match to {
            Some(id) => {
                entries.insert(name.to_string(), id);
            }
            None => {
                entries.remove(name);
            }
        }
        self.pending
            .borrow_mut()
            .entry(folder)
            .or_default()
            .push((name.to_string(), to));
    }

    fn file(&self, path: &Path) -> io::Result<NodeId> {
        match self.lookup(path)? {
            Some(id) if matches!(self.nodes.borrow()[id], Node::File { .. }) => Ok(id),
            Some(_) => Err(io::Error::new(
                io::ErrorKind::IsADirectory,
                "model: a folder",
            )),
            None => Err(io::Error::from(io::ErrorKind::NotFound)),
        }
    }

    fn folder(&self, path: &Path) -> io::Result<NodeId> {
        match self.lookup(path)? {
            Some(id) if matches!(self.nodes.borrow()[id], Node::Folder) => Ok(id),
            Some(_) => Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                "model: a file",
            )),
            None => Err(io::Error::from(io::ErrorKind::NotFound)),
        }
    }

    fn create(&self, path: &Path) -> io::Result<NodeId> {
        let (parent, name) = self.split(path)?;
        if self.live.borrow()[&parent].contains_key(&name) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        self.step(Op::Create(self.rel_text(path)))?;
        let id = self.add(Node::File {
            content: Vec::new(),
            durable: Vec::new(),
            unflushed: false,
        });
        self.set_name(parent, &name, Some(id));
        Ok(id)
    }

    fn link(&self, from: &Path, to: &Path) -> io::Result<()> {
        let id = self.file(from)?;
        let (parent, name) = self.split(to)?;
        if self.live.borrow()[&parent].contains_key(&name) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        self.step(Op::Link(self.rel_text(from), self.rel_text(to)))?;
        self.set_name(parent, &name, Some(id));
        Ok(())
    }
}

/// The contents an unflushed write may leave: the old content, or the new length with each whole
/// sector old or new (old bytes past the old length read as zero).
fn torn(old: &[u8], new: &[u8]) -> Vec<Vec<u8>> {
    if old == new {
        return vec![new.to_vec()];
    }
    let sectors = new.len().div_ceil(SECTOR);
    assert!(
        sectors <= 10,
        "model: an unflushed write of {sectors} sectors is too large"
    );
    let mut out = vec![old.to_vec()];
    for mask in 0..(1usize << sectors) {
        let mut bytes = new.to_vec();
        for (s, chunk) in bytes.chunks_mut(SECTOR).enumerate() {
            if mask & (1 << s) == 0 {
                for (i, b) in chunk.iter_mut().enumerate() {
                    *b = old.get(s * SECTOR + i).copied().unwrap_or(0);
                }
            }
        }
        if !out.contains(&bytes) {
            out.push(bytes);
        }
    }
    out
}

impl RestoreFs for ModelFs {
    fn list(&self, dir: &Path) -> io::Result<Vec<String>> {
        let id = self.folder(dir)?;
        Ok(self.live.borrow()[&id].keys().cloned().collect())
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let id = self.file(path)?;
        if self.unreadable.borrow().as_deref() == Some(self.rel_text(path).as_str()) {
            return Err(io::Error::other("model: the drive cannot read it"));
        }
        match &self.nodes.borrow()[id] {
            Node::File { content, .. } => Ok(content.clone()),
            Node::Folder => Err(io::Error::new(io::ErrorKind::IsADirectory, "model")),
        }
    }

    fn sha256(&self, path: &Path) -> io::Result<[u8; 32]> {
        Ok(Sha256::digest(self.read(path)?).into())
    }

    fn len(&self, path: &Path) -> io::Result<u64> {
        Ok(self.read(path)?.len() as u64)
    }

    fn write_new(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
        let id = self.create(path)?;
        let rel = self.rel_text(path);
        self.step(Op::Write(rel.clone()))?;
        if let Node::File {
            content, unflushed, ..
        } = &mut self.nodes.borrow_mut()[id]
        {
            *content = bytes.to_vec();
            *unflushed = true;
        }
        self.step(Op::FlushFile(rel.clone()))?;
        self.writes.borrow_mut().push((rel, bytes.to_vec()));
        if let Node::File {
            content,
            durable,
            unflushed,
        } = &mut self.nodes.borrow_mut()[id]
        {
            *durable = content.clone();
            *unflushed = false;
        }
        Ok(())
    }

    fn remove_file(&self, path: &Path) -> io::Result<()> {
        if self.lookup(path)?.is_none() {
            return Ok(());
        }
        self.file(path)?;
        let (parent, name) = self.split(path)?;
        self.step(Op::Remove(self.rel_text(path)))?;
        self.set_name(parent, &name, None);
        Ok(())
    }

    fn create_dir(&self, path: &Path) -> io::Result<()> {
        let (parent, name) = self.split(path)?;
        if self.live.borrow()[&parent].contains_key(&name) {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        self.step(Op::CreateDir(self.rel_text(path)))?;
        let id = self.add(Node::Folder);
        self.live.borrow_mut().insert(id, Entries::new());
        self.durable.borrow_mut().insert(id, Entries::new());
        self.set_name(parent, &name, Some(id));
        Ok(())
    }

    /// meep-durable's `remove_empty_dir_durably` (DUR-01): remove the folder only when it is empty,
    /// a folder already gone being no error, then flush `dir`; each its own step.
    fn remove_empty_dir(&self, dir: &Path, folder: &Path) -> io::Result<()> {
        if self.lookup(folder)?.is_some() {
            let id = self.folder(folder)?;
            if !self.live.borrow()[&id].is_empty() {
                return Err(io::Error::from(io::ErrorKind::DirectoryNotEmpty));
            }
            let (parent, name) = self.split(folder)?;
            self.step(Op::RemoveDir(self.rel_text(folder)))?;
            self.set_name(parent, &name, None);
        }
        self.flush_dir(dir)
    }

    fn flush_dir(&self, dir: &Path) -> io::Result<()> {
        let id = self.folder(dir)?;
        self.step(Op::FlushDir(self.rel_text(dir)))?;
        let now = self.live.borrow()[&id].clone();
        self.durable.borrow_mut().insert(id, now);
        self.pending.borrow_mut().remove(&id);
        Ok(())
    }

    /// meep-durable's order (WDP-7c Revision 4, X3): link, flush the target's folder, remove the
    /// source, flush the source's folder; each its own step. As there, an error is returned only while
    /// the new name does not exist; from then on the result says what did not work.
    fn rename_no_replace(&self, from: &Path, to: &Path) -> io::Result<Moved> {
        self.link(from, to)?;
        if self.flush_dir(to.parent().unwrap_or(&self.root)).is_err() {
            return Ok(Moved {
                linked: true,
                source_kept: true,
                flushed: false,
            });
        }
        let source_kept = self.remove_file(from).is_err();
        let flushed = source_kept || self.flush_dir(from.parent().unwrap_or(&self.root)).is_ok();
        Ok(Moved {
            linked: true,
            source_kept,
            flushed,
        })
    }
}
