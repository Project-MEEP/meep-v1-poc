//! Steps of `backup_restore.feature` and `damaged_store.feature` (spec 002 T108; Story 5). They run
//! on the public functions of meep-core, meep-storage and meep-backup: a backup made and read back,
//! a restore previewed, prepared, its new key typed back and committed, a damaged store opened for
//! viewing, a rescue backup. The two sample features (`SampleFragment`, meep-core's test fakes) stand
//! in for the features until spec 001 lands. Synthetic values only.

use super::{Computer, clock, files_but_the_lock};
use cucumber::{given, then, when};
use meep_backup::manifest::{Kind, Manifest};
use meep_backup::restore_check::{
    ArchiveSource, Checked, Preview, UNKNOWN_FRAGMENT, restore_preview,
};
use meep_backup::restore_import::StreamingImport;
use meep_backup::{
    BackupOutcome, FORMAT_VERSION, RescueOutcome, last_backup_message, read_archive_manifest,
    readme, time_text, verify, write_backup, write_rescue,
};
use meep_core::address::Address;
use meep_core::clock::{Clock, parse_rfc3339};
use meep_core::detail::DetailValue;
use meep_core::errors::Error;
use meep_core::fragment::{BackupFragment, FormatVersion, Snapshot};
use meep_core::messages::{MessageId, OwnerMessage};
use meep_core::ports::{Provenance, Record, RecordStore};
use meep_core::rescue::OLD_HISTORY_LIMIT;
use meep_core::restore::{PreviewPin, REPLACE_EVERYTHING, ReplaceConfirmation, RescueNotice};
use meep_core::testing::SampleFragment;
use meep_storage::damaged::{Session, Unlock, View, view_fixture};
use meep_storage::keychain::InMemoryKeyStore;
use meep_storage::records::Records;
use meep_storage::recovery::RecoveryKey;
use meep_storage::restore::space::FreeSpace;
use meep_storage::restore::{Prepared, RestoreRefusal, restore_commit, restore_prepare};
use meep_storage::startup::{self, FolderOutcome, OpenStore, Recovery, Refusal, Started};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tempfile::TempDir;

const SAMPLE_NOTES: &str = "Alpha.Meep.Sample.Notes.Item";
const SAMPLE_TASKS: &str = "Alpha.Meep.Sample.Tasks.Item";
const NOTES_ID: &str = "sample-notes";
const TASKS_ID: &str = "sample-tasks";
const BOTH: [&str; 2] = [NOTES_ID, TASKS_ID];
/// Fills most of a page, so the store's last page holds record data that a damaged-page step reaches.
const PADDING: usize = 900;
/// The first bytes of every zip file.
const ZIP_SIGNATURE: &[u8] = b"PK\x03\x04";

/// What a restore or a backup left in the world, across steps.
#[derive(Default)]
pub struct BackupWorld {
    /// Where the owner's backups go.
    folder: Option<TempDir>,
    /// What the last owner backup gave.
    made: Option<Result<BackupOutcome, Error>>,
    /// The last backup file's manifest, read back from its file.
    manifest: Option<Manifest>,
    /// The file the last backup, rescue backup or crafted backup is in.
    file: Option<PathBuf>,
    /// The records the source store held when the backup was made.
    source_records: Vec<Record>,
    /// The history entries of the store the restore is aimed at, before the attempt.
    log_before: usize,
    /// The records of the store the restore is aimed at, before the attempt.
    records_before: Vec<Record>,
    /// The empty store a restore is aimed at, on another computer.
    target: Option<Target>,
    /// What the last restore attempt gave.
    attempt: Option<Attempt>,
    /// The last preview.
    preview: Option<Result<Preview, Error>>,
    /// The damaged store, open for viewing.
    session: Option<Box<Session>>,
    /// The store's files as they were before the damaged store was opened.
    originals: Vec<(PathBuf, Vec<u8>)>,
    /// The rescue backup, and how many records the session could read.
    rescued: Option<(meep_backup::Rescued, usize)>,
    /// How many records were saved.
    saved: usize,
    /// The record saved while a backup was being made, and the message of the last failed backup.
    saved_meanwhile: Option<Record>,
    failed: Option<Error>,
}

/// A store on a computer that has nothing yet: where a backup is restored into.
struct Target {
    _tmp: TempDir,
    dir: PathBuf,
    keys: InMemoryKeyStore,
    /// The recovery key the first run gave it.
    first_key: RecoveryKey,
    first_account: String,
    records: Option<Records>,
}

impl Target {
    fn new() -> Target {
        let tmp = tempfile::tempdir().expect("temporary folder");
        let dir = tmp.path().join("store");
        let keys = InMemoryKeyStore::new();
        let Ok(Started::Created { mut setup }) =
            startup::start(&dir, &keys, Recovery::NotGiven, &clock())
        else {
            panic!("a store made on a computer with nothing")
        };
        let printed = setup.show_once().expect("first display").printed();
        let first_key = RecoveryKey::parse(&printed).expect("printed form");
        let open = setup.confirm_first_run(&printed).expect("matching key");
        let first_account = open.store().header().unwrap().account_id.to_string();
        Target {
            _tmp: tmp,
            dir,
            keys,
            first_key,
            first_account,
            records: Some(open_records(open)),
        }
    }
}

/// What one restore attempt came to.
struct Attempt {
    needs_replace_everything: bool,
    preview_warning: Option<OwnerMessage>,
    result: Outcome,
}

enum Outcome {
    Refused {
        reason: Error,
        message: Option<OwnerMessage>,
        /// The store that was opened again.
        records: Option<Records>,
    },
    Restored {
        records: Records,
        message: OwnerMessage,
        new_key: String,
        rescue: Option<RescueNotice>,
    },
}

/// A volume with far more room than any restore here needs.
struct Plenty;

impl FreeSpace for Plenty {
    fn free_bytes(&self, _: &Path) -> io::Result<u64> {
        Ok(1 << 40)
    }
}

/// A backup file whose drive is unplugged: every read that starts in its second half fails.
struct StopsHalfway {
    inner: File,
    at: u64,
    limit: u64,
}

impl StopsHalfway {
    fn new(inner: File) -> StopsHalfway {
        let limit = inner.metadata().expect("the file's length").len() / 2;
        StopsHalfway {
            inner,
            at: 0,
            limit,
        }
    }
}

impl Read for StopsHalfway {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at >= self.limit {
            return Err(io::Error::other("the drive was unplugged"));
        }
        let n = self.inner.read(buf)?;
        self.at += u64::try_from(n).unwrap_or(u64::MAX);
        Ok(n)
    }
}

