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
| That it is a notice | The entry's detail `notice`, written with the event |
| Its number | `seq` of the History entry |
| The message | The entry's `kind`, by the one list in `crates/meep-core/src/ui/tray.rs`: `backup_made` gives `backup-made`. A kind that is not in the list is no tray entry |
| The values its text needs | The entry's `details`, typed (`as_of`). Never typed text (FR-026) |
| When it happened | `ts` |
| Dismissed | A `notice_dismissed` entry carries its number (`entry_seq`) |

- **No text is stored.** The catalog gives the text when the tray is opened, in the chosen language.
- Newest first (UI-03). **Confirmed** (owner, 2027-01-01, button card): the highest number is on top, and times do not decide, because a clock can be set back.
- **Invariant (FR-043):** a tray entry is never the only carrier of a fact: it is the History entry.
- **Must ignore:** an entry this version cannot read, or whose kind it does not know, is not listed, is kept unchanged, and hides no other entry (FR-044). **Confirmed** (owner, 2027-01-01, button card): a dismissal that cannot be read does not count, so its entry is listed again: shown twice is better than never.
- **Only new events.** **Confirmed** (owner, 2027-01-01, button card): "A notice shows only for events after the update." How: the change that makes an event writes the detail `notice` in its History entry, and the tray lists only entries that have it. A kind that is added to the list later gets the detail in the same change, so the entries an earlier Meep wrote lack it and are never listed. Where only some entries of a kind are notices (a change of the Legal name, NAMES-07), only those get it. Nothing is kept about versions, so a new store, a restored one and one that an older Meep used in between follow the same rule. A kind that is in the list but may not carry the detail fails the build's tests.
- **Confirmed** (owner, 2027-01-01, button card): both restore kinds (`restored_from_backup`, `restored_from_rescue_backup`) are not in the list, although a restore is a change that worked (FR-012): the restore tells its result itself.
- If the History cannot be read, the tray says so; it is never shown as empty. **Confirmed** (owner, 2027-01-01, button card).
- **Before a deletion gets a line in the list** (none has one yet): the History keeps only the date of a deletion (spec 002 FR-011), but a dismissal is an entry with its exact time and the number of what it dismisses. A notice dismissed right after a deletion would so hint at the time of the deletion. Settle that first, for example by keeping only the date of such a dismissal.

## Log page (no record: a view of the Diagnostic log)

Added 2027-01-01 (**Proposed**; spec.md Story 6, FR-045 to FR-050).

**Closest existing record:** the row of the Diagnostic log (spec 002, contracts/logging.md; `meep_storage::diagnostic`). It can be read from there, so nothing new is stored: no record, no setting, no remembered filter.

### A row

| Member | Read from | On the page | In the files |
|---|---|---|---|
| `number` | `seq` of the row | No. | yes |
| time | `at`. A row whose time does not parse counts as left out | local time, as `time_text::on_screen` writes it, minutes | UTC, RFC 3339, seconds |
| `severity` | `level` | word and shape: ▲ Error, ◆ Warning, and **Proposed** ● Info, ■ Blocking, until the status label of U2 takes their place | the word |
| `code` | `code` | the code | the code |
| `area` | The first word of the code: `E-BACKUP-FAILED` is `backup`; `records` counts as `record`. **Closest existing list:** the code registry. The area is read from it, so there is no second list to keep | the word | the word |
| `record_alias` | `record_alias` | the alias and, where the record lives, its value | the alias |
| details | `cause` unless `none`, `detail_key`, `field`, `rule`, the four value facts, `count`, `place`, `from_boot_log` when true | `name=value`, in this order | CSV: one column each. Markdown and print: as on the page |

