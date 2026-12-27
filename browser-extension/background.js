// Agent Hub Browser Link: keeps a WebSocket to the hub and runs the agents' commands in this browser.
// Works in Chromium browsers (Brave: service worker) and Firefox browsers (Zen: event page).
const api = globalThis.browser ?? globalThis.chrome;

let ws = null;
let status = { state: "unpaired", detail: "" };
let lastError = "";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function settings() {
  return api.storage.local.get(["hub", "key", "name", "user"]);
}

function setStatus(state, detail = "") {
  status = { state, detail };
}

// An install that ships a config.json ({hub, key, name, user}) comes paired; the popup can still change it.
async function preset() {
  // only once, so Unpair in the popup sticks
  if ((await api.storage.local.get("presetDone")).presetDone) return;
  await api.storage.local.set({ presetDone: true });
  try {
    const r = await fetch(api.runtime.getURL("config.json"));
    if (!r.ok) return;
    const c = await r.json();
    if (c.key && c.hub) await api.storage.local.set({ hub: c.hub, key: c.key, name: c.name || "browser", user: c.user || "" });
  } catch {}
}

let preseeded = false;
async function connect() {
  let s = await settings();
  if (!s.key && !preseeded) {
    preseeded = true;
    await preset();
    s = await settings();
  }
  if (!s.key || !s.hub) return setStatus("unpaired");
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
  // "localhost" may resolve to ::1 first while the hub listens on 127.0.0.1 only (podman -p 127.0.0.1:…)
  const url = s.hub.replace(/^http/i, "ws").replace(/\/+$/, "").replace(/^(wss?:\/\/)localhost(?=[:/]|$)/i, "$1127.0.0.1") +
    "/api/browser/connect?key=" + encodeURIComponent(s.key) + "&name=" + encodeURIComponent(s.name || "browser");
  setStatus("connecting", s.hub);
  let sock;
  try {
    sock = new WebSocket(url);
  } catch (e) {
    return setStatus("offline", String(e));
  }
  ws = sock;
  sock.onopen = () => setStatus("connected", `${s.name} → ${s.hub} as ${s.user}`);
  sock.onclose = (e) => {
    if (ws === sock) ws = null;
    // 1006 straight away with a valid hub usually means the key was refused (password changed)
    setStatus("offline", e.reason || lastError || "The hub is not reachable; retrying.");
  };
  sock.onerror = () => { lastError = "The hub is not reachable; retrying."; };
  sock.onmessage = (e) => onMessage(sock, e.data);
}

async function onMessage(sock, data) {
  let msg;
  try { msg = JSON.parse(data); } catch { return; }
  if (msg.type === "hello") return;
  if (msg.id == null || !msg.method) return;
  let reply;
  try {
    reply = { id: msg.id, result: await run(msg.method, msg.params || {}) };
  } catch (e) {
    reply = { id: msg.id, error: (e && e.message) || String(e) };
  }
  if (sock.readyState === WebSocket.OPEN) sock.send(JSON.stringify(reply));
}

// keep the connection (and Brave's service worker) alive; reconnect after sleep or a hub restart
setInterval(() => {
  if (ws && ws.readyState === WebSocket.OPEN) ws.send('{"type":"keepalive"}');
  api.runtime.getPlatformInfo().catch(() => {});
  connect();
}, 20000);
api.alarms.create("agent-hub-reconnect", { periodInMinutes: 0.5 });
api.alarms.onAlarm.addListener(() => connect());
api.runtime.onStartup.addListener(() => connect());
api.runtime.onInstalled.addListener(() => connect());
api.storage.onChanged.addListener((c) => {
  if (c.key || c.hub || c.name) {
    if (ws) { const old = ws; ws = null; old.close(); }
    connect();
  }
});
api.runtime.onMessage.addListener((m, _sender, send) => {
  if (m === "status") { send(status); return; }
  if (m === "reconnect") { connect().then(() => send(status)); return true; }
});
connect();

// ------------------------------------------------------------------ commands

