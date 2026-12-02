import { ContextMenuCommandBuilder, SlashCommandBuilder, validateCommands } from "./builders.ts";
import { BuilderError } from "./errors.ts";
import type { AutoDeferOptions, Interaction } from "./interaction.ts";
import type { CommandSpec, GatewayEventName, GatewayEvents, Snowflake } from "./types.ts";

export interface RouterHost {
  readonly logger: { error(message: string): void; warn(message: string): void };
}

export type Handler<Bot> = (interaction: Interaction, bot: Bot) => unknown;

export interface SlashCommand<Bot> {
  data: SlashCommandBuilder | ContextMenuCommandBuilder | CommandSpec;
  run?: Handler<Bot>;
  subcommands?: Record<string, Handler<Bot>>;
  autocomplete?: Handler<Bot> | Record<string, Handler<Bot>>;
  guildId?: Snowflake;
  cooldownMs?: number;
  autoDefer?: boolean | AutoDeferOptions;
}

export interface ContextMenuOptions {
  guildId?: Snowflake;
  cooldownMs?: number;
  autoDefer?: boolean | AutoDeferOptions;
  defaultMemberPermissions?: number | null;
}

export interface PrefixRoute<Bot> {
  prefix: string;
  run: Handler<Bot>;
}

export type EventSubscription<Bot> = {
  [E in GatewayEventName]: { event: E; run: (data: GatewayEvents[E], bot: Bot) => void | Promise<void> };
}[GatewayEventName];

export interface Cog<Bot> {
  readonly name: string;
  commands?: ReadonlyArray<SlashCommand<Bot>>;
  buttons?: ReadonlyArray<PrefixRoute<Bot>>;
  selects?: ReadonlyArray<PrefixRoute<Bot>>;
  modals?: ReadonlyArray<PrefixRoute<Bot>>;
  events?: ReadonlyArray<EventSubscription<Bot>>;
  load?(bot: Bot): void | Promise<void>;
  unload?(bot: Bot): void | Promise<void>;
}

export function listen<Bot, E extends GatewayEventName>(
  event: E,
  run: (data: GatewayEvents[E], bot: Bot) => void | Promise<void>,
): EventSubscription<Bot> {
  return { event, run } as EventSubscription<Bot>;
}

export interface RouterMessages {
  failure: string;
  cooldown: (seconds: number) => string;
  unknown: string;
}

export const DEFAULT_ROUTER_MESSAGES: RouterMessages = {
  failure: "Une erreur est survenue pendant cette action.",
  cooldown: (seconds) => `Patientez encore ${seconds} s avant de relancer cette commande.`,
  unknown: "Cette action n'est plus disponible.",
};

interface Registered<Bot> {
  command: SlashCommand<Bot>;
  spec: CommandSpec;
  cog: string | null;
}

interface RegisteredRoute<Bot> {
  route: PrefixRoute<Bot>;
  cog: string | null;
}

type Resolution<Bot> = { kind: "run"; handler: Handler<Bot>; autoDefer?: boolean | AutoDeferOptions | undefined } | { kind: "cooldown"; waitMs: number };

export type ErrorHandler<Bot> = (error: unknown, interaction: Interaction, bot: Bot) => void | Promise<void>;

const COOLDOWN_ENTRIES = 10_000;

function specOf(data: SlashCommandBuilder | ContextMenuCommandBuilder | CommandSpec): CommandSpec {
  return data instanceof SlashCommandBuilder || data instanceof ContextMenuCommandBuilder ? data.toJSON() : structuredClone(data);
}

function commandKey(type: number, name: string): string {
  return `${type}:${name}`;
}

const TYPE_PREFIX: Readonly<Record<number, string>> = { 1: "/", 2: "user menu ", 3: "message menu " };

function matches(customId: string, prefix: string): boolean {
  return customId === prefix || customId.startsWith(prefix);
}

function longest<Bot>(routes: ReadonlyArray<RegisteredRoute<Bot>>, customId: string): RegisteredRoute<Bot> | undefined {
  let best: RegisteredRoute<Bot> | undefined;
  for (const entry of routes) {
    if (matches(customId, entry.route.prefix) && (best === undefined || entry.route.prefix.length > best.route.prefix.length)) {
      best = entry;
    }
  }
  return best;
}

export class InteractionRouter<Bot> {
  #commands = new Map<string, Registered<Bot>>();
  #buttons: Array<RegisteredRoute<Bot>> = [];
  #selects: Array<RegisteredRoute<Bot>> = [];
  #modals: Array<RegisteredRoute<Bot>> = [];
  #cooldowns = new Map<string, number>();
  #errorHandlers: Array<ErrorHandler<Bot>> = [];
  messages: RouterMessages;

  constructor(messages: Partial<RouterMessages> = {}) {
    this.messages = { ...DEFAULT_ROUTER_MESSAGES, ...messages };
  }

