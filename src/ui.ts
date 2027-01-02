import { invoke } from "./errorlog";
// Meldungen und Dialograhmen.
import { logUiMessage } from "./errorlog";
import { modalHost, toastHost } from "./core";

let toastTimer = 0;
const errorPattern = /nicht|fehl|fehler|konnte|ung[üu]ltig|abgebrochen|error|failed|could not|couldn't|can't|cannot|invalid/i;

// Jede Einblendung landet auch im Log. Fehler bleiben länger sichtbar (je nach Textlänge), Mauszeiger darüber hält sie fest, Klick schließt.
export function toast(message: string) {
  const isError = errorPattern.test(message);
  logUiMessage(isError, message);
  toastHost.textContent = message; toastHost.classList.add("visible");
  window.clearTimeout(toastTimer);
  const arm = (ms: number) => { window.clearTimeout(toastTimer); toastTimer = window.setTimeout(() => toastHost.classList.remove("visible"), ms); };
  arm(isError ? Math.min(30000, Math.max(8000, message.length * 90)) : Math.min(12000, Math.max(3200, message.length * 60)));
  toastHost.onmouseenter = () => window.clearTimeout(toastTimer);
  toastHost.onmouseleave = () => arm(2500);
  toastHost.onclick = () => { window.clearTimeout(toastTimer); toastHost.classList.remove("visible"); };
}

export function closeModal() { modalHost.classList.add("hidden"); }

export function showModal(markup: string) {
  const dialog = modalHost.querySelector<HTMLElement>(".modal")!;
  dialog.classList.remove("modal-wide");
  dialog.innerHTML = markup;
  modalHost.classList.remove("hidden");
  modalHost.querySelector<HTMLElement>("input,button")?.focus();
}

// MangoHud und GameMode: nur unter Linux sichtbar; fehlende Programme werden mit dem Paketnamen erklärt.
export async function setupLinuxTools(root:ParentNode){
  const box=root.querySelector<HTMLElement>(".linux-tools");if(!box)return;
  const tools=await invoke<{linux:boolean;mangohud:boolean;gamemode:boolean}>("get_linux_tools").catch(()=>null);
  if(!tools?.linux)return;
  box.hidden=false;
  for(const [name,found] of [["mangohud",tools.mangohud],["gamemode",tools.gamemode]] as const){
    if(found)continue;
    const hint=box.querySelector<HTMLInputElement>(`[id$="-${name}"]`)?.parentElement?.querySelector("small");
    if(hint)hint.textContent=`Nicht installiert. Paket „${name}“ über die Paketverwaltung installieren.`;
  }
}
