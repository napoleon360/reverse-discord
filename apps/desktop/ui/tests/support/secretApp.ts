import { get } from "svelte/store";
import type { DmChannel, DmMessage, SealedPayload } from "../../src/lib/api.ts";
import { keyIdOf } from "../../src/lib/e2ee.ts";
import type { PrekeyUpload } from "../../src/lib/secretEngine.ts";
import { installPage } from "./dom.ts";
import { FakeDisk, mountIndexedDb } from "./indexedDb.ts";
import type { TabLife } from "./indexedDb.ts";
import { moduleOf } from "./modules.ts";
import { DM } from "./secretServer.ts";
import type { FakeServer, Person, PublishedKey } from "./secretServer.ts";
import { FakeLocks } from "./secretTab.ts";
import type { Message } from "./secretTab.ts";

type Secret = typeof import("../../src/lib/secretDm.ts");
type Store = typeof import("../../src/lib/store.ts");
type Api = typeof import("../../src/lib/api.ts");
type Panels = typeof import("../../src/lib/panels.ts");

export type Trouble = "unreachable" | "lost reply" | number | null;

const ROOT = "https://rcord.test/api/v1";

let apps = 0;
let posted = 5_000_000n;

export class SecretApp {
  readonly server: FakeServer;
  readonly userId: string;
  readonly disk: FakeDisk;
  readonly locks: FakeLocks;
  readonly life: TabLife = { closed: false };
  readonly channel: DmChannel;
  readonly delivered: DmMessage[] = [];
  trouble: (method: string, path: string) => Trouble = () => null;
  answer: (method: string, path: string, body: Record<string, unknown>) => unknown = () => undefined;
  tab = "";
  secret!: Secret;
  store!: Store;
  panels!: Panels;

  constructor(server: FakeServer, userId: string, peerId: string, disk = new FakeDisk(), locks = new FakeLocks()) {
    this.server = server;
    this.userId = userId;
    this.disk = disk;
    this.locks = locks;
    const users = [userId, peerId].map((id) => ({ id, username: `compte${id}` }));
    this.channel = { id: DM, is_group: false, name: null, recipients: users, is_encrypted: true } as unknown as DmChannel;
  }

  async open(): Promise<this> {
    apps += 1;
    const tab = `app-${apps}`;
    this.tab = tab;
    installPage();
    this.front();
    const api = await moduleOf<Api>("api", tab);
    this.store = await moduleOf<Store>("store", tab);
    this.panels = await moduleOf<Panels>("panels", tab);
    this.secret = await moduleOf<Secret>("secretDm", tab);
    api.configure({ baseUrl: "https://rcord.test", token: "jeton" });
    this.store.app.update((state) => ({ ...state, user: { id: this.userId, username: `compte${this.userId}` }, dms: [this.channel] }) as typeof state);
    return this;
  }

  front(): void {
    mountIndexedDb(this.disk, this.life);
    Object.defineProperty(globalThis, "navigator", { configurable: true, value: { locks: this.locks.forTab(this.life) } });
    Object.defineProperty(globalThis, "fetch", { configurable: true, value: (input: string, init: RequestInit = {}) => this.reply(input, init) });
  }

  owner(): Person {
    const key = this.server.keys.get(this.userId) as PublishedKey;
    return {
      userId: this.userId,
      identityKeyId: key.key_id,
      identityJwk: key.public_key_jwk,
      signing: { publicJwk: key.signing_key_jwk, keyId: key.signing_key_id } as Person["signing"],
    };
  }

  shown(message: { id: string }): string | null | undefined {
    return get(this.secret.plaintexts)[message.id];
  }

  event(name: string, payload: Record<string, unknown> = {}): void {
    this.panels.relayDispatch(name, payload);
  }

  private async reply(input: string, init: RequestInit): Promise<Response> {
    const path = input.replace(ROOT, "");
    const method = init.method ?? "GET";
    const trouble = this.trouble(method, path);
    if (trouble === "unreachable") {
      throw new TypeError("Failed to fetch");
    }
    if (typeof trouble === "number") {
      return new Response(JSON.stringify({ code: 0, message: "refused" }), { status: trouble, headers: { "content-type": "application/json" } });
    }
    const body = typeof init.body === "string" ? (JSON.parse(init.body) as Record<string, unknown>) : {};
    const own = this.answer(method, path, body);
    const answer = own === undefined ? await this.route(method, path, body) : own;
    if (trouble === "lost reply") {
      throw new TypeError("Failed to fetch");
    }
    return new Response(JSON.stringify(answer ?? { code: 0, message: "not found" }), {
      status: answer === null ? 404 : 200,
      headers: { "content-type": "application/json" },
    });
  }

  private async route(method: string, path: string, body: Record<string, unknown>): Promise<unknown> {
    const parts = path.split("/").slice(1);
    const user = parts[1] === "@me" ? this.userId : parts[1];
    if (parts[2] === "e2ee-key") {
      if (method === "PUT") {
        const key = body as Pick<PublishedKey, "public_key_jwk" | "signing_key_jwk">;
        this.server.keys.set(user, {
          user_id: user,
          public_key_jwk: key.public_key_jwk,
          key_id: await keyIdOf(key.public_key_jwk),
          updated_at: 1,
          signing_key_jwk: key.signing_key_jwk,
          signing_key_id: await keyIdOf(key.signing_key_jwk),
        });
      }
      return this.server.keys.get(user) ?? null;
    }
    if (parts[2] === "e2ee-devices" && parts.length === 3) {
      return method === "PUT" ? this.server.publish(user, body as never) : (this.server.lists.get(user) ?? null);
    }
    if (parts[2] === "e2ee-devices") {
      return method === "PUT" ? this.server.upload(user, parts[3], body as PrekeyUpload) : this.server.stock(user, parts[3]);
    }
    if (parts[2] === "e2ee-bundles") {
      return this.server.claim(user, body.device_ids as string[]);
    }
    if (parts[0] === "dms" && method === "POST") {
      posted += 1n;
      const message = { id: String(posted << 22n), dm_id: DM, author_id: this.userId, content: "", edited: false, encrypted: body.encrypted as SealedPayload };
      this.delivered.push(message as DmMessage);
      return message;
    }
    return null;
  }
}

export function received(message: Message): DmMessage {
  return { id: message.id, dm_id: DM, author_id: message.author.userId, content: "", edited: false, encrypted: message.sealed } as unknown as DmMessage;
}
