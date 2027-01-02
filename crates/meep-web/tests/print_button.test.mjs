// What the script of the print view's button does (spec 010 T059, FR-048). Run:
// node --test crates/meep-web/tests/print_button.test.mjs
//
// `src/print_button.js` runs against stand-ins for the parts of a browser that it uses. They are no browser.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const script = read("../src/print_button.js");

const openPage = () => {
  const page = { printed: 0, listeners: {} };
  page.button = {
    hidden: true,
    addEventListener: (name, run) => { page.listeners[name] = run; },
  };
  const places = { "[data-opens-print-window]": [page.button] };
  const document = { querySelectorAll: (selector) => places[selector] };
  new Function("document", "print", script)(document, () => { page.printed += 1; });
  return page;
};

// The script is the only thing that shows it, so without JavaScript there is no button that does nothing.
test("the page sends the button hidden and the script shows it", () => {
  const template = read("../templates/ui/log_print.html");
  assert.match(template, /<button type="button" hidden data-opens-print-window>/);
  assert.equal(openPage().button.hidden, false);
});

// A page that opens the window by itself would do so again on every reload.
test("the print window opens at a click and not before", () => {
  const page = openPage();
  assert.deepEqual([page.printed, Object.keys(page.listeners)], [0, ["click"]]);
  page.listeners.click({ type: "click" });
  assert.equal(page.printed, 1);
});
