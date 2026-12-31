// Instanzliste: Kacheln, Gruppen, Größen, Symbole, Löschen, Umbenennen.
import { invoke } from "./errorlog";
import { esc, fmtPlaytime, instanceName, instances, keyName, modalHost, plain, save, stored } from "./core";
import { fmtBytes } from "./discover";
import { tr } from "./i18n";
import { importFromLauncherDialog, importInstance } from "./importing";
import { configureInstance, createInstanceDialog, exportInstance, linkPackDialog } from "./instanceSettings";
import { applyLaunchState, launchStates, startInstance } from "./launch";
import { manageMods } from "./mods";
import { activePage, instanceViewMode, packUpdateStates, setActivePage } from "./state";
import { render } from "./views";
import { BlockedMod, InstalledMod, Instance } from "./types";
import { closeModal, showModal, toast } from "./ui";

// Gruppen-Zuordnung wird zwischengespeichert, damit nicht bei jedem groupOf() das JSON neu gelesen wird (Anzeige hing sonst kurz).
let groupCache: Record<string, string> | null = null;
export const groupMap = () => groupCache ??= stored<Record<string, string>>("modhaven.groups", {});

export const groupOf = (id: string) => groupMap()[id] || "";

export function setGroup(id: string, name: string) { const map = { ...groupMap() }; if (name.trim()) map[id] = name.trim(); else delete map[id]; groupCache = map; save("modhaven.groups", map); }

// Reihenfolge der Blöcke: "" ist der Block „Ohne Gruppe“. Nicht gespeicherte Blöcke kommen hinten dran (Standard: ohne Gruppe zuerst).
export function groupBlocks(list: Instance[]): string[] {
  const names: string[] = [];
  for (const item of list) { const g = groupOf(item.id); if (g && !names.includes(g)) names.push(g); }
  const blocks = ["", ...names];
  const order = stored<string[]>("modhaven.groupOrder", []);
  const known = order.filter(name => blocks.includes(name));
  return [...known, ...blocks.filter(name => !known.includes(name))];
}

export function groupedList(list: Instance[]) {
  return groupBlocks(list).flatMap(name => list.filter(item => groupOf(item.id) === name));
}

// Gruppen-Überschrift ziehen: verschiebt den ganzen Block (auch „Ohne Gruppe“).
export function startGroupDrag(event: PointerEvent, name: string) {
  event.preventDefault();
  const handle = event.currentTarget as HTMLElement;
  const title = handle.closest<HTMLElement>(".instance-group-title"); if (!title) return;
  handle.setPointerCapture(event.pointerId);
  title.classList.add("dragging"); document.body.style.userSelect = "none";
  let target = ""; let hasTarget = false; let after = false; let targetEl: HTMLElement | null = null;
  const clear = () => document.querySelectorAll(".drop-before,.drop-after").forEach(el => el.classList.remove("drop-before", "drop-after"));
  const move = (e: PointerEvent) => {
    clear(); hasTarget = false; targetEl = null;
    const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>(".instance-card,.instance-group-title");
    if (!el) return;
    const isCard = el.classList.contains("instance-card");
    const name2 = isCard ? groupOf(el.dataset.cardId || "") : el.dataset.groupTitle || "";
    if (name2 === name) return;
    target = name2; hasTarget = true; targetEl = el;
    const r = el.getBoundingClientRect();
    after = isCard && (instanceViewMode === "tiles" ? e.clientX > r.left + r.width / 2 : e.clientY > r.top + r.height / 2);
    el.classList.add(after ? "drop-after" : "drop-before");
  };
  const up = () => {
    handle.removeEventListener("pointermove", move); handle.removeEventListener("pointerup", up); handle.removeEventListener("pointercancel", up);
    title.classList.remove("dragging"); document.body.style.userSelect = ""; clear();
    if (!hasTarget || !targetEl) return;
    const blocks = groupBlocks(instances()).filter(entry => entry !== name);
    const index = blocks.indexOf(target);
    blocks.splice(index < 0 ? blocks.length : after ? index + 1 : index, 0, name);
    save("modhaven.groupOrder", blocks); renderInstances();
  };
  handle.addEventListener("pointermove", move); handle.addEventListener("pointerup", up); handle.addEventListener("pointercancel", up);
}

