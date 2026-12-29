<!-- One photo or video, as large as the window allows. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { originalUrl, thumbnailUrl, type Photo } from '../../lib/api'
  import { dateAndTime, fileName, folderOf } from '../../lib/text'
  import VideoPlayer from './VideoPlayer.svelte'

  interface Props {
    photo: Photo
    /** Loaded in advance, so that the next one appears at once. */
    nearby: (Photo | undefined)[]
    /** Absent at either end of the gallery. */
    onprevious: (() => void) | undefined
    onnext: (() => void) | undefined
    onclose: () => void
  }
  let { photo, nearby, onprevious, onnext, onclose }: Props = $props()

  let dialog: HTMLDialogElement
  /** Hash of the photo whose original has been received, or could not be. */
  let ready = $state('')
  let failed = $state('')

  const folder = $derived(folderOf(photo.path))
  /** Limited by the window, and never enlarged beyond its real size. */
  const width = $derived(
    photo.width && photo.height
      ? `min(100cqw, 100cqh * ${photo.width / photo.height}, ${photo.width}px)`
      : 'auto',
  )

  // As a modal dialog, the browser handles Escape and the keyboard focus, and
  // gives the focus back to the thumbnail when it closes.
  onMount(() => dialog.showModal())

  $effect(() => {
    if (ready !== photo.hash) return
    for (const other of nearby) {
      // A video would keep the disk busy for nothing.
      if (other && !other.is_video) new Image().src = originalUrl(other)
    }
  })

  function onkeydown(event: KeyboardEvent) {
    // Once the user has clicked the player, the arrows move inside the video.
    if (event.target instanceof HTMLVideoElement) return
    if (event.key === 'ArrowLeft') onprevious?.()
    else if (event.key === 'ArrowRight') onnext?.()
    else return
    event.preventDefault()
  }

  /** A click anywhere but on the photo, the video or a button closes the viewer. */
  function onclick(event: MouseEvent) {
    if (!(event.target as Element).closest('img, video, p, button, figcaption')) dialog.close()
  }
</script>

<!-- The keyboard equivalent of a click outside the photo is Escape. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-label={fileName(photo.path)} {onclose} {onkeydown} {onclick}>
  <figure>
    <div class="stage">
      {#key photo.hash}
        {#if photo.is_video}
          <VideoPlayer video={photo} />
        {:else}
          <img
            class="preview"
            src={thumbnailUrl(photo)}
            alt=""
            style:width
            style:aspect-ratio="{photo.width} / {photo.height}"
          />
          <img
            class={{ waiting: ready !== photo.hash }}
            src={originalUrl(photo)}
            alt={fileName(photo.path)}
            style:width
            style:aspect-ratio="{photo.width} / {photo.height}"
            onload={() => (ready = photo.hash)}
            onerror={() => (failed = photo.hash)}
          />
        {/if}
      {/key}
    </div>
    <figcaption>
      <strong>{fileName(photo.path)}</strong>
      <span>
        {dateAndTime(photo.taken_at)}{photo.date_is_estimated ? ' (date du fichier)' : ''}
      </span>
      {#if folder}
        <span class="path">{folder}</span>
      {/if}
      {#if failed === photo.hash}
        <span class="warning" role="alert">
          Photo d'origine inaccessible : le disque est-il branché ? Seule la miniature est affichée.
        </span>
      {:else if photo.incomplete}
        <span class="warning">Image incomplète : la fin du fichier manque</span>
      {/if}
    </figcaption>
  </figure>

  <button class="previous" aria-label="Précédente" disabled={!onprevious} onclick={onprevious}>
    ‹
  </button>
  <button class="next" aria-label="Suivante" disabled={!onnext} onclick={onnext}>›</button>
  <!-- svelte-ignore a11y_autofocus -->
  <button class="close" aria-label="Fermer" autofocus onclick={() => dialog.close()}>×</button>
</dialog>

<style>
  dialog {
    box-sizing: border-box;
    width: 100vw;
    max-width: none;
    height: 100vh;
    max-height: none;
    margin: 0;
    padding: 0;
    border: none;
    background: rgb(8 9 11 / 0.94);
    color: var(--text);
  }

  figure {
    display: flex;
    flex-direction: column;
    height: 100%;
    margin: 0;
  }

  .stage {
    /* Makes 100cqw and 100cqh the size of this area. */
    container-type: size;
    display: grid;
    flex: 1;
    min-height: 0;
    margin: 12px 12px 0;
    place-items: center;
  }

  img {
    /* Both in the same cell: the original covers the thumbnail. */
    grid-area: 1 / 1;
    display: block;
  }

  .waiting {
    opacity: 0;
  }

  figcaption {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0 1.25rem;
    padding: 0.6rem 1rem;
    color: var(--muted);
    font-size: 0.88rem;
  }

  strong {
    color: var(--text);
    font-weight: 600;
  }

  .path {
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--warning);
  }

  button {
    position: absolute;
    width: 3rem;
    height: 3rem;
    padding: 0;
    border-color: transparent;
    border-radius: 50%;
    background: rgb(22 24 28 / 0.65);
    font-size: 1.9rem;
    line-height: 1;
  }

  button:disabled {
    visibility: hidden;
  }

  .previous,
  .next {
    top: calc(50% - 1.5rem);
  }

  .previous {
    left: 12px;
  }

  .next {
    right: 12px;
  }

  .close {
    top: 12px;
    right: 12px;
  }
</style>
