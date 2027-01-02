//! Message catalog tests (R10, FR-035, FR-042, PLAN-26).

// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use meep_core::messages::MessageId;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const CATALOGS: [&str; 2] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../meep-web/locales/en/foundation.ftl"
    ),
    concat!(env!("CARGO_MANIFEST_DIR"), "/../meep-web/locales/en/ui.ftl"),
];

/// The `id = text` lines of every catalog file (every message is a single line).
fn catalog() -> BTreeMap<String, String> {
    let mut catalog = BTreeMap::new();
    for path in CATALOGS {
        let file = fs::read_to_string(path).expect("catalog file");
        for line in file.lines() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (id, text) = line.split_once(" = ").expect("`id = text` line");
            let before = catalog.insert(id.to_string(), text.to_string());
            assert_eq!(before, None, "{id} stands twice");
        }
    }
    catalog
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
    // 7c2b2: 56 `restore-leftovers` (D170 B5); 57 `restore-path-too-long` (D167 B5); 58
    // `restore-no-computer-id` (D167 B8); 59 `restore-store-busy` (D170 B6); 60
    // `restore-no-hard-links` (D167 B9); 61 `restore-backup-changed` (D170 B2); 62 `restore-mismatch`
    // (D170 B1); 63 `restore-no-space` (D170 B4); 64 `restore-key-not-used` (D167 B12); 65
    // `recovery-key-confirm` (D170 B7); 66 `recovery-key-mismatch-group` (D170 B8); 67
    // `restore-store-changed` (N11; the desk's text for TXT-03, under D186); 68 `restore-not-undone`
    // (the desk's condition on #159's fix round). 7c2b3 (D199): 69 to 78,
    // `restore-replaced` to `restore-safety-folder-exists`; for damaged live data (D197): 79 `restore-replaced-unverified`, 80 `restore-finished-at-start-unverified`, 81
    // `restore-live-unreadable`; 83 with the launch file's two texts (SEC-08); 88 with the five texts of a
    // start that fails or ends without a sign-in (N2, N3, SEC-08); 89 `start-waiting`
    // (owner, 2026-12-28); 90 with a leftover work copy that cannot be removed, 95 with the five texts for
    // the check of a damaged store (T103; owner, 2026-12-29); 96 with `store-keychain-unreachable` (D167 C2 b),
    // 97 with `restore-other-account` (D167 C1 b), 99 with first-run confirmation, 100 with the missing store beside a copy
    // (#175), 101 with `store-in-sync-folder` (#182, D163), 103 with `backup-too-large` and `backup-nearly-too-large`
    // (#177), 104 with `records-missing-readonly` (#173), 106 with the two pending log texts (#262), 108 with
    // `rescue-backup-made` and `rescue-backup-already-there` (T105), 109 with `backup-unconfirmed` (T142),
    // 112 with `backup-too-large-old-history`, `backup-old-history-unknown` and `backup-old-history-missing`, 114
    // with `restore-unknown-parts` and `restore-later-backups-too-large` (T105), 115 with `history-from-newer-version` (T155),
    // 116 with `store-folder-unreadable` (LIST-01), 117 with `work-copy-kept` (#273),
    // 118 with `form-needs-javascript`, 119 with `page-check-failed` (010:FR-040),
    // 125 with the six texts of the setup page, 128 with the three of the open and the closed Meep (T161).
    // 162 with the 34 of the log page (spec 010 U8a), 168 with the six of its two files (U8b),
    // 174 with the six of its print view (U8c).
    assert_eq!(MessageId::ALL.len(), 174);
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

/// The keychain text, as the owner decided it (D167 C2 b). Exact; do not reword.
#[test]
fn the_keychain_unreachable_text_is_exact() {
    assert_eq!(
        catalog()["store-keychain-unreachable"],
        "Meep cannot reach this computer's keychain right now, so it cannot open your data automatically. Your data is safe. Restart your computer and try again, or enter your recovery key."
    );
}