function tabInfo(t) {
  return { tabId: t.id, windowId: t.windowId, active: t.active, title: t.title, url: t.url, status: t.status };
}

async function targetTab(p) {
  if (p.tabId != null) return api.tabs.get(Number(p.tabId));
  let [t] = await api.tabs.query({ active: true, lastFocusedWindow: true });
  if (!t) [t] = await api.tabs.query({ active: true });
  if (!t) throw new Error("No tab is open");
  return t;
}

// Wait for the tab to finish loading; `before` (its url and whether it was complete) lets us see that a
// navigation really started, so the old page doesn't count as loaded.
async function waitLoad(tabId, ms = 30000, before = null) {
  const end = Date.now() + ms;
  if (before) {
    const start = Date.now();
    while (Date.now() - start < 3000) {
      const t = await api.tabs.get(tabId);
      if (t.status !== "complete" || t.url !== before.url) break;
      await sleep(100);
    }
  } else await sleep(250);
  while (Date.now() < end) {
    const t = await api.tabs.get(tabId);
    if (t.status === "complete") return t;
    await sleep(200);
  }
  return api.tabs.get(tabId);
}

async function inPage(tabId, func, args = [], world = "ISOLATED") {
  const [r] = await api.scripting.executeScript({ target: { tabId }, func, args, world });
  const v = r && r.result;
  if (v && typeof v === "object" && v.__error) throw new Error(v.__error);
  if (r && r.error) throw new Error(String(r.error.message || r.error));
  return v;
}

// ------------------------------------------------------------------ the site's own fonts
// A user may make every page use their own font (Firefox/Zen: "Allow pages to choose their own fonts" off,
// browser.display.use_document_fonts = 0). Agents must see a site as it is designed, so screenshots and
// eval switch the site's fonts back on, and the user's choice returns a few seconds after the agent's last
// look. Chromium browsers can't force a font on pages, so there is nothing to do there.
const fontSetting = api.browserSettings && api.browserSettings.useDocumentFonts;
let fontsTimer = null;

async function siteFonts(tabId) {
  if (!fontSetting) return;
  clearTimeout(fontsTimer);
  fontsTimer = setTimeout(() => fontSetting.clear({}).catch(() => {}), 8000);
  const cur = await fontSetting.get({}).catch(() => null);
  if (!cur || cur.value) return;
  if (!/controllable_by_this_extension|controlled_by_this_extension/.test(cur.levelOfControl)) return;
  await fontSetting.set({ value: true }).catch(() => {});
  // the page lays itself out again and fetches its web fonts
  await inPage(tabId, pageFontsReady).catch(() => {});
}

// the user's setting comes back if the browser or the extension restarted while an agent was looking
if (fontSetting) fontSetting.clear({}).catch(() => {});