impl Seek for StopsHalfway {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.at = self.inner.seek(pos)?;
        Ok(self.at)
    }
}

impl ArchiveSource for StopsHalfway {
    fn byte_len(&self) -> io::Result<u64> {
        self.inner.metadata().map(|m| m.len())
    }
}

/// A feature whose export breaks two rules: a record at an address that is not one, and a record
/// with no content its feature can read (scenario 4).
struct Breaking(SampleFragment);

impl BackupFragment for Breaking {
    fn fragment_id(&self) -> &str {
        self.0.fragment_id()
    }
    fn fragment_version(&self) -> FormatVersion {
        self.0.fragment_version()
    }
    fn record_count(&self, data: &serde_json::Value) -> Option<u64> {
        self.0.record_count(data)
    }
    fn record_ids(&self, data: &serde_json::Value) -> Option<Vec<meep_core::ids::RecordId>> {
        self.0.record_ids(data)
    }
    fn export(&self, snapshot: &dyn Snapshot) -> Result<serde_json::Value, Error> {
        let mut data = self.0.export(snapshot)?;
        let records = data["records"].as_array_mut().expect("records");
        records[0]["address"] = serde_json::json!("not an address");
        records[1].as_object_mut().expect("record").remove("text");
        Ok(data)
    }
    fn schema(&self) -> serde_json::Value {
        self.0.schema()
    }
    fn readme_section(&self) -> String {
        self.0.readme_section()
    }
    fn validate(&self, data: &serde_json::Value) -> Vec<meep_core::fragment::Problem> {
        self.0.validate(data)
    }
    fn unknown_members(&self, data: &serde_json::Value) -> Vec<meep_core::fragment::Problem> {
        self.0.unknown_members(data)
    }
    fn apply(
        &self,
        data: &serde_json::Value,
        sink: &dyn meep_core::fragment::RestoreSink,
    ) -> Result<(), Error> {
        self.0.apply(data, sink)
    }
}

// Helpers

fn open_records(open: OpenStore) -> Records {
    let records = open.into_records(Arc::new(clock())).expect("record store");
    register(&records);
    records
}

fn register(records: &Records) {
    for address in [SAMPLE_NOTES, SAMPLE_TASKS] {
        records
            .register_address(Address::parse(address).expect("address"))
            .expect("register");
    }
}

/// The installed features named in `installed`, as the fragments a backup is made and read with.
fn with_installed<R>(installed: &[&str], run: impl FnOnce(&[&dyn BackupFragment]) -> R) -> R {
    let (notes, tasks) = (SampleFragment::notes(), SampleFragment::tasks());
    let all: [&dyn BackupFragment; 2] = [&notes, &tasks];
    let chosen: Vec<&dyn BackupFragment> = all
        .iter()
        .copied()
        .filter(|fragment| installed.contains(&fragment.fragment_id()))
        .collect();
    run(&chosen)
}

fn save(records: &Records, address: &str, text: &str) -> Record {
    let content = format!("{text} {}", "x".repeat(PADDING)).into_bytes();
    let envelope = records
        .save(address, content, Provenance::Entered, Vec::new())
        .expect("save");
    records.read(envelope.id).expect("read back")
}

/// Every record a store holds, read, in id order.
fn all(records: &Records) -> Vec<Record> {
    let mut out: Vec<Record> = records
        .list(None)
        .iter()
        .map(|e| records.read(e.id).expect("read"))
        .collect();
    out.sort_by_key(|r| r.envelope.id);
    out
}

fn log_len(records: &Records) -> usize {
    records.read_log(0..u64::MAX).len()
}

fn text_of(message: &OwnerMessage) -> String {
    meep_web::i18n::render(message).expect("the message has approved text")
}

fn message_ids(messages: &[OwnerMessage]) -> Vec<MessageId> {
    messages.iter().map(|m| m.id).collect()
}

fn arg<'m>(message: &'m OwnerMessage, name: &str) -> &'m str {
    message
        .args
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.as_str())
        .unwrap_or_else(|| panic!("the message has no value {name}"))
}

fn backup_folder(computer: &mut Computer) -> &Path {
    computer
        .backup
        .folder
        .get_or_insert_with(|| tempfile::tempdir().expect("backup folder"))
        .path()
}

fn made(computer: &Computer) -> &BackupOutcome {
    computer
        .backup
        .made
        .as_ref()
        .expect("a backup was tried")
        .as_ref()
        .expect("the backup was made")
}

fn manifest(computer: &Computer) -> &Manifest {
    computer
        .backup
        .manifest
        .as_ref()
        .expect("a backup's manifest")
}

fn file_bytes(computer: &Computer) -> Vec<u8> {
    let file = computer.backup.file.as_ref().expect("a backup file");
    std::fs::read(file).expect("the backup file")
}

fn preview_of(records: &Records, file: &Path, installed: &[&str]) -> Result<Preview, Error> {
    let mut source = File::open(file).expect("the backup file");
    with_installed(installed, |fragments| {
        records.read_live(|live| restore_preview(live, &mut source, fragments))
    })
}

fn prepare_from<'k>(
    records: Records,
    keys: &'k InMemoryKeyStore,
    source: &mut dyn ArchiveSource,
    pin: &PreviewPin,
    confirm: ReplaceConfirmation,
) -> Result<Prepared<'k>, RestoreRefusal> {
    with_installed(&BOTH, |fragments| {
        let mut import = StreamingImport::new(source, fragments);
        restore_prepare(
            records,
            keys,
            &mut import,
            pin,
            confirm,
            Arc::new(clock()),
            &Plenty,
        )
    })
}

/// How the owner answers "Replace everything".
#[derive(Clone)]
enum Answer {
    NotAsked,
    Typed(String),
    TypedTwice,
}

fn confirmation(answer: &Answer, pin: &PreviewPin) -> ReplaceConfirmation {
    match answer {
        Answer::NotAsked => ReplaceConfirmation::NotNeeded,
        Answer::Typed(text) => ReplaceConfirmation::Typed(text.clone()),
        Answer::TypedTwice => {
            ReplaceConfirmation::typed_twice(REPLACE_EVERYTHING, REPLACE_EVERYTHING, pin)
                .expect("the exact words, twice")
        }
    }
}

