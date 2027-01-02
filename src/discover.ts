// Entdecken: Suche, Karten, Details, Favoriten, Vergleich.
import { invoke } from "./errorlog";
import { compare, compareName, esc, favoriteName, favorites, fmt, key, keyName, modalHost, save, searchVersions, stored } from "./core";
import { currentLang } from "./i18n";
import { install } from "./importing";
import { activePage, packs, setBusy, setPacks } from "./state";
import { Pack, PackStats } from "./types";
import { closeModal, showModal, toast } from "./ui";
import { render } from "./views";

export function discoveryMarkup() {
  return `<div class="page-heading"><div><div class="eyebrow">DEIN NÄCHSTES ABENTEUER</div><h1>Finde dein neues<br><span>Modpack.</span></h1><p>Entdecke Community-Modpacks von CurseForge und Modrinth an einem Ort.</p></div><div class="heading-art"><span class="orbit orbit-a"></span><span class="orbit orbit-b"></span><span class="cube">✳</span><div class="art-caption">WELTEN ZUM ENTDECKEN</div></div></div>
    <form class="search-panel" id="search-form"><div class="search-main"><span class="search-icon">⌕</span><input id="query" placeholder="Modpacks suchen … z. B. Skyblock, RPG, Create" autocomplete="off"><button class="button primary search-button">Suchen <span>↵</span></button></div>
    <div class="filter-row"><label class="select-wrap"><span>MINECRAFT-VERSION</span><select id="version"><option value="">Alle Versionen</option>${searchVersions.map(v => `<option>${v}</option>`).join("")}</select></label><div class="select-wrap"><span>KATEGORIE</span><details class="category-picker" id="category"><summary>Alle Kategorien</summary><div class="category-options"><label><input type="checkbox" value="adventure"><span>Abenteuer / RPG</span></label><label><input type="checkbox" value="quests"><span>Quests</span></label><label><input type="checkbox" value="magic"><span>Magie</span></label><label><input type="checkbox" value="tech"><span>Technik</span></label><label><input type="checkbox" value="combat"><span>Kampf</span></label><label><input type="checkbox" value="multiplayer"><span>Multiplayer</span></label><label><input type="checkbox" value="skyblock"><span>Skyblock</span></label><label><input type="checkbox" value="hardcore"><span>Hardcore</span></label><label><input type="checkbox" value="light"><span>Leichtgewicht</span></label><label><input type="checkbox" value="large"><span>Groß</span></label></div></details></div><label class="select-wrap"><span>MODLOADER</span><select id="loader"><option value="">Alle Loader</option><option value="forge">Forge</option><option value="fabric">Fabric</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></select></label><div class="source-hints"><span><i class="source-dot green"></i> Modrinth</span><span><i class="source-dot orange"></i> CurseForge</span></div></div></form>
    <div class="results-heading"><div><h2 id="results-title">Aktuell beliebte Modpacks</h2><span class="result-count" id="result-count"></span><button class="button secondary" id="refresh-list" hidden>Liste aktualisieren</button></div><label class="sort-label">Sortieren nach <select id="sort"><option value="relevance">Relevanz</option><option value="downloads">Downloads</option><option value="name">Name</option></select></label></div>
    <div class="pack-grid" id="pack-grid"></div>`;
}

// Sucheingaben und die angezeigte Suche merken (nur bis zum Schließen), damit sie beim Seitenwechsel erhalten bleiben.
const searchForm = { query: "", version: "", loader: "", categories: [] as string[], sort: "relevance" };
let shownSearch: { query: string; cachedAt?: number } | null = null;

function selectedCategories() { return [...document.querySelectorAll<HTMLInputElement>("#category input:checked")]; }

// Aufklappliste für mehrere Kategorien: Beschriftung mitführen und bei Klick daneben schließen.
export function setupCategoryPicker() {
  const picker = document.querySelector<HTMLDetailsElement>("#category");
  if (!picker) return;
  const summary = picker.querySelector("summary")!;
  picker.addEventListener("change", () => {
    const chosen = selectedCategories();
    summary.textContent = chosen.length === 0 ? "Alle Kategorien" : chosen.length === 1 ? chosen[0].nextElementSibling!.textContent : `${chosen.length} Kategorien`;
  });
}

document.addEventListener("click", event => {
  const picker = document.querySelector<HTMLDetailsElement>("#category");
  if (picker?.open && !picker.contains(event.target as Node)) picker.open = false;
});

