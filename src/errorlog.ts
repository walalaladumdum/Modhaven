// Schreibt Fehler der Oberfläche ins Log, auch wenn sie nie als Hinweis erscheinen:
// fehlgeschlagene Befehle ans Backend, unbehandelte Fehler und Promise-Ablehnungen.
// Alle Module importieren `invoke` von hier (Tauris eigenes `invoke` ist schreibgeschützt und lässt sich nicht umhüllen).
import { invoke as tauriInvoke, InvokeArgs, InvokeOptions } from "@tauri-apps/api/core";

const quiet = new Set(["log_ui_message", "poll_microsoft_login", "fetch_pack_icon", "get_project_icon", "get_blocked_mods"]);
const recent = new Map<string, number>();

function send(error: boolean, message: string) {
  try {
    const now = Date.now();
    if (now - (recent.get(message) ?? 0) < 5000) return;
    recent.set(message, now);
    void tauriInvoke("log_ui_message", { error, message }).catch(() => {});
  } catch { /* Logging darf die App nie stören */ }
}

const text = (value: unknown) => {
  try { return value instanceof Error ? `${value.message}${value.stack ? `\n${value.stack}` : ""}` : typeof value === "string" ? value : JSON.stringify(value); }
  catch { return String(value); }
};

export function invoke<T>(cmd: string, args?: InvokeArgs, options?: InvokeOptions): Promise<T> {
  return tauriInvoke<T>(cmd, args, options).catch(error => {
    if (!quiet.has(cmd)) send(true, `Befehl „${cmd}“ fehlgeschlagen: ${text(error)}`);
    throw error;
  });
}

export function logUiMessage(error: boolean, message: string) { send(error, message); }

export function installErrorLog() {
  window.addEventListener("error", event => send(true, `Unbehandelter Fehler: ${event.message} (${event.filename}:${event.lineno})`));
  window.addEventListener("unhandledrejection", event => send(true, `Unbehandelte Ablehnung: ${text(event.reason)}`));
}