/// A restore of the backup in `file` into the store `records` holds, through every step a program
/// takes: the preview, prepare, the new key shown and typed back as shown, commit.
fn restore(
    records: Records,
    keys: &InMemoryKeyStore,
    file: &Path,
    answer: &Answer,
    stops_halfway: bool,
) -> Attempt {
    let preview = preview_of(&records, file, &BOTH).expect("a preview");
    let warning = preview.rescue.as_ref().map(|report| report.message());
    let needs = preview.needs_replace_everything;
    let pin = preview.pin.expect("a backup that is ready to restore");
    let confirm = confirmation(answer, &pin);
    let source = File::open(file).expect("the backup file");
    let prepared = if stops_halfway {
        prepare_from(records, keys, &mut StopsHalfway::new(source), &pin, confirm)
    } else {
        let mut source = source;
        prepare_from(records, keys, &mut source, &pin, confirm)
    };
    let result = match prepared {
        Err(refusal) => refused(refusal),
        Ok(prepared) => {
            let new_key = (*prepared.recovery_key().printed()).clone();
            let rescue = prepared.rescue().cloned();
            let confirmed = prepared
                .confirm_recovery_key(&new_key)
                .expect("the key as shown");
            match restore_commit(prepared, confirmed) {
                Err(refusal) => refused(refusal),
                Ok(restored) => {
                    let message = restored.message();
                    let open = restored.open.expect("the restored store opens");
                    Outcome::Restored {
                        records: open_records(open),
                        message,
                        new_key,
                        rescue,
                    }
                }
            }
        }
    };
    Attempt {
        needs_replace_everything: needs,
        preview_warning: warning,
        result,
    }
}

fn refused(refusal: RestoreRefusal) -> Outcome {
    let message = refusal.message();
    let RestoreRefusal {
        reason, reopened, ..
    } = refusal;
    let records = reopened.and_then(Result::ok).map(open_records);
    Outcome::Refused {
        reason,
        message,
        records,
    }
}

fn restored(computer: &Computer) -> (&Records, &OwnerMessage, &str) {
    match &computer.backup.attempt.as_ref().expect("a restore").result {
        Outcome::Restored {
            records,
            message,
            new_key,
            ..
        } => (records, message, new_key.as_str()),
        Outcome::Refused { reason, .. } => panic!("the restore was refused: {reason:?}"),
    }
}

fn refusal_of(computer: &Computer) -> (&Error, Option<&OwnerMessage>, Option<&Records>) {
    match &computer.backup.attempt.as_ref().expect("a restore").result {
        Outcome::Refused {
            reason,
            message,
            records,
        } => (reason, message.as_ref(), records.as_ref()),
        Outcome::Restored { .. } => panic!("the restore went ahead"),
    }
}

/// The running store: the one the scenario started, or the one a restore attempt left running, which
/// is the restored store or the live store opened again.
fn take_running_store(computer: &mut Computer) -> Records {
    if let Some(records) = computer.records.take() {
        return records;
    }
    match computer
        .backup
        .attempt
        .take()
        .expect("a running store")
        .result
    {
        Outcome::Refused { records, .. } => records.expect("the store was opened again"),
        Outcome::Restored { records, .. } => records,
    }
}

/// Write a backup of the store and read its manifest back from the file.
fn make_backup(computer: &mut Computer) {
    let folder = backup_folder(computer).to_path_buf();
    let (result, before) = {
        let records = computer.records();
        let before = all(records);
        let snapshot = records.snapshot().expect("snapshot");
        let result = with_installed(&BOTH, |fragments| {
            write_backup(&snapshot, fragments, records, &clock(), &folder)
        });
        (result, before)
    };
    computer.backup.source_records = before;
    remember(computer, result);
    computer.backup.log_before = log_len(computer.records());
}

fn remember(computer: &mut Computer, result: Result<BackupOutcome, Error>) {
    if let Ok(outcome) = &result {
        let file = backup_folder(computer).join(&outcome.file_name);
        let bytes = std::fs::read(&file).expect("the backup file");
        computer.backup.manifest = Some(read_archive_manifest(&bytes).expect("a manifest"));
        computer.backup.file = Some(file);
    }
    computer.backup.made = Some(result);
}

// Given

#[given(expr = "{int} notes and {int} tasks saved by two features")]
fn saved_by_two_features(computer: &mut Computer, notes: usize, tasks: usize) {
    computer.start_with_records();
    register(computer.records());
    for i in 0..notes {
        save(
            computer.records(),
            SAMPLE_NOTES,
            &format!("synthetic note {i}"),
        );
    }
    for i in 0..tasks {
        save(
            computer.records(),
            SAMPLE_TASKS,
            &format!("synthetic task {i}"),
        );
    }
    computer.backup.saved = notes + tasks;
}

#[given("the owner has made an owner backup")]
fn owner_has_made_a_backup(computer: &mut Computer) {
    make_backup(computer);
    made(computer);
}

#[given("a note is saved after the backup")]
fn note_saved_after(computer: &mut Computer) {
    save(computer.records(), SAMPLE_NOTES, "synthetic later note");
}

#[given("an empty store on another computer")]
fn an_empty_store(computer: &mut Computer) {
    computer.backup.target = Some(Target::new());
}

#[given(
    "an owner backup in which a record is at an invalid address and another has content its feature refuses"
)]
fn a_backup_that_breaks_rules(computer: &mut Computer) {
    let folder = backup_folder(computer).to_path_buf();
    let records = computer.records();
    let snapshot = records.snapshot().expect("snapshot");
    let (breaking, tasks) = (Breaking(SampleFragment::notes()), SampleFragment::tasks());
    let fragments: [&dyn BackupFragment; 2] = [&breaking, &tasks];
    let bytes = meep_backup::build_archive(&snapshot, &fragments, "Synthetic read-me.\n")
        .expect("an archive that breaks the rules");
    drop(snapshot);
    let file = folder.join("crafted-backup.zip");
    std::fs::write(&file, bytes).expect("write the crafted backup");
    computer.backup.file = Some(file);
    computer.backup.source_records = all(computer.records());
    computer.backup.log_before = log_len(computer.records());
}

#[given("an owner backup made by a feature whose data is of a newer major version")]
fn a_newer_fragment_backup(computer: &mut Computer) {
    let folder = backup_folder(computer).to_path_buf();
    let records = computer.records();
    let snapshot = records.snapshot().expect("snapshot");
    let newer = SampleFragment::notes().with_version(FormatVersion::new(99, 0));
    let tasks = SampleFragment::tasks();
    let fragments: [&dyn BackupFragment; 2] = [&newer, &tasks];
    let bytes = meep_backup::build_archive(&snapshot, &fragments, "Synthetic read-me.\n")
        .expect("an archive");
    drop(snapshot);
    let file = folder.join("newer-backup.zip");
    std::fs::write(&file, bytes).expect("write the newer backup");
    computer.backup.file = Some(file);
    computer.backup.source_records = all(computer.records());
    computer.backup.log_before = log_len(computer.records());
}

