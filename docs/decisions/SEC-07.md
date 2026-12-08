# SEC-07: Secrets management, aligned with the owner's secrets standard

- **ID:** SEC-07
- **Status:** Confirmed (owner, 2026-12-06, M-S5: "confirmed"); items marked Open are the owner's choices
- **Date:** 2026-12-06
- **Owner:** Owner (started as M-S1, 2026-12-06)
- **Refines:** SEC-06 (the guard), VZ-02 (the AI review gate)

## Decision

Meep is a regulated project. It follows the owner's secrets management standard: an agent never reads, prints, stores or relays a secret value; secrets are inventoried by name only; each control is enforced by a system where one exists, and its limits are stated. The standard's onboarding checklist, item by item:

| # | Item | State | Control in this repository |
|---|---|---|---|
| 1 | Every secret inventoried by name, with its store of record | Done, with an accepted gap (M-S3) | One secret, `CLAUDE_CODE_OAUTH_TOKEN`, in the `ai-review` environment, and its Dependabot copy. No other secret. One variable, `AI_REVIEW_ENFORCE` (set to `true`, 2026-12-07). The owner keeps the inventory privately, names only. **Accepted gap (owner decision M-S3, 2026-12-07):** the owner is the only owner of every secret, with no backup owner, until a second person joins. The owner's emergency kit backs this once it exists |
| 2 | Secret scanning and push protection | Done | On for this repository |
| 3 | A server-side scan is a required check; a pre-commit hook is installed | Done | `guard` (SEC-06) runs in CI and `all-green` needs it. The pre-commit hook is versioned in `scripts/hooks/pre-commit`; `docs/standards/DEV-SETUP.md` installs it; `test-precommit.sh` proves it blocks, including in a file with a NUL byte. The hook does not decode UTF-16 files; CI's `guard` does |
| 4 | Agents cannot read secret files on either path; credentials stay out of agent shells | Done for reading secret files, with a stated limit. Removal: not verified | File tools: the `Read` deny rules in `.claude/settings.json`. Shell (Bash and PowerShell tools): the `PreToolUse` hook `.claude/hooks/deny-secret-reads.sh`, which blocks commands naming a protected path or reading the environment, ignoring case. One table, `.github/agent/protected-paths.txt`, mirrors the deny rules, and CI checks they match. `test-secret-hook.sh` proves the blocks and the allowed commands. Its canary check shows only that the hook itself never prints a credential; nothing yet tests that no credential reaches an agent's shell (removal), so that control is not verified |
| 5 | Federation where supported; remaining secrets scoped to environments | Done, with a stated exception (2026-12-07): the token is in `ai-review` (re-issued after PL-79) and the repository-level copy is deleted (owner: "delete it", 2026-12-07); a review after the deletion authenticated from the environment ("is_error": false). The Dependabot copy stays, because Dependabot runs read only Dependabot secrets | The AI review token lives in the environment `ai-review`, which only the `ai-security-review` job names (owner decision D140-A, an **Adapt**: no required reviewers, because the job runs on every pull request; each use shows in the Deployments log). A stored token instead of workload identity federation is an owner-chosen exception to WAF SE:09 (D143, 2026-12-06: "keep the token, document in md alt solution if wanted later"); the alternative, `claude-code-action` with `anthropic_federation_rule_id` and `anthropic_organization_id`, is described in the owner's standards repository (`insights/claude-code-action-federated-auth.md`) and is the revisit path |
| 6 | Credentialed gates fail closed, or report-only has an end date | Done (M-S2b, M-S2) | `ai-security-review` always fails when a review should have run and did not: no token on a same-repository pull request, no prompt, or the action failed or returned no valid result (owner decision M-S2b, 2026-12-07: "M-S2b yes", after a shortened token failed every review silently). A finding at high or critical also fails it: report-only ended on 2026-12-07, when `AI_REVIEW_ENFORCE` was set to `true` (owner decision M-S2; VZ-02). Executive Coordination set the variable at the owner's typed instruction, not the owner by hand as M-S2 planned |
| 7 | A rotation runbook per secret; rotation group named | Done, with an accepted gap (M-S3) | Kept privately by the owner. The rotation group is the owner alone, an accepted gap until a second person joins, backed by the emergency kit once it exists (owner decision M-S3, 2026-12-07). The AI review token rotates with the owner's local Claude sign-in; a rotation sets both copies, the `ai-review` environment secret and the Dependabot secret, and is proven by one review showing "is_error": false (PL-79) |
| 8 | Leak response linked from the security section | Done | `SECURITY.md`, "If a secret leaks" |
| 9 | Measures reported at each retrospective | Process | Reported in the owner's process records, not in this repository |

**Stated limit (item 4, owner decision D141-C, 2026-12-06).** On native Windows the Claude Code sandbox does not run, so the shell-path protection is a hook that matches command text. A command can avoid it (an encoded name, a script that builds the path). The owner accepts it as a guardrail now. What it does not cover, by design:
- reads that never name the file: recursive reads and archives (`grep -r`, `Select-String -Recurse`, `tar`, `Compress-Archive`), globs, and `cd data` followed by a bare file name;
- secret files outside the table, such as a user's tool credentials in the home folder (`~/.config/gh/hosts.yml`, `~/.claude.json`, `id_rsa`, `.npmrc`);
- reading one variable by name in a shell (`$X`, `$env:X`), and whole-environment reads the table does not name: bare `export`, `cmd /c set`, or an interpreter one-liner that walks the environment;
- a hook that cannot start or times out: Claude Code then runs the command. On Windows the hook needs Git Bash;
- edits to the hook or its tables: they are not denied to agents; a change to them goes through a pull request, review and CI like any other.

