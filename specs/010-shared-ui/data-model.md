# Data model: Shared UI Elements (v1.0)

Both kinds are ordinary records: encrypted, with their own key, an alias and History entries. Addresses are registered at start (FOUND-13, R16).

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

## Notice (one record for each tray entry)

Address: `Alpha.Meep.Personal.Interface.Notices`

| Field | Meaning |
|---|---|
| `notice` | The notice's enumerated ID |
| `args` | Values its text needs, of the kinds the catalog allows. Never typed text (FR-026) |
| `raised_at` | When it was raised |

- **No text is stored.** The catalog gives the text when the tray is opened, in the chosen language.
- State: raised, then dismissed. Dismissed means the record is deleted and its key destroyed, with one `notice_dismissed` entry in the same step.
- Newest first by `raised_at`, then by the order raised.
- A notice that can't be stored is kept in memory until Meep closes, and says so (FR-041).
- A notice ID this version doesn't know (written by a newer Meep) shows one neutral sentence with its time, and can be dismissed.

## In the backup

One backup part, `interface`, version 1.0, holds both kinds. It brings a schema, a read-me section and its own checks. It arrives in the same PR as the first of these records, because a record no part claims makes the whole backup refuse.

The part is at most 4 MiB (**Proposed**); settings take a few hundred bytes. A larger one in a backup is damage, refused before it is parsed, so that a made-up backup cannot fill memory. A store that held more could not be backed up (`E-BACKUP-TOO-LARGE`), as for the limits of every backup (D159).

After a restore, the tray and the theme are those of the backup. That is what Q3 decided.

## In memory only

Toasts waiting for the next page; the session; a confirmation that is open.
