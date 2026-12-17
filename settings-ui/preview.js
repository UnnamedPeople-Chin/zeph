"use strict";
(function (root) {
  function trText(s, args) {
    if (typeof root.t === "function") return root.t(s, args);
    if (!args) return s;
    let out = String(s);
    for (let i = 0; i < args.length; i++) out = out.split("{" + i + "}").join(String(args[i]));
    return out;
  }

  function formatBytes(n) {
    const num = Number(n) || 0;
    if (num < 1024) return num + " B";
    if (num < 1024 * 1024) return (num / 1024).toFixed(num < 10 * 1024 ? 1 : 0) + " KB";
    if (num < 1024 * 1024 * 1024) return (num / (1024 * 1024)).toFixed(1) + " MB";
    return (num / (1024 * 1024 * 1024)).toFixed(2) + " GB";
  }

  function sanitizeHref(raw) {
    if (typeof raw !== "string") return null;
    const trimmed = raw.trim();
    return /^(https?:|mailto:)/i.test(trimmed) ? trimmed : null;
  }

  function appendInlineMarkdown(parent, text, doc, onLink) {
    const tokenRe = /(\*\*[^*\n]+?\*\*|~~[^~\n]+?~~|`[^`\n]+?`|\*[^*\n]+?\*|\[[^\]\n]+?\]\([^)\s]+?\))/g;
    let cursor = 0;
    let m;
    while ((m = tokenRe.exec(text)) !== null) {
      if (m.index > cursor) {
        parent.appendChild(doc.createTextNode(text.slice(cursor, m.index)));
      }
      const tok = m[0];
      if (tok.startsWith("**")) {
        const el = doc.createElement("strong");
        el.textContent = tok.slice(2, -2);
        parent.appendChild(el);
      } else if (tok.startsWith("~~")) {
        const el = doc.createElement("del");
        el.textContent = tok.slice(2, -2);
        parent.appendChild(el);
      } else if (tok.startsWith("`")) {
        const el = doc.createElement("code");
        el.textContent = tok.slice(1, -1);
        parent.appendChild(el);
      } else if (tok.startsWith("*")) {
        const el = doc.createElement("em");
        el.textContent = tok.slice(1, -1);
        parent.appendChild(el);
      } else if (tok.startsWith("[")) {
        const mid = tok.indexOf("](");
        const label = tok.slice(1, mid);
        const rawUrl = tok.slice(mid + 2, -1);
        const safeUrl = sanitizeHref(rawUrl);
        if (safeUrl) {
          const a = doc.createElement("a");
          a.href = safeUrl;
          a.textContent = label;
          a.addEventListener("click", (e) => {
            e.preventDefault();
            if (typeof onLink === "function") onLink(safeUrl);
          });
          parent.appendChild(a);
        } else {
          parent.appendChild(doc.createTextNode(tok));
        }
      }
      cursor = tokenRe.lastIndex;
    }
    if (cursor < text.length) {
      parent.appendChild(doc.createTextNode(text.slice(cursor)));
    }
  }

  function splitTableRow(line) {
    let trimmed = line.trim();
    if (trimmed.startsWith("|")) trimmed = trimmed.slice(1);
    if (trimmed.endsWith("|")) trimmed = trimmed.slice(0, -1);
    return trimmed.split("|").map((c) => c.trim());
  }

  function isSeparatorRow(line) {
    const trimmed = line.trim();
    return /^\|?(\s*:?-{3,}:?\s*\|)+\s*:?-{3,}:?\s*\|?$/.test(trimmed);
  }

  /**
   * Parse Markdown directly into safe DOM nodes (never uses innerHTML, blocks unsafe URL schemes).
   */
  function parseMarkdownToNodes(md, doc, onLink) {
    const frag = doc.createDocumentFragment();
    const lines = String(md || "").replace(/\r\n?/g, "\n").split("\n");
    let i = 0;

    while (i < lines.length) {
      const line = lines[i];
      const trimmed = line.trim();
      if (!trimmed) {
        i++;
        continue;
      }

      // Fenced code block
      if (/^```/.test(trimmed)) {
        const codeLines = [];
        i++;
        while (i < lines.length && !/^```/.test(lines[i].trim())) {
          codeLines.push(lines[i]);
          i++;
        }
        if (i < lines.length) i++;
        const pre = doc.createElement("pre");
        const code = doc.createElement("code");
        code.textContent = codeLines.join("\n");
        pre.appendChild(code);
        frag.appendChild(pre);
        continue;
      }

      // Horizontal rule
      if (/^(?:-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
        frag.appendChild(doc.createElement("hr"));
        i++;
        continue;
      }

      // Heading
      const hm = /^(#{1,6})\s+(.*)$/.exec(line);
      if (hm) {
        const h = doc.createElement("h" + hm[1].length);
        appendInlineMarkdown(h, hm[2].trim(), doc, onLink);
        frag.appendChild(h);
        i++;
        continue;
      }

      // GFM pipe table
      if (line.includes("|") && i + 1 < lines.length && isSeparatorRow(lines[i + 1])) {
        const wrap = doc.createElement("div");
        wrap.className = "pv-table-wrap";
        const table = doc.createElement("table");
        table.className = "pv-table";
        const thead = doc.createElement("thead");
        const hr = doc.createElement("tr");
        for (const cell of splitTableRow(line)) {
          const th = doc.createElement("th");
          appendInlineMarkdown(th, cell, doc, onLink);
          hr.appendChild(th);
        }
        thead.appendChild(hr);
        table.appendChild(thead);
        i += 2;
        const tbody = doc.createElement("tbody");
        while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
          const tr = doc.createElement("tr");
          for (const cell of splitTableRow(lines[i])) {
            const td = doc.createElement("td");
            appendInlineMarkdown(td, cell, doc, onLink);
            tr.appendChild(td);
          }
          tbody.appendChild(tr);
          i++;
        }
        table.appendChild(tbody);
        wrap.appendChild(table);
        frag.appendChild(wrap);
        continue;
      }

      // Blockquote
      if (/^>\s?/.test(trimmed)) {
        const bq = doc.createElement("blockquote");
        const parts = [];
        while (i < lines.length && /^>\s?/.test(lines[i].trim())) {
          parts.push(lines[i].trim().replace(/^>\s?/, ""));
          i++;
        }
        const p = doc.createElement("p");
        appendInlineMarkdown(p, parts.join("\n"), doc, onLink);
        bq.appendChild(p);
        frag.appendChild(bq);
        continue;
      }

      // Lists
      const ulm = /^\s*[-*+]\s+(.*)$/.exec(line);
      const olm = /^\s*\d+\.\s+(.*)$/.exec(line);
      if (ulm || olm) {
        const ordered = !!olm;
        const listEl = doc.createElement(ordered ? "ol" : "ul");
        const itemRe = ordered ? /^\s*\d+\.\s+(.*)$/ : /^\s*[-*+]\s+(.*)$/;
        while (i < lines.length) {
          const m = itemRe.exec(lines[i]);
          if (!m) break;
          const li = doc.createElement("li");
          appendInlineMarkdown(li, m[1], doc, onLink);
          listEl.appendChild(li);
          i++;
        }
        frag.appendChild(listEl);
        continue;
      }

      // Paragraph
      const pLines = [];
      while (
        i < lines.length &&
        lines[i].trim() &&
        !/^(#{1,6}\s+|```|>\s?|\s*[-*+]\s+|\s*\d+\.\s+|(?:-{3,}|\*{3,}|_{3,})$)/.test(lines[i])
      ) {
        if (lines[i].includes("|") && i + 1 < lines.length && isSeparatorRow(lines[i + 1])) break;
        pLines.push(lines[i].trim());
        i++;
      }
      const p = doc.createElement("p");
      appendInlineMarkdown(p, pLines.join("\n"), doc, onLink);
      frag.appendChild(p);
    }

    return frag;
  }

  function parseCsvText(raw, delimiter) {
    const sep = delimiter || ",";
    const rows = [];
    let row = [];
    let field = "";
    let inQuotes = false;
    const text = String(raw || "");
    for (let i = 0; i < text.length; i++) {
      const ch = text[i];
      if (inQuotes) {
        if (ch === '"') {
          if (text[i + 1] === '"') {
            field += '"';
            i++;
          } else {
            inQuotes = false;
          }
        } else {
          field += ch;
        }
      } else if (ch === '"') {
        inQuotes = true;
      } else if (ch === sep) {
        row.push(field);
        field = "";
      } else if (ch === "\r" || ch === "\n") {
        if (ch === "\r" && text[i + 1] === "\n") i++;
        row.push(field);
        field = "";
        if (row.some((c) => c !== "") || rows.length === 0) rows.push(row);
        row = [];
      } else {
        field += ch;
      }
    }
    if (field !== "" || row.length > 0) {
      row.push(field);
      rows.push(row);
    }
    return rows;
  }

  const api = {
    formatBytes: formatBytes,
    parseMarkdownToNodes: parseMarkdownToNodes,
    parseCsvText: parseCsvText,
  };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (typeof document === "undefined" || !root.__TAURI__) return;

  const invoke = root.__TAURI__.core.invoke;
  let currentPayload = null;
  let rawMode = false;
  let activeSheet = 0;
  let zoom = 1;
  let fitImage = true;
  let objectUrls = [];
  let statusTimer = null;

  function clearObjectUrls() {
    for (const url of objectUrls) {
      try { URL.revokeObjectURL(url); } catch (_) {}
    }
    objectUrls = [];
  }

  function b64ToBlobUrl(b64, mime) {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
    objectUrls.push(url);
    return url;
  }

  function showStatus(msg, tone) {
    const el = document.getElementById("pv-status");
    if (!el) return;
    if (statusTimer) clearTimeout(statusTimer);
    if (tone) el.dataset.tone = tone;
    else delete el.dataset.tone;
    el.textContent = msg;
    el.hidden = false;
    statusTimer = setTimeout(() => { el.hidden = true; }, 4500);
  }

  function openLink(url) {
    invoke("open_preview_link", { url: url }).catch(() => {});
  }

  function appendRuns(parent, runs, basePt, allowWhite) {
    const docBase = Number(basePt) > 0 ? Number(basePt) : 11.5;
    for (const r of runs || []) {
      let node = document.createTextNode(r.text || "");
      const hasColor = typeof r.color === "string" && /^#[0-9A-F]{6}$/i.test(r.color)
        && (allowWhite || r.color.toUpperCase() !== "#FFFFFF");
      const hasSize = Number(r.size_pt) > 0 && Math.abs(Number(r.size_pt) - docBase) > 0.25;
      const hasFont = r.font_family === "serif" || r.font_family === "sans" || r.font_family === "mono";
      if (hasColor || hasSize || hasFont) {
        const sp = document.createElement("span");
        sp.appendChild(node);
        if (hasSize) sp.style.fontSize = (Number(r.size_pt) / docBase).toFixed(3) + "em";
        if (hasColor) sp.style.color = r.color;
        if (hasFont) sp.classList.add("pv-font-" + r.font_family);
        node = sp;
      }
      if (r.code) {
        const c = document.createElement("code");
        c.appendChild(node);
        node = c;
      }
      if (r.bold) {
        const b = document.createElement("strong");
        b.appendChild(node);
        node = b;
      }
      if (r.italic) {
        const em = document.createElement("em");
        em.appendChild(node);
        node = em;
      }
      if (r.underline) {
        const u = document.createElement("u");
        u.appendChild(node);
        node = u;
      }
      if (r.strike) {
        const s = document.createElement("del");
        s.appendChild(node);
        node = s;
      }
      if (r.href && sanitizeHref(r.href)) {
        const a = document.createElement("a");
        a.href = r.href;
        a.appendChild(node);
        const targetUrl = r.href;
        a.addEventListener("click", (e) => {
          e.preventDefault();
          openLink(targetUrl);
        });
        node = a;
      }
      parent.appendChild(node);
    }
  }

  function splitRunsOnTabs(runs) {
    const segs = [[]];
    for (const r of runs || []) {
      const parts = String(r.text || "").split("\t");
      for (let i = 0; i < parts.length; i++) {
        if (i > 0) segs.push([]);
        if (parts[i]) segs[segs.length - 1].push(Object.assign({}, r, { text: parts[i] }));
      }
    }
    return segs;
  }

  function hasNonWhitespace(runs) {
    return (runs || []).some((r) => /\S/.test(r.text || ""));
  }

  function appendRunsWithTabs(el, runs, tabs, blk, basePt, defaultTabPt, cellHasBg) {
    const hasTabStop = Array.isArray(tabs) && tabs.length > 0;
    const hasTabChar = (runs || []).some((r) => String(r.text || "").includes("\t"));
    if (!hasTabStop || !hasTabChar) {
      appendRuns(el, runs, basePt, cellHasBg);
      return;
    }
    const segs = splitRunsOnTabs(runs);
    if (segs.length < 2) {
      appendRuns(el, runs, basePt, cellHasBg);
      return;
    }
    if (segs.length === 2 && !hasNonWhitespace(segs[0]) && tabs[0].align === "right") {
      el.dataset.align = "right";
      appendRuns(el, segs[1], basePt, cellHasBg);
      return;
    }
    if (segs.length === 2 && hasNonWhitespace(segs[0]) && tabs[tabs.length - 1].align === "right") {
      el.classList.add("pv-tab-row");
      const leftSpan = document.createElement("span");
      appendRuns(leftSpan, segs[0], basePt, cellHasBg);
      const rightSpan = document.createElement("span");
      appendRuns(rightSpan, segs[1], basePt, cellHasBg);
      el.append(leftSpan, rightSpan);
      return;
    }
    const stepPt = Number(defaultTabPt) > 0 ? Number(defaultTabPt) : 36;
    let curPt = Math.max(0, (Number(blk.indent_left_pt) || 0) + (Number(blk.indent_first_pt) || 0));
    for (let k = 0; k < segs.length - 1; k++) {
      let targetPt = null;
      for (const t of tabs) {
        if (Number(t.pos_pt) > curPt + 1) {
          targetPt = Number(t.pos_pt);
          break;
        }
      }
      if (targetPt === null) {
        targetPt = (Math.floor(curPt / stepPt) + 1) * stepPt;
      }
      const wPt = Math.max(12, targetPt - curPt);
      const span = document.createElement("span");
      span.className = "pv-tab-seg";
      span.style.minWidth = wPt.toFixed(1) + "pt";
      if (hasNonWhitespace(segs[k])) span.style.paddingInlineEnd = "4pt";
      appendRuns(span, segs[k], basePt, cellHasBg);
      el.appendChild(span);
      curPt = targetPt;
    }
    appendRuns(el, segs[segs.length - 1], basePt, cellHasBg);
  }

  function applyDocParaStyles(el, blk) {
    if (blk.align) el.dataset.align = blk.align;
    if (Number(blk.indent_left_pt) > 0) el.style.paddingInlineStart = Number(blk.indent_left_pt).toFixed(1) + "pt";
    if (Number(blk.indent_first_pt) !== 0 && Number.isFinite(Number(blk.indent_first_pt))) {
      el.style.textIndent = Number(blk.indent_first_pt).toFixed(1) + "pt";
    }
    if (Number(blk.space_before_pt) > 0) el.style.marginTop = Number(blk.space_before_pt).toFixed(1) + "pt";
    if (Number(blk.space_after_pt) >= 0 && blk.space_after_pt !== null && blk.space_after_pt !== undefined) {
      el.style.marginBottom = Number(blk.space_after_pt).toFixed(1) + "pt";
    }
    if (blk.border_bottom_double) el.classList.add("pv-doc-bdr-double");
    else if (blk.border_bottom) el.classList.add("pv-doc-bdr-single");
  }

  function renderDocBlocks(container, blocks, basePt, defaultTabPt) {
    for (const blk of blocks || []) {
      if (blk.kind === "heading") {
        const level = Math.max(1, Math.min(6, Number(blk.level) || 1));
        const h = document.createElement("h" + level);
        if (blk.align) h.dataset.align = blk.align;
        appendRuns(h, blk.runs, basePt, false);
        container.appendChild(h);
      } else if (blk.kind === "paragraph") {
        const para = document.createElement("p");
        para.dir = "auto";
        if ((!blk.runs || !blk.runs.length) && !blk.border_bottom) {
          para.className = "pv-doc-empty";
          para.textContent = "\u00a0";
          if (Number(blk.space_after_pt) > 0) para.style.marginBottom = Number(blk.space_after_pt).toFixed(1) + "pt";
        } else {
          applyDocParaStyles(para, blk);
          appendRunsWithTabs(para, blk.runs, blk.tabs, blk, basePt, defaultTabPt, false);
        }
        container.appendChild(para);
      } else if (blk.kind === "list_item") {
        const tag = blk.ordered ? "OL" : "UL";
        let list = container.lastElementChild;
        if (!list || list.tagName !== tag) {
          list = document.createElement(blk.ordered ? "ol" : "ul");
          container.appendChild(list);
        }
        const li = document.createElement("li");
        li.dir = "auto";
        if (blk.level > 0) li.dataset.level = String(Math.min(3, blk.level));
        if (blk.align) li.dataset.align = blk.align;
        appendRuns(li, blk.runs, basePt, false);
        list.appendChild(li);
      } else if (blk.kind === "table") {
        const wrap = document.createElement("div");
        wrap.className = blk.bordered ? "pv-table-wrap pv-doc-table-wrap is-bordered" : "pv-doc-table-wrap is-borderless";
        const table = document.createElement("table");
        table.className = blk.bordered ? "pv-table pv-doc-table is-bordered" : "pv-table pv-doc-table is-borderless";
        const tbody = document.createElement("tbody");
        for (const row of blk.rows || []) {
          const tr = document.createElement("tr");
          for (const cell of row) {
            const td = document.createElement("td");
            if (cell.col_span > 1) td.colSpan = cell.col_span;
            if (cell.row_span > 1) td.rowSpan = cell.row_span;
            if (Number(cell.width_pct) > 0) td.style.width = Number(cell.width_pct).toFixed(2) + "%";
            const hasBg = typeof cell.bg === "string" && /^#[0-9A-F]{6}$/i.test(cell.bg);
            if (hasBg) td.style.backgroundColor = cell.bg;
            if (cell.valign) td.style.verticalAlign = cell.valign === "center" ? "middle" : cell.valign;
            for (const cp of cell.paragraphs || []) {
              for (const imgInfo of cp.images || []) {
                const img = document.createElement("img");
                img.className = "pv-doc-cell-img";
                img.src = imgInfo.data_url;
                img.alt = imgInfo.alt || "";
                if (Number(imgInfo.width_px) > 0) {
                  img.style.width = Math.min(Number(imgInfo.width_px), 320) + "px";
                }
                if (cp.align) img.dataset.align = cp.align;
                td.appendChild(img);
              }
              const hasText = cp.runs && cp.runs.length;
              if (hasText || cp.border_bottom || !(cp.images && cp.images.length)) {
                const pEl = document.createElement("p");
                pEl.dir = "auto";
                if (!hasText && !cp.border_bottom) {
                  pEl.className = "pv-doc-empty";
                  pEl.textContent = "\u00a0";
                } else {
                  applyDocParaStyles(pEl, cp);
                  appendRunsWithTabs(pEl, cp.runs, cp.tabs, cp, basePt, defaultTabPt, hasBg);
                }
                td.appendChild(pEl);
              }
            }
            tr.appendChild(td);
          }
          tbody.appendChild(tr);
        }
        table.appendChild(tbody);
        wrap.appendChild(table);
        container.appendChild(wrap);
      } else if (blk.kind === "image" && blk.data_url) {
        const img = document.createElement("img");
        img.className = "pv-doc-img";
        img.src = blk.data_url;
        img.alt = blk.alt || "";
        if (Number(blk.width_px) > 0) img.style.width = Number(blk.width_px) + "px";
        if (blk.align) img.dataset.align = blk.align;
        container.appendChild(img);
      } else if (blk.kind === "rule") {
        const hr = document.createElement("hr");
        hr.className = blk.double ? "pv-doc-rule is-double" : "pv-doc-rule";
        container.appendChild(hr);
      } else if (blk.kind === "page_break") {
        const br = document.createElement("div");
        br.className = "pv-page-break";
        br.setAttribute("aria-hidden", "true");
        container.appendChild(br);
      }
    }
  }

  function renderSpreadsheet(rows) {
    const wrap = document.createElement("div");
    wrap.className = "pv-table-wrap";
    if (!rows || !rows.length) {
      const p = document.createElement("p");
      p.className = "pv-card-sub";
      p.textContent = trText("Esta planilha está vazia.");
      wrap.appendChild(p);
      return wrap;
    }
    const maxCols = rows.reduce((m, r) => Math.max(m, r.length), 0);
    const table = document.createElement("table");
    table.className = "pv-table pv-sheet-table";
    const thead = document.createElement("thead");
    const htr = document.createElement("tr");
    const corner = document.createElement("th");
    corner.className = "pv-sheet-num";
    corner.textContent = "#";
    htr.appendChild(corner);
    const hdr = rows[0] || [];
    for (let c = 0; c < maxCols; c++) {
      const th = document.createElement("th");
      th.textContent = hdr[c] || "";
      htr.appendChild(th);
    }
    thead.appendChild(htr);
    table.appendChild(thead);
    const tbody = document.createElement("tbody");
    for (let r = 1; r < rows.length; r++) {
      const tr = document.createElement("tr");
      const num = document.createElement("td");
      num.className = "pv-sheet-num";
      num.textContent = String(r + 1);
      tr.appendChild(num);
      const row = rows[r];
      for (let c = 0; c < maxCols; c++) {
        const td = document.createElement("td");
        td.textContent = row[c] || "";
        tr.appendChild(td);
      }
      tbody.appendChild(tr);
    }
    table.appendChild(tbody);
    wrap.appendChild(table);
    return wrap;
  }

  function syncToolbar(p) {
    const badge = document.getElementById("pv-badge");
    badge.textContent = p.ext ? p.ext.toUpperCase() : "FILE";
    badge.hidden = false;
    document.getElementById("pv-name").textContent = p.name;
    document.getElementById("pv-name").title = p.name;

    let meta = formatBytes(p.size_bytes);
    if (p.content_type === "zip") {
      const unit = p.total_files === 1 ? trText("{0} arquivo", [1]) : trText("{0} arquivos", [p.total_files]);
      meta += " · " + unit + " (" + formatBytes(p.total_uncompressed) + ")";
    } else if (p.content_type === "pptx") {
      meta += " · " + (p.slides.length === 1 ? trText("{0} slide", [1]) : trText("{0} slides", [p.slides.length]));
    } else if (p.content_type === "xlsx" && p.sheets.length) {
      meta += " · " + (p.sheets.length === 1 ? trText("{0} planilha", [1]) : trText("{0} planilhas", [p.sheets.length]));
    }
    document.getElementById("pv-meta").textContent = meta;

    const banner = document.getElementById("pv-banner");
    if (p.is_temp) {
      banner.textContent = trText("Este arquivo é uma visualização temporária e será removido ao fechar esta janela.");
      banner.hidden = false;
    } else if (p.truncated) {
      banner.textContent = trText("Visualização truncada no limite seguro de leitura.");
      banner.hidden = false;
    } else {
      banner.hidden = true;
    }

    const canZoom = p.content_type === "image" || p.content_type === "docx" || p.content_type === "markdown";
    document.getElementById("pv-zoom-group").hidden = !canZoom;
    document.getElementById("pv-zoom-fit").hidden = p.content_type !== "image";
    document.getElementById("pv-zoom-reset").textContent = Math.round(zoom * 100) + "%";

    const modeBtn = document.getElementById("pv-toggle-mode");
    const isJson = p.content_type === "text" && p.language === "json";
    if (p.content_type === "markdown") {
      modeBtn.hidden = false;
      modeBtn.textContent = rawMode ? trText("Ver formatado") : trText("Ver código-fonte");
    } else if (p.content_type === "csv") {
      modeBtn.hidden = false;
      modeBtn.textContent = rawMode ? trText("Ver tabela") : trText("Ver texto bruto");
    } else if (isJson) {
      modeBtn.hidden = false;
      modeBtn.textContent = rawMode ? trText("Formatar JSON") : trText("JSON bruto");
    } else {
      modeBtn.hidden = true;
    }

    const canCopy = p.content_type === "text" || p.content_type === "markdown" || p.content_type === "csv";
    const copyBtn = document.getElementById("pv-copy");
    copyBtn.hidden = !canCopy;
    copyBtn.textContent = trText("Copiar texto");

    document.getElementById("pv-extract").hidden = p.content_type !== "zip";

    const saveBtn = document.getElementById("pv-save");
    saveBtn.hidden = false;
    saveBtn.className = p.is_temp && p.content_type !== "zip" ? "pv-btn-primary" : "pv-btn-ghost";

    document.getElementById("pv-open").hidden = !p.can_open;
    document.getElementById("pv-reveal").hidden = !p.can_reveal;
  }

  function applyZoomToStage() {
    document.getElementById("pv-zoom-reset").textContent = Math.round(zoom * 100) + "%";
    const paper = document.querySelector("#pv-stage .pv-paper");
    if (paper) {
      if (paper.classList.contains("pv-docx")) {
        const basePt = Number(paper.dataset.basePt || 11.5);
        const tabPt = Number(paper.dataset.tabPt || 36);
        paper.style.fontSize = (basePt * zoom).toFixed(2) + "pt";
        paper.style.maxWidth = Math.round(816 * zoom) + "px";
        paper.style.tabSize = (tabPt * zoom).toFixed(2) + "pt";
      } else {
        paper.style.fontSize = (14 * zoom).toFixed(2) + "px";
      }
      return;
    }
    const img = document.querySelector("#pv-stage .pv-image");
    if (img) {
      if (fitImage) {
        img.classList.remove("is-zoomed");
        img.style.width = "";
      } else {
        img.classList.add("is-zoomed");
        const nat = Number(img.dataset.natWidth || img.naturalWidth || 0);
        if (nat > 0) img.style.width = Math.round(nat * zoom) + "px";
      }
    }
  }

  function renderPayload(p) {
    clearObjectUrls();
    const stage = document.getElementById("pv-stage");
    stage.replaceChildren();
    stage.className = "pv-stage";
    syncToolbar(p);

    if (p.content_type === "image") {
      stage.classList.add("is-media");
      const wrap = document.createElement("div");
      wrap.className = "pv-image-canvas";
      const img = document.createElement("img");
      img.className = "pv-image";
      img.alt = p.name;
      img.addEventListener("load", () => {
        img.dataset.natWidth = String(img.naturalWidth || 0);
        applyZoomToStage();
      });
      img.src = "data:" + p.mime + ";base64," + p.data_b64;
      wrap.appendChild(img);
      stage.appendChild(wrap);
      return;
    }

    if (p.content_type === "pdf") {
      stage.classList.add("is-flush");
      const frame = document.createElement("iframe");
      frame.className = "pv-pdf";
      frame.title = p.name;
      frame.src = b64ToBlobUrl(p.data_b64, "application/pdf");
      stage.appendChild(frame);
      return;
    }

    if (p.content_type === "media") {
      stage.classList.add("is-media");
      if (p.media_type === "video") {
        const v = document.createElement("video");
        v.className = "pv-video";
        v.controls = true;
        v.src = b64ToBlobUrl(p.data_b64, p.mime);
        stage.appendChild(v);
      } else {
        const card = document.createElement("div");
        card.className = "pv-audio-card";
        const label = document.createElement("strong");
        label.textContent = p.name;
        const a = document.createElement("audio");
        a.controls = true;
        a.src = b64ToBlobUrl(p.data_b64, p.mime);
        card.append(label, a);
        stage.appendChild(card);
      }
      return;
    }

    if (p.content_type === "docx") {
      const paper = document.createElement("article");
      const basePt = Number(p.default_size_pt) > 0
        ? Math.max(10, Math.min(16, Number(p.default_size_pt)))
        : 11.5;
      const defaultTabPt = Number(p.default_tab_stop_pt) > 0 ? Number(p.default_tab_stop_pt) : 36;
      paper.className = "pv-paper pv-docx" + (p.default_font ? " pv-font-" + p.default_font : "");
      paper.dataset.basePt = String(basePt);
      paper.dataset.tabPt = String(defaultTabPt);

      if (p.header && p.header.length) {
        const hdr = document.createElement("header");
        hdr.className = "pv-docx-header";
        renderDocBlocks(hdr, p.header, basePt, defaultTabPt);
        paper.appendChild(hdr);
      }

      const body = document.createElement("div");
      body.className = "pv-docx-body";
      renderDocBlocks(body, p.blocks || [], basePt, defaultTabPt);
      if (body.childNodes.length) paper.appendChild(body);

      if (p.footer && p.footer.length) {
        const ftr = document.createElement("footer");
        ftr.className = "pv-docx-footer";
        renderDocBlocks(ftr, p.footer, basePt, defaultTabPt);
        paper.appendChild(ftr);
      }

      if (!paper.childNodes.length) {
        const empty = document.createElement("p");
        empty.className = "pv-card-sub";
        empty.textContent = trText("Visualização não disponível para este tipo de arquivo.");
        paper.appendChild(empty);
      }
      stage.appendChild(paper);
      applyZoomToStage();
      return;
    }

    if (p.content_type === "markdown") {
      if (rawMode) {
        const wrap = document.createElement("div");
        wrap.className = "pv-code-wrap";
        const pre = document.createElement("pre");
        pre.className = "pv-code";
        pre.textContent = p.text;
        wrap.appendChild(pre);
        stage.appendChild(wrap);
      } else {
        const paper = document.createElement("article");
        paper.className = "pv-paper";
        paper.appendChild(parseMarkdownToNodes(p.text, document, openLink));
        stage.appendChild(paper);
        applyZoomToStage();
      }
      return;
    }

    if (p.content_type === "xlsx") {
      const host = document.createElement("div");
      host.className = "pv-sheet-host";
      const sheets = p.sheets || [];
      if (activeSheet >= sheets.length) activeSheet = 0;
      if (sheets.length > 1) {
        const tabs = document.createElement("div");
        tabs.className = "pv-sheet-tabs";
        tabs.setAttribute("role", "tablist");
        sheets.forEach((s, idx) => {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "pv-sheet-tab";
          btn.setAttribute("role", "tab");
          btn.setAttribute("aria-selected", String(idx === activeSheet));
          btn.textContent = s.name || trText("Planilha {0}", [idx + 1]);
          btn.addEventListener("click", () => {
            activeSheet = idx;
            renderPayload(currentPayload);
          });
          tabs.appendChild(btn);
        });
        host.appendChild(tabs);
      }
      const cur = sheets[activeSheet];
      host.appendChild(renderSpreadsheet(cur ? cur.rows : []));
      stage.appendChild(host);
      return;
    }

    if (p.content_type === "csv") {
      if (rawMode) {
        const wrap = document.createElement("div");
        wrap.className = "pv-code-wrap";
        const pre = document.createElement("pre");
        pre.className = "pv-code";
        pre.textContent = p.raw;
        wrap.appendChild(pre);
        stage.appendChild(wrap);
      } else {
        const host = document.createElement("div");
        host.className = "pv-sheet-host";
        host.appendChild(renderSpreadsheet(p.rows));
        stage.appendChild(host);
      }
      return;
    }

    if (p.content_type === "pptx") {
      const list = document.createElement("div");
      list.className = "pv-slides";
      for (const s of p.slides || []) {
        const card = document.createElement("section");
        card.className = "pv-slide";
        const num = document.createElement("div");
        num.className = "pv-slide-num";
        num.textContent = trText("Slide {0}", [s.number]);
        card.appendChild(num);
        for (const imgUrl of s.images || []) {
          const img = document.createElement("img");
          img.className = "pv-doc-img";
          img.src = imgUrl;
          img.alt = "";
          card.appendChild(img);
        }
        if (s.paragraphs && s.paragraphs.length) {
          for (const txt of s.paragraphs) {
            const para = document.createElement("p");
            para.textContent = txt;
            card.appendChild(para);
          }
        } else if (!s.images || !s.images.length) {
          const empty = document.createElement("p");
          empty.className = "pv-card-sub";
          empty.textContent = trText("Este slide não contém texto.");
          card.appendChild(empty);
        }
        list.appendChild(card);
      }
      stage.appendChild(list);
      return;
    }

    if (p.content_type === "text") {
      const wrap = document.createElement("div");
      wrap.className = "pv-code-wrap";
      const pre = document.createElement("pre");
      pre.className = "pv-code";
      let content = p.text || "";
      if (p.language === "json" && !rawMode) {
        try { content = JSON.stringify(JSON.parse(content), null, 2); } catch (_) {}
      }
      pre.textContent = content;
      wrap.appendChild(pre);
      stage.appendChild(wrap);
      return;
    }

    if (p.content_type === "zip") {
      const card = document.createElement("div");
      card.className = "pv-card";
      const h2 = document.createElement("h2");
      h2.textContent = trText("Conteúdo do arquivo ZIP");
      const sub = document.createElement("p");
      sub.className = "pv-card-sub";
      const countText = p.total_files === 1 ? trText("{0} arquivo", [1]) : trText("{0} arquivos", [p.total_files]);
      sub.textContent = countText + " · " + formatBytes(p.total_uncompressed);

      const tw = document.createElement("div");
      tw.className = "pv-table-wrap";
      const table = document.createElement("table");
      table.className = "pv-table pv-sheet-table";
      const thead = document.createElement("thead");
      const htr = document.createElement("tr");
      for (const col of ["Nome", "Tamanho", "Comprimido"]) {
        const th = document.createElement("th");
        th.textContent = trText(col);
        htr.appendChild(th);
      }
      thead.appendChild(htr);
      const tbody = document.createElement("tbody");
      for (const e of (p.entries || []).filter((x) => !x.is_dir)) {
        const tr = document.createElement("tr");
        const n = document.createElement("td");
        n.textContent = e.name;
        const u = document.createElement("td");
        u.textContent = formatBytes(e.uncompressed_size);
        const c = document.createElement("td");
        c.textContent = formatBytes(e.compressed_size);
        tr.append(n, u, c);
        tbody.appendChild(tr);
      }
      table.append(thead, tbody);
      tw.appendChild(table);
      card.append(h2, sub, tw);
      stage.appendChild(card);
      return;
    }

    const empty = document.createElement("div");
    empty.className = "pv-card pv-empty";
    const h2 = document.createElement("h2");
    h2.textContent = p.name;
    const msg = document.createElement("p");
    msg.textContent = p.reason || trText("Visualização não disponível para este tipo de arquivo.");
    empty.append(h2, msg);
    stage.appendChild(empty);
  }

  async function loadPreview() {
    document.getElementById("pv-name").textContent = trText("Carregando…");
    try {
      const p = await invoke("get_preview_data");
      currentPayload = p;
      rawMode = false;
      activeSheet = 0;
      zoom = 1;
      fitImage = true;
      document.title = "Zeph — " + p.name;
      renderPayload(p);
    } catch (e) {
      const card = document.createElement("div");
      card.className = "pv-card pv-empty";
      card.textContent = trText("Não foi possível carregar o arquivo: {0}", [String(e)]);
      document.getElementById("pv-stage").replaceChildren(card);
    }
  }

  function stepZoom(delta) {
    if (!currentPayload) return;
    fitImage = false;
    zoom = Math.max(0.25, Math.min(4, Math.round((zoom + delta) * 100) / 100));
    applyZoomToStage();
  }

  root.__whatrustPreviewLoad = loadPreview;

  document.addEventListener("DOMContentLoaded", () => {
    document.getElementById("pv-toggle-mode").addEventListener("click", () => {
      if (!currentPayload) return;
      rawMode = !rawMode;
      renderPayload(currentPayload);
    });
    document.getElementById("pv-copy").addEventListener("click", async () => {
      if (!currentPayload) return;
      const text = currentPayload.raw !== undefined ? currentPayload.raw : currentPayload.text || "";
      try {
        await navigator.clipboard.writeText(text);
        const btn = document.getElementById("pv-copy");
        btn.textContent = trText("Copiado ✓");
        setTimeout(() => { btn.textContent = trText("Copiar texto"); }, 2000);
      } catch (e) { showStatus(String(e), "error"); }
    });
    document.getElementById("pv-zoom-out").addEventListener("click", () => stepZoom(-0.2));
    document.getElementById("pv-zoom-in").addEventListener("click", () => stepZoom(0.2));
    document.getElementById("pv-zoom-reset").addEventListener("click", () => {
      fitImage = false;
      zoom = 1;
      applyZoomToStage();
    });
    document.getElementById("pv-zoom-fit").addEventListener("click", () => {
      fitImage = true;
      zoom = 1;
      applyZoomToStage();
    });
    document.getElementById("pv-save").addEventListener("click", async () => {
      try {
        const res = await invoke("save_preview_as");
        if (!res) return;
        if (currentPayload) {
          currentPayload.is_temp = false;
          currentPayload.can_reveal = true;
          currentPayload.name = res.name;
          syncToolbar(currentPayload);
        }
        showStatus(trText("Salvo como {0}.", [res.name]));
      } catch (e) { showStatus(String(e), "error"); }
    });
    document.getElementById("pv-extract").addEventListener("click", async () => {
      try {
        const res = await invoke("extract_preview_zip");
        if (!res) return;
        if (currentPayload) {
          currentPayload.can_reveal = true;
          syncToolbar(currentPayload);
        }
        const msg = res.count === 1
          ? trText("{0} arquivo extraído em {1}.", [res.count, res.folder_name])
          : trText("{0} arquivos extraídos em {1}.", [res.count, res.folder_name]);
        showStatus(msg);
      } catch (e) { showStatus(String(e), "error"); }
    });
    document.getElementById("pv-open").addEventListener("click", () => {
      invoke("open_preview_external").catch((e) => showStatus(String(e), "error"));
    });
    document.getElementById("pv-reveal").addEventListener("click", () => {
      invoke("reveal_preview_file").catch((e) => showStatus(String(e), "error"));
    });
    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        e.preventDefault();
        invoke("close_preview").catch(() => {});
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        const btn = document.getElementById("pv-save");
        if (btn && !btn.hidden) btn.click();
      } else if ((e.ctrlKey || e.metaKey) && (e.key === "+" || e.key === "=")) {
        e.preventDefault();
        stepZoom(0.2);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "-") {
        e.preventDefault();
        stepZoom(-0.2);
      } else if ((e.ctrlKey || e.metaKey) && e.key === "0") {
        e.preventDefault();
        fitImage = currentPayload && currentPayload.content_type === "image";
        zoom = 1;
        applyZoomToStage();
      }
    });
    window.addEventListener("pagehide", clearObjectUrls);
    loadPreview();
  });
})(typeof window !== "undefined" ? window : globalThis);
