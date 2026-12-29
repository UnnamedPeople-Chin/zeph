// Zero-dependency behavioral tests for bridge.js's drag-drop injector
// (the chunked __zephDropFeed protocol). Run: node src-tauri/resources/bridge.test.mjs
// Exits nonzero on failure. Same standalone pattern as settings-ui/comboToAccelerator.test.mjs.
//
// The harness stubs the minimal DOM surface bridge.js touches, evals the real
// script, then drives the feed exactly as window.rs does (begin/chunk/end/commit)
// and asserts which fake <input type=file> received which File objects.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const bridgeSrc = readFileSync(join(here, "bridge.js"), "utf8");

let failures = 0;
function assert(cond, msg) {
  if (cond) {
    console.log("  ok  " + msg);
  } else {
    failures++;
    console.error("FAIL  " + msg);
  }
}
const b64 = (s) => Buffer.from(s).toString("base64");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// Files are decoded in many small steps, so on a busy machine no fixed time is
// long enough. The assertion after it still fails when this gives up.
const until = async (done) => {
  for (const t0 = Date.now(); !done() && Date.now() - t0 < 5000; ) await sleep(5);
};

// --- minimal DOM stubs -------------------------------------------------------
class FakeFile {
  constructor(parts, name, opts) {
    this.name = name;
    this.type = (opts && opts.type) || "";
    let size = 0;
    for (const p of parts) size += p.length ?? 0;
    this.size = size;
    this.parts = parts;
  }
  bytes() {
    const out = Buffer.concat(this.parts.map((p) => Buffer.from(p)));
    return out;
  }
}
class FakeDataTransfer {
  constructor() {
    this._files = [];
    this.items = { add: (f) => this._files.push(f) };
  }
  get files() {
    return this._files.slice();
  }
}
class FakeMediaElement {
  constructor() {
    this.muted = false;
    this.loop = false;
    this.isConnected = false;
    this.plays = 0;
  }
  play() {
    this.plays++;
    return Promise.resolve();
  }
}
// WhatsApp's alert tones are `new Audio(...)`; chat media is created with
// document.createElement and is not tracked by bridge.js.
class FakeAudio extends FakeMediaElement {
  constructor(src) {
    super();
    this.src = src || "";
  }
}
class FakeInput {
  constructor(accept) {
    this.accept = accept;
    this.isConnected = true;
    this.files = [];
    this.batches = []; // one entry per change event: [FakeFile, ...]
  }
  dispatchEvent(ev) {
    if (ev.type === "change") {
      this.batches.push(this.files.slice());
      if (this.onchange) this.onchange();
    }
    return true;
  }
}

class FakeElement {
  constructor(tag) {
    this.tagName = String(tag).toUpperCase();
    this.children = [];
    this.parentNode = null;
    this.attrs = {};
    this.listeners = {};
    this._text = "";
    this.style = {};
    this.className = "";
    this.title = "";
  }
  get textContent() {
    return this._text || this.children.map((c) => c.textContent).join("");
  }
  set textContent(v) {
    this._text = String(v);
    if (v === "") this.children = [];
  }
  get isConnected() {
    let n = this;
    while (n.parentNode) n = n.parentNode;
    return n.isRoot === true;
  }
  get firstChild() {
    return this.children[0] || null;
  }
  setAttribute(k, v) {
    this.attrs[k] = String(v);
  }
  attachShadow() {
    const root = new FakeElement("#shadow-root");
    root.parentNode = this;
    this.shadow = root;
    return root;
  }
  appendChild(c) {
    c.parentNode = this;
    this.children.push(c);
    return c;
  }
  insertBefore(c, ref) {
    c.parentNode = this;
    const idx = this.children.indexOf(ref);
    if (idx >= 0) this.children.splice(idx, 0, c);
    else this.children.push(c);
    return c;
  }
  contains(node) {
    let cur = node;
    while (cur) {
      if (cur === this) return true;
      cur = cur.parentNode;
    }
    return false;
  }
  getAttribute(k) {
    return Object.prototype.hasOwnProperty.call(this.attrs, k) ? this.attrs[k] : null;
  }
  closest(sel) {
    let cur = this;
    while (cur) {
      if (sel.includes("[data-id]") && cur.attrs && "data-id" in cur.attrs) return cur;
      if (sel.includes('[role="row"]') && cur.attrs && cur.attrs.role === "row") return cur;
      if (sel.includes(".message-in") && /\bmessage-(?:in|out)\b/.test(cur.className || "")) return cur;
      if (sel.includes("button") && (cur.tagName === "BUTTON" || (cur.attrs && cur.attrs.role === "button"))) return cur;
      if (sel.includes("header") && (cur.tagName === "HEADER" || cur.tagName === "FOOTER")) return cur;
      if (sel.includes("quoted") && cur.attrs && (/quoted/i.test(cur.attrs["data-testid"] || "") || /quoted/i.test(cur.attrs["aria-label"] || ""))) return cur;
      if (sel.includes("ptt") && cur.attrs && cur.attrs["data-icon"] && /ptt|voice/i.test(cur.attrs["data-icon"])) return cur;
      cur = cur.parentNode;
    }
    return null;
  }
  querySelectorAll(sel) {
    const all = this.all();
    if (sel.includes('data-icon*="download"')) {
      return all.filter((e) => e.attrs && (
        /download/i.test(e.attrs["data-icon"] || "")
        || /download|unduh|baixar/i.test(e.attrs["aria-label"] || "")
        || /download|unduh|baixar/i.test(e.attrs.title || "")
      ));
    }
    if (sel.includes('data-icon*="forward"')) {
      return all.filter((e) => (e.attrs && (
        /forward/i.test(e.attrs["data-icon"] || "")
        || /forward|teruskan|encaminhar|reenviar/i.test(e.attrs["aria-label"] || "")
        || /forward|teruskan|encaminhar|reenviar/i.test(e.attrs.title || "")
      )) || (e.tagName === "TITLE" && e.parentNode && e.parentNode.tagName === "SVG"));
    }
    if (sel === "svg title") {
      return all.filter((e) => e.tagName === "TITLE" && e.parentNode && e.parentNode.tagName === "SVG");
    }
    if (sel === "[data-id]") {
      return all.filter((e) => e.attrs && "data-id" in e.attrs);
    }
    if (sel.includes(".message-in")) {
      return all.filter((e) => /\bmessage-(?:in|out)\b/.test(e.className || "") || (e.attrs && e.attrs.role === "row"));
    }
    if (sel.includes('[tabindex="0"]')) {
      return all.filter((e) => e.tagName === "BUTTON"
        || (e.attrs && (e.attrs.role === "button" || e.attrs.tabindex === "0" || /download|unduh|baixar/i.test(e.attrs.title || ""))));
    }
    if (sel === "div") {
      return all.filter((e) => e.tagName === "DIV");
    }
    return [];
  }
  querySelector(sel) {
    const all = this.all();
    if (sel.includes('data-icon*="download"')) {
      return all.find((e) => e.attrs && (
        /download/i.test(e.attrs["data-icon"] || "")
        || /download|unduh|baixar/i.test(e.attrs["aria-label"] || "")
        || /download|unduh|baixar/i.test(e.attrs.title || "")
      )) || null;
    }
    if (sel.includes('data-zeph="preview-btn-style"')) {
      return all.find((e) => e.attrs && e.attrs["data-zeph"] === "preview-btn-style") || null;
    }
    if (sel.includes('data-zeph="preview-btn"')) {
      return all.find((e) => e.attrs && e.attrs["data-zeph"] === "preview-btn") || null;
    }
    if (sel.includes("quoted")) {
      return all.find((e) => e.attrs && (/quoted/i.test(e.attrs["data-testid"] || "") || /quoted/i.test(e.attrs["aria-label"] || ""))) || null;
    }
    if (sel.includes("progressbar")) {
      return all.find((e) => e.tagName === "PROGRESS"
        || (e.attrs && (e.attrs.role === "progressbar" || /cancel|stop|^x$|^x-alt$/i.test(e.attrs["data-icon"] || "") || /cancel|batal|cancelar/i.test(e.attrs["aria-label"] || "") || /cancel|batal|cancelar/i.test(e.attrs.title || "")))) || null;
    }
    if (sel.includes("msg-time")) {
      return all.find((e) => e.attrs && (e.attrs["data-icon"] === "msg-time" || /pending/i.test(e.attrs["aria-label"] || ""))) || null;
    }
    if (sel.includes("ptt")) {
      return all.find((e) => e.tagName === "AUDIO" || (e.attrs && /ptt|voice/i.test(e.attrs["data-icon"] || ""))) || null;
    }
    return null;
  }
  removeAttribute(k) {
    delete this.attrs[k];
  }
  removeChild(c) {
    this.children = this.children.filter((x) => x !== c);
    c.parentNode = null;
    return c;
  }
  remove() {
    if (this.parentNode) this.parentNode.removeChild(this);
  }
  getBoundingClientRect() {
    return this._rect || { top: 0, bottom: 0, left: 0, right: 0, width: 0, height: 0 };
  }
  addEventListener(type, fn) {
    (this.listeners[type] ||= []).push(fn);
  }
  click() {
    for (const fn of this.listeners.click || []) {
      fn({ isTrusted: true, preventDefault() {}, stopPropagation() {} });
    }
  }
  // Every element below this one, depth-first.
  all() {
    return this.children.flatMap((c) => [c, ...c.all()]);
  }
}

// Static members are inherited, so null out fromBase64 explicitly: otherwise a
// modern host's native decoder would win over the injected atob.
class AtobOnlyUint8Array extends Uint8Array {}
AtobOnlyUint8Array.fromBase64 = undefined;

