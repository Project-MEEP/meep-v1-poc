//! Message catalog tests (R10, FR-035, FR-042, PLAN-26).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::messages::MessageId;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const CATALOG: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../meep-web/locales/en/foundation.ftl"
);

/// Parse `id = text` lines (every foundation message is a single line).
fn catalog() -> BTreeMap<String, String> {
    fs::read_to_string(CATALOG)
        .expect("catalog file")
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (id, text) = l.split_once(" = ").expect("`id = text` line");
            (id.to_string(), text.to_string())
        })
        .collect()
}

#[test]
fn the_catalog_has_exactly_the_ids_in_the_code() {
    let in_catalog: BTreeSet<String> = catalog().into_keys().collect();
    let in_code: BTreeSet<String> = MessageId::ALL
        .iter()
        .map(|m| m.as_str().to_string())
        .collect();
    assert_eq!(in_catalog, in_code);
}

#[test]
fn message_ids_are_lowercase_hyphenated_and_unique() {
    let mut seen = BTreeSet::new();
    for m in MessageId::ALL {
        let id = m.as_str();
        assert!(
            id.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{id}"
        );
        assert!(seen.insert(id), "duplicate {id}");
    }
    // 42 with `store-first-run-unproven` (no-data-loss review XDL8); 45 with the three history
    // comparison texts (T159, D153); 50 with the five start-up refusals of an interrupted restore
    // (7c2b1; D167 B2 to B4, B6, B10); 52 with the leftover restore folder's two texts (7c2b1 item
    // 5; D170 B9, B10); 53 with the leftover action refused while the store is open (D186); 54 with its failed
    // removal (the desk's ruling on #157); 55 with `restore-backup-unreadable` (D170 B3 a).
    assert_eq!(MessageId::ALL.len(), 55);
}

#[test]
fn the_two_owner_specified_texts_are_exact() {
    let c = catalog();
    assert_eq!(
        c["store-already-open"],
        "Meep may already be open. If it isn't, restart your computer and try again."
    );
    assert_eq!(
        c["backup-changes-after"],
        "Changes you made after { $time } aren't in this backup."
    );
}

#[test]
fn history_and_damage_are_different_messages() {
    let c = catalog();
    assert_ne!(c["history-does-not-verify"], c["store-damaged-readonly"]);
    assert_ne!(
        c["history-does-not-verify"],
        c["store-damaged-readonly-interim"]
    );
}

/// D75-A: until the rescue backup exists (User Story 5), the damaged-store message is the approved
/// text (D29) without its last sentence, which offers that backup.
#[test]
fn the_interim_damage_message_is_the_approved_text_without_the_rescue_offer() {
    let c = catalog();
    let offer = " You can make a rescue backup of what can be read.";
    let full = &c["store-damaged-readonly"];
    assert!(full.ends_with(offer), "{full}");
    assert_eq!(
        c["store-damaged-readonly-interim"],
        full[..full.len() - offer.len()]
    );
}

