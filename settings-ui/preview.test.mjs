// Run: node settings-ui/preview.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const Preview = require("./preview.js");
const Text = require("./preview-text.js");
const Pages = require("./preview-pages.js");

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
    this.style = {};
    this.dataset = {};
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
  append(...nodes) { for (const n of nodes) this.appendChild(n); }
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

  const frag = Text.parseMarkdownToNodes(md, fakeDoc, (u) => clicked.push(u));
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

check("nested lists, tasks, numbering and emphasis in Markdown keep their shape", () => {
  const md = "- a\n  - b\n    1. c\n- [x] done\n\n3. three\n4. four\n\n> quote\n\nOne **bold *and* both** snake_case_name \\*plain\\*";
  const frag = Text.parseMarkdownToNodes(md, fakeDoc);
  assert.deepEqual(frag.children.map((c) => c.tagName), ["UL", "OL", "BLOCKQUOTE", "P"]);
  const [ul, ol, , p] = frag.children;
  assert.equal(ul.children.length, 2);
  const inner = ul.children[0].children.find((c) => c.tagName === "UL");
  assert.equal(inner.children[0].children.find((c) => c.tagName === "OL").textContent, "c");
  assert.equal(ul.children[1].children[0].checked, true);
  assert.equal(ol.start, 3);
  const strong = p.children.find((c) => c.tagName === "STRONG");
  assert.equal(strong.children.find((c) => c.tagName === "EM").textContent, "and");
  assert.ok(p.textContent.endsWith("snake_case_name *plain*"));
});

check("Markdown links and bare addresses keep balanced parentheses", () => {
  const url = "https://en.wikipedia.org/wiki/Rust_(programming_language)";
  const clicked = [];
  for (const [md, text, href] of [
    [`[Rust](${url})`, "Rust", url],
    [`(see ${url}).`, `(see ${url}).`, url],
    [`<${url}>`, url, url],
    [`${url}/a(b)?c=1!`, `${url}/a(b)?c=1!`, `${url}/a(b)?c=1`],
    ["(see https://example.com/a)", "(see https://example.com/a)", "https://example.com/a"],
    ['[doc](https://example.org/a(b)/c "Title")!', "doc!", "https://example.org/a(b)/c"],
  ]) {
    const frag = Text.parseMarkdownToNodes(md, fakeDoc, (u) => clicked.push(u));
    const links = frag.children[0].children.filter((c) => c.tagName === "A");
    assert.equal(links.length, 1, md);
    assert.equal(links[0].href, href, md);
    assert.equal(frag.children[0].textContent, text, md);
    links[0].listeners.click({ preventDefault() {} });
    assert.equal(clicked.at(-1), href);
  }
  const long = "https://example.com/" + "(ab)".repeat(10000);
  const frag = Text.parseMarkdownToNodes(`[many](${long})`, fakeDoc);
  assert.equal(frag.children[0].children[0].href, long);
});

check("Markdown pictures keep balanced parentheses in the address", () => {
  const url = "https://example.com/a_(b).png";
  for (const [md, text, href] of [
    [`![p](${url}) after`, "p after", url],
    [`![p](${url} "Title") after`, "p after", url],
    [`(![p](${url}))`, "(p)", url],
    [`![](${url})`, url, url],
    [`![p](<${url}>) after`, "p after", url],
    ["![p](https://example.com/a.png =100x20) after", "p after", "https://example.com/a.png"],
  ]) {
    const p = Text.parseMarkdownToNodes(md, fakeDoc).children[0];
    const links = p.children.filter((c) => c.tagName === "A");
    assert.deepEqual(links.map((a) => a.href), [href], md);
    assert.equal(p.textContent, text, md);
  }
  const long = "https://example.com/" + "(ab)".repeat(10000);
  const frag = Text.parseMarkdownToNodes(`![many](${long})`, fakeDoc);
  assert.equal(frag.children[0].children[0].href, long);
});

const shape = (node) => (node.tagName === "#TEXT" ? node.text : node.tagName + "(" + node.children.map(shape).join("") + ")");
const show = (md) => Text.parseMarkdownToNodes(md, fakeDoc).children.map(shape).join("");