function makeHarness(options = {}) {
  const mediaInput = new FakeInput("image/*,video/mp4,video/3gpp,video/quicktime");
  const docInput = new FakeInput("*");
  const logs = [];
  const warns = [];
  const invocations = [];
  // Simulate WhatsApp's composer lifecycle: it opens right after an input change
  // and "the user sends" ~80ms later. This exercises injectBatch's real waits
  // (composer detected, then queue held until it closes) without long timeouts.
  const state = { composerUntil: 0 };
  const onChange = () => {
    state.composerUntil = Date.now() + 80;
  };
  mediaInput.onchange = onChange;
  docInput.onchange = onChange;
  // `lazyInputs` mimics current WhatsApp Web: the file inputs do not exist until the
  // attach menu's "Photos & videos" / "Document" entry is clicked, and the menu itself
  // renders `menuDelayMs` after the attach (+) button is clicked.
  const menu = { open: false, mounted: !options.lazyInputs, clicks: [] };
  const clickable = (name, onClick) => ({
    name,
    closest: () => null,
    click() {
      menu.clicks.push(name);
      onClick();
    },
  });
  const plusButton = clickable("plus", () => {
    setTimeout(() => (menu.open = true), options.menuDelayMs ?? 30);
  });
  const mediaItem = clickable("media item", () => (menu.mounted = true));
  const docItem = clickable("document item", () => (menu.mounted = true));
  // Something outside the menu the loose aria-label selector also matches.
  const profilePhoto = clickable("profile photo", () => {});
  const body = new FakeElement("body");
  body.isRoot = true;
  const head = new FakeElement("head");
  const document = {
    body,
    ...(options.head === false ? {} : { head }),
    getElementById(id) {
      const all = [...body.all(), ...(head ? head.all() : [])];
      return all.find((e) => e.id === id) || null;
    },
    createElement: (tag) => new FakeElement(tag),
    title: "WhatsApp",
    readyState: "complete",
    addEventListener() {},
    querySelectorAll(sel) {
      if (sel === 'input[type="file"]') return menu.mounted ? [mediaInput, docInput] : [];
      if (!options.lazyInputs) return [];
      if (sel === '[aria-label*="hoto"]') return menu.open ? [profilePhoto, mediaItem] : [profilePhoto];
      if (sel === '[data-icon="document"]' && menu.open) return [docItem];
      return [];
    },
    querySelector(sel) {
      if (sel === "title") return options.titleEl || null;
      if (sel === "#pane-side") return options.paneEl || null;
      if (options.lazyInputs) {
        if (sel === '[data-icon="plus"]') return plusButton;
        const first = this.querySelectorAll(sel)[0];
        if (first) return first;
      }
      if (sel.includes("media-caption-input-container")) {
        return Date.now() < state.composerUntil ? {} : null;
      }
      return null;
    },
  };
  const listeners = {};
  const window = {
    location: { origin: "https://web.whatsapp.com" },
    Notification: options.nativeNotification,
    ServiceWorkerRegistration: options.serviceWorkerRegistration,
    __ZEPH_WINDOWS__: !!options.windows,
    __ZEPH_NO_OVERLAY: !!options.noOverlay,
    __zephPreferNative: !!options.preferNative,
    __zephSound: options.sound !== false,
    Audio: FakeAudio,
    HTMLMediaElement: FakeMediaElement,
    addEventListener(type, fn) { (listeners[type] ||= []).push(fn); },
    __TAURI__: {
      core: {
        invoke(cmd, args) {
          invocations.push({ cmd, args });
          if (options.invokeRejects) {
            return Promise.reject(new Error("Command " + cmd + " not allowed by ACL"));
          }
          // `invokeResult(cmd, args)` or an `invokeResults` table lets a test
          // choose what a command returns.
          if (options.invokeResult) return Promise.resolve(options.invokeResult(cmd, args));
          return Promise.resolve(options.invokeResults && options.invokeResults[cmd]);
        },
      },
    },
  };
  const sandboxGlobals = {
    window,
    document,
    navigator: options.navigator || {},
    console: { log: (m) => logs.push(String(m)), warn: (m) => warns.push(String(m)), error() {} },
    File: FakeFile,
    DataTransfer: FakeDataTransfer,
    // bridge.js prefers Uint8Array.fromBase64 and only falls back to atob. Node
    // 22+ ships the static, which would silently bypass every atob injected
    // below (and hide the forced decode failures). Tests that want the fast path
    // pass their own constructor; everyone else gets one without the static.
    Uint8Array: options.Uint8Array || AtobOnlyUint8Array,
    Event: class {
      constructor(type) {
        this.type = type;
      }
    },
    MutationObserver: options.MutationObserver || class {
      observe() {}
    },
    atob: options.atob || ((s) => Buffer.from(s, "base64").toString("binary")),
    // unref'd, so bridge.js's 60s stream-GC timer cannot hold node open after the
    // last assertion. The timers still fire — the tests themselves await ref'd
    // sleeps, which keep the loop alive for as long as anything is being checked.
    setTimeout: (fn, ms) => {
      const t = setTimeout(fn, ms);
      if (t && typeof t.unref === "function") t.unref();
      return t;
    },
    clearTimeout,
    setInterval: options.setInterval || (() => 0),
  };
  // Evaluate bridge.js with our stubs shadowing the real globals.
  const params = Object.keys(sandboxGlobals);
  const fn = new Function(...params, `"use strict";\n${bridgeSrc}`);
  fn(...params.map((k) => sandboxGlobals[k]));
  return {
    window,
    listeners,
    document,
    head,
    mediaInput,
    docInput,
    menu,
    logs,
    warns,
    invocations,
    navigator: sandboxGlobals.navigator,
    Uint8Array: sandboxGlobals.Uint8Array,
    MediaElement: FakeMediaElement,
  };
}

// Drive the feed the way window.rs stream_drop does.
function feedFile(w, dropId, idx, name, type, content, { chunks = 1 } = {}) {
  const buf = Buffer.from(content);
  w.__zephDropFeed({ op: "begin", drop: dropId, file: idx, name, type, size: buf.length });
  const per = Math.max(1, Math.ceil(buf.length / chunks));
  for (let off = 0; off < buf.length || (buf.length === 0 && off === 0); off += per) {
    const slice = buf.subarray(off, Math.min(off + per, buf.length));
    w.__zephDropFeed({ op: "chunk", drop: dropId, file: idx, b64: slice.toString("base64") });
    if (buf.length === 0) break;
  }
  w.__zephDropFeed({ op: "end", drop: dropId, file: idx });
}

// --- tests -------------------------------------------------------------------
async function testMixedDropLosesNothing() {
  console.log("mixed drop routes everything as documents (no silent loss)");
  const { window: w, mediaInput, docInput } = makeHarness();
  feedFile(w, 1, 0, "photo.jpg", "image/jpeg", "jpegbytes");
  feedFile(w, 1, 1, "report.pdf", "application/pdf", "pdfbytes");
  const ack = w.__zephDropFeed({ op: "commit", drop: 1, files: 2 });
  assert(ack === "QUEUED:2", `commit acks both files (got ${ack})`);
  await until(() => docInput.batches.length);
  assert(mediaInput.batches.length === 0, "media input untouched for a mixed drop");
  assert(docInput.batches.length === 1, "document input received one batch");
  const names = (docInput.batches[0] || []).map((f) => f.name).sort();
  assert(
    JSON.stringify(names) === JSON.stringify(["photo.jpg", "report.pdf"]),
    `both files attached (got ${names})`
  );
}

async function testPureMediaGoesToMediaInput() {
  console.log("pure media drop routes to the Photos & Videos input");
  const { window: w, mediaInput, docInput } = makeHarness();
  feedFile(w, 2, 0, "clip.mp4", "video/mp4", "mp4bytes");
  w.__zephDropFeed({ op: "commit", drop: 2, files: 1 });
  await until(() => mediaInput.batches.length);
  assert(mediaInput.batches.length === 1, "media input received the video");
  assert(docInput.batches.length === 0, "document input untouched");
}

async function testDistinctSameNamedFilesBothAttach() {
  console.log("distinct files sharing a name + header prefix both attach");
  const { window: w, mediaInput } = makeHarness();
  const header = "A".repeat(64); // identical first 18+ bytes — old dedupe dropped one
  feedFile(w, 3, 0, "same.mp4", "video/mp4", header + "-first");
  feedFile(w, 3, 1, "same.mp4", "video/mp4", header + "-second");
  const ack = w.__zephDropFeed({ op: "commit", drop: 3, files: 2 });
  assert(ack === "QUEUED:2", `both distinct files queued (got ${ack})`);
  await until(() => mediaInput.batches.length);
  assert(
    mediaInput.batches.length === 1 && mediaInput.batches[0].length === 2,
    "one change event carrying both files"
  );
}

async function testChunkReassemblyByteExact() {
  console.log("multi-chunk payload reassembles byte-for-byte");
  const { window: w, mediaInput } = makeHarness();
  const content = Buffer.alloc(10_000);
  for (let i = 0; i < content.length; i++) content[i] = (i * 31 + 7) & 0xff;
  feedFile(w, 4, 0, "big.mp4", "video/mp4", content, { chunks: 7 });
  w.__zephDropFeed({ op: "commit", drop: 4, files: 1 });
  await until(() => mediaInput.batches.length);
  const file = mediaInput.batches[0] && mediaInput.batches[0][0];
  assert(!!file, "file arrived");
  assert(file && file.size === content.length, "size preserved across chunks");
  assert(file && file.bytes().equals(content), "bytes identical after reassembly");
}

function testHarnessIsolatesTheBase64Decoder() {
  console.log("the harness does not leak the host's Uint8Array.fromBase64 into tests");
  const { Uint8Array: U8 } = makeHarness();
  assert(U8 !== Uint8Array, "harness shadows the host constructor");
  assert(typeof U8.fromBase64 === "undefined", "default harness has no fromBase64 static");
}

async function testFromBase64FastPath() {
  console.log("modern WebViews use Uint8Array.fromBase64 without the atob fallback");
  let fastDecodes = 0;
  class FastUint8Array extends Uint8Array {}
  FastUint8Array.fromBase64 = (s) => {
    fastDecodes++;
    return Uint8Array.from(Buffer.from(s, "base64"));
  };
  const { window: w, mediaInput } = makeHarness({
    Uint8Array: FastUint8Array,
    atob: () => { throw new Error("atob fallback must not run"); },
  });
  const content = Buffer.from("native-fast-path");
  feedFile(w, 13, 0, "fast.mp4", "video/mp4", content, { chunks: 3 });
  const ack = w.__zephDropFeed({ op: "commit", drop: 13, files: 1 });
  assert(ack === "QUEUED:1", `fast-path stream queued (got ${ack})`);
  await until(() => mediaInput.batches.length);
  const file = mediaInput.batches[0]?.[0];
  assert(fastDecodes === 3, `fromBase64 decoded all three stanzas (got ${fastDecodes})`);
  assert(file?.bytes().equals(content), "fast-path bytes reassemble exactly");
}

async function testChunksDecodeBeforeCommit() {
  console.log("base64 stanzas decode incrementally before commit");
  let decodes = 0;
  const { window: w, mediaInput } = makeHarness({
    atob: (s) => {
      decodes++;
      return Buffer.from(s, "base64").toString("binary");
    },
  });
  feedFile(w, 11, 0, "streaming.mp4", "video/mp4", "twelve-bytes", { chunks: 3 });
  await until(() => decodes === 3);
  assert(decodes === 3, `all three stanzas decoded before commit (got ${decodes})`);
  assert(mediaInput.batches.length === 0, "decoding alone does not inject a file");
  const ack = w.__zephDropFeed({ op: "commit", drop: 11, files: 1 });
  assert(ack === "QUEUED:1", `decoded stream still validates at commit (got ${ack})`);
  await until(() => mediaInput.batches.length);
  assert(mediaInput.batches[0]?.[0]?.name === "streaming.mp4", "decoded file injects after commit");
}

async function testIncompleteFileSkippedAbortHonored() {
  console.log("incomplete/aborted streams never produce a corrupt File");
  const { window: w, mediaInput, docInput } = makeHarness();
  // File 0: declared 100 bytes but only 10 sent (Rust died mid-stream) — no end op.
  w.__zephDropFeed({ op: "begin", drop: 5, file: 0, name: "trunc.mp4", type: "video/mp4", size: 100 });
  w.__zephDropFeed({ op: "chunk", drop: 5, file: 0, b64: b64("tenbytes!!") });
  // File 1: explicitly aborted by the sender.
  feedFile(w, 5, 1, "aborted.pdf", "application/pdf", "partial");
  w.__zephDropFeed({ op: "abort", drop: 5, file: 1 });
  // File 2: healthy.
  feedFile(w, 5, 2, "good.pdf", "application/pdf", "gooddata");
  const ack = w.__zephDropFeed({ op: "commit", drop: 5, files: 3 });
  assert(ack === "QUEUED:1", `only the complete file is queued (got ${ack})`);
  await until(() => docInput.batches.length);
  const all = [...mediaInput.batches.flat(), ...docInput.batches.flat()].map((f) => f.name);
  assert(JSON.stringify(all) === JSON.stringify(["good.pdf"]), `only good.pdf attached (got ${all})`);
}

