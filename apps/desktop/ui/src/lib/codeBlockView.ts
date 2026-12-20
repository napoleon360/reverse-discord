import type { Component } from "svelte";
import { writable } from "svelte/store";

export type CodeBlockView = Component<{ language: string | null; text: string }>;

export const codeBlockView = writable<CodeBlockView | null>(null);

let pending: Promise<void> | null = null;

export function loadCodeBlockView(): Promise<void> {
  pending ??= import("../components/CodeBlock.svelte").then(
    (loaded) => {
      codeBlockView.set(loaded.default);
    },
    () => {
      pending = null;
    },
  );
  return pending;
}
