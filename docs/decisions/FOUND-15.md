# FOUND-15: Warn when the store folder is inside a sync service: two deviations and one dependency

- **ID:** FOUND-15
- **Status:** Confirmed (owner, 2026-12-29)
- **Date:** 2026-12-29
- **Owner:** Owner
- **Refs:** D163 (warn at start-up and in health, never block), D167 B15 (the text), D32 (where the store is), LOG-01, SEC-05; issue #182; DL25 in `docs/known-issues.md`; design `design-sync-folder.md`

## Decision

Meep compares the store's real path with a short list of folders the services themselves name (`crates/meep-web/src/sync_folder.rs`). The owner decided on 2026-12-29 to build it with its gaps and to say so: Google Drive on Windows and the other cases listed in `docs/known-issues.md` (DL25) stay unseen. The answer is a plain `bool`; nothing is logged and no path or account name leaves the module (LOG-01). The warning never blocks the start (principle 26).

## Standards alignment (comply or explain)

| Element | Standard | Disposition | Reason |
| --- | --- | --- | --- |
| Ask Windows if a path is in a sync folder | Cloud Files API, `CfGetSyncRootInfoByPath` | **Deviate** | It gives the true answer for every service registered with Windows, but needs a new `unsafe` call and a new `windows-sys` feature; `unsafe` is forbidden outside `meep-windows-access` (VZ-03). Risk: the gaps in DL25 stay unseen. Revisit if the store folder becomes selectable, or if the owner allows one more `unsafe` Windows call |
| Find the OneDrive folder | No Microsoft documentation found | **Deviate** | The client's variables `OneDrive`, `OneDriveConsumer` and `OneDriveCommercial` are in common use (Microsoft's own public tools read all three) but undocumented. Risk: a client that stops setting them is no longer seen; no false alarm results. Revisit if Microsoft documents a way |
| Find the Dropbox folder | Dropbox's documented `info.json` | Adopt | Made for exactly this |
| Folders of sync services on a Mac | Apple File Provider, `~/Library/CloudStorage` | Adopt | One rule for every service there. Meep does not start on a Mac yet (D203) |
| Real path of a folder | `std::fs::canonicalize` | Adopt | Links, `\\?\` and moved folders in one step |
| Shape | Same as `store_dir` / `store_dir_for`; Humble Object | Adopt | The rules are testable without a real service |
| Warning | Principle 26, "warn, never block" | Adopt | D163 |

## Dependency (Confirmed)

`serde_json = "1"` in `meep-web`, the same requirement `meep-core`, `meep-storage` and `meep-backup` already have. No new package enters `Cargo.lock`; only `meep-web`'s own dependency list gains the name. It is used only to read Dropbox's `info.json`, because Windows paths are escaped in JSON and reading them by hand is a fault source. Without it there is no Dropbox rule, and then nothing is seen on Linux.

## Text (Confirmed)

`store-in-sync-folder`: the first two sentences are the owner's B15 text (D167). The B15 last sentence, "For safety, move your Meep data to a folder that is not synced.", asks for something Meep cannot do (D32). The owner confirmed the whole text on 2026-12-29, with this last sentence: "Make a backup, then ask someone who looks after this computer to keep Meep's folder out of that service." Backup first, because leaving a folder out of a service may remove it from the computer. The wording is in `specs/002-foundation/contracts/owner-messages.md` and is pinned by `the_owner_confirmed_sync_folder_text_is_exact`.

## Notes

- Showing the warning at start-up and in health is the shell's (#183); DL25 closes there.
- Review the deviations when Microsoft documents a OneDrive way, and at each major release's post-mortem.
