import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { initI18n, tr, currentLang, uiLocale, languageChoice, setLanguageChoice } from "./i18n";

declare const __APP_VERSION__: string;
// Beispielpfad für das Java-Ordner-Feld, passend zum Betriebssystem
const javaFolderExample = /Windows/.test(navigator.userAgent)
  ? "z. B. C:/Users/Name/AppData/Roaming/ModrinthApp/meta/java_versions"
  : /Mac/.test(navigator.userAgent) ? "z. B. /Library/Java/JavaVirtualMachines" : "z. B. /usr/lib/jvm";
// „Beim Schließen im Tray weiterlaufen“: ohne eigene Wahl an, außer unter GNOME (Tray-Symbole nur mit Erweiterung sichtbar);
// der Standard kommt vom Backend (close_to_tray_default).
let closeToTrayDefault = true;
const closeToTray = () => { const v = localStorage.getItem("modhaven-close-to-tray"); return v === null ? closeToTrayDefault : v !== "0"; };

initI18n();

type Pack = {
  source: string; id: string; slug: string; title: string; description: string;
  icon: string; url: string; downloads: number; version: string; loader: string; score: number;
};
type InstalledMod = { kind?: string; source: string; id: string; title: string; fileName: string; url: string; versionId?:string; versionLabel?:string; icon?:string; iconChecked?:boolean; enabled?:boolean };
type Instance = { id: string; name: string; version: string; loader: string; loaderVersion?: string; projectId?:string; packSource?:string; packVersionId?:string; packVersionLabel?:string; javaPath?:string;javaArgs?:string;syncOptions?:boolean; minMemoryMb?:number; maxMemoryMb?:number; autoMemory?:boolean; authorMemoryMb?:number|null; source: string; path: string; mods: InstalledMod[]; icon?:string; preCommand?:string; postCommand?:string; wrapperCommand?:string; environmentVariables?:Record<string,string>;displayMode?:string;windowWidth?:number;windowHeight?:number;playTimeSeconds?:number };
type LaunchSettings = {javaArgs?:string;preCommand:string;postCommand:string;wrapperCommand:string;environmentVariables:Record<string,string>;hideWindowWhenGameRuns?:boolean};
type JavaInstallation = {path:string;version:string;major:number};
type SystemMemory = {totalMb:number;recommendedMb:number;safeMaxMb:number};
type StorageCandidate = {path:string;instanceCount:number};
type PackUpdate = {instanceId:string;currentLabel:string;latestLabel:string;gameVersion:string;loader:string};
type PackUpdateState = {status:"loading"|"current"|"available"|"error"|"untracked";update?:PackUpdate;error?:string};
type AuthProfile = { id:string; name:string };
type AuthStatus = { clientId:string; profile:AuthProfile|null; connected:boolean };
type MinecraftSkin = {id:string;state:string;url:string;variant:string};
type MinecraftCape = {id:string;state:string;url:string;alias:string};
type MinecraftCosmetics = {skins:MinecraftSkin[];capes:MinecraftCape[]};
type SkinLibraryItem = {id:string;name:string;variant:string;dataUrl:string};

function environmentVariablesToText(variables:Record<string,string>|undefined){return Object.entries(variables||{}).map(([name,value])=>`${name}=${value}`).join("\n");}
function parseEnvironmentVariables(value:string){const result:Record<string,string>={};for(const [index,line] of value.split(/\r?\n/).entries()){if(!line.trim())continue;const separator=line.indexOf("=");if(separator<1)throw new Error(`Umgebungsvariable in Zeile ${index+1} braucht das Format NAME=Wert.`);const name=line.slice(0,separator).trim();if(!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name))throw new Error(`Ungültiger Variablenname in Zeile ${index+1}: ${name}`);result[name]=line.slice(separator+1);}return result;}
type Page = "Entdecken" | "Meine Instanzen" | "Favoriten" | "Vergleich" | "Log" | "Einstellungen";

const app = document.querySelector<HTMLDivElement>("#app")!;
const keyName = "modhaven.curseforgeKey";
const favoriteName = "modhaven.favorites";
const compareName = "modhaven.compare";
const themes=[{id:"green",name:"Grün",hue:102},{id:"teal",name:"Türkis",hue:167},{id:"blue",name:"Blau",hue:212},{id:"violet",name:"Violett",hue:262},{id:"pink",name:"Rosa",hue:327},{id:"amber",name:"Bernstein",hue:57},{id:"gray",name:"Grau",hue:212}];
const themeKey="modhaven-theme";
function currentTheme(){try{return localStorage.getItem(themeKey)||"green";}catch{return "green";}}
function applyTheme(id:string){
  if(id==="green")delete document.documentElement.dataset.theme;else document.documentElement.dataset.theme=id;
  try{localStorage.setItem(themeKey,id);}catch{}
}
applyTheme(currentTheme());
const syncCategories:[string,string][]=[["controls","Steuerung (Tasten, Maus)"],["graphics","Grafik"],["sound","Ton"],["language","Sprache"],["servers","Serverliste"]];
const instanceName = "modhaven.instances";
let packs: Pack[] = [];
let activePage: Page = "Entdecken";
let busy = false;
let packUpdateStates:Record<string,PackUpdateState> = {};

app.innerHTML = `
  <div class="shell">
    <aside class="sidebar">
      <div class="brand"><span class="brand-mark"><svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><polygon points="12,2.5 21,7.5 12,12.5 3,7.5" fill="#0d1710" fill-opacity=".45"/><polygon points="3,7.5 12,12.5 12,22 3,17" fill="#0d1710" fill-opacity=".85"/><polygon points="21,7.5 12,12.5 12,22 21,17" fill="#0d1710" fill-opacity=".65"/></svg></span><span>Modhaven</span></div>
      <div class="side-caption">BIBLIOTHEK</div>
      <nav class="nav-list">
        <button class="nav-item active" data-page="Entdecken"><span class="nav-icon">⌕</span><span>Entdecken</span></button>
        <button class="nav-item" data-page="Meine Instanzen"><span class="nav-icon">▣</span><span>Meine Instanzen</span></button>
      </nav>
      <div class="sidebar-bottom">
        <button class="nav-item" data-page="Log"><span class="nav-icon">☰</span><span>Log</span></button>
        <button class="nav-item settings-nav" data-page="Einstellungen"><span class="nav-icon">⚙</span><span>Einstellungen</span></button>
        <div class="sidebar-version">MODHAVEN DESKTOP <span>${__APP_VERSION__}</span></div>
      </div>
    </aside>
    <main class="main-area">
      <header class="topbar"><div class="breadcrumbs"><span>Modhaven</span><b>/</b><strong id="crumb">Entdecken</strong></div><div class="topbar-right"><span class="connection"><i></i> Alle Systeme bereit</span><div class="avatar">M</div></div></header>
      <section class="view" id="view"></section>
    </main>
  </div>
  <div class="modal-backdrop hidden" id="modal"><section class="modal" role="dialog" aria-modal="true"></section></div>
  <div class="toast" id="toast"></div>`;