  get size(): number {
    return this.#commands.size + this.#buttons.length + this.#selects.length + this.#modals.length;
  }

  get commandNames(): string[] {
    return [...this.#commands.values()].map((entry) => entry.spec.name);
  }

  onError(handler: ErrorHandler<Bot>): this {
    this.#errorHandlers.push(handler);
    return this;
  }

  command(command: SlashCommand<Bot>, cog: string | null = null): this {
    const spec = specOf(command.data);
    validateCommands([spec]);
    const type = spec.type ?? 1;
    const key = commandKey(type, spec.name);
    if (this.#commands.has(key)) {
      throw new BuilderError(`the ${TYPE_PREFIX[type] ?? ""}${spec.name} is already registered`);
    }
    if (command.run === undefined && command.subcommands === undefined) {
      throw new BuilderError(`the ${TYPE_PREFIX[type] ?? ""}${spec.name} needs run or subcommands`);
    }
    if (type !== 1 && (command.subcommands !== undefined || command.autocomplete !== undefined)) {
      throw new BuilderError(`the context menu ${spec.name} takes neither subcommands nor autocomplete`);
    }
    this.#commands.set(key, { command, spec, cog });
    return this;
  }

  #menu(type: "user" | "message", data: string | ContextMenuCommandBuilder, run: Handler<Bot>, options: ContextMenuOptions, cog: string | null): this {
    const builder = typeof data === "string" ? new ContextMenuCommandBuilder(type, data) : data;
    if (builder.type !== (type === "user" ? 2 : 3)) {
      throw new BuilderError(`${builder.commandName} is not a ${type} context menu`);
    }
    if (options.defaultMemberPermissions !== undefined) {
      builder.setDefaultMemberPermissions(options.defaultMemberPermissions);
    }
    return this.command(
      {
        data: builder,
        run,
        ...(options.guildId === undefined ? {} : { guildId: options.guildId }),
        ...(options.cooldownMs === undefined ? {} : { cooldownMs: options.cooldownMs }),
        ...(options.autoDefer === undefined ? {} : { autoDefer: options.autoDefer }),
      },
      cog,
    );
  }

  userCommand(data: string | ContextMenuCommandBuilder, run: Handler<Bot>, options: ContextMenuOptions = {}, cog: string | null = null): this {
    return this.#menu("user", data, run, options, cog);
  }

  messageCommand(data: string | ContextMenuCommandBuilder, run: Handler<Bot>, options: ContextMenuOptions = {}, cog: string | null = null): this {
    return this.#menu("message", data, run, options, cog);
  }

