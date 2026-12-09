import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

type Pack = {
  source: string; id: string; slug: string; title: string; description: string;
  icon: string; url: string; downloads: number; version: string; loader: string; score: number;
};
type InstalledMod = { kind?: string; source: string; id: string; title: string; fileName: string; url: string; versionId?:string; versionLabel?:string; icon?:string; iconChecked?:boolean; enabled?:boolean };
type Instance = { id: string; name: string; version: string; loader: string; loaderVersion?: string; projectId?:string; packVersionId?:string; packVersionLabel?:string; javaPath?:string; minMemoryMb?:number; maxMemoryMb?:number; autoMemory?:boolean; authorMemoryMb?:number|null; source: string; path: string; mods: InstalledMod[]; icon?:string; preCommand?:string; postCommand?:string; wrapperCommand?:string; environmentVariables?:Record<string,string>;displayMode?:string;windowWidth?:number;windowHeight?:number;playTimeSeconds?:number };
type LaunchSettings = {preCommand:string;postCommand:string;wrapperCommand:string;environmentVariables:Record<string,string>;hideWindowWhenGameRuns?:boolean};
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

function environmentVariablesToText(variables:Record<string,string>|undefined){return Object.entries(variables||{}).map(([name,value])=>`${name}=${value}`).join("\n");}
function parseEnvironmentVariables(value:string){const result:Record<string,string>={};for(const [index,line] of value.split(/\r?\n/).entries()){if(!line.trim())continue;const separator=line.indexOf("=");if(separator<1)throw new Error(`Umgebungsvariable in Zeile ${index+1} braucht das Format NAME=Wert.`);const name=line.slice(0,separator).trim();if(!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name))throw new Error(`Ungültiger Variablenname in Zeile ${index+1}: ${name}`);result[name]=line.slice(separator+1);}return result;}
type Page = "Entdecken" | "Meine Instanzen" | "Favoriten" | "Vergleich" | "Log" | "Einstellungen";

const app = document.querySelector<HTMLDivElement>("#app")!;
const keyName = "modhaven.curseforgeKey";
const favoriteName = "modhaven.favorites";
const compareName = "modhaven.compare";
const instanceName = "modhaven.instances";
let packs: Pack[] = [];
let activePage: Page = "Entdecken";
let busy = false;
let packUpdateStates:Record<string,PackUpdateState> = {};

app.innerHTML = `
  <div class="shell">
    <aside class="sidebar">
      <div class="brand"><span class="brand-mark">✳</span><span>Modhaven</span></div>
      <div class="side-caption">BIBLIOTHEK</div>
      <nav class="nav-list">
        <button class="nav-item active" data-page="Entdecken"><span class="nav-icon">⌕</span><span>Entdecken</span></button>
        <button class="nav-item" data-page="Meine Instanzen"><span class="nav-icon">▣</span><span>Meine Instanzen</span></button>
        <button class="nav-item" data-page="Favoriten"><span class="nav-icon">♡</span><span>Favoriten</span></button>
        <button class="nav-item" data-page="Vergleich"><span class="nav-icon">⇄</span><span>Vergleich</span></button>
      </nav>
      <div class="sidebar-bottom">
        <button class="nav-item" data-page="Log"><span class="nav-icon">☰</span><span>Log</span></button>
        <button class="nav-item settings-nav" data-page="Einstellungen"><span class="nav-icon">⚙</span><span>Einstellungen</span></button>
        <div class="sidebar-version">MODHAVEN DESKTOP <span>0.2</span></div>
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
const fmt = (n: number) => Number(n || 0).toLocaleString("de-DE");
const fmtPlaytime=(seconds:number)=>{const hours=Math.floor(seconds/3600),minutes=Math.floor(seconds%3600/60);return hours?`${hours} Std. ${minutes} Min.`:`${minutes} Min.`;};
const key = (p: Pack) => `${p.source}:${p.id}`;
const stored = <T,>(name: string, fallback: T): T => { try { return JSON.parse(localStorage.getItem(name) || "null") ?? fallback; } catch { return fallback; } };
const save = (name: string, value: unknown) => localStorage.setItem(name, JSON.stringify(value));
const favorites = () => stored<string[]>(favoriteName, []);
const compare = () => stored<string[]>(compareName, []);
const instances = () => stored<Instance[]>(instanceName, []).filter(item => Boolean(item?.id && item?.path));

document.querySelectorAll<HTMLButtonElement>(".nav-item").forEach(button => button.addEventListener("click", () => {
  activePage = button.dataset.page as Page;
  document.querySelectorAll(".nav-item").forEach(item => item.classList.toggle("active", item === button));
  render();
}));
void refreshAuthStatus();
void listen<{instanceId:string;playTimeSeconds:number}>("instance-playtime-updated",event=>{const {instanceId,playTimeSeconds}=event.payload;save(instanceName,instances().map(instance=>instance.id===instanceId?{...instance,playTimeSeconds}:instance));if(activePage==="Meine Instanzen")renderInstances();});
document.addEventListener("keydown", e => { if (e.key === "Escape") closeModal(); });
modalHost.addEventListener("click", e => { if (e.target === modalHost) closeModal(); });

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
    showModal(`<div class="modal-head"><span class="modal-symbol">M</span><button class="icon-button" id="modal-close">×</button></div><h2>Microsoft-Konto</h2><p>Angemeldet als <strong id="account-name">${esc(status.profile.name)}</strong>. Dieses Konto wird für den Minecraft-Spielstart verwendet.</p><div class="account-test-result" id="account-test-result">Du kannst die Verbindung prüfen, ohne Minecraft zu starten.</div><div class="modal-actions"><button class="button secondary" id="test-auth">Verbindung testen</button><button class="button quiet" id="signout">Abmelden</button><button class="button secondary" id="auth-done">Fertig</button></div>`);
    modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal); modalHost.querySelector("#auth-done")!.addEventListener("click",closeModal);
    modalHost.querySelector("#test-auth")!.addEventListener("click",async()=>{const button=modalHost.querySelector<HTMLButtonElement>("#test-auth")!;const result=modalHost.querySelector<HTMLElement>("#account-test-result")!;button.disabled=true;button.textContent="Prüfe …";result.textContent="Verbindung zu Microsoft und Minecraft wird geprüft …";result.classList.remove("success","error");try{const profile=await invoke<AuthProfile>("test_microsoft_login");result.textContent=`Verbindung funktioniert. Minecraft-Spielername: ${profile.name}`;result.classList.add("success");modalHost.querySelector("#account-name")!.textContent=profile.name;await refreshAuthStatus();}catch(e){result.textContent=String(e);result.classList.add("error");}finally{button.disabled=false;button.textContent="Erneut testen";}});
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
    content.textContent = "Log wird geladen …";
    try {
      const [text, path] = await Promise.all([
        invoke<string>("read_log"),
        invoke<string>("get_log_path"),
      ]);
      pathEl.textContent = path || "Kein Log-Pfad";
      content.textContent = text.trim() ? text : "Noch keine Einträge. Starte eine Instanz, dann erscheinen hier die Meldungen.";
      content.scrollTop = content.scrollHeight;
    } catch (e) {
      content.textContent = `Log konnte nicht geladen werden:\n${e}`;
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
      const path = await invoke<string>("get_log_path");
      // Ordnerpfad = Datei ohne Dateiname
      const folder = path.replace(/[\\/][^\\/]+$/, "");
      if (folder) await openUrl(folder.startsWith("/") || folder.includes(":\\") ? `file:///${folder.replace(/\\/g, "/")}` : folder);
      else toast("Log-Ordner nicht gefunden.");
    } catch (e) {
      toast(`Ordner konnte nicht geöffnet werden: ${e}`);
    }
  });

  void load();
}

