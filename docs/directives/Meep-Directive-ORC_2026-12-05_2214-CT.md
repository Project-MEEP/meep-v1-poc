# Meep-Directive-ORC_2026-12-05_2214-CT

| Field | Value |
|---|---|
| Targets | New branch `docs/d70-names-erasure` from `origin/main`. This is docs only: spec 001's wording for D70-A. |
| Expected base | `origin/main` at `61cebec`, or a later `main`. Check F1 to F3 first; stop if any is false. |
| Supersedes | Nothing. |
| Standard | STD-02 |

**Owner confirmation:** the owner's answer on 2026-12-05 was "D70-A D71-A". Sending this confirms S1. D71 is a separate code wave.

**Drafted by:** the ORC. The TPM runs the A5 pre-send check (STD-02 section 2).

## What changes

Spec 001 makes the same immediate-erasure promise for a deleted name that spec 002 made for a record before D69-A. The two places are FR-033 ("no copy … may remain … in its freed space") and the "Deleting a name" edge case ("destroyed beyond recovery"). Names are deleted through the foundation, so the foundation's rule applies to them: no copy remains once the post-delete checkpoint completes (spec 002 FR-010 as amended for D69-A, D56-A, FR-041).

This directive words both places to match the foundation's rule and records the answer in spec 001's Clarifications. The rest of FR-033 is unchanged: earlier exports and backups cannot be recalled, and the interface says so.

## Standing rules

CLAUDE.md and AGENTS.md as of the base. Open the PR as a draft, and mark it ready only after `all-green`. No trailers. No local paths or account names. Change no file other than `specs/001-identity-names/spec.md` and this directive.

## Stop-if facts (check before S1)

- F1. `specs/001-identity-names/spec.md` has the line starting `- Deleting a name: the content is destroyed beyond recovery while the change history records` once.
- F2. `specs/001-identity-names/spec.md` has `or its freed space. Exports and owner backups made before the deletion still contain the name` once.
- F3. `specs/001-identity-names/spec.md` has no line `### Session 2026-12-05`.

## S0. Record

