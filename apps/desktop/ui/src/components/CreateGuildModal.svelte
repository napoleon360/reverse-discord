<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { ApiError } from "../lib/api";
  import type { GuildTemplate } from "../lib/api";
  import {
    GUILD_NAME_MAX,
    ICON_TYPES,
    TEMPLATE_CARDS,
    defaultGuildName,
    guildNameIssue,
    iconIssue,
    templateCard,
  } from "../lib/guildCreation";
  import type { CreationScreen } from "../lib/guildCreation";
  import { portal } from "../lib/portal";
  import { createFromTemplate } from "../lib/serverTools";
  import { redeemInvite } from "../lib/lateActions";
  import { PROTECTED_ACCOUNT, describeSafety } from "../lib/safetyTexts";
  import { app, selectGuild } from "../lib/store";
  import { addGuild, adoptGuild } from "../lib/guildActions";
  import { TEMPLATE_MAX_BYTES, channelGlyph, readTemplate } from "../lib/templatePreview";
  import type { TemplatePreview } from "../lib/templatePreview";
  import Icon from "./Icon.svelte";

  type Props = { onclose: () => void };

  let { onclose }: Props = $props();

  let screen = $state<CreationScreen | "import">("start");
  let imported = $state<TemplatePreview | null>(null);
  let importedName = $state("");
  let template = $state<GuildTemplate | null>(null);
  let name = $state("");
  let invite = $state("");
  let icon = $state<File | null>(null);
  let preview = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);

  const chosen = $derived(templateCard(template));
  const nameProblem = $derived(guildNameIssue(name));

  function releasePreview(): void {
    if (preview !== null) {
      URL.revokeObjectURL(preview);
      preview = null;
    }
  }

  onDestroy(releasePreview);

  async function show(next: CreationScreen | "import"): Promise<void> {
    screen = next;
    error = null;
    await tick();
    field?.focus();
    field?.select();
  }

  function start(picked: GuildTemplate | null): void {
    template = picked;
    name = defaultGuildName($app.user?.username ?? "moi", picked);
    void show("create");
  }

  function pickIcon(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null) {
      return;
    }
    const problem = iconIssue(file);
    if (problem !== null) {
      error = problem;
      return;
    }
    releasePreview();
    icon = file;
    preview = URL.createObjectURL(file);
    error = null;
  }

  function clearIcon(): void {
    releasePreview();
    icon = null;
  }

  async function create(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || nameProblem !== null) {
      error = nameProblem;
      return;
    }
    busy = true;
    error = null;
    const outcome = await addGuild(name.trim(), template, icon);
    busy = false;
    if (outcome.ok) {
      onclose();
    } else {
      error = outcome.error;
    }
  }

  async function pickTemplate(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null) {
      return;
    }
    if (file.size > TEMPLATE_MAX_BYTES) {
      imported = null;
      error = "Le modèle dépasse 512 Ko.";
      return;
    }
    const reading = readTemplate(await file.text());
    if ("error" in reading) {
      imported = null;
      error = reading.error;
      return;
    }
    error = null;
    imported = reading.preview;
    importedName = reading.preview.name;
  }

  async function createImported(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const problem = guildNameIssue(importedName);
    if (busy || imported === null || problem !== null) {
      error = problem ?? error;
      return;
    }
    busy = true;
    error = null;
    try {
      const guild = (imported.template.guild ?? {}) as Record<string, unknown>;
      const created = await createFromTemplate({
        ...imported.template,
        guild: { ...guild, name: importedName.trim() },
      });
      adoptGuild(created);
      await selectGuild(created.id);
      onclose();
    } catch (failure) {
      if (failure instanceof ApiError && failure.code === PROTECTED_ACCOUNT) {
        error = `Ce modèle contient des salons 18+. ${describeSafety(failure)}`;
      } else {
        error = failure instanceof Error ? failure.message : "Le serveur n'a pas pu être créé depuis ce modèle.";
      }
    } finally {
      busy = false;
    }
  }

  async function join(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const code = invite.trim();
    if (busy || code === "") {
      error = code === "" ? "Collez un lien d'invitation ou un code" : error;
      return;
    }
    busy = true;
    error = null;
    const outcome = await redeemInvite(code);
    busy = false;
    if (outcome.ok || outcome.applying === true) {
      onclose();
    } else {
      error = outcome.error;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="guild-modal-layer" use:portal data-testid="create-guild-modal">
  <button type="button" class="guild-modal-backdrop" aria-label="Fermer" tabindex="-1" onclick={onclose}></button>
  <div
    class="guild-modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="create-guild-title"
    aria-describedby="create-guild-subtitle"
    use:focusTrap
  >
    <button type="button" class="close" aria-label="Fermer" title="Fermer" data-testid="create-guild-close" onclick={onclose}>
      <Icon name="close" size={20} />
    </button>

    {#if screen === "start"}
      <div class="body">
        <h2 id="create-guild-title">Créez votre serveur</h2>
        <p id="create-guild-subtitle" class="subtitle">
          Votre serveur, c'est l'endroit où vous retrouvez vos amis. Créez le vôtre et lancez la discussion.
        </p>
        <button type="button" class="option own" data-testid="create-guild-own" onclick={() => start(null)}>
          <span class="badge"><Icon name="plus" size={22} /></span>
          <span class="option-text">Créer le mien</span>
          <Icon name="chevron-right" size={20} />
        </button>
        <h3 class="section">Commencer à partir d'un modèle</h3>
        <div class="templates">
          {#each TEMPLATE_CARDS as card (card.id)}
            <button
              type="button"
              class="option"
              data-testid={`create-guild-template-${card.id}`}
              onclick={() => start(card.id)}
            >
              <span class="badge {card.id}"><Icon name={card.icon} size={22} /></span>
              <span class="option-text">
                <span class="option-title">{card.label}</span>
                <span class="option-hint">{card.hint}</span>
              </span>
              <Icon name="chevron-right" size={20} />
            </button>
          {/each}
        </div>
        <button type="button" class="option" data-testid="create-guild-import" onclick={() => void show("import")}>
          <span class="badge"><Icon name="upload" size={22} /></span>
          <span class="option-text">
            <span class="option-title">Importer un modèle JSON</span>
            <span class="option-hint">Recrée la structure d'un serveur exporté (salons, rôles, AutoMod)</span>
          </span>
          <Icon name="chevron-right" size={20} />
        </button>
      </div>
      <footer class="foot">
        <h3 class="foot-title">Vous avez déjà une invitation ?</h3>
        <button type="button" class="button-secondary wide" data-testid="create-guild-join" onclick={() => void show("join")}>
          Rejoindre un serveur
        </button>
      </footer>
    {:else if screen === "create"}
      <form class="body" onsubmit={create} novalidate>
        <h2 id="create-guild-title">Personnalisez votre serveur</h2>
        <p id="create-guild-subtitle" class="subtitle">
          {#if chosen}
            Modèle « {chosen.label} » : {chosen.channels.length} salons prêts à l'emploi. Donnez-lui un nom et une icône,
            vous pourrez tout changer plus tard.
          {:else}
            Donnez une personnalité à votre nouveau serveur en choisissant un nom et une icône. Vous pourrez toujours les
            modifier plus tard.
          {/if}
        </p>
        <label class="upload" class:filled={preview !== null} data-testid="create-guild-icon">
          {#if preview !== null}
            <img src={preview} alt="Aperçu de l'icône" />
          {:else}
            <Icon name="upload" size={24} />
            <span>Icône</span>
          {/if}
          <input class="sr-only" type="file" accept={ICON_TYPES} onchange={pickIcon} />
        </label>
        {#if preview !== null}
          <button type="button" class="button-ghost remove" onclick={clearIcon}>Retirer l'icône</button>
        {/if}
        <label class="ui-form-label" for="create-guild-name">Nom du serveur</label>
        <input
          id="create-guild-name"
          class="ui-field"
          type="text"
          bind:value={name}
          bind:this={field}
          maxlength={GUILD_NAME_MAX}
          autocomplete="off"
          required
          data-testid="create-guild-name"
        />
        <p class="ui-hint legal">En créant un serveur, tu acceptes les règles de cette instance rcord.</p>
        {#if error}
          <p class="ui-alert danger" role="alert" data-testid="create-guild-error">{error}</p>
        {/if}
        <div class="actions">
          <button type="button" class="button-ghost" data-testid="create-guild-back" onclick={() => void show("start")}>Retour</button>
          <button type="submit" class="button-primary" disabled={busy || nameProblem !== null} data-testid="create-guild-submit">
            {busy ? "Création…" : "Créer"}
          </button>
        </div>
      </form>
    {:else if screen === "import"}
      <form class="body" onsubmit={createImported} novalidate>
        <h2 id="create-guild-title">Importer un modèle</h2>
        <p id="create-guild-subtitle" class="subtitle">
          Choisissez un fichier <code>rcord_template_v1</code> : vérifiez la structure avant de créer le serveur. Aucun
          message ni membre n'est importé.
        </p>
        <label class="button-secondary wide file-pick" data-testid="create-guild-template-file">
          <Icon name="upload" size={18} />
          {imported === null ? "Choisir un fichier JSON" : "Choisir un autre fichier"}
          <input class="sr-only" type="file" accept=".json,application/json" onchange={(event) => void pickTemplate(event)} />
        </label>
        {#if imported !== null}
          <div class="template-preview" data-testid="template-preview">
            <label class="ui-form-label" for="import-guild-name">Nom du serveur</label>
            <input
              id="import-guild-name"
              class="ui-field"
              type="text"
              bind:value={importedName}
              maxlength={GUILD_NAME_MAX}
              autocomplete="off"
              data-testid="template-preview-name"
            />
            {#if imported.description !== ""}
              <p class="ui-hint">{imported.description}</p>
            {/if}
            <p class="counts" data-testid="template-preview-counts">
              {imported.counts.channels} salon{imported.counts.channels > 1 ? "s" : ""} ·
              {imported.counts.roles} rôle{imported.counts.roles > 1 ? "s" : ""} ·
              {imported.counts.automod} règle{imported.counts.automod > 1 ? "s" : ""} AutoMod ·
              {imported.counts.automations} automatisation{imported.counts.automations > 1 ? "s" : ""}
            </p>
            <ul class="tree">
              {#each imported.categories as category, index (index)}
                <li>
                  {#if category.name !== null}
                    <span class="category">{category.name}</span>
                  {/if}
                  <ul>
                    {#each category.channels as channel (channel.id)}
                      <li data-testid="template-preview-channel">
                        <Icon name={channelGlyph(channel.kind)} size={14} />
                        {channel.name}
                      </li>
                    {/each}
                  </ul>
                </li>
              {/each}
            </ul>
            {#if imported.roles.length > 0}
              <p class="roles">
                {#each imported.roles as role (role.name)}
                  <span class="role" style:--role-color={`#${role.color.toString(16).padStart(6, "0")}`}>{role.name}</span>
                {/each}
              </p>
            {/if}
          </div>
        {/if}
        {#if error}
          <p class="ui-alert danger" role="alert" data-testid="create-guild-error">{error}</p>
        {/if}
        <div class="actions">
          <button type="button" class="button-ghost" data-testid="create-guild-back" onclick={() => void show("start")}>Retour</button>
          <button
            type="submit"
            class="button-primary"
            disabled={busy || imported === null || guildNameIssue(importedName) !== null}
            data-testid="create-guild-import-submit"
          >
            {busy ? "Création…" : "Créer le serveur"}
          </button>
        </div>
      </form>
    {:else}
      <form class="body" onsubmit={join} novalidate>
        <h2 id="create-guild-title">Rejoindre un serveur</h2>
        <p id="create-guild-subtitle" class="subtitle">Saisissez une invitation ci-dessous pour rejoindre un serveur existant.</p>
        <label class="ui-form-label" for="join-invite-input">Lien d'invitation ou code</label>
        <input
          id="join-invite-input"
          class="ui-field"
          type="text"
          bind:value={invite}
          bind:this={field}
          placeholder="https://rcord.example/invite/a1b2c3 ou a1b2c3"
          autocomplete="off"
          data-testid="join-invite-input"
        />
        <p class="ui-hint">Les invitations ressemblent à : <code>a1b2c3d4</code> ou <code>https://…/invite/a1b2c3d4</code></p>
        {#if error}
          <p class="ui-alert danger" role="alert" data-testid="create-guild-error">{error}</p>
        {/if}
        <div class="actions">
          <button type="button" class="button-ghost" data-testid="create-guild-back" onclick={() => void show("start")}>Retour</button>
          <button type="submit" class="button-primary" disabled={busy || invite.trim() === ""} data-testid="join-invite-submit">
            {busy ? "Connexion…" : "Rejoindre le serveur"}
          </button>
        </div>
      </form>
    {/if}
  </div>
</div>

<style>
  .file-pick {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    cursor: pointer;
  }
  .template-preview {
    display: grid;
    gap: 8px;
    max-height: 40vh;
    overflow-y: auto;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    text-align: left;
  }
  .counts {
    margin: 0;
    font-weight: 600;
  }
  .tree,
  .tree ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .tree ul li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 2px 0 2px 10px;
    color: var(--text-muted);
  }
  .category {
    display: block;
    margin-top: 6px;
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .roles {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 0;
  }
  .role {
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--role-color);
    font-size: 0.8125rem;
  }
  .guild-modal-layer {
    position: fixed;
    inset: 0;
    z-index: calc(var(--z-modal) + 60);
    display: flex;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    padding: 16px;
  }
  .guild-modal-backdrop {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    background-color: color-mix(in srgb, #000 72%, transparent);
    cursor: default;
  }
  .guild-modal {
    position: relative;
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    width: min(440px, 100%);
    max-height: min(720px, calc(100vh - 32px));
    overflow: hidden;
    border: 1px solid var(--rcord-border-subtle, var(--border-muted));
    border-radius: var(--radius-xl);
    background-color: var(--rcord-bg-floating, var(--surface-raised));
    color: var(--text-normal);
    box-shadow: var(--shadow-lg);
    animation: rise 160ms ease-out;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.98);
    }
  }
  .close {
    position: absolute;
    top: 12px;
    right: 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-md);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .close:hover {
    background-color: var(--surface-hover, var(--bg-mention-hover));
    color: var(--text-strong);
  }
  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
    min-height: 0;
    padding: 24px 16px 16px;
    overflow-y: auto;
  }
  h2 {
    margin: 0 24px;
    color: var(--text-strong);
    font-size: 1.5rem;
    font-weight: 700;
    text-align: center;
  }
  .subtitle {
    margin: 0 8px 8px;
    color: color-mix(in srgb, var(--text-muted) 55%, var(--text-strong));
    font-size: 0.9375rem;
    line-height: 1.35;
    text-align: center;
  }
  .section {
    margin: 10px 0 0;
    color: color-mix(in srgb, var(--text-muted) 70%, var(--text-strong));
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .templates {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 64px;
    padding: 8px 12px 8px 8px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    color: var(--text-strong);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      background-color var(--transition),
      border-color var(--transition);
  }
  .option:hover,
  .option:focus-visible {
    border-color: var(--border-strong);
    background-color: var(--surface-hover, var(--surface-raised));
  }
  .option.own {
    margin-top: 4px;
  }
  .badge {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .badge.gaming {
    background-color: color-mix(in srgb, #5865f2 22%, transparent);
    color: #8891f2;
  }
  .badge.friends {
    background-color: color-mix(in srgb, #3ba55d 22%, transparent);
    color: #57c07b;
  }
  .badge.study_group {
    background-color: color-mix(in srgb, #faa61a 22%, transparent);
    color: #f5b84a;
  }
  .badge.school_club {
    background-color: color-mix(in srgb, #eb459e 22%, transparent);
    color: #f07ab8;
  }
  .option-text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-weight: 700;
  }
  .option-hint {
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 500;
  }
  .foot {
    display: flex;
    flex: none;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 16px;
    border-top: 1px solid var(--border-subtle);
    background-color: var(--surface-inset);
  }
  .foot-title {
    margin: 0;
    color: var(--text-strong);
    font-size: 1.125rem;
    font-weight: 700;
  }
  .wide {
    width: 100%;
  }
  .upload {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    align-self: center;
    gap: 2px;
    width: 80px;
    height: 80px;
    margin: 4px 0;
    overflow: hidden;
    border: 2px dashed var(--border-strong);
    border-radius: 50%;
    color: var(--text-muted);
    font-size: 0.6875rem;
    font-weight: 700;
    text-transform: uppercase;
    cursor: pointer;
  }
  .upload:hover,
  .upload:focus-within {
    border-color: var(--brand);
    color: var(--text-strong);
  }
  .upload.filled {
    border-style: solid;
  }
  .upload img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .remove {
    align-self: center;
  }
  .legal {
    margin: 0;
  }
  .actions {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    margin-top: 8px;
  }
  @media (max-width: 767px) {
    .guild-modal {
      max-height: calc(100vh - 16px);
    }
  }
</style>
