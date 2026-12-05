# Meep-Directive-ORC_2026-12-04_1003-CT

| Field | Value |
|---|---|
| Targets | New branch `ci/vz-01-forbid-unsafe-fail-closed` from `origin/main`. Makes `.github/scripts/check-forbid-unsafe.sh` (VZ-01 item 2) fail closed, after PL-56. |
| Expected head | `main` at `82a3e77` or later. Check F1 to F4 first; stop if any is false. |
| Not in this directive | `ci.yml`, `check-release-features.sh` and `docs/standards/DEV-SETUP.md`. They are changed by `Meep-Directive-ORC_2026-12-04_0915-CT`, built in parallel, and this directive must not conflict with it. The same fail-open pattern in `check-logging.sh`, `check-sec05.sh` and `guard.sh` (git or grep errors swallowed) is reported to the owner, not fixed here. |
| Standard | STD-02 |

**Owner confirmation:** the owner asked for this directive on 2026-12-04 ("draft forbid-unsafe fix"). The release-check directive (0915-CT, PL-56) found that `check-forbid-unsafe.sh` has the same fault. The orchestrator confirmed three ways it prints `forbid-unsafe: clean` and exits 0 without checking:
- `jq` is missing. Both crate loops read nothing, even with `#![forbid(unsafe_code)]` removed from a crate root.
- `cargo metadata` fails. The same thing happens.
- The override search hits a grep error. grep exits 2 even when it also finds an override, and `if grep ...; then` treats 2 as "no hit". The override line is printed, and the script still says clean.

VZ-01 item 2 says the `forbid-unsafe` job is part of `all-green`. A check that cannot run must fail, not pass. The fix follows 0915-CT's pattern:
- `set -euo pipefail` and a `cargo`/`jq` preflight;
- a failed `cargo metadata` or `jq` call stops the script;
- an empty package or crate-root list is a failure;
- here-strings instead of `head | grep -q`, which can fail falsely under `pipefail`;
- the override search passes only on grep exit 1.

It prints how many manifests and crate roots it checked. Paths from `cargo metadata` go through `cygpath` on Windows, as in 0915-CT. Nothing else changes: the same three checks, the same FAIL wording, the same file mode.

No new crate, and no Rust file changes.

Once this merges, every local run of `check-forbid-unsafe.sh` needs `jq`. The CI runners have it. `docs/standards/DEV-SETUP.md` (0915-CT) already lists `jq` as needed by this script. Locally, use the S1.1 shim until `jq` is installed. Installing it is the owner's call.

## Standing rules

- Copy EXACT blocks byte for byte. Change nothing else.
- Use a short `CARGO_TARGET_DIR`. Hint H1 (Strawberry Perl first on PATH) applies. Set `MEEP_ALLOW_TEST_FEATURES=1` for test runs.
- Don't install anything. If `jq` is missing, use the S1.1 test shim only where a step says so. Never put a shim in the repository.
- Mutants are never committed. After each one, `git status --short` must print nothing beyond the step's own uncommitted files.
- No trailers. No local paths or account names in commits or PR text. The FAIL lines the script prints contain the worktree path, so replace it with `<repo>` before you paste them into the PR.

## Stop-if facts (check before S1)

- F1. `.github/scripts/check-forbid-unsafe.sh` has the line `set -u` once, the line `done < <(printf '%s' "$meta" | jq -r '.packages[].manifest_path')` once, and the line `if grep -rEn 'allow\(unsafe_code\)|unsafe_code *= *"(allow|warn)"' --include='*.rs' --include='Cargo.toml' crates tests Cargo.toml 2>/dev/null; then` once.
- F2. `git ls-files -s .github/scripts/check-forbid-unsafe.sh` shows mode `100644`.
- F3. `crates/meep-core/src/lib.rs` has the line `#![forbid(unsafe_code)]` once, and `crates/meep-web/Cargo.toml` has the lines `[lints]` and `workspace = true` next to each other.
- F4. `bash .github/scripts/check-forbid-unsafe.sh` on the unchanged tree exits 0. If the machine has no `jq`, it also prints `jq: command not found` twice; report that.

---

## S0. Record

