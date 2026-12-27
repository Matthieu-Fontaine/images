<!-- Photos week by week, most recent first. Only what is on screen is drawn. -->
<script lang="ts">
  import { tick } from 'svelte'

  import { getPhotosOfWeek, getWeeks, type Group, type Photo } from '../lib/api'
  import { computeLayout, sectionAt, visibleSections } from '../lib/layout'
  import WeekSection from './WeekSection.svelte'

  interface Props {
    /** Changes while a scan adds photos. */
    photoCount: number
    /** Changes when loaded photos may be out of date. */
    revision: number
  }
  let { photoCount, revision }: Props = $props()

  interface LoadedWeek {
    photos: Photo[]
    /** What was expected when loading, to notice later changes. */
    count: number
    revision: number
  }

  /** Drawn beyond the edges of the screen, so that scrolling shows no gap. */
  const MARGIN = 600
  /** Weeks merely crossed while scrolling fast are not loaded. */
  const LOADING_DELAY_MS = 60
  const MAX_LOADED_WEEKS = 200
  const SIDE_PADDING = 16

  let viewport: HTMLElement
  let width = $state(0)
  let height = $state(0)
  let scrollTop = $state(0)

  let weeks = $state.raw<Group[] | null>(null)
  let error = $state('')
  let loaded = $state.raw(new Map<string, LoadedWeek>())
  const loading = new Set<string>()

  const layout = $derived(computeLayout(weeks ?? [], Math.max(0, width - 2 * SIDE_PADDING)))
  const top = $derived(scrollTop - MARGIN)
  const bottom = $derived(scrollTop + height + MARGIN)
  const visible = $derived(visibleSections(layout, top, bottom))

  $effect(() => {
    // Read only so that this runs again when they change.
    void photoCount
    void revision
    void refreshWeeks()
  })

  $effect(() => {
    const wanted = visible.filter(({ group }) => {
      const week = loaded.get(group.key)
      return week === undefined || week.count !== group.count || week.revision !== revision
    })
    const timer = setTimeout(() => {
      for (const { group } of wanted) void loadWeek(group)
    }, LOADING_DELAY_MS)
    return () => clearTimeout(timer)
  })

  let latestRequest = 0

  async function refreshWeeks() {
    const request = ++latestRequest
    try {
      const updated = await getWeeks()
      // A slow answer must not replace a more recent one.
      if (request !== latestRequest) return
      error = ''
      await replaceWeeks(updated)
    } catch (failure) {
      if (request === latestRequest) error = (failure as Error).message
    }
  }

  /** Keeps the same photos on screen when a scan adds others above them. */
  async function replaceWeeks(updated: Group[]) {
    const before = layout.sections[sectionAt(layout, viewport.scrollTop)]
    const offset = before ? viewport.scrollTop - before.top : 0
    weeks = updated
    await tick()
    if (!before || viewport.scrollTop === 0) return
    const after = layout.sections.find(({ group }) => group.key === before.group.key)
    if (after && after.top !== before.top) viewport.scrollTop = after.top + offset
  }

  async function loadWeek(group: Group) {
    if (loading.has(group.key)) return
    loading.add(group.key)
    const requested = revision
    try {
      const photos = await getPhotosOfWeek(group.key)
      const updated = new Map(loaded)
      // Deleted first, so that the map runs from the oldest to the latest load.
      updated.delete(group.key)
      updated.set(group.key, { photos, count: group.count, revision: requested })
      for (const key of updated.keys()) {
        if (updated.size <= MAX_LOADED_WEEKS) break
        updated.delete(key)
      }
      loaded = updated
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      loading.delete(group.key)
    }
  }
</script>

<!-- tabindex: lets the keyboard scroll the gallery. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
  class="viewport"
  role="region"
  aria-label="Chronologie"
  tabindex="0"
  bind:this={viewport}
  bind:clientWidth={width}
  bind:clientHeight={height}
  onscroll={() => (scrollTop = viewport.scrollTop)}
>
  {#if error}
    <p class="message error">{error}</p>
  {/if}
  {#if weeks?.length === 0}
    <p class="message">Aucune photo à afficher pour le moment.</p>
  {/if}

  <div class="gallery" style:height="{layout.height}px">
    {#each visible as section (section.group.key)}
      <WeekSection
        {layout}
        {section}
        {top}
        {bottom}
        photos={loaded.get(section.group.key)?.photos}
      />
    {/each}
  </div>
</div>

<style>
  .viewport {
    height: 100%;
    overflow-y: scroll;
    outline: none;
  }

  .gallery {
    position: relative;
    margin: 0 16px;
  }

  .message {
    margin: 3rem 1rem;
    color: var(--muted);
    text-align: center;
  }

  .error {
    color: var(--danger);
  }
</style>
