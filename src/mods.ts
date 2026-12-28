// Mods, Ressourcenpakete und Shader einer Instanz.
import { invoke } from "@tauri-apps/api/core";
import { esc, fmt, instanceName, instances, key, keyName, modalHost, save } from "./core";
import { identifyTried } from "./instances";
import { prepareInstance } from "./launch";
import { InstalledMod, Instance, ModCompat, Pack } from "./types";
import { closeModal, showModal, toast } from "./ui";
import { render } from "./views";

export const loaderNames: Record<string,string> = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };

export function findModDialog() {
  showModal(`<div class="modal-head"><span class="modal-symbol">⌕</span><button class="icon-button" id="modal-close">×</button></div><h2>Mod suchen</h2><p>Suche eine Mod, sieh dir an, für welche Minecraft-Versionen und Loader es sie gibt, und installiere sie direkt in eine neue Instanz.</p>
    <form class="mod-search" id="fm-form"><input class="text-field" id="fm-query" placeholder="Mod suchen … z. B. Create, Sodium, Xaero" autocomplete="off"><button class="button primary">Suchen</button></form>
    <div class="mod-section-title">Ergebnisse <span id="fm-count"></span></div><div class="mod-list" id="fm-results"><div class="mod-empty">Gib einen Mod-Namen ein.</div></div>`);
  modalHost.querySelector(".modal")!.classList.add("modal-wide");
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  const input = modalHost.querySelector<HTMLInputElement>("#fm-query")!; input.focus();
  let lastQuery = "", lastResults: Pack[] = [];
  const showResults = (list: Pack[]) => {
    const host = modalHost.querySelector<HTMLElement>("#fm-results"); if (!host) return;
    modalHost.querySelector("#fm-count")!.textContent = String(list.length);
    host.innerHTML = list.length ? list.map(mod => `<div class="mod-row"><div class="mod-avatar">${mod.icon ? `<img src="${esc(mod.icon)}" alt="" onerror="this.style.display='none'">` : "⬡"}</div><div class="mod-row-info"><strong>${esc(mod.title)}</strong><span>${esc(mod.source)} · ↓ ${fmt(mod.downloads)}${mod.description ? ` · ${esc(mod.description)}` : ""}</span></div><button class="button secondary fm-versions" data-id="${esc(key(mod))}" style="width:auto;padding:0 12px">Versionen</button></div>`).join("") : `<div class="mod-empty">Keine passenden Mods gefunden.</div>`;
    host.querySelectorAll<HTMLButtonElement>(".fm-versions").forEach(button => button.addEventListener("click", () => {
      const mod = list.find(item => key(item) === button.dataset.id); if (mod) void findModDetail(mod, () => { findModDialog(); input.value = lastQuery; });
    }));
  };
  modalHost.querySelector<HTMLFormElement>("#fm-form")!.addEventListener("submit", async event => {
    event.preventDefault();
    const query = input.value.trim(); if (!query) return;
    const host = modalHost.querySelector<HTMLElement>("#fm-results")!;
    host.innerHTML = `<div class="mod-empty">Suche auf Modrinth und CurseForge …</div>`;
    try {
      lastQuery = query;
      lastResults = await invoke<Pack[]>("search_mods", { query, version: "", loader: "", curseforgeKey: localStorage.getItem(keyName) || "" });
      showResults(lastResults);
    } catch (error) { host.innerHTML = `<div class="mod-empty">${esc(error || "Die Suche ist fehlgeschlagen.")}</div>`; }
  });
}

