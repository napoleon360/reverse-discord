<script lang="ts">
  import { CATEGORY_LABELS, SOUND_LABELS, soundsOf } from "../../lib/audio/soundCatalog";
  import { SOUND_CATEGORIES, VOLUME_MAX, soundEnabled } from "../../lib/audio/soundPrefs";
  import type { SoundCategory } from "../../lib/audio/soundPrefs";
  import type { SoundId } from "../../lib/audio/soundManifest";
  import { app, previewSoundFx } from "../../lib/store";
  import { setSoundFx } from "../../lib/sharedActions";
  import Icon from "../Icon.svelte";
  import RcordSlider from "../RcordSlider.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";
  import { onMount } from "svelte";
  import { packsInstalled } from "../../lib/mods/packLink";
  import type { Winner } from "../../lib/mods/packStack";

  type Props = { ongo?: (section: "custom-css", anchor: string) => void };

  let { ongo }: Props = $props();

  const SAMPLES: Readonly<Record<SoundCategory, SoundId>> = {
    calls: "voice.join_self",
    chat: "chat.message",
    games: "game.win",
  };
  const DETAILED: readonly SoundCategory[] = ["calls", "chat"];

  const prefs = $derived($app.soundfx);
  let testing = $state<string | null>(null);
  let failed = $state<SoundId | null>(null);
  let winners = $state<ReadonlyMap<string, Winner>>(new Map());
  let safe = $state(false);

  onMount(() => {
    if (!packsInstalled()) {
      return;
    }
    let stop: (() => void) | null = null;
    let closed = false;
    void import("../../lib/mods/soundPacks")
      .then(async (packs) => {
        const { resolveWinners } = await import("../../lib/mods/packStack");
        await packs.loadPacks();
        if (closed) {
          return;
        }
        stop = packs.packState.subscribe((value) => {
          safe = packs.modsSafe();
          winners = resolveWinners(value.stack, value.packs, false);
        });
      })
      .catch(() => undefined);
    return () => {
      closed = true;
      stop?.();
    };
  });

  async function test(id: SoundId, key: string): Promise<void> {
    testing = key;
    failed = null;
    const played = await previewSoundFx(id);
    testing = null;
    if (!played) {
      failed = id;
    }
  }

  function categoryOn(category: SoundCategory, enabled: boolean): void {
    setSoundFx({ categories: { [category]: { enabled } } });
  }

  function categoryVolume(category: SoundCategory, volume: number): void {
    setSoundFx({ categories: { [category]: { volume } } });
  }

  function soundOn(id: SoundId, enabled: boolean): void {
    setSoundFx({ sounds: { [id]: enabled } });
  }
</script>

