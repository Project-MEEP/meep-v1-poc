//! The canary scenario (spec 002 T134, T160; FR-050, LOG-01 item 9). Made-up names, a street address, a
//! credential and recovery keys go into a store through the product's own API (saves, edits, a delete, an
//! ordinary backup, a restore, a rescue backup) and through refused calls (a wrong address, a stale edit, a
//! wrong recovery key, a wrong confirmation, a refused start). Everything the product says about it is kept in
//! `Seen`: the History log and the Diagnostic log as the API reads them, the text of every error met, and the
//! raw bytes of every file of the store folder at each checkpoint, the boot log included. `Seen::leaks` looks
//! for each canary in all of it, as UTF-8 and as UTF-16 LE. Needs the test-only `failpoints` feature (the
//! sample fragments, the file keychain and the damaged-store session). Synthetic values only.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::{damage_kit, damaged, kit, support};
use meep_backup::restore_check::restore_preview;
use meep_backup::restore_import::StreamingImport;
use meep_backup::{write_backup, write_rescue};
use meep_core::clock::{Clock, FixedClock, parse_rfc3339};
use meep_core::errors::Error;
use meep_core::fragment::BackupFragment;
use meep_core::ports::{Change, Provenance, RecordStore};
use meep_core::restore::ReplaceConfirmation;
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::diagnostic::DIAGNOSTIC_FILE;
use meep_storage::keychain::KeyStore;
use meep_storage::lock::LOCK_FILE;
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::{restore_commit, restore_prepare};
use meep_storage::slots;
use meep_storage::startup::{self, Recovery, Started};
use std::collections::BTreeSet;
use std::fmt::Debug;
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

/// The name of the folder above the store folder, as a user name in a real path is.
pub const USER: &str = "canary-user-Vexmoor";
/// A given name and a family name.
pub const GIVEN: &str = "Zanzibarrow";
pub const FAMILY: &str = "Quillfeather-Ondricek";
/// A street address.
pub const STREET: &str = "4417 Lanternmoth Wharf, Quillton";
/// A credential.
pub const CREDENTIAL: &str = "pw-Canary-8d41f6e2-Hollowbell";
/// The canaries that are fixed; the recovery keys are made at run time.
pub const CONSTANTS: [&str; 5] = [USER, GIVEN, FAMILY, STREET, CREDENTIAL];

/// A time after everything `run` does, for a later start of the store it leaves.
pub fn later_clock() -> Arc<FixedClock> {
    Arc::new(FixedClock::new(
        parse_rfc3339("2027-01-01T00:00:00Z").expect("a time"),
    ))
}

/// Each canary as the bytes a scan looks for: UTF-8 and UTF-16 LE. One printed as a list of numbers is not found.
pub struct Needles(Vec<(String, Vec<u8>)>);

impl Needles {
    pub fn of(canaries: &[String]) -> Needles {
        let mut all = Vec::new();
        for canary in canaries {
            all.push((format!("{canary} as UTF-8"), canary.as_bytes().to_vec()));
            let wide: Vec<u8> = canary.encode_utf16().flat_map(u16::to_le_bytes).collect();
            all.push((format!("{canary} as UTF-16 LE"), wide));
        }
        Needles(all)
    }

    /// The needles found in `haystack`, by their labels.
    pub fn hits(&self, haystack: &[u8]) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(_, needle)| support::contains(haystack, needle))
            .map(|(label, _)| label.as_str())
            .collect()
    }
}

/// What the product said, and the canaries to look for in it.
#[derive(Default)]
pub struct Seen {
    pub canaries: Vec<String>,
    /// The History log as `Records::read_log` gave it, once for each read.
    pub history: Vec<String>,
    /// The Diagnostic log as `DiagnosticLog::read` gave it, once for each read.
    pub diagnostic: Vec<String>,
    /// The text of every error and refusal met: display, debug and the owner's message.
    pub errors: Vec<String>,
    /// Every file of a store folder at a checkpoint, as `checkpoint: name`, with its bytes.
    pub files: Vec<(String, Vec<u8>)>,
    /// Output of a program, as `name`, with its bytes.
    pub streams: Vec<(String, Vec<u8>)>,
    /// The kinds the History log held.
    pub kinds: BTreeSet<String>,
    /// The codes the Diagnostic log held.
    pub codes: Vec<&'static str>,
    /// The names of the files seen, relative to their store folder.
    pub names: BTreeSet<String>,
    /// The most bytes a boot log held when it was scanned.
    pub boot_bytes: usize,
    /// The most entries the Diagnostic log held when it was read.
    pub diagnostic_entries: usize,
}