/// The launch file's two texts, as the owner chose them (2026-12-27, SEC-08). Exact; do not reword.
#[test]
fn the_owner_chosen_launch_file_texts_are_exact() {
    let c = catalog();
    assert_eq!(
        c["launch-check-failed"],
        "This page could not confirm that it reached Meep, so it stopped and did not sign you in. Close this page and open Meep again. If this keeps happening, your browser may be sending pages through another computer (a proxy). Ask someone who looks after this computer."
    );
    assert_eq!(
        c["launch-needs-javascript"],
        "Meep needs JavaScript to open. Turn it on in your browser, then open Meep again."
    );
}

/// FR-040: the sentence beside a form that is off without JavaScript, as the owner chose it (2027-01-01).
/// Exact; do not reword.
#[test]
fn the_owner_chosen_text_for_a_form_without_javascript_is_exact() {
    assert_eq!(
        catalog()["form-needs-javascript"],
        "Turn on JavaScript to use this form."
    );
}

/// T161: the words of the setup page, of the open Meep and of its end, as the owner confirmed them (2027-01-01).
/// Exact; do not reword.
#[test]
fn the_owner_confirmed_words_of_the_first_pages_are_exact() {
    let c = catalog();
    let exact = [
        ("first-run-title", "Set up Meep"),
        ("first-run-show-key", "Show my recovery key"),
        ("first-run-finish", "Finish setup"),
        (
            "first-run-key-shown-before",
            "Meep has already shown this recovery key. If you saved it, type it below. If not, close Meep and open it again to get a new key.",
        ),
        (
            "recovery-key-print",
            "Print it on paper. Anyone who can open a PDF or screenshot of it can read your key.",
        ),
        ("recovery-key-field", "Recovery key"),
        ("meep-open", "Meep is open."),
        ("close-meep", "Close Meep"),
        ("meep-closed", "Meep is closed. You can close this tab."),
    ];
    for (id, text) in exact {
        assert_eq!(c[id], text, "{id}");
    }
}

/// FR-040: what a page says when nothing proved that Meep answers, as the owner confirmed it (2027-01-01).
/// Exact; do not reword.
#[test]
fn the_owner_confirmed_text_for_a_failed_page_check_is_exact() {
    assert_eq!(
        catalog()["page-check-failed"],
        "This page could not reach Meep, so its form is off. Open Meep again."
    );
}

/// The texts of a start that fails or ends without a sign-in, and of a refused request, as the owner
/// chose them (2026-12-27). Exact; do not reword.
#[test]
fn the_owner_chosen_start_texts_are_exact() {
    let c = catalog();
    let exact = [
        (
            "start-no-address",
            "Meep could not start because this computer did not give it a connection to your browser. Restart your computer, then open Meep again. If this keeps happening, report this code: { $code }",
        ),
        (
            "start-no-browser",
            "Meep could not open your browser. Check that a web browser is installed and opens, then open Meep again. If this keeps happening, report this code: { $code }",
        ),
        (
            "start-folder-refused",
            "Meep could not use its own folder on this computer, so it did not start. Ask someone who looks after this computer to check the folder { $folder }, and report this code: { $code }",
        ),
        (
            "start-no-sign-in",
            "Meep did not hear from your browser within a minute, so it closed. Open Meep again. If this keeps happening, your browser may be sending pages through another computer (a proxy).",
        ),
        ("start-not-on-macs", "Meep does not run on Macs yet."),
        (
            "request-refused",
            "Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies.",
        ),
    ];
    for (id, text) in exact {
        assert_eq!(c[id], text, "{id}");
    }
}

/// The text of a start that waits, as the owner confirmed it (2026-12-28). Exact; do not reword.
#[test]
fn the_owner_confirmed_waiting_text_is_exact() {
    assert_eq!(
        catalog()["start-waiting"],
        "Meep is waiting for the last start to finish. This can take up to a minute."
    );
}

