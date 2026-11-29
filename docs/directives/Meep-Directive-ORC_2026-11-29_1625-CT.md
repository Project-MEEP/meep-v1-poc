# Meep-Directive-ORC_2026-11-29_1625-CT

| Field | Value |
|---|---|
| Targets | PR #59, branch `feat/002-test-harness`. Addendum to `Meep-Directive-ORC_2026-11-29_1553-CT`. |
| Expected head | `c0e78a3`. Stop if the PR head differs. |
| Supersedes | The S2.2 EXACT block of 1553 for `crates/meep-storage/src/bin/crash_child.rs`, only as changed below. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This fixes a defect in the orchestrator's 1553 directive: its EXACT `crash_child.rs` lacked the `#![forbid(unsafe_code)]` line that VZ-01 item 2 requires in every binary crate root (`.github/scripts/check-forbid-unsafe.sh` check 2). The orchestrator's prototype never ran that script.

## Standing rules

The 1553 standing rules apply unchanged.

## S0. Record

- **S0.1** The next commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1625-CT.md`.

## S1. The missing line

- **S1.1** In `crates/meep-storage/src/bin/crash_child.rs`, insert the EXACT line as a new line right after the last `//!` line of the module doc comment, which is the line ending `keeps it open until stdin closes (the two-process helper).`. Put one blank line before it and one after it, before the first `use` line. Change nothing else.

  EXACT:
  ```
  #![forbid(unsafe_code)]
  ```
- **Accept when:**
  ```
  head -n 20 crates/meep-storage/src/bin/crash_child.rs | grep -q '^#!\[forbid(unsafe_code)\]$' \
  && bash .github/scripts/check-forbid-unsafe.sh \
  && cargo clippy -p meep-storage --all-targets --features failpoints -- -D warnings \
  && cargo test -p meep-storage --features failpoints --test crash
  ```

## S2. Finish

- **S2.1** Push. In one body save, add this directive's IDs with their output, the Linux `unit` result (1553 H1), and the deviations you already reported.
- **S2.2** Wait for `all-green` on the latest run, keeping your turn going and polling every 60 seconds. Then stop and report to the orchestrator. Don't mark the PR ready, and don't merge.