// Ziehen direkt an der Karte: beginnt erst nach ein paar Pixeln Bewegung; Knöpfe und der Griff bleiben ausgenommen.
function armInstanceDrag(event: PointerEvent, card: HTMLElement) {
  if (event.button !== 0 || (event.target as HTMLElement).closest("button,a,input,select,textarea,.instance-handle")) return;
  const startX = event.clientX; const startY = event.clientY;
  const disarm = () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", disarm); window.removeEventListener("pointercancel", disarm); };
  const move = (e: PointerEvent) => {
    if (Math.hypot(e.clientX - startX, e.clientY - startY) < 6) return;
    disarm(); startInstanceDrag(e, card.dataset.cardId || "", card);
  };
  window.addEventListener("pointermove", move); window.addEventListener("pointerup", disarm); window.addEventListener("pointercancel", disarm);
}

export function startInstanceDrag(event: PointerEvent, id: string, source?: HTMLElement) {
  event.preventDefault();
  const handle = source || event.currentTarget as HTMLElement;
  const card = handle.closest<HTMLElement>(".instance-card"); if (!card) return;
  handle.setPointerCapture(event.pointerId);
  card.classList.add("dragging"); document.body.style.userSelect = "none";
  const stopSelect = (e: Event) => e.preventDefault();
  document.addEventListener("selectstart", stopSelect); document.addEventListener("dragstart", stopSelect);
  window.getSelection()?.removeAllRanges();
  let target: HTMLElement | null = null; let after = false;
  const clear = () => document.querySelectorAll(".drop-before,.drop-after,.drop-group").forEach(el => el.classList.remove("drop-before", "drop-after", "drop-group"));
  const move = (e: PointerEvent) => {
    clear(); target = null;
    const el = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>(".instance-card,.instance-group-title");
    if (!el || el === card) return;
    target = el;
    if (el.classList.contains("instance-card")) { const r = el.getBoundingClientRect(); after = instanceViewMode === "tiles" ? e.clientX > r.left + r.width / 2 : e.clientY > r.top + r.height / 2; el.classList.add(after ? "drop-after" : "drop-before"); }
    else el.classList.add("drop-group");
  };
  const up = () => {
    handle.removeEventListener("pointermove", move); handle.removeEventListener("pointerup", up); handle.removeEventListener("pointercancel", up);
    card.classList.remove("dragging"); document.body.style.userSelect = ""; clear();
    document.removeEventListener("selectstart", stopSelect); document.removeEventListener("dragstart", stopSelect);
    if (!target) return;
    const all = instances(); const from = all.findIndex(item => item.id === id); if (from < 0) return;
    const [item] = all.splice(from, 1);
    if (target.classList.contains("instance-card")) {
      const targetId = target.dataset.cardId || "";
      setGroup(id, groupOf(targetId));
      const index = all.findIndex(entry => entry.id === targetId);
      all.splice(index < 0 ? all.length : after ? index + 1 : index, 0, item);
    } else {
      const name = target.dataset.groupTitle || "";
      setGroup(id, name);
      let last = -1; all.forEach((entry, k) => { if (groupOf(entry.id) === name) last = k; });
      all.splice(last + 1, 0, item);
    }
    save(instanceName, all); renderInstances();
  };
  handle.addEventListener("pointermove", move); handle.addEventListener("pointerup", up); handle.addEventListener("pointercancel", up);
}

export const instanceSizes:Record<string,{bytes:number;at:number}>={};

export function showInstanceSize(id:string){
  const element=document.querySelector<HTMLElement>(`[data-instance-size="${CSS.escape(id)}"]`);
  const size=instanceSizes[id];
  if(element&&size)element.textContent=`▤ Größe: ${fmtBytes(size.bytes)}`;
}

const blockedCounts: Record<string, { missing: number; at: number }> = {};

function showBlockedButton(id: string, missing: number) {
  const button = document.querySelector<HTMLButtonElement>(`[data-instance-blocked="${CSS.escape(id)}"]`);
  if (button && missing > 0) { button.hidden = false; button.textContent = `Fehlende Mods (${missing})`; }
}

