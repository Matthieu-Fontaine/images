<!-- Photos of one group, week by week, with a frame around the person. Those that
     show someone else can be taken out. -->
<script lang="ts">
  import { getPhotosOfGroup, type FaceGroup, type Photo } from '../../lib/api'
  import { weeksOfPhotos } from '../../lib/faces'
  import { extended, toggled, toggledGroup } from '../../lib/selection'
  import { count, quoted, weekTitle } from '../../lib/text'
  import Gallery from '../gallery/Gallery.svelte'
  import SizeSlider from '../gallery/SizeSlider.svelte'
  import FloatingBar from '../layout/FloatingBar.svelte'
  import Icon from '../layout/Icon.svelte'
  import Face from './Face.svelte'
  import NameField from './NameField.svelte'
  import WhoIsIt from './WhoIsIt.svelte'

  interface Props {
    group: FaceGroup
    /** Changes when the photos may be out of date. */
    version: number
    editing: boolean
    onedit: () => void
    onname: (name: string) => void
    oncancel: () => void
    onback: () => void
    /** Names of the other people. */
    people: string[]
    /** These photos show someone else, whose name may be known. */
    ontakeout: (photos: Photo[], name: string | null) => Promise<void>
  }
  let { group, version, onback, people, ontakeout, ...field }: Props = $props()

  const currentYear = new Date().getFullYear()

  /** Together: the gallery loads its photos again when the version changes. */
  let loaded = $state.raw<{ photos: Photo[]; version: number } | null>(null)
  let error = $state('')
  const number = $derived(group.number)
  const weeks = $derived(weeksOfPhotos(loaded?.photos ?? []))

  $effect(() => {
    const requested = version
    // A slow answer must not replace a more recent one.
    let outdated = false
    getPhotosOfGroup(number).then(
      (photos) => {
        if (outdated) return
        loaded = { photos, version: requested }
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })

  /** Undefined when the user is not selecting. */
  let selected = $state.raw<ReadonlySet<number>>()
  /** Last photo clicked, from which Shift+click extends, within its week. */
  let anchor: number | undefined
  /** The user is telling who is on the selected photos. */
  let asking = $state(false)
  let sending = $state(false)

  const chosen = $derived(loaded?.photos.filter(({ id }) => selected?.has(id)) ?? [])

  function select({ id }: Photo, extend: boolean, week: Photo[]) {
    if (!selected) return
    const ids = week.map((photo) => photo.id)
    selected = extend ? extended(selected, ids, anchor, id) : toggled(selected, id)
    anchor = id
  }

  function stopSelecting() {
    selected = undefined
    anchor = undefined
    asking = false
  }

  /** An error is left to the caller. */
  async function give(name: string | null) {
    await ontakeout(chosen, name)
    stopSelecting()
  }

  async function remove() {
    sending = true
    error = ''
    try {
      await give(null)
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      sending = false
    }
  }

  function onkeydown(event: KeyboardEvent) {
    // An open dialog uses Escape for itself.
    if (event.key === 'Escape' && selected && !asking) stopSelecting()
  }
</script>

<svelte:window {onkeydown} />

<header>
  <div class="title">
    <button class="back" onclick={onback}><Icon name="left" size={18} />Visages</button>
    <div class="who">
      <Face portrait={group.portrait} />
      <div>
        <h1><NameField name={group.name} {...field} /></h1>
        <p>{count(group.photos, 'photo')}</p>
      </div>
    </div>
  </div>
  <SizeSlider />
  {#if loaded?.photos.length && !selected}
    <button onclick={() => (selected = new Set())}>Sélectionner</button>
  {/if}
</header>

{#snippet problem()}
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
{/snippet}

<div class="photos">
  <Gallery
    label="Photos de {group.name ?? 'ce groupe'}"
    groups={weeks}
    revision={loaded?.version ?? 0}
    titleOf={(monday) => weekTitle(monday, currentYear)}
    load={async (monday) => weeks.find(({ key }) => key === monday)?.photos ?? []}
    header={problem}
    {selected}
    onselect={select}
    onselectgroup={(week) => {
      if (selected) selected = toggledGroup(selected, week.map(({ id }) => id))
    }}
  />
  {#if selected}
    <FloatingBar>
      <span role="status">
        {chosen.length === 0
          ? `Cliquez sur les photos où ce n'est pas ${group.name === null ? 'la même personne' : quoted(group.name)}`
          : count(chosen.length, 'photo sélectionnée', 'photos sélectionnées')}
      </span>
      <button disabled={chosen.length === 0 || sending} onclick={() => (asking = true)}>
        C'est quelqu'un d'autre…
      </button>
      <button class="primary" disabled={chosen.length === 0 || sending} onclick={remove}>
        Retirer du groupe
      </button>
      <button
        class="icon"
        aria-label="Annuler la sélection"
        title="Annuler (Échap)"
        onclick={stopSelecting}
      >
        <Icon name="close" />
      </button>
    </FloatingBar>
  {/if}
</div>

{#if asking}
  <WhoIsIt
    photos={chosen.length}
    from={group.name}
    {people}
    ongive={give}
    onclose={() => (asking = false)}
  />
{/if}

<style>
  header {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    padding: 1rem 24px 0.6rem;
  }

  .title {
    flex: 1 1 14rem;
    min-width: 0;
  }

  .back {
    gap: 0.3rem;
    min-height: 0;
    margin: 0 0 0.35rem -0.4rem;
    padding: 0.1rem 0.5rem 0.1rem 0.2rem;
    background: none;
    color: var(--muted);
  }

  .who {
    --size: 5.5rem;
    --width: 18rem;
    display: flex;
    align-items: center;
    gap: 1.1rem;
  }

  .who div {
    min-width: 0;
  }

  h1 {
    /* The name lines up with the number of photos. */
    margin-left: -0.6rem;
  }

  p {
    margin: 0.25rem 0 0;
    color: var(--muted);
  }

  .photos {
    /* Holds the floating bar. */
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .error {
    margin: 3rem 0;
    text-align: center;
    color: var(--danger);
  }
</style>
