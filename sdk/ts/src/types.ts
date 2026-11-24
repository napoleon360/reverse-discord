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
  footer?: { text: string };
  thumbnail?: { url: string };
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

export type Component = ButtonComponent | SelectMenuComponent;

export interface ActionRow {
  components: Component[];
}

export interface MessageInteraction {
  id: Snowflake;
  name: string;
  user_id: Snowflake;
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

export type CommandOptionType = "string" | "integer" | "boolean" | "user" | "channel";

export interface CommandOption {
  name: string;
  description: string;
  type: CommandOptionType;
  required?: boolean;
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
  value: string | number | boolean;
}

export type InteractionData =
  | { type: "command"; command_id: Snowflake; name: string; options: ResolvedOption[] }
  | { type: "component"; custom_id: string; component_type: "button" | "select"; values: string[] };

export interface InteractionPayload {
  id: Snowflake;
  token: string;
  application_id: Snowflake;
  guild_id: Snowflake;
  channel_id: Snowflake;
  user: User;
  data: InteractionData;
  message?: Message;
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