async function testCommittedDropsInjectSequentially() {
  console.log("committed drops use one composer in queue order");
  const slowPart = b64("one");
  let delayed = false;
  const { window: w, mediaInput } = makeHarness({
    atob: (s) => {
      // Make the first stanza exceed the 12 ms pump budget while another stanza
      // remains, forcing its decode to yield. The second committed job then decodes
      // quickly; the composer queue must still preserve commit order.
      if (!delayed && s === slowPart) {
        delayed = true;
        const until = Date.now() + 20;
        while (Date.now() < until) {}
      }
      return Buffer.from(s, "base64").toString("binary");
    },
  });
  w.__zephDropFeed({ op: "begin", drop: 6, file: 0, name: "first.mp4", type: "video/mp4", size: 4 });
  w.__zephDropFeed({ op: "chunk", drop: 6, file: 0, parts: [slowPart, b64("!")] });
  w.__zephDropFeed({ op: "end", drop: 6, file: 0 });
  w.__zephDropFeed({ op: "commit", drop: 6, files: 1 });
  feedFile(w, 7, 0, "second.mp4", "video/mp4", "two");
  w.__zephDropFeed({ op: "commit", drop: 7, files: 1 });
  // First drop's composer stays "open" ~80ms; the queue must hold drop #7 until
  // it closes, then inject.
  await until(() => mediaInput.batches.length === 2);
  const seen = mediaInput.batches.map((b) => b.map((f) => f.name).join(","));
  assert(
    JSON.stringify(seen) === JSON.stringify(["first.mp4", "second.mp4"]),
    `both drops injected in order (got ${JSON.stringify(seen)})`
  );
}

async function testCommitWithoutDataAcksEmpty() {
  console.log("commit with no completed files acks EMPTY (Rust can toast)");
  const { window: w } = makeHarness();
  const ack = w.__zephDropFeed({ op: "commit", drop: 8, files: 0 });
  assert(ack === "EMPTY", `empty commit acks EMPTY (got ${ack})`);
}

async function testDecodeFailureBeforeCommitAcksErr() {
  console.log("a pre-commit decode failure is delegated to Rust exactly once");
  let failed = false;
  const { window: w, mediaInput, invocations } = makeHarness({
    atob: () => { failed = true; throw new Error("forced early decode failure"); },
  });
  feedFile(w, 12, 0, "broken-early.mp4", "video/mp4", "bytes");
  await until(() => failed);
  const ack = w.__zephDropFeed({ op: "commit", drop: 12, files: 1 });
  assert(ack === "ERR", `pre-commit failure acks ERR for Rust (got ${ack})`);
  assert(mediaInput.batches.length === 0, "failed decode is never injected");
  assert(
    !invocations.some((x) => x.cmd === "notify"),
    "JavaScript does not duplicate the Rust-side ERR notification"
  );
}

async function testDecodeFailureNotifies() {
  console.log("an asynchronous decode failure is visible to the user");
  const { window: w, mediaInput, invocations } = makeHarness({
    atob: () => { throw new Error("forced decode failure"); },
  });
  feedFile(w, 10, 0, "broken.mp4", "video/mp4", "bytes");
  const ack = w.__zephDropFeed({ op: "commit", drop: 10, files: 1 });
  assert(ack === "QUEUED:1", `valid stream is accepted into the queue (got ${ack})`);
  await until(() => invocations.some((x) => x.cmd === "notify"));
  assert(mediaInput.batches.length === 0, "failed decode is never injected");
  assert(
    invocations.some((x) => x.cmd === "notify" && /Não foi possível anexar/.test(x.args.body)),
    "native failure notification is sent"
  );
}

async function testMalformedMessagesAreRejected() {
  console.log("malformed feed messages are rejected without throwing");
  const { window: w } = makeHarness();
  assert(w.__zephDropFeed(null) === "BADMSG", "null message");
  assert(w.__zephDropFeed({ op: "chunk" }) === "BADMSG", "missing drop id");
  assert(
    w.__zephDropFeed({ op: "chunk", drop: 9, file: 0, b64: "AA==" }) === "NOFILE",
    "chunk before begin"
  );
  assert(w.__zephDropFeed({ op: "wat", drop: 9 }) === "BADOP", "unknown op");
}

async function testNotificationsReachTheNativeNotifyCommand() {
  console.log("page notifications (both APIs) reach the native notify command once");
  const { window: w, invocations } = makeHarness();
  new w.Notification("Alice", { body: "hello" });
  const notifies = invocations.filter((x) => x.cmd === "notify");
  assert(notifies.length === 1, "new Notification() forwards to notify");
  assert(
    notifies[0] && notifies[0].args.title === "Alice" && notifies[0].args.body === "hello",
    "title and body are forwarded"
  );
  // The same alert again within the burst window is a duplicate, not a second toast.
  new w.Notification("Alice", { body: "hello" });
  assert(invocations.filter((x) => x.cmd === "notify").length === 1, "burst duplicate suppressed");
  assert(w.Notification.permission === "granted", "Notification.permission reads granted");
}

async function testNotificationPictureIsForwardedAsPng() {
  console.log("the sender's picture goes to notify as a small PNG, or the toast goes without it");
  const { window: w, document: d, invocations } = makeHarness();
  const fetched = [];
  const drawn = [];
  w.fetch = (url, opts) => {
    fetched.push({ url, opts });
    return Promise.resolve({ ok: true, blob: () => Promise.resolve({ type: "image/webp" }) });
  };
  w.createImageBitmap = () => Promise.resolve({ width: 200, height: 100, close() {} });
  d.createElement = (tag) =>
    tag === "canvas"
      ? {
          getContext: () => ({ drawImage: (...a) => drawn.push(a) }),
          toDataURL: (type) => "data:" + type + ";base64,iVBORw0KGgo=",
        }
      : new FakeElement(tag);
  new w.Notification("Bob", { body: "hi", icon: "blob:https://web.whatsapp.com/1234" });
  await sleep(10);
  const sent = invocations.filter((x) => x.cmd === "notify");
  assert(sent.length === 1 && sent[0].args.icon === "iVBORw0KGgo=", "base64 PNG forwarded as icon");
  assert(sent[0] && sent[0].args.title === "Bob" && sent[0].args.body === "hi", "title and body unchanged");
  assert(fetched[0] && fetched[0].opts.credentials === "omit", "fetched without credentials");
  // A 200x100 picture is cropped to its centre square and scaled to 96px.
  assert(drawn[0] && drawn[0].slice(1).join() === "50,0,100,100,0,0,96,96", "centre square, 96px");
  const logged = invocations.filter((x) => x.cmd === "dlog").map((x) => x.args.msg);
  assert(logged.includes("notif path: icon blob ok"), "outcome logged by scheme only");
  assert(!logged.some((m) => m.includes("1234")), "the picture's URL is never logged");

  // Unloadable: the toast still goes out, just without a picture.
  w.fetch = () => Promise.reject(new Error("blocked"));
  new w.Notification("Carol", { body: "yo", icon: "https://pps.whatsapp.net/v/x.jpg" });
  await sleep(10);
  const carol = invocations.filter((x) => x.cmd === "notify" && x.args.title === "Carol");
  assert(carol.length === 1 && !("icon" in carol[0].args), "notify without icon when it can't load");

  // Anything but blob:, data: or https: is not fetched at all.
  const before = fetched.length;
  new w.Notification("Dan", { body: "x", icon: "file:///etc/passwd" });
  assert(
    invocations.some((x) => x.cmd === "notify" && x.args.title === "Dan" && !("icon" in x.args)),
    "other schemes: sent at once, no picture"
  );
  assert(fetched.length === before, "other schemes are not fetched");
}

async function testPermissionsApiAgreesNotificationsAreGranted() {
  console.log("navigator.permissions reports notifications granted, passes others through");
  const asked = [];
  const navigator = {
    permissions: {
      query(desc) {
        asked.push(desc.name);
        return Promise.resolve({ name: desc.name, state: "prompt" });
      },
    },
  };
  makeHarness({ navigator });
  const n = await navigator.permissions.query({ name: "notifications" });
  assert(n.state === "granted", `notifications state is granted (got ${n.state})`);
  assert(asked.length === 0, "the engine is not asked about notifications");
  const mic = await navigator.permissions.query({ name: "microphone" });
  assert(mic.state === "prompt" && asked[0] === "microphone", "other permissions reach the engine");
}

async function testRefusedCommandsWarnOnceAndNeverThrow() {
  console.log("a refused command is swallowed but leaves one console warning");
  const { window: w, warns } = makeHarness({ invokeRejects: true });
  new w.Notification("A", { body: "1" });
  new w.Notification("B", { body: "2" });
  await sleep(10);
  const notifyWarns = warns.filter((m) => m.includes("notify was refused"));
  assert(notifyWarns.length === 1, `one warning for notify (got ${notifyWarns.length})`);
}

async function testChromeShimsOnlyForAChromeUserAgent() {
  console.log("Chrome client hints only when the UA claims Chrome (Safari on macOS stays Safari)");
  const chromeNav = {
    userAgent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36",
  };
  const chrome = makeHarness({ navigator: chromeNav });
  assert(chromeNav.userAgentData && chromeNav.userAgentData.platform === "Linux", "Chrome UA gets userAgentData");
  assert(!!chrome.window.chrome, "Chrome UA gets window.chrome");
  const safariNav = {
    userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
  };
  const safari = makeHarness({ navigator: safariNav });
  assert(safariNav.userAgentData === undefined, "Safari UA gets no userAgentData");
  assert(safari.window.chrome === undefined, "Safari UA gets no window.chrome");
}

function toastsIn(document) {
  const host = document.body.children.find((c) => c.attrs["data-zeph"] === "downloads");
  if (!host) return [];
  return host.shadow.all().filter((e) => /\btoast\b/.test(e.className));
}
const buttonsOf = (toast) => toast.all().filter((e) => e.tagName === "BUTTON");

async function testDownloadToastOffersOpenAndShowInFolder() {
  console.log("a finished download shows a toast whose buttons send only its id");
  const { window: w, document, invocations } = makeHarness();
  const name = '<img src=x onerror="alert(1)">.pdf';
  assert(w.__zephDownloadDone({ ok: true, id: 4, name, canOpen: true, canPreview: true }) === true, "toast shown");
  const [toast] = toastsIn(document);
  assert(!!toast, "one toast in the page");
  const texts = toast.all().map((e) => e.textContent);
  assert(texts.includes("Download concluído") && texts.includes(name), "title and file name, as plain text");
  const labels = buttonsOf(toast).map((b) => b.textContent);
  assert(labels.includes("Visualizar") && labels.includes("Abrir") && labels.includes("Mostrar na pasta"), `buttons: ${labels}`);
  buttonsOf(toast).find((b) => b.textContent === "Visualizar").click();
  const previewCall = invocations.find((x) => x.cmd === "preview_download");
  assert(previewCall && previewCall.args.id === 4 && Object.keys(previewCall.args).length === 1, "Preview sends just the id");
  assert(toastsIn(document).length === 0, "the toast closes after choosing Preview");
  w.__zephDownloadDone({ ok: true, id: 4, name, canOpen: true, canPreview: true });
  const [toast2] = toastsIn(document);
  buttonsOf(toast2).find((b) => b.textContent === "Abrir").click();
  const call = invocations.find((x) => x.cmd === "open_download");
  assert(call && call.args.id === 4 && Object.keys(call.args).length === 1, "Open sends just the id");
  assert(toastsIn(document).length === 0, "the toast closes after a choice");
}

async function testDownloadSaveFailedToast() {
  console.log("a staged download that fails to move shows a folder-save error toast");
  const { window: w, document } = makeHarness();
  assert(w.__zephDownloadDone({ ok: false, saveFailed: true }) === true, "saveFailed toast shown");
  const [toast] = toastsIn(document);
  assert(!!toast && /\bfailed\b/.test(toast.className), "failed toast class");
  assert(toast.getAttribute("role") === "alert", "failed toast uses alert role");
  const texts = toast.all().map((e) => e.textContent);
  assert(texts.includes("Falha no download"), "failure heading");
  assert(
    texts.includes("Não foi possível salvar na pasta escolhida. Tente outra pasta, como Downloads."),
    "save-folder failure text"
  );
  const labels = buttonsOf(toast).map((b) => b.textContent);
  assert(!labels.includes("Visualizar") && !labels.includes("Abrir") && !labels.includes("Mostrar na pasta"), "no action buttons on save failure");
}

