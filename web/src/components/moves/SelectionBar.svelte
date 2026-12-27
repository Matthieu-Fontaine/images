<!-- Always visible under the photos: what is selected, or what was just moved. -->
<script lang="ts">
  import type { MoveResult } from '../../lib/api'
  import { count } from '../../lib/text'

  interface Props {
    /** Undefined when the user is not selecting. */
    selected: number | undefined
    total: number
    scanning: boolean
    /** Latest move, until something else is done. */
    result: MoveResult | null
    rootName: string
    onall: () => void
    onmove: () => void
    oncancel: () => void
    /** Opens the folder where photos have just gone. */
    onopen: (folder: string) => void
  }
  let {
    selected,
    total,
    scanning,
    result,
    rootName,
    onall,
    onmove,
    oncancel,
    onopen,
  }: Props = $props()
</script>

{#if selected !== undefined}
  <div class="bar">
    <span role="status">
      {selected === 0
        ? 'Cliquez sur des photos ; Maj+clic pour en prendre plusieurs à la suite'
        : count(selected, 'photo sélectionnée', 'photos sélectionnées')}
    </span>
    <button disabled={selected === total} onclick={onall}>Tout sélectionner</button>
    <button onclick={oncancel}>Annuler</button>
    <button
      class="primary"
      disabled={selected === 0 || scanning}
      title={scanning ? 'Possible une fois le scan terminé' : undefined}
      onclick={onmove}
    >
      Déplacer…
    </button>
  </div>
{:else if result && result.moved.length > 0}
  <div class="bar">
    <span role="status">
      {count(result.moved.length, 'photo déplacée', 'photos déplacées')} vers « {result.folder ||
        rootName} »
    </span>
    <button onclick={() => onopen(result.folder)}>Ouvrir ce dossier</button>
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
