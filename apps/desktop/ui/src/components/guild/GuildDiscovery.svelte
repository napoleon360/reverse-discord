<script lang="ts">
  import { onMount } from "svelte";
  import type { Id } from "../../lib/api";
  import { DISCOVER_DESCRIPTION_MAX, DISCOVER_TABS } from "../../lib/discover";
  import type { DiscoverCategory } from "../../lib/discover";
  import { guildDiscovery, saveGuildDiscovery } from "../../lib/discoverApi";
  import type { SelectOption } from "../../lib/selectModel";
  import { failureText } from "../../lib/sharedActions";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { guildId: Id; disabled: boolean };

  let { guildId, disabled }: Props = $props();

  const CATEGORIES: readonly SelectOption<DiscoverCategory | "">[] = [
    { value: "", label: "Choisir une catégorie" },
    ...DISCOVER_TABS.filter((tab) => tab.id !== "home").map((tab) => ({
      value: tab.id as DiscoverCategory,
      label: tab.label,
    })),
  ];

  let listed = $state(false);
  let category = $state<DiscoverCategory | "">("");
  let description = $state("");
  let verified = $state(false);
  let loaded = $state(false);
  let busy = $state(false);
  let message = $state<{ text: string; error: boolean } | null>(null);

  onMount(async () => {
    try {
      const current = await guildDiscovery(guildId);
      listed = current.is_discoverable;
      category = current.category ?? "";
      description = current.description;
      verified = current.verified === true;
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
      message = { text: "Choisissez une catégorie avant de rendre le serveur public.", error: true };
      return;
    }
    busy = true;
    message = null;
    try {
      const saved = await saveGuildDiscovery(guildId, {
        is_discoverable: listed,
        category: category === "" ? null : category,
        description,
      });
      listed = saved.is_discoverable;
      description = saved.description;
      message = {
        text: saved.is_discoverable
          ? "Votre serveur apparaît maintenant dans Découvrir."
          : "Votre serveur n'apparaît plus dans Découvrir.",
        error: false,
      };
    } catch (failure) {
      message = { text: failureText(failure), error: true };
    } finally {
      busy = false;
    }
  }
</script>

<form onsubmit={save}>
  <fieldset class="ui-section" disabled={disabled || busy || !loaded} data-testid="guild-discovery">
    <legend>Découvrir</legend>
    <RcordSwitch
      bind:checked={listed}
      label="Afficher ce serveur dans Découvrir"
      hint="Désactivé par défaut. Une fois activé, tout compte de l'instance peut voir le nom, l'icône, la bannière et la description, et rejoindre sans invitation."
      testid="guild-discovery-toggle"
    />
    <label class="ui-form-label" for="guild-discovery-category">Catégorie</label>
    <RcordSelect
      id="guild-discovery-category"
      bind:value={category}
      options={CATEGORIES}
      testid="guild-discovery-category"
    />
    <label class="ui-form-label">
      Description publique
      <textarea
        class="ui-field"
        rows="3"
        maxlength={DISCOVER_DESCRIPTION_MAX}
        bind:value={description}
        placeholder="Présentez votre communauté en quelques mots"
        data-testid="guild-discovery-description"
      ></textarea>
    </label>
    <p class="ui-hint">{description.length} / {DISCOVER_DESCRIPTION_MAX}</p>
    {#if verified}
      <p class="ui-alert success" role="status" data-testid="guild-discovery-verified">
        Serveur vérifié par l'administration de l'instance : il porte le badge de vérification dans Découvrir.
      </p>
    {/if}
    {#if message}
      <p class="ui-alert {message.error ? 'danger' : 'success'}" role={message.error ? "alert" : "status"}>{message.text}</p>
    {/if}
    <div class="ui-actions">
      <button class="button-primary" type="submit" data-testid="guild-discovery-save">Enregistrer</button>
    </div>
  </fieldset>
</form>
