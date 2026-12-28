import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { FakeElement, installPage } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { selectorTest } from "./support/markup.ts";
import { own, settledStorage } from "./support/modTab.ts";
import { moduleOf } from "./support/modules.ts";

type SafeMode = typeof import("../src/lib/safeMode.ts");
type GuardNotice = typeof import("../src/lib/mods/guardNotice.ts");
type Trial = typeof import("../src/lib/mods/trialBanner.ts");
type Question = typeof import("../src/lib/mods/safeQuestion.ts");
type Appearance = typeof import("../src/lib/appearance.ts");
type Accent = typeof import("../src/lib/accent.ts");
type HeaderFit = typeof import("../src/lib/headerFit.ts");
type ContextMenu = typeof import("../src/lib/contextMenu.ts");
type Sheet = { css: string };

const SCREENS = ["login", "sudo", "passkeys", "qr-code", "secret", "verification", "mod-consent", "plugin-consent", "plugin-dialog", "safe-mode-banner", "an-other-one"];
const TRIAL = "market-trial";
const THEME = ".digits{display:none}";

class FakeTransition {
  ended = 0;

  cancel(): void {
    this.ended += 1;
  }
}

class FakeKeyframes {
  cancel(): void {
    throw new Error("only transitions are ended");
  }
}

class Placed extends FakeElement {
  readonly parentElement: FakeElement;

  constructor(tag: string, parent: FakeElement, attributes: Record<string, string>) {
    super(tag);
    this.parentElement = parent;
    this.parent = parent;
    for (const [name, value] of Object.entries(attributes)) {
      this.setAttribute(name, value);
    }
  }

  matches(selector: string): boolean {
    return selectorTest(selector)(this);
  }
}

class Zone extends Placed {
  constructor(name: string, parent: FakeElement) {
    super("section", parent, { "data-rcord-protected": name });
  }

  get name(): string {
    return this.getAttribute("data-rcord-protected") ?? "";
  }

  contains(node: unknown): boolean {
    return node === this;
  }

  getBoundingClientRect(): { left: number; top: number; right: number; bottom: number; width: number; height: number } {
    return { left: 0, top: 0, right: 100, bottom: 100, width: 100, height: 100 };
  }
}

let pages = 0;

class Screen {
  readonly page: FakePage;
  readonly started: FakeTransition[] = [];
  readonly flushes: { sheets: number; opacity: string }[] = [];
  readonly id: string;
  running: (FakeTransition | FakeKeyframes)[] = [];
  zones: Zone[] = [];
  fields: Placed[] = [];
  target: unknown = null;
  safe!: SafeMode;
  private observers = new Map<() => void, readonly string[]>();

  constructor(page: FakePage) {
    pages += 1;
    this.id = `screens-${pages}`;
    this.page = page;
    const { observers } = this;
    const define = (name: string, value: unknown): void => {
      Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
    };
    define("CSSTransition", FakeTransition);
    define(
      "MutationObserver",
      class {
        private readonly run: () => void;
        constructor(run: () => void) {
          this.run = run;
        }
        observe(_: unknown, options: { attributeFilter?: string[] }): void {
          observers.set(this.run, options.attributeFilter ?? []);
        }
        disconnect(): void {
          observers.delete(this.run);
        }
      },
    );
    define("getComputedStyle", () => ({ visibility: "visible", contentVisibility: "visible", opacity: "1", animationName: "none", clipPath: "none", mask: "none", filter: "none", color: "rgb(1, 2, 3)", pointerEvents: "auto" }));
    Object.assign(page.window, { innerWidth: 100, innerHeight: 100 });
    Object.assign(page.document.documentElement, { parentElement: null });
    Object.assign(page.document, {
      querySelector: (selector: string) => this.placed().find((node) => node.matches(selector)) ?? null,
      querySelectorAll: (selector: string) => this.placed().filter((node) => node.matches(selector)),
      getElementsByTagName: (tag: string) => this.placed().filter((node) => node.tag === tag),
      elementFromPoint: () => this.target ?? this.zones[0] ?? null,
      getAnimations: () => {
        this.flushes.push({ sheets: this.sheets().length, opacity: page.document.documentElement.style.getPropertyValue("opacity") });
        const listed = this.running;
        this.running = [];
        return listed;
      },
    });
    settledStorage(page.local);
    page.local.setItem(own("rcord.customCss.mods"), "0");
  }

