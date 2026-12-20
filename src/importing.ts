// Import und Installation von Modpacks.
import { invoke } from "@tauri-apps/api/core";
import { esc, instanceName, instances, keyName, modalHost, save } from "./core";
import { fmtBytes, storePack } from "./discover";
import { tr } from "./i18n";
import { openBlockedModsDialog, prepareInstance } from "./launch";
import { activePage, minecraftVersionsCache, setActivePage, setImportProgress, setMinecraftVersionsCache, setPackProgressHandler, setPackUpdateStates } from "./state";
import { ImportCandidate, Instance, Pack, PackProgress } from "./types";
import { closeModal, showModal, toast } from "./ui";
import { render } from "./views";

export function packProgressMarkup(){
  return `<div class="pack-progress" id="pack-progress"><p class="inline-note" id="pack-progress-text">Starte …</p><div class="launch-bar"><i id="pack-progress-bar" class="indeterminate" style="width:35%"></i></div></div>`;
}

export function renderPackProgress(progress:PackProgress){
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

export async function runBulkImport(chosen:ImportCandidate[]){
  showModal(`<div class="modal-head"><span class="modal-symbol">⇪</span></div><h2>Instanzen werden importiert …</h2><p class="inline-note" id="bulk-title">Starte …</p><div class="pack-progress"><p class="inline-note" id="bulk-text"></p><div class="launch-bar"><i id="bulk-bar" style="width:0%"></i></div></div>`);
  const done:string[]=[];const failed:string[]=[];
  for(let index=0;index<chosen.length;index++){
    const c=chosen[index];
    const title=modalHost.querySelector<HTMLElement>("#bulk-title");
    if(title)title.textContent=`Instanz ${index+1} von ${chosen.length}: ${c.name}`;
    setImportProgress(({copied,total})=>{
      const percent=total>0?Math.min(100,Math.round(copied*100/total)):100;
      const text=modalHost.querySelector<HTMLElement>("#bulk-text");const bar=modalHost.querySelector<HTMLElement>("#bulk-bar");
      if(text)text.textContent=`Kopiere … ${percent} % (${fmtBytes(copied)} von ${fmtBytes(total)})`;
      if(bar)bar.style.width=`${percent}%`;
    });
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
  setImportProgress(null);setPackUpdateStates({});closeModal();render();
  toast(failed.length?`${done.length} importiert, ${failed.length} fehlgeschlagen: ${failed[0]}`:`${done.length} Instanzen wurden importiert.`);
}

export async function importFromLauncherDialog(){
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

export function importCandidateForm(c:ImportCandidate){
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
      if(!minecraftVersionsCache)setMinecraftVersionsCache((await invoke<{id:string}[]>("get_minecraft_versions")).map(v=>v.id));
      const select=modalHost.querySelector<HTMLSelectElement>("#import-version");if(!select)return;
      const versions=[...(minecraftVersionsCache as string[])];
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
    setImportProgress(({copied,total})=>{
      const percent=total>0?Math.min(100,Math.round(copied*100/total)):100;
      const text=modalHost.querySelector<HTMLElement>("#import-progress-text");const bar=modalHost.querySelector<HTMLElement>("#import-progress-bar");
      if(text)text.textContent=`Kopiere … ${percent} % (${fmtBytes(copied)} von ${fmtBytes(total)})`;
      if(bar)bar.style.width=`${percent}%`;
    });
    try{
      const imported=await invoke<Instance>("import_instance_folder",{sourcePath:c.path,launcher:c.launcher,name,version,loader,loaderVersion});
      setImportProgress(null);
      save(instanceName,[...instances(),imported]);prepareInstance(imported);setPackUpdateStates({});
      closeModal();render();toast(`„${imported.name}“ wurde importiert.`);
    }catch(error){
      setImportProgress(null);
      confirmButton.disabled=false;confirmButton.textContent="Importieren";q<HTMLButtonElement>("#import-back").disabled=false;
      q("#import-form").hidden=false;q("#import-progress").hidden=true;
      toast(`Import fehlgeschlagen: ${error}`);
    }
  });
}

export async function importInstance(givenPath?:unknown){
  try{
    const archivePath=typeof givenPath==="string"&&givenPath?givenPath:await invoke<string|null>("plugin:dialog|open",{options:{directory:false,multiple:false,title:tr("Modpack oder Instanz importieren"),filters:[{name:tr("Modpack-Archive"),extensions:["zip","mrpack"]}]}});
    if(!archivePath)return;
    showModal(`<div class="modal-head"><span class="modal-symbol">⬇</span></div><h2>Modpack wird importiert …</h2>${packProgressMarkup()}`);
    setPackProgressHandler(renderPackProgress);
    let imported:Instance;
    try{imported=await invoke<Instance>("import_instance_archive",{archivePath,curseforgeKey:localStorage.getItem(keyName)||""});}
    finally{setPackProgressHandler(null);closeModal();}
    save(instanceName,[...instances(),imported]);prepareInstance(imported);setTimeout(()=>void openBlockedModsDialog(imported),600);
    setPackUpdateStates({});
    render();
    toast(`„${imported.name}“ wurde importiert.`);
  }catch(error){toast(`Instanz konnte nicht importiert werden: ${error}`);}
}

export function install(pack: Pack, preferredRelease = "") {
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
    setPackProgressHandler(renderPackProgress);
    try {
      const packVersionLabel=releases.find(r=>r.id===selectedRelease)?.label||"";
      const installed = await invoke<Instance>("install_pack", { pack, instanceName: instanceLabel, curseforgeKey: localStorage.getItem(keyName) || "", packVersionId: selectedRelease, packVersionLabel });
      setPackProgressHandler(null); save(instanceName, [...instances(), installed]); prepareInstance(installed); closeModal(); setTimeout(()=>void openBlockedModsDialog(installed),400); setActivePage("Meine Instanzen"); document.querySelectorAll(".nav-item").forEach(item => item.classList.toggle("active", item.getAttribute("data-page") === activePage)); render(); toast(`„${instanceLabel}“ wurde installiert.`);
    } catch (error) { setPackProgressHandler(null); modalHost.querySelector("#pack-progress")?.remove(); button.disabled = false; button.textContent = "Erneut versuchen"; toast(`Installation fehlgeschlagen: ${error}`); }
  });
}
