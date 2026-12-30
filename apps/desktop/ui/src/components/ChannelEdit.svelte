<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { ChannelPatch, Id } from "../lib/api";
  import {
    SLOWMODE_CHOICES,
    SLOWMODE_MAX,
    TOPIC_MAX,
    USER_LIMIT_MAX,
    boundedSetting,
    formatSlowmode,
  } from "../lib/channelSettings";
  import { channelGlyph } from "../lib/channelView";
  import { app } from "../lib/store";
  import { editChannel } from "../lib/guildActions";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import RcordSwitch from "./RcordSwitch.svelte";
  import { forgetRoom } from "../lib/sealMemory";
  import { SEAL_LIMITS } from "../lib/sealView";

  type Props = { channelId: Id; onclose: () => void };

  let { channelId, onclose }: Props = $props();

  const channel = $derived($app.channels.find((entry) => entry.id === channelId) ?? null);
  const initial = untrack(() => channel);

  let name = $state(initial?.name ?? "");
  let topic = $state(initial?.topic ?? "");
  let slowmode = $state(initial?.slowmode_secs ?? 0);
  let userLimit = $state(initial?.user_limit ?? 0);
  let generator = $state(initial?.is_temp_voice_generator === true);
  let announcement = $state(initial?.is_announcement === true);
  let spoilerDefault = $state(initial?.default_spoiler === true);
  let adult = $state(initial?.nsfw === true);
  let summarized = $state(initial?.summaries_disabled !== true);
  let encrypted = $state(initial?.voice_encrypted === true);
  let busy = $state(false);

  const kind = $derived(channel?.kind ?? "text");
  const temporary = $derived(channel?.temp_voice_owner_id !== undefined || channel?.stage === true);
  const takesSpoiler = $derived(kind === "text" || kind === "forum" || kind === "media");
  const takesSlowmode = $derived(kind === "text" || kind === "forum" || kind === "media");
  const takesSummaries = $derived(
    kind === "text" &&
      channel !== null &&
      $app.guilds.some((guild) => guild.id === channel.guild_id && guild.summaries_enabled === true),
  );
  const title = $derived(
    kind === "category" ? "Modifier la catégorie" : kind === "voice" ? "Modifier le salon vocal" : "Modifier le salon",
  );
  const slowmodeChoices = $derived(
    SLOWMODE_CHOICES.some((choice) => choice.seconds === slowmode)
      ? SLOWMODE_CHOICES
      : [...SLOWMODE_CHOICES, { seconds: slowmode, label: formatSlowmode(slowmode) }].sort(
          (left, right) => left.seconds - right.seconds,
        ),
  );
  const topicLength = $derived([...topic.trim()].length);
  const valid = $derived(name.trim() !== "" && topicLength <= TOPIC_MAX);

  $effect(() => {
    if (channel === null) {
      onclose();
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (channel === null || busy || !valid) {
      return;
    }
    const patch: ChannelPatch = {};
    if (name.trim() !== channel.name) {
      patch.name = name.trim();
    }
    if (kind === "text") {
      if (topic.trim() !== (channel.topic ?? "")) {
        patch.topic = topic.trim();
      }
      if (announcement !== (channel.is_announcement === true)) {
        patch.is_announcement = announcement;
      }
    }
    if (takesSlowmode) {
      const seconds = boundedSetting(slowmode, SLOWMODE_MAX);
      if (seconds !== (channel.slowmode_secs ?? 0)) {
        patch.slowmode_secs = seconds;
      }
    }
    if (takesSpoiler && spoilerDefault !== (channel.default_spoiler === true)) {
      patch.default_spoiler = spoilerDefault;
    }
    if (kind !== "category" && adult !== (channel.nsfw === true)) {
      patch.nsfw = adult;
    }
    if (takesSummaries && summarized === (channel.summaries_disabled === true)) {
      patch.summaries_disabled = !summarized;
    }
    if (kind === "voice") {
      const limit = boundedSetting(userLimit, USER_LIMIT_MAX);
      if (limit !== (channel.user_limit ?? 0)) {
        patch.user_limit = limit;
      }
      if (temporary === false && generator !== (channel.is_temp_voice_generator === true)) {
        patch.is_temp_voice_generator = generator;
      }
      if (channel.stage !== true && encrypted !== (initial?.voice_encrypted === true)) {
        patch.voice_encrypted = encrypted;
      }
    }
    if (Object.keys(patch).length === 0) {
      onclose();
      return;
    }
    busy = true;
    const saved = await editChannel(channel.id, patch);
    busy = false;
    if (saved) {
      if (patch.voice_encrypted === false && $app.user !== null) {
        forgetRoom($app.user.id, channel.id);
      }
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer la modification du salon" onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="channel-edit-title"
    data-testid="channel-edit-dialog"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true">
        <Icon name={kind === "category" ? "folder" : channel === null ? "hash" : channelGlyph(channel)} size={20} />
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="channel-edit-title">{title}</h2>
        <p class="ui-dialog-subtitle">{channel?.name ?? ""}</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <form class="form" data-rcord-protected="compose" data-rcord-target="Nom et sujet, visibles de toutes les personnes qui voient ce salon" onsubmit={save}>
    <div class="ui-dialog-body fields">
      <label class="entry">
        Nom
        <input
          class="ui-field"
          type="text"
          bind:value={name}
          maxlength="64"
          autocomplete="off"
          required
          data-testid="channel-edit-name"
        />
      </label>
      {#if kind === "text"}
        <label class="entry">
          <span class="entry-head">
            Sujet du salon
            <span class="counter" class:over={topicLength > TOPIC_MAX} data-testid="channel-edit-topic-count">
              {topicLength}/{TOPIC_MAX}
            </span>
          </span>
          <textarea
            class="ui-field"
            rows="4"
            bind:value={topic}
            placeholder="Dites à tout le monde à quoi sert ce salon"
            data-testid="channel-edit-topic"
          ></textarea>
        </label>
      {/if}
      {#if takesSlowmode}
        <label class="entry">
          Mode lent
          <RcordSelect
            testid="channel-edit-slowmode"
            bind:value={slowmode}
            options={slowmodeChoices.map((choice) => ({ value: choice.seconds, label: choice.label }))}
          />
        </label>
        <p class="ui-hint">
          {kind === "text"
            ? "Délai minimal entre deux messages d'un même membre."
            : "Délai minimal entre deux publications ou réponses d'un même membre."}
          Les membres qui peuvent gérer les salons ou les messages n'y sont pas soumis.
        </p>
      {/if}
      {#if kind === "text"}
        <RcordSwitch
          bind:checked={announcement}
          label="Salon d'annonces"
          hint="Les autres serveurs peuvent suivre ce salon ; chaque message publié y est relayé."
          testid="channel-edit-announcement"
        />
      {/if}
      {#if takesSpoiler}
        <RcordSwitch
          bind:checked={spoilerDefault}
          label="Salon spoiler"
          hint="Les nouveaux messages et leurs pièces jointes sont masqués par défaut, chacun les révèle d'un clic. Les notifications, la recherche et la boîte de réception affichent « Spoiler » à la place du texte."
          testid="channel-edit-spoiler"
        />
      {/if}
      {#if kind !== "category"}
        <RcordSwitch
          bind:checked={adult}
          label="Salon réservé aux adultes (18+)"
          hint="Chaque membre confirme son âge avant d'en voir le contenu ; ses médias sont marqués sensibles. Les comptes protégés ne voient plus ce salon."
          disabled={$app.safety?.protected === true}
          testid="channel-edit-nsfw"
        />
        {#if $app.safety?.protected === true}
          <p class="ui-hint">Votre compte est protégé : il ne peut pas marquer un salon 18+.</p>
        {/if}
        {#if takesSummaries && adult && channel?.nsfw !== true}
          <p class="ui-alert warning" role="status" data-testid="channel-edit-adult-summaries">
            Enregistrer supprime les résumés existants de ce salon, sauf si « Résumer aussi les salons 18+ » est actif dans les
            paramètres du serveur.
          </p>
        {/if}
      {/if}
      {#if takesSummaries}
        <RcordSwitch
          bind:checked={summarized}
          label="Résumer ce salon"
          hint={spoilerDefault
            ? "Un salon spoiler n'est jamais résumé, même si ce réglage est actif."
            : adult
              ? "Un salon 18+ n'est résumé que si « Résumer aussi les salons 18+ » est actif dans les paramètres du serveur."
              : "L'IA de l'instance résume les conversations animées en « Sujets récents ». Désactiver supprime les résumés existants de ce salon."}
          testid="channel-edit-summaries"
        />
      {/if}
      {#if kind === "voice"}
        <label class="entry">
          <span class="entry-head">
            Limite d'utilisateurs
            <output class="counter" data-testid="channel-edit-limit-value">
              {userLimit === 0 ? "Illimité" : `${userLimit} personne${userLimit > 1 ? "s" : ""}`}
            </output>
          </span>
          <input
            type="range"
            min="0"
            max={USER_LIMIT_MAX}
            step="1"
            bind:value={userLimit}
            data-testid="channel-edit-limit"
          />
        </label>
        <p class="ui-hint">
          À 0, le salon n'a pas de limite. Les membres qui peuvent déplacer des membres entrent même
          dans un salon plein.
        </p>
        {#if !temporary}
          <RcordSwitch
            bind:checked={generator}
            label="Rejoindre pour créer"
            hint="Chaque membre qui entre ici reçoit son propre salon vocal temporaire, supprimé quand il se vide."
            testid="channel-edit-generator"
          />
        {/if}
        {#if channel?.stage}
          <p class="ui-hint" data-testid="channel-edit-encryption-stage">
            Chiffrement des appels : une conférence ne peut pas être chiffrée.
          </p>
        {:else}
          <div class="entry">
            <span id="channel-edit-encryption-label">Chiffrement des appels</span>
            <RcordSelect
              testid="channel-edit-encryption"
              labelledby="channel-edit-encryption-label"
              bind:value={encrypted}
              options={[
                { value: false, label: "Non chiffré" },
                { value: true, label: "Chiffré (expérimental)" },
              ]}
            />
          </div>
          <p class="ui-hint">
            {encrypted
              ? "Le son et l'image sont chiffrés entre les participants, 64 personnes au plus. Les robots n'y sont pas entendus et un appareil qui ne sait pas chiffrer ne peut pas entrer."
              : "Tous les appareils et les robots peuvent participer. L'appel n'est pas chiffré de bout en bout."}
            Le choix vaut pour le prochain appel, pas pour celui en cours.
          </p>
          {#if encrypted}
            <p class="ui-hint">{SEAL_LIMITS}</p>
          {/if}
        {/if}
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
      <button type="submit" class="button-primary" disabled={busy || !valid} data-testid="channel-edit-save">
        Enregistrer
      </button>
    </footer>
    </form>
  </div>
</div>

<style>
  .panel {
    width: min(480px, 100%);
  }
  .form {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .fields {
    gap: 12px;
  }
  .fields > :global(*) {
    flex-shrink: 0;
  }
  .entry {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .entry-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }
  .counter {
    color: var(--text-faint);
    font-size: 0.75rem;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .counter.over {
    color: var(--text-danger);
  }
  textarea {
    min-height: 5rem;
    resize: vertical;
    font: inherit;
    font-weight: 400;
  }
  input[type="range"] {
    width: 100%;
    margin: 0;
    accent-color: var(--accent);
  }
</style>