async function renderSettingsPage(){
  let accountStatus:AuthStatus|null=null;
  view.innerHTML=`<div class="simple-heading"><div><div class="eyebrow">MODHAVEN ANPASSEN</div><h1>Einstellungen</h1><p>Anbieter-Zugänge, Microsoft-Konto und erweiterte Speicheroptionen.</p></div></div><div class="settings-layout"><section class="settings-section"><div class="settings-section-heading"><span class="settings-mark">⇄</span><div><h2>Verbindungen</h2><p>Deine Zugangsdaten bleiben lokal auf diesem Gerät.</p></div></div><div class="settings-item"><div class="settings-item-copy"><strong>CurseForge API-Key</strong><span>Für Suche, Pack-Details und Downloads auf CurseForge.</span></div><div class="settings-control"><input class="text-field" id="settings-curseforge-key" type="password" autocomplete="off" placeholder="API-Key einfügen" value="${esc(localStorage.getItem(keyName)||"")}"><button class="button primary" id="settings-save-key">Speichern</button></div></div><div class="settings-item"><div class="settings-item-copy"><strong>Microsoft-Konto</strong><span id="settings-account-state">Verbindungsstatus wird geladen …</span></div><div class="settings-actions"><button class="button secondary" id="settings-account-action">Konto verbinden</button><button class="button secondary" id="settings-test-auth" disabled>Verbindung testen</button></div></div><div class="account-test-result" id="settings-test-result">Der Test prüft dein Minecraft-Profil, ohne das Spiel zu starten.</div><div class="settings-item cosmetics-manager"><div class="settings-item-copy"><strong>Minecraft-Skin und Cape</strong><span>Lade deinen aktuellen Java-Skin und wähle ein Cape aus deinem Konto.</span></div><div class="cosmetics-preview"><img id="cosmetics-skin-preview" alt="Aktueller Minecraft-Skin" hidden><span id="cosmetics-skin-empty">Kein Skin geladen</span><div><strong id="cosmetics-skin-name">Minecraft-Profil</strong><small id="cosmetics-cape-name">Cape wird noch nicht geladen</small></div></div><div class="cosmetics-controls"><label class="select-wrap"><span>SKIN-MODELL</span><select id="cosmetics-skin-variant" class="text-field"><option value="classic">Steve (Classic)</option><option value="slim">Alex (Slim)</option></select></label><button class="button secondary" id="cosmetics-change-skin" disabled>Skin-PNG auswählen</button><label class="select-wrap"><span>VERFÜGBARES CAPE</span><select id="cosmetics-cape" class="text-field" disabled><option value="">Kein Cape</option></select></label><div class="settings-actions"><button class="button secondary" id="cosmetics-apply-cape" disabled>Cape anlegen</button><button class="button secondary" id="cosmetics-hide-cape" disabled>Cape ausblenden</button><button class="button quiet" id="cosmetics-refresh" disabled>Aktualisieren</button></div></div><div class="account-test-result" id="cosmetics-result">Melde dich mit deinem Microsoft-Konto an, um Skin und Capes zu verwalten. Eigene Capes können nicht hochgeladen werden.</div></div></section><section class="settings-section"><div class="settings-section-heading"><span class="settings-mark">⚙</span><div><h2>Erweiterte Einstellungen</h2><p>Speicherort, Startverhalten und zusätzliche Minecraft-Dateien.</p></div></div><div class="settings-item"><div class="settings-item-copy"><strong>Modhaven-Datenordner</strong><span>Hier liegen deine Instanzen, Mods, Ressourcenpakete, Shader und verwaltete Java-Versionen.</span></div><div class="settings-control"><input class="text-field" id="settings-storage-path" readonly value="Lade Speicherort …"><button class="button secondary" id="settings-change-storage">Ordner ändern …</button></div></div><div class="inline-note">Der Wechsel öffnet einen Systemdialog und verschiebt deine vorhandenen Instanzdaten.</div><details class="launch-settings" open><summary>Globale Startbefehle und Umgebungsvariablen</summary><p class="inline-note">Diese Werte gelten für alle Instanzen. Instanzwerte überschreiben globale Umgebungsvariablen. Befehle werden mit deinen Windows- bzw. Linux/macOS-Benutzerrechten ausgeführt.</p><label class="field-label" for="global-pre-command">Vor dem Spielstart</label><textarea class="text-field launch-command-field" id="global-pre-command" placeholder="Optionaler Befehl"></textarea><label class="field-label" for="global-post-command">Nach dem Spielende</label><textarea class="text-field launch-command-field" id="global-post-command" placeholder="Optionaler Befehl"></textarea><label class="field-label" for="global-wrapper-command">Wrapper für Minecraft</label><input class="text-field" id="global-wrapper-command" placeholder="z. B. mangohud (Programm und Argumente)"><label class="field-label" for="global-environment">Umgebungsvariablen · eine pro Zeile</label><textarea class="text-field launch-command-field" id="global-environment" placeholder="NAME=Wert"></textarea><label class="auto-memory-option hide-launcher-option"><input id="hide-launcher-while-playing" type="checkbox"><span><strong>Modhaven während des Spielens ausblenden</strong><small>Das Fenster erscheint automatisch wieder, wenn Minecraft geschlossen wird.</small></span></label><div class="inline-note">Reihenfolge: globaler Vorbefehl → Instanz-Vorbefehl → Spiel → Instanz-Nachbefehl → globaler Nachbefehl. Verfügbare Kontextvariablen: MODHAVEN_INSTANCE_ID, MODHAVEN_INSTANCE_NAME, MODHAVEN_INSTANCE_PATH, MODHAVEN_GAME_VERSION, MODHAVEN_MODLOADER.</div><div class="settings-actions launch-save"><button class="button primary" id="global-launch-save">Startoptionen speichern</button></div></details></section></div>`;
  try{
    const status=await invoke<AuthStatus>("get_auth_status");accountStatus=status;if(activePage!=="Einstellungen")return;
    const accountState=view.querySelector<HTMLElement>("#settings-account-state");if(accountState)accountState.textContent=status.profile?`Angemeldet als ${status.profile.name}`:status.connected?"Microsoft-Konto gespeichert":"Nicht angemeldet";
    const accountAction=view.querySelector<HTMLButtonElement>("#settings-account-action");if(accountAction)accountAction.textContent=status.connected?"Kontodetails":"Microsoft anmelden";
    const test=view.querySelector<HTMLButtonElement>("#settings-test-auth");if(test)test.disabled=!status.connected;
    for(const selector of ["#cosmetics-change-skin","#cosmetics-cape","#cosmetics-apply-cape","#cosmetics-hide-cape","#cosmetics-refresh"]){const control=view.querySelector<HTMLButtonElement|HTMLSelectElement>(selector);if(control)control.disabled=!status.connected;}
    if(!status.connected){const result=view.querySelector<HTMLElement>("#cosmetics-result");if(result)result.textContent="Melde dich mit deinem Microsoft-Konto an, um Skin und Capes zu verwalten. Eigene Capes können nicht hochgeladen werden.";}
  }catch(e){const target=view.querySelector<HTMLElement>("#settings-account-state");if(target)target.textContent=`Status konnte nicht geladen werden: ${e}`;}
  try{const path=await invoke<string>("get_storage_location");const field=view.querySelector<HTMLInputElement>("#settings-storage-path");if(field)field.value=path;}catch(e){const field=view.querySelector<HTMLInputElement>("#settings-storage-path");if(field)field.value=String(e);}
  try{const settings=await invoke<LaunchSettings>("get_global_launch_settings");if(activePage!="Einstellungen")return;view.querySelector<HTMLTextAreaElement>("#global-pre-command")!.value=settings.preCommand||"";view.querySelector<HTMLTextAreaElement>("#global-post-command")!.value=settings.postCommand||"";view.querySelector<HTMLInputElement>("#global-wrapper-command")!.value=settings.wrapperCommand||"";view.querySelector<HTMLTextAreaElement>("#global-environment")!.value=environmentVariablesToText(settings.environmentVariables);view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.checked=Boolean(settings.hideWindowWhenGameRuns);}catch(e){toast(`Globale Startoptionen konnten nicht geladen werden: ${e}`);}
  if(activePage!=="Einstellungen")return;
  view.querySelector("#settings-save-key")!.addEventListener("click",()=>{const value=view.querySelector<HTMLInputElement>("#settings-curseforge-key")!.value.trim();if(value)localStorage.setItem(keyName,value);else localStorage.removeItem(keyName);toast(value?"CurseForge-Key gespeichert.":"CurseForge-Key entfernt.");});
  view.querySelector("#global-launch-save")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#global-launch-save")!;button.disabled=true;try{const settings:LaunchSettings={preCommand:view.querySelector<HTMLTextAreaElement>("#global-pre-command")!.value,postCommand:view.querySelector<HTMLTextAreaElement>("#global-post-command")!.value,wrapperCommand:view.querySelector<HTMLInputElement>("#global-wrapper-command")!.value,environmentVariables:parseEnvironmentVariables(view.querySelector<HTMLTextAreaElement>("#global-environment")!.value),hideWindowWhenGameRuns:view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.checked};await invoke("save_global_launch_settings",{settings});toast("Globale Startoptionen gespeichert.");}catch(e){toast(`Konnte nicht speichern: ${e}`);}finally{button.disabled=false;}});
  view.querySelector("#settings-account-action")!.addEventListener("click",()=>{if(accountStatus?.connected&&!accountStatus.profile)view.querySelector<HTMLButtonElement>("#settings-test-auth")!.click();else void openMicrosoftDialog();});
  view.querySelector("#settings-test-auth")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#settings-test-auth")!;const result=view.querySelector<HTMLElement>("#settings-test-result")!;button.disabled=true;button.textContent="Prüfe …";result.textContent="Verbindung zu Microsoft und Minecraft wird geprüft …";result.classList.remove("success","error");try{const profile=await invoke<AuthProfile>("test_microsoft_login");result.textContent=`Verbindung funktioniert. Minecraft-Spielername: ${profile.name}`;result.classList.add("success");await refreshAuthStatus();const account=view.querySelector<HTMLElement>("#settings-account-state");if(account)account.textContent=`Angemeldet als ${profile.name}`;}catch(e){result.textContent=String(e);result.classList.add("error");}finally{button.disabled=false;button.textContent="Erneut testen";}});
  const loadCosmetics=async()=>{const result=view.querySelector<HTMLElement>("#cosmetics-result")!;const button=view.querySelector<HTMLButtonElement>("#cosmetics-refresh")!;button.disabled=true;button.textContent="Lade …";result.classList.remove("success","error");result.textContent="Minecraft-Profil wird geladen …";try{const data=await invoke<MinecraftCosmetics>("get_minecraft_cosmetics");const activeSkin=data.skins.find(item=>item.state.toLowerCase()==="active")||data.skins[0];const preview=view.querySelector<HTMLImageElement>("#cosmetics-skin-preview")!;const empty=view.querySelector<HTMLElement>("#cosmetics-skin-empty")!;const skinName=view.querySelector<HTMLElement>("#cosmetics-skin-name")!;const capeName=view.querySelector<HTMLElement>("#cosmetics-cape-name")!;const capeSelect=view.querySelector<HTMLSelectElement>("#cosmetics-cape")!;if(activeSkin?.url){preview.src=activeSkin.url;preview.hidden=false;empty.hidden=true;view.querySelector<HTMLSelectElement>("#cosmetics-skin-variant")!.value=activeSkin.variant.toLowerCase()==="slim"?"slim":"classic";skinName.textContent=`Skin aktiv · ${activeSkin.variant.toLowerCase()==="slim"?"Alex":"Steve"}`;}else{preview.hidden=true;empty.hidden=false;skinName.textContent="Kein aktiver Skin gefunden";}const activeCape=data.capes.find(item=>item.state.toLowerCase()==="active");capeSelect.innerHTML=`<option value="">Kein Cape</option>${data.capes.map(cape=>`<option value="${esc(cape.id)}">${esc(cape.alias||"Minecraft-Cape")}</option>`).join("")}`;capeSelect.value=activeCape?.id||"";capeName.textContent=activeCape?`Aktiv: ${activeCape.alias||"Cape"}`:data.capes.length?"Kein Cape aktiv":"Keine freischaltbaren Capes auf diesem Konto";capeSelect.disabled=!data.capes.length;view.querySelector<HTMLButtonElement>("#cosmetics-apply-cape")!.disabled=!data.capes.length;view.querySelector<HTMLButtonElement>("#cosmetics-hide-cape")!.disabled=!activeCape;result.textContent="Profil geladen. Skins und Capes werden für dein Minecraft-Konto gespeichert.";result.classList.add("success");}catch(error){result.textContent=String(error);result.classList.add("error");}finally{button.disabled=false;button.textContent="Aktualisieren";}};
  view.querySelector("#cosmetics-refresh")!.addEventListener("click",()=>void loadCosmetics());
  view.querySelector("#cosmetics-change-skin")!.addEventListener("click",async()=>{try{const skinPath=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:"Minecraft-Skin auswählen",filters:[{name:"Minecraft-Skin (PNG)",extensions:["png"]}]}});if(!skinPath)return;const button=view.querySelector<HTMLButtonElement>("#cosmetics-change-skin")!;button.disabled=true;button.textContent="Lade hoch …";await invoke("upload_minecraft_skin",{skinPath,variant:view.querySelector<HTMLSelectElement>("#cosmetics-skin-variant")!.value});toast("Minecraft-Skin wurde aktualisiert.");await loadCosmetics();}catch(error){toast(`Skin konnte nicht geändert werden: ${error}`);}finally{const button=view.querySelector<HTMLButtonElement>("#cosmetics-change-skin");if(button){button.disabled=!accountStatus?.connected;button.textContent="Skin-PNG auswählen";}}});
  view.querySelector("#cosmetics-apply-cape")!.addEventListener("click",async()=>{const capeId=view.querySelector<HTMLSelectElement>("#cosmetics-cape")!.value;if(!capeId){toast("Wähle zuerst ein Cape aus.");return;}const button=view.querySelector<HTMLButtonElement>("#cosmetics-apply-cape")!;button.disabled=true;button.textContent="Speichere …";try{await invoke("select_minecraft_cape",{capeId});toast("Cape wurde angelegt.");await loadCosmetics();}catch(error){toast(`Cape konnte nicht angelegt werden: ${error}`);}finally{button.disabled=false;button.textContent="Cape anlegen";}});
  view.querySelector("#cosmetics-hide-cape")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#cosmetics-hide-cape")!;button.disabled=true;try{await invoke("hide_minecraft_cape");toast("Cape wurde ausgeblendet.");await loadCosmetics();}catch(error){toast(`Cape konnte nicht ausgeblendet werden: ${error}`);}finally{button.disabled=false;}});
  if(accountStatus?.connected)void loadCosmetics();
  view.querySelector("#settings-change-storage")!.addEventListener("click",()=>void openStorageDialog());
}

