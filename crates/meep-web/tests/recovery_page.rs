//! The recovery page (spec 002 T162; FR-004, FR-056, D39-A, LOG-01): what it asks, what each answer leads to, and that
//! none of the data is deleted from it. Raw HTTP over a real socket to a real store in a temporary folder, whose key the
//! in-memory keychain has lost or does not give.
//!
//! Not here: the prompt of an interrupted restore, which no page can start yet (`restore_rewritten_slots.rs` in the
//! storage crate tests whose key it lists), and the exit code (`program.rs`).
//!
//! Every key here is made by the test and opens nothing else. No failing test prints one.
// ERR-01: helpers outside #[test] functions may unwrap and expect in test code.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(not(target_os = "macos"))]

mod support;

use meep_core::messages::{MessageId, OwnerMessage};
use meep_storage::boot_log::BOOT_FILE;
use meep_storage::holder::{Stage, StoreHolder};
use meep_storage::lock::LOCK_FILE;
use meep_storage::recovery::RecoveryKey;
use meep_storage::startup::{CREATING_FILE, Refusal};
use meep_web::program::pages;
use meep_web::sync_folder::SyncCheck;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use support::store_pages::{
    Keys, assert_warns_of_sync, between, says, shown, start_in, sync_checks, words,
};
use support::{Meep, Reply, assert_refused, launch_pages, with_body, with_cookies, with_target};

const ASKED: Stage = Stage::Refused(Refusal::NeedsRecoveryKey);

/// A Meep with all its pages, over the store of `folder`.
struct Started {
    holder: Arc<StoreHolder>,
    meep: Meep,
    folder: tempfile::TempDir,
}

impl Started {
    async fn of(holder: Arc<StoreHolder>, folder: tempfile::TempDir) -> Started {
        let meep = launch_pages(&mut HashSet::new(), pages(&holder, SyncCheck::default())).await;
        Started {
            holder,
            meep,
            folder,
        }
    }

    /// A start with the keychain `keys`, which does not give the key of the store that is there. With its recovery key.
    async fn without_its_key(keys: &Arc<Keys>) -> (Started, String) {
        let folder = tempfile::tempdir().unwrap();
        let setup = start_in(folder.path(), &Arc::default());
        let key = finish(&setup);
        drop(setup.close().expect("the lock"));
        let holder = start_in(folder.path(), keys);
        (Started::of(holder, folder).await, key)
    }

    /// The same store behind pages whose check for a sync folder has said `check`.
    async fn checked(self, check: SyncCheck) -> Started {
        let meep = launch_pages(&mut HashSet::new(), pages(&self.holder, check)).await;
        Started { meep, ..self }
    }

    async fn get(&self, page: &str) -> Reply {
        let ask = with_target(self.meep.ask("GET"), self.meep.target(page));
        self.meep.send(&ask).await
    }

    /// The page that a browser shows at first and after every redirect.
    async fn start_page(&self) -> String {
        let reply = self.get("").await;
        assert_eq!(reply.status, 200);
        reply.body_text()
    }

    /// The button "Open my data", with `typed` in the field, every byte of it written as a browser may.
    async fn try_key(&self, typed: &str) -> Reply {
        let typed: String = typed.bytes().map(|byte| format!("%{byte:02X}")).collect();
        let body = format!("{}&recovery_key={typed}", self.meep.token_field());
        let ask = with_target(self.meep.ask("POST"), self.meep.target("recovery"));
        self.meep.send(&with_body(ask, body)).await
    }

    /// The button "I don't have my recovery key".
    async fn say_lost(&self) -> Reply {
        let ask = with_target(self.meep.ask("POST"), self.meep.target("recovery-lost"));
        self.meep.send(&ask).await
    }
}

/// Finishes the setup of `holder`, and gives its recovery key.
fn finish(holder: &StoreHolder) -> String {
    let key = holder.show_key(|key| key.printed().to_string());
    let key = key.expect("the first display");
    assert!(holder.confirm(&key).is_ok());
    key
}

/// Every file of the store by name, without the lock, which Windows lets nobody read.
fn files(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let entries = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap());
    let files = entries.filter(|entry| entry.path().is_file() && entry.file_name() != LOCK_FILE);
    files
        .map(|file| {
            let name = file.file_name().to_string_lossy().into_owned();
            (name, fs::read(file.path()).unwrap())
        })
        .collect()
}

