// What the script of the launch file's page does (spec 002 T138, T139; FR-052, FOUND-11, SEC-08;
// SHELL work order slice 8). Run: node --test crates/meep-web/tests/launch_page.test.mjs
//
// The script is taken out of `src/launch_page.html` and run against stand-ins for the parts of a
// browser that it uses: the document, the clock and its timers, `fetch`, `location` and `window`. The
// stand-ins follow the HTML and Fetch standards as far as the script needs them. They are no browser:
// that Chrome, Edge and Firefox behave this way is for the run in real browsers (SHELL S2 slice 11).
// The hashing, the text encoder, the streams and `Response` are Node's own.
//
// Tests only (owner, 2026-12-28): Node's own modules and no package; nothing here is part of Meep.
// All values are made up. The expected proof is calculated from `local-access.md`, "Start-up check".

import assert from "node:assert/strict";
import { createHmac, webcrypto } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";
// The CI job `page-script` runs this file alone, so it brings the tests of the other scripts along.
import "./page_check.test.mjs";
import "./print_button.test.mjs";
import "./shown_once.test.mjs";

const HOST = "127.1.2.3:4567";
const PATH = `/${"ab".repeat(32)}/`;
const TOKEN = "cd".repeat(32);
const KEY = "ef".repeat(32);
const LAUNCH = { host: HOST, path: PATH, token: TOKEN, proofKey: KEY };

const PROOF_TYPE = "text/plain; charset=utf-8";
/** How long the check may take (owner, 2026-12-28). */
const WAIT = 10_000;
/** When a page that is still there sends the token itself, and until when it may. */
const DIRECT_SEND_AFTER = 1_000;
const DIRECT_SEND_LIMIT = 2_000;
const LONG_AFTER = 600_000;

const page = readFileSync(new URL("../src/launch_page.html", import.meta.url), "utf8");
const script = page.match(/<script[^>]*>([\s\S]*?)<\/script>/)[1];

const proofFor = (number, { key = KEY, host = HOST } = {}) =>
  createHmac("sha256", Buffer.from(key, "hex"))
    .update(`meep-launch-proof-v1 ${host} ${number}`)
    .digest("hex");

const bytes = (text) => new TextEncoder().encode(text);
const escaped = (text) => text.replaceAll("&", "&amp;").replaceAll('"', "&quot;");
const unescaped = (text) => text.replaceAll("&quot;", '"').replaceAll("&amp;", "&");

/** Lets everything run that is ready to run, the hashing on other threads included. */
const settle = async () => {
  for (let turn = 0; turn < 20; turn += 1) {
    await webcrypto.subtle.digest("SHA-256", bytes("a turn"));
    await new Promise((resolve) => setImmediate(resolve));
  }
};

/**
 * A browser with the launch file open.
 * - `answer(browser, number, signal)` gives the response to the check.
 * - `replace(browser)` runs inside `location.replace`. The page it goes to opens at
 *   `finishNavigation`; a replace that returns "declined" goes nowhere and says nothing.
 * - `hashing(browser, step)` runs when `step`, "importKey" or "verify", has its result. The script gets
 *   the result once this has ended.
 * - `stopping(browser)` runs inside `window.stop`.
 * - `missing` names parts that this browser does not have, `submitThrows` makes each submit fail.
 */
class Browser {
  constructor({
    answer,
    replace = () => {},
    hashing = () => {},
    stopping = () => {},
    missing = [],
    submitThrows = false,
    launch = LAUNCH,
  }) {
    this.now = 0;
    this.timers = new Map();
    this.lastTimer = 0;
    this.isOpen = true;
    this.pending = null;
    this.asked = [];
    this.sent = [];
    this.replaced = [];
    this.blobs = new Map();
    this.submitThrows = submitThrows;
    this.timersFail = false;
    this.elements = {
      "launch-needs-javascript": { hidden: false },
      "launch-check-failed": { hidden: true },
    };
    const parts = this.parts({ answer, replace, hashing, stopping, launch });
    for (const name of missing) {
      parts[name] = undefined;
    }
    new Function(...Object.keys(parts), script)(...Object.values(parts));
  }

