<!-- A square thumbnail, which opens the photo or the video, or selects it. -->
<script lang="ts">
  import { thumbnailUrl, type Photo } from '../../lib/api'
  import { dateAndTime, duration, fileName } from '../../lib/text'

  interface Props {
    photo: Photo
    /** Undefined when the user is not selecting. */
    selected?: boolean | undefined
    onclick: (event: MouseEvent) => void
  }
  let { photo, selected, onclick }: Props = $props()

  let broken = $state(false)
  const name = $derived(fileName(photo.path))
  const details = $derived(
    [
      photo.path,
      dateAndTime(photo.taken_at) + (photo.date_is_estimated ? ' (date du fichier)' : ''),
      ...(photo.incomplete ? ['Image incomplète : la fin du fichier manque'] : []),
    ].join('\n'),
  )
</script>

<button class={['tile', { selected }]} title={details} aria-pressed={selected} {onclick}>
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
  {#if photo.incomplete}
    <span class="badge">Incomplète</span>
  {/if}
  {#if photo.is_video && photo.has_thumbnail}
    <span class="duration">▶ {photo.duration_ms === null ? '' : duration(photo.duration_ms)}</span>
  {/if}
  {#if selected !== undefined}
    <span class="mark" aria-hidden="true">{selected ? '✓' : ''}</span>
  {/if}
</button>

<style>
  .tile {
    position: relative;
    overflow: hidden;
    padding: 0;
    border: none;
    border-radius: 4px;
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
    border-radius: 4px;
    content: '';
  }

  .mark {
    position: absolute;
    top: 6px;
    right: 6px;
    box-sizing: border-box;
    width: 1.5rem;
    height: 1.5rem;
    border: 2px solid white;
    border-radius: 50%;
    background: rgb(8 9 11 / 0.45);
    line-height: 1.25rem;
    font-weight: 700;
  }

  .selected .mark {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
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

  svg {
    width: 2.6rem;
    flex-shrink: 0;
    fill: currentColor;
  }

  .duration {
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 2px 7px;
    border-radius: 4px;
    background: rgb(8 9 11 / 0.7);
    color: white;
    font-size: 0.75rem;
  }

  .badge {
    position: absolute;
    left: 6px;
    bottom: 6px;
    padding: 2px 7px;
    border-radius: 4px;
    background: var(--warning);
    color: #201400;
    font-size: 0.72rem;
    font-weight: 600;
  }
</style>
