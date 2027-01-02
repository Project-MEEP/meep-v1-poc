"use strict";
// The page check (spec 010 FR-040, D207). Its rules are in page_check.rs. It turns this page's forms on only
// after proof that the Meep that made the page still answers at its address, and asks for a new proof before
// each sending (owner, 2027-01-01: "Yes, check each time"). The steps of the proof are those
// of launch_page.html, which has its own copy: that page is opened from a file and can load no script.

// How long the whole question may take. The one place that says so.
const waitMilliseconds = 10000;
// What a proof looks like: this type, and this many bytes, each a lowercase hex digit.
const proofType = "text/plain; charset=utf-8";
const proofLength = 64;

const turnForms = (on) => {
  for (const fields of document.querySelectorAll("fieldset[data-off-until-checked]")) {
    fields.disabled = !on;
  }
};

const showFailure = (visible) => {
  for (const place of document.querySelectorAll("[data-page-check-failed]")) {
    place.hidden = !visible;
  }
};

const toHex = (bytes) =>
  Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");

const fromHex = (digits) =>
  Uint8Array.from(digits.match(/../g), (pair) => parseInt(pair, 16));

// The body, one character for each byte as it came. Keeps no more bytes than a proof has.
const readProof = async (answer) => {
  const reader = answer.body.getReader();
  const bytes = new Uint8Array(proofLength);
  let length = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) {
      return String.fromCharCode(...bytes.subarray(0, length));
    }
    if (length + value.length > proofLength) {
      await reader.cancel();
      throw new Error("not a proof");
    }
    bytes.set(value, length);
    length += value.length;
  }
};

const isProofOf = async (pageKey, number, proof) => {
  if (!/^[0-9a-f]{64}$/.test(proof)) {
    return false;
  }
  const algorithm = { name: "HMAC", hash: "SHA-256" };
  const key = await crypto.subtle.importKey(
    "raw", fromHex(pageKey), algorithm, false, ["verify"]);
  const message = "meep-page-proof-v1 " + location.host + " " + number;
  return crypto.subtle.verify(
    "HMAC", key, fromHex(proof), new TextEncoder().encode(message));
};

// A GET: a change would have to carry the form token, and nobody gets that before the proof.
const askForProof = async ({ address, pageKey }, signal) => {
  const number = toHex(crypto.getRandomValues(new Uint8Array(16)));
  const answer = await fetch(address + "?number=" + number, {
    mode: "same-origin",
    credentials: "same-origin",
    redirect: "error",
    cache: "no-store",
    referrerPolicy: "no-referrer",
    signal,
  });
  const hasProofForm =
    answer.status === 200 && answer.headers.get("Content-Type") === proofType;
  return hasProofForm && isProofOf(pageKey, number, await readProof(answer));
};

// The time bounds all of it: no signal stops a calculation, so a proof that is checked too late is none.
const reachedMeep = (page) => {
  const signal = AbortSignal.timeout(waitMilliseconds);
  const tooLate = new Promise((_, reject) => {
    signal.addEventListener("abort", () => reject(signal.reason));
  });
  return Promise.race([askForProof(page, signal), tooLate]);
};

// A page that comes back while an older question is open asks anew, and only the newest answer counts.
let newestRun = 0;

// Whether the forms are on now, by the proof that this run asked for.
const checkPage = async (page) => {
  newestRun += 1;
  const run = newestRun;
  turnForms(false);
  showFailure(false);
  let isMeep = false;
  try {
    isMeep = await reachedMeep(page);
  } catch {
    // Whatever failed, there is no proof.
  }
  if (run === newestRun) {
    turnForms(isMeep);
    showFailure(!isMeep);
  }
  return run === newestRun && isMeep;
};

// Known only while the script first runs.
const thisPage = {
  address: new URL("page-check", document.currentScript.src).href,
  pageKey: document.currentScript.dataset.pageKey,
};

// `submit()` takes what the form holds at once and causes no new `submit` event. The forms go off right after it,
// so that a second click cannot send the same form again while the answer is on its way.
const sendAfterProof = async (form) => {
  if (await checkPage(thisPage)) {
    form.submit();
    turnForms(false);
  }
};

// Every sending of every form of the page, by a button or by the Enter key.
addEventListener("submit", (event) => {
  event.preventDefault();
  sendAfterProof(event.target);
});

// A page that can be out of date names the address, on its form, where Meep says what is true now. The page takes its
// own place in the history, so Back still leads further back.
const askAgain = () => {
  const outOfDate = document.querySelector("form[data-when-back]");
  if (outOfDate !== null) {
    location.replace(outOfDate.dataset.whenBack);
  }
};

// Back and Forward can show a page as it was left, without loading it. Meep may have closed since, and another
// program may have its address: nobody is asked for a page before the proof.
addEventListener("pageshow", async (event) => {
  if (event.persisted && await checkPage(thisPage)) {
    askAgain();
  }
});
checkPage(thisPage);