impl Seen {
    /// Look for `text`.
    pub fn canary(&mut self, text: &str) {
        if !self.canaries.iter().any(|known| known == text) {
            self.canaries.push(text.to_owned());
        }
    }

    /// Look for a recovery key as it is printed and with the separators taken out.
    pub fn recovery_key(&mut self, printed: &str) {
        self.canary(printed);
        let compact: String = printed.chars().filter(|c| !c.is_whitespace()).collect();
        self.canary(&compact);
    }

    /// The text of something the product returned, as `Debug` shows it.
    pub fn met(&mut self, value: &dyn Debug) {
        self.errors.push(format!("{value:?}"));
    }

    /// An error as the owner's message, the display and the debug text show it.
    pub fn error(&mut self, error: &Error) {
        self.errors.push(format!("{error}"));
        self.errors.push(format!("{error:?}"));
        self.errors.push(format!("{:?}", error.message()));
    }

    /// Read the History log through the API.
    pub fn history(&mut self, records: &Records) {
        let log = records.read_log(0..u64::MAX);
        self.kinds
            .extend(log.iter().map(|entry| entry.kind.as_str().to_owned()));
        self.history.push(format!("{log:?}"));
    }

    /// Read the Diagnostic log through the API, and say how many entries it holds.
    pub fn diagnostic(&mut self, records: &Records) -> usize {
        let reading = records.diagnostics().read();
        let entries = reading.as_ref().map_or(0, |r| r.entries.len());
        for logged in reading.iter().flat_map(|r| r.entries.iter()) {
            self.codes.push(logged.entry.event().code());
        }
        self.diagnostic.push(format!("{reading:?}"));
        self.diagnostic_entries = self.diagnostic_entries.max(entries);
        entries
    }

    /// Read every file in the closed store folder `dir`, but the lock, and every folder in it.
    pub fn folder(&mut self, dir: &Path, when: &str) {
        let mut found = Vec::new();
        walk(dir, "", &mut found);
        for (name, bytes) in found {
            if name == BOOT_FILE {
                self.boot_bytes = self.boot_bytes.max(bytes.len());
            }
            self.names.insert(name.clone());
            self.files.push((format!("{when}: {name}"), bytes));
        }
    }

    /// What a program wrote.
    pub fn stream(&mut self, name: &str, bytes: &[u8]) {
        self.streams.push((name.to_owned(), bytes.to_vec()));
    }

    /// Every place a canary was found, as the place and what was found. Empty when nothing leaked.
    pub fn leaks(&self) -> Vec<String> {
        let needles = Needles::of(&self.canaries);
        let mut found = Vec::new();
        let texts = [
            ("History log", &self.history),
            ("Diagnostic log", &self.diagnostic),
            ("error text", &self.errors),
        ];
        for (source, texts) in texts {
            for text in texts {
                for hit in needles.hits(text.as_bytes()) {
                    found.push(format!("{source}: {hit}"));
                }
            }
        }
        for (name, bytes) in self.files.iter().chain(&self.streams) {
            for hit in needles.hits(bytes) {
                found.push(format!("{name}: {hit}"));
            }
        }
        found
    }

    /// The scenario reached what it is there to scan, so that a scan that finds nothing means something.
    pub fn assert_covered(&self) {
        for kind in ["record_created", "record_updated", "record_deleted"] {
            assert!(self.kinds.contains(kind), "the History log holds {kind}");
        }
        assert!(self.boot_bytes > 0, "a boot log with lines in it was read");
        assert!(
            self.diagnostic_entries >= 2,
            "the Diagnostic log holds the moved lines"
        );
        for name in [BOOT_FILE, DIAGNOSTIC_FILE, "store.db", slots::SLOTS_FILE] {
            assert!(self.names.contains(name), "{name} was scanned");
        }
        assert!(self.errors.len() >= 12, "{} errors met", self.errors.len());
        assert!(self.canaries.len() >= 9, "{} canaries", self.canaries.len());
    }
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).expect("the folder reads") {
        let entry = entry.expect("an entry");
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == LOCK_FILE {
            continue;
        }
        let shown = format!("{prefix}{name}");
        let kind = entry.file_type().expect("a file type");
        if kind.is_dir() {
            walk(&entry.path(), &format!("{shown}/"), out);
        } else if kind.is_file() {
            out.push((shown, std::fs::read(entry.path()).expect("a file reads")));
        }
    }
}