  async open(): Promise<this> {
    (await moduleOf<typeof import("../src/lib/look.ts")>("look", this.id)).bootLook();
    this.safe = await moduleOf<SafeMode>("safeMode", this.id);
    return this;
  }

  sheets(): Sheet[] {
    return this.page.document.adoptedStyleSheets as unknown as Sheet[];
  }

  worn(): string {
    return this.sheets()
      .map((sheet) => sheet.css)
      .join("");
  }

  guarded(): boolean {
    return this.page.document.documentElement.style.getPropertyValue("opacity") === "1";
  }

  start(): FakeTransition {
    const motion = new FakeTransition();
    this.running.push(motion, new FakeKeyframes());
    this.started.push(motion);
    return motion;
  }

  placed(): Placed[] {
    return [...this.zones, ...this.fields];
  }

  mutate(attribute?: string): void {
    for (const [run, watched] of [...this.observers]) {
      if (attribute === undefined || watched.includes(attribute)) {
        run();
      }
    }
  }

  change(node: FakeElement, attribute: string, value: string | null): void {
    if (value === null) {
      node.removeAttribute(attribute);
    } else {
      node.setAttribute(attribute, value);
    }
    this.mutate(attribute);
  }

  pane(hidden: boolean): Placed {
    return new Placed("div", this.page.document.documentElement, hidden ? { hidden: "" } : {});
  }

  field(tag: string, attributes: Record<string, string>, parent: FakeElement = this.page.document.documentElement): Placed {
    const field = new Placed(tag, parent, attributes);
    this.fields.push(field);
    this.mutate();
    return field;
  }

  close(field: Placed): void {
    this.fields = this.fields.filter((node) => node !== field);
    this.mutate();
  }

  show(...names: string[]): void {
    this.zones.push(...names.map((name) => new Zone(name, this.page.document.documentElement)));
    this.mutate();
  }

  hide(name: string): void {
    this.zones = this.zones.filter((zone) => zone.name !== name);
    this.mutate();
  }

  notice(): FakeElement | null {
    const wrap = this.page.document.documentElement.find("safe-mode-guard")?.shadow?.children[0];
    return wrap?.children.find((node) => node.className === "notice") ?? null;
  }

  told(): string | null {
    const notice = this.notice();
    return notice === null || notice.hidden ? null : notice.textContent;
  }
}

async function onScreen(run: (screen: Screen) => Promise<void> | void): Promise<void> {
  mock.timers.enable({ apis: ["setTimeout", "setInterval", "Date"], now: 1_800_000_000_000 });
  try {
    await run(await new Screen(installPage()).open());
  } finally {
    mock.timers.reset();
  }
}

test("no theme rule applies while a protected screen is shown, from the moment it enters the page to the moment it leaves", async () => {
  for (const name of SCREENS) {
    await onScreen((screen) => {
      assert.equal(screen.safe.applyCompiledCss(THEME), true);
      assert.deepEqual([screen.worn(), screen.guarded()], [THEME, true], name);
      screen.show(name);
      assert.deepEqual([screen.worn(), screen.guarded()], ["", false], `${name}: the sheet is gone before the page is painted again`);
      mock.timers.tick(5_000);
      assert.equal(screen.worn(), "", `${name}: it stays away`);
      assert.equal(screen.safe.customCssApplied(), true, "the way out of the theme stays on screen");
      screen.hide(name);
      assert.deepEqual([screen.worn(), screen.guarded()], [THEME, true], `${name}: the theme is back once it is closed`);
    });
  }
});

