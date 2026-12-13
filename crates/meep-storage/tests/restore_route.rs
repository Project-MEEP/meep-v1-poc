//! `route()`, the restore's one routing function, as a decision table (spec 002 T095; WDP-7c
//! Revision 5 section 3, V5, D3; build criteria R1, R4, R5). One test per row, the completeness
//! and reachability tests over every input class, and the precedence rule R4. Synthetic values only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/model_fs.rs"]
mod model_fs;
#[path = "support/restore_kit.rs"]
mod restore_kit;

use meep_core::errors::RestoreFolder;
use meep_storage::restore::at_start::{Proceed, at_start};
use meep_storage::restore::observe::{DirFile, LogFile, Observed, OldFile, StagedFile, StoreFiles};
use meep_storage::restore::record::{self, Phase, RecordRead};
use meep_storage::restore::route::{
    Action, ComputerIdRead, KeychainState, Row, Which, first_match, route,
};
use model_fs::ModelFs;
use restore_kit::{IdKeys, NEW_DB, NEW_KEYS, OTHER, THIS};
use std::collections::BTreeSet;
use std::path::Path;

const PHASES: [Phase; 6] = [
    Phase::Prepared,
    Phase::Staged,
    Phase::Swapping,
    Phase::Committed,
    Phase::RollingBack,
    Phase::Done,
];
const ROLLBACK_PHASES: [Phase; 4] = [
    Phase::Prepared,
    Phase::Staged,
    Phase::Swapping,
    Phase::RollingBack,
];
const DIR: [DirFile; 4] = [
    DirFile::Absent,
    DirFile::Old,
    DirFile::New,
    DirFile::Present,
];
const OLD: [OldFile; 3] = [OldFile::Absent, OldFile::Old, OldFile::Present];
const STAGED: [StagedFile; 3] = [StagedFile::Absent, StagedFile::New, StagedFile::Present];

fn valid(phase: Phase, adopted: bool) -> RecordRead {
    let mut r = restore_kit::record(7, phase, THIS);
    r.adopted_by_recovery_key = adopted;
    RecordRead::Valid(r)
}

/// Every record class: none, unreadable, too new, and each phase, adopted or not.
fn records() -> Vec<RecordRead> {
    let mut out = vec![RecordRead::None, RecordRead::Unreadable, RecordRead::TooNew];
    for phase in PHASES {
        for adopted in [false, true] {
            out.push(valid(phase, adopted));
        }
    }
    out
}

/// Every computer-id class: this computer's, another's, none; each with the keychain available
/// or not.
fn computers() -> Vec<(ComputerIdRead, KeychainState)> {
    let mut out = Vec::new();
    for id in [
        ComputerIdRead::Found(THIS),
        ComputerIdRead::Found(OTHER),
        ComputerIdRead::Missing,
    ] {
        for keychain in [KeychainState::Available, KeychainState::Unavailable] {
            out.push((id, keychain));
        }
    }
    out
}

fn folders<T: Copy>(states: &[T]) -> Vec<Option<StoreFiles<T>>> {
    let mut out = vec![None];
    for db in states {
        for keys in states {
            out.push(Some(StoreFiles {
                db: *db,
                keys: *keys,
            }));
        }
    }
    out
}

/// Every evidence class: each store file in `dir`, `restore.old/` and `restore.staging/` in each
/// of its states, and each restore folder absent or present.
fn observations() -> Vec<Observed> {
    let mut out = Vec::new();
    for db in DIR {
        for keys in DIR {
            for old in folders(&OLD) {
                for staging in folders(&STAGED) {
                    out.push(Observed {
                        dir: StoreFiles { db, keys },
                        old,
                        staging,
                        log: None,
                    });
                }
            }
        }
    }
    out
}

/// An old store in place in `dir`, and nothing else.
fn intact() -> Observed {
    Observed {
        dir: StoreFiles {
            db: DirFile::Old,
            keys: DirFile::Old,
        },
        old: None,
        staging: None,
        log: None,
    }
}

fn present() -> Observed {
    Observed {
        dir: StoreFiles {
            db: DirFile::Present,
            keys: DirFile::Present,
        },
        old: None,
        staging: None,
        log: None,
    }
}

fn here() -> (ComputerIdRead, KeychainState) {
    (ComputerIdRead::Found(THIS), KeychainState::Available)
}

fn first(
    record: &RecordRead,
    observed: &Observed,
    (computer, keychain): (ComputerIdRead, KeychainState),
) -> (Row, Action) {
    first_match(record, observed, computer, keychain).expect("a first match")
}

