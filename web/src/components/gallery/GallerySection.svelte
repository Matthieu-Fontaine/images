<!-- One group of the gallery: its title, and the rows of photos on screen. -->
<script lang="ts">
  import type { Photo } from '../../lib/api'
  import { GAP, TITLE_HEIGHT, visibleRows, type Section } from '../../lib/layout'
  import { contents } from '../../lib/text'
  import Mark from './Mark.svelte'
  import PhotoTile from './PhotoTile.svelte'

  interface Props {
    title: string
    section: Section
    /** Part of the gallery to draw. */
    top: number
    bottom: number
    /** Undefined until loaded: grey tiles hold the place. */
    photos: Photo[] | undefined
    /** Undefined when the user is not selecting. */
    selected?: ReadonlySet<number> | undefined
    onpick: (photo: Photo, event: MouseEvent) => void
    /** Selects the whole group, or none of it; undefined if not offered. */
    onall?: (() => void) | undefined
  }
  let { title, section, top, bottom, photos, selected, onpick, onall }: Props = $props()

  const rows = $derived(
    visibleRows(section, top, bottom).map(({ start, top, height, widths }) => ({
      start,
      top,
      height,
      // Empty until the photos are loaded.
      tiles: widths.map((width, index) => ({ width, photo: photos?.[start + index] })),
    })),
  )
  const complete = $derived(
    photos !== undefined && photos.length > 0 && photos.every(({ id }) => selected?.has(id)),
  )
  const number = $derived(contents(section.group.count, section.group.videos))
</script>

<section
  style:top="{section.top}px"
  style:left="{section.left}px"
  style:width="{section.width}px"
  style:height="{section.height}px"
>
  <h2 style:height="{TITLE_HEIGHT}px" title="{title} : {number}">
    {#if selected && onall}
      <!-- Nothing to select until the photos are loaded. -->
      <button
        disabled={!photos}
        aria-pressed={complete}
        aria-label="Tout sélectionner : {title}"
        title={complete ? 'Tout désélectionner' : 'Tout sélectionner'}
        onclick={onall}
      >
        <Mark checked={complete} />
      </button>
    {/if}
    <span>{title}</span>
    <small>{number}</small>
  </h2>
  {#each rows as row (row.start)}
    <div class="row" style:top="{row.top}px" style:gap="{GAP}px">
      {#each row.tiles as { width, photo }, index (photo?.id ?? -index)}
        {#if photo}
          <PhotoTile
            {photo}
            {width}
            height={row.height}
            selected={selected?.has(photo.id)}
            onclick={(event) => onpick(photo, event)}
          />
        {:else}
          <div class="placeholder" style:width="{width}px" style:height="{row.height}px"></div>
        {/if}
      {/each}
    </div>
  {/each}
</section>

<style>
  section {
    position: absolute;
  }

  h2 {
    position: sticky;
    top: 0;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 0.6rem;
    box-sizing: border-box;
    margin: 0;
    overflow: hidden;
    background: var(--background);
    font-size: 1rem;
    font-weight: 600;
    white-space: nowrap;
  }

  button {
    flex: none;
    min-height: 0;
    padding: 0.25rem;
    border: none;
    border-radius: 50%;
    background: none;
  }

  small {
    overflow: hidden;
    color: var(--muted);
    font-size: 0.88rem;
    font-weight: 400;
    text-overflow: ellipsis;
  }

  .row {
    position: absolute;
    display: flex;
  }

  .placeholder {
    flex: none;
    border-radius: 6px;
    background: var(--surface);
  }
</style>
