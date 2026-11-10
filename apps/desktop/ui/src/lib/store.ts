export type Channel = { id: string; name: string; kind: "text" | "voice" | "category" };

export let selectedChannel: Channel | null = null;