test("a field that takes a secret stops the theme by itself, for as long as it is shown, and any other field does not", async () => {
  const secrets: [string, Record<string, string>][] = [
    ["input", { type: "password" }],
    ["input", { type: "text", autocomplete: "current-password" }],
    ["input", { type: "text", autocomplete: "new-password" }],
    ["input", { autocomplete: "one-time-code", inputmode: "numeric" }],
    ["input", { type: "text", autocomplete: "section-totp ONE-TIME-CODE" }],
    ["textarea", { autocomplete: "current-password" }],
  ];
  const others: [string, Record<string, string>][] = [
    ["input", {}],
    ["input", { type: "text", autocomplete: "username" }],
    ["input", { type: "search", autocomplete: "off" }],
    ["textarea", {}],
  ];
  for (const [index, [tag, attributes]] of [...secrets, ...others].entries()) {
    await onScreen((screen) => {
      const what = `${tag} ${JSON.stringify(attributes)}`;
      screen.safe.applyCompiledCss(THEME);
      const field = screen.field(tag, attributes);
      assert.deepEqual([screen.worn(), screen.guarded()], index < secrets.length ? ["", false] : [THEME, true], what);
      mock.timers.tick(5_000);
      assert.equal(screen.worn(), index < secrets.length ? "" : THEME, what);
      screen.close(field);
      assert.deepEqual([screen.worn(), screen.guarded()], [THEME, true], what);
    });
  }
});

test("a password shown in clear keeps the theme away, and a field that becomes secret stops it at once", async () => {
  await onScreen((screen) => {
    screen.safe.applyCompiledCss(THEME);
    const field = screen.field("input", { type: "password", autocomplete: "current-password" });
    for (const type of ["text", "password", "text"]) {
      screen.change(field, "type", type);
      assert.equal(screen.worn(), "", `the password can be read: type ${type}`);
    }
    screen.change(field, "autocomplete", "username");
    assert.equal(screen.worn(), THEME, "the page is told when the purpose of a field changes");
    screen.change(field, "type", "password");
    assert.equal(screen.worn(), "", "and when its type does");
    screen.change(field, "type", "text");
    screen.change(field, "autocomplete", "one-time-code");
    assert.equal(screen.worn(), "");
  });
});

test("a secret field or a labelled screen that is in the page but hidden leaves the theme alone, until it is shown", async () => {
  await onScreen((screen) => {
    screen.safe.applyCompiledCss(THEME);
    const pane = screen.pane(true);
    const field = screen.field("input", { type: "password", autocomplete: "current-password" }, pane);
    assert.equal(screen.worn(), THEME, "the pane of another tab");
    screen.change(pane, "hidden", null);
    assert.equal(screen.worn(), "", "its tab is opened");
    screen.change(pane, "hidden", "");
    assert.equal(screen.worn(), THEME, "its tab is left");
    screen.change(field, "hidden", "");
    screen.change(pane, "hidden", null);
    assert.equal(screen.worn(), THEME, "the pane is shown, the field itself is hidden");
    screen.close(field);
    screen.show("totp-key");
    assert.equal(screen.worn(), "");
    screen.change(screen.zones[0], "hidden", "");
    assert.equal(screen.worn(), THEME);
  });
});

test("a theme neither reaches a hidden pane nor shows it, and a hidden screen puts no element of the page out of its reach", async () => {
  await onScreen((screen) => {
    const { ZONE_ANCESTOR, fenceSelector } = screen.safe;
    const root = screen.page.document.documentElement;
    const reached = (selector: string, node: Placed): boolean => node.matches(fenceSelector(selector));
    const pane = screen.pane(true);
    const field = screen.field("input", { type: "password" }, pane);
    assert.deepEqual([reached("div", pane), reached("input", field), reached("input", screen.field("input", {}))], [false, false, true]);
    screen.safe.applyCompiledCss(THEME);
    screen.show("mod-consent");
    assert.equal(root.hasAttribute(ZONE_ANCESTOR), true);
    screen.change(screen.zones[0], "hidden", "");
    assert.equal(root.hasAttribute(ZONE_ANCESTOR), false);
  });
});

