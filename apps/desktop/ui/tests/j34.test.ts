import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  DISCOVER_TABS,
  categoryLabel,
  countLabel,
  discoverQuery,
  onlineLabel,
  readDiscoverable,
} from "../src/lib/discover.ts";
import {
  GUILD_NAME_MAX,
  TEMPLATE_CARDS,
  defaultGuildName,
  guildNameIssue,
  iconIssue,
  templateCard,
} from "../src/lib/guildCreation.ts";
import { sharedModule } from "./support/render.ts";

const { ICONS } = await sharedModule<typeof import("../src/lib/icons.ts")>("lib/icons");

const source = (path: string): string =>
  readFileSync(new URL(path, import.meta.url), "utf8").replace(/\r\n/g, "\n");

test("the four starter templates match the server layouts and use known icons", () => {
  assert.deepEqual(
    TEMPLATE_CARDS.map((card) => card.id),
    ["gaming", "friends", "study_group", "school_club"],
  );
  assert.deepEqual(
    TEMPLATE_CARDS.map((card) => card.label),
    ["Gaming", "Amis", "Groupe d'étude", "Club scolaire"],
  );
  const server = source("../../../../crates/rcord-proto/src/discovery.rs");
  for (const card of TEMPLATE_CARDS) {
    assert.ok(card.icon in ICONS, card.icon);
    for (const channel of card.channels) {
      assert.ok(server.includes(`("${channel}")`), `${card.id}: ${channel}`);
    }
  }
  assert.equal(templateCard(null), null);
  assert.equal(templateCard("friends")?.label, "Amis");
});

test("guild names are prefilled, trimmed and bounded like the server does", () => {
  assert.equal(defaultGuildName("alice", null), "Serveur de alice");
  assert.equal(defaultGuildName("alice", "gaming"), "Gaming de alice");
  assert.ok(defaultGuildName("x".repeat(100), null).length <= GUILD_NAME_MAX);
  assert.equal(guildNameIssue("   "), "Donnez un nom à votre serveur");
  assert.equal(guildNameIssue("Les copains"), null);
  assert.ok(guildNameIssue("é".repeat(GUILD_NAME_MAX + 1)) !== null);
  assert.equal(guildNameIssue("é".repeat(GUILD_NAME_MAX)), null);
  assert.equal(iconIssue({ size: 1024, type: "image/png" }), null);
  assert.ok(iconIssue({ size: 1024, type: "image/svg+xml" }) !== null);
  assert.ok(iconIssue({ size: 9 * 1024 * 1024, type: "image/jpeg" }) !== null);
});

test("discover queries keep only a known category and a bounded search", () => {
  assert.equal(discoverQuery("home", ""), "");
  assert.equal(discoverQuery("music", ""), "?category=music");
  assert.equal(discoverQuery("home", "  jeux vidéo "), "?q=jeux+vid%C3%A9o");
  assert.equal(discoverQuery("science_tech", "a&b"), "?category=science_tech&q=a%26b");
  assert.equal(new URLSearchParams(discoverQuery("home", "x".repeat(300)).slice(1)).get("q")?.length, 100);
  assert.deepEqual(
    DISCOVER_TABS.map((tab) => tab.label),
    ["Accueil", "Gaming", "Musique", "Divertissement", "Science et technologie", "Éducation", "Pôles étudiants"],
  );
  for (const tab of DISCOVER_TABS) {
    assert.ok(tab.icon in ICONS, tab.icon);
  }
  const server = source("../../../../crates/rcord-proto/src/discovery.rs");
  for (const tab of DISCOVER_TABS.filter((entry) => entry.id !== "home")) {
    assert.ok(server.includes(`"${tab.id}"`), tab.id);
  }
  assert.equal(categoryLabel("education"), "Éducation");
  assert.equal(categoryLabel(null), "Communauté");
});

test("discover cards are read defensively and counted in French", () => {
  const listed = readDiscoverable([
    {
      id: "12",
      name: "Arène",
      description: "Tournois",
      category: "gaming",
      icon_url: null,
      banner_url: "/api/v1/avatars/b.jpg",
      member_count: 1200,
      online_count: 3,
      joined: true,
    },
    { id: 7, name: "pas un identifiant" },
    { id: "13", name: "Sans catégorie", category: "adult" },
    null,
    "texte",
  ]);
  assert.equal(listed.length, 2);
  assert.equal(listed[0].joined, true);
  assert.equal(listed[1].category, null);
  assert.equal(listed[1].member_count, 0);
  assert.deepEqual(readDiscoverable({ guilds: [] }), []);
  assert.equal(countLabel(1, "membre"), "1 membre");
  assert.equal(countLabel(0, "membre"), "0 membre");
  assert.equal(countLabel(1200, "membre").replace(/\s/g, " "), "1 200 membres");
  assert.equal(onlineLabel(Number.NaN), "0 en ligne");
});

test("the server rail opens the centred modal on demand and offers Discover below it", () => {
  const rail = source("../src/components/ServerList.svelte");
  assert.ok(rail.includes('import("./CreateGuildModal.svelte")'));
  assert.ok(!rail.includes('id="server-panel"'), "the clipped popover is gone");
  assert.ok(rail.indexOf('data-testid="add-guild"') < rail.indexOf('data-testid="discover-button"'));
  const modal = source("../src/components/CreateGuildModal.svelte");
  for (const text of [
    "Créez votre serveur",
    "Créer le mien",
    "Commencer à partir d'un modèle",
    "Vous avez déjà une invitation ?",
    "Rejoindre un serveur",
    "Nom du serveur",
    "Lien d'invitation ou code",
    "Rejoindre le serveur",
    "Retour",
  ]) {
    assert.ok(modal.includes(text), text);
  }
  assert.ok(modal.includes("use:portal"), "the modal is rendered in document.body");
  assert.ok(/z-index:\s*calc\(var\(--z-modal\)/.test(modal), "the modal sits on the shared modal layer");
  const app = source("../src/App.svelte");
  assert.ok(app.includes('import("./components/DiscoverView.svelte")'));
  assert.ok(!/import DiscoverView/.test(app));
});

test("every text field shares one rcord style with a focus halo instead of the native outline", () => {
  const theme = source("../src/theme.css");
  const start = theme.indexOf(":where(\n    input:not([type]),");
  assert.ok(start > 0, "global field rule");
  const block = theme.slice(start, theme.indexOf("}", start));
  for (const type of ["text", "search", "email", "password", "url", "number"]) {
    assert.ok(block.includes(`input[type="${type}"]`), type);
  }
  assert.ok(block.includes("textarea"));
  assert.ok(block.includes("var(--rcord-surface-inset"));
  assert.ok(block.includes("border-radius: var(--rcord-radius-md"));
  const focus = theme.slice(theme.indexOf(":focus-visible {", start), theme.indexOf("}", theme.indexOf(":focus-visible {", start)));
  assert.ok(focus.includes("outline: none"));
  assert.ok(focus.includes("box-shadow: 0 0 0 3px var(--glow-brand)"));
  for (const embedded of ["../src/components/Composer.svelte", "../src/components/SearchBar.svelte", "../src/components/EmojiPicker.svelte"]) {
    assert.ok(source(embedded).includes("box-shadow: none"), embedded);
  }
});