// Nach dem Neuaufbau der Seite Eingaben, Überschrift und Trefferzahl wiederherstellen.
export function setupSearchForm() {
  const query = document.querySelector<HTMLInputElement>("#query")!;
  const version = document.querySelector<HTMLSelectElement>("#version")!;
  const loader = document.querySelector<HTMLSelectElement>("#loader")!;
  const sort = document.querySelector<HTMLSelectElement>("#sort")!;
  query.value = searchForm.query; version.value = searchForm.version; loader.value = searchForm.loader; sort.value = searchForm.sort;
  const boxes = [...document.querySelectorAll<HTMLInputElement>("#category input")];
  boxes.forEach(box => { box.checked = searchForm.categories.includes(box.value); });
  boxes[0]?.dispatchEvent(new Event("change", { bubbles: true }));
  const remember = () => Object.assign(searchForm, { query: query.value, version: version.value, loader: loader.value, sort: sort.value, categories: selectedCategories().map(box => box.value) });
  const form = document.querySelector("#search-form")!;
  form.addEventListener("input", remember); form.addEventListener("change", remember); sort.addEventListener("change", remember);
  if (!shownSearch || !packs.length) return;
  document.querySelector("#results-title")!.textContent = shownSearch.query ? `Suchergebnisse für „${shownSearch.query}“` : "Aktuell beliebte Modpacks";
  document.querySelector("#result-count")!.textContent = `${packs.length} Ergebnisse${shownSearch.cachedAt ? ` · gespeichert vor ${listAge(shownSearch.cachedAt)}` : ""}`;
  const refreshButton = document.querySelector<HTMLButtonElement>("#refresh-list")!;
  refreshButton.hidden = Boolean(shownSearch.query); refreshButton.onclick = () => void search(true);
}

export function card(p: Pack) {
  const isFav = favorites().includes(key(p));
  const isCompared = compare().includes(key(p));
  const sourceColor = p.source === "CurseForge" ? "orange" : "green";
  const cover = p.icon ? `<img class="cover-blur" src="${esc(p.icon)}" alt="" loading="lazy" onerror="this.style.display='none'"><img class="cover-icon" src="${esc(p.icon)}" alt="" loading="lazy" onerror="this.style.display='none'">` : `<span class="cover-placeholder">✳</span>`;
  return `<article class="pack-card" data-pack="${esc(key(p))}"><div class="pack-cover">${cover}<div class="cover-shade"></div><span class="source-badge ${sourceColor}"><i></i>${esc(p.source)}</span><button class="favorite-button ${isFav ? "selected" : ""}" data-action="favorite" title="${isFav ? "Aus Favoriten entfernen" : "Zu Favoriten hinzufügen"}">${isFav ? "♥" : "♡"}</button><span class="pack-type">MODPACK</span></div>
    <div class="pack-content"><div class="pack-title-row"><h3>${esc(p.title)}</h3><span class="pack-title-mark">✦</span></div><p class="pack-description">${esc(p.description || "Ein Community-Modpack für dein nächstes Minecraft-Abenteuer.")}</p>
    <div class="tag-row">${p.version ? `<span class="tag">${esc(p.version)}</span>` : ""}${p.loader ? `<span class="tag">${esc(p.loader)}</span>` : ""}</div>
    <div class="pack-meta"><span><b>↓</b> ${fmt(p.downloads)}</span><span><b>★</b> ${fmt(p.score)}</span></div>
    <div class="card-actions"><button class="button secondary compare-button ${isCompared ? "chosen" : ""}" data-action="compare" title="${isCompared ? "Aus Vergleich entfernen" : "Zum Vergleich hinzufügen"}" aria-label="${isCompared ? "Aus Vergleich entfernen" : "Zum Vergleich hinzufügen"}">${isCompared ? "✓" : "⇄"}</button><button class="button install-button" data-action="install">Installieren</button></div></div></article>`;
}

export function renderCards(list: Pack[], empty: string) {
  const grid = document.querySelector<HTMLElement>("#pack-grid");
  if (!grid) return;
  if (!list.length) { grid.innerHTML = `<div class="empty-state"><div class="empty-mark">✳</div><strong>${esc(empty)}</strong><span>Ändere deine Suche oder probiere einen anderen Begriff.</span></div>`; return; }
  grid.innerHTML = list.map(card).join("");
  grid.querySelectorAll<HTMLElement>(".pack-card").forEach(element => {
    const pack = list.find(p => key(p) === element.dataset.pack)!;
    element.querySelectorAll<HTMLButtonElement>("[data-action]").forEach(button => button.addEventListener("click", e => {
      e.stopPropagation(); const action = button.dataset.action;
      if (action === "favorite") toggleFavorite(pack);
      if (action === "compare") toggleCompare(pack);
      if (action === "install") install(pack);
    }));
    element.addEventListener("click", () => showDetails(pack));
  });
}