function discoveryMarkup() {
  return `<div class="page-heading"><div><div class="eyebrow">DEIN NÄCHSTES ABENTEUER</div><h1>Finde dein neues<br><span>Modpack.</span></h1><p>Entdecke Community-Modpacks von CurseForge und Modrinth an einem Ort.</p></div><div class="heading-art"><span class="orbit orbit-a"></span><span class="orbit orbit-b"></span><span class="cube">✳</span><div class="art-caption">WELTEN ZUM ENTDECKEN</div></div></div>
    <form class="search-panel" id="search-form"><div class="search-main"><span class="search-icon">⌕</span><input id="query" placeholder="Modpacks suchen … z. B. Skyblock, RPG, Create" autocomplete="off"><button class="button primary search-button">Suchen <span>↵</span></button></div>
    <div class="filter-row"><label class="select-wrap"><span>MINECRAFT-VERSION</span><select id="version"><option value="">Alle Versionen</option><option>1.21.1</option><option>1.20.1</option><option>1.19.2</option><option>1.18.2</option><option>1.16.5</option></select></label><label class="select-wrap"><span>MODLOADER</span><select id="loader"><option value="">Alle Loader</option><option value="forge">Forge</option><option value="fabric">Fabric</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></select></label><div class="source-hints"><span><i class="source-dot green"></i> Modrinth</span><span><i class="source-dot orange"></i> CurseForge</span></div></div></form>
    <div class="results-heading"><div><h2 id="results-title">Beliebte Modpacks</h2><span class="result-count" id="result-count"></span></div><label class="sort-label">Sortieren nach <select id="sort"><option value="relevance">Relevanz</option><option value="downloads">Downloads</option><option value="name">Name</option></select></label></div>
    <div class="pack-grid" id="pack-grid"></div>`;
}

