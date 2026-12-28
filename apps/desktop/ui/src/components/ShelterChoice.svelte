<script lang="ts">
  type Props = { checked: boolean };

  let { checked = $bindable() }: Props = $props();
</script>

<label class="shelter">
  <input type="checkbox" bind:checked data-testid="register-protected" />
  <span>
    <strong>Compte protégé, pour un adolescent</strong>
    Médias sensibles masqués, salons 18+ fermés, inconnus en demande de message, avertissement avant les liens extérieurs.
    Aucune date de naissance n'est demandée ; ce choix se change dans Confidentialité.
  </span>
</label>

<style>
  .shelter {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    color: var(--text-muted);
    font-size: 0.8125rem;
    line-height: 1.4;
    cursor: pointer;
  }
  input {
    flex: none;
    margin-top: 2px;
  }
  strong {
    display: block;
    color: var(--text-normal);
  }
</style>