It also blocks commands that only mention a protected name in text, such as a pull request body written through a heredoc; such a command is reworded or the text is written with the file tool. Agent sessions move into WSL2 with the sandbox on later, with the workstation work. The controls of record are removal (no credential is placed in an agent's shell; CI passes the token only to the step that uses it), the git-ignored `data/` folder with its deny rules, and branch protection (ENG-03).

**The AI review job (D140-A, D142-A).** The job runs only on pull requests (`if: github.event_name == 'pull_request'`), so a branch push never deploys to `ai-review`; `all-green` accepts it as skipped on other events. Under the `pull_request` trigger the pull request's own copy of the workflow runs, so anyone who can push a branch could name the `ai-review` environment and reach the token; today that is the owner and sessions on the owner's sign-in, and fork pull requests get no secrets. Three controls narrow it:
- the review action loads no settings from the checkout (`--setting-sources user`), so a pull request's own `.claude/settings.json` and hooks never run in the job that holds the token;
- the `review-path` job (owner decision D142-A) fails any pull request that changes anything under `.github/` (every workflow and action, the CI scripts, the review prompt, `CODEOWNERS`), anything under `.claude/`, or `.mcp.json`, renames included on both sides, until the owner adds the label `review-path-owner-approved` after the latest commit reached the pull request. Both times are GitHub's own: the label's event, and the first `pull_request` workflow run of that pull request for the head commit. Not the commit's date, which the pusher sets, and not the commit's first check suite, which a commit pushed to another branch first would carry from earlier (owner decision "123 round 3", 2026-12-07). Any read that fails, fails the check. A push after the label needs it removed and added again. Sessions never add that label (shared rule 12): they act through the owner's GitHub sign-in, so the rule is what gives the label its meaning. A pull request could remove the check itself, so it is a tripwire, not a boundary; running the review from the base commit's workflow (`pull_request_target`) can follow once sessions have their own identity;
- the shell hook and its stated limit above (D141-C).

`.github/CODEOWNERS` names the owner for these paths only as a review request: requiring code-owner review would block every pull request, because sessions open them under the owner's account.

**Limits of these controls.**
- A push to a branch with no pull request does not run the tripwire, and a new push-triggered workflow in such a branch could name `ai-review`, which has no branch policy. Only accounts with write access can push: today the owner and sessions on the owner's sign-in. The control is the token moving out of the repository level, so that only `ai-review` holds it.
- `--setting-sources user` is honoured by the pinned action (verified in its source). Whether the command-line tool still reads a project `.mcp.json`, `CLAUDE.md`, skills or agents from the checkout is not verified; `.mcp.json` and `.claude/` are under the tripwire.
- Restoring an earlier head of a pull request's own branch after the label passes the review-path check, because that head's first run on the pull request predates the label. It needs write access. The owner accepts it ("123 accept", 2026-12-07); the move to the base commit's workflow, once sessions have their own identity, closes it.
- A pull request whose workflow runs list no pull request (a fork, an odd head state) can never pass the review-path check: the read comes back empty, which fails closed.
- Any account with triage or write access can add the label; the check does not read who added it. Today every such account is the owner's, which sessions share, so an actor check could not tell the owner from a session. One is added when a second collaborator or a session identity exists (owner: "Answer M-S6 accept", 2026-12-07).
- Under M-S2b every failure of the review action (an expired or wrong token, the turn limit, a service outage) fails every pull request that needs a review, until it is fixed or re-run. The owner accepts that: a review that did not run must not look like a pass (PL-79).
- Each label change re-runs the whole CI, including the AI review. That cost is accepted: protected-path changes are rare.
- **Recorded exception:** on #123, which introduces the label rule and so flags itself, the orchestrator added the label at the owner's instruction ("you do it", 2026-12-06). Every later label is the owner's.

**Evidence.** Each item's state above was read on 2026-12-06 (repository settings, CI, agent settings and the owner's private inventory, names only). The tests named in items 3 and 4 run in CI's `agent-rules` job on every pull request. A live Claude Code session on Windows was blocked by the hook from `Get-Content .env` (PowerShell tool) and allowed `Get-Item SECURITY.md`, on 2026-12-06.

## Why

The owner's direction on 2026-12-06: Meep should carry spec callouts for its controls, because it is more regulated than the owner's other projects. A secret that reaches a public repository, a CI log or an agent transcript has to be revoked and rotated; preventing that is cheaper than responding to it.

## Consequences

- Agents in this repository cannot run commands that name `.env` files, key files, `secrets/` or `data/`, or that print the environment. A legitimate command that trips the hook is changed, or the table is changed with its test (a standard change).
- New clones install the pre-commit hook with one `git config` line.
- Moving the token into an environment adds a deployment entry to each pull request's timeline.
