# Meep-Directive-ORC_2026-11-29_1350-CT

| Field | Value |
|---|---|
| Targets | One new PR from branch `ci/guard-blobs-utf16` off `main`: guard PR 2, the D18-A follow-up to #53 (SEC-06). The secret and email checks move onto staged blobs, UTF-16 text is decoded, every hit is masked, and the PR-text check covers secrets and emails too. |
| Expected head | `main` at `695996a` (#55 merged). If `main` has moved, run `git diff --name-only 695996a origin/main`. Continue only if neither `.github/scripts/guard.sh` nor `docs/decisions/SEC-06.md` changed; otherwise stop and report. |
| Supersedes | Nothing. Carries out the follow-up the owner accepted with D18-A at the #53 merge (2026-11-29). |
| Standard | STD-02 (`docs/standards/SOP-DIRECTIVES.md`) |

**Owner confirmation:** none needed. With D18-A, the owner accepted the #53 residual (UTF-16 text whose account name starts with a non-ASCII letter) on the condition that it is fixed here, together with moving checks 3 and 4 onto blobs. Three details are the orchestrator's reversible choices (H-01), all of which only make the guard stricter; they are told to the owner in the merge ask:
- secrets and email addresses are printed masked, where today the whole matching line is printed
- secrets and emails in the PR title and body are checked too, not only paths
- checks 3 and 4 stop excluding `guard.sh` and `ci.yml`

**Instruction IDs:** `Meep-Directive-ORC_2026-11-29_1350-CT#S<step>.<item>`.

## Standing rules

- Read `CLAUDE.md` and `AGENTS.md` at the current head first. No step may contradict them (STD-02 A5.9).
- PRs only. Never merge, never rebase, never force-push. To update the branch, merge `main` into it.
- **Stop point (owner decision PL-01 B, 2026-11-27):** open the PR as a draft and wait for `all-green`. Then **stop and report to the orchestrator** without marking it ready; the orchestrator marks it ready. After that, handle Codex: fix a finding only if the fix is under 20 lines and has a test (a probe case); otherwise answer the thread and stop. Every thread must end up fixed or answered (CLAUDE.md rule 11). Confirm that with the GraphQL `reviewThreads` count, and put the count in your report.
- **Keep your turn going while you wait** for CI or Codex: poll every 60 seconds. Never end a turn while saying you are waiting.
- **EXACT** blocks, and the S3 probe script, land with the Write or Edit tool, never through shell command text: they contain backslashes, octal escapes and doubled backslashes that shell command lines can collapse.
- **Stop and report** on any conflict with a Confirmed record or existing text, whenever text a step expects to find is missing or differs, and on any Stop-if.
- Report any change you make to an Accept-when command under Deviations (PL-11).
- No `Co-Authored-By` lines and no "Generated with" lines (owner D2-A). Synthetic data only. **Never write a real local path, a real email address or a secret-looking value** in any file, commit, PR title, PR body or comment; use `<repo>`. CI scans the PR title and body, and each body edit re-runs CI, so make body edits in one save.
- Don't install anything.

## Verified facts (orchestrator, `main` at `695996a`, 2026-11-29 13:50 CT)

- F1. `.github/scripts/guard.sh` is 85 lines.
  - Line 8 builds `files` from `git -c core.quotePath=false ls-files`. Git still quotes a name holding `"`, `\` or a control character, so such a name reaches checks 1 to 4 wrapped in quotes.
  - Checks 3 (secrets, lines 24-30) and 4 (emails, lines 32-38) run `grep -I` on working-tree files named by `$scan`, so they skip binaries, skip any file whose name Git quoted, and skip `guard.sh` and `ci.yml`.
  - Check 3 prints the whole matching line, including the secret value. Check 4 prints the address. Both go into the public CI log.
  - Check 5 reads staged blobs (`git cat-file blob ":0:$f"`) and strips NUL bytes, so UTF-16 text is read only in the ASCII range (Codex round 7 on #53).
- F2. `docs/decisions/SEC-06.md` item 2 is line 11; line 12 is blank, then `## Why`.
- F3. Measured by the orchestrator on Windows, Git 2.56.1, GNU libiconv 1.19, using a scratch tree at `695996a`. The replacement below runs on the clean tree in 2.2 seconds, against 27 seconds for today's `guard.sh`.
  - One `git grep --cached -z -n -o -a` per check reads every blob. Its output is `name NUL line NUL match`, so no name is ever parsed out of text.
  - Only blobs that hold NUL bytes go through a per-file loop.
  - All 254 tracked files at `695996a` are text, so that loop runs only for probe files.
- F4. With the replacement, the S3 probe script passes 24 of 24 cases on Windows. On `695996a` as it stands, it fails 5 of 24:
  - the quoted-name secret
  - the non-ASCII-name email
  - an ASCII secret in UTF-16 without a byte-order mark
  - a secret in the PR text
  - an email in the PR text

  The two UTF-16 cases with a byte-order mark and a non-ASCII-first account name pass on `695996a` **on Windows**, where `grep` matches bytes: the NUL-stripped byte 0xE9 still counts as a name character. Under a UTF-8 locale (the Linux runner), a lone 0xE9 is an invalid character that `[^...]` does not match. That is Codex's round-7 finding, and it is why the decoding is needed. The orchestrator confirmed it in Git Bash with `LC_ALL=C.UTF-8`: `695996a`'s guard passes the UTF-16LE case, and the replacement flags it. The replacement passes 24 of 24 under both the default locale and `C.UTF-8`.
- F5. `iconv` exists on the `ubuntu-latest` runner (glibc) and in Git Bash (GNU libiconv). `git grep` takes the same POSIX ERE syntax as `grep -E` for these patterns. The Linux results come from CI, not from the orchestrator's run (H1).

**Hints to check, not facts:**

- H1. Locale-dependent matching of non-ASCII letters (`[^...]` against UTF-8 bytes) was measured on Windows only. CI doesn't run the probe script. In S3.1, also run the script once under `LC_ALL=C.UTF-8` if your shell has that locale, and report both results. Then report the `guard` job's result on Linux.
- H2. If `git grep` on the runner reads `grep.*` settings that change its output, the script already pins `grep.column=false` and `grep.patternType=extended`. Report any other setting that changes the output.

---

## S0. Record

- **S0.1** Create branch `ci/guard-blobs-utf16` from `origin/main`. The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-29_1350-CT.md`.
  - **Accept when:** `test -f docs/directives/Meep-Directive-ORC_2026-11-29_1350-CT.md && bash .github/scripts/guard.sh`

## S1. Replace guard.sh

- **S1.1** Replace the whole content of `.github/scripts/guard.sh` with the EXACT block. Use the Write tool, and keep the file executable (`git update-index --chmod=+x` only if the mode changed).

  EXACT:
  ```
  #!/usr/bin/env bash
  # Guard: keep real data, secrets and personal contact info out of the public repo.
  # Run from the repository root. Exits non-zero on any finding.
  set -u
  fail=0

  # Tracked names, exactly as stored: read NUL-delimited, so Git never quotes a name. A name with a
  # line break would be split below, so it fails here instead.
  if [ "$(git ls-files -z | tr -cd '\n' | wc -c)" -ne 0 ]; then
    echo "FAIL: a tracked file name contains a line break, so the checks below cannot read it"; fail=1
  fi
  files=$(git ls-files -z | tr '\000' '\n')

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
  # Blobs that hold NUL bytes: every tracked name that `git grep -I` (which skips them) does not list.
  nul_blobs=$(LC_ALL=C comm -13 \
    <(git grep --cached -I -l -z -e '' | tr '\000' '\n' | LC_ALL=C sort -u) \
    <(printf '%s\n' "$files" | LC_ALL=C sort -u))
  k=0
  while IFS= read -r f; do
    [ -n "$f" ] || continue
    k=$((k + 1))
    git cat-file blob ":0:$f" > "$work/blob" 2>/dev/null || continue
    printf '%s' "$f" > "$work/name$k"
    tr -d '\000' < "$work/blob" > "$work/text$k.0"
    enc=$(utf16_kind "$work/blob")
    if [ -n "$enc" ]; then
      iconv -c -f "$enc" -t UTF-8 < "$work/blob" > "$work/text$k.1" 2>/dev/null || rm -f "$work/text$k.1"
    fi
  done <<< "$nul_blobs"

  # scan ERE [-i]: one record per hit, "name NUL line NUL match LF", from every blob as it is and
  # from the extra readings of blobs that hold NUL bytes.
  scan() {
    git -c grep.column=false -c grep.patternType=extended grep --cached --no-color -z -n -o -a ${2:-} -e "$1"
    local t k
    for t in "$work"/text*; do
      [ -e "$t" ] || continue
      k=${t##*/text}; k=${k%.*}
      grep -naEo ${2:-} -e "$1" -- "$t" | while IFS= read -r hit; do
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

  [ "$fail" -eq 0 ] && echo "guard: clean"
  exit "$fail"
  ```
- **Stop if:** the installed script fails on the clean tree. Report its output; it is masked.

## S2. Record it in SEC-06

- **S2.1** In `docs/decisions/SEC-06.md`, insert the EXACT line right after item 2 (the line starting `2. The same check runs on the pull request title and body.`). Change nothing else in the file.

  EXACT:
  ```
  3. **Update 2026-11-29 (D18-A follow-up):** the secret and email checks read the same staged blobs as item 1, binaries and names Git would quote included, and run on the pull request title and body too. A blob that looks like UTF-16 is decoded to UTF-8 before it is read, so text that starts with a non-ASCII letter is read as well. A found secret is printed only as its kind and an email address only as `<email address>`, so neither reaches the CI log.
  ```

## S3. Accept when

- **S3.1** Write the EXACT probe script with the Write tool to a file **outside the repository**, for example in your session's scratch folder. From the repository root, run `bash <that file> .github/scripts/guard.sh`. It must end with `passed=24 failed=0` and print no `zz` line from `git status` after that. Put its full output in the PR body. The script builds every synthetic secret, address and path at run time, so it holds no literal one.

  EXACT:
  ```
  #!/usr/bin/env bash
  # Usage: test4.sh <candidate guard.sh>, from the repo root. Synthetic name: zed. Synthetic values
  # are built at run time, so this script holds no literal secret, address or path.
  g="$1"; n=zed
  pass=0; failn=0
  ok() { echo "ok:   $1"; pass=$((pass+1)); }
  bad() { echo "BAD:  $1"; failn=$((failn+1)); }
  leaks() { printf '%s' "$1" | grep -c -e "$n" -e 'Smith' -e 'é/' -e 'ZZZZ' -e 'person' || true; }
  probe() { # $1 = file name, $2 = content, $3 = expect "flag" or "clean"
    printf '%s\n' "$2" > "$1"; git add -- "$1"
    out=$(bash "$g" 2>&1); rc=$?
    git rm -q --cached -- "$1"; rm -f -- "$1"
    leak=$(leaks "$out")
    if [ "$3" = flag ]; then
      [ "$rc" -eq 1 ] && [ "$leak" -eq 0 ] && ok "flagged, masked: $1" || { bad "expected flag: $1 rc=$rc leak=$leak"; printf '%s\n' "$out" | tail -3; }
    else
      [ "$rc" -eq 0 ] && ok "clean: $1" || { bad "expected clean: $1"; printf '%s\n' "$out" | tail -3; }
    fi
  }
  iprobe() { # index-only entry: $1 = name, $2 = file holding the blob bytes, $3 = expected line (fixed string)
    b=$(git hash-object -w -- "$2"); rm -f -- "$2"
    git -c core.protectNTFS=false update-index --add --cacheinfo 100644,"$b","$1"
    out=$(bash "$g" 2>&1); rc=$?
    git -c core.protectNTFS=false rm -q --cached -- "$1"
    leak=$(leaks "$out")
    [ "$rc" -eq 1 ] && [ "$leak" -eq 0 ] && printf '%s' "$out" | grep -qF -- "$3" && ok "flagged, masked: $1" || { bad "expected flag: $1 rc=$rc leak=$leak"; printf '%s\n' "$out" | tail -3; }
  }
  clean_tree() { bash "$g" >/dev/null 2>&1; }
  clean_tree && ok "clean tree" || { bad "clean tree"; bash "$g" | tail -5; }
  bs=$(printf '\134')
  # The 16 cases from directive 2055.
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
  # New in this directive: checks 3 and 4 on blobs, and UTF-16 decoding.
  key="AKIA$(printf 'Z%.0s' $(seq 16))"
  printf 'id = %s\n' "$key" > zz-k.bin
  iprobe 'zz"q.md' zz-k.bin 'zz"q.md:1: <AWS access key ID>'
  printf 'write to %s@%s\n' person mail.test > zz-e.bin
  iprobe "zz-$(printf '\303\251').md" zz-e.bin ": <email address>"
  { printf '\377\376'; printf 'see /home/\303\251%s/x\n' "$n" | iconv -f UTF-8 -t UTF-16LE; } > zz-le.bin
  iprobe zz-u16le.txt zz-le.bin 'zz-u16le.txt:1: /home/<name>'
  { printf '\376\377'; printf 'see /home/\303\251%s/x\n' "$n" | iconv -f UTF-8 -t UTF-16BE; } > zz-be.bin
  iprobe zz-u16be.txt zz-be.bin 'zz-u16be.txt:1: /home/<name>'
  printf 'id = %s\n' "$key" | iconv -f UTF-8 -t UTF-16LE > zz-kle.bin
  iprobe zz-u16key.txt zz-kle.bin 'zz-u16key.txt:1: <AWS access key ID>'
  out=$(PR_TEXT="$(printf 'title\nkey %s\n' "$key")" bash "$g" 2>&1); rc=$?
  [ "$rc" -eq 1 ] && printf '%s' "$out" | grep -q '<AWS access key ID>' && [ "$(leaks "$out")" -eq 0 ] && ok "PR text secret flagged, masked" || bad "PR text secret rc=$rc"
  out=$(PR_TEXT="$(printf 'title\nmail %s@%s\n' person mail.test)" bash "$g" 2>&1); rc=$?
  [ "$rc" -eq 1 ] && printf '%s' "$out" | grep -q '<email address>' && [ "$(leaks "$out")" -eq 0 ] && ok "PR text email flagged, masked" || bad "PR text email rc=$rc"
  PR_TEXT="$(printf 'by %s@%s\n' 123+bob users.noreply.github.com)" bash "$g" >/dev/null 2>&1 && ok "PR text noreply email clean" || bad "PR text noreply email"
  echo "passed=$pass failed=$failn"; git status --porcelain | grep zz
  ```
- **S3.2** Also run:
  ```
  bash .github/scripts/guard.sh \
  && grep -qF 'grep --cached --no-color -z -n -o -a' .github/scripts/guard.sh \
  && grep -qF 'iconv -c -f "$enc" -t UTF-8' .github/scripts/guard.sh \
  && grep -qF '<email address>' .github/scripts/guard.sh \
  && ! grep -qF 'xargs' .github/scripts/guard.sh \
  && ! grep -qF 'core.quotePath' .github/scripts/guard.sh \
  && grep -q '^3\. \*\*Update 2026-11-29 (D18-A follow-up):\*\*' docs/decisions/SEC-06.md \
  && [ "$(git diff --name-only origin/main | sort | tr '\n' ' ')" = ".github/scripts/guard.sh docs/decisions/SEC-06.md docs/directives/Meep-Directive-ORC_2026-11-29_1350-CT.md " ]
  ```
- **S3.3** After the push, the `pull_request` run's `guard` log ends with `guard: clean`, and its step environment shows `PR_NUMBER` and no title or body.

## S4. Finish

- **S4.1** Open the PR as a draft, titled `CI: guard reads staged blobs, decodes UTF-16 and masks every hit (SEC-06, D18-A)`. Its body lists every instruction ID with its Accept-when command and raw output, and every Deviation. Make it one save.
- **S4.2** Wait for `all-green` on the latest run, keeping your turn going. Then **stop and report to the orchestrator** (the stop point). Don't mark the PR ready.
- **S4.3** When the orchestrator says the PR is ready, wait for both Codex reviews (poll every 60 seconds, up to 30 minutes, keeping your turn going). Handle each thread under the standing rules, re-running the S3.1 script after any fix. Then send the A6 report with the thread count. Don't merge.
