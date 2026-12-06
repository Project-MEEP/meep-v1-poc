# Meep-Directive-ORC_2026-12-05_2205-CT

| Field | Value |
|---|---|
| Targets | New branch `docs/d69-eng05` from `origin/main`. Docs only: the spec 002 wording for D69-A, and two amendments to ENG-05. |
| Expected base | `origin/main` at `525147a` (#97 merged), or a later `main` that contains it. Check F1 to F4 first; stop if any is false. |
| Supersedes | Nothing. |
| Standard | STD-02 |

**Owner confirmation.** Sending this confirms S1 to S3. The owner's words, 2026-12-05:
- D69-A: "D66-A D67-A D68-A D69-A".
- The re-merge rule: "allow update-only re-merge" in the ORC session, and "adopt the rule" in the TPM session; both are quoted in ENG-05 item 4.
- The ENG-05 line: "yes, fold ENG-05 line into that directive".

**Drafted by:** the ORC. The TPM runs the A5 pre-send check (STD-02 section 2).

## What changes

1. **FR-010, SC-002 and Story 3 scenario 2 (D69-A).** They said no copy of a deleted record remains, with no window. Confirmed D56-A and FR-041 let the post-delete checkpoint run without waiting for a reader, and retry it later. The code and the owner's page (`docs/deletion.md`, PR #96, addendum 2114-CT) already follow D56-A. The spec now says "once the post-delete checkpoint completes" in all three places and records the answer in its Clarifications.
2. **ENG-05 item 1.** "The planning chat keeps postmortems, research and the standards documents" was out of date. It now says where the TPM and the process records sit, matching STD-02 section 2 as amended in #97.
3. **ENG-05 item 4 (D20-A).** A merge go survives a head move caused only by GitHub merging `main` into the branch, when all of these hold:
   - the pull request's own diff is byte-identical to the one the go was given for;
   - every check passes, with no open alert;
   - it is outside the ENG-04 window.

   Any other head move needs a new go.
4. **ENG-05 Notes.** The note that STD-02 section 2 lagged behind is out of date since #97; it now records these amendments.

**Out of scope, for the owner:** spec 001 FR-033 (`specs/001-identity-names/spec.md:228`) makes the same promise for a deleted name: "no copy of its content or its key may remain … in its freed space", with no window. It inherits D56-A through the foundation, so it has the same gap as FR-010. It is left unchanged here and goes to the owner as D70, for its own PR (it is another feature's spec).

## Standing rules

- CLAUDE.md and AGENTS.md as of the base.
- Open as a draft PR. Mark it ready only after `all-green`.
- No trailers. No local paths or account names.
- Change no file other than the two named in S1.

## Stop-if facts (check before S1)

- F1. `docs/decisions/ENG-05.md` has the line `STD-02 section 2 still describes the roles from before D3-A; updating it is a separate change.` once.
- F2. `docs/decisions/ENG-05.md` has `The planning chat keeps postmortems, research and the standards documents.` once.
- F3. `specs/002-foundation/spec.md` has `- **SC-002**: After a record is deleted, a search of everything Meep manages finds neither its content nor its key in 100% of tested cases (R8).` once, and no line `### Session 2026-12-05`.
- F4. `docs/standards/SOP-DIRECTIVES.md` has a line starting `| Reviewer (TPM) |` (#97 merged).

## S0. Record

- **S0.1** Create the branch `docs/d69-eng05` from `origin/main`. The commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2205-CT.md`.

## S1. The wording

- **S1.1** Save the patch below, exactly, to a file outside the repository. From the repository root, run `git apply --check` on it. If that passes, run `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/docs/decisions/ENG-05.md b/docs/decisions/ENG-05.md
index 4581e4e..f220223 100644
--- a/docs/decisions/ENG-05.md
+++ b/docs/decisions/ENG-05.md
@@ -3,15 +3,15 @@
 - **ID:** ENG-05
 - **Status:** Confirmed
 - **Date:** 2026-11-27
-- **Owner:** Owner (D3-A, D4-A and PL-01 B, 2026-11-27; D20-A, 2026-11-29)
+- **Owner:** Owner (D3-A, D4-A and PL-01 B, 2026-11-27; D20-A, 2026-11-29; amended 2026-12-05)
 - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answers given in chat
 
 ## Decision
 
-1. **Primary driver (D3-A).** An orchestrator session is the primary driver of v1.0. It plans, writes directives (STD-02), starts builder sessions, verifies their work, and brings decisions to the owner. The planning chat keeps postmortems, research and the standards documents. Codex is the adversarial reviewer. The owner keeps oversight.
+1. **Primary driver (D3-A).** An orchestrator session is the primary driver of v1.0. It plans, writes directives (STD-02), starts builder sessions, verifies their work, and brings decisions to the owner. A separate TPM session runs the pre-send check and the conformance audits (STD-02 section 2) and keeps the process records (process log, retrospectives, lessons) in the owner's private process repository. Standards shared across the owner's projects live in the owner's standards repository; MEEP's own standards stay in `docs/standards/`. Codex is the adversarial reviewer. The owner keeps oversight.
 2. **Builder stop point (PL-01 B).** A builder session opens its pull request as a draft and stops when `all-green` passes. The orchestrator then marks it ready for review (CLAUDE.md rule 11), which starts the Codex review. The builder then fixes or answers every review thread.
 3. **Models (D4-A).** The orchestrator runs on the most capable model at high effort; builder sessions run on Sonnet. The owner sets effort in the app.
-4. **Merge go (D20-A).** Every merge to `main` needs the owner's explicit go, and one go covers one pull request.
+4. **Merge go (D20-A).** Every merge to `main` needs the owner's explicit go, and one go covers one pull request at the head it was given for. If the head then moves only because GitHub merged `main` into the branch with no conflict, the go still holds when the pull request's own diff is byte-identical to the one the go was given for, every check passes with no open code-scanning alert, and it is outside 00:00 to 06:00 CT (ENG-04). Any other head move needs a new go (owner, 2026-12-05: "allow update-only re-merge" and "adopt the rule").
 
 ## Why
 
@@ -19,4 +19,4 @@ One place plans and verifies the work, and builders never mark their own work re
 
 ## Notes
 
-STD-02 section 2 still describes the roles from before D3-A; updating it is a separate change.
+STD-02 section 2 matches these roles since its 2026-12-05 amendment. Amended 2026-12-05: item 1 names where the TPM and the process records sit (owner: "fold ENG-05 line into that directive"); item 4 allows an update-only re-merge (owner: "allow update-only re-merge").
diff --git a/specs/002-foundation/spec.md b/specs/002-foundation/spec.md
index e320803..70e495d 100644
--- a/specs/002-foundation/spec.md
+++ b/specs/002-foundation/spec.md
@@ -35,6 +35,10 @@
 - Q: While an owner backup is being made, should changes wait or carry on? → A: Everything carries on as normal; the backup shows the store as of the moment it started and says so in the read-me and on screen. Changes made during a backup are saved to the store normally and a backup never delays or holds them. When a backup finishes, if any change was made after its "as of" moment, Meep says "Changes you made after <time> aren't in this backup" with a "Make another backup" action. A backup is written under a temporary name, fully verified (archive readable, every record and the read-me present), and only then given its final name; an interrupted or failed backup leaves no file that looks like a complete backup, and Meep says plainly that it failed. Settings shows "Last successful backup: <date and time>" (FOUND-06).
 - Q: Can the owner replace the recovery key after setup? → A: No. It is shown once and cannot be replaced in v1.0; the owner backup is the protection (FOUND-02; R7 revisit before v1.1).
 
+### Session 2026-12-05
+
+- Q: FR-010 and SC-002 say no copy of a deleted record remains, but D56-A and FR-041 let the post-delete checkpoint wait behind a reader and retry it. Which governs? → A: D56-A. No copy remains once the post-delete checkpoint completes; until then the old pages hold the record's sealed content and wrapped key, and the owner's page says so (`docs/deletion.md`). FR-010 and SC-002 are worded to match (owner, D69-A).
+
 ## User Scenarios & Testing *(mandatory)*
 
 ### User Story 1 - My information is kept in an encrypted store only I can open (Priority: P1)
@@ -93,7 +97,7 @@ When a record is deleted, its content and the key that protects it are destroyed
 **Acceptance Scenarios**:
 
 1. **Given** a saved record, **When** the owner deletes it, **Then** its content can no longer be read by any feature (R8).
-2. **Given** a deleted record, **When** the store, its history working files and its freed space are searched, **Then** neither the record's content nor its key is found anywhere in what Meep manages (R8, spec Risks table).
+2. **Given** a deleted record whose post-delete checkpoint has completed, **When** the store, its history working files and its freed space are searched, **Then** neither the record's content nor its key is found anywhere in what Meep manages (R8, spec Risks table, D69-A).
 3. **Given** a deleted record, **When** the change log is read, **Then** it shows only that a record was deleted and the date, never the content (R8).
 4. **Given** a feature needs a purpose-specific protected value for a record (for example a tamper-evident fingerprint of a prior value for corrections), **When** it asks for one, **Then** the foundation provides a value tied to that record's own key and that purpose, which becomes meaningless once the record's key is destroyed (NAMES-02, FOUND-01).
 5. **Given** backups or exports made before the deletion, **When** the record is deleted, **Then** the foundation does not claim to change them, and the interface and documentation say so plainly (R8, spec 001 FR-033).
@@ -200,7 +204,7 @@ In v1.0 there is no sign-in. Meep is therefore reachable only from the owner's o
 - **FR-007**: The account ID MUST be a cryptographically secure random value, the same for every record of the owner, and the display label "Alpha" MUST NOT be used as an identifier (R9).
 - **FR-008**: The system MUST provide one address checker shared by all features that accepts exactly five dot-separated segments, each starting with an ASCII letter and containing only ASCII letters, digits and hyphens (R16 clarification 2026-11-22), compares addresses without regard to letter case, keeps the case as written for display, and refuses anything else with a message saying why (R6, R16). A save, an update or an address detail is accepted only for an address a feature has registered (`register_address`); an address that is well formed but not registered is refused and nothing is written (FOUND-13).
 - **FR-009**: The system MUST protect each record's content with a key that belongs to that record alone, so one record can be destroyed without touching any other (R8).
-- **FR-010**: When a record is deleted, the system MUST destroy its content and its key so neither can be read, and MUST ensure no copy of either remains anywhere Meep manages, including the store, its history working files and freed space (R8, spec Risks table). "Cannot be read" means by features, by the owner and by anyone who later holds the store key. Backups made before the deletion still contain the record and its key until those backups are deleted, and the delete confirmation MUST say so.
+- **FR-010**: When a record is deleted, the system MUST destroy its content and its key so neither can be read, and MUST ensure no copy of either remains anywhere Meep manages, including the store, its history working files and freed space, once the post-delete checkpoint completes (R8, spec Risks table, D69-A). That checkpoint runs straight after the deletion; it never waits for a reader such as a backup (FR-041), and one that cannot finish is retried before each later change and when Meep next starts and saves a change (D56-A). Until it completes, the old pages still hold the record's sealed content and its wrapped key. "Cannot be read" means by features and by the owner from the moment of deletion, and by anyone who later holds the store key once the checkpoint completes. Backups made before the deletion still contain the record and its key until those backups are deleted, and the delete confirmation MUST say so.
 - **FR-011**: When a record is deleted, the change log MUST show only that a record was deleted and the date, never its content or key (R8).
 - **FR-012**: The system MUST let a feature ask for a protected value tied to one record's own key and a named purpose (for example a tamper-evident fingerprint of a prior value for corrections); the value MUST be non-reversible and MUST become meaningless when the record's key is destroyed (NAMES-02, FOUND-01).
 - **FR-013**: The system MUST keep an append-only change log in which each entry is cryptographically linked to the one before it, so alteration, removal or reordering of any entry is detectable; verification MUST report the first entry that breaks the chain (spec v1.0 foundation, principle 16). The log grows with use, is never shortened and has no size limit in v1.0. Replacement of the whole store with an older copy is made visible at backup and restore time and on the History view (FOUND-10); continuous detection is deferred to the R7 v1.1 review.
@@ -266,7 +270,7 @@ In v1.0 there is no sign-in. Meep is therefore reachable only from the owner's o
 ### Measurable Outcomes
 
 - **SC-001**: In 100% of attempts, a store cannot be opened or read with no key or a wrong key, and opens with the normal key or the recovery key (R2, R7).
-- **SC-002**: After a record is deleted, a search of everything Meep manages finds neither its content nor its key in 100% of tested cases (R8).
+- **SC-002**: After a record is deleted and the post-delete checkpoint has completed, a search of everything Meep manages finds neither its content nor its key in 100% of tested cases (R8, D69-A).
 - **SC-003**: In 100% of tests that alter, remove or reorder a change-log entry, verification fails and names the first broken entry (spec v1.0 foundation).
 - **SC-004**: An owner backup restored into an empty store reproduces every record exactly, and re-exporting gives an equal backup, for every synthetic fixture (principle 27).
 - **SC-005**: In 100% of tested failures or interruptions during save, delete, append or restore, the store is unchanged afterwards (NAMES-05).
````

## S2. Commit

- **S2.1** Commit S0 and S1 as one commit, subject `Docs: FR-010 and SC-002 match D56-A; ENG-05 roles and update-only re-merge (D69-A, D20-A, STD-02)`, citing this directive in the body. No trailers.

## S3. Accept when

Run this block as one script in Git Bash from the repository root, after S2. It must print `ACCEPT-OK`.

```bash
set -euo pipefail
must() { grep -qF -- "$1" "$2" || { echo "missing in $2: $1"; exit 1; }; }
mustnot() { if grep -qF -- "$1" "$2"; then echo "still in $2: $1"; exit 1; fi; }
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "docs/decisions/ENG-05.md docs/directives/Meep-Directive-ORC_2026-12-05_2205-CT.md specs/002-foundation/spec.md " ]
must 'once the post-delete checkpoint completes (R8, spec Risks table, D69-A)' specs/002-foundation/spec.md
must 'After a record is deleted and the post-delete checkpoint has completed' specs/002-foundation/spec.md
must '### Session 2026-12-05' specs/002-foundation/spec.md
must 'a deleted record whose post-delete checkpoint has completed' specs/002-foundation/spec.md
mustnot '**Given** a deleted record, **When** the store' specs/002-foundation/spec.md
mustnot '"Cannot be read" means by features, by the owner and by anyone who later holds the store key.' specs/002-foundation/spec.md
mustnot 'The planning chat keeps postmortems' docs/decisions/ENG-05.md
mustnot 'still describes the roles from before D3-A' docs/decisions/ENG-05.md
must 'A separate TPM session runs the pre-send check' docs/decisions/ENG-05.md
must 'allow update-only re-merge' docs/decisions/ENG-05.md
bash .github/scripts/guard.sh
echo ACCEPT-OK
```

## S4. Finish

- Open the PR as a draft.
- Wait for `all-green`.
- Report the head SHA, the PR number and the checks to the orchestrator.
- Don't mark it ready and don't merge it.
