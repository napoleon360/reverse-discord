<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Id } from "../lib/api";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { onDispatch } from "../lib/panels";
  import { MANAGE_CHANNELS, MUTE_MEMBERS, grantsAny } from "../lib/permissions";
  import {
    STAGE_TOPIC_MAX,
    declineRequest,
    loadStage,
    lowerHand,
    moveToAudience,
    promoteSpeaker,
    raiseHand,
    readStage,
    setStageTopic,
  } from "../lib/stageApi";
  import type { StageState } from "../lib/stageApi";
  import { app, findUser, guildPermissions, hearsSpeech, toggleMute } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { channelId: Id };

  type Person = { id: Id; name: string; picture: string | null; speaking: boolean; muted: boolean };

  let { channelId }: Props = $props();

  let stage = $state<StageState | null>(null);
  let editing = $state(false);
  let draft = $state("");
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let silencedOnce = false;

  const self = $derived($app.user?.id ?? null);
  const moderator = $derived(grantsAny(guildPermissions($app), MANAGE_CHANNELS | MUTE_MEMBERS));
  const role = $derived.by((): "speaker" | "listener" | null => {
    if (stage === null || self === null) {
      return null;
    }
    if (stage.speakers.includes(self)) {
      return "speaker";
    }
    return stage.listeners.includes(self) ? "listener" : null;
  });
  const raised = $derived(stage !== null && self !== null && stage.requests.some((entry) => entry.user_id === self));
  const title = $derived($app.channels.find((entry) => entry.id === channelId)?.name ?? "Conférence");

  function person(userId: Id): Person {
    const user = findUser($app, userId);
    const profile = $app.memberProfiles[userId];
    const presence = $app.voiceStates[userId];
    const muted = presence === undefined || presence.muted || presence.serverMuted;
    const speaking = hearsSpeech($app, userId) && !muted;
    return {
      id: userId,
      name: profile?.nick ?? displayName(user, userId),
      picture: avatarPicture(profile?.avatar_url ?? user?.avatar_url, { motion: $motion, hovering: speaking }),
      speaking,
      muted,
    };
  }

  const speakers = $derived(stage?.speakers.map(person) ?? []);
  const listeners = $derived(stage?.listeners.map(person) ?? []);
  const hands = $derived(stage?.requests.map((entry) => person(entry.user_id)) ?? []);

  onMount(() => {
    loadStage(channelId)
      .then((loaded) => {
        if (loaded !== null) {
          stage = loaded;
        }
      })
      .catch(() => {
        failure = "La conférence n'a pas pu être chargée.";
      });
    return onDispatch((event, payload) => {
      if (event === "STAGE_STATE_UPDATE" && payload.channel_id === channelId) {
        const next = readStage(payload);
        if (next !== null) {
          stage = next;
        }
      }
    });
  });

  $effect(() => {
    if (role === "listener" && $app.voice.connected && !$app.voice.muted && !silencedOnce) {
      silencedOnce = true;
      untrack(toggleMute);
    }
    if (role === "speaker") {
      silencedOnce = false;
    }
  });

  async function act(work: () => Promise<StageState | null>): Promise<void> {
    busy = true;
    failure = null;
    try {
      const next = await work();
      if (next !== null) {
        stage = next;
      }
    } catch (error) {
      failure = error instanceof Error ? error.message : "Action impossible pour le moment.";
    } finally {
      busy = false;
    }
  }

  function editTopic(): void {
    draft = stage?.topic ?? "";
    editing = true;
  }

  async function saveTopic(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    await act(() => setStageTopic(channelId, draft));
    if (failure === null) {
      editing = false;
    }
  }
</script>

