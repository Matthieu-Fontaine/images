<!-- Always visible under the photos: what is selected, or what was just done. -->
<script lang="ts">
  import { count } from '../../lib/text'

  interface Props {
    /** Undefined when the user is not selecting. */
    selected: number | undefined
    total: number
    scanning: boolean
    onall: () => void
    onmove: () => void
    oncancel: () => void
    /** What was just done, until something else is. */
    message: string
    /** Opens the folder where photos have just gone. */
    onopen: (() => void) | undefined
    /** Goes back on what was just done. */
    onundo: (() => void) | undefined
  }
  let { selected, total, scanning, onall, onmove, oncancel, message, onopen, onundo }: Props =
    $props()

  const waiting = $derived(scanning ? 'Possible une fois le scan terminé' : undefined)
</script>

{#if selected !== undefined}
  <div class="bar">
    <span role="status">
      {selected === 0
        ? 'Cliquez sur des photos ou des vidéos ; Maj+clic pour en prendre plusieurs à la suite'
        : count(selected, 'fichier sélectionné', 'fichiers sélectionnés')}
    </span>
    <button disabled={selected === total} onclick={onall}>Tout sélectionner</button>
    <button onclick={oncancel}>Annuler</button>
    <button
      class="primary"
      disabled={selected === 0 || scanning}
      title={waiting}
      onclick={onmove}
    >
      Déplacer…
    </button>
  </div>
{:else if message}
  <div class="bar">
    <span role="status">{message}</span>
    {#if onundo}
      <button disabled={scanning} title={waiting} onclick={onundo}>Annuler ce déplacement…</button>
    {/if}
    {#if onopen}
      <button onclick={onopen}>Ouvrir ce dossier</button>
    {/if}
  </div>
{/if}

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 16px;
    border-top: 1px solid var(--border);
    background: var(--surface);
  }

  span {
    flex: 1;
    min-width: 12rem;
    overflow-wrap: anywhere;
  }
</style>