export async function findModDetail(mod: Pack, back: () => void) {
  showModal(`<div class="modal-head"><span class="modal-source ${mod.source === "CurseForge" ? "orange" : "green"}">${esc(mod.source)}</span><button class="icon-button" id="modal-close">×</button></div><h2>${esc(mod.title)}</h2><p>${esc(mod.description || "")}</p><div class="mod-empty" id="fm-detail">Lade unterstützte Versionen …</div>`);
  modalHost.querySelector(".modal")!.classList.add("modal-wide");
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  const host = modalHost.querySelector<HTMLElement>("#fm-detail")!;
  let compat: ModCompat[] = [];
  try { compat = await invoke<ModCompat[]>("get_mod_compatibility", { project: mod, curseforgeKey: localStorage.getItem(keyName) || "" }); }
  catch (error) { host.innerHTML = `${esc(error || "Versionen konnten nicht geladen werden.")}<div class="modal-actions"><button class="button secondary" id="fm-back">← Zurück zur Suche</button></div>`; host.querySelector("#fm-back")!.addEventListener("click", back); return; }
  if (!modalHost.contains(host)) return;
  const summary = compat.slice(0, 14).map(item => item.gameVersion).join(", ") + (compat.length > 14 ? " …" : "");
  host.className = ""; host.innerHTML = `<div class="mod-section-title">Unterstützt ${compat.length} Minecraft-Version(en)</div><p style="margin:0 0 12px;color:hsl(calc(130 + var(--hue-shift)) calc(11.9% * var(--sat)) 74.9%);font-size:11px;line-height:1.5">${esc(summary)}</p>
    <table class="compat-table" style="width:100%;border-collapse:collapse;font-size:11px;margin-bottom:14px"><tbody>${compat.slice(0, 40).map(item => `<tr style="border-bottom:1px solid hsl(calc(135 + var(--hue-shift)) calc(14.1% * var(--sat)) 17.1%)"><td style="padding:5px 6px;color:hsl(calc(120 + var(--hue-shift)) calc(14.3% * var(--sat)) 91.2%)">${esc(item.gameVersion)}</td><td style="padding:5px 6px;color:hsl(calc(130 + var(--hue-shift)) calc(8.8% * var(--sat)) 63.9%)">${item.loaders.map(l => esc(loaderNames[l] || l)).join(", ")}</td></tr>`).join("")}</tbody></table>
    <div class="mod-section-title">In neue Instanz installieren</div>
    <div class="form-columns"><label><span class="field-label">Minecraft-Version</span><select class="text-field" id="fm-version">${compat.map(item => `<option value="${esc(item.gameVersion)}">${esc(item.gameVersion)}</option>`).join("")}</select></label><label><span class="field-label">Modloader</span><select class="text-field" id="fm-loader"></select></label></div>
    <label class="field-label" for="fm-name">Name der Instanz</label><input class="text-field" id="fm-name" maxlength="48">
    <div class="modal-actions split"><button class="button secondary" id="fm-back">← Zurück zur Suche</button><button class="button secondary" id="fm-visit">Anbieter-Seite öffnen</button><button class="button primary" id="fm-create">Instanz erstellen und installieren</button></div>`;
  host.querySelector("#fm-back")!.addEventListener("click", back);
  host.querySelector("#fm-visit")!.addEventListener("click", () => { localStorage.setItem("modhaven.returnFromProvider", "mods"); closeModal(); window.location.assign(mod.url); });
  const versionSelect = host.querySelector<HTMLSelectElement>("#fm-version")!;
  const loaderSelect = host.querySelector<HTMLSelectElement>("#fm-loader")!;
  const nameInput = host.querySelector<HTMLInputElement>("#fm-name")!;
  let nameTouched = false;
  nameInput.addEventListener("input", () => { nameTouched = true; });
  const refresh = () => {
    const entry = compat.find(item => item.gameVersion === versionSelect.value);
    loaderSelect.innerHTML = (entry?.loaders || []).map(l => `<option value="${esc(l)}">${esc(loaderNames[l] || l)}</option>`).join("");
    if (!nameTouched) nameInput.value = `${mod.title} ${versionSelect.value}`.slice(0, 48);
  };
  versionSelect.addEventListener("change", refresh); refresh();
  host.querySelector<HTMLButtonElement>("#fm-create")!.addEventListener("click", async event => {
    const button = event.currentTarget as HTMLButtonElement;
    const name = nameInput.value.trim(), version = versionSelect.value, loader = loaderSelect.value;
    if (!name || !version || !loader) { toast("Bitte Name, Version und Loader wählen."); return; }
    button.disabled = true; button.textContent = "Erstelle Instanz …";
    let created: Instance;
    try {
      const releases = await invoke<{version:string;recommended:boolean}[]>("get_loader_versions", { minecraftVersion: version, loader });
      const loaderVersion = (releases.find(r => r.recommended) || releases[0])?.version || "";
      if (!loaderVersion) throw new Error(`Für ${loaderNames[loader] || loader} gibt es keine Loader-Version für ${version}.`);
      created = await invoke<Instance>("create_instance", { name, version, loader, loaderVersion });
      save(instanceName, [...instances(), created]); prepareInstance(created);
    } catch (error) { button.disabled = false; button.textContent = "Instanz erstellen und installieren"; toast(`Instanz konnte nicht erstellt werden: ${error}`); return; }
    button.textContent = "Installiere Mod …";
    try {
      await installOne(created, mod, "mod");
      const added: string[] = [], failed: string[] = [];
      await installDependencies(created, mod, 0, added, failed);
      closeModal(); render();
      toast(`„${name}“ wurde erstellt und ${mod.title} installiert${added.length ? ` – mit ${added.length} benötigter Mod(s): ${added.join(", ")}` : ""}.${failed.length ? ` Nicht installierbar: ${failed.join(", ")}.` : ""}`);
    } catch (error) { closeModal(); render(); toast(`„${name}“ wurde erstellt, aber die Mod konnte nicht installiert werden: ${error}`); }
  });
}

