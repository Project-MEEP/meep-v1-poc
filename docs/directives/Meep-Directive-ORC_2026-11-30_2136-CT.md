# Meep-Directive-ORC_2026-11-30_2136-CT

| Field | Value |
|---|---|
| Targets | New branch `docs/eng-04-window` from `origin/main`. |
| Expected head | `main` at `3e18db0` or later. Check F1 to F3 first; stop if any is false. |
| Standard | STD-02 |

**Owner confirmation:** the owner said on 2026-11-30 (about 21:30 CT): "Lets permanently update the no change window to Midnight to 6am CST". Recorded as **D35**. It replaces D19-A's hours (22:00 to 07:00). The D5-A incident exception is unchanged. "CST" is read as US Central time, the same clock ENG-04 already uses, so the window follows daylight saving time.

## Standing rules

- Copy EXACT blocks byte for byte. Change nothing else.
- No trailers. No local paths or account names in commits or PR text.

## Stop-if facts

- F1. `docs/decisions/ENG-04.md` has the line `1. Nothing reaches `main` between 22:00 and 07:00 US Central time: no merges and no pushes. Work on branches and draft pull requests may go on.` once.
- F2. The same file has the line `- **Owner:** Owner (D19-A for the window, 2026-11-29; D5-A for the exception, 2026-11-27)` once, and the line `- **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md`, recording the owner's answer given in chat` once.
- F3. `docs/decisions/README.md` has the line `| [ENG-04](ENG-04.md) | No-change window 22:00-07:00 CT; incident stabilization only with the owner's explicit go | Confirmed | 2026-11-27 |` once.

## S0. Record

- **S0.1** The first commit adds this file, unchanged, as `docs/directives/Meep-Directive-ORC_2026-11-30_2136-CT.md`.

## S1. New window hours (D35)

- **S1.1** In `docs/decisions/ENG-04.md`, replace the F1 line with the EXACT line:

  EXACT:
  ```
  1. Nothing reaches `main` between 00:00 and 06:00 US Central time: no merges and no pushes. Work on branches and draft pull requests may go on.
  ```
- **S1.2** In the same file, replace the `- **Owner:**` line with the EXACT line:

  EXACT:
  ```
  - **Owner:** Owner (D35 for the window hours, 2026-11-30, replacing D19-A's earlier hours from 2026-11-29; D5-A for the exception, 2026-11-27)
  ```
- **S1.3** In the same file, replace the `- **Source:**` line with the EXACT line:

  EXACT:
  ```
  - **Source:** `docs/directives/Meep-Directive-ORC_2026-11-29_1549-CT.md` and `docs/directives/Meep-Directive-ORC_2026-11-30_2136-CT.md`, recording the owner's answers given in chat
  ```
- **S1.4** In `docs/decisions/README.md`, replace the F3 line with the EXACT line:

  EXACT:
  ```
  | [ENG-04](ENG-04.md) | No-change window 00:00-06:00 CT; incident stabilization only with the owner's explicit go | Confirmed | 2026-11-30 |
  ```
- **Accept when:**
  ```
  grep -q 'between 00:00 and 06:00 US Central time' docs/decisions/ENG-04.md \
  && ! grep -q '22:00' docs/decisions/ENG-04.md \
  && grep -q 'No-change window 00:00-06:00 CT' docs/decisions/README.md \
  && for s in .github/scripts/check-*.sh; do bash "$s" || exit 1; done \
  && bash .github/scripts/guard.sh
  ```
- Commit S0 and S1 as one commit citing ENG-04, D35 and this directive. No trailers.

## S2. Finish

Push and open a draft PR. Wait for `all-green`, then report the head and checks. Don't merge.
