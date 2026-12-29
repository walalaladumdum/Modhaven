// Schreibt Fehler der Oberfläche ins Log, auch wenn sie nie als Hinweis erscheinen:
// fehlgeschlagene Befehle ans Backend, unbehandelte Fehler und Promise-Ablehnungen.
const quiet = new Set(["log_ui_message", "poll_microsoft_login", "fetch_pack_icon", "get_project_icon", "get_blocked_mods"]);
const recent = new Map<string, number>();

function send(error: boolean, message: string) {
  const now = Date.now();
  if (now - (recent.get(message) ?? 0) < 5000) return;
  recent.set(message, now);
  const internals = (window as unknown as { __TAURI_INTERNALS__?: { invoke: (cmd: string, args?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
  void internals?.invoke("log_ui_message", { error, message }).catch(() => {});
}

const text = (value: unknown) => value instanceof Error ? `${value.message}${value.stack ? `\n${value.stack}` : ""}` : typeof value === "string" ? value : JSON.stringify(value);

export function installErrorLog() {
  const internals = (window as unknown as { __TAURI_INTERNALS__?: { invoke: (cmd: string, args?: unknown, options?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
  if (internals) {
    const original = internals.invoke.bind(internals);
    internals.invoke = (cmd, args, options) => original(cmd, args, options).catch(error => {
      if (!quiet.has(cmd)) send(true, `Befehl „${cmd}“ fehlgeschlagen: ${text(error)}`);
      throw error;
    });
  }
  window.addEventListener("error", event => send(true, `Unbehandelter Fehler: ${event.message} (${event.filename}:${event.lineno})`));
  window.addEventListener("unhandledrejection", event => send(true, `Unbehandelte Ablehnung: ${text(event.reason)}`));
}
