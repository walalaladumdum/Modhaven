// Microsoft-Anmeldung.
import { invoke } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { esc, modalHost } from "./core";
import { AuthProfile, AuthStatus } from "./types";
import { closeModal, showModal, toast } from "./ui";

export async function refreshAuthStatus(){
  try { const status=await invoke<AuthStatus>("get_auth_status"); const avatar=document.querySelector<HTMLElement>(".avatar"); if(avatar)avatar.textContent=status.profile?.name.slice(0,1).toUpperCase()||"M"; }
  catch { /* Backend may still be starting. */ }
}

export async function openMicrosoftDialog(forceLogin=false){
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
      showModal(`<div class="modal-head"><span class="modal-symbol">M</span><button class="icon-button" id="modal-close">×</button></div><h2>Microsoft-Anmeldung bestätigen</h2><p>Modhaven hat die Anmeldeseite geöffnet. Gib dort diesen Code ein:</p><div class="device-code">${esc(flow.userCode)}</div><p class="inline-note" id="login-progress">Warte auf deine Bestätigung …</p><div class="modal-actions"><button class="button quiet" id="login-copy">Code kopieren</button><button class="button quiet" id="login-cancel">Abbrechen</button></div>`);
      const copyCode=async(quiet:boolean)=>{try{await navigator.clipboard.writeText(flow.userCode);toast("Code in die Zwischenablage kopiert.");}catch{if(!quiet)toast("Kopieren nicht möglich – bitte den Code von Hand übernehmen.");}};
      modalHost.querySelector("#login-copy")!.addEventListener("click",()=>void copyCode(false)); void copyCode(true);
      modalHost.querySelector("#modal-close")!.addEventListener("click",closeModal); modalHost.querySelector("#login-cancel")!.addEventListener("click",closeModal); await openUrl(flow.verificationUri);
      let stopped=false;modalHost.querySelector("#login-cancel")!.addEventListener("click",()=>stopped=true);modalHost.querySelector("#modal-close")!.addEventListener("click",()=>stopped=true);
      const poll=async()=>{if(stopped)return;try{const result=await invoke<{status:string;profile:AuthProfile|null}>("poll_microsoft_login",{deviceCode:flow.deviceCode});if(result.status==="complete"){await refreshAuthStatus();showModal(`<div class="modal-head"><span class="modal-symbol">✓</span></div><h2>Angemeldet</h2><p>Willkommen, ${esc(result.profile?.name)}. Du kannst jetzt deine Modpacks starten.</p><div class="modal-actions"><button class="button primary" id="login-finish">Fertig</button></div>`);modalHost.querySelector("#login-finish")!.addEventListener("click",closeModal);return;}}catch(e){if(!stopped){toast(String(e));closeModal();}return;}window.setTimeout(poll,Math.max(3,flow.interval)*1000);};window.setTimeout(poll,Math.max(3,flow.interval)*1000);
    }catch(e){button.disabled=false;button.textContent="Erneut versuchen";toast(String(e));}
  });
}