export async function manageMods(instance: Instance) {
  try{
    instance.mods=await invoke<InstalledMod[]>("list_instance_mods",{instanceId:instance.id});
    if(instance.mods.some(item=>item.source==="Lokale Datei")&&!identifyTried.has(instance.id)){
      identifyTried.add(instance.id);
      void invoke<number>("identify_instance_mods",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""}).then(count=>{
        if(count>0&&!modalHost.classList.contains("hidden")&&(modalHost.textContent||"").includes("Inhalte verwalten"))void manageMods(instance);
      }).catch(()=>{});
    }
    save(instanceName,instances().map(i=>i.id===instance.id?instance:i));}
  catch(error){toast(`Instanzinhalte konnten nicht geladen werden: ${error}`);return;}
  let activeKind = "mod";
  const labels: Record<string,string> = {mod:"Mods",resourcepack:"Ressourcenpakete",shader:"Shader"};
  showModal(`<div class="modal-head"><span class="modal-source green">${esc(instance.version)} · ${esc(instance.loader)} ${esc(instance.loaderVersion || "")}</span><button class="icon-button" id="modal-close">×</button></div><h2>Inhalte verwalten</h2><p>${esc(instance.name)} · Inhalte werden passend zu Minecraft ${esc(instance.version)} gesucht. Das Ausschalten einer Mod kann abhängige Mods oder Pack-Funktionen beeinträchtigen.</p>
    <div class="content-tabs">${Object.entries(labels).map(([id,label])=>`<button class="button secondary content-tab ${id===activeKind?"chosen":""}" data-kind="${id}">${label}</button>`).join("")}</div>
    <div class="mod-tools"><button class="button secondary" id="mods-rename" title="Erkennt Mods mit Nummernnamen und benennt sie um">Dateinamen korrigieren</button></div>
    <div class="mod-search"><input class="text-field" id="mod-query" placeholder="${labels[activeKind]} durchsuchen …"><button class="button primary" id="mods-add" type="button">＋ ${labels[activeKind]} hinzufügen</button></div>
    <div class="mod-section-title">In deiner Instanz <span id="installed-count"></span></div><div class="mod-list" id="installed-mods"></div>`);
  modalHost.querySelector(".modal")!.classList.add("modal-wide");
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector<HTMLInputElement>("#mod-query")!.addEventListener("input", () => renderInstalledMods(instance, activeKind));
  modalHost.querySelector<HTMLButtonElement>("#mods-add")!.addEventListener("click", () => addContent(instance, activeKind));
  modalHost.querySelectorAll<HTMLButtonElement>(".content-tab").forEach(tab => tab.addEventListener("click", () => { activeKind=tab.dataset.kind!; modalHost.querySelectorAll(".content-tab").forEach(t=>t.classList.toggle("chosen",t===tab)); const input=modalHost.querySelector<HTMLInputElement>("#mod-query")!; input.value=""; input.placeholder=`${labels[activeKind]} durchsuchen …`; modalHost.querySelector("#mods-add")!.textContent=`＋ ${labels[activeKind]} hinzufügen`; renderInstalledMods(instance, activeKind); }));
  modalHost.querySelector<HTMLButtonElement>("#mods-rename")!.addEventListener("click",async event=>{
    const button=event.currentTarget as HTMLButtonElement;button.disabled=true;button.textContent="Erkenne …";
    try{
      const count=await invoke<number>("identify_instance_mods",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""});
      instance.mods=await invoke<InstalledMod[]>("list_instance_mods",{instanceId:instance.id});
      save(instanceName,instances().map(i=>i.id===instance.id?instance:i));
      renderInstalledMods(instance, activeKind);
      toast(count>0?`${count} Mod(s) erkannt und umbenannt.`:"Keine Dateien zum Umbenennen gefunden (oder Mods nicht erkennbar).");
    }catch(error){toast(`Erkennung fehlgeschlagen: ${error}`);}
    button.disabled=false;button.textContent="Dateinamen korrigieren";
  });
  renderInstalledMods(instance, activeKind);
}