function card(p: Pack) {
  const isFav = favorites().includes(key(p));
  const isCompared = compare().includes(key(p));
  const sourceColor = p.source === "CurseForge" ? "orange" : "green";
  const cover = p.icon ? `<img src="${esc(p.icon)}" alt="" loading="lazy" onerror="this.style.display='none'">` : `<span class="cover-placeholder">✳</span>`;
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
  if(activePage==="Einstellungen"){renderSettingsPage();return;}
  if(activePage==="Log"){void renderLogPage();return;}
  if (activePage === "Entdecken") {
    view.innerHTML = discoveryMarkup();
    document.querySelector<HTMLFormElement>("#search-form")!.addEventListener("submit", e => { e.preventDefault(); search(); });
    document.querySelector("#sort")!.addEventListener("change", sortResults);
    renderCards(sortList(packs), busy ? "Modpacks werden gesucht …" : "Noch keine Modpacks geladen");
    if (!packs.length && !busy) search();
    return;
  }
  const subtitle = activePage === "Favoriten" ? "Deine gespeicherten Modpacks an einem Ort." : activePage === "Vergleich" ? "Vergleiche deine Favoriten nach Quelle, Version und Beliebtheit." : "Alle deine installierten Modpack-Instanzen.";
  view.innerHTML = `<div class="simple-heading"><div><div class="eyebrow">DEINE BIBLIOTHEK</div><h1>${esc(activePage)}</h1><p>${subtitle}</p></div></div><div class="results-heading"><div><h2>${activePage === "Meine Instanzen" ? "Deine Modpacks" : activePage === "Vergleich" ? "Dein Vergleich" : "Deine Favoriten"}</h2><span class="result-count">${activePage === "Meine Instanzen" ? instances().length : activePage === "Vergleich" ? compare().length : favorites().length} Einträge</span></div>${activePage === "Meine Instanzen" ? `<div class="instance-toolbar"><button class="button secondary" id="import-instance">Instanz importieren</button><button class="button secondary" id="check-pack-updates">Modpack-Updates prüfen</button><button class="button primary" id="new-instance">＋ Eigenes Modpack</button></div>` : ""}</div><div class="pack-grid" id="pack-grid"></div>`;
  if (activePage === "Meine Instanzen") {
    renderInstances();
    document.querySelector("#new-instance")!.addEventListener("click", createInstanceDialog);
    document.querySelector("#import-instance")!.addEventListener("click", importInstance);
    document.querySelector("#check-pack-updates")!.addEventListener("click", checkPackUpdates);
    return;
  }
  const ids = activePage === "Favoriten" ? favorites() : compare();
  const selected = ids.map(id => packs.concat(stored<Pack[]>("modhaven.savedPacks", [])).find(p => key(p) === id)).filter((p): p is Pack => Boolean(p));
  if (activePage === "Vergleich" && selected.length > 0) {
    document.querySelector<HTMLElement>("#pack-grid")!.innerHTML = `<div class="comparison-table"><div class="compare-row compare-head"><span>Modpack</span>${selected.map(p => `<strong>${esc(p.title)}</strong>`).join("")}</div><div class="compare-row"><span>Quelle</span>${selected.map(p => `<b>${esc(p.source)}</b>`).join("")}</div><div class="compare-row"><span>Minecraft-Version</span>${selected.map(p => `<b>${esc(p.version || "–")}</b>`).join("")}</div><div class="compare-row"><span>Loader</span>${selected.map(p => `<b>${esc(p.loader || "–")}</b>`).join("")}</div><div class="compare-row"><span>Downloads</span>${selected.map(p => `<b>${fmt(p.downloads)}</b>`).join("")}</div></div>`;
  } else renderCards(selected, activePage === "Vergleich" ? "Füge bis zu drei Packs zum Vergleich hinzu" : "Noch keine Favoriten gespeichert");
}

