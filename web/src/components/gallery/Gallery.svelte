<!-- Groups of photos, such as weeks. Only what is on screen is drawn. -->
<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte'

  import type { Photo } from '../../lib/api'
  import {
    computeLayout,
    placeOf,
    ROW_HEIGHTS,
    sectionAt,
    shapeOf,
    visibleSections,
    type Layout,
    type Section,
    type ShapedGroup,
  } from '../../lib/layout'
  import { preferences } from '../../lib/preferences.svelte'
  import GallerySection from './GallerySection.svelte'
  import PhotoViewer from './PhotoViewer.svelte'

  interface Props {
    label: string
    /** Without their shapes, photos take their place once loaded: only right for
        a group that has nothing below. */
    groups: ShapedGroup[]
    /** Changes when loaded photos may be out of date. */
    revision: number
    titleOf: (key: string) => string
    load: (key: string) => Promise<Photo[]>
    /** Shown above the photos, and scrolls with them. */
    header?: Snippet
    /** When given, a click selects a photo instead of opening it. */
    selected?: ReadonlySet<number> | undefined
    /** `extend`: with Shift, up to this photo. `group`: photos of its group. */
    onselect?: (photo: Photo, extend: boolean, group: Photo[]) => void
    /** When given, the title of a group selects all its photos. */
    onselectgroup?: (group: Photo[]) => void
    /** Group shown first, instead of the top. */
    start?: string | undefined
    /** Called with the group at the top of the screen. */
    onposition?: (key: string) => void
  }
  let {
    label,
    groups,
    revision,
    titleOf,
    load,
    header,
    selected,
    onselect,
    onselectgroup,
    start,
    onposition,
  }: Props = $props()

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
  const SIDE_PADDING = 24
  /** Thumbnails on each side of the opened photo. */
  const STRIP = 9

  let viewport: HTMLElement | undefined
  let width = $state(0)
  let height = $state(0)
  let headerHeight = $state(0)
  let scrollTop = $state(0)

  let error = $state('')
  let loaded = $state.raw(new Map<string, LoadedGroup>())
  const loading = new Map<string, Promise<Photo[]>>()

  /** Shown by the viewer. */
  let opened = $state.raw<{ key: string; photo: Photo } | null>(null)

  const shaped = $derived(
    groups.every(({ shapes }) => shapes)
      ? groups
      : groups.map((group) => {
          const photos = loaded.get(group.key)?.photos
          return photos ? { ...group, shapes: photos.map(shapeOf) } : group
        }),
  )
  const layout = $derived(
    computeLayout(shaped, Math.max(0, width - 2 * SIDE_PADDING), ROW_HEIGHTS[preferences.size]!),
  )
  const top = $derived(scrollTop - headerHeight - MARGIN)
  const bottom = $derived(scrollTop - headerHeight + height + MARGIN)
  const visible = $derived(visibleSections(layout, top, bottom))
  /** Group at the top of the screen. The margin ignores the space that ends the
      previous one. */
  const position = $derived(
    layout.sections[sectionAt(layout, scrollTop - headerHeight + 24)]?.group.key,
  )

  /** The first group has been reached: positions before that mean nothing. */
  let started = $state(false)

  $effect(() => {
    if (started && position !== undefined) onposition?.(position)
  })

  /** Brings a group to the top of the screen. */
  export function show(key: string) {
    const section = layout.sections.find(({ group }) => group.key === key)
    if (section && viewport) viewport.scrollTop = headerHeight + section.top
  }

  // Once, when the size of the window and the groups are known.
  $effect(() => {
    if (started || width === 0 || groups.length === 0) return
    const first = untrack(() => start)
    // The page receives the height of the gallery just before.
    void tick().then(() => {
      if (first !== undefined) show(first)
      scrollTop = viewport?.scrollTop ?? 0
      started = true
    })
  })

  $effect(() => {
    const shown = visible.map(({ group }) => group)
    // The viewer may have gone far from what is on screen behind it.
    const watched = groups.find(({ key }) => key === opened?.key)
    if (watched && !shown.some(({ key }) => key === watched.key)) shown.push(watched)
    const wanted = shown.filter((group) => {
      const known = loaded.get(group.key)
      return known === undefined || known.count !== group.count || known.revision !== revision
    })
    const timer = setTimeout(() => {
      // The error is displayed by loadGroup.
      for (const group of wanted) loadGroup(group).catch(() => {})
    }, LOADING_DELAY_MS)
    return () => clearTimeout(timer)
  })

  function loadGroup(group: ShapedGroup): Promise<Photo[]> {
    const pending = loading.get(group.key)
    if (pending) return pending
    const request = requestGroup(group, revision).finally(() => loading.delete(group.key))
    loading.set(group.key, request)
    return request
  }

  async function requestGroup(group: ShapedGroup, requested: number): Promise<Photo[]> {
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
    if (viewport && before && after && after.top !== before.top) {
      viewport.scrollTop += after.top - before.top
    }
  })

  const photosOf = ({ group }: Section) => loaded.get(group.key)?.photos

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

  let lastIndex = 0
  // A photo that has left its group, once moved, gives way to the one that took
  // its place, so that a folder can be sorted without leaving the viewer.
  $effect(() => {
    if (!opened || !place) return
    if (place.index >= 0) {
      lastIndex = place.index
      return
    }
    const group = loaded.get(opened.key)
    if (!group) return
    const photo = group.photos[Math.min(lastIndex, group.photos.length - 1)]
    opened = photo ? { key: opened.key, photo } : null
  })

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
    const key = opened?.key
    // Closed by going to another screen, which has already replaced this one.
    if (!viewport) return
    const section = layout.sections.find(({ group }) => group.key === key)
    if (place && section && place.index >= 0) {
      const photo = placeOf(section, place.index)
      const y = headerHeight + photo.top
      const hidden = y < viewport.scrollTop || y + photo.height > viewport.scrollTop + height
      if (hidden) viewport.scrollTop = y - (height - photo.height) / 2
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
        {section}
        {top}
        {bottom}
        photos={photosOf(section)}
        {selected}
        onpick={(photo, event) => {
          if (selected) onselect?.(photo, event.shiftKey, photosOf(section) ?? [])
          else opened = { key: section.group.key, photo }
        }}
        onall={onselectgroup && (() => onselectgroup(photosOf(section) ?? []))}
      />
    {/each}
  </div>
</div>

{#if opened && place}
  <PhotoViewer
    photo={place.photos[place.index] ?? opened.photo}
    nearby={[place.photos[place.index + 1], place.photos[place.index - 1]]}
    onprevious={hasPrevious ? () => step(-1) : undefined}
    onnext={hasNext ? () => step(1) : undefined}
    strip={place.photos.slice(Math.max(0, place.index - STRIP), place.index + STRIP + 1)}
    onpick={(photo) => opened && (opened = { key: opened.key, photo })}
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
    padding: 0 24px;
  }

  .gallery {
    position: relative;
    /* Below, room for a bar that floats over the last photos. */
    margin: 0 24px 5rem;
  }

  p {
    margin: 1rem 0 0;
    color: var(--danger);
    text-align: center;
  }
</style>