async function testDocumentCardQuickPeekMountsAndArmsBeforeClick() {
  console.log("document cards get a Quick-Peek eye button that arms preview before clicking download");
  const h = makeHarness();
  const main = new FakeElement("div");
  main.id = "main";
  h.document.body.appendChild(main);

  // Valid document message row
  const docRow = new FakeElement("div");
  docRow.setAttribute("data-id", "false_123_abc");
  const card = new FakeElement("div");
  const title = new FakeElement("span");
  title.textContent = "Format Surat Cuti (1).docx";
  let dlClicks = 0;
  const dlBtn = new FakeElement("button");
  dlBtn.addEventListener("click", () => { dlClicks++; });
  const dlIcon = new FakeElement("span");
  dlIcon.setAttribute("data-icon", "audio-download");
  dlBtn.appendChild(dlIcon);
  card.appendChild(title);
  card.appendChild(dlBtn);
  docRow.appendChild(card);

  // Voice note row (must be skipped)
  const pttRow = new FakeElement("div");
  pttRow.setAttribute("data-id", "false_123_ptt");
  const pttIcon = new FakeElement("span");
  pttIcon.setAttribute("data-icon", "ptt-mic");
  const pttDlBtn = new FakeElement("button");
  const pttDlIcon = new FakeElement("span");
  pttDlIcon.setAttribute("data-icon", "audio-download");
  pttDlBtn.appendChild(pttDlIcon);
  pttRow.appendChild(pttIcon);
  pttRow.appendChild(pttDlBtn);

  main.appendChild(docRow);
  main.appendChild(pttRow);

  h.window.__zephScanPreviewButtons();
  const docPeek = card.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  const pttPeek = pttRow.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!docPeek, "Quick-Peek button inserted on document card");
  assert(!pttPeek, "Voice note rows never get a Quick-Peek button");

  docPeek.click();
  await sleep(10);
  const armCalls = h.invocations.filter((c) => c.cmd === "arm_preview_next");
  assert(armCalls.length === 1 && dlClicks === 1, "Clicking Quick-Peek arms preview once then triggers download");
}

async function testQuickPeekHandlesCachedOutgoingDivCardsAndSelfHeals() {
  console.log("Quick-Peek mounts on outgoing/cached/plain-div doc cards, skips negatives, and self-heals");
  const h = makeHarness();
  h.window.getComputedStyle = (el) => el._computedStyle || { position: "static", display: "block", flexDirection: "" };
  const main = new FakeElement("div");
  main.id = "main";
  h.document.body.appendChild(main);

  // 1) Outgoing PNG document card (no download icon, horizontal flex card)
  const outRow = new FakeElement("div");
  outRow.setAttribute("data-id", "true_123_outpng");
  const outCard = new FakeElement("div");
  outCard.setAttribute("role", "button");
  outCard._computedStyle = { position: "static", display: "flex", flexDirection: "row" };
  let outClicks = 0;
  outCard.addEventListener("click", () => { outClicks++; });
  const outName = new FakeElement("span");
  outName.textContent = "05 Fav Male Character 2.png";
  const outMeta = new FakeElement("span");
  outMeta.textContent = "PNG · 3 MB";
  outCard.appendChild(outName);
  outCard.appendChild(outMeta);
  outRow.appendChild(outCard);
  main.appendChild(outRow);

  // 2) Cached incoming DOCX card (no download icon, block card)
  const cachedRow = new FakeElement("div");
  cachedRow.setAttribute("data-id", "false_123_cacheddocx");
  const cachedCard = new FakeElement("div");
  cachedCard.setAttribute("role", "button");
  let cachedClicks = 0;
  cachedCard.addEventListener("click", () => { cachedClicks++; });
  const cachedName = new FakeElement("span");
  cachedName.textContent = "Format Surat Cuti (1).docx";
  const cachedMeta = new FakeElement("span");
  cachedMeta.textContent = "DOCX · 254 kB";
  cachedCard.appendChild(cachedName);
  cachedCard.appendChild(cachedMeta);
  cachedRow.appendChild(cachedCard);
  main.appendChild(cachedRow);

  // 3) Plain <div> document card (Pass C fallback, no button/tabindex/download icon)
  const divRow = new FakeElement("div");
  divRow.setAttribute("data-id", "false_123_plaindiv");
  const divOuter = new FakeElement("div");
  divOuter._computedStyle = { position: "static", display: "flex", flexDirection: "row" };
  const divIcon = new FakeElement("div");
  const divInner = new FakeElement("div");
  let divClicks = 0;
  divInner.addEventListener("click", () => { divClicks++; });
  const divName = new FakeElement("span");
  divName.textContent = "Laporan.pptx";
  const divMeta = new FakeElement("span");
  divMeta.textContent = "PPTX · 2 MB";
  divInner.appendChild(divName);
  divInner.appendChild(divMeta);
  divOuter.appendChild(divIcon);
  divOuter.appendChild(divInner);
  divRow.appendChild(divOuter);
  const divTime = new FakeElement("span");
  divTime.textContent = "12:41 am";
  divRow.appendChild(divTime);
  main.appendChild(divRow);

  // 4) Negative cases: PDF card, plain text mention, quoted doc reply, voice note
  const pdfRow = new FakeElement("div");
  pdfRow.setAttribute("data-id", "false_123_pdf");
  const pdfCard = new FakeElement("div");
  pdfCard.setAttribute("role", "button");
  pdfCard.setAttribute("title", "Download JADWAL.pdf");
  pdfCard.textContent = "JADWAL.pdf PDF · 450 kB";
  pdfRow.appendChild(pdfCard);
  main.appendChild(pdfRow);
  const textRow = new FakeElement("div");
  textRow.setAttribute("data-id", "false_123_text");
  const textDiv = new FakeElement("div");
  textDiv.textContent = "Tolong cek Format Surat Cuti.docx ya";
  textRow.appendChild(textDiv);
  main.appendChild(textRow);

  const quoteRow = new FakeElement("div");
  quoteRow.setAttribute("data-id", "false_123_quote");
  const quoteWrap = new FakeElement("div");
  quoteWrap.setAttribute("data-testid", "quoted-message");
  const quoteBtn = new FakeElement("div");
  quoteBtn.setAttribute("role", "button");
  quoteBtn.textContent = "Quoted.docx DOCX · 50 kB";
  quoteWrap.appendChild(quoteBtn);
  const replyText = new FakeElement("div");
  replyText.textContent = "Sip";
  quoteRow.appendChild(quoteWrap);
  quoteRow.appendChild(replyText);
  main.appendChild(quoteRow);

  const pttRow = new FakeElement("div");
  pttRow.setAttribute("data-id", "false_123_ptt2");
  const pttIcon = new FakeElement("span");
  pttIcon.setAttribute("data-icon", "ptt-mic");
  const pttBtn = new FakeElement("button");
  pttBtn.textContent = "Audio.ogg OGG · 40 kB";
  pttRow.appendChild(pttIcon);
  pttRow.appendChild(pttBtn);
  main.appendChild(pttRow);

  h.window.__zephScanPreviewButtons();

  const outPeek = outCard.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  const cachedPeek = cachedCard.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  const divPeek = divOuter.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(outPeek && outPeek.getAttribute("data-pos") === "card-flex-out", "outgoing PNG card gets card-flex-out Quick-Peek button");
  assert(cachedPeek && cachedPeek.getAttribute("data-pos") === "card-abs" && cachedCard.style.position === "relative", "cached DOCX card gets card-abs Quick-Peek button");
  assert(divPeek && divPeek.getAttribute("data-pos") === "card-flex", "plain div fallback promotes card container and mounts Quick-Peek button");
  assert(!pdfRow.querySelector('[data-zeph="preview-btn"]'), "PDF card never gets Quick-Peek button in chat");
  assert(!textRow.querySelector('[data-zeph="preview-btn"]'), "plain text mentioning .docx never gets Quick-Peek");
  assert(!quoteRow.querySelector('[data-zeph="preview-btn"]'), "quoted document reply never gets Quick-Peek");
  assert(!pttRow.querySelector('[data-zeph="preview-btn"]'), "voice note never gets Quick-Peek");
  assert(!!h.head.querySelector('[data-zeph="preview-btn-style"]'), "preview button stylesheet injected into document.head");

  outPeek.click();
  await sleep(10);
  h.window.__zephPreviewStarted();
  cachedPeek.click();
  await sleep(10);
  h.window.__zephPreviewStarted();
  divPeek.click();
  await sleep(10);
  h.window.__zephPreviewStarted();
  const armCalls = h.invocations.filter((c) => c.cmd === "arm_preview_next");
  assert(armCalls.length === 3 && outClicks === 1 && cachedClicks === 1 && divClicks === 1, "each Quick-Peek arms preview and triggers its target card");

  // 5) React re-render self-healing when the button is dropped from the card
  outCard.removeChild(outPeek);
  assert(!outRow.querySelector('[data-zeph="preview-btn"]'), "simulated React re-render removes button");
  h.window.__zephScanPreviewButtons();
  assert(!!outRow.querySelector('[data-zeph="preview-btn"]'), "next scan re-mounts Quick-Peek after React re-render");
}

