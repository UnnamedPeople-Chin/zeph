"use strict";
// The preview window: loads one file, shows it, and handles zoom, search and keys.
(function (root) {
  const Pages = root.ZephPages;
  const Text = root.ZephText;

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

  const STEPS = [0.05, 0.1, 0.15, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4, 6, 8];

  /** The next zoom step up (1) or down (-1) from any value. */
  function nextZoom(zoom, direction, min, max) {
    const near = 0.01;
    const step = direction > 0 ? STEPS.find((s) => s > zoom + near) : [...STEPS].reverse().find((s) => s < zoom - near);
    return Math.max(min, Math.min(max, step === undefined ? zoom : step));
  }

  /** Where `query` is in `text`, in any case and without overlaps. */
  function findAll(text, query, limit) {
    const lower = (s) => (s.toLowerCase().length === s.length ? s.toLowerCase() : s);
    const hay = lower(text);
    const needle = lower(query);
    const out = [];
    if (!needle) return out;
    for (let at = hay.indexOf(needle); at >= 0 && out.length < limit; at = hay.indexOf(needle, at + needle.length)) out.push(at);
    return out;
  }

  const api = { formatBytes, nextZoom, findAll };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  if (typeof document === "undefined") return;

  const $ = (id) => document.getElementById(id);
  const invoke = (cmd, args) =>
    root.__TAURI__ && root.__TAURI__.core ? root.__TAURI__.core.invoke(cmd, args) : Promise.reject(new Error("no host"));

  function el(tag, cls, text) {
    const node = document.createElement(tag);
    if (cls) node.className = cls;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  let payload = null;
  let raw = false;
  let wrapLines = null;
  let sheetIndex = 0;
  let sheet = null;
  let turns = 0;
  // What is zoomed, how big it is at 100%, and where it starts.
  let view = null;
  let zoom = 1;
  let fitted = true;
  let units = [];
  let urls = [];
  let loads = 0;
  let statusTimer = null;

  function clearUrls() {
    for (const u of urls) URL.revokeObjectURL(u);
    urls = [];
  }

  function blobUrl(b64, mime) {
    const bytes = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
    urls.push(url);
    return url;
  }

  function showStatus(msg, tone) {
    const node = $("pv-status");
    node.textContent = msg;
    node.dataset.tone = tone || "info";
    node.hidden = false;
    clearTimeout(statusTimer);
    statusTimer = setTimeout(() => { node.hidden = true; }, tone === "error" ? 8000 : 4000);
  }

  const fail = (e) => showStatus(String(e && e.message ? e.message : e), "error");
  const openLink = (url) => invoke("open_preview_link", { url }).catch(fail);

  // ---------------------------------------------------------------- zoom

  function zoomLimits() {
    return payload.content_type === "image" ? [0.05, 8] : [0.25, 4];
  }

  /** The zoom at which the content fills the window as well as it can. */
  function fitZoom() {
    if (!view || !view.width) return 1;
    const stage = $("pv-stage");
    const style = getComputedStyle(stage);
    const width = stage.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    const height = stage.clientHeight - parseFloat(style.paddingTop) - parseFloat(style.paddingBottom);
    const turned = view.kind === "image" && turns % 2;
    const [w, h] = turned ? [view.height, view.width] : [view.width, view.height];
    let fit = width / w;
    if (view.height) fit = Math.min(fit, height / h);
    return Math.max(0.05, Math.min(view.max || 1, fit));
  }

  function applyZoom() {
    if (!view) return;
    if (fitted) zoom = fitZoom();
    if (view.kind === "image") {
      const { node, width, height } = view;
      const img = node.firstChild;
      const w = Math.max(1, width * zoom);
      const h = Math.max(1, height * zoom);
      img.style.width = w + "px";
      img.style.height = h + "px";
      node.style.width = (turns % 2 ? h : w) + "px";
      node.style.height = (turns % 2 ? w : h) + "px";
      img.style.transform = "translate(-50%, -50%) rotate(" + turns * 90 + "deg)";
      node.classList.toggle("is-pixels", zoom >= 3);
    } else view.node.style.zoom = String(zoom);
    $("pv-zoom-reset").textContent = Math.round(zoom * 100) + "%";
    $("pv-zoom-reset").setAttribute("aria-label", trText("Tamanho real") + " (" + Math.round(zoom * 100) + "%)");
    $("pv-zoom-fit").setAttribute("aria-pressed", String(fitted));
    const stage = $("pv-stage");
    stage.classList.toggle("can-pan", payload.content_type === "image" && (stage.scrollWidth > stage.clientWidth + 1 || stage.scrollHeight > stage.clientHeight + 1));
    updatePosition();
  }

  /** Zooms while the point under the pointer, or the middle, stays in place. */
  function zoomTo(value, x, y) {
    if (!view) return;
    const stage = $("pv-stage");
    const frame = stage.getBoundingClientRect();
    const cx = x === undefined ? frame.left + frame.width / 2 : x;
    const cy = y === undefined ? frame.top + Math.min(frame.height / 2, 120) : y;
    const before = view.node.getBoundingClientRect();
    const [min, max] = zoomLimits();
    fitted = false;
    zoom = Math.max(min, Math.min(max, value));
    applyZoom();
    const after = view.node.getBoundingClientRect();
    const part = (at, start, size) => (size ? (at - start) / size : 0);
    stage.scrollLeft += after.left + part(cx, before.left, before.width) * after.width - cx;
    stage.scrollTop += after.top + part(cy, before.top, before.height) * after.height - cy;
    updatePosition();
  }

  function stepZoom(direction, x, y) {
    if (!view) return;
    const [min, max] = zoomLimits();
    zoomTo(nextZoom(zoom, direction, min, max), x, y);
  }

  function refit() {
    fitted = true;
    applyZoom();
  }

  // ------------------------------------------------------------ position

  function currentUnit() {
    const frame = $("pv-stage").getBoundingClientRect();
    const middle = frame.top + frame.height / 2;
    let at = 0;
    units.forEach((u, i) => { if (u.getBoundingClientRect().top <= middle) at = i; });
    return at;
  }

  function updatePosition() {
    const node = $("pv-position");
    node.hidden = units.length < 2;
    if (units.length < 2) return;
    const text = payload.content_type === "pptx" ? "Slide {0} de {1}" : "Página {0} de {1}";
    node.textContent = trText(text, [currentUnit() + 1, units.length]);
  }

  function goToUnit(index) {
    const unit = units[Math.max(0, Math.min(units.length - 1, index))];
    if (!unit) return;
    const stage = $("pv-stage");
    stage.scrollTop += unit.getBoundingClientRect().top - stage.getBoundingClientRect().top - 12;
  }

  // -------------------------------------------------------------- search

  let found = [];
  let foundAt = -1;

  const canSearch = () => payload && ["docx", "pptx", "markdown", "xlsx", "csv", "text", "zip"].includes(payload.content_type);

  function clearMarks() {
    found = [];
    foundAt = -1;
    if (root.CSS && root.CSS.highlights) {
      root.CSS.highlights.delete("find");
      root.CSS.highlights.delete("find-now");
    }
  }

  /** All matches as ranges. Text is joined per block, so a word in two styles
      is still one word, and two paragraphs never are. */
  function search(query) {
    const stage = $("pv-stage");
    const walker = document.createTreeWalker(stage, NodeFilter.SHOW_TEXT);
    const BLOCK = "p,h1,h2,h3,h4,h5,h6,td,th,li,pre,div";
    const out = [];
    let nodes = [];
    let text = "";
    let block = null;
    const flush = () => {
      for (const at of findAll(text, query, 5000 - out.length)) {
        const range = document.createRange();
        const place = (offset, end) => {
          const n = nodes.find((x) => (end ? offset <= x.to : offset < x.to));
          range[end ? "setEnd" : "setStart"](n.node, offset - n.from);
        };
        place(at, false);
        place(at + query.length, true);
        out.push(range);
      }
      nodes = [];
      text = "";
    };
    for (let n = walker.nextNode(); n && out.length < 5000; n = walker.nextNode()) {
      const own = n.parentElement.closest(BLOCK);
      if (own !== block) flush();
      block = own;
      nodes.push({ node: n, from: text.length, to: text.length + n.data.length });
      text += n.data;
    }
    flush();
    return out;
  }

  function runSearch() {
    const query = $("pv-find-input").value;
    clearMarks();
    if (query && canSearch()) {
      if (sheet) sheet.finish();
      found = search(query);
      if (found.length && root.CSS.highlights) {
        const marks = new Highlight();
        for (const r of found) marks.add(r);
        root.CSS.highlights.set("find", marks);
      }
      showMatch(found.length ? 0 : -1);
    } else showMatch(-1);
  }

  function showMatch(index) {
    foundAt = index;
    const count = $("pv-find-count");
    const query = $("pv-find-input").value;
    count.textContent = !query ? "" : found.length ? index + 1 + " / " + found.length + (found.length >= 5000 ? "+" : "") : trText("Nada encontrado");
    $("pv-find-prev").disabled = $("pv-find-next").disabled = found.length < 2;
    if (index < 0) return;
    const range = found[index];
    if (root.CSS.highlights) {
      const mark = new Highlight(range);
      mark.priority = 1;
      root.CSS.highlights.set("find-now", mark);
    }
    const stage = $("pv-stage");
    const frame = stage.getBoundingClientRect();
    const at = range.getBoundingClientRect();
    if (at.top < frame.top + 60 || at.bottom > frame.bottom - 40) stage.scrollTop += at.top - frame.top - frame.height / 3;
    if (at.left < frame.left + 60 || at.right > frame.right - 40) stage.scrollLeft += at.left - frame.left - frame.width / 3;
  }

  const stepMatch = (by) => {
    if (found.length) showMatch((foundAt + by + found.length) % found.length);
  };

  function openFind() {
    if (!canSearch()) return;
    const picked = String(getSelection() || "").trim();
    $("pv-find").hidden = false;
    if (picked && picked.length < 80 && !picked.includes("\n")) $("pv-find-input").value = picked;
    $("pv-find-input").focus();
    $("pv-find-input").select();
    runSearch();
  }

  function closeFind() {
    $("pv-find").hidden = true;
    clearMarks();
    $("pv-stage").focus({ preventScroll: true });
  }

  // ------------------------------------------------------------- drawing

  function label(button, text) {
    button.querySelector("span").textContent = text;
    button.title = text;
    button.setAttribute("aria-label", text);
  }

  function syncToolbar() {
    const p = payload;
    $("pv-badge").textContent = p.ext ? p.ext.toUpperCase() : "FILE";
    $("pv-badge").hidden = false;
    $("pv-name").textContent = p.name;
    $("pv-name").title = p.name;

    const count = (n, one, many) => trText(n === 1 ? one : many, [n]);
    // Kept in one piece, or Arabic puts the unit in front of the number.
    const meta = ["\u2066" + formatBytes(p.size_bytes) + "\u2069"];
    if (p.content_type === "zip") meta.push(count(p.total_files, "{0} arquivo", "{0} arquivos"));
    if (p.content_type === "xlsx" && p.sheets.length > 1) meta.push(count(p.sheets.length, "{0} planilha", "{0} planilhas"));
    if (p.content_type === "pptx") meta.push(count(p.slides.length, "{0} slide", "{0} slides"));
    if (view && view.kind === "image") meta.push(Math.round(view.width) + " × " + Math.round(view.height));
    $("pv-meta").textContent = meta.join(" · ");

    $("pv-temp").hidden = !p.is_temp;
    const cut = p.truncated
      || (p.content_type === "xlsx" && p.sheets[sheetIndex] && p.sheets[sheetIndex].truncated)
      || (p.content_type === "zip" && p.entries.length > ZIP_ROWS);
    $("pv-banner").hidden = !cut;
    if (cut) $("pv-banner").textContent = trText("O arquivo é muito grande: só o começo aparece aqui. Abra no aplicativo para ver tudo.");

    $("pv-zoom-group").hidden = !view;
    $("pv-rotate").hidden = p.content_type !== "image";
    $("pv-find-open").hidden = !canSearch() || !$("pv-stage").querySelector("p, table, pre, article, section") || !!$("pv-stage").querySelector(".pv-empty");

    const mode = $("pv-toggle-mode");
    const names = {
      markdown: ["Ver código-fonte", "Ver formatado"],
      csv: ["Ver texto bruto", "Ver tabela"],
      text: ["JSON bruto", "Formatar JSON"],
    }[p.content_type];
    mode.hidden = !names || (p.content_type === "text" && p.language !== "json");
    if (!mode.hidden) label(mode, trText(names[raw ? 1 : 0]));

    const isCode = document.querySelector(".pv-code-wrap") !== null;
    $("pv-wrap").hidden = !isCode;
    $("pv-wrap").setAttribute("aria-pressed", String(!!wrapLines));
    $("pv-copy").hidden = !["text", "markdown", "csv"].includes(p.content_type) || !!$("pv-stage").querySelector(".pv-empty");
    $("pv-extract").hidden = p.content_type !== "zip";
    $("pv-save").hidden = false;
    $("pv-save").classList.toggle("is-primary", p.is_temp && p.content_type !== "zip");
    $("pv-open").hidden = !p.can_open;
    $("pv-reveal").hidden = !p.can_reveal;
  }

  const ZIP_ROWS = 5000;

  function card(title, text, buttons) {
    const node = el("div", "pv-card pv-empty");
    node.append(el("h2", "", title), el("p", "", text));
    const row = el("div", "pv-card-actions");
    for (const [id, name] of buttons || []) {
      if ($(id).hidden) continue;
      const b = el("button", "pv-btn", trText(name));
      b.type = "button";
      b.addEventListener("click", () => $(id).click());
      row.appendChild(b);
    }
    if (row.childNodes.length) node.appendChild(row);
    return node;
  }

  const actions = () => [["pv-open", "Abrir no aplicativo"], ["pv-save", "Salvar como…"]];

  function unplayable(node) {
    node.replaceWith(card(payload.name, trText("Este arquivo não pode ser reproduzido aqui."), actions()));
  }

  const draw = {
    image(p, stage) {
      const box = el("div", "pv-image");
      const img = el("img");
      img.alt = p.name;
      img.draggable = false;
      img.addEventListener("load", () => {
        view = { kind: "image", node: box, width: img.naturalWidth || 300, height: img.naturalHeight || 300, max: p.ext === "svg" ? 8 : 1 };
        applyZoom();
        syncToolbar();
      });
      img.addEventListener("error", () => stage.replaceChildren(card(p.name, trText("Não foi possível mostrar esta imagem."), actions())));
      img.src = blobUrl(p.data_b64, p.mime);
      box.appendChild(img);
      stage.appendChild(box);
    },
    pdf(p, stage) {
      stage.classList.add("is-flush");
      const frame = el("iframe", "pv-pdf");
      frame.title = p.name;
      frame.src = blobUrl(p.data_b64, "application/pdf");
      stage.appendChild(frame);
    },
    media(p, stage) {
      const media = el(p.media_type);
      media.controls = true;
      media.addEventListener("error", () => unplayable(p.media_type === "video" ? media : media.parentNode));
      media.src = blobUrl(p.data_b64, p.mime);
      if (p.media_type === "video") {
        media.className = "pv-video";
        stage.appendChild(media);
      } else {
        const box = el("div", "pv-audio-card");
        box.append(el("strong", "", p.name), media);
        stage.appendChild(box);
      }
    },
    docx(p, stage) {
      const host = el("div", "pv-measure");
      stage.appendChild(host);
      units = Pages.renderDocument(host, p);
      const width = Math.max(...units.map((u) => u.offsetWidth));
      host.classList.remove("pv-measure");
      view = { node: host, width };
    },
    pptx(p, stage) {
      const host = el("div", "pv-measure");
      stage.appendChild(host);
      units = Pages.renderDeck(host, p);
      host.classList.remove("pv-measure");
      view = { node: host, width: units[0].offsetWidth, height: units[0].offsetHeight + 8, max: 2 };
    },
    markdown(p, stage) {
      if (raw) return code(p.text, "plain", stage);
      const paper = el("article", "pv-paper");
      paper.dir = "auto";
      paper.appendChild(Text.parseMarkdownToNodes(p.text, document, openLink));
      stage.appendChild(paper);
      view = { node: paper };
    },
    xlsx(p, stage) {
      const tabs = $("pv-tabs");
      tabs.hidden = p.sheets.length < 2;
      tabs.replaceChildren(...p.sheets.map((s, i) => {
        const b = el("button", "pv-sheet-tab", s.name || trText("Planilha {0}", [i + 1]));
        b.type = "button";
        b.setAttribute("role", "tab");
        b.setAttribute("aria-selected", String(i === sheetIndex));
        b.setAttribute("aria-controls", "pv-stage");
        b.tabIndex = i === sheetIndex ? 0 : -1;
        b.addEventListener("click", () => pickSheet(i));
        return b;
      }));
      showSheet(p.sheets[sheetIndex], stage);
    },
    csv(p, stage) {
      if (raw) return code(p.raw, "plain", stage);
      showSheet(Text.csvSheet(p.rows), stage);
    },
    text(p, stage) {
      let text = p.text;
      if (p.language === "json" && !raw) {
        try { text = JSON.stringify(JSON.parse(text), null, 2); } catch (_) { /* shown as it is */ }
      }
      code(text, p.language, stage);
    },
    zip(p, stage) {
      const files = p.entries.filter((e) => !e.is_dir).sort((a, b) => a.name.localeCompare(b.name, undefined, { numeric: true }));
      if (!files.length) return stage.appendChild(card(p.name, trText("Este arquivo está vazio.")));
      const box = el("div", "pv-card pv-zip");
      const table = el("table", "pv-table");
      const head = el("tr");
      head.append(el("th", "", trText("Nome")), el("th", "is-end", trText("Tamanho")));
      const body = el("tbody");
      for (const f of files.slice(0, ZIP_ROWS)) {
        const row = el("tr");
        const cut = f.name.lastIndexOf("/") + 1;
        const name = el("td");
        name.append(el("span", "pv-dim", f.name.slice(0, cut)), f.name.slice(cut));
        row.append(name, el("td", "is-end", formatBytes(f.uncompressed_size)));
        body.appendChild(row);
      }
      const top = el("thead");
      top.appendChild(head);
      table.append(top, body);
      const wrap = el("div", "pv-table-wrap");
      wrap.append(table);
      box.append(el("h2", "", trText("Conteúdo do arquivo ZIP")), wrap);
      stage.appendChild(box);
    },
  };

  function code(text, language, stage) {
    if (!text.trim()) return stage.appendChild(card(payload.name, trText("Este arquivo está vazio.")));
    if (wrapLines === null) wrapLines = language === "plain";
    const node = Text.renderCode(text, language);
    node.classList.toggle("is-wrapped", wrapLines);
    stage.appendChild(node);
    view = { node };
  }

  function showSheet(data, stage) {
    if (!data || !data.rows.length) return stage.appendChild(card(data && data.name ? data.name : payload.name, trText("Esta planilha está vazia.")));
    stage.classList.add("is-sheet");
    $("pv-cell").hidden = false;
    $("pv-cell-at").textContent = "";
    $("pv-cell-text").textContent = trText("Clique em uma célula para ver o conteúdo completo");
    $("pv-cell").classList.add("is-hint");
    sheet = Text.renderSheet(data, (at, text) => {
      $("pv-cell").classList.remove("is-hint");
      $("pv-cell-at").textContent = at;
      $("pv-cell-text").textContent = text;
    });
    stage.appendChild(sheet.node);
    view = { node: sheet.node };
  }

  function pickSheet(index) {
    sheetIndex = index;
    render();
    const tab = $("pv-tabs").children[index];
    if (tab) tab.focus();
  }

  function render() {
    clearUrls();
    clearMarks();
    if (root.CSS && root.CSS.highlights) for (const k of ["comment", "string", "number", "word"]) root.CSS.highlights.delete("code-" + k);
    const stage = $("pv-stage");
    stage.className = "pv-stage";
    stage.replaceChildren();
    stage.scrollTo(0, 0);
    $("pv-tabs").hidden = true;
    $("pv-cell").hidden = true;
    sheet = null;
    view = null;
    units = [];
    syncToolbar();
    if (draw[payload.content_type]) draw[payload.content_type](payload, stage);
    else stage.appendChild(card(payload.name, payload.reason || trText("Visualização não disponível para este tipo de arquivo."), actions()));
    syncToolbar();
    applyZoom();
    updatePosition();
    if (!$("pv-find").hidden) {
      if (canSearch()) runSearch();
      else closeFind();
    }
  }

  async function loadPreview() {
    const turn = ++loads;
    // Nothing of the file before may stay, its buttons would act on the new one.
    payload = null;
    clearUrls();
    clearMarks();
    units = [];
    view = null;
    sheet = null;
    for (const b of document.querySelectorAll(".pv-actions button, #pv-zoom-group, #pv-position, #pv-tabs, #pv-cell, #pv-banner, #pv-temp, #pv-badge")) b.hidden = true;
    $("pv-name").textContent = trText("Carregando…");
    $("pv-meta").textContent = "";
    const stage = $("pv-stage");
    stage.className = "pv-stage";
    const loading = el("div", "pv-loading");
    loading.append(el("span", "sr-only", trText("Carregando…")));
    stage.replaceChildren(loading);
    stage.setAttribute("aria-busy", "true");
    try {
      const p = await invoke("get_preview_data");
      if (turn !== loads) return;
      payload = p;
      raw = false;
      wrapLines = null;
      sheetIndex = 0;
      fitted = true;
      turns = 0;
      zoom = 1;
      document.title = "Zeph — " + p.name;
      render();
    } catch (e) {
      if (turn !== loads) return;
      $("pv-name").textContent = trText("Não foi possível abrir");
      const errCard = card(trText("Não foi possível abrir"), String(e && e.message ? e.message : e));
      const retryRow = el("div", "pv-card-actions");
      const retryBtn = el("button", "pv-btn", trText("Tentar novamente"));
      retryBtn.type = "button";
      retryBtn.addEventListener("click", loadPreview);
      retryRow.append(retryBtn);
      errCard.append(retryRow);
      stage.replaceChildren(errCard);
    }
    stage.removeAttribute("aria-busy");
    if (document.activeElement === document.body) stage.focus({ preventScroll: true });
  }

  root.__zephPreviewLoad = loadPreview;

  // -------------------------------------------------------------- events

  function pan(stage) {
    let from = null;
    stage.addEventListener("pointerdown", (e) => {
      if (e.button !== 0 || !stage.classList.contains("can-pan")) return;
      from = { x: e.clientX, y: e.clientY, left: stage.scrollLeft, top: stage.scrollTop };
      stage.setPointerCapture(e.pointerId);
      stage.classList.add("is-panning");
    });
    stage.addEventListener("pointermove", (e) => {
      if (!from) return;
      stage.scrollLeft = from.left - (e.clientX - from.x);
      stage.scrollTop = from.top - (e.clientY - from.y);
    });
    const stop = () => {
      from = null;
      stage.classList.remove("is-panning");
    };
    stage.addEventListener("pointerup", stop);
    stage.addEventListener("pointercancel", stop);
  }

  function onKey(e) {
    const inField = e.target instanceof HTMLInputElement;
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    if (e.key === "Tab") document.body.classList.add("by-keyboard");
    if (e.key === "Escape") {
      e.preventDefault();
      if (!$("pv-find").hidden) closeFind();
      else invoke("close_preview").catch(fail);
      return;
    }
    if (!payload) return;
    const done = () => e.preventDefault();
    if (ctrl && key === "f") {
      if (!$("pv-find-open").hidden) {
        done();
        openFind();
      }
    } else if (e.key === "F3" || (ctrl && key === "g")) {
      if (!$("pv-find-open").hidden) {
        done();
        if ($("pv-find").hidden) openFind();
        else stepMatch(e.shiftKey ? -1 : 1);
      }
    } else if (ctrl && key === "s") {
      done();
      $("pv-save").click();
    } else if (ctrl && (key === "+" || key === "=" || key === "-") && view) {
      done();
      stepZoom(key === "-" ? -1 : 1);
    } else if (ctrl && key === "0" && view) {
      done();
      refit();
    } else if (ctrl && key === "1" && view) {
      done();
      zoomTo(1);
    } else if (inField || ctrl || e.altKey) {
      // Typing, or a shortcut of the system.
    } else if (key === "r" && payload.content_type === "image") {
      done();
      rotate();
    } else if (sheet && /^arrow/.test(key) && document.activeElement === $("pv-stage")) {
      done();
      sheet.move((key === "arrowright") - (key === "arrowleft"), (key === "arrowdown") - (key === "arrowup"));
    } else if (payload.content_type === "pptx" && (key === "pagedown" || key === "pageup")) {
      done();
      goToUnit(currentUnit() + (key === "pagedown" ? 1 : -1));
    }
  }

  function rotate() {
    turns = (turns + 1) % 4;
    applyZoom();
  }

  document.addEventListener("DOMContentLoaded", () => {
    const stage = $("pv-stage");
    const on = (id, fn) => $(id).addEventListener("click", fn);
    on("pv-toggle-mode", () => {
      raw = !raw;
      wrapLines = null;
      render();
    });
    on("pv-wrap", () => {
      wrapLines = !wrapLines;
      stage.querySelector(".pv-code-wrap").classList.toggle("is-wrapped", wrapLines);
      $("pv-wrap").setAttribute("aria-pressed", String(wrapLines));
    });
    let copyTimer = 0;
    on("pv-copy", async () => {
      const button = $("pv-copy");
      const text = payload.raw !== undefined ? payload.raw : payload.text || "";
      try {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          await navigator.clipboard.writeText(text);
        } else {
          const ta = document.createElement("textarea");
          ta.value = text;
          ta.style.cssText = "position:fixed;opacity:0";
          document.body.append(ta);
          ta.select();
          const ok = document.execCommand("copy");
          ta.remove();
          if (!ok) throw new Error(trText("Não foi possível copiar."));
        }
        clearTimeout(copyTimer);
        label(button, trText("Copiado ✓"));
        copyTimer = setTimeout(() => label(button, trText("Copiar texto")), 2000);
      } catch (e) { fail(e); }
    });
    on("pv-zoom-out", () => stepZoom(-1));
    on("pv-zoom-in", () => stepZoom(1));
    on("pv-zoom-reset", () => zoomTo(1));
    on("pv-zoom-fit", refit);
    on("pv-rotate", rotate);
    on("pv-find-open", () => ($("pv-find").hidden ? openFind() : closeFind()));
    on("pv-find-close", closeFind);
    on("pv-find-prev", () => stepMatch(-1));
    on("pv-find-next", () => stepMatch(1));
    $("pv-find-input").addEventListener("input", runSearch);
    $("pv-find-input").addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        stepMatch(e.shiftKey ? -1 : 1);
      }
    });
    on("pv-save", async () => {
      const shown = payload;
      try {
        const res = await invoke("save_preview_as");
        if (!res) return;
        showStatus(trText("Salvo como {0}.", [res.name]));
        if (payload !== shown) return;
        Object.assign(payload, { is_temp: false, can_reveal: true, name: res.name });
        syncToolbar();
      } catch (e) { fail(e); }
    });
    on("pv-extract", async () => {
      const shown = payload;
      try {
        const res = await invoke("extract_preview_zip");
        if (!res) return;
        showStatus(trText(res.count === 1 ? "{0} arquivo extraído em {1}." : "{0} arquivos extraídos em {1}.", [res.count, res.folder_name]));
        if (payload !== shown) return;
        payload.can_reveal = true;
        syncToolbar();
      } catch (e) { fail(e); }
    });
    on("pv-open", () => invoke("open_preview_external").catch(fail));
    on("pv-reveal", () => invoke("reveal_preview_file").catch(fail));
    $("pv-tabs").addEventListener("keydown", (e) => {
      if (!payload || !payload.sheets || !payload.sheets.length) return;
      if (e.key === "Home") { e.preventDefault(); pickSheet(0); return; }
      if (e.key === "End") { e.preventDefault(); pickSheet(payload.sheets.length - 1); return; }
      const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!by) return;
      e.preventDefault();
      const step = document.documentElement.dir === "rtl" ? -by : by;
      pickSheet((sheetIndex + step + payload.sheets.length) % payload.sheets.length);
    });

    stage.addEventListener("click", (e) => {
      const a = e.target.closest(".pv-docx a, .pv-deck a");
      if (!a) return;
      e.preventDefault();
      openLink(a.getAttribute("href"));
    });
    stage.addEventListener("scroll", updatePosition, { passive: true });
    window.addEventListener("wheel", (e) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      if (view && stage.contains(e.target)) stepZoom(e.deltaY < 0 ? 1 : -1, e.clientX, e.clientY);
    }, { passive: false });
    stage.addEventListener("dblclick", (e) => {
      if (!view || view.kind !== "image") return;
      if (fitted) zoomTo(Math.max(1, fitZoom() * 2), e.clientX, e.clientY);
      else refit();
    });
    pan(stage);
    new ResizeObserver(() => { if (view && fitted) applyZoom(); }).observe(stage);
    window.addEventListener("keydown", onKey);
    window.addEventListener("pagehide", clearUrls);
    loadPreview();
  });
})(typeof window !== "undefined" ? window : globalThis);
