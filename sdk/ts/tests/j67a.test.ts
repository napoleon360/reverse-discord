import assert from "node:assert/strict";
import test from "node:test";
import {
  ActionRowBuilder,
  AttachmentBuilder,
  BuilderError,
  ButtonBuilder,
  ContainerBuilder,
  ERROR_EXPLANATIONS,
  ErrorCodes,
  FileBuilder,
  Interaction,
  Limits,
  MediaGalleryBuilder,
  MessageFlags,
  RcordBot,
  SectionBuilder,
  SeparatorBuilder,
  TextDisplayBuilder,
  layout,
  messageBody,
} from "../src/index.ts";
import type { LayoutComponent } from "../src/index.ts";
import { runExample } from "./documented.ts";

const BASE = "http://127.0.0.1:9";
const FILES = { pizza: "pizza.png", dessert: "dessert.png", recipe: "recette.txt" };

type Call = { method: string; url: string; body: Record<string, any>; files: string[] };

function recorder(calls: Call[]): RcordBot {
  return new RcordBot({
    token: "secret",
    baseUrl: BASE,
    fetch: async (url, init) => {
      const form = init?.body instanceof FormData ? init.body : null;
      const files: string[] = [];
      form?.forEach((value) => {
        if (typeof value !== "string") {
          files.push(value.name);
        }
      });
      calls.push({ method: init?.method ?? "GET", url, body: JSON.parse(String(form?.get("payload_json") ?? init?.body)) as Record<string, any>, files });
      return new Response(JSON.stringify({ id: "1", channel_id: "40", author_id: "20", content: "" }), { status: 200, headers: { "content-type": "application/json" } });
    },
  });
}

test("the documented layout runs as written: one tree, its flag, no content, and an update that drops the files", async () => {
  const calls: Call[] = [];
  const bot = recorder(calls);
  const files = Object.fromEntries(Object.entries(FILES).map(([key, name]) => [key, new AttachmentBuilder(new TextEncoder().encode(name), { name })]));
  await runExample("layout", { bot, channelId: "40", ...files });
  const sent = calls[0];
  assert.ok(sent !== undefined);
  assert.deepEqual([sent.body.flags, sent.body.content, "embeds" in sent.body], [MessageFlags.IS_COMPONENTS_V2, "", false]);
  assert.deepEqual(sent.files, Object.values(FILES));
  const [container] = sent.body.components as Array<Record<string, any>>;
  assert.deepEqual([container?.type, container?.accent_color], ["container", 0x57f287]);
  assert.deepEqual(container?.components.map((entry: { type: string }) => entry.type), ["text_display", "section", "separator", "media_gallery", "file", "action_row"]);
  const click = new Interaction({ id: "10", token: "jeton", application_id: "20", guild_id: "30", channel_id: "40", user: { id: "50", username: "alice" }, message: { id: "1", channel_id: "40", author_id: "20", content: "" }, data: { type: "component", component_type: "button", custom_id: "menu:part", values: [] } } as never, bot.rest);
  await bot.commands.dispatch(click, bot, { logger: { error: (message: string) => assert.fail(message), warn: (message: string) => assert.fail(message) } });
  const data = calls[1]?.body.data as Record<string, any>;
  assert.deepEqual(data.components, [{ type: "text_display", content: "Part réservée par **alice**." }]);
  assert.deepEqual([data.flags, data.attachments], [MessageFlags.IS_COMPONENTS_V2, []]);
});

test("plain rows keep the body of the previous versions, byte for byte", () => {
  const row = new ActionRowBuilder(ButtonBuilder.primary("oui", "Oui"));
  assert.equal(JSON.stringify(messageBody({ content: "Prêt ?", components: [row] })), JSON.stringify({ content: "Prêt ?", embeds: [], components: [{ components: [{ type: "button", style: "primary", custom_id: "oui", label: "Oui" }] }] }));
  const forced = messageBody({ flags: MessageFlags.IS_COMPONENTS_V2, components: [row] });
  assert.deepEqual([forced.flags, (forced.components[0] as { type?: string }).type], [MessageFlags.IS_COMPONENTS_V2, "action_row"]);
});

test("every limit of the server stops the message before it leaves", () => {
  const text = (content: string): LayoutComponent => new TextDisplayBuilder(content).toJSON();
  const button = (id: string): ActionRowBuilder => new ActionRowBuilder(ButtonBuilder.primary(id, id));
  const refused: Array<[string, () => unknown]> = [
    ["no component", () => layout()],
    ["41 components", () => layout(...Array.from({ length: 41 }, (_, index) => text(`t${index}`)))],
    ["4 levels", () => layout({ type: "container", components: [new ContainerBuilder().addText("dedans").toJSON() as never] })],
    ["4 001 characters", () => layout(text("a".repeat(4_000)), text("b"))],
    ["custom_id twice", () => layout(new SectionBuilder("a").setButton(ButtonBuilder.primary("x", "X")), button("x") as never)],
    ["content", () => messageBody({ content: "texte", components: [new TextDisplayBuilder("a")] })],
    ["outside address", () => new MediaGalleryBuilder().addItem("https://exemple.test/a.png")],
    ["outside thumbnail", () => new SectionBuilder("a").setThumbnail("http://exemple.test/a.png")],
    ["file by address", () => new FileBuilder("/api/v1/attachments/1")],
    ["11 media", () => Array.from({ length: 11 }).reduce<MediaGalleryBuilder>((gallery) => gallery.addItem("attachment://a.png"), new MediaGalleryBuilder())],
    ["empty gallery", () => new MediaGalleryBuilder().toJSON()],
    ["4 texts", () => new SectionBuilder("a", "b", "c", "d")],
    ["no accessory", () => new SectionBuilder("a").toJSON()],
    ["blank text", () => new TextDisplayBuilder("  ")],
    ["long description", () => new MediaGalleryBuilder().addItem("attachment://a.png", { description: "a".repeat(1_025) })],
    ["empty container", () => new ContainerBuilder().toJSON()],
    ["color", () => new ContainerBuilder().setAccentColor(0x1000000)],
    ["spacing", () => new SeparatorBuilder().setSpacing("huge" as never)],
  ];
  for (const [what, build] of refused) {
    assert.throws(build, BuilderError, what);
  }
  assert.equal(layout(...Array.from({ length: Limits.LAYOUT_COMPONENTS }, (_, index) => text(`t${index}`))).length, 40);
  assert.equal(layout(text("é".repeat(4_000))).length, 1);
  assert.deepEqual(new MediaGalleryBuilder().addItem("/api/v1/app-media/abc?sig=1").toJSON().items, [{ media: { url: "/api/v1/app-media/abc?sig=1" } }]);
  for (const code of [ErrorCodes.LAYOUT_INVALID, ErrorCodes.LAYOUT_MEDIA_REFUSED, ErrorCodes.LAYOUT_LOCKED]) {
    assert.ok(ERROR_EXPLANATIONS[code], String(code));
  }
});
