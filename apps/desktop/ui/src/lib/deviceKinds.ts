export type DeviceKind = "headphones" | "headset" | "speakers" | "studio-mic" | "builtin-mic" | "generic-mic" | "generic-output";

export type FormFactor =
  | "remote-network"
  | "speakers"
  | "line-level"
  | "headphones"
  | "microphone"
  | "headset"
  | "handset"
  | "digital-passthrough"
  | "spdif"
  | "digital-display"
  | "unknown";

export const DEVICE_KIND_LABELS: Readonly<Record<DeviceKind, string>> = {
  headphones: "Casque",
  headset: "Micro-casque",
  speakers: "Haut-parleurs",
  "studio-mic": "Micro USB ou studio",
  "builtin-mic": "Micro intégré",
  "generic-mic": "Micro",
  "generic-output": "Sortie audio",
};

export const DEVICE_KIND_PATHS: Readonly<Record<DeviceKind, readonly string[]>> = {
  headphones: ["M4 15v-3a8 8 0 0 1 16 0v3", "M4 15h3v6H5a1 1 0 0 1-1-1z", "M20 15h-3v6h2a1 1 0 0 0 1-1z"],
  headset: ["M4 14v-2a8 8 0 0 1 16 0v2", "M4 14h3v5H5a1 1 0 0 1-1-1z", "M20 14h-3v5h2a1 1 0 0 0 1-1z", "M18.5 19c0 1.7-1.6 2.5-4 2.5H12"],
  speakers: ["M6 3h12v18H6z", "M12 15.5m-3 0a3 3 0 1 0 6 0a3 3 0 1 0-6 0", "M12 7.5h.01"],
  "studio-mic": ["M9 3h6v8a3 3 0 0 1-6 0z", "M9 7h6", "M6 11a6 6 0 0 0 12 0", "M12 17v4", "M8 21h8"],
  "builtin-mic": ["M3 5h18v11H3z", "M1.5 19h21", "M12 10.5h.01"],
  "generic-mic": ["M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3z", "M6 11a6 6 0 0 0 12 0", "M12 17v4"],
  "generic-output": ["M4 9v6h4l5 4V5L8 9z", "M16.5 8.5a5 5 0 0 1 0 7", "M19 6a8.5 8.5 0 0 1 0 12"],
};

const HEADSET = /(micro[- ]?casque|headset|casque[- ]micro|airpods|buds|hands[- ]?free|mains[- ]libres|arctis|hyperx cloud|blackshark|kraken|astro a|g ?pro x|virtuoso|void|corsair hs|steelseries|jabra|plantronics|poly |hs\d{2})/i;
const HEADPHONES = /(headphones?|casque|écouteurs?|ecouteurs?|earphones?|earbuds?|ear ?pods|in-ear|intra)/i;
const SPEAKERS = /(speakers?|haut[- ]?parleurs?|enceintes?|realtek.*(output|sortie)|monitor audio|soundbar|barre de son|display audio|hdmi|displayport|nvidia high definition|amd high definition)/i;
const STUDIO = /(usb|yeti|blue snowball|shure|rode|røde|audio-technica|at2020|elgato wave|hyperx quadcast|samson|fifine|focusrite|scarlett|xlr|condenser|podcast|studio|interface)/i;
const BUILTIN = /(intégré|integre|built[- ]?in|internal|interne|array|réseau de micros|realtek|intel.*smart sound|laptop|portable|webcam|camera|caméra|facetime)/i;

const HEADSET_FACTORS: ReadonlySet<FormFactor> = new Set(["headset", "handset"]);

function normalized(label: string): string {
  return label.normalize("NFKC").replace(/\s+/g, " ").trim();
}

export function classifyInput(label: string, factor: FormFactor = "unknown"): DeviceKind {
  const text = normalized(label);
  if (HEADSET_FACTORS.has(factor) || HEADSET.test(text) || HEADPHONES.test(text)) {
    return "headset";
  }
  if (STUDIO.test(text)) {
    return "studio-mic";
  }
  if (BUILTIN.test(text)) {
    return "builtin-mic";
  }
  if (factor === "microphone") {
    return "studio-mic";
  }
  return "generic-mic";
}

export function classifyOutput(label: string, factor: FormFactor = "unknown"): DeviceKind {
  const text = normalized(label);
  if (HEADSET_FACTORS.has(factor) || HEADSET.test(text)) {
    return "headset";
  }
  if (factor === "headphones" || HEADPHONES.test(text)) {
    return "headphones";
  }
  if (factor === "speakers" || factor === "digital-display" || factor === "line-level" || SPEAKERS.test(text)) {
    return "speakers";
  }
  return "generic-output";
}

export function readFormFactor(value: unknown): FormFactor {
  const known: readonly FormFactor[] = [
    "remote-network",
    "speakers",
    "line-level",
    "headphones",
    "microphone",
    "headset",
    "handset",
    "digital-passthrough",
    "spdif",
    "digital-display",
    "unknown",
  ];
  return typeof value === "string" && (known as readonly string[]).includes(value) ? (value as FormFactor) : "unknown";
}

export type FactorEntry = { name: string; flow: "render" | "capture"; factor: FormFactor };

export function factorFor(label: string, flow: "render" | "capture", entries: readonly FactorEntry[]): FormFactor {
  const wanted = normalized(label).toLowerCase();
  if (wanted === "") {
    return "unknown";
  }
  const match = entries.find((entry) => {
    const name = normalized(entry.name).toLowerCase();
    return entry.flow === flow && name !== "" && (wanted === name || wanted.includes(name) || name.includes(wanted));
  });
  return match?.factor ?? "unknown";
}