export function renderInstalledMods(instance: Instance, kind = "mod") {
  const host = modalHost.querySelector<HTMLElement>("#installed-mods"); if (!host) return;
  const filterText = (modalHost.querySelector<HTMLInputElement>("#mod-query")?.value || "").trim().toLowerCase();
  const content = instance.mods.filter(item => (item.kind || "mod") === kind && (!filterText || `${item.title} ${item.fileName}`.toLowerCase().includes(filterText)));
  modalHost.querySelector("#installed-count")!.textContent = String(content.length);
  host.innerHTML = content.length ? content.map(mod => {const canChange=Boolean(mod.id&&(mod.source==="Modrinth"||mod.source==="CurseForge"));const enabled=mod.enabled!==false;return `<div class="mod-row installed-mod ${enabled?"":"mod-disabled"}"><div class="mod-avatar">${mod.icon?`<img src="${esc(mod.icon)}" alt="" onerror="this.style.display='none'">`:"⬡"}</div><div class="mod-row-info"><strong>${esc(mod.title)}</strong><span>${esc(mod.versionLabel || "Version unbekannt")} · ${esc(mod.fileName)}${enabled?"":" · Ausgeschaltet"}</span></div>${kind==="mod"?`<button class="button secondary toggle-mod" data-file="${esc(mod.fileName)}">${enabled?"Ausschalten":"Einschalten"}</button>`:""}${canChange?`<button class="button secondary change-version" data-file="${esc(mod.fileName)}">Version</button>`:""}<button class="icon-button remove-mod" data-file="${esc(mod.fileName)}" title="Entfernen">×</button></div>`;}).join("") : `<div class="mod-empty">${filterText ? "Nichts Passendes unter den installierten Inhalten." : `Noch keine ${kind === "mod" ? "Mods" : kind === "shader" ? "Shader" : "Ressourcenpakete"} hinzugefügt.`}</div>`;
  const missing=content.filter(mod=>Boolean(mod.id&&(mod.source==="Modrinth"||mod.source==="CurseForge"))&&!mod.icon&&!mod.iconChecked);
  if(missing.length)void Promise.all(missing.map(async mod=>{try{mod.icon=await invoke<string>("get_project_icon",{source:mod.source,projectId:mod.id,curseforgeKey:localStorage.getItem(keyName)||""});}catch{}mod.iconChecked=true;})).then(()=>{save(instanceName,instances().map(item=>item.id===instance.id?instance:item));renderInstalledMods(instance,kind);});
  host.querySelectorAll<HTMLButtonElement>(".change-version").forEach(button=>button.addEventListener("click",()=>{const item=content.find(m=>m.fileName===button.dataset.file);if(item)changeContentVersion(instance,item,kind);}));
  host.querySelectorAll<HTMLButtonElement>(".toggle-mod").forEach(button=>button.addEventListener("click",async()=>{
    const item=content.find(m=>m.fileName===button.dataset.file);if(!item)return;
    const enabled=item.enabled===false;
    button.disabled=true;
    try{await invoke("set_mod_enabled",{instanceId:instance.id,fileName:item.fileName,enabled});item.enabled=enabled;save(instanceName,instances().map(i=>i.id===instance.id?instance:i));renderInstalledMods(instance,kind);toast(enabled?`${item.title} wurde eingeschaltet.`:`${item.title} wurde ausgeschaltet.`);}
    catch(error){button.disabled=false;toast(`Mod-Status konnte nicht geändert werden: ${error}`);}
  }));
  host.querySelectorAll<HTMLButtonElement>(".remove-mod").forEach(button => button.addEventListener("click", async () => {
    const fileName = button.dataset.file!;
    try {
      await invoke("remove_mod", { instanceId: instance.id, fileName, kind });
      instance.mods = instance.mods.filter(mod => mod.fileName !== fileName); save(instanceName, instances().map(item => item.id === instance.id ? instance : item)); renderInstalledMods(instance, kind); toast("Inhalt aus der Instanz entfernt.");
    } catch (error) { toast(`Mod konnte nicht entfernt werden: ${error}`); }
  }));
}

