const { invoke } = window.__TAURI__.core;
const dialog = window.__TAURI__.dialog;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const tr = (key) => window.getTranslation(key, cfg?.language || "pl");
const fmt = (n) => Number(n).toLocaleString(cfg?.language === "en" ? "en-US" : "pl-PL");
async function loadVersion() {
  const el = $("#app-version");
  if (!el) return;
  try {
    el.textContent = "v" + (await window.__TAURI__.app.getVersion());
  } catch (e) {
    el.textContent = "";
  }
}

function applyTranslations() {
  const lang = cfg?.language === "en" ? "en" : "pl";
  document.documentElement.lang = lang;
  document.querySelectorAll("[data-i18n]").forEach((el) => { el.textContent = tr(el.dataset.i18n); });
  document.querySelectorAll("[data-i18n-placeholder]").forEach((el) => { el.placeholder = tr(el.dataset.i18nPlaceholder); });
  document.querySelectorAll("[data-i18n-title]").forEach((el) => { el.title = tr(el.dataset.i18nTitle); });
  const selector = $("#lang-select"); if (selector) selector.value = lang;
  if (!$("#download-modal").classList.contains("hidden")) updateDownloadText();
}

let cfg;
let favStatus = {};   // addr -> ServerStatus (UDP)
let pingCache = {};   // addr -> ServerStatus (UDP) dla zakładki "Wszystkie serwery"
let pingLoading = new Set();
let allServers = [];  // znormalizowana lista z api.open.mp
let sel = null;
let tab = "fav";
let favTimer = null;

const PAGE_SIZE = 50;
const F = { q: "", sort: "relevance", lang: "", empty: true, pass: true, omp: false, page: 1 };

const setStatus = (t) => ($("#status").textContent = t || "");
const err = (e) => { setStatus(tr("error.prefix") + e); alert(e); };
const findFav = (addr) => cfg.favorites.find((f) => f.addr === addr);
const save = () => invoke("save_config", { config: cfg });

/* ---------- języki -> flagi ---------- */
// [kod kraju, nazwa, aliasy]
const LANGS = [
  ["gb", "English", ["en", "eng", "angielski"]],
  ["pl", "Polski", ["polish", "pl", "pol"]],
  ["ru", "Русский", ["russian", "ru", "rus", "russkiy"]],
  ["de", "Deutsch", ["german", "de", "ger"]],
  ["es", "Español", ["spanish", "espanol", "es", "spa"]],
  ["br", "Português (BR)", ["brazilian", "brasil", "brazil", "br", "pt-br", "portugues brasileiro", "português brasileiro"]],
  ["pt", "Português", ["portuguese", "portugues", "pt", "por"]],
  ["fr", "Français", ["french", "francais", "fr"]],
  ["tr", "Türkçe", ["turkish", "turkce", "tr"]],
  ["it", "Italiano", ["italian", "it"]],
  ["cz", "Čeština", ["czech", "cestina", "cs", "cz"]],
  ["sk", "Slovenčina", ["slovak", "slovencina", "sk"]],
  ["ua", "Українська", ["ukrainian", "uk", "ua"]],
  ["ro", "Română", ["romanian", "romana", "ro"]],
  ["bg", "Български", ["bulgarian", "bg"]],
  ["rs", "Srpski", ["serbian", "sr", "rs"]],
  ["hr", "Hrvatski", ["croatian", "hr"]],
  ["ba", "Bosanski", ["bosnian", "bs", "ba"]],
  ["si", "Slovenščina", ["slovenian", "slovene", "sl", "si"]],
  ["mk", "Македонски", ["macedonian", "makedonski", "mk"]],
  ["al", "Shqip", ["albanian", "sq", "al"]],
  ["hu", "Magyar", ["hungarian", "hu"]],
  ["nl", "Nederlands", ["dutch", "nl"]],
  ["se", "Svenska", ["swedish", "sv", "se"]],
  ["no", "Norsk", ["norwegian", "no"]],
  ["dk", "Dansk", ["danish", "da", "dk"]],
  ["fi", "Suomi", ["finnish", "fi"]],
  ["gr", "Ελληνικά", ["greek", "el", "gr"]],
  ["lt", "Lietuvių", ["lithuanian", "lt"]],
  ["lv", "Latviešu", ["latvian", "lv"]],
  ["ee", "Eesti", ["estonian", "et", "ee"]],
  ["by", "Беларуская", ["belarusian", "be", "by"]],
  ["az", "Azərbaycan", ["azerbaijani", "azeri", "az"]],
  ["ge", "ქართული", ["georgian", "ka", "ge"]],
  ["am", "Հայերեն", ["armenian", "hy", "am"]],
  ["kz", "Қазақша", ["kazakh", "kk", "kz"]],
  ["il", "עברית", ["hebrew", "he", "il"]],
  ["sa", "العربية", ["arabic", "ar", "sa"]],
  ["ir", "فارسی", ["persian", "farsi", "fa", "ir"]],
  ["cn", "中文", ["chinese", "zh", "cn"]],
  ["jp", "日本語", ["japanese", "ja", "jp"]],
  ["kr", "한국어", ["korean", "ko", "kr"]],
  ["id", "Indonesia", ["indonesian", "bahasa indonesia", "id"]],
  ["my", "Melayu", ["malay", "bahasa melayu", "ms", "my"]],
  ["ph", "Filipino", ["tagalog", "fil", "ph"]],
  ["vn", "Tiếng Việt", ["vietnamese", "vi", "vn"]],
  ["th", "ไทย", ["thai", "th"]],
  ["in", "हिन्दी", ["hindi", "hi", "in"]],
];
const BY_ALIAS = new Map();
const BY_CODE = new Map();
for (const [code, name, aliases] of LANGS) {
  BY_CODE.set(code, { code, name });
  for (const a of [name.toLowerCase(), ...aliases]) if (!BY_ALIAS.has(a)) BY_ALIAS.set(a, code);
}

