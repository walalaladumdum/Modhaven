// Meldungen und Dialograhmen.
import { modalHost, toastHost } from "./core";

export function toast(message: string) {
  toastHost.textContent = message; toastHost.classList.add("visible");
  window.setTimeout(() => toastHost.classList.remove("visible"), 3200);
}

export function closeModal() { modalHost.classList.add("hidden"); }

export function showModal(markup: string) {
  const dialog = modalHost.querySelector<HTMLElement>(".modal")!;
  dialog.classList.remove("modal-wide");
  dialog.innerHTML = markup;
  modalHost.classList.remove("hidden");
  modalHost.querySelector<HTMLElement>("input,button")?.focus();
}
