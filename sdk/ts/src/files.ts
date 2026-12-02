import { readFile } from "node:fs/promises";
import { basename } from "node:path";
import { fileURLToPath } from "node:url";
import { BuilderError } from "./errors.ts";
import type { AttachmentRef } from "./types.ts";

export type FileSource =
  | string
  | URL
  | Uint8Array
  | ArrayBuffer
  | Blob
  | ReadableStream<Uint8Array>
  | AsyncIterable<Uint8Array | string>
  | Iterable<Uint8Array>;

export interface AttachmentOptions {
  name?: string;
  description?: string;
  spoiler?: boolean;
}

export interface PreparedFile {
  name: string;
  data: Uint8Array;
  contentType: string;
  description?: string;
  spoiler: boolean;
}

export const FileLimits = {
  FILES_PER_MESSAGE: 10,
  NAME: 255,
  DESCRIPTION: 1_024,
} as const;

const CONTENT_TYPES: Readonly<Record<string, string>> = {
  png: "image/png",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  gif: "image/gif",
  webp: "image/webp",
  txt: "text/plain",
  md: "text/markdown",
  csv: "text/csv",
  json: "application/json",
  pdf: "application/pdf",
  ogg: "audio/ogg",
  opus: "audio/ogg",
  mp3: "audio/mpeg",
  wav: "audio/wav",
  mp4: "video/mp4",
  webm: "video/webm",
  zip: "application/zip",
};

function controlFree(text: string): boolean {
  for (const char of text) {
    const point = char.codePointAt(0) ?? 0;
    if (point < 0x20 || (point >= 0x7f && point < 0xa0)) {
      return false;
    }
  }
  return true;
}

export function checkFileName(name: string): string {
  if (name === "" || name.trim() !== name || [...name].length > FileLimits.NAME || /[/\\]/.test(name) || !controlFree(name)) {
    throw new BuilderError(`a file name holds 1 to ${FileLimits.NAME} characters, without a slash, a control character or surrounding spaces, got ${JSON.stringify(name)}`);
  }
  return name;
}

function checkDescription(description: string | undefined): string | undefined {
  if (description === undefined) {
    return undefined;
  }
  const trimmed = description.trim();
  if (trimmed === "") {
    return undefined;
  }
  if ([...trimmed].length > FileLimits.DESCRIPTION || !controlFree(trimmed)) {
    throw new BuilderError(`a file description (alternative text) holds at most ${FileLimits.DESCRIPTION} printable characters`);
  }
  return trimmed;
}

function contentTypeOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot < 0 ? "application/octet-stream" : (CONTENT_TYPES[name.slice(dot + 1).toLowerCase()] ?? "application/octet-stream");
}

function isPath(source: unknown): source is string | URL {
  return typeof source === "string" || source instanceof URL;
}

function pathOf(source: string | URL): string {
  return source instanceof URL ? fileURLToPath(source) : source;
}

async function collect(chunks: AsyncIterable<Uint8Array | string> | Iterable<Uint8Array>): Promise<Uint8Array> {
  const parts: Uint8Array[] = [];
  let length = 0;
  const encoder = new TextEncoder();
  for await (const chunk of chunks) {
    const bytes = typeof chunk === "string" ? encoder.encode(chunk) : chunk;
    parts.push(bytes);
    length += bytes.length;
  }
  const joined = new Uint8Array(length);
  let offset = 0;
  for (const part of parts) {
    joined.set(part, offset);
    offset += part.length;
  }
  return joined;
}

async function readStream(stream: ReadableStream<Uint8Array>): Promise<Uint8Array> {
  const reader = stream.getReader();
  const parts: Uint8Array[] = [];
  for (;;) {
    const { done, value } = await reader.read();
    if (done) {
      break;
    }
    parts.push(value);
  }
  return collect(parts);
}