async function run(method, p) {
  switch (method) {
    case "tabs": {
      const tabs = await api.tabs.query({});
      return tabs.map(tabInfo);
    }
    case "open": {
      if (!p.url) throw new Error("url is missing");
      const t = await api.tabs.create({ url: p.url, active: !p.background });
      return tabInfo(await waitLoad(t.id));
    }
    case "navigate": {
      const t = await targetTab(p);
      const before = { url: t.url };
      if (p.url) await api.tabs.update(t.id, { url: p.url });
      else if (p.go === "back") await api.tabs.goBack(t.id);
      else if (p.go === "forward") await api.tabs.goForward(t.id);
      else if (p.go === "reload") await api.tabs.reload(t.id);
      else throw new Error("Give url or go (back, forward, reload)");
      const done = tabInfo(await waitLoad(t.id, 30000, p.go === "reload" ? null : before));
      if (p.url && done.url === before.url && !p.url.startsWith(before.url)) done.note = "The tab is still on the old page: the browser may have refused this URL (data: and browser pages can't be opened by extensions).";
      return done;
    }
    case "activate": {
      const t = await targetTab(p);
      await api.tabs.update(t.id, { active: true });
      await api.windows.update(t.windowId, { focused: true });
      return tabInfo(await api.tabs.get(t.id));
    }
    case "close": {
      if (p.tabId == null) throw new Error("tabId is missing");
      await api.tabs.remove(Number(p.tabId));
      return "closed";
    }
    case "snapshot": {
      const t = await targetTab(p);
      const r = await inPage(t.id, pageSnapshot, [p.selector || "", p.maxChars || 30000]);
      return { tabId: t.id, ...r };
    }
    case "click":
    case "type":
    case "press":
    case "scroll": {
      const t = await targetTab(p);
      await inPage(t.id, pageHelpers);
      const f = { click: pageClick, type: pageType, press: pagePress, scroll: pageScroll }[method];
      return inPage(t.id, f, [p]);
    }
    case "wait":
      return inPage((await targetTab(p)).id, pageWait, [p]);
    case "screenshot": {
      const t = await targetTab(p);
      if (!t.active) await api.tabs.update(t.id, { active: true });
      await api.windows.update(t.windowId, { focused: true }).catch(() => {});
      await siteFonts(t.id);
      await sleep(350);
      return { dataUrl: await api.tabs.captureVisibleTab(t.windowId, { format: "png" }) };
    }
    case "eval": {
      const t = await targetTab(p);
      await siteFonts(t.id);
      return evaluate(t, String(p.code || ""));
    }
    default:
      throw new Error("Unknown command: " + method);
  }
}

async function evaluate(tab, code) {
  try {
    return await inPage(tab.id, pageEval, [code], "MAIN");
  } catch (e) {
    // a strict content security policy forbids eval; Chromium browsers can still use the debugger
    const csp = /Content Security Policy|unsafe-eval|EvalError|call to eval/i.test(String(e && e.message));
    if (!csp || !api.debugger) throw e;
    const target = { tabId: tab.id };
    await api.debugger.attach(target, "1.3");
    try {
      const r = await api.debugger.sendCommand(target, "Runtime.evaluate", {
        expression: `(async () => {\n${code}\n})()`, awaitPromise: true, returnByValue: true, userGesture: true,
      });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
      return r.result.value ?? null;
    } finally {
      await api.debugger.detach(target).catch(() => {});
    }
  }
}

// ------------------------------------------------------------------ run inside the page
// Each function below is injected on its own: it may only use what it defines itself.

async function pageFontsReady() {
  const frame = () => new Promise((r) => requestAnimationFrame(() => r()));
  await frame();
  await Promise.race([document.fonts.ready, new Promise((r) => setTimeout(r, 3000))]);
  await frame();
  await frame();
  return true;
}

function pageEval(code) {
  // the code is a function body; its result goes back as JSON
  return Promise.resolve()
    .then(() => (0, eval)(`(async () => {\n${code}\n})()`))
    .then((v) => {
      try { return v === undefined ? null : JSON.parse(JSON.stringify(v)); } catch { return String(v); }
    })
    .catch((e) => ({ __error: (e && (e.name + ": " + e.message)) || String(e) }));
}

