<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import * as api from "../lib/apiAll";
  import type { AuditLogEntry, Id, User } from "../lib/apiAll";
  import { escapeLayer } from "../lib/escapeStack";
  import { displayName, formatDate } from "../lib/format";
  import { banMember, kickMember, timeoutMember } from "../lib/moderation";
  import type { VoiceToolsView } from "../lib/panels";
  import { VIEW_AUDIT_LOG, grants } from "../lib/permissions";
  import { safetyFor } from "../lib/secretDm";
  import { app, findUser, guildPermissions, rolesOf, timeoutEnd } from "../lib/store";
  import { memberModerationRights } from "../lib/sharedActions";
  import { pushToast } from "../lib/toasts";
  import { rawDump, sampleLinks } from "../lib/voiceDiagnostics";
  import { sessionCode, sessionDigest } from "../lib/voiceStats";
  import CallProof from "./CallProof.svelte";
  import Icon from "./Icon.svelte";

  type Props = { view: VoiceToolsView; onclose: () => void };

  type Sanction = { id: string; label: string; danger: boolean; run: () => Promise<{ ok: boolean; error?: string }> };

  const DEBUG_REFRESH_MS = 2_000;
  const NICK_MAX = 32;
  const AUDIT_LABELS: Readonly<Record<string, string>> = {
    member_kick: "Expulsion",
    member_ban_add: "Bannissement",
    member_ban_remove: "Levée du bannissement",
    member_timeout: "Exclusion temporaire",
    member_role_update: "Rôles modifiés",
    member_voice_moderate: "Modération vocale",
    member_server_mute: "Micro coupé par le serveur",
    member_server_deafen: "Sourdine du serveur",
    member_move: "Déplacé de salon vocal",
    member_disconnect: "Déconnecté du vocal",
    member_nick_update: "Pseudo changé",
    message_delete: "Message supprimé",
    automod_block_message: "Message bloqué par l'AutoMod",
    automod_delete_message: "Message supprimé par l'AutoMod",
  };

  let { view, onclose }: Props = $props();

  let dump = $state("");
  let live = $state(true);
  let copied = $state(false);
  let audit = $state<AuditLogEntry[] | null>(null);
  let auditUsers = $state<User[]>([]);
  let auditError = $state<string | null>(null);
  let note = $state<string | null>(null);
  let armed = $state<string | null>(null);
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let voiceCode = $state<string | null>(null);
  let voicePrints = $state<{ local: string; remote: string } | null>(null);
  let secretCode = $state<{ groups: string[]; emojis: string[] } | null>(null);
  let checking = $state(true);
  let nick = $state("");
  let timer: ReturnType<typeof setInterval> | null = null;

  const target = $derived(view.kind === "debug" ? null : view.userId);
  const sealedTogether = $derived(
    target !== null && $app.voice.encrypted === true && $app.voice.connected && $app.voiceStates[target]?.channelId === $app.voice.channelId,
  );
  const targetName = $derived(target === null ? "" : nameOf(target));
  const title = $derived(
    view.kind === "debug"
      ? "Statistiques WebRTC brutes"
      : view.kind === "moderator"
        ? `Vue du modérateur : ${targetName}`
        : view.kind === "verify"
          ? `Code de vérification avec ${targetName}`
          : target === $app.user?.id
            ? "Changer mon pseudo sur le serveur"
            : `Changer le pseudo de ${targetName}`,
  );
  const rights = $derived(target === null ? null : memberModerationRights($app, target));
  const roles = $derived(target === null ? [] : rolesOf($app, target).filter((role) => role.name !== "@everyone"));
  const until = $derived(target === null ? null : timeoutEnd($app, target));
  const sanctions = $derived.by((): Sanction[] => {
    if (target === null || rights === null) {
      return [];
    }
    const listed: Sanction[] = [];
    if (until !== null && rights.untimeout) {
      listed.push({ id: "untimeout", label: "Lever l'exclusion", danger: false, run: () => timeoutMember(target, null, "") });
    } else if (rights.timeout) {
      listed.push(
        { id: "timeout-10m", label: "Exclure 10 minutes", danger: true, run: () => timeoutMember(target, 600, "") },
        { id: "timeout-1h", label: "Exclure 1 heure", danger: true, run: () => timeoutMember(target, 3_600, "") },
      );
    }
    if (rights.kick) {
      listed.push({ id: "kick", label: "Expulser", danger: true, run: () => kickMember(target, "") });
    }
    if (rights.ban) {
      listed.push({ id: "ban", label: "Bannir", danger: true, run: () => banMember(target, "", 0) });
    }
    return listed;
  });

  function nameOf(userId: Id): string {
    return $app.memberProfiles[userId]?.nick ?? displayName(findUser($app, userId), userId);
  }

  function auditActor(entry: AuditLogEntry): string {
    if (entry.actor_id === null) {
      return "Système";
    }
    const known = auditUsers.find((user) => user.id === entry.actor_id) ?? findUser($app, entry.actor_id);
    return displayName(known, entry.actor_id);
  }

  async function refreshDump(): Promise<void> {
    dump = rawDump(await sampleLinks());
  }

  async function copyDump(): Promise<void> {
    try {
      await navigator.clipboard.writeText(dump);
      copied = true;
      setTimeout(() => (copied = false), 2_000);
    } catch {
      failure = "Copie refusée par le navigateur";
    }
  }

  async function loadModerator(guildId: Id, userId: Id): Promise<void> {
    try {
      const raw = await api.request<Record<string, unknown>>(
        "GET",
        `/users/${api.idSegment(userId)}?guild_id=${api.idSegment(guildId)}`,
      );
      note = typeof raw.note === "string" && raw.note.trim() !== "" ? raw.note : null;
    } catch {
      note = null;
    }
    if (!grants(guildPermissions($app), VIEW_AUDIT_LOG)) {
      auditError = "Il faut la permission « Voir le journal d'audit » pour lire l'historique.";
      return;
    }
    try {
      const page = await api.listAuditLog(guildId, { targetId: userId, limit: 25 });
      audit = page.entries;
      auditUsers = page.users;
    } catch (error) {
      auditError = error instanceof api.ApiError ? error.message : "L'historique n'a pas pu être lu.";
    }
  }

  async function loadVerification(userId: Id): Promise<void> {
    const samples = await sampleLinks();
    const link = samples.find((sample) => sample.userId === userId);
    const local = link?.security?.localFingerprint ?? null;
    const remote = link?.security?.remoteFingerprint ?? null;
    if (local !== null && remote !== null) {
      voicePrints = { local, remote };
      try {
        voiceCode = sessionCode(await sessionDigest(local, remote));
      } catch {
        voiceCode = null;
      }
    }
    const channel = $app.dms.find(
      (entry) => entry.is_encrypted === true && !entry.is_group && entry.recipients.some((user) => user.id === userId),
    );
    if (channel !== undefined) {
      try {
        const code = await safetyFor(channel);
        secretCode = code === null ? null : { groups: code.groups, emojis: code.emojis };
      } catch {
        secretCode = null;
      }
    }
    checking = false;
  }

  async function sanction(entry: Sanction): Promise<void> {
    if (armed !== entry.id) {
      armed = entry.id;
      return;
    }
    armed = null;
    busy = true;
    failure = null;
    const outcome = await entry.run();
    busy = false;
    if (outcome.ok) {
      pushToast({ title: entry.label, body: targetName, tone: "info", action: null }, 2_500);
      if (entry.id === "kick" || entry.id === "ban") {
        onclose();
      }
    } else {
      failure = outcome.error ?? "L'action a été refusée";
    }
  }

  async function saveNick(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (view.kind !== "nick" || busy) {
      return;
    }
    const wanted = nick.trim();
    busy = true;
    failure = null;
    try {
      if (view.userId === $app.user?.id) {
        await api.updateGuildProfile(view.guildId, { nick: wanted === "" ? null : wanted });
      } else {
        await api.request("PATCH", `/guilds/${api.idSegment(view.guildId)}/members/${api.idSegment(view.userId)}/nick`, {
          nick: wanted === "" ? null : wanted,
        });
      }
      pushToast({ title: "Pseudo enregistré", body: wanted === "" ? "Pseudo retiré" : wanted, tone: "info", action: null }, 2_500);
      onclose();
    } catch (error) {
      failure = error instanceof api.ApiError ? error.message : "Le pseudo n'a pas pu être enregistré";
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (view.kind === "debug") {
      void refreshDump();
      timer = setInterval(() => {
        if (live) {
          void refreshDump();
        }
      }, DEBUG_REFRESH_MS);
    } else if (view.kind === "moderator") {
      void loadModerator(view.guildId, view.userId);
    } else if (view.kind === "verify") {
      void loadVerification(view.userId);
    } else {
      nick = $app.memberProfiles[view.userId]?.nick ?? "";
    }
  });

  onDestroy(() => {
    if (timer !== null) {
      clearInterval(timer);
    }
  });
