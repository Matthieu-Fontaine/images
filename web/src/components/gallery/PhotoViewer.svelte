<!-- One photo or video, as large as the window allows. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { originalUrl, thumbnailUrl, type Area, type Photo } from '../../lib/api'
  import { getArranging } from '../../lib/arranging'
  import { getNavigation } from '../../lib/navigation'
  import { preferences } from '../../lib/preferences.svelte'
  import { fileName, folderOf } from '../../lib/text'
  import Icon from '../layout/Icon.svelte'
  import MoveControls from '../moves/MoveControls.svelte'
  import PhotoDetails from './PhotoDetails.svelte'
  import VideoPlayer from './VideoPlayer.svelte'

  interface Props {
    photo: Photo
    /** Loaded in advance, so that the next one appears at once. */
    nearby: (Photo | undefined)[]
    /** Absent at either end of the gallery. */
    onprevious: (() => void) | undefined
    onnext: (() => void) | undefined
    /** Photos around this one, itself included. Without any, no strip. */
    strip?: Photo[]
    onpick?: (photo: Photo) => void
    onclose: () => void
  }
  let { photo, nearby, onprevious, onnext, strip = [], onpick, onclose }: Props = $props()

  const navigation = getNavigation()
  const arranging = getArranging()

  let dialog: HTMLDialogElement
  let controls: MoveControls
  /** Hash of the photo whose original has been received, or could not be. */
  let ready = $state('')
  let failed = $state('')

  /** Faces of the person pointed at beside the photo. */
  let pointed = $state.raw<Area[]>([])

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

  /** Going to another photo ends what was said of the previous one. The gallery
      also changes the photo by itself, when it leaves the folder: that does not. */
  function go(way: (() => void) | undefined) {
    if (!way) return
    arranging.latest = null
    way()
  }

  /** The dialogs that move a photo are inside this one, and so are their events. */
  const isElsewhere = (event: Event) => (event.target as Element).closest('dialog') !== dialog

  function onkeydown(event: KeyboardEvent) {
    if (isElsewhere(event)) return
    // Once the user has clicked the player, the arrows move inside the video.
    if (event.target instanceof HTMLVideoElement) return
    if (event.key === 'ArrowLeft') go(onprevious)
    else if (event.key === 'ArrowRight') go(onnext)
    else return
    event.preventDefault()
  }

  /** A click anywhere but on the photo, the video or a button closes the viewer. */
  function onclick(event: MouseEvent) {
    if (isElsewhere(event)) return
    const target = event.target as Element
    if (!target.closest('img, video, p, button, aside, .strip, .bar')) dialog.close()
  }
</script>