/// R1, V5: every input class has a first match in the table, and `route` returns that row's
/// action. The classes: 15 record classes x 6 computer-id classes x 1,600 evidence classes.
#[test]
fn route_has_a_first_match_for_every_input_class() {
    let mut cases = 0usize;
    let mut unmatched = 0usize;
    for record in records() {
        for observed in observations() {
            for (computer, keychain) in computers() {
                cases += 1;
                match first_match(&record, &observed, computer, keychain) {
                    Some((_, action)) => {
                        assert_eq!(route(&record, &observed, computer, keychain), action);
                    }
                    None => unmatched += 1,
                }
            }
        }
    }
    assert_eq!(cases, 15 * 6 * 16 * 10 * 10);
    assert_eq!(unmatched, 0, "inputs with no first match");
}

/// R1: every row of the table is the first match for some input.
#[test]
fn every_route_row_is_reachable() {
    let mut reached = BTreeSet::new();
    for record in records() {
        for observed in observations() {
            for (computer, keychain) in computers() {
                if let Some((row, _)) = first_match(&record, &observed, computer, keychain) {
                    reached.insert(row);
                }
            }
        }
    }
    let all: BTreeSet<Row> = Row::ALL.iter().copied().collect();
    assert_eq!(reached, all);
}

/// Row 1 (N21): a record from a newer Meep is refused first, whatever else is there.
#[test]
fn a_too_new_record_refuses_first() {
    let stranded = Observed {
        dir: StoreFiles {
            db: DirFile::Absent,
            keys: DirFile::Absent,
        },
        old: Some(StoreFiles {
            db: OldFile::Present,
            keys: OldFile::Present,
        }),
        staging: None,
        log: None,
    };
    for computer in computers() {
        assert_eq!(
            first(&RecordRead::TooNew, &stranded, computer),
            (Row::TooNew, Action::RefuseTooNew)
        );
    }
}

/// Row 2 (D1, V3 a): an unreadable record is refused, never read as "no record".
#[test]
fn an_unreadable_record_refuses() {
    for computer in computers() {
        assert_eq!(
            first(&RecordRead::Unreadable, &present(), computer),
            (Row::Unreadable, Action::RefuseRecordUnreadable)
        );
    }
}

/// Row 3 (D157 b): a record below Done written on another computer is refused, at every phase.
#[test]
fn a_record_from_another_computer_refuses() {
    for phase in PHASES.into_iter().filter(|p| *p != Phase::Done) {
        for keychain in [KeychainState::Available, KeychainState::Unavailable] {
            assert_eq!(
                first(
                    &valid(phase, false),
                    &intact(),
                    (ComputerIdRead::Found(OTHER), keychain)
                ),
                (Row::OtherComputer, Action::RefuseOtherComputer),
                "{phase:?}"
            );
        }
    }
}

/// Row 4 (D3, V4): a Done record from another computer opens normally, and the start leaves the
/// record and this keychain untouched.
#[test]
fn a_done_record_from_another_computer_opens_normally_untouched() {
    for adopted in [false, true] {
        assert_eq!(
            first(
                &valid(Phase::Done, adopted),
                &present(),
                (ComputerIdRead::Found(OTHER), KeychainState::Available)
            ),
            (Row::DoneElsewhere, Action::OpenNormally)
        );
    }
    // Through the start: an older generation beside it is not swept, nothing is deleted from
    // this keychain, and no computer id is made.
    let dir = Path::new("store");
    let fs = ModelFs::new(dir);
    fs.put("store.db", NEW_DB);
    fs.put("store.keys", NEW_KEYS);
    let mut done = restore_kit::record(4, Phase::Done, THIS);
    done.keychain_pending = vec![done.new_store_id];
    let committed = restore_kit::record(3, Phase::Committed, THIS);
    fs.put(&record::file_name(3), &record::encode(&committed).unwrap());
    fs.put(&record::file_name(4), &record::encode(&done).unwrap());
    let before = fs.tree();
    let keys = IdKeys::with(Some(OTHER));
    assert_eq!(at_start(&fs, dir, &keys), Ok(Proceed::BesideRecord));
    assert_eq!(fs.tree(), before);
    assert_eq!(keys.calls(), ["computer_id"]);
}

