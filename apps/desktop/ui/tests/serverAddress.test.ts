import { strict as assert } from "node:assert";
import { test } from "node:test";
import {
  CLEAR_TEXT_REFUSED,
  normalizeServerAddress,
  sameServer,
  serverAddressIssue,
  socketAddress,
} from "../src/lib/serverAddress.ts";

test("encrypted servers are accepted and normalised", () => {
  assert.equal(normalizeServerAddress(" https://Pi.Tailnet.ts.net/ "), "https://pi.tailnet.ts.net");
  assert.equal(normalizeServerAddress("https://chat.example.org:8443//"), "https://chat.example.org:8443");
  assert.equal(normalizeServerAddress("https://chat.example.org/rcord/"), "https://chat.example.org/rcord");
  assert.equal(serverAddressIssue("https://100.64.0.1"), null);
});

test("clear http is only accepted for localhost and 127.0.0.1", () => {
  assert.equal(normalizeServerAddress("http://127.0.0.1:8080"), "http://127.0.0.1:8080");
  assert.equal(normalizeServerAddress("http://LOCALHOST:5173/"), "http://localhost:5173");
  for (const refused of [
    "http://100.64.0.1:8080",
    "http://192.168.1.20:8080",
    "http://pi.tailnet.ts.net",
    "http://[::1]:8080",
    "http://127.0.0.2",
    "http://localhost.evil.example",
  ]) {
    assert.equal(serverAddressIssue(refused), CLEAR_TEXT_REFUSED, refused);
    assert.throws(() => normalizeServerAddress(refused), refused);
  }
});

test("credentials, queries, odd schemes and blanks are refused", () => {
  for (const refused of [
    "http://127.0.0.1:8080@evil.example",
    "https://user:pass@chat.example.org",
    "https://chat.example.org/?x=1",
    "https://chat.example.org/#top",
    "ftp://chat.example.org",
    "javascript:alert(1)",
    "chat.example.org",
    "   ",
  ]) {
    assert.notEqual(serverAddressIssue(refused), null, refused);
  }
});

test("sockets follow the scheme of their server", () => {
  assert.equal(socketAddress("https://chat.example.org", "/gateway"), "wss://chat.example.org/gateway");
  assert.equal(
    socketAddress("http://127.0.0.1:8080", "/api/v1/voice/relay"),
    "ws://127.0.0.1:8080/api/v1/voice/relay",
  );
  assert.throws(() => socketAddress("http://pi.lan:8080", "/gateway"));
});

test("only links of the server itself are kept", () => {
  assert.equal(
    sameServer("https://chat.example.org/api/v1/avatars/7_ab", "https://chat.example.org"),
    "https://chat.example.org/api/v1/avatars/7_ab",
  );
  assert.equal(sameServer("https://cdn.example.org/a.png", "https://chat.example.org"), null);
  assert.equal(sameServer("http://chat.example.org/a.png", "https://chat.example.org"), null);
  assert.equal(sameServer("not a url", "https://chat.example.org"), null);
});
