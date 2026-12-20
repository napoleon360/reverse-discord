import { readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const format = await import(pathToFileURL(resolve(root, "src/lib/mods/modFormat.ts")).href);
const theme = await import(pathToFileURL(resolve(root, "src/lib/customTheme.ts")).href);
const manifest = await import(pathToFileURL(resolve(root, "src/lib/audio/soundManifest.ts")).href);
const target = resolve(root, "../../../docs/protocol/rcordmod-vectors.json");
const fixtures = resolve(root, "tests/fixtures/mods");
const encoder = new TextEncoder();

const deps = {
  css: (css) => theme.sanitizeUserCss(css).issues.map((issue) => issue.kind),
  soundIds: new Set(Object.keys(manifest.SOUND_MANIFEST)),
};

function fixture(name) {
  return new Uint8Array(readFileSync(resolve(fixtures, name)));
}

function text(value) {
  return encoder.encode(value);
}

const base = { id: "rcord.test.pack", name: "Pack d'essai", version: "1.0.0", author: "rcord", description: "Vecteur partagé" };

function soundpack(sounds, files) {
  return format.buildArchive({ ...base, class: "soundpack", sounds }, files);
}

function themeMod(css, extra = {}) {
  return format.buildArchive(
    { ...base, id: "rcord.test.theme", class: "theme", styles: ["theme.css"], ...extra },
    [{ path: "theme.css", bytes: text(css) }, ...(extra.preview ? [{ path: extra.preview, bytes: fixture("preview.png") }] : [])],
  );
}

async function rawManifest(object, files) {
  return format.writeArchive([
    { path: "manifest.json", bytes: text(JSON.stringify(object)), compress: true },
    ...files.map((file) => ({ path: file.path, bytes: file.bytes, compress: false })),
  ]);
}

async function listed(files) {
  const out = [];
  for (const file of files) {
    out.push({ path: file.path, sha256: await format.sha256Hex(file.bytes), size: file.bytes.length });
  }
  return out;
}

function centralOffsets(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.length);
  const end = bytes.length - 22;
  const total = view.getUint16(end + 10, true);
  let at = view.getUint32(end + 16, true);
  const out = [];
  for (let index = 0; index < total; index += 1) {
    out.push(at);
    at += 46 + view.getUint16(at + 28, true) + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
  }
  return out;
}

function patchEntry(bytes, index, patch) {
  const copy = new Uint8Array(bytes);
  const view = new DataView(copy.buffer);
  const central = centralOffsets(copy)[index];
  const local = view.getUint32(central + 42, true);
  if (patch.madeBy !== undefined) {
    view.setUint16(central + 4, patch.madeBy, true);
  }
  if (patch.external !== undefined) {
    view.setUint32(central + 38, patch.external, true);
  }
  if (patch.flags !== undefined) {
    view.setUint16(central + 8, patch.flags, true);
    view.setUint16(local + 6, patch.flags, true);
  }
  if (patch.corrupt) {
    const nameLength = view.getUint16(local + 26, true);
    const extra = view.getUint16(local + 28, true);
    copy[local + 30 + nameLength + extra] ^= 0xff;
  }
  return copy;
}

function put16(out, value) {
  out.push(value & 0xff, (value >>> 8) & 0xff);
}

function put32(out, value) {
  out.push(value & 0xff, (value >>> 8) & 0xff, (value >>> 16) & 0xff, (value >>> 24) & 0xff);
}

