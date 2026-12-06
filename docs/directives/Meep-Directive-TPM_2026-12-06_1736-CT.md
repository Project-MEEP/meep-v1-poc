# Directive: publish spec 002's requirements coverage table, and give FR-026 a task (D121-A)

| Target | New branch `docs/coverage-002` from `origin/main` | Expected head | dac7b68 | Supersedes | none |
|---|---|---|---|---|---|

**Owner confirmation:** the owner, 2026-12-06, in the ORC session: "D121-A". D121 (G5) asked two things: make FR-026 an explicit check in the final analysis tasks, and publish the coverage table as a `docs/reviews` file with its script, refreshed at each wave. Sending this confirms S1 to S4 only.

**Drafted and executed by:** the TPM session. Because the TPM drafted it, the ORC checks it (STD-02 section 2 independence rule).

**Standing rules:** CLAUDE.md and AGENTS.md at dac7b68. Draft PR; the ORC marks it ready after `all-green`; no trailers; no local paths.

## Verified facts

- F1. **FR-026 has no task.** No line of `specs/002-foundation/tasks.md` cites FR-026 (scope exclusions). It is a negative requirement, so the final analysis task (T123) is where it can be checked. Fact at dac7b68.
- F2. **Coverage at dac7b68:** of 75 requirements (FR and SC), 20 have every task done, 21 are partial, 33 are not started and 1 (FR-026) has no task. Fact (the script in S2.1).

## Steps

- **S1.1** Do: in `specs/002-foundation/tasks.md`, T123: add the FR-026 check: confirm that nothing FR-026 excludes was built, and cite D121-A.
  - Accept when: `grep -q '^- \[ \] T123 .*FR-026.*D121-A' specs/002-foundation/tasks.md`
- **S2.1** Do: add `scripts/coverage-002.py`. It reads only through `git show` at a ref, holds no local path, and prints the table as Markdown.
  - Accept when: `python scripts/coverage-002.py HEAD | grep -q '^| FR-026 | Not started | - | T123 |'`
- **S3.1** Do: add `docs/reviews/Meep-Review-Coverage-002_2026-12-06_1736-CT.md`: a short header, then the script's output at the branch head.
  - Accept when: `grep -q '^| \*\*Total\*\* | \*\*75\*\* |' docs/reviews/Meep-Review-Coverage-002_2026-12-06_1736-CT.md && if grep -q '| No task | [1-9]' docs/reviews/Meep-Review-Coverage-002_2026-12-06_1736-CT.md; then exit 1; fi`

- **S4.1** (added after the ORC's check) Do: in `docs/decisions/VZ-02.md`, after the 2026-11-20 CodeQL update, add a dated line: the tooling Python now also includes `scripts/coverage-002.py` (D121-A), still not product and still not scanned. In the review file's header, say that inline unit tests count as source.
  - Accept when: `grep -q 'scripts/coverage-002.py' docs/decisions/VZ-02.md && grep -q 'inline unit tests' docs/reviews/Meep-Review-Coverage-002_2026-12-06_1736-CT.md`

## Finish

Open a draft PR citing D121-A, FR-026 and T123. Stop when `all-green` passes.
