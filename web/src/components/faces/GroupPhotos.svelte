<!-- Photos of one group, week by week, with a frame around the person. -->
<script lang="ts">
  import { getPhotosOfGroup, type FaceGroup, type Photo } from '../../lib/api'
  import { weeksOfPhotos } from '../../lib/faces'
  import { count, weekTitle } from '../../lib/text'
  import Gallery from '../gallery/Gallery.svelte'
  import SizeSlider from '../gallery/SizeSlider.svelte'
  import Icon from '../layout/Icon.svelte'
  import Face from './Face.svelte'
  import NameField from './NameField.svelte'

  interface Props {
    group: FaceGroup
    /** Changes when the photos may be out of date. */
    version: number
    editing: boolean
    onedit: () => void
    onname: (name: string) => void
    oncancel: () => void
    onback: () => void
  }
  let { group, version, onback, ...field }: Props = $props()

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
</script>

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
</header>

{#snippet empty()}
  {#if error}
    <p class="message error" role="alert">{error}</p>
  {:else if loaded?.photos.length === 0}
    <p class="message">Cette personne n'est sur aucune photo de la bibliothèque pour le moment.</p>
  {/if}
{/snippet}

<div class="photos">
  <Gallery
    label="Photos de {group.name ?? 'ce groupe'}"
    groups={weeks}
    revision={loaded?.version ?? 0}
    titleOf={(monday) => weekTitle(monday, currentYear)}
    load={async (monday) => weeks.find(({ key }) => key === monday)?.photos ?? []}
    header={empty}
  />
</div>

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
    flex: 1;
    min-height: 0;
  }

  .message {
    margin: 3rem 0;
    text-align: center;
  }

  .error {
    color: var(--danger);
  }
</style>
