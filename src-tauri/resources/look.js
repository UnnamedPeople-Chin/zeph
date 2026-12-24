// Settings -> Look, on WhatsApp's page: Zeph's colours instead of WhatsApp's grey
// and green, and "Zeph" instead of the WhatsApp name above the chat list.
// WhatsApp keeps its colours in custom properties (--WDS-*); only those are
// replaced, so its layout is untouched. If WhatsApp renames them, its own colours
// come back. look.rs sets the first state and calls __zephLook on changes.
(function () {
  "use strict";
  if (location.origin !== "https://web.whatsapp.com" || window.__zephLook) return;
  // [fill in dark, fill in light, text in light], as in settings-ui/accent.css.
  var ACCENTS = {
    breeze: ["#22d3ee", "#0891b2", "#0b6580"],
    ember: ["#ff9678", "#dc6039", "#a33a17"],
    iris: ["#b7a4ff", "#8f78ee", "#5a3fc0"],
    moss: ["#a9d65c", "#68921f", "#476712"],
  };
  // The dark theme's surfaces, darkest first, as in settings-ui/accent.css.
  var BACKDROPS = {
    zeph: ["#0b1220", "#0f192a", "#131e31", "#1b2940"],
    abyss: ["#03151a", "#061e25", "#0a2830", "#10363f"],
    graphite: ["#000000", "#0b0b0c", "#141416", "#1e1e21"],
    pixel: ["#120b26", "#1a1136", "#221744", "#2f2058"],
    glass: ["#0d1119", "#141927", "#1b2231", "#273045"]
  };
  // What Zeph itself draws on this page (account menu, blur panel, what's new) wears the
  // colours of Zeph's own pages, as in settings-ui: card, hover, line, a switch
  // that is off, text, dim text. The two "wa" rows go with WhatsApp's colours.
  var OWN = {
    light: ["#ffffff", "#e2eaf5", "#d3deec", "#71829b", "#101b2d", "#51617a"],
    zeph: ["#131e31", "#1b2940", "#24344e", "#6b7f9e", "#e8eef8", "#a3b3cb"],
    abyss: ["#0a2830", "#10363f", "#1a4a55", "#5f8e96", "#e3f2f3", "#9cc3c9"],
    graphite: ["#141416", "#1e1e21", "#2a2a2e", "#6e6e76", "#ececef", "#a6a6ad"],
    pixel: ["#221744", "#2f2058", "#4a3585", "#7d6bb8", "#efe9ff", "#b8a9e0"],
    glass: ["#1b2231", "#273045", "#333d55", "#7482a0", "#eef2fa", "#c4cde0"],
    waLight: ["#ffffff", "#eceae7", "#e5e2de", "#7e8585", "#0a0a0a", "#5e5e5e"],
    waDark: ["#232626", "#363a3a", "#3a3f3f", "#686e6e", "#fafafa", "#a1a5a5"]
  };
  var painted = {};
  function own(dark) {
    var wa = look.page_colors === "whatsapp", accent = ACCENTS[look.accent] || ACCENTS.breeze;
    var c = wa ? OWN[dark ? "waDark" : "waLight"] : dark ? OWN[look.backdrop] || OWN.zeph : OWN.light;
    var glass = dark && !wa && look.backdrop === "glass" ? look.glass || 0.6 : 0;
    var square = look.backdrop === "pixel", values = {
      scheme: dark ? "dark" : "light", card: c[0], hover: c[1], line: c[2], off: c[3], fg: c[4], dim: c[5],
      fill: accent[dark ? 0 : 1], ink: accent[dark ? 0 : 2],
      // The panel itself: see-through and blurred with the Glass background.
      panel: glass ? "rgba(" + rgb(c[0]) + "," + (1 - 0.2 * glass).toFixed(2) + ")" : c[0],
      blur: glass ? "blur(24px) saturate(1.4)" : "none",
      radius: square ? "0px" : "14px", pill: square ? "0px" : "20px"
    };
    for (var name in values) {
      if (painted[name] === values[name]) continue;
      painted[name] = values[name];
      document.documentElement.style.setProperty("--zeph-" + name, values[name]);
    }
  }
  function surfaces() {
    return BACKDROPS[look.backdrop] || BACKDROPS.zeph;
  }
  function rgb(hex) {
    return [1, 3, 5].map(function (i) { return parseInt(hex.slice(i, i + 2), 16); });
  }
  function mix(a, b, share) {
    b = rgb(b);
    return rgb(a).map(function (v, i) { return Math.round(v * share + b[i] * (1 - share)); });
  }
  function colours(dark, name) {
    var accent = ACCENTS[name] || ACCENTS.breeze, b = surfaces(), out = {};
    function set(value, names) {
      names.split(" ").forEach(function (n) { out[n] = typeof value === "string" ? rgb(value) : value; });
    }
    if (dark) {
      set(b[0], "surface-default background-wash-inset background-wash-plain components-surface-nav-bar systems-chat-surface-tray systems-chat-background-wallpaper");
      set(b[1], "background-elevated-wash-inset background-elevated-wash-plain");
      set(b[2], "surface-emphasized surface-elevated-default systems-bubble-surface-business systems-bubble-surface-e2e systems-bubble-surface-system");
      set(b[3], "surface-elevated-emphasized systems-bubble-surface-incoming systems-chat-surface-composer components-profile-photo-surface-gray components-member-label-surface-gray");
      set(accent[0], "accent content-action-emphasized content-external-link persistent-activity-indicator persistent-always-branded");
      set(mix(accent[0], b[0], 0.24), "accent-deemphasized components-filter-surface-selected secondary-positive-deemphasized");
      set(mix(accent[0], "#ffffff", 0.4), "accent-emphasized");
      set(mix(accent[0], b[0], 0.28), "systems-bubble-surface-outgoing");
    } else {
      set("#edf2f9", "background-wash-inset background-elevated-wash-inset components-surface-nav-bar surface-emphasized surface-elevated-emphasized systems-chat-surface-tray");
      set("#e3ebf6", "systems-chat-background-wallpaper");
      set(accent[1], "accent persistent-activity-indicator persistent-always-branded");
      set(accent[2], "content-action-emphasized content-external-link accent-emphasized");
      set(mix(accent[1], "#ffffff", 0.18), "accent-deemphasized components-filter-surface-selected secondary-positive-deemphasized");
      set(mix(accent[1], "#ffffff", 0.2), "systems-bubble-surface-outgoing");
    }
    set("#0b1220", "content-on-accent");
    return out;
  }
  // The chat area can carry a theme class of its own, which would keep WhatsApp's
  // colours there. Finds the classes of the default theme by its green (the names
  // are generated); a chat theme the user picked has other colours and stays.
  var scanned = new WeakMap();
  // The Glass background also finds the classes that paint WhatsApp's large
  // surfaces: the page and its panels, and the bars around a chat.
  var LIT = {
    "var(--WDS-surface-default)": "page", "var(--WDS-background-wash-plain)": "page", "var(--WDS-background-wash-inset)": "page",
    "var(--WDS-systems-chat-background-wallpaper)": "page",
    "var(--WDS-background-elevated-wash-plain)": "page", "var(--WDS-background-elevated-wash-inset)": "page",
    "var(--WDS-components-surface-nav-bar)": "bar", "var(--WDS-systems-chat-surface-tray)": "bar"
  };
  // Glass, on WhatsApp's page: the light of settings-ui/glass.css at half strength,
  // for the dim text on it. WhatsApp moves its whole page with a transform, so the
  // light cannot be lined up with the window (background-attachment). Each surface
  // has its own instead, from its top corner and as large as the window: thin bars
  // above each other then show nearly the same light and no stripes. Surfaces stay
  // solid, so a panel that opens over the chat list hides it.
  // Rows of a list show the list behind them, or each would repeat the light. In a
  // chat (#main) they are messages, whose parts keep their own colour.
  var ROWS = ':where(:is([role=row],[role=listitem],[style*="translateY("][style*="height:"]):not(#main *))';
  function light() {
    var a = rgb((ACCENTS[look.accent] || ACCENTS.breeze)[0]), g = look.glass || 0.6, page = [], bar = [];
    Array.prototype.forEach.call(document.styleSheets || [], function (sheet) {
      try { var lit = themeRules(sheet).lit; page = page.concat(lit.page); bar = bar.concat(lit.bar); } catch (e) { /* as in defaultThemes */ }
    });
    var glow = "radial-gradient(60vw 110vh at 0 0,rgba(" + a + "," + (0.24 * g).toFixed(3) + "),rgba(" + a + ",0))";
    var veil = "rgba(255,255,255," + (0.06 * g).toFixed(3) + ")", out = "";
    [[page, glow], [bar, "linear-gradient(" + veil + "," + veil + ")," + glow]].forEach(function (part) {
      if (part[0].length) out += ":where(" + part[0].join(",") + "):where(:not([role=row] *)){background-image:" + part[1] + "}";
    });
    // Not with :where() around the class: this has to win over WhatsApp's own rule.
    var inRows = page.map(function (selector) { return ROWS + " :is(" + selector + ")"; });
    return out + (inRows.length ? inRows.join(",") + "{background:none}" : "");
  }
  function themeRules(sheet) {
    var found = scanned.get(sheet);
    if (found) return found;
    found = [];
    found.lit = { page: [], bar: [] };
    (function walk(rules, media) {
      for (var i = 0; i < rules.length; i++) {
        var r = rules[i];
        if (r.style && r.style.getPropertyValue("--WDS-systems-bubble-surface-outgoing")) found.push(r);
        else if (r.cssRules && r.cssRules.length) walk(r.cssRules, media || r.media);
        else if (r.style && r.selectorText && !media) {
          var paints = LIT[r.style.getPropertyValue("background-color")];
          if (paints && r.selectorText.indexOf("::") < 0) found.lit[paints].push(r.selectorText);
        }
      }
    })(sheet.cssRules);
    scanned.set(sheet, found);
    return found;
  }
  function defaultThemes(dark) {
    var root = document.documentElement, page = getComputedStyle(root), out = [":root"];
    function value(rule, name) {
      var v = rule.style.getPropertyValue("--WDS-" + name).trim(), ref = /^var\((--[\w-]+)\)$/.exec(v);
      return (ref ? page.getPropertyValue(ref[1]).trim() : v).toUpperCase();
    }
    Array.prototype.forEach.call(document.styleSheets || [], function (sheet) {
      var rules;
      try { rules = themeRules(sheet); } catch (e) { return; } // not loaded yet, or another origin's
      rules.forEach(function (r) {
        if (value(r, "systems-bubble-surface-outgoing") !== (dark ? "#144D37" : "#D9FDD3")) return;
        if (value(r, "accent") !== (dark ? "#21C063" : "#1DAA61")) return;
        // A whole-page theme counts only when it is this page's own.
        if (value(r, "surface-default") && !root.matches(r.selectorText)) return;
        out.push(r.selectorText);
      });
    });
    return out.join(",");
  }
  function css(dark) {
    var all = colours(dark, look.accent), text = defaultThemes(dark) + "{";
    for (var name in all) {
      text += "--WDS-" + name + ":rgb(" + all[name] + ")!important;--WDS-" + name + "-RGB:" + all[name] + "!important;";
    }
    // Names that WhatsApp sets on <body>, not on the root. The last ones are older
    // greens: the ring of an unseen status, the search icon and a few links.
    var back = (dark ? surfaces()[0] : "#edf2f9") + "!important;";
    // The viewer of a status is dark on a light page too, with a dark theme of its
    // own. This is the space around the picture; the #id only makes it win over the
    // theme's classes above, which can be the viewer's too.
    text += "}:is(#zeph,[data-animate-status-viewer],[data-testid=status-viewer-page]){" +
      "--WDS-surface-elevated-emphasized:rgb(" + rgb(surfaces()[0]) + ")!important;";
    text += "}" + (dark && look.backdrop === "glass" ? light() : "");
    return text + ":root,body{--WDS-app-wash:" + back + "--app-background:" + back + "--navbar-background:" + back +
      "--status-ring-unread:var(--WDS-accent)!important;--icon-high-emphasis:var(--WDS-content-action-emphasized)!important;" +
      "--icon-primary:var(--WDS-content-action-emphasized)!important;--link-alt:var(--WDS-content-action-emphasized)!important}";
  }
  function wordmarkText() {
    return look.wordmark === "zeph" ? "Zeph" : look.wordmark === "custom" ? String(look.wordmark_text || "") : "";
  }
  // Only above the chat list: the sign-in page must keep saying whose it is.
  // The name takes the picture's place in the line instead of lying over it: the
  // span is inline around a block picture, so nothing can be centred on it.
  function wordmarkCss(text) {
    var mark = ":root:has(#pane-side) header [data-icon^=wa-wordmark]";
    var escaped = Array.from(text).map(function (c) { return /[\w ]/.test(c) ? c : "\\" + c.codePointAt(0).toString(16) + " "; }).join("");
    return mark + "{display:inline-flex;align-items:center;max-width:100%}" + mark + " svg{display:none}" +
      mark + "::after{content:\"" + escaped + "\";max-width:min(17rem,24vw);overflow:hidden;text-overflow:ellipsis;white-space:nowrap;" +
      "font:600 24px/1.35 system-ui,'Segoe UI',sans-serif;letter-spacing:-.01em;color:var(--WDS-content-default,currentColor)}";
  }

  var look = {}, sheet = null, timer = 0, tries = 0;
  // Asks WhatsApp's own colours, so ours must be off. Null before its styles load.
  function pageIsDark() {
    var value = getComputedStyle(document.documentElement).getPropertyValue("--WDS-surface-default").trim();
    return /^#[0-9a-f]{6}$/i.test(value) ? rgb(value)[0] < 128 : null;
  }
  function paint() {
    timer = 0;
    if (!document.documentElement) return later(50);
    var dark = null;
    try {
      if (!sheet) {
        sheet = new CSSStyleSheet();
        document.adoptedStyleSheets = document.adoptedStyleSheets.concat(sheet);
      }
      sheet.replaceSync("");
      var name = wordmarkText(), text = name ? wordmarkCss(name) : "";
      dark = pageIsDark();
      if (dark === null) { if (tries++ < 120) later(250); }
      else if (look.page_colors !== "whatsapp") text += css(dark);
      sheet.replaceSync(text);
    } catch (e) { /* an older engine: WhatsApp keeps its own look */ }
    own(dark === null ? matchMedia("(prefers-color-scheme: dark)").matches : dark);
  }
  function later(ms) { if (!timer) timer = setTimeout(paint, ms); }
  window.__zephLook = function (next) { look = next || {}; tries = 0; paint(); if (window.__zephList) window.__zephList(look.chat_list); };

  // WhatsApp switches theme with a class, or follows the system by media query.
  function watch() {
    var observer = new MutationObserver(function () { later(0); });
    [document.documentElement, document.body].forEach(function (e) {
      if (e) observer.observe(e, { attributes: true, attributeFilter: ["class"] });
    });
    later(0);
  }
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", watch, { once: true });
  else watch();
  document.addEventListener("load", function (e) { if (e.target && e.target.tagName === "LINK") later(0); }, true);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", function () { later(0); });
  window.__zephLook(window.__zephLookFirst);
})();
