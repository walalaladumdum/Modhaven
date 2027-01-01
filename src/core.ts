// Grundlagen: Seitengerüst, Hilfsfunktionen, Speicher im Browser, Themes.
import { initI18n, uiLocale } from "./i18n";
import { closeToTrayDefault } from "./state";
import { Instance, Pack } from "./types";

// Beispielpfad für das Java-Ordner-Feld, passend zum Betriebssystem
export const javaFolderExample = /Windows/.test(navigator.userAgent)
  ? "z. B. C:/Users/Name/AppData/Roaming/ModrinthApp/meta/java_versions"
  : /Mac/.test(navigator.userAgent) ? "z. B. /Library/Java/JavaVirtualMachines" : "z. B. /usr/lib/jvm";

export const closeToTray = () => { const v = localStorage.getItem("modhaven-close-to-tray"); return v === null ? closeToTrayDefault : v !== "0"; };

initI18n();

export function environmentVariablesToText(variables:Record<string,string>|undefined){return Object.entries(variables||{}).map(([name,value])=>`${name}=${value}`).join("\n");}

export function parseEnvironmentVariables(value:string){const result:Record<string,string>={};for(const [index,line] of value.split(/\r?\n/).entries()){if(!line.trim())continue;const separator=line.indexOf("=");if(separator<1)throw new Error(`Umgebungsvariable in Zeile ${index+1} braucht das Format NAME=Wert.`);const name=line.slice(0,separator).trim();if(!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name))throw new Error(`Ungültiger Variablenname in Zeile ${index+1}: ${name}`);result[name]=line.slice(separator+1);}return result;}

export const app = document.querySelector<HTMLDivElement>("#app")!;

export const keyName = "modhaven.curseforgeKey";

export const favoriteName = "modhaven.favorites";

export const compareName = "modhaven.compare";

export const themes=[{id:"green",name:"Grün",hue:102},{id:"teal",name:"Türkis",hue:167},{id:"blue",name:"Blau",hue:212},{id:"violet",name:"Violett",hue:262},{id:"pink",name:"Rosa",hue:327},{id:"amber",name:"Bernstein",hue:57},{id:"gray",name:"Grau",hue:212}];

export const themeKey="modhaven-theme";

export function currentTheme(){try{return localStorage.getItem(themeKey)||"green";}catch{return "green";}}

export function applyTheme(id:string){
  if(id==="green")delete document.documentElement.dataset.theme;else document.documentElement.dataset.theme=id;
  try{localStorage.setItem(themeKey,id);}catch{}
}

applyTheme(currentTheme());

export const syncCategories:[string,string][]=[["controls","Steuerung (Tasten, Maus)"],["graphics","Grafik"],["sound","Ton"],["language","Sprache"],["servers","Serverliste"]];

export const instanceName = "modhaven.instances";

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
        <button class="update-hint" id="update-hint" hidden></button>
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

export const view = document.querySelector<HTMLElement>("#view")!;

export const modalHost = document.querySelector<HTMLElement>("#modal")!;

export const toastHost = document.querySelector<HTMLElement>("#toast")!;

export const esc = (s: unknown) => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]!));

export const fmt = (n: number) => Number(n || 0).toLocaleString(uiLocale());

export const fmtPlaytime=(seconds:number)=>{const hours=Math.floor(seconds/3600),minutes=Math.floor(seconds%3600/60);return hours?`${hours} Std. ${minutes} Min.`:`${minutes} Min.`;};

export const key = (p: Pack) => `${p.source}:${p.id}`;

export const stored = <T,>(name: string, fallback: T): T => { try { return JSON.parse(localStorage.getItem(name) || "null") ?? fallback; } catch { return fallback; } };

export const save = (name: string, value: unknown) => {
  if (name === instanceName) saveInstances(value as Instance[]);
  else localStorage.setItem(name, JSON.stringify(value));
};

// Große Instanz-Icons (Bilddaten bis 2 MB) füllen den Browserspeicher. Sie werden vor dem Speichern weggelassen und
// verkleinert nachgetragen; das Original bleibt in modhaven-instance.json der Instanz.
const ICON_LIMIT = 100_000;
export const hasLargeIcon = (item: Instance) => Boolean(item.icon?.startsWith("data:") && item.icon.length > ICON_LIMIT);

function saveInstances(list: Instance[]) {
  const text = JSON.stringify(list.map(item => hasLargeIcon(item) ? { ...item, icon: "" } : item));
  try { localStorage.setItem(instanceName, text); }
  catch {
    // Speicher voll: die zwischengespeicherten Startlisten sind entbehrlich.
    Object.keys(localStorage).filter(key => key.startsWith("modhaven.listCache.")).forEach(key => localStorage.removeItem(key));
    localStorage.setItem(instanceName, text);
  }
  const large = list.filter(hasLargeIcon);
  if (large.length) void restoreIcons(large);
}

async function restoreIcons(large: Instance[]) {
  const small = new Map<string, string>();
  for (const item of large) small.set(item.id, await shrinkIcon(item.icon || ""));
  const list = stored<Instance[]>(instanceName, []).map(item => !item.icon && small.get(item.id) ? { ...item, icon: small.get(item.id)! } : item);
  try { localStorage.setItem(instanceName, JSON.stringify(list)); } catch { return; }
  window.dispatchEvent(new Event("modhaven-icons"));
}

// Höchstens 128 px Kantenlänge; lässt sich das Bild nicht lesen, bleibt das Icon leer.
const shrinkIcon = (icon: string) => new Promise<string>(resolve => {
  const image = new Image();
  image.onload = () => {
    const scale = Math.min(1, 128 / Math.max(image.width, image.height, 1));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(image.width * scale)); canvas.height = Math.max(1, Math.round(image.height * scale));
    canvas.getContext("2d")?.drawImage(image, 0, 0, canvas.width, canvas.height);
    resolve(canvas.toDataURL("image/webp", 0.85));
  };
  image.onerror = () => resolve("");
  image.src = icon;
});

export const favorites = () => stored<string[]>(favoriteName, []);

export const compare = () => stored<string[]>(compareName, []);

export const instances = () => stored<Instance[]>(instanceName, []).filter(item => Boolean(item?.id && item?.path));

export const plain = (path: string) => path.replace(/^\\\\\?\\/, "");

export const mbToGb = (mb: number) => String(Math.round(mb / 1024 * 10) / 10);

export const gbToMb = (value: string) => Math.round(Number(String(value).replace(",", ".")) * 1024);

export const searchVersions: string[] = ["1.21.10", "1.21.8", "1.21.4", "1.21.1", "1.20.6", "1.20.4", "1.20.1", "1.19.4", "1.19.2", "1.18.2", "1.16.5", "1.12.2", "1.10.2", "1.8.9", "1.7.10"];