// When

#[when("the owner makes an owner backup")]
fn owner_makes_a_backup(computer: &mut Computer) {
    make_backup(computer);
}

#[when("the backup is restored into an empty store")]
fn restored_into_empty(computer: &mut Computer) {
    let file = computer.backup.file.clone().expect("a backup file");
    let target = computer.backup.target.get_or_insert_with(Target::new);
    let records = target.records.take().expect("the empty store");
    let attempt = restore(records, &target.keys, &file, &Answer::NotAsked, false);
    computer.backup.attempt = Some(attempt);
}

#[when(expr = "the owner tries to restore the backup into this store answering {string}")]
fn restore_in_place_answering(computer: &mut Computer, typed: String) {
    restore_in_place(computer, &Answer::Typed(typed), false);
}

#[when("the owner restores the backup into this store answering \"Replace everything\"")]
fn restore_in_place_replacing(computer: &mut Computer) {
    restore_in_place(
        computer,
        &Answer::Typed(REPLACE_EVERYTHING.to_string()),
        false,
    );
}

#[when("the owner confirms the restore and the backup file stops being readable partway")]
fn restore_that_stops_halfway(computer: &mut Computer) {
    restore_in_place(
        computer,
        &Answer::Typed(REPLACE_EVERYTHING.to_string()),
        true,
    );
}

fn restore_in_place(computer: &mut Computer, answer: &Answer, stops_halfway: bool) {
    let file = computer.backup.file.clone().expect("a backup file");
    let records = take_running_store(computer);
    computer.backup.records_before = all(&records);
    computer.backup.log_before = log_len(&records);
    let attempt = restore(records, &computer.keys, &file, answer, stops_halfway);
    computer.backup.attempt = Some(attempt);
}

#[when("the owner previews restoring that backup into this store")]
fn preview_in_place(computer: &mut Computer) {
    let file = computer.backup.file.clone().expect("a backup file");
    computer.backup.preview = Some(preview_of(computer.records(), &file, &BOTH));
}

#[when("the owner previews restoring it where only the notes feature is installed")]
fn preview_without_tasks(computer: &mut Computer) {
    let file = computer.backup.file.clone().expect("a backup file");
    computer.backup.preview = Some(preview_of(computer.records(), &file, &[NOTES_ID]));
}

#[when("a record is saved while the owner's backup is being made")]
fn save_during_backup(computer: &mut Computer) {
    let folder = backup_folder(computer).to_path_buf();
    let (result, before, meanwhile) = {
        let records = computer.records();
        let before = all(records);
        // The backup's view of the store is fixed when it starts; the save comes after that and before
        // the backup finishes.
        let snapshot = records.snapshot().expect("snapshot");
        let meanwhile = save(
            records,
            SAMPLE_NOTES,
            "synthetic note saved during the backup",
        );
        let result = with_installed(&BOTH, |fragments| {
            write_backup(&snapshot, fragments, records, &clock(), &folder)
        });
        (result, before, meanwhile)
    };
    computer.backup.source_records = before;
    computer.backup.saved_meanwhile = Some(meanwhile);
    remember(computer, result);
}

#[when(expr = "the owner makes an owner backup into {word}")]
fn backup_into_unusable(computer: &mut Computer, place: String) {
    let base = tempfile::tempdir().expect("temporary folder");
    let target = match place.as_str() {
        "a-folder-that-does-not-exist" => base.path().join("no").join("such").join("folder"),
        "a-path-that-is-a-file" => {
            let path = base.path().join("not-a-folder");
            std::fs::write(&path, b"synthetic file").expect("a file");
            path
        }
        other => panic!("no place {other}"),
    };
    let records = computer.records();
    let snapshot = records.snapshot().expect("snapshot");
    let result = with_installed(&BOTH, |fragments| {
        write_backup(&snapshot, fragments, records, &clock(), &target)
    });
    drop(snapshot);
    computer.backup.failed = result.err();
    // Nothing of a backup may be beside it: the base folder holds at most the file.
    let names: Vec<String> = std::fs::read_dir(base.path())
        .expect("the base folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    let expected: &[&str] = if place == "a-path-that-is-a-file" {
        &["not-a-folder"]
    } else {
        &[]
    };
    assert_eq!(names, expected, "nothing that looks like a backup was left");
    computer.backup.folder = Some(base);
}

// Then: the backup file

#[then("the backup file holds 5 records, 3 from the notes feature and 2 from the tasks feature")]
fn backup_holds_every_record(computer: &mut Computer) {
    let manifest = manifest(computer);
    assert_eq!(manifest.kind, Kind::OwnerBackup);
    let counts: Vec<(&str, u64)> = manifest
        .features
        .iter()
        .map(|f| (f.fragment_id.as_str(), f.record_count))
        .collect();
    assert_eq!(counts, [(NOTES_ID, 3), (TASKS_ID, 2)]);
    assert_eq!(made(computer).record_count, 5);
    assert_eq!(
        made(computer).record_count,
        u64::try_from(computer.backup.saved).unwrap()
    );
}

#[then(
    "it holds each feature's data and schema, the store's data and both schemas in standard formats"
)]
fn backup_holds_every_part(computer: &mut Computer) {
    let paths: Vec<&str> = manifest(computer)
        .files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    for wanted in [
        "READ-ME-FIRST.txt",
        "data/store.json",
        "data/sample-notes.json",
        "data/sample-tasks.json",
        "schema/manifest.schema.json",
        "schema/store.schema.json",
        "schema/sample-notes.schema.json",
        "schema/sample-tasks.schema.json",
    ] {
        assert!(paths.contains(&wanted), "{wanted} is in {paths:?}");
    }
}

#[then("it can be read with no key and no Meep running")]
fn backup_reads_without_keys(computer: &mut Computer) {
    // The file is read from disk and checked against its manifest by the reader's own check, which is
    // given no key and no store.
    let file = computer.backup.file.clone().expect("a backup file");
    let verified = with_installed(&BOTH, |fragments| verify::verify_file(&file, fragments));
    assert_eq!(verified.expect("the file verifies"), *manifest(computer));
}

#[then(expr = "the first thing the owner is told is {string}")]
fn first_message_is(computer: &mut Computer, id: String) {
    let first = made(computer).messages.first().expect("a message");
    assert_eq!(first.id.as_str(), id);
}