/// The sync-folder warning, as the owner confirmed it word for word (2026-12-29; #182, D163, D167 B15).
/// Exact; do not reword.
#[test]
fn the_owner_confirmed_sync_folder_text_is_exact() {
    assert_eq!(
        catalog()["store-in-sync-folder"],
        "Your Meep data is in a folder that a sync service copies to other computers. This can damage your data if Meep is open on two computers at once. Make a backup, then ask someone who looks after this computer to keep Meep's folder out of that service."
    );
}

#[test]
fn pending_log_words_confirmed_by_the_owner() {
    assert_eq!(
        catalog()["wal-copy-kept"],
        "Some of your newest changes may be missing, because the file that held them could not be read to the end. Meep opened everything it could read and kept a copy of your data as it was: { $folder }. Keep this folder."
    );
    assert_eq!(
        catalog()["wal-copy-failed"],
        "Some of your newest changes may be missing, because the file that held them could not be read to the end. Meep could not keep a safe copy first, so it did not open your data. Nothing was changed. Check that your disk has free space, then start Meep again."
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
        "Backups you made and copies Meep kept before this deletion still contain this item until you delete them."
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

/// The sentence the owner decided for a backup of another account (D167 C1 b; #180). Exact; do not reword.
#[test]
fn the_owner_decided_other_account_text_is_exact() {
    assert_eq!(
        catalog()["restore-other-account"],
        "This backup belongs to a different Meep account than your current data. To replace your current data with it, type \"Replace everything\" again. Meep keeps your current data as a safety copy."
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
        "A restore was interrupted, and Meep cannot read its notes, so it has stopped there. Your data is still saved. You can restore your latest backup."
    );
    assert_eq!(
        c["restore-inconsistent"],
        "A restore was interrupted and its files do not match what Meep recorded, so Meep has stopped there. Restore your latest backup."
    );
    assert_eq!(
        c["restore-old-stranded"],
        "Meep found your earlier data set aside in the folder { $folder } by an interrupted restore, and it is not back in place yet. Meep has not changed anything and will not start a new store over it."
    );
    assert_eq!(
        c["restore-other-computer"],
        "A restore was started on another computer and must be finished there. Open Meep on that computer to finish it."
    );
    assert_eq!(
        c["restore-plan-too-new"],
        "A restore was started by a newer version of Meep. Update Meep to finish it."
    );
    assert_eq!(
        c["restore-leftover-folder"],
        format!(
            "Meep found a folder named {{ $folder }} left by an earlier restore, so it has not started a new store beside it. Nothing was changed. If the folder is empty, choose \"{REMOVE_LEFTOVER_LABEL}\", then open Meep again."
        )
    );
    assert_eq!(
        c["restore-leftover-not-empty"],
        "The folder { $folder } is not empty, so Meep did not remove it. Nothing was changed."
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

/// Directive 7c2b section 9 (7c2b2): the texts a restore's prepare shows, as the owner confirmed them
/// in the D167 batch (B5, B8, B9, B12, A2) and owner-text batch 2 (D170: B1, B2, B4 to B8). A2 amends
/// `restore-new-recovery-key`, which is shown before the swap (owner, 2026-12-31; T105). Exact; do not reword.
#[test]
fn the_owner_confirmed_restore_prepare_texts_are_exact() {
    let c = catalog();
    let exact = [
        (
            "restore-new-recovery-key",
            "This is the new recovery key for the data you are restoring. It is shown only once. Keep it somewhere safe. Nothing has been replaced yet: Meep finishes the restore only after you type this key. After that, your old recovery key does not open the restored data. Keep the old key too: it is the only key that opens the safety copy of your earlier data. You can discard it after you remove the safety copy.",
        ),
        (
            "restore-path-too-long",
            "The folder where your data is kept has a path too long for this restore. Nothing was changed. Move your Meep data to a folder with a shorter path, then try again.",
        ),
        (
            "restore-no-computer-id",
            "Meep could not read this computer's identity from its keychain, so it did not restore. Nothing was changed. Restart your computer and try again.",
        ),
        (
            "restore-no-hard-links",
            "The place where your data is kept does not support a step this restore needs, so nothing was changed. Move your Meep data to a folder on this computer's own drive, then try again.",
        ),
        (
            "restore-key-not-used",
            "The restore was undone, so the new recovery key shown during it was not used. You can discard the key with ID { $key_id }. Your earlier recovery key still opens your data.",
        ),
        (
            "restore-mismatch",
            "Meep checked your restored data against the backup before using it, and they did not match, so it did not restore. Nothing was changed.",
        ),
        (
            "restore-backup-changed",
            "The backup file changed or was moved after Meep checked it, so Meep did not restore it. Nothing was changed. Make sure the backup file is where you left it, then start the restore again.",
        ),
        (
            "restore-no-space",
            "There is not enough free space where your data is kept to restore this backup safely, so Meep did not restore it. Nothing was changed. Free up at least { $needed } of space, then try again.",
        ),
        (
            "restore-store-busy",
            "Meep could not get your data ready for the restore because it is still in use, so it did not restore. Nothing was changed. Close any other Meep window, wait a moment, then try again.",
        ),
        (
            "restore-not-undone",
            "Meep could not finish undoing the restore it started, so your data can't be opened right now. Your earlier data is still saved and unchanged. Close Meep and open it again: Meep finishes undoing the restore when it starts.",
        ),
        (
            "restore-store-changed",
            "Your data changed after Meep showed you what this restore would replace, so it did not restore. Nothing was changed. Start the restore again to see what it would replace now.",
        ),
        (
            "recovery-key-confirm",
            "Type your new recovery key to show you have saved it. Meep finishes the restore only when it matches.",
        ),
        (
            "recovery-key-mismatch-group",
            "Group { $group } does not match the key shown. Check that group and type it again. Nothing was changed.",
        ),
    ];
    for (id, text) in exact {
        assert_eq!(c[id], text, "{id}");
    }
    assert_eq!(
        c["restore-leftovers"],
        format!(
            "Meep found a folder named {{ $folder }} left by an earlier restore, so it did not start this restore. Nothing was changed. If the folder is empty, close Meep, open it again and choose \"{REMOVE_LEFTOVER_LABEL}\", then try the restore again."
        )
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
    for id in [
        "restore-leftover-folder",
        "restore-leftover-store-open",
        "restore-leftovers",
    ] {
        assert_eq!(c[id].matches(&quoted).count(), 1, "{id}: {}", c[id]);
    }
}

/// 7c2b3 (directive 7c2b sections 4 and 9; addendum 7c2b3 section 4): the texts commit, the safety copy,
/// Done and start recovery show, with the three D197 adds for damaged live data. The owner
/// confirmed each word for word on 2026-12-10 (D199), and `restore-finished-read-only` anew on 2026-12-31,
/// without a reason Meep does not know (TIDY-01).
#[test]
fn the_owner_confirmed_7c2b3_restore_texts_are_exact() {
    let c = catalog();
    let exact = [
        (
            "restore-replaced",
            "Meep restored your backup. Your earlier data was kept, unchanged, as a safety copy in the folder { $folder }, and Meep never deletes it. Keep your old recovery key for as long as you keep that copy: you may need it to open the copy.",
        ),
        (
            "restore-no-safety-copy",
            "Meep could not keep an exact copy of your current data, so it did not restore. Nothing was changed. Check that the drive that holds your data is connected and working, then try again.",
        ),
        (
            "restore-cannot-tell",
            "A restore was interrupted, and Meep needs a recovery key to go on, so it has stopped there. Your data is still saved. If you started the restore on another computer, open Meep there. Otherwise, find your recovery key, then open Meep again.",
        ),
        (
            "restore-ask-old-key",
            "A restore was interrupted and must be undone, but Meep cannot get the key for your earlier data from this computer's keychain. That data is still saved. Type the recovery key you had before the restore to undo it.",
        ),
        (
            "restore-ask-new-key",
            "A restore was interrupted after your backup was put in place, but Meep cannot get its key from this computer's keychain. Your data is still saved. Type the new recovery key the restore showed you to finish it.",
        ),
        (
            "restore-undone-at-start",
            "A restore was interrupted, so Meep undid it when it started. Your data is as it was before the restore.",
        ),
        (
            "restore-finished-at-start",
            "A restore was interrupted after your backup was put in place, so Meep finished it when it started. Your restored data is open, and your earlier data was kept as a safety copy in the folder { $folder }. Keep your old recovery key for as long as you keep that copy.",
        ),
        (
            "restore-recovery-failed",
            "A restore was interrupted, and Meep could not finish putting your data in order when it started, so it has not opened it. Your data is still saved in its folder. Close Meep and open it again. If this keeps happening, do not move or delete anything in that folder.",
        ),
        (
            "restore-finished-read-only",
            "Meep restored your backup, but could not finish tidying up, so your data is open read-only for now. Close Meep and open it again. If this comes back, check that your disk has free space.",
        ),
        (
            "restore-safety-folder-exists",
            "A safety copy from this exact moment already exists, which can happen when your computer's clock changes, so Meep did not start this restore. Nothing was changed. Wait a minute, then try again.",
        ),
        (
            "restore-replaced-unverified",
            "Meep restored your backup. Meep could not check your earlier data, which may be damaged, so it kept it exactly as it was in the folder { $folder }, and never deletes it. Some of it may not open again. Keep your old recovery key for as long as you keep that folder.",
        ),
        (
            "restore-finished-at-start-unverified",
            "A restore was interrupted after your backup was put in place, so Meep finished it when it started. Your restored data is open. Meep could not check your earlier data, which may be damaged, so it kept it exactly as it was in the folder { $folder }, and never deletes it. Some of it may not open again. Keep your old recovery key for as long as you keep that folder.",
        ),
        (
            "restore-live-unreadable",
            "Some of your current data could not be read, so Meep cannot say how much this restore would change. Before it restores, Meep keeps your current data exactly as it is now.",
        ),
    ];
    for (id, text) in exact {
        assert_eq!(c[id], text, "{id}");
    }
}

/// D199, the desk's ruling of 2026-12-10 (break CLM1: the old claim put back). A restore moves the store's
/// files, so a start that finds an interrupted one cannot say that nothing was changed: the restore may
/// have moved files before it stopped. These are the texts such a start, or a restore that could not be
/// undone, can show.
#[test]
fn no_text_shown_after_a_restore_moved_files_says_nothing_was_changed() {
    let c = catalog();
    for id in [
        "restore-record-unreadable",
        "restore-inconsistent",
        "restore-other-computer",
        "restore-plan-too-new",
        "restore-cannot-tell",
        "restore-ask-old-key",
        "restore-ask-new-key",
        "restore-recovery-failed",
    ] {
        let text = c[id].to_lowercase();
        for claim in ["nothing was changed", "not changed", "as it was"] {
            assert!(!text.contains(claim), "{id} says \"{claim}\"");
        }
    }
}

/// The words with which a text tells the owner that their data was not changed.
const CLAIMS: [&str; 8] = [
    "did not open, change or delete",
    "your data has not been changed",
    "nothing was changed",
    "nothing has been changed",
    "changed nothing",
    "not changed",
    "unchanged",
    "as it was",
];

/// Every text that makes such a claim, with the code that proves it: the place that refuses before anything
/// is written, or that proves each file by its hash, checked text by text on 2026-12-10 (D199). An empty
/// path: no code shows the text yet. Add a row only after reading the code for every way to the text: a
/// restore moves files, so "this step changed nothing" is not enough once one may have begun.
const PROVEN: &[(&str, &str, &str)] = &[
    (
        "wal-copy-kept",
        "../meep-storage/src/wal/archive.rs",
        "at(Step::Verified, &path)?;",
    ),
    (
        "wal-copy-failed",
        "../meep-storage/src/startup.rs",
        "archive::keep_if_needed(dir, lock)",
    ),
    (
        "store-missing-with-copy",
        "../meep-storage/src/startup.rs",
        "return Err(Error::StoreMissingWithCopy { folder });",
    ),
    (
        "work-copy-kept",
        "../meep-storage/src/damaged.rs",
        "return Ok(Leftover::Kept);",
    ),
    (
        "store-folder-unreadable",
        "../meep-storage/src/restore/at_start.rs",
        "NotRead::Folder(e) => Error::StoreFolderUnreadable {",
    ),
    (
        "store-first-run-unproven",
        "../meep-storage/src/startup.rs",
        "return Err(Error::StoreFirstRunUnproven);",
    ),
    (
        "store-first-run-unproven",
        "../meep-storage/src/startup.rs",
        "return Err(Error::StoreFirstRunHoldsData);",
    ),
    (
        "store-version-too-new",
        "../meep-storage/src/store.rs",
        "return Err(Error::StoreTooNew);",
    ),
    (
        "backup-failed",
        "../meep-backup/src/writer.rs",
        "Class::Failed => Error::BackupFailed {",
    ),
    (
        "backup-unconfirmed",
        "../meep-backup/src/writer.rs",
        "return Err(not_finished(cause, none_left));",
    ),
    (
        "backup-too-large",
        "../meep-backup/src/archive.rs",
        "let too_large = Error::BackupTooLarge { records_fit: false };",
    ),
    (
        "backup-too-large-old-history",
        "../meep-backup/src/archive.rs",
        "Err(Error::BackupTooLarge { records_fit })",
    ),
    (
        "backup-records-unreadable",
        "",
        "not shown yet: the rescue backup is not built",
    ),
    (
        "backup-records-unreadable-interim",
        "../meep-backup/src/writer.rs",
        "BackupRecordsLeftOut",
    ),
    (
        "restore-refused",
        "../meep-backup/src/restore_check.rs",
        "Checked::Refused(",
    ),
    (
        "restore-version-too-new",
        "../meep-backup/src/restore_check.rs",
        "Fault::TooNew => Error::BackupTooNew,",
    ),
    (
        "restore-backup-damaged",
        "../meep-backup/src/restore_check.rs",
        "Fault::Damaged => Error::BackupDamaged,",
    ),
    (
        "restore-backup-unreadable",
        "../meep-backup/src/restore_check.rs",
        "Fault::Unreadable(_) | Fault::Foreign => Error::BackupUnreadable,",
    ),
    (
        "restore-old-stranded",
        "../meep-storage/src/restore/at_start.rs",
        "Action::RefuseOldStranded { folder } => return Err(Error::RestoreOldStranded { folder }),",
    ),
    (
        "restore-leftover-folder",
        "../meep-storage/src/startup.rs",
        "Err(Refusal::Failed(Error::RestoreLeftoverFolder { folder }))",
    ),
    (
        "restore-leftover-not-empty",
        "../meep-storage/src/restore/leftover.rs",
        "return Err(Error::RestoreLeftoverNotEmpty { folder });",
    ),
    (
        "restore-leftover-store-open",
        "../meep-storage/src/restore/leftover.rs",
        "return Err(Error::RestoreLeftoverStoreOpen { folder });",
    ),
    (
        "restore-leftover-remove-failed",
        "../meep-storage/src/restore/leftover.rs",
        "Error::RestoreLeftoverRemoveFailed {",
    ),
    (
        "restore-leftovers",
        "../meep-storage/src/restore/prepare.rs",
        "return Err(Error::RestoreLeftovers { folder });",
    ),
    (
        "restore-path-too-long",
        "../meep-storage/src/restore/prepare.rs",
        "return Err(Error::RestorePathTooLong);",
    ),
    (
        "restore-no-computer-id",
        "../meep-storage/src/restore/prepare.rs",
        "return Err(Error::RestoreNoComputerId)",
    ),
    (
        "restore-store-busy",
        "../meep-storage/src/restore/prepare.rs",
        "return Err(Error::RestoreStoreBusy);",
    ),
    (
        "restore-store-changed",
        "../meep-storage/src/restore/prepare.rs",
        "return Err(Error::RestoreStoreChanged);",
    ),
    (
        "restore-not-undone",
        "../meep-storage/src/restore/prepare.rs",
        "Undo::Contradicted => Error::RestoreInconsistent.message(),",
    ),
    (
        "restore-no-hard-links",
        "../meep-storage/src/restore/prepare.rs",
        "Err(Error::RestoreNoHardLinks),",
    ),
    (
        "restore-backup-changed",
        "../meep-storage/src/restore/prepare.rs",
        "return Err(Error::RestoreBackupChanged);",
    ),
    (
        "restore-mismatch",
        "../meep-backup/src/restore_compare.rs",
        "return Err(Error::RestoreMismatch { count });",
    ),
    (
        "restore-no-space",
        "../meep-storage/src/restore/space.rs",
        "return Err(Error::RestoreNoSpace {",
    ),
    (
        "restore-replaced",
        "../meep-storage/src/restore/commit.rs",
        "prove_exact(fs, &old, &staged.old_files)?;",
    ),
    (
        "restore-replaced-unverified",
        "../meep-storage/src/restore/commit.rs",
        "prove_exact(fs, &old, &staged.old_files)?;",
    ),
    (
        "restore-no-safety-copy",
        "../meep-storage/src/restore/prepare.rs",
        "Failed::untouched(Error::RestoreNoSafetyCopy)",
    ),
    (
        "restore-undone-at-start",
        "../meep-storage/src/restore/rollback.rs",
        "(None, Some(a)) if a == old_hash => {",
    ),
    (
        "restore-finished-at-start-unverified",
        "../meep-storage/src/restore/commit.rs",
        "prove_exact(fs, &old, &staged.old_files)?;",
    ),
    (
        "restore-safety-folder-exists",
        "../meep-storage/src/restore/prepare.rs",
        "Failed::untouched(Error::RestoreSafetyFolderExists)",
    ),
    (
        "recovery-key-mismatch-group",
        "../meep-storage/src/restore/confirm.rs",
        "id: MessageId::RecoveryKeyMismatchGroup,",
    ),
    (
        "history-from-newer-version",
        "../meep-storage/src/log_store.rs",
        "Details::Newer => return Some(Reading::Newer),",
    ),
    (
        "save-failed",
        "../meep-storage/src/restore/at_start.rs",
        "outcome.map_err(failed_at_start)",
    ),
];

/// D199, the desk's condition (break CLM2: a text makes the claim without a row). A text that says nothing
/// was changed must name the code that makes it true, and that code must still be there.
#[test]
fn every_text_that_says_nothing_was_changed_names_its_proof() {
    let claiming: BTreeSet<String> = catalog()
        .into_iter()
        .filter(|(_, text)| {
            let text = text.to_lowercase();
            CLAIMS.iter().any(|claim| text.contains(claim))
        })
        .map(|(id, _)| id)
        .collect();
    let proven: BTreeSet<String> = PROVEN.iter().map(|(id, _, _)| id.to_string()).collect();
    assert_eq!(claiming, proven, "the texts that claim it, and the rows");
    for (id, path, code) in PROVEN.iter().filter(|(_, path, _)| !path.is_empty()) {
        let source = fs::read_to_string([env!("CARGO_MANIFEST_DIR"), "/", path].concat())
            .unwrap_or_else(|e| panic!("{id}: {path}: {e}"));
        assert!(source.contains(code), "{id}: {path} no longer has `{code}`");
    }
}

#[test]
fn confirmed_t103_cleanup_refusal_names_the_copy_and_next_step() {
    assert_eq!(
        catalog()["work-copy-cleanup-failed"],
        "Meep could not remove a temporary copy left by an earlier start. The copy is here: { $folder }. Close other programs that may be using it, then start Meep again."
    );
}

#[test]
fn cleanup_after_a_failed_copy_does_not_claim_it_was_used() {
    assert_eq!(
        catalog()["work-copy-remove-failed"],
        "Meep could not remove the temporary copy it just made. Close other programs that may be using it, then start Meep again."
    );
}

#[test]
fn first_run_confirmation_uses_the_owner_words_175() {
    let c = catalog();
    assert_eq!(
        c["first-run-restarted"],
        "The first start was not finished, so Meep made a new recovery key. If you wrote down an earlier key, throw it away. It does not open anything."
    );
    assert_eq!(
        c["first-run-confirm"],
        "Type your recovery key to show you have saved it. Meep finishes setting up only when it matches."
    );
    assert_eq!(
        c["recovery-key-mismatch-group"],
        "Group { $group } does not match the key shown. Check that group and type it again. Nothing was changed."
    );
}

/// T155, the owner's approved wording for history a newer Meep wrote. Exact; do not reword.
#[test]
fn the_approved_newer_history_text_is_exact() {
    assert_eq!(
        catalog()["history-from-newer-version"],
        "Some history was written by a newer version of Meep. It is kept unchanged. Update Meep to see it."
    );
}

/// LIST-01, the owner's words of 2026-12-31 for a store folder that cannot be listed. Exact; do not reword.
#[test]
fn the_confirmed_unreadable_folder_text_is_exact() {
    assert_eq!(
        catalog()["store-folder-unreadable"],
        "Meep could not look into the folder where your data is kept, so it did not start. Meep itself changed nothing. Check that the folder is there and that your account may open it, then start Meep again."
    );
}

/// #273, the owner's words of 2026-12-31 for a working copy that is kept. Exact; do not reword.
#[test]
fn the_confirmed_kept_working_copy_text_is_exact() {
    assert_eq!(
        catalog()["work-copy-kept"],
        "Meep found a working copy from an earlier check that may hold newer records than your data file. Meep kept it in the folder { $folder }. Nothing was changed."
    );
}

/// The IDs and texts in one row of the table "Texts of the page". A row can hold several: `` `log-older`,
/// `log-newest` `` or, shorter, `` `log-severity-info`, `-warning` ``, with their texts between `; `.
fn texts_in(row: &str) -> Vec<(String, String)> {
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    let ids: Vec<&str> = cells[1]
        .split(", ")
        .map(|id| id.trim_matches('`'))
        .collect();
    let (stem, _) = ids[0].rsplit_once('-').expect("an ID of several words");
    let texts: Vec<&str> = match ids.len() {
        1 => vec![cells[2]],
        _ => cells[2].split("; ").collect(),
    };
    assert_eq!(ids.len(), texts.len(), "{row}");
    ids.iter()
        .zip(texts)
        .map(|(id, text)| {
            let whole = match id.strip_prefix('-') {
                Some(end) => format!("{stem}-{end}"),
                None => (*id).to_string(),
            };
            (whole, text.to_string())
        })
        .collect()
}

/// The texts of the log page are the ones the owner confirmed (2027-01-01), word for word: the catalog is
/// compared with the list in the spec, where a change needs a new answer. (Break: one word changed here.)
#[test]
fn the_owner_confirmed_texts_of_the_log_page_are_exact() {
    let spec = include_str!("../../../specs/010-shared-ui/spec.md");
    let confirmed: BTreeMap<String, String> = spec
        .lines()
        .skip_while(|line| !line.starts_with("**Texts of the page: Confirmed"))
        .take_while(|line| !line.starts_with('#'))
        .filter(|line| line.starts_with("| `log-"))
        .flat_map(texts_in)
        .collect();
    assert!(confirmed.len() > 46, "{}", confirmed.len());
    let mut compared = 0;
    for (id, text) in catalog() {
        if id.starts_with("log-") {
            assert_eq!(Some(&text), confirmed.get(&id), "{id}");
            compared += 1;
        }
    }
    assert_eq!(compared, 46);
}
