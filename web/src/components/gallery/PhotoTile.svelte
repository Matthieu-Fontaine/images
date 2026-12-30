<!-- A thumbnail with the shape of the photo, which opens the photo or the video, or selects it. -->
<script lang="ts">
  import { thumbnailUrl, type Photo } from '../../lib/api'
  import { frameInTile } from '../../lib/faces'
  import { dateAndTime, duration, fileName } from '../../lib/text'
  import Mark from './Mark.svelte'

  interface Props {
    photo: Photo
    /** In pixels. */
    width: number
    height: number
    /** Undefined when the user is not selecting. */
    selected?: boolean | undefined
    onclick: (event: MouseEvent) => void
  }
  let { photo, width, height, selected, onclick }: Props = $props()

  let broken = $state(false)
  const name = $derived(fileName(photo.path))
  const frames = $derived(
    (photo.frames ?? []).map((frame) => frameInTile(frame, photo, width / height)),
  )
  const details = $derived(
    [
      photo.path,
      dateAndTime(photo.taken_at) + (photo.date_is_estimated ? ' (date du fichier)' : ''),
      ...(photo.incomplete ? ['Image incomplète : la fin du fichier manque'] : []),
    ].join('\n'),
  )
</script>

<button
  class={['tile', { selected }]}
  style:width="{width}px"
  style:height="{height}px"
  title={details}
  aria-pressed={selected}
  {onclick}
>
  {#if !photo.has_thumbnail}
    <span class="video">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
      {name}
    </span>
  {:else if broken}
    <span class="broken">Miniature absente<br />{name}</span>
  {:else}
    <img
      src={thumbnailUrl(photo)}
      alt={name}
      decoding="async"
      draggable="false"
      onerror={() => (broken = true)}
    />
  {/if}
  {#each frames as frame}
    <span
      class="frame"
      style:left="{frame.left}%"
      style:top="{frame.top}%"
      style:width="{frame.width}%"
      style:height="{frame.height}%"
    ></span>
  {/each}
  {#if photo.incomplete}
    <span class="badge">Incomplète</span>
  {/if}
  {#if photo.is_video && photo.has_thumbnail}
    <span class="duration">▶ {photo.duration_ms === null ? '' : duration(photo.duration_ms)}</span>
  {/if}
  {#if selected !== undefined}
    <span class="mark"><Mark checked={selected} /></span>
  {/if}
</button>

<style>
  .tile {
    position: relative;
    display: block;
    flex: none;
    min-height: 0;
    padding: 0;
    overflow: hidden;
    border: none;
    border-radius: 6px;
    background: var(--surface);
  }

  .tile:focus-visible {
    /* Inside, where the neighbouring tiles do not hide it. */
    outline-offset: -3px;
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: filter 0.15s;
  }

  .tile:hover img {
    filter: brightness(1.12);
  }

  .selected img {
    opacity: 0.6;
  }

  .selected::after {
    position: absolute;
    inset: 0;
    border: 3px solid var(--accent);
    border-radius: 6px;
    content: '';
  }

  .mark {
    position: absolute;
    top: 8px;
    left: 8px;
    /* Above the frame of a selected photo. */
    z-index: 1;
  }

  /* Says who is meant, without hiding the photo the rest of the time. */
  .frame {
    position: absolute;
    box-sizing: border-box;
    border: 2px solid var(--accent);
    border-radius: 4px;
    opacity: 0;
    transition: opacity 0.15s;
    pointer-events: none;
  }

  .tile:hover .frame,
  .tile:focus-visible .frame {
    opacity: 1;
  }

  .broken {
    display: block;
    padding: 0.75rem;
    color: var(--muted);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }

  .video {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    box-sizing: border-box;
    height: 100%;
    padding: 0.75rem;
    color: var(--muted);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }

  .video svg {
    flex: none;
    width: 2.6rem;
    fill: currentColor;
  }

  .duration {
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--veil);
    color: white;
    font-size: 0.8rem;
    font-weight: 600;
  }

  .badge {
    position: absolute;
    left: 6px;
    bottom: 6px;
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--warning);
    color: #201400;
    font-size: 0.72rem;
    font-weight: 600;
  }
</style>