function pageSnapshot(selector, maxChars) {
  try {
    const hub = (globalThis.__agentHub ||= { refs: new Map(), ids: new WeakMap(), n: 0 });
    const root = selector ? document.querySelector(selector) : document.body;
    if (!root) return { __error: "Nothing matches " + selector };
    const ROLES = /^(button|link|checkbox|radio|switch|tab|menuitem|menuitemcheckbox|menuitemradio|option|combobox|textbox|searchbox|slider|spinbutton|treeitem)$/;
    const SKIP = new Set(["SCRIPT", "STYLE", "NOSCRIPT", "TEMPLATE", "SVG", "PATH", "META", "LINK", "HEAD"]);
    const out = [];
    let size = 0;
    let full = false;
    const push = (s) => {
      if (full) return;
      out.push(s);
      size += s.length;
      if (size > maxChars) full = true;
    };
    const clip = (s, n = 80) => { s = (s || "").replace(/\s+/g, " ").trim(); return s.length > n ? s.slice(0, n - 1) + "…" : s; };
    const interactive = (el) => {
      const tag = el.tagName;
      if (tag === "A" && el.hasAttribute("href")) return "link";
      if (tag === "BUTTON" || tag === "SUMMARY") return "button";
      if (tag === "SELECT") return "select";
      if (tag === "TEXTAREA") return "textbox";
      if (tag === "INPUT") {
        const t = (el.type || "text").toLowerCase();
        if (t === "hidden") return null;
        if (["button", "submit", "reset", "image"].includes(t)) return "button";
        if (t === "checkbox" || t === "radio") return t;
        return "textbox";
      }
      const role = el.getAttribute("role");
      if (role && ROLES.test(role)) return role;
      if (el.isContentEditable && !el.parentElement?.isContentEditable) return "textbox";
      if (el.hasAttribute("onclick") || el.tabIndex >= 0 && el.hasAttribute("tabindex")) return "clickable";
      return null;
    };
    const name = (el) => {
      const by = el.getAttribute("aria-labelledby");
      const lab = by && by.split(/\s+/).map((id) => document.getElementById(id)?.innerText || "").join(" ");
      return clip(el.getAttribute("aria-label") || lab || (el.labels && el.labels[0]?.innerText) || el.placeholder ||
        el.title || el.alt || (["INPUT", "SELECT", "TEXTAREA"].includes(el.tagName) ? "" : el.innerText) || (el.tagName === "SELECT" ? "" : el.value) || "");
    };
    const refOf = (el) => {
      let id = hub.ids.get(el);
      if (!id) { id = "e" + ++hub.n; hub.ids.set(el, id); }
      hub.refs.set(id, new WeakRef(el));
      return id;
    };
    const visible = (el) => {
      const s = getComputedStyle(el);
      if (s.display === "none" || s.visibility === "hidden" || el.getAttribute("aria-hidden") === "true") return false;
      const r = el.getBoundingClientRect();
      return r.width > 0 || r.height > 0 || s.display === "contents";
    };
    const block = (el) => /^(block|flex|grid|list-item|table|table-row|flow-root)$/.test(getComputedStyle(el).display);
    const walk = (node) => {
      if (full) return;
      if (node.nodeType === 3) {
        const t = node.data.replace(/\s+/g, " ");
        if (t.trim()) push(t);
        return;
      }
      if (node.nodeType !== 1 && node.nodeType !== 11) return;
      const el = node;
      if (node.nodeType === 1) {
        if (SKIP.has(el.tagName.toUpperCase()) || !visible(el)) return;
        const role = interactive(el);
        if (role) {
          let s = `[${refOf(el)}] ${role} "${name(el)}"`;
          if (role === "textbox" && el.tagName !== "DIV") s += el.type === "password" ? (el.value ? " = ••••" : "") : (el.value ? ` = "${clip(el.value, 120)}"` : "");
          if (role === "checkbox" || role === "radio") s += el.checked || el.getAttribute("aria-checked") === "true" ? " (checked)" : "";
          if (role === "select") s += ` = "${clip(el.selectedOptions[0]?.text || "")}" options: ${[...el.options].slice(0, 30).map((o) => clip(o.text, 40)).join(" | ")}`;
          if (role === "link") { try { s += " → " + new URL(el.href).pathname.slice(0, 80); } catch {} }
          push("\n" + s + "\n");
          return;
        }
        if (el.tagName === "IMG" && el.alt) push(` [image: ${clip(el.alt)}] `);
        if (el.tagName === "IFRAME") { push("\n[frame: not read]\n"); return; }
      }
      const b = node.nodeType === 1 && block(el);
      const h = node.nodeType === 1 && /^H[1-6]$/.test(el.tagName);
      if (b) push("\n");
      if (h) push("#".repeat(+el.tagName[1]) + " ");
      if (node.nodeType === 1 && el.tagName === "LI") push("- ");
      if (el.shadowRoot) walk(el.shadowRoot);
      for (const c of node.childNodes) walk(c);
      if (b) push("\n");
    };
    walk(root);
    const text = out.join("").replace(/[ \t]+\n/g, "\n").replace(/\n[ \t]+/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
    return { title: document.title, url: location.href, text: full ? text.slice(0, maxChars) + "\n… (cut: use selector or maxChars)" : text };
  } catch (e) {
    return { __error: String(e && e.message || e) };
  }
}

// Installed once per page before an action: finding elements and sending keys, shared by the actions below.
function pageHelpers() {
  if (globalThis.__agentHubFind) return;
  globalThis.__agentHubFind = (p) => {
    const hub = globalThis.__agentHub;
    if (p.ref) {
      const el = hub && hub.refs.get(String(p.ref))?.deref();
      if (!el || !el.isConnected) throw new Error(`Ref ${p.ref} is gone: take a new browser_snapshot`);
      return el;
    }
    if (p.selector) {
      const el = document.querySelector(p.selector);
      if (!el) throw new Error("Nothing matches " + p.selector);
      return el;
    }
    if (p.text) {
      const want = String(p.text).replace(/\s+/g, " ").trim().toLowerCase();
      const all = [...document.querySelectorAll("a,button,input,textarea,select,summary,label,[role],[onclick],[contenteditable],[tabindex]")];
      const said = (el) => (el.getAttribute("aria-label") || el.innerText || el.value || el.placeholder || "").replace(/\s+/g, " ").trim().toLowerCase();
      const shown = (el) => el.getClientRects().length > 0;
      const el = all.find((e) => shown(e) && said(e) === want) || all.find((e) => shown(e) && said(e).includes(want));
      if (!el) throw new Error(`Nothing clickable says “${p.text}”`);
      return el;
    }
    return null;
  };
  globalThis.__agentHubKey = (el, key, type) => {
    const named = { Enter: 13, Escape: 27, Tab: 9, Backspace: 8, Delete: 46, ArrowUp: 38, ArrowDown: 40, ArrowLeft: 37, ArrowRight: 39, Space: 32, " ": 32 };
    const keyCode = named[key] || (key.length === 1 ? key.toUpperCase().charCodeAt(0) : 0);
    const code = key.length === 1 ? (/[a-z]/i.test(key) ? "Key" + key.toUpperCase() : /\d/.test(key) ? "Digit" + key : key) : key;
    return el.dispatchEvent(new KeyboardEvent(type, { key, code, keyCode, which: keyCode, bubbles: true, cancelable: true, composed: true }));
  };
  globalThis.__agentHubPress = (el, key) => {
    const go = globalThis.__agentHubKey(el, key, "keydown");
    if (key.length === 1 || key === "Enter") globalThis.__agentHubKey(el, key, "keypress");
    globalThis.__agentHubKey(el, key, "keyup");
    return go;
  };
}

function pageClick(p) {
  try {
    const el = globalThis.__agentHubFind(p);
    if (!el) return { __error: "Give ref, selector or text" };
    el.scrollIntoView({ block: "center", inline: "center" });
    const r = el.getBoundingClientRect();
    const at = { bubbles: true, cancelable: true, composed: true, clientX: r.left + r.width / 2, clientY: r.top + r.height / 2, button: 0 };
    // what is really under the pointer gets the events (an overlay may cover the element)
    const hit = document.elementFromPoint(at.clientX, at.clientY);
    const t = hit && (el === hit || el.contains(hit)) ? hit : el;
    t.dispatchEvent(new PointerEvent("pointerdown", { ...at, pointerType: "mouse", isPrimary: true }));
    t.dispatchEvent(new MouseEvent("mousedown", at));
    if (typeof el.focus === "function") el.focus({ preventScroll: true });
    t.dispatchEvent(new PointerEvent("pointerup", { ...at, pointerType: "mouse", isPrimary: true }));
    t.dispatchEvent(new MouseEvent("mouseup", at));
    t.click();
    const covered = hit && !(el === hit || el.contains(hit) || hit.contains(el));
    return `clicked ${el.tagName.toLowerCase()}${covered ? " (another element covers it: check with a snapshot or screenshot)" : ""}`;
  } catch (e) {
    return { __error: String(e && e.message || e) };
  }
}

function pageType(p) {
  try {
    const el = globalThis.__agentHubFind(p) || document.activeElement;
    if (!el || el === document.body) return { __error: "Give ref, selector or text of the field" };
    const value = String(p.value ?? "");
    el.scrollIntoView({ block: "center" });
    if (el.tagName === "SELECT") {
      const want = value.toLowerCase();
      const o = [...el.options].find((o) => o.value === value || o.text.trim().toLowerCase() === want) ||
        [...el.options].find((o) => o.text.toLowerCase().includes(want));
      if (!o) return { __error: `No option “${value}”. Options: ${[...el.options].map((o) => o.text.trim()).join(" | ")}` };
      el.value = o.value;
      el.dispatchEvent(new Event("input", { bubbles: true }));
      el.dispatchEvent(new Event("change", { bubbles: true }));
      return `chose “${o.text.trim()}”`;
    }
    el.focus();
    const field = el.tagName === "INPUT" || el.tagName === "TEXTAREA";
    if (p.clear !== false) {
      if (field) el.select();
      else { const r = document.createRange(); r.selectNodeContents(el); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }
    } else if (field) {
      el.setSelectionRange?.(el.value.length, el.value.length);
    }
    // insertText goes through the browser's own editing, so frameworks (React, editors) see real input
    let done = value === "" ? document.execCommand("delete") : document.execCommand("insertText", false, value);
    if (field && (!done || !el.value.includes(value))) {
      el.value = p.clear !== false ? value : el.value + value;
      el.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: value }));
      done = true;
    }
    if (field) el.dispatchEvent(new Event("change", { bubbles: true }));
    let note = "";
    if (p.submit) {
      const go = globalThis.__agentHubPress(el, "Enter");
      if (go && el.form) { el.form.requestSubmit(); note = " and submitted the form"; } else note = " and pressed Enter";
    }
    return `typed into ${el.tagName.toLowerCase()}${note}`;
  } catch (e) {
    return { __error: String(e && e.message || e) };
  }
}