export function fillBlockedModButtons(){
  for(const instance of instances()){
    const cached=blockedCounts[instance.id];
    if(cached){showBlockedButton(instance.id,cached.missing);if(cached.missing===0&&Date.now()-cached.at<30000)continue;}
    void invoke<BlockedMod[]>("get_blocked_mods",{instanceId:instance.id}).then(items=>{
      const missing=items.filter(item=>!item.present).length;
      blockedCounts[instance.id]={missing,at:Date.now()};
      showBlockedButton(instance.id,missing);
    }).catch(()=>{});
  }
}

export const iconTried=new Set<string>();

export function fillPackIcons(){
  for(const instance of instances()){
    if(instance.icon||!instance.projectId||iconTried.has(instance.id))continue;
    iconTried.add(instance.id);
    void invoke<Instance|null>("fetch_pack_icon",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""}).then(info=>{
      if(info&&info.icon){save(instanceName,instances().map(item=>item.id===instance.id?{...item,icon:info.icon}:item));if(activePage==="Meine Instanzen")renderInstances();}
    }).catch(()=>{});
  }
}

export const identifyTried=new Set<string>();

export let identifyQueue:Promise<unknown>=Promise.resolve();

export let sizeQueue:Promise<unknown>=Promise.resolve();

export let identifyTimer=0;

export const identifiedKey="modhaven.identified";

export function markIdentified(id:string){const stamps=stored<Record<string,number>>(identifiedKey,{} as Record<string,number>);stamps[id]=Date.now();save(identifiedKey,stamps);}

export function scheduleIdentify(){if(identifyTimer)return;identifyTimer=window.setTimeout(()=>{identifyTimer=0;identifyAllMods();},8000);}

export function identifyAllMods(){
  for(const instance of instances()){
    if(identifyTried.has(instance.id))continue;
    identifyTried.add(instance.id);
    const lastRun=stored<Record<string,number>>(identifiedKey,{} as Record<string,number>)[instance.id];
    if(lastRun&&Date.now()-lastRun<86400000)continue;
    identifyQueue=identifyQueue.then(()=>invoke<number>("identify_instance_mods",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""}))
      .then(count=>{markIdentified(instance.id);return count>0?invoke<InstalledMod[]>("list_instance_mods",{instanceId:instance.id}).then(mods=>{save(instanceName,instances().map(item=>item.id===instance.id?{...item,mods}:item));}):undefined;})
      .catch(()=>{});
  }
}

export function fillInstanceSizes(){
  fillBlockedModButtons();
  fillPackIcons();
  scheduleIdentify();
  for(const instance of instances()){
    const cached=instanceSizes[instance.id];
    if(cached)showInstanceSize(instance.id);
    if(cached&&Date.now()-cached.at<60000)continue;
    sizeQueue=sizeQueue.then(()=>invoke<number>("get_instance_size",{instanceId:instance.id}))
      .then(bytes=>{instanceSizes[instance.id]={bytes,at:Date.now()};showInstanceSize(instance.id);})
      .catch(()=>{const element=document.querySelector<HTMLElement>(`[data-instance-size="${CSS.escape(instance.id)}"]`);if(element&&!cached)element.textContent="";});
  }
}