#[then(
    "that message says anyone who has the file can read it and suggests keeping it somewhere safe"
)]
fn warning_text(computer: &mut Computer) {
    let text = text_of(made(computer).messages.first().expect("a message"));
    assert!(text.contains("not encrypted"), "{text}");
    assert!(
        text.contains("Anyone who has the file can read everything in it"),
        "{text}"
    );
    assert!(text.contains("Keep it somewhere safe"), "{text}");
}

#[then(
    "the file is a plain zip that starts with the zip signature and names its parts in the clear"
)]
fn file_is_plain_zip(computer: &mut Computer) {
    let bytes = file_bytes(computer);
    assert!(bytes.starts_with(ZIP_SIGNATURE));
    for name in [
        "READ-ME-FIRST.txt",
        "manifest.json",
        "data/sample-notes.json",
    ] {
        assert!(
            bytes.windows(name.len()).any(|w| w == name.as_bytes()),
            "{name} is named in the file"
        );
    }
}

#[then("the backup is one zip file named for its moment, with a format version")]
fn one_zip_with_a_version(computer: &mut Computer) {
    let name = made(computer).file_name.clone();
    assert!(
        name.starts_with("meep-backup-") && name.ends_with(".zip"),
        "{name}"
    );
    let folder = backup_folder(computer).to_path_buf();
    let files = std::fs::read_dir(folder).expect("folder").count();
    assert_eq!(files, 1, "one file, and no partial one");
    assert!(file_bytes(computer).starts_with(ZIP_SIGNATURE));
    let version = &manifest(computer).format_version;
    assert_eq!(*version, FORMAT_VERSION.to_string());
    assert!(
        FormatVersion::parse(version).is_some(),
        "major.minor: {version}"
    );
}

#[then("it holds the read-me, the manifest, the data and the schemas")]
fn holds_the_four_kinds_of_part(computer: &mut Computer) {
    let paths: Vec<&str> = manifest(computer)
        .files
        .iter()
        .map(|f| f.path.as_str())
        .collect();
    assert!(paths.contains(&"READ-ME-FIRST.txt"));
    assert!(paths.iter().any(|p| p.starts_with("data/")));
    assert!(paths.iter().any(|p| p.starts_with("schema/")));
    // The manifest lists every other part and not itself; it is read back from the file.
    assert!(!paths.contains(&"manifest.json"));
    assert!(!manifest(computer).account_id.is_empty());
}

#[then("the read-me in the file is the one that explains the backup on its own")]
fn readme_is_complete(computer: &mut Computer) {
    let manifest = manifest(computer);
    let as_of = parse_rfc3339(&manifest.as_of).expect("as-of");
    let covers = time_text::read_me(as_of, clock().offset_at(as_of));
    let sections: Vec<String> = with_installed(&BOTH, |fragments| {
        fragments.iter().map(|f| f.readme_section()).collect()
    });
    let text = readme::render_owner(&manifest.format_version, &covers, &sections).expect("read-me");
    // The file's own read-me has the size of this text (the file's parts are compressed; the acceptance
    // crate has no zip reader).
    let entry = manifest
        .files
        .iter()
        .find(|f| f.path == "READ-ME-FIRST.txt")
        .expect("read-me entry");
    assert_eq!(entry.size, u64::try_from(text.len()).unwrap());
    let version_line = format!("Format version: {}", manifest.format_version);
    for (part, words) in [
        ("what Meep is", "What Meep is"),
        ("what each part holds", "What is in this file"),
        ("how fields map to the standard formats", "standard formats"),
        ("how to restore", "put this backup back into Meep"),
        ("that it is not encrypted", "This file is not encrypted"),
        ("the format version", version_line.as_str()),
    ] {
        assert!(text.contains(words), "the read-me says {part}: {words}");
    }
    for section in &sections {
        assert!(
            text.contains(section.as_str()),
            "each feature's own section is in it"
        );
    }
}

// Then: restoring

#[then("every record is back exactly as it was")]
fn every_record_is_back(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    assert_eq!(
        all(records),
        computer.backup.source_records,
        "ids, address, provenance, times, content"
    );
    assert_eq!(all(records).len(), computer.backup.saved);
}

#[then("exporting each feature's data again gives what the first store gave")]
fn exporting_again_is_equal(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    let again = records.snapshot().expect("snapshot of the restored store");
    let first = computer
        .records()
        .snapshot()
        .expect("snapshot of the first store");
    with_installed(&BOTH, |fragments| {
        for fragment in fragments {
            assert_eq!(
                fragment.export(&again).expect("export"),
                fragment.export(&first).expect("export"),
                "{}",
                fragment.fragment_id()
            );
        }
    });
    assert_eq!(again.account_id(), first.account_id());
}

#[then(expr = "Meep warns {string} and nothing is changed")]
fn warns_and_changes_nothing(computer: &mut Computer, id: String) {
    let attempt = computer.backup.attempt.as_ref().expect("a restore");
    assert!(
        attempt.needs_replace_everything,
        "the preview says the store holds data"
    );
    let (reason, message, records) = refusal_of(computer);
    let message = message.expect("a message");
    assert_eq!(message.id.as_str(), id);
    assert_eq!(*reason, Error::RestoreNeedsReplaceEverything);
    let text = text_of(message);
    assert!(text.contains("Replace everything"), "{text}");
    let records = records.expect("the store was opened again");
    assert_eq!(all(records), computer.backup.records_before);
    assert_eq!(
        log_len(records),
        computer.backup.log_before,
        "no entry was added"
    );
}

#[then("the store holds the backup's 5 records and not the later note")]
fn store_holds_the_backups_records(computer: &mut Computer) {
    let (records, message, _) = restored(computer);
    let now = all(records);
    assert_eq!(now.len(), 5);
    let held: Vec<_> = now.iter().map(|r| &r.envelope.id).collect();
    for r in &computer.backup.source_records {
        assert!(held.contains(&&r.envelope.id));
    }
    assert!(
        message.id == MessageId::RestoreReplaced
            || message.id == MessageId::RestoreReplacedUnverified
    );
}

