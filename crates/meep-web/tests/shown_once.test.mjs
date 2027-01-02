// What the script of the page with the recovery key does when the page is left (spec 002 T161, FR-002). Run:
// node --test crates/meep-web/tests/shown_once.test.mjs
//
// `src/shown_once.js` runs against stand-ins for the parts of a browser that it uses. They are no browser.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const script = readFileSync(new URL("../src/shown_once.js", import.meta.url), "utf8");

const openPage = () => {
  const page = {
    key: { isThere: true, remove() { this.isThere = false; } },
    field: { defaultValue: "sent with the page", value: "typed" },
    listeners: {},
  };
  const places = {
    "[data-until-left]": [page.key],
    "[data-forget-typed]": [page.field],
  };
  const document = { querySelectorAll: (selector) => places[selector] };
  new Function("document", "addEventListener", script)(
    document, (name, run) => { page.listeners[name] = run; });
  return page;
};

// The page before the key: after a finished setup, its words about an earlier key are wrong, and Back can show it.
test("the page before the key gives up its words about an earlier key and asks Meep again", () => {
  const template = new URL("../templates/first_run/before_key.html", import.meta.url);
  const page = readFileSync(template, "utf8");
  const notices = page.split("{% for notice in notices %}")[1].split("{% endfor %}")[0];
  assert.equal(notices.trim(), "<p data-until-left>{{ notice }}</p>");
  assert.match(page, /<form method="post" action="setup-key"[^>]* data-when-back="setup">/);
  assert.ok(page.includes(
    '<script src="shown_once.js" integrity="{{ integrity("shown_once.js")? }}" defer></script>'));
});

// The recovery page: once the data is open, its words are wrong, and Back can show it (T162).
test("the recovery page gives up its words and what was typed, and asks Meep again", () => {
  const read = (name) =>
    readFileSync(new URL("../templates/" + name, import.meta.url), "utf8");
  const page = read("recovery/recovery_key.html");
  assert.match(page, /<form method="post" action="recovery"[^>]* data-when-back="\.\/">/);
  assert.ok(page.includes("<p data-until-left>{{ reason }}</p>"));
  for (const place of [/<div role="alert"[^>]*>/, /<div id="typed-key-error"[^>]*>/]) {
    assert.match(page.match(place)[0], / data-until-left>$/);
  }
  assert.ok(page.includes('{% include "ui/typed_key.html" %}'));
  assert.match(read("ui/typed_key.html"), /<textarea [^>]* data-forget-typed/);
  assert.ok(page.includes(
    '<script src="shown_once.js" integrity="{{ integrity("shown_once.js")? }}" defer></script>'));
});

test("the key stays while the page is open", () => {
  const { key, field, listeners } = openPage();
  assert.deepEqual(Object.keys(listeners), ["pagehide"]);
  assert.deepEqual([key.isThere, field.value], [true, "typed"]);
});

test("a page that is left keeps neither the key nor what was typed", () => {
  const { key, field, listeners } = openPage();
  listeners.pagehide();
  assert.equal(key.isThere, false);
  assert.deepEqual(field, { defaultValue: "", value: "" });
});