async function testQuickPeekPassAWholeCardPlacementAndOneClickFollowUp() {
  console.log("Pass A whole-card [title*=Download] mounts inside card and 1-click auto-follows up once");
  const observers = [];
  class Obs {
    constructor(cb) { this.cb = cb; }
    observe(target) { observers.push({ target, cb: this.cb }); }
    disconnect() { this.disconnected = true; }
  }
  const h = makeHarness({ MutationObserver: Obs });
  h.window.getComputedStyle = (el) => el._computedStyle || { position: "static", display: "block", flexDirection: "" };
  const main = new FakeElement("div");
  main.id = "main";
  h.document.body.appendChild(main);

  // Cached whole-card <div role="button" title="Download ..."> (matches Pass A directly on card)
  const cachedRow = new FakeElement("div");
  cachedRow.setAttribute("data-id", "false_99_cached");
  const cachedCard = new FakeElement("div");
  cachedCard.setAttribute("role", "button");
  cachedCard.setAttribute("title", 'Download "Format Surat Cuti (1).docx"');
  cachedCard._computedStyle = { position: "static", display: "flex", flexDirection: "row" };
  let cachedClicks = 0;
  cachedCard.addEventListener("click", () => {
    cachedClicks++;
    setTimeout(() => h.window.__zephPreviewStarted(), 5);
  });
  const cachedSpan = new FakeElement("span");
  cachedSpan.textContent = "Format Surat Cuti (1).docx";
  const cachedMeta = new FakeElement("span");
  cachedMeta.textContent = "DOCX · 254 kB";
  cachedCard.appendChild(cachedSpan);
  cachedCard.appendChild(cachedMeta);
  cachedRow.appendChild(cachedCard);
  main.appendChild(cachedRow);

  // Un-cached whole-card <div role="button" title="Download ..."> (click #1 fetches, click #2 triggers blob download)
  const uncachedRow = new FakeElement("div");
  uncachedRow.setAttribute("data-id", "false_99_uncached");
  const uncachedCard = new FakeElement("div");
  uncachedCard.setAttribute("role", "button");
  uncachedCard.setAttribute("title", 'Download "Surat Tugas.docx"');
  uncachedCard._computedStyle = { position: "static", display: "flex", flexDirection: "row" };
  const spinner = new FakeElement("div");
  spinner.setAttribute("role", "progressbar");
  let uncachedClicks = 0;
  uncachedCard.addEventListener("click", () => {
    uncachedClicks++;
    if (uncachedClicks === 1) {
      uncachedRow.appendChild(spinner);
      observers.filter((o) => o.target === uncachedRow).forEach((o) => o.cb([{ target: uncachedRow, addedNodes: [spinner], removedNodes: [] }]));
    } else if (uncachedClicks === 2) {
      setTimeout(() => h.window.__zephPreviewStarted(), 5);
    }
  });
  const uncachedSpan = new FakeElement("span");
  uncachedSpan.textContent = "Surat Tugas.docx";
  const uncachedMeta = new FakeElement("span");
  uncachedMeta.textContent = "DOCX · 180 kB";
  uncachedCard.appendChild(uncachedSpan);
  uncachedCard.appendChild(uncachedMeta);
  uncachedRow.appendChild(uncachedCard);
  main.appendChild(uncachedRow);

  h.window.__zephScanPreviewButtons();

  // Must mount INSIDE card.children, NEVER as a sibling outside in row.children!
  assert(cachedRow.children.length === 1, "Pass A whole-card never inserts Quick-Peek outside card");
  const cachedBtn = cachedCard.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  const uncachedBtn = uncachedCard.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!cachedBtn && cachedBtn.getAttribute("data-pos") === "card-flex", "Pass A whole-card mounts inside flex card");
  assert(!!uncachedBtn, "uncached whole-card mounts inside card");

  // 1) Cached document: 1 click starts preview immediately -> never retries
  cachedBtn.click();
  await sleep(420);
  const armsAfterCached = h.invocations.filter((c) => c.cmd === "arm_preview_next").length;
  assert(cachedClicks === 1 && armsAfterCached === 1, "cached card triggers once and never retries");

  // 2) Un-cached document: click #1 spawns spinner -> waits until spinner clears -> auto-clicks #2 once
  uncachedBtn.click();
  await sleep(360);
  assert(uncachedClicks === 1, "waits while WhatsApp download spinner is still active");
  uncachedRow.removeChild(spinner);
  observers.filter((o) => o.target === uncachedRow).forEach((o) => o.cb([{ target: uncachedRow, addedNodes: [], removedNodes: [spinner] }]));
  await sleep(400);
  const armsAfterUncached = h.invocations.filter((c) => c.cmd === "arm_preview_next").length;
  assert(uncachedClicks === 2 && armsAfterUncached === 3, "uncached card automatically re-arms and clicks once after caching finishes");
  await sleep(400);
  assert(uncachedClicks === 2, "never dispatches a third click");
}

async function testQuickPeekMountsUnderForwardButtonIncomingAndOutgoing() {
  console.log("Quick-Peek mounts cleanly underneath Forward button for incoming/outgoing and keeps dl fallback clearance");
  const h = makeHarness();
  h.window.getComputedStyle = (el) => el._computedStyle || { position: "static", display: "block", flexDirection: "", overflow: "visible", overflowY: "visible" };
  const main = new FakeElement("div");
  main.id = "main";
  h.document.body.appendChild(main);

  // 1) Incoming cached DOCX row with non-clickable "Forwarded" badge + real Forward button
  const inRow = new FakeElement("div");
  inRow.setAttribute("data-id", "false_77_indocx");
  const inBubble = new FakeElement("div");
  const fwdBadge = new FakeElement("span");
  fwdBadge.textContent = "Forwarded";
  const fwdBadgeIcon = new FakeElement("span");
  fwdBadgeIcon.setAttribute("data-icon", "forwarded");
  fwdBadge.appendChild(fwdBadgeIcon);
  inBubble.appendChild(fwdBadge);
  const inCard = new FakeElement("div");
  inCard.setAttribute("role", "button");
  let inClicks = 0;
  inCard.addEventListener("click", () => { inClicks++; });
  const inTitle = new FakeElement("span");
  inTitle.textContent = "Format Surat Cuti (1).docx";
  const inMeta = new FakeElement("span");
  inMeta.textContent = "DOCX · 254 kB";
  inCard.appendChild(inTitle);
  inCard.appendChild(inMeta);
  inBubble.appendChild(inCard);
  const inFwdHost = new FakeElement("div");
  inFwdHost._rect = { left: 400, right: 472, top: 200, bottom: 232, width: 72, height: 32 };
  const inFwdBtn = new FakeElement("button");
  inFwdBtn.setAttribute("aria-label", "Forward message");
  inFwdBtn._rect = { left: 402, right: 434, top: 200, bottom: 232, width: 32, height: 32 };
  const inFwdIcon = new FakeElement("span");
  inFwdIcon.setAttribute("data-icon", "forward-refreshed");
  inFwdBtn.appendChild(inFwdIcon);
  inFwdHost.appendChild(inFwdBtn);
  inRow.appendChild(inBubble);
  inRow.appendChild(inFwdHost);
  main.appendChild(inRow);

  // 2) Incoming un-cached PPTX row with BOTH download icon inside card AND Forward button
  const pptxRow = new FakeElement("div");
  pptxRow.setAttribute("data-id", "false_77_pptx");
  const pptxCard = new FakeElement("div");
  pptxCard.setAttribute("role", "button");
  pptxCard.setAttribute("title", 'Download "PPT Proker.pptx"');
  const pptxName = new FakeElement("span");
  pptxName.textContent = "PPT Proker.pptx";
  const pptxMeta = new FakeElement("span");
  pptxMeta.textContent = "PPTX · 1 MB";
  const pptxDlIcon = new FakeElement("span");
  pptxDlIcon.setAttribute("data-icon", "document-download");
  pptxCard.appendChild(pptxName);
  pptxCard.appendChild(pptxMeta);
  pptxCard.appendChild(pptxDlIcon);
  const pptxFwdHost = new FakeElement("div");
  pptxFwdHost._rect = { left: 400, right: 472, top: 320, bottom: 352, width: 72, height: 32 };
  const pptxFwdBtn = new FakeElement("button");
  pptxFwdBtn.setAttribute("data-icon", "forward-chat");
  pptxFwdBtn._rect = { left: 404, right: 434, top: 320, bottom: 352, width: 30, height: 32 };
  pptxFwdHost.appendChild(pptxFwdBtn);
  pptxRow.appendChild(pptxCard);
  pptxRow.appendChild(pptxFwdHost);
  main.appendChild(pptxRow);

  // 3) Outgoing PNG row with Forward button
  const outRow = new FakeElement("div");
  outRow.setAttribute("data-id", "true_77_outpng");
  const outFwdHost = new FakeElement("div");
  outFwdHost._rect = { left: 600, right: 672, top: 440, bottom: 472, width: 72, height: 32 };
  const outFwdBtn = new FakeElement("button");
  outFwdBtn.setAttribute("aria-label", "Teruskan pesan");
  outFwdBtn._rect = { left: 636, right: 668, top: 440, bottom: 472, width: 32, height: 32 };
  outFwdHost.appendChild(outFwdBtn);
  const outCard = new FakeElement("div");
  outCard.setAttribute("role", "button");
  const outName = new FakeElement("span");
  outName.textContent = "Poster.png";
  const outMeta = new FakeElement("span");
  outMeta.textContent = "PNG · 3 MB";
  outCard.appendChild(outName);
  outCard.appendChild(outMeta);
  outRow.appendChild(outFwdHost);
  outRow.appendChild(outCard);
  main.appendChild(outRow);

  // 4) Un-cached whole-card <button> WITHOUT Forward button -> fallback clearance card-abs-dl
  const noFwdRow = new FakeElement("div");
  noFwdRow.setAttribute("data-id", "false_77_nofwd");
  const noFwdWrap = new FakeElement("div");
  const noFwdBtnCard = new FakeElement("button");
  noFwdBtnCard.setAttribute("title", 'Download "Sheet.xlsx"');
  const noFwdName = new FakeElement("span");
  noFwdName.textContent = "Sheet.xlsx";
  const noFwdMeta = new FakeElement("span");
  noFwdMeta.textContent = "XLSX · 44 kB";
  const noFwdDlIcon = new FakeElement("span");
  noFwdDlIcon.setAttribute("data-icon", "document-download");
  noFwdBtnCard.appendChild(noFwdName);
  noFwdBtnCard.appendChild(noFwdMeta);
  noFwdBtnCard.appendChild(noFwdDlIcon);
  noFwdWrap.appendChild(noFwdBtnCard);
  noFwdRow.appendChild(noFwdWrap);
  main.appendChild(noFwdRow);

  h.window.__zephScanPreviewButtons();

  const inPeek = inFwdHost.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!inPeek && inPeek.getAttribute("data-pos") === "under-fwd-in", "incoming DOCX mounts under Forward button");
  assert(inPeek.style.top === "38px" && inPeek.style.insetInlineStart === "2px", `incoming under-fwd coordinates match Forward button (got top=${inPeek.style.top}, start=${inPeek.style.insetInlineStart})`);
  assert(!inBubble.querySelector('[data-zeph="preview-btn"]'), "non-clickable Forwarded badge inside bubble is ignored");

  const pptxPeek = pptxFwdHost.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!pptxPeek && pptxPeek.getAttribute("data-pos") === "under-fwd-in", "un-cached PPTX prefers under Forward instead of card download icon");
  assert(!pptxCard.querySelector('[data-zeph="preview-btn"]'), "nothing mounted over download icon inside PPTX card");

  const outPeek = outFwdHost.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!outPeek && outPeek.getAttribute("data-pos") === "under-fwd-out", "outgoing card mounts with under-fwd-out");
  assert(outPeek.style.top === "38px" && outPeek.style.insetInlineEnd === "4px", `outgoing under-fwd aligns to Forward end (got top=${outPeek.style.top}, end=${outPeek.style.insetInlineEnd})`);

  const fallbackPeek = noFwdWrap.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!fallbackPeek && fallbackPeek.getAttribute("data-pos") === "card-abs-dl", "button card with download icon and no Forward uses card-abs-dl clearance");

  inPeek.click();
  await sleep(10);
  h.window.__zephPreviewStarted();
  assert(inClicks === 1 && h.invocations.filter((c) => c.cmd === "arm_preview_next").length === 1, "clicking under-fwd eye arms preview and triggers DOCX card");
}

async function testDownloadToastShowsBatchExtractedCount() {
  console.log("batch ZIP extraction toast shows extracted count and Show in folder button");
  const { window: w, document, invocations } = makeHarness();
  assert(w.__zephDownloadDone({ ok: true, id: 12, name: "Surat BKI", canOpen: false, batchCount: 5 }) === true, "batch toast shown");
  const [toast] = toastsIn(document);
  const texts = toast.all().map((e) => e.textContent);
  assert(texts.includes("5 arquivos extraídos") && texts.includes("Surat BKI"), "extracted count and folder name rendered");
  const labels = buttonsOf(toast).map((b) => b.textContent);
  assert(!labels.includes("Abrir") && labels.includes("Mostrar na pasta"), "only Show in folder shown for batch extraction");
  buttonsOf(toast).find((b) => b.textContent === "Mostrar na pasta").click();
  const call = invocations.find((x) => x.cmd === "reveal_download");
  assert(call && call.args.id === 12, "Show in folder sends sample id");
}

