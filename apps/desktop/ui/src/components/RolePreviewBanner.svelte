<script lang="ts">
  import { startRolePreview, stopRolePreview } from "../lib/channelTools";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  let busy = $state(false);
  let failure = $state<string | null>(null);

  const preview = $derived($app.rolePreview);
  const roles = $derived($app.roles);
  const visible = $derived(
    preview === null ? 0 : Object.values(preview.channels).filter((granted) => (granted & 1) !== 0).length,
  );
  let chosen = $state("");

  $effect(() => {
    if (preview !== null) {
      chosen = preview.roleId;
    }
  });

  $effect(() => {
    if (preview !== null && preview.guildId !== $app.activeGuildId) {
      stopRolePreview();
    }
  });

  async function inspect(roleId: string): Promise<void> {
    if (preview === null || roleId === preview.roleId || busy) {
      return;
    }
    busy = true;
    const result = await startRolePreview(preview.guildId, roleId);
    busy = false;
    failure = result.ok ? null : result.error;
    if (!result.ok) {
      chosen = preview.roleId;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && event.shiftKey) {
      stopRolePreview();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#if preview !== null}
  <div class="preview-banner" role="region" aria-label="Aperçu du serveur par rôle" data-testid="role-preview-banner">
    <Icon name="eye" size={18} />
    <p>
      Vous voyez le serveur en tant que <strong data-testid="role-preview-name">{preview.roleName}</strong>
      <span class="count">· {visible} salon{visible > 1 ? "s" : ""} visible{visible > 1 ? "s" : ""}</span>
    </p>
    <div class="picker">
      <RcordSelect
        testid="role-preview-select"
        label="Rôle inspecté"
        bind:value={chosen}
        options={roles.map((role) => ({ value: role.id as string, label: role.name }))}
        onchange={(value: string) => void inspect(value)}
      />
    </div>
    {#if failure}
      <span class="failure" role="alert">{failure}</span>
    {/if}
    <button type="button" class="button-quiet ui-compact leave" data-testid="role-preview-exit" onclick={stopRolePreview}>
      Quitter l'aperçu
    </button>
  </div>
{/if}

<style>
  .preview-banner {
    position: fixed;
    top: 0;
    right: 0;
    left: 0;
    z-index: calc(var(--z-toast) - 1);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 2.5rem;
    padding: 4px 14px;
    background-color: var(--brand);
    background-image: var(--brand-gradient);
    color: var(--text-on-accent);
    font-size: 0.875rem;
    box-shadow: var(--shadow-md);
  }
  p {
    margin: 0;
  }
  .count {
    opacity: 0.85;
  }
  .picker {
    min-width: 180px;
    color: var(--text-normal);
  }
  .failure {
    font-weight: 600;
  }
  .leave {
    border-color: currentColor;
    color: var(--text-on-accent);
  }
</style>