export function addContent(instance: Instance, startKind = "mod") {
  let activeKind = startKind;
  const labels: Record<string,string> = {mod:"Mods",resourcepack:"Ressourcenpakete",shader:"Shader"};
  showModal(`<div class="modal-head"><span class="modal-source green">${esc(instance.version)} · ${esc(instance.loader)} ${esc(instance.loaderVersion || "")}</span><button class="icon-button" id="modal-close">×</button></div><h2>Hinzufügen</h2><p>${esc(instance.name)} · Es werden nur Inhalte gezeigt, die zu Minecraft ${esc(instance.version)} passen. Pflicht-Mods, die ein Mod braucht, werden automatisch mitinstalliert.</p>
    <div class="content-tabs">${Object.entries(labels).map(([id,label])=>`<button class="button secondary content-tab ${id===activeKind?"chosen":""}" data-kind="${id}">${label}</button>`).join("")}</div>
    <form class="mod-search" id="mod-search-form"><input class="text-field" id="mod-query" placeholder="${labels[activeKind]} suchen …"><button class="button primary">Suchen</button></form>
    <div class="mod-section-title"><span id="mod-list-title">Empfohlen</span> <span id="mod-result-count"></span></div><div class="mod-list" id="mod-results"></div>
    <div class="modal-actions split"><button class="button secondary" id="add-back">← Zurück zu den Inhalten</button></div>`);
  modalHost.querySelector(".modal")!.classList.add("modal-wide");
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#add-back")!.addEventListener("click", () => { void manageMods(instance); });
  const input = modalHost.querySelector<HTMLInputElement>("#mod-query")!;
  modalHost.querySelector<HTMLFormElement>("#mod-search-form")!.addEventListener("submit", event => { event.preventDefault(); void searchMods(instance, input.value.trim(), activeKind); });
  modalHost.querySelectorAll<HTMLButtonElement>(".content-tab").forEach(tab => tab.addEventListener("click", () => {
    activeKind = tab.dataset.kind!;
    modalHost.querySelectorAll(".content-tab").forEach(t => t.classList.toggle("chosen", t === tab));
    input.value = ""; input.placeholder = `${labels[activeKind]} suchen …`;
    void showSuggestions(instance, activeKind);
  }));
  void showSuggestions(instance, activeKind);
}

export function isInstalled(instance: Instance, mod: Pack) {
  const title = mod.title.trim().toLowerCase();
  return instance.mods.some(item => (item.source === mod.source && item.id === mod.id) || (title && item.title.trim().toLowerCase() === title));
}

