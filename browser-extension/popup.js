const api = globalThis.browser ?? globalThis.chrome;
const $ = (id) => document.getElementById(id);
const say = (t) => { $("msg2").textContent = t; };
const ALL = { origins: ["<all_urls>"] };

async function guessName() {
  if (navigator.brave && (await navigator.brave.isBrave().catch(() => false))) return "brave";
  const info = await api.runtime.getBrowserInfo?.().catch(() => null);
  if (info && info.name) return info.name.toLowerCase();
  const ua = navigator.userAgent;
  return /Edg\//.test(ua) ? "edge" : /Firefox\//.test(ua) ? "firefox" : /Chrome\//.test(ua) ? "chrome" : "browser";
}

async function show() {
  const s = await api.storage.local.get(["hub", "key", "name", "user"]);
  const st = (await api.runtime.sendMessage("status").catch(() => null)) || { state: "offline" };
  $("status").className = st.state;
  $("state").textContent = { connected: "Connected", connecting: "Connecting…", offline: "Not connected", unpaired: "Not paired" }[st.state] || st.state;
  $("detail").textContent = st.detail || "";
  $("pair").classList.toggle("hidden", !!s.key);
  $("paired").classList.toggle("hidden", !s.key);
  $("hub").value ||= s.hub || "http://127.0.0.1:4629";
  $("name").value ||= s.name || (await guessName());
  $("user").value ||= s.user || "";
  $("grant").classList.toggle("hidden", await api.permissions.contains(ALL));
}

$("go").onclick = async () => {
  const hub = $("hub").value.trim().replace(/\/+$/, "");
  const name = $("name").value.trim() || "browser";
  say("Pairing…");
  try {
    // the permission request has to come straight from this click
    if (!(await api.permissions.contains(ALL))) await api.permissions.request(ALL).catch(() => {});
    const r = await fetch(hub + "/api/browser/pair", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ username: $("user").value.trim(), password: $("pw").value }),
    });
    const j = await r.json().catch(() => ({}));
    if (!r.ok) throw new Error(j.error || "HTTP " + r.status);
    await api.storage.local.set({ hub, name, user: j.user, key: j.key });
    $("pw").value = "";
    say("Paired. Agents can use this browser now.");
  } catch (e) {
    say("Couldn't pair: " + (e.message || e) + (String(e).includes("fetch") ? " (is the hub running at that address?)" : ""));
  }
  setTimeout(show, 600);
};
$("again").onclick = async () => { await api.runtime.sendMessage("reconnect").catch(() => {}); setTimeout(show, 600); };
$("forget").onclick = async () => { await api.storage.local.remove(["key"]); say("Unpaired."); show(); };
$("allow").onclick = async () => { await api.permissions.request(ALL).catch(() => {}); show(); };
show();
setInterval(show, 2000);