/// Row 5 (Rev 5 section 3, W1, N7): evidence that contradicts the phase refuses. In a rollback
/// phase, an unidentified file in `dir`, or an old file proven nowhere; in Committed, a store file
/// missing from `dir`.
#[test]
fn evidence_that_contradicts_the_phase_refuses() {
    let unidentified = Observed {
        dir: StoreFiles {
            db: DirFile::Present,
            keys: DirFile::Old,
        },
        old: None,
        staging: None,
        log: None,
    };
    let lost = Observed {
        dir: StoreFiles {
            db: DirFile::Old,
            keys: DirFile::New,
        },
        old: Some(StoreFiles {
            db: OldFile::Absent,
            keys: OldFile::Absent,
        }),
        staging: None,
        log: None,
    };
    let aside_unidentified = Observed {
        dir: StoreFiles {
            db: DirFile::Old,
            keys: DirFile::Absent,
        },
        old: Some(StoreFiles {
            db: OldFile::Absent,
            keys: OldFile::Present,
        }),
        staging: None,
        log: None,
    };
    for phase in ROLLBACK_PHASES {
        for observed in [&unidentified, &lost, &aside_unidentified] {
            assert_eq!(
                first(&valid(phase, false), observed, here()),
                (Row::Contradicted, Action::RefuseInconsistent),
                "{phase:?} {observed:?}"
            );
        }
    }
    let half = Observed {
        dir: StoreFiles {
            db: DirFile::Present,
            keys: DirFile::Absent,
        },
        old: None,
        staging: None,
        log: None,
    };
    assert_eq!(
        first(&valid(Phase::Committed, false), &half, here()),
        (Row::Contradicted, Action::RefuseInconsistent)
    );
}

/// Row 6 (D157 b, Y3, Y2): no computer id, an unavailable keychain, or another id on a record
/// this computer adopted takes the recovery-key path, for the store the phase routes to.
#[test]
fn no_computer_id_takes_the_key_path_for_the_routed_store() {
    let cannot_tell = [
        (ComputerIdRead::Missing, KeychainState::Available),
        (ComputerIdRead::Missing, KeychainState::Unavailable),
        (ComputerIdRead::Found(THIS), KeychainState::Unavailable),
    ];
    for computer in cannot_tell {
        for phase in ROLLBACK_PHASES {
            assert_eq!(
                first(&valid(phase, false), &intact(), computer),
                (Row::KeyPath, Action::AskRecoveryKey(Which::Old))
            );
        }
        assert_eq!(
            first(&valid(Phase::Committed, false), &present(), computer),
            (Row::KeyPath, Action::AskRecoveryKey(Which::New))
        );
    }
    assert_eq!(
        first(
            &valid(Phase::Swapping, true),
            &intact(),
            (ComputerIdRead::Found(OTHER), KeychainState::Available)
        ),
        (Row::KeyPath, Action::AskRecoveryKey(Which::Old))
    );
}

/// Row 7 (Rev 5 section 2, R2, W5): a rollback phase whose every old file is proven by hash in
/// `dir` or in `restore.old/` rolls back, whatever staging holds.
#[test]
fn a_provable_old_store_rolls_back() {
    let provable = [
        (DirFile::Old, OldFile::Absent),
        (DirFile::Old, OldFile::Old),
        (DirFile::Absent, OldFile::Old),
        (DirFile::New, OldFile::Old),
    ];
    for phase in ROLLBACK_PHASES {
        for (d, o) in provable {
            for staging in folders(&STAGED) {
                let observed = Observed {
                    dir: StoreFiles { db: d, keys: d },
                    old: Some(StoreFiles { db: o, keys: o }),
                    staging,
                    log: None,
                };
                assert_eq!(
                    first(&valid(phase, false), &observed, here()),
                    (Row::RollBack, Action::RollBack)
                );
            }
        }
    }
}

/// Row 8 (Z4): Committed rolls forward when `dir` holds the store files (presence only: X1, Z7).
#[test]
fn committed_rolls_forward() {
    for old in folders(&OLD) {
        let observed = Observed { old, ..present() };
        assert_eq!(
            first(&valid(Phase::Committed, false), &observed, here()),
            (Row::RollForward, Action::RollForward)
        );
    }
}

/// Row 9 (Rev 5 section 2, D3): Done finishes its keychain work; a Done record never takes the key
/// path, which is for records below Done.
#[test]
fn done_finishes() {
    for computer in [
        here(),
        (ComputerIdRead::Missing, KeychainState::Available),
        (ComputerIdRead::Missing, KeychainState::Unavailable),
    ] {
        assert_eq!(
            first(&valid(Phase::Done, false), &present(), computer),
            (Row::FinishDone, Action::FinishDone)
        );
    }
}

