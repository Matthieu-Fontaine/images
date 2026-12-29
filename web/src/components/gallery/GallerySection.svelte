<!-- One group of the gallery: its title, and the rows of photos on screen. -->
<script lang="ts">
  import type { Photo } from '../../lib/api'
  import { GAP, TITLE_HEIGHT, visibleRows, type Layout, type Section } from '../../lib/layout'
  import { contents } from '../../lib/text'
  import PhotoTile from './PhotoTile.svelte'

  interface Props {
    title: string
    layout: Layout
    section: Section
    /** Part of the gallery to draw. */
    top: number
    bottom: number
    /** Undefined until loaded: grey tiles hold the place. */
    photos: Photo[] | undefined
    /** Undefined when the user is not selecting. */
    selected?: ReadonlySet<number> | undefined
    onpick: (photo: Photo, event: MouseEvent) => void
  }
  let { title, layout, section, top, bottom, photos, selected, onpick }: Props = $props()

  const rows = $derived(visibleRows(layout, section, top, bottom))
</script>

<section style:top="{section.top}px" style:height="{section.height}px">
  <h2 style:height="{TITLE_HEIGHT}px">
    {title}
    <small>{contents(section.group.count, section.group.videos)}</small>
  </h2>
  <div
    class="rows"
    style:top="{rows.top}px"
    style:gap="{GAP}px"
    style:grid-template-columns="repeat({layout.columns}, {layout.tile}px)"
    style:grid-auto-rows="{layout.tile}px"
  >
    {#if photos}
      {#each photos.slice(rows.start, rows.end) as photo (photo.id)}
        <PhotoTile
          {photo}
          selected={selected?.has(photo.id)}
          onclick={(event) => onpick(photo, event)}
        />
      {/each}
    {:else}
      {#each { length: rows.end - rows.start }}
        <div class="placeholder"></div>
      {/each}
    {/if}
  </div>
</section>

<style>
  section {
    position: absolute;
    left: 0;
    right: 0;
  }

  h2 {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 0.75rem;
    box-sizing: border-box;
    margin: 0;
    background: var(--background);
    font-size: 1.05rem;
    font-weight: 600;
  }

  small {
    color: var(--muted);
    font-size: 0.85rem;
    font-weight: 400;
  }

  .rows {
    position: absolute;
    display: grid;
  }

  .placeholder {
    border-radius: 4px;
    background: var(--surface);
  }
</style>