</script>

<div class="ui-overlay" data-rcord-protected={view.kind === "verify" ? "verification" : undefined} use:escapeLayer={onclose}>
  <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    class:wide={view.kind === "debug"}
    role="dialog"
    aria-modal="true"
    aria-labelledby="voice-tools-title"
    data-testid={`voice-tools-${view.kind}`}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true">
        <Icon name={view.kind === "debug" ? "activity" : view.kind === "moderator" ? "shield" : view.kind === "verify" ? "shield-check" : "pencil"} size={20} />
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="voice-tools-title">{title}</h2>
        {#if view.kind === "debug"}
          <p class="ui-dialog-subtitle">Rapports getStats() de chaque liaison, tels que le navigateur les donne.</p>
        {:else if view.kind === "verify"}
          <p class="ui-dialog-subtitle">Comparez ce code de vive voix : il est identique des deux côtés.</p>
        {/if}
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if view.kind === "debug"}
      <div class="ui-dialog-body">
        <p class="ui-hint">
          Ces données brutes contiennent les adresses réseau de la liaison : l'export du popover Connexion, lui, est
          anonymisé.
        </p>
        <textarea class="ui-field raw" readonly rows="16" spellcheck="false" aria-label="Statistiques WebRTC brutes" data-testid="voice-debug-raw" value={dump}></textarea>
      </div>
      <footer class="ui-dialog-foot">
        <label class="live">
          <input type="checkbox" bind:checked={live} data-testid="voice-debug-live" />
          <span>Actualiser toutes les 2 s</span>
        </label>
        <button type="button" class="button-quiet" onclick={() => void refreshDump()}>Actualiser</button>
        <button type="button" class="button-primary" data-testid="voice-debug-copy" onclick={() => void copyDump()}>
          {copied ? "Copié" : "Copier"}
        </button>
      </footer>
    {:else if view.kind === "moderator"}
      <div class="ui-dialog-body">
        <section class="block">
          <h3>Membre</h3>
          <p class="line"><strong>{targetName}</strong></p>
          <p class="line" data-testid="moderator-roles">
            {roles.length === 0 ? "Aucun rôle" : roles.map((role) => role.name).join(", ")}
          </p>
          {#if until !== null}
            <p class="line warn" data-testid="moderator-timeout">Exclu jusqu'à {formatDate(until)}</p>
          {/if}
        </section>
        <section class="block">
          <h3>Note personnelle</h3>
          <p class="line muted" data-testid="moderator-note">{note ?? "Aucune note. Seulement visible par vous."}</p>
        </section>
        <section class="block">
          <h3>Historique de modération</h3>
          {#if auditError !== null}
            <p class="line muted" data-testid="moderator-audit-error">{auditError}</p>
          {:else if audit === null}
            <p class="line muted">Chargement…</p>
          {:else if audit.length === 0}
            <p class="line muted" data-testid="moderator-audit-empty">Aucune action enregistrée sur ce membre.</p>
          {:else}
            <ol class="history" data-testid="moderator-audit">
              {#each audit as entry (entry.id)}
                <li>
                  <span class="what">{AUDIT_LABELS[entry.action_type] ?? entry.action_type.replaceAll("_", " ")}</span>
                  <span class="who">par {auditActor(entry)}{entry.reason ? ` · ${entry.reason}` : ""}</span>
                  <time>{formatDate(entry.created_at)}</time>
                </li>
              {/each}
            </ol>
          {/if}
        </section>
        {#if sanctions.length > 0}
          <section class="block">
            <h3>Sanctions rapides</h3>
            <div class="sanctions">
              {#each sanctions as entry (entry.id)}
                <button
                  type="button"
                  class={entry.danger ? "button-danger ui-compact" : "button-secondary ui-compact"}
                  disabled={busy}
                  data-testid={`moderator-${entry.id}`}
                  onclick={() => void sanction(entry)}
                >
                  {armed === entry.id ? `Confirmer : ${entry.label}` : entry.label}
                </button>
              {/each}
            </div>
          </section>
        {/if}
        {#if failure !== null}
          <p class="ui-alert" role="alert">{failure}</p>
        {/if}
      </div>
    {:else if view.kind === "verify"}
      <div class="ui-dialog-body">
        {#if checking}
          <p class="ui-hint">Lecture des empreintes…</p>
        {:else}
          {#if sealedTogether}
            <CallProof />
          {:else}
          <section class="block">
            <h3>Appel vocal en pair à pair</h3>
            {#if voiceCode !== null && voicePrints !== null}
              <p class="code" data-testid="verify-voice-code">{voiceCode}</p>
              <p class="line muted">Empreinte DTLS distante : <code>{voicePrints.remote}</code></p>
            {:else}
              <p class="line muted" data-testid="verify-voice-none">
                Aucune liaison directe avec ce membre : la voix passe par un serveur, rien à comparer.
              </p>
            {/if}
          </section>
          {/if}
          <section class="block">
            <h3>Conversation secrète</h3>
            {#if secretCode !== null}
              <p class="code" data-testid="verify-secret-code">{secretCode.groups.join(" ")}</p>
              <p class="emojis" aria-label="Code en emojis">{secretCode.emojis.join(" ")}</p>
            {:else}
              <p class="line muted" data-testid="verify-secret-none">Aucune conversation secrète avec ce membre.</p>
            {/if}
          </section>
        {/if}
      </div>
    {:else}
      <form class="sheet" onsubmit={saveNick}>
        <div class="ui-dialog-body">
          <label class="ui-form-label" for="voice-nick">Pseudo sur ce serveur</label>
          <input
            id="voice-nick"
            class="ui-field"
            maxlength={NICK_MAX}
            bind:value={nick}
            placeholder={target === null ? "" : displayName(findUser($app, target), target)}
            data-testid="voice-nick-input"
          />
          <p class="ui-hint">Laissez vide pour reprendre le nom du compte.</p>
          {#if failure !== null}
            <p class="ui-alert" role="alert" data-testid="voice-nick-error">{failure}</p>
          {/if}
        </div>
        <footer class="ui-dialog-foot">
          <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
          <button type="submit" class="button-primary" disabled={busy} data-testid="voice-nick-save">Enregistrer</button>
        </footer>
      </form>
    {/if}
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .panel.wide {
    width: min(760px, 100%);
  }
  .sheet {
    display: contents;
  }
  .raw {
    width: 100%;
    min-height: 18rem;
    box-sizing: border-box;
    font-family: var(--rcord-font-mono);
    font-size: 0.75rem;
    white-space: pre;
    resize: vertical;
  }
  .live {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-right: auto;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 12px;
  }
  h3 {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .line {
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .line.muted {
    color: var(--text-muted);
  }
  .line.warn {
    color: var(--text-warning);
  }
  .history {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 14rem;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .history li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0 8px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    background-color: var(--surface-inset);
  }
  .what {
    color: var(--text-strong);
    font-weight: 600;
  }
  .who {
    grid-column: 1;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  time {
    grid-row: 1 / span 2;
    grid-column: 2;
    align-self: center;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .sanctions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .code {
    margin: 0;
    color: var(--text-strong);
    font-family: var(--rcord-font-mono);
    font-size: 1.25rem;
    font-weight: 700;
    letter-spacing: 0.08em;
  }
  .emojis {
    margin: 0;
    font-size: 1.25rem;
  }
  code {
    font-family: var(--rcord-font-mono);
    font-size: 0.6875rem;
    overflow-wrap: anywhere;
  }
</style>