function renderInstances() {
  const grid = document.querySelector<HTMLElement>("#pack-grid")!;
  const list = instances();
  if (!list.length) {
    grid.innerHTML = `<div class="empty-state"><div class="empty-mark">✳</div><strong>Deine erste Modpack-Instanz erstellen</strong><span>Wähle Minecraft-Version und Loader, und füge anschließend Mods hinzu.</span><div class="empty-actions"><button class="button primary" id="empty-new-instance">＋ Eigenes Modpack erstellen</button><button class="button secondary" id="empty-import-instance">Instanz importieren</button></div></div>`;
    grid.querySelector("#empty-new-instance")!.addEventListener("click", createInstanceDialog);
    grid.querySelector("#empty-import-instance")!.addEventListener("click", importInstance);
    return;
  }
  grid.innerHTML = `<div class="instances-list">${list.map(i => {
    const update=packUpdateStates[i.id];
    const updateText=update?.status==="loading"?"Prüfe Modpack-Version …":update?.status==="current"?"Modpack ist aktuell.":update?.status==="available"?`Neue Pack-Version: ${esc(update.update?.latestLabel||"")}${update.update?.gameVersion?` · MC ${esc(update.update.gameVersion)}`:""}${update.update?.loader?` · ${esc(update.update.loader)}`:""}`:update?.status==="untracked"?"Update-Prüfung für diese ältere Instanz nicht verfügbar.":update?.status==="error"?`Update-Prüfung fehlgeschlagen: ${esc(update.error||"")}`:"";
    return `<article class="instance-card"><button class="instance-art instance-art-edit" data-instance-icon="${esc(i.id)}" title="Icon ändern">${i.icon ? `<img src="${esc(i.icon)}" alt="">` : "✳"}</button><div class="instance-info"><h3><button class="instance-name-edit" data-instance-rename="${esc(i.id)}" title="Instanz umbenennen">${esc(i.name)}</button></h3><div class="instance-tags"><span>${esc(i.version)}</span><span>${esc(i.loader)}${i.loaderVersion ? ` ${esc(i.loaderVersion)}` : ""}</span><span>${i.mods.filter(m => !m.kind || m.kind === "mod").length} Mods</span><span>${i.mods.filter(m => m.kind === "resourcepack").length} Packs</span><span>${i.mods.filter(m => m.kind === "shader").length} Shader</span></div><div class="instance-playtime">◷ Spielzeit: ${fmtPlaytime(i.playTimeSeconds||0)}</div>${updateText?`<div class="instance-update ${update?.status===`error`?`error`:update?.status===`available`?`available`:``}">${updateText}</div>`:""}<div class="instance-path">${esc(i.path)}</div></div><div class="instance-actions"><button class="button secondary" data-instance-mods="${esc(i.id)}">Inhalte</button><button class="button secondary" data-instance-settings="${esc(i.id)}">Einstellungen</button><button class="button secondary" data-instance-export="${esc(i.id)}">Export</button><button class="button primary" data-instance-launch="${esc(i.id)}">▶ Spielen</button></div></article>`;
  }).join("")}</div>`;
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-mods]").forEach(button => button.addEventListener("click", () => {
    const instance = list.find(i => i.id === button.dataset.instanceMods); if (instance) manageMods(instance);
  }));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-settings]").forEach(button=>button.addEventListener("click",()=>{const instance=list.find(i=>i.id===button.dataset.instanceSettings);if(instance)configureInstance(instance);}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-export]").forEach(button=>button.addEventListener("click",()=>{const instance=list.find(i=>i.id===button.dataset.instanceExport);if(instance)void exportInstance(instance);}));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-launch]").forEach(button => button.addEventListener("click",async()=>{
    button.disabled=true;button.textContent="Bereite vor …";
    try{await invoke("launch_instance",{instanceId:button.dataset.instanceLaunch});toast("Minecraft wird gestartet.");}
    catch(e){const message=String(e);if(message.includes("Melde dich zuerst")||message.includes("App-ID")||message.includes("Anmeldung ist abgelaufen")){void openMicrosoftDialog(true);}else toast(message);}
    finally{button.disabled=false;button.textContent="▶ Spielen";}
  }));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-rename]").forEach(button => button.addEventListener("click", () => { const i=list.find(x=>x.id===button.dataset.instanceRename); if(i) renameInstance(i); }));
  grid.querySelectorAll<HTMLButtonElement>("[data-instance-icon]").forEach(button => button.addEventListener("click", () => { const i=list.find(x=>x.id===button.dataset.instanceIcon); if(i) changeInstanceIcon(i); }));
}

async function checkPackUpdates() {
  const candidates=instances().filter(i=>i.source==="Modrinth"||i.source==="CurseForge");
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
    try{const destination=await invoke<string|null>("plugin:dialog|save",{options:{title:"Instanz exportieren",defaultPath:`${instance.name}.${format==="modhaven"?"modhaven.":""}${extension}`,filters:[{name:label,extensions:[extension]}]}});if(!destination)return;if(format==="modhaven")await invoke("export_instance_archive",{instanceId:instance.id,destination});else await invoke("export_instance_pack",{instanceId:instance.id,destination,format});toast(`„${instance.name}“ wurde exportiert.`);}
    catch(error){toast(`Instanz konnte nicht exportiert werden: ${error}`);}
  });
}

