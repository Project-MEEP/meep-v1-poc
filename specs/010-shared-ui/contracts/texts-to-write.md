# Texts the owner has still to write

**Status: open, every row.** The rules in `crates/meep-core/src/ui/` need these texts, and no catalog has them. The names are placeholders: nothing in the code uses them yet, and no wording is proposed here. When a text is decided it goes into `crates/meep-web/locales/en/ui.ftl` (T007) under its name, gets a severity if it is a message, and its row leaves this list.

## Form errors (T029)

| Placeholder | Where it stands | What it has to say | Values |
|---|---|---|---|
| `form-partly-saved` | At the top of a form with several saves, when some went through and some did not | That not all was saved (VAL-01) | none |
| `form-saved-items` | Under it | Which were saved | the items, named as the form names them |
| `form-item-refused` | Under it, once for each refused save | Which was not saved, with its rule IDs | the item, the rule IDs |
| `form-item-failed` | Under it, once for each save the store did not take | Which was not saved. The reason is that failure's own message, which exists | the item |

The message of each rule comes with the rule (spec 001 T104, T106).

## Confirmations (T034)

| Placeholder | Where it stands | What it has to say | Values |
|---|---|---|---|
| `confirm-verb-delete` | The word to type for a permanent delete | The verb alone, in each language. Q2 gives "delete" as its example | none |
| `confirm-type-the-verb` | The label of the field | To type the verb | the verb |
| `confirm-wrong-word` | Beside the field, after another word was sent | That nothing was done, and to type the verb | the verb |

- "Replace everything" has its phrase in the code already (`restore::REPLACE_EVERYTHING`), and its refusal a message (`restore-needs-replace-everything`).
- No verb for a restore stands here. FR-018 lists "restoring over an existing store" beside "Replace everything", and the code has one action for both, with that phrase.
- A record that changed since it was shown gets `record-changed`, as a stale save does.
- The name of each action and what it does come from the feature that asks (FR-022).

## Settings (T023)

| Placeholder | Where it stands | What it has to say | Values |
|---|---|---|---|
| `settings-theme` | The label of the choice | The theme | none |
| `settings-theme-light`, `settings-theme-dark`, `settings-theme-device` | Its three choices | FR-008 names them Light, Dark and Match my device | none |
| `settings-language` | The label of the choice | The language of Meep's texts | none |
| `settings-language-en` | Its one choice | English | none |
| `settings-not-saved` | Once, when a choice cannot be stored (T026) | That it holds until Meep closes | none |