/// `key` with another last digit in each of `groups`, counted from 1, so that its check digit does not fit.
fn mistyped(key: &str, groups: &[usize]) -> String {
    let typed = key.split(' ').enumerate().map(|(i, group)| {
        let mut digits: Vec<char> = group.chars().collect();
        if groups.contains(&(i + 1)) {
            let last = digits.pop().unwrap();
            digits.push(if last == '0' { '1' } else { '0' });
        }
        digits.into_iter().collect::<String>()
    });
    typed.collect::<Vec<_>>().join(" ")
}

fn key_id_line(key: &str) -> String {
    let key = RecoveryKey::parse(key).unwrap();
    shown(&OwnerMessage {
        id: MessageId::RecoveryKeyId,
        args: vec![("key_id", key.key_id().to_string())],
    })
}

/// The page still asks, with the field, both buttons and the ID of the key.
fn assert_asks(page: &str, key: &str) {
    for id in [
        MessageId::RecoveryKeyField,
        MessageId::RecoveryOpenData,
        MessageId::RecoveryKeyLost,
        MessageId::CloseMeep,
    ] {
        assert!(says(page, id), "{}", id.as_str());
    }
    assert_eq!(page.matches("<button").count(), 3, "and no other button");
    assert_eq!(page.matches("<textarea").count(), 1);
    assert!(page.contains(&key_id_line(key)), "the ID of the key");
    assert!(!says(page, MessageId::MeepOpen));
}

/// What stands in the field, as the page writes it.
fn typed_in(page: &str) -> &str {
    let field = between(page, "<textarea", "</textarea>").expect("the field");
    field.split_once(">\n").expect("its text").1
}

fn assert_goes_to_the_start_page(reply: &Reply, what: &str) {
    assert_eq!(reply.status, 303, "{what}");
    assert_eq!(reply.header("location"), Some("./"), "{what}");
    assert!(reply.body.is_empty(), "{what}");
}

/// T162, FR-004, FR-056 (breaks: the owner is told to type the key and has no field for it; the page does not say which
/// key; a button that deletes).
#[tokio::test]
async fn a_start_without_its_key_asks_for_the_recovery_key() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    assert_eq!(started.holder.stage(), ASKED);
    let page = started.start_page().await;
    assert!(says(&page, MessageId::StoreNeedsRecoveryKey));
    assert_asks(&page, &key);
    assert_eq!(typed_in(&page), "");
    assert!(!page.contains("aria-invalid"));
    for (before, after) in [("<title>", "</title>"), ("<h1>", "</h1>")] {
        assert_eq!(between(&page, before, after), Some("Meep"));
    }
}

/// T162, FR-004 (breaks: the right key is refused as a browser sends it, pasted in several lines; the data opens only
/// after a restart; the next start asks again; a second click or a second tab is an error).
#[tokio::test]
async fn the_right_key_opens_the_data_at_once() {
    let keys = Arc::default();
    let (started, key) = Started::without_its_key(&keys).await;
    let pasted = key.replacen(' ', "\r\n", 3) + "\r\n";
    for what in ["the first click", "the second"] {
        assert_goes_to_the_start_page(&started.try_key(&pasted).await, what);
        assert_eq!(started.holder.stage(), Stage::Open, "{what}");
    }
    assert_goes_to_the_start_page(&started.say_lost().await, "another tab");
    assert_eq!(started.holder.stage(), Stage::Open);
    let page = started.start_page().await;
    assert!(says(&page, MessageId::MeepOpen));
    assert!(says(&page, MessageId::StoreRecoveredNewKey));
    assert!(!page.contains("<textarea"));

    drop(started.holder.close().expect("the lock"));
    let next = start_in(started.folder.path(), &keys);
    assert_eq!(next.stage(), Stage::Open);
}