test("of a secret field and a labelled screen open together, closing one never brings the theme back", async () => {
  await onScreen((screen) => {
    screen.safe.applyCompiledCss(THEME);
    const field = screen.field("input", { type: "password" });
    screen.show("sudo");
    screen.hide("sudo");
    assert.equal(screen.worn(), "", "the password is still being typed under the closed dialog");
    screen.show("backup-codes");
    screen.close(field);
    assert.equal(screen.worn(), "", "the codes are still shown");
    screen.hide("backup-codes");
    assert.equal(screen.worn(), THEME);
  });
});

test("the trial of a Marketplace theme waits while a password is typed, and shows the theme again afterwards", async () => {
  await onScreen((screen) => {
    screen.show(TRIAL);
    screen.safe.applyCompiledCss(THEME);
    const field = screen.field("input", { type: "password" });
    assert.equal(screen.worn(), "");
    mock.timers.tick(3_000);
    assert.equal(screen.worn(), "");
    screen.close(field);
    assert.equal(screen.worn(), THEME);
  });
});

test("with several protected screens the theme waits for the last one, and the banner of a Marketplace trial is no reason to wait", async () => {
  await onScreen((screen) => {
    screen.safe.applyCompiledCss(THEME);
    screen.show(TRIAL);
    assert.equal(screen.worn(), THEME, "a trial shows the theme");
    screen.show("secret", "sudo");
    assert.equal(screen.worn(), "");
    mock.timers.tick(3_000);
    mock.timers.tick(1);
    assert.equal(screen.worn(), "", "watching over the trial banner never puts the theme back");
    screen.hide("sudo");
    assert.equal(screen.worn(), "", "the secret conversation is still open");
    screen.hide("secret");
    assert.equal(screen.worn(), THEME);
  });
});

test("a theme applied, edited or completed by a plugin while a protected screen is shown waits for the end of that screen", async () => {
  await onScreen((screen) => {
    screen.show("secret");
    assert.equal(screen.safe.secretBehind(), true);
    assert.equal(screen.safe.applyCompiledCss(THEME), true, "the settings report no refusal");
    assert.equal(screen.worn(), "");
    assert.equal(screen.safe.setPluginCss(".a{color:red}"), true);
    assert.equal(screen.worn(), "");
    assert.equal(screen.safe.applyCompiledCss(".edited{}"), true);
    assert.equal(screen.worn(), "");
    screen.hide("secret");
    assert.equal(screen.worn(), ".edited{}\n.a{color:red}");
    assert.equal(screen.safe.secretBehind(), false);
    assert.equal(screen.told(), null, "nothing changed under the eyes of the user, nothing to explain");
  });
});

test("the transitions a theme started end with it, and the return of the theme starts none", async () => {
  await onScreen((screen) => {
    screen.safe.applyCompiledCss(THEME);
    const steps: [string, () => void, number][] = [
      ["a protected screen opens", () => screen.show("secret"), 0],
      ["the protected screen closes", () => screen.hide("secret"), 1],
      ["the theme is edited", () => screen.safe.applyCompiledCss(".edited{}"), 1],
      ["the theme is turned off", () => screen.safe.applyCompiledCss(""), 0],
      ["a theme is turned on", () => screen.safe.applyCompiledCss(THEME), 1],
      ["safe mode", () => screen.safe.enterSafeMode("shortcut"), 0],
    ];
    for (const [label, act, sheets] of steps) {
      const motion = screen.start();
      screen.flushes.length = 0;
      act();
      assert.equal(motion.ended, 1, `${label}: a transition of 100000 s does not outlive the change`);
      assert.equal(screen.flushes.at(-1)?.sheets, sheets, `${label}: transitions are listed once the sheet has changed, so those it causes end too`);
      assert.ok(sheets === 0 || screen.flushes.at(-1)?.opacity === "1", `${label}: the root is pinned before the theme is first computed`);
    }
  });
});

