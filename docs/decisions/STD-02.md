# STD-02: Directive and conformance SOP

- **ID:** STD-02
- **Date:** 2026-11-22
- **Owner:** Owner

Status: Confirmed (owner, 2026-11-22)

## Decision

Adopt [docs/standards/SOP-DIRECTIVES.md](../standards/SOP-DIRECTIVES.md): how directives to the orchestrator are written (Part A) and how what was built is audited against what was asked (Part B).

## Amendment, 2026-12-05: roles

The owner, 2026-12-05: "update STD-02 roles". Asked who runs the pre-send check on the ORC's directives, the owner chose the TPM ("TPM pre-checks"), as the shared AI TPM role SOP sets out (Tal-Kiraifayi/Claude, `standards/ai_role_TPM.md`, section 3, merged in PR 8).

- The roles table in section 2 of the SOP now matches ENG-05: the orchestrator drafts and prototypes directives; a separate TPM session runs the A5 pre-send check and the Part B audits; builders execute and stop at `all-green`; Codex is the second reviewer.
- The independence rule now also covers drafting: the role that drafted a directive never pre-checks or audits it.
- This retires process-log item PL-09.

## Amendment, 2026-12-06: lessons

The owner, 2026-12-06: "Yes", given to the TPM's proposal to fold that day's lessons into STD-02 and ENG-05. The owner also decided D114-A (process log PL-74). Directive: `docs/directives/Meep-Directive-TPM_2026-12-06_1333-CT.md`.

- **A3:** the "open the PR ready" row now says what ENG-05 item 2 says. The builder opens a draft and stops at `all-green`; the orchestrator marks it ready. Directive 2323-CT had said both.
- **A4:** the example absence check is `if grep …; then exit 1; fi`. `! grep` can never stop a `set -e` script (PL-65).
- **A5 item 10, moved base:** each A5 records its base SHA. When a prerequisite's head moves after A5, every queued directive that depends on it is re-run on the new base before its start (D71 case, PL-71).
- **A5 item 11, owner-facing text:** EXACT text an owner reads is checked against every Confirmed decision on that behaviour (PR #96 case).
- **B2 step 2, evidence:** a control's evidence is its own output. For the AI security review, that means the gate's summary line, not the job conclusion. Report-only mode once kept the job green when no review ran (PL-79). Since M-S2b a review that did not run fails the job, and since 2026-12-07 enforcement is on (VZ-02), but the summary line is still the evidence.
- **ENG-05 item 4** compares `git patch-id --stable` instead of bytes (D114-A), and names the gate line as the AI review evidence.
