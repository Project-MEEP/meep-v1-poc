# Meep-Directive-ORC_2026-11-29_2131-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `docs/d21-d22-records` off `main`: decision records for owner answers D21-A and D22 |
| Expected head | `main` at `302ec3d`. If `main` has moved, run `git diff --name-only 302ec3d origin/main`. The T035 PR (PLAN-15) and the T038 PR (PLAN-14) append lines at the **end** of those files; this directive edits only their header blocks, so either may merge first. Continue unless the header block of `PLAN-14.md` or `PLAN-15.md` (lines 1 to 7) changed; otherwise stop and report. |
| Supersedes | Nothing |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** sending this records owner answers already given in chat on 2026-11-29:
- **D21-A:** on Windows, the keychain credential is written with `Local` persistence, not `keyring`'s `Enterprise` default.
- **D22 (accepted):** SQLCipher's crypto provider may differ by platform, as built.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_2131-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a check command; otherwise answer the thread and stop. Every thread must end fixed or answered. Confirm the count with the GraphQL `reviewThreads` query before the A6 report.
- **Keep your turn going** while you wait for CI or Codex: poll every 60 seconds. Never end your turn while saying you are waiting.
- **EXACT** blocks land verbatim, copied with the Write or Edit tool, not through shell command text. Everything outside an EXACT block is instruction, not content.
- Change only the text each step names.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A; CI's `commit-identity` job checks this). No local paths in any file, commit, PR title, PR body or comment; use `<repo>` instead. Make all PR body edits in one save.
- Don't install anything.

## Verified facts (orchestrator, `main` at `302ec3d`, 2026-11-29 21:31 CT)

- F1. `docs/decisions/PLAN-14.md` and `docs/decisions/PLAN-15.md` each have `- **Owner:** Owner (proposed in the plan for spec 002)` as line 6, followed by a blank line and `## Decision`.
- F2. Neither file contains the text `D21` or `D22`.
- F3. The T035 directive (2102-CT) appends a spike section at the end of `PLAN-15.md`; the T038 directive (2116-CT) appends an update line at the end of `PLAN-14.md`. Neither touches lines 1 to 7.

---

## S0. Record

- **S0.1** Create branch `docs/d21-d22-records` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_2131-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_2131-CT.md && bash .github/scripts/guard.sh`

## S1. The records

- **S1.1** In `docs/decisions/PLAN-15.md`, insert the EXACT line as a new line right after line 6 (`- **Owner:** ...`), before the blank line. Change nothing else.

  EXACT:
  ```
  - **Update 2026-11-29 (owner, D21-A):** on Windows, `OsKeyStore` writes the keychain slot's wrapping key as a generic credential with `Local` persistence, not the `Enterprise` persistence that `keyring` 4.2.0's `v1` store uses by default, so the credential never roams to the owner's logon sessions on other computers (FR-005: the key stays on the owner's machine). This makes `keyring-core` a direct dependency of `meep-storage`; it adds no new crate to `Cargo.lock`. The T035 spike confirmed both settings on Windows; T048 implements this.
  ```
- **S1.2** In `docs/decisions/PLAN-14.md`, insert the EXACT line as a new line right after line 6 (`- **Owner:** ...`), before the blank line. Change nothing else.

  EXACT:
  ```
  - **Update 2026-11-29 (owner, D22 accepted):** SQLCipher's crypto provider may differ by platform, as `libsqlite3-sys` selects it when `OPENSSL_DIR` is not set: vendored OpenSSL on Windows, Apple CommonCrypto on macOS, and the system `libcrypto` on Linux. The choice is reversible by changing the `rusqlite` feature. Not yet verified: whether a store written with one provider opens with another.
  ```
- Commit S1 as one commit. The message cites D21-A, D22, PLAN-14 and PLAN-15.

## S2. Accept when

- **S2.1** Run from the repo root:
  ```
  sed -n 7p docs/decisions/PLAN-15.md | grep -q '^- \*\*Update 2026-11-29 (owner, D21-A):\*\*' \
  && sed -n 7p docs/decisions/PLAN-14.md | grep -q '^- \*\*Update 2026-11-29 (owner, D22 accepted):\*\*' \
  && sed -n 8p docs/decisions/PLAN-15.md | grep -q '^$' \
  && sed -n 8p docs/decisions/PLAN-14.md | grep -q '^$' \
  && test "$(git diff --name-only origin/main...HEAD | sort | tr '\n' ' ')" = "docs/decisions/PLAN-14.md docs/decisions/PLAN-15.md docs/directives/Meep-Directive-ORC_2026-11-29_2131-CT.md " \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- **S2.2 Two-sided:** the first two `grep` checks of S2.1 fail on `origin/main` (F2). Report both results.
- **Hint H1:** if `jq` is missing, `check-forbid-unsafe.sh` and `check-release-features.sh` pass locally without checking anything. Report that, and rely on the CI jobs. If the vendored OpenSSL build fails under Git Bash's perl, rely on the CI `release-features` job and say so.

## S3. Finish

- **S3.1** Push. Open a draft PR titled `Docs: owner decision records D21-A and D22 (PLAN-14, PLAN-15)`. The body lists this directive's IDs with their output, and says the records add no code.
- **S3.2** Wait for `all-green`, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.

## Out of scope (not this PR)

- Implementing `Local` persistence (T048).
- Cross-provider store compatibility.
