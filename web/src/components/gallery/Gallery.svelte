<!-- Groups of photos, such as weeks. Only what is on screen is drawn. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'

  import type { Group, Photo } from '../../lib/api'
  import {
    computeLayout,
    photoTop,
    sectionAt,
    visibleSections,
    type Layout,
  } from '../../lib/layout'
  import GallerySection from './GallerySection.svelte'
  import PhotoViewer from './PhotoViewer.svelte'

  interface Props {
    label: string
    groups: Group[]
    /** Changes when loaded photos may be out of date. */
    revision: number
    titleOf: (key: string) => string
    load: (key: string) => Promise<Photo[]>
    /** Shown above the photos, and scrolls with them. */
    header?: Snippet
    /** When given, a click selects a photo instead of opening it. */
    selected?: ReadonlySet<number> | undefined
    /** `extend`: with Shift, up to this photo. */
    onselect?: (photo: Photo, extend: boolean) => void
  }
  let { label, groups, revision, titleOf, load, header, selected, onselect }: Props = $props()

  interface LoadedGroup {
    photos: Photo[]
    /** What was expected when loading, to notice later changes. */
    count: number
    revision: number
  }

  /** Drawn beyond the edges of the screen, so that scrolling shows no gap. */
  const MARGIN = 600
  /** Groups merely crossed while scrolling fast are not loaded. */
  const LOADING_DELAY_MS = 60
  const MAX_LOADED_GROUPS = 200
  const SIDE_PADDING = 16

  let viewport: HTMLElement
  let width = $state(0)
  let height = $state(0)
  let headerHeight = $state(0)
  let scrollTop = $state(0)

  let error = $state('')
  let loaded = $state.raw(new Map<string, LoadedGroup>())
  const loading = new Map<string, Promise<Photo[]>>()

  const layout = $derived(computeLayout(groups, Math.max(0, width - 2 * SIDE_PADDING)))
  const top = $derived(scrollTop - headerHeight - MARGIN)
  const bottom = $derived(scrollTop - headerHeight + height + MARGIN)
  const visible = $derived(visibleSections(layout, top, bottom))

  $effect(() => {
    const wanted = visible.filter(({ group }) => {
      const known = loaded.get(group.key)
      return known === undefined || known.count !== group.count || known.revision !== revision
    })
    const timer = setTimeout(() => {
      // The error is displayed by loadGroup.
      for (const { group } of wanted) loadGroup(group).catch(() => {})
    }, LOADING_DELAY_MS)
    return () => clearTimeout(timer)
  })

  function loadGroup(group: Group): Promise<Photo[]> {
    const pending = loading.get(group.key)
    if (pending) return pending
    const request = requestGroup(group, revision).finally(() => loading.delete(group.key))
    loading.set(group.key, request)
    return request
  }

  async function requestGroup(group: Group, requested: number): Promise<Photo[]> {
    try {
      const photos = await load(group.key)
      const updated = new Map(loaded)
      // Deleted first, so that the map runs from the oldest to the latest load.
      updated.delete(group.key)
      updated.set(group.key, { photos, count: group.count, revision: requested })
      for (const key of updated.keys()) {
        if (updated.size <= MAX_LOADED_GROUPS) break
        updated.delete(key)
      }
      loaded = updated
      error = ''
      return photos
    } catch (failure) {
      error = (failure as Error).message
      throw failure
    }
  }

  // Keeps the same photos on screen when a scan adds others above them.
  let drawn: Layout | undefined
  $effect(() => {
    const previous = drawn
    drawn = layout
    const position = untrack(() => scrollTop - headerHeight)
    if (!previous || position <= 0) return
    const before = previous.sections[sectionAt(previous, position)]
    const after = layout.sections.find(({ group }) => group.key === before?.group.key)
    if (before && after && after.top !== before.top) {
      viewport.scrollTop += after.top - before.top
    }
  })

  let opened = $state.raw<{ key: string; photo: Photo } | null>(null)

  /** Position of the opened photo among those currently known. */
  const place = $derived.by(() => {
    if (!opened) return null
    const { key, photo } = opened
    const photos = loaded.get(key)?.photos ?? []
    return {
      group: groups.findIndex((group) => group.key === key),
      photos,
      index: photos.findIndex(({ id }) => id === photo.id),
    }
  })
  const hasPrevious = $derived(place !== null && (place.index > 0 || place.group > 0))
  const hasNext = $derived(
    place !== null &&
      (place.index < place.photos.length - 1 || place.group < groups.length - 1),
  )

  /** Goes to the next (1) or previous (-1) photo, across groups. */
  async function step(direction: 1 | -1) {
    if (!opened || !place) return
    const neighbour = place.photos[place.index + direction]
    if (neighbour) {
      opened = { key: opened.key, photo: neighbour }
      return
    }
    const group = groups[place.group + direction]
    if (!group) return
    const from = opened
    try {
      const photos = loaded.get(group.key)?.photos ?? (await loadGroup(group))
      const photo = direction === 1 ? photos[0] : photos.at(-1)
      // Closed, or moved again, while loading.
      if (photo && opened === from) opened = { key: group.key, photo }
    } catch {
      // Displayed by loadGroup; stay on the current photo.
    }
  }

  /** Closes the viewer, with the last photo seen visible in the gallery. */
  function close() {
    const section = place && layout.sections[place.group]
    if (place && section && place.index >= 0) {
      const y = headerHeight + photoTop(layout, section, place.index)
      const hidden = y < viewport.scrollTop || y + layout.tile > viewport.scrollTop + height
      if (hidden) viewport.scrollTop = y - (height - layout.tile) / 2
    }
    opened = null
  }
</script>

<!-- tabindex: lets the keyboard scroll the gallery. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="viewport"
  role="region"
  aria-label={label}
  tabindex="0"
  bind:this={viewport}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={(event) => (scrollTop = event.currentTarget.scrollTop)}
>
  <div class="header" bind:clientHeight={headerHeight}>
    {#if error}
      <p role="alert">{error}</p>
    {/if}
    {@render header?.()}
  </div>

  <div class="gallery" style:height="{layout.height}px">
    {#each visible as section (section.group.key)}
      <GallerySection
        title={titleOf(section.group.key)}
        {layout}
        {section}
        {top}
        {bottom}
        photos={loaded.get(section.group.key)?.photos}
        {selected}
        onpick={(photo, event) => {
          if (selected) onselect?.(photo, event.shiftKey)
          else opened = { key: section.group.key, photo }
        }}
      />
    {/each}
  </div>
</div>

{#if opened && place}
  <PhotoViewer
    photo={opened.photo}
    nearby={[place.photos[place.index + 1], place.photos[place.index - 1]]}
    onprevious={hasPrevious ? () => step(-1) : undefined}
    onnext={hasNext ? () => step(1) : undefined}
    onclose={close}
  />
{/if}

<style>
  .viewport {
    height: 100%;
    overflow-y: scroll;
    outline: none;
  }

  .header {
    /* Includes the margins of its content in its height. */
    display: flow-root;
    padding: 0 16px;
  }

  .gallery {
    position: relative;
    margin: 0 16px;
  }

  p {
    margin: 1rem 0 0;
    color: var(--danger);
    text-align: center;
  }
</style>
