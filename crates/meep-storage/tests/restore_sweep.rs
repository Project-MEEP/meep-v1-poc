//! M6b, the eventual half of M6 (owner decisions D190 and D198; 7c2b3 addendum section 3 items 1 to 3,
//! addendum 2 section B): a start that finds nothing of a restore in the store folder removes every
//! keychain entry a restore here made or replaced (`restored-keys/`) whose store id matches no kept store
//! (the live store and each safety copy), and removes nothing when it cannot tell.
//! On the persistence model with real slot files (`support::recovery_kit`). Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/model_keys.rs"]
mod model_keys;
#[path = "support/recovery_kit.rs"]
mod recovery_kit;
#[path = "support/restore_kit.rs"]
mod restore_kit;

use meep_core::ids::StoreId;
use meep_storage::keychain::{KeyStore, StoreIds};
use meep_storage::restore::at_start::{Proceed, at_start};
use model_keys::ModelKeys;
use recovery_kit::{list_restored_keys, made, root, settled};
use restore_kit::{IdKeys, THIS};
use std::collections::BTreeSet;

fn set(ids: &[StoreId]) -> BTreeSet<StoreId> {
    ids.iter().copied().collect()
}

/// M6b, D190 (break SW1: no sweep at start): the entries of the live store and of an earlier safety
/// copy are kept; an entry a restore here listed and no kept store uses (a restore's new store whose
/// delete a power loss undid, or the old store of a safety copy removed by hand) is removed. The computer
/// id is never listed.
#[test]
fn a_start_removes_entries_no_kept_store_uses() {
    let live = made(b"synthetic live store.db");
    let copy = made(b"synthetic safety copy store.db");
    let orphan = StoreId::new();
    let fs = settled(&live, &copy);
    list_restored_keys(&fs, &[copy.id, live.id, orphan]);
    let before = fs.tree();
    let keys = ModelKeys::new(None, Some(THIS), &[live.id, copy.id, orphan]);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&[live.id, copy.id]));
    assert_eq!(fs.tree(), before, "the sweep changes no file");
    assert_eq!(keys.computer(), Some(THIS));
}

/// D198, SWEEP-01 (break SW4: an entry no restore here listed swept too): another Meep folder on this
/// computer keeps its entry, whatever this folder's list holds. Only a store id a restore here listed is
/// removed. A missing list removes nothing, and neither does a name in it that is not a store id.
#[test]
fn another_folders_entry_survives_a_start_that_sweeps() {
    let live = made(b"synthetic live store.db");
    let copy = made(b"synthetic safety copy store.db");
    let (elsewhere, orphan) = (StoreId::new(), StoreId::new());
    let all = [live.id, copy.id, elsewhere, orphan];
    let fs = settled(&live, &copy);
    list_restored_keys(&fs, &[copy.id, live.id, orphan]);
    fs.put("restored-keys/desktop.ini", b"not a store id");
    let keys = ModelKeys::new(None, Some(THIS), &all);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&[live.id, copy.id, elsewhere]));
    // No list at all, and one whose only name is no store id.
    let fs = settled(&live, &copy);
    let keys = ModelKeys::new(None, Some(THIS), &all);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&all), "no list");
    list_restored_keys(&fs, &[]);
    fs.put("restored-keys/desktop.ini", b"not a store id");
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&all), "no store id in the list");
}

/// M6b, D190 (break SW2: a safety copy whose slot file does not read is passed over): the sweep deletes
/// nothing when it cannot tell which stores are kept, or what the keychain holds: a keychain that cannot
/// list (the default, as a platform without search), a safety copy or live store whose `store.keys`
/// does not read, or a restore folder still in the store folder.
#[test]
fn the_sweep_deletes_nothing_when_it_cannot_tell() {
    let live = made(b"synthetic live store.db");
    let copy = made(b"synthetic safety copy store.db");
    let orphan = StoreId::new();
    let all = [live.id, copy.id, orphan];
    // A keychain that cannot list.
    let fs = settled(&live, &copy);
    list_restored_keys(&fs, &all);
    let keys = ModelKeys::new(None, Some(THIS), &all);
    keys.cannot_list.set(true);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&all), "cannot list");
    // A safety copy whose slot file does not read.
    let fs = settled(&live, &copy);
    list_restored_keys(&fs, &all);
    fs.put_dir("safety/20210101T000000Z");
    fs.put("safety/20210101T000000Z/store.keys", b"not a slot file");
    let keys = ModelKeys::new(None, Some(THIS), &all);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&all), "a copy that does not read");
    // The live store's slot file does not read.
    let fs = model_fs::ModelFs::new(root());
    fs.put("store.db", &live.db);
    fs.put("store.keys", b"not a slot file");
    list_restored_keys(&fs, &all);
    fs.put_dir("safety");
    fs.put_dir("safety/20200101T000000Z");
    fs.put("safety/20200101T000000Z/store.keys", &copy.keys);
    let keys = ModelKeys::new(None, Some(THIS), &all);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&all), "a live store that does not read");
    // A stray restore folder beside the store.
    let fs = settled(&live, &copy);
    list_restored_keys(&fs, &all);
    fs.put_dir("restore.staging");
    let keys = ModelKeys::new(None, Some(THIS), &all);
    assert!(matches!(
        at_start(&fs, root(), &keys),
        Ok(Proceed::BesideStrayFolder(_))
    ));
    assert_eq!(keys.entries(), set(&all), "a restore folder");
}

/// D190, the provided default (break SW3: the default lists nothing instead of "cannot tell"): a key
/// store that keeps no listing answers "cannot tell", never an empty list, so nothing is swept on it.
#[test]
fn a_key_store_that_cannot_list_says_cannot_tell() {
    assert_eq!(IdKeys::with(Some(THIS)).store_ids(), StoreIds::CannotTell);
}

#[test]
fn no_keychain_sweep_without_the_live_database() {
    let live = made(b"synthetic");
    let all = [live.id, StoreId::new()];
    let fs = model_fs::ModelFs::new(root());
    fs.put("store.keys", &live.keys);
    list_restored_keys(&fs, &all);
    let keys = ModelKeys::new(None, Some(THIS), &all);
    assert_eq!(at_start(&fs, root(), &keys), Ok(Proceed::Normally));
    assert_eq!(keys.entries(), set(&all));
}
