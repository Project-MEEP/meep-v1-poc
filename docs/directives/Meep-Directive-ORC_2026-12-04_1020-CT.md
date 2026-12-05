# Meep-Directive-ORC_2026-12-04_1020-CT

| Field | Value |
|---|---|
| Targets | New branch `ci/scripts-fail-closed` from `origin/main`. Makes `.github/scripts/check-logging.sh`, `.github/scripts/check-sec05.sh` and `.github/scripts/guard.sh` fail closed (ENG-03, SEC-05, LOG-01, PL-56). |
| Expected head | `main` at `82a3e77` or later. Check F1 to F3 first; stop if any is false. |
| Not in this directive | `check-release-features.sh`, `ci.yml`, `crates/meep-core/src/lib.rs` and `docs/standards/DEV-SETUP.md` (directive `Meep-Directive-ORC_2026-12-04_0915-CT`), and `check-forbid-unsafe.sh` (directive `Meep-Directive-ORC_2026-12-04_1003-CT`). This directive touches none of them, so the three pull requests do not conflict. |
| Standard | STD-02 |

**Owner confirmation:** the owner asked for this directive on 2026-12-04 ("draft check-scripts fix"), after the forbid-unsafe audit. Nothing here needs an owner decision. Each script keeps its checks, its FAIL wording, its clean-tree output and its file mode (`100644`); only the paths where a check could not run change, from "clean" to a FAIL.

The faults (fact, shown by S1.2 on `82a3e77`):
- `check-logging.sh` line 6 and `check-sec05.sh` lines 7, 23 and 32: if `git ls-files` errors, the file list is empty and the script passes ("no Rust yet" or "clean").
- `check-logging.sh` line 8 and `check-sec05.sh` lines 9, 19, 25, 38 and 81: `2>/dev/null || true` hides grep exit 2 (a file or a pattern grep cannot read). `xargs` also turns grep exit 1 and 2 into the same exit 123, so the fix wraps grep: exit 2 becomes 255, `xargs` stops with exit 124, and the script fails.
- `check-sec05.sh`: a tracked file missing from the working tree is skipped without a word. The new script lists unreadable tracked files and fails.
- `guard.sh` lines 9, 12, 53 and 71: the exit codes of `git ls-files` and `git grep` are ignored. Outside a git working tree, or when either command fails, it prints `guard: clean`. Checks 1 and 2 then see no files, and checks 3 to 5 see no blobs.
- `guard.sh` line 59: a blob that `git cat-file` cannot read is skipped. The blob was still searched as it is by `git grep`; only its extra readings (NUL bytes removed, UTF-16 decoded) are lost. It is fixed here anyway, because the fix is one line and a skipped file is a check that did not run. In practice it happens only during an unresolved merge (no stage-0 entry), when a "clean" result means nothing.

Not changed, on purpose:
- No `set -e` and no `pipefail` in `check-sec05.sh` and `guard.sh`. Both have `| grep -q` pipelines (for example `check-sec05.sh` line 14), and under `pipefail` an early `grep -q` exit turns the writer's SIGPIPE into a missed match. Every git and grep call that matters is checked explicitly instead. `check-logging.sh` gets `set -uo pipefail`: it has no such pipeline.
- `guard.sh`'s `iconv -c ... || rm -f` stays: the UTF-16 reading is a best-effort extra reading on top of the as-is search.

`check-sec05.sh` check (c) now reads the comment-stripped storage sources once (`decls`) instead of once per SQL name. Same result, and the `xargs: sed: terminated by signal 13` lines it printed on every run are gone.

## Standing rules

- Copy EXACT blocks byte for byte. Change nothing else.
- Don't install anything. The S1.1 shims stay outside the repository and are never committed.
- Keep each script's file mode `100644`.
- No trailers. No local paths or account names in commits or PR text; write the worktree path as `<repo>`.

## Stop-if facts (check before S1)

- F1. On `origin/main`, the three scripts are unchanged since `82a3e77`: `git rev-parse origin/main:.github/scripts/check-logging.sh` starts with `1811ff85e905`, `check-sec05.sh` with `48739f487c2e`, and `guard.sh` with `7a154993bfa4`.
- F2. `git ls-files -s .github/scripts/check-logging.sh .github/scripts/check-sec05.sh .github/scripts/guard.sh` shows mode `100644` for all three.
- F3. This git supports `-P`: `git grep --cached -l -P 'x' > /dev/null; [ $? -le 1 ]` succeeds. (The new `guard.sh` fails if it does not, and so would CI.)

## S0. Record

