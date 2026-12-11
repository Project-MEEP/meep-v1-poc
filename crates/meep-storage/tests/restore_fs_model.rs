//! The restore's file-system port and its two adapters (spec 002 T095; WDP-7c Revision 5 section 5,
//! V10): the in-memory persistence model keeps exactly what its rules say a power loss may keep,
//! its crash budget stops every later step, and it behaves as the std adapter over meep-durable
//! does for every operation of the port. Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;

use meep_storage::restore::fs::{RestoreFs, StdFs};
use model_fs::{ModelFs, Op, SECTOR};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;

fn root() -> &'static Path {
    Path::new("store")
}

fn listings(states: &[ModelFs]) -> BTreeSet<Vec<String>> {
    states
        .iter()
        .map(|s| s.tree().into_keys().collect())
        .collect()
}

fn set(items: &[&[&str]]) -> BTreeSet<Vec<String>> {
    items
        .iter()
        .map(|i| i.iter().map(|s| (*s).to_string()).collect())
        .collect()
}

/// V10: a name operation persists once its folder is flushed; before that, the unflushed ones
/// persist in any subset. Folder creation is a name operation, and a folder's files vanish with
/// its name. A link is a name for the same file.
#[test]
fn the_model_fs_loses_any_subset_of_unflushed_name_ops() {
    let fs = ModelFs::new(root());
    fs.write_new(&root().join("a"), b"A").unwrap();
    fs.write_new(&root().join("b"), b"B").unwrap();
    assert_eq!(
        listings(&fs.crash_states()),
        set(&[&[], &["a"], &["b"], &["a", "b"]])
    );
    fs.flush_dir(root()).unwrap();
    assert_eq!(listings(&fs.crash_states()), set(&[&["a", "b"]]));
    fs.remove_file(&root().join("a")).unwrap();
    assert_eq!(listings(&fs.crash_states()), set(&[&["a", "b"], &["b"]]));

    // A new folder whose own name is not flushed takes its flushed files with it.
    let fs = ModelFs::new(root());
    fs.create_dir(&root().join("f")).unwrap();
    fs.write_new(&root().join("f/x"), b"X").unwrap();
    fs.flush_dir(&root().join("f")).unwrap();
    assert_eq!(listings(&fs.crash_states()), set(&[&[], &["f/", "f/x"]]));

    // rename_no_replace, crashed after each of its steps.
    let after = |steps: usize| {
        let fs = ModelFs::new(root());
        fs.put("a", b"A");
        fs.crash_after(steps);
        let _ = fs.rename_no_replace(&root().join("a"), &root().join("b"));
        fs.crash_states()
    };
    assert_eq!(listings(&after(1)), set(&[&["a"], &["a", "b"]]));
    assert_eq!(listings(&after(2)), set(&[&["a", "b"]]));
    assert_eq!(listings(&after(3)), set(&[&["a", "b"], &["b"]]));
    assert_eq!(listings(&after(4)), set(&[&["b"]]));
    for state in after(3) {
        for (name, content) in state.tree() {
            assert_eq!(content, b"A", "{name}: a link shares its file");
        }
    }
}

/// V10: an unflushed write persists as the old content, or as any mix of old and new whole
/// sectors at the new length; a flushed one persists whole.
#[test]
fn an_unflushed_write_persists_as_any_mix_of_whole_sectors() {
    let new: Vec<u8> = (0..(2 * SECTOR + 76))
        .map(|i| (i % 251) as u8 + 1)
        .collect();
    let fs = ModelFs::new(root());
    fs.crash_after(2);
    assert!(fs.write_new(&root().join("r"), &new).is_err());
    let kept: BTreeSet<Vec<u8>> = fs
        .crash_states()
        .iter()
        .filter_map(|s| s.tree().remove("r"))
        .collect();
    let mut expected = BTreeSet::from([Vec::new()]);
    for mask in 0..8u32 {
        let mut bytes = new.clone();
        for (s, chunk) in bytes.chunks_mut(SECTOR).enumerate() {
            if mask & (1 << s) == 0 {
                chunk.fill(0);
            }
        }
        expected.insert(bytes);
    }
    assert_eq!(kept, expected);
    let flushed = ModelFs::new(root());
    flushed.write_new(&root().join("r"), &new).unwrap();
    let kept: BTreeSet<Vec<u8>> = flushed
        .crash_states()
        .iter()
        .filter_map(|s| s.tree().remove("r"))
        .collect();
    assert_eq!(kept, BTreeSet::from([new]));
}

