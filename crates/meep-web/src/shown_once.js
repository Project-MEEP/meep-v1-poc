"use strict";
// Back and Forward can show a page as it was left, out of the browser's memory. So a page that is left gives up what
// it may show only once, and what was typed into it, and shows the words for afterwards instead (spec 002 T161,
// FR-002). Nothing is asked of Meep for that. Printing the page does not leave it.

addEventListener("pagehide", () => {
  for (const shown of document.querySelectorAll("[data-shown-once]")) {
    shown.remove();
  }
  for (const words of document.querySelectorAll("[data-after-shown-once]")) {
    words.hidden = false;
  }
  for (const field of document.querySelectorAll("[data-forget-typed]")) {
    field.defaultValue = "";
    field.value = "";
  }
});
