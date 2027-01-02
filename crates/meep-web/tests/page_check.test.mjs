// What the script of the page check does (spec 010 FR-040, D207; spec 002 T161). Run:
// node --test crates/meep-web/tests/page_check.test.mjs
//
// `src/page_check.js` runs against stand-ins for the parts of a browser that it uses. They are no browser.
// The hashing, the streams, `URL` and `Response` are Node's own. All values are made up. The expected proof is
// calculated from `local-access.md`, "Page check".

import assert from "node:assert/strict";
import { createHmac, webcrypto } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

const HOST = "127.1.2.3:4567";
const BASE = `http://${HOST}/${"ab".repeat(32)}/`;
const KEY = "ef".repeat(32);
const PROOF_TYPE = "text/plain; charset=utf-8";

const script = readFileSync(new URL("../src/page_check.js", import.meta.url), "utf8");

const proofFor = (number, { key = KEY, host = HOST, label = "meep-page-proof-v1" } = {}) =>
  createHmac("sha256", Buffer.from(key, "hex")).update(`${label} ${host} ${number}`).digest("hex");

const respond = (body, { status = 200, type = PROOF_TYPE } = {}) =>
  new Response(new TextEncoder().encode(body), { status, headers: { "Content-Type": type } });

const valid = (number) => respond(proofFor(number));

/** Lets everything run that is ready to run, the hashing on other threads included. */
const settle = async () => {
  for (let turn = 0; turn < 20; turn += 1) {
    await webcrypto.subtle.digest("SHA-256", new Uint8Array(1));
    await new Promise((resolve) => setImmediate(resolve));
  }
};

/**
 * A browser with a page that holds two forms, as sent: off, unless `areOn`. `answer(number)` gives the response
 * to the script's question; `missing` names parts that this browser does not have; `whenBack` is the address that
 * the page's form names for a page that comes back; `crypto` is what calculates.
 */
class Browser {
  constructor({ answer = valid, areOn = false, missing = [], whenBack, crypto = webcrypto } = {}) {
    this.answer = answer;
    this.crypto = crypto;
    this.whenBack = whenBack;
    this.wentTo = [];
    this.asked = [];
    this.waits = [];
    this.listeners = [];
    this.forms = [{ disabled: !areOn }, { disabled: !areOn }];
    this.failure = { hidden: true };
    this.field = { value: "as typed" };
    this.sent = [];
    const parts = this.parts();
    for (const name of missing) {
      parts[name] = undefined;
    }
    new Function(...Object.keys(parts), script)(...Object.values(parts));
    parts.document.currentScript = null;
  }

  parts() {
    const places = {
      "fieldset[data-off-until-checked]": this.forms,
      "[data-page-check-failed]": [this.failure],
    };
    return {
      document: {
        currentScript: { src: `${BASE}page_check.js`, dataset: { pageKey: KEY } },
        querySelectorAll: (selector) => places[selector],
        querySelector: (selector) => (
          selector === "form[data-when-back]" && this.whenBack !== undefined
            ? { dataset: { whenBack: this.whenBack } }
            : null),
      },
      location: { host: HOST, replace: (address) => this.wentTo.push(address) },
      fetch: async (address, options) => {
        this.asked.push({ address, options });
        const { signal } = options;
        const aborted = new Promise((_, reject) => {
          signal.addEventListener("abort", () => reject(signal.reason));
        });
        aborted.catch(() => {});
        return Promise.race([this.answer(new URL(address).searchParams.get("number")), aborted]);
      },
      AbortSignal: {
        timeout: (wait) => {
          const stop = new AbortController();
          this.waits.push({ wait, end: () => stop.abort(new Error("too late")) });
          return stop.signal;
        },
      },
      crypto: this.crypto,
      addEventListener: (name, run) => this.listeners.push({ name, run }),
    };
  }

  /** The page is shown again; `persisted` when the browser had kept it as it was. */
  show(persisted) {
    for (const { name, run } of this.listeners) {
      if (name === "pageshow") {
        run({ persisted });
      }
    }
  }

  /**
   * The owner sends a form: by the button, by Enter, or a script does with `requestSubmit()`. Each raises the one
   * event `submit`. Gives whether the browser would have sent it by itself, without the script.
   */
  send(what = "a form") {
    let isSentByBrowser = true;
    const { field } = this;
    const target = {
      elements: [field],
      reset: () => { field.value = ""; },
      submit: () => this.sent.push({ what, forms: this.state().forms, typed: field.value }),
    };
    for (const { name, run } of this.listeners) {
      if (name === "submit") {
        run({ target, preventDefault: () => { isSentByBrowser = false; } });
      }
    }
    return isSentByBrowser;
  }

  state() {
    const states = new Set(this.forms.map(({ disabled }) => (disabled ? "off" : "on")));
    return { forms: [...states].join(" and "), saysFailed: !this.failure.hidden };
  }
}

const open = async (options) => {
  const browser = new Browser(options);
  await settle();
  return browser;
};

