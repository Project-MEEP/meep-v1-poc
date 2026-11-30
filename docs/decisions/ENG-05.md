# ENG-05: Orchestration roles and the builder stop point

- **ID:** ENG-05
- **Status:** Confirmed
- **Date:** 2026-11-27
- **Owner:** Owner (D3-A, D4-A and PL-01 B, 2026-11-27; D20-A, 2026-11-29)
- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answers given in chat

## Decision

1. **Primary driver (D3-A).** An orchestrator session is the primary driver of v1.0. It plans, writes directives (STD-02), starts builder sessions, verifies their work, and brings decisions to the owner. The planning chat keeps postmortems, research and the standards documents. Codex is the adversarial reviewer. The owner keeps oversight.
2. **Builder stop point (PL-01 B).** A builder session opens its pull request as a draft and stops when `all-green` passes. The orchestrator then marks it ready for review (CLAUDE.md rule 11), which starts the Codex review. The builder then fixes or answers every review thread.
3. **Models (D4-A).** The orchestrator runs on the most capable model at high effort; builder sessions run on Sonnet. The owner sets effort in the app.
4. **Merge go (D20-A).** Every merge to `main` needs the owner's explicit go, and one go covers one pull request.

## Why

One place plans and verifies the work, and builders never mark their own work ready. Moving the ready step to the orchestrator also moves the start of the AI review there.

## Notes

STD-02 section 2 still describes the roles from before D3-A; updating it is a separate change.
