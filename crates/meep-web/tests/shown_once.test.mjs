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
    afterwards: { hidden: true },
    field: { defaultValue: "sent with the page", value: "typed" },
    listeners: {},
  };
  const places = {
    "[data-shown-once]": [page.key],
    "[data-after-shown-once]": [page.afterwards],
    "[data-forget-typed]": [page.field],
  };
  const document = { querySelectorAll: (selector) => places[selector] };
  new Function("document", "addEventListener", script)(
    document, (name, run) => { page.listeners[name] = run; });
  return page;
};

test("the key stays while the page is open", () => {
  const { key, afterwards, field, listeners } = openPage();
  assert.deepEqual(Object.keys(listeners), ["pagehide"]);
  assert.deepEqual([key.isThere, afterwards.hidden, field.value], [true, true, "typed"]);
});

test("a page that is left keeps neither the key nor what was typed, and says so if it comes back", () => {
  const { key, afterwards, field, listeners } = openPage();
  listeners.pagehide();
  assert.equal(key.isThere, false);
  assert.equal(afterwards.hidden, false);
  assert.deepEqual(field, { defaultValue: "", value: "" });
});