const ON = { forms: "on", saysFailed: false };
const WAITING = { forms: "off", saysFailed: false };
const FAILED = { forms: "off", saysFailed: true };

test("a valid proof turns every form on", async () => {
  assert.deepEqual((await open()).state(), ON);
});

test("the question is one GET of a fresh number to Meep's own address, and never holds the key", async () => {
  const numbers = new Set();
  for (let page = 0; page < 2; page += 1) {
    const { asked, waits } = await open();
    assert.equal(asked.length, 1);
    const [{ address, options }] = asked;
    const { signal, ...rest } = options;
    const number = address.slice(`${BASE}page-check?number=`.length);
    assert.equal(address, `${BASE}page-check?number=${number}`);
    assert.match(number, /^[0-9a-f]{32}$/);
    numbers.add(number);
    // No method and no body: a GET, which carries no form token.
    assert.deepEqual(rest, {
      mode: "same-origin",
      credentials: "same-origin",
      redirect: "error",
      cache: "no-store",
      referrerPolicy: "no-referrer",
    });
    assert.deepEqual(waits.map(({ wait }) => wait), [10_000]);
    assert.equal(JSON.stringify(asked).includes(KEY), false);
  }
  assert.equal(numbers.size, 2);
});

test("the forms are off until the answer is there, also when the page came with them on", async () => {
  let give;
  const answer = (number) => new Promise((resolve) => { give = () => resolve(valid(number)); });
  const browser = await open({ answer, areOn: true });
  assert.deepEqual(browser.state(), WAITING);
  give();
  await settle();
  assert.deepEqual(browser.state(), ON);
});

const noProof = {
  "another key": (number) => respond(proofFor(number, { key: "00".repeat(32) })),
  "another address": (number) => respond(proofFor(number, { host: "127.1.2.3:4568" })),
  "the launch file's label": (number) => respond(proofFor(number, { label: "meep-launch-proof-v1" })),
  "an old number": () => respond(proofFor("00".repeat(16))),
  "a page": () => respond("<p>Meep</p>", { type: "text/html" }),
  "nothing": () => respond(""),
  "a proof in capitals": (number) => respond(proofFor(number).toUpperCase()),
  "a proof and more": (number) => respond(`${proofFor(number)}\n`),
  "a proof of another type": (number) => respond(proofFor(number), { type: "text/html" }),
  "a proof with another status": (number) => respond(proofFor(number), { status: 403 }),
  "no connection": () => Promise.reject(new TypeError("Failed to fetch")),
};
for (const [what, answer] of Object.entries(noProof)) {
  test(`no proof, no forms: ${what}`, async () => {
    assert.deepEqual((await open({ answer })).state(), FAILED);
  });
}

test("an endless answer is given up after 64 bytes", async () => {
  let pieces = 0;
  let isCancelled = false;
  const endless = new ReadableStream({
    pull: (controller) => {
      pieces += 1;
      controller.enqueue(new TextEncoder().encode("a".repeat(40)));
    },
    cancel: () => { isCancelled = true; },
  });
  const answer = () => new Response(endless, { headers: { "Content-Type": PROOF_TYPE } });
  assert.deepEqual((await open({ answer })).state(), FAILED);
  assert.equal(isCancelled, true);
  assert.ok(pieces <= 4, `${pieces} pieces`);
});

test("silence ends with the time, and the forms stay off", async () => {
  const browser = await open({ answer: () => new Promise(() => {}) });
  assert.deepEqual(browser.state(), WAITING);
  browser.waits[0].end();
  await settle();
  assert.deepEqual(browser.state(), FAILED);
});

/** A calculation that waits at `step` until `goOn()`. */
const slowAt = (step) => {
  let goOn;
  const wait = new Promise((resolve) => { goOn = resolve; });
  const { subtle } = webcrypto;
  const parts = {
    importKey: (...values) => subtle.importKey(...values),
    verify: (...values) => subtle.verify(...values),
  };
  const real = parts[step];
  parts[step] = async (...values) => {
    await wait;
    return real(...values);
  };
  return { goOn, crypto: { getRandomValues: (bytes) => webcrypto.getRandomValues(bytes), subtle: parts } };
};

for (const step of ["importKey", "verify"]) {
  test(`a proof that is checked too late turns nothing on: ${step}`, async () => {
    const { goOn, crypto } = slowAt(step);
    const slow = await open({ crypto });
    assert.deepEqual(slow.state(), WAITING);
    slow.waits[0].end();
    await settle();
    assert.deepEqual(slow.state(), FAILED);
    goOn();
    await settle();
    assert.deepEqual(slow.state(), FAILED);
  });
}

test("a browser that cannot calculate the proof keeps the forms off", async () => {
  for (const part of ["crypto", "fetch", "AbortSignal"]) {
    assert.deepEqual((await open({ missing: [part] })).state(), FAILED, part);
  }
});

