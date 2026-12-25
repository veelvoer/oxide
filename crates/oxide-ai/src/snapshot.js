(function (max, from) {
  // The page as text, with a number before everything that can be used. The numbers are kept in window.__ox.
  const els = [], out = [];
  let last = "";
  const vis = e => {
    if (e.checkVisibility && !e.checkVisibility({ checkOpacity: false, checkVisibilityCSS: true })) return false;
    const r = e.getBoundingClientRect();
    return r.width > 1 && r.height > 1;
  };
  const clean = s => (s || "").replace(/\s+/g, " ").trim();
  const ROLES = ["button", "link", "checkbox", "menuitem", "menuitemcheckbox", "menuitemradio", "tab", "option", "switch", "combobox", "radio", "textbox", "searchbox", "slider", "treeitem"];
  const usable = e => {
    const t = e.tagName;
    if (t === "A") return e.hasAttribute("href") || e.hasAttribute("onclick");
    if (t === "INPUT") return e.type !== "hidden";
    if (["BUTTON", "SELECT", "TEXTAREA", "SUMMARY"].includes(t)) return true;
    if (e.isContentEditable && !(e.parentElement && e.parentElement.isContentEditable)) return true;
    return ROLES.includes(e.getAttribute("role")) || e.hasAttribute("onclick");
  };
  const label = e => {
    const by = e.getAttribute("aria-labelledby");
    const byText = by ? by.split(/\s+/).map(i => { const x = e.getRootNode().getElementById && e.getRootNode().getElementById(i); return x ? x.textContent : ""; }).join(" ") : "";
    const lab = e.labels && e.labels.length ? Array.from(e.labels).map(l => l.textContent).join(" ") : "";
    const img = e.querySelector && e.querySelector("img[alt], svg title");
    const own = e.tagName === "INPUT" && !["submit", "button", "reset"].includes(e.type) || e.tagName === "TEXTAREA" || e.tagName === "SELECT" ? "" : e.innerText || e.value;
    return clean(e.getAttribute("aria-label") || byText || lab || own || e.placeholder || e.title || (img && (img.alt || img.textContent)) || e.name || "").slice(0, 120);
  };
  const describe = e => {
    const t = e.tagName.toLowerCase(), role = e.getAttribute("role");
    let kind = role || (t === "a" ? "link" : t === "input" ? (["submit", "button", "reset"].includes(e.type) ? "button" : e.type === "text" ? "field" : e.type) : t === "textarea" || e.isContentEditable ? "field" : t);
    let s = "[" + els.length + "] " + kind + ' "' + label(e) + '"';
    if (t === "select") s += " = " + clean(e.selectedOptions[0] && e.selectedOptions[0].text) + " (choices: " + Array.from(e.options).slice(0, 30).map(o => clean(o.text)).join(" | ") + ")";
    else if (e.type === "password") s += e.value ? " (filled in)" : " (empty)";
    else if (e.type === "checkbox" || e.type === "radio") s += e.checked ? " (on)" : " (off)";
    else if (t === "input" && !["submit", "button", "reset", "file"].includes(e.type) || t === "textarea") s += ' = "' + clean(e.value).slice(0, 200) + '"';
    if (e.getAttribute("aria-checked") === "true" || e.getAttribute("aria-selected") === "true") s += " (on)";
    if (e.disabled || e.getAttribute("aria-disabled") === "true") s += " (disabled)";
    return s;
  };
  const say = s => { if (s && s !== last) { out.push(s); last = s; } };
  let line = "";
  const flush = () => { const l = clean(line); line = ""; say(l); };
  const BLOCK = /^(P|DIV|SECTION|ARTICLE|LI|TR|H[1-6]|HEADER|FOOTER|MAIN|NAV|ASIDE|UL|OL|TABLE|FORM|FIELDSET|DT|DD|PRE|BLOCKQUOTE|BR|HR|DIALOG)$/;
  const walk = n => {
    if (n.nodeType === 3) { line += n.nodeValue; return; }
    if (n.nodeType !== 1 && n.nodeType !== 11) return;
    if (n.nodeType === 1) {
      if (["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "HEAD"].includes(n.tagName)) return;
      if (n.getAttribute("aria-hidden") === "true" && !n.querySelector("a,button,input")) return;
      if (usable(n)) {
        if (!vis(n) && !(n.tagName === "INPUT" && n.type === "file")) return;
        flush(); say(describe(n)); els.push(n); return;
      }
      if (n.tagName === "IFRAME") {
        flush();
        try { if (vis(n) && n.contentDocument && n.contentDocument.body) { say("(frame)"); walk(n.contentDocument.body); flush(); return; } } catch (e) {}
        if (vis(n)) say("(a frame of another site that cannot be read: " + clean(n.title || n.src).slice(0, 80) + "; use a screenshot and click_at)");
        return;
      }
      if (n.tagName === "IMG") { if (n.alt && vis(n)) line += " (picture: " + n.alt + ") "; return; }
      const st = getComputedStyle(n);
      if (st.display === "none" || st.visibility === "hidden" && !n.querySelector("*")) return;
    }
    const block = n.nodeType === 1 && BLOCK.test(n.tagName);
    if (block) flush();
    if (n.nodeType === 1 && /^H[1-6]$/.test(n.tagName)) line += "#".repeat(+n.tagName[1]) + " ";
    if (n.nodeType === 1 && n.tagName === "TD") line += " | ";
    const kids = n.shadowRoot ? [n.shadowRoot] : n.tagName === "SLOT" ? n.assignedNodes({ flatten: true }) : n.childNodes;
    for (const k of (kids.length ? kids : n.childNodes)) walk(k);
    if (block) flush();
  };
  // an open dialog is what counts
  const modal = Array.from(document.querySelectorAll('dialog[open], [role=dialog][aria-modal=true]')).filter(vis).pop();
  if (modal) say("(a dialog is open; this is the dialog)");
  if (document.body) walk(modal || document.body);
  flush();
  window.__ox = els;
  const all = out.join("\n");
  return JSON.stringify({ url: location.href, title: document.title, total: all.length, text: all.slice(from, from + max), y: Math.round(scrollY), h: Math.round(document.documentElement.scrollHeight - innerHeight) });
})