#[then("the restore is refused and the store holds exactly what it held before")]
fn refused_and_unchanged(computer: &mut Computer) {
    let (reason, _, records) = refusal_of(computer);
    assert_eq!(*reason, Error::BackupUnreadable);
    let records = records.expect("the store was opened again");
    assert_eq!(all(records), computer.backup.records_before);
    assert_eq!(log_len(records), computer.backup.log_before);
    // No folder or file of the restore stays beside the store.
    let names: Vec<String> = std::fs::read_dir(computer.dir())
        .expect("store folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("restore.") || n.starts_with("store.restore.") || n == "safety")
        .collect();
    assert!(names.is_empty(), "left by the restore: {names:?}");
}

#[then("Meep says plainly that nothing was changed")]
fn says_nothing_was_changed(computer: &mut Computer) {
    let (_, message, _) = refusal_of(computer);
    let text = text_of(message.expect("a message"));
    assert!(text.contains("Nothing was changed"), "{text}");
}

#[then(expr = "the preview refuses the backup whole and the message lists {int} problems")]
fn preview_refuses_and_lists(computer: &mut Computer, count: u64) {
    let preview = computer
        .backup
        .preview
        .as_ref()
        .expect("a preview")
        .as_ref()
        .expect("a preview");
    let Checked::Refused(report) = &preview.checked else {
        panic!("the backup was not refused")
    };
    assert!(
        preview.pin.is_none(),
        "a refused backup can never be restored"
    );
    assert_eq!(report.total(), count);
    let message = report.message();
    assert_eq!(message.id, MessageId::RestoreRefused);
    let text = text_of(&message);
    assert!(text.contains("nothing was changed"), "{text}");
    for record in ["records[0]", "records[1]"] {
        assert!(text.contains(record), "the message names {record}: {text}");
    }
}

#[then("nothing in the store has changed")]
fn store_unchanged(computer: &mut Computer) {
    assert_eq!(all(computer.records()), computer.backup.source_records);
    assert_eq!(log_len(computer.records()), computer.backup.log_before);
}

#[then(
    expr = "the preview refuses the backup naming the fragment {string} as one this Meep cannot read"
)]
fn preview_names_the_fragment(computer: &mut Computer, id: String) {
    let preview = computer
        .backup
        .preview
        .as_ref()
        .expect("a preview")
        .as_ref()
        .expect("a preview");
    let Checked::Refused(report) = &preview.checked else {
        panic!("the backup was not refused")
    };
    let named = report.groups.iter().any(|(fragment, problems)| {
        *fragment == id && problems.iter().any(|p| p.rule_id == UNKNOWN_FRAGMENT)
    });
    assert!(named, "{id} is named: {report:?}");
    assert!(text_of(&report.message()).contains(id.as_str()));
}

#[then("the preview refuses it as made by a newer version of Meep and guesses nothing")]
fn preview_says_newer(computer: &mut Computer) {
    let error = computer
        .backup
        .preview
        .as_ref()
        .expect("a preview")
        .as_ref()
        .expect_err("refused");
    assert_eq!(*error, Error::BackupTooNew);
    let message = error.message().expect("a message");
    assert_eq!(message.id, MessageId::RestoreVersionTooNew);
    let text = text_of(&message);
    assert!(
        text.contains("newer version of Meep") && text.contains("Nothing was changed"),
        "{text}"
    );
}

#[then("the restored store uses the account ID of the backup")]
fn restored_account(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    let account = records
        .snapshot()
        .expect("snapshot")
        .account_id()
        .to_string();
    assert_eq!(account, manifest(computer).account_id);
    let target = computer.backup.target.as_ref().expect("the empty store");
    assert_ne!(
        account, target.first_account,
        "it is not the account the empty store had"
    );
}

#[then("a new recovery key was shown, different from the old ones")]
fn a_new_key_was_shown(computer: &mut Computer) {
    let (_, _, new_key) = restored(computer);
    let new = RecoveryKey::parse(new_key).expect("a recovery key");
    let target = computer.backup.target.as_ref().expect("the empty store");
    assert!(new.printed().as_str() != target.first_key.printed().as_str());
    let source = computer.recovery_key.as_ref().expect("the first run's key");
    assert!(new.printed().as_str() != source.printed().as_str());
}

#[then("neither old recovery key opens the restored store but the new one does")]
fn old_keys_fail_new_key_opens(computer: &mut Computer) {
    let new_key = restored(computer).2.to_string();
    let source_key = computer.recovery_key.take().expect("the first run's key");
    // The restored store is closed first: it holds the store's lock.
    computer.backup.attempt = None;
    let target = computer.backup.target.as_ref().expect("the empty store");
    // A computer with no keychain entry for the store opens it only with a recovery key.
    let fresh = InMemoryKeyStore::new();
    for old in [&source_key, &target.first_key] {
        let result = startup::start(&target.dir, &fresh, Recovery::Key(old), &clock());
        assert!(
            matches!(result, Err(Refusal::WrongKey)),
            "an old key opened the restored store"
        );
    }
    let new = RecoveryKey::parse(&new_key).expect("the new key as shown");
    let opened = startup::start(&target.dir, &fresh, Recovery::Key(&new), &clock());
    assert!(
        matches!(opened, Ok(Started::Recovered { .. })),
        "the new key opens it"
    );
    drop(opened);
    computer.recovery_key = Some(source_key);
}

#[then("Meep tells the owner plainly that the old recovery key does not open the restored data")]
fn old_key_told(computer: &mut Computer) {
    // The message that shows the new key (contracts/owner-messages.md) says it; the restore's own
    // outcome names the safety copy the old key still opens.
    let shown = OwnerMessage {
        id: MessageId::RestoreNewRecoveryKey,
        args: Vec::new(),
    };
    let text = text_of(&shown);
    assert!(
        text.contains("your old recovery key does not open the restored data"),
        "{text}"
    );
    assert!(text.contains("shown only once"), "{text}");
    let (_, message, _) = restored(computer);
    assert!(
        message.id == MessageId::RestoreReplaced
            || message.id == MessageId::RestoreReplacedUnverified
    );
}

// Then: backing up while the store is used, and after

#[then("the save went through normally")]
fn save_went_through(computer: &mut Computer) {
    let saved = computer
        .backup
        .saved_meanwhile
        .clone()
        .expect("a record saved meanwhile");
    let read = computer
        .records()
        .read(saved.envelope.id)
        .expect("the record reads");
    assert_eq!(read, saved);
    assert_eq!(
        all(computer.records()).len(),
        computer.backup.source_records.len() + 1
    );
}

