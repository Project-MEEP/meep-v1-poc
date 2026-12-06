# Directive: STD-02 and ENG-05 absorb the 2026-12-06 lessons (re-baseline, owner-text check, review evidence, patch-id)

| Target | New branch `docs/std-02-lessons` from `origin/main` | Expected head | 1cc705a | Supersedes | none |
|---|---|---|---|---|---|

**Owner confirmation:**
- The owner, 2026-12-06: "Yes", given in the TPM session to the TPM's proposal to fold today's lessons into STD-02 and ENG-05.
- The owner, 2026-12-06: decision D114-A, given in the ORC session (process log PL-74). It sets ENG-05 item 4 condition (a) to compare `git patch-id --stable`, with conditions (b) to (d) unchanged.

Sending this confirms S1 to S3 only.

**Drafted and executed by:** the TPM session, at the owner's direct request. Because the TPM drafted it, the ORC checks it (STD-02 section 2 independence rule).

**Standing rules:** CLAUDE.md and AGENTS.md at 1cc705a. Draft PR; the ORC marks it ready after `all-green`; no trailers; no local paths.

## Verified facts

- F1. **D71's stale counts.** Directive `Meep-Directive-ORC_2026-12-05_2323-CT` stopped at its accept block because its counts predated #104's fix round (2357-CT). The TPM's A5 had run on #104 before that fix round. Recorded in `docs/reviews/Meep-Review-Conformance-D71_2026-12-06_1212-CT.md`, lessons L8 and PL-71. Fact.
- F2. **Unchecked owner-facing text.** A directive's EXACT owner-facing text promised immediate erasure that D56-A does not give (PR #96, Codex P2). The A5 walk had covered code only. Lesson L6. Fact.
- F3. **AI review not running.** `ai-security-review` was green on PRs whose Claude step had failed (`"is_error": true`). Because `AI_REVIEW_ENFORCE` is unset, `.github/scripts/ai-review-gate.sh` is report-only and prints `WARNING (report-only, VZ-02)`. One audit cited the green job as evidence. Recorded in `docs/reviews/Meep-Review-Conformance-6b_2026-12-06_1149-CT.md` (addendum) and lesson L9. Fact.
- F4. **The `!` example is fail-open.** `docs/standards/SOP-DIRECTIVES.md` A4 gives `! grep -rq ...` as the example absence check. Under `set -e`, bash ignores a negated command's failure, so that line can never stop a script. Lesson L5, PL-65. Fact.
- F5. **Byte comparison is too strict.** ENG-05 item 4 requires the PR's own diff to be "byte-identical" after an update-branch. #106's update after #108 shifted one hunk header and the index hashes, with the same change lines and the same patch-id. The queue stopped, and the owner chose patch-id (D114-A, PL-74). Fact.
- F6. **Contradictory "ready" wording.** The A3 row for "open the PR ready" says "mark ready only after all-green". ENG-05 item 2 says the builder stops at `all-green` and the orchestrator marks it ready. Directive 2323-CT copied the A3 wording into its standing rules and also said "do not mark the PR ready" in S5.4. Fact.

## Steps

- **S1.1** Do: in `docs/standards/SOP-DIRECTIVES.md`:
  - A4: replace the `! grep` example with the `if grep …; then exit 1; fi` form, and add a sentence on why (F4).
  - A3: change the "open the PR ready" row to the ENG-05 item 2 wording (F6).
  - A5: add item 10 (re-baseline on a moved base, F1) and item 11 (check owner-facing EXACT text against every Confirmed decision on the same behaviour, F2).
  - B2 step 2: add the review-evidence rule (F3).
  - Appendix: add rows for F1 to F4 and F6.
  - Status line: note the amendment.
  - Accept when: `grep -q '^10\. \*\*Moved base' docs/standards/SOP-DIRECTIVES.md && grep -q '^11\. \*\*Owner-facing text' docs/standards/SOP-DIRECTIVES.md && grep -q 'gate.s summary line' docs/standards/SOP-DIRECTIVES.md && if grep -q '^- Something is absent: `! grep' docs/standards/SOP-DIRECTIVES.md; then exit 1; fi`
  - Stop if: any Confirmed record requires the job conclusion as review evidence.
- **S2.1** Do: in `docs/decisions/ENG-05.md` item 4:
  - Replace "the pull request's own diff is byte-identical to the one the go was given for" with the patch-id condition (D114-A).
  - In condition (c), name the AI review gate line as the evidence. D114-A keeps the gate-log check (PL-74; F3).
  - Note the amendment under Notes.
  - Accept when: `grep -q 'git patch-id --stable' docs/decisions/ENG-05.md && if grep -q 'byte-identical' docs/decisions/ENG-05.md; then exit 1; fi && grep -q 'D114-A' docs/decisions/ENG-05.md`
- **S3.1** Do: append "Amendment, 2026-12-06: lessons" to `docs/decisions/STD-02.md`, quoting the owner and listing the five changes.
  - Accept when: `grep -q 'Amendment, 2026-12-06: lessons' docs/decisions/STD-02.md`

## Finish

Open the PR as a draft. The ORC checks it against this directive, marks it ready after `all-green`, and merges on the owner's per-PR go, outside 00:00 to 06:00 CT (ENG-04).
