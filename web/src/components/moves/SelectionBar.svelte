<!-- Floats over the bottom of the photos: what is selected, or what was just done. -->
<script lang="ts">
  import { count } from '../../lib/text'
  import FloatingBar from '../layout/FloatingBar.svelte'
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
  <FloatingBar>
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
  </FloatingBar>
{:else if message}
  <FloatingBar>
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
  </FloatingBar>
{/if}