/// FR-056, D39-A, FR-030 (breaks: only the first mistyped group is named, or none; what was typed is lost; a typing slip
/// asks the store, or leaves a line in a log).
#[tokio::test]
async fn mistyped_groups_are_named_and_what_was_typed_stays() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    let before = files(started.folder.path());
    let typed = mistyped(&key, &[2, 13]);
    let reply = started.try_key(&typed).await;
    assert_eq!(reply.status, 200);
    assert_eq!(reply.header("cache-control"), Some("no-store"));
    let page = reply.body_text();
    assert_asks(&page, &key);
    for group in 1..=13 {
        let line = shown(&OwnerMessage {
            id: MessageId::RecoveryKeyGroupMistyped,
            args: vec![("group", group.to_string())],
        });
        let times = if [2, 13].contains(&group) { 2 } else { 0 };
        assert_eq!(page.matches(&line).count(), times, "group {group}");
    }
    assert!(page.contains("href=\"#typed-key\"") && page.contains("id=\"typed-key\""));
    assert!(page.contains("aria-invalid=\"true\""));
    assert!(page.contains("aria-describedby=\"typed-key-hint typed-key-error\""));
    assert!(typed_in(&page) == typed, "the field as typed");
    assert_eq!(started.holder.stage(), ASKED);
    assert!(files(started.folder.path()) == before, "a file changed");
    assert_goes_to_the_start_page(&started.try_key(&key).await, "the right key");
}

/// D38-B (break: text that is no key at all is called a wrong key, or is taken for one).
#[tokio::test]
async fn text_that_is_no_recovery_key_is_told_so() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    for typed in ["", "1234567", "my key"] {
        let page = started.try_key(typed).await.body_text();
        assert!(says(&page, MessageId::RecoveryKeyNotValid), "{typed}");
        assert!(!says(&page, MessageId::StoreWrongKey), "{typed}");
        assert_eq!(typed_in(&page), typed);
        assert_asks(&page, &key);
    }
    assert_eq!(started.holder.stage(), ASKED);
}

/// FR-004, LOG-01 (breaks: a whole key of another store is called mistyped; a wrong key ends the way back in, changes a
/// file, or leaves a line in the boot log; owner, 2027-01-01: "Don't log typing slips").
#[tokio::test]
async fn a_key_of_another_store_is_told_so_and_leaves_no_line() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    let before = files(started.folder.path());
    let other = RecoveryKey::from_bytes([0x18; 32]).printed();
    for _ in 0..3 {
        let reply = started.try_key(&other).await;
        assert_eq!(reply.status, 200);
        let page = reply.body_text();
        assert!(says(&page, MessageId::StoreWrongKey));
        assert!(!says(&page, MessageId::RecoveryKeyNotValid));
        assert!(typed_in(&page) == other.as_str(), "the field as typed");
        assert_asks(&page, &key);
    }
    assert!(files(started.folder.path()) == before, "a file changed");
    let reloaded = started.start_page().await;
    assert_asks(&reloaded, &key);
    assert_eq!(typed_in(&reloaded), "");
    assert_goes_to_the_start_page(&started.try_key(&key).await, "the right key");
    assert_eq!(started.holder.stage(), Stage::Open);
}

/// FR-004, card 5: "The field stays, so a key that turns up still works", "nothing is ever deleted from this page"
/// (breaks: each of the two; the page does not say that there is no way around a key).
#[tokio::test]
async fn without_the_recovery_key_the_field_stays_and_nothing_is_deleted() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    let mut before = files(started.folder.path());
    assert_goes_to_the_start_page(&started.say_lost().await, "no key");
    let page = started.start_page().await;
    assert!(says(&page, MessageId::StoreLostBothKeys));
    assert_asks(&page, &key);

    let mut after = files(started.folder.path());
    let (log, longer) = (before.remove(BOOT_FILE), after.remove(BOOT_FILE));
    assert!(after == before, "a file changed");
    let (log, longer) = (log.unwrap(), longer.unwrap());
    let added = longer.strip_prefix(&log[..]).expect("the lines before");
    let added = String::from_utf8(added.to_vec()).unwrap();
    assert!(added.contains("E-STORE-LOST-BOTH-KEYS"));
    assert_eq!(added.lines().count(), 1);

    assert_goes_to_the_start_page(&started.try_key(&key).await, "it turned up");
    assert_eq!(started.holder.stage(), Stage::Open);
}

/// D167 C2 b (breaks: a keychain that is only out of reach is called a lost key; the recovery key does not open the
/// data then, or the page promises that the next start asks for nothing).
#[tokio::test]
async fn a_keychain_out_of_reach_is_told_so_and_the_key_still_opens() {
    let (started, key) = Started::without_its_key(&Keys::unreachable()).await;
    let refused = Stage::Refused(Refusal::KeychainUnreachable);
    for _ in 0..2 {
        assert_eq!(started.holder.stage(), refused);
        let page = started.start_page().await;
        assert!(says(&page, MessageId::StoreKeychainUnreachable));
        assert!(!says(&page, MessageId::StoreLostBothKeys));
        assert_asks(&page, &key);
        assert_goes_to_the_start_page(&started.say_lost().await, "no key");
    }
    assert_goes_to_the_start_page(&started.try_key(&key).await, "the right key");
    let page = started.start_page().await;
    assert!(says(&page, MessageId::MeepOpen));
    assert!(says(&page, MessageId::StoreRecoveredKeyNotStored));
}

