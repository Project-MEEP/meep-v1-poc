# Meep-Directive-ORC_2026-11-28_2055-CT

| Field | Value |
|---|---|
| Targets | PR #53, branch `ci/local-path-guard`. Second addendum to `Meep-Directive-ORC_2026-11-28_1845-CT`. |
| Expected head | `ece1ad0`. Stop if the PR head differs. |
| Supersedes | The `files=` line of `guard.sh` and its whole check 5 (as 1845 S2.1, 2025 S1.1 and the builder's Codex fix `ece1ad0` left them), and one sentence of SEC-06 item 1, each only as replaced below. Check 6 and everything else stand. |
| Standard | STD-02 |

**Owner confirmation:** none needed. This answers the remaining Codex findings on #53. Where an account name ends was a detection rule the builder left to the orchestrator. The orchestrator decides it here as a reversible tightening (H-01): detection only gets stricter, and SEC-06 already says "a path that names an account". The owner sees it in the merge ask.

**Instruction IDs:** `Meep-Directive-ORC_2026-11-28_2055-CT#S<step>.<item>`.

## Standing rules

The 1845 standing rules apply unchanged, including the stop point.
- Land every EXACT block, and the S3 test script, with the Write or Edit tool. They contain backslashes and `printf` octal escapes that shell command text can collapse.
- Every Codex thread on #53 must end up fixed or answered (CLAUDE.md rule 11). Three threads have no reply yet.

## Verified facts (orchestrator, PR head `ece1ad0`, 2026-11-28 20:55 CT)

- F1. 8 Codex threads are open on #53; 5 have a builder reply and 3 have none. The 3 without a reply are:
  - the security finding about filenames in the `sed` program (already fixed in `ece1ad0`)
  - "Scan Git blobs instead of quoted worktree paths"
  - "Preserve literal tracked filenames in the path scan"
- F2. `guard.sh` line 7 is `files=$(git ls-files)`. By default Git quotes a name with non-ASCII letters, so `grep` is handed a name that doesn't exist and skips the file without a word. That hole affects checks 3, 4 and 5; it predates this PR.
- F3. In check 5 the name part is `[A-Za-z0-9._-]+`. So a name with a space or a non-ASCII letter is cut short, and a name that starts with an allowed word passes the allowlist. Proven with the orchestrator's probe: a Windows Users path naming "Bob" plus a surname, and a /home path naming "bob" plus an accented letter, both pass on `ece1ad0`.
- F4. Check 5 parses each file name out of `grep -H` output with `awk`, which breaks on a name that holds `:`.
- F5. The orchestrator ran the replacement below (S1, S2) on a copy of `guard.sh` at `ece1ad0`, using the S3 script: 16 of 16 cases pass, and the tree with the replacement installed is clean. The same script on `ece1ad0` as it stands fails 5 cases: the space and accented names, the non-ASCII file name, and the PR-text name with a space.
  - The cases cover a single and a doubled Windows separator, a name with a space, an accented name, a non-ASCII file name, a file name built to inject into `sed` (no command runs), placeholders (`%s`, `$n`, a `%USERNAME%`-style name), a temp-folder path, allowed names (any case, followed by a comma or a slash), an ellipsis placeholder, and a path inside a binary fixture.
  - Masking leaks no name in any case.

---

## S0. Record

- **S0.1** The next commit on the branch adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-28_2055-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-28_2055-CT.md`

## S1. File names reach every check as themselves (F2)

- **S1.1** In `.github/scripts/guard.sh`, replace the line `files=$(git ls-files)` with the EXACT block.

  EXACT:
  ```
  # Tracked names unquoted, so a name with non-ASCII letters reaches every check below as itself.
  files=$(git -c core.quotePath=false ls-files)
  if [ "$(git ls-files -z | tr -cd '\n' | wc -c)" -ne 0 ]; then
    echo "FAIL: a tracked file name contains a line break, so the checks below cannot read it"; fail=1
  fi
  ```

## S2. Check 5: whole names, one file at a time (F3, F4)

- **S2.1** In `.github/scripts/guard.sh`, replace check 5, from its `# 5. Local user paths` comment line through the `fi` that closes its `if [ -n "$paths" ]` block, with the EXACT block.

  EXACT:
  ```
  # 5. Local user paths (CLAUDE.md rule 4, SEC-06): a Windows Users-folder, /home or /Users path
  #    that names an account, a Claude temp folder, or a Claude worktree path. Only the synthetic
  #    names bob, alice and example, GitHub's runner, and the placeholders … and ... are allowed.
  #    An account name runs to the next separator: on Windows it may hold spaces and non-ASCII
  #    letters, and elsewhere it ends at whitespace. A name never holds % or $, so placeholders such
  #    as %s or $USER are not names. The allowlist must match the whole name.
  #    Separators may be doubled (JSON or escaped literals). Every tracked file is scanned, binaries
  #    as text (-a), one file at a time so no file name is ever parsed out of grep's output. Hits
  #    print with everything after the prefix masked.
  path_re='[A-Za-z]:[\\/]+Users[\\/]+[^\\/:*?"<>|`%$[:cntrl:]]+|/(home|Users)/[^/\\:*?"<>|`%$,;()[:space:][:cntrl:]]+|AppData[\\/]+Local[\\/]+Temp[\\/]+claude|[\\/]+[.]claude[\\/]+worktrees[\\/]+'
  allow_re='^([A-Za-z]:[\\/]+Users[\\/]+|/(home|Users)/)(bob|alice|example|runner|…|[.][.][.])$'
  mask_paths() {
    grep -Eiv "$allow_re" | sed -E \
      -e 's#^([A-Za-z]:[\\/]+Users[\\/]+|/(home|Users)/).*$#\1<name>#I' \
      -e 's#^AppData[\\/]+Local[\\/]+Temp[\\/]+claude$#<claude-temp>#I' \
      -e 's#^[\\/]+[.]claude[\\/]+worktrees[\\/]+$#<claude-worktree>#I'
  }
  paths=$(printf '%s\n' "$files" | while IFS= read -r f; do
      [ -f "$f" ] || continue
      grep -naEoi -- "$path_re" "$f" 2>/dev/null | while IFS= read -r hit; do
        printf '%s\n' "${hit#*:}" | mask_paths | while IFS= read -r masked; do
          printf '%s:%s: %s\n' "$f" "${hit%%:*}" "$masked"
        done
      done
    done)
  if [ -n "$paths" ]; then
    echo "FAIL: local user path found:"; echo "$paths"; fail=1
  fi
  ```
- **S2.2** In `docs/decisions/SEC-06.md` item 1, replace the sentence ``Only the synthetic names `bob`, `alice` and `example`, and GitHub's `runner`, are allowed.`` with the EXACT text. Change nothing else in the file.

  EXACT:
  ```
  An account name runs to the next separator, so it may hold spaces or non-ASCII letters, and only a whole name that is one of the synthetic names `bob`, `alice` and `example`, GitHub's `runner`, or a placeholder (`…`, `...`) is allowed. Every tracked file is scanned, binaries included.
  ```
- **Stop if:** the installed script fails on the clean tree. Report its masked output only.

## S3. Accept when

- **S3.1** Write the EXACT script with the Write tool to a file **outside the repository**, for example in your session's scratch folder. Then run it from the repository root as `bash <that file> .github/scripts/guard.sh`. It must end with `passed=16 failed=0`, and it must print no `zz` line from `git status` at the end. Put its full output in the PR body.

  EXACT:
  ```
  #!/usr/bin/env bash
  # Usage: test3.sh <candidate guard.sh>, from the repo root. Synthetic name: zed.
  g="$1"; n=zed
  pass=0; failn=0
  ok() { echo "ok:   $1"; pass=$((pass+1)); }
  bad() { echo "BAD:  $1"; failn=$((failn+1)); }
  clean_tree() { bash "$g" >/dev/null 2>&1; }
  probe() { # $1 = file name, $2 = content (printf format already expanded), $3 = expect "flag" or "clean"
    printf '%s\n' "$2" > "$1"; git add -- "$1"
    out=$(bash "$g" 2>&1); rc=$?
    git rm -q --cached -- "$1"; rm -f -- "$1"
    leak=$(printf '%s' "$out" | grep -c -e "$n" -e 'Smith' -e 'é/' || true)
    if [ "$3" = flag ]; then
      [ "$rc" -eq 1 ] && [ "$leak" -eq 0 ] && ok "flagged, masked: $1" || { bad "expected flag: $1 rc=$rc leak=$leak"; printf '%s\n' "$out" | tail -3; }
    else
      [ "$rc" -eq 0 ] && ok "clean: $1" || { bad "expected clean: $1"; printf '%s\n' "$out" | tail -3; }
    fi
  }
  clean_tree && ok "clean tree" || { bad "clean tree"; bash "$g" | tail -5; }
  bs=$(printf '\134')
  probe zz1.md "C:${bs}Users${bs}${n}${bs}x" flag
  probe zz2.md "/home/${n}/x" flag
  probe zz3.md "C:${bs}${bs}Users${bs}${bs}${n}${bs}${bs}x" flag
  probe zz4.md "C:${bs}Users${bs}Bob Smith${bs}x" flag
  probe zz5.md "/home/bob$(printf '\303\251')/x" flag
  probe "zz-caf$(printf '\303\251').md" "/home/${n}/x" flag
  probe 'zz#;e touch PWNED;#.md' "/home/${n}/x" flag
  [ -e PWNED ] && { bad "sed executed a command"; rm -f PWNED; } || ok "no command executed"
  probe zz10.md "/home/%s/x and /home/\$n/x and C:${bs}Users${bs}%USERNAME%${bs}x" clean
  probe zz6.md "AppData/Local/Temp/clau""de/x" flag
  probe zz7.md "C:${bs}Users${bs}bob${bs}x and /home/runner/work and C:${bs}Users${bs}…" clean
  probe zz8.md "see /home/alice, then /Users/example/ and C:/Users/ALICE/x" clean
  printf 'PNG\0\0C:%sUsers%s%s%sx\0' "$bs" "$bs" "$n" "$bs" > zz9.png; mkdir -p tests/fixtures; mv zz9.png tests/fixtures/zz9.png; git add tests/fixtures/zz9.png
  out=$(bash "$g" 2>&1); rc=$?; git rm -q --cached tests/fixtures/zz9.png; rm -f tests/fixtures/zz9.png
  [ "$rc" -eq 1 ] && ! printf '%s' "$out" | grep -q "$n" && ok "binary fixture flagged" || bad "binary fixture rc=$rc"
  out=$(PR_TEXT="$(printf 'title\nsee C:%sUsers%sBob Smith%srepo\n' "$bs" "$bs" "$bs")" bash "$g" 2>&1); rc=$?
  [ "$rc" -eq 1 ] && ! printf '%s' "$out" | grep -q Smith && ok "PR text flagged, masked" || bad "PR text rc=$rc"
  PR_TEXT='fine /home/runner/work' bash "$g" >/dev/null 2>&1 && ok "PR text clean" || bad "PR text clean"
  echo "passed=$pass failed=$failn"; git status --porcelain | grep zz
  ```
- **S3.2** Also run:
  ```
  bash .github/scripts/guard.sh \
  && grep -q "core.quotePath=false ls-files" .github/scripts/guard.sh \
  && grep -qF 'grep -naEoi -- "$path_re" "$f"' .github/scripts/guard.sh \
  && ! grep -q 'awk' .github/scripts/guard.sh \
  && grep -q 'only a whole name' docs/decisions/SEC-06.md
  ```
- **S3.3** After the push, the `pull_request` run's `guard` log ends with `guard: clean`. Its step environment shows `PR_NUMBER` and no title or body.

## S4. Finish

- **S4.1** Push. Update the PR body in one save with the S3 output and this directive's IDs.
- **S4.2** Reply on **each of the 8** Codex threads with what fixed it (the commit and this directive's ID) or, for the binary-fixture policy point, why it wasn't done. Then resolve the threads you fixed. Count them with the GraphQL `reviewThreads` query, and report the count.
- **S4.3** Wait for `all-green` on the latest run. Then comment `@codex review` and `@codex security review`, wait for both (poll every 60 seconds, up to 25 minutes, and keep your turn going), and handle any new thread under the standing rules.
- **S4.4** Send the A6 report covering 1845, 2025 and 2055, with the thread count. Don't merge.
