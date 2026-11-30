# `.claude/` settings

`settings.json` holds permission rules for Claude Code in this repository: files it must not read or edit (`data/`, env and key files), commands it must not run (pushes to `main`, force pushes, skipping hooks), and commands it must ask about first (`gh pr merge`, `gh pr ready`, and `gh api` calls that change things).

**These rules are agent guardrails, not a security boundary.** Pattern matching on command text can be bypassed (another spelling, another tool, a script). The control of record is branch protection on `main`: a pull request is required, the `all-green` check is required, administrators are included (enforce admins), and force pushes are blocked. See CLAUDE.md rules 5 and 11 and ENG-03.

JSON does not allow comments, so the explanation lives here.

`attribution` turns off the co-author trailer, the pull request attribution line and the session link that Claude Code adds by default (owner D2-A, COMMIT-ID). It sets empty strings and `sessionUrl: false` rather than `"attribution": false`, because Claude Code versions before v2.1.281 reject `false` and skip the whole file. The `commit-identity` CI job enforces the same rule whichever tool made the commit.
