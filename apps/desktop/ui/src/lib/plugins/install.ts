import { ARCHIVE_MAX_BYTES, CODE_MAX_BYTES, MANIFEST_MAX_BYTES, buildArchive } from "../mods/modFormat";

export type Picked = { name: string; bytes: Uint8Array };

export type Bundle = { ok: true; archive: Uint8Array; source: "rcordmod" | "js" } | { ok: false; message: string };

const LOOSE_KEYS = new Set(["format", "id", "name", "version", "author", "description", "class", "permissions", "main", "files"]);

function text(value: unknown): string {
  return typeof value === "string" ? value : "";
}

export async function bundleFiles(files: readonly Picked[]): Promise<Bundle> {
  const archives = files.filter((file) => /\.rcordmod$/i.test(file.name));
  const scripts = files.filter((file) => /\.js$/i.test(file.name));
  const manifests = files.filter((file) => /\.json$/i.test(file.name));
  if (archives.length === 1 && files.length === 1) {
    if (archives[0].bytes.length > ARCHIVE_MAX_BYTES) {
      return { ok: false, message: "L'archive dépasse 16 Mo." };
    }
    return { ok: true, archive: archives[0].bytes, source: "rcordmod" };
  }
  if (scripts.length !== 1 || manifests.length !== 1 || files.length !== 2) {
    return {
      ok: false,
      message: "Sélectionnez une archive .rcordmod, ou le script .js et son manifest.json ensemble (deux fichiers).",
    };
  }
  const [script] = scripts;
  const [manifestFile] = manifests;
  if (script.bytes.length > CODE_MAX_BYTES) {
    return { ok: false, message: "Le script dépasse 256 Ko." };
  }
  if (manifestFile.bytes.length > MANIFEST_MAX_BYTES) {
    return { ok: false, message: "manifest.json dépasse 64 Ko." };
  }
  let raw: unknown;
  try {
    raw = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(manifestFile.bytes));
  } catch {
    return { ok: false, message: "manifest.json est illisible (JSON en UTF-8 attendu)." };
  }
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    return { ok: false, message: "manifest.json doit contenir un objet." };
  }
  const manifest = raw as Record<string, unknown>;
  const extra = Object.keys(manifest).find((key) => !LOOSE_KEYS.has(key));
  if (extra !== undefined) {
    return {
      ok: false,
      message: `Clé « ${extra.slice(0, 32)} » refusée : un plugin avec des sons ou du CSS s'importe en archive .rcordmod.`,
    };
  }
  if (manifest.class !== "plugin") {
    return { ok: false, message: "manifest.json doit déclarer \"class\": \"plugin\"." };
  }
  if (manifest.main !== undefined && manifest.main !== script.name) {
    return { ok: false, message: `manifest.json désigne « ${text(manifest.main).slice(0, 64)} » mais le script choisi s'appelle « ${script.name} ».` };
  }
  if (manifest.permissions !== undefined && (!Array.isArray(manifest.permissions) || manifest.permissions.some((entry) => typeof entry !== "string"))) {
    return { ok: false, message: "manifest.json : permissions doit être une liste de textes." };
  }
  const archive = await buildArchive(
    {
      id: text(manifest.id),
      name: text(manifest.name),
      version: text(manifest.version),
      author: text(manifest.author),
      description: text(manifest.description),
      class: "plugin",
      permissions: (manifest.permissions as string[] | undefined) ?? [],
      main: script.name,
    },
    [{ path: script.name, bytes: script.bytes }],
  );
  return { ok: true, archive, source: "js" };
}