#[then("the backup shows the store as it was when the backup started and says so")]
fn backup_is_as_of_its_start(computer: &mut Computer) {
    let manifest = manifest(computer);
    let counts: u64 = manifest.features.iter().map(|f| f.record_count).sum();
    assert_eq!(
        counts,
        u64::try_from(computer.backup.source_records.len()).unwrap(),
        "the record saved meanwhile is not in it"
    );
    let as_of = parse_rfc3339(&manifest.as_of).expect("as-of");
    assert_eq!(made(computer).as_of, as_of);
    // On screen: the backup-made message gives the time; in the read-me: its size is the text's.
    let on_screen = time_text::on_screen(as_of, clock().offset_at(as_of));
    let told = made(computer)
        .messages
        .iter()
        .find(|m| m.id == MessageId::BackupMade)
        .expect("backup-made");
    assert_eq!(arg(told, "time"), on_screen);
    let covers = time_text::read_me(as_of, clock().offset_at(as_of));
    let sections: Vec<String> =
        with_installed(&BOTH, |f| f.iter().map(|x| x.readme_section()).collect());
    let text = readme::render_owner(&manifest.format_version, &covers, &sections).expect("read-me");
    assert!(text.contains(&format!("Covers changes up to: {covers}")));
    let entry = manifest
        .files
        .iter()
        .find(|f| f.path == "READ-ME-FIRST.txt")
        .expect("read-me");
    assert_eq!(entry.size, u64::try_from(text.len()).unwrap());
}

#[then(
    "Meep says the changes made after the backup's moment are not in it and offers to make another"
)]
fn changes_after_told(computer: &mut Computer) {
    let messages = &made(computer).messages;
    let moment = arg(
        messages
            .iter()
            .find(|m| m.id == MessageId::BackupMade)
            .expect("backup-made"),
        "time",
    );
    let after = messages
        .iter()
        .find(|m| m.id == MessageId::BackupChangesAfter)
        .expect("backup-changes-after");
    assert_eq!(arg(after, "time"), moment);
    assert!(text_of(after).contains("aren't in this backup."));
    let another = messages
        .iter()
        .find(|m| m.id == MessageId::BackupMakeAnother)
        .expect("backup-make-another");
    assert!(text_of(another).contains("Make another backup"));
}

#[then("a backup made after that says nothing of later changes")]
fn later_backup_is_clean(computer: &mut Computer) {
    make_backup(computer);
    let ids = message_ids(&made(computer).messages);
    assert!(!ids.contains(&MessageId::BackupChangesAfter), "{ids:?}");
    assert!(!ids.contains(&MessageId::BackupMakeAnother), "{ids:?}");
}

#[then("the backup failed plainly and no file looks like a complete backup")]
fn backup_failed_plainly(computer: &mut Computer) {
    let error = computer.backup.failed.as_ref().expect("the backup failed");
    let message = error.message().expect("a message");
    assert_eq!(message.id, MessageId::BackupFailed);
    let text = text_of(&message);
    assert!(
        text.contains("did not finish") && text.contains("no backup file was made"),
        "{text}"
    );
}

#[then("Settings would say that no backup has been made")]
fn no_backup_yet(computer: &mut Computer) {
    let message = last_backup_message(computer.records(), &clock()).expect("a message");
    assert_eq!(message.id, MessageId::LastSuccessfulBackupNone);
    assert!(text_of(&message).contains("You have not made a backup yet."));
}

#[then("Settings would say when the last successful backup was made")]
fn last_backup_is_shown(computer: &mut Computer) {
    let message = last_backup_message(computer.records(), &clock()).expect("a message");
    assert_eq!(message.id, MessageId::LastSuccessfulBackup);
    let as_of = made(computer).as_of;
    let shown = time_text::on_screen(as_of, clock().offset_at(as_of));
    assert_eq!(arg(&message, "time"), shown);
    assert!(text_of(&message).contains("Last successful backup:"));
}

// Damaged stores (damaged_store.feature)

#[when("the owner opens the damaged store for viewing")]
fn open_damaged_store(computer: &mut Computer) {
    assert!(
        computer.records.is_none() && computer.running.is_none(),
        "Meep has stopped"
    );
    computer.backup.originals = files_but_the_lock(&computer.dir());
    let FolderOutcome::Locked(folder) = startup::try_lock(&computer.dir()).expect("lock") else {
        panic!("the store is held")
    };
    match view_fixture(folder, Unlock::Keychain(&computer.keys), |_| Vec::new()) {
        Ok(View::Damaged(session)) => computer.backup.session = Some(session),
        Ok(View::Healthy) => panic!("the store was healthy"),
        Ok(View::Unreadable(_)) => panic!("the store could not be read at all"),
        Err(refusal) => panic!("the store was refused: {refusal:?}"),
    }
}

fn session(computer: &Computer) -> &Session {
    computer
        .backup
        .session
        .as_ref()
        .expect("a damaged store open for viewing")
}

#[then("the owner is warned that Meep opened what it could and that changes cannot be made")]
fn warned_read_only(computer: &mut Computer) {
    let messages = session(computer).messages();
    assert!(!messages.is_empty(), "a warning is shown");
    let ids = message_ids(&messages);
    assert!(
        ids.contains(&MessageId::StoreDamagedReadonlyInterim)
            || ids.contains(&MessageId::StoreDamagedReadonly)
            || ids.contains(&MessageId::HistoryDoesNotVerify),
        "{ids:?}"
    );
}

#[then("every change is refused as read-only")]
fn every_change_refused(computer: &mut Computer) {
    let session = session(computer);
    let saved = session.save(
        SAMPLE_NOTES,
        b"synthetic".to_vec(),
        Provenance::Entered,
        Vec::new(),
    );
    assert_eq!(saved.err(), Some(Error::StoreReadOnly));
    let id = session
        .list(None)
        .expect("list")
        .first()
        .expect("a record reads")
        .id;
    assert_eq!(session.delete(id, Vec::new()), Err(Error::StoreReadOnly));
}

#[when("the damaged store is closed")]
fn close_damaged_store(computer: &mut Computer) {
    let session = computer
        .backup
        .session
        .take()
        .expect("a damaged store open for viewing");
    (*session)
        .close()
        .expect("the working copy is removed and the original checked");
}

#[then("the store's files are byte for byte what they were before it was opened")]
fn originals_unchanged(computer: &mut Computer) {
    assert_eq!(
        files_but_the_lock(&computer.dir()),
        computer.backup.originals
    );
    let left: Vec<_> = std::fs::read_dir(computer.dir())
        .expect("store folder")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_dir())
        .collect();
    assert!(left.is_empty(), "no working copy remains: {left:?}");
}