test("a page that the browser had kept is off again until a new proof", async () => {
  const browser = await open();
  browser.answer = () => new Promise(() => {});
  browser.show(false);
  assert.deepEqual(browser.state(), ON, "the first show of a page that was loaded");
  browser.show(true);
  assert.deepEqual(browser.state(), WAITING);
  await settle();
  assert.deepEqual(browser.state(), WAITING);
  assert.equal(browser.asked.length, 2);
});

test("a page that failed asks again when it comes back, and then says nothing more of it", async () => {
  const browser = await open({ answer: () => respond("") });
  browser.answer = valid;
  browser.show(true);
  assert.deepEqual(browser.state(), WAITING);
  await settle();
  assert.deepEqual(browser.state(), ON);
});

test("a proof for an older question turns nothing on", async () => {
  let giveOld;
  const answer = (number) => new Promise((resolve) => { giveOld = () => resolve(valid(number)); });
  const browser = await open({ answer });
  browser.answer = () => respond("");
  browser.show(true);
  await settle();
  assert.deepEqual(browser.state(), FAILED);
  giveOld();
  await settle();
  assert.deepEqual(browser.state(), FAILED);
});

test("a form is sent once, and only after a new proof", async () => {
  const browser = await open();
  let give;
  browser.answer = (number) => new Promise((resolve) => { give = () => resolve(valid(number)); });
  assert.equal(browser.send(), false, "the browser does not send it by itself");
  await settle();
  assert.deepEqual([browser.state(), browser.sent], [WAITING, []]);
  give();
  await settle();
  // A form whose fields are off would be sent empty.
  assert.deepEqual(browser.sent, [{ what: "a form", forms: "on", typed: "as typed" }]);
  const [first, second] = browser.asked.map(({ address }) => address);
  assert.equal(browser.asked.length, 2);
  assert.notEqual(first, second);
});

test("after a sending the forms are off, so a second click sends nothing", async () => {
  const browser = await open();
  browser.send();
  await settle();
  assert.deepEqual(browser.state(), WAITING);
  browser.show(true);
  await settle();
  assert.deepEqual(browser.state(), ON, "a page that comes back is checked anew");
});

for (const [what, answer] of Object.entries(noProof)) {
  test(`no proof before the sending, nothing sent: ${what}`, async () => {
    const browser = await open();
    browser.answer = answer;
    assert.equal(browser.send(), false);
    await settle();
    assert.deepEqual([browser.state(), browser.sent], [FAILED, []]);
  });
}

test("what was typed stays when nothing is sent", async () => {
  const browser = await open();
  browser.answer = () => respond("");
  browser.send();
  assert.equal(browser.field.value, "as typed", "while the question is open");
  await settle();
  assert.deepEqual([browser.state(), browser.field.value], [FAILED, "as typed"]);
});

test("each sending asks with a number of its own", async () => {
  const browser = await open();
  for (let sending = 0; sending < 3; sending += 1) {
    browser.send();
    await settle();
  }
  const addresses = new Set(browser.asked.map(({ address }) => address));
  assert.deepEqual([browser.sent.length, browser.asked.length, addresses.size], [3, 4, 4]);
});

// `submit()` raises no event, so a script that called it would pass the check by.
test("no other script of Meep's sends anything", () => {
  const folder = new URL("../src/", import.meta.url);
  const others = readdirSync(folder).filter((name) => name.endsWith(".js") && name !== "page_check.js");
  assert.ok(others.length > 0);
  for (const name of others) {
    const text = readFileSync(new URL(name, folder), "utf8").replace(/^\s*\/\/.*$/gm, "");
    assert.doesNotMatch(text, /submit|fetch|XMLHttpRequest|sendBeacon|location|WebSocket/, name);
  }
});

test("silence before the sending: nothing is sent", async () => {
  const browser = await open();
  browser.answer = () => new Promise(() => {});
  browser.send();
  browser.waits[1].end();
  await settle();
  assert.deepEqual([browser.state(), browser.sent], [FAILED, []]);
});

test("two sendings at once: one is sent", async () => {
  const browser = await open();
  browser.send("the first");
  browser.send("the second");
  await settle();
  assert.deepEqual(browser.sent.map(({ what }) => what), ["the second"]);
});

// T161, FR-002. Breaks: after a finished setup, Back goes on showing the setup; another program at Meep's old address
// is asked for a page; a page that was just loaded goes round in circles.
test("a page that can be out of date asks Meep again when it comes back, after the proof and not before", async () => {
  const browser = await open({ whenBack: "setup" });
  browser.show(false);
  await settle();
  assert.deepEqual(browser.wentTo, [], "a page that was just loaded stays");
  browser.show(true);
  assert.deepEqual(browser.wentTo, [], "no proof yet");
  await settle();
  assert.deepEqual(browser.wentTo, ["setup"]);

  browser.answer = () => respond("");
  browser.show(true);
  await settle();
  assert.deepEqual([browser.wentTo, browser.state()], [["setup"], FAILED]);
});

test("any other page that comes back stays", async () => {
  const browser = await open();
  browser.show(true);
  await settle();
  assert.deepEqual([browser.wentTo, browser.state()], [[], ON]);
});