/// FR-035 (breaks: a store that the right key cannot open is called a wrong key, or the page asks for the key again).
#[tokio::test]
async fn a_store_that_does_not_open_says_why_and_asks_no_more() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    let store = started.folder.path().join("store.db");
    let size = fs::read(&store).unwrap().len();
    let damaged = vec![0x5A; size];
    fs::write(&store, &damaged).unwrap();
    for what in ["the right key", "a second time"] {
        assert_goes_to_the_start_page(&started.try_key(&key).await, what);
        let Stage::Refused(refusal) = started.holder.stage() else {
            panic!("the store does not open");
        };
        assert!(matches!(refusal, Refusal::Failed(_)));
        let page = started.start_page().await;
        assert!(page.contains(&shown(&refusal.message())));
        assert!(!says(&page, MessageId::StoreWrongKey));
        assert!(!page.contains("<textarea"));
        assert_eq!(page.matches("<form").count(), 1, "only \"Close Meep\"");
    }
    assert!(fs::read(&store).unwrap() == damaged, "the file changed");
}

/// T162, FR-004 (breaks: a read error that passes takes the field away, so the right key needs a restart of Meep; the
/// key is called wrong; what was typed is lost; the second button says nothing of the error). A folder in the place of
/// `store.keys` cannot be read as the file is.
#[tokio::test]
async fn a_read_error_that_passes_keeps_the_field() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    let elsewhere = tempfile::tempdir().unwrap();
    let (file, aside) = (
        started.folder.path().join("store.keys"),
        elsewhere.path().join("store.keys"),
    );
    fs::rename(&file, &aside).unwrap();
    fs::create_dir(&file).unwrap();
    for (reply, typed) in [
        (started.try_key(&key).await, key.as_str()),
        (started.say_lost().await, ""),
    ] {
        assert_eq!(reply.status, 200);
        let page = reply.body_text();
        assert!(says(&page, MessageId::StoreUnreadable));
        assert!(!says(&page, MessageId::StoreWrongKey));
        assert!(!page.contains("aria-invalid"));
        assert!(typed_in(&page) == typed, "the field as typed");
        assert_eq!(started.holder.stage(), ASKED);
    }
    fs::remove_dir(&file).unwrap();
    fs::rename(&aside, &file).unwrap();
    assert_goes_to_the_start_page(&started.try_key(&key).await, "the right key");
    assert_eq!(started.holder.stage(), Stage::Open);
}

/// T162 (breaks: a stale tab starts something in a store that asks for no key; a reload tries the key again).
#[tokio::test]
async fn nothing_happens_where_no_key_is_asked_for() {
    let setup = tempfile::tempdir().unwrap();
    let setup = Started::of(start_in(setup.path(), &Arc::default()), setup).await;
    let open = tempfile::tempdir().unwrap();
    let open = Started::of(start_in(open.path(), &Arc::default()), open).await;
    finish(&open.holder);
    let unproven = tempfile::tempdir().unwrap();
    fs::write(unproven.path().join(CREATING_FILE), b"unexpected").unwrap();
    let unproven = Started::of(start_in(unproven.path(), &Arc::default()), unproven).await;
    // What stopped that start has gone since, so a button that started again would change the stage.
    fs::remove_file(unproven.folder.path().join(CREATING_FILE)).unwrap();
    let (closing, _) = Started::without_its_key(&Arc::default()).await;
    closing.holder.ask_to_close();
    let (asked, key) = Started::without_its_key(&Arc::default()).await;
    for started in [&setup, &open, &unproven, &closing] {
        let stage = started.holder.stage();
        for typed in ["1", key.as_str()] {
            assert_goes_to_the_start_page(&started.try_key(typed).await, "a key");
        }
        assert_goes_to_the_start_page(&started.say_lost().await, "no key");
        assert_eq!(started.holder.stage(), stage);
    }
    for page in ["recovery", "recovery-lost"] {
        assert_goes_to_the_start_page(&asked.get(page).await, page);
        assert_eq!(asked.holder.stage(), ASKED, "{page}");
    }
}

