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
