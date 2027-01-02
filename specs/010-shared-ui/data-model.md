# Data model: Shared UI Elements (v1.0)

Settings are an ordinary record: encrypted, with its own key, an alias and History entries. Addresses are registered at start (FOUND-13, R16).

## Settings (one record at most)

Address: `Alpha.Meep.Personal.Interface.Settings`

| Field | Values | Default |
|---|---|---|
| `theme` | `light`, `dark`, `device` | `device` |
| `language` | `en` | `en` |

- **No record until the owner changes something.** A missing record means the defaults.
- The record holds only the fields the owner changed. A missing field means its default.
- An unknown value, from a newer Meep or damage, is shown as the default and left as it is until the owner changes it.
- Two tabs changing it at once: the second save is refused as out of date, read again and applied, because a setting has no text to lose.
- Two tabs making the very first change at once: there is no record yet to be out of date. One Meep holds the store, so one lock around every change of a setting keeps it to one record. The pages hold that lock (T022, T023).
- A record that cannot be decrypted shows as the defaults, and a change of it is refused with the reason.
- Logged only as fixed codes (FR-038).

## Notice (no record: a view of the History)

Changed 2027-01-01 (owner, button card): "Notices read from the History". Before, each tray entry was a record of its own, at the address `Alpha.Meep.Personal.Interface.Notices`. That address is not registered and nothing is stored at it.

**Closest existing record:** the History entry (spec 002, data-model.md, `change_log`). It can be read from there, so no new one is made.

| Tray entry | Read from |
|---|---|
| Its number | `seq` of the History entry |
| The message | The entry's `kind`, by the one list in `crates/meep-core/src/ui/tray.rs`: `backup_made` gives `backup-made`. A kind that is not in the list is no tray entry |
| The values its text needs | The entry's `details`, typed (`as_of`). Never typed text (FR-026) |
| When it happened | `ts` |
| Dismissed | A `notice_dismissed` entry carries its number (`entry_seq`) |

- **No text is stored.** The catalog gives the text when the tray is opened, in the chosen language.
- Newest first (UI-03). **Proposed** (2027-01-01): the highest number is on top, and times do not decide, because a clock can be set back.
- **Invariant (FR-043):** a tray entry is never the only carrier of a fact: it is the History entry.
- **Must ignore:** an entry this version cannot read, or whose kind it does not know, is not listed, is kept unchanged, and hides no other entry (FR-044). **Proposed** (2027-01-01): a dismissal that cannot be read does not count, so its entry is listed again: shown twice is better than never.
- **Proposed** (2027-01-01): a kind that is added to the list later also shows its old entries.
- **Proposed** until the owner answers: both restore kinds (`restored_from_backup`, `restored_from_rescue_backup`) are not in the list, although a restore is a change that worked (FR-012): the restore tells its result itself.
- If the History cannot be read, the tray says so; it is never shown as empty.
- **Before a deletion gets a line in the list** (none has one yet): the History keeps only the date of a deletion (spec 002 FR-011), but a dismissal is an entry with its exact time and the number of what it dismisses. A notice dismissed right after a deletion would so hint at the time of the deletion. Settle that first, for example by keeping only the date of such a dismissal.

## In the backup

One backup part, `interface`, version 1.0, holds the settings. It brings a schema, a read-me section and its own checks. It arrives in the same PR as the first settings record, because a record no part claims makes the whole backup refuse.

The part is at most 4 MiB (**Confirmed**, owner, 2027-01-01: "Yes, 4 MB (Recommended)"); settings take a few hundred bytes. A larger one in a backup is damage, refused by its declared size before it is parsed. That sets no peak for the memory of a whole restore. A store that held more could not be backed up (`E-BACKUP-TOO-LARGE`), as for the limits of every backup (D159).

After a restore the theme is that of the backup. **Proposed** (2027-01-01): nothing about the tray travels in a backup, and after a restore the tray starts new, because the restored store starts a new History. Q3 had decided otherwise. It follows from reading the tray from the History, which the owner chose; the owner has not been asked about this effect.

## In memory only

Toasts waiting for the next page; the session; a confirmation that is open.

## Restore and "empty" (FR-042, D208)

A store that holds only the settings record, and the log entries it makes itself, is empty for a restore. The log names a record by alias, and `record_created` and `record_updated` also carry its address, so they prove whose they are. Anything that cannot be proven is not empty: the words are typed.