/// The crash budget: after `n` steps every further step fails and changes nothing, and each step
/// inside `write_new` and `rename_no_replace` counts on its own.
#[test]
fn a_crash_point_stops_every_later_step() {
    let fs = ModelFs::new(root());
    fs.crash_after(1);
    assert!(fs.write_new(&root().join("r"), b"R").is_err());
    assert_eq!(fs.log(), [Op::Create("r".into())]);
    assert!(fs.flush_dir(root()).is_err());
    assert!(fs.create_dir(&root().join("d")).is_err());
    assert!(fs.remove_file(&root().join("r")).is_err());
    assert_eq!(fs.steps(), 1);
    assert_eq!(fs.list(root()).unwrap(), ["r"]);
    let fs = ModelFs::new(root());
    fs.put("a", b"A");
    fs.crash_after(3);
    let moved = fs
        .rename_no_replace(&root().join("a"), &root().join("b"))
        .unwrap();
    assert!(moved.linked && !moved.source_kept && !moved.flushed);
    assert_eq!(
        fs.log(),
        [
            Op::Link("a".into(), "b".into()),
            Op::FlushDir(String::new()),
            Op::Remove("a".into()),
        ]
    );
}

fn tree_of(fs: &dyn RestoreFs, dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for name in fs.list(dir).unwrap() {
        let path = dir.join(&name);
        match fs.list(&path) {
            Ok(inner) => {
                out.insert(format!("{name}/"), Vec::new());
                for i in inner {
                    out.insert(format!("{name}/{i}"), fs.read(&path.join(i)).unwrap());
                }
            }
            Err(_) => {
                out.insert(name, fs.read(&path).unwrap());
            }
        }
    }
    out
}

/// The port's contract, run on both adapters: the same calls give the same results and leave the
/// same files. A no-replace rename never replaces; creating an existing name fails; removing a
/// missing file is not an error; a folder with files in it is not removed.
#[test]
fn the_std_and_model_adapters_agree() {
    let temp = tempfile::tempdir().unwrap();
    let real = temp.path();
    let model = ModelFs::new(real);
    let adapters: [&dyn RestoreFs; 2] = [&StdFs, &model];
    let mut outcomes: Vec<Vec<String>> = Vec::new();
    for fs in adapters {
        let mut seen = Vec::new();
        let mut note = |what: &str, r: std::io::Result<()>| {
            seen.push(format!(
                "{what}: {}",
                match r {
                    Ok(()) => "ok".to_string(),
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => "exists".to_string(),
                    Err(e) if e.kind() == ErrorKind::NotFound => "missing".to_string(),
                    Err(_) => "error".to_string(),
                }
            ));
        };
        let a = real.join("a");
        let d = real.join("d");
        note("write a", fs.write_new(&a, b"synthetic a"));
        note("write a again", fs.write_new(&a, b"other"));
        note("read a", fs.read(&a).map(|b| assert_eq!(b, b"synthetic a")));
        note(
            "hash a",
            fs.sha256(&a)
                .map(|h| assert_eq!(h, <[u8; 32]>::from(Sha256::digest(b"synthetic a")))),
        );
        note("create d", fs.create_dir(&d));
        note("create d again", fs.create_dir(&d));
        note("write d/b", fs.write_new(&d.join("b"), b"synthetic b"));
        note(
            "move a to d/a",
            fs.rename_no_replace(&a, &d.join("a")).map(|_| ()),
        );
        note(
            "move d/a onto d/b",
            fs.rename_no_replace(&d.join("a"), &d.join("b")).map(|_| ()),
        );
        note("remove missing", fs.remove_file(&real.join("gone")));
        note("remove full d", fs.remove_empty_dir(real, &d));
        note("flush d", fs.flush_dir(&d));
        note("list missing", fs.list(&real.join("none")).map(|_| ()));
        note("read missing", fs.read(&real.join("none")).map(|_| ()));
        note("remove d/b", fs.remove_file(&d.join("b")));
        note("remove d/a", fs.remove_file(&d.join("a")));
        note("remove empty d", fs.remove_empty_dir(real, &d));
        note("remove gone d", fs.remove_empty_dir(real, &d));
        note("flush root", fs.flush_dir(real));
        seen.push(format!("{:?}", tree_of(fs, real)));
        outcomes.push(seen);
    }
    assert_eq!(outcomes[0], outcomes[1]);
    assert!(outcomes[0].contains(&"move d/a onto d/b: exists".to_string()));
    assert!(outcomes[0].contains(&"write a again: exists".to_string()));
    assert!(outcomes[0].contains(&"remove full d: error".to_string()));
    assert!(outcomes[0].contains(&"remove empty d: ok".to_string()));
    assert!(outcomes[0].contains(&"remove gone d: ok".to_string()));
}

/// DUR-01 in the model, as meep-durable's `remove_empty_dir_durably`: the removal and the flush of
/// the parent are two steps. Crashed between them the folder may come back; once the call returns,
/// it cannot.
#[test]
fn an_empty_folder_removal_is_durable_once_it_returns() {
    let after = |steps: Option<usize>| {
        let fs = ModelFs::new(root());
        fs.put_dir("d");
        if let Some(steps) = steps {
            fs.crash_after(steps);
        }
        let _ = fs.remove_empty_dir(root(), &root().join("d"));
        fs.crash_states()
    };
    assert_eq!(listings(&after(Some(0))), set(&[&["d/"]]));
    assert_eq!(listings(&after(Some(1))), set(&[&["d/"], &[]]));
    assert_eq!(listings(&after(None)), set(&[&[]]));
}
