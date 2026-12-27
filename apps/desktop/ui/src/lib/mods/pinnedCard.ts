import { pinHost } from "../pinnedHost";

export const CARD_CSS = `.card{box-sizing:border-box;display:flex;flex-direction:column;gap:8px;padding:12px 14px;overflow-y:auto;border:1px solid #f59e0b;border-radius:10px;background:#111318;color:#f3f4f6;box-shadow:0 6px 18px rgba(0,0,0,.5);font:400 13px/1.45 "Segoe UI",system-ui,sans-serif;direction:ltr;text-align:left}
p{margin:0}
.actions{display:flex;flex-wrap:wrap;justify-content:flex-end;gap:8px}
[hidden]{display:none}
button{all:initial;box-sizing:border-box;min-height:32px;padding:6px 12px;border:1px solid rgba(255,255,255,.35);border-radius:6px;background:#1d212a;color:#f3f4f6;font:600 13px/1.2 "Segoe UI",system-ui,sans-serif;text-align:center;cursor:pointer}
button:hover{border-color:#f3f4f6}
button.main{border-color:#f59e0b;background:#f59e0b;color:#111318}
button.main:hover{border-color:#fbbf24;background:#fbbf24}
button[aria-disabled="true"]{border-color:rgba(255,255,255,.35);background:#1d212a;color:#c4c9d4;cursor:default}
button:focus-visible{outline:2px solid #f3f4f6;outline-offset:2px}
@media (pointer:coarse){button{min-height:44px}}`;

export const BOTTOM_CARD_CSS = `:host{all:initial!important;display:block!important}
${CARD_CSS}
.card{max-height:calc(100dvh - 80px)}
.text{overflow-wrap:anywhere}`;

const BOTTOM: ReadonlyArray<[string, string]> = [
  ["inset", "auto 0 40px 0"],
  ["width", "fit-content"],
  ["max-width", "min(560px, calc(100vw - 16px))"],
  ["margin", "0 auto"],
];

export function cardPart<K extends keyof HTMLElementTagNameMap>(tag: K, name: string, testid: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = name;
  node.setAttribute("data-testid", testid);
  return node;
}

export function cardShadow(host: HTMLElement, css: string, card: HTMLElement, options: Partial<ShadowRootInit> = {}): void {
  const shadow = host.attachShadow({ mode: "open", ...options });
  const styles = new CSSStyleSheet();
  styles.replaceSync(css);
  shadow.adoptedStyleSheets = [styles];
  shadow.append(card);
}

export function pinAbove(host: HTMLElement): void {
  pinHost(host);
  document.documentElement.append(host);
  if (typeof host.showPopover === "function") {
    host.setAttribute("popover", "manual");
    host.showPopover();
  }
}

export function pinAtBottom(host: HTMLElement): void {
  pinAbove(host);
  for (const [property, value] of BOTTOM) {
    host.style.setProperty(property, value, "important");
  }
}