- **The value of a record** comes from the feature that owns its address: settings give the title of their page; names give theirs with spec 001. A record without such a rule, a deleted one and one that does not decrypt show the alias alone. What does not read is counted as for any list (spec 002, contracts/logging.md, "Failed actions"), so a page that is opened again and again adds no line.
- **How much the log can hold** (estimate): 5 MiB is about 33,000 entries with every member or 58,000 short ones. Measured with the same table in plain SQLite, less what the encryption takes of each page; not with Meep.
- **How a page is read and counted:** one pass goes through the whole log, newest first, with one row at a time in memory. The code counts every row, tests it against the filter, and keeps only the 50 of the page, the last 50 before it, and the set of codes for the filter's list. SQL does not count, because only reading a row shows whether this version can. So each page costs one pass over the log, whatever the filter.
- **An entry that arrives meanwhile** waits for a part of that pass, not for all of it: the pass lets go of the log after every 500 rows, and whoever waits comes first. So an entry waits for one part, or for two when it comes just as a part begins. It is not on the page. If the log is replaced meanwhile, the pass begins again in the new one.
- **Why no snapshot:** a second connection with a snapshot of its own would let an entry wait for nothing. But while it reads, a long write-ahead log cannot be folded in, and then entries are lost.
- **A second request** waits until the pass of the first is done. When its browser is gone, or its connection's time is over, it gives up its wait and reads nothing. A pass that has begun goes on to its end, also when nobody waits for it, so at most one runs at any time.
- **An address past the oldest entry**, because the log has dropped entries since: the page shows the oldest 50 entries that the filter keeps.
- How long a page and a waiting entry take in a full log is not measured yet: `measure_a_page_of_a_full_log_and_an_entry_beside_it` in `crates/meep-storage/tests/diagnostic_read.rs` prints both (T047).

### A filter

Query of a GET address. Every value is from a closed list; anything else, or a name given twice, is an unknown filter.

| Name | Values | Meaning |
|---|---|---|
| `severity` | `info`, `warning`, `error`, `blocking` | That severity only |
| `code` | an area in small letters, or a registered code | The list on the page offers what the log holds now |
| `time` | `day`, `week`, `month` | The last 24 hours, 7 or 30 days before now, by the entry's time. Later times pass |
| `entry` | a number | The entries about the same record as this entry. Not the alias: an address stays in the browser's history, outside the store. No longer in the log: this one filter is dropped and the page says `log-record-gone`. An entry without a record: an unknown filter |
| `before` | a number | Where the next page starts. The files ignore it |

An entry number says nothing about a record by itself, and its address opens nothing after Meep closes, because the address of a launch ends with it. A log made anew counts from the start again, so a number can come to name another entry; the page always says by alias which record the filter is on.

**The filter in words** is one text, made from the filter and the alias by code that is given no resolver. The page, the caption of its table, the Markdown file and the print view all use it, so none of them can name a record by its value. The title of the page is fixed, and the title of the print view holds the time alone: neither tells the filter, because a browser keeps titles in its history.

### The files

| | CSV | Markdown | PDF |
|---|---|---|---|
| Made by | Meep | Meep | the browser, from the print view |
| Standard | RFC 4180: comma, CRLF, a header line, quotes where needed and doubled inside | GitHub Flavored Markdown table | – |
| Sent as | `text/csv; charset=utf-8; header=present` | `text/markdown; charset=utf-8` | an ordinary page |
| Name | `meep-log-20270101T140509Z.csv` | the same with `.md` | the title of the view, `Meep technical log 2027-01-01 140509Z`, which browsers propose as the name |
| Entries | every one that matches | every one that matches | the newest 2,000 that match, and above the table how many are left out |
| Before the table | nothing, because a CSV file is only a table | title, time, filter in words (a record by its alias only), count, entries left out, the sentence about aliases | the same |