export async function showSuggestions(instance: Instance, kind: string) {
  const host = modalHost.querySelector<HTMLElement>("#mod-results"); if (!host) return;
  const title = modalHost.querySelector("#mod-list-title"); if (title) title.textContent = "Empfohlen";
  modalHost.querySelector("#mod-result-count")!.textContent = "";
  if (kind !== "mod") { host.innerHTML = `<div class="mod-empty">Suche nach ${kind === "shader" ? "Shadern" : "Ressourcenpaketen"}, die du hinzufügen möchtest.</div>`; return; }
  host.innerHTML = `<div class="mod-empty">Suche passende Empfehlungen …</div>`;
  try {
    const list = await invoke<Pack[]>("suggest_mods", { version: instance.version, loader: instance.loader.toLowerCase() });
    if (!modalHost.contains(host)) return;
    const addable = list.filter(mod => !isInstalled(instance, mod));
    renderAddable(instance, addable, kind, host, instance.loader.toLowerCase() === "vanilla" ? "Für Vanilla-Instanzen gibt es keine Mod-Empfehlungen." : "Keine weiteren Empfehlungen – suche oben nach einem Mod.");
  } catch (error) { host.innerHTML = `<div class="mod-empty">Empfehlungen konnten nicht geladen werden. Du kannst trotzdem oben suchen.</div>`; }
}

export function renderAddable(instance: Instance, addable: Pack[], kind: string, host: HTMLElement, emptyText: string) {
  modalHost.querySelector("#mod-result-count")!.textContent = String(addable.length);
  host.innerHTML = addable.length ? addable.map(mod => `<div class="mod-row"><div class="mod-avatar">${mod.icon ? `<img src="${esc(mod.icon)}" alt="" onerror="this.style.display='none'">` : "⬡"}</div><div class="mod-row-info"><strong>${esc(mod.title)}</strong><span>${esc(mod.source)} · ↓ ${fmt(mod.downloads)}${mod.description ? ` · ${esc(mod.description)}` : ""}</span></div><button class="button secondary add-mod" data-id="${esc(key(mod))}">＋</button></div>`).join("") : `<div class="mod-empty">${esc(emptyText)}</div>`;
  host.querySelectorAll<HTMLButtonElement>(".add-mod").forEach(button => button.addEventListener("click", () => {
    const mod = addable.find(item => key(item) === button.dataset.id); if (mod) void addMod(instance, mod, button, kind);
  }));
}

export async function searchMods(instance: Instance, query: string, kind = "mod") {
  const host = modalHost.querySelector<HTMLElement>("#mod-results"); if (!host) return;
  if (!query) { void showSuggestions(instance, kind); return; }
  const title = modalHost.querySelector("#mod-list-title"); if (title) title.textContent = "Suchergebnisse";
  host.innerHTML = `<div class="mod-empty">Suche auf Modrinth und CurseForge …</div>`;
  try {
    const results = await invoke<Pack[]>(kind === "mod" ? "search_mods" : "search_assets", kind === "mod" ? { query, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "" } : { query, version: instance.version, assetType: kind, curseforgeKey: localStorage.getItem(keyName) || "" });
    if (!modalHost.contains(host)) return;
    renderAddable(instance, results.filter(mod => !isInstalled(instance, mod)), kind, host, "Keine neuen passenden Treffer gefunden.");
  } catch (error) { host.innerHTML = `<div class="mod-empty">${esc(error || "Die Suche ist fehlgeschlagen.")}</div>`; }
}

export async function installOne(instance: Instance, mod: Pack, kind: string) {
  const installed = await invoke<InstalledMod>("install_mod", { instanceId: instance.id, modProject: mod, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "", kind, fileVersionId:"", versionLabel:"", replaceFile:"" });
  instance.mods.unshift(installed); save(instanceName, instances().map(item => item.id === instance.id ? instance : item));
}

export async function installDependencies(instance: Instance, mod: Pack, depth: number, added: string[], failed: string[]) {
  if (depth > 3) return;
  let dependencies: Pack[] = [];
  try { dependencies = await invoke<Pack[]>("get_required_dependencies", { source: mod.source, projectId: mod.id, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "" }); } catch { return; }
  for (const dependency of dependencies) {
    if (isInstalled(instance, dependency)) continue;
    try { await installOne(instance, dependency, "mod"); added.push(dependency.title); await installDependencies(instance, dependency, depth + 1, added, failed); }
    catch { failed.push(dependency.title); }
  }
}

