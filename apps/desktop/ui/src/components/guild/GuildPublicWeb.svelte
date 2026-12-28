<script lang="ts">
  import { onMount, tick } from "svelte";
  import type { Id } from "../../lib/api";
  import { allowPublicWeb, openPublicChannel, publicAddress, publicWeb } from "../../lib/community";
  import type { PublicWeb } from "../../lib/community";
  import type { Outcome } from "../../lib/admission";
  import { formatDate } from "../../lib/format";
  import { onDispatch } from "../../lib/panels";
  import { app } from "../../lib/store";
  import Icon from "../Icon.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let settings = $state<PublicWeb | null>(null);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let asking = $state<Id | null>(null);
  let rooms = $state<HTMLUListElement | null>(null);

  const names = $derived(new Map($app.channels.map((channel) => [channel.id, channel.name])));
  const listed = $derived((settings?.channels ?? []).filter((entry) => names.has(entry.channel_id)));

  async function load(): Promise<void> {
    const loaded = await publicWeb(guildId);
    if (loaded.ok) {
      settings = loaded.value;
      failure = null;
    } else {
      failure = loaded.error;
    }
  }

  onMount(() => {
    void load();
    return onDispatch((event, payload) => {
      if (
        !busy &&
        ((event === "GUILD_PUBLIC_WEB_UPDATE" && payload.guild_id === guildId) || event === "READY" || event === "RESUMED")
      ) {
        void load();
      }
    });
  });

  async function rest(channelId: Id): Promise<void> {
    await tick();
    rooms?.querySelector<HTMLElement>(`[data-room="${channelId}"] :is([data-first], button)`)?.focus();
  }

  function ask(next: Id | null, channelId: Id): void {
    asking = next;
    void rest(channelId);
  }

  async function keep(task: () => Promise<Outcome<PublicWeb>>, done: string): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    notice = null;
    const saved = await task();
    busy = false;
    asking = null;
    if (saved.ok) {
      settings = saved.value;
      failure = null;
      notice = done;
      return;
    }
    const refused = saved.error;
    await load();
    failure = refused;
  }

  function allow(enabled: boolean): void {
    const known = settings;
    if (known !== null) {
      void keep(
        () => allowPublicWeb(known, enabled),
        enabled
          ? "Ce serveur peut avoir des pages publiques. Choisissez maintenant les salons : aucun n'est encore ouvert."
          : "Toutes les pages publiques de ce serveur sont fermées.",
      );
    }
  }

  function turn(channelId: Id, open: boolean): void {
    const known = settings;
    if (known !== null) {
      void keep(
        () => openPublicChannel(known, channelId, open),
        open
          ? "Salon ouvert : les messages écrits à partir de maintenant paraissent sur sa page."
          : "Salon fermé : sa page et ses images ne répondent plus.",
      ).then(() => rest(channelId));
    }
  }

  async function copy(link: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(link);
      notice = "Lien copié.";
    } catch {
      failure = "La copie a échoué : ouvrez la page et copiez son adresse.";
    }
  }
</script>