function testDownloadToastStylesheetIsWellFormed() {
  console.log("the download toast stylesheet keeps every rule closed (issue #71)");
  const { window: w, document } = makeHarness();
  w.__zephDownloadDone({ ok: true, id: 1, name: "a.pdf", canOpen: true });
  const host = document.body.children.find((c) => c.attrs["data-zeph"] === "downloads");
  const style = host && host.shadow.all().find((e) => e.tagName === "STYLE");
  const css = style ? style.textContent : "";
  // Each selector must start at brace depth 0. A stray "}" or an unclosed rule
  // makes the CSS parser swallow the next rule, which is how the toast lost its
  // dark background in 0.6.11.
  let depth = 0, ok = true;
  for (const ch of css) {
    if (ch === "{") depth++;
    else if (ch === "}") { depth--; if (depth < 0) ok = false; }
  }
  assert(ok && depth === 0, "braces balance");
  for (const sel of [".toast{", ".text{", ".title{", "button{"]) {
    const at = css.indexOf(sel);
    assert(at >= 0, `${sel} present`);
    let d = 0;
    for (const ch of css.slice(0, at)) { if (ch === "{") d++; else if (ch === "}") d--; }
    assert(d === 0, `${sel} is a top-level rule`);
  }
  // Each top-level rule body must be declarations only (no stray selector text
  // after a closing brace inside the same rule).
  assert(/\.stack\{[^{}]*font:14px[^{}]*\}/.test(css), ".stack keeps its font and width declarations");
}

async function testRiskyDownloadsAndFailures() {
  console.log("programs only offer Show in folder; failures say so");
  const { window: w, document, invocations } = makeHarness();
  w.__zephDownloadDone({ ok: true, id: 9, name: "setup.exe", canOpen: false });
  const [toast] = toastsIn(document);
  const labels = buttonsOf(toast).map((b) => b.textContent);
  assert(!labels.includes("Abrir"), "no Open button for a program");
  buttonsOf(toast).find((b) => b.textContent === "Mostrar na pasta").click();
  assert(invocations.some((x) => x.cmd === "reveal_download" && x.args.id === 9), "Show in folder sends the id");
  w.__zephDownloadDone({ ok: false });
  const [failed] = toastsIn(document);
  assert(failed && /failed/.test(failed.className), "failure toast");
  assert(failed.all().some((e) => e.textContent === "Falha no download"), "failure says so");
  assert(buttonsOf(failed).every((b) => b.textContent !== "Abrir"), "nothing to open after a failure");
  for (let i = 0; i < 5; i++) w.__zephDownloadDone({ ok: true, id: 20 + i, name: i + ".jpg", canOpen: true });
  assert(toastsIn(document).length === 3, "at most three toasts stack up");
}

async function testNotificationSoundMutesAlertTones() {
  console.log("notification sound off mutes WhatsApp's alert tones but not calls or chat media");
  const { window: w, MediaElement } = makeHarness({ sound: false });

  const tone = new w.Audio("https://static.whatsapp.net/rsrc.php/v4/tone.mp3");
  await tone.play();
  assert(tone.muted === true, "the message tone is muted");
  assert(tone.plays === 1, "play still runs, so the page sees no error");

  const ring = new w.Audio("https://static.whatsapp.net/rsrc.php/v4/ring.mp3");
  ring.loop = true;
  await ring.play();
  assert(ring.muted === false, "a looped ringtone keeps its sound");

  const media = new MediaElement();
  await media.play();
  assert(media.muted === false, "chat media (not created through Audio) is untouched");

  const voice = new w.Audio("blob:https://web.whatsapp.com/1234");
  await voice.play();
  assert(voice.muted === false, "a voice note on a blob URL keeps its sound");

  const attached = new w.Audio("https://static.whatsapp.net/rsrc.php/v4/attached.mp3");
  attached.isConnected = true;
  await attached.play();
  assert(attached.muted === false, "an Audio element in the page is untouched");
}

async function testNotificationSoundToggleIsLive() {
  console.log("the notification-sound toggle applies to elements already created");
  const { window: w } = makeHarness();
  const tone = new w.Audio("https://static.whatsapp.net/rsrc.php/v4/tone.mp3");
  await tone.play();
  assert(tone.muted === false, "sound on leaves the tone audible");
  w.__zephSetNotificationSound(false);
  assert(tone.muted === true, "turning it off mutes the existing element");
  w.__zephSetNotificationSound(true);
  assert(tone.muted === false, "turning it back on restores the element");
  const next = new w.Audio("https://static.whatsapp.net/rsrc.php/v4/next.mp3");
  await next.play();
  assert(next.muted === false, "later tones follow the new value");
}

async function testNotificationPathIsLoggedOnceWithoutContent() {
  console.log("the notification path is logged once per path, never the content");
  const registered = [];
  const navigator = {
    serviceWorker: { register: (url) => { registered.push(url); return Promise.resolve({}); } },
  };
  const { window: w, invocations } = makeHarness({ navigator });
  new w.Notification("Alice", { body: "secret text" });
  new w.Notification("Bob", { body: "more secret text" });
  await navigator.serviceWorker.register("/serviceworker.js?v=2");
  const paths = invocations.filter((x) => x.cmd === "dlog" && /^notif path:/.test(x.args.msg)).map((x) => x.args.msg);
  assert(paths.filter((m) => /Notification\(\)/.test(m)).length === 1, `Notification() logged once (got ${paths})`);
  assert(paths.some((m) => m === "notif path: service worker registered (/serviceworker.js)"), "service worker logged by path");
  assert(registered[0] === "/serviceworker.js?v=2", "registration still goes through");
  assert(!paths.some((m) => /secret|Alice|Bob/.test(m)), "no names or text in the log");
}

async function testUnreadReportsSayWhenThePageHasSettled() {
  console.log("unread reports tell Rust whether the page is still syncing");
  const { invocations } = makeHarness();
  const first = invocations.find((x) => x.cmd === "set_unread");
  assert(first && first.args.settled === false, "the first report after load is not settled");
}

async function testUnreadFollowsTitleAndChatListImmediately() {
  console.log("unread follows WhatsApp's title and chat-list changes at once (#98)");
  const observers = [];
  class Obs {
    constructor(cb) { this.cb = cb; }
    observe(target) { observers.push({ target, cb: this.cb }); }
  }
  const titleEl = { name: "title" };
  const paneEl = { name: "pane" };
  const { document, invocations } = makeHarness({ MutationObserver: Obs, titleEl, paneEl });
  const sent = () => invocations.filter((x) => x.cmd === "set_unread").map((x) => x.args.title);
  assert(observers.some((o) => o.target === titleEl), "the <title> node is watched");
  assert(observers.some((o) => o.target === document.head), "<head> is watched, so a replaced <title> is seen");
  assert(observers.some((o) => o.target === paneEl), "the chat list is watched");
  document.title = "(3) WhatsApp";
  observers.find((o) => o.target === titleEl).cb();
  assert(sent().includes("(3) WhatsApp"), "a title change is reported without waiting for a poll");
  // 'Mark all as read': the title loses its count and the chat list mutates.
  document.title = "WhatsApp";
  observers.find((o) => o.target === paneEl).cb();
  await sleep(250);
  assert(sent().at(-1) === "WhatsApp", "a chat-list change re-reads the title and clears the count");
  const before = sent().length;
  observers.find((o) => o.target === paneEl).cb();
  await sleep(250);
  assert(sent().length === before, "an unchanged title is not reported again");
}

async function testWindowsNativePreferenceAndFallback() {
  let nativeCalls=0;
  const healthy=makeHarness({windows:true,preferNative:true,nativeNotification:class {static permission="granted";constructor(){nativeCalls++;}}});
  new healthy.window.Notification("one",{body:"same"});new healthy.window.Notification("two",{body:"same"});
  assert(nativeCalls===2,"healthy native route owns delivery");
  assert(!healthy.invocations.some(x=>x.cmd==="notify"),"page route does not duplicate native delivery");
  const failed=makeHarness({windows:true,preferNative:true,nativeNotification:class {static permission="granted";constructor(){throw Error("permission");}}});
  new failed.window.Notification("same",{body:"same"});new failed.window.Notification("same",{body:"same"});
  assert(failed.invocations.filter(x=>x.cmd==="notify").length===2,"native rejection falls back without dropping distinct repeated text");
}

async function testNativePermissionAndAsyncErrorFallback() {
  const denied=makeHarness({windows:true,preferNative:true,nativeNotification:class {static permission="denied";constructor(){throw Error("must not be used");}}});
  new denied.window.Notification("permission denied",{body:"test"});
  assert(denied.invocations.filter(x=>x.cmd==="notify").length===1,"missing real browser permission uses safe page route");
  let fail;
  const asynchronous=makeHarness({windows:true,preferNative:true,nativeNotification:class {static permission="granted";addEventListener(type,callback){if(type==="error")fail=callback;}}});
  new asynchronous.window.Notification("async browser failure",{body:"test"});fail();
  assert(asynchronous.invocations.filter(x=>x.cmd==="notify").length===1,"asynchronous native error reaches page fallback");
  let requested=0;
  makeHarness({windows:true,nativeNotification:class {static permission="default";static requestPermission(){requested++;return Promise.resolve("granted");}}});
  await sleep(0);assert(requested===1,"requests actual browser permission for service-worker notifications");
}

async function testPersistentWindowsNotificationUsesOwnService() {
  let originals=0;
  const h=makeHarness({windows:true,preferNative:true,nativeNotification:class {static permission="granted";},serviceWorkerRegistration:class {showNotification(){originals++;return Promise.resolve();}getNotifications(){return Promise.resolve([]);}}});
  await new h.window.ServiceWorkerRegistration().showNotification("persistent test",{body:"test"});
  assert(originals===0,"persistent registration never waits for a non-persistent WebView2 event");
  assert(h.invocations.filter(x=>x.cmd==="notify").length===1,"Windows registration notification reaches account-aware service exactly once");
}

async function testDelayedIconRetainsDetectionEpoch(){
 const h=makeHarness({windows:true});h.window.__zephNotificationEpoch=7;
 new h.window.Notification("late icon",{body:"test",icon:"https://example.com/icon.png"});
 h.window.__zephNotificationEpoch=8;await sleep(0);
 assert(h.invocations.find(c=>c.cmd==="notify").args.epoch===7,"icon conversion retains the event epoch from before locking");
 const before=h.invocations.filter(c=>c.cmd==="notify").length;h.window.__zephLocked=true;
 new h.window.Notification("while locked",{body:"test"});
 assert(h.invocations.filter(c=>c.cmd==="notify").length===before,"locked page bridge does not forward message notifications");
}

async function testLockedBlocksNativeAndPageNotifications() {
  console.log("locked bridge blocks native Notification, nativeIcon, and notify even when preferNative is on");
  let nativeCalls = 0;
  const h = makeHarness({
    windows: true,
    preferNative: true,
    nativeNotification: class {
      static permission = "granted";
      constructor() { nativeCalls++; }
    },
  });
  h.window.__zephLocked = true;
  new h.window.Notification("Alice", { body: "secret", icon: "https://example.com/a.jpg" });
  await sleep(10);
  assert(nativeCalls === 0, "locked session must not construct OriginalNotification");
  assert(h.invocations.filter((x) => x.cmd === "notification_icon").length === 0, "locked session must not fetch native icon");
  assert(h.invocations.filter((x) => x.cmd === "notify").length === 0, "locked session must not invoke notify");
}

async function testLockedPrivateNotificationsScrubContentAndAvoidNative() {
  console.log("locked bridge with notify_when_locked sends content-free page alerts and skips native Notification");
  let nativeCalls = 0;
  const h = makeHarness({
    windows: true,
    preferNative: true,
    nativeNotification: class {
      static permission = "granted";
      constructor() { nativeCalls++; }
    },
    serviceWorkerRegistration: class {
      showNotification() { return Promise.resolve(); }
      getNotifications() { return Promise.resolve([]); }
    },
  });
  h.window.__zephLocked = true;
  h.window.__zephNotifyWhenLocked = true;
  new h.window.Notification("Alice", { body: "secret message", icon: "https://example.com/a.jpg" });
  await new h.window.ServiceWorkerRegistration().showNotification("Bob", { body: "another secret", icon: "https://example.com/b.jpg" });
  await sleep(10);
  assert(nativeCalls === 0, "locked private alert must never construct OriginalNotification");
  assert(h.invocations.filter((x) => x.cmd === "notification_icon").length === 0, "locked private alert must not fetch avatar");
  const notifies = h.invocations.filter((x) => x.cmd === "notify");
  assert(notifies.length === 2, `both Notification() and showNotification() send a private alert (got ${notifies.length})`);
  for (const call of notifies) {
    assert(!call.args.icon && !call.args.nid, "locked private alert omits icon and nid");
    assert(call.args.body === "" && !/Alice|Bob|secret/i.test(String(call.args.title)), "locked private alert strips sender and message text");
  }
}

