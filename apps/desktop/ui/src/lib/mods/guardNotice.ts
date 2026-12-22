import { pinHost } from "../pinnedHost";
import type { GuardTrouble } from "./guardLoop";

export type NoticeView = {
  trouble: GuardTrouble;
  checking: boolean;
  nextAt: number | null;
  plugins: boolean;
  declarative: boolean;
};

export type NoticeActions = { retry: () => void; reload: () => void; close: () => void };

export const NOTICE_TAG = "rcord-mod-guard";
export const NOTICE_TITLE = "Contrôle des mods impossible";
export const DONE_TEXT = "Contrôle des mods fait : ceux que l'administration a révoqués sont désactivés.";
const DONE_MS = 5_000;

const TROUBLE_TEXT: Readonly<Record<GuardTrouble, string>> = {
  module: "rcord n'a pas pu charger le contrôle qui coupe les mods révoqués par l'administration de l'instance.",
  version:
    "rcord a été mis à jour sur le serveur et cette page ne peut plus charger le contrôle qui coupe les mods révoqués par l'administration de l'instance. Rechargez la page.",
  network: "Le serveur ne répond pas : rcord ne sait pas si l'administration de l'instance a révoqué un de vos mods.",
  server: "Le contrôle des mods révoqués par l'administration de l'instance a échoué.",
  busy: "Trop de contrôles récents des mods révoqués : le serveur demande d'attendre un peu.",
};

const NOTICE_CSS = `:host{all:initial;inset:76px 16px auto auto!important;max-width:400px!important}
@media (max-width:640px){:host{inset:76px 8px auto 8px!important;max-width:none!important}}
.card{box-sizing:border-box;display:flex;flex-direction:column;gap:8px;max-height:calc(100dvh - 92px);padding:12px 14px;overflow-y:auto;border:1px solid #f59e0b;border-radius:10px;background:#111318;color:#f3f4f6;box-shadow:0 6px 18px rgba(0,0,0,.5);font:400 13px/1.45 "Segoe UI",system-ui,sans-serif}
p{margin:0}
.live{display:flex;flex-direction:column;gap:4px}
.title{font-size:14px;font-weight:600}
.next{color:#c4c9d4;font-variant-numeric:tabular-nums}
.actions{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:8px}
[hidden]{display:none}
button{all:initial;box-sizing:border-box;min-height:32px;padding:6px 12px;border:1px solid rgba(255,255,255,.35);border-radius:6px;background:#1d212a;color:#f3f4f6;font:600 13px/1.2 "Segoe UI",system-ui,sans-serif;text-align:center;cursor:pointer}
button:hover{border-color:#f3f4f6}
button.main{border-color:#f59e0b;background:#f59e0b;color:#111318}
button.main:hover{border-color:#fbbf24;background:#fbbf24}
button[aria-disabled="true"]{border-color:rgba(255,255,255,.35);background:#1d212a;color:#c4c9d4;cursor:default}
button:focus-visible{outline:2px solid #f3f4f6;outline-offset:2px}
@media (pointer:coarse){button{min-height:44px}}`;

type Parts = { host: HTMLElement; title: HTMLElement; text: HTMLElement; next: HTMLElement; actions: HTMLElement; main: HTMLButtonElement };

let parts: Parts | null = null;
let actions: NoticeActions | null = null;
let shown: NoticeView | null = null;
let doneTimer: ReturnType<typeof setTimeout> | null = null;

export function troubleText(trouble: GuardTrouble): string {
  return TROUBLE_TEXT[trouble];
}

export function effectText(plugins: boolean, declarative: boolean): string {
  const lines: string[] = [];
  if (plugins) {
    lines.push("Les plugins JavaScript qui ne tournent pas encore attendent ce contrôle pour démarrer.");
  }
  if (declarative) {
    lines.push("Vos thèmes et packs de sons restent actifs, sauf ceux déjà connus comme révoqués.");
  }
  return lines.join(" ");
}

export function nextText(nextAt: number | null): string {
  if (nextAt === null) {
    return "";
  }
  const time = new Date(nextAt).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  return `Prochain essai automatique à ${time}.`;
}

function write(node: HTMLElement, text: string): void {
  if (node.textContent !== text) {
    node.textContent = text;
  }
  node.hidden = text === "";
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, name: string, testid: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = name;
  node.setAttribute("data-testid", testid);
  return node;
}

function press(): void {
  if (shown === null || shown.checking) {
    return;
  }
  if (shown.trouble === "version") {
    actions?.reload();
  } else {
    actions?.retry();
  }
}

function build(): Parts {
  const host = document.createElement(NOTICE_TAG);
  host.setAttribute("data-testid", "mod-guard-notice");
  pinHost(host);
  const shadow = host.attachShadow({ mode: "open" });
  const styles = new CSSStyleSheet();
  styles.replaceSync(NOTICE_CSS);
  shadow.adoptedStyleSheets = [styles];
  const card = element("section", "card", "mod-guard-card");
  card.setAttribute("aria-label", "Contrôle des mods");
  const live = element("div", "live", "mod-guard-live");
  live.setAttribute("role", "status");
  const title = element("p", "title", "mod-guard-title");
  const text = element("p", "text", "mod-guard-text");
  live.append(title, text);
  const next = element("p", "next", "mod-guard-next");
  const row = element("div", "actions", "mod-guard-actions");
  const close = element("button", "", "mod-guard-close");
  close.type = "button";
  close.textContent = "Masquer";
  close.addEventListener("click", () => actions?.close());
  const main = element("button", "main", "mod-guard-retry");
  main.type = "button";
  main.addEventListener("click", press);
  row.append(close, main);
  card.append(live, next, row);
  shadow.append(card);
  document.documentElement.append(host);
  if (typeof host.showPopover === "function") {
    host.setAttribute("popover", "manual");
    host.showPopover();
  }
  return { host, title, text, next, actions: row, main };
}

export function hideGuardNotice(): void {
  if (doneTimer !== null) {
    clearTimeout(doneTimer);
    doneTimer = null;
  }
  parts?.host.remove();
  parts = null;
  shown = null;
}

export function showGuardNotice(view: NoticeView, on: NoticeActions): void {
  if (doneTimer !== null) {
    clearTimeout(doneTimer);
    doneTimer = null;
  }
  parts ??= build();
  actions = on;
  shown = view;
  parts.host.dataset.trouble = view.trouble;
  parts.host.dataset.state = view.checking ? "checking" : "failed";
  write(parts.title, NOTICE_TITLE);
  write(parts.text, [troubleText(view.trouble), effectText(view.plugins, view.declarative)].filter((line) => line !== "").join(" "));
  write(parts.next, view.checking ? "Nouvel essai en cours…" : nextText(view.nextAt));
  write(parts.main, view.trouble === "version" ? "Recharger la page" : view.checking ? "Vérification…" : "Réessayer");
  parts.main.setAttribute("aria-disabled", String(view.checking));
  parts.actions.hidden = false;
}

export function endGuardNotice(): void {
  if (parts === null || doneTimer !== null) {
    return;
  }
  shown = null;
  parts.host.dataset.state = "done";
  write(parts.title, "");
  write(parts.text, DONE_TEXT);
  write(parts.next, "");
  parts.actions.hidden = true;
  doneTimer = setTimeout(hideGuardNotice, DONE_MS);
}
