# Meep-Directive-ORC_2026-12-02_2201-CT

| Field | Value |
|---|---|
| Targets | New branch `fix/yanked-pin-project-lite` from `origin/main`. |
| Expected head | `main` at `d92bf8d`. Stop if `Cargo.lock` on `main` does not pin `pin-project-lite` 0.2.18. |
| Standard | STD-02 |

**Owner confirmation:** none needed for the change. It is a stabilization fix, and merging still needs the owner's go. The CI `deps` job (cargo-deny, advisories) now fails on every pull request with `error[yanked]: detected yanked crate (try cargo update -p pin-project-lite)`. `pin-project-lite` 0.2.18 was yanked from crates.io. It reaches the workspace through `keyring` → `zbus-secret-service-keyring-store` → `secret-service` → `zbus` → `async-broadcast` (meep-storage). The fix moves the lock entry to 0.2.19, the current release, and changes nothing else.

## S0. Record

- **S0.1** The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-02_2201-CT.md`.

## S1. Lock update

- **S1.1** Run `cargo update -p pin-project-lite`. It must print `Updating pin-project-lite v0.2.18 -> v0.2.19` and nothing else updated.
- **Accept when:**
  ```
  [ "$(git diff --numstat origin/main -- Cargo.lock)" = "$(printf '2\t2\tCargo.lock')" ] \
  && git diff origin/main -- Cargo.lock | grep -q '^+version = "0.2.19"$' \
  && [ -z "$(git diff --name-only origin/main -- . ':!Cargo.lock' ':!docs/directives')" ] \
  && cargo build --workspace --locked \
  && bash .github/scripts/guard.sh
  ```
- Commit as one commit citing PLAN-30 and this directive. No trailers.

## S2. Finish

Push and open a draft PR. The CI `deps` job is the evidence that the advisory is cleared. Wait for `all-green`. Don't merge.