async function importInstance(){
  try{
    const archivePath=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:"Modpack oder Instanz importieren",filters:[{name:"Modpack-Archive",extensions:["zip","mrpack"]}]}});
    if(!archivePath)return;
    const imported=await invoke<Instance>("import_instance_archive",{archivePath,curseforgeKey:localStorage.getItem(keyName)||""});
    save(instanceName,[...instances(),imported]);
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
  showModal(`<div class="modal-head"><span class="modal-symbol">⚙</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz-Einstellungen</h2><p>${esc(instance.name)} · benötigt mindestens Java ${required}. Automatisch nutzt Modhaven zuerst eine passende systemweite Java-Installation und lädt nur bei Bedarf eine eigene Laufzeit.</p><label class="field-label" for="instance-java">Java-Auswahl</label><select class="text-field" id="instance-java"><option value="">Automatisch auswählen</option></select><div class="path-picker java-picker"><span class="inline-note" id="java-selected-path">Automatische Auswahl</span><button class="button secondary" id="java-browse">Java-Datei auswählen</button></div><label class="auto-memory-option"><input id="instance-auto-memory" type="checkbox" ${instance.autoMemory!==false?"checked":""}><span><strong>Arbeitsspeicher automatisch anpassen</strong><small>Nutzt die Pack-Autorenempfehlung, falls vorhanden, sonst eine Empfehlung passend zum Systemspeicher.</small></span></label><div class="memory-guidance" id="memory-guidance">Erkenne Systemspeicher …</div><div class="form-columns memory-fields"><label><span class="field-label">Minimaler Arbeitsspeicher (MB)</span><input class="text-field" id="instance-min-memory" type="number" min="512" max="32768" step="512" value="${instance.minMemoryMb||1024}"></label><label><span class="field-label">Maximaler Arbeitsspeicher (MB)</span><input class="text-field" id="instance-max-memory" type="number" min="1024" max="65536" step="512" value="${instance.maxMemoryMb||4096}"></label></div><div class="display-settings"><label class="field-label" for="instance-display-mode">Anzeigemodus</label><select class="text-field" id="instance-display-mode"><option value="default" ${!instance.displayMode||instance.displayMode==="default"?"selected":""}>Minecraft-Einstellung verwenden</option><option value="fullscreen" ${instance.displayMode==="fullscreen"?"selected":""}>Vollbild</option><option value="windowed" ${instance.displayMode==="windowed"?"selected":""}>Fenstergröße festlegen</option></select><div class="form-columns display-size-fields"><label><span class="field-label">Breite (Pixel)</span><input class="text-field" id="instance-window-width" type="number" min="640" max="7680" step="80" value="${instance.windowWidth||1280}"></label><label><span class="field-label">Höhe (Pixel)</span><input class="text-field" id="instance-window-height" type="number" min="480" max="4320" step="60" value="${instance.windowHeight||720}"></label></div><div class="inline-note">Die feste Fenstergröße gilt nur im Fenstermodus und wird in den Minecraft-Optionen der Instanz gespeichert.</div></div><details class="launch-settings instance-launch-settings"><summary>Startbefehle und Umgebungsvariablen</summary><p class="inline-note">Diese Befehle gelten nur für diese Instanz. Umgebungsvariablen überschreiben globale Werte.</p><label class="field-label" for="instance-pre-command">Vor dem Spielstart</label><textarea class="text-field launch-command-field" id="instance-pre-command" placeholder="Optionaler Befehl">${esc(instance.preCommand||"")}</textarea><label class="field-label" for="instance-post-command">Nach dem Spielende</label><textarea class="text-field launch-command-field" id="instance-post-command" placeholder="Optionaler Befehl">${esc(instance.postCommand||"")}</textarea><label class="field-label" for="instance-wrapper-command">Wrapper für Minecraft</label><input class="text-field" id="instance-wrapper-command" placeholder="Programm und Argumente" value="${esc(instance.wrapperCommand||"")}"><label class="field-label" for="instance-environment">Umgebungsvariablen · eine pro Zeile</label><textarea class="text-field launch-command-field" id="instance-environment" placeholder="NAME=Wert">${esc(environmentVariablesToText(instance.environmentVariables))}</textarea><div class="inline-note">Befehle laufen mit deinen Benutzerrechten. Nur vertrauenswürdige Befehle eintragen.</div></details><div class="inline-note">Die Einstellungen gelten nur für diese Instanz.</div><div class="modal-actions"><button class="button quiet" id="instance-settings-cancel">Abbrechen</button><button class="button primary" id="instance-settings-save">Speichern</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#instance-settings-cancel")!.addEventListener("click",closeModal);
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
  const updateMemoryControls=()=>{maxMemory.disabled=autoMemory.checked;const max=Number(maxMemory.value)||autoRecommended;const warn=!autoMemory.checked&&max>detectedMemory.safeMaxMb;memoryGuidance.classList.toggle("warning",warn);if(warn)memoryGuidance.textContent=`Achtung: ${gb(max)} überschreiten Modhavens Schutzgrenze von ${gb(detectedMemory.safeMaxMb)} (${gb(detectedMemory.totalMb)} erkannt).`;
    else if(authorMemory)memoryGuidance.textContent=authorMemory>detectedMemory.safeMaxMb?`Pack-Autor empfiehlt ${gb(authorMemory)}. Wegen ${gb(detectedMemory.totalMb)} Systemspeicher begrenzt Modhaven die automatische Zuweisung auf ${gb(autoRecommended)}.`:`Pack-Autor empfiehlt ${gb(authorMemory)}. Modhaven weist automatisch ${gb(autoRecommended)} zu.`;
    else memoryGuidance.textContent=`Keine Pack-Autorenempfehlung gefunden. Erkannt: ${gb(detectedMemory.totalMb)} RAM · Systemempfehlung: ${gb(autoRecommended)}.`;};
  autoMemory.addEventListener("change",()=>{if(autoMemory.checked)maxMemory.value=String(autoRecommended);updateMemoryControls();});maxMemory.addEventListener("input",updateMemoryControls);
  void invoke<SystemMemory>("get_system_memory").then(memory=>{detectedMemory=memory;autoRecommended=authorMemory?Math.min(authorMemory,memory.safeMaxMb):memory.recommendedMb;if(autoMemory.checked)maxMemory.value=String(autoRecommended);updateMemoryControls();}).catch(()=>{memoryGuidance.textContent=authorMemory?`Pack-Autor empfiehlt ${gb(authorMemory)}.`:"Systemspeicher konnte nicht erkannt werden. Die automatische Einstellung nutzt 4 GB.";});
  if(!authorMemory&&(instance.source==="CurseForge"||instance.source==="Modrinth")&&instance.projectId){void invoke<number|null>("get_pack_memory_recommendation",{instanceId:instance.id,curseforgeKey:localStorage.getItem(keyName)||""}).then(memory=>{if(!memory)return;authorMemory=memory;instance.authorMemoryMb=memory;save(instanceName,instances().map(i=>i.id===instance.id?instance:i));autoRecommended=Math.min(authorMemory,detectedMemory.safeMaxMb);if(autoMemory.checked)maxMemory.value=String(autoRecommended);updateMemoryControls();}).catch(()=>{});}
  try{
    const installations=await invoke<JavaInstallation[]>("get_java_installations");
    select.innerHTML=`<option value="">Automatisch auswählen (Java ${required}+)</option>`+installations.map(java=>`<option value="${esc(java.path)}" ${java.major<required?"disabled":""}>Java ${java.major} · ${esc(java.version)} · ${esc(java.path)}${java.major<required?" (nicht kompatibel)":""}</option>`).join("");
    if(instance.javaPath&&!installations.some(j=>j.path===instance.javaPath))select.insertAdjacentHTML("beforeend",`<option value="${esc(instance.javaPath)}">Gespeichert: ${esc(instance.javaPath)}</option>`);
    select.value=instance.javaPath||"";
  }catch(error){select.innerHTML=`<option value="">Automatisch auswählen (Java ${required}+)</option>`;if(instance.javaPath)select.insertAdjacentHTML("beforeend",`<option value="${esc(instance.javaPath)}">Gespeicherte Auswahl</option>`);select.value=instance.javaPath||"";toast(`Java-Installationen konnten nicht geladen werden: ${error}`);}
  const updateJavaLabel=()=>{pathLabel.textContent=select.value?`Ausgewählt: ${select.value}`:`Automatische Auswahl · Java ${required}+`;};
  select.addEventListener("change",updateJavaLabel);updateJavaLabel();
  modalHost.querySelector("#java-browse")!.addEventListener("click",async()=>{
    try{const path=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:"Java-Programm auswählen"}});if(path){let option=Array.from(select.options).find(o=>o.value===path);if(!option){option=new Option(`Java-Datei · ${path}`,path);select.add(option);}select.value=path;updateJavaLabel();}}
    catch(error){toast(`Dateiauswahl konnte nicht geöffnet werden: ${error}`);}
  });
  modalHost.querySelector("#instance-settings-save")!.addEventListener("click",async()=>{
    const minMemoryMb=Number(modalHost.querySelector<HTMLInputElement>("#instance-min-memory")!.value);
    const maxMemoryMb=Number(modalHost.querySelector<HTMLInputElement>("#instance-max-memory")!.value);
    const autoMemoryEnabled=autoMemory.checked;
    const button=modalHost.querySelector<HTMLButtonElement>("#instance-settings-save")!;button.disabled=true;button.textContent="Speichere …";
    try{const preCommand=modalHost.querySelector<HTMLTextAreaElement>("#instance-pre-command")!.value;const postCommand=modalHost.querySelector<HTMLTextAreaElement>("#instance-post-command")!.value;const wrapperCommand=modalHost.querySelector<HTMLInputElement>("#instance-wrapper-command")!.value;const environmentVariables=parseEnvironmentVariables(modalHost.querySelector<HTMLTextAreaElement>("#instance-environment")!.value);const updated=await invoke<Instance>("save_instance_settings",{instanceId:instance.id,javaPath:select.value,minMemoryMb,maxMemoryMb,autoMemory:autoMemoryEnabled,preCommand,postCommand,wrapperCommand,environmentVariables,displayMode:displayMode.value,windowWidth:Number(displayWidth.value),windowHeight:Number(displayHeight.value)});save(instanceName,instances().map(i=>i.id===updated.id?updated:i));closeModal();render();toast("Instanz-Einstellungen gespeichert.");}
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
    try { const path=await invoke<string|null>("plugin:dialog|open",{options:{directory:true,multiple:false,title:"Modhaven-Speicherort auswählen",defaultPath:current}}); if(path) modalHost.querySelector<HTMLInputElement>("#storage-path")!.value=path; }
    catch(e){toast(`Ordnerauswahl konnte nicht geöffnet werden: ${e}`);}
  });
  modalHost.querySelector("#storage-scan")!.addEventListener("click", async () => {
    const scanButton=modalHost.querySelector<HTMLButtonElement>("#storage-scan")!;scanButton.disabled=true;scanButton.textContent="Suche …";
    try{
      const start=await invoke<string|null>("plugin:dialog|open",{options:{directory:true,multiple:false,title:"Laufwerk oder Ordner durchsuchen",defaultPath:current}});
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
    const file=await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:"Instanz-Icon auswählen",filters:[{name:"Bilddateien",extensions:["png","jpg","jpeg","webp","ico"]}]}});
    if(!file)return;
    const updated=await invoke<Instance>("set_instance_icon",{instanceId:instance.id,imagePath:file});
    save(instanceName,instances().map(i=>i.id===updated.id?updated:i)); render(); toast("Instanz-Icon wurde geändert.");
  } catch(e){toast(`Icon konnte nicht geändert werden: ${e}`);}
}

function sortList(items: Pack[]) {
  const mode = document.querySelector<HTMLSelectElement>("#sort")?.value || "relevance";
  const list = [...items];
  if (mode === "downloads") list.sort((a,b) => b.downloads - a.downloads);
  if (mode === "name") list.sort((a,b) => a.title.localeCompare(b.title, "de"));
  return list;
}
function sortResults() { renderCards(sortList(packs), "Keine Modpacks gefunden"); }

async function search() {
  const query = document.querySelector<HTMLInputElement>("#query")?.value.trim() || "";
  const version = document.querySelector<HTMLSelectElement>("#version")?.value || "";
  const loader = document.querySelector<HTMLSelectElement>("#loader")?.value || "";
  busy = true;
  const title = document.querySelector<HTMLElement>("#results-title"); if (title) title.textContent = query ? `Suchergebnisse für „${query}“` : "Beliebte Modpacks";
  renderCards([], "Modrinth und CurseForge werden durchsucht …");
  try {
    packs = await invoke<Pack[]>("search_packs", { query, version, loader, curseforgeKey: localStorage.getItem(keyName) || "" });
    document.querySelector<HTMLElement>("#result-count")!.textContent = `${packs.length} Ergebnisse`;
    if (!localStorage.getItem(keyName)) toast("CurseForge-Key verbinden, um beide Quellen gleichzeitig zu durchsuchen.");
    save("modhaven.savedPacks", packs);
  } catch (error) {
    packs = [];
    renderCards([], String(error || "Die Suche ist fehlgeschlagen."));
    toast("Suche fehlgeschlagen. Bitte prüfe deine Verbindung.");
  } finally { busy = false; renderCards(sortList(packs), "Keine passenden Modpacks gefunden"); }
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
function showDetails(pack: Pack) {
  storePack(pack);
  showModal(`<div class="modal-head"><span class="modal-source ${pack.source === "CurseForge" ? "orange" : "green"}">${esc(pack.source)}</span><button class="icon-button" id="modal-close">×</button></div><h2>${esc(pack.title)}</h2><p>${esc(pack.description || "Keine Beschreibung verfügbar.")}</p><div class="detail-stats"><div><span>Downloads</span><b>${fmt(pack.downloads)}</b></div><div><span>Minecraft</span><b>${esc(pack.version || "–")}</b></div><div><span>Loader</span><b>${esc(pack.loader || "–")}</b></div></div><div class="modal-actions split"><button class="button secondary" id="visit-provider">Anbieter-Seite öffnen</button><button class="button install-button" id="install-detail">Installieren</button></div><div class="inline-note">Die Anbieter-Seite wird in diesem Modhaven-Fenster geöffnet.</div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#visit-provider")!.addEventListener("click", () => { storePack(pack); localStorage.setItem("modhaven.returnFromProvider", "1"); closeModal(); window.location.assign(pack.url); });
  modalHost.querySelector("#install-detail")!.addEventListener("click", () => install(pack));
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
      save(instanceName, [...instances(), created]); closeModal(); render(); toast(`„${name}“ wurde erstellt. Du kannst jetzt Mods hinzufügen.`);
    } catch (error) { button.disabled = false; button.textContent = "Modpack erstellen"; toast(`Instanz konnte nicht erstellt werden: ${error}`); }
  });
}

