# Directive: STD-02 and ENG-05 record the design-first split (the TPM designs each wave before the ORC plans the build)

| Target | New branch `docs/design-first-split` from `origin/main` | Expected head | dac7b68 | Supersedes | none |
|---|---|---|---|---|---|

**Owner confirmation:**
- The owner, 2026-12-06, in the TPM session: the TPM "must assure that is designed before ORC figures out build and ops", and builder sessions "should be just following very precise clear buildout instructions".
- The owner, 2026-12-06, in the ORC session: "confirm TPM designs first" (process log PL-76).

Sending this confirms S1 and S2 only.

**Drafted and executed by:** the TPM session. Because the TPM drafted it, the ORC checks it (STD-02 section 2 independence rule).

**Standing rules:** CLAUDE.md and AGENTS.md at dac7b68. Draft PR; the ORC marks it ready after `all-green`; no trailers; no local paths.

## Verified facts

- F1. **STD-02 section 2 gives the TPM no design role.** The Reviewer (TPM) row lists only the A5 pre-send check, Part B audits and the process records. The Orchestrator row says the ORC drafts directives, with no design input before it. Fact (`docs/standards/SOP-DIRECTIVES.md` at dac7b68).
- F2. **ENG-05 item 1 says the same.** The orchestrator "plans, writes directives"; the TPM "runs the pre-send check and the conformance audits". Fact (`docs/decisions/ENG-05.md` at dac7b68).
- F3. **The split is already in use.** On 2026-12-06 the TPM wrote wave design packages for LOG, 7e, Story 6, 7f and 7g and the G4 tasks; the ORC checked each for feasibility in one round; the owner answered their questions (D117-A to D139-A) in the ORC session. Fact (the owner's private process repository, d-register and PL-76).
- F4. **A5 has no check against a design.** Items 1 to 11 check a directive against the repo, the records and the standing rules, not against the design it builds. Fact.

## Steps

- **S1.1** Do: in `docs/standards/SOP-DIRECTIVES.md`:
  - Section 2, Roles table: the Orchestrator row plans build and operations from the wave design package; the Reviewer (TPM) row also writes the wave design package and keeps the owner-decision number register.
  - Section 2: add a "Design-first sequence" paragraph after the table: package, feasibility check (at most two rounds, then the owner decides), owner answers in the ORC session, directive, A5 against the package, build, Part B audit against both.
  - A5: add item 12, the directive matches its wave design package.
  - Status line: note the amendment.
  - Accept when: `grep -q 'Design-first sequence' docs/standards/SOP-DIRECTIVES.md && grep -q '^12\. \*\*Design match' docs/standards/SOP-DIRECTIVES.md && grep -q 'wave design package' docs/standards/SOP-DIRECTIVES.md`
  - Stop if: a Confirmed record gives the ORC the design of a wave's requirements trace.
- **S2.1** Do: in `docs/decisions/ENG-05.md` item 1: the TPM writes each wave's design package before the orchestrator plans the build; the orchestrator checks it for feasibility and owns build and operations. Note the amendment under Notes.
  - Accept when: `grep -q 'wave design package' docs/decisions/ENG-05.md && grep -q 'confirm TPM designs first' docs/decisions/ENG-05.md`

## Finish

Open a draft PR citing STD-02 and ENG-05. Stop when `all-green` passes. The ORC checks the directive and the diff, and marks it ready.