/// Row 10 (N2, R5): no record, and a restore folder holding ANY store file `dir` lacks, refuses and
/// names the folder; `restore.old/` is named first.
#[test]
fn a_stranded_store_file_refuses_and_names_its_folder() {
    let only =
        |old: Option<StoreFiles<OldFile>>, staging: Option<StoreFiles<StagedFile>>| Observed {
            dir: StoreFiles {
                db: DirFile::Present,
                keys: DirFile::Absent,
            },
            old,
            staging,
            log: None,
        };
    let keys_aside = Some(StoreFiles {
        db: OldFile::Absent,
        keys: OldFile::Present,
    });
    let keys_staged = Some(StoreFiles {
        db: StagedFile::Absent,
        keys: StagedFile::Present,
    });
    let cases = [
        (only(keys_aside, None), RestoreFolder::Old),
        (only(None, keys_staged), RestoreFolder::Staging),
        (only(keys_aside, keys_staged), RestoreFolder::Old),
    ];
    for (observed, folder) in cases {
        for computer in computers() {
            assert_eq!(
                first(&RecordRead::None, &observed, computer),
                (Row::Stranded, Action::RefuseOldStranded { folder })
            );
        }
    }
}

/// Row 11 (R7 of Rev 3, V3 b): no record, and a restore folder holding only files `dir` also has,
/// or none, is left alone: the store opens beside it.
#[test]
fn a_stray_folder_is_left_and_the_store_opens() {
    let empty_staging = Observed {
        staging: Some(StoreFiles {
            db: StagedFile::Absent,
            keys: StagedFile::Absent,
        }),
        ..present()
    };
    let same_files_aside = Observed {
        old: Some(StoreFiles {
            db: OldFile::Present,
            keys: OldFile::Present,
        }),
        ..present()
    };
    assert_eq!(
        first(&RecordRead::None, &empty_staging, here()),
        (
            Row::Stray,
            Action::LeaveStrayFolder {
                folder: RestoreFolder::Staging
            }
        )
    );
    assert_eq!(
        first(&RecordRead::None, &same_files_aside, here()),
        (
            Row::Stray,
            Action::LeaveStrayFolder {
                folder: RestoreFolder::Old
            }
        )
    );
}

/// Row 12: no record and no restore folder: open normally.
#[test]
fn no_record_and_no_restore_folder_opens_normally() {
    for observed in [present(), intact()] {
        for computer in computers() {
            assert_eq!(
                first(&RecordRead::None, &observed, computer),
                (Row::Normal, Action::OpenNormally)
            );
        }
    }
}

/// Row 13 (functional escalation): what no row covers refuses. A Done record whose store is not
/// in `dir` matches no row.
#[test]
fn the_escalation_row_refuses_what_no_row_covers() {
    let half = Observed {
        dir: StoreFiles {
            db: DirFile::Present,
            keys: DirFile::Absent,
        },
        old: None,
        staging: None,
        log: None,
    };
    assert_eq!(
        first(&valid(Phase::Done, false), &half, here()),
        (Row::Escalation, Action::RefuseInconsistent)
    );
}

/// R4: evidence refusals are tried before the recovery-key path, so the owner is never asked for a
/// key only to be refused. Over the whole input space: whenever the key path is chosen, the
/// evidence row would not have refused.
#[test]
fn evidence_refusals_come_before_the_key_path() {
    let contradicted = Observed {
        dir: StoreFiles {
            db: DirFile::Present,
            keys: DirFile::Old,
        },
        old: None,
        staging: None,
        log: None,
    };
    assert_eq!(
        first(
            &valid(Phase::Swapping, false),
            &contradicted,
            (ComputerIdRead::Missing, KeychainState::Available)
        ),
        (Row::Contradicted, Action::RefuseInconsistent)
    );
    for record in records() {
        for observed in observations() {
            let asked = first_match(
                &record,
                &observed,
                ComputerIdRead::Missing,
                KeychainState::Available,
            );
            let known = first_match(
                &record,
                &observed,
                ComputerIdRead::Found(THIS),
                KeychainState::Available,
            );
            if matches!(asked, Some((Row::KeyPath, _))) {
                assert!(
                    !matches!(known, Some((Row::Contradicted | Row::Escalation, _))),
                    "{record:?} {observed:?}"
                );
            }
        }
    }
}