check("indented Markdown code keeps line breaks and literal text", () => {
  for (const [md, want] of [
    ["Run:\n\n    npm install\n    npm test\n\nDone", "P(Run:)PRE(CODE(npm install\nnpm test))P(Done)"],
    ["    # not a title\n    - no list", "PRE(CODE(# not a title\n- no list))"],
    ["\t**bold** &amp;\n\t\t[x](https://example.com)\nDone", "PRE(CODE(**bold** &amp;\n\t[x](https://example.com)))P(Done)"],
    ["    first  \n\n      next\n    \n", "PRE(CODE(first  \n\n  next))"],
    ["  \t# a\n\t~~~", "PRE(CODE(# a\n~~~))"],
    ["   text\n    more\n    - still text\n\t# here", "P(text more - still text # here)"],
    ["- a\n\n  more", "UL(LI(P(a)P(more)))"],
    ["- a\n\n      code", "UL(LI(aPRE(CODE(code))))"],
  ]) assert.equal(show(md), want, md);
});

check("HTML entities in Markdown are shown as their characters", () => {
  for (const [md, want] of [
    ["Tom &amp; Jerry", "P(Tom & Jerry)"],
    ["&copy; 2026 &#8211; &#x2014; &#X1F600;", "P(© 2026 – — 😀)"],
    ["# Q&amp;A", "H1(Q&A)"],
    ["- 5 &lt; 6", "UL(LI(5 < 6))"],
    ["**R&amp;D** and *&frac12;*", "P(STRONG(R&D) and EM(½))"],
    // Code shows what the file says.
    ["`a &amp; b`", "P(CODE(a &amp; b))"],
    ["```\na &amp; b\n```", "PRE(CODE(a &amp; b))"],
    // Not an entity, or not one on the list.
    ["&nope; &amp &constructor; AT&T; &;", "P(&nope; &amp &constructor; AT&T; &;)"],
    ["\\&amp; &amp;lt;", "P(&amp; &lt;)"],
    ["&#0; &#xD800; &#9999999;", "P(\ufffd \ufffd \ufffd)"],
    // A decoded character is only text.
    ["&#42;not em&#42; &#96;x&#96;", "P(*not em* `x`)"],
    ["&lt;b&gt;x&lt;/b&gt;", "P(<b>x</b>)"],
    ["&#91;a](https://example.com)", "P([a](A(https://example.com)))"],
    ["&#35; no heading", "P(# no heading)"],
    ["| a &#124; b |\n| --- |\n| &lt; |", "DIV(TABLE(THEAD(TR(TH(a | b)))TBODY(TR(TD(<)))))"],
  ]) assert.equal(show(md), want, md);
});

check("HTML entities in Markdown addresses are decoded before the address is checked", () => {
  const open = "https://example.com/?a=1&b=2";
  for (const [md, text, href] of [
    ["[a &amp; b](https://example.com/?a=1&amp;b=2)", "a & b", open],
    ["![chart](https://example.com/?a=1&amp;b=2)", "chart", open],
    ["https://example.com/?a=1&amp;b=2.", open + ".", open],
    ["<https://example.com/?a=1&amp;b=2>", open, open],
    ["&lt;https://example.com/a&gt;", "<https://example.com/a>", "https://example.com/a"],
    ["&quot;https://example.com/a&quot;&gt;;", '"https://example.com/a">;', "https://example.com/a"],
    ["https://example.com/a;", "https://example.com/a;", "https://example.com/a"],
    ["[x](https://example.com/a&#10;b&#32;c)", "x", "https://example.com/a%0Ab%20c"],
    ["[x](javascript&#58;alert)", "[x](javascript:alert)", null],
    ["[x](&#106;avascript:alert)", "[x](javascript:alert)", null],
  ]) {
    const clicked = [];
    const p = Text.parseMarkdownToNodes(md, fakeDoc, (u) => clicked.push(u)).children[0];
    const links = p.children.filter((c) => c.tagName === "A");
    assert.equal(p.textContent, text, md);
    assert.deepEqual(links.map((a) => a.href), href ? [href] : [], md);
    for (const a of links) a.listeners.click({ preventDefault() {} });
    assert.deepEqual(clicked, href ? [href] : [], md);
  }
});