export function sortList(items: Pack[]) {
  const mode = document.querySelector<HTMLSelectElement>("#sort")?.value || "relevance";
  const list = [...items];
  if (mode === "downloads") list.sort((a,b) => b.downloads - a.downloads);
  if (mode === "name") list.sort((a,b) => a.title.localeCompare(b.title, currentLang()));
  return list;
}

export function sortResults() { renderCards(sortList(packs), "Keine Modpacks gefunden"); }

// Die Startliste (ohne Suchbegriff) wird je Filter lokal gespeichert und höchstens etwa zweimal pro Woche neu geladen:
// weniger Anfragen an Modrinth/CurseForge und eine sofort gefüllte Liste. Eigene Suchen bleiben live.
const LIST_MAX_AGE = 24 * 3600 * 1000;
type ListCache = { at: number; packs: Pack[] };
// Treffer zu Suchbegriffen nur kurz und nur im Arbeitsspeicher merken.
const QUERY_MAX_AGE = 10 * 60 * 1000;
const queryCache = new Map<string, ListCache>();

function listAge(at: number) {
  const hours = Math.max(1, Math.round((Date.now() - at) / 3600000));
  return hours < 48 ? `${hours} Std.` : `${Math.round(hours / 24)} Tagen`;
}

export async function search(force = false) {
  const query = document.querySelector<HTMLInputElement>("#query")?.value.trim() || "";
  const version = document.querySelector<HTMLSelectElement>("#version")?.value || "";
  const loader = document.querySelector<HTMLSelectElement>("#loader")?.value || "";
  const category = selectedCategories().map(box => box.value).join(",");
  const cacheName = `modhaven.listCache.${version}|${loader}|${category}|${localStorage.getItem(keyName) ? "both" : "modrinth"}`;
  const cached = query ? null : stored<ListCache | null>(cacheName, null);
  const refreshButton = document.querySelector<HTMLButtonElement>("#refresh-list");
  if (refreshButton) { refreshButton.hidden = Boolean(query); refreshButton.onclick = () => void search(true); }
  if (cached?.packs?.length && !force && Date.now() - cached.at < LIST_MAX_AGE) {
    setPacks(cached.packs);
    shownSearch = { query, cachedAt: cached.at };
    const title = document.querySelector<HTMLElement>("#results-title"); if (title) title.textContent = "Aktuell beliebte Modpacks";
    const resultCount = activePage === "Entdecken" ? document.querySelector<HTMLElement>("#result-count") : null;
    if (resultCount) resultCount.textContent = `${packs.length} Ergebnisse · gespeichert vor ${listAge(cached.at)}`;
    renderCards(sortList(packs), "Keine passenden Modpacks gefunden");
    return;
  }
  const title = document.querySelector<HTMLElement>("#results-title"); if (title) title.textContent = query ? `Suchergebnisse für „${query}“` : "Aktuell beliebte Modpacks";
  shownSearch = { query };
  const queryKey = `${cacheName}|${query.toLowerCase()}`;
  const recent = query && !force ? queryCache.get(queryKey) : undefined;
  if (recent && Date.now() - recent.at < QUERY_MAX_AGE) {
    setPacks(recent.packs);
    const resultCount = activePage === "Entdecken" ? document.querySelector<HTMLElement>("#result-count") : null;
    if (resultCount) resultCount.textContent = `${packs.length} Ergebnisse`;
    save("modhaven.savedPacks", packs);
    renderCards(sortList(packs), "Keine passenden Modpacks gefunden");
    return;
  }
  setBusy(true);
  renderCards([], "Modrinth und CurseForge werden durchsucht …");
  try {
    setPacks(await invoke<Pack[]>("search_packs", { query, version, loader, category, curseforgeKey: localStorage.getItem(keyName) || "" }));
    const resultCount = activePage === "Entdecken" ? document.querySelector<HTMLElement>("#result-count") : null;
    if (resultCount) resultCount.textContent = `${packs.length} Ergebnisse`;
    if (!localStorage.getItem(keyName)) toast("CurseForge-Key verbinden, um beide Quellen gleichzeitig zu durchsuchen.");
    save("modhaven.savedPacks", packs);
    if (query && packs.length) queryCache.set(queryKey, { at: Date.now(), packs });
    if (!query && packs.length) { try { save(cacheName, { at: Date.now(), packs } satisfies ListCache); } catch { /* Speicher voll: Liste einfach nicht merken */ } }
  } catch (error) {
    if (cached?.packs?.length) {
      // Ohne Verbindung die zuletzt gespeicherte Liste zeigen, statt eine leere Seite.
      setPacks(cached.packs);
      shownSearch = { query, cachedAt: cached.at };
      toast("Keine Verbindung. Die zuletzt gespeicherte Liste wird angezeigt.");
    } else {
      setPacks([]);
      if (activePage === "Entdecken") renderCards([], String(error || "Die Suche ist fehlgeschlagen."));
      toast("Suche fehlgeschlagen. Bitte prüfe deine Verbindung.");
    }
  } finally { setBusy(false); if (activePage === "Entdecken") renderCards(sortList(packs), "Keine passenden Modpacks gefunden"); }
}