- **S0.1** Create branch `ci/vz-01-forbid-unsafe-fail-closed` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_1003-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-12-04_1003-CT.md && bash .github/scripts/guard.sh`

## S1. First side: the current script passes when it should fail (PL-56)

- **S1.1** Outside the repository, make a folder `$SHIMS` (for example `${TMPDIR:-/tmp}/meep-shims-fu`) with two subfolders, `metafail` and `jqshim`. Put the three files below in them, and make `metafail/cargo` and `jqshim/jq` executable. Then `export REAL_CARGO="$(command -v cargo)"`.
  - **`metafail/cargo`** is a test shim: `cargo metadata` fails, and every other command goes to the real cargo.

    EXACT (`metafail/cargo`):
    ```
    #!/usr/bin/env bash
    # Test shim: `cargo metadata` fails; every other cargo command goes to the real cargo.
    if [ "${1:-}" = metadata ]; then echo "error: injected cargo metadata failure" >&2; exit 101; fi
    exec "$REAL_CARGO" "$@"
    ```
  - **`jqshim/jq`** and **`jqshim/jq.js`** are a test shim for machines without `jq`. It answers only the four filters used by `check-release-features.sh` (0915-CT) and `check-forbid-unsafe.sh`, and refuses everything else, so it cannot make an untested query look like it passed. Skip both files if `command -v jq` finds a real `jq`.

    EXACT (`jqshim/jq`):
    ```
    #!/usr/bin/env bash
    # Test shim, not jq: forwards to jq.js, which answers only check-forbid-unsafe.sh's two filters.
    exec node "$(dirname "$0")/jq.js" "$@"
    ```

    EXACT (`jqshim/jq.js`):
    ```
    // Test shim, not jq: supports only the four filters that check-release-features.sh and
    // check-forbid-unsafe.sh use, with -r or -er. Any other filter or flag exits 2, so it cannot make
    // an untested query look like it passed.
    const args = process.argv.slice(2);
    const flags = args.filter(a => a.startsWith('-'));
    const filters = args.filter(a => !a.startsWith('-'));
    if (filters.length !== 1 || flags.some(f => f !== '-r' && f !== '-er')) { console.error('jq shim: unsupported args ' + args.join(' ')); process.exit(2); }
    const strict = flags.includes('-er');
    let input = '';
    process.stdin.on('data', d => input += d);
    process.stdin.on('end', () => {
      let doc;
      try { doc = JSON.parse(input); } catch (e) { console.error('jq shim: invalid JSON'); process.exit(2); }
      const f = filters[0];
      const roots = '.packages[].targets[] | select(.kind | any(. == "lib" or . == "bin" or . == "proc-macro")) | .src_path';
      let out;
      if (f === '.target_directory') out = [doc.target_directory];
      else if (f === '.packages[] | .features.default[]?') out = doc.packages.flatMap(p => (p.features && p.features.default) || []);
      else if (f === '.packages[].manifest_path') out = doc.packages.map(p => p.manifest_path);
      else if (f === roots) out = doc.packages.flatMap(p => p.targets).filter(t => t.kind.some(k => k === 'lib' || k === 'bin' || k === 'proc-macro')).map(t => t.src_path);
      else { console.error('jq shim: unsupported filter ' + f); process.exit(2); }
      if (strict && (out.length === 0 || out[out.length - 1] == null || out[out.length - 1] === false)) { if (out.length) process.stdout.write(String(out[out.length - 1]) + '\n'); process.exit(1); }
      for (const v of out) process.stdout.write((v === null ? 'null' : String(v)) + '\n');
    });
    ```
- **S1.2** First side, on the S0 commit. These are mutants, never committed. Revert each one with `git checkout -- <file>` and check `git status --short` before the next. Run each from the repository root and report the output and the exit code.
  - **O1:** no `jq` on `PATH` (don't use the shim), and `#![forbid(unsafe_code)]` removed from meep-core: `sed -i 's/^#!\[forbid(unsafe_code)\]$//' crates/meep-core/src/lib.rs`, then `bash .github/scripts/check-forbid-unsafe.sh`. Expected: two `jq: command not found` lines, then `forbid-unsafe: clean`, exit 0. On a machine with a real `jq`, run it with a `PATH` that hides `jq`, or say that O1 could not be run.
  - **O2:** the same mutant, with `PATH="$SHIMS/metafail:$SHIMS/jqshim:$PATH"` (leave out `$SHIMS/jqshim` if `jq` is real). Expected: `error: injected cargo metadata failure`, then `forbid-unsafe: clean`, exit 0.
  - **O3:** an override in meep-core, `echo '#[allow(unsafe_code)] fn _m() {}' >> crates/meep-core/src/lib.rs`. Then make a script mutant outside the repository: `sed 's|crates tests Cargo.toml 2>/dev/null|crates tests Cargo.toml no-such-dir 2>/dev/null|' .github/scripts/check-forbid-unsafe.sh > "$SHIMS/old-mutant.sh"`. Run `bash "$SHIMS/old-mutant.sh"` with `$SHIMS/jqshim` first on `PATH` if `jq` is missing. Expected: the override line `crates/meep-core/src/lib.rs:32:#[allow(unsafe_code)] fn _m() {}`, then `forbid-unsafe: clean`, exit 0.