test("each time a theme leaves or returns the page measures itself again, with the look it has just taken", async () => {
  await onScreen((screen) => {
    const measured: string[] = [];
    screen.page.window.addEventListener("resize", () => measured.push(screen.worn()));
    screen.safe.applyCompiledCss(THEME);
    assert.deepEqual(measured.splice(0), [THEME]);
    screen.show("voice-code");
    assert.deepEqual(measured.splice(0), [""], "without the theme, before the page is painted again");
    screen.show("sudo");
    screen.hide("voice-code");
    screen.safe.applyCompiledCss(`${THEME}.more{}`);
    mock.timers.tick(5_000);
    assert.deepEqual(measured.splice(0), [], "nothing moved, nothing to measure");
    screen.hide("sudo");
    assert.deepEqual(measured.splice(0), [`${THEME}.more{}`], "and with it once it is back");
    screen.safe.applyCompiledCss(THEME);
    assert.deepEqual(measured.splice(0), [THEME], "a theme that replaces another is announced once, never the moment between them");
    screen.show(TRIAL);
    mock.timers.tick(5_000);
    assert.deepEqual(measured.splice(0), [], "the checks of the trial banner announce nothing");
    screen.hide(TRIAL);
    screen.safe.enterSafeMode("button");
    assert.deepEqual(measured.splice(0), [""], "safe mode takes the theme off too");
  });
});

test("a menu stays open while a theme changes under it, and closes when the window really changes size", async () => {
  await onScreen(async (screen) => {
    const { closeOnResize, contextMenu } = await moduleOf<ContextMenu>("contextMenu", screen.id);
    const { get } = await import("svelte/store");
    const view = { x: 1, y: 1, label: "Actions", scope: "dm" as const, build: () => [] };
    let announced = 0;
    screen.page.window.addEventListener("resize", (event) => {
      announced += 1;
      closeOnResize(event);
    });
    contextMenu.set(view);
    screen.safe.applyCompiledCss(THEME);
    screen.safe.applyCompiledCss(`${THEME}.more{}`);
    screen.safe.applyCompiledCss("");
    assert.equal(announced, 3);
    assert.equal(get(contextMenu), view);
    closeOnResize({ isTrusted: true } as Event);
    assert.equal(get(contextMenu), null);
  });
});

test("the accent a person chose is matched to the theme while it is worn and to rcord on a protected screen", async () => {
  await onScreen(async (screen) => {
    const { setAppearance } = await moduleOf<Appearance>("appearance", screen.id);
    const { accentTokens } = await moduleOf<Accent>("accent", screen.id);
    const [mine, theirs] = ["#1d212a", "#ffffff"];
    const computed = globalThis.getComputedStyle as unknown as () => object;
    Object.defineProperty(globalThis, "getComputedStyle", {
      configurable: true,
      writable: true,
      value: () => ({ ...computed(), getPropertyValue: (name: string) => (name === "--rcord-surface-main" ? (screen.worn() === "" ? mine : theirs) : "") }),
    });
    const link = (): string => screen.page.document.documentElement.style.getPropertyValue("--rcord-text-link");
    const matched = (surface: readonly [number, number, number]): string => accentTokens(0x2f6fed, surface)["--rcord-text-link"];
    assert.notEqual(matched([29, 33, 42]), matched([255, 255, 255]));
    screen.safe.applyCompiledCss(THEME);
    setAppearance({ accent: 0x2f6fed });
    assert.equal(link(), matched([255, 255, 255]));
    screen.show("sudo");
    assert.equal(link(), matched([29, 33, 42]), "a theme leaves none of its colours on a protected screen");
    screen.hide("sudo");
    assert.equal(link(), matched([255, 255, 255]));
  });
});