- **How a file is made:** in the same pass as a page, one row at a time, and whole before its first byte is sent. So a log that cannot be read to its end gives the page with its sentence, never a part of a file. An entry that arrives meanwhile is not in it; the counts are of the entries that are. The answer has its length, so a browser can tell a file that was cut off.
- **Memory:** a file of a full log takes about 4 MB with short entries; with every member, about 6 MB as CSV and 10 MB as Markdown (estimate, from the entries above times the length of such a line). While it grows, its memory can be up to three times that for a moment. One file exists at a time: the next one waits until the last is sent, or its browser is gone, at most the time of a connection (30 seconds).
- **The filter in words, in the Markdown file and the print view:** the choices as the lists name them, with a comma between them, such as "Error, Everything in backup, Last 7 days". The comma is **Proposed**; the words are Confirmed.
- **CSV columns, in this order:** `number`, `time_utc`, `severity`, `code`, `area`, `record_alias`, `cause`, `detail_key`, `field`, `rule`, `grapheme_count`, `byte_count`, `script`, `nfc_changed`, `count`, `place`, `from_boot_log`. The names are English and fixed, no texts from the catalog. A new column goes to the end; none is renamed or removed. An absent member is an empty cell; `from_boot_log` is `true` or `false` in every row, as in the sample that the owner confirmed.
- **No byte-order mark.** Every cell comes from a closed set of ASCII text, and a test holds that, so a spreadsheet that guesses the character set can't guess wrong.
- **Formulas** (OWASP, "CSV Injection": `=`, `+`, `-`, `@`, tab, CR, LF and the full-width signs at the start of a cell). Two layers: no member can begin with one, which a test shows over every closed set, and the one function that writes a cell puts `'` before such a start all the same. OWASP says that no escaping is safe in every spreadsheet, so the first layer is the one that counts.
- **Markdown cells:** a backslash before `\`, `|`, `<`, `>`, `&`, `` ` ``, `*`, `_`, `[` and `]`; a line break becomes a space. Real case: the place `<dep>` would vanish as an HTML tag.
- **Print view:** made from the same rows as the files, by code that is given no resolver. The header row repeats on each sheet and no row is split. The style sheet gives the sheet its own edge texts (an empty one at the top, the page number at the bottom), because a browser otherwise prints the page's address there, with the session's random part. Tried on 2027-01-01 with a made-up page: Chrome 159 and Edge 159 print the address on every sheet without this, and nowhere with it. Firefox and Safari are not tried; `log-print-how` says what to do there. The sheet is sideways. The page number and the form of the time in the title are **Proposed**; the words are Confirmed.
- **What stays after a download:** the file in the browser's folder for downloads, and its name and address in the browser's list. Both are outside Meep, and Meep can take neither back (docs/deletion.md).

### States

| State | Page | Files |
|---|---|---|
| The log cannot be read now, such as while another program holds it. Also a log without any entry that could not take one, such as on a full disk: it is not empty | `log-unreadable` in place of the table | none offered; asked for by address: the page with the sentence, no file |
| A newer version of Meep made the log (a newer layout). `read` gives nothing for it today, as for the row above, so T048 tells the two apart | `log-too-new`; no table and no filter | none offered; asked for by address: the page with the sentence, no file |
| No log is kept: damaged data shown for viewing only | `log-not-kept`; no table and no filter | none offered; asked for by address: the page with the sentence, no file |
| The entry of a filter by record is no longer in the log | `log-record-gone` above the list, which the other values still filter | offered without the record; asked for with the old number: the page with the sentence, no file |
| Empty | `log-empty` | none offered; the print view asked for by address: the page with the sentence |
| No match | `log-none-match` | none offered; the print view asked for by address: the page with the sentence |
| Rows that this version cannot read | `log-entries-left-out` above the table | said in Markdown and print; on the page before a CSV file |
| A damaged log, or one of an older layout | The read itself replaces it: the page shows the new log, whose first entry is `E-LOG-ENTRIES-LOST` (FR-050) | as any log |
| A store that can only be read, with a log that can be read | no difference | no difference |

## In the backup

One backup part, `interface`, version 1.0, holds the settings. It brings a schema, a read-me section and its own checks. It arrives in the same PR as the first settings record, because a record no part claims makes the whole backup refuse.

The part is at most 4 MiB (**Confirmed**, owner, 2027-01-01: "Yes, 4 MB (Recommended)"); settings take a few hundred bytes. A larger one in a backup is damage, refused by its declared size before it is parsed. That sets no peak for the memory of a whole restore. A store that held more could not be backed up (`E-BACKUP-TOO-LARGE`), as for the limits of every backup (D159).

After a restore the theme is that of the backup. **Confirmed** (owner, 2027-01-01, button card): nothing about the tray travels in a backup, and after a restore the tray starts empty, because the restored store starts a new History. Q3 had decided otherwise.

## In memory only

Toasts waiting for the next page; the session; a confirmation that is open. The filter of the log page is not kept: it stands in the address alone.

## Restore and "empty" (FR-042, D208)

A store that holds only the settings record, and the log entries it makes itself, is empty for a restore. The log names a record by alias, and `record_created` and `record_updated` also carry its address, so they prove whose they are. Anything that cannot be proven is not empty: the words are typed.
