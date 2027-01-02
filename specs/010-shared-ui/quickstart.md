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
| 16 | Back up, restore into an empty store | The theme is as in the backup; the tray starts new (**Proposed**) | Q3, FR-016 |
| 17 | Enlarge to 200 and 400 percent, and to 320 pixels wide | Nothing lost or overlapping | Edge cases |
| 18 | With Meep open, turn JavaScript off | Pages can be read; forms say why they are off | FR-040 |