- **S0.1** Create branch `ci/scripts-fail-closed` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-12-04_1020-CT.md`, citing ENG-03, PL-56 and this directive. No trailers.

## S1. First side: the old scripts pass without checking

- **S1.1** Outside the repository, make a folder `$SH` (for example `${TMPDIR:-/tmp}/meep-shims-cs`) with the subfolders `gitlsfail`, `gitgrepfail`, `gitgrepofail` and `old`. Put the four files below in it, and make the three `git` shims and `run.sh` executable. Then:
  ```
  export REAL_GIT="$(command -v git)"
  for f in check-logging check-sec05 guard; do git show 82a3e77:.github/scripts/$f.sh > "$SH/old/$f.sh"; done
  ```
  - **`gitlsfail/git`**: `git ls-files` fails; every other git command goes to the real git.

    EXACT (`gitlsfail/git`):
    ```
    #!/usr/bin/env bash
    # Test shim: `git ls-files` fails; every other git command goes to the real git.
    args=("$@"); i=0
    while [ "$i" -lt "${#args[@]}" ]; do
      case ${args[$i]} in -c) i=$((i + 2)) ;; -*) i=$((i + 1)) ;; *) break ;; esac
    done
    if [ "${args[$i]:-}" = ls-files ]; then echo "error: injected git ls-files failure" >&2; exit 128; fi
    exec "$REAL_GIT" "$@"
    ```
  - **`gitgrepfail/git`**: `git grep` fails.

    EXACT (`gitgrepfail/git`):
    ```
    #!/usr/bin/env bash
    # Test shim: `git grep` fails; every other git command goes to the real git.
    args=("$@"); i=0
    while [ "$i" -lt "${#args[@]}" ]; do
      case ${args[$i]} in -c) i=$((i + 2)) ;; -*) i=$((i + 1)) ;; *) break ;; esac
    done
    if [ "${args[$i]:-}" = grep ]; then echo "error: injected git grep failure" >&2; exit 128; fi
    exec "$REAL_GIT" "$@"
    ```
  - **`gitgrepofail/git`**: a `git grep` with `-o` fails (the guard's scan for checks 3 to 5); the NUL-byte search still works.

    EXACT (`gitgrepofail/git`):
    ```
    #!/usr/bin/env bash
    # Test shim: a `git grep` with -o fails (the guard's scan); every other git command goes to the real git.
    for a in "$@"; do [ "$a" = -o ] && { echo "error: injected git grep -o failure" >&2; exit 128; }; done
    exec "$REAL_GIT" "$@"
    ```
  - **`run.sh`**: runs every case and reverts the tree after each one. It stops with `TREE NOT CLEAN` if a revert leaves anything behind. The violations are synthetic.

    EXACT (`run.sh`):
    ```
    #!/usr/bin/env bash
    # Two-sided dry run for the check-scripts directive. Run from the repository root.
    # usage: run.sh <old|new>  (old = the scripts at 82a3e77, written to $SH/old by S1.1; new = the working tree)
    set -u
    SH=$(cd "$(dirname "$0")" && pwd)
    side=$1
    script() { if [ "$side" = old ]; then echo "$SH/old/$1.sh"; else echo ".github/scripts/$1.sh"; fi; }
    show() { # name, command...
      local name=$1; shift
      local out rc
      out=$("$@" 2>&1); rc=$?
      printf '%s | exit %s | %s\n' "$name" "$rc" "$(printf '%s\n' "$out" | grep -E 'FAIL|clean|no Rust' | head -3 | tr '\n' '/' )"
    }
    revert() { git reset -q; git checkout -q -- .; rm -f data/real.txt docs/mutant-email.txt; rmdir data 2>/dev/null; [ -z "$(git status --short)" ] || { echo "TREE NOT CLEAN"; git status --short; exit 9; }; }
    VL='fn _m() { println!("x"); }'
    VS='fn _l() { let _ = Box::leak(Box::new(1)); }'
    lib=crates/meep-core/src/lib.rs
  
    show L0-clean bash "$(script check-logging)"
    echo "$VL" >> $lib
    show L1-lsfiles-fails env PATH="$SH/gitlsfail:$PATH" bash "$(script check-logging)"
    sed 's/\b(println/\b((println/' "$(script check-logging)" > "$SH/m-logging.sh"
    show L2-grep-exit2 bash "$SH/m-logging.sh"
    show L3-violation bash "$(script check-logging)"
    revert
  
    show S0-clean bash "$(script check-sec05)"
    echo "$VS" >> $lib
    show S1-lsfiles-fails env PATH="$SH/gitlsfail:$PATH" bash "$(script check-sec05)"
    sed "s/'Box::leak|/'(Box::leak|/" "$(script check-sec05)" > "$SH/m-sec05.sh"
    show S2-grep-exit2 bash "$SH/m-sec05.sh"
    show S3-violation bash "$(script check-sec05)"
    revert
    rm -f crates/meep-core/src/address.rs
    show S4-tracked-file-missing bash "$(script check-sec05)"
    revert
    printf '%s\n' 'fn _i(b: &mut fluent::FluentBundle<()>) { b.set_use_isolating(false); }' >> crates/meep-web/src/i18n.rs
    show S5-isolation-off bash "$(script check-sec05)"
    revert
  
    show G0-clean bash "$(script guard)"
    mkdir -p data; echo "synthetic" > data/real.txt; git add -f data/real.txt
    show G1-lsfiles-fails env PATH="$SH/gitlsfail:$PATH" bash "$(script guard)"
    show G2-violation-data bash "$(script guard)"
    revert
    printf 'contact: %s@%s\n' someone mailhost.net > docs/mutant-email.txt; git add docs/mutant-email.txt
    show G3-gitgrep-fails env PATH="$SH/gitgrepfail:$PATH" bash "$(script guard)"
    show G4-violation-email bash "$(script guard)"
    revert
    mkdir -p "$SH/nogit-$side"; git archive HEAD | tar -x -C "$SH/nogit-$side"
    g=$(script guard); case $g in /*) ;; *) g="$PWD/$g" ;; esac
    show G5-outside-git bash -c "cd '$SH/nogit-$side' && GIT_CEILING_DIRECTORIES='$SH' bash '$g'"
    show G6-scan-grep-fails env PATH="$SH/gitgrepofail:$PATH" bash "$(script guard)"
    sed "s/'format!|/'(format!|/" "$(script check-sec05)" > "$SH/m2-sec05.sh"
    show S6-check5-grep-exit2 bash "$SH/m2-sec05.sh"
    echo "tree: $(git status --short | wc -l) changes"
    ```
- **S1.2** On the S0 commit, from the repository root, run `bash "$SH/run.sh" old`. Expected, one line per case (`name | exit | first FAIL or clean line`):

  | Case | Expected (old) |
  |---|---|
  | L0-clean | exit 0, `check-logging: clean` |
  | L1-lsfiles-fails | exit 0, `check-logging: no Rust yet` (fails open) |
  | L2-grep-exit2 | exit 0, `check-logging: clean` (fails open) |
  | L3-violation | exit 1, `FAIL: logging outside the typed log module (LOG-01 item 6):` |
  | S0-clean | exit 0, `check-sec05: clean` |
  | S1-lsfiles-fails | exit 0, `check-sec05: clean` (fails open) |
  | S2-grep-exit2 | exit 0, `check-sec05: clean` (fails open) |
  | S3-violation | exit 1, `FAIL: Box::leak, String::leak or Vec::leak (SEC-05 item 1):` |
  | S4-tracked-file-missing | exit 0, `check-sec05: clean` (fails open) |
  | S5-isolation-off | exit 1, `FAIL: Fluent isolation turned off outside tests (SEC-05 item 5):` |
  | G0-clean | exit 0, `guard: clean` |
  | G1-lsfiles-fails | exit 0, `guard: clean` (fails open; `data/real.txt` is staged) |
  | G2-violation-data | exit 1, `FAIL: files under data/ are tracked:` |
  | G3-gitgrep-fails | exit 0, `guard: clean` (fails open; an email address is staged) |
  | G4-violation-email | exit 1, `FAIL: email address found:` |
  | G5-outside-git | exit 0, `guard: clean` (fails open) |
  | G6-scan-grep-fails | exit 0, `guard: clean` (fails open) |
  | S6-check5-grep-exit2 | exit 0, `check-sec05: clean` (fails open) |

  The last line must be `tree: 0 changes`. Report the whole output. Stop if any line differs.

## S2. The fixed scripts

- **S2.1** Replace `.github/scripts/check-logging.sh` with the EXACT text.

  EXACT:
  ```
  #!/usr/bin/env bash
  # LOG-01 item 6: the only way to log is crates/meep-core/src/log (typed API).
  # Fails on print/println/eprint/eprintln/dbg and direct tracing or log macros elsewhere in library and binary code.
  # Tests may print. Passes while no Rust exists.
  # A check that cannot run fails, never passes (PL-56): a git or grep error is a FAIL.
  set -uo pipefail

  # grep_files ARGS: run grep ARGS over the newline-separated file list on standard input and print the
  # matches. Returns 0 whether or not anything matched, and 2 when grep could not read a file or the
  # pattern (grep exit 2 makes the wrapper exit 255, so xargs stops and exits 124).
  grep_files() {
    local rc=0
    xargs -d '\n' sh -c 'grep "$@"; r=$?; [ "$r" -le 1 ] || exit 255; exit "$r"' grep "$@" || rc=$?
    case $rc in 0 | 123) return 0 ;; *) return 2 ;; esac
  }

  all=$(git ls-files '*.rs') || { echo "FAIL: git ls-files failed, so check-logging cannot list the Rust files"; exit 1; }
  rs=$(grep -v '/tests/\|^tests/\|/benches/\|/fuzz/\|^crates/meep-core/src/log/' <<< "$all")
  [ -z "$rs" ] && { echo "check-logging: no Rust yet"; exit 0; }
  hits=$(printf '%s\n' "$rs" | grep_files -nE '\b(println|eprintln|print|eprint|dbg)!|\b(tracing|log)::(trace|debug|info|warn|error)!|use (tracing|log)\b') \
    || { echo "FAIL: grep could not read every Rust file, so check-logging did not run (LOG-01 item 6)"; exit 1; }
  if [ -n "$hits" ]; then echo "FAIL: logging outside the typed log module (LOG-01 item 6):"; echo "$hits"; exit 1; fi
  echo "check-logging: clean"
  ```
- **S2.2** Replace `.github/scripts/check-sec05.sh` with the EXACT text.

  EXACT:
  ```
  #!/usr/bin/env bash
  # SEC-05 items 1 and 2: SQL only as static text through the storage wrapper (check 5: static SQL inside crates/meep-storage/src, with the one D11 key-statement exception); templates escape by default.
  # Fails on: Box::leak, String::leak or Vec::leak anywhere; set_use_isolating(false) outside test code; rusqlite use outside crates/meep-storage; `|safe` in any template. Check 5 fails on: a format!, format_args!, concat!, write!, writeln!, .push_str(, .replace(, .replacen( or .add( line in crates/meep-storage/src without the D11 marker; a .execute(, .execute_batch(, .prepare(, .prepare_cached(, .prepare_with_flags(, .query_row( or .query_map( call (or the Type::execute(conn, ...) path form, SQL as second argument) whose SQL argument is neither a string literal nor an UPPER_SNAKE_CASE name declared (outside a comment) as a const or static &str, without the marker; any number of markers other than exactly one; a method-form SQL call (.execute( and the rest) anywhere in crates/meep-storage/src outside the wrapper crates/meep-storage/src/sql.rs without the marker, since every store query goes through the wrapper (T127, FR-051).
  # Passes while no Rust or templates exist.
  # A check that cannot run fails, never passes (PL-56): a git error, a listed file that cannot be read,
  # or a grep error (exit 2) is a FAIL.
  set -u
  fail=0

  # grep_files ARGS: run grep ARGS over the newline-separated file list on standard input and print the
  # matches. Returns 0 whether or not anything matched, and 2 when grep could not read a file or the
  # pattern (grep exit 2 makes the wrapper exit 255, so xargs stops and exits 124).
  grep_files() {
    local rc=0
    xargs -d '\n' sh -c 'grep "$@"; r=$?; [ "$r" -le 1 ] || exit 255; exit "$r"' grep "$@" || rc=$?
    case $rc in 0 | 123) return 0 ;; *) return 2 ;; esac
  }
  # unreadable: print every name in the newline-separated list on standard input that is not a readable file.
  unreadable() { while IFS= read -r f; do [ -z "$f" ] || [ -r "$f" ] || printf '%s\n' "$f"; done; }
  grep_failed() { echo "FAIL: grep could not read every file, so check-sec05 did not run (SEC-05)"; exit 1; }

  rs=$(git ls-files '*.rs') || { echo "FAIL: git ls-files failed, so check-sec05 cannot list the Rust files"; exit 1; }
  lost=$(unreadable <<< "$rs")
  if [ -n "$lost" ]; then echo "FAIL: tracked Rust files that cannot be read, so check-sec05 did not run (SEC-05):"; echo "$lost"; exit 1; fi
  if [ -n "$rs" ]; then
    hits=$(printf '%s\n' "$rs" | grep_files -nE 'Box::leak|String::leak|Vec::leak') || grep_failed
    [ -n "$hits" ] && { echo "FAIL: Box::leak, String::leak or Vec::leak (SEC-05 item 1):"; echo "$hits"; fail=1; }
    iso=""
    while IFS= read -r f; do
      # join lines so a call split across lines is still matched
      if tr '\n\r' '  ' < "$f" | grep -qE 'set_use_isolating[[:space:]]*\([[:space:]]*false'; then iso="$iso$f"$'\n'; fi
    done < <(printf '%s\n' "$rs" | grep -vE '/tests/|_test\.rs$')
    [ -n "$iso" ] && { echo "FAIL: Fluent isolation turned off outside tests (SEC-05 item 5):"; echo "$iso"; fail=1; }
    outside=$(printf '%s\n' "$rs" | grep -v '^crates/meep-storage/' || true)
    if [ -n "$outside" ]; then
      hits=$(printf '%s\n' "$outside" | grep_files -nE 'use rusqlite|rusqlite::|\.(execute_batch|prepare|prepare_cached)\(') || grep_failed
      [ -n "$hits" ] && { echo "FAIL: database access outside crates/meep-storage (SEC-05 item 1):"; echo "$hits"; fail=1; }
    fi
  fi
  tracked=$(git ls-files) || { echo "FAIL: git ls-files failed, so check-sec05 cannot list the templates"; exit 1; }
  tpl=$(printf '%s\n' "$tracked" | grep -E '\.(html|htm|jinja|j2|askama)$|/templates/' | grep -v '^specs/\|^docs/' || true)
  lost=$(unreadable <<< "$tpl")
  if [ -n "$lost" ]; then echo "FAIL: tracked templates that cannot be read, so check-sec05 did not run (SEC-05):"; echo "$lost"; exit 1; fi
  if [ -n "$tpl" ]; then
    hits=$(printf '%s\n' "$tpl" | grep_files -nE '\|[[:space:]]*safe\b|escape[[:space:]]*=[[:space:]]*"?none') || grep_failed
    [ -n "$hits" ] && { echo "FAIL: |safe or disabled escaping in a template (SEC-05 item 2):"; echo "$hits"; fail=1; }
  fi
  # Check 5 (SEC-05 item 1, owner decision D11-A): SQL in crates/meep-storage/src is static text.
  # The one allowed exception is the SQLCipher key statement, whose line ends with the marker below.
  marker='// SEC-05 exception (D11)'
  marker_re='// SEC-05 exception \(D11\)'
  src=$(git ls-files 'crates/meep-storage/src/*.rs') || { echo "FAIL: git ls-files failed, so check-sec05 cannot list the storage sources"; exit 1; }
  if [ -n "$src" ]; then
    (
      export LC_ALL=C   # byte offsets below must match bytes
      bad=0
      # (a) no text-building macro, push_str, replace, replacen or add unless the same line ends with the marker
      built=$(printf '%s\n' "$src" | grep_files -nHE 'format!|format_args!|concat!|write!|writeln!|\.push_str\(|\.replace\(|\.replacen\(|\.add\(') || grep_failed
      hits=$(printf '%s\n' "$built" | grep -vE "${marker_re}[[:space:]]*$" || true)
      [ -n "$hits" ] && { echo "FAIL: text built at run time in crates/meep-storage/src without the D11 marker (SEC-05 item 1):"; echo "$hits"; bad=1; }
      # (b) the SQL argument of every SQL call (the first for .call(, the second for Type::call(c, ...))
      #     is a string literal, or an UPPER_SNAKE_CASE name declared as `const NAME: &str` or `static NAME: &str`
      sql_hits=""
      route_hits=""
      wrapper='crates/meep-storage/src/sql.rs'
      # the storage sources with comments stripped, read once for check (c)
      decls=$(printf '%s\n' "$src" | xargs -d '\n' sed 's|//.*$||') || { echo "FAIL: sed could not read every storage source, so check-sec05 did not run (SEC-05)"; exit 1; }
      while IFS= read -r f; do
        joined=$(tr '\n\r' '  ' < "$f")   # one line, as check 2 does; offsets stay equal to file bytes
        while IFS=: read -r off tok; do
          [ -n "$off" ] || continue
          call=${joined:$off}
          call=${call%%;*}   # up to the next semicolon
          case $call in *"$marker"*) continue ;; esac
          arg=${call#*\(}
          case $tok in ::*) arg=${arg#*,} ;; esac   # path-call form: the SQL is the second argument
          arg=${arg#"${arg%%[![:space:]]*}"}
          # (e) every store query goes through the wrapper (T127, FR-051): a method-form call is allowed
          #     only inside the wrapper, and there only on its own `&'static str` parameter `sql`
          case $tok in
            .*)
              if [ "$f" = "$wrapper" ] && [[ $arg =~ ^sql[[:space:]]*[,\)] ]]; then continue; fi
              if [ "$f" != "$wrapper" ]; then
                line=$(( $(head -c "$off" "$f" | tr -cd '\n' | wc -c) + 1 ))
                route_hits="$route_hits$f:$line: ${call:0:70}"$'\n'
                continue
              fi
              ;;
          esac
          if [[ $arg =~ ^(\"|r\"|r#\") ]]; then continue; fi
          if [[ $arg =~ ^([A-Z][A-Z0-9_]*)[[:space:]]*[,\)] ]]; then
            name=${BASH_REMATCH[1]}
            # (c) the name must be declared as a &str constant or static somewhere in the storage sources
            # comments are stripped first, so a declaration that only appears after // does not count
            if grep -qE "(const|static)[[:space:]]+$name[[:space:]]*:[[:space:]]*&('static[[:space:]]+)?str" <<< "$decls"; then continue; fi
          fi
          line=$(( $(head -c "$off" "$f" | tr -cd '\n' | wc -c) + 1 ))
          sql_hits="$sql_hits$f:$line: ${call:0:70}"$'\n'
        done < <(printf '%s' "$joined" | grep -obE '(\.|::)(execute|execute_batch|prepare|prepare_cached|prepare_with_flags|query_row|query_map)\(')
      done <<< "$src"
      [ -n "$route_hits" ] && { echo "FAIL: SQL call in crates/meep-storage/src that does not go through the wrapper sql.rs (SEC-05 item 1, FR-051):"; printf '%s' "$route_hits"; bad=1; }
      [ -n "$sql_hits" ] && { echo "FAIL: SQL that is not a string literal or a declared UPPER_SNAKE_CASE &str constant in crates/meep-storage/src (SEC-05 item 1):"; printf '%s' "$sql_hits"; bad=1; }
      # (d) exactly one D11 marker: the key statement
      marks=$(printf '%s\n' "$src" | grep_files -nHF "$marker") || grep_failed
      count=0; [ -n "$marks" ] && count=$(printf '%s\n' "$marks" | wc -l)
      if [ "$count" -ne 1 ]; then echo "FAIL: crates/meep-storage/src must hold exactly one '$marker' marker, found $count (SEC-05 item 1):"; [ -n "$marks" ] && echo "$marks"; bad=1; fi
      exit "$bad"
    ) || fail=1
  fi
  [ "$fail" -eq 0 ] && echo "check-sec05: clean"
  exit "$fail"
  ```
- **S2.3** Replace `.github/scripts/guard.sh` with the EXACT text.

  EXACT:
  ```
  #!/usr/bin/env bash
  # Guard: keep real data, secrets and personal contact info out of the public repo.
  # Run from the repository root. Exits non-zero on any finding.
  set -u
  fail=0

  # A check that cannot run fails, never passes (PL-56): outside a git working tree, or when a git or
  # grep command errors, the guard says so and fails instead of printing "guard: clean".
  git rev-parse --is-inside-work-tree > /dev/null 2>&1 \
    || { echo "FAIL: not inside a git working tree, so the guard cannot read the tracked files"; exit 1; }
  git ls-files -z > /dev/null || { echo "FAIL: git ls-files failed, so the guard cannot read the tracked files"; exit 1; }

  # Tracked names, exactly as stored: read NUL-delimited, so Git never quotes a name. A name with a
  # line break would be split below, so it fails here instead.
  if [ "$(git ls-files -z | tr -cd '\n' | wc -c)" -ne 0 ]; then
    echo "FAIL: a tracked file name contains a line break, so the checks below cannot read it"; fail=1
  fi
  files=$(git ls-files -z | tr '\000' '\n')
  [ -n "$files" ] || { echo "FAIL: git listed no tracked files, so the guard cannot run"; exit 1; }

  # 1. Real-data folder must never be tracked
  if printf '%s\n' "$files" | grep -E '^data/' >/dev/null; then
    echo "FAIL: files under data/ are tracked:"; printf '%s\n' "$files" | grep -E '^data/'; fail=1
  fi

  # 2. Images and PDFs only inside synthetic test fixtures
  bad=$(printf '%s\n' "$files" | grep -Ei '\.(png|jpe?g|gif|webp|heic|bmp|tiff?|pdf)$' | grep -Ev '^tests/fixtures/' || true)
  if [ -n "$bad" ]; then
    echo "FAIL: image/PDF outside tests/fixtures/:"; echo "$bad"; fail=1
  fi

  # Checks 3 to 5 read the staged blob (stage 0) of every tracked file, never the working tree, and
  # never parse a file name out of anything but NUL-delimited output. `git grep --cached -a` reads
  # every blob as it is. A blob that holds NUL bytes (a binary, or UTF-16 text) is also read twice
  # more: with its NUL bytes removed (UTF-16 text in the ASCII range becomes plain text), and, when it
  # looks like UTF-16 (a byte-order mark, or NUL bytes in most odd or most even positions of its first
  # 4096 bytes), decoded to UTF-8 by iconv, so text that starts with a non-ASCII letter is read too
  # (SEC-06). A hit found more than once is shown once. Hits print as file:line and a masked value:
  # a secret, an email address or an account name never reaches the CI log.
  utf16_kind() {
    local bytes
    bytes=$(head -c 4096 -- "$1" | od -An -v -tx1 | tr -s ' \n' '  ')
    case "$bytes" in
      " ff fe"*) echo UTF-16LE; return ;;
      " fe ff"*) echo UTF-16BE; return ;;
    esac
    printf '%s\n' "$bytes" | awk '{
      pairs = int(NF / 2); odd = 0; even = 0
      for (i = 1; i <= 2 * pairs; i++) if ($i == "00") { if (i % 2 == 0) odd++; else even++ }
      if (pairs >= 2 && odd * 10 >= pairs * 4 && even * 10 < pairs) print "UTF-16LE"
      else if (pairs >= 2 && even * 10 >= pairs * 4 && odd * 10 < pairs) print "UTF-16BE"
    }'
  }

  work=$(mktemp -d) || { echo "FAIL: no temporary folder"; exit 1; }
  trap 'rm -rf "$work"' EXIT
  # Blobs that hold a NUL byte anywhere (not only in the first 8000 bytes, which is all that `git grep -I`
  # looks at).
  # `git grep --cached` does not search symlink entries, so their blobs (the link targets) are read here too.
  nul_list=$(git grep --cached -a -l -z -P '\x00' | tr '\000' '\n'; exit "${PIPESTATUS[0]}")
  rc=$?
  [ "$rc" -le 1 ] || { echo "FAIL: git grep failed (exit $rc), so the guard cannot find the blobs that hold NUL bytes"; exit 1; }
  links=$(git ls-files -s -z | tr '\000' '\n' | sed -n "s/^120000 [0-9a-f]* 0"$'\t'"//p"; exit "${PIPESTATUS[0]}") \
    || { echo "FAIL: git ls-files failed, so the guard cannot read the symlink entries"; exit 1; }
  nul_blobs=$nul_list$'\n'$links
  k=0
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    k=$((k + 1))
    git cat-file blob ":0:$f" > "$work/blob" 2>/dev/null || {
      echo "FAIL: could not read the staged copy of a tracked file that holds NUL bytes, so checks 3 to 5 cannot read it:"
      printf '%s\n' "$f"; fail=1; continue
    }
    printf '%s' "$f" > "$work/name$k"
    tr -d '\000' < "$work/blob" > "$work/text$k.0"
    enc=$(utf16_kind "$work/blob")
    if [ -n "$enc" ]; then
      iconv -c -f "$enc" -t UTF-8 < "$work/blob" > "$work/text$k.1" 2>/dev/null || rm -f "$work/text$k.1"
    fi
  done <<< "$nul_blobs"

  # scan ERE [-i]: one record per hit, "name NUL line NUL match LF", from every blob as it is and
  # from the extra readings of blobs that hold NUL bytes.
  # A git grep or grep that fails (exit 2 or more) leaves the file scan-failed in $work, and the guard fails.
  scan() {
    local rc=0
    git -c grep.column=false -c grep.patternType=extended grep --cached --no-color -z -n -o -a ${2:-} -e "$1" || rc=$?
    [ "$rc" -le 1 ] || : > "$work/scan-failed"
    local t k
    for t in "$work"/text*; do
      [ -e "$t" ] || continue
      k=${t##*/text}; k=${k%.*}
      { grep -naEo ${2:-} -e "$1" -- "$t" || [ "$?" -le 1 ] || : > "$work/scan-failed"; } | while IFS= read -r hit; do
        printf '%s\0%s\0%s\n' "$(cat "$work/name$k")" "${hit%%:*}" "${hit#*:}"
      done
    done
  }

  # 3. Secrets and key material (FR-051): the value is never printed, only its kind.
  secret_re='gh[pousr]_[A-Za-z0-9]{20,}|sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*PRIVATE KEY-----'
  secret_kind() {
    case "$1" in
      gh*) echo "<GitHub token>" ;;
      sk-*) echo "<sk- API key>" ;;
      AKIA*) echo "<AWS access key ID>" ;;
      *) echo "<private key block>" ;;
    esac
  }
  secrets=$(scan "$secret_re" | while IFS= read -r -d '' f && IFS= read -r -d '' l && IFS= read -r m; do
      printf '%s:%s: %s\n' "$f" "$l" "$(secret_kind "$m")"
    done | awk '!seen[$0]++')
  if [ -n "$secrets" ]; then
    echo "FAIL: possible secret:"; echo "$secrets"; fail=1
  fi

  # 4. Personal email addresses (example.* and GitHub noreply are allowed); printed masked.
  email_re='[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}'
  email_allow_re='@(example\.(com|org|net)|users\.noreply\.github\.com)$'
  emails=$(scan "$email_re" | while IFS= read -r -d '' f && IFS= read -r -d '' l && IFS= read -r m; do
      printf '%s\n' "$m" | grep -Eiq -- "$email_allow_re" && continue
      printf '%s:%s: %s\n' "$f" "$l" "<email address>"
    done | awk '!seen[$0]++')
  if [ -n "$emails" ]; then
    echo "FAIL: email address found:"; echo "$emails"; fail=1
  fi

  # 5. Local user paths (CLAUDE.md rule 4, SEC-06): a Windows Users-folder, /home or /Users path
  #    that names an account, a Claude temp folder, or a Claude worktree path. Only the synthetic
  #    names bob, alice and example, GitHub's runner, and the placeholders … and ... are allowed.
  #    An account name runs to the next separator: on Windows it may hold spaces and non-ASCII
  #    letters, and elsewhere it ends at whitespace. A name never holds % or $, so placeholders such
  #    as %s or $USER are not names. The allowlist must match the whole name.
  #    Separators may be doubled (JSON or escaped literals). Hits print with everything after the
  #    prefix masked.
  path_re='[A-Za-z]:[\\/]+Users[\\/]+[^\\/:*?"<>|`%$[:cntrl:]]+|/(home|Users)/[^/\\:*?"<>|`%$,;()[:space:][:cntrl:]]+|AppData[\\/]+Local[\\/]+Temp[\\/]+claude|[\\/]+[.]claude[\\/]+worktrees[\\/]+'
  allow_re='^([A-Za-z]:[\\/]+Users[\\/]+|/(home|Users)/)(bob|alice|example|runner|…|[.][.][.])$'
  mask_paths() {
    grep -Eiv "$allow_re" | sed -E \
      -e 's#^([A-Za-z]:[\\/]+Users[\\/]+|/(home|Users)/).*$#\1<name>#I' \
      -e 's#^AppData[\\/]+Local[\\/]+Temp[\\/]+claude$#<claude-temp>#I' \
      -e 's#^[\\/]+[.]claude[\\/]+worktrees[\\/]+$#<claude-worktree>#I'
  }
  paths=$(scan "$path_re" -i | while IFS= read -r -d '' f && IFS= read -r -d '' l && IFS= read -r m; do
      printf '%s\n' "$m" | mask_paths | while IFS= read -r masked; do
        printf '%s:%s: %s\n' "$f" "$l" "$masked"
      done
    done | awk '!seen[$0]++')
  if [ -n "$paths" ]; then
    echo "FAIL: local user path found:"; echo "$paths"; fail=1
  fi

  # 6. Checks 3 to 5 on the pull request title and body (SEC-06, owner D16-A). CI passes only the
  #    pull request number; the title and body are fetched here with the job's read-only token, so
  #    they never appear in the workflow log. PR_TEXT stands in for them in local tests. Hits print
  #    masked, as above.
  if [ -n "${PR_NUMBER:-}" ]; then
    if ! PR_TEXT=$(gh api "repos/${GITHUB_REPOSITORY}/pulls/${PR_NUMBER}" --jq '.title, (.body // "")' 2>/dev/null); then
      echo "FAIL: could not read the pull request title and body"; fail=1
    fi
  fi
  if [ -n "${PR_TEXT:-}" ]; then
    prsecrets=$(printf '%s\n' "$PR_TEXT" | grep -aEo -- "$secret_re" | while IFS= read -r m; do secret_kind "$m"; done)
    if [ -n "$prsecrets" ]; then
      echo "FAIL: possible secret in the pull request title or body:"; echo "$prsecrets"; fail=1
    fi
    premails=$(printf '%s\n' "$PR_TEXT" | grep -aEo -- "$email_re" | grep -Eiv -- "$email_allow_re" | sed 's/.*/<email address>/')
    if [ -n "$premails" ]; then
      echo "FAIL: email address in the pull request title or body:"; echo "$premails"; fail=1
    fi
    prpaths=$(printf '%s\n' "$PR_TEXT" | grep -aEoi -- "$path_re" | mask_paths || true)
    if [ -n "$prpaths" ]; then
      echo "FAIL: local user path in the pull request title or body:"; echo "$prpaths"; fail=1
    fi
  fi

  if [ -e "$work/scan-failed" ]; then
    echo "FAIL: git grep or grep failed, so checks 3 to 5 did not read every file"; fail=1
  fi

  [ "$fail" -eq 0 ] && echo "guard: clean"
  exit "$fail"
  ```
- **S2.4** Check: `git hash-object` of the three files starts with `efb72be9f239` (`check-logging.sh`), `bbafc7b87fc4` (`check-sec05.sh`) and `6c6c99307453` (`guard.sh`). If not, the copy is not byte-identical: fix it before committing.
- Commit S2 as one commit citing ENG-03, SEC-05, LOG-01, PL-56 and this directive. No trailers.

## S3. Second side: the new scripts fail closed

- **S3.1** On the S2 commit, run `bash "$SH/run.sh" new`. Expected:

  | Case | Expected (new) |
  |---|---|
  | L0-clean | exit 0, `check-logging: clean` |
  | L1-lsfiles-fails | exit 1, `FAIL: git ls-files failed, so check-logging cannot list the Rust files` |
  | L2-grep-exit2 | exit 1, `FAIL: grep could not read every Rust file, so check-logging did not run (LOG-01 item 6)` |
  | L3-violation | exit 1, `FAIL: logging outside the typed log module (LOG-01 item 6):` |
  | S0-clean | exit 0, `check-sec05: clean` |
  | S1-lsfiles-fails | exit 1, `FAIL: git ls-files failed, so check-sec05 cannot list the Rust files` |
  | S2-grep-exit2 | exit 1, `FAIL: grep could not read every file, so check-sec05 did not run (SEC-05)` |
  | S3-violation | exit 1, `FAIL: Box::leak, String::leak or Vec::leak (SEC-05 item 1):` |
  | S4-tracked-file-missing | exit 1, `FAIL: tracked Rust files that cannot be read, so check-sec05 did not run (SEC-05):` |
  | S5-isolation-off | exit 1, `FAIL: Fluent isolation turned off outside tests (SEC-05 item 5):` |
  | G0-clean | exit 0, `guard: clean` |
  | G1-lsfiles-fails | exit 1, `FAIL: git ls-files failed, so the guard cannot read the tracked files` |
  | G2-violation-data | exit 1, `FAIL: files under data/ are tracked:` |
  | G3-gitgrep-fails | exit 1, `FAIL: git grep failed (exit 128), so the guard cannot find the blobs that hold NUL bytes` |
  | G4-violation-email | exit 1, `FAIL: email address found:` |
  | G5-outside-git | exit 1, `FAIL: not inside a git working tree, so the guard cannot read the tracked files` |
  | G6-scan-grep-fails | exit 1, `FAIL: git grep or grep failed, so checks 3 to 5 did not read every file` |
  | S6-check5-grep-exit2 | exit 1, `FAIL: grep could not read every file, so check-sec05 did not run (SEC-05)` |

  The last line must be `tree: 0 changes`. Report the whole output. Stop if any line differs.
- **Accept when:**
  ```
  [ "$(git diff --name-only origin/main -- . ':!docs/directives' | sort | tr '\n' ' ')" = ".github/scripts/check-logging.sh .github/scripts/check-sec05.sh .github/scripts/guard.sh " ] \
  && [ "$(git ls-files -s .github/scripts/check-logging.sh .github/scripts/check-sec05.sh .github/scripts/guard.sh | cut -c1-6 | sort -u)" = "100644" ] \
  && for s in .github/scripts/check-*.sh; do case $s in *release-features*|*forbid-unsafe*) continue ;; esac; bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh \
  && [ -z "$(bash .github/scripts/check-sec05.sh 2>&1 | grep -c 'signal 13' | grep -v '^0$')" ]
  ```
  `check-release-features.sh` and `check-forbid-unsafe.sh` are skipped here: they need `jq` and a release build, and other directives change them. CI runs them.

## S4. Finish

Push and open a draft PR. In the PR body, list:
- the faults fixed, with the script and the old line numbers;
- the S1.2 and S3.1 outputs, with the worktree path written as `<repo>`;
- the line "On a clean tree each script prints exactly what it printed before."

Wait for `all-green`, and report the head and the checks. If `build-macos` is cancelled with 0 steps (runner capacity), re-run it with `gh run rerun <run> --failed`. Don't mark the PR ready and don't merge.
