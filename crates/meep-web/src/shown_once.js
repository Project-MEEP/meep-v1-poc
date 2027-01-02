"use strict";
// Back and Forward can show a page as it was left, out of the browser's memory. So a page that is left gives up what
// it may show only once, what may no longer be true when it comes back, and what was typed into it (spec 002 T161,
// FR-002). After a finished setup, for example, there is no new key to get. Nothing is asked of Meep for that:
// `page_check.js` does so when the page comes back. Printing the page does not leave it.

addEventListener("pagehide", () => {
  for (const shown of document.querySelectorAll("[data-until-left]")) {
    shown.remove();
  }
  for (const field of document.querySelectorAll("[data-forget-typed]")) {
    field.defaultValue = "";
    field.value = "";
  }
});
