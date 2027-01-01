import { invoke } from "./errorlog";
import { listen } from "@tauri-apps/api/event";
import { refreshAuthStatus } from "./account";
import { closeToTray, hasLargeIcon, instanceName, instances, keyName, modalHost, save } from "./core";
import { currentLang } from "./i18n";
import { install } from "./importing";
import { findModDetail } from "./mods";
import { renderInstances } from "./instances";
import { applyLaunchState, launchStates, openBlockedModsDialog, processCliActions } from "./launch";
import { activePage, importProgress, packProgressHandler, setActivePage, setCloseToTrayDefault } from "./state";
import { Instance, Pack, PackProgress, Page } from "./types";
import { closeModal, toast } from "./ui";
import { render } from "./views";
import { installErrorLog } from "./errorlog";
installErrorLog();

document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach(button => button.addEventListener("click", () => {
  setActivePage(button.dataset.page as Page);
  document.querySelectorAll(".nav-item").forEach(item => item.classList.toggle("active", item === button));
  render();
}));

void refreshAuthStatus();

void listen<PackProgress>("pack-install-progress",event=>packProgressHandler?.(event.payload));

void listen<{copied:number;total:number}>("instance-import-progress",event=>importProgress?.(event.payload));

void listen<{instanceId:string;state:string;message:string;percent:number|null}>("instance-launch-state",event=>{
  const {instanceId,state,message,percent}=event.payload;
  if(state==="starting"||state==="running")launchStates[instanceId]={state,message,percent};
  else delete launchStates[instanceId];
  if(state==="crashed")toast(message);
  applyLaunchState(instanceId);
});

void listen<{instanceId:string;playTimeSeconds:number}>("instance-playtime-updated",event=>{const {instanceId,playTimeSeconds}=event.payload;save(instanceName,instances().map(instance=>instance.id===instanceId?{...instance,playTimeSeconds}:instance));if(activePage==="Meine Instanzen")renderInstances();});

document.addEventListener("keydown", e => { if (e.key === "Escape") closeModal(); });

modalHost.addEventListener("click", e => { if (e.target === modalHost) closeModal(); });

document.addEventListener("click",event=>{
  const id=(event.target as HTMLElement).closest<HTMLElement>("[data-instance-blocked]")?.dataset.instanceBlocked;
  if(!id)return;
  const instance=instances().find(item=>item.id===id);
  if(instance)void openBlockedModsDialog(instance);
});

let startOnDiscover=false;

const returnFromProvider = localStorage.getItem("modhaven.returnFromProvider");
if (returnFromProvider) {
  startOnDiscover = returnFromProvider === "1";
  localStorage.removeItem("modhaven.returnFromProvider");
  window.history.replaceState({}, "", "/");
}

if(instances().length&&!startOnDiscover)setActivePage("Meine Instanzen");

// Bereits gespeicherte große Icons verkleinern; danach die Instanz-Seite neu zeichnen.
window.addEventListener("modhaven-icons",()=>{if(activePage==="Meine Instanzen")renderInstances();});
if(instances().some(hasLargeIcon))save(instanceName,instances());
render();
// Instanzen, die auf der Platte liegen, aber in der Liste fehlen (z. B. nach einem fehlgeschlagenen Speichern), ergänzen.
// Es wird nur hinzugefügt: vorhandene Einträge, Reihenfolge und Gruppen bleiben.
void invoke<Instance[]>("list_stored_instances").then(found=>{
  const known=instances();
  const missing=found.filter((item,index)=>found.findIndex(other=>other.id===item.id)===index&&!known.some(entry=>entry.id===item.id||entry.path===item.path));
  if(!missing.length)return;
  save(instanceName,[...known,...missing]);
  if(activePage==="Meine Instanzen")renderInstances();
}).catch(()=>{});

// Hinweis auf eine neuere Version; ohne Internet oder bei Fehlern bleibt er einfach aus.
void invoke<string|null>("check_for_update").then(version=>{
  const hint=document.querySelector<HTMLButtonElement>("#update-hint");
  if(!version||!hint)return;
  hint.textContent=`Version ${version} ist verfügbar`;
  hint.addEventListener("click",()=>void invoke("open_release_page").catch(error=>toast(String(error))));
  hint.hidden=false;
}).catch(()=>{});

void invoke<boolean>("close_to_tray_default").then(value=>{setCloseToTrayDefault(value);}).catch(()=>{}).then(()=>invoke("set_close_to_tray",{enabled:closeToTray()})).catch(()=>{});

void invoke("set_tray_language",{lang:currentLang()}).catch(()=>{});

const openCurseForgeLink=async()=>{
  const link=await invoke<[string,string]|null>("take_pending_link").catch(()=>null);
  if(!link)return;
  const key=localStorage.getItem(keyName)||"";
  if(!key){toast("Für CurseForge-Links brauchst du deinen CurseForge-API-Key (Einstellungen).");return;}
  try{const pack=await invoke<Pack>("get_curseforge_pack",{addonId:link[0],curseforgeKey:key});install(pack,link[1]);}
  catch(error){toast(`CurseForge-Link konnte nicht geöffnet werden: ${error}`);}
};

const openModrinthLink=async()=>{
  const link=await invoke<[string,string]|null>("take_pending_modrinth_link").catch(()=>null);
  if(!link)return;
  try{
    const target=await invoke<{kind:string;pack:Pack}>("get_modrinth_project",{slug:link[1]});
    if(target.kind==="modpack")install(target.pack);
    else if(target.kind==="mod")void findModDetail(target.pack,closeModal);
    else toast(`Modrinth-Link: „${target.pack.title}“ ist ein ${target.kind}. Modhaven öffnet über Links nur Modpacks und Mods; suche es über „Mod suchen“.`);
  }catch(error){toast(`Modrinth-Link konnte nicht geöffnet werden: ${error}`);}
};

void listen("curseforge-link",()=>void openCurseForgeLink());
void listen("modrinth-link",()=>void openModrinthLink());
// Rückkehr per „Zurück“ von einer externen Seite (Seite kommt aus dem Zwischenspeicher): wartenden Link aufnehmen.
window.addEventListener("pageshow",event=>{ if(event.persisted){ void openCurseForgeLink(); void openModrinthLink(); } });

void openCurseForgeLink();
void openModrinthLink();

// Strg+Q (macOS: Cmd+Q) beendet Modhaven ganz, auch wenn „Im Tray weiterlaufen“ aktiv ist.
window.addEventListener("keydown",event=>{ if((event.ctrlKey||event.metaKey)&&!event.altKey&&!event.shiftKey&&event.key.toLowerCase()==="q"){ event.preventDefault(); void invoke("quit_app").catch(()=>{}); } });

void listen("cli-action",()=>void processCliActions());

void processCliActions();

void invoke("frontend_ready").catch(()=>{});