- **S0.1** Create branch `docs/d70-names-erasure` from `origin/main`. The commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-05_2214-CT.md`.

## S1. The wording

- **S1.1** Save the patch below, exactly, to a file outside the repository. From the repository root, run `git apply --check` on it; if that passes, run `git apply`. If `--check` fails, stop and report; do not edit by hand.

````diff
diff --git a/specs/001-identity-names/spec.md b/specs/001-identity-names/spec.md
index 443a989..6a1f324 100644
--- a/specs/001-identity-names/spec.md
+++ b/specs/001-identity-names/spec.md
@@ -20,6 +20,10 @@
 - Q: Where does the owner set a custom short form of a name? → A: Per name, in "More name options" on the Add or edit a name screen, labeled by purpose (for example "Short name: shown where space or privacy calls for it") with the computed default (R15) as the placeholder. The owner may enter anything; only the length rules apply. It is a display value only: never used for matching and never included in outbound exports. The short form displayed is the Preferred name's, or the Legal name's if there is no Preferred name (R15).
 - Checklist review (CHK001 to CHK039) and the owner's answers on reactivation, spec 002 ownership and principle 27 are recorded in docs/decisions/NAMES-05.md, NAMES-06.md, FOUND-01.md and CONST-27.md and written into the requirements below.
 
+### Session 2026-12-05
+
+- Q: FR-033 says no copy of a deleted name remains, but the foundation lets the post-delete checkpoint wait behind a backup and retry it (spec 002 D56-A, FR-041). Which governs? → A: The foundation's rule. No copy remains once the post-delete checkpoint completes, as spec 002 FR-010 now says (D69-A); FR-033 and the edge case are worded to match (owner, D70-A).
+
 ## Definitions
 
 - **Outbound export**: any export made for someone other than the owner. In v1.0 these are the US health-data name form and the FHIR name format. Any new outbound format needs an explicit owner decision before it exists (FR-024a).
@@ -169,7 +173,7 @@ enable pronouns in Settings, and confirm they then appear as configured.
 - Typing a stray comma before a suffix: Meep never inserts punctuation, so "Smith Jr." exports as "Smith Jr." and "Smith, Jr." appears only if the owner typed the comma (R14).
 - Correcting a typo in an existing name: allowed. Only the new wording is kept; the change history records "name edited", the date, which parts changed, and a protected non-reversible fingerprint of the prior value (spec 002 foundation). The earlier wording is not recoverable from the history, and the fingerprint becomes meaningless when the name is deleted (R8).
 - A real change of name (for example a legal name change) is not an in-place edit: it adds a new name entry under the existing rules (ID-01).
-- Deleting a name: the content is destroyed beyond recovery while the change history records only that a name was deleted, with the date (R8). It never appears in exports made afterwards; files exported or backed up before the deletion still contain it and cannot be recalled (FR-033).
+- Deleting a name: the content is destroyed beyond recovery once the foundation's post-delete checkpoint completes, while the change history records only that a name was deleted, with the date (R8; spec 002 FR-010, D56-A, D70-A). From the moment of deletion nothing in Meep can read it. It never appears in exports made afterwards; files exported or backed up before the deletion still contain it and cannot be recalled (FR-033).
 - A save, correction, deletion or import that fails or is interrupted partway: nothing changes and a clear message says so (FR-030).
 - The same name saved from a second window after it changed: a warning with "Keep mine" and "Reload", never a silent overwrite (FR-031).
 - Importing an owner backup into a store that already holds names: a warning and an explicit "Replace everything" choice; a backup that breaks a limit or the one-Legal rule is refused whole with every problem listed (FR-029).
@@ -225,7 +229,7 @@ enable pronouns in Settings, and confirm they then appear as configured.
 - **FR-030**: Each save, correction, deletion and import MUST be all-or-nothing: on failure nothing changes and a clear message says so, including after an interruption partway through (owner decision, NAMES-05; principle 26 integrity). **A "save" is one item (a name or a setting) or one FOUND-09 batch.** A form submit may contain several saves; when some succeed and some are refused, the result message MUST say which were saved and which were not, giving the rule ID of each refused one (a Fluent message; its ID is set in the plan) (VAL-01, owner decision 2026-11-22).
 - **FR-031**: When the owner saves a name that has changed since it was opened (for example from a second window), the system MUST show a warning with "Keep mine" and "Reload" and MUST never overwrite silently (owner decision, NAMES-05).
 - **FR-032**: The names screens MUST meet WCAG 2.2 AA in both themes, and specifically: errors are tied to their field, announced to screen readers, and focus moves to the first error; retired names show the text "No longer used" plus muted styling that still meets a 4.5:1 contrast ratio; targets for the ⋯ menus (and the theme toggle, owned by spec 010) are at least 44 by 44 pixels; focus order follows visual order with a visible focus indicator in both themes; content reflows at 320 CSS pixels wide and at 400% zoom (owner decision, NAMES-05).
-- **FR-033**: After a name is deleted, it MUST NOT appear in any export made afterwards, and no copy of its content or its key may remain in the database file, its change-history working files or its freed space. Exports and owner backups made before the deletion still contain the name and cannot be recalled; the interface and documentation MUST say so plainly (owner decision, NAMES-05; R8).
+- **FR-033**: After a name is deleted, it MUST NOT appear in any export made afterwards, and no copy of its content or its key may remain in the database file, its change-history working files or its freed space once the foundation's post-delete checkpoint completes (spec 002 FR-010, D56-A, D70-A). Until then the old pages still hold the name's sealed content and wrapped key; the checkpoint never waits for a backup (spec 002 FR-041) and is retried if it cannot finish. Exports and owner backups made before the deletion still contain the name and cannot be recalled; the interface and documentation MUST say so plainly (owner decision, NAMES-05; R8).
 - **FR-034**: Messages and labels MUST use plain language: short sentences, no jargon, and every error says what to do next (owner decision, NAMES-05; spec audience).
 - **FR-035** (NAMES-07): Keystone changes MUST need an explicit confirmation step, which is an extra step and never a refusal. A plain confirmation applies to changing the Legal name's text, making a different name Legal, marking the Legal name no longer used, and deleting any name. A typed confirmation, with a warning that the loss cannot be undone and an offer to make a backup first, applies to Replace everything, permanent delete and restoring over an existing store. Editing Preferred, Nickname or Also known as entries, adding names, the pronoun opt-in and display settings need no confirmation. A multi-name change MUST be applied as one atomic batch (FOUND-09).
 
````

## S2. Commit

- **S2.1** Commit S0 and S1 as one commit with the subject `Docs: spec 001 FR-033 matches the foundation's post-delete checkpoint (D70-A)`. Cite this directive in the body. No trailers.

## S3. Accept when

Run this block as one script in Git Bash from the repository root, after S2. It must print `ACCEPT-OK`.

```bash
set -euo pipefail
must() { grep -qF -- "$1" "$2" || { echo "missing in $2: $1"; exit 1; }; }
mustnot() { if grep -qF -- "$1" "$2"; then echo "still in $2: $1"; exit 1; fi; }
S=specs/001-identity-names/spec.md
[ "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "docs/directives/Meep-Directive-ORC_2026-12-05_2214-CT.md specs/001-identity-names/spec.md " ]
must "or its freed space once the foundation's post-delete checkpoint completes (spec 002 FR-010, D56-A, D70-A)" "$S"
must "destroyed beyond recovery once the foundation's post-delete checkpoint completes" "$S"
must '### Session 2026-12-05' "$S"
must 'Exports and owner backups made before the deletion still contain the name and cannot be recalled' "$S"
mustnot 'the content is destroyed beyond recovery while the change history' "$S"
mustnot 'or its freed space. Exports and owner backups' "$S"
bash .github/scripts/guard.sh
echo ACCEPT-OK
```

## S4. Finish

Open the PR as a draft. Wait for `all-green`. Report the head SHA, the PR number and the checks to the orchestrator. Don't mark it ready, and don't merge it.