<!-- The keyboard equivalent of a click outside the photo is Escape. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} aria-label={fileName(photo.path)} {onclose} {onkeydown} {onclick}>
  <div class="screen">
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
          <div class="faces" style:width style:aspect-ratio="{photo.width} / {photo.height}">
            {#each pointed as { left, top, width, height }}
              <span
                style:left="{left * 100}%"
                style:top="{top * 100}%"
                style:width="{width * 100}%"
                style:height="{height * 100}%"
              ></span>
            {/each}
          </div>
        {/if}
      {/key}
    </div>

    <button class="round previous" aria-label="Précédente" disabled={!onprevious} onclick={() => go(onprevious)}>
      <Icon name="left" size={24} />
    </button>
    <button class="round next" aria-label="Suivante" disabled={!onnext} onclick={() => go(onnext)}>
      <Icon name="right" size={24} />
    </button>
    <!-- svelte-ignore a11y_autofocus -->
    <button class="round close" aria-label="Fermer" autofocus onclick={() => dialog.close()}>
      <Icon name="close" size={22} />
    </button>
    <button
      class="round info"
      aria-label="Informations"
      title="Informations"
      aria-pressed={preferences.details}
      onclick={() => (preferences.details = !preferences.details)}
    >
      <Icon name="info" size={22} />
    </button>
    <MoveControls
      bind:this={controls}
      onopenfolder={(path) => {
        dialog.close()
        navigation.openFolder(path)
      }}
    />
  </div>

  {#if strip.length > 0}
    <div class="strip">
      {#each strip as other (other.id)}
        <button
          aria-label={fileName(other.path)}
          aria-current={other.id === photo.id ? 'true' : undefined}
          onclick={() => go(() => onpick?.(other))}
        >
          {#if other.has_thumbnail}
            <img src={thumbnailUrl(other)} alt="" decoding="async" draggable="false" />
          {:else}
            <span>Vidéo</span>
          {/if}
        </button>
      {/each}
    </div>
  {/if}

  {#if preferences.details}
    <div class="details">
      <PhotoDetails
        {photo}
        failed={failed === photo.hash}
        bind:pointed
        onmove={() => controls.moveOne(photo.id, folderOf(photo.path))}
        onleave={() => dialog.close()}
      />
    </div>
  {/if}
</dialog>

<style>
  /* Not on the closed dialog, which must stay hidden. */
  dialog[open] {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-rows: minmax(0, 1fr) auto;
  }

  dialog {
    box-sizing: border-box;
    width: 100vw;
    max-width: none;
    height: 100vh;
    max-height: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
    border: none;
    background: #0a0b0c;
    color: var(--text);
  }

  .screen {
    position: relative;
    min-height: 0;
  }

  .stage {
    /* Makes 100cqw and 100cqh the size of this area. */
    container-type: size;
    display: grid;
    position: absolute;
    inset: 12px;
    place-items: center;
  }

  .stage img {
    /* Both in the same cell: the original covers the thumbnail. */
    grid-area: 1 / 1;
    display: block;
    border-radius: 6px;
  }

  .stage .waiting {
    opacity: 0;
  }

  /* As large as the photo, over it. Clicks go through. */
  .faces {
    position: relative;
    grid-area: 1 / 1;
    pointer-events: none;
  }

  .faces span {
    position: absolute;
    border: 3px solid var(--accent);
    border-radius: 8px;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.5);
  }

  .details {
    display: flex;
    grid-row: 1 / 3;
    grid-column: 2;
    min-height: 0;
  }

  .round {
    position: absolute;
    width: 3rem;
    height: 3rem;
    padding: 0;
    border-radius: 50%;
    background: var(--veil);
    color: white;
  }

  .round:disabled {
    visibility: hidden;
  }

  .previous,
  .next {
    top: calc(50% - 1.5rem);
  }

  .previous {
    left: 16px;
  }

  .next {
    right: 16px;
  }

  .close {
    top: 16px;
    left: 16px;
  }

  .info {
    top: 16px;
    right: 16px;
  }

  .info[aria-pressed='true'] {
    background: var(--text);
    color: var(--background);
  }

  .strip {
    display: flex;
    grid-row: 2;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 5.5rem;
    overflow: hidden;
  }

  .strip button {
    flex: none;
    width: 3.75rem;
    height: 3.75rem;
    min-height: 0;
    padding: 0;
    overflow: hidden;
    border: none;
    border-radius: 6px;
    opacity: 0.65;
  }

  .strip button:hover {
    opacity: 1;
  }

  .strip button[aria-current] {
    width: 4.5rem;
    height: 4.5rem;
    margin: 0 4px;
    outline: 3px solid var(--accent);
    outline-offset: 2px;
    opacity: 1;
  }

  .strip img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .strip span {
    color: var(--muted);
    font-size: 0.8rem;
  }

  /* The photo comes first: what is known of it goes underneath. */
  @media (max-width: 900px) {
    dialog[open] {
      grid-template-rows: minmax(0, 1fr) auto auto;
    }

    .details {
      grid-row: 3;
      grid-column: 1;
      max-height: 35vh;
    }

    .details > :global(aside) {
      width: 100%;
    }
  }
</style>