## S2. The script fails closed (VZ-01, PL-56)

- **S2.1** Replace the whole of `.github/scripts/check-forbid-unsafe.sh` with the EXACT text. Keep the file mode, `100644`.

  EXACT:
  ```
  #!/usr/bin/env bash
  # VZ-01 item 2: forbid unsafe code in every Meep crate. Run from the repository root.
  # Fails closed (PL-56): a missing tool, a failed cargo or grep call, or a check that finds nothing
  # to check is a failure, never a pass.
  set -euo pipefail
  if [ ! -f Cargo.toml ]; then
    echo "No Cargo.toml yet; unsafe-code check skipped."
    exit 0
  fi

  for tool in cargo jq; do
    if ! command -v "$tool" >/dev/null 2>&1; then
      echo "FAIL: $tool is required and was not found"
      exit 1
    fi
  done

  # Paths from cargo metadata are native; on Windows (Git Bash) they become POSIX paths.
  native_to_posix() {
    if command -v cygpath >/dev/null 2>&1; then cygpath -u -f -; else cat; fi
  }

  fail=0

  # 1. The workspace lint forbids unsafe code and every member inherits it (this covers tests too).
  if ! grep -Eq '^unsafe_code *= *"forbid"' Cargo.toml; then
    echo 'FAIL: [workspace.lints.rust] must set unsafe_code = "forbid"'; fail=1
  fi
  meta=$(cargo metadata --format-version 1 --no-deps) || { echo "FAIL: cargo metadata failed"; exit 1; }
  manifests=$(jq -r '.packages[].manifest_path' <<<"$meta" | native_to_posix) \
    || { echo "FAIL: could not read the package manifests"; exit 1; }
  [ -n "$manifests" ] || { echo "FAIL: cargo metadata listed no packages"; exit 1; }
  nm=0
  while IFS= read -r manifest; do
    nm=$((nm + 1))
    [ -f "$manifest" ] || { echo "FAIL: $manifest cannot be read"; fail=1; continue; }
    if ! { grep -Eq '^\[lints\]' "$manifest" && grep -Eq '^workspace *= *true' "$manifest"; }; then
      echo "FAIL: $manifest does not inherit the workspace lints"; fail=1
    fi
  done <<<"$manifests"

  # 2. Every library and binary crate root declares #![forbid(unsafe_code)].
  roots=$(jq -r '.packages[].targets[] | select(.kind | any(. == "lib" or . == "bin" or . == "proc-macro")) | .src_path' <<<"$meta" | native_to_posix) \
    || { echo "FAIL: could not read the crate roots"; exit 1; }
  [ -n "$roots" ] || { echo "FAIL: cargo metadata listed no library or binary crate roots"; exit 1; }
  nr=0
  while IFS= read -r src; do
    nr=$((nr + 1))
    [ -f "$src" ] || { echo "FAIL: $src cannot be read"; fail=1; continue; }
    if ! grep -q '#!\[forbid(unsafe_code)\]' <<<"$(head -n 20 "$src")"; then
      echo "FAIL: $src lacks #![forbid(unsafe_code)]"; fail=1
    fi
  done <<<"$roots"

  # 3. No overrides of the lint. grep exits 0 on a hit, 1 on none and 2 on an error; only 1 passes.
  dirs=()
  for d in crates tests; do
    if [ -d "$d" ]; then dirs+=("$d"); fi
  done
  rc=0
  grep -rEn 'allow\(unsafe_code\)|unsafe_code *= *"(allow|warn)"' --include='*.rs' --include='Cargo.toml' "${dirs[@]}" Cargo.toml || rc=$?
  case $rc in
    0) echo "FAIL: an unsafe_code override was found"; fail=1 ;;
    1) ;;
    *) echo "FAIL: the override search failed (grep exit $rc)"; fail=1 ;;
  esac

  echo "forbid-unsafe: checked $nm manifests and $nr crate roots"
  [ "$fail" -eq 0 ] && echo "forbid-unsafe: clean"
  exit "$fail"
  ```
