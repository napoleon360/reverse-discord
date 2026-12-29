<script lang="ts">
  import { onMount, tick } from "svelte";
  import { motion } from "../lib/avatarMotion";
  import { ApiError, request } from "../lib/api";
  import type { DmMessage, Id, MessageRequest, User } from "../lib/api";
  import { accentColor, avatarPicture, displayName, handleOf, initials } from "../lib/format";
  import { plainExcerpt } from "../lib/markdown";
  import { acceptRequest, dismissRequest, openRequests, previewRequest, refreshRequests } from "../lib/messageRequests";
  import { openFullProfile } from "../lib/profileModal";
  import { blockFriend } from "../lib/sharedActions";
  import { app, mentionContext } from "../lib/store";
  import { pushToast } from "../lib/toasts";
  import Icon from "./Icon.svelte";
  import RequestsOffer from "./RequestsOffer.svelte";
  import { relink, relinked } from "../lib/relink";
  import RichMessage from "./RichMessage.svelte";

  type Commons = { guilds: { id: Id; name: string }[] };
  type Shared = Commons["guilds"] | "loading" | "failed";
  type Preview = { key: string; messages: DmMessage[] | null; failed: boolean };

  const PLAIN_LIMIT = 4000;

  let phase = $state<"loading" | "ready" | "failed">("loading");
  let opened = $state<Id | null>(null);
  let preview = $state.raw<Preview | null>(null);
  let bared = $state<Id | null>(null);
  let confirming = $state<Id | null>(null);
  let busy = $state(false);
  let commons = $state<Record<Id, Shared>>({});
  let reporting = $state.raw<{ sender: User } | null>(null);
  let heading = $state<HTMLHeadingElement | null>(null);

  const waiting = $derived(openRequests($app));

  async function load(): Promise<void> {
    phase = "loading";
    try {
      await refreshRequests();
      phase = "ready";
    } catch {
      phase = "failed";
    }
  }

  onMount(() => {
    void load();
  });

  function keyOf(entry: MessageRequest): string {
    return `${entry.dm_id}|${entry.last_message_id}|${entry.message_count}|${entry.excerpt}`;
  }

  async function show(entry: MessageRequest): Promise<void> {
    const key = keyOf(entry);
    preview = { key, messages: preview?.key.startsWith(`${entry.dm_id}|`) ? preview.messages : null, failed: false };
    try {
      const messages = await previewRequest(entry.dm_id);
      if (preview?.key === key) {
        preview = { key, messages, failed: false };
      }
    } catch {
      if (preview?.key === key) {
        preview = { key, messages: null, failed: true };
      }
    }
  }

  function refresh(message: DmMessage): Promise<boolean> {
    return relink(message, (files) => {
      if (preview !== null && preview.messages !== null) {
        const messages = preview.messages.map((entry) => relinked(entry, message.id, files));
        preview = { ...preview, messages };
      }
    });
  }

  $effect(() => {
    const entry = waiting.find((candidate) => candidate.dm_id === opened);
    if (entry !== undefined && !entry.is_encrypted && preview?.key !== keyOf(entry)) {
      void show(entry);
    }
  });

  $effect(() => {
    for (const { sender } of waiting) {
      if (commons[sender.id] === undefined) {
        commons[sender.id] = "loading";
        void request<Commons>("GET", `/users/${sender.id}/mutuals`)
          .then((found) => (commons[sender.id] = found.guilds))
          .catch((failure: unknown) => (commons[sender.id] = failure instanceof ApiError && failure.status === 404 ? [] : "failed"));
      }
    }
  });

  function toggle(entry: MessageRequest): void {
    opened = opened === entry.dm_id ? null : entry.dm_id;
    bared = null;
    preview = null;
  }

  async function act(task: () => Promise<boolean>): Promise<boolean> {
    if (busy) {
      return false;
    }
    busy = true;
    try {
      return await task();
    } finally {
      busy = false;
    }
  }

  async function leave(title: string, sender: User): Promise<void> {
    confirming = null;
    opened = null;
    pushToast({ title, body: displayName(sender), tone: "info", action: null });
    await tick();
    heading?.focus();
  }

  async function dismiss(entry: MessageRequest): Promise<void> {
    if (await act(() => dismissRequest(entry.dm_id))) {
      await leave("Demande ignorée", entry.sender);
    }
  }

  async function block(entry: MessageRequest): Promise<void> {
    if (confirming !== entry.dm_id) {
      confirming = entry.dm_id;
      return;
    }
    const blocked = await act(async () => {
      await blockFriend(entry.sender.id);
      return $app.relationships.some((known) => known.user.id === entry.sender.id && known.kind === "blocked");
    });
    if (blocked) {
      await leave("Utilisateur bloqué", entry.sender);
    }
  }

  function kept(message: DmMessage): string[] {
    const files = message.attachments?.length ?? 0;
    const links = message.embeds?.length ?? 0;
    return [
      ...(files === 0 ? [] : [files === 1 ? "1 fichier masqué" : `${files} fichiers masqués`]),
      ...(links === 0 ? [] : [links === 1 ? "1 aperçu de lien masqué" : `${links} aperçus de liens masqués`]),
    ];
  }

  function shared(names: Shared): string {
    if (names === "loading") {
      return "Recherche des serveurs en commun…";
    }
    if (names === "failed") {
      return "Serveurs en commun indisponibles";
    }
    return names.length === 0 ? "Aucun serveur en commun" : `En commun : ${names.map((guild) => guild.name).join(", ")}`;
  }