/// Revision 5 section 3, X1, Z7, V6: `observe` identifies a store file by hash only while the
/// record is below Committed (no store has been opened since the hashes were taken); from
/// Committed on, and with no record, presence only. In `restore.old/` only the old hash identifies
/// a file, in staging only the staged hash. Side files are never evidence.
#[test]
fn observe_identifies_by_hash_only_below_committed() {
    use meep_storage::restore::observe::observe;
    use restore_kit::{OLD_DB, OLD_KEYS};
    let dir = Path::new("store");
    let fs = ModelFs::new(dir);
    fs.put("store.db", OLD_DB);
    fs.put("store.keys", b"not the recorded old keys");
    fs.put("store.db-wal", b"synthetic wal");
    fs.put_dir("restore.old");
    fs.put("restore.old/store.keys", OLD_KEYS);
    fs.put("restore.old/store.db", NEW_DB);
    fs.put_dir("restore.staging");
    fs.put("restore.staging/store.keys", NEW_KEYS);
    fs.put("restore.staging/store.db", OLD_DB);
    let hashed = Observed {
        dir: StoreFiles {
            db: DirFile::Old,
            keys: DirFile::Present,
        },
        old: Some(StoreFiles {
            db: OldFile::Present,
            keys: OldFile::Old,
        }),
        staging: Some(StoreFiles {
            db: StagedFile::Present,
            keys: StagedFile::New,
        }),
        log: None,
    };
    let unhashed = Observed {
        dir: StoreFiles {
            db: DirFile::Present,
            keys: DirFile::Present,
        },
        old: Some(StoreFiles {
            db: OldFile::Present,
            keys: OldFile::Present,
        }),
        staging: Some(StoreFiles {
            db: StagedFile::Present,
            keys: StagedFile::Present,
        }),
        log: None,
    };
    for phase in [Phase::Staged, Phase::Swapping, Phase::RollingBack] {
        assert_eq!(
            observe(&fs, dir, &valid(phase, false)).unwrap(),
            hashed,
            "{phase:?}"
        );
    }
    for read in [
        valid(Phase::Committed, false),
        valid(Phase::Done, false),
        RecordRead::None,
    ] {
        assert_eq!(observe(&fs, dir, &read).unwrap(), unhashed, "{read:?}");
    }
}

/// D197 (break RT17: the log not part of the evidence): a record that names a damaged store's log needs
/// it proven as it needs the other two files: by its hash, in the store folder or in `restore.old/`.
/// Anything else contradicts the phase, before a recovery key is asked for (R4).
#[test]
fn a_recorded_log_is_proven_like_the_other_files() {
    let with = |dir: DirFile, old: OldFile| Observed {
        log: Some(LogFile { dir, old }),
        ..intact()
    };
    for phase in ROLLBACK_PHASES {
        for (dir, old) in [
            (DirFile::Old, OldFile::Absent),
            (DirFile::Old, OldFile::Old),
            (DirFile::Absent, OldFile::Old),
        ] {
            assert_eq!(
                first(&valid(phase, false), &with(dir, old), here()),
                (Row::RollBack, Action::RollBack),
                "{phase:?} {dir:?} {old:?}"
            );
        }
        for (dir, old) in [
            (DirFile::Absent, OldFile::Absent),
            (DirFile::Present, OldFile::Old),
            (DirFile::Present, OldFile::Absent),
            (DirFile::Absent, OldFile::Present),
        ] {
            for computer in [here(), (ComputerIdRead::Missing, KeychainState::Available)] {
                assert_eq!(
                    first(&valid(phase, false), &with(dir, old), computer),
                    (Row::Contradicted, Action::RefuseInconsistent),
                    "{phase:?} {dir:?} {old:?}"
                );
            }
        }
    }
}

/// D197, V6 (break OB3: the log looked at whatever the record says): `observe` looks at a log only where
/// the record names its hash and hashes are still valid; otherwise it is never evidence.
#[test]
fn observe_sees_the_log_only_when_the_record_names_it() {
    use meep_storage::restore::observe::observe;
    use restore_kit::{OLD_DB, OLD_KEYS, sha};
    const LOG: &[u8] = b"synthetic old store.db-wal";
    let dir = Path::new("store");
    let fs = ModelFs::new(dir);
    fs.put("store.db", OLD_DB);
    fs.put("store.keys", OLD_KEYS);
    fs.put("store.db-wal", b"another log");
    fs.put_dir("restore.old");
    fs.put("restore.old/store.db-wal", LOG);
    let mut naming = restore_kit::record(2, Phase::Swapping, THIS);
    naming.old_files.log = Some(sha(LOG));
    assert_eq!(
        observe(&fs, dir, &RecordRead::Valid(naming.clone()))
            .unwrap()
            .log,
        Some(LogFile {
            dir: DirFile::Present,
            old: OldFile::Old
        })
    );
    naming.phase = Phase::Committed;
    for read in [
        RecordRead::Valid(naming),
        valid(Phase::Swapping, false),
        RecordRead::None,
    ] {
        assert_eq!(observe(&fs, dir, &read).unwrap().log, None, "{read:?}");
    }
}