async function manageMods(instance: Instance) {
  try{instance.mods=await invoke<InstalledMod[]>("list_instance_mods",{instanceId:instance.id});save(instanceName,instances().map(i=>i.id===instance.id?instance:i));}
  catch(error){toast(`Instanzinhalte konnten nicht geladen werden: ${error}`);return;}
  let activeKind = "mod";
  const labels: Record<string,string> = {mod:"Mods",resourcepack:"Ressourcenpakete",shader:"Shader"};
  showModal(`<div class="modal-head"><span class="modal-source green">${esc(instance.version)} · ${esc(instance.loader)} ${esc(instance.loaderVersion || "")}</span><button class="icon-button" id="modal-close">×</button></div><h2>Inhalte verwalten</h2><p>${esc(instance.name)} · Inhalte werden passend zu Minecraft ${esc(instance.version)} gesucht. Das Ausschalten einer Mod kann abhängige Mods oder Pack-Funktionen beeinträchtigen.</p>
    <div class="content-tabs">${Object.entries(labels).map(([id,label])=>`<button class="button secondary content-tab ${id===activeKind?"chosen":""}" data-kind="${id}">${label}</button>`).join("")}</div>
    <form class="mod-search" id="mod-search-form"><input class="text-field" id="mod-query" placeholder="${labels[activeKind]} suchen …"><button class="button primary">Suchen</button></form>
    <div class="mod-columns"><section><div class="mod-section-title">In deiner Instanz <span id="installed-count"></span></div><div class="mod-list" id="installed-mods"></div></section><section><div class="mod-section-title">Suchergebnisse <span id="mod-result-count"></span></div><div class="mod-list" id="mod-results"><div class="mod-empty">Suche nach einem Mod, den du hinzufügen möchtest.</div></div></section></div>`);
  modalHost.querySelector(".modal")!.classList.add("modal-wide");
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector<HTMLFormElement>("#mod-search-form")!.addEventListener("submit", event => { event.preventDefault(); searchMods(instance, modalHost.querySelector<HTMLInputElement>("#mod-query")!.value.trim(), activeKind); });
  modalHost.querySelectorAll<HTMLButtonElement>(".content-tab").forEach(tab => tab.addEventListener("click", () => { activeKind=tab.dataset.kind!; modalHost.querySelectorAll(".content-tab").forEach(t=>t.classList.toggle("chosen",t===tab)); const input=modalHost.querySelector<HTMLInputElement>("#mod-query")!; input.placeholder=`${labels[activeKind]} suchen …`; renderInstalledMods(instance, activeKind); }));
  renderInstalledMods(instance, activeKind);
}