</script>

<header class="bar ui-glass">
  <h2 bind:this={heading} tabindex="-1"><Icon name="inbox" size={20} /><span>Demandes de messages</span></h2>
  {#if waiting.length > 0}
    <span class="count">{waiting.length} en attente</span>
  {/if}
</header>

<div class="requests" data-testid="message-requests">
  {#if reporting !== null}
    {#key reporting}
      {#await import("./RequestReport.svelte") then loaded}
        <loaded.default sender={reporting.sender} onclose={() => (reporting = null)} />
      {:catch}
        <p class="ui-alert danger" role="alert">Signalement indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {/key}
  {/if}
  {#if $app.settings.ui.message_requests_offer === true}
    <RequestsOffer />
  {/if}
  <p class="ui-hint">
    Les personnes que vous ne connaissez pas attendent ici. Elles ne savent ni si vous avez lu leurs messages, ni si vous
    avez ignoré leur demande.
  </p>
  {#if phase === "failed" && waiting.length === 0}
    <div class="state" role="alert">
      <p>Impossible de charger les demandes. Vérifiez votre connexion.</p>
      <button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button>
    </div>
  {:else if phase === "loading" && waiting.length === 0}
    <p class="ui-empty" role="status">Chargement des demandes…</p>
  {:else if waiting.length === 0}
    <p class="ui-empty" data-testid="message-requests-empty">Aucune demande en attente.</p>
  {:else}
    <ul>
      {#each waiting as entry (entry.dm_id)}
        {@const name = displayName(entry.sender)}
        {@const picture = avatarPicture(entry.sender.avatar_url, { motion: $motion, hovering: false })}
        {@const open = opened === entry.dm_id}
        <li class="request" data-testid="message-request" data-dm-id={entry.dm_id}>
          <div class="who">
            <span class="avatar" style:background={picture === null ? accentColor(entry.sender.id) : undefined}>
              {#if picture}
                <img src={picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
              {:else}
                {initials(name)}
              {/if}
            </span>
            <div class="about">
              <button type="button" class="name" aria-label={`Profil de ${name}`} onclick={() => openFullProfile(entry.sender.id)}>
                {name}
              </button>
              {#if entry.sender.bot === true}
                <span class="ui-badge">APP</span>
              {/if}
              <small>
                {#if handleOf(entry.sender) !== ""}<bdi data-testid="request-handle">{handleOf(entry.sender)}</bdi>{" · "}{/if}{shared(commons[entry.sender.id] ?? "loading")}
              </small>
            </div>
          </div>
          {#if entry.is_encrypted}
            <p class="excerpt"><Icon name="lock" size={14} /> Conversation secrète : acceptez-la pour déchiffrer ses messages.</p>
          {:else if !open}
            <p class="excerpt">{entry.excerpt === "" ? "Message sans texte" : plainExcerpt(entry.excerpt, 200)}</p>
          {/if}
          {#if open && !entry.is_encrypted}
            <div class="preview" id={`request-${entry.dm_id}`} data-testid="message-request-preview">
              {#if preview?.failed === true}
                <div class="state" role="alert">
                  <p>Impossible de charger les messages.</p>
                  <button type="button" class="button-quiet" onclick={() => void show(entry)}>Réessayer</button>
                </div>
              {:else if preview === null || preview.messages === null}
                <p class="ui-empty" role="status">Chargement des messages…</p>
              {:else}
                {#each preview.messages as message (message.id)}
                  {#if bared === entry.dm_id}
                    <RichMessage
                      id={message.id}
                      content={message.content}
                      edited={message.edited}
                      attachments={message.attachments ?? []}
                      authorId={message.author_id}
                      authorName={name}
                      avatarUrl={entry.sender.avatar_url ?? null}
                      accent={accentColor(message.author_id)}
                      context={mentionContext($app, message)}
                      stickers={message.stickers ?? []}
                      embeds={message.embeds}
                      embedsSuppressed={message.embeds_suppressed === true}
                      linkPreviews={$app.showEmbeds}
                      canReact={false}
                      onrefresh={() => refresh(message)}
                    />
                  {:else}
                    <div class="plain" data-testid="message-request-plain">
                      <p>{plainExcerpt(message.content, PLAIN_LIMIT) || "Message sans texte"}</p>
                      {#each kept(message) as line (line)}
                        <span class="masked"><Icon name="eye-off" size={14} />{line}</span>
                      {/each}
                    </div>
                  {/if}
                {/each}
                {#if bared !== entry.dm_id}
                  <button
                    type="button"
                    class="button-quiet bare"
                    data-testid="message-request-bare"
                    onclick={() => (bared = entry.dm_id)}
                  >
                    Afficher les contenus
                  </button>
                {/if}
              {/if}
            </div>
          {/if}
          <div class="actions">
            <button
              type="button"
              class="button-primary"
              disabled={busy}
              data-testid="message-request-accept"
              onclick={() => void act(() => acceptRequest(entry.dm_id))}
            >
              Accepter
            </button>
            <button
              type="button"
              class="button-quiet"
              disabled={busy}
              data-testid="message-request-ignore"
              onclick={() => void dismiss(entry)}
            >
              Ignorer
            </button>
            {#if !entry.is_encrypted}
              <button
                type="button"
                class="button-quiet"
                aria-expanded={open}
                aria-controls={open ? `request-${entry.dm_id}` : undefined}
                data-testid="message-request-toggle"
                onclick={() => toggle(entry)}
              >
                {open ? "Replier" : entry.message_count > 1 ? `Lire les ${entry.message_count} messages` : "Lire le message"}
              </button>
            {/if}
            <button
              type="button"
              class={confirming === entry.dm_id ? "button-danger" : "button-quiet"}
              disabled={busy}
              data-testid="message-request-block"
              onclick={() => void block(entry)}
            >
              {confirming === entry.dm_id ? "Confirmer le blocage" : "Bloquer"}
            </button>
            {#if confirming === entry.dm_id}
              <button type="button" class="button-quiet" onclick={() => (confirming = null)}>Annuler</button>
            {/if}
            <button
              type="button"
              class="button-quiet"
              title="Prévenir les modérateurs d'un serveur en commun"
              data-testid="message-request-report"
              onclick={() => (reporting = { sender: entry.sender })}
            >
              Signaler
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    box-sizing: border-box;
    min-height: var(--header-height);
    margin: 8px 12px 0;
    padding: 0 14px;
    border-radius: var(--radius-lg);
  }
  h2 {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 0;
    color: var(--text-strong);
    font-size: 1rem;
  }
  h2:focus {
    outline: none;
  }
  .count {
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .requests {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    padding: 12px 16px calc(var(--dock-space, 0px) + 16px);
    overflow-y: auto;
  }
  .requests > .ui-hint {
    margin: 0;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .request {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
  }
  .who {
    display: flex;
    gap: 10px;
    align-items: center;
    min-width: 0;
  }
  .avatar {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-weight: 600;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .about {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    align-items: center;
    min-width: 0;
  }
  .about small {
    flex-basis: 100%;
    overflow: hidden;
    color: var(--text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    max-width: 100%;
    padding: 0;
    overflow: hidden;
    border: 0;
    background: transparent;
    color: var(--text-strong);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  .name:hover {
    text-decoration: underline;
  }
  .excerpt {
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .preview {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .plain p {
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .masked {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-top: 4px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .bare {
    align-self: flex-start;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .state {
    display: flex;
    flex-direction: column;
    gap: 8px;
    align-items: flex-start;
  }
  .state p {
    margin: 0;
  }
  @media (max-width: 767px) {
    .requests {
      padding-inline: 12px;
    }
    .actions button,
    .bare,
    .name {
      min-height: 44px;
    }
  }
</style>