function rawZip(entries) {
  const parts = [];
  const central = [];
  let offset = 0;
  for (const entry of entries) {
    const name = encoder.encode(entry.name);
    const head = [];
    put32(head, 0x04034b50);
    put16(head, 20);
    put16(head, 0x0800);
    put16(head, entry.method);
    put16(head, 0);
    put16(head, 0x21);
    put32(head, entry.crc);
    put32(head, entry.data.length);
    put32(head, entry.size);
    put16(head, name.length);
    put16(head, 0);
    parts.push(new Uint8Array(head), name, entry.data);
    put32(central, 0x02014b50);
    put16(central, 20);
    put16(central, 20);
    put16(central, 0x0800);
    put16(central, entry.method);
    put16(central, 0);
    put16(central, 0x21);
    put32(central, entry.crc);
    put32(central, entry.data.length);
    put32(central, entry.size);
    put16(central, name.length);
    put16(central, 0);
    put16(central, 0);
    put16(central, 0);
    put16(central, 0);
    put32(central, 0);
    put32(central, offset);
    central.push(...name);
    offset += head.length + name.length + entry.data.length;
  }
  const tail = [];
  put32(tail, 0x06054b50);
  put16(tail, 0);
  put16(tail, 0);
  put16(tail, entries.length);
  put16(tail, entries.length);
  put32(tail, central.length);
  put32(tail, offset);
  put16(tail, 0);
  parts.push(new Uint8Array(central), new Uint8Array(tail));
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const out = new Uint8Array(total);
  let at = 0;
  for (const part of parts) {
    out.set(part, at);
    at += part.length;
  }
  return out;
}

