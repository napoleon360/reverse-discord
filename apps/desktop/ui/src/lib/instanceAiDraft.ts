import type { InstanceAiPatch, InstanceAiSettings } from "./systemApi";

export type AiDraft = Required<Omit<InstanceAiPatch, "confirm_external">>;

export function draftOf(settings: InstanceAiSettings): AiDraft {
  return {
    enabled: settings.enabled,
    endpoint: settings.endpoint ?? null,
    model: settings.model ?? null,
    automod: settings.automod,
    external: settings.external,
    summary_window_minutes: settings.summary_window_minutes,
    summary_burst_messages: settings.summary_burst_messages,
    summary_retention_days: settings.summary_retention_days,
  };
}

export function editsOf(base: InstanceAiSettings, draft: AiDraft): Partial<AiDraft> {
  const before = draftOf(base);
  return Object.fromEntries(
    Object.entries(draft).filter(([key, value]) => value !== before[key as keyof AiDraft]),
  ) as Partial<AiDraft>;
}

export function acceptedService(settings: InstanceAiSettings): boolean {
  return settings.external_confirmed && (settings.external_service ?? null) === (settings.engine?.service ?? null);
}

export function changedElsewhere(base: InstanceAiSettings, latest: InstanceAiSettings): boolean {
  return (
    Object.keys(editsOf(base, draftOf(latest))).length > 0 ||
    acceptedService(base) !== acceptedService(latest) ||
    (latest.engine?.service ?? null) !== (base.engine?.service ?? null)
  );
}