fn advance(clock: &FixedClock, seconds: i64) {
    clock.set(clock.now() + time::Duration::seconds(seconds));
}

/// Start the store in `dir` with the key this computer holds, and take its record store.
pub fn open_store(dir: &Path, keys: &dyn KeyStore, clock: &Arc<FixedClock>) -> Records {
    let Ok(Started::Opened(open)) = startup::start(dir, keys, Recovery::NotGiven, clock.as_ref())
    else {
        panic!("the store opens");
    };
    let records = open.into_records(clock.clone()).expect("a record store");
    kit::register(&records);
    records
}

/// Starts by a computer that has no key of the store, with the made-up recovery key among them. Each is
/// refused; how many were is the answer.
fn stranger_starts(
    seen: &mut Seen,
    dir: &Path,
    root: &Path,
    clock: &Arc<FixedClock>,
    made_up: &RecoveryKey,
) -> usize {
    let strangers = kit::LogKeys::at(&root.join("other-keychain.json"));
    let mut refused = 0;
    for recovery in [Recovery::Key(made_up), Recovery::NotGiven, Recovery::Lost] {
        if let Err(refusal) = startup::start(dir, &strangers, recovery, clock.as_ref()) {
            seen.met(&refusal);
            seen.met(&refusal.message());
            refused += 1;
        }
    }
    refused
}

/// Two starts that fail with a code of their own, which leave a line each in the boot log, as the key
/// slots of the store are gone for them. The answer is how many were refused.
fn failed_starts(
    seen: &mut Seen,
    dir: &Path,
    keys: &dyn KeyStore,
    clock: &Arc<FixedClock>,
) -> usize {
    let away = dir.join("away");
    std::fs::rename(dir.join(slots::SLOTS_FILE), &away).expect("move the key slots away");
    let mut refused = 0;
    for _ in 0..2 {
        if let Err(refusal) = startup::start(dir, keys, Recovery::NotGiven, clock.as_ref()) {
            seen.met(&refusal);
            seen.met(&refusal.message());
            refused += 1;
        }
    }
    std::fs::rename(&away, dir.join(slots::SLOTS_FILE)).expect("put the key slots back");
    refused
}

/// Start the store left in `dir` and read both logs of it. Whether the Diagnostic log holds a panic.
pub fn read_logs(
    seen: &mut Seen,
    dir: &Path,
    keys: &dyn KeyStore,
    clock: &Arc<FixedClock>,
) -> bool {
    let records = open_store(dir, keys, clock);
    seen.history(&records);
    seen.diagnostic(&records);
    drop(records);
    seen.codes.contains(&"E-PANIC")
}