  parts({ answer, replace, hashing, stopping, launch }) {
    const attached = new Set();
    const document = {
      currentScript: launch && { dataset: launch },
      body: { append: (element) => attached.add(element) },
      getElementById: (id) => this.elements[id],
      createElement: (name) => (name === "form" ? this.form(attached) : new Input()),
    };
    return {
      document,
      window: {
        stop: () => {
          this.pending = null;
          stopping(this);
        },
      },
      location: {
        replace: (address) => {
          this.replaced.push(address);
          if (replace(this) !== "declined") {
            this.pending = address;
          }
        },
      },
      URL: {
        createObjectURL: (blob) => {
          const address = `blob:null/${this.blobs.size}`;
          this.blobs.set(address, blob);
          return address;
        },
      },
      Blob,
      fetch: async (address, options) => {
        this.asked.push({ address, ...options });
        const aborted = new Promise((_, reject) => {
          options.signal.addEventListener("abort", () => reject(new Error("aborted")));
        });
        aborted.catch(() => {});
        const number = options.body.slice("number=".length);
        return Promise.race([answer(this, number, options.signal), aborted]);
      },
      setTimeout: (run, wait) => {
        if (this.timersFail) {
          throw new Error("no timer");
        }
        this.lastTimer += 1;
        this.timers.set(this.lastTimer, { run, due: this.now + wait });
        return this.lastTimer;
      },
      clearTimeout: (timer) => this.timers.delete(timer),
      performance: { now: () => this.now },
      crypto: {
        getRandomValues: (values) => webcrypto.getRandomValues(values),
        subtle: {
          importKey: async (...values) => {
            const key = await webcrypto.subtle.importKey(...values);
            await hashing(this, "importKey");
            return key;
          },
          verify: async (...values) => {
            const isValid = await webcrypto.subtle.verify(...values);
            await hashing(this, "verify");
            return isValid;
          },
        },
      },
      AbortController,
    };
  }

  form(attached) {
    const form = {
      fields: [],
      append: (field) => form.fields.push(field),
      submit: () => {
        if (this.submitThrows) {
          throw new Error("no submit");
        }
        // By the standard, a form that is not in the document sends nothing and says nothing. The
        // worst case for the rest: a submit ends neither this page nor a page change that is on its
        // way, only `window.stop` does. What a browser really does is for slice 11.
        if (attached.has(form)) {
          this.send(form.method, form.action, form.fields);
        }
      },
      get outerHTML() {
        const fields = form.fields.map((field) => field.outerHTML).join("");
        return `<form method="${form.method}" action="${escaped(form.action)}">${fields}</form>`;
      },
    };
    return form;
  }

  send(method, address, fields) {
    const body = fields.map(({ name, value }) => `${name}=${value}`).join("&");
    this.sent.push({ method, address, body });
  }

  /** Time goes by, and each timer comes when it is due. */
  async advance(milliseconds) {
    const end = this.now + milliseconds;
    for (;;) {
      const next = [...this.timers].sort(([, a], [, b]) => a.due - b.due)[0];
      if (!next || next[1].due > end) {
        break;
      }
      this.now = Math.max(this.now, next[1].due);
      await this.fire(next[0]);
    }
    this.now = end;
    await settle();
  }

  /** The computer sleeps: the clock goes on, and the timers that are due come only afterwards. */
  async sleep(milliseconds) {
    this.now += milliseconds;
    await this.advance(0);
  }

  async fire(timer) {
    const { run } = this.timers.get(timer);
    this.timers.delete(timer);
    if (this.isOpen) {
      run();
    }
    await settle();
  }

  /** The page that `location.replace` goes to opens, unless something has stopped that. */
  async finishNavigation() {
    if (this.pending === null) {
      return;
    }
    const text = await this.blobs.get(this.pending).text();
    this.pending = null;
    this.isOpen = false;
    const [, method, action] = text.match(/<form method="([^"]*)" action="([^"]*)">/);
    const fields = [...text.matchAll(/<input type="hidden" name="([^"]*)" value="([^"]*)">/g)];
    const submit = () =>
      this.send(
        method,
        unescaped(action),
        fields.map(([, name, value]) => ({ name, value: unescaped(value) })),
      );
    new Function("document", text.match(/<script>(.*)<\/script>/)[1])({ forms: [{ submit }] });
    await settle();
  }

  shown() {
    return Object.keys(this.elements).filter((id) => !this.elements[id].hidden);
  }
}

