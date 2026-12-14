import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { closeSync, existsSync, mkdirSync, openSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const UI_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const ROOT = resolve(UI_ROOT, "../../..");
const WINDOWS = process.platform === "win32";
const PORT = Number(process.env.RCORD_LAYOUT_PORT ?? "18930");
const ORIGIN = `http://localhost:${PORT}`;
const API = `${ORIGIN}/api/v1`;
const SERVER = process.env.RCORD_SERVER_BIN ?? resolve(ROOT, "target/debug", WINDOWS ? "rcord-server.exe" : "rcord-server");
const UI_DIR = process.env.RCORD_LAYOUT_UI_DIR ?? resolve(UI_ROOT, "dist");
const CHROME =
  process.env.CHROME_PATH ??
  (WINDOWS
    ? "C:/Program Files/Google/Chrome/Application/chrome.exe"
    : process.platform === "darwin"
      ? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
      : "/usr/bin/google-chrome");
const DATA = resolve(ROOT, "target", `layout-check-${PORT}`);
const PASSWORD = "Mise-en-page-rcord-9!";
const MIN_COMPOSER = 160;
const MIN_FIELD = 100;
const AXE_SOURCE = readFileSync(createRequire(resolve(UI_ROOT, "package.json")).resolve("axe-core/axe.min.js"), "utf8");
const THEMES = ["dark", "light", "midnight_obsidian", "abyssal_cyan", "crimson_eclipse", "emerald_forest"];
const MEASURED = [800, 900, 1024, 1100];
const SWEEP = { from: 768, to: 1440, step: 16 };
const SPOTS = [
  { width: 768, height: 800 },
  { width: 1280, height: 720 },
  { width: 1440, height: 900 },
  { width: 390, height: 844, isMobile: true, hasTouch: true },
];

const results = [];
const rows = [];
const children = [];
let browser = null;

function check(label, condition, detail = "") {
  results.push(Boolean(condition));
  console.log(`${condition ? "OK  " : "FAIL"} ${label}${detail === "" ? "" : ` :: ${detail}`}`);
}

const pause = (ms) => new Promise((done) => setTimeout(done, ms));

function load(name) {
  try {
    return createRequire(resolve(UI_ROOT, "package.json"))(name);
  } catch {
    console.error(`Module ${name} absent : lancez « npm install --no-save puppeteer-core » dans apps/desktop/ui.`);
    process.exit(2);
  }
}

async function call(method, path, token, body) {
  const headers = {};
  if (token) headers.authorization = `Bearer ${token}`;
  if (body !== undefined) headers["content-type"] = "application/json";
  const response = await fetch(`${API}${path}`, { method, headers, body: body === undefined ? undefined : JSON.stringify(body) });
  const text = await response.text();
  if (!response.ok) throw new Error(`${method} ${path} -> ${response.status} ${text}`);
  try {
    return text === "" ? null : JSON.parse(text);
  } catch {
    return text;
  }
}

function serverEnv() {
  const secret = () => randomBytes(32).toString("hex");
  return {
    ...process.env,
    RCORD_HTTP_BIND: `127.0.0.1:${PORT}`,
    RCORD_ALLOWED_ORIGINS: "",
    RCORD_TRUSTED_PROXIES: "",
    RCORD_PROXY_SECRET: "",
    RCORD_UI_DIR: UI_DIR,
    DATABASE_URL: `sqlite://${DATA.replaceAll("\\", "/")}/rcord.db?mode=rwc`,
    RCORD_DATA_DIR: DATA,
    RCORD_ATTACHMENT_DIR: `${DATA}/attachments`,
    RCORD_VOICE_BIND: `127.0.0.1:${PORT + 100}`,
    RCORD_VOICE_CONTROL_BIND: `127.0.0.1:${PORT + 101}`,
    RCORD_VOICE_CONTROL_ADDR: `127.0.0.1:${PORT + 101}`,
    RCORD_PUBLIC_HOST: "localhost",
    RCORD_PUBLIC_URL: ORIGIN,
    RCORD_VOICE_PUBLIC_PORT: String(PORT + 100),
    RCORD_OFFICIAL_BOT_AUTOSTART: "0",
    RUST_LOG: "warn",
    RCORD_TOTP_SECRET: secret(),
    RCORD_VOICE_TOKEN_SECRET: secret(),
    RCORD_ATTACHMENT_URL_SECRET: secret(),
    RCORD_METRICS_TOKEN: secret(),
    RCORD_OAUTH_ENC_KEY: secret(),
  };
}

async function startServer() {
  if (!existsSync(SERVER)) throw new Error(`serveur introuvable : ${SERVER} (cargo build -p rcord-server)`);
  if (!existsSync(resolve(UI_DIR, "index.html"))) throw new Error(`interface non construite : ${UI_DIR} (npx vite build)`);
  rmSync(DATA, { recursive: true, force: true });
  mkdirSync(`${DATA}/attachments`, { recursive: true });
  const log = openSync(`${DATA}/server.log`, "w");
  children.push(spawn(SERVER, [], { env: serverEnv(), stdio: ["ignore", log, log], windowsHide: true }));
  closeSync(log);
  for (let attempt = 0; attempt < 120; attempt += 1) {
    try {
      if ((await fetch(`${ORIGIN}/health`)).ok) return;
    } catch {
      await pause(500);
    }
  }
  throw new Error("le serveur n'a pas démarré");
}

async function seed() {
  const register = (username) => call("POST", "/auth/register", null, { username, password: PASSWORD });
  const alice = await register("alice_mise_en_page");
  const bob = await register("bob_mise_en_page");
  const guild = await call("POST", "/guilds", alice.token, { name: "Mise en page intermédiaire" });
  const invite = await call("POST", `/guilds/${guild.id}/invites`, alice.token, {});
  await call("POST", `/invites/${invite.code}`, bob.token, {});
  const channels = await call("GET", `/guilds/${guild.id}/channels`, alice.token);
  const general = channels.find((channel) => channel.kind === "text");
  await call("PATCH", `/channels/${general.id}`, alice.token, {
    topic: "Sujet du salon assez long pour occuper la place disponible dans l'en-tête à toutes les largeurs",
  });
  for (let index = 1; index <= 6; index += 1) {
    const posted = await call("POST", `/channels/${general.id}/messages`, index % 2 === 0 ? bob.token : alice.token, {
      content: `Message ${index} : une phrase ordinaire pour remplir la conversation et voir le compositeur.`,
    });
    if (index === 2) await call("PUT", `/channels/${general.id}/pins/${posted.id}`, alice.token);
  }
  const starter = await call("POST", `/channels/${general.id}/messages`, alice.token, { content: "Message qui ouvre un fil" });
  const thread = await call("POST", `/channels/${general.id}/messages/${starter.id}/threads`, alice.token, { name: "Fil de mesure" });
  await call("POST", `/threads/${thread.id}/messages`, bob.token, { content: "Première réponse dans le fil" });
  const quiet = await call("POST", `/guilds/${guild.id}/channels`, alice.token, { name: "court", kind: "text" });
  await call("POST", `/channels/${quiet.id}/messages`, bob.token, { content: "Salon sans sujet" });
  const dm = await call("POST", "/dms", alice.token, { recipient_ids: [bob.user.id], name: null });
  await call("POST", `/dms/${dm.id}/messages`, bob.token, { content: "Message privé pour mesurer la conversation" });
  return { alice, guild, general, quiet, thread, dm };
}

async function signIn(page, session, place) {
  await page.goto(`${ORIGIN}/`, { waitUntil: "domcontentloaded" });
  await page.evaluate(
    (token, expires) => {
      localStorage.setItem("rcord.token", token);
      if (expires) localStorage.setItem("rcord.tokenExpiry", String(expires));
      localStorage.setItem("rcord.memberList", "shown");
    },
    session.token,
    session.expires_at ?? null,
  );
  await page.goto(`${ORIGIN}${place}`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector('[data-testid="inbox-button"]', { timeout: 30_000 });
  for (let attempt = 0; attempt < 6; attempt += 1) {
    const skip = await page.$('[data-testid="onboarding-skip"]');
    if (skip !== null) await page.evaluate((node) => node.click(), skip);
    await pause(300);
  }
}

async function setThread(page, open) {
  const shown = async () => (await page.$('[data-testid="thread-panel"]')) !== null;
  if ((await shown()) === open) return true;
  if (open) {
    const ready = await page.waitForSelector('[data-testid="thread-indicator"]', { timeout: 15_000 }).then(() => true, () => false);
    if (!ready) return false;
    await page.evaluate(() => document.querySelector('[data-testid="thread-indicator"]')?.click());
    await page.waitForSelector('[data-testid="thread-panel"] form.composer textarea', { timeout: 15_000 }).catch(() => null);
  } else {
    await page.evaluate(() => document.querySelector('[data-testid="thread-close"]')?.click());
  }
  await pause(500);
  return (await shown()) === open;
}

async function setPins(page, open) {
  const shown = async () => (await page.$('aside[aria-label="Messages épinglés"]')) !== null;
  if ((await shown()) === open) return true;
  await page.evaluate(() => document.querySelector('[data-testid="channel-header"] button[aria-label="Messages épinglés"]')?.click());
  await pause(700);
  return (await shown()) === open;
}

async function membersVisible(page) {
  return page.evaluate(() => {
    const side = document.getElementById("members-drawer");
    if (side === null) return false;
    const box = side.getBoundingClientRect();
    const style = getComputedStyle(side);
    return box.width > 2 && style.visibility !== "hidden" && style.display !== "none" && box.left < window.innerWidth - 2;
  });
}

async function openMembers(page) {
  if (await membersVisible(page)) return true;
  await page.evaluate(() => document.querySelector('[data-testid="toggle-member-list"]')?.click());
  await pause(500);
  return membersVisible(page);
}

async function closeMembersOverlay(page) {
  const layered = await page.evaluate(() => {
    const side = document.getElementById("members-drawer");
    return side !== null && getComputedStyle(side).position === "fixed";
  });
  if (layered && (await membersVisible(page))) {
    await page.keyboard.press("Escape");
    await pause(400);
  }
}

async function axeCheck(page, label, selector) {
  await page.evaluate(() => Promise.all(document.getAnimations().map((animation) => animation.finished.catch(() => undefined))));
  if (!(await page.evaluate(() => typeof window.axe !== "undefined"))) await page.evaluate(AXE_SOURCE);
  const violations = await page.evaluate(async (include) => {
    const report = await window.axe.run({ include: [include] }, { resultTypes: ["violations"] });
    return report.violations
      .filter((violation) => violation.impact === "critical" || violation.impact === "serious")
      .map((violation) => `${violation.id} ${violation.nodes.map((node) => node.html).slice(0, 2).join(" ; ")}`.slice(0, 300));
  }, selector);
  check(`${label} : axe sans violation critique ni sérieuse`, violations.length === 0, violations.join(" | "));
}

async function conversationInert(page) {
  return page.evaluate(() => document.querySelector(".chat-body > .conversation")?.inert === true);
}

async function focusedTestId(page) {
  return page.evaluate(() => document.activeElement?.getAttribute("data-testid") ?? document.activeElement?.tagName ?? "");
}

async function membersDrawerCase(page, width) {
  await page.setViewport({ width, height: 800 });
  await pause(600);
  check(`${width} px : liste des membres en panneau superposé`, await openMembers(page));
  const layered = await page.evaluate(() => getComputedStyle(document.getElementById("members-drawer")).position === "fixed");
  check(`${width} px : panneau des membres hors de la grille`, layered);
  await axeCheck(page, `${width} px membres ouverts`, "#members-drawer");
  await page.keyboard.press("Escape");
  await pause(400);
  check(`${width} px : Échap ferme les membres`, !(await membersVisible(page)));
  check(`${width} px : focus rendu au bouton des membres`, (await focusedTestId(page)) === "toggle-member-list", await focusedTestId(page));
  await openMembers(page);
  await page.evaluate(() => document.querySelector('[data-testid="drawer-scrim"]')?.click());
  await pause(400);
  check(`${width} px : le voile ferme les membres`, !(await membersVisible(page)));
  check(`${width} px : focus rendu après le voile`, (await focusedTestId(page)) === "toggle-member-list", await focusedTestId(page));
  await openMembers(page);
  await page.setViewport({ width: 1440, height: 900 });
  await pause(700);
  const restored = await page.evaluate(() => {
    const side = document.getElementById("members-drawer");
    return side !== null && getComputedStyle(side).position !== "fixed" && document.querySelector('[data-testid="drawer-scrim"]') === null;
  });
  check(`${width} px puis 1440 px : liste des membres revenue dans la grille, sans voile`, restored && (await membersVisible(page)));
}

async function stackedCase(page, width) {
  await page.setViewport({ width, height: 800 });
  await pause(600);
  check(`${width} px : fil ouvert en superposition`, await setThread(page, true));
  check(`${width} px : conversation inerte sous le fil`, await conversationInert(page));
  await axeCheck(page, `${width} px fil superposé`, '[data-testid="thread-panel"]');
  await setThread(page, false);
  check(`${width} px : conversation de nouveau active après fermeture`, !(await conversationInert(page)));
}

async function formatBarCase(page, width, inThread) {
  await page.setViewport({ width, height: 800 });
  await pause(600);
  await setThread(page, inThread);
  const field = inThread ? '[data-testid="thread-panel"] form.composer textarea' : ".conversation form.composer textarea";
  await page.focus(field);
  await page.keyboard.type("Texte à mettre en forme");
  await page.keyboard.down("Control");
  await page.keyboard.press("a");
  await page.keyboard.up("Control");
  const shown = (await page.waitForSelector('[data-testid="format-bar"]', { visible: true, timeout: 5_000 }).catch(() => null)) !== null;
  check(`${width} px : barre de mise en forme visible (${inThread ? "fil" : "salon"})`, shown);
  const bar = await page.evaluate(() => {
    const node = document.querySelector('[data-testid="format-bar"]');
    if (node === null) return null;
    const box = node.getBoundingClientRect();
    return { left: Math.round(box.left), right: Math.round(box.right), width: window.innerWidth };
  });
  check(`${width} px : barre de mise en forme dans la fenêtre (${inThread ? "fil" : "salon"})`, bar !== null && bar.left >= 0 && bar.right <= bar.width, JSON.stringify(bar));
  await measureCase(page, `${width}x800 barre de mise en forme ${inThread ? "fil" : "salon"}`, inThread);
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Escape");
  await pause(300);
  await setThread(page, false);
}

async function headerFits(page, label) {
  const headers = await page.evaluate(() =>
    [...document.querySelectorAll('[data-testid="channel-header"], header.conversation-header')]
      .filter((node) => node.getBoundingClientRect().width > 2)
      .map((node) => ({ scroll: node.scrollWidth, client: node.clientWidth, narrow: node.classList.contains("narrow") })),
  );
  check(
    `${label} : en-tête sans débordement`,
    headers.length > 0 && headers.every((entry) => entry.scroll <= entry.client + 1),
    headers.map((entry) => `${entry.scroll}/${entry.client}${entry.narrow ? " deux lignes" : ""}`).join(", "),
  );
  return headers;
}

async function openChannelRow(page, name) {
  const clicked = await page.evaluate((wanted) => {
    const row = [...document.querySelectorAll('[data-testid="channel-row"]')].find((entry) => (entry.textContent ?? "").includes(wanted));
    const button = row?.querySelector("button.channel") ?? row;
    if (!button) return false;
    button.click();
    return true;
  }, name);
  await pause(900);
  return clicked;
}

async function switchCase(page, width, quiet, general, back) {
  await page.setViewport({ width, height: 800 });
  await pause(600);
  check(`${width} px : salon « court » ouvert sans rechargement`, (await openChannelRow(page, "court")) && (await page.evaluate((id) => location.pathname.endsWith(id), quiet.id)));
  const short = await headerFits(page, `${width}x800 salon « court » après changement`);
  if (width >= 1024) check(`${width} px : en-tête du salon sans sujet revenu sur une ligne`, short.length > 0 && !short[0].narrow, JSON.stringify(short));
  await measureCase(page, `${width}x800 salon « court » après changement`, false);
  check(`${width} px : retour au salon au long sujet sans rechargement`, (await openChannelRow(page, "general")) && (await page.evaluate((id) => location.pathname.endsWith(id), general.id)));
  await headerFits(page, `${width}x800 salon « general » après retour`);
  await measureCase(page, `${width}x800 salon « general » après retour`, false);
  const indicator = await page.waitForSelector('[data-testid="thread-indicator"]', { timeout: 15_000 }).then(() => true, () => false);
  check(`${width} px : fil du salon de nouveau affiché après le retour`, indicator);
  await page.goto(`${ORIGIN}${back}`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector('[data-testid="thread-indicator"]', { timeout: 30_000 }).catch(() => null);
  await pause(600);
}

async function dmCallCase(page, width, dm, back) {
  await page.setViewport({ width, height: 800 });
  await page.goto(`${ORIGIN}/channels/@me/${dm.id}`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector('[data-testid="dm-call"]', { visible: true, timeout: 30_000 });
  await pause(800);
  await page.evaluate(() => document.querySelector('[data-testid="dm-call"]')?.click());
  const calling = await page.waitForSelector('[data-testid="call-controls"]', { visible: true, timeout: 20_000 }).then(() => true, () => false);
  check(`${width} px : appel privé lancé`, calling);
  await pause(1_500);
  await headerFits(page, `${width}x800 message privé pendant un appel`);
  await measureCase(page, `${width}x800 message privé pendant un appel`, false);
  await page.evaluate(() => document.querySelector('[data-testid="call-hangup"]')?.click());
  const ended = await page.waitForSelector('[data-testid="call-controls"]', { hidden: true, timeout: 20_000 }).then(() => true, () => false);
  check(`${width} px : appel privé raccroché`, ended);
  await page.goto(`${ORIGIN}${back}`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector('[data-testid="thread-indicator"]', { timeout: 30_000 });
  await pause(600);
}

async function dmPhoneCase(dm) {
  const phone = await browser.newPage();
  await phone.setViewport({ width: 390, height: 844, isMobile: true, hasTouch: true });
  await phone.goto(`${ORIGIN}/channels/@me/${dm.id}`, { waitUntil: "domcontentloaded" });
  await phone.waitForSelector("form.composer textarea", { visible: true, timeout: 30_000 });
  await pause(800);
  await measureCase(phone, "390x844 message privé", false);
  const name = await phone.evaluate(() => {
    const node = document.querySelector('header.conversation-header h2');
    return node === null ? 0 : Math.round(node.getBoundingClientRect().width);
  });
  check("390x844 message privé : nom du correspondant visible dans l'en-tête", name >= 48, String(name));
  await phone.close();
}

async function dmCase(page, width, dm, back) {
  const height = 800;
  await page.setViewport({ width, height });
  await page.goto(`${ORIGIN}/channels/@me/${dm.id}`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector("form.composer textarea", { visible: true, timeout: 30_000 });
  await pause(800);
  await headerFits(page, `${width}x${height} message privé`);
  await measureCase(page, `${width}x${height} message privé`, false);
  await page.goto(`${ORIGIN}${back}`, { waitUntil: "domcontentloaded" });
  await page.waitForSelector('[data-testid="thread-indicator"]', { timeout: 30_000 });
  await pause(600);
}

function measure() {
  const viewport = document.documentElement.clientWidth;
  const shown = (node) => {
    const box = node.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    if (node.closest('[aria-hidden="true"], [inert], .sr-only')) return false;
    for (let current = node; current !== null && current !== document.documentElement; current = current.parentElement) {
      const style = getComputedStyle(current);
      if (style.display === "none" || style.visibility === "hidden" || Number(style.opacity) === 0) return false;
    }
    return box.bottom > 0 && box.top < window.innerHeight;
  };
  const name = (node) =>
    node.getAttribute("data-testid") ??
    node.getAttribute("aria-label") ??
    node.getAttribute("placeholder") ??
    node.getAttribute("title") ??
    (node.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 40);
  const clipRight = (node) => {
    let right = viewport;
    let left = 0;
    for (let current = node.parentElement; current !== null && current !== document.body; current = current.parentElement) {
      const style = getComputedStyle(current);
      if (style.overflowX === "hidden" || style.overflowX === "clip") {
        const box = current.getBoundingClientRect();
        right = Math.min(right, box.right);
        left = Math.max(left, box.left);
      }
    }
    return { left, right };
  };
  const fields = [...document.querySelectorAll(
    'textarea, [contenteditable="true"], input:not([type="hidden"]):not([type="checkbox"]):not([type="radio"]):not([type="range"]):not([type="file"]):not([type="color"])',
  )]
    .filter(shown)
    .map((node) => ({ name: name(node), width: Math.round(node.getBoundingClientRect().width), composer: node.closest("form.composer") !== null }));
  const outside = [...document.querySelectorAll('button, [role="button"]')]
    .filter(shown)
    .map((node) => {
      const box = node.getBoundingClientRect();
      const frame = clipRight(node);
      return { name: name(node), left: Math.round(box.left), right: Math.round(box.right), frame: Math.round(frame.right), start: Math.round(frame.left) };
    })
    .filter((entry) => entry.right > entry.frame + 1 || entry.left < entry.start - 1);
  return {
    viewport,
    scrollWidth: document.documentElement.scrollWidth,
    bodyScroll: document.body.scrollWidth,
    fields,
    outside,
  };
}

async function measureCase(page, label, expectThread, listed = true) {
  const state = await page.evaluate(measure);
  const smallest = state.fields.length === 0 ? null : Math.min(...state.fields.map((field) => field.width));
  if (listed) rows.push({ label, ...state, smallest });
  console.log(
    `MESURE ${label} | champs ${state.fields.map((field) => `${field.name}=${field.width}`).join(", ") || "aucun"} | boutons hors cadre ${state.outside.length} | scrollWidth ${state.scrollWidth}/${state.viewport}`,
  );
  const composers = await page.evaluate(() => [...document.querySelectorAll("form.composer textarea")].filter((node) => node.getBoundingClientRect().width > 2).length);
  check(`${label} : compositeur visible`, composers >= 1, String(composers));
  if (expectThread) {
    const threadComposer = await page.evaluate(() => {
      const node = document.querySelector('[data-testid="thread-panel"] form.composer textarea');
      return node === null ? 0 : Math.round(node.getBoundingClientRect().width);
    });
    check(`${label} : compositeur du fil d'au moins ${MIN_COMPOSER} px`, threadComposer >= MIN_COMPOSER, String(threadComposer));
  }
  const narrow = state.fields.filter((field) => field.width < (field.composer ? MIN_COMPOSER : MIN_FIELD));
  check(
    `${label} : compositeurs d'au moins ${MIN_COMPOSER} px, autres champs d'au moins ${MIN_FIELD} px`,
    narrow.length === 0,
    narrow.map((field) => `${field.name}=${field.width}`).join(", "),
  );
  check(
    `${label} : aucun bouton hors du cadre`,
    state.outside.length === 0,
    state.outside.slice(0, 6).map((entry) => `${entry.name} [${entry.left}..${entry.right}] cadre [${entry.start}..${entry.frame}]`).join(" | "),
  );
  check(`${label} : scrollWidth égal à la largeur visible`, state.scrollWidth === state.viewport && state.bodyScroll <= state.viewport, `${state.scrollWidth}/${state.bodyScroll}/${state.viewport}`);
}

async function geometry(page) {
  return page.evaluate(() => {
    const pick = ['[data-testid="channel-header"]', "form.composer textarea", '[data-testid="thread-panel"]', "#members-drawer", ".chat"];
    return pick
      .map((selector) => {
        const node = document.querySelector(selector);
        if (node === null) return `${selector}:absent`;
        const box = node.getBoundingClientRect();
        return `${selector}:${Math.round(box.left)},${Math.round(box.top)},${Math.round(box.width)},${Math.round(box.height)}`;
      })
      .join(";");
  });
}

async function themeProbe(page, label) {
  const reference = await geometry(page);
  const changed = [];
  for (const theme of THEMES) {
    await page.evaluate((value) => {
      document.documentElement.dataset.theme = value;
    }, theme);
    await pause(250);
    const current = await geometry(page);
    if (current !== reference) changed.push(`${theme} -> ${current}`);
  }
  await page.evaluate(() => {
    document.documentElement.dataset.theme = "dark";
  });
  check(`${label} : mise en page identique dans les six thèmes`, changed.length === 0, changed.join(" | "));
}

async function main() {
  const puppeteer = load("puppeteer-core");
  await startServer();
  const { alice, guild, general, quiet, dm } = await seed();
  browser = await puppeteer.launch({
    executablePath: CHROME,
    headless: true,
    args: ["--no-first-run", "--no-default-browser-check", "--disable-extensions", "--mute-audio", "--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"],
  });
  const page = await browser.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.setViewport({ width: 1440, height: 900 });
  await signIn(page, alice, `/channels/${guild.id}/${general.id}`);
  await page.waitForSelector('[data-testid="thread-indicator"]', { timeout: 30_000 });

  for (const width of MEASURED) {
    await page.setViewport({ width, height: 800 });
    await pause(600);
    for (const open of [false, true]) {
      check(`${width} px : fil ${open ? "ouvert" : "fermé"} préparé`, await setThread(page, open));
      await measureCase(page, `${width}x800 fil ${open ? "ouvert" : "fermé"}`, open);
    }
    await setThread(page, false);
  }

  for (let width = SWEEP.from; width <= SWEEP.to; width += SWEEP.step) {
    await page.setViewport({ width, height: 800 });
    await pause(400);
    for (const open of [false, true]) {
      check(`balayage ${width} px : fil ${open ? "ouvert" : "fermé"} préparé`, await setThread(page, open));
      await measureCase(page, `balayage ${width}x800 fil ${open ? "ouvert" : "fermé"}`, open, false);
    }
    await setThread(page, false);
  }

  for (const width of [900, 1024]) {
    await page.setViewport({ width, height: 800 });
    await pause(600);
    check(`${width} px : liste des membres ouverte`, await openMembers(page));
    await measureCase(page, `${width}x800 membres ouverts`, false);
    await closeMembersOverlay(page);
  }

  for (const width of [800, 1024]) {
    await page.setViewport({ width, height: 800 });
    await pause(600);
    check(`${width} px : épingles ouvertes`, await setPins(page, true));
    await measureCase(page, `${width}x800 épingles ouvertes`, false);
    await setPins(page, false);
  }

  for (const width of [900, 1024]) {
    await membersDrawerCase(page, width);
  }

  for (const width of [900, 1024]) {
    await stackedCase(page, width);
  }
  await page.setViewport({ width: 1440, height: 900 });
  await pause(600);
  await setThread(page, true);
  check("1440 px : fil côte à côte, conversation active", !(await conversationInert(page)));
  await setThread(page, false);

  for (const width of [800, 1024]) {
    for (const inThread of [false, true]) {
      await formatBarCase(page, width, inThread);
    }
  }

  for (const width of [800, 900, 1024, 1440]) {
    await dmCase(page, width, dm, `/channels/${guild.id}/${general.id}`);
  }

  for (const width of [800, 1024]) {
    await dmCallCase(page, width, dm, `/channels/${guild.id}/${general.id}`);
  }

  for (const width of [800, 1024]) {
    await switchCase(page, width, quiet, general, `/channels/${guild.id}/${general.id}`);
  }

  for (const spot of SPOTS) {
    await page.setViewport(spot);
    await pause(700);
    for (const open of [false, true]) {
      check(`${spot.width}x${spot.height} : fil ${open ? "ouvert" : "fermé"} préparé`, await setThread(page, open));
      await measureCase(page, `${spot.width}x${spot.height} fil ${open ? "ouvert" : "fermé"}`, open);
    }
    await setThread(page, false);
  }

  for (const width of [800, 1024]) {
    await page.setViewport({ width, height: 800 });
    await pause(600);
    await setThread(page, true);
    await themeProbe(page, `${width}x800 fil ouvert`);
    await setThread(page, false);
  }
  await page.setViewport({ width: 1440, height: 900 });
  await pause(600);
  await themeProbe(page, "1440x900 fil fermé");
  await dmPhoneCase(dm);
  check("aucune erreur de page", errors.length === 0, errors.slice(0, 4).join(" | "));
}

try {
  await main();
} catch (error) {
  check("scénario sans exception", false, error?.stack ?? String(error));
} finally {
  if (browser !== null) await browser.close().catch(() => undefined);
  for (const child of children) {
    if (child.exitCode === null) child.kill();
  }
  await pause(1_000);
  rmSync(DATA, { recursive: true, force: true });
  console.log("TABLEAU largeur | champ le plus étroit | boutons hors cadre | scrollWidth/visible");
  for (const row of rows) {
    console.log(`TABLEAU ${row.label} | ${row.smallest ?? "-"} | ${row.outside.length} | ${row.scrollWidth}/${row.viewport}`);
  }
  const failed = results.filter((entry) => !entry).length;
  console.log(`TOTAL ${results.length - failed} OK, ${failed} FAIL`);
  process.exit(failed === 0 ? 0 : 1);
}
