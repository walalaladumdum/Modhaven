// Instanz-Einstellungen, Speicherort, Modpack-Verknüpfung, Export, neue Instanz.
import { invoke } from "./errorlog";
import { environmentVariablesToText, esc, gbToMb, instanceName, instances, keyName, mbToGb, modalHost, parseEnvironmentVariables, save } from "./core";
import { tr } from "./i18n";
import { confirmDeleteInstance, groupMap, groupOf, renderInstances, setGroup } from "./instances";
import { prepareInstance } from "./launch";
import { packUpdateStates } from "./state";
import { Instance, JavaInstallation, Pack, PackUpdate, StorageCandidate, SystemMemory } from "./types";
import { closeModal, showModal, toast, setupLinuxTools } from "./ui";
import { render } from "./views";

export function linkPackDialog(instance:Instance){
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

export async function checkPackUpdates() {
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

export async function exportInstance(instance:Instance){
  showModal(`<div class="modal-head"><span class="modal-symbol">⇧</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz exportieren</h2><p>Wähle ein Format, das zu deinem Ziel passt. Die Moddateien werden mit exportiert, damit die Instanz auch ohne Kontozugang zu den ursprünglichen Quellen nutzbar bleibt.</p><label class="field-label" for="instance-export-format">Exportformat</label><select class="text-field" id="instance-export-format"><option value="modhaven">Modhaven-Archiv (.zip)</option><option value="curseforge">CurseForge-Format (.zip)</option><option value="modrinth">Modrinth-Format (.mrpack)</option></select><div class="modal-actions"><button class="button quiet" id="export-cancel">Abbrechen</button><button class="button primary" id="export-confirm">Weiter …</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);modalHost.querySelector("#export-cancel")!.addEventListener("click",closeModal);
  modalHost.querySelector("#export-confirm")!.addEventListener("click",async()=>{
    const format=modalHost.querySelector<HTMLSelectElement>("#instance-export-format")!.value;closeModal();
    const extension=format==="modrinth"?"mrpack":"zip";const label=format==="modhaven"?"Modhaven-Instanz":format==="curseforge"?"CurseForge-Modpack":"Modrinth-Modpack";
    try{const destination=await invoke<string|null>("plugin:dialog|save",{options:{title:tr("Instanz exportieren"),defaultPath:`${instance.name}.${format==="modhaven"?"modhaven.":""}${extension}`,filters:[{name:tr(label),extensions:[extension]}]}});if(!destination)return;if(format==="modhaven")await invoke("export_instance_archive",{instanceId:instance.id,destination});else await invoke("export_instance_pack",{instanceId:instance.id,destination,format});toast(`„${instance.name}“ wurde exportiert.`);}
    catch(error){toast(`Instanz konnte nicht exportiert werden: ${error}`);}
  });
}

export function requiredJavaMajor(version:string){
  const parts=version.split(".").map(Number);const minor=parts[1]||0;const patch=parts[2]||0;
  if((parts[0]||1)>=26)return 25;
  if(minor>=21||(minor===20&&patch>=5))return 21;
  if(minor>=18)return 17;
  if(minor===17)return 16;
  return 8;
}

export async function configureInstance(instance:Instance){
  const required=requiredJavaMajor(instance.version);
  showModal(`<div class="modal-head"><span class="modal-symbol">⚙</span><button class="icon-button" id="modal-close">×</button></div><h2>Instanz-Einstellungen</h2><p>${esc(instance.name)} · benötigt mindestens Java ${required}. Automatisch nutzt Modhaven zuerst eine passende systemweite Java-Installation und lädt nur bei Bedarf eine eigene Laufzeit.</p><label class="field-label" for="instance-java">Java-Auswahl</label><select class="text-field" id="instance-java"><option value="">Automatisch auswählen</option></select><div class="path-picker java-picker"><span class="inline-note" id="java-selected-path">Automatische Auswahl</span><button class="button secondary" id="java-browse">Java-Datei auswählen</button></div><input id="instance-auto-memory" type="checkbox" hidden><div class="memory-guidance" id="memory-guidance">Erkenne Systemspeicher …</div><div class="form-columns memory-fields"><label><span class="field-label">Maximaler Arbeitsspeicher (GB)</span><input class="text-field" id="instance-max-memory" type="number" min="1" max="64" step="0.5" value="${mbToGb(instance.maxMemoryMb||4096)}"></label></div><div class="display-settings"><label class="field-label" for="instance-display-mode">Anzeigemodus</label><select class="text-field" id="instance-display-mode"><option value="default" ${!instance.displayMode||instance.displayMode==="default"?"selected":""}>Minecraft-Einstellung verwenden</option><option value="fullscreen" ${instance.displayMode==="fullscreen"?"selected":""}>Vollbild</option><option value="windowed" ${instance.displayMode==="windowed"?"selected":""}>Fenstergröße festlegen</option></select><div class="form-columns display-size-fields"><label><span class="field-label">Breite (Pixel)</span><input class="text-field" id="instance-window-width" type="number" min="640" max="7680" step="80" value="${instance.windowWidth||1280}"></label><label><span class="field-label">Höhe (Pixel)</span><input class="text-field" id="instance-window-height" type="number" min="480" max="4320" step="60" value="${instance.windowHeight||720}"></label></div><div class="inline-note">Die feste Fenstergröße gilt nur im Fenstermodus und wird in den Minecraft-Optionen der Instanz gespeichert.</div></div><details class="launch-settings instance-launch-settings"><summary>Startbefehle und Umgebungsvariablen</summary><p class="inline-note">Diese Befehle gelten nur für diese Instanz. Umgebungsvariablen überschreiben globale Werte.</p><label class="field-label" for="instance-pre-command">Vor dem Spielstart</label><textarea class="text-field launch-command-field" id="instance-pre-command" placeholder="Optionaler Befehl">${esc(instance.preCommand||"")}</textarea><label class="field-label" for="instance-post-command">Nach dem Spielende</label><textarea class="text-field launch-command-field" id="instance-post-command" placeholder="Optionaler Befehl">${esc(instance.postCommand||"")}</textarea><label class="field-label" for="instance-java-args">Zusätzliche Java-Argumente</label><input class="text-field" id="instance-java-args" placeholder="Nur für diese Instanz – werden nach den globalen angehängt" value="${esc(instance.javaArgs||"")}" autocomplete="off" spellcheck="false"><label class="field-label" for="instance-wrapper-command">Wrapper für Minecraft</label><input class="text-field" id="instance-wrapper-command" placeholder="Programm und Argumente" value="${esc(instance.wrapperCommand||"")}"><div class="linux-tools" hidden><label class="auto-memory-option"><input id="instance-mangohud" type="checkbox"${instance.mangohud?" checked":""}><span><strong>MangoHud</strong><small>Zeigt im Spiel Bildrate und Auslastung an.</small></span></label><label class="auto-memory-option"><input id="instance-gamemode" type="checkbox"${instance.gamemode?" checked":""}><span><strong>GameMode</strong><small>Stellt das System beim Spielen auf Leistung.</small></span></label></div><label class="field-label" for="instance-environment">Umgebungsvariablen · eine pro Zeile</label><textarea class="text-field launch-command-field" id="instance-environment" placeholder="NAME=Wert">${esc(environmentVariablesToText(instance.environmentVariables))}</textarea><div class="inline-note">Befehle laufen mit deinen Benutzerrechten. Nur vertrauenswürdige Befehle eintragen.</div></details><label class="auto-memory-option"><input id="instance-sync-options" type="checkbox" ${instance.syncOptions?"checked":""}><span><strong>Minecraft-Einstellungen abgleichen</strong><small>Übernimmt die unter Einstellungen gewählten Optionen (z. B. Steuerung, Grafik) aus anderen Instanzen und gibt eigene Änderungen nach dem Spielen weiter.</small></span></label><div class="instance-manage"><span class="field-label">Instanz verwalten</span><label class="field-label" for="manage-group">Gruppe</label><input class="text-field" id="manage-group" list="manage-group-list" placeholder="Keine Gruppe" value="${esc(groupOf(instance.id))}"><datalist id="manage-group-list">${[...new Set(Object.values(groupMap()))].map(name=>`<option value="${esc(name)}"></option>`).join("")}</datalist><div class="manage-buttons"><button class="button secondary" id="manage-folder">Ordner öffnen</button><button class="button secondary" id="manage-shortcut" title="Legt auf dem Desktop eine Verknüpfung an, die diese Instanz direkt startet">Desktop-Verknüpfung</button><button class="button secondary" id="manage-link" title="Optional: Verbindet die Instanz mit einem Modpack auf Modrinth oder CurseForge, damit nach Updates gesucht werden kann.">Modpack verknüpfen</button><button class="button secondary" id="manage-export">Exportieren</button><button class="button secondary danger" id="manage-delete">Löschen</button></div></div><div class="inline-note">Die Einstellungen gelten nur für diese Instanz.</div><div class="modal-actions"><button class="button quiet" id="instance-settings-cancel">Abbrechen</button><button class="button primary" id="instance-settings-save">Speichern</button></div>`);
  modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal);
  modalHost.querySelector("#instance-settings-cancel")!.addEventListener("click",closeModal);
  void setupLinuxTools(modalHost);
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
    try{const preCommand=modalHost.querySelector<HTMLTextAreaElement>("#instance-pre-command")!.value;const postCommand=modalHost.querySelector<HTMLTextAreaElement>("#instance-post-command")!.value;const wrapperCommand=modalHost.querySelector<HTMLInputElement>("#instance-wrapper-command")!.value;const javaArgs=modalHost.querySelector<HTMLInputElement>("#instance-java-args")!.value;const environmentVariables=parseEnvironmentVariables(modalHost.querySelector<HTMLTextAreaElement>("#instance-environment")!.value);const updated=await invoke<Instance>("save_instance_settings",{instanceId:instance.id,javaPath:select.value,minMemoryMb,maxMemoryMb,autoMemory:autoMemoryEnabled,preCommand,postCommand,wrapperCommand,javaArgs,environmentVariables,mangohud:modalHost.querySelector<HTMLInputElement>("#instance-mangohud")!.checked,gamemode:modalHost.querySelector<HTMLInputElement>("#instance-gamemode")!.checked,displayMode:displayMode.value,windowWidth:Number(displayWidth.value),windowHeight:Number(displayHeight.value),syncOptions:modalHost.querySelector<HTMLInputElement>("#instance-sync-options")!.checked});save(instanceName,instances().map(i=>i.id===updated.id?updated:i));closeModal();render();toast("Instanz-Einstellungen gespeichert.");}
    catch(error){button.disabled=false;button.textContent="Erneut versuchen";toast(String(error));}
  });
}

export async function openStorageDialog() {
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

export function createInstanceDialog() {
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
