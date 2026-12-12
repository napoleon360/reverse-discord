<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, SUDO_CODE, idSegment, request } from "../../lib/api";
  import { elevate } from "../../lib/apiExtra";
  import { postForm } from "../../lib/apiExtra";
  import { avatarSource } from "../../lib/format";

  type Asset = { id: string; name: string; url: string; still_url: string; animated: boolean; width: number; height: number };

  const MAX_BYTES = 512 * 1024;
  const NAME_MAX = 32;
  const LIMIT = 64;

  const uid = $props.id();
  let assets = $state<Asset[]>([]);
  let loaded = $state(false);
  let name = $state("");
  let file = $state<File | null>(null);
  let busy = $state(false);
  let confirming = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let picker = $state<HTMLInputElement | null>(null);

  const nameValid = $derived(name.trim().length > 0 && name.trim().length <= NAME_MAX);
  const tooBig = $derived(file !== null && file.size > MAX_BYTES);
  const full = $derived(assets.length >= LIMIT);

  onMount(() => {
    void refresh();
  });

  async function refresh(): Promise<void> {
    try {
      assets = await request<Asset[]>("GET", "/decorations");
      loaded = true;
    } catch {
      failure = "La liste des décorations n'a pas pu être chargée.";
    }
  }

  function explain(error: unknown, fallback: string): string {
    if (error instanceof ApiError && error.status === 400) {
      return `Fichier refusé : ${error.message}. Utilisez un PNG ou un GIF de 512 Ko et 512 × 512 pixels au plus.`;
    }
    if (error instanceof ApiError && error.status === 429) {
      return "Trop d'opérations d'administration : réessayez dans un instant.";
    }
    if (error instanceof ApiError && error.status === 403) {
      return "Action réservée aux administrateurs de l'instance.";
    }
    return fallback;
  }

  async function elevated<T>(action: () => Promise<T>): Promise<T> {
    try {
      return await action();
    } catch (error) {
      if (error instanceof ApiError && error.code === SUDO_CODE && (await elevate())) {
        return action();
      }
      throw error;
    }
  }

  async function upload(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const chosen = file;
    if (busy || chosen === null || !nameValid || tooBig || full) {
      return;
    }
    busy = true;
    notice = null;
    failure = null;
    try {
      const created = await elevated(() => postForm<Asset>("/admin/decorations", { name: name.trim() }, chosen));
      assets = [created, ...assets.filter((entry) => entry.id !== created.id)];
      notice = `Décoration « ${created.name} » ajoutée : les membres peuvent la choisir dans Profils.`;
      name = "";
      file = null;
      if (picker !== null) {
        picker.value = "";
      }
    } catch (error) {
      failure = explain(error, "L'import a échoué. Réessayez.");
    } finally {
      busy = false;
    }
  }

  async function remove(id: string): Promise<void> {
    if (confirming !== id) {
      confirming = id;
      return;
    }
    busy = true;
    notice = null;
    failure = null;
    try {
      await request<unknown>("DELETE", `/admin/decorations/${idSegment(id)}`);
      assets = assets.filter((entry) => entry.id !== id);
      notice = "Décoration supprimée : elle a été retirée des profils qui la portaient.";
    } catch (error) {
      failure = explain(error, "La suppression a échoué. Réessayez.");
    } finally {
      busy = false;
      confirming = null;
    }
  }
</script>

<div class="decorations" data-testid="admin-decorations">
  <p class="ui-hint">
    PNG ou GIF animé, 512 Ko et 512 × 512 pixels au plus, 64 images au plus pour un GIF. Le format est vérifié d'après le
    contenu du fichier. Sous animations réduites, la première image s'affiche à la place du GIF.
  </p>
  <form class="upload" onsubmit={upload}>
    <label class="ui-form-label">
      Nom de la décoration
      <input class="ui-field" type="text" maxlength={NAME_MAX} bind:value={name} data-testid="admin-decoration-name" />
    </label>
    <label class="ui-form-label">
      Fichier
      <input
        bind:this={picker}
        class="ui-field"
        type="file"
        accept="image/png,image/gif"
        aria-describedby={`${uid}-size`}
        data-testid="admin-decoration-file"
        onchange={(event) => (file = (event.currentTarget as HTMLInputElement).files?.[0] ?? null)}
      />
    </label>
    <p class="ui-hint" id={`${uid}-size`} class:invalid={tooBig}>
      {tooBig ? "Ce fichier dépasse 512 Ko." : full ? "Limite de 64 décorations atteinte : supprimez-en une." : "512 Ko au plus."}
    </p>
    <div class="ui-actions">
      <button
        type="submit"
        class="button-primary"
        disabled={busy || file === null || !nameValid || tooBig || full}
        data-testid="admin-decoration-upload"
      >
        {busy ? "Import…" : "Importer la décoration"}
      </button>
    </div>
  </form>
  {#if notice}
    <p class="ui-alert success" role="status" data-testid="admin-decoration-notice">{notice}</p>
  {/if}
  {#if failure}
    <p class="ui-alert danger" role="alert" data-testid="admin-decoration-error">{failure}</p>
  {/if}
  <ul class="list" aria-label="Décorations importées">
    {#each assets as asset (asset.id)}
      {@const still = avatarSource(asset.still_url)}
      <li data-testid={`admin-decoration-${asset.id}`}>
        {#if still !== null}<img src={still} alt="" width="40" height="40" loading="lazy" />{/if}
        <span class="text">
          <strong>{asset.name}</strong>
          <small>{asset.width} × {asset.height}{asset.animated ? " · animée" : ""}</small>
        </span>
        <span class="row-actions">
          {#if confirming === asset.id}
            <button
              type="button"
              class="button-danger"
              disabled={busy}
              data-testid={`admin-decoration-confirm-${asset.id}`}
              onclick={() => void remove(asset.id)}
            >
              Confirmer la suppression
            </button>
            <button type="button" class="button-quiet" disabled={busy} onclick={() => (confirming = null)}>Annuler</button>
          {:else}
            <button
              type="button"
              class="button-danger"
              disabled={busy}
              data-testid={`admin-decoration-delete-${asset.id}`}
              onclick={() => void remove(asset.id)}
            >
              Supprimer
            </button>
          {/if}
        </span>
      </li>
    {:else}
      <li class="empty">{loaded ? "Aucune décoration importée." : "Chargement…"}</li>
    {/each}
  </ul>
</div>

<style>
  .decorations {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .upload {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .invalid {
    color: var(--rcord-text-danger);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .list li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding: 8px 10px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 6px;
    background-color: var(--rcord-bg-secondary);
  }
  .list img {
    border-radius: 50%;
    background-color: var(--rcord-bg-primary);
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }
  .text strong {
    overflow: hidden;
    color: var(--rcord-text-strong);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text small,
  .empty {
    color: var(--rcord-text-muted);
  }
  .row-actions {
    display: flex;
    gap: 6px;
  }
</style>
