import { writable } from "svelte/store";
import type { DiscoverSection } from "./discover";

export const discoverSection = writable<DiscoverSection>("servers");
