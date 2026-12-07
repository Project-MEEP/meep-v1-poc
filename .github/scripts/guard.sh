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
    # iconv -c skips bytes it cannot convert and then exits 1; that reading is dropped and the
    # NUL-stripped one still covers the blob. Any other failure, a missing iconv (127) included,
    # means a UTF-16 blob went unread, so the guard fails (retroactive review of PR #56).
    rc=0
    iconv -c -f "$enc" -t UTF-8 < "$work/blob" > "$work/text$k.1" 2>/dev/null || rc=$?
    if [ "$rc" -ne 0 ]; then
      rm -f "$work/text$k.1"
      if [ "$rc" -gt 1 ]; then
        echo "FAIL: iconv failed (exit $rc), so a UTF-16 file was not read:"; printf '%s\n' "$f"; fail=1
      fi
    fi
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
