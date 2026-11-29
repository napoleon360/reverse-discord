export type Snowflake = string;

export interface User {
  id: Snowflake;
  username: string;
  display_name?: string | null;
  avatar_url?: string | null;
  bot?: boolean;
}

export interface Guild {
  id: Snowflake;
  name: string;
  owner_id: Snowflake;
  icon_url?: string | null;
}

export interface EmbedField {
  name: string;
  value: string;
  inline?: boolean;
}

export interface RichEmbed {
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
}

export type ButtonStyle = "primary" | "secondary" | "success" | "danger" | "link";

export interface ButtonComponent {
  type: "button";
  style: ButtonStyle;
  label?: string;
  emoji?: string;
  custom_id?: string;
  url?: string;
  disabled?: boolean;
}

export interface SelectOption {
  label: string;
  value: string;
  description?: string;
  default?: boolean;
}

export interface SelectMenuComponent {
  type: "select";
  custom_id: string;
  placeholder?: string;
  options: SelectOption[];
  min_values?: number;
  max_values?: number;
  disabled?: boolean;
}

export type EntitySelectType = "user_select" | "role_select" | "channel_select";

export interface EntitySelectComponent {
  type: EntitySelectType;
  custom_id: string;
  placeholder?: string;
  min_values?: number;
  max_values?: number;
  disabled?: boolean;
}

export type Component = ButtonComponent | SelectMenuComponent | EntitySelectComponent;

export type TextInputStyle = "short" | "paragraph";

export interface TextInput {
  custom_id: string;
  label: string;
  style?: TextInputStyle;
  placeholder?: string;
  value?: string;
  required?: boolean;
  min_length?: number;
  max_length?: number;
}

export interface ModalSpec {
  custom_id: string;
  title: string;
  components: TextInput[];
}

export interface ModalValue {
  custom_id: string;
  value: string;
}

export interface ActionRow {
  components: Component[];
}

export interface MessageInteraction {
  id: Snowflake;
  name: string;
  user_id: Snowflake;
  deferred?: boolean;
}

export interface AppMessage {
  application_id?: Snowflake;
  webhook_id?: Snowflake;
  automation_id?: Snowflake;
  author_name?: string;
  author_avatar_url?: string;
  embeds?: RichEmbed[];
  components?: ActionRow[];
  interaction?: MessageInteraction;
  ephemeral?: boolean;
}

export interface Message {
  id: Snowflake;
  channel_id: Snowflake;
  guild_id?: Snowflake;
  author_id: Snowflake;
  content: string;
  edited?: boolean;
  author_bot?: boolean;
  mentions?: User[];
  reply_to?: Snowflake | null;
  app?: AppMessage;
}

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

export interface CommandChoice {
  name: string;
  value: string | number;
}

export interface CommandOption {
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
}

export interface CommandSpec {
  name: string;
  description: string;
  options?: CommandOption[];
}

export interface ApplicationCommand extends CommandSpec {
  id: Snowflake;
  application_id: Snowflake;
  guild_id?: Snowflake | null;
}

export interface ResolvedOption {
  name: string;
  type: CommandOptionType;
  value: string | number | boolean | null;
  options?: ResolvedOption[];
  focused?: boolean;
}

export type ComponentType = "button" | "select" | EntitySelectType;

export type InteractionData =
  | { type: "command"; command_id: Snowflake; name: string; options: ResolvedOption[] }
  | { type: "component"; custom_id: string; component_type: ComponentType; values: string[] }
  | { type: "modal_submit"; custom_id: string; fields: ModalValue[] }
  | { type: "autocomplete"; command_id: Snowflake; name: string; options: ResolvedOption[] };

export interface InteractionPayload {
  id: Snowflake;
  token: string;
  application_id: Snowflake;
  guild_id: Snowflake;
  channel_id: Snowflake;
  user: User;
  data: InteractionData;
  message?: Message;
  app_permissions?: number;
}

export interface GuildMemberDetail {
  user: User;
  role_ids: Snowflake[];
  nick?: string;
  timed_out_until?: number;
}

export interface VoiceServerUpdate {
  guild_id: Snowflake;
  channel_id: Snowflake;
  endpoint: string;
  ticket: string;
  expires_in_secs: number;
  mode: "sfu" | "p2p";
  frame_ms: number;
  packet_max_bytes: number;
  frames_per_second: number;
}

export interface VoiceStateRefused {
  guild_id?: Snowflake | null;
  channel_id?: Snowflake | null;
  code: number;
  message: string;
}

export interface ReadyPayload {
  session_id: string;
  resume_gateway_url?: string;
  user: User;
  guilds: Guild[];
  application?: { id: Snowflake; intents: number };
}

export interface InteractionMessage {
  content?: string;
  embeds?: RichEmbed[];
  components?: ActionRow[];
  ephemeral?: boolean;
}

export interface CreateMessage {
  content?: string;
  embeds?: RichEmbed[];
  components?: ActionRow[];
  reply_to?: Snowflake;
}

export interface GatewayFrame {
  op: number;
  d?: unknown;
  s?: number | null;
  t?: string | null;
}

export interface Logger {
  info(message: string): void;
  warn(message: string): void;
  error(message: string): void;
}