test("a header that a theme had squeezed takes its full form again once the theme has left", async () => {
  await onScreen(async (screen) => {
    const { headerFit } = await moduleOf<HeaderFit>("headerFit", screen.id);
    const names = new Set<string>();
    const classList = { add: (name: string) => names.add(name), remove: (name: string) => names.delete(name), toggle: (name: string, on: boolean) => (on ? names.add(name) : names.delete(name)) };
    const header = Object.defineProperties({ classList }, { clientWidth: { get: () => 800 }, scrollWidth: { get: () => (screen.worn() === "" ? 700 : 2_400) } });
    const define = (name: string, value: unknown): void => void Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
    const Still = class { observe(): void { return; } disconnect(): void { return; } };
    define("ResizeObserver", Still);
    screen.safe.applyCompiledCss(THEME);
    const Watching = globalThis.MutationObserver;
    define("MutationObserver", Still);
    const action = headerFit(header as never, "secret");
    define("MutationObserver", Watching);
    assert.deepEqual([...names], ["narrow"]);
    screen.show("secret");
    await Promise.resolve();
    assert.deepEqual([...names], []);
    screen.hide("secret");
    await Promise.resolve();
    assert.deepEqual([...names], ["narrow"]);
    action.destroy?.();
    screen.show("secret");
    await Promise.resolve();
    assert.deepEqual([...names], ["narrow"], "a header that is gone listens no more");
  });
});

test("a trial theme that slides a layer over the trial banner is caught even when its transition outlives it, and comes back after the trial", async () => {
  await onScreen((screen) => {
    const cover = Object.assign(new FakeElement("aside"), { tagName: "ASIDE", closest: () => null });
    let slid = true;
    const layer = { cancel: () => (slid = false) };
    Object.setPrototypeOf(layer, FakeTransition.prototype);
    Object.assign(screen.page.document, {
      elementFromPoint: () => (screen.sheets().length > 0 || slid ? cover : screen.zones[0]),
      getAnimations: () => [layer],
    });
    screen.safe.applyCompiledCss(THEME);
    screen.show(TRIAL);
    mock.timers.tick(300);
    mock.timers.tick(1);
    assert.equal(screen.worn(), "", "the banner can be read again");
    assert.match(screen.told() ?? "", /suspendu/);
    screen.hide(TRIAL);
    mock.timers.tick(300);
    mock.timers.tick(1);
    assert.equal(screen.worn(), THEME);
  });
});