/// The whole scenario, in the folder `root`. It asserts what each step must do for the scan to mean
/// something, and gives back what it saw.
pub fn run(root: &Path) -> Seen {
    let mut seen = Seen::default();
    for canary in CONSTANTS {
        seen.canary(canary);
    }
    let made_up = RecoveryKey::generate();
    let made_up_text = made_up.printed().as_str().to_owned();
    seen.recovery_key(&made_up_text);

    let parent = root.join(USER);
    std::fs::create_dir_all(&parent).expect("the user's folder");
    let dir = parent.join("store");
    let keys = kit::LogKeys::at(&root.join("keychain.json"));
    let clock = kit::clock();

    // The first run, with a wrong type-back of the made-up key first.
    let Ok(Started::Created { mut setup }) =
        startup::start(&dir, &keys, Recovery::NotGiven, clock.as_ref())
    else {
        panic!("a first run");
    };
    let first_key = setup.show_once().expect("first display").printed();
    seen.recovery_key(first_key.as_str());
    let wrong_typed = setup.confirm_first_run(&made_up_text).err();
    assert!(wrong_typed.is_some(), "a made-up key does not confirm");
    seen.met(&wrong_typed);
    let open = setup.confirm_first_run(&first_key).expect("confirmed");
    let records = open.into_records(clock.clone()).expect("a record store");
    kit::register(&records);

    // Saves: the names, the address, the credential and a recovery key, each as the content of a record.
    let profile = format!("{{\"given\":\"{GIVEN}\",\"family\":\"{FAMILY}\"}}");
    let street = format!("{GIVEN} {FAMILY}, {STREET}");
    let login = format!("password: {CREDENTIAL}");
    let key_note = format!("recovery key: {made_up_text}");
    let name_id = kit::save(&records, kit::NOTES, &profile, Provenance::Entered);
    let street_id = kit::save(&records, kit::NOTES, &street, Provenance::Entered);
    kit::save(&records, kit::TASKS, &login, Provenance::Entered);
    let key_id = kit::save(&records, kit::NOTES, &key_note, Provenance::Imported);
    let seeded = records.read(name_id).expect("a record reads").content;
    assert!(
        support::contains(&seeded, GIVEN.as_bytes()),
        "the canary is in the record"
    );

    // Edits, and the stale edit that is refused.
    advance(&clock, 2);
    let before = records
        .read(name_id)
        .expect("a record reads")
        .envelope
        .updated_at;
    let changed = format!("{profile} changed, {STREET}").into_bytes();
    records
        .update(name_id, before, changed, Vec::new())
        .expect("an edit");
    let later = records
        .read(street_id)
        .expect("a record reads")
        .envelope
        .updated_at;
    advance(&clock, 2);
    records
        .update(street_id, later, street.clone().into_bytes(), Vec::new())
        .expect("an edit");
    let stale = records
        .update(name_id, before, login.clone().into_bytes(), Vec::new())
        .expect_err("a stale edit is refused");
    seen.error(&stale);

    // A delete, and reading what is gone.
    advance(&clock, 2);
    records.delete(key_id, Vec::new()).expect("a delete");
    seen.error(&records.read(key_id).expect_err("a deleted record is gone"));

    // More refused calls whose input is a canary.
    let unregistered = records
        .save(
            "Alpha.Meep.Sample.Unregistered.Item",
            login.clone().into_bytes(),
            Provenance::Entered,
            Vec::new(),
        )
        .expect_err("an address nobody registered");
    seen.error(&unregistered);
    let malformed = records
        .save(
            "Alpha.Meep.Sample",
            street.clone().into_bytes(),
            Provenance::Entered,
            Vec::new(),
        )
        .expect_err("a malformed address");
    seen.error(&malformed);
    let batch = vec![
        Change::Save {
            address: kit::NOTES.to_owned(),
            content: profile.clone().into_bytes(),
            provenance: Provenance::Entered,
            events: Vec::new(),
        },
        Change::Save {
            address: "not-an-address".to_owned(),
            content: login.clone().into_bytes(),
            provenance: Provenance::Entered,
            events: Vec::new(),
        },
    ];
    let refused = records.apply(batch).expect_err("the second change fails");
    seen.met(&refused);
    seen.error(&refused.error);
    seen.history(&records);

    // An ordinary backup, one into a folder that is not there, and a file that is no backup.
    let out = root.join("backups");
    std::fs::create_dir(&out).expect("the backup folder");
    let (notes, tasks) = kit::fragments();
    let fragments: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let snapshot = records.snapshot().expect("a snapshot");
    let made = write_backup(&snapshot, &fragments, &records, clock.as_ref(), &out)
        .expect("an ordinary backup");
    seen.met(&made);
    let absent = write_backup(
        &snapshot,
        &fragments,
        &records,
        clock.as_ref(),
        &root.join("no-such-folder"),
    )
    .expect_err("no folder to write in");
    seen.error(&absent);
    drop(snapshot);
    let garbage = format!("{profile} {login} {street}").into_bytes();
    let registry = records.registry_copy().expect("registry");
    let previewed = records
        .read_live(|live| restore_preview(live, &mut Cursor::new(garbage), &fragments, &registry));
    seen.met(&previewed);
    let bytes = std::fs::read(out.join(&made.file_name)).expect("the backup file");
    drop(records);
    seen.folder(&dir, "after the backup");

    // Starts that are refused while the store is closed: the boot log takes two lines.
    let strangers = stranger_starts(&mut seen, &dir, root, &clock, &made_up);
    assert_eq!(strangers, 3, "each stranger is refused");
    let failed = failed_starts(&mut seen, &dir, &keys, &clock);
    assert_eq!(failed, 2, "each start without key slots is refused");
    seen.folder(&dir, "after the refused starts");
    // The next start moves the boot log into the Diagnostic log.
    let records = open_store(&dir, &keys, &clock);
    let moved = seen.diagnostic(&records);
    assert!(moved >= 2, "the lines of the boot log moved: {moved}");
    drop(records);
    seen.folder(&dir, "after the boot log moved");

    // A restore of that backup: first a wrong confirmation, then a wrong key typed back, then the right ones.
    let records = open_store(&dir, &keys, &clock);
    seen.history(&records);
    let pin = kit::pin(&records, &bytes);
    let refusal = {
        let mut source = Cursor::new(bytes.clone());
        let mut import = StreamingImport::new(&mut source, &fragments);
        restore_prepare(
            records,
            &keys,
            &mut import,
            &pin,
            ReplaceConfirmation::Typed(made_up_text.clone()),
            clock.clone(),
            &kit::Plenty,
        )
        .expect_err("a wrong confirmation is refused")
    };
    seen.met(&refusal);
    seen.met(&refusal.message());
    let Some(Ok(open)) = refusal.reopened else {
        panic!("the store opens again");
    };
    let records = open.into_records(clock.clone()).expect("a record store");
    kit::register(&records);
    let pin = kit::pin(&records, &bytes);
    let prepared = {
        let mut source = Cursor::new(bytes.clone());
        let mut import = StreamingImport::new(&mut source, &fragments);
        restore_prepare(
            records,
            &keys,
            &mut import,
            &pin,
            kit::replace(),
            clock.clone(),
            &kit::Plenty,
        )
        .unwrap_or_else(|refusal| panic!("{:?}", refusal.reason))
    };
    let shown = prepared.recovery_key().printed();
    seen.recovery_key(shown.as_str());
    let mismatch = prepared
        .confirm_recovery_key(&made_up_text)
        .expect_err("a wrong key is not typed back");
    seen.met(&mismatch);
    seen.met(&mismatch.message());
    let confirmed = prepared.confirm_recovery_key(&shown).expect("typed back");
    let restored = restore_commit(prepared, confirmed)
        .unwrap_or_else(|refusal| panic!("{:?}", refusal.reason));
    assert_eq!(restored.cleanup_pending, None);
    seen.met(&restored.message());
    let open = restored.open.expect("the restored store opens");
    let records = open.into_records(clock.clone()).expect("a record store");
    kit::register(&records);
    seen.history(&records);
    seen.diagnostic(&records);
    advance(&clock, 2);
    kit::save(&records, kit::NOTES, &profile, Provenance::Entered);
    seen.history(&records);
    drop(records);
    seen.folder(&dir, "after the restore");

    // The same refused starts after the restore, and a start that reads both logs.
    stranger_starts(&mut seen, &dir, root, &clock, &made_up);
    failed_starts(&mut seen, &dir, &keys, &clock);
    seen.folder(&dir, "after the refused starts of the restored store");
    let records = open_store(&dir, &keys, &clock);
    seen.history(&records);
    seen.diagnostic(&records);
    drop(records);
    seen.folder(&dir, "at the end");

    rescue(&mut seen, &profile, &street, &login, &key_note);
    seen.assert_covered();
    seen
}

/// A second store, whose history is then broken outside Meep, and the rescue backup of it.
fn rescue(seen: &mut Seen, profile: &str, street: &str, login: &str, key_note: &str) {
    let f = damaged::Fixture::new(damaged::Case::Empty);
    let records = f.kit.records();
    for text in [profile, street, login, key_note] {
        kit::save(&records, kit::NOTES, text, Provenance::Entered);
    }
    seen.history(&records);
    drop(records);
    damage_kit::break_history(&f.kit.dir, &f.data_key);
    let open = damaged::session(&f);
    let source = open
        .rescue_source(f.kit.clock.as_ref())
        .expect("a rescue source");
    let out = tempfile::tempdir().expect("a folder");
    let (notes, tasks) = kit::fragments();
    let rescued = write_rescue(&source, &[&notes, &tasks], f.kit.clock.as_ref(), out.path());
    assert!(rescued.is_ok(), "a rescue backup is made");
    seen.met(&rescued);
    drop(source);
    open.close().expect("the session closes");
    seen.folder(&f.kit.dir, "after the rescue backup");
}
