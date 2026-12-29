<!-- What is known of the photo or video shown, with ways to the other screens. -->
<script lang="ts">
  import { getFileDetails, type FileDetails, type Photo } from '../../lib/api'
  import { getArranging } from '../../lib/arranging'
  import { getNavigation } from '../../lib/navigation'
  import { count, duration, fileName, fileSize, folderOf, fullDate } from '../../lib/text'
  import Icon from '../layout/Icon.svelte'

  interface Props {
    photo: Photo
    /** The original could not be read: only the thumbnail is shown. */
    failed: boolean
    onmove: () => void
    /** Called before showing another screen. */
    onleave: () => void
  }
  let { photo, failed, onmove, onleave }: Props = $props()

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
