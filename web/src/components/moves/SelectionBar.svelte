<!-- Floats over the bottom of the photos: what is selected, or what was just done. -->
<script lang="ts">
  import { count } from '../../lib/text'
  import Icon from '../layout/Icon.svelte'

  interface Props {
    /** Undefined when the user is not selecting. */
    selected: number | undefined
    scanning: boolean
    /** Undefined when everything is selected; absent if not offered. */
    onall?: (() => void) | undefined
    onmove: () => void
    oncancel: () => void
    /** What was just done, until something else is. */
    message: string
    /** Opens the folder where photos have just gone. */
    onopen: (() => void) | undefined
    /** Goes back on what was just done. */
    onundo: (() => void) | undefined
    /** Hides what was just done. */
    onhide: () => void
  }
  let { selected, scanning, onmove, oncancel, message, onopen, onundo, onhide, ...rest }: Props =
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
    {#if 'onall' in rest}
      <button disabled={!rest.onall} onclick={rest.onall}>Tout sélectionner</button>
    {/if}
    <button
      class="primary"
      disabled={selected === 0 || scanning}
      title={waiting}
      onclick={onmove}
    >
      Déplacer…
    </button>
    <button class="icon" aria-label="Annuler la sélection" title="Annuler (Échap)" onclick={oncancel}>
      <Icon name="close" />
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
    <button class="icon" aria-label="Masquer ce message" title="Masquer" onclick={onhide}>
      <Icon name="close" />
    </button>
  </div>
{/if}

<style>
  /* Light over dark: it must stand out from the photos behind it. */
  .bar {
    position: absolute;
    bottom: 1.25rem;
    left: 50%;
    z-index: 3;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    box-sizing: border-box;
    width: max-content;
    max-width: calc(100% - 2rem);
    padding: 0.6rem 0.6rem 0.6rem 1.25rem;
    border-radius: 16px;
    background: var(--text);
    color: var(--background);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.55);
    translate: -50% 0;
  }

  span {
    flex: 0 1 auto;
    margin-right: 0.75rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  button:not(.primary) {
    background: rgb(0 0 0 / 0.08);
  }

  button.icon:not(.primary) {
    background: none;
  }
</style>
