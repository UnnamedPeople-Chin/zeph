"use strict";
// Documents and slides of the preview window, drawn at their real size in points.
// Everything from the file goes in as text or a style value, never as HTML.
(function (root) {
  const PX = 96 / 72;
  const pt = (n) => Math.round(n * 100) / 100 + "pt";
  const tr = (s, args) => (typeof root.t === "function" ? root.t(s, args) : s);

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  const FALLBACK = {
    serif: '"Times New Roman", "Liberation Serif", Georgia, serif',
    mono: '"Cascadia Mono", Consolas, "Courier New", monospace',
    sans: 'Calibri, "Segoe UI", system-ui, Arial, sans-serif',
  };

  function fontStack(name, family) {
    const rest = FALLBACK[family] || FALLBACK.sans;
    return name ? '"' + String(name).replace(/["\\]/g, "") + '", ' + rest : rest;
  }

  // How tall a font draws one line by itself; Word and PowerPoint multiply that.
  const ratios = new Map();
  function lineRatio(font) {
    if (!ratios.has(font)) {
      const probe = el("span", "pv-probe", "Xg");
      probe.style.fontFamily = font;
      document.body.appendChild(probe);
      ratios.set(font, (probe.offsetHeight || 120) / 100);
      probe.remove();
    }
    return ratios.get(font);
  }

  function isDark(color) {
    const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})/i.exec(color || "");
    if (!m) return false;
    const [r, g, b] = m.slice(1).map((h) => parseInt(h, 16));
    return r * 0.299 + g * 0.587 + b * 0.114 < 110;
  }

  // ---------------------------------------------------------------- text

  function runNode(run, env) {
    const node = el(run.href ? "a" : "span");
    if (run.href) {
      node.href = run.href;
      node.title = run.href;
    }
    const s = node.style;
    if (run.bold) s.fontWeight = "700";
    if (run.italic) s.fontStyle = "italic";
    const lines = [run.underline && "underline", run.strike && "line-through"].filter(Boolean);
    if (lines.length) s.textDecoration = lines.join(" ");
    if (run.color) s.color = run.color;
    if (run.highlight) {
      s.backgroundColor = run.highlight;
      if (!run.color && isDark(run.highlight)) s.color = "#fff";
    }
    if (run.font || run.font_family) s.fontFamily = fontStack(run.font, run.font_family);
    const size = run.size_pt || env.size;
    s.fontSize = pt(run.vert ? size * 0.65 : size);
    if (run.vert) node.className = "pv-" + run.vert;
    if (run.caps === "all") s.textTransform = "uppercase";
    if (run.caps === "small") s.fontVariant = "small-caps";
    if (run.field) node.dataset.field = run.field;
    if (run.note) {
      node.dataset.note = run.note;
      node.title = run.note;
    }
    const parts = String(run.text || "").split("\t");
    parts.forEach((part, i) => {
      if (i) node.appendChild(el("span", "pv-tab"));
      if (part) node.appendChild(document.createTextNode(part));
    });
    return node;
  }

  function paragraph(p, env) {
    const node = el(p.level ? "h" + p.level : "p", "pv-p");
    node.dir = "auto";
    const s = node.style;
    const first = p.runs[0] || p.label || {};
    const size = p.runs.length ? first.size_pt || env.size : p.mark_pt || env.size;
    const font = fontStack(first.font || env.font, first.font_family || env.family);
    s.fontSize = pt(size);
    if (first.font) s.fontFamily = font;
    if (p.line_pt) s.lineHeight = pt(p.line_pt);
    else s.lineHeight = String(Math.round(lineRatio(font) * (p.line || 1) * 1000) / 1000);
    if (p.before_pt) s.marginBlockStart = pt(p.before_pt);
    if (p.after_pt) s.marginBlockEnd = pt(p.after_pt);
    if (p.left_pt) s.marginInlineStart = pt(p.left_pt);
    if (p.right_pt) s.marginInlineEnd = pt(p.right_pt);
    if (p.first_pt) s.textIndent = pt(p.first_pt);
    if (p.align) s.textAlign = p.align === "right" ? "end" : p.align;
    if (p.continues && p.align === "justify") s.textAlignLast = "justify";
    if (p.bg) {
      s.backgroundColor = p.bg;
      if (isDark(p.bg)) s.color = "#fff";
    }
    ["Top", "Right", "Bottom", "Left"].forEach((side, i) => {
      if (p.borders && p.borders[i]) {
        s["border" + side] = p.borders[i];
        s["padding" + side] = side === "Left" || side === "Right" ? "4pt" : "1pt";
      }
    });

    if (p.label) {
      const label = runNode(p.label, env);
      label.classList.add("pv-label");
      node.appendChild(label);
      if (!p.label_close) node.appendChild(el("span", "pv-tab"));
    }
    for (const run of p.runs) node.appendChild(runNode(run, env));
    // A line that is empty still takes its place.
    if (!node.textContent && !node.childNodes.length) node.appendChild(el("br"));
    if (node.querySelector(".pv-tab")) {
      env.tabbed.push({ node, p });
      // Stretched spaces would push the text off its tab stops.
      if (p.align === "justify") s.textAlign = "start";
    }
    return node;
  }

  /** Where a tab at `x` goes. All in points from the start of the text area. */
  function nextStop(x, stops, hanging, every) {
    const after = (stops || []).find((t) => t.pos_pt > x + 0.5);
    if (hanging > x + 0.5 && (!after || hanging <= after.pos_pt)) return { pos_pt: hanging, align: "left" };
    if (after) return after;
    return { pos_pt: (Math.floor((x + 0.5) / every) + 1) * every, align: "left" };
  }

  /** Gives every tab the width that takes its text to the stop, one tab of each
      paragraph at a time so the page is measured once per round. */
  function fitTabs(tabbed, every) {
    const jobs = tabbed
      .filter((j) => j.node.isConnected)
      .map((j) => ({ ...j, tabs: [...j.node.querySelectorAll(".pv-tab")], rtl: getComputedStyle(j.node).direction === "rtl" }));
    const range = document.createRange();
    for (let round = 0; jobs.some((j) => j.tabs.length > round); round++) {
      const widths = [];
      for (const { node, p, tabs, rtl } of jobs) {
        const tab = tabs[round];
        if (!tab) continue;
        const box = node.getBoundingClientRect();
        const at = tab.getBoundingClientRect();
        const start = p.left_pt || 0;
        const x = (rtl ? box.right - at.right : at.left - box.left) / PX + start;
        const stop = nextStop(x, p.tabs, p.first_pt < 0 || p.label ? start : 0, every);
        let width = stop.pos_pt - x;
        if (stop.align !== "left") {
          range.setStartAfter(tab);
          if (tabs[round + 1]) range.setEndBefore(tabs[round + 1]);
          else range.setEndAfter(node.lastChild);
          const line = [...range.getClientRects()].filter((r) => Math.abs(r.bottom - at.bottom) < at.height + 4);
          const text = line.reduce((sum, r) => sum + r.width, 0) / PX;
          // Nested boxes count twice, so ask the range itself when it is one line.
          const whole = range.getBoundingClientRect();
          const real = whole.height < at.height * 1.8 + 8 ? whole.width / PX : text;
          width -= stop.align === "right" ? real : real / 2;
        }
        widths.push([tab, Math.max(width, 2), stop.leader]);
      }
      for (const [tab, width, leader] of widths) {
        tab.style.width = pt(width);
        if (leader) tab.dataset.leader = leader;
      }
    }
  }

  // -------------------------------------------------------------- blocks

  function picture(image) {
    if (!image.data_url) {
      const box = el("span", "pv-missing", image.alt || tr("Imagem em um formato que não pode ser exibido"));
      if (image.width_pt) box.style.width = pt(image.width_pt);
      if (image.height_pt) box.style.minHeight = pt(image.height_pt);
      return box;
    }
    const img = el("img", "pv-doc-img");
    img.src = image.data_url;
    img.alt = image.alt || "";
    if (image.width_pt) img.style.width = pt(image.width_pt);
    if (image.width_pt && image.height_pt) img.style.aspectRatio = image.width_pt + " / " + image.height_pt;
    return img;
  }

  function table(t, env) {
    const node = el("table", "pv-doc-table");
    const cols = t.cols || [];
    if (cols.length) {
      node.style.tableLayout = "fixed";
      node.style.width = pt(cols.reduce((a, b) => a + b, 0));
      const group = el("colgroup");
      for (const w of cols) {
        const col = el("col");
        col.style.width = pt(w);
        group.appendChild(col);
      }
      node.appendChild(group);
    }
    if (t.align) node.dataset.align = t.align;
    else if (t.indent_pt) node.style.marginInlineStart = pt(t.indent_pt);
    const body = el("tbody");
    t.rows.forEach((row, r) => {
      const tr = el("tr");
      if (t.heights && t.heights[r]) tr.style.height = pt(t.heights[r]);
      for (const c of row) {
        const td = el("td");
        if (c.col_span > 1) td.colSpan = c.col_span;
        if (c.row_span > 1) td.rowSpan = c.row_span;
        const s = td.style;
        s.padding = t.pad.map(pt).join(" ");
        if (c.valign) s.verticalAlign = c.valign;
        if (c.bg) {
          s.backgroundColor = c.bg;
          if (isDark(c.bg)) s.color = "#fff";
        }
        ["Top", "Right", "Bottom", "Left"].forEach((side, i) => {
          if (c.borders && c.borders[i]) s["border" + side] = c.borders[i];
        });
        const inner = el("div", "pv-flow");
        blocks(inner, c.blocks, env);
        td.appendChild(inner);
        tr.appendChild(td);
      }
      body.appendChild(tr);
    });
    node.appendChild(body);
    return node;
  }

  function blocks(host, list, env) {
    let previous = null;
    for (const b of list || []) {
      if (b.kind === "paragraph" || b.kind === "heading") {
        const node = paragraph(b, env);
        // Neighbours with the same frame share it.
        const frame = b.borders ? JSON.stringify([b.borders, b.left_pt, b.right_pt]) : "";
        if (frame && previous && previous.frame === frame) {
          previous.node.style.borderBottom = "";
          node.style.borderTop = "";
        }
        previous = { node, frame };
        host.appendChild(node);
        continue;
      }
      previous = null;
      if (b.kind === "table") host.appendChild(table(b, env));
      if (b.kind === "images") {
        const row = el("div", "pv-doc-images");
        if (b.align) row.style.textAlign = b.align === "right" ? "end" : b.align;
        if (b.left_pt) row.style.marginInlineStart = pt(b.left_pt);
        for (const image of b.images) row.appendChild(picture(image));
        host.appendChild(row);
      }
    }
  }

  // --------------------------------------------------------------- pages

  const A4 = { width_pt: 595.3, height_pt: 841.9, margins: [72, 72, 72, 72], header_pt: 35.4, footer_pt: 35.4 };

  /** Blocks to pages. A section comes after its pages, so it sets theirs. */
  function splitPages(list) {
    const pages = [{ blocks: [], setup: null }];
    for (const b of list || []) {
      if (b.kind === "page_break") pages.push({ blocks: [], setup: null });
      else if (b.kind === "section") {
        for (let i = pages.length - 1; i >= 0 && !pages[i].setup; i--) pages[i].setup = b;
      } else {
        // A section that goes on on the same page keeps the size of that page.
        pages[pages.length - 1].blocks.push(b);
      }
    }
    while (pages.length > 1 && !pages[pages.length - 1].blocks.length) pages.pop();
    const last = pages.map((p) => p.setup).filter(Boolean).pop() || A4;
    for (const p of pages) p.setup = p.setup || last;
    return pages;
  }

  function renderDocument(host, doc) {
    const env = {
      size: doc.default_size_pt || 11,
      font: doc.default_font,
      family: doc.default_family,
      tabbed: [],
    };
    host.classList.add("pv-docx");
    host.dir = "ltr";
    host.style.fontFamily = fontStack(env.font, env.family);
    const every = doc.default_tab_stop_pt || 36;
    const made = [];

    function page(setup) {
      const first = !made.length;
      const node = el("section", "pv-page");
      node.style.width = pt(setup.width_pt);
      node.style.minHeight = pt(setup.height_pt);
      const [top, right, bottom, left] = setup.margins;
      node.style.paddingInline = pt(left) + " " + pt(right);
      const part = (cls, list) => {
        const box = el("div", "pv-flow " + cls);
        blocks(box, list, env);
        node.appendChild(box);
        return box;
      };
      const head = part("pv-page-head", first && doc.first_header ? doc.first_header : doc.header);
      head.style.minHeight = pt(top);
      head.style.paddingTop = pt(Math.min(setup.header_pt, top || setup.header_pt));
      const body = part("pv-page-body", []);
      const foot = part("pv-page-foot", first && doc.first_footer ? doc.first_footer : doc.footer);
      foot.style.minHeight = pt(bottom);
      foot.style.paddingBottom = pt(Math.min(setup.footer_pt, bottom || setup.footer_pt));
      host.appendChild(node);
      fitTabs(env.tabbed.splice(0), every);
      const entry = { node, body, head, foot, setup };
      made.push(entry);
      return entry;
    }

    // Files without page marks are broken where a page is full. Where Word left
    // its marks, a page may grow a little instead, as fonts are never the same.
    const slack = doc.paged ? 1.12 : 1.01;
    for (const spec of splitPages(doc.blocks)) {
      let cur = page(spec.setup);
      blocks(cur.body, spec.blocks, env);
      fitTabs(env.tabbed.splice(0), every);
      while (made.length < 600) {
        const room = cur.setup.height_pt * PX - cur.head.offsetHeight - cur.foot.offsetHeight;
        const rest = overflowing(cur.body, room, slack);
        if (!rest.length) break;
        cur = page(spec.setup);
        cur.body.append(...rest);
      }
    }
    made.forEach(({ node, body, foot }, i) => {
      for (const f of node.querySelectorAll("[data-field]")) {
        f.textContent = String(f.dataset.field === "page" ? i + 1 : made.length);
      }
      const notes = [...body.querySelectorAll("[data-note]")];
      if (notes.length) {
        const box = el("div", "pv-notes");
        for (const n of notes) {
          const line = el("p");
          line.append(el("sup", "", n.textContent), " " + n.dataset.note);
          box.appendChild(line);
        }
        node.insertBefore(box, foot);
      }
    });
    return made.map((p) => p.node);
  }

  /** Takes what does not fit out of `body` and returns it, at least keeping one
      thing so every page gets somewhere. */
  function overflowing(body, room, slack) {
    const kids = [...body.children];
    const top = body.offsetTop;
    const bottom = (n) => n.offsetTop + n.offsetHeight - top;
    if (!kids.length || bottom(kids[kids.length - 1]) <= room * slack) return [];
    let at = kids.findIndex((n) => bottom(n) > room + 1);
    if (at < 0) return [];
    const out = [];
    const cut = kids[at];
    const rows = cut.tagName === "TABLE" ? [...cut.tBodies[0].rows] : [];
    if (rows.length > 1 && !rows.some((r) => [...r.cells].some((c) => c.rowSpan > 1))) {
      const from = rows.findIndex((r) => bottom(cut) - cut.offsetHeight + r.offsetTop + r.offsetHeight > room + 1);
      if (from > 0) {
        const next = cut.cloneNode(false);
        const cols = cut.querySelector("colgroup");
        if (cols) next.appendChild(cols.cloneNode(true));
        const inner = el("tbody");
        inner.append(...rows.slice(from));
        next.appendChild(inner);
        out.push(next);
        at += 1;
      }
    }
    if (!out.length) {
      // A heading stays with what it is about.
      while (at > 1 && /^H\d$/.test(kids[at - 1].tagName)) at--;
      at = Math.max(at, 1);
    }
    out.push(...kids.slice(at));
    return out;
  }

  // -------------------------------------------------------------- slides

  // Corners in percent. Arrow heads and slants follow the shorter side, so `x`
  // and `y` are that side as a share of the width and of the height.
  const SHAPES = {
    triangle: () => "50,0 100,100 0,100",
    rtTriangle: () => "0,0 100,100 0,100",
    diamond: () => "50,0 100,50 50,100 0,50",
    flowChartDecision: () => "50,0 100,50 50,100 0,50",
    flowChartInputOutput: () => "20,0 100,0 80,100 0,100",
    pentagon: () => "50,0 100,38 81,100 19,100 0,38",
    star5: () => "50,0 61,38 100,38 69,62 81,100 50,77 19,100 31,62 0,38 39,38",
    parallelogram: (x) => `${x / 4},0 100,0 ${100 - x / 4},100 0,100`,
    trapezoid: (x) => `${x / 4},0 ${100 - x / 4},0 100,100 0,100`,
    hexagon: (x) => `${x / 4},0 ${100 - x / 4},0 100,50 ${100 - x / 4},100 ${x / 4},100 0,50`,
    octagon: (x, y) => {
      const [a, b] = [x * 0.29289, y * 0.29289];
      return `${a},0 ${100 - a},0 100,${b} 100,${100 - b} ${100 - a},100 ${a},100 0,${100 - b} 0,${b}`;
    },
    homePlate: (x) => `0,0 ${100 - x / 2},0 100,50 ${100 - x / 2},100 0,100`,
    chevron: (x) => `0,0 ${100 - x / 2},0 100,50 ${100 - x / 2},100 0,100 ${x / 2},50`,
    rightArrow: (x) => `0,25 ${100 - x / 2},25 ${100 - x / 2},0 100,50 ${100 - x / 2},100 ${100 - x / 2},75 0,75`,
    leftArrow: (x) => `100,25 ${x / 2},25 ${x / 2},0 0,50 ${x / 2},100 ${x / 2},75 100,75`,
    upArrow: (x, y) => `25,100 25,${y / 2} 0,${y / 2} 50,0 100,${y / 2} 75,${y / 2} 75,100`,
    downArrow: (x, y) => `25,0 25,${100 - y / 2} 0,${100 - y / 2} 50,100 100,${100 - y / 2} 75,${100 - y / 2} 75,0`,
    plus: (x, y) => {
      const [a, b] = [x / 4, y / 4];
      return `${a},0 ${100 - a},0 ${100 - a},${b} 100,${b} 100,${100 - b} ${100 - a},${100 - b} ${100 - a},100 ${a},100 ${a},${100 - b} 0,${100 - b} 0,${b} ${a},${b}`;
    },
  };
  // Where the text of a shape may stand: top, right, bottom, left in percent.
  const TEXT_AREA = {
    ellipse: () => [14.6, 14.6, 14.6, 14.6],
    triangle: () => [50, 25, 0, 25],
    diamond: () => [25, 25, 25, 25],
    flowChartDecision: () => [25, 25, 25, 25],
    star5: () => [38, 31, 24, 31],
    hexagon: (x) => [x / 5, x / 5, x / 5, x / 5],
    chevron: (x) => [0, x / 2, 0, x / 2],
    homePlate: (x) => [0, x / 4, 0, 0],
    rightArrow: (x) => [25, x / 4, 25, 0],
    leftArrow: (x) => [25, 0, 25, x / 4],
  };
  const LINES = { line: "0,0 100,100", straightConnector1: "0,0 100,100", bentConnector3: "0,0 50,0 50,100 100,100" };

  function svgShape(w, h, data, shape, open) {
    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("viewBox", "0 0 " + w + " " + h);
    svg.setAttribute("preserveAspectRatio", "none");
    svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS(ns, "path");
    path.setAttribute("d", data);
    // A gradient has no place in an SVG fill; its first colour stands in.
    const solid = /#[0-9a-f]{6,8}/i.exec(shape.fill || "");
    path.style.fill = open || !solid ? "none" : solid[0];
    if (shape.line) {
      path.style.stroke = shape.line[2];
      path.style.strokeWidth = pt(shape.line[0]);
      if (shape.line[1] !== "solid") path.style.strokeDasharray = shape.line[1] === "dashed" ? "4 3" : "1 2";
      path.setAttribute("vector-effect", "non-scaling-stroke");
    }
    svg.appendChild(path);
    return svg;
  }

  function slideText(text, env) {
    const box = el("div", "pv-slide-text");
    box.dataset.anchor = text.anchor || "top";
    box.style.padding = text.inset.map(pt).join(" ");
    if (text.no_wrap) box.classList.add("is-nowrap");
    if (text.turned) box.dataset.turned = String(text.turned);
    const flow = el("div", "pv-flow");
    blocks(flow, text.paras.map((p) => ({ kind: "paragraph", ...p })), env);
    box.appendChild(flow);
    return box;
  }

  function slideTable(t, env) {
    const node = el("table", "pv-doc-table");
    node.style.tableLayout = "fixed";
    node.style.width = pt(t.cols.reduce((a, b) => a + b, 0));
    const group = el("colgroup");
    for (const w of t.cols) {
      const col = el("col");
      col.style.width = pt(w);
      group.appendChild(col);
    }
    const body = el("tbody");
    t.rows.forEach((row, r) => {
      const tr = el("tr");
      tr.style.height = pt(t.heights[r] || 0);
      for (const c of row) {
        const td = el("td");
        if (c.cols > 1) td.colSpan = c.cols;
        if (c.rows > 1) td.rowSpan = c.rows;
        if (c.fill) td.style.background = c.fill;
        td.style.verticalAlign = c.text.anchor || "top";
        ["Top", "Right", "Bottom", "Left"].forEach((side, i) => {
          if (c.borders[i]) td.style["border" + side] = c.borders[i];
        });
        td.appendChild(slideText({ ...c.text, anchor: "top" }, env));
        tr.appendChild(td);
      }
      body.appendChild(tr);
    });
    node.append(group, body);
    return node;
  }

  function slideShape(shape, deck, env) {
    const node = el("div", "pv-shape");
    const [x, y, w, h] = shape.at;
    const s = node.style;
    s.left = pt(x);
    s.top = pt(y);
    s.width = pt(w);
    s.height = pt(h);
    if (shape.turn) s.transform = "rotate(" + shape.turn + "deg)";

    const back = el("div", "pv-shape-back");
    // Only the drawing is mirrored, the text stays readable.
    if (shape.flip) back.style.transform = "scale(" + (shape.flip[0] ? -1 : 1) + ", " + (shape.flip[1] ? -1 : 1) + ")";
    const line = LINES[shape.geom] || (/Connector/.test(shape.geom) && LINES.line);
    const short = Math.min(w, h) || 1;
    const share = [(short / (w || 1)) * 100, (short / (h || 1)) * 100];
    const points = line || (Object.hasOwn(SHAPES, shape.geom) && SHAPES[shape.geom](...share));
    if (shape.path) back.appendChild(svgShape(shape.path[0], shape.path[1], shape.path[2], shape));
    else if (points) back.appendChild(svgShape(100, 100, "M" + points.split(" ").join("L") + (line ? "" : "Z"), shape, !!line));
    else {
      if (shape.fill) back.style.background = shape.fill;
      if (shape.line) back.style.border = pt(shape.line[0]) + " " + shape.line[1] + " " + shape.line[2];
      if (shape.geom === "ellipse") back.style.borderRadius = "50%";
      else if (shape.round !== undefined) back.style.borderRadius = pt(shape.round * Math.min(w, h));
      else if (/Terminator/.test(shape.geom)) back.style.borderRadius = pt(h / 2);
    }
    if (shape.image >= 0 && deck.images[shape.image]) {
      const img = el("img");
      img.src = deck.images[shape.image];
      img.alt = shape.alt || "";
      const [t, r, b, l] = shape.crop || [0, 0, 0, 0];
      img.style.width = 100 / (1 - l - r) + "%";
      img.style.height = 100 / (1 - t - b) + "%";
      img.style.left = (-l * 100) / (1 - l - r) + "%";
      img.style.top = (-t * 100) / (1 - t - b) + "%";
      back.appendChild(img);
    } else if (shape.image !== undefined || shape.missing) {
      const name = shape.missing === "chart" ? tr("Gráfico") : shape.missing ? tr("Diagrama") : shape.alt || tr("Imagem em um formato que não pode ser exibido");
      back.appendChild(el("span", "pv-missing", name));
    }
    node.appendChild(back);
    if (shape.text) {
      const text = slideText(shape.text, env);
      const area = Object.hasOwn(TEXT_AREA, shape.geom) ? TEXT_AREA[shape.geom](...share) : null;
      if (area) text.style.inset = area.map((n) => n + "%").join(" ");
      node.appendChild(text);
    }
    if (shape.table) node.appendChild(slideTable(shape.table, env));
    return node;
  }

  function renderDeck(host, deck) {
    const env = { size: 18, tabbed: [] };
    host.classList.add("pv-deck");
    host.dir = "ltr";
    return deck.slides.map((slide) => {
      const node = el("section", "pv-slide");
      node.style.width = pt(deck.width_pt);
      node.style.height = pt(deck.height_pt);
      const label = tr("Slide {0}", [slide.number]);
      node.setAttribute("aria-label", slide.title ? label + ": " + slide.title : label);
      if (slide.bg) node.style.background = slide.bg;
      if (slide.bg_image >= 0 && deck.images[slide.bg_image]) {
        const img = el("img", "pv-slide-back");
        img.src = deck.images[slide.bg_image];
        img.alt = "";
        node.appendChild(img);
      }
      for (const shape of slide.shapes) node.appendChild(slideShape(shape, deck, env));
      if (slide.hidden) node.appendChild(el("span", "pv-slide-flag", tr("Oculto na apresentação")));
      host.appendChild(node);
      fitTabs(env.tabbed.splice(0), 72);
      return node;
    });
  }

  const api = { renderDocument, renderDeck, splitPages, nextStop, isDark };
  root.ZephPages = api;
  if (typeof module !== "undefined" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