/// FOUND-11, FR-021 (break: a button works without the cookie or the form token).
#[tokio::test]
async fn a_request_that_is_no_form_of_meeps_tries_nothing() {
    let (started, key) = Started::without_its_key(&Arc::default()).await;
    let meep = &started.meep;
    for page in ["recovery", "recovery-lost"] {
        let post = with_target(meep.ask("POST"), meep.target(page));
        let typed = format!("recovery_key={}", key.replace(' ', "+"));
        assert_refused(meep, &with_body(post.clone(), typed), "no form token").await;
        assert_refused(meep, &with_cookies(post, Vec::new()), "no cookie").await;
    }
    assert_eq!(started.holder.stage(), ASKED);
}

/// 010:FR-040, FOUND-11 and card 5's "no autofill" (breaks: a form that is on as sent or has no token; the second button
/// sends what stands in the field; a field that a browser fills in, remembers, corrects or sends away to check, continue
/// or translate it; a page that comes back with Back does not ask Meep again, or keeps what was typed).
#[tokio::test]
async fn every_form_is_off_as_sent_and_a_browser_keeps_nothing_typed() {
    let (started, _) = Started::without_its_key(&Arc::default()).await;
    let asked = started.start_page().await;
    let mistake = started.try_key("1").await.body_text();
    let token = format!(
        "name=\"form_token\" value=\"{}\"",
        started.meep.browser.form_token
    );
    for page in [&asked, &mistake] {
        assert_eq!(page.matches("<form").count(), 3);
        for (action, rest) in [
            ("recovery", " data-when-back=\"./\""),
            ("recovery-lost", ""),
            ("close", ""),
        ] {
            let start =
                format!("<form method=\"post\" action=\"{action}\" autocomplete=\"off\"{rest}>");
            let form = between(page, &start, "</form>").expect("the form");
            let fields = "<fieldset disabled data-off-until-checked>";
            let inside = between(form, fields, "</fieldset>").expect("its fields");
            assert!(inside.contains(&token), "{action}");
            assert_eq!(inside.contains("<textarea"), action == "recovery");
        }
        let field = between(page, "<textarea", ">").expect("the field");
        for setting in [
            "autocomplete=\"off\"",
            "autocorrect=\"off\"",
            "autocapitalize=\"off\"",
            "spellcheck=\"false\"",
            "writingsuggestions=\"false\"",
            "translate=\"no\"",
            "data-forget-typed",
        ] {
            assert!(field.contains(setting), "{setting}");
        }
        for id in [MessageId::FormNeedsJavascript, MessageId::PageCheckFailed] {
            assert_eq!(page.matches(&words(id)).count(), 1, "{}", id.as_str());
        }
        let script = between(page, "<script src=\"shown_once.js\" ", "></script>").expect("it");
        assert!(script.ends_with(" defer"));
    }
    assert_eq!(started.get("shown_once.js").await.status, 200);
    let reason = format!(
        "<p data-until-left>{}</p>",
        words(MessageId::StoreNeedsRecoveryKey)
    );
    assert!(asked.contains(&reason));
}

/// SEC-05 item 2 (break: what was typed is put into the page as it is).
#[tokio::test]
async fn typed_markup_stays_text() {
    let (started, _) = Started::without_its_key(&Arc::default()).await;
    let calm = started.try_key("x").await.body_text();
    let typed = "</textarea><script>alert(\"x\")</script><img src='y'>";
    let page = started.try_key(typed).await.body_text();
    for mark in ['<', '>', '"', '\''] {
        assert_eq!(page.matches(mark).count(), calm.matches(mark).count());
    }
}

/// D163, FR-043 (breaks: the page that asks for the key does not warn; the warning is gone from an answer that shows
/// the page again, or from the open store).
#[tokio::test]
async fn the_recovery_page_and_its_answers_warn_of_a_sync_folder() {
    for (check, warns) in sync_checks() {
        let (started, key) = Started::without_its_key(&Arc::default()).await;
        let started = started.checked(check).await;
        assert_warns_of_sync(&started.start_page().await, warns, "asked");
        let mistyped = started.try_key("1").await;
        assert_eq!(mistyped.status, 200);
        assert_warns_of_sync(&mistyped.body_text(), warns, "mistyped");
        assert_goes_to_the_start_page(&started.try_key(&key).await, "the right key");
        assert_warns_of_sync(&started.start_page().await, warns, "open");
    }
}
