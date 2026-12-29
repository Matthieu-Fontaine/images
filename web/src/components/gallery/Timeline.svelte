<!-- Photos and videos week by week, most recent first. -->
<script lang="ts">
  import { getPhotosOfWeek, getWeeks, type Photo, type Week } from '../../lib/api'
  import { isOfKind, weeksOf, type Kind } from '../../lib/kinds'
  import { getNavigation } from '../../lib/navigation'
  import { monthOf } from '../../lib/rail'
  import { extended, toggled, toggledGroup } from '../../lib/selection'
  import { monthTitle, weekTitle } from '../../lib/text'
  import ViewHeader from '../layout/ViewHeader.svelte'
  import MoveControls from '../moves/MoveControls.svelte'
  import DateRail from './DateRail.svelte'
  import Gallery from './Gallery.svelte'
  import SizeSlider from './SizeSlider.svelte'

  interface Props {
    /** Changes while a scan adds photos or videos. */
    fileCount: number
    /** Changes when loaded photos may be out of date. */
    revision: number
    /** At the top of the screen; kept by the page when it shows another tab. */
    week: string | undefined
    /** Selected photos, of any week; undefined when the user is not selecting.
        Kept by the page too: a long selection must survive a look elsewhere. */
    selected: ReadonlySet<number> | undefined
    /** Name of the library's own folder. */
    rootName: string
    /** Nothing can move during a scan. */
    scanning: boolean
    /** Called when photos have changed place. */
    onchanged: () => void
  }
  let {
    fileCount,
    revision,
    week = $bindable(),
    selected = $bindable(),
    rootName,
    scanning,
    onchanged,
  }: Props = $props()

  const navigation = getNavigation()

  const KINDS: [Kind, string][] = [
    ['all', 'Tout'],
    ['photos', 'Photos'],
    ['videos', 'Vidéos'],
  ]
  const currentYear = new Date().getFullYear()

  let weeks = $state.raw<Week[] | null>(null)
  let kind = $state<Kind>('all')
  /** Where the user was before choosing a kind, whose weeks can be far away. */
  let weekBefore: string | undefined
  let gallery = $state<Gallery>()
  const shown = $derived(weeksOf(weeks ?? [], kind))
  /** The week may have left the list, after a move or with another kind. */
  const current = $derived(shown.find(({ key }) => week !== undefined && key <= week) ?? shown[0])
  const month = $derived(current && monthOf(current.key))
  let error = $state('')

  function choose(value: Kind) {
    if (value === kind) return
    if (kind === 'all') weekBefore = week
    else if (value === 'all') week = weekBefore
    kind = value
  }

  /** Last photo clicked, from which Shift+click extends, within its week: the
      photos between two weeks would be selected without having been seen. */
  let anchor: number | undefined

  function select({ id }: Photo, extend: boolean, group: Photo[]) {
    if (!selected) return
    const ids = group.map((photo) => photo.id)
    selected = extend ? extended(selected, ids, anchor, id) : toggled(selected, id)
    anchor = id
  }

  function selectGroup(group: Photo[]) {
    if (!selected) return
    selected = toggledGroup(selected, group.map(({ id }) => id))
  }

  function stopSelecting() {
    selected = undefined
    anchor = undefined
  }

  $effect(() => {
    // Read only so that this runs again when they change.
    void fileCount
    void revision
    // A slow answer must not replace a more recent one.
    let outdated = false
    getWeeks().then(
      (answer) => {
        if (outdated) return
        weeks = answer
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })
</script>

{#snippet header()}
  {#if error}
    <p class="message" role="alert">{error}</p>
  {:else if weeks?.length === 0}
    <p class="message">Aucune photo ni vidéo à afficher pour le moment.</p>
  {:else if weeks && shown.length === 0}
    <p class="message">
      {kind === 'videos' ? 'Aucune vidéo' : 'Aucune photo'} dans cette bibliothèque.
    </p>
  {/if}
{/snippet}

<div class="view">
  <ViewHeader title={month ? monthTitle(month) : 'Chronologie'}>
    <SizeSlider />
    <div class="kinds" role="group" aria-label="Afficher">
      {#each KINDS as [value, name] (value)}
        <button aria-pressed={kind === value} onclick={() => choose(value)}>{name}</button>
      {/each}
    </div>
    {#if shown.length > 0 && !selected}
      <button onclick={() => (selected = new Set())}>Sélectionner</button>
    {/if}
  </ViewHeader>
  <div class="content">
    <div class="gallery">
      <!-- A new gallery for each kind: loaded weeks do not have the same files. -->
      {#key kind}
        <Gallery
          bind:this={gallery}
          label="Chronologie"
          groups={shown}
          {revision}
          titleOf={(monday) => weekTitle(monday, currentYear)}
          load={async (monday) =>
            (await getPhotosOfWeek(monday)).filter((photo) => isOfKind(photo, kind))}
          {header}
          {selected}
          onselect={select}
          onselectgroup={selectGroup}
          start={current?.key}
          onposition={(key) => (week = key)}
        />
      {/key}
      <MoveControls
        selected={selected && [...selected]}
        {rootName}
        {scanning}
        onstop={stopSelecting}
        onopenfolder={navigation.openFolder}
        {onchanged}
      />
    </div>
    {#if month}
      <DateRail weeks={shown} current={month} onshow={(key) => gallery?.show(key)} />
    {/if}
  </div>
</div>

<style>
  .view {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .content {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .gallery {
    /* Holds the floating bar. */
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .kinds {
    display: flex;
    padding: 4px;
    border-radius: 12px;
    background: var(--surface);
  }

  .kinds button {
    min-height: 2.1rem;
    padding: 0 0.9rem;
    border-radius: 8px;
    background: none;
    color: var(--muted);
  }

  .kinds button[aria-pressed='true'] {
    background: var(--surface-strong);
    color: var(--text);
  }

  .message {
    margin: 3rem 0;
    color: var(--muted);
    text-align: center;
  }
</style>