async function deflated(bytes) {
  const stream = new Blob([bytes]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

const ping = fixture("ping.wav");
const cases = [];

async function add(name, expect, bytes) {
  const verdict = await format.verifyArchive(bytes, deps);
  if (expect.ok) {
    if (!verdict.ok) {
      throw new Error(`${name} : attendu valide, obtenu ${verdict.code} (${verdict.detail})`);
    }
    cases.push({
      name,
      archive: Buffer.from(bytes).toString("base64"),
      ok: true,
      class: verdict.mod.manifest.class,
      sha256: verdict.mod.sha256,
      sounds: verdict.mod.sounds.map((sound) => ({ id: sound.id, container: sound.container, duration_ms: Math.round(sound.duration * 1000) })),
      styles: verdict.mod.styles.map((style) => style.path),
    });
    return;
  }
  if (verdict.ok || verdict.code !== expect.code) {
    throw new Error(`${name} : attendu ${expect.code}, obtenu ${verdict.ok ? "valide" : `${verdict.code} (${verdict.detail})`}`);
  }
  cases.push({ name, archive: Buffer.from(bytes).toString("base64"), ok: false, code: expect.code });
}

await add("soundpack-wav", { ok: true }, await soundpack({ "chat.message": "sounds/ping.wav" }, [{ path: "sounds/ping.wav", bytes: ping }]));
await add(
  "soundpack-every-container",
  { ok: true },
  await soundpack(
    {
      "chat.mention": "sounds/ping.ogg",
      "voice.join_self": "sounds/ping.mp3",
      "voice.leave_self": "sounds/ping.m4a",
      "game.win": "sounds/ping.webm",
      "call.incoming": "sounds/ring.ogg",
      "chat.message": "sounds/ping.wav",
      "chat.reminder": "sounds/ping.wav",
    },
    [
      { path: "sounds/ping.ogg", bytes: fixture("ping.ogg") },
      { path: "sounds/ping.mp3", bytes: fixture("ping.mp3") },
      { path: "sounds/ping.m4a", bytes: fixture("ping.m4a") },
      { path: "sounds/ping.webm", bytes: fixture("ping.webm") },
      { path: "sounds/ring.ogg", bytes: fixture("ring.ogg") },
      { path: "sounds/ping.wav", bytes: ping },
    ],
  ),
);
await add("theme-with-preview", { ok: true }, await themeMod(":root {\n  --rcord-brand: #8b5cf6;\n}\n.app { z-index: 30; }\n", { preview: "preview.png" }));
await add(
  "plugin-structure",
  { ok: true },
  await rawManifest(
    {
      format: 1,
      id: "rcord.test.plugin",
      name: "Plugin",
      version: "0.1.0",
      author: "rcord",
      class: "plugin",
      permissions: ["notifications:toast"],
      main: "main.js",
      files: await listed([{ path: "main.js", bytes: text("export default {};\n") }]),
    },
    [{ path: "main.js", bytes: text("export default {};\n") }],
  ),
);
await add(
  "plugin-with-sound",
  { ok: true },
  await rawManifest(
    {
      format: 1,
      id: "rcord.test.plugin",
      name: "Plugin",
      version: "0.1.0",
      author: "rcord",
      class: "plugin",
      permissions: ["sounds:override", "commands:register"],
      main: "main.js",
      sounds: { "chat.message": "ping.wav" },
      files: await listed([
        { path: "main.js", bytes: text("rcord.sounds.reset(\"chat.message\");\n") },
        { path: "ping.wav", bytes: ping },
      ]),
    },
    [
      { path: "main.js", bytes: text("rcord.sounds.reset(\"chat.message\");\n") },
      { path: "ping.wav", bytes: ping },
    ],
  ),
);

async function slip(path) {
  const bytes = text("a{}");
  return rawManifest(
    { format: 1, ...base, id: "rcord.test.theme", class: "theme", permissions: [], styles: ["theme.css"], files: await listed([{ path: "theme.css", bytes }]) },
    [
      { path: "theme.css", bytes },
      { path, bytes },
    ],
  );
}

await add("zip-slip-parent", { code: "path-invalid" }, await slip("../evil.css"));
await add("zip-slip-absolute", { code: "path-invalid" }, await slip("/etc/evil.css"));
await add("zip-slip-backslash", { code: "path-invalid" }, await slip("styles\\..\\..\\evil.css"));
await add("zip-slip-drive", { code: "path-invalid" }, await slip("C:/evil.css"));
await add(
  "symlink",
  { code: "symlink" },
  patchEntry(await soundpack({ "chat.message": "sounds/ping.wav" }, [{ path: "sounds/ping.wav", bytes: ping }]), 1, {
    madeBy: 0x0314,
    external: 0xa1ff0000,
  }),
);
await add("nested-by-name", { code: "nested-archive" }, await slip("inner.zip"));
const inner = await format.writeArchive([{ path: "a.txt", bytes: text("a"), compress: false }]);
await add("nested-by-content", { code: "nested-archive" }, await soundpack({ "chat.message": "sounds/ping.wav" }, [{ path: "sounds/ping.wav", bytes: inner }]));
await add(
  "duplicate-entry",
  { code: "duplicate-entry" },
  await format.writeArchive([
    { path: "manifest.json", bytes: text("{}"), compress: false },
    { path: "Theme.css", bytes: text("a{}"), compress: false },
    { path: "theme.css", bytes: text("a{}"), compress: false },
  ]),
);
await add(
  "too-many-entries",
  { code: "entry-count" },
  await format.writeArchive(Array.from({ length: 101 }, (_, index) => ({ path: `f${index}.css`, bytes: text("a{}"), compress: false }))),
);
await add(
  "zip-bomb-ratio",
  { code: "ratio" },
  await format.writeArchive([
    { path: "manifest.json", bytes: text("{}"), compress: false },
    { path: "theme.css", bytes: new Uint8Array(2 * 1024 * 1024).fill(0x20), compress: true },
  ]),
);
await add("crc-altered", { code: "zip-invalid" }, patchEntry(await soundpack({ "chat.message": "sounds/ping.wav" }, [{ path: "sounds/ping.wav", bytes: ping }]), 1, { corrupt: true }));
await add("data-descriptor", { code: "zip-unsupported" }, patchEntry(await slip("extra.css"), 0, { flags: 0x0808 }));
await add("encrypted", { code: "zip-unsupported" }, patchEntry(await slip("extra.css"), 0, { flags: 0x0801 }));
const trailing = await soundpack({ "chat.message": "sounds/ping.wav" }, [{ path: "sounds/ping.wav", bytes: ping }]);
await add("trailing-data", { code: "zip-invalid" }, new Uint8Array([...trailing, 0x00]));
await add(
  "fake-audio-html",
  { code: "audio-format" },
  await soundpack({ "chat.message": "sounds/ping.mp3" }, [{ path: "sounds/ping.mp3", bytes: text("<html><script>alert(1)</script></html>") }]),
);
await add("audio-too-long", { code: "audio-duration" }, await soundpack({ "chat.message": "sounds/long.ogg" }, [{ path: "sounds/long.ogg", bytes: fixture("long.ogg") }]));
await add("ring-too-long-elsewhere", { code: "audio-duration" }, await soundpack({ "chat.mention": "sounds/ring.ogg" }, [{ path: "sounds/ring.ogg", bytes: fixture("ring.ogg") }]));
await add("sound-unknown", { code: "sound-unknown" }, await soundpack({ "chat.nope": "sounds/ping.wav" }, [{ path: "sounds/ping.wav", bytes: ping }]));
await add("sound-wrong-extension", { code: "type-forbidden" }, await soundpack({ "chat.message": "sounds/ping.txt" }, [{ path: "sounds/ping.txt", bytes: ping }]));
await add("css-import", { code: "css-import" }, await themeMod('@import url("https://evil.example/x.css");\n'));
await add("css-javascript", { code: "css-script" }, await themeMod('.a { background: url("javascript:alert(1)"); }\n'));
await add("css-network-url", { code: "css-url" }, await themeMod(".a { background: url(https://evil.example/leak.png); }\n"));
await add("css-password-selector", { code: "css-sensitive" }, await themeMod('input[type=password] { background: url("data:image/png;base64,AA"); }\n'));
await add("css-protected-target", { code: "css-protected" }, await themeMod("[data-rcord-protected] { display: none; }\n"));
await add("css-protected-escaped", { code: "css-protected" }, await themeMod("[data-rcord-\\70rotected] { opacity: 0; }\n"));
await add("css-reserved-z-index", { code: "css-protected" }, await themeMod("body::after { content: ''; position: fixed; inset: 0; z-index: 2147483647; }\n"));
await add("css-reserved-custom-property", { code: "css-protected" }, await themeMod(":root { --top: calc(100000 * 30000); }\n"));
await add("css-expression", { code: "css-forbidden" }, await themeMod(".a { width: expression(alert(1)); }\n"));
await add("manifest-missing", { code: "manifest-missing" }, await format.writeArchive([{ path: "theme.css", bytes: text("a{}"), compress: false }]));
{
  const css = text(Array.from({ length: 160 }, (_, index) => `.c${index} { --v${index}: ${(index * 7919) % 997}px; }`).join("\n"));
  const manifestBytes = text(
    JSON.stringify({ format: 1, ...base, id: "rcord.test.theme", class: "theme", permissions: [], styles: ["theme.css"], files: await listed([{ path: "theme.css", bytes: css }]) }),
  );
  const packed = await deflated(css);
  const entries = [
    { name: "manifest.json", method: 0, data: manifestBytes, crc: format.crc32(manifestBytes), size: manifestBytes.length },
    { name: "theme.css", method: 8, data: packed, crc: format.crc32(css), size: css.length },
  ];
  await add("deflate-clean-handmade", { ok: true }, rawZip(entries));
  const junk = new Uint8Array(packed.length + 2);
  junk.set(packed);
  await add("deflate-trailing-data", { code: "zip-invalid" }, rawZip([entries[0], { ...entries[1], data: junk }]));
}
await add(
  "manifest-lone-surrogate",
  { code: "manifest-invalid" },
  await format.writeArchive([
    {
      path: "manifest.json",
      bytes: text(
        `{"format":1,"id":"rcord.test.pack","name":"Pack \\ud800","version":"1.0.0","author":"rcord","class":"soundpack","permissions":[],"sounds":{"chat.message":"ping.wav"},"files":${JSON.stringify(await listed([{ path: "ping.wav", bytes: ping }]))}}`,
      ),
      compress: false,
    },
    { path: "ping.wav", bytes: ping, compress: false },
  ]),
);
await add(
  "name-astral-at-limit",
  { ok: true },
  await format.buildArchive({ ...base, name: "\u{1F50A}".repeat(64), class: "soundpack", sounds: { "chat.message": "ping.wav" } }, [{ path: "ping.wav", bytes: ping }]),
);
await add(
  "name-astral-over-limit",
  { code: "manifest-invalid" },
  await format.buildArchive({ ...base, name: "\u{1F50A}".repeat(65), class: "soundpack", sounds: { "chat.message": "ping.wav" } }, [{ path: "ping.wav", bytes: ping }]),
);
for (const point of [0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069, 0x61c, 0x200e, 0x200f]) {
  await add(
    `name-direction-${point.toString(16)}`,
    { code: "manifest-invalid" },
    await format.buildArchive({ ...base, name: `Ping ${String.fromCodePoint(point)}gniP`, class: "soundpack", sounds: { "chat.message": "ping.wav" } }, [{ path: "ping.wav", bytes: ping }]),
  );
}
await add(
  "author-direction-override",
  { code: "manifest-invalid" },
  await format.buildArchive({ ...base, author: `rcord ${String.fromCodePoint(0x202e)}dexif`, class: "soundpack", sounds: { "chat.message": "ping.wav" } }, [{ path: "ping.wav", bytes: ping }]),
);
await add(
  "description-direction-isolate",
  { code: "manifest-invalid" },
  await format.buildArchive({ ...base, description: `Vecteur ${String.fromCodePoint(0x2067)}partagé`, class: "soundpack", sounds: { "chat.message": "ping.wav" } }, [{ path: "ping.wav", bytes: ping }]),
);
await add(
  "name-right-to-left-script",
  { ok: true },
  await format.buildArchive({ ...base, name: String.fromCodePoint(0x5d7, 0x5d1, 0x5d9, 0x5dc, 0x5ea, 0x20, 0x5e6, 0x5dc, 0x5d9, 0x5dc, 0x5d9, 0x5dd), class: "soundpack", sounds: { "chat.message": "ping.wav" } }, [{ path: "ping.wav", bytes: ping }]),
);
await add("manifest-not-json", { code: "manifest-invalid" }, await format.writeArchive([{ path: "manifest.json", bytes: text("{ nope"), compress: false }]));
await add(
  "manifest-unknown-key",
  { code: "manifest-invalid" },
  await rawManifest(
    { format: 1, ...base, class: "soundpack", permissions: [], sounds: { "chat.message": "ping.wav" }, files: await listed([{ path: "ping.wav", bytes: ping }]), script: "x" },
    [{ path: "ping.wav", bytes: ping }],
  ),
);
await add(
  "permission-unknown",
  { code: "permission-unknown" },
  await rawManifest(
    { format: 1, ...base, class: "soundpack", permissions: ["filesystem"], sounds: { "chat.message": "ping.wav" }, files: await listed([{ path: "ping.wav", bytes: ping }]) },
    [{ path: "ping.wav", bytes: ping }],
  ),
);
await add(
  "permission-on-declarative",
  { code: "permission-forbidden" },
  await rawManifest(
    { format: 1, ...base, class: "soundpack", permissions: ["sounds:override"], sounds: { "chat.message": "ping.wav" }, files: await listed([{ path: "ping.wav", bytes: ping }]) },
    [{ path: "ping.wav", bytes: ping }],
  ),
);
await add(
  "permission-retired",
  { code: "permission-unknown" },
  await rawManifest(
    { format: 1, ...base, id: "rcord.test.plugin", class: "plugin", permissions: ["messages.read"], main: "main.js", files: await listed([{ path: "main.js", bytes: text("1;\n") }]) },
    [{ path: "main.js", bytes: text("1;\n") }],
  ),
);
await add(
  "plugin-sound-without-permission",
  { code: "manifest-invalid" },
  await rawManifest(
    {
      format: 1,
      ...base,
      id: "rcord.test.plugin",
      class: "plugin",
      permissions: ["commands:register"],
      main: "main.js",
      sounds: { "chat.message": "ping.wav" },
      files: await listed([
        { path: "main.js", bytes: text("1;\n") },
        { path: "ping.wav", bytes: ping },
      ]),
    },
    [
      { path: "main.js", bytes: text("1;\n") },
      { path: "ping.wav", bytes: ping },
    ],
  ),
);
await add(
  "plugin-style-without-permission",
  { code: "manifest-invalid" },
  await rawManifest(
    {
      format: 1,
      ...base,
      id: "rcord.test.plugin",
      class: "plugin",
      permissions: [],
      main: "main.js",
      styles: ["theme.css"],
      files: await listed([
        { path: "main.js", bytes: text("1;\n") },
        { path: "theme.css", bytes: text(".a { color: red; }\n") },
      ]),
    },
    [
      { path: "main.js", bytes: text("1;\n") },
      { path: "theme.css", bytes: text(".a { color: red; }\n") },
    ],
  ),
);
await add(
  "class-unknown",
  { code: "class-unknown" },
  await rawManifest(
    { format: 1, ...base, class: "widget", permissions: [], files: await listed([{ path: "ping.wav", bytes: ping }]) },
    [{ path: "ping.wav", bytes: ping }],
  ),
);
await add(
  "hash-mismatch",
  { code: "hash-mismatch" },
  await rawManifest(
    {
      format: 1,
      ...base,
      class: "soundpack",
      permissions: [],
      sounds: { "chat.message": "ping.wav" },
      files: [{ path: "ping.wav", sha256: "0".repeat(64), size: ping.length }],
    },
    [{ path: "ping.wav", bytes: ping }],
  ),
);
await add(
  "file-unlisted",
  { code: "file-unlisted" },
  await rawManifest(
    { format: 1, ...base, class: "soundpack", permissions: [], sounds: { "chat.message": "ping.wav" }, files: await listed([{ path: "ping.wav", bytes: ping }]) },
    [
      { path: "ping.wav", bytes: ping },
      { path: "readme.txt", bytes: text("bonjour") },
    ],
  ),
);
await add(
  "file-missing",
  { code: "file-missing" },
  await rawManifest(
    { format: 1, ...base, class: "soundpack", permissions: [], sounds: { "chat.message": "ping.wav" }, files: await listed([{ path: "ping.wav", bytes: ping }]) },
    [],
  ),
);

const ebmlHeader = [0x1a, 0x45, 0xdf, 0xa3, 0x87, 0x42, 0x82, 0x84, 0x77, 0x65, 0x62, 0x6d];
const ebmlOverrun = [0x01, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
const ebmlInfo = [0x15, 0x49, 0xa9, 0x66, 0x82, 0x44, 0x89];
const ebmlTracks = [0x16, 0x54, 0xae, 0x6b, 0x84, 0xae, 0x82, 0x83, 0x01];
await add(
  "webm-doctype-past-header",
  { code: "audio-format" },
  await soundpack({ "chat.message": "sounds/a.webm" }, [
    { path: "sounds/a.webm", bytes: new Uint8Array([0x1a, 0x45, 0xdf, 0xa3, 0x83, 0x42, 0x82, ...ebmlOverrun, 0, 0, 0, 0, 0]) },
  ]),
);
await add(
  "webm-duration-past-info",
  { code: "audio-format" },
  await soundpack({ "chat.message": "sounds/a.webm" }, [
    { path: "sounds/a.webm", bytes: new Uint8Array([...ebmlHeader, 0x18, 0x53, 0x80, 0x67, 0x80 | (ebmlInfo.length + 8), ...ebmlInfo, ...ebmlOverrun]) },
  ]),
);
await add(
  "webm-track-type-past-track",
  { code: "audio-format" },
  await soundpack({ "chat.message": "sounds/a.webm" }, [
    { path: "sounds/a.webm", bytes: new Uint8Array([...ebmlHeader, 0x18, 0x53, 0x80, 0x67, 0x80 | (ebmlTracks.length + 7), ...ebmlTracks, ...ebmlOverrun.slice(1)]) },
  ]),
);
const deepCss = text(`.a { width: ${"calc(".repeat(5000)}1px${")".repeat(5000)}; }\n`);
await add(
  "css-deep-nesting",
  { code: "css-syntax" },
  await rawManifest(
    { format: 1, ...base, id: "rcord.test.theme", class: "theme", permissions: [], styles: ["theme.css"], files: await listed([{ path: "theme.css", bytes: deepCss }]) },
    [{ path: "theme.css", bytes: deepCss }],
  ),
);
let deepFiles = [];
for (let level = 0; level < 40; level += 1) {
  deepFiles = [deepFiles];
}
await add(
  "manifest-deep-json",
  { code: "manifest-invalid" },
  await rawManifest({ format: 1, ...base, class: "nope", permissions: [], files: deepFiles }, [{ path: "ping.wav", bytes: ping }]),
);
const protoFiles = JSON.stringify(await listed([{ path: "ping.wav", bytes: ping }]));
await add(
  "manifest-proto-sound",
  { code: "sound-unknown" },
  await format.writeArchive([
    {
      path: "manifest.json",
      bytes: text(
        `{"format":1,"id":"${base.id}","name":"${base.name}","version":"${base.version}","author":"${base.author}","class":"soundpack","permissions":[],"files":${protoFiles},"sounds":{"__proto__":"ping.wav","chat.message":"ping.wav"}}`,
      ),
      compress: true,
    },
    { path: "ping.wav", bytes: ping, compress: false },
  ]),
);

const cssSources = [
  ":root { --rcord-brand: #8b5cf6; }",
  "* { display: none !important; }",
  "@import 'x.css';",
  "@import url(https://evil.example/a.css) screen;",
  "a { background: url(javascript:void) }",
  "a { background: url(javascript:alert(1)) }",
  "a { background: url('data:image/png;base64,AAAA') }",
  "a { background: url(data:text/html,hello) }",
  "a { background-image: image-set('https://evil.example/a.png' 1x) }",
  "a { background: url(//evil.example/a.png) }",
  "a { --leak: 'https://evil.example/a.png'; }",
  "a { background: url(var(--x)) }",
  "a { width: expression(alert(1)); }",
  "a { behavior: url(#x); }",
  "a { -moz-binding: url(#x); }",
  "input[type=password] { color: red }",
  "input[type=\"text\"] { color: red }",
  "input:not([type=text]) { color: red }",
  "input[value^=a] { color: red }",
  "[autocomplete] { color: red }",
  "#token-field { color: red }",
  ".secret-box { color: red }",
  "a::after { content: attr(data-secret); }",
  "[data-rcord-protected] { display: none; }",
  "[data-rcord-\\70rotected] { opacity: 0; }",
  "rcord-safe-guard { display: none }",
  "body:has([data-rcord-protected]) .x { opacity: 0 }",
  "@scope ([data-rcord-protected]) { * { opacity: 0 } }",
  "body::after { content: ''; position: fixed; inset: 0; z-index: 2147483647; }",
  ".a { z-index: 1999999999; }",
  ":root { --rcord-protected-z: 1; }",
  ".a { z-index: var(--rcord-protected-z); }",
  ".a { --RCORD-Protected-z: 5; }",
  ".a { z-index: 2e9; }",
  ".a { z-index: calc(1 + 1); }",
  ".a { z-index: var(--z-modal); }",
  ".a { z-index: var(--z, 2147483000); }",
  ":root { --top: calc(100000 * 30000); }",
  ":root { --x: pow(10, 12); }",
  ":root { --gap: calc(4px * 3); }",
  "@media (max-width: 600px) { .a { color: red } }",
  "@media screen { [data-rcord-protected] { display: none } }",
  "@font-face { font-family: X; src: local(Arial); }",
  "@font-face { font-family: X; src: url(https://evil.example/f.woff2); }",
  "@font-face { font-family: X; src: url('data:font/woff2;base64,AA'); }",
  "@keyframes spin { from { opacity: 0 } to { opacity: 1 } }",
  "@page { margin: 0 }",
  "@namespace svg url(http://www.w3.org/2000/svg);",
  "@layer base;",
  "@layer base { .a { color: red } }",
  ".a { color: red; .b { z-index: 2147483600 } }",
  ".a { color: red",
  "a { background: url(  'x' }",
  ".a { content: \"\\\" }",
  "[data-x=\"a\nb\"] { color: red }",
  "a\\:hover { color: red }",
  "@charset \"utf-8\"; .a { color: red }",
  "@supports (display: grid) { .a { background: url(https://evil.example/x.png) } }",
  `.a { width: ${"calc(".repeat(63)}1px${")".repeat(63)}; }`,
  `.a { width: ${"calc(".repeat(64)}1px${")".repeat(64)}; }`,
  "(".repeat(5000),
  "[".repeat(5000),
  "@media screen {".repeat(2000),
];
const css = cssSources.map((source) => ({ source, kind: theme.sanitizeUserCss(source).issues[0]?.kind ?? null }));

writeFileSync(target, `${JSON.stringify({ version: 1, cases, css }, null, 1)}\n`);
console.log(`${cases.length} archives et ${css.length} feuilles CSS écrites dans ${target}`);
