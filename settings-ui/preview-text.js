"use strict";
// Markdown, code and spreadsheets of the preview window. Builds nodes only, so
// nothing in a file can become HTML.
(function (root) {
  const tr = (s, args) => (typeof root.t === "function" ? root.t(s, args) : s);

  function safeHref(raw) {
    const trimmed = String(raw || "").trim();
    return /^(https?:|mailto:)/i.test(trimmed) ? trimmed : null;
  }

  // ------------------------------------------------------------ Markdown

  // The two alternatives start with disjoint characters. Consume one
  // balanced pair as a unit so a closing delimiter stays outside the URL.
  const ADDRESS = "(?:[^()\\s<>]|\\([^()\\s<>]*\\))+";
  const LABEL = "[^\\[\\]\\\\]|\\\\[\\s\\S]";
  const INLINE = new RegExp(
    [
      "\\\\([\\\\`*_{}\\[\\]()#+\\-.!~|<>&])", // 1 escaped sign
      "(`+)([\\s\\S]*?[^`])\\2(?!`)", // 2, 3 code
      "!\\[([^\\]]*)\\]\\(\\s*<?(" + ADDRESS + ")>?(?:\\s+[^)]*)?\\)", // 4, 5 image
      "\\[((?:[^\\[\\]]|\\[[^\\]]*\\])+)\\]\\(\\s*<?(" + ADDRESS + ")>?(?:\\s+[\"'(][^)]*)?\\)", // 6, 7 link
      "\\*\\*(?=\\S)([\\s\\S]*?\\S)\\*\\*(?!\\*)", // 8 bold
      "(?<![\\w_])__(?=\\S)([\\s\\S]*?\\S)__(?!\\w)", // 9 bold
      "~~(?=\\S)([\\s\\S]*?\\S)~~", // 10 struck
      "\\*(?=[^\\s*])([\\s\\S]*?[^\\s*])\\*(?!\\*)", // 11 italic
      "(?<![\\w_])_(?=[^\\s_])([\\s\\S]*?[^\\s_])_(?!\\w)", // 12 italic
      "<?(https?://" + ADDRESS + "(?<![.,:;!?\"'\\]]))>?", // 13 address
      "(<!--)", // 14 comment, inline() finds its end
      "(!?)\\[((?:" + LABEL + "|\\[(?:" + LABEL + ")*\\])*)\\](?:\\[((?:" + LABEL + ")*)\\])?", // 15, 16, 17 picture or link that names its address
    ].join("|"),
    "g",
  );

  // The usual names. Any other name stays as it is written.
  const ENTITIES = new Map(
    Object.entries({
      amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: "\u00a0", ensp: "\u2002", emsp: "\u2003", thinsp: "\u2009", shy: "\u00ad",
      copy: "©", reg: "®", trade: "™", sect: "§", para: "¶", deg: "°", micro: "µ", middot: "·", bull: "•", hellip: "…",
      ndash: "–", mdash: "—", lsquo: "‘", rsquo: "’", sbquo: "‚", ldquo: "“", rdquo: "”", bdquo: "„", laquo: "«", raquo: "»",
      cent: "¢", pound: "£", yen: "¥", euro: "€", times: "×", divide: "÷", plusmn: "±", minus: "−", ne: "≠", le: "≤", ge: "≥",
      asymp: "≈", infin: "∞", frac12: "½", frac14: "¼", frac34: "¾", sup2: "²", sup3: "³",
      larr: "←", uarr: "↑", rarr: "→", darr: "↓", harr: "↔", check: "✓",
    }),
  );
  const ENTITY = /&(?:#(\d{1,7})|#[xX]([\da-fA-F]{1,6})|([a-z]{2,6}\d{0,2}));/g;

  /** The characters behind `&amp;`, `&#38;` and `&#x26;`. */
  function decodeEntities(text) {
    return text.replace(ENTITY, (whole, dec, hex, name) => {
      if (name) return ENTITIES.get(name) ?? whole;
      const code = dec ? parseInt(dec, 10) : parseInt(hex, 16);
      const valid = code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code <= 0xdfff);
      return valid ? String.fromCodePoint(code) : "\ufffd";
    });
  }

  /** Where a bare address ends. As in GitHub, characters right behind it are text: `&lt;https://example.com&gt;`. */
  function addressEnd(text, to) {
    if (text[to] !== ";") return to;
    for (let end = to + 1; ; ) {
      const m = /&#?\w+;$/.exec(text.slice(Math.max(0, end - 10), end));
      if (!m || decodeEntities(m[0]) === m[0]) return Math.min(end, to);
      end -= m[0].length;
    }
  }

  // A decoded blank must not end the address.
  const cleanAddress = (raw) => decodeEntities(raw).replace(/[\s\x00-\x1f]/g, encodeURIComponent);

  // `[name]: address "title"`, on up to three lines. `[^name]` is a footnote.
  const GAP = "(?:[ \\t]+(?:\\n[ \\t]*)?|\\n[ \\t]*)";
  const DEFINITION = new RegExp(
    "^ {0,3}\\[(?!\\^)((?:" + LABEL + ")+)\\]:" + GAP + "?(?:<([^<>\\n]*)>|([^\\s<]\\S*))" +
      "(?:" + GAP + "(?:\"(?:[^\"\\\\]|\\\\.)*\"|'(?:[^'\\\\]|\\\\.)*'|\\((?:[^()\\\\]|\\\\.)*\\)))?[ \\t]*$",
  );
  // The same name in another case or with other blanks is the same name.
  const nameKey = (name) => name.trim().replace(/\s+/g, " ").toLowerCase().toUpperCase();

  /** `refs.names` has the addresses that `[text][name]` can name. */
  function inline(parent, text, doc, onLink, refs) {
    if (refs.collect) return;
    let cursor = 0;
    let open = false;
    // Decoded only here, so a decoded sign is text and never Markdown.
    const addText = (raw) => parent.appendChild(doc.createTextNode(decodeEntities(raw)));
    const add = (tag, inner, plain) => {
      const node = doc.createElement(tag);
      if (plain) node.textContent = inner;
      else inline(node, inner, doc, onLink, tag === "a" ? { names: refs.names, inLink: true } : refs);
      parent.appendChild(node);
      return node;
    };
    const link = (label, raw, whole) => {
      const address = cleanAddress(raw);
      const href = safeHref(address);
      if (!href) {
        addText(whole);
        return;
      }
      const a = label === raw ? add("a", address, true) : add("a", label);
      a.href = href;
      a.title = href;
      a.addEventListener("click", (e) => {
        e.preventDefault();
        if (typeof onLink === "function") onLink(href);
      });
    };
    // Its own copy: inline() calls itself, and the calls must not share a position.
    const signs = new RegExp(INLINE);
    for (let m; (m = signs.exec(text)); ) {
      if (m.index < cursor) continue;
      if (m[14]) {
        // `<!-->` is a whole comment too. Without an end it is text.
        const end = open ? -1 : text.indexOf("-->", m.index + 2);
        if (end < 0) {
          open = true;
          continue;
        }
        if (m.index > cursor) addText(text.slice(cursor, m.index));
        cursor = signs.lastIndex = end + 3;
        continue;
      }
      let named;
      if (m[16] !== undefined) {
        // `[name](` has an address of its own, even if it is not one to open.
        const own = m[17] === undefined && text[signs.lastIndex] === "(";
        if (!own && (m[15] || (m[16] && !refs.inLink))) named = refs.names.get(nameKey(m[17] || m[16]));
        if (!named) {
          // Only the bracket is text, there can be Markdown behind it.
          signs.lastIndex = m.index + 1;
          continue;
        }
      }
      if (m.index > cursor) addText(text.slice(cursor, m.index));
      cursor = m.index + m[0].length;
      const bold = m[8] ?? m[9];
      const italic = m[11] ?? m[12];
      if (m[1] !== undefined) parent.appendChild(doc.createTextNode(m[1]));
      else if (m[3] !== undefined) add("code", m[3].replace(/^ (.+) $/, "$1"), true);
      // Pictures are not in the file and fetching them would tell their server.
      else if (m[5] !== undefined) link(m[4] || m[5], m[5], m[0]);
      else if (m[7] !== undefined) link(m[6], m[7], m[0]);
      else if (named && refs.inLink) m[16] ? inline(parent, m[16], doc, onLink, refs) : addText(named);
      else if (named) link(m[16] || named, named, m[0]);
      else if (bold !== undefined) add("strong", bold);
      else if (m[10] !== undefined) add("del", m[10]);
      else if (italic !== undefined) add("em", italic);
      else {
        const from = m.index + m[0].indexOf(m[13]);
        cursor = addressEnd(text, cursor);
        const address = text.slice(from, Math.min(cursor, from + m[13].length));
        link(address, address, text.slice(m.index, cursor));
      }
    }
    if (cursor < text.length) addText(text.slice(cursor));
  }

  function tableRow(line) {
    const inner = line.trim().replace(/^\|/, "").replace(/(?<!\\)\|$/, "");
    return inner.split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));
  }

  const CODE_INDENT = /^(?: {4}| {0,3}\t)/;
  const FENCE = /^\s{0,3}(`{3,}|~{3,})\s*([^`]*)$/;
  const RULE = /^\s{0,3}([-*_])\s*(?:\1\s*){2,}$/;
  const HEAD = /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/;
  const ITEM = /^(\s*)([-*+]|\d{1,9}[.)])\s+(.*)$/;
  const COMMENT = /^ {0,3}<!--/;
  const UNDER = /^\s{0,3}(=+|-+)\s*$/;
  const DIVIDER = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/;

  function parseMarkdownToNodes(md, doc, onLink) {
    const lines = String(md || "").replace(/\r\n?/g, "\n").split("\n");
    const refs = { names: new Map(), collect: true };
    // A link can come before its address, and in another block. So the first
    // round only collects the addresses.
    if (lines.some((l) => l.includes("]:"))) blocks(lines, doc, onLink, 0, refs);
    refs.collect = false;
    return blocks(lines, doc, onLink, 0, refs);
  }

  function blocks(source, doc, onLink, depth, refs) {
    const frag = doc.createDocumentFragment();
    const lines = source.slice();
    const add = (tag, text) => {
      const node = doc.createElement(tag);
      if (text !== undefined) inline(node, text, doc, onLink, refs);
      frag.appendChild(node);
      return node;
    };
    const addCode = (code) => {
      const node = doc.createElement("code");
      node.textContent = code.join("\n");
      add("pre").appendChild(node);
    };
    // The line that ends the comment at the start of line `n`, or -1. Such a
    // comment may have empty lines in it.
    let open = false;
    const commentEnd = (n) => {
      if (open || !COMMENT.test(lines[n])) return -1;
      if (lines[n].indexOf("-->", lines[n].indexOf("<!--") + 2) >= 0) return n;
      for (let end = n + 1; end < lines.length; end++) if (lines[end].includes("-->")) return end;
      open = true;
      return -1;
    };
    const startsBlock = (n) => FENCE.test(lines[n]) || HEAD.test(lines[n]) || ITEM.test(lines[n]) || /^\s{0,3}>/.test(lines[n]) || commentEnd(n) >= 0;
    // The line behind the address that line `n` gives a name, or `n`. An
    // address that is not opened stays in the text, where it can be read.
    const definition = (n) => {
      if (!/^ {0,3}\[[^^]/.test(lines[n])) return n;
      let found = n;
      let text = lines[n];
      for (let end = n + 1; ; end++) {
        const m = DEFINITION.exec(text);
        const address = m && (m[2] ?? m[3]);
        if (m && safeHref(cleanAddress(address))) {
          const key = nameKey(m[1]);
          if (key && !refs.names.has(key)) refs.names.set(key, address);
          if (key) found = end;
        }
        if (end > n + 2 || end >= lines.length || !lines[end].trim() || (!CODE_INDENT.test(lines[end]) && (UNDER.test(lines[end]) || startsBlock(end)))) return found;
        text += "\n" + lines[end];
      }
    };
    // The paragraph from line `i` on. Returns the line behind it.
    const paragraph = (i) => {
      const text = [lines[i].trim()];
      let tag = "p";
      for (i++; i < lines.length && lines[i].trim(); i++) {
        // An indented line cannot interrupt a paragraph, even if it starts with a list marker.
        if (!CODE_INDENT.test(lines[i])) {
          const under = UNDER.exec(lines[i]);
          if (under) {
            tag = under[1][0] === "=" ? "h1" : "h2";
            i++;
            break;
          }
          if (startsBlock(i)) break;
          // Behind an address that is not opened there can be more of them.
          if (DEFINITION.test(lines[i - 1]) && definition(i) > i) break;
        }
        // Two spaces or a backslash at the end ask for a new line.
        const hard = / {2,}$|\\$/.test(lines[i - 1]);
        text.push((hard ? "\n" : " ") + lines[i].trim());
      }
      add(tag, text.join("").replace(/\\\n/g, "\n"));
      return i;
    };
    let i = 0;
    // A block of settings in front of the text, as note apps write it.
    if (!depth && lines[0] === "---") {
      const end = lines.indexOf("---", 1);
      if (end > 0 && end < 60) i = end + 1;
    }
    while (i < lines.length) {
      const line = lines[i];
      if (!line.trim()) {
        i++;
        continue;
      }
      if (CODE_INDENT.test(line)) {
        const code = [];
        for (; i < lines.length; i++) {
          const indent = CODE_INDENT.exec(lines[i]);
          if (indent) code.push(lines[i].slice(indent[0].length));
          else if (!lines[i].trim()) code.push("");
          else break;
        }
        // Blank lines count only between lines of code.
        while (code.length && !code[code.length - 1].trim()) code.pop();
        addCode(code);
        continue;
      }
      let m = FENCE.exec(line);
      if (m) {
        const code = [];
        const mark = m[1];
        for (i++; i < lines.length && !(lines[i].trim().startsWith(mark) && /^[`~]+$/.test(lines[i].trim())); i++) code.push(lines[i]);
        i++;
        addCode(code);
        continue;
      }
      const end = commentEnd(i);
      if (end >= 0) {
        const from = end === i ? line.indexOf("<!--") + 2 : 0;
        lines[end] = lines[end].slice(lines[end].indexOf("-->", from) + 3).trimStart();
        // What is left on that line is text, never a new block.
        i = lines[end] && !COMMENT.test(lines[end]) ? paragraph(end) : end;
        continue;
      }
      if (RULE.test(line)) {
        add("hr");
        i++;
        continue;
      }
      m = HEAD.exec(line);
      if (m) {
        add("h" + m[1].length, m[2]);
        i++;
        continue;
      }
      if (/^\s{0,3}>/.test(line)) {
        const quote = [];
        for (; i < lines.length && lines[i].trim() && commentEnd(i) < 0; i++) quote.push(lines[i].replace(/^\s{0,3}>\s?/, ""));
        const node = add("blockquote");
        if (depth < 12) node.appendChild(blocks(quote, doc, onLink, depth + 1, refs));
        else inline(node, quote.join("\n"), doc, onLink, refs);
        continue;
      }
      m = ITEM.exec(line);
      if (m && depth < 12) {
        i = list(frag, lines, i, doc, onLink, depth, refs);
        continue;
      }
      const after = definition(i);
      if (after > i) {
        i = after;
        continue;
      }
      if (line.includes("|") && i + 1 < lines.length && lines[i + 1].includes("-") && DIVIDER.test(lines[i + 1])) {
        const head = tableRow(line);
        const align = tableRow(lines[i + 1]).map((c) => (/^:-+:$/.test(c) ? "center" : /-:$/.test(c) ? "end" : ""));
        const wrap = add("div");
        wrap.className = "pv-table-wrap";
        const table = doc.createElement("table");
        table.className = "pv-table";
        const row = (cells, tag) => {
          const tr = doc.createElement("tr");
          head.forEach((_, c) => {
            const cell = doc.createElement(tag);
            if (align[c]) cell.className = "is-" + align[c];
            inline(cell, cells[c] || "", doc, onLink, refs);
            tr.appendChild(cell);
          });
          return tr;
        };
        const thead = doc.createElement("thead");
        thead.appendChild(row(head, "th"));
        const tbody = doc.createElement("tbody");
        for (i += 2; i < lines.length && lines[i].includes("|") && lines[i].trim() && commentEnd(i) < 0; i++) tbody.appendChild(row(tableRow(lines[i]), "td"));
        table.appendChild(thead);
        table.appendChild(tbody);
        wrap.appendChild(table);
        continue;
      }
      i = paragraph(i);
    }
    return frag;
  }

  function list(parent, lines, i, doc, onLink, depth, refs) {
    const first = ITEM.exec(lines[i]);
    const indent = first[1].length;
    const ordered = /\d/.test(first[2]);
    const node = doc.createElement(ordered ? "ol" : "ul");
    if (ordered && parseInt(first[2], 10) !== 1) node.start = parseInt(first[2], 10);
    while (i < lines.length) {
      const m = ITEM.exec(lines[i]);
      if (!m || m[1].length < indent || /\d/.test(m[2]) !== ordered) break;
      // Everything further in than the item's own text belongs to it.
      const inner = [m[3]];
      const own = m[1].length + m[2].length + 1;
      for (i++; i < lines.length; i++) {
        const l = lines[i];
        const item = ITEM.exec(l);
        const deep = /^\s*/.exec(l)[0].length;
        if (!l.trim()) {
          const next = lines.slice(i + 1).find((x) => x.trim());
          if (next === undefined || /^\s*/.exec(next)[0].length <= m[1].length) break;
          inner.push("");
        } else if (item && item[1].length <= m[1].length) break;
        else if (!item && !deep && (HEAD.test(l) || FENCE.test(l) || RULE.test(l) || COMMENT.test(l) || inner[inner.length - 1] === "")) break;
        else inner.push(l.slice(Math.min(deep, own)));
      }
      while (i < lines.length && !lines[i].trim()) i++;
      const li = doc.createElement("li");
      const task = /^\[([ xX])\]\s+/.exec(inner[0]);
      if (task) {
        inner[0] = inner[0].slice(task[0].length);
        const box = doc.createElement("input");
        box.type = "checkbox";
        box.checked = task[1] !== " ";
        box.disabled = true;
        li.className = "is-task";
        li.appendChild(box);
      }
      const content = blocks(inner, doc, onLink, depth + 1, refs);
      const kids = [...content.childNodes];
      // A short item is its text, not a paragraph with its own space.
      if (kids.length && kids[0].tagName === "P" && kids.filter((k) => k.tagName === "P").length === 1) {
        for (const k of [...kids[0].childNodes]) li.appendChild(k);
        kids.shift();
      }
      for (const k of kids) li.appendChild(k);
      node.appendChild(li);
    }
    parent.appendChild(node);
    return i;
  }

  // ---------------------------------------------------------------- code

  const WORDS = {
    clike: "abstract as async await base bool boolean break byte case catch char class const constexpr continue default delete do double echo else enum explicit extends extern final finally float for foreach fun function get goto if implements import in inline int interface internal is let long namespace new null nullptr object operator out override package private protected public readonly record ref return sealed set short signed sizeof static string struct super switch template this throw throws true false try typedef typename union unsigned use using val var virtual void volatile when where while yield",
    python: "and as assert async await break case class continue def del elif else except False finally for from global if import in is lambda match None nonlocal not or pass raise return self True try while with yield",
    rust: "as async await box break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while",
    go: "break case chan const continue default defer else fallthrough false for func go goto if import interface iota map nil package range return select struct switch true type var",
    sql: "add all alter and as asc between by case check column constraint create cross database default delete desc distinct drop else end exists foreign from full group having if in index inner insert into is join key left like limit not null offset on or order outer primary references right select set table then union unique update values view when where with",
    shell: "break case do done echo elif else esac exit export fi for function if in local param return set then until while",
    json: "true false null",
  };
  const ALIAS = { javascript: "clike", typescript: "clike", css: "", xml: "", yaml: "json", ini: "json", plain: null };

  /** Where comments, strings, numbers and keywords are: `[kind, from, to]`. */
  function codeTokens(text, language) {
    const name = language in ALIAS ? ALIAS[language] : language;
    if (name === null || name === undefined) return [];
    const hash = ["python", "shell", "yaml", "ini"].includes(language);
    const slash = ["clike", "javascript", "typescript", "rust", "go", "css"].includes(language);
    const comment = [
      // Shell comments start a word, after a blank or a shell operator.
      hash && (language === "shell" ? "(?<![^ \\t\\n;|&()<>])#[^\\n]*" : "(?<![\\w$&])#[^\\n]*"),
      language === "ini" && "^\\s*;[^\\n]*",
      slash && "\\/\\*[\\s\\S]*?\\*\\/",
      slash && language !== "css" && "(?<!:)\\/\\/[^\\n]*",
      language === "sql" && "--[^\\n]*|\\/\\*[\\s\\S]*?\\*\\/",
      language === "xml" && "<!--[\\s\\S]*?-->",
    ].filter(Boolean);
    const string = [
      language === "python" && '"""[\\s\\S]*?"""|\'\'\'[\\s\\S]*?\'\'\'',
      '"(?:\\\\.|[^"\\\\\\n])*"',
      !["json", "rust"].includes(language) && "'(?:\\\\.|[^'\\\\\\n])*'",
      ["javascript", "typescript", "go"].includes(language) && "`(?:\\\\.|[^`\\\\])*`",
    ].filter(Boolean);
    const words = (WORDS[name] || "").split(" ").filter(Boolean);
    const word = language === "xml" ? "<\\/?[\\w:.-]+|\\/?>" : words.length ? "\\b(?:" + words.join("|") + ")\\b" : "(?!)";
    const re = new RegExp(
      "(" + (comment.join("|") || "(?!)") + ")|(" + string.join("|") + ")|(\\b(?:0x[\\da-fA-F]+|\\d[\\d_]*(?:\\.\\d+)?(?:[eE][+-]?\\d+)?)\\b)|(" + word + ")",
      language === "sql" ? "gim" : "gm",
    );
    const out = [];
    for (const m of text.matchAll(re)) {
      if (!m[0]) continue;
      let kind = m[1] ? "comment" : m[2] ? "string" : m[3] ? "number" : "word";
      // A key in JSON is a name, not a value.
      if (kind === "string" && language === "json" && /^\s*:/.test(text.slice(m.index + m[0].length, m.index + m[0].length + 20))) kind = "word";
      out.push([kind, m.index, m.index + m[0].length]);
      if (out.length >= 20000) break;
    }
    return out;
  }

  function renderCode(text, language) {
    const wrap = document.createElement("div");
    wrap.className = "pv-code-wrap";
    wrap.dir = "ltr";
    const code = document.createElement("pre");
    code.className = "pv-code";
    const body = text.endsWith("\n") ? text.slice(0, -1) : text;
    code.textContent = body;
    const count = body.split("\n").length;
    const gutter = document.createElement("pre");
    gutter.className = "pv-gutter";
    gutter.setAttribute("aria-hidden", "true");
    // The numbers are drawn from an attribute, so search and copy skip them.
    gutter.dataset.lines = Array.from({ length: count }, (_, i) => i + 1).join("\n");
    wrap.append(gutter, code);
    if (root.CSS && root.CSS.highlights && body && typeof root.Highlight === "function") {
      const node = code.firstChild;
      const kinds = { comment: [], string: [], number: [], word: [] };
      for (const [kind, from, to] of codeTokens(body.slice(0, 400000), language)) {
        const range = new StaticRange({ startContainer: node, startOffset: from, endContainer: node, endOffset: to });
        kinds[kind].push(range);
      }
      for (const kind of Object.keys(kinds)) {
        const marks = new root.Highlight();
        for (const r of kinds[kind]) marks.add(r);
        root.CSS.highlights.set("code-" + kind, marks);
      }
    }
    return wrap;
  }

  // -------------------------------------------------------------- sheets

  const NUMBER = /^\s*[-+(]?\s*(?:Rp|[$€£R]+)?\s*\d[\d.,\s]*%?\)?\s*$/;

  /** Rows of plain text as a sheet, numbers to the right. */
  function csvSheet(rows) {
    const width = rows.reduce((m, r) => Math.max(m, r.length), 0);
    const name = (c) => (c < 26 ? "" : name(Math.floor(c / 26) - 1)) + String.fromCharCode(65 + (c % 26));
    return {
      name: "",
      cols: Array.from({ length: width }, (_, c) => ({ name: name(c) })),
      rows: rows.map((r, i) => ({
        n: i + 1,
        cells: r.map((t) => ({ t, align: NUMBER.test(t) && t.length < 25 ? "right" : undefined, bold: i === 0 })),
      })),
    };
  }

  function columnWidths(sheet) {
    const need = sheet.cols.map(() => 0);
    const number = sheet.cols.map(() => 0);
    for (const row of sheet.rows.slice(0, 400)) {
      row.cells.forEach((c, i) => {
        if (!c.t || c.cols > 1 || i >= need.length) return;
        const size = Math.max(...c.t.split("\n").map((l) => l.length)) * 7.4 + 18;
        need[i] = Math.max(need[i], size);
        if (c.align === "right") number[i] = Math.max(number[i], size);
      });
    }
    // Long text may be cut off, a number never.
    return sheet.cols.map((c, i) => Math.round(Math.max(c.width || Math.min(Math.max(need[i], 64), 320), Math.min(number[i], 320))));
  }

  function renderSheet(sheet, onCell) {
    const table = document.createElement("table");
    table.className = "pv-sheet";
    table.dir = "ltr";
    const widths = columnWidths(sheet);
    const last = sheet.rows.length ? sheet.rows[sheet.rows.length - 1].n : 0;
    const first = Math.max(38, String(last).length * 9 + 16);
    table.style.width = widths.reduce((a, b) => a + b, first) + "px";
    const group = document.createElement("colgroup");
    for (const w of [first, ...widths]) {
      const col = document.createElement("col");
      col.style.width = w + "px";
      group.appendChild(col);
    }
    const head = document.createElement("thead");
    const letters = document.createElement("tr");
    letters.appendChild(document.createElement("th"));
    for (const c of sheet.cols) {
      const th = document.createElement("th");
      th.scope = "col";
      th.textContent = c.name;
      letters.appendChild(th);
    }
    head.appendChild(letters);
    const body = document.createElement("tbody");
    table.append(group, head, body);

    let done = 0;
    const addRows = (count) => {
      const part = document.createDocumentFragment();
      for (const row of sheet.rows.slice(done, done + count)) {
        const tr = document.createElement("tr");
        const n = document.createElement("th");
        n.scope = "row";
        n.textContent = String(row.n);
        tr.appendChild(n);
        sheet.cols.forEach((_, i) => {
          const c = row.cells[i] || {};
          if (c.covered) return;
          const td = document.createElement("td");
          td.dataset.at = sheet.cols[i].name + row.n;
          if (c.cols > 1) td.colSpan = c.cols;
          if (c.rows > 1) td.rowSpan = c.rows;
          if (c.t) td.textContent = c.t;
          if (c.align) td.style.textAlign = c.align === "right" ? "end" : c.align;
          if (c.bold) td.style.fontWeight = "600";
          if (c.italic) td.style.fontStyle = "italic";
          const lines = [c.underline && "underline", c.strike && "line-through"].filter(Boolean);
          if (lines.length) td.style.textDecoration = lines.join(" ");
          if (c.bg) {
            td.style.backgroundColor = c.bg;
            td.style.color = c.color || (root.ZephPages && root.ZephPages.isDark(c.bg) ? "#fff" : "#1a1a1a");
          } else if (c.color) td.style.setProperty("--cell", c.color);
          const next = row.cells[i + 1];
          if (c.wrap) td.className = "is-wrap";
          else if (c.t && (c.align || c.cols > 1 || (next && (next.t || next.bg || next.covered)))) td.className = "is-cut";
          tr.appendChild(td);
        });
        part.appendChild(tr);
      }
      body.appendChild(part);
      done += count;
      return done < sheet.rows.length;
    };
    addRows(250);
    let timer = null;
    const more = () => {
      timer = addRows(250) && table.isConnected ? setTimeout(more, 16) : null;
    };
    if (done < sheet.rows.length) timer = setTimeout(more, 60);

    let active = null;
    const select = (td) => {
      if (!td) return;
      if (active) active.classList.remove("is-active");
      active = td;
      td.classList.add("is-active");
      onCell(td.dataset.at, td.textContent);
      td.scrollIntoView({ block: "nearest", inline: "nearest" });
    };
    table.addEventListener("click", (e) => select(e.target.closest("td")));
    return {
      node: table,
      /** All rows now, for a search through the whole sheet. */
      finish() {
        clearTimeout(timer);
        while (done < sheet.rows.length) addRows(1000);
      },
      move(dx, dy) {
        if (!active) return select(body.querySelector("td"));
        const tr = active.parentNode;
        const cells = [...tr.cells];
        let td = cells[cells.indexOf(active) + dx];
        if (dy) {
          const row = dy > 0 ? tr.nextElementSibling : tr.previousElementSibling;
          td = row && row.cells[Math.min(cells.indexOf(active), row.cells.length - 1)];
        }
        if (td && td.tagName === "TD") select(td);
      },
    };
  }

  const api = { parseMarkdownToNodes, codeTokens, renderCode, csvSheet, columnWidths, renderSheet, safeHref, tr };
  root.ZephText = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
