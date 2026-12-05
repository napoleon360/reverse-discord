import { writable } from "svelte/store";
import type { InfoField } from "./natives";

export type NativeDialog =
  | { kind: "password"; secret: string; length: number; symbols: boolean }
  | { kind: "diagnostics"; fields: InfoField[]; report: string; private: boolean };

export const nativeDialog = writable<NativeDialog | null>(null);