check("Markdown links find their address by name", () => {
  const links = (node) => (node.children || []).flatMap((c) => (c.tagName === "A" ? [c] : links(c)));
  const one = "\n\n[1]: https://example.com/one";
  const docs = "\n\n[docs]: https://example.com/docs";
  for (const [md, want, ...hrefs] of [
    ["See [the docs][1], [Docs][] or [docs]." + one + '\n[docs]: https://example.com/docs "Title"', "P(See A(the docs), A(Docs) or A(docs).)", "one", "docs", "docs"],
    // The name ignores case and the kind of blank.
    ["[a][My  NAME]\n\n[my name]: https://example.com/a", "P(A(a))", "a"],
    ["[my\nname]\n\n[ My Name ]: https://example.com/a", "P(A(my name))", "a"],
    ["[a **b**][1]" + one, "P(A(a STRONG(b)))", "one"],
    ["**[docs]**" + docs, "P(STRONG(A(docs)))", "docs"],
    ["[see [1]][docs]" + docs, "P(A(see [1]))", "docs"],
    ["[a\\]b][1]" + one, "P(A(a]b))", "one"],
    // The first address of a name counts.
    ["[1]" + one + "\n[1]: https://example.com/two", "P(A(1))", "one"],
    // Definitions first, next to other text, and in every kind of block.
    ["[1]: https://example.com/one\n[a][1]", "P(A(a))", "one"],
    ["- [a][1]\n- b" + one, "UL(LI(A(a))LI(b))", "one"],
    ["> [a][1]" + one, "BLOCKQUOTE(P(A(a)))", "one"],
    ["# [a][1]" + one, "H1(A(a))", "one"],
    ["[a][1]\n\n> [1]: https://example.com/one\n> b", "P(A(a))BLOCKQUOTE(P(b))", "one"],
    ["[a][1]\n\n- b\n\n  [1]: https://example.com/one", "P(A(a))UL(LI(b))", "one"],
    // The address and the title can have lines of their own.
    ["[a][1]\n\n[1]:\n  <https://example.com/one>\n  'A title'\nb", "P(A(a))P(b)", "one"],
    ["[a][1]" + one + '\n"b" c', 'P(A(a))P("b" c)', "one"],
    ["[a][1]" + one + "\n---\nb", "P(A(a))HR()P(b)", "one"],
    ["[a][1]\n\n[1]: https://example.com/?a=1&amp;b=2 (Title)", "P(A(a))", "?a=1&b=2"],
    // Pictures are links to their address, as other pictures are.
    ["![Logo][1] ![docs]" + one + "\n[docs]: https://example.com/docs", "P(A(Logo) A(docs))", "one", "docs"],
    ["[![Logo][1]][docs]" + one + "\n[docs]: https://example.com/docs", "P(A(Logo))", "docs"],
    ["![][1] [![][1]][docs]" + one + "\n[docs]: https://example.com/docs", "P(A(https://example.com/one) A(https://example.com/one))", "one", "docs"],
    // Names without an address stay as they are written.
    ["[none][x] [none][] [none] ![none]" + one, "P([none][x] [none][] [none] ![none])"],
    ["[docs][x] and [x][docs]" + docs, "P([docs][x] and A(x))", "docs"],
    ["[**b**] [x](y) [docs](https://example.com/z)" + docs, "P([STRONG(b)] [x](y) A(docs))", "z"],
    ["\\[docs] `[docs]` a[^1]" + docs, "P([docs] CODE([docs]) a[^1])"],
    // Not definitions: footnotes, code, the middle of a paragraph, more text behind the title.
    ["a[^1]\n\n[^1]: https://example.com/one", "P(a[^1])P([^1]: A(https://example.com/one))", "one"],
    ["[1]\n\n```\n[1]: https://example.com/one\n```", "P([1])PRE(CODE([1]: https://example.com/one))"],
    ["[1]\n\n    [1]: https://example.com/one", "P([1])PRE(CODE([1]: https://example.com/one))"],
    ["a\n[1]: https://example.com/one", "P(a [1]: A(https://example.com/one))", "one"],
    ['[1]: https://example.com/one "b" c', 'P([1]: A(https://example.com/one) "b" c)', "one"],
    ["[1]:\n\nhttps://example.com/one", "P([1]:)P(A(https://example.com/one))", "one"],
    ["[1]:\n- a", "P([1]:)UL(LI(a))"],
    // An address that is not opened is shown, with the text that names it.
    ["[a][1] [b][2]\n\n[1]: javascript:alert(1)\n[2]: ./b.md", "P([a][1] [b][2])P([1]: javascript:alert(1) [2]: ./b.md)"],
    ["[a][1] [b][2] [c][3]\n\n[1]: https://example.com/one\n[2]: ./b.md\n[3]: https://example.com/c", "P(A(a) [b][2] A(c))P([2]: ./b.md)", "one", "c"],
    ["[docs](./b.md)" + docs, "P([docs](./b.md))"],
    ["[a][1]\n\n[1]: &#106;avascript:alert(1)", "P([a][1])P([1]: javascript:alert(1))"],
  ]) {
    const frag = Text.parseMarkdownToNodes(md, fakeDoc);
    assert.equal(frag.children.map(shape).join(""), want, md);
    assert.deepEqual(links(frag).map((a) => a.href.replace(/^https:\/\/example\.com\//, "")), hrefs, md);
  }
});

check("HTML comments are hidden, except in code", () => {
  for (const [md, want] of [
    ["a <!-- x --> b", "P(a  b)"],
    ["# T <!-- x -->", "H1(T )"],
    ["<!-- x -->", ""],
    ["<!-- x --> **b**", "P(STRONG(b))"],
    ["a <!-- *x --> *b*", "P(a  EM(b))"],
    ["a <!-- x\ny --> b", "P(a  b)"],
    ["<!-- x\n\n- y\n\n```\n-->\nb", "P(b)"],
    ["a\n<!-- x\n\ny -->\nb", "P(a)P(b)"],
    ["- a\n<!-- x\n\ny -->\n- b", "UL(LI(a))UL(LI(b))"],
    ["- a\n  <!-- x -->\n  b", "UL(LI(P(a)P(b)))"],
    ["> a\n> <!-- x -->", "BLOCKQUOTE(P(a))"],
    ["<!-->a", "P(a)"],
    ["<!-- a -->    <!-- b\n\nc --> d", "P(d)"],
    ["<!-- a\nb -->    x <!-- y -->", "P(x )"],
    ["> a\n<!-- x\n\ny -->\nb", "BLOCKQUOTE(P(a))P(b)"],
    // Text behind a comment stays text.
    ["<!-- a --> b  \nc", "P(b\nc)"],
    ["<!-- a --> ---", "P(---)"],
    ["<!-- a --> ```\nb\n\n# T", "P(``` b)H1(T)"],
    ["<!-- a --> # b\n- c", "P(# b)UL(LI(c))"],
    ["a \\<!-- b --> c", "P(a <!-- b --> c)"],
    // Code keeps them.
    ["`<!-- x -->`", "P(CODE(<!-- x -->))"],
    ["`<!--` a `-->`", "P(CODE(<!--) a CODE(-->))"],
    ["```\n<!-- x -->\n```", "PRE(CODE(<!-- x -->))"],
    ["- a\n\n  ```\n  <!-- x -->\n  ```", "UL(LI(aPRE(CODE(<!-- x -->))))"],
    ["    a <!-- x -->", "PRE(CODE(a <!-- x -->))"],
    ["a\n\n\t<!-- x -->\n\tcode", "P(a)PRE(CODE(<!-- x -->\ncode))"],
    // Without an end it is text, and so is one that an empty line cuts off.
    ["<!-- a\n\nb", "P(<!-- a)P(b)"],
    ["a\n<!-- b\nc", "P(a <!-- b c)"],
    ["a <!-- b\n\nc --> d", "P(a <!-- b)P(c --> d)"],
  ]) assert.equal(show(md), want, md);
  const table = Text.parseMarkdownToNodes("| a |\n|---|\n| b |\n<!-- x | y -->", fakeDoc);
  assert.equal(table.textContent, "ab");
});

check("odd Markdown ends and loses no text", () => {
  for (const md of ["- ", "-", ">", "> > > x", "```\nopen", "| a |", "a\n---", "1) x\n- y", "**", "[a](b", "#", "- a\n\n\n      deep", "<!--", "- <!--\n\n-->"]) Text.parseMarkdownToNodes(md, fakeDoc);
  const long = "> ".repeat(200) + "x";
  assert.ok(Text.parseMarkdownToNodes(long, fakeDoc).textContent.endsWith("x"));
  const started = Date.now();
  Text.parseMarkdownToNodes("*a ".repeat(4000) + "\n\n" + "[".repeat(4000) + "\n\n" + "`".repeat(4000), fakeDoc);
  Text.parseMarkdownToNodes("&".repeat(20000) + "&amp;".repeat(20000) + "\n\nhttps://example.com/" + "&gt;".repeat(20000), fakeDoc);
  Text.parseMarkdownToNodes("-->" + "<!-- ".repeat(20000) + "\n\n" + "<!-- x\n\n".repeat(20000), fakeDoc);
  Text.parseMarkdownToNodes("a <!-- x --> ".repeat(20000) + "\n\n" + "<!-- x -->\n".repeat(20000), fakeDoc);
  Text.parseMarkdownToNodes("[1] ".repeat(20000) + "[1][".repeat(4000) + "\n\n" + "[1]: https://example.com/\n".repeat(20000) + "[2]:" + " ".repeat(20000) + "x", fakeDoc);
  assert.ok(Date.now() - started < 3000, "slow: " + (Date.now() - started) + " ms");
});

check("code colours find comments, strings, numbers and words, not parts of them", () => {
  const kinds = (text, lang) => Text.codeTokens(text, lang).map(([k, a, b]) => k + ":" + text.slice(a, b));
  assert.deepEqual(kinds('x = "# no" # yes\nif 42: pass', "python"), ['string:"# no"', "comment:# yes", "word:if", "number:42", "word:pass"]);
  assert.deepEqual(kinds('{"a": "b", "c": true}', "json"), ['word:"a"', 'string:"b"', 'word:"c"', "word:true"]);
  assert.deepEqual(kinds('let u = "http://x"; // hi', "javascript"), ["word:let", 'string:"http://x"', "comment:// hi"]);
  assert.deepEqual(kinds("just 1 text", "plain"), []);
});

check("shell ${#name} is not a comment, other hash languages keep theirs", () => {
  const kinds = (text, lang) => Text.codeTokens(text, lang).map(([k, a, b]) => k + ":" + text.slice(a, b));
  assert.deepEqual(kinds("n=${#files[@]}; echo done", "shell"), ["word:echo", "word:done"]);
  assert.deepEqual(kinds("${name#prefix} $#", "shell"), []);
  for (const value of ["${path##*/}", "${path/#x/y}", "${path//#/y}", "${!#}", "http://a/#top"]) {
    assert.deepEqual(kinds("v=" + value + "; echo done", "shell"), ["word:echo", "word:done"], value);
  }
  for (const prefix of ["", " ", "echo a;", "(", "echo a |", "echo a &&"]) {
    const text = prefix + "# comment";
    assert.equal(kinds(text, "shell").at(-1), "comment:# comment", text);
  }
  assert.deepEqual(kinds("if x; then { # start", "shell"), ["word:if", "word:then", "comment:# start"]);
  assert.deepEqual(kinds("echo ${#a[@]} # real", "shell"), ["word:echo", "comment:# real"]);
  for (const lang of ["python", "yaml", "ini"]) {
    assert.deepEqual(kinds("x = y # c", lang), ["comment:# c"], lang);
    assert.deepEqual(kinds("${#x}", lang), ["comment:#x}"], lang);
  }
});

check("a CSV file gets column letters, and numbers on the right", () => {
  const sheet = Text.csvSheet([["Nama", "Nilai"], ["Ana", "Rp 1.250,50"], ["Budi", "12 Mei"]]);
  assert.deepEqual(sheet.cols.map((c) => c.name), ["A", "B"]);
  assert.equal(sheet.rows[1].cells[1].align, "right");
  assert.equal(sheet.rows[2].cells[1].align, undefined);
  assert.equal(Text.csvSheet([Array(28).fill("x")]).cols[27].name, "AB");
  const [wide] = Text.columnWidths({ cols: [{ width: 20 }], rows: [{ cells: [{ t: "1.234.567.890", align: "right" }] }] });
  assert.ok(wide > 90, "a number is never cut off");
});

check("spreadsheet cells are underlined and struck through", () => {
  const cells = [{ t: "Plain" }, { t: "Link", underline: true }, { t: "Done", strike: true }, { t: "Both", underline: true, strike: true }];
  const had = globalThis.document;
  globalThis.document = fakeDoc;
  let table;
  try {
    table = Text.renderSheet({ cols: ["A", "B", "C", "D"].map((name) => ({ name })), rows: [{ n: 1, cells }] }, () => {}).node;
  } finally {
    globalThis.document = had;
  }
  const row = table.children.at(-1).children[0];
  const lines = row.children.slice(1).map((td) => [td.textContent, td.style.textDecoration]);
  assert.deepEqual(lines, [["Plain", undefined], ["Link", "underline"], ["Done", "line-through"], ["Both", "underline line-through"]]);
});

check("pages take the size of the section that ends after them", () => {
  const p = (t) => ({ kind: "paragraph", t });
  const a4 = { kind: "section", width_pt: 595 };
  const wide = { kind: "section", width_pt: 842 };
  const pages = Pages.splitPages([p(1), { kind: "page_break" }, p(2), a4, { kind: "page_break" }, p(3), wide, { kind: "page_break" }]);
  assert.deepEqual(pages.map((x) => [x.blocks.length, x.setup.width_pt]), [[1, 595], [1, 595], [1, 842]]);
  assert.equal(Pages.splitPages([])[0].setup.width_pt, 595.3);
});

check("a tab goes to its stop, the hanging indent, or the next default stop", () => {
  const stops = [{ pos_pt: 100, align: "left" }, { pos_pt: 200, align: "right" }];
  assert.equal(Pages.nextStop(20, stops, 0, 36).pos_pt, 100);
  assert.equal(Pages.nextStop(20, stops, 36, 36).pos_pt, 36);
  assert.equal(Pages.nextStop(150, stops, 36, 36).align, "right");
  assert.equal(Pages.nextStop(210, stops, 36, 36).pos_pt, 216);
  assert.equal(Pages.nextStop(36, [], 36, 36).pos_pt, 72);
});

check("zoom steps stay on round values and inside their limits", () => {
  assert.equal(Preview.nextZoom(0.97, 1, 0.25, 4), 1);
  assert.equal(Preview.nextZoom(0.97, -1, 0.25, 4), 0.9);
  assert.equal(Preview.nextZoom(4, 1, 0.25, 4), 4);
  assert.equal(Preview.nextZoom(0.25, -1, 0.25, 4), 0.25);
});

check("search ignores case and does not overlap", () => {
  assert.deepEqual(Preview.findAll("Aku aku AKU", "aku", 10), [0, 4, 8]);
  assert.deepEqual(Preview.findAll("aaaa", "aa", 10), [0, 2]);
  assert.deepEqual(Preview.findAll("abc", "", 10), []);
});

check("Escape closes preview via Tauri command instead of WebView2 window.close()", () => {
  const src = readFileSync(new URL("./preview.js", import.meta.url), "utf8");
  assert.ok(src.includes('invoke("close_preview")'), "preview.js must invoke close_preview on Escape");
  assert.ok(!src.includes("window.close("), "preview.js must not call window.close() directly");
});

if (failures) { console.log(`\n${failures} preview test(s) failed`); process.exit(1); }
console.log("\nall preview tests passed");
