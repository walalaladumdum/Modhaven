// Gemeinsamer Zustand, der von mehreren Dateien verändert wird (Zuweisung nur über die set…-Funktionen).
import { InstanceView, Pack, PackProgress, PackUpdateState, Page } from "./types";

// „Beim Schließen im Tray weiterlaufen“: ohne eigene Wahl an, außer unter GNOME (Tray-Symbole nur mit Erweiterung sichtbar);
// der Standard kommt vom Backend (close_to_tray_default).
export let closeToTrayDefault = true;

export let packs: Pack[] = [];

export let activePage: Page = "Entdecken";

export let busy = false;

export let packUpdateStates:Record<string,PackUpdateState> = {};

export let instanceViewMode: InstanceView = (() => { try { const v = localStorage.getItem("modhaven-instance-view"); return v === "tiles" || v === "list" || v === "table" ? v : "list"; } catch { return "list"; } })();

export let importProgress:((progress:{copied:number;total:number})=>void)|null=null;

export let packProgressHandler:((progress:PackProgress)=>void)|null=null;

export let minecraftVersionsCache:string[]|null=null;

export function setPacks(value: typeof packs) { packs = value; }
export function setActivePage(value: typeof activePage) { activePage = value; }
export function setBusy(value: typeof busy) { busy = value; }
export function setPackUpdateStates(value: typeof packUpdateStates) { packUpdateStates = value; }
export function setImportProgress(value: typeof importProgress) { importProgress = value; }
export function setPackProgressHandler(value: typeof packProgressHandler) { packProgressHandler = value; }
export function setMinecraftVersionsCache(value: typeof minecraftVersionsCache) { minecraftVersionsCache = value; }
export function setInstanceViewMode(value: typeof instanceViewMode) { instanceViewMode = value; }
export function setCloseToTrayDefault(value: typeof closeToTrayDefault) { closeToTrayDefault = value; }