  #addRoute(list: Array<RegisteredRoute<Bot>>, route: PrefixRoute<Bot>, cog: string | null, kind: string): void {
    if (route.prefix === "") {
      throw new BuilderError(`a ${kind} route needs a non-empty custom_id prefix`);
    }
    if (list.some((entry) => entry.route.prefix === route.prefix)) {
      throw new BuilderError(`the ${kind} prefix ${route.prefix} is already registered`);
    }
    list.push({ route, cog });
  }

  button(prefix: string, run: Handler<Bot>, cog: string | null = null): this {
    this.#addRoute(this.#buttons, { prefix, run }, cog, "button");
    return this;
  }

  select(prefix: string, run: Handler<Bot>, cog: string | null = null): this {
    this.#addRoute(this.#selects, { prefix, run }, cog, "select");
    return this;
  }

  modal(prefix: string, run: Handler<Bot>, cog: string | null = null): this {
    this.#addRoute(this.#modals, { prefix, run }, cog, "modal");
    return this;
  }

  addCog(cog: Cog<Bot>): this {
    try {
      for (const command of cog.commands ?? []) {
        this.command(command, cog.name);
      }
      for (const route of cog.buttons ?? []) {
        this.button(route.prefix, route.run, cog.name);
      }
      for (const route of cog.selects ?? []) {
        this.select(route.prefix, route.run, cog.name);
      }
      for (const route of cog.modals ?? []) {
        this.modal(route.prefix, route.run, cog.name);
      }
    } catch (error) {
      this.removeCog(cog.name);
      throw error;
    }
    return this;
  }

  removeCog(name: string): this {
    for (const [key, entry] of this.#commands) {
      if (entry.cog === name) {
        this.#commands.delete(key);
      }
    }
    this.#buttons = this.#buttons.filter((entry) => entry.cog !== name);
    this.#selects = this.#selects.filter((entry) => entry.cog !== name);
    this.#modals = this.#modals.filter((entry) => entry.cog !== name);
    return this;
  }

  specs(): Map<Snowflake | null, CommandSpec[]> {
    const scoped = new Map<Snowflake | null, CommandSpec[]>();
    for (const entry of this.#commands.values()) {
      const scope = entry.command.guildId ?? null;
      const list = scoped.get(scope) ?? [];
      list.push(structuredClone(entry.spec));
      scoped.set(scope, list);
    }
    return scoped;
  }

  #onCooldown(entry: Registered<Bot>, interaction: Interaction): number {
    const span = entry.command.cooldownMs ?? 0;
    if (span <= 0) {
      return 0;
    }
    const key = `${entry.spec.type ?? 1}:${entry.spec.name}:${interaction.user.id}`;
    const now = Date.now();
    const until = this.#cooldowns.get(key) ?? 0;
    if (until > now) {
      return until - now;
    }
    this.#cooldowns.delete(key);
    this.#cooldowns.set(key, now + span);
    while (this.#cooldowns.size > COOLDOWN_ENTRIES) {
      const oldest = this.#cooldowns.keys().next();
      if (oldest.done === true) {
        break;
      }
      this.#cooldowns.delete(oldest.value);
    }
    return 0;
  }

  #resolve(interaction: Interaction): Resolution<Bot> | null {
    switch (interaction.data.type) {
      case "user_command":
      case "message_command": {
        const entry = this.#commands.get(commandKey(interaction.commandType ?? 0, interaction.data.name));
        const handler = entry?.command.run;
        if (entry === undefined || handler === undefined) {
          return null;
        }
        const waitMs = this.#onCooldown(entry, interaction);
        return waitMs > 0 ? { kind: "cooldown", waitMs } : { kind: "run", handler, autoDefer: entry.command.autoDefer };
      }
      case "command": {
        const entry = this.#commands.get(commandKey(1, interaction.data.name));
        if (entry === undefined) {
          return null;
        }
        const path = interaction.subcommand.join(" ");
        const handler = path === "" ? entry.command.run : (entry.command.subcommands?.[path] ?? entry.command.run);
        if (handler === undefined) {
          return null;
        }
        const waitMs = this.#onCooldown(entry, interaction);
        return waitMs > 0 ? { kind: "cooldown", waitMs } : { kind: "run", handler, autoDefer: entry.command.autoDefer };
      }
      case "autocomplete": {
        const entry = this.#commands.get(commandKey(1, interaction.data.name));
        const complete = entry?.command.autocomplete;
        if (complete === undefined) {
          return null;
        }
        const handler = typeof complete === "function" ? complete : complete[interaction.focused?.name ?? ""];
        return handler === undefined ? null : { kind: "run", handler };
      }
      case "component": {
        const list = interaction.data.component_type === "button" ? this.#buttons : this.#selects;
        const found = longest(list, interaction.data.custom_id);
        return found === undefined ? null : { kind: "run", handler: found.route.run };
      }
      case "modal_submit": {
        const found = longest(this.#modals, interaction.data.custom_id);
        return found === undefined ? null : { kind: "run", handler: found.route.run };
      }
    }
  }

  handles(interaction: Interaction): boolean {
    switch (interaction.data.type) {
      case "command":
      case "autocomplete":
        return this.#commands.has(commandKey(1, interaction.data.name));
      case "user_command":
      case "message_command":
        return this.#commands.has(commandKey(interaction.commandType ?? 0, interaction.data.name));
      case "component":
        return longest(interaction.data.component_type === "button" ? this.#buttons : this.#selects, interaction.data.custom_id) !== undefined;
      case "modal_submit":
        return longest(this.#modals, interaction.data.custom_id) !== undefined;
    }
  }

  async dispatch(interaction: Interaction, bot: Bot, host: RouterHost): Promise<boolean> {
    const resolved = this.#resolve(interaction);
    if (resolved === null) {
      return false;
    }
    if (resolved.kind === "cooldown") {
      const seconds = Math.ceil(resolved.waitMs / 1000);
      await interaction.replyEphemeral(this.messages.cooldown(seconds)).catch((error: unknown) => host.logger.warn(`cooldown notice failed: ${String(error)}`));
      return true;
    }
    if (resolved.autoDefer !== undefined && resolved.autoDefer !== false) {
      interaction.autoDefer(resolved.autoDefer === true ? {} : resolved.autoDefer);
    }
    try {
      await resolved.handler(interaction, bot);
    } catch (error) {
      host.logger.error(`interaction ${interaction.commandName ?? interaction.customId ?? interaction.id} failed: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`);
      for (const report of this.#errorHandlers) {
        try {
          await report(error, interaction, bot);
        } catch (failure) {
          host.logger.error(`error handler failed: ${String(failure)}`);
        }
      }
      if (interaction.isAutocomplete) {
        return true;
      }
      const notice = this.messages.failure;
      const answer = !interaction.answered
        ? interaction.replyEphemeral(notice)
        : interaction.state === "modal"
          ? Promise.resolve(null)
          : interaction.followUp(notice, { ephemeral: true });
      await answer.catch((failure: unknown) => host.logger.warn(`failure notice failed: ${String(failure)}`));
    }
    return true;
  }
}
