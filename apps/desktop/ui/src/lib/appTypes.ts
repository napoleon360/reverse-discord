import type { ChannelKind, Id, User } from "./api";

export type EmbedField = { name: string; value: string; inline?: boolean };

export type RichEmbed = {
  title?: string;
  description?: string;
  url?: string;
  color?: number;
  fields?: EmbedField[];
  footer?: { text: string; icon_url?: string };
  thumbnail?: { url: string };
  image?: { url: string };
  author?: { name: string; url?: string; icon_url?: string };
  timestamp?: number;
};

export type ButtonStyle = "primary" | "secondary" | "success" | "danger" | "link";

export type ButtonComponent = {
  type: "button";
  style: ButtonStyle;
  label?: string;
  emoji?: string;
  custom_id?: string;
  url?: string;
  disabled?: boolean;
};

export type SelectChoice = { label: string; value: string; description?: string; emoji?: string; default?: boolean };

export type SelectComponent = {
  type: "select";
  custom_id: string;
  placeholder?: string;
  options: SelectChoice[];
  min_values?: number;
  max_values?: number;
  disabled?: boolean;
};

export type EntitySelectKind = "user_select" | "role_select" | "mentionable_select" | "channel_select";

export type EntitySelectComponent = {
  type: EntitySelectKind;
  custom_id: string;
  placeholder?: string;
  min_values?: number;
  max_values?: number;
  disabled?: boolean;
  channel_types?: ChannelKind[];
  default_values?: Id[];
};

export type AppComponent = ButtonComponent | SelectComponent | EntitySelectComponent;

export type TextInputStyle = "short" | "paragraph";

export type TextInput = {
  custom_id: string;
  label: string;
  style?: TextInputStyle;
  placeholder?: string;
  value?: string;
  required?: boolean;
  min_length?: number;
  max_length?: number;
};

export type ModalCreate = {
  id: Id;
  interaction_id: Id;
  application_id: Id;
  application_name: string;
  application_icon_url?: string | null;
  guild_id?: Id | null;
  channel_id: Id;
  custom_id: string;
  title: string;
  components: TextInput[];
  expires_at_ms: number;
};

export type ModalValue = { custom_id: string; value: string };

export type ActionRow = { components: AppComponent[] };

export type MediaItem = { media: { url: string }; description?: string; spoiler?: boolean };

export type TextDisplayComponent = { type: "text_display"; content: string };

export type SectionComponent = {
  type: "section";
  components: TextDisplayComponent[];
  accessory: ButtonComponent | (MediaItem & { type: "thumbnail" });
};

export type LayoutBlock =
  | (ActionRow & { type: "action_row" })
  | SectionComponent
  | TextDisplayComponent
  | { type: "media_gallery"; items: MediaItem[] }
  | { type: "file"; file: { url: string }; spoiler?: boolean }
  | { type: "separator"; divider: boolean; spacing: "small" | "large" };

export type ContainerComponent = {
  type: "container";
  accent_color?: number;
  spoiler?: boolean;
  components: LayoutBlock[];
};

export type LayoutComponent = LayoutBlock | ContainerComponent;

export type MessageInteraction = {
  id: Id;
  name: string;
  user_id: Id;
  deferred?: boolean;
  context_menu?: boolean;
  personal?: boolean;
  control?: "button" | "menu" | "form";
};

export type AppMessage = {
  application_id?: Id;
  webhook_id?: Id;
  automation_id?: Id;
  feed_id?: Id;
  follow_id?: Id;
  author_name?: string;
  author_avatar_url?: string;
  embeds?: RichEmbed[];
  components?: ActionRow[];
  layout?: LayoutComponent[];
  interaction?: MessageInteraction;
  ephemeral?: boolean;
};

export type CommandOptionType =
  | "string"
  | "integer"
  | "boolean"
  | "user"
  | "channel"
  | "role"
  | "number"
  | "mentionable"
  | "subcommand"
  | "subcommand_group";

export type CommandChoice = { name: string; value: string | number };

export type CommandOption = {
  name: string;
  description: string;
  type: CommandOptionType;
  required?: boolean;
  choices?: CommandChoice[];
  options?: CommandOption[];
  min_value?: number;
  max_value?: number;
  min_length?: number;
  max_length?: number;
  autocomplete?: boolean;
};

export const COMMAND_CHAT_INPUT = 1;

export type IntegrationType = "guild_install" | "user_install";
export type InteractionPlace = "guild" | "bot_dm" | "private_channel";

export type ApplicationCommand = {
  id: Id;
  application_id: Id;
  guild_id?: Id | null;
  name: string;
  description: string;
  options?: CommandOption[];
  type?: number;
  default_member_permissions?: number | null;
  contexts?: InteractionPlace[];
  integration_types?: IntegrationType[];
};

export function isSlashCommand(command: ApplicationCommand): boolean {
  return (command.type ?? COMMAND_CHAT_INPUT) === COMMAND_CHAT_INPUT;
}

export type AvailableCommand = ApplicationCommand & {
  application_name: string;
  application_icon_url?: string | null;
  automation_id?: Id;
  personal?: boolean;
};

export type Application = {
  id: Id;
  owner_id: Id;
  name: string;
  description: string;
  icon_url?: string | null;
  bot: User;
  intents: number;
  created_at: number;
  command_count?: number;
  guild_count?: number;
  activity?: ApplicationActivity | null;
  integration_types?: IntegrationType[];
};

export type ActivityApproval = "none" | "pending" | "approved" | "rejected";

export type ApplicationActivity = {
  entry_url?: string | null;
  origin?: string | null;
  description?: string;
  max_players: number;
  enabled?: boolean;
  approval?: ActivityApproval;
  reviewed_at?: number | null;
};

export type CreatedApplication = { application: Application; token: string };

export type InstallableGuild = { id: Id; name: string; icon_url?: string | null; installed?: boolean };

export type InstallPreview = {
  id: Id;
  name: string;
  description: string;
  icon_url?: string | null;
  verified?: boolean;
  bot: User;
  guilds: InstallableGuild[];
  reads_messages?: boolean;
  integration_types?: IntegrationType[];
  personal?: PersonalInstallPreview;
};

export type PersonalInstallPreview = { account_id: Id; verified: boolean; installed?: boolean };

export type PersonalApplication = {
  application_id: Id;
  bot_user_id: Id;
  name: string;
  description: string;
  icon_url?: string | null;
  verified: boolean;
  command_count: number;
  installed_at: number;
};

export type ApplicationInstall = {
  guild_id: Id;
  application_id: Id;
  role_id?: Id | null;
  permissions: number;
  installed: boolean;
  bot: User;
  name: string;
  icon_url?: string | null;
};

export type Webhook = {
  id: Id;
  guild_id: Id;
  channel_id: Id;
  name: string;
  avatar_url?: string | null;
  created_by?: Id | null;
  created_at: number;
  token?: string;
  url?: string;
};

export type OptionValue = { name: string; value?: string | number | boolean; options?: OptionValue[] };

export type InteractionAccepted = {
  id: Id;
  application_id: Id;
  deadline_ms: number;
  automation_id?: Id;
  completed?: boolean;
  personal?: boolean;
};
