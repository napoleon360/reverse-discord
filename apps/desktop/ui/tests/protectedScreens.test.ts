import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { FakeElement, installPage } from "./support/dom.ts";
import type { FakePage } from "./support/dom.ts";
import { moduleOf } from "./support/modules.ts";

type SafeMode = typeof import("../src/lib/safeMode.ts");
type GuardNotice = typeof import("../src/lib/mods/guardNotice.ts");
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

class Zone extends FakeElement {
  readonly parentElement: FakeElement;

  constructor(name: string, parent: FakeElement) {
    super("section");
    this.parentElement = parent;
    this.setAttribute("data-rcord-protected", name);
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

function matches(selector: string, zone: Zone): boolean {
  const parts = /^\[data-rcord-protected(?:="([^"]+)")?\](?::not\(\[data-rcord-protected="([^"]+)"\]\))?$/.exec(selector);
  assert.ok(parts, `unknown selector ${selector}`);
  return (parts[1] === undefined || parts[1] === zone.name) && parts[2] !== zone.name;
}

let pages = 0;

class Screen {
  readonly page: FakePage;
  readonly started: FakeTransition[] = [];
  readonly flushes: { sheets: number; opacity: string }[] = [];
  readonly id: string;
  running: (FakeTransition | FakeKeyframes)[] = [];
  zones: Zone[] = [];
  target: unknown = null;
  safe!: SafeMode;
  private observers = new Set<() => void>();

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
        observe(): void {
          observers.add(this.run);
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
      querySelector: (selector: string) => this.zones.find((zone) => matches(selector, zone)) ?? null,
      querySelectorAll: (selector: string) => this.zones.filter((zone) => matches(selector, zone)),
      elementFromPoint: () => this.target ?? this.zones[0] ?? null,
      getAnimations: () => {
        this.flushes.push({ sheets: this.sheets().length, opacity: page.document.documentElement.style.getPropertyValue("opacity") });
        const listed = this.running;
        this.running = [];
        return listed;
      },
    });
    page.local.setItem("rcord.customCss.mods", "0");
  }

  async open(): Promise<this> {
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

  mutate(): void {
    for (const run of [...this.observers]) {
      run();
    }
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
    const { ZONE_ANCESTOR, ZONE_FENCE, fenceSelector } = screen.safe;
    assert.ok(ZONE_FENCE.includes(`[${ZONE_ANCESTOR}]`));
    assert.equal(fenceSelector("html > *::after"), `html > *${ZONE_FENCE}::after`);
    assert.equal(fenceSelector("*::backdrop"), `*${ZONE_FENCE}::backdrop`);
    screen.safe.applyCompiledCss(THEME);
    const notice = await moduleOf<GuardNotice>("mods/guardNotice", screen.id);
    notice.showGuardNotice({ trouble: "network", checking: false, nextAt: null, plugins: true, declarative: true }, { retry: () => undefined, reload: () => undefined, close: () => undefined });
    const root = screen.page.document.documentElement;
    const hosts = ["safe-mode-guard", "mod-guard-notice"].map((testid) => root.find(testid));
    const marked = (): boolean[] => [...hosts, root].map((node) => node?.hasAttribute(ZONE_ANCESTOR) ?? false);
    assert.deepEqual(marked(), [true, true, false]);
    screen.show(TRIAL);
    assert.deepEqual(marked(), [true, true, true]);
    screen.hide(TRIAL);
    assert.deepEqual(marked(), [true, true, false], "the mark of a notice never leaves with a zone");
  });
});
