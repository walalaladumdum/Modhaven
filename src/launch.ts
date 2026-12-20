// Spielstart und laufende Instanzen.
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { openMicrosoftDialog } from "./account";
import { esc, instances, keyName, modalHost } from "./core";
import { importInstance } from "./importing";
import { setActivePage } from "./state";
import { BlockedMod, LaunchState } from "./types";
import { closeModal, showModal, toast } from "./ui";
import { render } from "./views";

export const launchStates:Record<string,LaunchState>={};

export const forceOffered=new Set<string>();

export let forceArmed="";

export async function stopInstance(id:string,button:HTMLButtonElement){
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

export function applyLaunchState(id:string){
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

export async function openBlockedModsDialog(instance:{id:string;name:string}){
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

export function prepareInstance(i:{id:string}){void invoke("prepare_instance",{instanceId:i.id}).catch(()=>{});void invoke("identify_instance_mods",{instanceId:i.id,curseforgeKey:localStorage.getItem(keyName)||""}).catch(()=>{});}

export async function startInstance(launchId:string){
  launchStates[launchId]={state:"starting",message:"Starte …",percent:null};applyLaunchState(launchId);
  try{await invoke("launch_instance",{instanceId:launchId});}
  catch(e){void invoke("show_window").catch(()=>{});delete launchStates[launchId];applyLaunchState(launchId);const message=String(e);if(message.includes("Melde dich zuerst")||message.includes("App-ID")||message.includes("Anmeldung ist abgelaufen")){void openMicrosoftDialog(true);}else toast(message);}
}

export async function processCliActions(){
  const actions=await invoke<[string,string][]>("take_cli_actions").catch(()=>[] as [string,string][]);
  for(const [kind,value] of actions){
    if(kind==="import"){await importInstance(value);continue;}
    const wanted=value.trim().toLowerCase();
    const instance=instances().find(i=>i.id===value)||instances().find(i=>i.name.trim().toLowerCase()===wanted);
    if(!instance){void invoke("show_window").catch(()=>{});toast(`Instanz „${value}“ wurde nicht gefunden.`);continue;}
    if(kind==="launch"){void startInstance(instance.id);continue;}
    closeModal();setActivePage("Meine Instanzen");render();
    setTimeout(()=>{const card=document.querySelector<HTMLElement>(`[data-card-id="${CSS.escape(instance.id)}"]`);if(card){card.scrollIntoView({block:"center",behavior:"smooth"});card.classList.add("flash");setTimeout(()=>card.classList.remove("flash"),2600);}},120);
  }
}
