// Seiten „Log“ und „Einstellungen“.
import { invoke } from "./errorlog";
import { openMicrosoftDialog } from "./account";
import { applyTheme, instances, closeToTray, currentTheme, environmentVariablesToText, esc, javaFolderExample, keyName, parseEnvironmentVariables, plain, syncCategories, themes, view } from "./core";
import { languageChoice, setLanguageChoice, tr } from "./i18n";
import { openStorageDialog } from "./instanceSettings";
import { createSkinViewer, detectSlim, drawCapeThumb } from "./skinviewer";
import { activePage } from "./state";
import { AuthStatus, JavaInstallation, LaunchSettings, MinecraftCape, MinecraftCosmetics, SkinLibraryItem, SkinViewer } from "./types";
import { toast, setupLinuxTools } from "./ui";

export async function renderLogPage() {
  view.innerHTML = `<div class="simple-heading"><div><div class="eyebrow">DIAGNOSE</div><h1>Log</h1><p>Alle Start- und Fehlermeldungen der App. Nützlich, wenn etwas hängen bleibt oder Java fehlt. Oben kannst du statt dem Modhaven-Log das Minecraft-Log einer Instanz anzeigen.</p></div><div class="instance-toolbar"><select id="log-source" class="log-source" aria-label="Log-Quelle"></select><button class="button secondary" id="log-copy">Kopieren</button><button class="button secondary" id="log-refresh">Aktualisieren</button><button class="button secondary" id="log-clear">Log leeren</button><button class="button secondary" id="log-open-folder">Ordner öffnen</button></div></div><div class="log-meta" id="log-path">Pfad wird geladen …</div><pre class="log-viewer" id="log-content">Log wird geladen …</pre>`;

  const content = view.querySelector<HTMLElement>("#log-content")!;
  const pathEl = view.querySelector<HTMLElement>("#log-path")!;

  const source = view.querySelector<HTMLSelectElement>("#log-source")!;
  const clearButton = view.querySelector<HTMLButtonElement>("#log-clear")!;
  source.innerHTML = `<option value="">Modhaven</option>${instances().map(item => `<option value="${esc(item.id)}">${esc(item.name)}</option>`).join("")}`;
  source.value = localStorage.getItem("modhaven.logSource") || "";
  if (source.value !== (localStorage.getItem("modhaven.logSource") || "")) source.value = "";
  let timer = 0;
  const load = async (quiet = false) => {
    const instanceId = source.value;
    clearButton.hidden = Boolean(instanceId);
    if (!quiet) content.textContent = tr("Log wird geladen …");
    try {
      const [text, path] = await Promise.all(instanceId
        ? [invoke<string>("read_instance_log", { instanceId }), invoke<string>("get_instance_log_path", { instanceId })]
        : [invoke<string>("read_log"), invoke<string>("get_log_path")]);
      if (source.value !== instanceId) return;
      const atEnd = content.scrollTop + content.clientHeight >= content.scrollHeight - 40;
      pathEl.textContent = path || "Kein Log-Pfad";
      const empty = instanceId ? "Noch kein Log für diese Instanz. Starte sie, dann erscheinen hier die Meldungen von Minecraft." : "Noch keine Einträge. Starte eine Instanz, dann erscheinen hier die Meldungen.";
      content.textContent = text.trim() ? text : tr(empty);
      if (!quiet || atEnd) content.scrollTop = content.scrollHeight;
    } catch (e) {
      content.textContent = `${tr("Log konnte nicht geladen werden: {}").replace("{}", "")}\n${e}`;
    }
  };

  const poll = () => { window.clearTimeout(timer); if (activePage !== "Log") return; timer = window.setTimeout(async () => { if (source.value) await load(true); poll(); }, 2500); };
  source.addEventListener("change", () => { localStorage.setItem("modhaven.logSource", source.value); void load(); });
  view.querySelector("#log-copy")!.addEventListener("click", async () => { try { await navigator.clipboard.writeText(content.textContent || ""); toast("Log kopiert."); } catch { toast("Kopieren nicht möglich. Markiere den Text und kopiere ihn von Hand."); } });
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
      if (source.value) await invoke("open_instance_log_folder", { instanceId: source.value }); else await invoke("open_log_folder");
    } catch (e) {
      toast(`Ordner konnte nicht geöffnet werden: ${e}`);
    }
  });

  void load(); poll();
}