- **S2.2** Commit S2.1 as one commit citing VZ-01, PL-56, ENG-03 and this directive. No trailers.
- **S2.3** Second side, on that commit. Put `$SHIMS/jqshim` first on `PATH` for every run except N1, but only if the machine has no `jq`. The mutants are the same as in S1.2. Revert each one and check `git status --short` before the next. Report every `FAIL:` line, the `checked` line and the exit code, with the worktree path replaced by `<repo>`.
  - **N0:** clean tree. Expected: `forbid-unsafe: checked 5 manifests and 6 crate roots`, `forbid-unsafe: clean`, exit 0.
  - **N1:** no `jq` on `PATH`. Expected: `FAIL: jq is required and was not found`, exit 1. On a machine with a real `jq`, run it with a `PATH` that hides `jq`.
  - **N2:** `PATH="$SHIMS/metafail:..."`. Expected: `FAIL: cargo metadata failed`, exit 1.
  - **N3:** O1's mutant (forbid removed). Expected: `FAIL: <repo>/crates/meep-core/src/lib.rs lacks #![forbid(unsafe_code)]`, exit 1.
  - **N4:** O3's override, with the real script. Expected: the override line, then `FAIL: an unsafe_code override was found`, exit 1.
  - **N5:** meep-web stops inheriting the workspace lints: `sed -i '/^\[lints\]$/,/^workspace = true$/d' crates/meep-web/Cargo.toml`. Expected: `FAIL: <repo>/crates/meep-web/Cargo.toml does not inherit the workspace lints`, exit 1.
  - **N6:** a script mutant outside the repository: `sed 's|"\${dirs\[@\]}" Cargo.toml|"${dirs[@]}" Cargo.toml no-such-dir|' .github/scripts/check-forbid-unsafe.sh > "$SHIMS/new-mutant.sh"`. Check that `grep -c no-such-dir "$SHIMS/new-mutant.sh"` prints `1`, then run `bash "$SHIMS/new-mutant.sh"` on the clean tree. Expected: `grep: no-such-dir: No such file or directory`, `FAIL: the override search failed (grep exit 2)`, exit 1.
  - **N7:** the compiler side of VZ-01 item 2, for the record: `echo '#[allow(dead_code)] unsafe fn _m() {}' >> crates/meep-core/src/lib.rs`, then `cargo check -p meep-core`. Expected: ``error: declaration of an `unsafe` function``, exit 101.

## S3. Accept when (the final tree)

Run with hint H1 and a custom `CARGO_TARGET_DIR`. Put `$SHIMS/jqshim` first on `PATH` only if the machine has no `jq`.

```
[ "$(git diff --name-only origin/main -- . ':!docs/directives')" = ".github/scripts/check-forbid-unsafe.sh" ] \
&& [ "$(git ls-files -s .github/scripts/check-forbid-unsafe.sh | cut -c1-6)" = 100644 ] \
&& grep -qx 'set -euo pipefail' .github/scripts/check-forbid-unsafe.sh \
&& [ -z "$(git status --short)" ] \
&& bash .github/scripts/check-forbid-unsafe.sh \
&& for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
&& bash .github/scripts/guard.sh
```

The orchestrator's dry run on `82a3e77` (Windows, Git Bash, no real `jq`, so the S1.1 shim was used):
- **O1:** two `jq: command not found` lines, then `forbid-unsafe: clean`, exit 0.
- **O2:** `error: injected cargo metadata failure`, two `jq shim: invalid JSON` lines, then `forbid-unsafe: clean`, exit 0.
- **O3:** the override line, then `forbid-unsafe: clean`, exit 0.
- **N0 to N7:** each as expected above. N0 checked 5 manifests and 6 crate roots.
- **S3:** clean. Every `check-*.sh` and `guard.sh` passed. `check-release-features.sh` here is still the old script, and its release build takes about 6 minutes.
- **Not run locally:** the script on `ubuntu-latest` with a real `jq` and without `cygpath`. CI's `forbid-unsafe` job runs it there, and the script fails closed if anything is missing.

## S4. Finish

1. Push and open a draft PR (`gh pr create --draft`). Title: `CI: forbid-unsafe check fails closed (VZ-01, PL-56)`. The body has NAMING's sections: what changed, verified, not verified, conflicts, owner questions. It lists:
   - the O1 to O3 lines;
   - the N0 to N7 lines, with `<repo>` for the worktree path;
   - the S3 result;
   - that `ci.yml`, `check-release-features.sh` and `DEV-SETUP.md` are untouched, so this PR does not conflict with 0915-CT's.
2. Wait for `all-green` and the separate `CodeQL` check. Keep your turn going and poll every 60 seconds.
   - If `build-macos` is cancelled with no steps run ("not acquired by Runner"), that is GitHub's macOS capacity, not the code. Report it and leave the rerun to the orchestrator.
   - If the `forbid-unsafe` job fails, stop and report its exact lines.
3. Report to the orchestrator:
   - the head SHA and the PR number;
   - the check results;
   - the GraphQL `reviewThreads` total and unresolved counts.
4. Don't mark the PR ready, don't merge it, and don't dismiss any alert.