#[test]
fn no_message_names_an_intruder() {
    for (id, text) in catalog() {
        let lower = text.to_lowercase();
        for word in ["intruder", "hacker", "attacker"] {
            assert!(!lower.contains(word), "{id} mentions {word}");
        }
    }
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("source dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// R10: owner-visible wording lives only in the catalog. A first, partial guard: no foundation
/// source file may repeat a catalog sentence. The full check arrives with the web layer.
#[test]
fn foundation_code_does_not_repeat_catalog_wording() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for krate in ["meep-core", "meep-storage", "meep-backup"] {
        rust_sources(&root.join(krate).join("src"), &mut files);
    }
    assert!(!files.is_empty());
    for (id, text) in catalog() {
        let fragment = text.split("{ $").next().unwrap_or("").trim();
        if fragment.len() < 12 {
            continue;
        }
        for file in &files {
            let source = fs::read_to_string(file).expect("source");
            assert!(
                !source.contains(fragment),
                "{id} wording is repeated in {}",
                file.display()
            );
        }
    }
}

/// Owner-approved wording (2026-11-22). Exact; do not reword.
#[test]
fn the_owner_approved_record_texts_are_exact() {
    let c = catalog();
    assert_eq!(
        c["record-changed"],
        "This item was changed in another window after you opened it, so your change wasn't saved. Copy anything you typed that you want to keep, then reload to see the latest version and try again."
    );
    assert_eq!(
        c["record-not-found"],
        "That item no longer exists. It may have been deleted."
    );
    assert_eq!(
        c["record-deleted"],
        "This item was deleted, and Meep can no longer open it. If you made a backup before it was deleted, it is still in that backup."
    );
    assert_eq!(
        c["internal-error"],
        "Something went wrong inside Meep. If this keeps happening, report this code: { $code }"
    );
}

/// Owner-approved wording (D29, 2026-11-30; T146). Exact; do not reword.
#[test]
fn the_owner_approved_recovery_and_delete_texts_are_exact() {
    let c = catalog();
    assert_eq!(
        c["store-recovered-new-key"],
        "Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key."
    );
    assert_eq!(
        c["store-recovered-key-not-stored"],
        "Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time."
    );
    assert_eq!(
        c["recovery-key-group-mistyped"],
        "Group { $group } of your recovery key has a typing mistake. Check that group and try again."
    );
    assert_eq!(c["recovery-key-id"], "Recovery key ID: { $key_id }");
    assert_eq!(
        c["record-delete-backups-note"],
        "Backups you made before this deletion still contain this item until you delete those backups."
    );
}

/// Owner-approved wording (D38-B, 2026-12-01; T151, T152). Exact; do not reword.
#[test]
fn the_owner_approved_recovery_key_not_valid_text_is_exact() {
    let c = catalog();
    assert_eq!(
        c["recovery-key-not-valid"],
        "That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again."
    );
}

/// Owner-approved wording (D91-B, 2026-12-06; T087, T088) and the approved text it sits beside.
/// Exact; do not reword.
#[test]
fn the_owner_approved_backup_damaged_text_is_exact() {
    let c = catalog();
    assert_eq!(
        c["restore-backup-damaged"],
        "This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup."
    );
    assert_eq!(
        c["restore-version-too-new"],
        "This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again."
    );
}

/// Owner-confirmed wording (D170: owner-text batch 2, item B3, option a; the streaming design, condition b),
/// with the sentence owner decision D185 adds for a backup another program saved again: a backup that could
/// not be read to the end, or not as Meep wrote it. Exact; do not reword.
#[test]
fn the_owner_confirmed_backup_unreadable_text_is_exact() {
    let c = catalog();
    assert_eq!(
        c["restore-backup-unreadable"],
        "Meep could not finish reading the backup file, so it did not restore it. Nothing was changed. Check that the drive holding the backup is still connected, then try again. If another program opened and saved the backup file again, restore the original backup file Meep wrote instead."
    );
}

/// Owner-approved wording (D146-A, amended by D148-A to name the count, 2026-12-08): the refusal for unreadable records, and its
/// interim form until the rescue backup exists, which is the same text without its last sentence
/// (as D75-A). Exact; do not reword.
#[test]
fn the_owner_approved_records_unreadable_texts_are_exact() {
    let c = catalog();
    let offer = " You can make a rescue backup of what can be read.";
    let full = &c["backup-records-unreadable"];
    assert_eq!(
        full,
        "{ $count } of your records could not be read, so no backup file was made. Your data is unchanged. You can make a rescue backup of what can be read."
    );
    assert_eq!(
        c["backup-records-unreadable-interim"],
        full[..full.len() - offer.len()]
    );
}

/// Owner-confirmed wording for the start-up refusals of an interrupted restore and the leftover
/// restore folder (WDP-7c Revision 5; 7c2b1). D167 (2026-12-08, batch 1 B2, B3, B6, B10) confirmed
/// four texts; D170 (2026-12-08, batch 2) confirmed their IDs (C1 to C3), the stranded text naming
/// its folder (B11, amending batch 1 B4), and the two leftover-folder texts (B9, B10). The desk
/// confirmed the store-open and failed-removal texts (desk check, D186; its rulings on #157). B2's text
/// keeps its meaning under its new ID, `restore-record-unreadable` (the record replaced the plan).
/// Exact; do not reword.
#[test]
fn the_owner_confirmed_restore_start_texts_are_exact() {
    let c = catalog();
    assert_eq!(
        c["restore-record-unreadable"],
        "A restore was interrupted, and Meep cannot read its notes, so it has not changed anything. Your earlier data is still in the folder. You can restore your latest backup, or follow the recovery guide."
    );
    assert_eq!(
        c["restore-inconsistent"],
        "A restore was interrupted and its files do not match what Meep recorded, so Meep has not changed anything, to avoid losing data. Restore your latest backup, or follow the recovery guide."
    );
    assert_eq!(
        c["restore-old-stranded"],
        "Meep found your earlier data set aside in the folder { $folder } by an interrupted restore, and it is not back in place yet. Meep has not changed anything and will not start a new store over it. Follow the recovery guide to put it back."
    );
    assert_eq!(
        c["restore-other-computer"],
        "A restore was started on another computer and must be finished there. Open Meep on that computer to finish it. Meep has not changed this computer's copy of your data."
    );
    assert_eq!(
        c["restore-plan-too-new"],
        "A restore was started by a newer version of Meep. Nothing was changed. Update Meep to finish it."
    );
    assert_eq!(
        c["restore-leftover-folder"],
        format!(
            "Meep found a folder named {{ $folder }} left by an earlier restore, so it has not started a new store beside it. Nothing was changed. If the folder is empty, choose \"{REMOVE_LEFTOVER_LABEL}\", then open Meep again."
        )
    );
    assert_eq!(
        c["restore-leftover-not-empty"],
        "The folder { $folder } is not empty, so Meep did not remove it. Nothing was changed. Follow the recovery guide."
    );
    assert_eq!(
        c["restore-leftover-store-open"],
        format!(
            "Meep could not remove the folder {{ $folder }} while your data is open. Nothing was changed. Close Meep wherever it is open, then open it again and choose \"{REMOVE_LEFTOVER_LABEL}\"."
        )
    );
    assert_eq!(
        c["restore-leftover-remove-failed"],
        "Meep could not remove the folder { $folder }. Nothing was changed, and your data is as it was. Check that no other program has the folder open, then try again."
    );
}

/// The owner action's button label (7c2b1 item 5), quoted in `restore-leftover-folder` (D170 B9)
/// and `restore-leftover-store-open` (D186). One constant, so a rename changes both texts together;
/// the shell's button has no catalog entry yet (known issue TXT-02).
const REMOVE_LEFTOVER_LABEL: &str = "Remove the empty leftover restore folder";

/// Both texts that name the owner action quote its label identically, through one constant.
#[test]
fn the_remove_leftover_label_is_the_same_in_both_texts() {
    let c = catalog();
    let quoted = format!("\"{REMOVE_LEFTOVER_LABEL}\"");
    for id in ["restore-leftover-folder", "restore-leftover-store-open"] {
        assert_eq!(c[id].matches(&quoted).count(), 1, "{id}: {}", c[id]);
    }
}