async function testPageNotificationClickAndCloseDispatch() {
  console.log("page Notification nid dispatches onclick/click listeners and onclose once");
  const h = makeHarness({ windows: true });
  let propClicks = 0;
  let listenerClicks = 0;
  const n = new h.window.Notification("Bob", { body: "hello" });
  n.onclick = () => { propClicks++; };
  n.addEventListener("click", () => { listenerClicks++; });
  const notifyCall = h.invocations.find((x) => x.cmd === "notify");
  assert(notifyCall && /^p-\d+$/.test(notifyCall.args.nid), "notify receives bounded nid handle");
  h.window.__zephNotifAction(notifyCall.args.nid, "clicked");
  assert(propClicks === 1 && listenerClicks === 1, "clicked dispatches both onclick and click listeners once");
  h.window.__zephNotifAction(notifyCall.args.nid, "clicked");
  assert(propClicks === 1 && listenerClicks === 1, "second clicked dispatch for same nid is a no-op");

  let closes = 0;
  const n2 = new h.window.Notification("Carol", { body: "bye" });
  n2.onclose = () => { closes++; };
  const closeCall = h.invocations.filter((x) => x.cmd === "notify")[1];
  h.window.__zephNotifAction(closeCall.args.nid, "closed");
  assert(closes === 1, "closed dispatches onclose once");
}

function testScrollbarsAreThinAndTranslucent() {
  console.log("scrollbars are restyled thin/translucent instead of the webview's white default");
  const chromeNav = {
    userAgent: "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36",
  };
  const { head } = makeHarness({ navigator: chromeNav });
  const styles = head.children.filter((e) => e.id === "__zeph_scrollbars");
  assert(styles.length === 1, `one scrollbar stylesheet injected (got ${styles.length})`);
  const css = styles[0] ? styles[0].textContent : "";
  assert(css.includes("*::-webkit-scrollbar{width:8px"), "scrollbar is 8px wide, not the thick system bar");
  assert(css.includes("background:transparent"), "track is transparent, not an opaque white slab");
  assert(css.includes("rgba(134,150,160,.45)"), "thumb is WhatsApp's muted grey at low alpha");
  assert(css.includes("scrollbar-width:thin"), "standard scrollbar-width is thin too");
  assert(!/background:#fff|background-color:#fff/.test(css), "no opaque white scrollbar colour");
  // An initialization script can run before <head> exists: that must not throw.
  const noHead = makeHarness({ head: false, navigator: chromeNav });
  assert(!!noHead.window, "bridge loads when document.head is not there yet");
  // macOS presents a Safari UA: WKWebView scrollers are native, so the page
  // stylesheet is skipped entirely (Rust forces overlay scrollers instead).
  const safariNav = {
    userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
  };
  const safari = makeHarness({ navigator: safariNav });
  assert(
    safari.head.children.every((e) => e.id !== "__zeph_scrollbars"),
    "Safari UA gets no scrollbar stylesheet (native overlay scrollers instead)"
  );
}

function keyEvent(o) {
  const e = { key: "", code: "", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, isComposing: false, keyCode: 0, defaultPrevented: false, ...o };
  e.preventDefault = () => { e.defaultPrevented = true; };
  e.stopPropagation = () => { e.stopped = true; };
  return e;
}
function press(h, o) {
  const e = keyEvent(o);
  for (const fn of h.listeners.keydown || []) fn(e);
  return e;
}
const zooms = (h) => h.invocations.filter((c) => c.cmd === "zoom_step").map((c) => c.args.action);

async function testZoomShortcuts() {
  const h = makeHarness({ navigator: { platform: "Win32" } });
  assert(press(h, { key: "=", ctrlKey: true }).defaultPrevented, "Ctrl+= is taken");
  press(h, { key: "+", ctrlKey: true, shiftKey: true });
  press(h, { key: "-", ctrlKey: true });
  press(h, { key: "0", ctrlKey: true });
  press(h, { key: "Add", code: "NumpadAdd", ctrlKey: true });
  assert(zooms(h).join() === "in,in,out,reset,in", "Ctrl +/-/0 and numpad map to in/out/reset");
  const before = h.invocations.length;
  const passes = [
    { key: "=" }, { key: "a", ctrlKey: true }, { key: "-", ctrlKey: true, altKey: true },
    { key: "-", ctrlKey: true, shiftKey: true }, { key: "=", metaKey: true },
    { key: "-", ctrlKey: true, isComposing: true }, { key: "-", ctrlKey: true, keyCode: 229 },
  ].map((o) => press(h, o));
  assert(passes.every((e) => !e.defaultPrevented) && h.invocations.length === before, "other keys, Alt/AltGr, Cmd on non-mac and IME composition are left alone");
  const mac = makeHarness({ navigator: { platform: "MacIntel" } });
  press(mac, { key: "=", metaKey: true });
  press(mac, { key: "=", ctrlKey: true });
  assert(zooms(mac).join() === "in", "Cmd zooms on macOS, bare Ctrl does not");
}

async function testAccountNumberKeys() {
  const accounts = [{ id: "default" }, { id: "acct-1" }];
  const h = makeHarness({ navigator: { platform: "Win32" }, invokeResults: { switcher_accounts: accounts } });
  press(h, { key: "2", code: "Digit2", ctrlKey: true });
  press(h, { key: "1", code: "Numpad1", ctrlKey: true });
  press(h, { key: "3", code: "Digit3", ctrlKey: true });
  for (const o of [{ code: "Digit1" }, { code: "Digit1", ctrlKey: true, shiftKey: true }, { code: "Digit1", ctrlKey: true, altKey: true }, { code: "Digit1", metaKey: true }])
    press(h, { key: "1", ...o });
  await sleep(0);
  const switched = h.invocations.filter((c) => c.cmd === "switch_account").map((c) => c.args.id);
  assert(switched.join() === "acct-1,default", "Ctrl+2 / Ctrl+Numpad1 open accounts 2 and 1; Ctrl+3 (no 3rd account) and other modifiers do nothing");
  const one = makeHarness({ navigator: { platform: "Win32" }, invokeResults: { switcher_accounts: [{ id: "default" }] } });
  press(one, { key: "1", code: "Digit1", ctrlKey: true });
  await sleep(0);
  assert(!one.invocations.some((c) => c.cmd === "switch_account"), "a single account never switches");
  const mac = makeHarness({ navigator: { platform: "MacIntel" }, invokeResults: { switcher_accounts: accounts } });
  press(mac, { key: "2", code: "Digit2", metaKey: true });
  await sleep(0);
  assert(mac.invocations.some((c) => c.cmd === "switch_account" && c.args.id === "acct-1"), "Cmd+2 on macOS");
}

async function testZoomWheelCoalesces() {
  const h = makeHarness({ navigator: { platform: "Win32" } });
  const wheel = (o) => { const e = keyEvent({ deltaY: 0, deltaMode: 0, ...o }); for (const fn of h.listeners.wheel || []) fn(e); return e; };
  assert(!wheel({ deltaY: -100 }).defaultPrevented, "plain wheel scrolls normally");
  const e = wheel({ deltaY: -100, ctrlKey: true });
  for (let i = 0; i < 20; i++) wheel({ deltaY: -100, ctrlKey: true });
  assert(e.defaultPrevented && zooms(h).join() === "in", "a ctrl+wheel burst is one zoom-in step");
  await sleep(200);
  wheel({ deltaY: 100, ctrlKey: true });
  assert(zooms(h).join() === "in,out", "the next burst steps again, downwards");
  await sleep(200);
  wheel({ deltaY: 5, ctrlKey: true });
  assert(zooms(h).length === 2, "tiny deltas below the threshold do not step");
}

async function testNativeBranchSendsNotificationIcon() {
  console.log("native Notification: blob/https picture goes to notification_icon, never to notify");
  let built = 0;
  const h = makeHarness({ windows: true, preferNative: true, nativeNotification: class { static permission = "granted"; constructor() { built++; } } });
  const { window: w, document: d, invocations } = h;
  w.fetch = () => Promise.resolve({ ok: true, blob: () => Promise.resolve({}) });
  w.createImageBitmap = () => Promise.resolve({ width: 100, height: 100, close() {} });
  d.createElement = (tag) =>
    tag === "canvas"
      ? { getContext: () => ({ drawImage() {} }), toDataURL: (t) => "data:" + t + ";base64,iVBORw0KGgo=" }
      : new FakeElement(tag);
  new w.Notification("Bob", { body: "hi", icon: "blob:https://web.whatsapp.com/1234" });
  await sleep(20);
  const sent = invocations.filter((x) => x.cmd === "notification_icon");
  assert(built === 1, "the real Notification is still constructed");
  assert(sent.length === 1 && sent[0].args.icon === "iVBORw0KGgo=", "PNG sent to notification_icon");
  assert(sent[0].args.title === "Bob" && sent[0].args.body === "hi", "title/body identify the toast");
  assert(!invocations.some((x) => x.cmd === "notify"), "page route does not duplicate native delivery");

  w.fetch = () => Promise.reject(new Error("blocked"));
  new w.Notification("Carol", { body: "yo", icon: "https://pps.whatsapp.net/v/x.jpg" });
  await sleep(20);
  const carol = invocations.filter((x) => x.cmd === "notification_icon" && x.args.title === "Carol");
  assert(carol.length === 1 && carol[0].args.icon === null, "unloadable picture: icon null releases the held toast");

  const before = invocations.filter((x) => x.cmd === "notification_icon").length;
  new w.Notification("Dan", { body: "x", icon: "data:image/png;base64,AAAA" });
  new w.Notification("Eve", { body: "x" });
  await sleep(20);
  assert(invocations.filter((x) => x.cmd === "notification_icon").length === before, "data:/no icon: Rust handles it, nothing sent");
}

// --- clipboard image paste ---------------------------------------------------
// Fire a paste the way the webview does. WebKitGTK sends an image-only
// clipboard as `{ types: [], files: [] }`.
function paste(h, clipboardData) {
  for (const fn of h.listeners.paste || []) fn({ clipboardData });
}
const pasteCalls = (h) => h.invocations.filter((c) => c.cmd === "paste_clipboard").length;
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);
// Rust answers paste_clipboard with the image as base64 PNG, or "" for none.
const PNG_B64 = PNG.toString("base64");

async function testEmptyPasteAttachesTheClipboardImage() {
  console.log("an empty paste (WebKitGTK image clipboard) attaches the image Rust reads");
  const h = makeHarness({
    invokeResult: (cmd) => (cmd === "paste_clipboard" ? PNG_B64 : undefined),
  });
  paste(h, { types: [], files: [] });
  await until(() => h.mediaInput.batches.length);
  assert(pasteCalls(h) === 1, "asks Rust for the clipboard image once");
  const batch = h.mediaInput.batches[0] || [];
  assert(batch.length === 1, "one file reaches the photo input, not the document input");
  assert(h.docInput.batches.length === 0, "nothing goes to the document input");
  const f = batch[0];
  assert(f && f.name === "image.png" && f.type === "image/png", "named image.png with type image/png");
  assert(f && f.bytes().equals(PNG), "bytes arrive unchanged");
}