export function confirmDeleteInstance(instance:Instance){
  showModal(`<div class="modal-head"><span class="modal-symbol">!</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz löschen?</h2><p>„${esc(instance.name)}“ wird mit allen Mods, Welten, Screenshots und Einstellungen unwiderruflich gelöscht. Der gemeinsame Ordner mit Bibliotheken und Assets bleibt erhalten.</p><div class="modal-actions"><button class="button quiet" id="delete-cancel">Abbrechen</button><button class="button danger" id="delete-confirm">Endgültig löschen</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#delete-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector<HTMLButtonElement>("#delete-confirm")!.addEventListener("click",async event=>{
    const button=event.currentTarget as HTMLButtonElement;
    button.disabled=true;button.textContent="Lösche …";
    try{
      await invoke("delete_instance",{instanceId:instance.id});
      save(instanceName,instances().filter(i=>i.id!==instance.id));
      delete launchStates[instance.id];delete instanceSizes[instance.id];
      closeModal();renderInstances();toast("Instanz gelöscht.");
    }catch(e){button.disabled=false;button.textContent="Endgültig löschen";toast(String(e));}
  });
}

export function renderInstances() {
  const grid = document.querySelector<HTMLElement>("#pack-grid")!;
  const list = instances();
  if (!list.length) {
    grid.innerHTML = `<div class="empty-state"><div class="empty-mark">✳</div><strong>Deine erste Modpack-Instanz erstellen</strong><span>Wähle Minecraft-Version und Loader, und füge anschließend Mods hinzu.</span><div class="empty-actions"><button class="button primary" id="empty-new-instance">＋ Eigenes Modpack erstellen</button><button class="button secondary" id="empty-import-instance">Instanz importieren</button><button class="button secondary" id="empty-import-launcher">Aus Launcher importieren</button></div></div>`;
    grid.querySelector("#empty-new-instance")!.addEventListener("click", createInstanceDialog);
    grid.querySelector("#empty-import-instance")!.addEventListener("click", importInstance);
    grid.querySelector("#empty-import-launcher")!.addEventListener("click", importFromLauncherDialog);
    return;
  }
  let lastGroup: string | null = null;
  const hasGroups = list.some(item => groupOf(item.id));
  grid.innerHTML = `<div class="instances-list mode-${instanceViewMode}">${instanceViewMode === "table" ? `<div class="instance-table-head"><span></span><span></span><span>Name</span><span>Details</span><span>Spielzeit</span><span>Größe</span><span></span></div>` : ""}${groupedList(list).map(i => {
    const group = groupOf(i.id);
    const heading = (group || hasGroups) && group !== lastGroup ? `<h3 class="instance-group-title${group ? "" : " ungrouped"}" data-group-title="${esc(group)}"><span class="group-handle" data-group-drag="${esc(group)}" title="Ziehen zum Verschieben">⋮⋮</span>${esc(group || "Ohne Gruppe")}</h3>` : "";
    lastGroup = group;
    const update=packUpdateStates[i.id];
    const updateText=update?.status==="loading"?"Prüfe Modpack-Version …":update?.status==="current"?"Modpack ist aktuell.":update?.status==="available"?`Neue Pack-Version: ${esc(update.update?.latestLabel||"")}${update.update?.gameVersion?` · MC ${esc(update.update.gameVersion)}`:""}${update.update?.loader?` · ${esc(update.update.loader)}`:""}`:update?.status==="untracked"?"Update-Prüfung für diese ältere Instanz nicht verfügbar.":update?.status==="error"?`Update-Prüfung fehlgeschlagen: ${esc(update.error||"")}`:"";
    return `${heading}<article class="instance-card" data-card-id="${esc(i.id)}"><div class="instance-handle" data-drag-id="${esc(i.id)}" title="Ziehen zum Verschieben">⋮⋮</div><button class="instance-art instance-art-edit" data-instance-icon="${esc(i.id)}" title="Icon ändern">${i.icon ? `<img src="${esc(i.icon)}" alt="">` : "✳"}</button><div class="instance-info"><h3><button class="instance-name-edit" data-instance-rename="${esc(i.id)}" title="Instanz umbenennen">${esc(i.name)}</button></h3><div class="instance-tags"><span>${esc(i.version)}</span><span>${esc(i.loader)}${i.loaderVersion ? ` ${esc(i.loaderVersion)}` : ""}</span><span>${i.mods.filter(m => !m.kind || m.kind === "mod").length} Mods</span><span>${i.mods.filter(m => m.kind === "resourcepack").length} Packs</span><span>${i.mods.filter(m => m.kind === "shader").length} Shader</span></div><div class="instance-playtime">◷ Spielzeit: ${fmtPlaytime(i.playTimeSeconds||0)}</div><div class="instance-size" data-instance-size="${esc(i.id)}">▤ Größe wird berechnet …</div>${updateText?`<div class="instance-update ${update?.status===`error`?`error`:update?.status===`available`?`available`:``}">${updateText}</div>`:""}<div class="instance-path">${esc(plain(i.path))}</div><div class="launch-status" data-launch-status="${esc(i.id)}" hidden></div></div><div class="instance-actions"><button class="button secondary" data-instance-mods="${esc(i.id)}">Inhalte</button><button class="button secondary" data-instance-settings="${esc(i.id)}">Einstellungen</button><button class="button secondary" data-instance-blocked="${esc(i.id)}" title="Gesperrte CurseForge-Mods manuell herunterladen" hidden>Fehlende Mods</button><button class="button primary" data-instance-launch="${esc(i.id)}">▶ Spielen</button><button class="button secondary instance-more" data-instance-more="${esc(i.id)}" title="Mehr: Gruppe wählen, Log anzeigen" aria-label="Mehr">⋯</button></div></article>`;
  }).join("")}</div>`;
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-mods]").forEach(button => button.addEventListener("click", () => {
    const instance = list.find(i => i.id === button.dataset.instanceMods); if (instance) manageMods(instance);
  }));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-settings]").forEach(button=>button.addEventListener("click",()=>{const instance=list.find(i=>i.id===button.dataset.instanceSettings);if(instance)configureInstance(instance);}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-folder]").forEach(button=>button.addEventListener("click",async()=>{try{await invoke("open_instance_folder",{instanceId:button.dataset.instanceFolder});}catch(error){toast(String(error));}}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-delete]").forEach(button=>button.addEventListener("click",()=>{const instance=list.find(i=>i.id===button.dataset.instanceDelete);if(instance)confirmDeleteInstance(instance);}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-export]").forEach(button=>button.addEventListener("click",()=>{const instance=list.find(i=>i.id===button.dataset.instanceExport);if(instance)void exportInstance(instance);}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-launch]").forEach(button => button.addEventListener("click",()=>void startInstance(button.dataset.instanceLaunch||"")));
  grid.querySelectorAll<HTMLButtonElement>("[data-link-pack]").forEach(button=>button.addEventListener("click",()=>{const target=list.find(x=>x.id===button.dataset.linkPack);if(target)linkPackDialog(target);}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-more]").forEach(button => button.addEventListener("click", event => { event.stopPropagation(); const i = list.find(x => x.id === button.dataset.instanceMore); if (i) openInstanceMenu(button, i); }));
  Object.keys(launchStates).forEach(applyLaunchState);
  fillInstanceSizes();
  grid.querySelectorAll<HTMLElement>("[data-group-drag]").forEach(handle=>{handle.addEventListener("mousedown",event=>event.preventDefault());handle.addEventListener("pointerdown",event=>startGroupDrag(event as PointerEvent,handle.dataset.groupDrag||""));});
  grid.querySelectorAll<HTMLElement>("[data-drag-id]").forEach(handle=>{handle.addEventListener("mousedown",event=>event.preventDefault());handle.addEventListener("pointerdown",event=>startInstanceDrag(event as PointerEvent,handle.dataset.dragId||""));});
  grid.querySelectorAll<HTMLElement>("[data-card-id]").forEach(card=>card.addEventListener("pointerdown",event=>armInstanceDrag(event as PointerEvent,card)));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-rename]").forEach(button => button.addEventListener("click", () => { const i=list.find(x=>x.id===button.dataset.instanceRename); if(i) renameInstance(i); }));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-icon]").forEach(button => button.addEventListener("click", () => { const i=list.find(x=>x.id===button.dataset.instanceIcon); if(i) changeInstanceIcon(i); }));
}

// Menü „⋯“ auf der Kachel: in eine Gruppe verschieben (bestehende, neue oder keine) und das Log der Instanz anzeigen.
function openInstanceMenu(anchor: HTMLElement, instance: Instance) {
  document.querySelector(".instance-menu")?.remove();
  const current = groupOf(instance.id);
  const groups = [...new Set(Object.values(groupMap()))].sort((a, b) => a.localeCompare(b));
  const menu = document.createElement("div");
  menu.className = "instance-menu";
  menu.innerHTML = `<div class="instance-menu-title">In Gruppe verschieben</div>
    ${groups.map(name => `<button data-group="${esc(name)}"${name === current ? " class=\"active\"" : ""}>${name === current ? "✓ " : ""}${esc(name)}</button>`).join("")}
    ${current ? `<button data-group="">Aus Gruppe nehmen</button>` : ""}
    <button data-new-group>Neue Gruppe …</button>
    <div class="instance-menu-sep"></div>
    <button data-show-log>Log anzeigen</button>`;
  document.body.appendChild(menu);
  const rect = anchor.getBoundingClientRect();
  menu.style.top = `${Math.min(window.innerHeight - menu.offsetHeight - 8, rect.bottom + 4)}px`;
  menu.style.left = `${Math.max(8, Math.min(window.innerWidth - menu.offsetWidth - 8, rect.right - menu.offsetWidth))}px`;
  const close = () => { menu.remove(); document.removeEventListener("click", close, true); document.removeEventListener("keydown", onKey, true); };
  const onKey = (event: KeyboardEvent) => { if (event.key === "Escape") close(); };
  window.setTimeout(() => { document.addEventListener("click", close, true); document.addEventListener("keydown", onKey, true); });
  menu.querySelectorAll<HTMLButtonElement>("[data-group]").forEach(button => button.addEventListener("click", () => { setGroup(instance.id, button.dataset.group || ""); render(); toast(button.dataset.group ? `In Gruppe „${button.dataset.group}“ verschoben.` : "Aus der Gruppe genommen."); }));
  menu.querySelector("[data-new-group]")!.addEventListener("click", event => {
    event.stopPropagation(); close();
    showModal(`<div class="modal-head"><span class="modal-symbol">▤</span><button class="icon-button" id="modal-close">×</button></div><h2>Neue Gruppe</h2><label class="field-label" for="new-group-name">Name der Gruppe</label><input class="text-field" id="new-group-name" maxlength="40" placeholder="z. B. Abenteuer"><div class="modal-actions"><button class="button secondary" id="new-group-cancel">Abbrechen</button><button class="button primary" id="new-group-save">Verschieben</button></div>`);
    const input = modalHost.querySelector<HTMLInputElement>("#new-group-name")!; input.focus();
    const save2 = () => { const name = input.value.trim(); if (!name) { toast("Bitte gib einen Namen ein."); return; } setGroup(instance.id, name); closeModal(); render(); toast(`In Gruppe „${name}“ verschoben.`); };
    modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
    modalHost.querySelector("#new-group-cancel")!.addEventListener("click", closeModal);
    modalHost.querySelector("#new-group-save")!.addEventListener("click", save2);
    input.addEventListener("keydown", event => { if (event.key === "Enter") save2(); });
  });
  menu.querySelector("[data-show-log]")!.addEventListener("click", () => { localStorage.setItem("modhaven.logSource", instance.id); setActivePage("Log"); render(); });
}

export function renameInstance(instance:Instance) {
  showModal(`<div class="modal-head"><span class="modal-symbol">✎</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz umbenennen</h2><label class="field-label" for="rename-instance">Neuer Name</label><input class="text-field" id="rename-instance" value="${esc(instance.name)}" maxlength="48"><label class="rename-folder-option"><input type="checkbox" id="rename-folder" checked><span>Instanzordner ebenfalls umbenennen</span></label><div class="inline-note">Wenn du die Option abwählst, bleibt der Ordnername unverändert.</div><div class="modal-actions"><button class="button quiet" id="rename-cancel">Abbrechen</button><button class="button primary" id="rename-save">Speichern</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#rename-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector("#rename-save")!.addEventListener("click",async()=>{
    const name=modalHost.querySelector<HTMLInputElement>("#rename-instance")!.value.trim(); if(!name){toast("Bitte gib einen Namen ein.");return;}
    const renameFolder=modalHost.querySelector<HTMLInputElement>("#rename-folder")!.checked;
    try { const updated=await invoke<Instance>("rename_instance",{instanceId:instance.id,name,renameFolder}); save(instanceName,instances().map(i=>i.id===updated.id?updated:i)); closeModal(); render(); toast(renameFolder?"Instanz und Ordner wurden umbenannt.":"Instanz wurde umbenannt."); }
    catch(e){toast(`Instanz konnte nicht umbenannt werden: ${e}`);}
  });
}

export async function changeInstanceIcon(instance:Instance) {
  try {
    const file=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Instanz-Icon auswählen"),filters:[{name:tr("Bilddateien"),extensions:["png","jpg","jpeg","webp","ico"]}]}});
    if(!file)return;
    const updated=await invoke<Instance>("set_instance_icon",{instanceId:instance.id,imagePath:file});
    save(instanceName,instances().map(i=>i.id===updated.id?updated:i)); render(); toast("Instanz-Icon wurde geändert.");
  } catch(e){toast(`Icon konnte nicht geändert werden: ${e}`);}
}
