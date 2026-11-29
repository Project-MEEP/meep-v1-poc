#!/usr/bin/env bash
# Guard: keep real data, secrets and personal contact info out of the public repo.
# Run from the repository root. Exits non-zero on any finding.
set -u
fail=0

files=$(git ls-files)

# 1. Real-data folder must never be tracked
if printf '%s\n' "$files" | grep -E '^data/' >/dev/null; then
  echo "FAIL: files under data/ are tracked:"; printf '%s\n' "$files" | grep -E '^data/'; fail=1
fi

# 2. Images and PDFs only inside synthetic test fixtures
bad=$(printf '%s\n' "$files" | grep -Ei '\.(png|jpe?g|gif|webp|heic|bmp|tiff?|pdf)$' | grep -Ev '^tests/fixtures/' || true)
if [ -n "$bad" ]; then
  echo "FAIL: image/PDF outside tests/fixtures/:"; echo "$bad"; fail=1
fi

# 3. Secrets and key material (this script and the workflow are excluded: they name the patterns)
scan=$(printf '%s\n' "$files" | grep -Ev '^\.github/(scripts/guard\.sh|workflows/ci\.yml)$' || true)
secrets=$(printf '%s\n' "$scan" | xargs -r -d '\n' grep -InE \
  '(gh[pousr]_[A-Za-z0-9]{20,}|sk-[A-Za-z0-9_-]{20,}|AKIA[0-9A-Z]{16}|-----BEGIN [A-Z ]*PRIVATE KEY-----)' 2>/dev/null || true)
if [ -n "$secrets" ]; then
  echo "FAIL: possible secret:"; echo "$secrets"; fail=1
fi

# 4. Personal email addresses (example.* and GitHub noreply are allowed)
emails=$(printf '%s\n' "$scan" | xargs -r -d '\n' grep -InEo \
  '[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}' 2>/dev/null \
  | grep -Eiv '@(example\.(com|org|net)|users\.noreply\.github\.com)$' || true)
if [ -n "$emails" ]; then
  echo "FAIL: email address found:"; echo "$emails"; fail=1
fi


# 5. Local user paths (CLAUDE.md rule 4, SEC-06): a Windows Users-folder, /home or /Users path
#    that names an account, a Claude temp folder, or a Claude worktree path. Only the synthetic
#    names bob, alice and example, and GitHub's runner, are allowed. Hits print with the name masked.
# Separators may be doubled (JSON or escaped source literals), so each one is [\\/]+. All tracked
# files are scanned, binaries as text (-a), and this script and the workflow too.
path_re='([A-Za-z]:[\\/]+Users[\\/]+|/home/|/Users/)[A-Za-z0-9._-]+|AppData[\\/]+Local[\\/]+Temp[\\/]+claude|[\\/]+[.]claude[\\/]+worktrees[\\/]+'
allow_re='^([A-Za-z]:[\\/]+Users[\\/]+|/home/|/Users/)(bob|alice|example|runner)$'
mask_paths() {
  grep -Eiv "$allow_re" | sed -E -e 's#(Users[\\/]+|home/)[A-Za-z0-9._-]+#\1<name>#I' \
    -e 's#AppData[\\/]+Local[\\/]+Temp[\\/]+claude#<claude-temp>#I' \
    -e 's#[\\/]+[.]claude[\\/]+worktrees[\\/]+#<claude-worktree>#I'
}
paths=$(printf '%s\n' "$files" | xargs -r -d '\n' grep -HanEoi "$path_re" 2>/dev/null \
  | awk '{ i = index($0, ":"); rest = substr($0, i + 1); j = index(rest, ":"); print substr($0, 1, i + j - 1) "\t" substr(rest, j + 1) }' \
  | while IFS=$'\t' read -r where hit; do
      printf '%s\n' "$hit" | mask_paths | while IFS= read -r masked; do printf '%s: %s\n' "$where" "$masked"; done
    done || true)
if [ -n "$paths" ]; then
  echo "FAIL: local user path found:"; echo "$paths"; fail=1
fi

# 6. The same check on the pull request title and body (SEC-06, owner D16-A). CI passes only the
#    pull request number; the title and body are fetched here with the job's read-only token, so
#    they never appear in the workflow log. PR_TEXT stands in for them in local tests.
if [ -n "${PR_NUMBER:-}" ]; then
  if ! PR_TEXT=$(gh api "repos/${GITHUB_REPOSITORY}/pulls/${PR_NUMBER}" --jq '.title, (.body // "")' 2>/dev/null); then
    echo "FAIL: could not read the pull request title and body"; fail=1
  fi
fi
if [ -n "${PR_TEXT:-}" ]; then
  prpaths=$(printf '%s\n' "$PR_TEXT" | grep -Eoi "$path_re" | mask_paths || true)
  if [ -n "$prpaths" ]; then
    echo "FAIL: local user path in the pull request title or body:"; echo "$prpaths"; fail=1
  fi
fi

[ "$fail" -eq 0 ] && echo "guard: clean"
exit "$fail"
