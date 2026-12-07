# SEC-07: Secrets management, aligned with the owner's secrets standard

- **ID:** SEC-07
- **Status:** Proposed (the owner confirms; items marked Open are the owner's choices)
- **Date:** 2026-12-06
- **Owner:** Owner (started as M-S1, 2026-12-06)
- **Refines:** SEC-06 (the guard), VZ-02 (the AI review gate)

## Decision

Meep is a regulated project. It follows the owner's secrets management standard: an agent never reads, prints, stores or relays a secret value; secrets are inventoried by name only; each control is enforced by a system where one exists, and its limits are stated. The standard's onboarding checklist, item by item:

| # | Item | State | Control in this repository |
|---|---|---|---|
| 1 | Every secret inventoried by name, with its store of record | Partial | One Actions secret (`CLAUDE_CODE_OAUTH_TOKEN`) and its Dependabot copy; no other secret, variable `AI_REVIEW_ENFORCE` only. The inventory is kept privately by the owner, names only |
| 2 | Secret scanning and push protection | Done | On for this repository |
| 3 | A server-side scan is a required check; a pre-commit hook is installed | Done | `guard` (SEC-06) runs in CI and `all-green` needs it. The pre-commit hook is versioned in `scripts/hooks/pre-commit`; `docs/standards/DEV-SETUP.md` installs it; `test-precommit.sh` proves it blocks, including in a file with a NUL byte. The hook does not decode UTF-16 files; CI's `guard` does |
| 4 | Agents cannot read secret files on either path; credentials stay out of agent shells | Done for reading secret files, with a stated limit. Removal: not verified | File tools: the `Read` deny rules in `.claude/settings.json`. Shell (Bash and PowerShell tools): the `PreToolUse` hook `.claude/hooks/deny-secret-reads.sh`, which blocks commands naming a protected path or reading the environment, ignoring case. One table, `.github/agent/protected-paths.txt`, mirrors the deny rules, and CI checks they match. `test-secret-hook.sh` proves the blocks and the allowed commands. Its canary check shows only that the hook itself never prints a credential; nothing yet tests that no credential reaches an agent's shell (removal), so that control is not verified |
| 5 | Federation where supported; remaining secrets scoped to environments | Open (D140) | The AI review token moves to the environment `ai-review` used only by the `ai-security-review` job. Workload identity federation for the subscription token is not verified; it is revisited at the next rotation |
| 6 | Credentialed gates fail closed, or report-only has an end date | Open (M-S2) | `ai-security-review` is report-only until `AI_REVIEW_ENFORCE=true` (VZ-02). The owner sets the date; VZ-02 records it |
| 7 | A rotation runbook per secret; rotation group named | Partial (M-S3) | Kept privately by the owner. The AI review token rotates with the owner's local Claude sign-in |
| 8 | Leak response linked from the security section | Done | `SECURITY.md`, "If a secret leaks" |
| 9 | Measures reported at each retrospective | Process | Reported in the owner's process records, not in this repository |

**Stated limit (item 4, owner decision D141-C, 2026-12-06).** On native Windows the Claude Code sandbox does not run, so the shell-path protection is a hook that matches command text. A command can avoid it (an encoded name, a script that builds the path). The owner accepts it as a guardrail now. What it does not cover, by design:
- reads that never name the file: recursive reads and archives (`grep -r`, `Select-String -Recurse`, `tar`, `Compress-Archive`), globs, and `cd data` followed by a bare file name;
- secret files outside the table, such as a user's tool credentials in the home folder (`~/.config/gh/hosts.yml`, `~/.claude.json`, `id_rsa`, `.npmrc`);
- reading one variable by name in a shell (`$X`, `$env:X`);
- a hook that cannot start or times out: Claude Code then runs the command. On Windows the hook needs Git Bash;
- edits to the hook or its tables: they are not denied to agents; a change to them goes through a pull request, review and CI like any other.

It also blocks commands that only mention a protected name in text, such as a pull request body written through a heredoc; such a command is reworded or the text is written with the file tool. Agent sessions move into WSL2 with the sandbox on later, with the workstation work. The controls of record are removal (no credential is placed in an agent's shell; CI passes the token only to the step that uses it), the git-ignored `data/` folder with its deny rules, and branch protection (ENG-03).

**Evidence.** Each item's state above was read on 2026-12-06 (repository settings, CI, agent settings and the owner's private inventory, names only). The tests named in items 3 and 4 run in CI's `agent-rules` job on every pull request. A live Claude Code session on Windows was blocked by the hook from `Get-Content .env` (PowerShell tool) and allowed `Get-Item SECURITY.md`, on 2026-12-06.

## Why

The owner's direction on 2026-12-06: Meep should carry spec callouts for its controls, because it is more regulated than the owner's other projects. A secret that reaches a public repository, a CI log or an agent transcript has to be revoked and rotated; preventing that is cheaper than responding to it.

## Consequences

- Agents in this repository cannot run commands that name `.env` files, key files, `secrets/` or `data/`, or that print the environment. A legitimate command that trips the hook is changed, or the table is changed with its test (a standard change).
- New clones install the pre-commit hook with one `git config` line.
- Moving the token into an environment adds a deployment entry to each pull request's timeline.
