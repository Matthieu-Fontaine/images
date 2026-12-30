<!-- What is known of the photo or video shown, with ways to the other screens. -->
<script lang="ts">
  import {
    getFileDetails,
    getPeople,
    type Area,
    type FileDetails,
    type Person,
    type Photo,
  } from '../../lib/api'
  import { getArranging } from '../../lib/arranging'
  import { getNavigation } from '../../lib/navigation'
  import { count, duration, fileName, fileSize, folderOf, fullDate } from '../../lib/text'
  import Face from '../faces/Face.svelte'
  import Icon from '../layout/Icon.svelte'

  interface Props {
    photo: Photo
    /** The original could not be read: only the thumbnail is shown. */
    failed: boolean
    onmove: () => void
    /** Called before showing another screen. */
    onleave: () => void
    /** Where the person under the mouse is, to show it on the photo. */
    pointed: Area[]
  }
  let { photo, failed, onmove, onleave, pointed = $bindable() }: Props = $props()

  const navigation = getNavigation()
  const arranging = getArranging()

  let details = $state.raw<FileDetails | null>(null)

  $effect(() => {
    const { hash } = photo
    let outdated = false
    details = null
    // Without an answer, only this complement is absent.
    getFileDetails(hash).then(
      (answer) => {
        if (!outdated) details = answer
      },
      () => {},
    )
    return () => (outdated = true)
  })

  let people = $state.raw<Person[]>([])

  $effect(() => {
    let outdated = false
    people = []
    if (photo.is_video) return
    getPeople(photo).then(
      (answer) => {
        if (!outdated) people = answer
      },
      () => {},
    )
    return () => {
      outdated = true
      pointed = []
    }
  })

  const folder = $derived(folderOf(photo.path))
  const file = $derived(
    [
      photo.width && photo.height ? `${photo.width} × ${photo.height}` : '',
      photo.duration_ms === null ? '' : duration(photo.duration_ms),
      details?.copies[0] ? fileSize(details.copies[0].size) : '',
    ]
      .filter(Boolean)
      .join(', '),
  )
  const place = $derived(details?.place)
  const others = $derived(details?.copies.filter(({ path }) => path !== photo.path) ?? [])

  function leave(open: () => void) {
    onleave()
    open()
  }
</script>

<aside aria-label="Informations">
  <h1>
    {fullDate(photo.taken_at)}
    <small>
      {photo.taken_at.slice(11, 16)}{photo.date_is_estimated ? ', date du fichier' : ''}
    </small>
  </h1>

  {#if failed}
    <p class="warning" role="alert">
      Photo d'origine inaccessible : le disque est-il branché ? Seule la miniature est affichée.
    </p>
  {:else if photo.incomplete}
    <p class="warning">Image incomplète : la fin du fichier manque</p>
  {/if}

  {#if people.length > 0}
    <section aria-label="Personnes">
      {#each people as { number, name, frames } (number)}
        <button
          class="person"
          title={name === null ? 'Voir ses photos ou lui donner un nom' : `Voir les photos de ${name}`}
          onclick={() => leave(() => navigation.openPerson(number))}
          onmouseenter={() => (pointed = frames)}
          onmouseleave={() => (pointed = [])}
          onfocus={() => (pointed = frames)}
          onblur={() => (pointed = [])}
        >
          <Face portrait={frames[0] ? { photo: photo.hash, frame: frames[0] } : null} />
          <span class={{ unnamed: name === null }}>{name ?? 'Sans nom'}</span>
        </button>
      {/each}
    </section>
  {/if}
  <div class="fact">
    <Icon name="image" />
    <div>
      {fileName(photo.path)}
      <small>{file}</small>
    </div>
  </div>
  <div class="fact">
    <Icon name="folder" />
    <div>
      {folder ? fileName(folder) : 'Dossier de la bibliothèque'}
      <small>{folderOf(folder).replaceAll('/', ' › ')}</small>
      <button onclick={() => leave(() => navigation.openFolder(folder))}>Ouvrir le dossier</button>
      <button
        disabled={arranging.scanning}
        title={arranging.scanning ? 'Possible une fois le scan terminé' : undefined}
        onclick={onmove}
      >
        Déplacer…
      </button>
    </div>
  </div>
  {#if place}
    <div class="fact">
      <Icon name="map" />
      <div>
        Position enregistrée
        <button onclick={() => leave(() => navigation.openMap(place))}>Voir sur la carte</button>
      </div>
    </div>
  {/if}
  {#if others.length > 0}
    <div class="fact">
      <Icon name="duplicates" />
      <div>
        {count(others.length + 1, 'exemplaire identique', 'exemplaires identiques')}
        {#each others.slice(0, 3) as copy (copy.path)}
          <small>Aussi : {copy.path.replaceAll('/', ' › ')}</small>
        {/each}
        <button onclick={() => leave(navigation.openDuplicates)}>Voir les doublons</button>
      </div>
    </div>
  {/if}
</aside>

<style>
  aside {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 1.4rem;
    box-sizing: border-box;
    width: 20rem;
    padding: 1.6rem 1.5rem;
    overflow-y: auto;
  }

  h1 {
    font-size: 1.4rem;
  }

  small {
    display: block;
    color: var(--muted);
    font-size: 0.88rem;
    font-weight: 400;
  }

  small:empty {
    display: none;
  }

  h1 small {
    margin-top: 0.2rem;
    font-size: 1rem;
  }

  p {
    margin: 0;
  }

  .warning {
    color: var(--warning);
  }

  .fact {
    display: flex;
    gap: 0.9rem;
  }

  .fact > :global(svg) {
    margin-top: 0.1rem;
    color: var(--muted);
  }

  .fact div {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    --size: 2.75rem;
  }

  .person {
    align-items: center;
    justify-content: flex-start;
    gap: 0.8rem;
    color: var(--text);
    text-align: left;
  }

  .person > span:last-child {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .unnamed {
    color: var(--muted);
    font-weight: 400;
  }

  button {
    display: flex;
    min-height: 2.25rem;
    padding: 0;
    background: none;
    color: var(--accent);
    font-weight: 600;
  }

  button:hover:not(:disabled) {
    border-color: transparent;
    text-decoration: underline;
  }
</style>