/** A hidden field. By the standard its value is an attribute only once its type is "hidden". */
class Input {
  #value = "";
  #isAttribute = false;

  set value(value) {
    this.#value = value;
    this.#isAttribute = this.type === "hidden";
  }

  get value() {
    return this.#value;
  }

  get outerHTML() {
    const value = this.#isAttribute ? ` value="${escaped(this.#value)}"` : "";
    return `<input type="${this.type}" name="${this.name}"${value}>`;
  }
}

const respond = (body, { status = 200, type = PROOF_TYPE } = {}) =>
  new Response(typeof body === "string" ? bytes(body) : body, {
    status,
    headers: type === null ? {} : { "Content-Type": type },
  });

/** A body in pieces; it ends only when `ends` says so, and breaks off when the page gives up. */
const inPieces = (signal, pieces, { ends = true } = {}) =>
  new ReadableStream({
    start(controller) {
      signal.addEventListener("abort", () => {
        try {
          controller.error(new Error("aborted"));
        } catch {
          // It had ended.
        }
      });
      pieces.forEach((piece) => controller.enqueue(bytes(piece)));
      if (ends) {
        controller.close();
      }
    },
  });

const valid = (_, number) => respond(proofFor(number));

const open = async (options) => {
  const browser = new Browser({ answer: valid, ...options });
  await settle();
  return browser;
};

const TOKEN_ONCE = [{ method: "post", address: `http://${HOST}${PATH}`, body: `token=${TOKEN}` }];

const assertSentOnce = (browser) => {
  assert.deepEqual(browser.sent, TOKEN_ONCE);
  assert.deepEqual(browser.shown(), []);
};

/** The warning alone is on the page, and nothing was sent; nor is it, whatever happens later. */
const assertWarnedAndNothingSent = async (browser) => {
  assert.deepEqual(browser.shown(), ["launch-check-failed"]);
  await browser.finishNavigation();
  await browser.advance(LONG_AFTER);
  assert.deepEqual(browser.sent, []);
  assert.deepEqual(browser.shown(), ["launch-check-failed"]);
};

/** The same, and the token did not even get as far as the second page. */
const assertGivenUp = async (browser) => {
  await assertWarnedAndNothingSent(browser);
  assert.equal(browser.blobs.size, 0);
  assert.deepEqual(browser.replaced, []);
  assert.equal(JSON.stringify(browser.asked).includes(TOKEN), false);
};

// The check.

test("the check is one POST of a fresh number, without credentials, redirects, token or key", async () => {
  const numbers = new Set();
  for (let launch = 0; launch < 2; launch += 1) {
    const { asked } = await open();
    assert.equal(asked.length, 1);
    const [{ body, signal, ...rest }] = asked;
    assert.match(body, /^number=[0-9a-f]{32}$/);
    assert.ok(signal);
    assert.deepEqual(rest, {
      address: `http://${HOST}${PATH}`,
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded" },
      credentials: "omit",
      redirect: "error",
      cache: "no-store",
      referrerPolicy: "no-referrer",
    });
    numbers.add(body);
  }
  assert.equal(numbers.size, 2);
});

test("while the check runs the page shows nothing and sends nothing", async () => {
  const browser = await open({ answer: () => new Promise(() => {}) });
  await browser.advance(WAIT - 1);
  assert.deepEqual(browser.shown(), []);
  assert.deepEqual([browser.sent, browser.replaced], [[], []]);
});

const VALID_ANSWERS = {
  "in one piece": valid,
  "in several pieces": (_, number, signal) => {
    const proof = proofFor(number);
    return respond(inPieces(signal, [proof.slice(0, 1), "", proof.slice(1, 40), proof.slice(40)]));
  },
  "in the last moment": (browser, number) => {
    browser.now = WAIT - 1;
    return valid(browser, number);
  },
};
for (const [name, answer] of Object.entries(VALID_ANSWERS)) {
  test(`a valid proof ${name} sends the token once`, async () => {
    const browser = await open({ answer });
    await browser.finishNavigation();
    await browser.advance(LONG_AFTER);
    assertSentOnce(browser);
  });
}

