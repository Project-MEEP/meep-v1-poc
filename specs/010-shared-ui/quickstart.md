# Quickstart: how to check the shared UI

Synthetic data only. Steps marked **person** are not proven by an automatic test.

| # | Do this | Expect | Covers |
|---|---|---|---|
| 1 | Open the gallery in each theme | Every element, every state, no failure in the automatic check | SC-002, SC-003 |
| 2 | **person** Use the gallery with the keyboard only | Everything can be reached, used and left; the focus mark is always visible | FR-002 |
| 3 | Reload 100 times in each theme setting, on a slowed connection | The first frame is the right theme each time | SC-001 |
| 4 | Choose Dark, close Meep, open it again | Dark from the first frame | AT-41 |
| 5 | Set "Match my device", then change the device | Meep follows | FR-008 |
| 6 | Measure the menus and the theme button | At least 44 by 44 pixels | SC-008 |
| 7 | Raise one notice, then three at once | One toast at a time; all in the tray with their times | FR-012, SC-004 |
| 8 | Leave an info toast, then a warning toast, then an error toast | The first goes after 8 seconds; the others stay until they are closed | FR-010 |
| 9 | **person** Repeat 7 with a screen reader | Each is spoken once and focus does not move | FR-010 |
| 10 | Dismiss a tray entry | It is gone, and the History has one new dismissal | FR-014 |
| 11 | Open the tray while the store can only be read | Its entries are listed and none offers Dismiss; the line at the top says why | FR-015 |
| 12 | Open each dialog, press Escape, then Cancel | The store is byte for byte as it was | SC-005 |
| 13 | Type the word wrongly, then with capitals and spaces | Refused, then accepted | FR-018 |
| 14 | Send a form with three problems, one value holding `<script>` and `{ $name }` | Three problems at once; every value still there, shown as typed; none in a log | FR-024, FR-026, SC-006 |
| 15 | Run the browser checks in the pseudo-language | No plain English and nothing cut off | FR-037 |
| 16 | Back up, restore into an empty store | The theme is as in the backup; the tray starts empty | Q3, FR-016 |
| 17 | Enlarge to 200 and 400 percent, and to 320 pixels wide | Nothing lost or overlapping | Edge cases |
| 18 | With Meep open, turn JavaScript off | Pages can be read; forms say why they are off | FR-040 |
| 19 | Fill the technical log with 120 made-up entries and open its page | The newest 50, numbered; "Older entries" twice reaches the last one; none twice, none missing | FR-045 |
| 20 | Filter by severity, by an area, by a code and by time, one at a time and together | Only what matches, with the count; the address holds no alias and nothing typed | FR-046 |
| 21 | Plant a made-up name in a record that the log names, then make the CSV file, the Markdown file and the print view | The name is on the screen and in none of the three | FR-047, FR-048, SC-009 |
| 22 | **person** Open the CSV file in two spreadsheet programs | One row for each entry, 17 columns, no formula and no warning | FR-049 |
| 23 | **person** Follow the sentence in the print view and save a PDF in each browser that is supported | Aliases only, the header row on each sheet, no web address at the edge, the title with the time as the name | FR-048 |
| 24 | Do 19 to 21 in a store that can only be read and whose log can be read, and compare the store and both logs before and after | All of it works; nothing has changed. Then damage the log file and open the page: a new log that begins with `E-LOG-ENTRIES-LOST`, and the store unchanged | FR-050, SC-010 |
| 25 | **person** Use the log page with the keyboard only, at 320 pixels, and with a screen reader | Every column can be reached; the count is read with the table; the page itself does not scroll sideways | FR-002, FR-045 |
| 26 | Open the log page while Meep shows damaged data for viewing only | One sentence: no log is kept. No table, no filter, no file | FR-050 |
| 27 | Fill the log with 2,001 entries that match, then make all three files | 2,001 rows in the CSV and the Markdown file; the newest 2,000 in the PDF, and "Left out: 1" in it | FR-047, FR-048 |
| 28 | Filter by a record, fill the log until that entry is gone, then reload and ask for a file | The page says the entry is no longer there and keeps the other values; no file from the old address | FR-046 |