<div class="pane" data-testid="guild-public-web">
  {#if settings === null}
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
      <div class="ui-actions"><button type="button" class="button-quiet" onclick={() => void load()}>Réessayer</button></div>
    {:else}
      <p class="ui-hint" role="status">Chargement…</p>
    {/if}
  {:else if !settings.available}
    <p class="ui-alert" role="status" data-testid="public-web-unavailable">
      Les pages publiques ne sont pas permises sur cette instance. La personne qui l'administre peut les permettre avec
      <code>RCORD_PUBLIC_WEB_CHANNELS</code> ; rien n'est publié d'ici là.
    </p>
  {:else}
    {@const known = settings}
    <fieldset class="ui-section first">
      <legend>Pages publiques sur le web</legend>
      <p class="ui-hint">
        Une page simple, lisible sans compte, pour chaque salon que vous ouvrez. Les auteurs y paraissent sous le nom « Membre »,
        sauf s'ils choisissent de montrer le leur. Aucun message écrit avant l'ouverture n'y paraît, mais le nom et le sujet du
        salon s'y lisent aussitôt.
      </p>
      <RcordSwitch
        bind:checked={() => known.enabled, allow}
        label="Permettre des salons publics sur ce serveur"
        hint="Coupé, toutes les pages se ferment immédiatement."
        testid="public-web-enabled"
      />
    </fieldset>

    {#if known.enabled}
      <fieldset class="ui-section" aria-busy={busy}>
        <legend>Salons</legend>
        <ul class="rooms" bind:this={rooms}>
          {#each listed as entry (entry.channel_id)}
            {@const name = names.get(entry.channel_id) ?? ""}
            {@const link = publicAddress(known.slug, entry.channel_id)}
            <li data-testid="public-web-channel" data-room={entry.channel_id}>
              <div class="room">
                <span class="name"><Icon name="hash" size={16} /><span>{name}</span></span>
                <span class="ui-hint">
                  {#if entry.obstacle === "age_limited"}
                    Un salon réservé aux adultes ne peut jamais être public.
                  {:else if entry.obstacle === "private"}
                    Ce salon n'est pas visible par tout le monde sur le serveur.
                  {:else if entry.open}
                    Public{entry.public_since === undefined ? "" : ` depuis le ${formatDate(entry.public_since)}`}
                  {:else}
                    Privé au serveur
                  {/if}
                </span>
              </div>
              {#if entry.open}
                <a class="button-quiet ui-compact" href={link} target="_blank" rel="noopener noreferrer">Voir la page</a>
                <button type="button" class="button-quiet ui-compact" onclick={() => void copy(link)}>Copier le lien</button>
                <button type="button" class="button-danger ui-compact" aria-label={`Fermer la page publique de ${name}`} data-testid="public-web-close" onclick={() => turn(entry.channel_id, false)}>
                  Fermer
                </button>
              {:else if entry.obstacle === undefined && asking !== entry.channel_id}
                <button type="button" class="button-secondary ui-compact" aria-label={`Ouvrir sur le web : ${name}`} data-testid="public-web-open" onclick={() => ask(entry.channel_id, entry.channel_id)}>
                  Ouvrir sur le web
                </button>
              {/if}
              {#if asking === entry.channel_id}
                <div class="warning" role="alert" data-testid="public-web-warning">
                  <p>
                    Toute personne pourra lire ce salon sans compte, et les moteurs de recherche pourront en garder une copie, même
                    après sa fermeture. Les membres verront la marque « Public sur le web » avant d'écrire.
                  </p>
                  <p>Le règlement, l'accueil et la candidature du serveur ne protègent pas cette page.</p>
                  <div class="ui-actions">
                    <button type="button" class="button-primary ui-compact" data-first data-testid="public-web-confirm" onclick={() => turn(entry.channel_id, true)}>
                      Ouvrir ce salon à tout le web
                    </button>
                    <button type="button" class="button-quiet ui-compact" onclick={() => ask(null, entry.channel_id)}>Annuler</button>
                  </div>
                </div>
              {/if}
            </li>
          {:else}
            <li class="ui-empty">Aucun salon textuel à proposer.</li>
          {/each}
        </ul>
        {#if known.concealed > 0}
          <p class="ui-hint" data-testid="public-web-concealed">
            {known.concealed > 1
              ? `${known.concealed} autres salons sont réglés par des personnes qui les voient.`
              : "Un autre salon est réglé par une personne qui le voit."}
          </p>
        {/if}
        <p class="ui-hint">
          {known.invited
            ? "Chaque page propose de rejoindre le serveur par son adresse personnalisée."
            : "Sans adresse personnalisée, les pages ne proposent aucun lien pour rejoindre le serveur."}
        </p>
      </fieldset>
    {/if}
  {/if}
  {#if settings !== null}
    {#if failure}
      <p class="ui-alert danger" role="alert">{failure}</p>
    {:else if notice}
      <p class="ui-alert success" role="status" data-testid="public-web-notice">{notice}</p>
    {/if}
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .rooms {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: 8px;
  }
  .room {
    display: flex;
    flex: 1 1 200px;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    color: var(--rcord-text-strong);
    font-weight: 600;
  }
  .name span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .warning {
    flex: 1 1 100%;
    padding: 12px;
    border-radius: 6px;
    background-color: var(--rcord-bg-warning-soft);
    color: var(--rcord-text-normal);
    font-size: 0.8125rem;
  }
  .warning p {
    margin: 0 0 8px;
  }
  @media (max-width: 767px) {
    li .ui-compact {
      min-height: 44px;
    }
  }
</style>
