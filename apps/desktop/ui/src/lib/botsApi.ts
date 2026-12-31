import { idSegment, postForm, request } from "./apiAll";
import type { Id } from "./apiAll";
import type {
  Application,
  ApplicationCommand,
  ApplicationInstall,
  AvailableCommand,
  CreatedApplication,
  InstallPreview,
  IntegrationType,
  CommandChoice,
  InteractionAccepted,
  ModalValue,
  OptionValue,
  Webhook,
} from "./appTypes";

export function listApplications(): Promise<Application[]> {
  return request<Application[]>("GET", "/applications");
}

export function createApplication(name: string, description: string): Promise<CreatedApplication> {
  return request<CreatedApplication>("POST", "/applications", { name, description });
}

export function updateApplication(
  applicationId: Id,
  patch: { name?: string; description?: string; integration_types?: IntegrationType[] },
): Promise<Application> {
  return request<Application>("PATCH", `/applications/${idSegment(applicationId)}`, patch);
}

export function deleteApplication(applicationId: Id): Promise<void> {
  return request<void>("DELETE", `/applications/${idSegment(applicationId)}`);
}

export function uploadApplicationAvatar(applicationId: Id, file: File): Promise<Application> {
  return postForm<Application>(`/applications/${idSegment(applicationId)}/avatar`, {}, file);
}

export function removeApplicationAvatar(applicationId: Id): Promise<Application> {
  return request<Application>("DELETE", `/applications/${idSegment(applicationId)}/avatar`);
}

export function resetBotToken(applicationId: Id): Promise<{ application_id: Id; token: string }> {
  return request("POST", `/applications/${idSegment(applicationId)}/bot/reset-token`, {});
}

export function setIntents(applicationId: Id, intents: number): Promise<Application> {
  return request<Application>("PUT", `/applications/${idSegment(applicationId)}/intents`, { intents });
}

export function applicationCommands(applicationId: Id): Promise<ApplicationCommand[]> {
  return request<ApplicationCommand[]>("GET", `/applications/${idSegment(applicationId)}/commands`);
}

export function installPreview(applicationId: Id): Promise<InstallPreview> {
  return request<InstallPreview>("GET", `/applications/${idSegment(applicationId)}/install`);
}

export function installApplication(
  applicationId: Id,
  guildId: Id,
  permissions: number,
  read: InstallPreview,
): Promise<ApplicationInstall> {
  return request<ApplicationInstall>("POST", `/applications/${idSegment(applicationId)}/install`, {
    guild_id: guildId,
    permissions,
    ...(read.verified === undefined
      ? {}
      : { shown: { name: read.name, icon_url: read.icon_url ?? null, verified: read.verified } }),
  });
}

export function guildApplications(guildId: Id): Promise<ApplicationInstall[]> {
  return request<ApplicationInstall[]>("GET", `/guilds/${idSegment(guildId)}/applications`);
}

export function guildCommands(guildId: Id): Promise<AvailableCommand[]> {
  return request<AvailableCommand[]>("GET", `/guilds/${idSegment(guildId)}/commands`);
}

export function dmCommands(dmId: Id): Promise<AvailableCommand[]> {
  return request<AvailableCommand[]>("GET", `/dms/${idSegment(dmId)}/commands`);
}

export function listWebhooks(guildId: Id): Promise<Webhook[]> {
  return request<Webhook[]>("GET", `/guilds/${idSegment(guildId)}/webhooks`);
}

export function createWebhook(guildId: Id, channelId: Id, name: string): Promise<Webhook> {
  return request<Webhook>("POST", `/guilds/${idSegment(guildId)}/webhooks`, {
    channel_id: channelId,
    name,
  });
}

export function deleteWebhook(webhookId: Id): Promise<void> {
  return request<void>("DELETE", `/webhooks/${idSegment(webhookId)}`);
}

export function runCommand(channelId: Id, commandId: Id, options: OptionValue[]): Promise<InteractionAccepted> {
  return request<InteractionAccepted>("POST", "/interactions", {
    type: "command",
    channel_id: channelId,
    command_id: commandId,
    options,
  });
}

export function runContextCommand(
  channelId: Id,
  commandId: Id,
  kind: "user_command" | "message_command",
  targetId: Id,
): Promise<InteractionAccepted> {
  return request<InteractionAccepted>("POST", "/interactions", {
    type: kind,
    channel_id: channelId,
    command_id: commandId,
    target_id: targetId,
  });
}

export function submitModal(modalId: Id, values: ModalValue[]): Promise<InteractionAccepted> {
  return request<InteractionAccepted>("POST", "/interactions", {
    type: "modal_submit",
    modal_id: modalId,
    values,
  });
}

export async function autocompleteCommand(
  channelId: Id,
  commandId: Id,
  options: OptionValue[],
  focused: string,
): Promise<CommandChoice[]> {
  const answer = await request<{ choices?: CommandChoice[] }>("POST", "/interactions", {
    type: "autocomplete",
    channel_id: channelId,
    command_id: commandId,
    options,
    focused,
  });
  return Array.isArray(answer.choices) ? answer.choices : [];
}

export function pressComponent(
  channelId: Id,
  messageId: Id,
  customId: string,
  values: string[] = [],
): Promise<InteractionAccepted> {
  return request<InteractionAccepted>("POST", "/interactions", {
    type: "component",
    channel_id: channelId,
    message_id: messageId,
    custom_id: customId,
    values,
  });
}