function renderInstalledMods(instance: Instance, kind = "mod") {
  const host = modalHost.querySelector<HTMLElement>("#installed-mods"); if (!host) return;
  const content = instance.mods.filter(item => (item.kind || "mod") === kind);
  modalHost.querySelector("#installed-count")!.textContent = String(content.length);
  host.innerHTML = content.length ? content.map(mod => {const canChange=Boolean(mod.id&&(mod.source==="Modrinth"||mod.source==="CurseForge"));const enabled=mod.enabled!==false;return `<div class="mod-row installed-mod ${enabled?"":"mod-disabled"}"><div class="mod-avatar">${mod.icon?`<img src="${esc(mod.icon)}" alt="" onerror="this.style.display='none'">`:"⬡"}</div><div class="mod-row-info"><strong>${esc(mod.title)}</strong><span>${esc(mod.versionLabel || "Version unbekannt")} · ${esc(mod.fileName)}${enabled?"":" · Ausgeschaltet"}</span></div>${kind==="mod"?`<button class="button secondary toggle-mod" data-file="${esc(mod.fileName)}">${enabled?"Ausschalten":"Einschalten"}</button>`:""}${canChange?`<button class="button secondary change-version" data-file="${esc(mod.fileName)}">Version</button>`:""}<button class="icon-button remove-mod" data-file="${esc(mod.fileName)}" title="Entfernen">×</button></div>`;}).join("") : `<div class="mod-empty">Noch keine ${kind === "mod" ? "Mods" : kind === "shader" ? "Shader" : "Ressourcenpakete"} hinzugefügt.</div>`;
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

async function searchMods(instance: Instance, query: string, kind = "mod") {
  const host = modalHost.querySelector<HTMLElement>("#mod-results"); if (!host) return;
  if (!query) { host.innerHTML = `<div class="mod-empty">Gib einen Mod-Namen ein.</div>`; return; }
  host.innerHTML = `<div class="mod-empty">Suche auf Modrinth und CurseForge …</div>`;
  try {
    const results = await invoke<Pack[]>(kind === "mod" ? "search_mods" : "search_assets", kind === "mod" ? { query, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "" } : { query, version: instance.version, assetType: kind, curseforgeKey: localStorage.getItem(keyName) || "" });
    const installed = new Set(instance.mods.map(mod => `${mod.source}:${mod.id}`));
    const addable = results.filter(mod => !installed.has(key(mod)));
    modalHost.querySelector("#mod-result-count")!.textContent = String(addable.length);
    host.innerHTML = addable.length ? addable.map(mod => `<div class="mod-row"><div class="mod-avatar">${mod.icon ? `<img src="${esc(mod.icon)}" alt="" onerror="this.style.display='none'">` : "⬡"}</div><div class="mod-row-info"><strong>${esc(mod.title)}</strong><span>${esc(mod.source)} · ↓ ${fmt(mod.downloads)}${mod.version ? ` · ${esc(mod.version)}` : ""}</span></div><button class="button secondary add-mod" data-id="${esc(key(mod))}">＋</button></div>`).join("") : `<div class="mod-empty">Keine neuen passenden Mods gefunden.</div>`;
    host.querySelectorAll<HTMLButtonElement>(".add-mod").forEach(button => button.addEventListener("click", () => {
      const mod = addable.find(item => key(item) === button.dataset.id); if (mod) addMod(instance, mod, button, kind);
    }));
  } catch (error) { host.innerHTML = `<div class="mod-empty">${esc(error || "Die Mod-Suche ist fehlgeschlagen.")}</div>`; }
}

async function addMod(instance: Instance, mod: Pack, button: HTMLButtonElement, kind = "mod") {
  button.disabled = true; button.textContent = "…";
  try {
    const installed = await invoke<InstalledMod>("install_mod", { instanceId: instance.id, modProject: mod, version: instance.version, loader: instance.loader.toLowerCase(), curseforgeKey: localStorage.getItem(keyName) || "", kind, fileVersionId:"", versionLabel:"", replaceFile:"" });
    instance.mods.unshift(installed); save(instanceName, instances().map(item => item.id === instance.id ? instance : item));
    renderInstalledMods(instance, kind); button.closest(".mod-row")?.remove(); toast(`${mod.title} wurde hinzugefügt.`);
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

function install(pack: Pack) {
  storePack(pack);
  showModal(`<div class="modal-head"><span class="modal-symbol">⬇</span><button class="icon-button" id="modal-close">×</button></div><h2>Modpack installieren</h2><p><strong>${esc(pack.title)}</strong> wird heruntergeladen und als eigene Instanz eingerichtet. Danach kannst du zusätzliche Mods verwalten.</p><label class="field-label" for="pack-instance-name">Instanzname</label><input class="text-field" id="pack-instance-name" value="${esc(pack.title)}" maxlength="48"><label class="field-label" for="pack-release">Pack-Version</label><select class="text-field" id="pack-release"><option value="">Versionen werden geladen …</option></select><div class="modal-actions"><button class="button quiet" id="install-cancel">Abbrechen</button><button class="button primary" id="install-confirm">Herunterladen und installieren</button></div><div class="inline-note">${esc(pack.source)} · ${esc(pack.version || "Minecraft-Version aus dem Pack")}</div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click", closeModal);
  modalHost.querySelector("#install-cancel")!.addEventListener("click", closeModal);
  let releaseLoaded = false;
  let releases: {id:string;label:string;gameVersion:string;loader:string}[]=[];
  void invoke<{id:string;label:string;gameVersion:string;loader:string}[]>("get_pack_versions", { pack, curseforgeKey: localStorage.getItem(keyName) || "" }).then(loaded => {
    releases=loaded;
    const select = modalHost.querySelector<HTMLSelectElement>("#pack-release"); if (!select) return;
    select.innerHTML = loaded.map(r => `<option value="${esc(r.id)}">${esc(r.label)}${r.gameVersion ? ` · MC ${esc(r.gameVersion)}` : ""}${r.loader ? ` · ${esc(r.loader)}` : ""}</option>`).join(""); releaseLoaded = true;
  }).catch(error => { const select=modalHost.querySelector<HTMLSelectElement>("#pack-release"); if(select) select.innerHTML=`<option value="">${esc(String(error))}</option>`; });
  modalHost.querySelector("#install-confirm")!.addEventListener("click", async () => {
    const selectedRelease = modalHost.querySelector<HTMLSelectElement>("#pack-release")!.value;
    if (!releaseLoaded || !selectedRelease) { toast("Bitte warte, bis eine installierbare Pack-Version geladen wurde."); return; }
    const instanceLabel = modalHost.querySelector<HTMLInputElement>("#pack-instance-name")!.value.trim() || pack.title;
    const button = modalHost.querySelector<HTMLButtonElement>("#install-confirm")!; button.disabled = true; button.textContent = "Lade Pack-Dateien …";
    try {
      const packVersionLabel=releases.find(r=>r.id===selectedRelease)?.label||"";
      const installed = await invoke<Instance>("install_pack", { pack, instanceName: instanceLabel, curseforgeKey: localStorage.getItem(keyName) || "", packVersionId: selectedRelease, packVersionLabel });
      save(instanceName, [...instances(), installed]); closeModal(); activePage = "Meine Instanzen"; document.querySelectorAll(".nav-item").forEach(item => item.classList.toggle("active", item.getAttribute("data-page") === activePage)); render(); toast(`„${instanceLabel}“ wurde installiert.`);
    } catch (error) { button.disabled = false; button.textContent = "Erneut versuchen"; toast(`Installation fehlgeschlagen: ${error}`); }
  });
}

if (localStorage.getItem("modhaven.returnFromProvider") === "1") {
  localStorage.removeItem("modhaven.returnFromProvider");
  window.history.replaceState({}, "", "/");
}
render();
