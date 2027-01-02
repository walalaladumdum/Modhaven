// Seitenwechsel (render).
import { compare, esc, favorites, fmt, instances, key, stored, view } from "./core";
import { discoveryMarkup, renderCards, search, sortList, sortResults, setupCategoryPicker, setupSearchForm } from "./discover";
import { importFromLauncherDialog, importInstance } from "./importing";
import { checkPackUpdates, createInstanceDialog } from "./instanceSettings";
import { renderInstances } from "./instances";
import { findModDialog } from "./mods";
import { renderLogPage, renderSettingsPage } from "./settings";
import { activePage, busy, instanceViewMode, packs, setActivePage, setInstanceViewMode } from "./state";
import { InstanceView, Pack, Page } from "./types";

export function render() {
  document.querySelector("#crumb")!.textContent = activePage;
  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach(item => item.classList.toggle("active", item.dataset.page === (activePage === "Favoriten" || activePage === "Vergleich" ? "Entdecken" : activePage)));
  if(activePage==="Einstellungen"){renderSettingsPage();return;}
  if(activePage==="Log"){void renderLogPage();return;}
  if (activePage === "Entdecken") {
    view.innerHTML = discoveryMarkup();
    document.querySelector<HTMLFormElement>("#search-form")!.addEventListener("submit", e => { e.preventDefault(); void search(true); });
    document.querySelector("#sort")!.addEventListener("change", sortResults);
    setupCategoryPicker();
    setupSearchForm();
    document.querySelector(".results-heading")?.insertAdjacentHTML("beforebegin", `<div class="library-links"><button class="button secondary" data-open-page="Favoriten">♡ Favoriten (${favorites().length})</button><button class="button secondary" data-open-page="Vergleich">⇄ Vergleich (${compare().length})</button></div>`);
    document.querySelectorAll<HTMLButtonElement>("[data-open-page]").forEach(b => b.addEventListener("click", () => { setActivePage(b.dataset.openPage as Page); render(); }));
    renderCards(sortList(packs), busy ? "Modpacks werden gesucht …" : "Noch keine Modpacks geladen");
    if (!packs.length && !busy) search();
    return;
  }
  const subtitle = activePage === "Favoriten" ? "Deine gespeicherten Modpacks an einem Ort." : activePage === "Vergleich" ? "Vergleiche deine Favoriten nach Quelle, Version und Beliebtheit." : "Alle deine installierten Modpack-Instanzen.";
  view.innerHTML = `<div class="simple-heading"><div><div class="eyebrow">DEINE BIBLIOTHEK</div><h1>${esc(activePage)}</h1><p>${subtitle}</p></div></div><div class="results-heading"><div><h2>${activePage === "Meine Instanzen" ? "Deine Modpacks" : activePage === "Vergleich" ? "Dein Vergleich" : "Deine Favoriten"}</h2><span class="result-count">${activePage === "Meine Instanzen" ? instances().length : activePage === "Vergleich" ? compare().length : favorites().length} Einträge</span></div>${activePage === "Meine Instanzen" ? `<div class="instance-toolbar"><button class="button secondary" id="import-instance">Instanz importieren</button><button class="button secondary" id="import-launcher">Aus Launcher importieren</button><button class="button secondary" id="check-pack-updates">Modpack-Updates prüfen</button><button class="button secondary" id="find-mod" title="Eine Mod suchen, ihre Versionen ansehen und in eine neue Instanz installieren">Mod suchen</button><button class="button primary" id="new-instance">＋ Eigenes Modpack</button></div>` : ""}</div><div class="pack-grid" id="pack-grid"></div>`;
  if (activePage === "Meine Instanzen") {
    renderInstances();
    document.querySelector(".results-heading")?.insertAdjacentHTML("afterend", `<div class="view-switch">${([["tiles", "▦ Kacheln"], ["list", "☰ Liste"], ["table", "▤ Tabelle"]] as [InstanceView, string][]).map(([mode, label]) => `<button class="button secondary ${instanceViewMode === mode ? "chosen" : ""}" data-view-mode="${mode}">${label}</button>`).join("")}</div>`);
    document.querySelectorAll<HTMLButtonElement>("[data-view-mode]").forEach(b => b.addEventListener("click", () => {
      setInstanceViewMode(b.dataset.viewMode as InstanceView);
      try { localStorage.setItem("modhaven-instance-view", instanceViewMode); } catch { /* ignorieren */ }
      document.querySelectorAll<HTMLButtonElement>("[data-view-mode]").forEach(x => x.classList.toggle("chosen", x === b));
      renderInstances();
    }));
    document.querySelector("#new-instance")!.addEventListener("click", createInstanceDialog);
    document.querySelector("#find-mod")!.addEventListener("click", findModDialog);
    document.querySelector("#import-instance")!.addEventListener("click", importInstance);
    document.querySelector("#import-launcher")!.addEventListener("click", importFromLauncherDialog);
    document.querySelector("#check-pack-updates")!.addEventListener("click", checkPackUpdates);
    return;
  }
  document.querySelector(".simple-heading")?.insertAdjacentHTML("beforeend", `<button class="button secondary" id="back-discover">← Zurück zur Suche</button>`);
  document.querySelector("#back-discover")!.addEventListener("click", () => { setActivePage("Entdecken"); render(); });
  const ids = activePage === "Favoriten" ? favorites() : compare();
  const selected = ids.map(id => packs.concat(stored<Pack[]>("modhaven.savedPacks", [])).find(p => key(p) === id)).filter((p): p is Pack => Boolean(p));
  if (activePage === "Vergleich" && selected.length > 0) {
    document.querySelector<HTMLElement>("#pack-grid")!.innerHTML = `<div class="comparison-table"><div class="compare-row compare-head"><span>Modpack</span>${selected.map(p => `<strong>${esc(p.title)}</strong>`).join("")}</div><div class="compare-row"><span>Quelle</span>${selected.map(p => `<b>${esc(p.source)}</b>`).join("")}</div><div class="compare-row"><span>Minecraft-Version</span>${selected.map(p => `<b>${esc(p.version || "–")}</b>`).join("")}</div><div class="compare-row"><span>Loader</span>${selected.map(p => `<b>${esc(p.loader || "–")}</b>`).join("")}</div><div class="compare-row"><span>Downloads</span>${selected.map(p => `<b>${fmt(p.downloads)}</b>`).join("")}</div></div>`;
  } else renderCards(selected, activePage === "Vergleich" ? "Füge bis zu drei Packs zum Vergleich hinzu" : "Noch keine Favoriten gespeichert");
}
