// Run: node settings-ui/preview.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const Preview = require("./preview.js");

class FakeNode {
  constructor(tag) {
    this.nodeName = tag;
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.attrs = {};
    this.text = "";
    this.listeners = {};
    this.className = "";
    this.href = "";
  }
  get childNodes() { return this.children; }
  get textContent() {
    if (this.tagName === "#TEXT") return this.text;
    return this.children.map((c) => c.textContent).join("");
  }
  set textContent(v) {
    this.children = [{ tagName: "#TEXT", text: String(v), get textContent() { return this.text; } }];
  }
  appendChild(child) {
    if (child.tagName === "#FRAGMENT") {
      for (const c of child.children) this.children.push(c);
      child.children = [];
    } else {
      this.children.push(child);
    }
    return child;
  }
  addEventListener(type, fn) {
    this.listeners[type] = fn;
  }
}

const fakeDoc = {
  createDocumentFragment: () => new FakeNode("#FRAGMENT"),
  createElement: (tag) => new FakeNode(tag),
  createTextNode: (t) => ({ tagName: "#TEXT", text: String(t), get textContent() { return this.text; } }),
};

let failures = 0;
function check(name, fn) {
  try { fn(); console.log("  ok  " + name); }
  catch (e) { failures++; console.log("  FAIL " + name + "\n       " + e.message); }
}

check("formatBytes formats B/KB/MB/GB cleanly", () => {
  assert.equal(Preview.formatBytes(512), "512 B");
  assert.equal(Preview.formatBytes(2048), "2.0 KB");
  assert.equal(Preview.formatBytes(260096), "254 KB");
  assert.equal(Preview.formatBytes(3 * 1024 * 1024), "3.0 MB");
});

check("parseMarkdownToNodes renders headings, lists, tables, code and neutralizes XSS", () => {
  const clicked = [];
  const md = [
    "# Surat Cuti",
    "",
    "Paragraf dengan **tebal**, *miring*, ~~coret~~, `kode`, dan [link aman](https://example.com).",
    "",
    "<img src=x onerror=alert(1)> [jahat](javascript:alert(1))",
    "",
    "- Item A",
    "- Item B",
    "",
    "| Nama | Status |",
    "| --- | --- |",
    "| Andi | OK |",
    "",
    "```js",
    "console.log(1);",
    "```",
  ].join("\n");

  const frag = Preview.parseMarkdownToNodes(md, fakeDoc, (u) => clicked.push(u));
  const tags = frag.children.map((c) => c.tagName);
  assert.deepEqual(tags, ["H1", "P", "P", "UL", "DIV", "PRE"]);
  assert.equal(frag.children[0].textContent, "Surat Cuti");
  // Safe link triggers callback; javascript: link stays inert plain text.
  const links = frag.children[1].children.filter((c) => c.tagName === "A");
  assert.equal(links.length, 1);
  assert.equal(links[0].href, "https://example.com");
  links[0].listeners.click({ preventDefault() {} });
  assert.deepEqual(clicked, ["https://example.com"]);

  const xssLinks = frag.children[2].children.filter((c) => c.tagName === "A" || c.tagName === "IMG");
  assert.equal(xssLinks.length, 0);
  assert.ok(frag.children[2].textContent.includes("<img src=x onerror=alert(1)>"));
  assert.ok(frag.children[2].textContent.includes("[jahat](javascript:alert(1))"));
});

check("parseCsvText handles quoted commas, escaped quotes and CRLF", () => {
  const rows = Preview.parseCsvText('a,b\r\n"1,2","say ""hi"""\r\n', ",");
  assert.deepEqual(rows, [["a", "b"], ["1,2", 'say "hi"']]);
});

check("Escape closes preview via Tauri command instead of WebView2 window.close()", () => {
  const src = readFileSync(new URL("./preview.js", import.meta.url), "utf8");
  assert.ok(src.includes('invoke("close_preview")'), "preview.js must invoke close_preview on Escape");
  assert.ok(!src.includes("window.close("), "preview.js must not call window.close() directly");
});

if (failures) { console.log(`\n${failures} preview test(s) failed`); process.exit(1); }
console.log("\nall preview tests passed");
