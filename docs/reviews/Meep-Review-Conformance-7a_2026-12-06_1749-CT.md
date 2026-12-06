# Conformance audit: PR #119, wave 7a (the backup manifest and archive, T082, T087, T088, T157, D127-A)

Drafted 2026-12-06 17:49 CT. Auditor: the TPM session, independent of the drafter (the ORC) and the builder, per STD-02 Part B. Trigger: B1, a directive-driven PR about to merge. The TPM also ran the A5 pre-send check on this directive, on `dac7b68`.

Method:
- **Intent ledger:** one row per instruction ID in `docs/directives/Meep-Directive-ORC_2026-12-06_1502-CT.md`, as committed in the PR. It is byte-identical to the copy cleared on A5 (md5 `abdeed57`).
- **Evidence:** PR #119 at head `392d4f1`, read through git and the GitHub API. Its directive commits (`367d189`, `f39256d`, `392d4f1`) sit on `dac7b68`, with no merges.
- **Re-runs:** the TPM's A5 replay applied the directive's patches on `dac7b68` one step at a time (`166a4e4`, `720376b`, `d1e1073`, the v2 replay). Each PR commit's tree equals the replay commit for the same step. So the replay's first side, second side, mutation and accept-block results are this PR's results.

## Summary

| Status | Count |
|---|---|
| Conforms | {CONF} |
| Partial | 0 |
| Deviated, reported | 0 |
| Deviated, silent | 0 |
| Not done | 0 |

**Headline:** {HEAD}

## Ledger

| ID | Instruction (summary) | Status | Evidence |
|---|---|---|---|
| Header | Base `origin/main`; directive v2 | Conforms | Parent `dac7b68` |
| F1-F5 | Stop-if facts | Conforms | All true at `dac7b68` |
| S0.1 | Branch `feat/002-backup-manifest`; directive in the first commit | Conforms | Directive in `367d189`, md5 `abdeed57` |
| S1.1 | Tests-first patch | Conforms | `367d189` equals replay `166a4e4` |
| S1.2 | Exact subject, no trailers | Conforms | Subject matches |
| S1.3 | First side: archive 1/9, version 2/10, errors 13/1, messages 9/2, i18n 0/2 | Conforms | Replay: `version` 2 passed, 10 failed; the other four targets as stated (the v1 replay; v2 changed only `version`) |
| S2.1 | Manifest and archive patch (D90-A, D91-B, D127-A) | Conforms | `f39256d` equals replay `720376b` |
| S2.2 | Exact subject | Conforms | Subject matches |
| S2.3 | Second side: archive 10, version 12, errors 14, messages 11, i18n 2, all passing | Conforms | Replay accept: all pass. TPM mutations caught: a format that accepts any major (2 tests fail), and an owner backup without a head (`an_owner_backup_without_a_head_is_damaged` fails) |
| S3.1 | Contracts, spec and tasks patch | Conforms | `392d4f1` equals replay `d1e1073` |
| S3.2 | Exact subject | Conforms | Subject matches |
| S4 | Accept block on the final tree | Conforms | Replay: `ACCEPT-OK` (371/22/169/190/157 passed, 0 failed; 19 scenarios passed; checks clean) |
| S5.1 | Draft PR; body lists both sides, the accept output, the decisions, and the required lines | Conforms | PR opened as a draft; every quoted line in the Finish step is in the body (checked by `grep -F`) |
| S5.2 | Wait for `all-green` and `CodeQL` | {CI} | {CIEV} |
| S5.3 | Report head, checks, review threads and the AI review gate line to the ORC | {GATE} | {GATEEV} |
| S5.4 | Don't mark ready, don't merge, don't dismiss an alert | Conforms | The builder left the PR as a draft; the ORC marked it ready (ENG-05 item 2) |

## Root causes and dispositions

None: no row is other than Conforms.

## Owner decisions needed

None.
