# SEC-06: Local user paths in the public repository

- **ID:** SEC-06
- **Status:** Confirmed
- **Date:** 2026-11-28
- **Owner:** Owner (D16-A, given on the full plan below)
- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-28_1845-CT.md`

## Decision

1. CI's `guard` job fails when a tracked file holds a local user path: a Windows `Users`-folder path, a `/home` path or a `/Users` path that names an account, a Claude temp-folder path, or a Claude worktree path. An account name runs to the next separator, so it may hold spaces or non-ASCII letters, and only a whole name that is one of the synthetic names `bob`, `alice` and `example`, GitHub's `runner`, or a placeholder (`…`, `...`) is allowed. Every tracked file is scanned, binaries included. Each hit is printed with the account name masked as `<name>`, so the CI log never repeats it.
2. The same check runs on the pull request title and body. CI runs on the pull request events `opened`, `synchronize`, `reopened` and `edited`, so editing a title or body re-runs CI, and `all-green` (which needs `guard`) fails while a path is there. CI passes the script only the pull request number; the script reads the title and body itself with the job's read-only token, so they never appear in the workflow log, and never by interpolation into the script.
3. **Update 2026-11-29 (D18-A follow-up):** the secret and email checks read the same staged blobs as item 1, binaries and names Git would quote included, and run on the pull request title and body too. A blob that looks like UTF-16 is decoded to UTF-8 before it is read, so text that starts with a non-ASCII letter is read as well. A found secret is printed only as its kind and an email address only as `<email address>`, so neither reaches the CI log.

## Why

On 2026-11-28 a local Windows path holding the OS account name was found in public history, in a file merged in #17. The owner had the history rewritten to remove it, and a copy also survived in a pull request description's edit history. Review had missed it; a mechanical check doesn't depend on someone noticing (CLAUDE.md rule 4).

## Consequences

- Every pull request title or body edit re-runs the whole CI, including the AI review (about 10 minutes); the earlier run is cancelled.
- GitHub keeps pull request description edit history, so a path caught after it was posted still needs that revision deleted by hand.
- Synthetic test paths use one of the allowed names.