async function bytesOf(source: FileSource): Promise<Uint8Array> {
  if (isPath(source)) {
    return new Uint8Array(await readFile(pathOf(source)));
  }
  if (source instanceof Uint8Array) {
    return source;
  }
  if (source instanceof ArrayBuffer) {
    return new Uint8Array(source);
  }
  if (source instanceof Blob) {
    return new Uint8Array(await source.arrayBuffer());
  }
  if (source instanceof ReadableStream) {
    return readStream(source);
  }
  return collect(source);
}

export class AttachmentBuilder {
  #source: FileSource;
  #name: string | null;
  #description: string | undefined;
  #spoiler: boolean;

  constructor(source: FileSource, options: AttachmentOptions = {}) {
    this.#source = source;
    const named = options.name ?? (isPath(source) ? basename(pathOf(source)) : source instanceof Blob && "name" in source && typeof source.name === "string" ? source.name : null);
    this.#name = named === null ? null : checkFileName(named);
    this.#description = checkDescription(options.description);
    this.#spoiler = options.spoiler === true;
  }

  static from(input: FileInput): AttachmentBuilder {
    if (input instanceof AttachmentBuilder) {
      return input;
    }
    if (isPath(input)) {
      return new AttachmentBuilder(input);
    }
    const { source, ...options } = input;
    return new AttachmentBuilder(source, options);
  }

  get name(): string {
    if (this.#name === null) {
      throw new BuilderError("a file built from bytes or a stream needs a name: pass { name: \"image.png\" }");
    }
    return this.#name;
  }

  get description(): string | undefined {
    return this.#description;
  }

  get spoiler(): boolean {
    return this.#spoiler;
  }

  get url(): string {
    return `attachment://${this.name}`;
  }

  setName(name: string): this {
    this.#name = checkFileName(name);
    return this;
  }

  setDescription(description: string): this {
    this.#description = checkDescription(description);
    return this;
  }

  setSpoiler(spoiler = true): this {
    this.#spoiler = spoiler;
    return this;
  }

  async prepare(): Promise<PreparedFile> {
    const name = this.name;
    const data = await bytesOf(this.#source);
    if (data.length === 0) {
      throw new BuilderError(`the file ${name} is empty`);
    }
    return {
      name,
      data,
      contentType: contentTypeOf(name),
      spoiler: this.#spoiler,
      ...(this.#description === undefined ? {} : { description: this.#description }),
    };
  }
}

export type FileInput = AttachmentBuilder | string | URL | ({ source: FileSource } & AttachmentOptions);

export async function prepareFiles(inputs: readonly FileInput[]): Promise<PreparedFile[]> {
  if (inputs.length > FileLimits.FILES_PER_MESSAGE) {
    throw new BuilderError(`a message carries at most ${FileLimits.FILES_PER_MESSAGE} files`);
  }
  const builders = inputs.map((input) => AttachmentBuilder.from(input));
  const names = new Set<string>();
  for (const builder of builders) {
    if (names.has(builder.name)) {
      throw new BuilderError(`two files are named ${builder.name}: attachment:// references need distinct names`);
    }
    names.add(builder.name);
  }
  return Promise.all(builders.map((builder) => builder.prepare()));
}

export function attachmentRefs(files: readonly PreparedFile[], kept: readonly string[] = []): AttachmentRef[] {
  return [
    ...kept.map((id) => ({ id })),
    ...files.map((file, index) => ({
      id: index,
      filename: file.name,
      ...(file.description === undefined ? {} : { description: file.description }),
      ...(file.spoiler ? { spoiler: true } : {}),
    })),
  ];
}

export function multipartBody(payload: unknown, files: readonly PreparedFile[]): FormData {
  const form = new FormData();
  form.append("payload_json", JSON.stringify(payload));
  files.forEach((file, index) => {
    form.append(`files[${index}]`, new Blob([file.data as Uint8Array<ArrayBuffer>], { type: file.contentType }), file.name);
  });
  return form;
}