export async function addMod(instance: Instance, mod: Pack, button: HTMLButtonElement, kind = "mod") {
  button.disabled = true; button.textContent = "…";
  try {
    await installOne(instance, mod, kind);
    const added: string[] = [], failed: string[] = [];
    if (kind === "mod") await installDependencies(instance, mod, 0, added, failed);
    button.closest(".mod-row")?.remove();
    const counter = modalHost.querySelector("#mod-result-count"); if (counter) counter.textContent = String(modalHost.querySelectorAll("#mod-results .mod-row").length);
    toast(`${mod.title} wurde hinzugefügt${added.length ? ` – mit ${added.length} benötigter Mod(s): ${added.join(", ")}` : ""}.${failed.length ? ` Nicht installierbar: ${failed.join(", ")} – bitte manuell hinzufügen.` : ""}`);
  } catch (error) { button.disabled = false; button.textContent = "＋"; toast(String(error || "Mod konnte nicht installiert werden.")); }
}

export async function changeContentVersion(instance:Instance, installed:InstalledMod, kind:string) {
  const project:Pack={source:installed.source,id:installed.id,slug:"",title:installed.title,description:"",icon:installed.icon||"",url:installed.url,downloads:0,version:instance.version,loader:instance.loader,score:0};
  showModal(`<div class="modal-head"><span class="modal-source green">${esc(installed.source)}</span><button class="icon-button" id="modal-close">×</button></div><h2>${esc(installed.title)} – Version ändern</h2><p>Wähle eine Version, die zu Minecraft ${esc(instance.version)}${kind==="mod"?` und ${esc(instance.loader)}`:""} passt. Die bisherige Datei wird nach dem erfolgreichen Download ersetzt.</p><label class="field-label" for="content-version">Verfügbare Versionen</label><select class="text-field" id="content-version"><option>Versionen werden geladen …</option></select><div class="modal-actions"><button class="button quiet" id="version-cancel">Abbrechen</button><button class="button primary" id="version-save" disabled>Version wechseln</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal); modalHost.querySelector("#version-cancel")!.addEventListener("click",closeModal);
  const select=modalHost.querySelector<HTMLSelectElement>("#content-version")!; const saveButton=modalHost.querySelector<HTMLButtonElement>("#version-save")!;
  try {
    const versions=await invoke<{id:string;label:string;fileName:string}[]>("get_content_versions",{project,version:instance.version,loader:instance.loader.toLowerCase(),curseforgeKey:localStorage.getItem(keyName)||"",kind});
    select.innerHTML=versions.map(v=>`<option value="${esc(v.id)}">${esc(v.label)} · ${esc(v.fileName)}</option>`).join("");
    if(!versions.length)select.innerHTML=`<option value="">Keine passenden Versionen gefunden</option>`; else saveButton.disabled=false;
    saveButton.addEventListener("click",async()=>{
      const chosen=versions.find(v=>v.id===select.value);if(!chosen)return;
      saveButton.disabled=true;saveButton.textContent="Lade Version …";
      try {
        const updated=await invoke<InstalledMod>("install_mod",{instanceId:instance.id,modProject:project,version:instance.version,loader:instance.loader.toLowerCase(),curseforgeKey:localStorage.getItem(keyName)||"",kind,fileVersionId:chosen.id,versionLabel:chosen.label,replaceFile:installed.fileName});
        instance.mods=instance.mods.filter(m=>m.fileName!==installed.fileName);instance.mods.unshift(updated);save(instanceName,instances().map(i=>i.id===instance.id?instance:i));closeModal();manageMods(instance);toast(`${installed.title} wurde aktualisiert.`);
      }catch(e){saveButton.disabled=false;saveButton.textContent="Erneut versuchen";toast(`Version konnte nicht gewechselt werden: ${e}`);}
    });
  }catch(e){select.innerHTML=`<option value="">${esc(String(e))}</option>`;}
}
