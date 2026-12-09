import assert from "node:assert/strict";
import { test } from "node:test";
import { parseAccountLink, takeAccountLink } from "../src/lib/accountLink.ts";
import { coversHost, hostOf, toBytes, toText } from "../src/lib/passkeyCodec.ts";

const TOKEN = "ab".repeat(32);

test("account links read the token from the fragment and only on known paths", () => {
  assert.deepEqual(parseAccountLink("/verify-email", `#token=${TOKEN}`), { kind: "verify", token: TOKEN });
  assert.deepEqual(parseAccountLink("/reset-password/", `#token=${TOKEN.toUpperCase()}`), { kind: "reset", token: TOKEN });
  assert.deepEqual(parseAccountLink("/reset-password", "#token=abc"), { kind: "reset", token: "" });
  assert.deepEqual(parseAccountLink("/verify-email", ""), { kind: "verify", token: "" });
  assert.equal(parseAccountLink("/channels/1", `#token=${TOKEN}`), null);
  assert.equal(parseAccountLink("/", `#token=${TOKEN}`), null);
});

test("taking an account link wipes the token from the address bar", () => {
  const calls: string[] = [];
  const history = { state: null, replaceState: (_state: unknown, _title: string, url?: string | URL | null) => calls.push(String(url)) };
  assert.deepEqual(takeAccountLink({ pathname: "/verify-email", hash: `#token=${TOKEN}` }, history), { kind: "verify", token: TOKEN });
  assert.deepEqual(calls, ["/"]);
  assert.equal(takeAccountLink({ pathname: "/", hash: "" }, history), null);
  assert.deepEqual(calls, ["/"]);
});

test("base64url round-trips binary credential data without padding", () => {
  const bytes = new Uint8Array([0, 1, 2, 250, 251, 252, 253, 254, 255, 62, 63]);
  const text = toText(bytes.buffer);
  assert.equal(/[+/=]/.test(text), false);
  assert.deepEqual(new Uint8Array(toBytes(text)), bytes);
  assert.deepEqual(new Uint8Array(toBytes("-_8")), new Uint8Array([251, 255]));
  assert.equal(toText(new Uint8Array([]).buffer), "");
});

test("a relying party id covers its own host and subdomains only", () => {
  assert.equal(coversHost("rcord.exemple.fr", "rcord.exemple.fr"), true);
  assert.equal(coversHost("exemple.fr", "rcord.exemple.fr"), true);
  assert.equal(coversHost("rcord.exemple.fr", "exemple.fr"), false);
  assert.equal(coversHost("exemple.fr", "faux-exemple.fr"), false);
  assert.equal(coversHost("localhost", "127.0.0.1"), false);
  assert.equal(hostOf("https://RCORD.exemple.fr:8443/app"), "rcord.exemple.fr");
  assert.equal(hostOf("pas une adresse"), "");
});
