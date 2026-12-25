import { mock } from "node:test";
import type { DmChannel } from "../../src/lib/api.ts";
import { moduleOf } from "./modules.ts";
import { SecretApp } from "./secretApp.ts";
import { FakeServer, person, publishedKey } from "./secretServer.ts";
import { Browser } from "./secretTab.ts";
import { TEXT, during, nextAttachment, noteFetch, openWire, pieces, uploads, wire, witness } from "./wire.ts";

type Api = typeof import("../../src/lib/api.ts");
type Extra = typeof import("../../src/lib/apiExtra.ts");
type Reminders = typeof import("../../src/lib/reminders.ts");
type Share = typeof import("../../src/lib/clips/share.ts");
export type Dm = { id: string; is_encrypted?: boolean };
export type Parts = { app: SecretApp; api: Api; extra: Extra; reminders: Reminders; share: Share };
type Way = [string, (parts: Parts, dmId: string) => Promise<unknown>];

const START = 1_800_000_000_000;
export const SECRET = "7000";
export const PLAIN = "7100";
export const CLOSED = "7200";
export const CHANNEL = "8000";
export const BIG = 10 * 1024 * 1024 + 4_096;

export const WAYS: Way[] = [
  ["a file", ({ api }, dmId) => api.uploadFile({ dmId }, witness(4_096), () => undefined).done],
  ["a large file", ({ api }, dmId) => api.uploadFile({ dmId }, witness(BIG), () => undefined).done],
  ["a voice note", ({ api }, dmId) => api.uploadFile({ dmId }, witness(4_096, "temoin-voix.ogg", "audio/ogg"), () => undefined, { durationMs: 900, waveform: "AAAA" } as never).done],
  ["a text", ({ api }, dmId) => api.sendDmMessage(dmId, TEXT)],
  ["digits only", ({ api }, dmId) => api.sendDmMessage(dmId, "4021")],
  ["a caption with its file", ({ api }, dmId) => api.sendDmMessage(dmId, TEXT, null, ["7001"])],
  ["a poll", ({ api }, dmId) => api.sendPoll({ kind: "dm", dmId }, { question: TEXT, answers: [{ text: "temoin oui" }, { text: "temoin non" }] } as never)],
  ["an edit", ({ extra }, dmId) => extra.editDmMessage(dmId, "9001", TEXT)],
  ["a sticker", ({ api }, dmId) => api.request("POST", `/dms/${dmId}/messages`, { content: "", sticker_ids: ["33"] })],
  ["a scheduled message", ({ api }, dmId) => api.request("POST", "/scheduled-messages", { dm_id: dmId, content: TEXT, send_at: 1 })],
  ["the note of a reminder", ({ reminders }, dmId) => reminders.createReminder({ kind: "dm", dmId, messageId: "9001" }, 1_900_000_000, TEXT)],
  ["a whiteboard", ({ api }, dmId) => api.request("POST", `/dms/${dmId}/whiteboard`)],
  ["an activity", ({ api }, dmId) => api.request("POST", `/dms/${dmId}/activities`, { activity_id: "chess", replace: false })],
  ["a voice", ({ api }, dmId) => api.joinVoice(null, dmId)],
  [
    "a clip",
    ({ share }, dmId) =>
      share.shareClip({ blob: witness(4_096), name: "temoin.webm", title: TEXT, comment: "" }, { kind: "dm", id: dmId, name: "", place: null }, () => null, async () => null, () => undefined).done,
  ],
];

export function fresh(): void {
  wire.length = 0;
  uploads.length = 0;
  pieces.length = 0;
  during.sent = () => undefined;
}

export function written(): string[] {
  return wire.filter((entry) => !["GET", "DELETE"].includes(entry.method) && !entry.path.includes("/e2ee-")).map((entry) => `${entry.method} ${entry.path}`);
}

export async function outcome(run: Promise<unknown>): Promise<string> {
  return run.then(
    () => "sent",
    (failure: unknown) => (failure instanceof Error ? failure.message : "refused"),
  );
}

export function hold(parts: Parts, dms: Dm[]): void {
  parts.app.store.app.update((state) => ({ ...state, dms: dms.map((dm) => ({ ...parts.app.channel, is_encrypted: undefined, ...dm }) as DmChannel) }));
}

export async function scene(run: (parts: Parts, answers: Map<string, Dm>) => Promise<void>): Promise<void> {
  mock.timers.enable({ apis: ["setTimeout", "Date"], now: START });
  try {
    await openWire();
    const server = new FakeServer();
    const alice = await person("2001");
    server.keys.set("2001", publishedKey(alice));
    await (await new Browser(server, alice, { now: START }).tab()).setUp();
    const app = await new SecretApp(server, "2002", "2001").open();
    const answers = new Map<string, Dm>();
    app.answer = (method, path, body) => {
      noteFetch(method, path, body);
      const asked = /^\/dms\/(\d+)$/.exec(path)?.[1];
      if (method === "GET" && asked !== undefined) {
        return answers.get(asked) ?? null;
      }
      if (path === "/uploads/limits") {
        return { max_file_bytes: 1e9, allowance_bytes: 1e9, open_sessions: 0, sessions_max: 10 };
      }
      if (path === "/uploads/sessions" && method === "POST") {
        const chunks = Math.ceil(Number(body.total_size) / Number(body.chunk_size));
        return { ...body, id: "6001", chunk_count: chunks, received: [], received_bytes: 0, state: "open", expires_at: 2e9 };
      }
      if (path.endsWith("/complete")) {
        return { id: nextAttachment(), filename: "fichier", content_type: null, size_bytes: 20 };
      }
      return path.includes("/e2ee-") || /^\/dms\/\d+\/messages$/.test(path) ? undefined : {};
    };
    const load = <T>(path: string): Promise<T> => moduleOf<T>(path, app.tab);
    const parts: Parts = {
      app,
      api: await load("api"),
      extra: await load("apiExtra"),
      reminders: await load("reminders"),
      share: await load("clips/share"),
    };
    app.store.app.update((state) => ({ ...state, instance: { max_file_bytes: 1e9 } }) as typeof state);
    hold(parts, [{ id: SECRET, is_encrypted: true }, { id: PLAIN }]);
    fresh();
    await run(parts, answers);
  } finally {
    fresh();
    mock.timers.reset();
  }
}