const view = document.querySelector<HTMLElement>("#view")!;
const modalHost = document.querySelector<HTMLElement>("#modal")!;
const toastHost = document.querySelector<HTMLElement>("#toast")!;
const esc = (s: unknown) => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));
const fmt = (n: number) => Number(n || 0).toLocaleString(uiLocale());
const fmtPlaytime=(seconds:number)=>{const hours=Math.floor(seconds/3600),minutes=Math.floor(seconds%3600/60);return hours?`${hours} Std. ${minutes} Min.`:`${minutes} Min.`;};
const key = (p: Pack) => `${p.source}:${p.id}`;
const stored = <T,>(name: string, fallback: T): T => { try { return JSON.parse(localStorage.getItem(name) || "null") ?? fallback; } catch { return fallback; } };
const save = (name: string, value: unknown) => localStorage.setItem(name, JSON.stringify(value));
const favorites = () => stored<string[]>(favoriteName, []);
const compare = () => stored<string[]>(compareName, []);
const instances = () => stored<Instance[]>(instanceName, []).filter(item => Boolean(item?.id && item?.path));
const plain = (path: string) => path.replace(/^\\\\\?\\/, "");
const mbToGb = (mb: number) => String(Math.round(mb / 1024 * 10) / 10);
const gbToMb = (value: string) => Math.round(Number(String(value).replace(",", ".")) * 1024);
const searchVersions: string[] = ["1.21.10", "1.21.8", "1.21.4", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.19.2", "1.18.2", "1.16.5", "1.12.2", "1.10.2", "1.8.9", "1.7.10"];
type InstanceView = "tiles" | "list" | "table";
let instanceViewMode: InstanceView = (() => { try { const v = localStorage.getItem("modhaven-instance-view"); return v === "tiles" || v === "list" || v === "table" ? v : "list"; } catch { return "list"; } })();
const groupMap = () => stored<Record<string, string>>("modhaven.groups", {});
const groupOf = (id: string) => groupMap()[id] || "";
function setGroup(id: string, name: string) { const map = groupMap(); if (name.trim()) map[id] = name.trim(); else delete map[id]; save("modhaven.groups", map); }
function groupedList(list: Instance[]) {
  const names: string[] = [];
  for (const item of list) { const g = groupOf(item.id); if (g && !names.includes(g)) names.push(g); }
  return [...list.filter(item => !groupOf(item.id)), ...names.flatMap(name => list.filter(item => groupOf(item.id) === name))];
}
function startInstanceDrag(event: PointerEvent, id: string) {
  event.preventDefault();
  const handle = event.currentTarget as HTMLElement;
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

document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach(button => button.addEventListener("click", () => {
  activePage = button.dataset.page as Page;
  document.querySelectorAll(".nav-item").forEach(item => item.classList.toggle("active", item === button));
  render();
}));
void refreshAuthStatus();
type LaunchState={state:string;message:string;percent:number|null};
const launchStates:Record<string,LaunchState>={};
const forceOffered=new Set<string>();let forceArmed="";
async function stopInstance(id:string,button:HTMLButtonElement){
  if(forceOffered.has(id)){
    if(forceArmed!==id){forceArmed=id;button.textContent="Wirklich erzwingen?";setTimeout(()=>{if(forceArmed===id){forceArmed="";if(button.isConnected)button.textContent="Erzwingen";}},3500);return;}
    forceArmed="";button.disabled=true;button.textContent="Beende …";
    try{await invoke("stop_instance",{instanceId:id,force:true});forceOffered.delete(id);toast("Minecraft wurde beendet.");}
    catch(e){button.disabled=false;button.textContent="Erzwingen";toast(String(e));}
    return;
  }
  button.disabled=true;button.textContent="Schließt … (speichert die Welt)";
  try{await invoke("stop_instance",{instanceId:id,force:false});}
  catch(e){forceOffered.add(id);applyLaunchState(id);toast(`${e} Du kannst es erzwingen.`);return;}
  setTimeout(()=>{if(launchStates[id]?.state==="running"){forceOffered.add(id);applyLaunchState(id);toast("Minecraft reagiert nicht – du kannst es jetzt erzwingen.");}},15000);
}
function applyLaunchState(id:string){
  const s=launchStates[id];
  const busy=!!s&&(s.state==="starting"||s.state==="running");
  const button=document.querySelector<HTMLButtonElement>(`[data-instance-launch="${CSS.escape(id)}"]`);
  const status=document.querySelector<HTMLElement>(`[data-launch-status="${CSS.escape(id)}"]`);
  if(button){button.disabled=busy;button.textContent=!busy?"▶ Spielen":s.state==="running"?"● Läuft":"Startet …";}
  if(status){
    if(!busy){forceOffered.delete(id);status.hidden=true;status.innerHTML="";status.className="launch-status";}
    else{
      status.hidden=false;status.className=`launch-status ${s.state}`;
      status.innerHTML=s.state==="running"
        ?`<span>● Diese Instanz läuft gerade</span><button class="launch-stop" data-instance-stop="${esc(id)}" title="${forceOffered.has(id)?"Beendet Minecraft sofort – ungespeicherter Fortschritt geht verloren":"Schließt Minecraft wie beim normalen Beenden und speichert die Welt"}">${forceOffered.has(id)?"Erzwingen":"Beenden"}</button>`
        :`<span>${esc(s.message)}${s.percent!=null?` (${s.percent} %)`:""}</span><div class="launch-bar"><i class="${s.percent==null?"indeterminate":""}" style="width:${s.percent??35}%"></i></div>`;
      const stopButton=status.querySelector<HTMLButtonElement>("[data-instance-stop]");
      if(stopButton)stopButton.addEventListener("click",()=>void stopInstance(id,stopButton));
    }
  }
}
let importProgress:((progress:{copied:number;total:number})=>void)|null=null;
type PackProgress={stage:string;message:string;current:number;total:number};
let packProgressHandler:((progress:PackProgress)=>void)|null=null;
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

type BlockedMod={projectId:string;fileId:string;name:string;fileName:string;url:string;present:boolean;otherVersion:boolean};
async function openBlockedModsDialog(instance:{id:string;name:string}){
  let list:BlockedMod[]=[];
  try{list=await invoke<BlockedMod[]>("get_blocked_mods",{instanceId:instance.id});}catch{return;}
  if(!list.some(item=>!item.present))return;
  const rows=(items:BlockedMod[])=>items.map(item=>`<div class="blocked-row"><div><strong>${esc(item.name||item.projectId)}</strong><small>${esc(item.fileName||"Dateiname unbekannt")}${item.otherVersion?" · ⚠ andere Version installiert":""}</small></div>${item.present?`<span class="blocked-ok">✓ gefunden</span>`:`<button class="button secondary" data-blocked-open="${esc(item.url)}">Seite öffnen</button>`}</div>`).join("");
  showModal(`<div class="modal-head"><span class="modal-symbol">!</span><button class="icon-button" id="modal-close">×</button></div><h2>Mods manuell herunterladen</h2><p>Der Autor erlaubt für diese Mods keinen Download über Launcher. Öffne die Seite und lade die Datei im Browser herunter. Modhaven übernimmt sie danach automatisch aus deinem Downloads-Ordner.</p><div class="blocked-list" id="blocked-list">${rows(list)}</div><div class="modal-actions split"><button class="button secondary" id="blocked-folder">Mods-Ordner öffnen</button><button class="button primary" id="blocked-close">Fertig</button></div>`);
  const listElement=modalHost.querySelector<HTMLElement>("#blocked-list")!;
  const timer=window.setInterval(async()=>{
    if(!listElement.isConnected||modalHost.classList.contains("hidden")){window.clearInterval(timer);return;}
    try{
      const next=await invoke<BlockedMod[]>("collect_blocked_mods",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""});
      listElement.innerHTML=rows(next);
      if(next.every(item=>item.present)){window.clearInterval(timer);toast("Alle Mods wurden gefunden und eingefügt.");closeModal();}
    }catch{}
  },3000);
  listElement.addEventListener("click",event=>{const url=(event.target as HTMLElement).closest<HTMLElement>("[data-blocked-open]")?.dataset.blockedOpen;if(url)void openUrl(url);});
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#blocked-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#blocked-folder")!.addEventListener("click",()=>void invoke("open_instance_folder",{instanceId:instance.id}).catch(error=>toast(String(error))));
}

function prepareInstance(i:{id:string}){void invoke("prepare_instance",{instanceId:i.id}).catch(()=>{});void invoke("identify_instance_mods",{instanceId:i.id,curseforgeKey:localStorage.getItem(keyName)||""}).catch(()=>{});}

type SkinViewer={setSkin:(url:string,slim:boolean)=>void;setSlim:(slim:boolean)=>void;setCape:(url:string)=>void};
function createSkinViewer(canvas:HTMLCanvasElement,opts?:{still?:boolean;yaw?:number}):SkinViewer{
  type V3=[number,number,number];
  type Face={p:[V3,V3,V3];tex:"skin"|"cape";r:[number,number,number,number];shade:number};
  const ctx=canvas.getContext("2d");
  let skin:HTMLImageElement|null=null,cape:HTMLImageElement|null=null,slim=false,yaw=opts?.yaw??-0.6,dragging=false,lastX=0,running=false;
  const load=(url:string)=>new Promise<HTMLImageElement|null>(resolve=>{
    if(!url){resolve(null);return;}
    const src=url.replace(/^http:\/\//i,"https://");
    const attempt=(n:number)=>{const img=new Image();img.onload=()=>resolve(img);img.onerror=()=>{if(n>=3)resolve(null);else window.setTimeout(()=>attempt(n+1),600*n);};img.src=src;};
    attempt(1);
  });
  const box=(tex:"skin"|"cape",u:number,v:number,w:number,h:number,d:number,min:V3,grow:number,swap:boolean):Face[]=>{
    const x0=min[0]-grow,y0=min[1]-grow,z0=min[2]-grow,x1=min[0]+w+grow,y1=min[1]+h+grow,z1=min[2]+d+grow;
    const front:[number,number,number,number]=[u+d,v+d,w,h],back:[number,number,number,number]=[u+2*d+w,v+d,w,h];
    return [
      {p:[[x0,y1,z1],[x1,y1,z1],[x0,y0,z1]],tex,r:swap?back:front,shade:1},
      {p:[[x1,y1,z0],[x0,y1,z0],[x1,y0,z0]],tex,r:swap?front:back,shade:.8},
      {p:[[x0,y1,z0],[x0,y1,z1],[x0,y0,z0]],tex,r:[u,v+d,d,h],shade:.7},
      {p:[[x1,y1,z1],[x1,y1,z0],[x1,y0,z1]],tex,r:[u+d+w,v+d,d,h],shade:.7},
      {p:[[x0,y1,z0],[x1,y1,z0],[x0,y1,z1]],tex,r:[u+d,v,w,d],shade:1.1},
      {p:[[x0,y0,z1],[x1,y0,z1],[x0,y0,z0]],tex,r:[u+d+w,v,w,d],shade:.6}
    ];
  };
  const swing=(faces:Face[],py:number,angle:number,pz=0):Face[]=>{
    const c=Math.cos(angle),s=Math.sin(angle);
    return faces.map(f=>({...f,p:f.p.map(([x,y,z])=>{const dy=y-py,dz=z-pz;return [x,py+dy*c-dz*s,pz+dy*s+dz*c] as V3;}) as [V3,V3,V3]}));
  };
  const build=(t:number):Face[]=>{
    if(!skin)return [];
    const legacy=skin.height*2===skin.width;const arm=slim?3:4;const f:Face[]=[];
    const a=opts?.still?0:Math.sin(t*2.6)*.65;
    f.push(...box("skin",0,0,8,8,8,[-4,24,-4],0,false),...box("skin",32,0,8,8,8,[-4,24,-4],.5,false));
    f.push(...box("skin",16,16,8,12,4,[-4,12,-2],0,false));
    const rightArm=[...box("skin",40,16,arm,12,4,[-4-arm,12,-2],0,false),...(legacy?[]:box("skin",40,32,arm,12,4,[-4-arm,12,-2],.25,false))];
    const leftArm=[...box("skin",legacy?40:32,legacy?16:48,arm,12,4,[4,12,-2],0,false),...(legacy?[]:box("skin",48,48,arm,12,4,[4,12,-2],.25,false))];
    const rightLeg=[...box("skin",0,16,4,12,4,[-4,0,-2],0,false),...(legacy?[]:box("skin",0,32,4,12,4,[-4,0,-2],.25,false))];
    const leftLeg=[...box("skin",legacy?0:16,legacy?16:48,4,12,4,[0,0,-2],0,false),...(legacy?[]:box("skin",0,48,4,12,4,[0,0,-2],.25,false))];
    f.push(...swing(rightArm,24,a),...swing(leftArm,24,-a),...swing(rightLeg,12,-a),...swing(leftLeg,12,a));
    if(!legacy)f.push(...box("skin",16,32,8,12,4,[-4,12,-2],.25,false));
    if(cape)f.push(...swing(box("cape",0,0,10,16,1,[-5,8,-3.2],0,true),24,.1+(Math.sin(t*2.6+1)+1)*.12,-3.2));
    return f;
  };
  const draw=()=>{
    if(!ctx)return;
    const w=canvas.width,h=canvas.height;
    ctx.setTransform(1,0,0,1,0,0);ctx.filter="none";ctx.clearRect(0,0,w,h);ctx.imageSmoothingEnabled=false;
    if(!skin)return;
    const s=h/38,cy=Math.cos(yaw),sy=Math.sin(yaw),pitch=.2,cp=Math.cos(pitch),sp=Math.sin(pitch);
    const proj=(p:V3):V3=>{const x=p[0]*cy+p[2]*sy,z=-p[0]*sy+p[2]*cy,y=p[1]-16;return [w/2+x*s,h/2-(y*cp-z*sp)*s,y*sp+z*cp];};
    const visible:{f:Face;a:V3;b:V3;c:V3;depth:number}[]=[];
    for(const f of build(performance.now()/1000)){
      const a=proj(f.p[0]),b=proj(f.p[1]),c=proj(f.p[2]);
      if((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])<=0)continue;
      visible.push({f,a,b,c,depth:(b[2]+c[2])/2});
    }
    visible.sort((m,n)=>m.depth-n.depth);
    for(const {f,a,b,c} of visible){
      const img=f.tex==="skin"?skin:cape;if(!img)continue;
      const k=img.width/64,rx=f.r[0]*k,ry=f.r[1]*k,rw=f.r[2]*k,rh=f.r[3]*k;
      const m=(b[0]-a[0])/rw,n=(b[1]-a[1])/rw,o=(c[0]-a[0])/rh,q=(c[1]-a[1])/rh;
      ctx.setTransform(m,n,o,q,a[0]-m*rx-o*ry,a[1]-n*rx-q*ry);
      ctx.filter=f.shade===1?"none":`brightness(${f.shade})`;
      ctx.drawImage(img,rx,ry,rw,rh,rx,ry,rw,rh);
    }
    ctx.setTransform(1,0,0,1,0,0);ctx.filter="none";
  };
  const loop=()=>{
    if(!canvas.isConnected){running=false;return;}
    if(!canvas.hidden)draw();
    requestAnimationFrame(loop);
  };
  const start=()=>{if(opts?.still){draw();return;}if(!running){running=true;requestAnimationFrame(loop);}};
  canvas.addEventListener("pointerdown",event=>{dragging=true;lastX=event.clientX;canvas.setPointerCapture(event.pointerId);canvas.style.cursor="grabbing";});
  canvas.addEventListener("pointermove",event=>{if(!dragging)return;yaw+=(event.clientX-lastX)*.015;lastX=event.clientX;});
  const stop=()=>{dragging=false;canvas.style.cursor="grab";};
  canvas.addEventListener("pointerup",stop);canvas.addEventListener("pointercancel",stop);
  return {
    setSkin:(url,isSlim)=>{slim=isSlim;void load(url).then(img=>{
      const empty=opts?.still?null:document.querySelector<HTMLElement>("#cosmetics-skin-empty");
      if(img){skin=img;canvas.hidden=false;if(empty)empty.hidden=true;start();}
      else if(!skin){canvas.hidden=true;if(empty){empty.hidden=false;empty.textContent="Das Skin-Bild konnte nicht geladen werden. Mit „Aktualisieren“ versuchst du es erneut.";}}
    });},
    setSlim:isSlim=>{slim=isSlim;},
    setCape:url=>{void load(url).then(img=>{cape=img;})}
  };
}

/** Erkennt am Skin-Bild, ob es das schmale Alex-Modell ist (nur bei 64×64: der Armstreifen ist leer). */
function detectSlim(dataUrl:string):Promise<boolean|null>{
  return new Promise(resolve=>{
    const img=new Image();
    img.onload=()=>{
      if(img.width!==64||img.height!==64){resolve(img.height===32?false:null);return;}
      const canvas=document.createElement("canvas");canvas.width=64;canvas.height=64;
      const ctx=canvas.getContext("2d");if(!ctx){resolve(null);return;}
      ctx.drawImage(img,0,0);
      try{const data=ctx.getImageData(54,20,2,12).data;let transparent=true;for(let i=3;i<data.length;i+=4)if(data[i]!==0){transparent=false;break;}resolve(transparent);}
      catch{resolve(null);}
    };
    img.onerror=()=>resolve(null);
    img.src=dataUrl;
  });
}

function drawCapeThumb(canvas:HTMLCanvasElement,url:string){
  const ctx=canvas.getContext("2d");if(!ctx||!url)return;
  const img=new Image();
  img.onload=()=>{const k=img.width/64;ctx.imageSmoothingEnabled=false;ctx.clearRect(0,0,canvas.width,canvas.height);ctx.drawImage(img,1*k,1*k,10*k,16*k,0,0,canvas.width,canvas.height);};
  img.src=url.replace(/^http:\/\//i,"https://");
}

function toast(message: string) {
  toastHost.textContent = message; toastHost.classList.add("visible");
  window.setTimeout(() => toastHost.classList.remove("visible"), 3200);
}
function closeModal() { modalHost.classList.add("hidden"); }
function showModal(markup: string) {
  const dialog = modalHost.querySelector<HTMLElement>(".modal")!;
  dialog.classList.remove("modal-wide");
  dialog.innerHTML = markup;
  modalHost.classList.remove("hidden");
  modalHost.querySelector<HTMLElement>("input,button")?.focus();
}

async function refreshAuthStatus(){
  try { const status=await invoke<AuthStatus>("get_auth_status"); const avatar=document.querySelector<HTMLElement>(".avatar"); if(avatar)avatar.textContent=status.profile?.name.slice(0,1).toUpperCase()||"M"; }
  catch { /* Backend may still be starting. */ }
}

async function openMicrosoftDialog(forceLogin=false){
  let status:AuthStatus={clientId:"",profile:null,connected:false}; try{status=await invoke<AuthStatus>("get_auth_status");}catch(e){toast(`Microsoft-Anmeldung konnte nicht geladen werden: ${e}`);return;}
  if(status.profile&&!forceLogin){
    showModal(`<div class="modal-head"><span class="modal-symbol">M</span><button class="icon-button" id="modal-close">×</button></div><h2>Microsoft-Konto</h2><p>Angemeldet als <strong id="account-name">${esc(status.profile.name)}</strong>. Dieses Konto wird für den Minecraft-Spielstart verwendet.</p><div class="modal-actions"><button class="button quiet" id="signout">Abmelden</button><button class="button secondary" id="auth-done">Fertig</button></div>`);
    modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal); modalHost.querySelector("#auth-done")!.addEventListener("click",closeModal);
    modalHost.querySelector("#signout")!.addEventListener("click",async()=>{try{await invoke("sign_out_microsoft");closeModal();await refreshAuthStatus();toast("Microsoft-Konto abgemeldet.");}catch(e){toast(String(e));}}); return;
  }
  showModal(`<div class="modal-head"><span class="modal-symbol">M</span><button class="icon-button" id="modal-close">×</button></div><h2>Microsoft-Konto verbinden</h2><p>Modhaven ist bereits mit der passenden Microsoft-Anwendung eingerichtet. Starte die Anmeldung und bestätige den angezeigten Code.</p><div class="modal-actions"><button class="button quiet" id="auth-cancel">Abbrechen</button><button class="button primary" id="auth-save-login">Microsoft-Anmeldung starten</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal); modalHost.querySelector("#auth-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector("#auth-save-login")!.addEventListener("click",async()=>{
    const button=modalHost.querySelector<HTMLButtonElement>("#auth-save-login")!; button.disabled=true;button.textContent="Verbinde …";
    try{const flow=await invoke<{deviceCode:string;userCode:string;verificationUri:string;message:string;interval:number}>("start_microsoft_login");
      showModal(`<div class="modal-head"><span class="modal-symbol">M</span><button class="icon-button" id="modal-close">×</button></div><h2>Microsoft-Anmeldung bestätigen</h2><p>Modhaven hat die Anmeldeseite geöffnet. Gib dort diesen Code ein:</p><div class="device-code">${esc(flow.userCode)}</div><p class="inline-note" id="login-progress">Warte auf deine Bestätigung …</p><div class="modal-actions"><button class="button quiet" id="login-cancel">Abbrechen</button></div>`);
      modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal); modalHost.querySelector("#login-cancel")!.addEventListener("click",closeModal); await openUrl(flow.verificationUri);
      let stopped=false;modalHost.querySelector("#login-cancel")!.addEventListener("click",()=>stopped=true);modalHost.querySelector("#modal-close")!.addEventListener("click",()=>stopped=true);
      const poll=async()=>{if(stopped)return;try{const result=await invoke<{status:string;profile:AuthProfile|null}>("poll_microsoft_login",{deviceCode:flow.deviceCode});if(result.status==="complete"){await refreshAuthStatus();showModal(`<div class="modal-head"><span class="modal-symbol">✓</span></div><h2>Angemeldet</h2><p>Willkommen, ${esc(result.profile?.name)}. Du kannst jetzt deine Modpacks starten.</p><div class="modal-actions"><button class="button primary" id="login-finish">Fertig</button></div>`);modalHost.querySelector("#login-finish")!.addEventListener("click",closeModal);return;}}catch(e){if(!stopped){toast(String(e));closeModal();}return;}window.setTimeout(poll,Math.max(3,flow.interval)*1000);};window.setTimeout(poll,Math.max(3,flow.interval)*1000);
    }catch(e){button.disabled=false;button.textContent="Erneut versuchen";toast(String(e));}
  });
}

async function renderLogPage() {
  view.innerHTML = `<div class="simple-heading"><div><div class="eyebrow">DIAGNOSE</div><h1>Log</h1><p>Alle Start- und Fehlermeldungen der App. Nützlich, wenn etwas hängen bleibt oder Java fehlt.</p></div><div class="instance-toolbar"><button class="button secondary" id="log-refresh">Aktualisieren</button><button class="button secondary" id="log-clear">Log leeren</button><button class="button secondary" id="log-open-folder">Ordner öffnen</button></div></div><div class="log-meta" id="log-path">Pfad wird geladen …</div><pre class="log-viewer" id="log-content">Log wird geladen …</pre>`;

  const content = view.querySelector<HTMLElement>("#log-content")!;
  const pathEl = view.querySelector<HTMLElement>("#log-path")!;

  const load = async () => {
    content.textContent = tr("Log wird geladen …");
    try {
      const [text, path] = await Promise.all([
        invoke<string>("read_log"),
        invoke<string>("get_log_path"),
      ]);
      pathEl.textContent = path || "Kein Log-Pfad";
      content.textContent = text.trim() ? text : tr("Noch keine Einträge. Starte eine Instanz, dann erscheinen hier die Meldungen.");
      content.scrollTop = content.scrollHeight;
    } catch (e) {
      content.textContent = `${tr("Log konnte nicht geladen werden: {}").replace("{}", "")}\n${e}`;
    }
  };

  view.querySelector("#log-refresh")!.addEventListener("click", () => { void load(); });
  view.querySelector("#log-clear")!.addEventListener("click", async () => {
    try {
      await invoke("clear_log");
      toast("Log geleert.");
      void load();
    } catch (e) {
      toast(`Log konnte nicht geleert werden: ${e}`);
    }
  });
  view.querySelector("#log-open-folder")!.addEventListener("click", async () => {
    try {
      await invoke("open_log_folder");
    } catch (e) {
      toast(`Ordner konnte nicht geöffnet werden: ${e}`);
    }
  });

  void load();
}

async function renderSettingsPage(){
  let accountStatus:AuthStatus|null=null;
  view.innerHTML=`<div class="simple-heading"><div><div class="eyebrow">MODHAVEN ANPASSEN</div><h1>Einstellungen</h1><p>Anbieter-Zugänge, Microsoft-Konto und erweiterte Speicheroptionen.</p></div></div><div class="settings-layout"><section class="settings-section settings-wide"><div class="settings-section-heading"><span class="settings-mark">◐</span><div><h2>Design</h2><p>Wähle die Farbe der Oberfläche. Die Auswahl gilt sofort und wird gespeichert.</p></div></div><div class="theme-grid">${themes.map(theme=>`<button class="theme-swatch ${currentTheme()===theme.id?"chosen":""}" data-theme-choice="${theme.id}"><i style="background:hsl(${theme.hue} ${theme.id==="gray"?"9":"62"}% 66%)"></i>${theme.name}</button>`).join("")}</div><div class="language-row"><label for="language-select">Sprache der Oberfläche</label><select id="language-select"><option value="auto">Automatisch (Systemsprache)</option><option value="de">Deutsch</option><option value="en">English</option></select></div></section><section class="settings-section"><div class="settings-section-heading"><span class="settings-mark">⇄</span><div><h2>Verbindungen</h2><p>Deine Zugangsdaten bleiben lokal auf diesem Gerät.</p></div></div><div class="settings-item"><div class="settings-item-copy"><strong>CurseForge API-Key</strong><span>Für Suche, Pack-Details und Downloads auf CurseForge.</span></div><div class="settings-control"><input class="text-field" id="settings-curseforge-key" type="password" autocomplete="off" placeholder="API-Key einfügen" value="${esc(localStorage.getItem(keyName)||"")}"><button class="button primary" id="settings-save-key">Speichern</button></div></div><div class="settings-item"><div class="settings-item-copy"><strong>Microsoft-Konto</strong><span id="settings-account-state">Verbindungsstatus wird geladen …</span></div><div class="settings-actions"><button class="button secondary" id="settings-account-action">Konto verbinden</button></div></div><div class="settings-item"><div class="settings-item-copy"><strong>Beim Schließen in die Systemablage</strong><span>Modhaven läuft im Hintergrund weiter. Über das Symbol in der Systemablage öffnest oder beendest du es.</span></div><div class="settings-actions"><label class="tray-option"><input type="checkbox" id="settings-close-tray"> Aktiv</label></div></div><div class="settings-item cosmetics-manager"><div class="settings-item-copy"><strong>Minecraft-Skin und Cape</strong><span>Lade deinen aktuellen Java-Skin und wähle ein Cape aus deinem Konto.</span></div><div class="cosmetics-preview"><canvas id="cosmetics-skin-preview" class="skin-3d" width="300" height="456" aria-label="3D-Vorschau deines Skins" hidden></canvas><span id="cosmetics-skin-empty">Kein Skin geladen</span><div><strong id="cosmetics-skin-name">Minecraft-Profil</strong><small id="cosmetics-cape-name">Cape wird noch nicht geladen</small></div></div><div class="cosmetics-controls"><label class="select-wrap"><span>SKIN-MODELL</span><select id="cosmetics-skin-variant" class="text-field"><option value="classic">Steve (Classic)</option><option value="slim">Alex (Slim)</option></select></label><button class="button secondary" id="cosmetics-change-skin" disabled>Skin-PNG auswählen</button><label class="select-wrap"><span>VERFÜGBARES CAPE</span><select id="cosmetics-cape" class="text-field" disabled><option value="">Kein Cape</option></select></label><div class="settings-actions"><button class="button secondary" id="cosmetics-apply-cape" disabled>Cape anlegen</button><button class="button secondary" id="cosmetics-hide-cape" disabled>Cape ausblenden</button><button class="button quiet" id="cosmetics-refresh" disabled>Aktualisieren</button></div></div><div class="account-test-result" id="cosmetics-result">Melde dich mit deinem Microsoft-Konto an, um Skin und Capes zu verwalten. Eigene Capes können nicht hochgeladen werden.</div><div class="skin-library"><div class="skin-library-head"><strong>Skin-Bibliothek</strong><span>Speichere mehrere Skins und wechsle mit einem Klick.</span><div class="settings-actions"><button class="button secondary" id="skin-lib-add">Skin hinzufügen</button><button class="button secondary" id="skin-lib-save-current" disabled>Aktuellen Skin speichern</button></div></div><div class="skin-grid" id="skin-grid"></div><div class="cape-head"><strong>Capes</strong></div><div class="cape-grid" id="cape-grid"></div></div></div></section><section class="settings-section"><div class="settings-section-heading"><span class="settings-mark">⚙</span><div><h2>Erweiterte Einstellungen</h2><p>Speicherort, Startverhalten und zusätzliche Minecraft-Dateien.</p></div></div><div class="settings-item"><div class="settings-item-copy"><strong>Modhaven-Datenordner</strong><span>Hier liegen deine Instanzen, Mods, Ressourcenpakete, Shader und verwaltete Java-Versionen.</span></div><div class="settings-control"><input class="text-field" id="settings-storage-path" readonly value="Lade Speicherort …"><button class="button secondary" id="settings-change-storage">Ordner ändern …</button></div></div><div class="inline-note">Der Wechsel öffnet einen Systemdialog und verschiebt deine vorhandenen Instanzdaten.</div><details class="launch-settings" open><summary>Globale Startbefehle und Umgebungsvariablen</summary><p class="inline-note">Diese Werte gelten für alle Instanzen. Instanzwerte überschreiben globale Umgebungsvariablen. Befehle werden mit deinen Windows- bzw. Linux/macOS-Benutzerrechten ausgeführt.</p><label class="field-label" for="global-pre-command">Vor dem Spielstart</label><textarea class="text-field launch-command-field" id="global-pre-command" placeholder="Optionaler Befehl"></textarea><label class="field-label" for="global-post-command">Nach dem Spielende</label><textarea class="text-field launch-command-field" id="global-post-command" placeholder="Optionaler Befehl"></textarea><label class="field-label" for="global-java-args">Zusätzliche Java-Argumente</label><input class="text-field" id="global-java-args" placeholder="z. B. -XX:+UseZGC -Dfoo=bar (gilt für alle Instanzen)" autocomplete="off" spellcheck="false"><label class="field-label" for="global-wrapper-command">Wrapper für Minecraft</label><input class="text-field" id="global-wrapper-command" placeholder="z. B. mangohud (Programm und Argumente)"><label class="field-label" for="global-environment">Umgebungsvariablen · eine pro Zeile</label><textarea class="text-field launch-command-field" id="global-environment" placeholder="NAME=Wert"></textarea><span class="field-label">Minecraft-Einstellungen zwischen Instanzen abgleichen</span><div class="sync-grid">${syncCategories.map(([id,label])=>`<label><input type="checkbox" data-sync-category="${id}">${label}</label>`).join("")}</div><div class="inline-note">Gilt nur für Instanzen, bei denen der Abgleich in den Instanz-Einstellungen eingeschaltet ist. Nach dem Spielen merkt sich Modhaven die gewählten Werte, beim nächsten Start einer anderen Instanz werden sie übernommen. Minecraft vor und ab 1.13 speichert Tasten unterschiedlich, deshalb werden die beiden Gruppen getrennt abgeglichen.</div><label class="auto-memory-option"><input id="discord-rpc" type="checkbox"><span><strong>Discord-Status anzeigen</strong><small>Zeigt in Discord „Spielt Instanzname“ mit Minecraft-Version und Spielzeit, solange Minecraft läuft. Discord muss geöffnet sein.</small></span></label><label class="auto-memory-option hide-launcher-option"><input id="hide-launcher-while-playing" type="checkbox"><span><strong>Modhaven während des Spielens ausblenden</strong><small>Das Fenster erscheint automatisch wieder, wenn Minecraft geschlossen wird.</small></span></label><div class="inline-note">Reihenfolge: globaler Vorbefehl → Instanz-Vorbefehl → Spiel → Instanz-Nachbefehl → globaler Nachbefehl. Verfügbare Kontextvariablen: MODHAVEN_INSTANCE_ID, MODHAVEN_INSTANCE_NAME, MODHAVEN_INSTANCE_PATH, MODHAVEN_GAME_VERSION, MODHAVEN_MODLOADER.</div><div class="settings-actions launch-save"><button class="button primary" id="global-launch-save">Startoptionen speichern</button></div></details></section><section class="settings-section" id="java-settings"><div class="settings-section-heading"><span class="settings-mark">J</span><div><h2>Java</h2><p>Modhaven wählt für jede Minecraft-Version automatisch die passende Java-Version. Gib hier den Ordner an, in dem deine Java-Installationen liegen (z. B. der Ordner „java_versions“ der Modrinth-App). Du musst Java dann nicht mehr pro Instanz einstellen.</p></div></div><label class="field-label" for="java-folder">Java-Ordner</label><div class="path-picker"><input class="text-field" id="java-folder" placeholder="${javaFolderExample}"><button class="button secondary" id="java-folder-browse">Wählen …</button><button class="button primary" id="java-folder-save">Speichern</button></div><p class="inline-note" id="java-folder-info">Java wird gesucht …</p></section></div>`;
  try{
    const status=await invoke<AuthStatus>("get_auth_status");accountStatus=status;if(activePage!=="Einstellungen")return;
    const accountState=view.querySelector<HTMLElement>("#settings-account-state");if(accountState)accountState.textContent=status.profile?`Angemeldet als ${status.profile.name}`:status.connected?"Microsoft-Konto gespeichert":"Nicht angemeldet";
    const accountAction=view.querySelector<HTMLButtonElement>("#settings-account-action");if(accountAction)accountAction.textContent=status.connected?"Kontodetails":"Microsoft anmelden";
    for(const selector of ["#cosmetics-change-skin","#cosmetics-cape","#cosmetics-apply-cape","#cosmetics-hide-cape","#cosmetics-refresh"]){const control=view.querySelector<HTMLButtonElement|HTMLSelectElement>(selector);if(control)control.disabled=!status.connected;}
    if(!status.connected){const result=view.querySelector<HTMLElement>("#cosmetics-result");if(result)result.textContent="Melde dich mit deinem Microsoft-Konto an, um Skin und Capes zu verwalten. Eigene Capes können nicht hochgeladen werden.";}
  }catch(e){const target=view.querySelector<HTMLElement>("#settings-account-state");if(target)target.textContent=`Status konnte nicht geladen werden: ${e}`;}
  try{const path=await invoke<string>("get_storage_location");const field=view.querySelector<HTMLInputElement>("#settings-storage-path");if(field)field.value=plain(path);}catch(e){const field=view.querySelector<HTMLInputElement>("#settings-storage-path");if(field)field.value=String(e);}
  try{const settings=await invoke<LaunchSettings>("get_global_launch_settings");if(activePage!="Einstellungen")return;view.querySelector<HTMLTextAreaElement>("#global-pre-command")!.value=settings.preCommand||"";view.querySelector<HTMLTextAreaElement>("#global-post-command")!.value=settings.postCommand||"";view.querySelector<HTMLInputElement>("#global-wrapper-command")!.value=settings.wrapperCommand||"";view.querySelector<HTMLInputElement>("#global-java-args")!.value=settings.javaArgs||"";view.querySelector<HTMLTextAreaElement>("#global-environment")!.value=environmentVariablesToText(settings.environmentVariables);view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.checked=Boolean(settings.hideWindowWhenGameRuns);}catch(e){toast(`Globale Startoptionen konnten nicht geladen werden: ${e}`);}
  if(activePage!=="Einstellungen")return;
  view.querySelector("#settings-save-key")!.addEventListener("click",()=>{const value=view.querySelector<HTMLInputElement>("#settings-curseforge-key")!.value.trim();if(value)localStorage.setItem(keyName,value);else localStorage.removeItem(keyName);toast(value?"CurseForge-Key gespeichert.":"CurseForge-Key entfernt.");});
  {const languageSelect=view.querySelector<HTMLSelectElement>("#language-select");if(languageSelect){languageSelect.value=languageChoice();languageSelect.addEventListener("change",()=>{setLanguageChoice(languageSelect.value);location.reload();});}}
  view.querySelectorAll<HTMLButtonElement>("[data-theme-choice]").forEach(button=>button.addEventListener("click",()=>{applyTheme(button.dataset.themeChoice||"green");view.querySelectorAll("[data-theme-choice]").forEach(other=>other.classList.toggle("chosen",other===button));}));
  void invoke<string[]>("get_options_sync").then(active=>{view.querySelectorAll<HTMLInputElement>("[data-sync-category]").forEach(box=>{box.checked=active.includes(box.dataset.syncCategory||"");});}).catch(()=>{});
  view.querySelectorAll<HTMLInputElement>("[data-sync-category]").forEach(box=>box.addEventListener("change",()=>{const categories=[...view.querySelectorAll<HTMLInputElement>("[data-sync-category]")].filter(item=>item.checked).map(item=>item.dataset.syncCategory||"");void invoke("set_options_sync",{categories}).catch(error=>toast(String(error)));}));
  void invoke<boolean>("get_discord_rpc").then(enabled=>{const box=view.querySelector<HTMLInputElement>("#discord-rpc");if(box)box.checked=enabled;}).catch(()=>{});
  view.querySelector<HTMLInputElement>("#discord-rpc")?.addEventListener("change",event=>{const box=event.currentTarget as HTMLInputElement;void invoke("set_discord_rpc",{enabled:box.checked}).catch(error=>{box.checked=!box.checked;toast(String(error));});});
  view.querySelector("#global-launch-save")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#global-launch-save")!;button.disabled=true;try{const settings:LaunchSettings={preCommand:view.querySelector<HTMLTextAreaElement>("#global-pre-command")!.value,postCommand:view.querySelector<HTMLTextAreaElement>("#global-post-command")!.value,wrapperCommand:view.querySelector<HTMLInputElement>("#global-wrapper-command")!.value,javaArgs:view.querySelector<HTMLInputElement>("#global-java-args")!.value,environmentVariables:parseEnvironmentVariables(view.querySelector<HTMLTextAreaElement>("#global-environment")!.value),hideWindowWhenGameRuns:view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.checked};await invoke("save_global_launch_settings",{settings});toast("Globale Startoptionen gespeichert.");}catch(e){toast(`Konnte nicht speichern: ${e}`);}finally{button.disabled=false;}});
  const javaInfoText=(list:JavaInstallation[])=>list.length?`Gefunden: ${Array.from(new Set(list.map(j=>j.major))).sort((a,b)=>b-a).map(m=>`Java ${m}`).join(", ")}. Modhaven wählt pro Minecraft-Version automatisch die passende.`:"Keine Java-Installation gefunden. Modhaven lädt bei Bedarf die Java-Laufzeit von Mojang herunter.";
  const setJavaInfo=(text:string)=>{const info=view.querySelector<HTMLElement>("#java-folder-info");if(info)info.textContent=text;};
  void (async()=>{try{const folder=await invoke<string>("get_java_folder");const input=view.querySelector<HTMLInputElement>("#java-folder");if(input)input.value=folder;setJavaInfo(javaInfoText(await invoke<JavaInstallation[]>("get_java_installations")));}catch(error){setJavaInfo(`Java konnte nicht gesucht werden: ${error}`);}})();
  view.querySelector("#java-folder-browse")!.addEventListener("click",async()=>{try{const path=await invoke<string|null>("plugin:dialog|open",{options:{directory:true,multiple:false,title:tr("Java-Ordner auswählen")}});if(path)view.querySelector<HTMLInputElement>("#java-folder")!.value=path;}catch(error){toast(String(error));}});
  view.querySelector("#java-folder-save")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#java-folder-save")!;button.disabled=true;try{const folder=view.querySelector<HTMLInputElement>("#java-folder")!.value.trim();setJavaInfo(javaInfoText(await invoke<JavaInstallation[]>("set_java_folder",{folder})));toast(folder?"Java-Ordner gespeichert.":"Java-Ordner entfernt.");}catch(error){toast(String(error));}finally{button.disabled=false;}});
  {
    const trayBox=view.querySelector<HTMLInputElement>("#settings-close-tray");
    if(trayBox){trayBox.checked=closeToTray();trayBox.addEventListener("change",()=>{localStorage.setItem("modhaven-close-to-tray",trayBox.checked?"1":"0");void invoke("set_close_to_tray",{enabled:trayBox.checked}).catch(()=>{});});}
  }
  view.querySelector("#settings-account-action")!.addEventListener("click",()=>{if(accountStatus?.connected&&!accountStatus.profile)view.querySelector<HTMLButtonElement>("#settings-test-auth")!.click();else void openMicrosoftDialog();});
  let cosmeticCapes:MinecraftCape[]=[];const skinViewer=createSkinViewer(view.querySelector<HTMLCanvasElement>("#cosmetics-skin-preview")!);
  let currentSkin:{url:string;variant:string}|null=null;
  const renderCapeGrid=(capes:MinecraftCape[],activeId:string)=>{
    const grid=view.querySelector<HTMLElement>("#cape-grid");if(!grid)return;
    grid.innerHTML=`<button class="cape-card${activeId?"":" active"}" data-cape-choice=""><span class="cape-none">∅</span><small>Kein Cape</small></button>`+capes.map(c=>`<button class="cape-card${c.id===activeId?" active":""}" data-cape-choice="${esc(c.id)}"><canvas width="60" height="96"></canvas><small>${esc(c.alias||"Cape")}</small>${c.id===activeId?"<em class=\"cape-badge\">Aktiv</em>":""}</button>`).join("");
    grid.querySelectorAll<HTMLButtonElement>("[data-cape-choice]").forEach((button,index)=>{
      const cape=capes[index-1];const canvas=button.querySelector("canvas");
      if(cape&&canvas)drawCapeThumb(canvas,cape.url);
      button.addEventListener("click",async()=>{
        const id=button.dataset.capeChoice||"";
        const select=view.querySelector<HTMLSelectElement>("#cosmetics-cape")!;select.value=id;select.dispatchEvent(new Event("change"));
        if(!accountStatus?.connected)return;
        try{
          if(id){await invoke("select_minecraft_cape",{capeId:id});toast("Cape wurde angelegt.");}
          else{await invoke("hide_minecraft_cape");toast("Cape wurde ausgeblendet.");}
          await loadCosmetics();
        }catch(error){toast(id?`Cape konnte nicht angelegt werden: ${error}`:`Cape konnte nicht ausgeblendet werden: ${error}`);}
      });
    });
  };
  const loadCosmetics=async()=>{const result=view.querySelector<HTMLElement>("#cosmetics-result")!;const button=view.querySelector<HTMLButtonElement>("#cosmetics-refresh")!;button.disabled=true;button.textContent="Lade …";result.classList.remove("success","error");result.textContent="Minecraft-Profil wird geladen …";try{const data=await invoke<MinecraftCosmetics>("get_minecraft_cosmetics");const activeSkin=data.skins.find(item=>item.state.toLowerCase()==="active")||data.skins[0];const preview=view.querySelector<HTMLCanvasElement>("#cosmetics-skin-preview")!;const empty=view.querySelector<HTMLElement>("#cosmetics-skin-empty")!;const skinName=view.querySelector<HTMLElement>("#cosmetics-skin-name")!;const capeName=view.querySelector<HTMLElement>("#cosmetics-cape-name")!;const capeSelect=view.querySelector<HTMLSelectElement>("#cosmetics-cape")!;if(activeSkin?.url){currentSkin={url:activeSkin.url,variant:activeSkin.variant.toLowerCase()==="slim"?"slim":"classic"};const saveCurrent=view.querySelector<HTMLButtonElement>("#skin-lib-save-current");if(saveCurrent)saveCurrent.disabled=false;preview.hidden=false;skinViewer.setSkin(activeSkin.url,activeSkin.variant.toLowerCase()==="slim");empty.hidden=true;view.querySelector<HTMLSelectElement>("#cosmetics-skin-variant")!.value=activeSkin.variant.toLowerCase()==="slim"?"slim":"classic";skinName.textContent=`Skin aktiv · ${activeSkin.variant.toLowerCase()==="slim"?"Alex":"Steve"}`;}else{preview.hidden=true;empty.hidden=false;skinName.textContent="Kein aktiver Skin gefunden";}cosmeticCapes=data.capes;const activeCape=data.capes.find(item=>item.state.toLowerCase()==="active");renderCapeGrid(data.capes,activeCape?.id||"");skinViewer.setCape(activeCape?.url||"");capeSelect.innerHTML=`<option value="">Kein Cape</option>${data.capes.map(cape=>`<option value="${esc(cape.id)}">${esc(cape.alias||"Minecraft-Cape")}</option>`).join("")}`;capeSelect.value=activeCape?.id||"";capeName.textContent=activeCape?`Aktiv: ${activeCape.alias||"Cape"}`:data.capes.length?"Kein Cape aktiv":"Keine freischaltbaren Capes auf diesem Konto";capeSelect.disabled=!data.capes.length;view.querySelector<HTMLButtonElement>("#cosmetics-apply-cape")!.disabled=!data.capes.length;view.querySelector<HTMLButtonElement>("#cosmetics-hide-cape")!.disabled=!activeCape;result.textContent="Profil geladen. Skins und Capes werden für dein Minecraft-Konto gespeichert.";result.classList.add("success");}catch(error){result.textContent=String(error);result.classList.add("error");}finally{button.disabled=false;button.textContent="Aktualisieren";}};
  view.querySelector("#cosmetics-refresh")!.addEventListener("click",()=>void loadCosmetics());
  view.querySelector<HTMLSelectElement>("#cosmetics-cape")!.addEventListener("change",event=>{const id=(event.target as HTMLSelectElement).value;skinViewer.setCape(cosmeticCapes.find(cape=>cape.id===id)?.url||"");});
  view.querySelector<HTMLSelectElement>("#cosmetics-skin-variant")!.addEventListener("change",event=>skinViewer.setSlim((event.target as HTMLSelectElement).value==="slim"));
  view.querySelector("#cosmetics-change-skin")!.addEventListener("click",async()=>{try{const skinPath=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Minecraft-Skin auswählen"),filters:[{name:tr("Minecraft-Skin (PNG)"),extensions:["png"]}]}});if(!skinPath)return;const button=view.querySelector<HTMLButtonElement>("#cosmetics-change-skin")!;button.disabled=true;button.textContent="Lade hoch …";await invoke("upload_minecraft_skin",{skinPath,variant:view.querySelector<HTMLSelectElement>("#cosmetics-skin-variant")!.value});toast("Minecraft-Skin wurde aktualisiert.");await loadCosmetics();}catch(error){toast(`Skin konnte nicht geändert werden: ${error}`);}finally{const button=view.querySelector<HTMLButtonElement>("#cosmetics-change-skin");if(button){button.disabled=!accountStatus?.connected;button.textContent="Skin-PNG auswählen";}}});
  view.querySelector("#cosmetics-apply-cape")!.addEventListener("click",async()=>{const capeId=view.querySelector<HTMLSelectElement>("#cosmetics-cape")!.value;if(!capeId){toast("Wähle zuerst ein Cape aus.");return;}const button=view.querySelector<HTMLButtonElement>("#cosmetics-apply-cape")!;button.disabled=true;button.textContent="Speichere …";try{await invoke("select_minecraft_cape",{capeId});toast("Cape wurde angelegt.");await loadCosmetics();}catch(error){toast(`Cape konnte nicht angelegt werden: ${error}`);}finally{button.disabled=false;button.textContent="Cape anlegen";}});
  view.querySelector("#cosmetics-hide-cape")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#cosmetics-hide-cape")!;button.disabled=true;try{await invoke("hide_minecraft_cape");toast("Cape wurde ausgeblendet.");await loadCosmetics();}catch(error){toast(`Cape konnte nicht ausgeblendet werden: ${error}`);}finally{button.disabled=false;}});
  const renderSkinLibrary=async()=>{
    const grid=view.querySelector<HTMLElement>("#skin-grid");if(!grid)return;
    let library:SkinLibraryItem[]=[];
    try{library=await invoke<SkinLibraryItem[]>("skin_library_list");}catch{library=[];}
    grid.innerHTML=library.length?library.map(item=>`<div class="skin-card"><canvas width="132" height="200" data-skin-thumb="${esc(item.id)}" aria-label="3D-Vorschau deines Skins"></canvas><div class="skin-card-name"><strong>${esc(item.name)}</strong><small>${item.variant==="slim"?"Alex":"Steve"}</small></div><div class="skin-card-actions"><button class="button secondary" data-skin-apply="${esc(item.id)}"${accountStatus?.connected?"":" disabled"}>Anlegen</button><button class="button quiet" data-skin-delete="${esc(item.id)}">Löschen</button></div></div>`).join(""):`<div class="skin-empty">Noch keine Skins gespeichert.</div>`;
    const thumbs=new Map<string,SkinViewer>();
    library.forEach(item=>{const canvas=grid.querySelector<HTMLCanvasElement>(`[data-skin-thumb="${CSS.escape(item.id)}"]`);if(!canvas)return;const thumb=createSkinViewer(canvas,{still:true,yaw:-0.55});thumb.setSkin(item.dataUrl,item.variant==="slim");thumbs.set(item.id,thumb);});
    grid.querySelectorAll<HTMLButtonElement>("[data-skin-apply]").forEach(button=>button.addEventListener("click",async()=>{
      button.disabled=true;
      try{await invoke("skin_library_apply",{id:button.dataset.skinApply});toast("Minecraft-Skin wurde aktualisiert.");await loadCosmetics();}
      catch(error){toast(`Skin konnte nicht geändert werden: ${error}`);}
      finally{button.disabled=!accountStatus?.connected;}
    }));
    grid.querySelectorAll<HTMLButtonElement>("[data-skin-delete]").forEach(button=>button.addEventListener("click",async()=>{
      const item=library.find(entry=>entry.id===button.dataset.skinDelete);
      if(!item||!confirm(tr(`Skin „${item.name}“ aus der Bibliothek löschen?`)))return;
      try{await invoke("skin_library_delete",{id:item.id});toast("Skin gelöscht.");await renderSkinLibrary();}
      catch(error){toast(`Skin-Bibliothek konnte nicht geändert werden: ${error}`);}
    }));
  };
  view.querySelector("#skin-lib-add")!.addEventListener("click",async()=>{
    try{
      const skinPath=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Minecraft-Skin auswählen"),filters:[{name:tr("Minecraft-Skin (PNG)"),extensions:["png"]}]}});
      if(!skinPath)return;
      const added=await invoke<SkinLibraryItem>("skin_library_add",{path:skinPath,name:"",variant:view.querySelector<HTMLSelectElement>("#cosmetics-skin-variant")!.value});
      const slim=await detectSlim(added.dataUrl);
      if(slim!==null&&(slim?"slim":"classic")!==added.variant)await invoke("skin_library_set_variant",{id:added.id,variant:slim?"slim":"classic"});
      toast("Skin wurde zur Bibliothek hinzugefügt.");await renderSkinLibrary();
    }catch(error){toast(`Skin konnte nicht hinzugefügt werden: ${error}`);}
  });
  view.querySelector("#skin-lib-save-current")!.addEventListener("click",async()=>{
    const skin=currentSkin;if(!skin)return;
    try{await invoke("skin_library_add_current",{url:skin.url,name:"",variant:skin.variant});toast("Aktueller Skin wurde gespeichert.");await renderSkinLibrary();}
    catch(error){toast(`Skin konnte nicht hinzugefügt werden: ${error}`);}
  });
  void renderSkinLibrary();
  if(accountStatus?.connected)void loadCosmetics();
  view.querySelector("#settings-change-storage")!.addEventListener("click",()=>void openStorageDialog());
}

function discoveryMarkup() {
  return `<div class="page-heading"><div><div class="eyebrow">DEIN NÄCHSTES ABENTEUER</div><h1>Finde dein neues<br><span>Modpack.</span></h1><p>Entdecke Community-Modpacks von CurseForge und Modrinth an einem Ort.</p></div><div class="heading-art"><span class="orbit orbit-a"></span><span class="orbit orbit-b"></span><span class="cube">✳</span><div class="art-caption">WELTEN ZUM ENTDECKEN</div></div></div>
    <form class="search-panel" id="search-form"><div class="search-main"><span class="search-icon">⌕</span><input id="query" placeholder="Modpacks suchen … z. B. Skyblock, RPG, Create" autocomplete="off"><button class="button primary search-button">Suchen <span>↵</span></button></div>
    <div class="filter-row"><label class="select-wrap"><span>MINECRAFT-VERSION</span><select id="version"><option value="">Alle Versionen</option>${searchVersions.map(v => `<option>${v}</option>`).join("")}</select></label><label class="select-wrap"><span>MODLOADER</span><select id="loader"><option value="">Alle Loader</option><option value="forge">Forge</option><option value="fabric">Fabric</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></select></label><div class="source-hints"><span><i class="source-dot green"></i> Modrinth</span><span><i class="source-dot orange"></i> CurseForge</span></div></div></form>
    <div class="results-heading"><div><h2 id="results-title">Aktuell beliebte Modpacks</h2><span class="result-count" id="result-count"></span></div><label class="sort-label">Sortieren nach <select id="sort"><option value="relevance">Relevanz</option><option value="downloads">Downloads</option><option value="name">Name</option></select></label></div>
    <div class="pack-grid" id="pack-grid"></div>`;
}

function card(p: Pack) {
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

function renderCards(list: Pack[], empty: string) {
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

function render() {
  document.querySelector("#crumb")!.textContent = activePage;
  document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach(item => item.classList.toggle("active", item.dataset.page === (activePage === "Favoriten" || activePage === "Vergleich" ? "Entdecken" : activePage)));
  if(activePage==="Einstellungen"){renderSettingsPage();return;}
  if(activePage==="Log"){void renderLogPage();return;}
  if (activePage === "Entdecken") {
    view.innerHTML = discoveryMarkup();
    document.querySelector<HTMLFormElement>("#search-form")!.addEventListener("submit", e => { e.preventDefault(); search(); });
    document.querySelector("#sort")!.addEventListener("change", sortResults);
    document.querySelector(".results-heading")?.insertAdjacentHTML("beforebegin", `<div class="library-links"><button class="button secondary" data-open-page="Favoriten">♡ Favoriten (${favorites().length})</button><button class="button secondary" data-open-page="Vergleich">⇄ Vergleich (${compare().length})</button></div>`);
    document.querySelectorAll<HTMLButtonElement>("[data-open-page]").forEach(b => b.addEventListener("click", () => { activePage = b.dataset.openPage as Page; render(); }));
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
      instanceViewMode = b.dataset.viewMode as InstanceView;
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
  document.querySelector("#back-discover")!.addEventListener("click", () => { activePage = "Entdecken"; render(); });
  const ids = activePage === "Favoriten" ? favorites() : compare();
  const selected = ids.map(id => packs.concat(stored<Pack[]>("modhaven.savedPacks", [])).find(p => key(p) === id)).filter((p): p is Pack => Boolean(p));
  if (activePage === "Vergleich" && selected.length > 0) {
    document.querySelector<HTMLElement>("#pack-grid")!.innerHTML = `<div class="comparison-table"><div class="compare-row compare-head"><span>Modpack</span>${selected.map(p => `<strong>${esc(p.title)}</strong>`).join("")}</div><div class="compare-row"><span>Quelle</span>${selected.map(p => `<b>${esc(p.source)}</b>`).join("")}</div><div class="compare-row"><span>Minecraft-Version</span>${selected.map(p => `<b>${esc(p.version || "–")}</b>`).join("")}</div><div class="compare-row"><span>Loader</span>${selected.map(p => `<b>${esc(p.loader || "–")}</b>`).join("")}</div><div class="compare-row"><span>Downloads</span>${selected.map(p => `<b>${fmt(p.downloads)}</b>`).join("")}</div></div>`;
  } else renderCards(selected, activePage === "Vergleich" ? "Füge bis zu drei Packs zum Vergleich hinzu" : "Noch keine Favoriten gespeichert");
}

const instanceSizes:Record<string,{bytes:number;at:number}>={};
function showInstanceSize(id:string){
  const element=document.querySelector<HTMLElement>(`[data-instance-size="${CSS.escape(id)}"]`);
  const size=instanceSizes[id];
  if(element&&size)element.textContent=`▤ Größe: ${fmtBytes(size.bytes)}`;
}
function fillBlockedModButtons(){
  for(const instance of instances()){
    void invoke<BlockedMod[]>("get_blocked_mods",{instanceId:instance.id}).then(items=>{
      const missing=items.filter(item=>!item.present).length;
      const button=document.querySelector<HTMLButtonElement>(`[data-instance-blocked="${CSS.escape(instance.id)}"]`);
      if(button&&missing>0){button.hidden=false;button.textContent=`Fehlende Mods (${missing})`;}
    }).catch(()=>{});
  }
}
document.addEventListener("click",event=>{
  const id=(event.target as HTMLElement).closest<HTMLElement>("[data-instance-blocked]")?.dataset.instanceBlocked;
  if(!id)return;
  const instance=instances().find(item=>item.id===id);
  if(instance)void openBlockedModsDialog(instance);
});
const iconTried=new Set<string>();
function fillPackIcons(){
  for(const instance of instances()){
    if(instance.icon||!instance.projectId||iconTried.has(instance.id))continue;
    iconTried.add(instance.id);
    void invoke<Instance|null>("fetch_pack_icon",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""}).then(info=>{
      if(info&&info.icon){save(instanceName,instances().map(item=>item.id===instance.id?{...item,icon:info.icon}:item));if(activePage==="Meine Instanzen")renderInstances();}
    }).catch(()=>{});
  }
}
const identifyTried=new Set<string>();
let identifyQueue:Promise<unknown>=Promise.resolve();
let sizeQueue:Promise<unknown>=Promise.resolve();
let identifyTimer=0;
const identifiedKey="modhaven.identified";
function markIdentified(id:string){const stamps=stored<Record<string,number>>(identifiedKey,{} as Record<string,number>);stamps[id]=Date.now();save(identifiedKey,stamps);}
function scheduleIdentify(){if(identifyTimer)return;identifyTimer=window.setTimeout(()=>{identifyTimer=0;identifyAllMods();},8000);}
function identifyAllMods(){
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
function fillInstanceSizes(){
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
function confirmDeleteInstance(instance:Instance){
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
function renderInstances() {
  const grid = document.querySelector<HTMLElement>("#pack-grid")!;
  const list = instances();
  if (!list.length) {
    grid.innerHTML = `<div class="empty-state"><div class="empty-mark">✳</div><strong>Deine erste Modpack-Instanz erstellen</strong><span>Wähle Minecraft-Version und Loader, und füge anschließend Mods hinzu.</span><div class="empty-actions"><button class="button primary" id="empty-new-instance">＋ Eigenes Modpack erstellen</button><button class="button secondary" id="empty-import-instance">Instanz importieren</button><button class="button secondary" id="empty-import-launcher">Aus Launcher importieren</button></div></div>`;
    grid.querySelector("#empty-new-instance")!.addEventListener("click", createInstanceDialog);
    grid.querySelector("#empty-import-instance")!.addEventListener("click", importInstance);
    grid.querySelector("#empty-import-launcher")!.addEventListener("click", importFromLauncherDialog);
    return;
  }
  let lastGroup = "";
  grid.innerHTML = `<div class="instances-list mode-${instanceViewMode}">${instanceViewMode === "table" ? `<div class="instance-table-head"><span></span><span></span><span>Name</span><span>Details</span><span>Spielzeit</span><span>Größe</span><span></span></div>` : ""}${groupedList(list).map(i => {
    const group = groupOf(i.id);
    const heading = group && group !== lastGroup ? `<h3 class="instance-group-title" data-group-title="${esc(group)}">${esc(group)}</h3>` : "";
    lastGroup = group;
    const update=packUpdateStates[i.id];
    const updateText=update?.status==="loading"?"Prüfe Modpack-Version …":update?.status==="current"?"Modpack ist aktuell.":update?.status==="available"?`Neue Pack-Version: ${esc(update.update?.latestLabel||"")}${update.update?.gameVersion?` · MC ${esc(update.update.gameVersion)}`:""}${update.update?.loader?` · ${esc(update.update.loader)}`:""}`:update?.status==="untracked"?"Update-Prüfung für diese ältere Instanz nicht verfügbar.":update?.status==="error"?`Update-Prüfung fehlgeschlagen: ${esc(update.error||"")}`:"";
    return `${heading}<article class="instance-card" data-card-id="${esc(i.id)}"><div class="instance-handle" data-drag-id="${esc(i.id)}" title="Ziehen zum Verschieben">⋮⋮</div><button class="instance-art instance-art-edit" data-instance-icon="${esc(i.id)}" title="Icon ändern">${i.icon ? `<img src="${esc(i.icon)}" alt="">` : "✳"}</button><div class="instance-info"><h3><button class="instance-name-edit" data-instance-rename="${esc(i.id)}" title="Instanz umbenennen">${esc(i.name)}</button></h3><div class="instance-tags"><span>${esc(i.version)}</span><span>${esc(i.loader)}${i.loaderVersion ? ` ${esc(i.loaderVersion)}` : ""}</span><span>${i.mods.filter(m => !m.kind || m.kind === "mod").length} Mods</span><span>${i.mods.filter(m => m.kind === "resourcepack").length} Packs</span><span>${i.mods.filter(m => m.kind === "shader").length} Shader</span></div><div class="instance-playtime">◷ Spielzeit: ${fmtPlaytime(i.playTimeSeconds||0)}</div><div class="instance-size" data-instance-size="${esc(i.id)}">▤ Größe wird berechnet …</div>${updateText?`<div class="instance-update ${update?.status===`error`?`error`:update?.status===`available`?`available`:``}">${updateText}</div>`:""}<div class="instance-path">${esc(plain(i.path))}</div><div class="launch-status" data-launch-status="${esc(i.id)}" hidden></div></div><div class="instance-actions"><button class="button secondary" data-instance-mods="${esc(i.id)}">Inhalte</button><button class="button secondary" data-instance-settings="${esc(i.id)}">Einstellungen</button><button class="button secondary" data-instance-blocked="${esc(i.id)}" title="Gesperrte CurseForge-Mods manuell herunterladen" hidden>Fehlende Mods</button><button class="button primary" data-instance-launch="${esc(i.id)}">▶ Spielen</button></div></article>`;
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
  Object.keys(launchStates).forEach(applyLaunchState);
  fillInstanceSizes();
  grid.querySelectorAll<HTMLElement>("[data-drag-id]").forEach(handle=>{handle.addEventListener("mousedown",event=>event.preventDefault());handle.addEventListener("pointerdown",event=>startInstanceDrag(event as PointerEvent,handle.dataset.dragId||""));});
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-rename]").forEach(button => button.addEventListener("click", () => { const i=list.find(x=>x.id===button.dataset.instanceRename); if(i) renameInstance(i); }));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-icon]").forEach(button => button.addEventListener("click", () => { const i=list.find(x=>x.id===button.dataset.instanceIcon); if(i) changeInstanceIcon(i); }));
}

function linkPackDialog(instance:Instance){
  type LinkRelease={id:string;label:string;gameVersion:string;loader:string};
  let results:Pack[]=[];let chosen:Pack|null=null;let releases:LinkRelease[]=[];
  showModal(`<div class="modal-head"><span class="modal-symbol">⛓</span><button class="icon-button" id="modal-close">×</button></div><h2>Pack verknüpfen</h2><p>Wähle das Modpack auf Modrinth oder CurseForge, aus dem „${esc(instance.name)}“ stammt, und die installierte Version. Danach kann Modhaven nach Updates suchen.</p><form class="link-search" id="link-search-form"><input class="text-field" id="link-query" value="${esc(instance.name)}" placeholder="Modpack suchen …"><button class="button primary" type="submit">Suchen</button></form><div class="link-results" id="link-results"></div><div id="link-version-box" hidden><label class="field-label" for="link-version">Installierte Version</label><select class="text-field" id="link-version"></select></div><div class="modal-actions"><button class="button secondary" id="link-cancel" type="button">Abbrechen</button><button class="button primary" id="link-confirm" type="button" disabled>Verknüpfen</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#link-cancel")!.addEventListener("click",closeModal);
  const box=modalHost.querySelector<HTMLElement>("#link-results")!;
  const confirm=modalHost.querySelector<HTMLButtonElement>("#link-confirm")!;
  const versionBox=modalHost.querySelector<HTMLElement>("#link-version-box")!;
  const versionSelect=modalHost.querySelector<HTMLSelectElement>("#link-version")!;
  const runSearch=async()=>{
    const query=modalHost.querySelector<HTMLInputElement>("#link-query")!.value.trim();
    box.textContent="Modpacks werden gesucht …";chosen=null;confirm.disabled=true;versionBox.hidden=true;
    try{
      results=(await invoke<Pack[]>("search_packs",{query,version:"",loader:"",curseforgeKey:localStorage.getItem(keyName)||""})).slice(0,12);
      box.innerHTML=results.length?results.map((p,index)=>`<button type="button" class="link-result" data-link-pick="${index}">${p.icon?`<img src="${esc(p.icon)}" alt="">`:""}<span><strong>${esc(p.title)}</strong><small>${esc(p.source)} · ${esc(p.version)} ${esc(p.loader)}</small></span></button>`).join(""):"Keine Modpacks gefunden";
      box.querySelectorAll<HTMLButtonElement>("[data-link-pick]").forEach(button=>button.addEventListener("click",async()=>{
        const pack=results[Number(button.dataset.linkPick)];if(!pack)return;
        chosen=pack;confirm.disabled=true;
        box.querySelectorAll(".link-result").forEach(other=>other.classList.toggle("chosen",other===button));
        versionBox.hidden=false;versionSelect.innerHTML="<option>Lade …</option>";
        try{
          releases=await invoke<LinkRelease[]>("get_pack_versions",{pack,curseforgeKey:localStorage.getItem(keyName)||""});
          if(chosen!==pack)return;
          versionSelect.innerHTML=releases.map((r,i)=>`<option value="${i}">${esc(r.label)}${r.gameVersion?` · MC ${esc(r.gameVersion)}`:""}</option>`).join("");
          const preferred=releases.findIndex(r=>r.gameVersion===instance.version);
          if(preferred>=0)versionSelect.value=String(preferred);
          confirm.disabled=!releases.length;
        }catch(error){versionBox.hidden=true;toast(`Versionen konnten nicht geladen werden.`);}
      }));
    }catch(error){box.textContent=`Suche fehlgeschlagen: ${error}`;}
  };
  modalHost.querySelector("#link-search-form")!.addEventListener("submit",event=>{event.preventDefault();void runSearch();});
  confirm.addEventListener("click",async()=>{
    const release=releases[Number(versionSelect.value)];if(!chosen||!release)return;
    confirm.disabled=true;
    try{
      const updated=await invoke<Instance>("link_instance_pack",{instanceId:instance.id,source:chosen.source,projectId:chosen.id,versionId:release.id,versionLabel:release.label});
      save(instanceName,instances().map(item=>item.id===updated.id?{...item,packSource:updated.packSource,projectId:updated.projectId,packVersionId:updated.packVersionId,packVersionLabel:updated.packVersionLabel}:item));
      closeModal();toast("Pack wurde verknüpft.");
      packUpdateStates[instance.id]={status:"loading"};renderInstances();
      try{const update=await invoke<PackUpdate|null>("check_pack_update",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""});packUpdateStates[instance.id]=update?{status:"available",update}:{status:"current"};}
      catch(error){packUpdateStates[instance.id]={status:"error",error:String(error)};}
      renderInstances();
    }catch(error){confirm.disabled=false;toast(`Verknüpfung fehlgeschlagen: ${error}`);}
  });
  void runSearch();
}

async function checkPackUpdates() {
  const candidates=instances().filter(i=>["Modrinth","CurseForge"].includes(i.packSource||i.source));
  if(!candidates.length){toast("Es gibt keine installierten Modpacks mit Update-Prüfung.");return;}
  for(const instance of candidates)packUpdateStates[instance.id]=instance.projectId?{status:"loading"}:{status:"untracked"};
  renderInstances();
  await Promise.all(candidates.filter(i=>i.projectId).map(async instance=>{
    try{
      const update=await invoke<PackUpdate|null>("check_pack_update",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""});
      packUpdateStates[instance.id]=update?{status:"available",update}:{status:"current"};
    }catch(error){packUpdateStates[instance.id]={status:"error",error:String(error)};}
  }));
  renderInstances();
  const updates=candidates.filter(i=>packUpdateStates[i.id]?.status==="available").length;
  toast(updates?`${updates} Modpack-Update(s) gefunden. Es wurde nichts automatisch geändert.`:"Update-Prüfung abgeschlossen. Es wurde nichts automatisch geändert.");
}

async function exportInstance(instance:Instance){
  showModal(`<div class="modal-head"><span class="modal-symbol">⇧</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz exportieren</h2><p>Wähle ein Format, das zu deinem Ziel passt. Die Moddateien werden mit exportiert, damit die Instanz auch ohne Kontozugang zu den ursprünglichen Quellen nutzbar bleibt.</p><label class="field-label" for="instance-export-format">Exportformat</label><select class="text-field" id="instance-export-format"><option value="modhaven">Modhaven-Archiv (.zip)</option><option value="curseforge">CurseForge-Format (.zip)</option><option value="modrinth">Modrinth-Format (.mrpack)</option></select><div class="modal-actions"><button class="button quiet" id="export-cancel">Abbrechen</button><button class="button primary" id="export-confirm">Weiter …</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);modalHost.querySelector("#export-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector("#export-confirm")!.addEventListener("click",async()=>{
    const format=modalHost.querySelector<HTMLSelectElement>("#instance-export-format")!.value;closeModal();
    const extension=format==="modrinth"?"mrpack":"zip";const label=format==="modhaven"?"Modhaven-Instanz":format==="curseforge"?"CurseForge-Modpack":"Modrinth-Modpack";
    try{const destination=await invoke<string|null>("plugin:dialog|save",{options:{title:tr("Instanz exportieren"),defaultPath:`${instance.name}.${format==="modhaven"?"modhaven.":""}${extension}`,filters:[{name:tr(label),extensions:[extension]}]}});if(!destination)return;if(format==="modhaven")await invoke("export_instance_archive",{instanceId:instance.id,destination});else await invoke("export_instance_pack",{instanceId:instance.id,destination,format});toast(`„${instance.name}“ wurde exportiert.`);}
    catch(error){toast(`Instanz konnte nicht exportiert werden: ${error}`);}
  });
}

type ImportCandidate={path:string;name:string;launcher:string;version:string;loader:string;loaderVersion:string;modCount:number;guessed:boolean};
let minecraftVersionsCache:string[]|null=null;
function packProgressMarkup(){
  return `<div class="pack-progress" id="pack-progress"><p class="inline-note" id="pack-progress-text">Starte …</p><div class="launch-bar"><i id="pack-progress-bar" class="indeterminate" style="width:35%"></i></div></div>`;
}
function renderPackProgress(progress:PackProgress){
  const text=modalHost.querySelector<HTMLElement>("#pack-progress-text");
  const bar=modalHost.querySelector<HTMLElement>("#pack-progress-bar");
  if(!text||!bar)return;
  let message="Starte …";
  if(progress.stage==="link")message="Download-Link wird gesucht …";
  else if(progress.stage==="archive")message=progress.total>0?`Pack-Archiv wird heruntergeladen … ${fmtBytes(progress.current)} von ${fmtBytes(progress.total)}`:`Pack-Archiv wird heruntergeladen … ${fmtBytes(progress.current)}`;
  else if(progress.stage==="extract")message="Pack wird entpackt …";
  else if(progress.stage==="mods")message=progress.total>0?`Mods werden heruntergeladen … ${progress.current} / ${progress.total}${progress.message?` – ${progress.message}`:""}`:"Mods werden heruntergeladen …";
  text.textContent=message;
  const known=progress.stage==="mods"||progress.stage==="archive"?progress.total>0:false;
  if(known){
    const percent=Math.min(100,Math.round(progress.current*100/progress.total));
    bar.classList.remove("indeterminate");bar.style.width=`${percent}%`;
  }else{
    bar.classList.add("indeterminate");bar.style.width="35%";
  }
}
async function runBulkImport(chosen:ImportCandidate[]){
  showModal(`<div class="modal-head"><span class="modal-symbol">⇪</span></div><h2>Instanzen werden importiert …</h2><p class="inline-note" id="bulk-title">Starte …</p><div class="pack-progress"><p class="inline-note" id="bulk-text"></p><div class="launch-bar"><i id="bulk-bar" style="width:0%"></i></div></div>`);
  const done:string[]=[];const failed:string[]=[];
  for(let index=0;index<chosen.length;index++){
    const c=chosen[index];
    const title=modalHost.querySelector<HTMLElement>("#bulk-title");
    if(title)title.textContent=`Instanz ${index+1} von ${chosen.length}: ${c.name}`;
    importProgress=({copied,total})=>{
      const percent=total>0?Math.min(100,Math.round(copied*100/total)):100;
      const text=modalHost.querySelector<HTMLElement>("#bulk-text");const bar=modalHost.querySelector<HTMLElement>("#bulk-bar");
      if(text)text.textContent=`Kopiere … ${percent} % (${fmtBytes(copied)} von ${fmtBytes(total)})`;
      if(bar)bar.style.width=`${percent}%`;
    };
    try{
      const loader=c.loader||"vanilla";
      let loaderVersion=c.loaderVersion;
      if(loader!=="vanilla"&&!loaderVersion){
        const releases=await invoke<{version:string;recommended:boolean}[]>("get_loader_versions",{minecraftVersion:c.version,loader});
        loaderVersion=(releases.find(r=>r.recommended)||releases[0])?.version||"";
      }
      let imported:Instance|null=null;let lastError:unknown=null;
      for(let attempt=1;attempt<=5&&!imported;attempt++){
        const name=attempt===1?c.name:`${c.name} (${attempt})`;
        try{imported=await invoke<Instance>("import_instance_folder",{sourcePath:c.path,launcher:c.launcher,name,version:c.version,loader,loaderVersion});}
        catch(error){lastError=error;if(!String(error).includes("bereits einen Instanzordner"))break;}
      }
      if(!imported)throw lastError;
      save(instanceName,[...instances(),imported]);prepareInstance(imported);
      done.push(c.name);
    }catch(error){failed.push(`${c.name}: ${error}`);}
  }
  importProgress=null;packUpdateStates={};closeModal();render();
  toast(failed.length?`${done.length} importiert, ${failed.length} fehlgeschlagen: ${failed[0]}`:`${done.length} Instanzen wurden importiert.`);
}
async function importFromLauncherDialog(){
  showModal(`<div class="modal-head"><span class="modal-symbol">⇪</span><button class="icon-button" id="modal-close">×</button></div><h2>Aus anderem Launcher importieren</h2><p>Modhaven kopiert den Instanzordner (Mods, Konfiguration, Welten) in eine neue Instanz. Das Original bleibt unverändert.</p><div class="import-list" id="import-list"><p class="inline-note">Suche nach Instanzen …</p></div><div class="modal-actions split"><button class="button secondary" id="import-browse">Ordner auswählen …</button><button class="button secondary" id="import-icons" title="Lädt fehlende Icons für bereits importierte Instanzen nach">Icons nachladen</button><button class="button quiet" id="import-all">Alle wählen</button><button class="button quiet" id="import-cancel">Abbrechen</button><button class="button primary" id="import-selected" disabled>Ausgewählte importieren</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#import-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector("#import-selected")!.addEventListener("click",()=>{
    const chosen=selectedItems().map(i=>currentItems[i]).filter(Boolean);
    if(chosen.length===1)importCandidateForm(chosen[0]);else if(chosen.length>1)void runBulkImport(chosen);
  });
  modalHost.querySelector("#import-all")!.addEventListener("click",()=>{
    modalHost.querySelectorAll<HTMLInputElement>("[data-import-check]:not(:disabled)").forEach(box=>{box.checked=true;});
    updateSelection();
  });
  modalHost.querySelector<HTMLButtonElement>("#import-icons")!.addEventListener("click",async event=>{
    const button=event.currentTarget as HTMLButtonElement;button.disabled=true;
    try{
      const updated=await invoke<Instance[]>("restore_import_icons",{searchPath:lastSearch});
      if(updated.length){save(instanceName,instances().map(i=>updated.find(u=>u.id===i.id)||i));render();}
      toast(updated.length?`${updated.length} Icons wurden übernommen.`:"Keine fehlenden Icons gefunden.");
    }catch(error){toast(`Icons konnten nicht geladen werden: ${error}`);}
    finally{button.disabled=false;}
  });
  let lastSearch="";
  let currentItems:ImportCandidate[]=[];
  const selectedItems=():number[]=>Array.from(modalHost.querySelectorAll<HTMLInputElement>("[data-import-check]:checked")).map(box=>Number(box.dataset.importCheck));
  const updateSelection=()=>{
    const button=modalHost.querySelector<HTMLButtonElement>("#import-selected");if(!button)return;
    const count=selectedItems().length;
    button.disabled=count===0;button.textContent=count>0?`${count} importieren`:"Ausgewählte importieren";
  };
  const search=async(searchPath:string)=>{
    lastSearch=searchPath;
    const list=modalHost.querySelector<HTMLElement>("#import-list");if(!list)return;
    list.innerHTML=`<p class="inline-note">Suche nach Instanzen …</p>`;
    let items:ImportCandidate[]=[];
    try{items=await invoke<ImportCandidate[]>("find_importable_instances",{searchPath});}
    catch(error){list.innerHTML=`<p class="inline-note">Suche fehlgeschlagen: ${esc(String(error))}</p>`;return;}
    if(!items.length){list.innerHTML=`<p class="inline-note">Keine Instanzen gefunden. Wähle über „Ordner auswählen …“ den Ordner deiner Instanz oder den Datenordner der App (z. B. den Ordner, der „profiles“ enthält).</p>`;return;}
    currentItems=items;list.innerHTML=items.map((c,index)=>`<div class="import-row"><input type="checkbox" class="import-check" data-import-check="${index}" ${c.version?"":"disabled title='Version unbekannt – bitte einzeln importieren'"}><button class="import-item" data-import-index="${index}"><strong>${esc(c.name)}</strong><span>${esc(c.launcher)} · ${c.version?`Minecraft ${esc(c.version)}`:"Version unbekannt"}${c.loader?` · ${esc(c.loader)}${c.guessed?" (geraten)":""}`:""} · ${c.modCount} Mods</span></button></div>`).join("");
    list.querySelectorAll<HTMLInputElement>("[data-import-check]").forEach(box=>box.addEventListener("change",updateSelection));
    updateSelection();
    list.querySelectorAll<HTMLButtonElement>("[data-import-index]").forEach(button=>button.addEventListener("click",()=>importCandidateForm(items[Number(button.dataset.importIndex)])));
  };
  modalHost.querySelector("#import-browse")!.addEventListener("click",async()=>{
    try{const path=await invoke<string|null>("plugin:dialog|open",{options:{directory:true,multiple:false,title:tr("Instanz- oder Launcher-Ordner auswählen")}});if(path)void search(path);}
    catch(error){toast(`Ordnerauswahl fehlgeschlagen: ${error}`);}
  });
  void search("");
}
function importCandidateForm(c:ImportCandidate){
  showModal(`<div class="modal-head"><span class="modal-symbol">⇪</span><button class="icon-button" id="modal-close">×</button></div><h2>„${esc(c.name)}“ importieren</h2><p>${esc(c.launcher)} · ${c.modCount} Mods. ${c.version?"":"Die Minecraft-Version konnte nicht erkannt werden – bitte wähle sie aus. "}${c.guessed?"Der Modloader wurde anhand der Mods geraten. ":""}Der Ordner wird kopiert.</p>
    <div id="import-form"><label class="field-label" for="import-name">Name</label><input class="text-field" id="import-name" maxlength="48" value="${esc(c.name)}">
    <div class="form-columns"><label><span class="field-label">Minecraft-Version</span><select class="text-field" id="import-version"><option value="">Versionen werden geladen …</option></select></label><label><span class="field-label">Modloader</span><select class="text-field" id="import-loader"><option value="fabric">Fabric</option><option value="forge">Forge</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option><option value="vanilla">Vanilla (kein Loader)</option></select></label></div>
    <label><span class="field-label">Loader-Version</span><select class="text-field" id="import-loader-version"><option value="">Versionen werden geladen …</option></select></label></div>
    <div id="import-progress" hidden><p class="inline-note" id="import-progress-text">Kopiere …</p><div class="launch-bar"><i id="import-progress-bar" style="width:0%"></i></div></div>
    <div class="modal-actions"><button class="button quiet" id="import-back">Zurück</button><button class="button primary" id="import-confirm">Importieren</button></div>`);
  const q=<T extends HTMLElement>(selector:string)=>modalHost.querySelector<T>(selector)!;
  q("#modal-close").addEventListener("click",closeModal);
  q("#import-back").addEventListener("click",()=>void importFromLauncherDialog());
  const loaderSelect=q<HTMLSelectElement>("#import-loader");
  loaderSelect.value=["fabric","forge","neoforge","quilt","vanilla"].includes(c.loader)?c.loader:"fabric";
  let preferredLoaderVersion=c.loaderVersion;
  const loadLoaderVersions=async()=>{
    const mc=q<HTMLSelectElement>("#import-version").value.trim();
    const loader=loaderSelect.value;
    const select=q<HTMLSelectElement>("#import-loader-version");
    if(loader==="vanilla"||!mc){select.innerHTML=`<option value="">–</option>`;select.disabled=true;return;}
    select.disabled=false;select.innerHTML=`<option value="">Versionen werden geladen …</option>`;
    try{
      const releases=await invoke<{version:string;recommended:boolean}[]>("get_loader_versions",{minecraftVersion:mc,loader});
      select.innerHTML=releases.map(r=>`<option value="${esc(r.version)}">${esc(r.version)}${r.recommended?" · empfohlen":""}</option>`).join("");
      if(preferredLoaderVersion&&releases.some(r=>r.version===preferredLoaderVersion))select.value=preferredLoaderVersion;
      else{const recommended=releases.find(r=>r.recommended);if(recommended)select.value=recommended.version;}
    }catch{select.innerHTML=`<option value="">Nicht verfügbar – Minecraft-Version prüfen</option>`;}
  };
  q("#import-version").addEventListener("change",()=>{preferredLoaderVersion="";void loadLoaderVersions();});
  loaderSelect.addEventListener("change",()=>{preferredLoaderVersion="";void loadLoaderVersions();});
  void (async()=>{
    try{
      if(!minecraftVersionsCache)minecraftVersionsCache=(await invoke<{id:string}[]>("get_minecraft_versions")).map(v=>v.id);
      const select=modalHost.querySelector<HTMLSelectElement>("#import-version");if(!select)return;
      const versions=[...minecraftVersionsCache];
      if(c.version&&!versions.includes(c.version))versions.unshift(c.version);
      select.innerHTML=(c.version?"":`<option value="">– bitte wählen –</option>`)+versions.map(v=>`<option value="${esc(v)}">${esc(v)}</option>`).join("");
      select.value=c.version||"";
      void loadLoaderVersions();
    }catch{const select=modalHost.querySelector<HTMLSelectElement>("#import-version");if(select)select.innerHTML=`<option value="">Minecraft-Versionen nicht verfügbar</option>`;toast("Minecraft-Versionen konnten nicht geladen werden.");}
  })();
  q("#import-confirm").addEventListener("click",async()=>{
    const name=q<HTMLInputElement>("#import-name").value.trim();
    const version=q<HTMLSelectElement>("#import-version").value.trim();
    const loader=loaderSelect.value;
    const loaderVersion=loader==="vanilla"?"":q<HTMLSelectElement>("#import-loader-version").value;
    if(!name||!version){toast("Bitte Name und Minecraft-Version angeben.");return;}
    const confirmButton=q<HTMLButtonElement>("#import-confirm");
    confirmButton.disabled=true;confirmButton.textContent="Kopiere …";q<HTMLButtonElement>("#import-back").disabled=true;
    q("#import-form").hidden=true;q("#import-progress").hidden=false;
    importProgress=({copied,total})=>{
      const percent=total>0?Math.min(100,Math.round(copied*100/total)):100;
      const text=modalHost.querySelector<HTMLElement>("#import-progress-text");const bar=modalHost.querySelector<HTMLElement>("#import-progress-bar");
      if(text)text.textContent=`Kopiere … ${percent} % (${fmtBytes(copied)} von ${fmtBytes(total)})`;
      if(bar)bar.style.width=`${percent}%`;
    };
    try{
      const imported=await invoke<Instance>("import_instance_folder",{sourcePath:c.path,launcher:c.launcher,name,version,loader,loaderVersion});
      importProgress=null;
      save(instanceName,[...instances(),imported]);prepareInstance(imported);packUpdateStates={};
      closeModal();render();toast(`„${imported.name}“ wurde importiert.`);
    }catch(error){
      importProgress=null;
      confirmButton.disabled=false;confirmButton.textContent="Importieren";q<HTMLButtonElement>("#import-back").disabled=false;
      q("#import-form").hidden=false;q("#import-progress").hidden=true;
      toast(`Import fehlgeschlagen: ${error}`);
    }
  });
}

async function startInstance(launchId:string){
  launchStates[launchId]={state:"starting",message:"Starte …",percent:null};applyLaunchState(launchId);
  try{await invoke("launch_instance",{instanceId:launchId});}
  catch(e){void invoke("show_window").catch(()=>{});delete launchStates[launchId];applyLaunchState(launchId);const message=String(e);if(message.includes("Melde dich zuerst")||message.includes("App-ID")||message.includes("Anmeldung ist abgelaufen")){void openMicrosoftDialog(true);}else toast(message);}
}

async function processCliActions(){
  const actions=await invoke<[string,string][]>("take_cli_actions").catch(()=>[] as [string,string][]);
  for(const [kind,value] of actions){
    if(kind==="import"){await importInstance(value);continue;}
    const wanted=value.trim().toLowerCase();
    const instance=instances().find(i=>i.id===value)||instances().find(i=>i.name.trim().toLowerCase()===wanted);
    if(!instance){void invoke("show_window").catch(()=>{});toast(`Instanz „${value}“ wurde nicht gefunden.`);continue;}
    if(kind==="launch"){void startInstance(instance.id);continue;}
    closeModal();activePage="Meine Instanzen";render();
    setTimeout(()=>{const card=document.querySelector<HTMLElement>(`[data-card-id="${CSS.escape(instance.id)}"]`);if(card){card.scrollIntoView({block:"center",behavior:"smooth"});card.classList.add("flash");setTimeout(()=>card.classList.remove("flash"),2600);}},120);
  }
}

async function importInstance(givenPath?:unknown){
  try{
    const archivePath=typeof givenPath==="string"&&givenPath?givenPath:await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Modpack oder Instanz importieren"),filters:[{name:tr("Modpack-Archive"),extensions:["zip","mrpack"]}]}});
    if(!archivePath)return;
    showModal(`<div class="modal-head"><span class="modal-symbol">⬇</span></div><h2>Modpack wird importiert …</h2>${packProgressMarkup()}`);
    packProgressHandler=renderPackProgress;
    let imported:Instance;
    try{imported=await invoke<Instance>("import_instance_archive",{archivePath,curseforgeKey:localStorage.getItem(keyName)||""});}
    finally{packProgressHandler=null;closeModal();}
    save(instanceName,[...instances(),imported]);prepareInstance(imported);setTimeout(()=>void openBlockedModsDialog(imported),600);
    packUpdateStates={};
    render();
    toast(`„${imported.name}“ wurde importiert.`);
  }catch(error){toast(`Instanz konnte nicht importiert werden: ${error}`);}
}

function requiredJavaMajor(version:string){
  const parts=version.split(".").map(Number);const minor=parts[1]||0;const patch=parts[2]||0;
  if((parts[0]||1)>=26)return 25;
  if(minor>=21||(minor===20&&patch>=5))return 21;
  if(minor>=18)return 17;
  if(minor===17)return 16;
  return 8;
}

async function configureInstance(instance:Instance){
  const required=requiredJavaMajor(instance.version);
  showModal(`<div class="modal-head"><span class="modal-symbol">⚙</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz-Einstellungen</h2><p>${esc(instance.name)} · benötigt mindestens Java ${required}. Automatisch nutzt Modhaven zuerst eine passende systemweite Java-Installation und lädt nur bei Bedarf eine eigene Laufzeit.</p><label class="field-label" for="instance-java">Java-Auswahl</label><select class="text-field" id="instance-java"><option value="">Automatisch auswählen</option></select><div class="path-picker java-picker"><span class="inline-note" id="java-selected-path">Automatische Auswahl</span><button class="button secondary" id="java-browse">Java-Datei auswählen</button></div><input id="instance-auto-memory" type="checkbox" hidden><div class="memory-guidance" id="memory-guidance">Erkenne Systemspeicher …</div><div class="form-columns memory-fields"><label><span class="field-label">Maximaler Arbeitsspeicher (GB)</span><input class="text-field" id="instance-max-memory" type="number" min="1" max="64" step="0.5" value="${mbToGb(instance.maxMemoryMb||4096)}"></label></div><div class="display-settings"><label class="field-label" for="instance-display-mode">Anzeigemodus</label><select class="text-field" id="instance-display-mode"><option value="default" ${!instance.displayMode||instance.displayMode==="default"?"selected":""}>Minecraft-Einstellung verwenden</option><option value="fullscreen" ${instance.displayMode==="fullscreen"?"selected":""}>Vollbild</option><option value="windowed" ${instance.displayMode==="windowed"?"selected":""}>Fenstergröße festlegen</option></select><div class="form-columns display-size-fields"><label><span class="field-label">Breite (Pixel)</span><input class="text-field" id="instance-window-width" type="number" min="640" max="7680" step="80" value="${instance.windowWidth||1280}"></label><label><span class="field-label">Höhe (Pixel)</span><input class="text-field" id="instance-window-height" type="number" min="480" max="4320" step="60" value="${instance.windowHeight||720}"></label></div><div class="inline-note">Die feste Fenstergröße gilt nur im Fenstermodus und wird in den Minecraft-Optionen der Instanz gespeichert.</div></div><details class="launch-settings instance-launch-settings"><summary>Startbefehle und Umgebungsvariablen</summary><p class="inline-note">Diese Befehle gelten nur für diese Instanz. Umgebungsvariablen überschreiben globale Werte.</p><label class="field-label" for="instance-pre-command">Vor dem Spielstart</label><textarea class="text-field launch-command-field" id="instance-pre-command" placeholder="Optionaler Befehl">${esc(instance.preCommand||"")}</textarea><label class="field-label" for="instance-post-command">Nach dem Spielende</label><textarea class="text-field launch-command-field" id="instance-post-command" placeholder="Optionaler Befehl">${esc(instance.postCommand||"")}</textarea><label class="field-label" for="instance-java-args">Zusätzliche Java-Argumente</label><input class="text-field" id="instance-java-args" placeholder="Nur für diese Instanz – werden nach den globalen angehängt" value="${esc(instance.javaArgs||"")}" autocomplete="off" spellcheck="false"><label class="field-label" for="instance-wrapper-command">Wrapper für Minecraft</label><input class="text-field" id="instance-wrapper-command" placeholder="Programm und Argumente" value="${esc(instance.wrapperCommand||"")}"><label class="field-label" for="instance-environment">Umgebungsvariablen · eine pro Zeile</label><textarea class="text-field launch-command-field" id="instance-environment" placeholder="NAME=Wert">${esc(environmentVariablesToText(instance.environmentVariables))}</textarea><div class="inline-note">Befehle laufen mit deinen Benutzerrechten. Nur vertrauenswürdige Befehle eintragen.</div></details><label class="auto-memory-option"><input id="instance-sync-options" type="checkbox" ${instance.syncOptions?"checked":""}><span><strong>Minecraft-Einstellungen abgleichen</strong><small>Übernimmt die unter Einstellungen gewählten Optionen (z. B. Steuerung, Grafik) aus anderen Instanzen und gibt eigene Änderungen nach dem Spielen weiter.</small></span></label><div class="instance-manage"><span class="field-label">Instanz verwalten</span><label class="field-label" for="manage-group">Gruppe</label><input class="text-field" id="manage-group" list="manage-group-list" placeholder="Keine Gruppe" value="${esc(groupOf(instance.id))}"><datalist id="manage-group-list">${[...new Set(Object.values(groupMap()))].map(name=>`<option value="${esc(name)}"></option>`).join("")}</datalist><div class="manage-buttons"><button class="button secondary" id="manage-folder">Ordner öffnen</button><button class="button secondary" id="manage-shortcut" title="Legt auf dem Desktop eine Verknüpfung an, die diese Instanz direkt startet">Desktop-Verknüpfung</button><button class="button secondary" id="manage-link" title="Optional: Verbindet die Instanz mit einem Modpack auf Modrinth oder CurseForge, damit nach Updates gesucht werden kann.">Modpack verknüpfen</button><button class="button secondary" id="manage-export">Exportieren</button><button class="button secondary danger" id="manage-delete">Löschen</button></div></div><div class="inline-note">Die Einstellungen gelten nur für diese Instanz.</div><div class="modal-actions"><button class="button quiet" id="instance-settings-cancel">Abbrechen</button><button class="button primary" id="instance-settings-save">Speichern</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#instance-settings-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector("#manage-link")!.addEventListener("click",()=>linkPackDialog(instance));
  modalHost.querySelector("#manage-shortcut")!.addEventListener("click",async()=>{try{const path=await invoke<string>("create_instance_shortcut",{instanceId:instance.id,instanceName:instance.name});toast(`Verknüpfung erstellt: ${path}`);}catch(error){toast(`Verknüpfung konnte nicht erstellt werden: ${error}`);}});
  modalHost.querySelector("#manage-folder")!.addEventListener("click",()=>void invoke("open_instance_folder",{instanceId:instance.id}).catch(error=>toast(String(error))));
  modalHost.querySelector("#manage-export")!.addEventListener("click",()=>{closeModal();void exportInstance(instance);});
  modalHost.querySelector("#manage-delete")!.addEventListener("click",()=>confirmDeleteInstance(instance));
  modalHost.querySelector<HTMLInputElement>("#manage-group")!.addEventListener("change",event=>{setGroup(instance.id,(event.target as HTMLInputElement).value);renderInstances();});
  const select=modalHost.querySelector<HTMLSelectElement>("#instance-java")!;
  const pathLabel=modalHost.querySelector<HTMLElement>("#java-selected-path")!;
  const autoMemory=modalHost.querySelector<HTMLInputElement>("#instance-auto-memory")!;
  const maxMemory=modalHost.querySelector<HTMLInputElement>("#instance-max-memory")!;
  const displayMode=modalHost.querySelector<HTMLSelectElement>("#instance-display-mode")!;
  const displayWidth=modalHost.querySelector<HTMLInputElement>("#instance-window-width")!;
  const displayHeight=modalHost.querySelector<HTMLInputElement>("#instance-window-height")!;
  const updateDisplayFields=()=>{const enabled=displayMode.value==="windowed";displayWidth.disabled=!enabled;displayHeight.disabled=!enabled;};
  displayMode.addEventListener("change",updateDisplayFields);updateDisplayFields();
  const memoryGuidance=modalHost.querySelector<HTMLElement>("#memory-guidance")!;
  let detectedMemory:SystemMemory={totalMb:8192,recommendedMb:4096,safeMaxMb:6144};
  let authorMemory=instance.authorMemoryMb||0;
  let autoRecommended=authorMemory?Math.min(authorMemory,detectedMemory.safeMaxMb):detectedMemory.recommendedMb;
  const gb=(mb:number)=>`${Math.round(mb/1024*10)/10} GB`;
  const updateMemoryControls=()=>{maxMemory.disabled=autoMemory.checked;const max=gbToMb(maxMemory.value)||autoRecommended;const warn=!autoMemory.checked&&max>detectedMemory.safeMaxMb;memoryGuidance.classList.toggle("warning",warn);if(warn)memoryGuidance.textContent=`Achtung: ${gb(max)} überschreiten Modhavens Schutzgrenze von ${gb(detectedMemory.safeMaxMb)} (${gb(detectedMemory.totalMb)} erkannt).`;
    else if(authorMemory)memoryGuidance.textContent=`Pack-Autor empfiehlt ${gb(authorMemory)}. Erkannt: ${gb(detectedMemory.totalMb)} RAM.`;
    else memoryGuidance.textContent=`Erkannt: ${gb(detectedMemory.totalMb)} RAM. Setze den Wert unten selbst.`;};
  autoMemory.addEventListener("change",()=>{if(autoMemory.checked)maxMemory.value=String(autoRecommended);updateMemoryControls();});maxMemory.addEventListener("input",updateMemoryControls);
  void invoke<SystemMemory>("get_system_memory").then(memory=>{detectedMemory=memory;autoRecommended=authorMemory?Math.min(authorMemory,memory.safeMaxMb):memory.recommendedMb;if(autoMemory.checked)maxMemory.value=String(autoRecommended);updateMemoryControls();}).catch(()=>{memoryGuidance.textContent=authorMemory?`Pack-Autor empfiehlt ${gb(authorMemory)}.`:"Systemspeicher konnte nicht erkannt werden.";});
  if(!authorMemory&&(instance.source==="CurseForge"||instance.source==="Modrinth")&&instance.projectId){void invoke<number|null>("get_pack_memory_recommendation",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""}).then(memory=>{if(!memory)return;authorMemory=memory;instance.authorMemoryMb=memory;save(instanceName,instances().map(i=>i.id===instance.id?instance:i));autoRecommended=Math.min(authorMemory,detectedMemory.safeMaxMb);if(gbToMb(maxMemory.value)<autoRecommended)maxMemory.value=mbToGb(autoRecommended);updateMemoryControls();}).catch(()=>{});}
  try{
    const installations=await invoke<JavaInstallation[]>("get_java_installations");
    select.innerHTML=`<option value="">Automatisch auswählen (Java ${required}+)</option>`+installations.map(java=>`<option value="${esc(java.path)}" ${java.major<required?"disabled":""}>Java ${java.major} · ${esc(java.version)} · ${esc(java.path)}${java.major<required?" (nicht kompatibel)":""}</option>`).join("");
    if(instance.javaPath&&!installations.some(j=>j.path===instance.javaPath))select.insertAdjacentHTML("beforeend",`<option value="${esc(instance.javaPath)}">Gespeichert: ${esc(instance.javaPath)}</option>`);
    select.value=instance.javaPath||"";
  }catch(error){select.innerHTML=`<option value="">Automatisch auswählen (Java ${required}+)</option>`;if(instance.javaPath)select.insertAdjacentHTML("beforeend",`<option value="${esc(instance.javaPath)}">Gespeicherte Auswahl</option>`);select.value=instance.javaPath||"";toast(`Java-Installationen konnten nicht geladen werden: ${error}`);}
  const updateJavaLabel=()=>{pathLabel.textContent=select.value?`Ausgewählt: ${select.value}`:`Automatische Auswahl · Java ${required}+`;};
  select.addEventListener("change",updateJavaLabel);updateJavaLabel();
  modalHost.querySelector("#java-browse")!.addEventListener("click",async()=>{
    try{const path=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Java-Programm auswählen")}});if(path){let option=Array.from(select.options).find(o=>o.value===path);if(!option){option=new Option(`Java-Datei · ${path}`,path);select.add(option);}select.value=path;updateJavaLabel();}}
    catch(error){toast(`Dateiauswahl konnte nicht geöffnet werden: ${error}`);}
  });
  modalHost.querySelector("#instance-settings-save")!.addEventListener("click",async()=>{
    const minMemoryMb=Math.min(instance.minMemoryMb||1024,gbToMb(modalHost.querySelector<HTMLInputElement>("#instance-max-memory")!.value));
    const maxMemoryMb=gbToMb(modalHost.querySelector<HTMLInputElement>("#instance-max-memory")!.value);
    const autoMemoryEnabled=autoMemory.checked;
    const button=modalHost.querySelector<HTMLButtonElement>("#instance-settings-save")!;button.disabled=true;button.textContent="Speichere …";
    try{const preCommand=modalHost.querySelector<HTMLTextAreaElement>("#instance-pre-command")!.value;const postCommand=modalHost.querySelector<HTMLTextAreaElement>("#instance-post-command")!.value;const wrapperCommand=modalHost.querySelector<HTMLInputElement>("#instance-wrapper-command")!.value;const javaArgs=modalHost.querySelector<HTMLInputElement>("#instance-java-args")!.value;const environmentVariables=parseEnvironmentVariables(modalHost.querySelector<HTMLTextAreaElement>("#instance-environment")!.value);const updated=await invoke<Instance>("save_instance_settings",{instanceId:instance.id,javaPath:select.value,minMemoryMb,maxMemoryMb,autoMemory:autoMemoryEnabled,preCommand,postCommand,wrapperCommand,javaArgs,environmentVariables,displayMode:displayMode.value,windowWidth:Number(displayWidth.value),windowHeight:Number(displayHeight.value),syncOptions:modalHost.querySelector<HTMLInputElement>("#instance-sync-options")!.checked});save(instanceName,instances().map(i=>i.id===updated.id?updated:i));closeModal();render();toast("Instanz-Einstellungen gespeichert.");}
    catch(error){button.disabled=false;button.textContent="Erneut versuchen";toast(String(error));}
  });
}

async function openStorageDialog() {
  let current = "";
  try { current = await invoke<string>("get_storage_location"); } catch (e) { toast(`Speicherort konnte nicht gelesen werden: ${e}`); return; }
  showModal(`<div class="modal-head"><span class="modal-symbol">▣</span><button class="icon-button" id="modal-close">×</button></div><h2>Speicherort verbinden</h2><p>Du kannst Instanzen auf ein anderes Laufwerk verschieben oder einen vorhandenen Modhaven-Ordner wieder verbinden, zum Beispiel nach einer Windows-Neuinstallation oder unter Linux im Dual-Boot.</p><label class="field-label" for="storage-path">Modhaven-Datenordner</label><div class="path-picker"><input class="text-field" id="storage-path" value="${esc(current)}" readonly><button class="button secondary" id="storage-browse">Ordner wählen …</button></div><div id="storage-scan-results"></div><div class="path-picker"><button class="button secondary" id="storage-scan">Vorhandene Instanzen suchen</button><span class="inline-note">Die App-Einstellungen bleiben auf diesem Betriebssystem.</span></div><div class="inline-note">Neue Daten liegen im Unterordner „instances“. Wenn dort bereits Modhaven-Instanzen gefunden werden, verbindet Modhaven sie ohne Kopie.</div><div class="modal-actions"><button class="button quiet" id="storage-cancel">Abbrechen</button><button class="button primary" id="storage-move">Ordner verwenden</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#storage-cancel")!.addEventListener("click", closeModal);
  modalHost.querySelector("#storage-browse")!.addEventListener("click", async () => {
    try { const path=await invoke<string|null>("plugin:dialog|open",{options:{directory:true,multiple:false,title:tr("Modhaven-Speicherort auswählen"),defaultPath:current}}); if(path) modalHost.querySelector<HTMLInputElement>("#storage-path")!.value=path; }
    catch(e){toast(`Ordnerauswahl konnte nicht geöffnet werden: ${e}`);}
  });
  modalHost.querySelector("#storage-scan")!.addEventListener("click", async () => {
    const scanButton=modalHost.querySelector<HTMLButtonElement>("#storage-scan")!;scanButton.disabled=true;scanButton.textContent="Suche …";
    try{
      const start=await invoke<string|null>("plugin:dialog|open",{options:{directory:true,multiple:false,title:tr("Laufwerk oder Ordner durchsuchen"),defaultPath:current}});
      if(!start)return;
      const found=await invoke<StorageCandidate[]>("scan_storage_folders",{searchPath:start});
      const results=modalHost.querySelector<HTMLElement>("#storage-scan-results")!;
      if(!found.length){results.innerHTML=`<div class="memory-guidance">Keine vorhandenen Modhaven-Instanzen in diesem Ordner gefunden.</div>`;return;}
      results.innerHTML=`<div class="storage-found-heading">Gefundene Modhaven-Ordner</div>${found.map((item,index)=>`<button class="storage-found-item" data-storage-candidate="${index}"><span>${esc(item.path)}</span><strong>${item.instanceCount} Instanz${item.instanceCount===1?"":"en"}</strong></button>`).join("")}`;
      results.querySelectorAll<HTMLButtonElement>("[data-storage-candidate]").forEach(button=>button.addEventListener("click",()=>{const item=found[Number(button.dataset.storageCandidate)];modalHost.querySelector<HTMLInputElement>("#storage-path")!.value=item.path;}));
    }catch(error){toast(`Suche fehlgeschlagen: ${error}`);}
    finally{scanButton.disabled=false;scanButton.textContent="Vorhandene Instanzen suchen";}
  });
  modalHost.querySelector("#storage-move")!.addEventListener("click", async () => {
    const location = modalHost.querySelector<HTMLInputElement>("#storage-path")!.value.trim();
    const button=modalHost.querySelector<HTMLButtonElement>("#storage-move")!; button.disabled=true; button.textContent="Verschiebe Daten …";
    try {
      const moved=await invoke<Instance[]>("set_storage_location", {location});
      save(instanceName, moved); closeModal(); render(); toast(`Speicherort verbunden. ${moved.length} Instanzen sind bereit.`);
    } catch(error) { button.disabled=false; button.textContent="Erneut versuchen"; toast(`Speicherort konnte nicht geändert werden: ${error}`); }
  });
}

function renameInstance(instance:Instance) {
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

async function changeInstanceIcon(instance:Instance) {
  try {
    const file=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Instanz-Icon auswählen"),filters:[{name:tr("Bilddateien"),extensions:["png","jpg","jpeg","webp","ico"]}]}});
    if(!file)return;
    const updated=await invoke<Instance>("set_instance_icon",{instanceId:instance.id,imagePath:file});
    save(instanceName,instances().map(i=>i.id===updated.id?updated:i)); render(); toast("Instanz-Icon wurde geändert.");
  } catch(e){toast(`Icon konnte nicht geändert werden: ${e}`);}
}

function sortList(items: Pack[]) {
  const mode = document.querySelector<HTMLSelectElement>("#sort")?.value || "relevance";
  const list = [...items];
  if (mode === "downloads") list.sort((a,b) => b.downloads - a.downloads);
  if (mode === "name") list.sort((a,b) => a.title.localeCompare(b.title, currentLang()));
  return list;
}
function sortResults() { renderCards(sortList(packs), "Keine Modpacks gefunden"); }

async function search() {
  const query = document.querySelector<HTMLInputElement>("#query")?.value.trim() || "";
  const version = document.querySelector<HTMLSelectElement>("#version")?.value || "";
  const loader = document.querySelector<HTMLSelectElement>("#loader")?.value || "";
  busy = true;
  const title = document.querySelector<HTMLElement>("#results-title"); if (title) title.textContent = query ? `Suchergebnisse für „${query}“` : "Aktuell beliebte Modpacks";
  renderCards([], "Modrinth und CurseForge werden durchsucht …");
  try {
    packs = await invoke<Pack[]>("search_packs", { query, version, loader, curseforgeKey: localStorage.getItem(keyName) || "" });
    const resultCount = activePage === "Entdecken" ? document.querySelector<HTMLElement>("#result-count") : null;
    if (resultCount) resultCount.textContent = `${packs.length} Ergebnisse`;
    if (!localStorage.getItem(keyName)) toast("CurseForge-Key verbinden, um beide Quellen gleichzeitig zu durchsuchen.");
    save("modhaven.savedPacks", packs);
  } catch (error) {
    packs = [];
    if (activePage === "Entdecken") renderCards([], String(error || "Die Suche ist fehlgeschlagen."));
    toast("Suche fehlgeschlagen. Bitte prüfe deine Verbindung.");
  } finally { busy = false; if (activePage === "Entdecken") renderCards(sortList(packs), "Keine passenden Modpacks gefunden"); }
}

function toggleFavorite(pack: Pack) {
  const list = favorites(); const id = key(pack); const next = list.includes(id) ? list.filter(x => x !== id) : [...list, id];
  save(favoriteName, next); storePack(pack); toast(next.includes(id) ? "Zu Favoriten hinzugefügt." : "Aus Favoriten entfernt."); render();
}
function toggleCompare(pack: Pack) {
  const list = compare(); const id = key(pack);
  if (!list.includes(id) && list.length >= 3) { toast("Du kannst höchstens drei Packs vergleichen."); return; }
  const next = list.includes(id) ? list.filter(x => x !== id) : [...list, id]; save(compareName, next); storePack(pack); render();
}
function storePack(pack: Pack) {
  const list = stored<Pack[]>("modhaven.savedPacks", []); if (!list.some(item => key(item) === key(pack))) list.push(pack); save("modhaven.savedPacks", list);
}
type PackStats={modCount:number;modsBytes:number;overridesBytes:number};
const packStatsCache=new Map<string,PackStats|string>();
function fmtBytes(bytes:number){
  const units=["B","KB","MB","GB","TB"];let value=bytes;let unit=0;
  while(value>=1024&&unit<units.length-1){value/=1024;unit++;}
  return `${value>=100||unit===0?Math.round(value):value.toFixed(1)} ${units[unit]}`.replace(".",currentLang()==="de"?",":".");
}
async function loadPackStats(pack:Pack){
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
function showDetails(pack: Pack) {
  storePack(pack);
  showModal(`<div class="modal-head"><span class="modal-source ${pack.source === "CurseForge" ? "orange" : "green"}">${esc(pack.source)}</span><button class="icon-button" id="modal-close">×</button></div><h2>${esc(pack.title)}</h2><p>${esc(pack.description || "Keine Beschreibung verfügbar.")}</p><div class="detail-stats"><div><span>Downloads</span><b>${fmt(pack.downloads)}</b></div><div><span>Minecraft</span><b>${esc(pack.version || "–")}</b></div><div><span>Loader</span><b>${esc(pack.loader || "–")}</b></div><div data-stats-host="${esc(key(pack))}"><span>Mods</span><b id="stat-mods">lädt …</b></div><div><span>Größe (alle Mods)</span><b id="stat-size">lädt …</b></div></div><div class="modal-actions split"><button class="button secondary" id="visit-provider">Anbieter-Seite öffnen</button><button class="button install-button" id="install-detail">Installieren</button></div><div class="inline-note">Die Anbieter-Seite wird in diesem Modhaven-Fenster geöffnet.</div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#visit-provider")!.addEventListener("click", () => { storePack(pack); localStorage.setItem("modhaven.returnFromProvider", "1"); closeModal(); window.location.assign(pack.url); });
  modalHost.querySelector("#install-detail")!.addEventListener("click", () => install(pack));
  void loadPackStats(pack);
}

type ModCompat = { gameVersion: string; loaders: string[] };
const loaderNames: Record<string,string> = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };

function findModDialog() {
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

async function findModDetail(mod: Pack, back: () => void) {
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
    <div class="modal-actions split"><button class="button secondary" id="fm-back">← Zurück zur Suche</button><button class="button primary" id="fm-create">Instanz erstellen und installieren</button></div>`;
  host.querySelector("#fm-back")!.addEventListener("click", back);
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

function createInstanceDialog() {
  showModal(`<div class="modal-head"><span class="modal-symbol">✳</span><button class="icon-button" id="modal-close">×</button></div><h2>Eigenes Modpack erstellen</h2><p>Erstelle eine leere Minecraft-Instanz und stelle dein Pack anschließend aus passenden Mods zusammen.</p>
    <label class="field-label" for="instance-name">Name</label><input class="text-field" id="instance-name" placeholder="z. B. Meine Create-Welt" maxlength="48">
    <div class="form-columns"><label><span class="field-label">Minecraft-Version</span><select class="text-field" id="instance-version"><option>Versionen werden geladen …</option></select></label><label><span class="field-label">Modloader</span><select class="text-field" id="instance-loader"><option value="fabric">Fabric</option><option value="forge">Forge</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></select></label></div>
    <label><span class="field-label">Loader-Version</span><select class="text-field" id="instance-loader-version"><option>Versionen werden geladen …</option></select></label>
    <div class="modal-actions"><button class="button quiet" id="create-cancel">Abbrechen</button><button class="button primary" id="create-confirm">Modpack erstellen</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#create-cancel")!.addEventListener("click", closeModal);
  const loadLoaderVersions = async () => {
    const mc = modalHost.querySelector<HTMLSelectElement>("#instance-version")!.value.trim();
    const loader = modalHost.querySelector<HTMLSelectElement>("#instance-loader")!.value;
    const select = modalHost.querySelector<HTMLSelectElement>("#instance-loader-version")!;
    select.innerHTML = `<option>Versionen werden geladen …</option>`;
    try {
      const releases = await invoke<{version:string;recommended:boolean}[]>("get_loader_versions", { minecraftVersion: mc, loader });
      select.innerHTML = releases.map(r => `<option value="${esc(r.version)}">${esc(r.version)}${r.recommended ? " · empfohlen" : ""}</option>`).join("");
    } catch (e) { select.innerHTML = `<option value="">Nicht verfügbar – Minecraft-Version prüfen</option>`; }
  };
  modalHost.querySelector("#instance-version")!.addEventListener("change", loadLoaderVersions);
  modalHost.querySelector("#instance-loader")!.addEventListener("change", loadLoaderVersions);
  void invoke<{id:string;releaseTime:string}[]>("get_minecraft_versions").then(versions=>{
    const select=modalHost.querySelector<HTMLSelectElement>("#instance-version"); if(!select)return;
    select.innerHTML=versions.map(v=>`<option value="${esc(v.id)}">${esc(v.id)}</option>`).join("");
    select.value=versions.some(v=>v.id==="1.21.1")?"1.21.1":(versions[0]?.id||"");
    void loadLoaderVersions();
  }).catch(()=>{const select=modalHost.querySelector<HTMLSelectElement>("#instance-version");if(select)select.innerHTML=`<option value="">Minecraft-Versionen nicht verfügbar</option>`;toast("Minecraft-Versionen konnten nicht geladen werden.");});
  modalHost.querySelector("#create-confirm")!.addEventListener("click", async () => {
    const name = modalHost.querySelector<HTMLInputElement>("#instance-name")!.value.trim();
    const version = modalHost.querySelector<HTMLSelectElement>("#instance-version")!.value.trim();
    const loader = modalHost.querySelector<HTMLSelectElement>("#instance-loader")!.value;
    const loaderVersion = modalHost.querySelector<HTMLSelectElement>("#instance-loader-version")!.value;
    if (!name || !version) { toast("Bitte Name und Minecraft-Version angeben."); return; }
    const button = modalHost.querySelector<HTMLButtonElement>("#create-confirm")!; button.disabled = true; button.textContent = "Erstelle …";
    try {
      const created = await invoke<Instance>("create_instance", { name, version, loader, loaderVersion });
      save(instanceName, [...instances(), created]); prepareInstance(created); closeModal(); render(); toast(`„${name}“ wurde erstellt. Du kannst jetzt Mods hinzufügen.`);
    } catch (error) { button.disabled = false; button.textContent = "Modpack erstellen"; toast(`Instanz konnte nicht erstellt werden: ${error}`); }
  });
}

async function manageMods(instance: Instance) {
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

function renderInstalledMods(instance: Instance, kind = "mod") {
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

function addContent(instance: Instance, startKind = "mod") {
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

function isInstalled(instance: Instance, mod: Pack) {
  const title = mod.title.trim().toLowerCase();
  return instance.mods.some(item => (item.source === mod.source && item.id === mod.id) || (title && item.title.trim().toLowerCase() === title));
}

async function showSuggestions(instance: Instance, kind: string) {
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

function renderAddable(instance: Instance, addable: Pack[], kind: string, host: HTMLElement, emptyText: string) {
  modalHost.querySelector("#mod-result-count")!.textContent = String(addable.length);
  host.innerHTML = addable.length ? addable.map(mod => `<div class="mod-row"><div class="mod-avatar">${mod.icon ? `<img src="${esc(mod.icon)}" alt="" onerror="this.style.display='none'">` : "⬡"}</div><div class="mod-row-info"><strong>${esc(mod.title)}</strong><span>${esc(mod.source)} · ↓ ${fmt(mod.downloads)}${mod.description ? ` · ${esc(mod.description)}` : ""}</span></div><button class="button secondary add-mod" data-id="${esc(key(mod))}">＋</button></div>`).join("") : `<div class="mod-empty">${esc(emptyText)}</div>`;
  host.querySelectorAll<HTMLButtonElement>(".add-mod").forEach(button => button.addEventListener("click", () => {
    const mod = addable.find(item => key(item) === button.dataset.id); if (mod) void addMod(instance, mod, button, kind);
  }));
}

async function searchMods(instance: Instance, query: string, kind = "mod") {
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

async function installOne(instance: Instance, mod: Pack, kind: string) {
  const installed = await invoke<InstalledMod>("install_mod", { instanceId: instance.id, modProject: mod, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "", kind, fileVersionId:"", versionLabel:"", replaceFile:"" });
  instance.mods.unshift(installed); save(instanceName, instances().map(item => item.id === instance.id ? instance : item));
}

async function installDependencies(instance: Instance, mod: Pack, depth: number, added: string[], failed: string[]) {
  if (depth > 3) return;
  let dependencies: Pack[] = [];
  try { dependencies = await invoke<Pack[]>("get_required_dependencies", { source: mod.source, projectId: mod.id, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "" }); } catch { return; }
  for (const dependency of dependencies) {
    if (isInstalled(instance, dependency)) continue;
    try { await installOne(instance, dependency, "mod"); added.push(dependency.title); await installDependencies(instance, dependency, depth + 1, added, failed); }
    catch { failed.push(dependency.title); }
  }
}

async function addMod(instance: Instance, mod: Pack, button: HTMLButtonElement, kind = "mod") {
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

async function changeContentVersion(instance:Instance, installed:InstalledMod, kind:string) {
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

function install(pack: Pack, preferredRelease = "") {
  storePack(pack);
  showModal(`<div class="modal-head"><span class="modal-symbol">⬇</span><button class="icon-button" id="modal-close">×</button></div><h2>Modpack installieren</h2><p><strong>${esc(pack.title)}</strong> wird heruntergeladen und als eigene Instanz eingerichtet. Danach kannst du zusätzliche Mods verwalten.</p><label class="field-label" for="pack-instance-name">Instanzname</label><input class="text-field" id="pack-instance-name" value="${esc(pack.title)}" maxlength="48"><label class="field-label" for="pack-release">Pack-Version</label><select class="text-field" id="pack-release"><option value="">Versionen werden geladen …</option></select><div class="modal-actions"><button class="button quiet" id="install-cancel">Abbrechen</button><button class="button primary" id="install-confirm">Herunterladen und installieren</button></div><div class="inline-note">${esc(pack.source)} · ${esc(pack.version || "Minecraft-Version aus dem Pack")}</div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#install-cancel")!.addEventListener("click", closeModal);
  let releaseLoaded = false;
  let releases: {id:string;label:string;gameVersion:string;loader:string}[]=[];
  void invoke<{id:string;label:string;gameVersion:string;loader:string}[]>("get_pack_versions", { pack, curseforgeKey: localStorage.getItem(keyName) || "" }).then(loaded => {
    releases=loaded;
    const select = modalHost.querySelector<HTMLSelectElement>("#pack-release"); if (!select) return;
    select.innerHTML = loaded.map(r => `<option value="${esc(r.id)}">${esc(r.label)}${r.gameVersion ? ` · MC ${esc(r.gameVersion)}` : ""}${r.loader ? ` · ${esc(r.loader)}` : ""}</option>`).join(""); if (preferredRelease && loaded.some(r => r.id === preferredRelease)) select.value = preferredRelease; releaseLoaded = true;
  }).catch(error => { const select=modalHost.querySelector<HTMLSelectElement>("#pack-release"); if(select) select.innerHTML=`<option value="">${esc(String(error))}</option>`; });
  modalHost.querySelector("#install-confirm")!.addEventListener("click", async () => {
    const selectedRelease = modalHost.querySelector<HTMLSelectElement>("#pack-release")!.value;
    if (!releaseLoaded || !selectedRelease) { toast("Bitte warte, bis eine installierbare Pack-Version geladen wurde."); return; }
    const instanceLabel = modalHost.querySelector<HTMLInputElement>("#pack-instance-name")!.value.trim() || pack.title;
    const button = modalHost.querySelector<HTMLButtonElement>("#install-confirm")!; button.disabled = true; button.textContent = "Lade Pack-Dateien …";
    if (!modalHost.querySelector("#pack-progress")) modalHost.querySelector(".modal-actions")?.insertAdjacentHTML("beforebegin", packProgressMarkup());
    packProgressHandler = renderPackProgress;
    try {
      const packVersionLabel=releases.find(r=>r.id===selectedRelease)?.label||"";
      const installed = await invoke<Instance>("install_pack", { pack, instanceName: instanceLabel, curseforgeKey: localStorage.getItem(keyName) || "", packVersionId: selectedRelease, packVersionLabel });
      packProgressHandler = null; save(instanceName, [...instances(), installed]); prepareInstance(installed); closeModal(); setTimeout(()=>void openBlockedModsDialog(installed),400); activePage = "Meine Instanzen"; document.querySelectorAll(".nav-item").forEach(item => item.classList.toggle("active", item.getAttribute("data-page") === activePage)); render(); toast(`„${instanceLabel}“ wurde installiert.`);
    } catch (error) { packProgressHandler = null; modalHost.querySelector("#pack-progress")?.remove(); button.disabled = false; button.textContent = "Erneut versuchen"; toast(`Installation fehlgeschlagen: ${error}`); }
  });
}

let startOnDiscover=false;
if (localStorage.getItem("modhaven.returnFromProvider") === "1") {
  startOnDiscover=true;
  localStorage.removeItem("modhaven.returnFromProvider");
  window.history.replaceState({}, "", "/");
}
if(instances().length&&!startOnDiscover)activePage="Meine Instanzen";
render();
void invoke<boolean>("close_to_tray_default").then(value=>{closeToTrayDefault=value;}).catch(()=>{}).then(()=>invoke("set_close_to_tray",{enabled:closeToTray()})).catch(()=>{});
void invoke("set_tray_language",{lang:currentLang()}).catch(()=>{});
const openCurseForgeLink=async()=>{
  const link=await invoke<[string,string]|null>("take_pending_link").catch(()=>null);
  if(!link)return;
  const key=localStorage.getItem(keyName)||"";
  if(!key){toast("Für CurseForge-Links brauchst du deinen CurseForge-API-Key (Einstellungen).");return;}
  try{const pack=await invoke<Pack>("get_curseforge_pack",{addonId:link[0],curseforgeKey:key});install(pack,link[1]);}
  catch(error){toast(`CurseForge-Link konnte nicht geöffnet werden: ${error}`);}
};
void listen("curseforge-link",()=>void openCurseForgeLink());
void openCurseForgeLink();
void listen("cli-action",()=>void processCliActions());
void processCliActions();
void invoke("frontend_ready").catch(()=>{});