const withProof = (change, options) => (_, number) => respond(change(proofFor(number)), options);
const same = (proof) => proof;
const FALSE_ANSWERS = {
  "a proof with one digit changed": withProof((p) => (p[0] === "0" ? "1" : "0") + p.slice(1)),
  "the proof for another number": () => respond(proofFor("0".repeat(32))),
  "a proof under another key": (_, number) => respond(proofFor(number, { key: "00".repeat(32) })),
  "a proof for another port": (_, number) => respond(proofFor(number, { host: "127.1.2.3:4568" })),
  "a page": () => respond("<html>hello</html>"),
  "an empty body": () => respond(""),
  "capital digits": withProof((p) => `${p.slice(1)}A`),
  "one digit less": withProof((p) => p.slice(1)),
  "one digit more": withProof((p) => `${p}0`),
  "a line end after it": withProof((p) => `${p}\n`),
  "a space before it": withProof((p) => ` ${p}`),
  "a byte order mark before it": withProof((p) => `\uFEFF${p}`),
  "a byte order mark within the 64 bytes": withProof((p) => `\uFEFF${p.slice(3)}`),
  "half a character after it": withProof((p) => new Uint8Array([...bytes(p), 0xc3])),
  "a digit of another script": withProof((p) => `\u0660${p.slice(2)}`),
  "status 206": withProof(same, { status: 206 }),
  "status 403": withProof(same, { status: 403 }),
  "status 500": withProof(same, { status: 500 }),
  "no media type": withProof(same, { type: null }),
  "the media type of a page": withProof(same, { type: "text/html; charset=utf-8" }),
  "the media type without its charset": withProof(same, { type: "text/plain" }),
  "two media types": withProof(same, { type: `${PROOF_TYPE}, text/html` }),
  "no connection, or a redirect": () => Promise.reject(new TypeError("Failed to fetch")),
};
for (const [name, answer] of Object.entries(FALSE_ANSWERS)) {
  test(`no proof, no token: ${name}`, async () => assertGivenUp(await open({ answer })));
}

const HANGING_ANSWERS = {
  "no answer": () => new Promise(() => {}),
  "an answer that stops after one digit": (_, _number, signal) =>
    respond(inPieces(signal, ["0"], { ends: false })),
  "a proof whose end never comes": (_, number, signal) =>
    respond(inPieces(signal, [proofFor(number)], { ends: false })),
};
for (const [name, answer] of Object.entries(HANGING_ANSWERS)) {
  test(`given up after 10 seconds: ${name}`, async () => {
    const browser = await open({ answer });
    await browser.advance(WAIT - 1);
    assert.deepEqual(browser.shown(), []);
    await browser.advance(1);
    await assertGivenUp(browser);
  });
}

test("an answer that never ends is given up at once", async () => {
  let pieces = 0;
  const answer = () =>
    respond(new ReadableStream({
      pull(controller) {
        pieces += 1;
        controller.enqueue(bytes("0123456789abcdef"));
      },
    }));
  await assertGivenUp(await open({ answer }));
  assert.ok(pieces < 10, `${pieces} pieces read`);
});

test("a proof that is read too late is none, also when no timer came", async () => {
  const answer = (browser, number) =>
    respond(new ReadableStream({
      pull(controller) {
        browser.now = WAIT;
        controller.enqueue(bytes(proofFor(number)));
        controller.close();
      },
    }));
  await assertGivenUp(await open({ answer }));
});

test("a proof that is compared too late is none", async () => {
  const hashing = (browser, step) => {
    if (step === "verify") {
      browser.now = WAIT;
    }
  };
  await assertGivenUp(await open({ hashing }));
});

for (const hanging of ["importKey", "verify"]) {
  for (const end of ["resolve", "reject"]) {
    test(`given up after 10 seconds: ${hanging} hangs, and later ends with ${end}`, async () => {
      const later = Promise.withResolvers();
      const hashing = (_, step) => (step === hanging ? later.promise : undefined);
      const browser = await open({ hashing });
      await browser.advance(WAIT - 1);
      assert.deepEqual(browser.shown(), []);
      await browser.advance(1);
      assert.deepEqual(browser.shown(), ["launch-check-failed"]);
      later[end]();
      await settle();
      await assertGivenUp(browser);
    });
  }
}

