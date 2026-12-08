<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { APP_DISCOVER_TABS, APP_TAGS_MAX, APP_TAG_MAX, cleanTags } from "../../lib/discover";
  import type { AppDiscoverCategory } from "../../lib/discover";
  import { applicationDiscovery, saveApplicationDiscovery } from "../../lib/discoverApi";
  import type { SelectOption } from "../../lib/selectModel";
  import { failureText } from "../../lib/sharedActions";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { applicationId: Id };

  let { applicationId }: Props = $props();

  const CATEGORIES: readonly SelectOption<AppDiscoverCategory | "">[] = [
    { value: "", label: "Choisir une catégorie" },
    ...APP_DISCOVER_TABS.filter((tab) => tab.id !== "now").map((tab) => ({
      value: tab.id as AppDiscoverCategory,
      label: tab.label,
    })),
  ];

  let listed = $state(false);
  let category = $state<AppDiscoverCategory | "">("");
  let tagText = $state("");
  let verified = $state(false);
  let loaded = $state(false);
  let busy = $state(false);
  let message = $state<{ text: string; error: boolean } | null>(null);

  const parsed = $derived(cleanTags(tagText.split(",")));

  onMount(async () => {
    try {
      const current = await applicationDiscovery(applicationId);
      listed = current.is_discoverable;
      category = current.category ?? "";
      tagText = current.tags.join(", ");
      verified = current.verified;
    } catch (failure) {
      message = { text: failureText(failure), error: true };
    } finally {
      loaded = true;
    }
  });

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    if (listed && category === "") {
      message = { text: "Choisissez une catégorie avant de rendre l'application publique.", error: true };
      return;
    }
    if (parsed.problem !== null) {
      message = { text: parsed.problem, error: true };
      return;
    }
    busy = true;
    message = null;
    try {
      const saved = await saveApplicationDiscovery(applicationId, {
        is_discoverable: listed,
        category: category === "" ? null : category,
        tags: parsed.tags,
      });
      listed = saved.is_discoverable;
      tagText = saved.tags.join(", ");
      verified = saved.verified;
      message = {
        text: saved.is_discoverable
          ? "L'application apparaît maintenant dans Découvrir."
          : "L'application n'apparaît plus dans Découvrir.",
        error: false,
      };
    } catch (failure) {
      message = { text: failureText(failure), error: true };
    } finally {
      busy = false;
    }
  }
</script>

<form class="pane" onsubmit={save}>
  <fieldset class="ui-section" disabled={busy || !loaded} data-testid="portal-discovery">
    <legend>Découvrir</legend>
    <RcordSwitch
      bind:checked={listed}
      label="Afficher cette application dans Découvrir"
      hint="Tout compte de l'instance pourra voir le nom, l'avatar, la description et l'ajouter aux serveurs qu'il gère."
      testid="portal-discovery-toggle"
    />
    <label class="ui-form-label" for="portal-discovery-category">Catégorie</label>
    <RcordSelect
      id="portal-discovery-category"
      bind:value={category}
      options={CATEGORIES}
      testid="portal-discovery-category"
    />
    <label class="ui-form-label">
      Tags (séparés par des virgules, {APP_TAGS_MAX} au plus)
      <input
        type="text"
        class="ui-field"
        maxlength={APP_TAGS_MAX * (APP_TAG_MAX + 2)}
        bind:value={tagText}
        placeholder="Quiz, Classements"
        data-testid="portal-discovery-tags"
      />
    </label>
    {#if parsed.problem !== null}
      <p class="ui-hint warning" role="status">{parsed.problem}</p>
    {/if}
    {#if verified}
      <p class="ui-alert success" role="status">Application vérifiée par l'administration de l'instance.</p>
    {/if}
    {#if message}
      <p class="ui-alert {message.error ? 'danger' : 'success'}" role={message.error ? "alert" : "status"}>{message.text}</p>
    {/if}
    <div class="ui-actions">
      <button class="button-primary" type="submit" data-testid="portal-discovery-save">Enregistrer</button>
    </div>
  </fieldset>
</form>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .warning {
    color: var(--rcord-text-warning);
  }
</style>