async function testBrowserCopiedImageAlsoUsesTheNativeRead() {
  console.log('"Copy image" from a browser (text/html only) still reads the image natively');
  const h = makeHarness({ invokeResult: () => PNG_B64 });
  paste(h, { types: ["text/html"], files: [] });
  await sleep(150);
  assert(pasteCalls(h) === 1, "text/html without text/plain still asks Rust");
}

async function testCopiedFilesAreReadNatively() {
  console.log("files copied in a file manager (text/uri-list hidden by WebKitGTK) are read natively");
  // What WebKitGTK showed for a Nautilus copy of a PDF and a PNG: the type is
  // listed, but the list itself is withheld.
  const h = makeHarness({ invokeResult: () => "" });
  paste(h, { types: ["text/uri-list"], files: [], getData: () => "" });
  await sleep(150);
  assert(pasteCalls(h) === 1, "asks Rust, which streams the files through the drop feed");
  assert(h.mediaInput.batches.length === 0 && h.docInput.batches.length === 0, "the empty answer attaches nothing itself");
}

async function testPastesTheWebviewHandlesNeverReachRust() {
  console.log("text pastes and pastes that already carry a file are left alone");
  const h = makeHarness({ invokeResult: () => PNG_B64 });
  paste(h, { types: ["text/plain"], files: [] });
  paste(h, { types: ["text/html", "text/plain"], files: [] });
  paste(h, { types: ["Files"], files: [new FakeFile([PNG], "image.png", { type: "image/png" })] });
  paste(h, null);
  await sleep(150);
  assert(pasteCalls(h) === 0, "no native read for text, delivered files or a missing clipboardData");
  assert(h.mediaInput.batches.length === 0, "nothing is attached a second time");
}

async function testNoClipboardImageOrRefusalAttachesNothing() {
  console.log("an empty answer or a refused command attaches nothing");
  const empty = makeHarness({ invokeResult: () => "" });
  paste(empty, { types: [], files: [] });
  const refused = makeHarness({ invokeRejects: true });
  paste(refused, { types: [], files: [] });
  await sleep(150);
  assert(pasteCalls(empty) === 1 && pasteCalls(refused) === 1, "both asked Rust");
  assert(empty.mediaInput.batches.length === 0, "no image on the clipboard: nothing attached");
  assert(refused.mediaInput.batches.length === 0, "locked / background account: nothing attached");
}

// --- attach menu timing --------------------------------------------------------
// The input appears only after the menu entry is clicked. The entry must be clicked
// as soon as the menu renders, not after a 1 s wait for an input that never comes.
async function testMenuEntryIsClickedAsSoonAsTheMenuRenders() {
  console.log("lazily mounted input: the menu entry is clicked as soon as it renders");
  for (const [kind, name, type, input, item] of [
    ["media", "photo.png", "image/png", "mediaInput", "media item"],
    ["document", "report.pdf", "application/pdf", "docInput", "document item"],
  ]) {
    const h = makeHarness({ lazyInputs: true, menuDelayMs: 30 });
    const t0 = Date.now();
    feedFile(h.window, 50, 0, name, type, "data");
    h.window.__zephDropFeed({ op: "commit", drop: 50, files: 1 });
    await until(() => h[input].batches.length);
    const took = Date.now() - t0;
    assert(h[input].batches.length === 1, kind + ": the file reaches the " + kind + " input");
    assert(took < 500, kind + ": attached in " + took + "ms (was over 1000ms)");
    assert(h.menu.clicks.join(",") === "plus," + item, kind + ": opens the menu, then clicks only its entry");
  }
}

async function testElementsOnThePageBeforeTheMenuAreNeverClicked() {
  console.log("a loose selector match that predates the menu is never clicked");
  // The menu renders slowly; meanwhile "Profile photo" already matches [aria-label*="hoto"].
  const h = makeHarness({ lazyInputs: true, menuDelayMs: 200 });
  feedFile(h.window, 51, 0, "photo.png", "image/png", "data");
  h.window.__zephDropFeed({ op: "commit", drop: 51, files: 1 });
  await until(() => h.mediaInput.batches.length);
  assert(!h.menu.clicks.includes("profile photo"), "the profile photo button is left alone");
  assert(h.mediaInput.batches.length === 1, "the photo still attaches once the menu renders");
}

async function testPersistentStorageIsRequestedOnLoad() {
  console.log("bridge requests persistent storage once on load and tolerates rejection");
  let calls = 0;
  makeHarness({
    navigator: {
      storage: {
        persist() {
          calls += 1;
          return Promise.resolve(true);
        },
      },
    },
  });
  assert(calls === 1, `storage.persist called once on load (got ${calls})`);

  let rejectedCalls = 0;
  makeHarness({
    navigator: {
      storage: {
        persist() {
          rejectedCalls += 1;
          return Promise.reject(new Error("denied"));
        },
      },
    },
  });
  await sleep(10);
  assert(rejectedCalls === 1, `rejected storage.persist handled cleanly (got ${rejectedCalls})`);
}

async function testQuickPeekMountsWhenHeaderOverlaysAreDisabled() {
  console.log("quick-peek still mounts when header overlays are disabled (top/rail nav styles)");
  const h = makeHarness({ noOverlay: true });
  const main = new FakeElement("div");
  main.id = "main";
  h.document.body.appendChild(main);

  const row = new FakeElement("div");
  row.attrs["data-id"] = "false_123@g.us_DOC1";
  row.className = "message-in";
  const card = new FakeElement("div");
  card.attrs.role = "button";
  const name = new FakeElement("span");
  name.textContent = "Paper Landslide.docx";
  const meta = new FakeElement("span");
  meta.textContent = "DOCX · 3 MB";
  card.appendChild(name);
  card.appendChild(meta);
  row.appendChild(card);

  const fwdHost = new FakeElement("div");
  const fwdBtn = new FakeElement("button");
  fwdBtn.attrs["aria-label"] = "Forward";
  fwdHost.appendChild(fwdBtn);
  row.appendChild(fwdHost);
  main.appendChild(row);

  h.window.__zephScanPreviewButtons();
  const peek = fwdHost.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!peek && peek.getAttribute("data-pos") === "under-fwd-in", "quick-peek mounts under Forward even with __ZEPH_NO_OVERLAY=true");
}

async function testQuickPeekSkipsUploadingOrBusyTransferCards() {
  console.log("quick-peek skips uploading/pending document cards and mounts once upload completes");
  const h = makeHarness();
  const main = new FakeElement("div");
  main.id = "main";
  h.document.body.appendChild(main);

  const row = new FakeElement("div");
  row.setAttribute("data-id", "true_123@c.us_UPLOAD1");
  row.className = "message-out";
  const card = new FakeElement("div");
  card.setAttribute("role", "button");
  const name = new FakeElement("span");
  name.textContent = "Antigravity Starter Kit by JizdanYr.zip";
  const meta = new FakeElement("span");
  meta.textContent = "56 MB";
  const cancelBtn = new FakeElement("button");
  cancelBtn.setAttribute("aria-label", "Cancel upload");
  const cancelIcon = new FakeElement("span");
  cancelIcon.setAttribute("data-icon", "x");
  cancelBtn.appendChild(cancelIcon);
  card.appendChild(name);
  card.appendChild(meta);
  card.appendChild(cancelBtn);

  const pendingClock = new FakeElement("span");
  pendingClock.setAttribute("data-icon", "msg-time");
  row.appendChild(card);
  row.appendChild(pendingClock);
  main.appendChild(row);

  h.window.__zephScanPreviewButtons();
  assert(!row.querySelector('[data-zeph="preview-btn"]'), "uploading outgoing .zip gets no Quick-Peek button over cancel X");

  // Even after cancel button disappears, pending msg-time alone still suppresses Quick-Peek.
  card.removeChild(cancelBtn);
  h.window.__zephScanPreviewButtons();
  assert(!row.querySelector('[data-zeph="preview-btn"]'), "pending msg-time row still suppresses Quick-Peek");

  // Upload completes: msg-time replaced and Forward button appears.
  row.removeChild(pendingClock);
  const fwdHost = new FakeElement("div");
  const fwdBtn = new FakeElement("button");
  fwdBtn.setAttribute("aria-label", "Forward");
  fwdHost.appendChild(fwdBtn);
  row.appendChild(fwdHost);

  h.window.__zephScanPreviewButtons();
  const peek = fwdHost.children.find((c) => c.getAttribute("data-zeph") === "preview-btn");
  assert(!!peek && peek.getAttribute("data-pos") === "under-fwd-out", "after upload completes, Quick-Peek mounts cleanly under Forward");
}

const tests = [
  testQuickPeekMountsWhenHeaderOverlaysAreDisabled,
  testQuickPeekSkipsUploadingOrBusyTransferCards,
  testPersistentStorageIsRequestedOnLoad,
  testMenuEntryIsClickedAsSoonAsTheMenuRenders,
  testElementsOnThePageBeforeTheMenuAreNeverClicked,
  testEmptyPasteAttachesTheClipboardImage,
  testBrowserCopiedImageAlsoUsesTheNativeRead,
  testCopiedFilesAreReadNatively,
  testPastesTheWebviewHandlesNeverReachRust,
  testNoClipboardImageOrRefusalAttachesNothing,
  testDownloadToastStylesheetIsWellFormed,
  testScrollbarsAreThinAndTranslucent,
  testZoomShortcuts,
  testAccountNumberKeys,
  testZoomWheelCoalesces,
  testWindowsNativePreferenceAndFallback,
  testNativePermissionAndAsyncErrorFallback,
  testNativeBranchSendsNotificationIcon,
  testPersistentWindowsNotificationUsesOwnService,
  testDelayedIconRetainsDetectionEpoch,
  testLockedBlocksNativeAndPageNotifications,
  testLockedPrivateNotificationsScrubContentAndAvoidNative,
  testPageNotificationClickAndCloseDispatch,
  testUnreadReportsSayWhenThePageHasSettled,
  testNotificationPathIsLoggedOnceWithoutContent,
  testDownloadToastOffersOpenAndShowInFolder,
  testDownloadSaveFailedToast,
  testDownloadToastShowsBatchExtractedCount,
  testDocumentCardQuickPeekMountsAndArmsBeforeClick,
  testQuickPeekHandlesCachedOutgoingDivCardsAndSelfHeals,
  testQuickPeekPassAWholeCardPlacementAndOneClickFollowUp,
  testQuickPeekMountsUnderForwardButtonIncomingAndOutgoing,
  testRiskyDownloadsAndFailures,
  testChromeShimsOnlyForAChromeUserAgent,
  testUnreadFollowsTitleAndChatListImmediately,
  testNotificationsReachTheNativeNotifyCommand,
  testNotificationPictureIsForwardedAsPng,
  testNotificationSoundMutesAlertTones,
  testNotificationSoundToggleIsLive,
  testPermissionsApiAgreesNotificationsAreGranted,
  testRefusedCommandsWarnOnceAndNeverThrow,
  testMixedDropLosesNothing,
  testPureMediaGoesToMediaInput,
  testDistinctSameNamedFilesBothAttach,
  testChunkReassemblyByteExact,
  testHarnessIsolatesTheBase64Decoder,
  testFromBase64FastPath,
  testChunksDecodeBeforeCommit,
  testIncompleteFileSkippedAbortHonored,
  testCommittedDropsInjectSequentially,
  testCommitWithoutDataAcksEmpty,
  testDecodeFailureBeforeCommitAcksErr,
  testDecodeFailureNotifies,
  testMalformedMessagesAreRejected,
];

for (const t of tests) {
  await t();
}
if (failures > 0) {
  console.error(`\n${failures} assertion(s) FAILED`);
  process.exit(1);
}
console.log("\nall bridge tests passed");