{#snippet face(entry: Person, size: "large" | "small")}
  <span
    class="face {size}"
    class:speaking={entry.speaking}
    style:--face-color={accentColor(entry.id)}
    aria-hidden="true"
  >
    {#if entry.picture}
      <img src={entry.picture} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(entry.name)}
    {/if}
  </span>
{/snippet}

<section class="conference ui-glass" aria-label={`Conférence ${title}`} data-testid="stage-view">
  <header class="conference-head">
    <span class="badge"><Icon name="radio" size={14} /> Conférence</span>
    {#if editing}
      <form class="topic-form" onsubmit={(event) => void saveTopic(event)}>
        <input
          bind:value={draft}
          maxlength={STAGE_TOPIC_MAX}
          placeholder="Sujet de la conférence"
          aria-label="Sujet de la conférence"
          data-testid="stage-topic-input"
        />
        <button type="submit" class="button-primary" disabled={busy} data-testid="stage-topic-save">Enregistrer</button>
        <button type="button" class="button-quiet" onclick={() => (editing = false)}>Annuler</button>
      </form>
    {:else}
      <h2 class="topic" data-testid="stage-topic">{stage?.topic || "Aucun sujet annoncé"}</h2>
      {#if moderator}
        <button type="button" class="icon-button" title="Modifier le sujet" aria-label="Modifier le sujet" data-testid="stage-edit-topic" onclick={editTopic}>
          <Icon name="pencil" size={16} />
        </button>
      {/if}
    {/if}
  </header>

  <div class="scene" data-testid="stage-speakers">
    <h3>Scène · {speakers.length}</h3>
    <ul>
      {#each speakers as speaker (speaker.id)}
        <li class="speaker" class:talking={speaker.speaking} data-testid="stage-speaker" data-user-id={speaker.id}>
          {@render face(speaker, "large")}
          <span class="who">
            <span class="name">{speaker.name}</span>
            {#if speaker.muted}<Icon name="mic-off" size={12} />{/if}
          </span>
          {#if moderator && speaker.id !== self}
            <button
              type="button"
              class="button-quiet small"
              disabled={busy}
              data-testid="stage-demote"
              onclick={() => void act(() => moveToAudience(channelId, speaker.id))}
            >
              Renvoyer dans le public
            </button>
          {/if}
        </li>
      {:else}
        <li class="empty">Personne n'est encore sur scène.</li>
      {/each}
    </ul>
  </div>

  <div class="audience">
    {#if hands.length > 0}
      <div class="hands" data-testid="stage-hands">
        <h3 class="hands-title"><Icon name="hand" size={14} /> Mains levées · {hands.length}</h3>
        <ul>
          {#each hands as hand (hand.id)}
            <li data-testid="stage-hand" data-user-id={hand.id}>
              {@render face(hand, "small")}
              <span class="name">{hand.name}</span>
              {#if moderator}
                <button
                  type="button"
                  class="button-primary small"
                  disabled={busy}
                  data-testid="stage-accept"
                  onclick={() => void act(() => promoteSpeaker(channelId, hand.id))}
                >
                  Accepter
                </button>
                <button
                  type="button"
                  class="button-quiet small"
                  disabled={busy}
                  data-testid="stage-decline"
                  onclick={() => void act(() => declineRequest(channelId, hand.id))}
                >
                  Refuser
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    {/if}
    <h3>Public · {listeners.length}</h3>
    <ul class="listeners" data-testid="stage-listeners">
      {#each listeners as listener (listener.id)}
        <li data-testid="stage-listener" data-user-id={listener.id}>
          {@render face(listener, "small")}
          <span class="name">{listener.name}</span>
          {#if moderator && listener.id !== self}
            <button
              type="button"
              class="icon-button"
              title="Inviter sur scène"
              aria-label={`Inviter ${listener.name} sur scène`}
              disabled={busy}
              data-testid="stage-invite"
              onclick={() => void act(() => promoteSpeaker(channelId, listener.id))}
            >
              <Icon name="arrow-up" size={14} />
            </button>
          {/if}
        </li>
      {:else}
        <li class="empty">Le public est vide.</li>
      {/each}
    </ul>
  </div>

  <footer class="conference-actions">
    {#if role === "listener"}
      <p class="hint">Vous êtes dans le public : la scène coupe votre micro.</p>
      {#if raised}
        <button type="button" class="button-quiet" disabled={busy} data-testid="stage-lower-hand" onclick={() => void act(() => lowerHand(channelId))}>
          Baisser la main
        </button>
      {:else}
        <button type="button" class="button-primary" disabled={busy} data-testid="stage-raise-hand" onclick={() => void act(() => raiseHand(channelId))}>
          <Icon name="hand" size={16} /> Lever la main
        </button>
      {/if}
      {#if moderator && self !== null}
        <button type="button" class="button-quiet" disabled={busy} data-testid="stage-step-up" onclick={() => void act(() => promoteSpeaker(channelId, self))}>
          Monter sur scène
        </button>
      {/if}
    {:else if role === "speaker" && self !== null}
      <p class="hint">
        Vous êtes sur scène{$app.voice.muted ? " : activez votre micro pour prendre la parole" : ""}.
      </p>
      <button type="button" class="button-quiet" disabled={busy} data-testid="stage-step-down" onclick={() => void act(() => moveToAudience(channelId, self))}>
        Retourner dans le public
      </button>
    {/if}
  </footer>
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="stage-error">{failure}</p>
  {/if}
</section>

<style>
  .conference {
    margin: 0.5rem 0.75rem 0;
    padding: 0.75rem 1rem;
    border-radius: 14px;
    display: grid;
    gap: 0.75rem;
    max-height: 46vh;
    overflow-y: auto;
  }

  .conference-head {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex-wrap: wrap;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0.15rem 0.55rem;
    border-radius: 999px;
    background: color-mix(in srgb, var(--accent) 22%, transparent);
    color: var(--text-normal);
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .topic {
    margin: 0;
    font-size: 1.05rem;
    flex: 1;
    min-width: 0;
  }

  .topic-form {
    display: flex;
    gap: 0.5rem;
    flex: 1;
    flex-wrap: wrap;
  }

  .topic-form input {
    flex: 1;
    min-width: 10rem;
  }

  .hands-title {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  h3 {
    margin: 0 0 0.4rem;
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }

  .scene ul {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
  }

  .speaker {
    display: grid;
    justify-items: center;
    gap: 0.3rem;
    width: 6.5rem;
    text-align: center;
  }

  .who {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    max-width: 100%;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .face {
    display: grid;
    place-items: center;
    border-radius: 50%;
    overflow: hidden;
    background: var(--face-color);
    color: var(--text-on-accent);
    font-weight: 700;
    box-shadow: 0 0 0 2px transparent;
    transition: box-shadow 120ms ease;
    flex-shrink: 0;
  }

  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .face.large {
    width: 4rem;
    height: 4rem;
    font-size: 1.1rem;
  }

  .face.small {
    width: 1.75rem;
    height: 1.75rem;
    font-size: 0.7rem;
  }

  .face.speaking {
    box-shadow:
      0 0 0 3px var(--success),
      0 0 12px color-mix(in srgb, var(--success) 60%, transparent);
  }

  .audience li,
  .hands li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.2rem 0;
  }

  .listeners {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
    gap: 0.15rem 0.75rem;
  }

  .hands {
    margin-bottom: 0.6rem;
    padding: 0.5rem 0.6rem;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 10%, transparent);
  }

  .hands .name {
    flex: 1;
  }

  .small {
    font-size: 0.75rem;
    padding: 0.2rem 0.55rem;
  }

  .empty {
    color: var(--text-muted);
    font-size: 0.85rem;
  }

  .conference-actions {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }

  .hint {
    margin: 0;
    flex: 1;
    min-width: 12rem;
    color: var(--text-muted);
    font-size: 0.85rem;
  }

  @media (max-width: 720px) {
    .conference {
      margin: 0.4rem 0.4rem 0;
      padding: 0.6rem 0.7rem;
      max-height: 52vh;
    }

    .speaker {
      width: 5.25rem;
    }

    .face.large {
      width: 3.25rem;
      height: 3.25rem;
    }
  }
</style>