function pagePress(p) {
  try {
    const el = globalThis.__agentHubFind(p) || document.activeElement || document.body;
    if (el !== document.activeElement && typeof el.focus === "function") el.focus();
    const key = String(p.key || "");
    if (!key) return { __error: "key is missing" };
    const go = globalThis.__agentHubPress(el, key);
    if (go && key.length === 1 && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable)) document.execCommand("insertText", false, key);
    if (go && key === "Enter" && el.form && el.tagName === "INPUT") el.form.requestSubmit();
    return `pressed ${key} in ${el.tagName.toLowerCase()}`;
  } catch (e) {
    return { __error: String(e && e.message || e) };
  }
}

function pageScroll(p) {
  try {
    const el = globalThis.__agentHubFind(p);
    if (el) el.scrollIntoView({ block: "center" });
    else window.scrollBy(0, p.dy ?? Math.round(innerHeight * 0.8));
    const se = document.scrollingElement || document.documentElement;
    return { scrollY: Math.round(scrollY), height: se.scrollHeight, viewport: innerHeight, atBottom: scrollY + innerHeight >= se.scrollHeight - 2 };
  } catch (e) {
    return { __error: String(e && e.message || e) };
  }
}

function pageWait(p) {
  const end = Date.now() + 1000 * (p.timeoutSec || 15);
  const want = p.text && String(p.text).toLowerCase();
  const seen = () => (p.selector ? document.querySelector(p.selector) : null) || (want && document.body?.innerText.toLowerCase().includes(want));
  return new Promise((done) => {
    const tick = () => {
      if (seen()) return done("found");
      if (Date.now() > end) return done({ __error: `Not there after ${p.timeoutSec || 15} s` });
      setTimeout(tick, 250);
    };
    if (!p.selector && !want) return done({ __error: "Give text or selector" });
    tick();
  });
}