export function toggleFavorite(pack: Pack) {
  const list = favorites(); const id = key(pack); const next = list.includes(id) ? list.filter(x => x !== id) : [...list, id];
  save(favoriteName, next); storePack(pack); toast(next.includes(id) ? "Zu Favoriten hinzugefügt." : "Aus Favoriten entfernt."); render();
}

export function toggleCompare(pack: Pack) {
  const list = compare(); const id = key(pack);
  if (!list.includes(id) && list.length >= 3) { toast("Du kannst höchstens drei Packs vergleichen."); return; }
  const next = list.includes(id) ? list.filter(x => x !== id) : [...list, id]; save(compareName, next); storePack(pack); render();
}

export function storePack(pack: Pack) {
  const list = stored<Pack[]>("modhaven.savedPacks", []); if (!list.some(item => key(item) === key(pack))) list.push(pack); save("modhaven.savedPacks", list);
}

export const packStatsCache=new Map<string,PackStats|string>();

export function fmtBytes(bytes:number){
  const units=["B","KB","MB","GB","TB"];let value=bytes;let unit=0;
  while(value>=1024&&unit<units.length-1){value/=1024;unit++;}
  return `${value>=100||unit===0?Math.round(value):value.toFixed(1)} ${units[unit]}`.replace(".",currentLang()==="de"?",":".");
}

export async function loadPackStats(pack:Pack){
  const cacheKey=key(pack);
  let result=packStatsCache.get(cacheKey);
  if(result===undefined){
    try{result=await invoke<PackStats>("get_pack_stats",{pack,selectedId:"",curseforgeKey:localStorage.getItem(keyName)||""});}
    catch(e){result=String(e);}
    packStatsCache.set(cacheKey,result);
  }
  const host=modalHost.querySelector<HTMLElement>("[data-stats-host]");
  const mods=modalHost.querySelector<HTMLElement>("#stat-mods");
  const size=modalHost.querySelector<HTMLElement>("#stat-size");
  if(!host||host.dataset.statsHost!==cacheKey||!mods||!size)return;
  if(typeof result==="string"){mods.textContent="–";size.textContent="–";size.title=result;host.title=result;return;}
  mods.textContent=String(result.modCount);
  size.textContent=`ca. ${fmtBytes(result.modsBytes+result.overridesBytes)}`;
}

export function showDetails(pack: Pack) {
  storePack(pack);
  showModal(`<div class="modal-head"><span class="modal-source ${pack.source === "CurseForge" ? "orange" : "green"}">${esc(pack.source)}</span><button class="icon-button" id="modal-close">×</button></div><h2>${esc(pack.title)}</h2><p>${esc(pack.description || "Keine Beschreibung verfügbar.")}</p><div class="detail-stats"><div><span>Downloads</span><b>${fmt(pack.downloads)}</b></div><div><span>Minecraft</span><b>${esc(pack.version || "–")}</b></div><div><span>Loader</span><b>${esc(pack.loader || "–")}</b></div><div data-stats-host="${esc(key(pack))}"><span>Mods</span><b id="stat-mods">lädt …</b></div><div><span>Größe (alle Mods)</span><b id="stat-size">lädt …</b></div></div><div class="modal-actions split"><button class="button secondary" id="visit-provider">Anbieter-Seite öffnen</button><button class="button install-button" id="install-detail">Installieren</button></div><div class="inline-note">Die Anbieter-Seite wird in diesem Modhaven-Fenster geöffnet.</div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#visit-provider")!.addEventListener("click", () => { storePack(pack); localStorage.setItem("modhaven.returnFromProvider", "1"); closeModal(); window.location.assign(pack.url); });
  modalHost.querySelector("#install-detail")!.addEventListener("click", () => install(pack));
  void loadPackStats(pack);
}
