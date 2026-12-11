# Meep-Directive-ORC_7c2b3 addendum

**Status: issued for 7c2b3; answered.** Q1 the owner texts: D199, in the wording of `contracts/owner-messages.md`. Q2: D195. Q3 the model check runs in the `unit` job (desk ruling). Q4: D196. Q5 Linux keychain listing: proven from source, known issue KEYLIST-01.

Base: main 2f2ea68 (after #159 7c2b2, #158 ERR-01, #206). The design of record stays `docs/directives/Meep-Directive-ORC_2026-12-09_0632-CT.md` sections 4, 5 (7c2b3 rows), 8, 10, Q3 to Q9 and EXE's review. This addendum lists only what changed since, what 7c2b2 already built, and what is still open. Plan item 7c2b3 (D180), issue #167.

## 1. Already built in 7c2b2 (do not rebuild)
- Start-up `RollBack` for a Prepared or Staged record with nothing in `restore.old/`, and `FinishDone` (STANDIN-01 narrowed).
- `Undone::KeychainPending { generation, left }`; prepare writes above a rewritten Done record (#160).
- `RestoreRefusal::message()`: a refusal not reopened shows `restore-not-undone` (desk condition, D185/D188).
- Another computer's Done record refuses a restore here, untouched (D188, break DN1).
- `Cause::SqliteAt` / `OpenStep` diagnostics (STORE-CREATE-01, #162; ERR-01 item 3, D191).
- The D165 type-back in fixed buffers (#161, D193).

## 2. What 7c2b3 builds (unchanged from section 4 except as marked)
`restore_commit` C0 to C2, the immutable=1 safety-copy verify (Q3, test `the_safety_copy_verify_writes_nothing`, break M15), Committed, F-s1 to F-s3, Done; start recovery for the rest: rollback after the swap began (Swapping, RollingBack with `restore.old/`), `RollForward` with Z7 (`store_id` and the safety folder; closes Z7-DEFER #202), the recovery-key path and adoption (Y2 to Y4, Z3); the model check M1 to M15 with a second crash inside recovery; the remaining kill rows; DL34 (ii) a full disk after Committed (break C1).

## 3. Changed since the directive
1. **M6 split (D190).** Section 4's "exactly one keychain entry per kept store" is replaced:
   - **M6a (hard, in the model check):** every kept store opens: with its keychain entry, or with the recovery key the owner confirmed in this restore (D165). MC8 is re-aimed at M6a.
   - **M6b (eventual):** an entry whose store id matches no kept store (the live store and each `safety/<UTC>/`) is removed at a later start. The model checks "eventually one per kept store" after a clean start, not at the crash.
   - T095 rows MC8, I4, I10, I13, I31, I36 move from M6 to M6a/M6b as in the invariant map, which this addendum amends.
2. **V10 strict (D189).** The model keychain loses any finished set or delete as well as an in-flight call. M6a must hold under it; M6b is checked only after a start with no crash.
3. **Listing the keychain for M6b (research, Verified for Windows and macOS).** keyring-core 1.1.0's `CredentialStoreApi::search` exists and is optional (`NotSupportedByStore` by default); windows-native-keyring-store 1.1.0 and apple-native-keyring-store 1.0.2 support it; Linux (zbus-secret-service-keyring-store 1.0.1) is **Not verified**. Build: `KeyStore::store_ids()` with a default of "cannot tell"; `OsKeyStore` implements it through the store's `search` filtered to service `meep`, excluding `meep-computer-id`. A platform answering `NotSupportedByStore` gets a known-issues row and no sweep (D190: "platforms that can't list them get a known-issue row"). The prototype must prove the Linux answer, not assume it. No `unsafe`, no new dependency (keyring-core is direct).
4. **Key dependencies (D190, the check the owner asked for).** An entry is only the slot-wrapping key; it opens a file only with a `store.keys` of the same store id. Backups are plaintext (FOUND-02) and need no key.

   | Copy | Opened by | Can an orphaned entry unlock it? |
   |---|---|---|
   | Live store after restore | new entry `meep/<new id>`, or the new recovery key | No |
   | Safety copy `safety/<UTC>/` | the old entry (kept on purpose while the copy is kept, D161), or the old recovery key | Not while the copy is kept (the entry is not orphaned). If the folder is removed by hand, the entry becomes orphaned and **still opens any other copy of that old store.db and store.keys** (an OS backup, a synced folder) |
   | Backup archive | none (plaintext) | Not applicable |
   | Staged store `restore.staging/` | the `new_store_id` entry, or the new recovery key | Only if a rollback's delete failed (pending, Y5) and the staged files survived; rollback deletes staged names by hash |

   **Finding for the desk (security, per D190):** a leftover entry for a hand-removed safety copy is a live key for any out-of-Meep copy of that store. Exposure needs both the files and the same OS user's keychain, and the same user can already read the plaintext backups, so the added risk is small; M6b's sweep removes it at the next start where listing works. Recommend: record it, no new control.
5. **The model check in CI (Q5), changed.** The `unit` job already runs `cargo test -p meep-storage --features failpoints` on Linux. A failpoints-gated `restore_model` test runs there with **no `.github/` change**. Recommend that, with the measured runtime in the PR; Windows and macOS keep the kill rows (real file systems). A separate job with a timeout is an owner card (`.github/`), only if the runtime makes `unit` too slow.
6. **SPACE-01 (#165).** The product free-space adapter is needed only where the shell composes a restore. 7c2b3 has no shell page (plan row 7c2b3 names none), so the adapter waits for the item that adds restore to the shell. fs4 1.1.1 (MIT OR Apache-2.0, `available_space(path) -> io::Result<u64>`) would add a second windows-sys (0.101 beside 0.61.2; `multiple-versions = "warn"`): an owner card when that item comes.
7. **Start-up texts (#164).** A start whose rollback or roll-forward fails must not show `save-failed`. 7c2b3 adds start-up recovery outcomes with their own texts (below).

## 4. Owner texts 7c2b3 needs (none in the repo yet)
Directive section 9 calls three of these "already in the batch", but no Confirmed text or code exists in the repo:
- `restore-replaced` (A1): the success text after Done (D160 amended).
- `E-RESTORE-NO-SAFETY-COPY`: the verify (M13) failed; rolled back, nothing changed.
- `E-RESTORE-CANNOT-TELL`: the key path cannot tell which store a record belongs to.
- The recovery-key adoption prompts (`AskRecoveryKey(Old)` / `(New)`).
- Start recovery outcomes: rollback finished at start; roll-forward finished at start; rollback or roll-forward failed at start (replaces `save-failed`, #164).
- Q7: the safety folder for this second already exists (clock stepped back).
These go to the desk as one owner-text batch before the build starts; the build uses Proposed texts only behind exact-text tests that the batch's answers replace.

## 5. Size
The directive's estimate is about 900 lines plus 14 kill rows and the generated model check; M6b listing, Z7 and the start-up texts add about 250. Recommend one PR (the plan item), with a split into 7c2b3a (commit, safety copy, Done, roll forward) and 7c2b3b (the key path, M6b, the model check) only if the prototype passes about 1,300 lines.

## Q. For the desk
1. **Owner texts (O):** send the section 4 batch to the owner now. Recommend yes, as one card set, so the build is not blocked on texts later.
2. **Security finding (desk, per D190):** section 3.4. Recommend record it in known-issues and the digest, no new control.
3. **Model check in `unit` (S or H):** section 3.5. Recommend yes; no workflow change.
4. **SPACE-01 timing (H):** section 3.6. Recommend deferring the fs4 card to the item that composes restore in the shell, and asking whether that item exists on the plan (none does today: a plan change is the owner's).
5. **Linux keychain listing (S):** prove it in the prototype; if unsupported, a known-issues row per D190.
