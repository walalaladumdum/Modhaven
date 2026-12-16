// Übersetzung der Oberfläche. Quelltexte im Code bleiben deutsch; bei englischer
// Sprache werden sie zur Laufzeit anhand des Wörterbuchs in i18n-en.ts ersetzt.
// Neue Texte: in src/i18n-en.ts den deutschen Text (Platzhalter als {}) und die
// englische Übersetzung (Platzhalter als {0}, {1} … in der Reihenfolge des Originals) ergänzen.
import { en } from "./i18n-en";

export type Lang = "de" | "en";
const storageKey = "modhaven-language";

export function languageChoice(): string {
  try { return localStorage.getItem(storageKey) || "auto"; } catch { return "auto"; }
}
export function setLanguageChoice(value: string) {
  try { localStorage.setItem(storageKey, value); } catch { /* ignorieren */ }
}
export function currentLang(): Lang {
  const choice = languageChoice();
  if (choice === "de" || choice === "en") return choice;
  const system = (navigator.languages && navigator.languages[0]) || navigator.language || "en";
  return system.toLowerCase().startsWith("de") ? "de" : "en";
}
export function uiLocale(): string { return currentLang() === "de" ? "de-DE" : "en-US"; }

const norm = (s: string) => s.replace(/\s+/g, " ").trim();
const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

type Pattern = { re: RegExp; template: string; weight: number };
const exact = new Map<string, string>();
const patterns: Pattern[] = [];
for (const [rawKey, value] of Object.entries(en)) {
  const key = norm(rawKey);
  if (!key.includes("{}")) { exact.set(key, value); continue; }
  const parts = key.split("{}");
  const source = "^" + parts.map(escapeRe).join("([\\s\\S]*?)") + "$";
  patterns.push({ re: new RegExp(source), template: value, weight: parts.join("").length });
}
patterns.sort((a, b) => b.weight - a.weight);

const cache = new Map<string, string>();
function translateCore(core: string, depth: number): string | null {
  const hit = exact.get(core);
  if (hit !== undefined) return hit;
  if (depth > 3) return null;
  for (const pattern of patterns) {
    const match = pattern.re.exec(core);
    if (!match) continue;
    const captures = match.slice(1).map(part => translateText(part, depth + 1));
    return pattern.template.replace(/\{(\d+)\}/g, (_, index) => captures[Number(index)] ?? "");
  }
  return null;
}
function translateText(text: string, depth: number): string {
  const lead = text.match(/^\s*/)![0];
  const trail = text.slice(lead.length).match(/\s*$/)![0];
  const core = norm(text);
  if (!core) return text;
  const result = translateCore(core, depth);
  return result === null ? text : lead + result + trail;
}

/** Übersetzt einen deutschen Text (bei deutscher Sprache unverändert). */
export function tr(text: string): string {
  if (currentLang() === "de" || !text) return text;
  const cached = cache.get(text);
  if (cached !== undefined) return cached;
  const result = translateText(text, 0);
  if (cache.size > 5000) cache.clear();
  cache.set(text, result);
  return result;
}

const textSkip = "pre,code,script,style,textarea,[data-notranslate]";
const attributes = ["placeholder", "title", "aria-label", "alt"];
const seen = new WeakMap<Node, string>();

function translateAttributes(element: Element) {
  if (element.closest("[data-notranslate]")) return;
  for (const name of attributes) {
    const value = element.getAttribute(name);
    if (!value) continue;
    const translated = tr(value);
    if (translated !== value) element.setAttribute(name, translated);
  }
}
function translateNode(node: Node) {
  if (node.nodeType === Node.TEXT_NODE) {
    const parent = node.parentElement;
    if (!parent || parent.closest(textSkip)) return;
    const value = node.nodeValue || "";
    if (seen.get(node) === value) return;
    const translated = tr(value);
    if (translated !== value) node.nodeValue = translated;
    seen.set(node, translated);
    return;
  }
  if (node.nodeType !== Node.ELEMENT_NODE) return;
  const element = node as Element;
  translateAttributes(element);
  const walker = document.createTreeWalker(element, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  let current = walker.nextNode();
  while (current) {
    if (current.nodeType === Node.TEXT_NODE) translateNode(current);
    else translateAttributes(current as Element);
    current = walker.nextNode();
  }
}

export function initI18n() {
  const lang = currentLang();
  document.documentElement.lang = lang;
  if (lang === "de") return;
  const observer = new MutationObserver(records => {
    for (const record of records) {
      if (record.type === "childList") record.addedNodes.forEach(translateNode);
      else if (record.type === "characterData") translateNode(record.target);
      else if (record.type === "attributes") translateAttributes(record.target as Element);
    }
  });
  observer.observe(document.body, { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: attributes });
  translateNode(document.body);
}