const FAILING_SETUPS = {
  "no AbortController": { missing: ["AbortController"] },
  "no clock": { missing: ["performance"] },
  "no timers": { missing: ["setTimeout"] },
  "no crypto": { missing: ["crypto"] },
  "no fetch": { missing: ["fetch"] },
  "no values of the launch": { launch: null },
};
for (const [name, options] of Object.entries(FAILING_SETUPS)) {
  test(`a set-up that fails shows the warning: ${name}`, async () =>
    assertGivenUp(await open(options)));
}

// Sending the token: the page takes itself out of the browser's history (owner, 2026-12-28).

test("replace accepted: a second page sends the token, and the launch file does not", async () => {
  const browser = await open();
  assert.equal(browser.replaced.length, 1);
  assert.deepEqual(browser.sent, []);
  const second = browser.blobs.get(browser.replaced[0]);
  assert.equal(second.type, "text/html");
  assert.equal(
    await second.text(),
    `<!doctype html><title>Meep</title><form method="post" action="http://${HOST}${PATH}">` +
      `<input type="hidden" name="token" value="${TOKEN}"></form>` +
      "<script>document.forms[0].submit();</script>",
  );
  await browser.finishNavigation();
  await browser.advance(LONG_AFTER);
  assertSentOnce(browser);
  assert.equal(browser.replaced.length, 1);
});

test("the values stand escaped in the second page", async () => {
  const token = '"><script>1</script>&amp;';
  const browser = await open({ launch: { ...LAUNCH, token } });
  const text = await browser.blobs.get(browser.replaced[0]).text();
  assert.ok(text.includes(`value="${escaped(token)}"`));
  assert.equal(text.includes(token), false);
});

test("replace declined: the page sends the token itself, once, after one second", async () => {
  const browser = await open({ replace: () => "declined" });
  await browser.advance(DIRECT_SEND_AFTER - 1);
  assert.deepEqual([browser.sent, browser.shown()], [[], []]);
  await browser.advance(1);
  assertSentOnce(browser);
  await browser.finishNavigation();
  await browser.advance(LONG_AFTER);
  assertSentOnce(browser);
});

test("replace throws: the warning, and nothing is sent, then or later", async () => {
  const browser = await open({
    replace: () => {
      throw new Error("no replace");
    },
  });
  assert.equal(browser.timers.size, 0);
  await assertWarnedAndNothingSent(browser);
});

test("replace under way and then a failure: the warning, and the replace is stopped", async () => {
  const browser = await open({
    replace: (slow) => {
      slow.timersFail = true;
    },
  });
  assert.equal(browser.replaced.length, 1);
  await assertWarnedAndNothingSent(browser);
});

test("replace slow: the token is sent once, not by both pages", async () => {
  const browser = await open();
  await browser.advance(DIRECT_SEND_AFTER);
  assertSentOnce(browser);
  await browser.finishNavigation();
  await browser.advance(LONG_AFTER);
  assertSentOnce(browser);
});

test("a sleep up to the limit still sends once", async () => {
  const browser = await open({ replace: () => "declined" });
  await browser.sleep(DIRECT_SEND_LIMIT);
  assertSentOnce(browser);
});

for (const replace of ["declined", "slow"]) {
  test(`a sleep past the limit, replace ${replace}: the warning, and nothing is sent`, async () => {
    const browser = await open({ replace: () => replace });
    await browser.sleep(DIRECT_SEND_LIMIT + 1);
    await assertWarnedAndNothingSent(browser);
  });
}

test("the time that replace itself takes counts", async () => {
  const browser = await open({
    replace: (slow) => {
      slow.now += DIRECT_SEND_LIMIT;
      return "declined";
    },
  });
  await browser.advance(DIRECT_SEND_AFTER);
  await assertWarnedAndNothingSent(browser);
});

test("the clock is read right at the submit: a stop that takes too long sends nothing", async () => {
  const stopping = (browser) => {
    browser.now = DIRECT_SEND_LIMIT + 1;
  };
  const browser = await open({ replace: () => "declined", stopping });
  await browser.advance(DIRECT_SEND_AFTER);
  await assertWarnedAndNothingSent(browser);
});

test("replace declined and no way to send: the warning, and nothing is sent", async () => {
  const browser = await open({ replace: () => "declined", submitThrows: true });
  await browser.advance(DIRECT_SEND_AFTER);
  await assertWarnedAndNothingSent(browser);
});