<div class="sound-settings" data-testid="sound-settings">
  <section class="packs-link" aria-labelledby="sound-packs-link-title" data-testid="sound-packs-link">
    <div class="grow">
      <h4 id="sound-packs-link-title" class="group-title">Packs de sons</h4>
      <span class="ui-hint" data-testid="sound-packs-summary">
        {#if winners.size === 0}
          Tous les sons sont ceux de rcord. Un pack .rcordmod, importé ou créé par vous, peut en remplacer.
        {:else if safe}
          {winners.size} son{winners.size > 1 ? "s" : ""} remplacé{winners.size > 1 ? "s" : ""} par vos packs, en pause pendant le mode sans échec.
        {:else}
          {winners.size} son{winners.size > 1 ? "s" : ""} remplacé{winners.size > 1 ? "s" : ""} par vos packs : ils sont marqués ci-dessous.
        {/if}
      </span>
    </div>
    {#if ongo !== undefined}
      <button type="button" class="button-secondary ui-compact" data-testid="sound-packs-manage" onclick={() => ongo("custom-css", "sound-packs")}>
        Gérer les packs de sons
      </button>
    {/if}
  </section>
  <div data-setting="Volume principal des sons">
    <RcordSlider
      label="Volume principal des sons"
      testid="sound-master"
      min={0}
      max={VOLUME_MAX}
      value={prefs.master}
      format={(value) => `${value} %`}
      oninput={(value) => setSoundFx({ master: value })}
    />
  </div>

  {#each SOUND_CATEGORIES as category (category)}
    <section class="category" aria-labelledby={`sound-category-${category}`} data-testid={`sound-category-${category}`}>
      <div class="head">
        <div class="switch" data-setting={CATEGORY_LABELS[category].title}>
          <RcordSwitch
            label={CATEGORY_LABELS[category].title}
            hint={CATEGORY_LABELS[category].help}
            checked={prefs.categories[category].enabled}
            testid={`sound-toggle-${category}`}
            onchange={(on) => categoryOn(category, on)}
          />
        </div>
        <button
          type="button"
          class="button-quiet ui-compact test"
          aria-label={`Tester : ${CATEGORY_LABELS[category].title}`}
          data-testid={`sound-test-${category}`}
          disabled={testing !== null}
          onclick={() => void test(SAMPLES[category], category)}
        >
          <Icon name="volume" size={14} />
          {testing === category ? "Lecture…" : "Tester"}
        </button>
      </div>
      <h4 id={`sound-category-${category}`} class="sr-only">{CATEGORY_LABELS[category].title}</h4>
      <RcordSlider
        label={`Volume : ${CATEGORY_LABELS[category].title}`}
        testid={`sound-volume-${category}`}
        min={0}
        max={VOLUME_MAX}
        value={prefs.categories[category].volume}
        disabled={!prefs.categories[category].enabled}
        format={(value) => `${value} %`}
        oninput={(value) => categoryVolume(category, value)}
      />
      {#if DETAILED.includes(category)}
        <details class="detail" data-testid={`sound-detail-${category}`}>
          <summary>Sons individuels</summary>
          <ul class="sounds">
            {#each soundsOf(category) as id (id)}
              <li class="sound" data-sound={id}>
                <div class="switch" data-setting={SOUND_LABELS[id]}>
                  <RcordSwitch
                    label={SOUND_LABELS[id]}
                    hint={winners.has(id) ? `Remplacé par le pack « ${winners.get(id)?.packName} »${safe ? " (en pause)" : ""}` : undefined}
                    checked={!prefs.off.includes(id)}
                    disabled={!prefs.categories[category].enabled}
                    testid={`sound-toggle-${id}`}
                    onchange={(on) => soundOn(id, on)}
                  />
                </div>
                <button
                  type="button"
                  class="button-quiet ui-compact"
                  aria-label={`Écouter : ${SOUND_LABELS[id]}`}
                  data-testid={`sound-preview-${id}`}
                  data-enabled={soundEnabled(prefs, id)}
                  onclick={() => void test(id, id)}
                >
                  <Icon name="volume" size={14} />
                  Écouter
                </button>
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    </section>
  {/each}

  {#if failed !== null}
    <p class="ui-hint warn" role="status" data-testid="sound-test-failed">
      « {SOUND_LABELS[failed]} » n'a pas pu être lu : vérifiez que le volume n'est pas à zéro et que le serveur est joignable.
    </p>
  {/if}

  <section class="category" aria-labelledby="sound-comfort-title" data-testid="sound-comfort">
    <h4 id="sound-comfort-title" class="group-title">Confort d'écoute</h4>
    <RcordSwitch
      label="Atténuer les sons pendant qu'on parle"
      hint="Les sons du chat et des mini-jeux baissent de moitié tant qu'un autre membre parle dans votre salon vocal. Calculé sur cet appareil uniquement."
      checked={prefs.duckWhileSpeaking}
      testid="sound-duck"
      onchange={(on) => setSoundFx({ duckWhileSpeaking: on })}
    />
    <RcordSwitch
      label="Adoucir les sons la nuit"
      hint="De 22 h à 8 h, heure de cet appareil, tous les sons jouent deux fois moins fort."
      checked={prefs.nightSoftening}
      testid="sound-night"
      onchange={(on) => setSoundFx({ nightSoftening: on })}
    />
  </section>

  <p class="ui-hint">
    En « Ne pas déranger », les sons d'appel et de chat se taisent, sauf l'alerte et la sonnerie d'un ami
    proche quand l'exception est active. Les mini-jeux suivent leur propre bouton de sourdine, relié à la
    catégorie « Mini-jeux ». « Écouter » et « Tester » jouent même si le son est désactivé.
  </p>
  <p class="ui-hint credits" data-testid="sound-credits">
    Sons : Kenney (kenney.nl), domaine public sous licence CC0, pour les cartes, jetons, dés et pages ; sons propres
    à rcord pour le vocal, le partage d'écran et la sonnerie ; les autres, dont les pièces d'échecs, sont synthétisés
    par rcord. L'origine de chaque son figure dans le fichier assets/sounds/CREDITS.md du code source de rcord.
  </p>
</div>

<style>
  .sound-settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .packs-link {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .packs-link .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .category {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding-top: 12px;
    border-top: 1px solid var(--rcord-border-subtle);
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    min-width: 0;
  }
  .switch {
    flex: 1;
    min-width: 0;
  }
  .test,
  .sound button {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .detail summary {
    cursor: pointer;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .detail summary:focus-visible {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
    border-radius: 4px;
  }
  .sounds {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 8px 0 0;
    padding: 0;
    list-style: none;
  }
  .sound {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .group-title {
    margin: 0 0 6px;
    padding: 0;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .warn {
    margin: 0;
    color: var(--rcord-text-danger);
  }
  .credits {
    font-size: 0.75rem;
  }
</style>
