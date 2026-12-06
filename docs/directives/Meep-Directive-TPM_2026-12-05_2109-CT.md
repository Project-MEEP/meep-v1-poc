# Directive: STD-02 roles match ENG-05; the TPM runs the pre-send check

| Target | New branch `docs/std-02-roles` from `origin/main` | Expected head | a0cae4d | Supersedes | none |
|---|---|---|---|---|---|

**Owner confirmation:** the owner, 2026-12-05: "update STD-02 roles", and, asked who runs the pre-send check on the ORC's directives: "TPM pre-checks". Sending this confirms S1 and S2 only.

**Drafted and executed by:** the TPM session, at the owner's direct request. Because the TPM drafted it, the ORC checks it (independence rule, as amended in S1).

**Standing rules:** CLAUDE.md and AGENTS.md at a0cae4d. Draft PR; ready only after `all-green`; no trailers; no local paths.

## Verified facts

- F1. `docs/standards/SOP-DIRECTIVES.md:20` names the Reviewer as "The assistant in the owner's planning chat" who "Drafts directives". Fact.
- F2. `docs/decisions/ENG-05.md:11` (D3-A, Confirmed): the orchestrator "writes directives (STD-02)". F1 contradicts it. Recorded as process-log item PL-09. Fact.
- F3. `docs/standards/SOP-DIRECTIVES.md:8` says the orchestrator is "often running on a low-effort model"; `ENG-05.md:13` (D4-A) puts it on the most capable model. Fact.
- F4. The shared AI TPM role SOP (Tal-Kiraifayi/Claude, merged in PR 8 as 682d8bf, section 3): when the orchestrator drafts, the TPM keeps the pre-send check and the audit. Fact.

## Steps

- **S1.1** Do: in `docs/standards/SOP-DIRECTIVES.md`, replace the section 2 roles table and independence rule with Owner, Orchestrator (ORC), Reviewer (TPM), Builder and Second reviewer rows matching ENG-05 items 1 to 4 and F4; correct line 8 (F3); in A2 item 4 say "the drafter"; retitle A5 "Pre-send checklist (the TPM)" and state when it runs; in B2 item 5 say "the TPM's recommendation"; note the amendment in the status line.
  - Accept when: `grep -q '^| Reviewer (TPM) |' docs/standards/SOP-DIRECTIVES.md && ! grep -q "owner's planning chat" docs/standards/SOP-DIRECTIVES.md && ! grep -q 'low-effort model' docs/standards/SOP-DIRECTIVES.md && grep -q '^### A5. Pre-send checklist (the TPM)' docs/standards/SOP-DIRECTIVES.md`
  - Stop if: any other Confirmed record names a different pre-send checker.
- **S2.1** Do: append a dated "Amendment, 2026-12-05: roles" section to `docs/decisions/STD-02.md` quoting the owner.
  - Accept when: `grep -q 'Amendment, 2026-12-05: roles' docs/decisions/STD-02.md && grep -q 'update STD-02 roles' docs/decisions/STD-02.md`

## Finish

Open the PR as a draft. The ORC checks it against this directive, marks it ready after `all-green`, and merges on the owner's per-PR go, outside 00:00 to 06:00 CT (ENG-04).
