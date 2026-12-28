"use strict";
// Release notes (GitHub Markdown) shown as simple, safe elements.
//
// Only a small subset is understood: #-headings, "-"/"*" lists, paragraphs,
// fenced code, **bold**, *italic* and `code`. Everything is built with
// createElement + textContent, never by parsing HTML, so HTML written in a release body
// is shown as literal text and cannot run. Only a link to a person's GitHub
// profile stays a link, to credit them; any other keeps just its text, and an
// image (or a badge made of one) is dropped.
(function (root) {
  var PROFILE = /^https:\/\/github\.com\/([A-Za-z0-9-]{1,39})$/;

  function inline(text) {
    // images first (a badge is a link around an image), then links keep their text
    text = text.replace(/!\[[^\]]*\]\([^)]*\)/g, "").replace(/\[([^\]]*)\]\(([^)]*)\)/g, function (all, label, url) {
      return label && PROFILE.test(url) ? all : label;
    });
    var out = [], re = /(\*\*[^*]+\*\*|`[^`]+`|\*[^*\s][^*]*\*|\[[^\]]+\]\(https:[^)]+\))/g, last = 0, m;
    while ((m = re.exec(text))) {
      if (m.index > last) out.push({ t: "text", s: text.slice(last, m.index) });
      var tok = m[0];
      if (tok.startsWith("**")) out.push({ t: "b", s: tok.slice(2, -2) });
      else if (tok.startsWith("`")) out.push({ t: "code", s: tok.slice(1, -1) });
      else if (tok.startsWith("[")) {
        var cut = tok.lastIndexOf("](");
        out.push({ t: "a", s: tok.slice(1, cut), login: PROFILE.exec(tok.slice(cut + 2, -1))[1] });
      }
      else out.push({ t: "i", s: tok.slice(1, -1) });
      last = m.index + tok.length;
    }
    if (last < text.length) out.push({ t: "text", s: text.slice(last) });
    return out.filter(function (x) { return x.s !== ""; });
  }

  function parse(md) {
    var blocks = [], lines = String(md || "").replace(/\r\n?/g, "\n").split("\n"), para = [], list = null, fence = null;
    function flush() {
      if (para.length) { blocks.push({ k: "p", c: inline(para.join(" ")) }); para = []; }
      if (list) { blocks.push({ k: "ul", items: list }); list = null; }
    }
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i], m;
      if (fence) {
        if (/^\s*```/.test(line)) { blocks.push({ k: "pre", s: fence.join("\n") }); fence = null; }
        else fence.push(line);
        continue;
      }
      if (/^\s*```/.test(line)) { flush(); fence = []; continue; }
      if (!line.trim()) { flush(); continue; }
      if ((m = /^\s{0,3}#{1,6}\s+(.*?)\s*#*\s*$/.exec(line))) { flush(); blocks.push({ k: "h", c: inline(m[1]) }); continue; }
      if (/^\s{0,3}([-*_])(\s*\1){2,}\s*$/.test(line)) { flush(); continue; }
      if ((m = /^\s*[-*+]\s+(.*)$/.exec(line))) {
        if (para.length) { blocks.push({ k: "p", c: inline(para.join(" ")) }); para = []; }
        (list = list || []).push(inline(m[1]));
        continue;
      }
      if (list && /^\s{2,}\S/.test(line)) { // continuation of the previous bullet
        list[list.length - 1] = list[list.length - 1].concat(inline(" " + line.trim()));
        continue;
      }
      if (list) { blocks.push({ k: "ul", items: list }); list = null; }
      para.push(line.replace(/^\s*>\s?/, "").trim());
    }
    if (fence) blocks.push({ k: "pre", s: fence.join("\n") });
    flush();
    // a paragraph that was only an image or a badge is empty after inline(): drop it
    return blocks.filter(function (b) { return !(b.k === "p" && !b.c.length) && !(b.k === "h" && !b.c.length); });
  }

  function fill(doc, el, toks, openProfile) {
    toks.forEach(function (x) {
      if (x.t === "text") { el.appendChild(doc.createTextNode(x.s)); return; }
      var tag = x.t === "a" ? "a" : x.t === "b" ? "strong" : x.t === "i" ? "em" : "code";
      var n = doc.createElement(tag);
      n.textContent = x.s;
      if (x.t === "a") {
        n.href = "https://github.com/" + x.login;
        n.target = "_blank";
        n.rel = "noreferrer";
        if (openProfile) n.addEventListener("click", function (e) { e.preventDefault(); openProfile(x.login); });
      }
      el.appendChild(n);
    });
  }

  // `openProfile(login)` opens a profile where a page cannot follow links itself.
  function render(doc, container, md, openProfile) {
    while (container.firstChild) container.removeChild(container.firstChild);
    draw(doc, container, parse(md), openProfile);
  }

  function draw(doc, container, blocks, openProfile) {
    blocks.forEach(function (b) {
      var el;
      if (b.k === "h") { el = doc.createElement("h4"); fill(doc, el, b.c, openProfile); }
      else if (b.k === "p") { el = doc.createElement("p"); fill(doc, el, b.c, openProfile); }
      else if (b.k === "pre") { el = doc.createElement("pre"); el.tabIndex = 0; if (el.setAttribute) { el.setAttribute("role", "region"); el.setAttribute("aria-label", "Code"); } el.textContent = b.s; }
      else {
        el = doc.createElement("ul");
        b.items.forEach(function (it) { var li = doc.createElement("li"); fill(doc, li, it, openProfile); el.appendChild(li); });
      }
      container.appendChild(el);
    });
  }

  // The same notes for the About page: one part per heading, to open and close,
  // with the first one open. How to download and install Zeph is of no use inside
  // Zeph, and the people to thank stay in sight at the end.
  var SETUP = /^(install|updating)$/i, THANKS = /^(thanks|credits)$/i;
  function parts(doc, container, md, openProfile) {
    while (container.firstChild) container.removeChild(container.firstChild);
    var groups = [{ title: "", blocks: [] }], opened = false;
    parse(md).forEach(function (b) {
      if (b.k === "h") groups.push({ title: b.c.map(function (x) { return x.s; }).join(""), blocks: [] });
      else groups[groups.length - 1].blocks.push(b);
    });
    groups.sort(function (a, b) { return THANKS.test(a.title) - THANKS.test(b.title); });
    groups.forEach(function (g) {
      if (!g.blocks.length || SETUP.test(g.title)) return;
      var fold = g.title && !THANKS.test(g.title);
      var part = doc.createElement(fold ? "details" : "div");
      part.className = "note-part";
      if (g.title) {
        var head = doc.createElement(fold ? "summary" : "h4"), name = doc.createElement("span");
        name.textContent = g.title;
        head.appendChild(name);
        var items = g.blocks.reduce(function (n, b) { return n + (b.k === "ul" ? b.items.length : 0); }, 0);
        if (fold && items) {
          var count = doc.createElement("span");
          count.className = "note-count";
          count.textContent = items;
          head.appendChild(count);
        }
        part.appendChild(head);
      }
      if (fold && !opened) part.open = opened = true;
      draw(doc, part, g.blocks, openProfile);
      container.appendChild(part);
    });
  }

  var api = { parse: parse, inline: inline, render: render, parts: parts };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  else root.ReleaseNotes = api;
})(typeof window !== "undefined" ? window : globalThis);