export async function renderSettingsPage(){
  let accountStatus:AuthStatus|null=null;
  view.innerHTML=`<div class="simple-heading"><div><div class="eyebrow">MODHAVEN ANPASSEN</div><h1>Einstellungen</h1><p>Anbieter-Zugänge, Microsoft-Konto und erweiterte Speicheroptionen.</p></div></div><div class="settings-layout"><section class="settings-section settings-wide"><div class="settings-section-heading"><span class="settings-mark">◐</span><div><h2>Design</h2><p>Wähle die Farbe der Oberfläche. Die Auswahl gilt sofort und wird gespeichert.</p></div></div><div class="theme-grid">${themes.map(theme=>`<button class="theme-swatch ${currentTheme()===theme.id?"chosen":""}" data-theme-choice="${theme.id}"><i style="background:hsl(${theme.hue} ${theme.id==="gray"?"9":"62"}% 66%)"></i>${theme.name}</button>`).join("")}</div><div class="language-row"><label for="language-select">Sprache der Oberfläche</label><select id="language-select"><option value="auto">Automatisch (Systemsprache)</option><option value="de">Deutsch</option><option value="en">English</option></select></div></section><details class="settings-section settings-category" data-category="account"><summary class="settings-section-heading"><span class="settings-mark">⇄</span><div><h2>Konto und Anbieter</h2><p>Microsoft-Konto und CurseForge-Schlüssel. Deine Zugangsdaten bleiben lokal auf diesem Gerät.</p></div></summary><div class="settings-item"><div class="settings-item-copy"><strong>CurseForge API-Key</strong><span>Für Suche, Pack-Details und Downloads auf CurseForge.</span></div><div class="settings-control"><input class="text-field" id="settings-curseforge-key" type="password" autocomplete="off" placeholder="API-Key einfügen" value="${esc(localStorage.getItem(keyName)||"")}"><button class="button primary" id="settings-save-key">Speichern</button></div></div><div class="settings-item"><div class="settings-item-copy"><strong>Microsoft-Konto</strong><span id="settings-account-state">Verbindungsstatus wird geladen …</span></div><div class="settings-actions"><button class="button secondary" id="settings-account-action">Konto verbinden</button></div></div></details><details class="settings-section settings-category" data-category="skin"><summary class="settings-section-heading"><span class="settings-mark">☺</span><div><h2>Skin und Cape</h2><p>Aussehen deines Minecraft-Kontos und Skin-Bibliothek.</p></div></summary><div class="settings-item cosmetics-manager"><div class="settings-item-copy"><strong>Minecraft-Skin und Cape</strong><span>Lade deinen aktuellen Java-Skin und wähle ein Cape aus deinem Konto.</span></div><div class="cosmetics-preview"><canvas id="cosmetics-skin-preview" class="skin-3d" width="300" height="456" aria-label="3D-Vorschau deines Skins" hidden></canvas><span id="cosmetics-skin-empty">Kein Skin geladen</span><div><strong id="cosmetics-skin-name">Minecraft-Profil</strong><small id="cosmetics-cape-name">Cape wird noch nicht geladen</small></div></div><div class="cosmetics-controls"><label class="select-wrap"><span>SKIN-MODELL</span><select id="cosmetics-skin-variant" class="text-field"><option value="classic">Steve (Classic)</option><option value="slim">Alex (Slim)</option></select></label><button class="button secondary" id="cosmetics-change-skin" disabled>Skin-PNG auswählen</button><label class="select-wrap"><span>VERFÜGBARES CAPE</span><select id="cosmetics-cape" class="text-field" disabled><option value="">Kein Cape</option></select></label><div class="settings-actions"><button class="button secondary" id="cosmetics-apply-cape" disabled>Cape anlegen</button><button class="button secondary" id="cosmetics-hide-cape" disabled>Cape ausblenden</button><button class="button quiet" id="cosmetics-refresh" disabled>Aktualisieren</button></div></div><div class="account-test-result" id="cosmetics-result">Melde dich mit deinem Microsoft-Konto an, um Skin und Capes zu verwalten. Eigene Capes können nicht hochgeladen werden.</div><div class="skin-library"><div class="skin-library-head"><strong>Skin-Bibliothek</strong><span>Speichere mehrere Skins und wechsle mit einem Klick.</span><div class="settings-actions"><button class="button secondary" id="skin-lib-add">Skin hinzufügen</button><button class="button secondary" id="skin-lib-save-current" disabled>Aktuellen Skin speichern</button></div></div><div class="skin-grid" id="skin-grid"></div><div class="cape-head"><strong>Capes</strong></div><div class="cape-grid" id="cape-grid"></div></div></div></details><details class="settings-section settings-category" data-category="storage"><summary class="settings-section-heading"><span class="settings-mark">J</span><div><h2>Speicherort und Java</h2><p>Wo deine Daten liegen und welche Java-Installationen genutzt werden.</p></div></summary><div class="settings-item"><div class="settings-item-copy"><strong>Modhaven-Datenordner</strong><span>Hier liegen deine Instanzen, Mods, Ressourcenpakete, Shader und verwaltete Java-Versionen.</span></div><div class="settings-control"><input class="text-field" id="settings-storage-path" readonly value="Lade Speicherort …"><button class="button secondary" id="settings-change-storage">Ordner ändern …</button></div></div><div class="inline-note">Der Wechsel öffnet einen Systemdialog und verschiebt deine vorhandenen Instanzdaten.</div><div id="java-settings"><span class="field-label">Java</span><p class="inline-note">Modhaven wählt für jede Minecraft-Version automatisch die passende Java-Version. Gib hier den Ordner an, in dem deine Java-Installationen liegen (z. B. der Ordner „java_versions“ der Modrinth-App). Du musst Java dann nicht mehr pro Instanz einstellen.</p><label class="field-label" for="java-folder">Java-Ordner</label><div class="path-picker"><input class="text-field" id="java-folder" placeholder="${javaFolderExample}"><button class="button secondary" id="java-folder-browse">Wählen …</button><button class="button primary" id="java-folder-save">Speichern</button></div><p class="inline-note" id="java-folder-info">Java wird gesucht …</p></div></details><details class="settings-section settings-category" data-category="launch"><summary class="settings-section-heading"><span class="settings-mark">▶</span><div><h2>Startoptionen</h2><p>Globale Startbefehle und Umgebungsvariablen</p></div></summary><p class="inline-note">Diese Werte gelten für alle Instanzen. Instanzwerte überschreiben globale Umgebungsvariablen. Befehle werden mit deinen Windows- bzw. Linux/macOS-Benutzerrechten ausgeführt.</p><label class="field-label" for="global-pre-command">Vor dem Spielstart</label><textarea class="text-field launch-command-field" id="global-pre-command" placeholder="Optionaler Befehl"></textarea><label class="field-label" for="global-post-command">Nach dem Spielende</label><textarea class="text-field launch-command-field" id="global-post-command" placeholder="Optionaler Befehl"></textarea><label class="field-label" for="global-java-args">Zusätzliche Java-Argumente</label><input class="text-field" id="global-java-args" placeholder="z. B. -XX:+UseZGC -Dfoo=bar (gilt für alle Instanzen)" autocomplete="off" spellcheck="false"><label class="field-label" for="global-wrapper-command">Wrapper für Minecraft</label><input class="text-field" id="global-wrapper-command" placeholder="z. B. mangohud (Programm und Argumente)"><div class="linux-tools" hidden><label class="auto-memory-option"><input id="global-mangohud" type="checkbox"><span><strong>MangoHud</strong><small>Zeigt im Spiel Bildrate und Auslastung an.</small></span></label><label class="auto-memory-option"><input id="global-gamemode" type="checkbox"><span><strong>GameMode</strong><small>Stellt das System beim Spielen auf Leistung.</small></span></label></div><label class="field-label" for="global-environment">Umgebungsvariablen · eine pro Zeile</label><textarea class="text-field launch-command-field" id="global-environment" placeholder="NAME=Wert"></textarea><div class="inline-note">Reihenfolge: globaler Vorbefehl → Instanz-Vorbefehl → Spiel → Instanz-Nachbefehl → globaler Nachbefehl. Verfügbare Kontextvariablen: MODHAVEN_INSTANCE_ID, MODHAVEN_INSTANCE_NAME, MODHAVEN_INSTANCE_PATH, MODHAVEN_GAME_VERSION, MODHAVEN_MODLOADER.</div><div class="settings-actions launch-save"><button class="button primary" id="global-launch-save">Startoptionen speichern</button></div></details><details class="settings-section settings-category" data-category="sync"><summary class="settings-section-heading"><span class="settings-mark">⇆</span><div><h2>Minecraft-Abgleich</h2><p>Minecraft-Einstellungen zwischen Instanzen abgleichen</p></div></summary><div class="sync-grid">${syncCategories.map(([id,label])=>`<label><input type="checkbox" data-sync-category="${id}">${label}</label>`).join("")}</div><div class="inline-note">Gilt nur für Instanzen, bei denen der Abgleich in den Instanz-Einstellungen eingeschaltet ist. Nach dem Spielen merkt sich Modhaven die gewählten Werte, beim nächsten Start einer anderen Instanz werden sie übernommen. Minecraft vor und ab 1.13 speichert Tasten unterschiedlich, deshalb werden die beiden Gruppen getrennt abgeglichen.</div></details><details class="settings-section settings-category" data-category="app"><summary class="settings-section-heading"><span class="settings-mark">⚙</span><div><h2>App-Verhalten</h2><p>Systemablage, Discord-Status, Links und Ausblenden beim Spielen.</p></div></summary><div class="settings-item"><div class="settings-item-copy"><strong>Beim Schließen in die Systemablage</strong><span>Modhaven läuft im Hintergrund weiter. Über das Symbol in der Systemablage öffnest oder beendest du es.</span></div><div class="settings-actions"><label class="tray-option"><input type="checkbox" id="settings-close-tray"> Aktiv</label></div></div><label class="auto-memory-option"><input id="discord-rpc" type="checkbox"><span><strong>Discord-Status anzeigen</strong><small>Zeigt in Discord „Spielt Instanzname“ mit Minecraft-Version und Spielzeit, solange Minecraft läuft. Discord muss geöffnet sein.</small></span></label><label class="auto-memory-option link-handler-option" hidden><input data-link-handler="curseforge" type="checkbox"><span><strong>curseforge://-Links mit Modhaven öffnen</strong><small>Nur Windows: Der Knopf „Installieren“ auf curseforge.com im Browser öffnet dann Modhaven. Aus lassen, wenn du die CurseForge-App benutzt. In Modhaven selbst funktionieren die Knöpfe immer.</small></span></label><label class="auto-memory-option link-handler-option" hidden><input data-link-handler="modrinth" type="checkbox"><span><strong>modrinth://-Links mit Modhaven öffnen</strong><small>Nur Windows: Der Knopf „Installieren“ auf modrinth.com im Browser öffnet dann Modhaven. Aus lassen, wenn du die Modrinth-App benutzt. In Modhaven selbst funktionieren die Knöpfe immer.</small></span></label><label class="auto-memory-option hide-launcher-option"><input id="hide-launcher-while-playing" type="checkbox"><span><strong>Modhaven während des Spielens ausblenden</strong><small>Das Fenster erscheint automatisch wieder, wenn Minecraft geschlossen wird.</small></span></label></details></div>`;
  try{
    const status=await invoke<AuthStatus>("get_auth_status");accountStatus=status;if(activePage!=="Einstellungen")return;
    const accountState=view.querySelector<HTMLElement>("#settings-account-state");if(accountState)accountState.textContent=status.profile?`Angemeldet als ${status.profile.name}`:status.connected?"Microsoft-Konto gespeichert":"Nicht angemeldet";
    const accountAction=view.querySelector<HTMLButtonElement>("#settings-account-action");if(accountAction)accountAction.textContent=status.connected?"Kontodetails":"Microsoft anmelden";
    for(const selector of ["#cosmetics-change-skin","#cosmetics-cape","#cosmetics-apply-cape","#cosmetics-hide-cape","#cosmetics-refresh"]){const control=view.querySelector<HTMLButtonElement|HTMLSelectElement>(selector);if(control)control.disabled=!status.connected;}
    if(!status.connected){const result=view.querySelector<HTMLElement>("#cosmetics-result");if(result)result.textContent="Melde dich mit deinem Microsoft-Konto an, um Skin und Capes zu verwalten. Eigene Capes können nicht hochgeladen werden.";}
  }catch(e){const target=view.querySelector<HTMLElement>("#settings-account-state");if(target)target.textContent=`Status konnte nicht geladen werden: ${e}`;}
  try{const path=await invoke<string>("get_storage_location");const field=view.querySelector<HTMLInputElement>("#settings-storage-path");if(field)field.value=plain(path);}catch(e){const field=view.querySelector<HTMLInputElement>("#settings-storage-path");if(field)field.value=String(e);}
  try{const settings=await invoke<LaunchSettings>("get_global_launch_settings");if(activePage!="Einstellungen")return;view.querySelector<HTMLTextAreaElement>("#global-pre-command")!.value=settings.preCommand||"";view.querySelector<HTMLTextAreaElement>("#global-post-command")!.value=settings.postCommand||"";view.querySelector<HTMLInputElement>("#global-wrapper-command")!.value=settings.wrapperCommand||"";view.querySelector<HTMLInputElement>("#global-java-args")!.value=settings.javaArgs||"";view.querySelector<HTMLTextAreaElement>("#global-environment")!.value=environmentVariablesToText(settings.environmentVariables);view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.checked=Boolean(settings.hideWindowWhenGameRuns);view.querySelector<HTMLInputElement>("#global-mangohud")!.checked=Boolean(settings.mangohud);view.querySelector<HTMLInputElement>("#global-gamemode")!.checked=Boolean(settings.gamemode);void setupLinuxTools(view);}catch(e){toast(`Globale Startoptionen konnten nicht geladen werden: ${e}`);}
  if(activePage!=="Einstellungen")return;
  {
    // Welche Kategorien offen sind, merkt sich die Seite.
    const storageKey="modhaven.openSettings";
    let open:string[]=["account"];
    try{const saved=JSON.parse(localStorage.getItem(storageKey)||"null");if(Array.isArray(saved))open=saved;}catch{/* Standard */}
    const categories=[...view.querySelectorAll<HTMLDetailsElement>(".settings-category")];
    categories.forEach(category=>{category.open=open.includes(category.dataset.category!);category.addEventListener("toggle",()=>{try{localStorage.setItem(storageKey,JSON.stringify(categories.filter(item=>item.open).map(item=>item.dataset.category)));}catch{/* Speicher voll */}});});
  }
  // Wirkt sofort: der Knopf „Startoptionen speichern“ steht in einer anderen Kategorie.
  view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.addEventListener("change",async event=>{const box=event.currentTarget as HTMLInputElement;try{const settings=await invoke<LaunchSettings>("get_global_launch_settings");await invoke("save_global_launch_settings",{settings:{...settings,hideWindowWhenGameRuns:box.checked}});}catch(error){box.checked=!box.checked;toast(`Konnte nicht speichern: ${error}`);}});
  view.querySelector("#settings-save-key")!.addEventListener("click",()=>{const value=view.querySelector<HTMLInputElement>("#settings-curseforge-key")!.value.trim();if(value)localStorage.setItem(keyName,value);else localStorage.removeItem(keyName);toast(value?"CurseForge-Key gespeichert.":"CurseForge-Key entfernt.");});
  {const languageSelect=view.querySelector<HTMLSelectElement>("#language-select");if(languageSelect){languageSelect.value=languageChoice();languageSelect.addEventListener("change",()=>{setLanguageChoice(languageSelect.value);location.reload();});}}
  view.querySelectorAll<HTMLButtonElement>("[data-theme-choice]").forEach(button=>button.addEventListener("click",()=>{applyTheme(button.dataset.themeChoice||"green");view.querySelectorAll("[data-theme-choice]").forEach(other=>other.classList.toggle("chosen",other===button));}));
  void invoke<string[]>("get_options_sync").then(active=>{view.querySelectorAll<HTMLInputElement>("[data-sync-category]").forEach(box=>{box.checked=active.includes(box.dataset.syncCategory||"");});}).catch(()=>{});
  view.querySelectorAll<HTMLInputElement>("[data-sync-category]").forEach(box=>box.addEventListener("change",()=>{const categories=[...view.querySelectorAll<HTMLInputElement>("[data-sync-category]")].filter(item=>item.checked).map(item=>item.dataset.syncCategory||"");void invoke("set_options_sync",{categories}).catch(error=>toast(String(error)));}));
  void invoke<boolean>("get_discord_rpc").then(enabled=>{const box=view.querySelector<HTMLInputElement>("#discord-rpc");if(box)box.checked=enabled;}).catch(()=>{});
  view.querySelector<HTMLInputElement>("#discord-rpc")?.addEventListener("change",event=>{const box=event.currentTarget as HTMLInputElement;void invoke("set_discord_rpc",{enabled:box.checked}).catch(error=>{box.checked=!box.checked;toast(String(error));});});
  view.querySelectorAll<HTMLInputElement>("[data-link-handler]").forEach(box=>{
    const scheme=box.dataset.linkHandler!;
    if(navigator.userAgent.includes("Windows"))box.closest<HTMLElement>("label")!.hidden=false;
    void invoke<boolean>("get_link_handler",{scheme}).then(enabled=>{box.checked=enabled;}).catch(()=>{});
    box.addEventListener("change",()=>{void invoke("set_link_handler",{scheme,enabled:box.checked}).catch(error=>{box.checked=!box.checked;toast(String(error));});});
  });
  view.querySelector("#global-launch-save")!.addEventListener("click",async()=>{const button=view.querySelector<HTMLButtonElement>("#global-launch-save")!;button.disabled=true;try{const settings:LaunchSettings={preCommand:view.querySelector<HTMLTextAreaElement>("#global-pre-command")!.value,postCommand:view.querySelector<HTMLTextAreaElement>("#global-post-command")!.value,wrapperCommand:view.querySelector<HTMLInputElement>("#global-wrapper-command")!.value,javaArgs:view.querySelector<HTMLInputElement>("#global-java-args")!.value,environmentVariables:parseEnvironmentVariables(view.querySelector<HTMLTextAreaElement>("#global-environment")!.value),hideWindowWhenGameRuns:view.querySelector<HTMLInputElement>("#hide-launcher-while-playing")!.checked,mangohud:view.querySelector<HTMLInputElement>("#global-mangohud")!.checked,gamemode:view.querySelector<HTMLInputElement>("#global-gamemode")!.checked};await invoke("save_global_launch_settings",{settings});toast("Globale Startoptionen gespeichert.");}catch(e){toast(`Konnte nicht speichern: ${e}`);}finally{button.disabled=false;}});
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