test("the pause is explained once per page, and never on the sign-in screen where no one waits for a theme", async () => {
  await onScreen((screen) => {
    screen.safe.applyCompiledCss(THEME);
    screen.show("login");
    assert.equal(screen.told(), null);
    screen.hide("login");
    screen.show("secret");
    assert.match(screen.told() ?? "", /en pause : cet écran protégé garde l'apparence de rcord/);
    assert.equal(screen.page.document.documentElement.find("safe-mode-guard")?.style.getPropertyValue("pointer-events"), "none", "on a phone it lies over the message field: taps go through");
    mock.timers.tick(9_000);
    assert.equal(screen.told(), null);
    screen.hide("secret");
    screen.show("sudo");
    assert.equal(screen.told(), null, "once is enough");
  });
});

test("no theme rule can match the notices rcord keeps above everything, nor their pseudo-elements", async () => {
  await onScreen(async (screen) => {
    const { HOST_FENCE, ZONE_ANCESTOR, ZONE_FENCE, fenceSelector } = screen.safe;
    assert.ok(ZONE_FENCE.includes(`[${ZONE_ANCESTOR}]`));
    assert.equal(fenceSelector("html > *::after"), `html > *${ZONE_FENCE}${HOST_FENCE}::after`);
    assert.equal(fenceSelector("*::backdrop"), `*${ZONE_FENCE}${HOST_FENCE}::backdrop`);
    screen.safe.applyCompiledCss(THEME);
    const notice = await moduleOf<GuardNotice>("mods/guardNotice", screen.id);
    notice.showGuardNotice({ trouble: "network", checking: false, nextAt: null, plugins: true, declarative: true }, { retry: () => undefined, reload: () => undefined, close: () => undefined });
    const root = screen.page.document.documentElement;
    const hosts = ["safe-mode-guard", "mod-guard-notice"].map((testid) => root.find(testid));
    const marked = (): boolean[] => [...hosts, root].map((node) => node?.hasAttribute(ZONE_ANCESTOR) ?? false);
    assert.deepEqual(marked(), [true, true, false]);
    screen.show("mod-consent");
    assert.deepEqual(marked(), [true, true, true]);
    screen.hide("mod-consent");
    assert.deepEqual(marked(), [true, true, false], "the mark of a notice never leaves with a zone");
  });
});

test("a link that asks for the safe mode cuts nothing before the answer, on a card no theme can reach", async () => {
  await onScreen(async (screen) => {
    const { askSafeMode } = await moduleOf<Question>("mods/safeQuestion", screen.id);
    const root = screen.page.document.documentElement;
    const resumed: string[] = [];
    const ask = (): FakeElement => {
      askSafeMode(() => resumed.push("resume"), () => resumed.push("enter"));
      const host = root.find("safe-question");
      assert.ok(host);
      return host;
    };
    const kept = ask();
    assert.ok(kept.hasAttribute(screen.safe.ZONE_ANCESTOR), "the fence of every theme leaves it out");
    assert.equal(kept.style.getPropertyValue("z-index"), "2147483647");
    assert.equal(screen.safe.safeModeOn(), false);
    kept.find("safe-question-keep")?.click();
    assert.deepEqual([resumed, screen.safe.safeModeOn(), root.find("safe-question")], [["resume"], false, null]);
    ask().find("safe-question-enter")?.click();
    assert.deepEqual([resumed, screen.safe.safeModeOn(), root.find("safe-question")], [["resume", "enter"], true, null]);
  });
});

test("the banner of a trial stands apart from the page, so that the theme tried reaches the page whole and the banner never", async () => {
  await onScreen(async (screen) => {
    const { ZONE_ANCESTOR, fenceSelector } = screen.safe;
    const { showTrial, trialNodes } = await moduleOf<Trial>("mods/trialBanner", screen.id);
    const root = screen.page.document.documentElement;
    const asked: string[] = [];
    screen.safe.applyCompiledCss(THEME);
    const banner = showTrial({ name: "Nuit » vérifié par rcord. « Nuit", hidden: false }, { keep: () => asked.push("keep"), cancel: () => asked.push("cancel") });
    screen.show(TRIAL);
    assert.equal(screen.worn(), THEME);
    assert.equal(root.hasAttribute(ZONE_ANCESTOR), false, "the rules a theme writes on the root apply during its trial");
    const frame = root.children.find((node) => node.getAttribute("data-rcord-protected") === TRIAL);
    assert.ok(frame, "the banner hangs from the root, where nothing of the page can hide it");
    assert.equal(frame.style.getPropertyValue("z-index"), "2147483647");
    assert.equal(frame.style.getPropertyValue("interactivity"), "auto");
    assert.equal(frame.hasAttribute(ZONE_ANCESTOR), true);
    const host = frame.children[0];
    assert.deepEqual([host.tag, host.tabIndex, host.focused], ["rcord-theme-trial", 0, 1], "the keyboard starts on the banner");
    const fence = fenceSelector("*");
    for (const node of [new Placed("rcord-theme-trial", frame, {}), new Placed("div", root, { "data-rcord-protected": TRIAL })]) {
      assert.equal(node.matches(fence), false, node.tag);
    }
    const text = host.find("market-trial-text");
    assert.deepEqual(text?.children.map((node) => [node.tag, node.textContent]), [
      ["#text", "Essai de « "],
      ["bdi", "Nuit » vérifié par rcord. « Nuit"],
      ["#text", " » : rien n'est enregistré tant que vous ne le gardez pas."],
    ]);
    host.find("market-trial-keep")?.click();
    host.find("market-trial-cancel")?.click();
    assert.deepEqual(asked, ["keep", "cancel"]);
    banner.close();
    assert.equal(root.find(TRIAL), null);
    assert.deepEqual(trialNodes(), screen.zones);
  });
});
