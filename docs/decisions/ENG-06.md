# ENG-06: History rewrite to remove personal data (2026-11-28)

- **ID:** ENG-06
- **Status:** Confirmed
- **Date:** 2026-11-28
- **Owner:** Owner (D14-A, 2026-11-28)
- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answer given in chat

## Decision

1. A tracked file in public history held a local file-system path that included the operating-system account name (CLAUDE.md rule 9). The owner chose to rewrite history rather than fix forward.
2. The rewrite changed that one line in every commit that held it and kept every other commit as it was, so their signatures survive; rewritten commits lost theirs. `main` moved from `0d99da0` to `f118ffc`. Branch protection was lifted only for the push and then restored unchanged.
3. GitHub Support was asked to remove the old commits that pull request references still held, and their cached views.
4. From then on, no branch created before `f118ffc` is ever pushed. Work on such a branch is recreated from the current `main`.
5. Text removed this way can survive in a pull request description's edit history. Such revisions are deleted by hand.
6. This leaves COMMIT-ID item 3 unchanged: that item is about commit identity metadata.

## Follow-up

SEC-06 makes CI fail on such paths in tracked files and in pull request text.
