# ENG-05: Orchestration roles and the builder stop point

- **ID:** ENG-05
- **Status:** Confirmed
- **Date:** 2026-11-27
- **Owner:** Owner (D3-A, D4-A and PL-01 B, 2026-11-27; D20-A, 2026-11-29; amended 2026-12-05)
- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answers given in chat

## Decision

1. **Primary driver (D3-A).** An orchestrator session is the primary driver of v1.0 and owns build and operations. A separate TPM session writes the wave design package for each wave before the orchestrator plans that wave (owner, 2026-12-06: "confirm TPM designs first"). The orchestrator checks the package for feasibility, then plans the build from it, writes directives (STD-02), starts builder sessions, verifies their work, and brings decisions to the owner. The TPM runs the pre-send check against the package and the conformance audits (STD-02 section 2) and keeps the process records (process log, retrospectives, lessons) in the owner's private process repository. Standards shared across the owner's projects live in the owner's standards repository; MEEP's own standards stay in `docs/standards/`. Codex is the adversarial reviewer. The owner keeps oversight.
2. **Builder stop point (PL-01 B).** A builder session opens its pull request as a draft and stops when `all-green` passes. The orchestrator then marks it ready for review (CLAUDE.md rule 11), which starts the Codex review. The builder then fixes or answers every review thread.
3. **Models (D4-A).** The orchestrator runs on the most capable model at high effort; builder sessions run on Sonnet. The owner sets effort in the app.
4. **Merge go (D20-A).** Every merge to `main` needs the owner's explicit go, and one go covers one pull request at the head it was given for. If the head then moves only because GitHub merged `main` into the branch with no conflict, the go still holds when (a) the pull request's own diff has the same `git patch-id --stable` as the one the go was given for (owner decision D114-A, 2026-12-06: a merge of `main` can shift hunk headers and index lines without changing a single change line), (b) the merge had no conflict, (c) every check passes with no open code-scanning alert, and the AI security review's gate shows a review that ran (`AI security review: N finding(s)`) or a stated skip, not a report-only warning. (Condition (d), outside 00:00 to 06:00 CT, was removed when the owner lifted ENG-04's window on 2026-12-08, D179.) Any other head move needs a new go (owner, 2026-12-05: "allow update-only re-merge" and "adopt the rule").

## Why

One place plans and verifies the work, and builders never mark their own work ready. Moving the ready step to the orchestrator also moves the start of the AI review there.

## Notes

STD-02 section 2 matches these roles since its 2026-12-05 amendment. Amended 2026-12-05: item 1 names where the TPM and the process records sit (owner: "fold ENG-05 line into that directive"); item 4 allows an update-only re-merge (owner: "allow update-only re-merge"). Amended 2026-12-06: item 4 compares patch-ids instead of bytes (D114-A), and condition (c) names the AI review gate line as its evidence (TPM directive `Meep-Directive-TPM_2026-12-06_1333-CT`). Amended 2026-12-06 again: item 1 records the design-first split (owner: "confirm TPM designs first"; TPM directive `Meep-Directive-TPM_2026-12-06_1734-CT`).
