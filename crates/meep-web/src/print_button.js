"use strict";
// The button of the print view that opens the browser's print window (spec 010 FR-048). The page sends it hidden,
// because nothing else makes it work: without JavaScript there is no button, and the sentence beside it says how to
// print from the browser.

for (const button of document.querySelectorAll("[data-opens-print-window]")) {
  button.addEventListener("click", () => print());
  button.hidden = false;
}
