import { PREKEY_ID_MAX, createIdentityKeys, decodeBase64url } from "../../src/lib/e2ee.ts";
import type { DeviceList, PrekeyBundle, PublicJwk, SignedDeviceList, SigningIdentity } from "../../src/lib/e2ee.ts";
import type { PrekeyUpload, ServerList, ServerStock, V3Api } from "../../src/lib/secretEngine.ts";

export const DM = "7000";
export const DAY_MS = 24 * 3_600_000;

export type Clock = { now: number };

export type Person = { userId: string; identityKeyId: string; identityJwk: PublicJwk; signing: SigningIdentity };

export type PublishedKey = {
  user_id: string;
  public_key_jwk: PublicJwk;
  key_id: string;
  updated_at: number;
  signing_key_jwk: PublicJwk;
  signing_key_id: string;
};

export function publishedKey(owner: Person): PublishedKey {
  return {
    user_id: owner.userId,
    public_key_jwk: owner.identityJwk,
    key_id: owner.identityKeyId,
    updated_at: 1,
    signing_key_jwk: owner.signing.publicJwk,
    signing_key_id: owner.signing.keyId,
  };
}

type Spk = { id: number; public_key_jwk: PublicJwk; signature: string; created_at: number };
type DeviceStock = { key: PublicJwk; spk: Spk | null; opks: { id: number; public_key_jwk: PublicJwk }[]; high: number };

export async function person(userId: string): Promise<Person> {
  const keys = await createIdentityKeys(userId, null);
  return { userId, identityKeyId: keys.identity.keyId, identityJwk: keys.identity.publicJwk, signing: keys.signing };
}

export class FakeServer {
  lists = new Map<string, ServerList>();
  devices = new Map<string, Map<string, DeviceStock>>();
  keys = new Map<string, PublishedKey>();
  claims = 0;
  readonly ascending: boolean;

  constructor(ascending = false) {
    this.ascending = ascending;
  }

  api(userId: string): V3Api {
    return {
      ownList: async () => this.lists.get(userId) ?? null,
      peerList: async (peer) => this.lists.get(peer) ?? null,
      publishList: async (signed: SignedDeviceList) => this.publish(userId, signed),
      stock: async (deviceId) => this.stock(userId, deviceId),
      publishPrekeys: async (deviceId, body) => this.upload(userId, deviceId, body),
      claim: async (peer, deviceIds) => this.claim(peer, deviceIds),
    };
  }

  publish(userId: string, signed: SignedDeviceList): ServerList {
    const decoded = JSON.parse(new TextDecoder().decode(decodeBase64url(signed.payload) ?? new Uint8Array())) as DeviceList;
    const previous = this.lists.get(userId);
    if (previous !== undefined && decoded.version <= previous.version) {
      throw new Error("list rollback");
    }
    const stored: ServerList = { user_id: userId, version: decoded.version, payload: signed.payload, signature: signed.signature, updated_at: 1 };
    this.lists.set(userId, stored);
    const known = this.devices.get(userId) ?? new Map<string, DeviceStock>();
    const kept = new Map<string, DeviceStock>();
    for (const entry of decoded.devices) {
      kept.set(entry.id, known.get(entry.id) ?? { key: entry.key, spk: null, opks: [], high: 0 });
    }
    this.devices.set(userId, kept);
    return stored;
  }

  stock(userId: string, deviceId: string): ServerStock | null {
    const entry = this.devices.get(userId)?.get(deviceId);
    if (entry === undefined) {
      return null;
    }
    return {
      device_id: deviceId,
      signed_prekey_id: entry.spk?.id ?? null,
      signed_prekey_created_at: entry.spk?.created_at ?? null,
      one_time_prekeys: entry.opks.length,
      highest_one_time_prekey_id: entry.high,
      ...(this.ascending ? {} : { unordered_ids: true }),
    };
  }

  upload(userId: string, deviceId: string, body: PrekeyUpload): ServerStock {
    const entry = this.devices.get(userId)?.get(deviceId);
    if (entry === undefined) {
      throw new Error("device not listed");
    }
    const uploads = body.one_time_prekeys ?? [];
    if (uploads.length > 50 || entry.opks.length + uploads.length > 100) {
      throw new Error("stock full");
    }
    const high = this.highAfter(entry, uploads.map((opk) => opk.id), body.after);
    if (high === null) {
      throw new Error("prekey id taken");
    }
    if (body.signed_prekey !== undefined) {
      entry.spk = { ...body.signed_prekey, created_at: 1 };
    }
    entry.opks.push(...uploads);
    entry.high = high;
    return this.stock(userId, deviceId) as ServerStock;
  }

  private highAfter(entry: DeviceStock, ids: number[], after: number | undefined): number | null {
    if (ids.some((id) => !Number.isInteger(id) || id < 1 || id > PREKEY_ID_MAX)) {
      return null;
    }
    if (this.ascending || after === undefined || ids.length === 0) {
      return ids.reduce<number | null>((last, id) => (last !== null && id > last ? id : null), entry.high);
    }
    const held = [...entry.opks.map((opk) => opk.id), ...ids];
    if (after !== entry.high || entry.high >= PREKEY_ID_MAX || new Set(held).size !== held.length) {
      return null;
    }
    return Math.max(entry.high + 1, ...ids);
  }

  claim(userId: string, deviceIds: string[]): { bundles: PrekeyBundle[]; missing: string[] } {
    this.claims += 1;
    const bundles: PrekeyBundle[] = [];
    const missing: string[] = [];
    for (const deviceId of deviceIds) {
      const entry = this.devices.get(userId)?.get(deviceId);
      if (entry === undefined || entry.spk === null) {
        missing.push(deviceId);
        continue;
      }
      const opk = entry.opks.splice(this.ascending ? 0 : (this.claims * 11) % Math.max(1, entry.opks.length), 1)[0] ?? null;
      bundles.push({
        device_id: deviceId,
        device_key: entry.key,
        signed_prekey: { id: entry.spk.id, public_key_jwk: entry.spk.public_key_jwk, signature: entry.spk.signature },
        one_time_prekey: opk,
      });
    }
    return { bundles, missing };
  }
}