function langInfo(raw) {
  const s = String(raw || "").toLowerCase().trim();
  if (!s) return null;
  let code = BY_ALIAS.get(s);
  if (!code) {
    const tokens = s.split(/[^\p{L}\p{N}-]+/u).filter((t) => t.length >= 4);
    if (tokens.some((t) => ["brazil", "brasil", "brazilian"].includes(t))) code = "br";
    else for (const t of tokens) if (BY_ALIAS.has(t)) { code = BY_ALIAS.get(t); break; }
  }
  return code ? BY_CODE.get(code) : null;
}

const GLOBE = `<svg class="flag globe" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>`;
function flagHtml(raw) {
  const li = langInfo(raw);
  if (!li) return GLOBE;
  const c = li.code;
  return `<img class="flag" src="public/flags/${c}.png" srcset="public/flags/${c}.png" loading="lazy" alt="" title="${esc(raw)}" onerror="this.classList.add('broken')">`;
}

const ICON_OPEN = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 9.9-1"/></svg>`;
const ICON_LOCK = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>`;
const pwBadge = (has) => `<span class="pw ${has ? "locked" : "open"}" title="${has ? tr("status.password") : tr("status.noPassword")}">${has ? ICON_LOCK : ICON_OPEN}</span>`;

const pingClass = (ms) => (ms < 80 ? "g" : ms < 160 ? "y" : "r");
const playersCell = (p, m) => `<div class="pl"><span>${p}/${m}</span><i class="bar"><b style="width:${m ? Math.min(100, (p / m) * 100) : 0}%"></b></i></div>`;
const pingCell = (addr) => {
  const s = pingCache[addr];
  if (!s) return `<span class="muted">…</span>`;
  if (!s.online) return `<span class="muted">—</span>`;
  return `<span class="dot ${pingClass(s.ping_ms)}"></span>${s.ping_ms} ms`;
};

/* ---------- ustawienia (generator formularza) ---------- */
const FIELDS = [
  { key: "default_nick", labelKey: "field.default_nick", type: "text", root: true },
  { key: "game_dir", labelKey: "field.game_dir", type: "dir" },
  { key: "launcher_dir", labelKey: "field.launcher_dir", type: "dir" },
  { key: "wine_path", labelKey: "field.wine_path", type: "wine" },
  { key: "wine_prefix", labelKey: "field.wine_prefix", type: "dir" },
  { key: "winefsync", labelKey: "field.winefsync", type: "bool" },
  { key: "winedebug", labelKey: "field.winedebug", type: "text" },
  { key: "dll_overrides", labelKey: "field.dll_overrides", type: "text" },
  { key: "dxvk_frame_rate", labelKey: "field.dxvk_frame_rate", type: "number" },
  { key: "dxvk_hud", labelKey: "field.dxvk_hud", type: "text" },
  { key: "extra_env", labelKey: "field.extra_env", type: "area" },
];

function buildForm(container, fields, wine) {
  const s = cfg.settings;
  container.innerHTML = fields.map((f) => {
    const id = "f_" + f.key, v = f.root ? cfg[f.key] : s[f.key];
    if (f.type === "bool") return `<label class="check"><input type="checkbox" id="${id}" ${v ? "checked" : ""}> ${tr(f.labelKey || "")}</label>`;
    if (f.type === "area") return `<label class="fld">${tr(f.labelKey || "")}<textarea id="${id}" rows="3">${esc(v)}</textarea></label>`;
    if (f.type === "dir") return `<label class="fld">${tr(f.labelKey || "")}<div class="inline"><input id="${id}" value="${esc(v)}"><button class="btn" data-browse="${id}" data-dir="1">…</button></div></label>`;
    if (f.type === "wine") return `<label class="fld">${tr(f.labelKey || "")}<div class="inline"><input id="${id}" list="wine-list" value="${esc(v)}"><datalist id="wine-list">${wine.map((w) => `<option value="${esc(w)}">`).join("")}</datalist><button class="btn" data-browse="${id}">…</button></div></label>`;
    return `<label class="fld">${tr(f.labelKey || "")}<input id="${id}" type="${f.type === "number" ? "number" : "text"}" value="${esc(v)}"></label>`;
  }).join("");
  container.querySelectorAll("[data-browse]").forEach((b) => b.onclick = async () => {
    const p = await dialog.open({ directory: !!b.dataset.dir, multiple: false });
    if (p) $("#" + b.dataset.browse).value = p;
  });
}

function readForm(fields) {
  for (const f of fields) {
    const el = $("#f_" + f.key);
    if (!el) continue;
    const v = f.type === "bool" ? el.checked : f.type === "number" ? Number(el.value) || 0 : el.value.trim();
    if (f.root) cfg[f.key] = v;
    else cfg.settings[f.key] = v;
  }
}

async function openSettings() { buildForm($("#settings-form"), FIELDS, await invoke("detect_wine")); }
$("#settings-save").onclick = async () => {
  readForm(FIELDS);
  try { await save(); } catch (e) { return err(e); }
  setStatus(tr("status.saved"));
};

/* ---------- kreator ---------- */
const WIZ = [
  { key: "game_dir", labelKey: "field.game_dir", type: "dir" },
  { key: "wine_path", labelKey: "field.wine_path", type: "wine" },
  { key: "wine_prefix", labelKey: "field.wine_prefix", type: "dir" },
];
async function openWizard() {
  const wine = await invoke("detect_wine");
  if (!cfg.settings.wine_path && wine.length) cfg.settings.wine_path = wine[wine.length - 1];
  buildForm($("#wizard-form"), WIZ, wine);
  $("#wizard-form").insertAdjacentHTML("beforeend", `<label class="fld">${tr("wizard.nickname")}<input id="w_nick" value="${esc(cfg.default_nick)}"></label>`);
  $("#wizard").classList.remove("hidden");
}
$("#wizard-save").onclick = async () => {
  readForm(WIZ);
  cfg.default_nick = $("#w_nick").value.trim() || "Player";
  if (!cfg.settings.game_dir || !cfg.settings.wine_path) return alert(tr("error.choosePaths"));
  if (!cfg.settings.launcher_dir) cfg.settings.launcher_dir = cfg.settings.game_dir;
  cfg.setup_done = true;
  try { await save(); } catch (e) { return err(e); }
  $("#wizard").classList.add("hidden");
  switchTab("fav");

  const launcherDir = cfg.settings.launcher_dir || cfg.settings.game_dir;
  let launcherExists = false;
  try { launcherExists = await invoke("omp_launcher_exists", { dir: launcherDir }); } catch (e) { /* ignore */ }
  if (!launcherExists) await openDownloadModal("launcher", launcherDir);

  let dllDir = "";
  try { dllDir = await invoke("omp_dll_dir"); } catch (e) { /* ignore */ }
  let dllExists = false;
  if (dllDir) {
    try { dllExists = await invoke("omp_dll_exists", { dir: dllDir }); } catch (e) { /* ignore */ }
  }
  if (!dllExists) await openDownloadModal("dll", dllDir);
};

/* ---------- pobieranie plików open.mp ---------- */
let downloadResolve = null;
let downloadType = "launcher";

function updateDownloadText() {
  const dll = downloadType === "dll";
  $("#download-title").textContent = tr(dll ? "download.dllTitle" : "download.title");
  $("#download-desc").textContent = tr(dll ? "download.dllDesc" : "download.desc");
  $("#download-path-label").textContent = tr("download.path");
  $("#download-no").textContent = tr("download.no");
  $("#download-yes").textContent = tr("download.yes");
}

function openDownloadModal(type, dir) {
  downloadType = type;
  updateDownloadText();
  $("#download-path").value = dir || "";
  $("#download-modal").classList.remove("hidden");
  setTimeout(() => $("#download-path").focus(), 0);
  return new Promise((resolve) => { downloadResolve = resolve; });
}
function closeDownloadModal(result) {
  $("#download-modal").classList.add("hidden");
  const resolve = downloadResolve;
  downloadResolve = null;
  if (resolve) resolve(!!result);
}
$("#download-browse").onclick = async () => {
  const p = await dialog.open({ directory: true, multiple: false });
  if (p) $("#download-path").value = p;
};
$("#download-no").onclick = () => {
  closeDownloadModal(false);
  setStatus(tr("download.cancelled"));
};
$("#download-yes").onclick = async () => {
  const dir = $("#download-path").value.trim();
  if (!dir) return alert(tr("download.noPath"));
  const isDll = downloadType === "dll";
  const btn = $("#download-yes");
  btn.disabled = true;
  setStatus(tr(isDll ? "download.dllDownloading" : "download.downloading"));
  try {
    if (isDll) {
      await invoke("install_omp_dll", { dir });
    } else {
      await invoke("install_omp_launcher", { dir });
      cfg.settings.launcher_dir = dir;
      await save().catch(err);
    }
    setStatus(tr(isDll ? "download.dllDone" : "download.done"));
    closeDownloadModal(true);
  } catch (e) {
    err(e);
  } finally {
    btn.disabled = false;
  }
};

/* ---------- taby ---------- */
function switchTab(t) {
  tab = t;
  document.querySelectorAll("nav button").forEach((b) => b.classList.toggle("active", b.dataset.tab === t));
  document.querySelectorAll(".tab").forEach((s) => s.classList.toggle("active", s.id === "tab-" + t));
  $("#detail").classList.toggle("hidden", !(t === "fav" || t === "all") || !sel);
  clearInterval(favTimer);
  if (t === "fav") { refreshFav(); favTimer = setInterval(refreshFav, 30000); }
  if (t === "all" && !allServers.length) refreshAll();
  if (t === "settings") openSettings();
  if (t === "logs") loadLog();
}
document.querySelectorAll("nav button").forEach((b) => b.onclick = () => switchTab(b.dataset.tab));

/* ---------- ulubione ---------- */
async function refreshFav() {
  if (!cfg.favorites.length) { renderFav(); return; }
  setStatus(tr("status.querying"));
  const res = await invoke("query_servers", { addrs: cfg.favorites.map((f) => f.addr) });
  res.forEach((s) => (favStatus[s.addr] = s));
  renderFav();
  setStatus(tr("status.updated") + " " + new Date().toLocaleTimeString());
}

function renderFav() {
  $("#fav-body").innerHTML = cfg.favorites.map((f) => {
    const s = favStatus[f.addr];
    const on = s?.online;
    return `<tr data-addr="${esc(f.addr)}" class="${s && !on ? "offline" : ""} ${sel === f.addr ? "sel" : ""}">
      <td class="c-star"><span class="star on">★</span></td>
      <td class="c-flag">${on ? flagHtml(s.language) : ""}</td>
      <td class="c-pw">${on ? pwBadge(s.password) : ""}</td>
      <td><div class="nm">${esc(s?.hostname || f.addr)}</div><div class="sub">${esc(f.addr)}${f.nick ? " · " + esc(f.nick) : ""}</div></td>
      <td>${s ? (on ? playersCell(s.players, s.max_players) : tr("status.offline")) : "…"}</td>
      <td>${on ? `<span class="dot ${pingClass(s.ping_ms)}"></span>${s.ping_ms} ms` : ""}</td></tr>`;
  }).join("") || `<tr class="empty-row"><td colspan="6">${tr("status.noFavorites")}</td></tr>`;
  bindRows("#fav-body");
}
$("#fav-refresh").onclick = refreshFav;

/* ---------- dodawanie ulubionych po IP ---------- */
function openFavModal() {
  $("#fav-addr-input").value = "";
  $("#fav-modal").classList.remove("hidden");
  setTimeout(() => $("#fav-addr-input").focus(), 0);
}
function closeFavModal() {
  $("#fav-modal").classList.add("hidden");
}
function normalizeAddr(raw) {
  const m = String(raw || "").trim().match(/^([^\s:]+):(\d{1,5})$/);
  if (!m) return null;
  const port = Number(m[2]);
  if (port < 1 || port > 65535) return null;
  return `${m[1]}:${port}`;
}
async function addFavorite() {
  const addr = normalizeAddr($("#fav-addr-input").value);
  if (!addr) return alert(tr("fav.invalid"));
  if (findFav(addr)) return alert(tr("fav.exists"));
  cfg.favorites.push({ addr, nick: cfg.default_nick, password: "" });
  renderFav();
  await save().catch(err);
  closeFavModal();
  await refreshFav();
  if (allServers.length) renderAll();
}
$("#fav-add").onclick = openFavModal;
$("#fav-cancel").onclick = closeFavModal;
$("#fav-save").onclick = addFavorite;
$("#fav-addr-input").addEventListener("keydown", (e) => { if (e.key === "Enter") addFavorite(); });

/* ---------- wszystkie serwery ---------- */
async function refreshAll() {
  setStatus(tr("status.fetching"));
  let raw;
  try { raw = await invoke("fetch_server_list"); } catch (e) { return err(e); }
  allServers = raw.filter((s) => s.ip).map((s) => {
    const lang = (s.language || "").trim();
    const li = langInfo(lang);
    return {
      addr: s.ip, name: s.hostname || s.ip, players: s.players | 0, max: s.max_players | 0,
      mode: s.gamemode || "", lang, langKey: li?.code || lang.toLowerCase() || "_none", langLabel: li?.name || lang || tr("status.noLanguage"),
      pass: !!s.password, omp: !!s.omp || /omp|open\.?mp/i.test(s.version || ""),
      hay: [s.hostname, s.gamemode, lang, s.ip].join(" ").toLowerCase(),
    };
  });
  populateLangs();
  pingCache = {};
  $("#st-servers").textContent = fmt(allServers.length);
  $("#st-players").textContent = fmt(allServers.reduce((a, s) => a + s.players, 0));
  F.page = 1;
  renderAll();
  setStatus(`${tr("status.fetched")} ${fmt(allServers.length)} ${tr("stats.servers").toLowerCase()}`);
}

function populateLangs() {
  const m = new Map();
  for (const s of allServers) {
    const e = m.get(s.langKey) || { label: s.langLabel, n: 0 };
    e.n++; m.set(s.langKey, e);
  }
  const opts = [...m.entries()].sort((a, b) => b[1].n - a[1].n);
  $("#f-lang").innerHTML = `<option value="">${tr("filter.allLanguages")}</option>` +
    opts.map(([k, e]) => `<option value="${esc(k)}">${esc(e.label)} (${e.n})</option>`).join("");
  $("#f-lang").value = m.has(F.lang) ? F.lang : "";
  if (!m.has(F.lang)) F.lang = "";
}

const cmp = (a, b) => a.localeCompare(b, undefined, { sensitivity: "base", numeric: true });

function filtered() {
  const q = F.q.trim().toLowerCase();
  const rows = allServers.filter((s) =>
    (F.empty || s.players > 0) && (F.pass || !s.pass) && (!F.omp || s.omp) &&
    (!F.lang || s.langKey === F.lang) && (!q || s.hay.includes(q)));
  switch (F.sort) {
    case "players": rows.sort((a, b) => b.players - a.players || cmp(a.name, b.name)); break;
    case "name": rows.sort((a, b) => cmp(a.name, b.name)); break;
    case "mode": rows.sort((a, b) => cmp(a.mode, b.mode) || b.players - a.players); break;
    case "lang": rows.sort((a, b) => cmp(a.lang, b.lang) || b.players - a.players); break;
    default: { // trafność: dopasowanie do frazy, potem liczba graczy
      const score = (s) => {
        if (!q) return 0;
        const n = s.name.toLowerCase();
        return n.startsWith(q) ? 3 : n.includes(q) ? 2 : 1;
      };
      rows.sort((a, b) => score(b) - score(a) || b.players - a.players);
    }
  }
  return rows;
}

async function loadPings(rows) {
  const missing = [...new Set(rows.map((r) => r.addr).filter((a) => !pingCache[a] && !pingLoading.has(a)))];
  if (!missing.length) return;
  missing.forEach((a) => pingLoading.add(a));
  try {
    const res = await invoke("query_servers", { addrs: missing });
    res.forEach((s) => (pingCache[s.addr] = s));
  } catch (e) { /* brak pingu dla tych serwerów */ }
  missing.forEach((a) => pingLoading.delete(a));
  document.querySelectorAll("#all-body [data-ping]").forEach((td) => {
    const a = td.dataset.ping;
    if (pingCache[a]) td.innerHTML = pingCell(a);
  });
}

function pageList(cur, total) {
  const arr = [...new Set([1, total, cur - 1, cur, cur + 1])].filter((p) => p >= 1 && p <= total).sort((a, b) => a - b);
  const out = [];
  arr.forEach((p, i) => { if (i && p - arr[i - 1] > 1) out.push("…"); out.push(p); });
  return out;
}

function renderAll() {
  const rows = filtered();
  const pages = Math.max(1, Math.ceil(rows.length / PAGE_SIZE));
  F.page = Math.min(Math.max(1, F.page), pages);
  const start = (F.page - 1) * PAGE_SIZE;
  const slice = rows.slice(start, start + PAGE_SIZE);
  $("#st-shown").textContent = allServers.length ? fmt(rows.length) : "—";

  $("#all-body").innerHTML = slice.map((s) => `<tr data-addr="${esc(s.addr)}" class="${sel === s.addr ? "sel" : ""}">
    <td class="c-star"><span class="star ${findFav(s.addr) ? "on" : ""}">★</span></td>
    <td class="c-flag">${flagHtml(s.lang)}</td>
    <td class="c-pw">${pwBadge(s.pass)}</td>
    <td><div class="nm">${esc(s.name)}</div></td>
    <td>${playersCell(s.players, s.max)}</td>
    <td>${esc(s.mode)}</td>
    <td>${esc(s.lang)}</td>
    <td class="c-ping" data-ping="${esc(s.addr)}">${pingCell(s.addr)}</td></tr>`).join("") ||
    `<tr class="empty-row"><td colspan="8">${allServers.length ? tr("status.noFiltered") : tr("status.loading")}</td></tr>`;
  bindRows("#all-body");
  loadPings(slice);

  const pager = $("#pager");
  if (!rows.length) { pager.innerHTML = ""; return; }
  pager.innerHTML =
    `<button class="pg" data-page="${F.page - 1}" ${F.page === 1 ? "disabled" : ""}>‹</button>` +
    pageList(F.page, pages).map((p) => p === "…" ? `<span class="gap">…</span>` : `<button class="pg ${p === F.page ? "cur" : ""}" data-page="${p}">${p}</button>`).join("") +
    `<button class="pg" data-page="${F.page + 1}" ${F.page === pages ? "disabled" : ""}>›</button>` +
    `<span class="info">${fmt(start + 1)}–${fmt(start + slice.length)} ${tr("pagination.of")} ${fmt(rows.length)}</span>`;
  pager.querySelectorAll("[data-page]").forEach((b) => b.onclick = () => {
    F.page = Number(b.dataset.page);
    renderAll();
    $("#tab-all .list").scrollTo({ top: 0 });
  });
}

// filtry
const refilter = () => { F.page = 1; renderAll(); };
$("#f-search").oninput = (e) => { F.q = e.target.value; refilter(); };
$("#f-sort").onchange = (e) => { F.sort = e.target.value; refilter(); };
$("#f-lang").onchange = (e) => { F.lang = e.target.value; refilter(); };
$("#f-empty").onchange = (e) => { F.empty = e.target.checked; refilter(); };
$("#f-pass").onchange = (e) => { F.pass = e.target.checked; refilter(); };
$("#f-omp").onchange = (e) => { F.omp = e.target.checked; refilter(); };
$("#f-reset").onclick = () => {
  Object.assign(F, { q: "", sort: "relevance", lang: "", empty: true, pass: true, omp: false, page: 1 });
  $("#f-search").value = ""; $("#f-sort").value = "relevance"; $("#f-lang").value = "";
  $("#f-empty").checked = true; $("#f-pass").checked = true; $("#f-omp").checked = false;
  renderAll();
};
$("#all-refresh").onclick = refreshAll;

function bindRows(sel_) {
  document.querySelectorAll(sel_ + " tr[data-addr]").forEach((tr) => {
    tr.onclick = () => selectServer(tr.dataset.addr);
    //tr.ondblclick = () => { selectServer(tr.dataset.addr); doConnect(); };
    tr.querySelector(".star")?.addEventListener("click", (ev) => { ev.stopPropagation(); toggleFav(tr.dataset.addr); });
  });
}

/* ---------- panel szczegółów ---------- */
async function selectServer(addr) {
  sel = addr;
  document.querySelectorAll("tbody tr").forEach((tr) => tr.classList.toggle("sel", tr.dataset.addr === addr));
  const fav = findFav(addr);
  const listed = allServers.find((s) => s.addr === addr);
  const st = favStatus[addr];
  const lang = listed?.lang || st?.language || "";
  const hasPass = listed ? listed.pass : st?.password;
  $("#detail").classList.remove("hidden");
  $("#d-badges").innerHTML = flagHtml(lang) + (hasPass === undefined ? "" : pwBadge(hasPass));
  $("#d-name").textContent = st?.hostname || listed?.name || addr;
  $("#d-addr").textContent = addr;
  $("#d-meta").textContent = [listed?.mode || st?.gamemode, lang].filter(Boolean).join(" · ");
  $("#d-nick").value = fav?.nick || cfg.default_nick || "";
  $("#d-pass").value = fav?.password || "";
  updateStar();
  $("#d-players").textContent = tr("status.loading");
  $("#d-count").textContent = "…";
  try {
    const players = await invoke("query_players", { addr });
    if (sel !== addr) return;
    $("#d-count").textContent = players.length;
    $("#d-players").innerHTML = players.map((p) => `<div><span>${esc(p.nick)}</span><span class="muted">${p.score} ${tr("players.points")} · ${p.ping} ms</span></div>`).join("") || `<span class="muted">${tr("status.noPlayers")}</span>`;
  } catch (e) {
    if (sel !== addr) return;
    $("#d-count").textContent = "?";
    $("#d-players").innerHTML = `<span class="muted">${tr("status.playersError")} (${esc(e)}). ${tr("status.serverMayDisable")}</span>`;
  }
}

function updateStar() { 
  $("#d-star").textContent = findFav(sel) ? tr("status.yesFavorite") : tr("status.noFavorite"); 
  if(findFav(sel))
  {
    $("#d-star").classList.add("server-favorite")
  }
  else{
    $("#d-star").classList.remove("server-favorite")
  }
  
}

async function toggleFav(addr) {
  if (findFav(addr)) cfg.favorites = cfg.favorites.filter((x) => x.addr !== addr);
  else {
    const here = sel === addr;
    cfg.favorites.push({ addr, nick: (here ? $("#d-nick").value.trim() : "") || cfg.default_nick, password: here ? $("#d-pass").value : "" });
  }
  await save().catch(err);
  if (sel) updateStar();
  renderFav();
  if (allServers.length) renderAll();
}
$("#d-star").onclick = () => sel && toggleFav(sel);

// nick/hasło zapamiętywane per serwer (dla ulubionych)
for (const id of ["#d-nick", "#d-pass"]) {
  $(id).onchange = async () => {
    const f = findFav(sel);
    if (!f) return;
    f.nick = $("#d-nick").value.trim();
    f.password = $("#d-pass").value;
    await save().catch(err);
  };
}

async function doConnect() {
  if (!sel) return;
  const nick = $("#d-nick").value.trim() || cfg.default_nick;
  try {
    await invoke("connect", { addr: sel, nick, password: $("#d-pass").value });
    setStatus(tr("status.launching"));
  } catch (e) { err(e); }
}
$("#d-connect").onclick = doConnect;

function closeDetail() {
  sel = null;
  $("#detail").classList.add("hidden");
  document.querySelectorAll("tbody tr.sel").forEach((tr) => tr.classList.remove("sel"));
}
$("#d-close").onclick = closeDetail;
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (!$("#download-modal").classList.contains("hidden")) return closeDownloadModal(false);
  if (!$("#fav-modal").classList.contains("hidden")) return closeFavModal();
  if ($("#wizard").classList.contains("hidden")) closeDetail();
});

/* ---------- logi ---------- */
async function loadLog() {
  const el = $("#log-view");
  el.textContent = await invoke("read_log");
  el.scrollTop = el.scrollHeight;
}
$("#log-refresh").onclick = loadLog;
$("#log-clear").onclick = async () => { await invoke("clear_log"); loadLog(); };


$("#lang-select").onchange = async (e) => {
  cfg.language = e.target.value === "en" ? "en" : "pl";
  localStorage.setItem("omp-launcher-language", cfg.language);
  applyTranslations();
  // Re-render all dynamic labels using the newly selected locale.
  if (allServers.length) { populateLangs(); renderAll(); }
  if (tab === "fav") renderFav();
  if (tab === "settings") await openSettings();
  if (sel) { updateStar(); if (tab === "fav" || tab === "all") await selectServer(sel); }
  if (!cfg.setup_done && !$("#wizard").classList.contains("hidden")) await openWizard();
};

/* ---------- start ---------- */
(async () => {
  cfg = await invoke("get_config");
  // Language is stored locally in the WebView; older Rust Config structs
  // do not need a language field for this to work.
  const savedLanguage = localStorage.getItem("omp-launcher-language");
  cfg.language = savedLanguage === "en" ? "en" : "pl";
  applyTranslations();
  loadVersion();
  if (!cfg.setup_done) await openWizard();
  switchTab("fav");
})();