#[when("the owner makes a rescue backup")]
fn make_rescue_backup(computer: &mut Computer) {
    let folder = backup_folder(computer).to_path_buf();
    let session = computer
        .backup
        .session
        .take()
        .expect("a damaged store open for viewing");
    let outcome = {
        let source = session
            .rescue_source(&clock())
            .expect("what can be rescued");
        with_installed(&BOTH, |fragments| {
            write_rescue(&source, fragments, &clock(), &folder)
        })
        .expect("the rescue backup")
    };
    let readable = session.list(None).expect("list").len();
    (*session)
        .close()
        .expect("the working copy is removed and the original checked");
    let RescueOutcome::Made(rescued) = outcome else {
        panic!("a new rescue backup was made")
    };
    let file = folder.join(&rescued.file_name);
    let bytes = std::fs::read(&file).expect("the rescue backup file");
    computer.backup.manifest = Some(read_archive_manifest(&bytes).expect("a manifest"));
    computer.backup.file = Some(file);
    computer.backup.rescued = Some((rescued, readable));
}

fn rescued(computer: &Computer) -> &(meep_backup::Rescued, usize) {
    computer.backup.rescued.as_ref().expect("a rescue backup")
}

#[then("the rescue backup is labeled as coming from a damaged store")]
fn rescue_is_labeled(computer: &mut Computer) {
    let manifest = manifest(computer);
    assert_eq!(manifest.kind, Kind::RescueBackup);
    let rescue = manifest.rescue.as_ref().expect("the rescue section");
    assert_eq!(
        rescue.warning.message_id,
        MessageId::RestoreRescueWarning.as_str()
    );
    let messages = &rescued(computer).0.messages;
    assert!(message_ids(messages).contains(&MessageId::RescueBackupMade));
}

#[then(expr = "the rescue backup holds all {int} records")]
fn rescue_holds_all(computer: &mut Computer, count: u64) {
    let manifest = manifest(computer);
    let held: u64 = manifest.features.iter().map(|f| f.record_count).sum();
    assert_eq!(held, count);
    assert_eq!(
        manifest.rescue.as_ref().expect("rescue").record_count,
        count
    );
    assert_eq!(rescued(computer).0.record_count, count);
}

#[then("the rescue backup holds every record that could be read and lists what could not")]
fn rescue_holds_the_readable(computer: &mut Computer) {
    let manifest = manifest(computer);
    let rescue = manifest.rescue.as_ref().expect("the rescue section");
    let held: u64 = manifest.features.iter().map(|f| f.record_count).sum();
    let (made, readable) = rescued(computer);
    assert_eq!(
        held,
        u64::try_from(*readable).unwrap(),
        "every record that read is in it"
    );
    assert_eq!(held, made.record_count);
    let saved = u64::try_from(computer.backup.saved).unwrap();
    assert!(held <= saved);
    if held < saved {
        assert!(!rescue.left_out.is_empty(), "what is not in it is listed");
    }
}

#[then("the rescue backup's own part lists what it left out, for the read-me to repeat")]
fn rescue_lists_left_out(computer: &mut Computer) {
    let manifest = manifest(computer);
    assert!(manifest.rescue.is_some());
    let paths: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    assert!(paths.contains(&"READ-ME-FIRST.txt"));
    assert!(
        paths.contains(&"unverified-history/change-log.json"),
        "the old history is an unverified archive"
    );
    // The fixed text of the rescue block that the read-me carries.
    assert!(readme::TEMPLATE.contains("What could not be read"));
    assert!(readme::TEMPLATE.contains("unverified archive"));
}

#[when("the rescue backup is restored into an empty store")]
fn rescue_restored_into_empty(computer: &mut Computer) {
    restored_into_empty(computer);
}

#[when("the owner previews the rescue backup in an empty store")]
fn preview_rescue_in_empty(computer: &mut Computer) {
    let file = computer.backup.file.clone().expect("a backup file");
    let target = computer.backup.target.get_or_insert_with(Target::new);
    let records = target.records.as_ref().expect("the empty store");
    computer.backup.preview = Some(preview_of(records, &file, &BOTH));
}

#[then(
    "the preview says it is a rescue backup from a damaged store and lists what could not be read"
)]
fn preview_repeats_warning(computer: &mut Computer) {
    let preview = computer
        .backup
        .preview
        .as_ref()
        .expect("a preview")
        .as_ref()
        .expect("a preview");
    assert_eq!(preview.checked, Checked::Ready);
    let report = preview
        .rescue
        .as_ref()
        .expect("a rescue backup is known as one");
    let message = report.message();
    assert_eq!(message.id, MessageId::RestoreRescueWarning);
    let text = text_of(&message);
    assert!(
        text.contains("rescue backup from a damaged store"),
        "{text}"
    );
    assert!(text.contains("It does not include:"), "{text}");
    assert!(text.contains("unverified archive"), "{text}");
}

#[then("the restore repeats the same warning before and after the key is typed back")]
fn restore_repeats_warning(computer: &mut Computer) {
    let attempt = computer.backup.attempt.as_ref().expect("a restore");
    let Outcome::Restored { rescue, .. } = &attempt.result else {
        panic!("the restore was refused")
    };
    let notice = rescue.as_ref().expect("the notice of a rescue backup");
    assert_eq!(notice.warning.id, MessageId::RestoreRescueWarning);
    assert_eq!(Some(&notice.warning), attempt.preview_warning.as_ref());
}

#[then("the restored store verifies and holds every record the rescue backup held")]
fn restored_store_verifies(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    assert!(
        records.verify().is_ok(),
        "the restored store's history verifies"
    );
    assert_eq!(
        u64::try_from(all(records).len()).unwrap(),
        rescued(computer).0.record_count
    );
}

#[then(
    "its history starts new with an entry \"restored_from_rescue_backup\" dated the day of the restore"
)]
fn history_starts_new(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    let log = records.read_log(0..u64::MAX);
    let kinds: Vec<&str> = log.iter().map(|e| e.kind.as_str()).collect();
    // The chain opens with the store's own first entry; the restore's entry is the first one after it.
    assert_eq!(kinds.first(), Some(&"store_created"), "{kinds:?}");
    assert_eq!(
        kinds.get(1),
        Some(&"restored_from_rescue_backup"),
        "{kinds:?}"
    );
    assert!(
        log[1]
            .details
            .contains(&DetailValue::Date(clock().now().date())),
        "{:?}",
        log[1].details
    );
    assert!(
        !kinds.contains(&"record_created"),
        "no entry of the old history is in the live one: {kinds:?}"
    );
}

#[then("the old history is kept apart as an unverified archive")]
fn old_history_is_archived(computer: &mut Computer) {
    let (records, _, _) = restored(computer);
    let snapshot = records.snapshot().expect("snapshot");
    let kept = snapshot
        .old_archive(OLD_HISTORY_LIMIT)
        .expect("the archive reads")
        .expect("the old history is kept");
    assert_eq!(kept.archive.imports.len(), 1);
    assert!(!kept.archive.entries.is_empty());
}
