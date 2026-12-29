<!-- Photos and videos arranged by folder, as on the disk. -->
<script lang="ts">
  import {
    getFolders,
    getPhotosOfFolder,
    thumbnailUrl,
    type FolderGroup,
    type MoveResult,
    type Photo,
    type UndoResult,
  } from '../../lib/api'
  import { buildTree, pathTo, contentsOf } from '../../lib/folders'
  import { extended, toggled } from '../../lib/selection'
  import { count, quoted } from '../../lib/text'
  import Icon from '../layout/Icon.svelte'
  import ViewHeader from '../layout/ViewHeader.svelte'
  import Gallery from '../gallery/Gallery.svelte'
  import SizeSlider from '../gallery/SizeSlider.svelte'
  import MoveDialog from '../moves/MoveDialog.svelte'
  import SelectionBar from '../moves/SelectionBar.svelte'
  import UndoDialog from '../moves/UndoDialog.svelte'
  import FolderTree from './FolderTree.svelte'

  interface Props {
    /** Name of the library's own folder. */
    rootName: string
    /** Path of the open folder, kept by the page when it shows another tab. */
    open: string
    /** Changes while a scan adds photos or videos. */
    fileCount: number
    /** Changes when loaded photos may be out of date. */
    revision: number
    /** Step of the running scan. Folders are known as soon as the first ends. */
    phase: string | undefined
    /** Called when photos have changed place. */
    onchanged: () => void
  }
  let {
    rootName,
    open = $bindable(),
    fileCount,
    revision,
    phase,
    onchanged,
  }: Props = $props()

  /** Nothing can move during a scan. */
  const scanning = $derived(phase !== undefined)

  let groups = $state.raw<FolderGroup[] | null>(null)
  let error = $state('')

  $effect(() => {
    // Read only so that this runs again when they change.
    void fileCount
    void revision
    void phase
    // A slow answer must not replace a more recent one.
    let outdated = false
    getFolders().then(
      (answer) => {
        if (outdated) return
        groups = answer
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })

  const root = $derived(buildTree(groups ?? [], rootName))
  const current = $derived(pathTo(root, open))
  const folder = $derived(current.at(-1)!)
  const shown = $derived(folder.own > 0 ? [{ key: folder.path, count: folder.own, videos: folder.ownVideos }] : [])
  const folderPath = $derived(folder.path)

  /** Photos of the open folder, in the order they are shown. */
  let photos = $state.raw<Photo[]>([])
  /** Undefined when the user is not selecting. */
  let selected = $state.raw<ReadonlySet<number> | undefined>()
  /** Last photo clicked, from which Shift+click extends. */
  let anchor: number | undefined
  let moving = $state(false)
  /** Kept apart from the latest move, which is forgotten once undone. */
  let undoing = $state.raw<{ operation: number; photos: number } | null>(null)
  /** Latest move, which can be undone at once. */
  let result = $state.raw<MoveResult | null>(null)
  /** What was just done, until something else is. */
  let message = $state('')

  /** Without the photos that have left the folder since they were selected. */
  const chosen = $derived(photos.filter(({ id }) => selected?.has(id)).map(({ id }) => id))

  // A selection never spans several folders: the user could not see all of it.
  $effect(() => {
    void folderPath
    stopSelecting()
  })

  async function load(path: string): Promise<Photo[]> {
    const answer = await getPhotosOfFolder(path)
    if (path === folderPath) photos = answer
    return answer
  }

  function forgetLatest() {
    result = null
    message = ''
  }

  function openFolder(path: string) {
    forgetLatest()
    open = path
  }

  function startSelecting() {
    forgetLatest()
    selected = new Set()
  }

  function stopSelecting() {
    selected = undefined
    anchor = undefined
  }

  function select({ id }: Photo, extend: boolean) {
    if (!selected) return
    const ids = photos.map((photo) => photo.id)
    selected = extend ? extended(selected, ids, anchor, id) : toggled(selected, id)
    anchor = id
  }

  function moved(answer: MoveResult) {
    if (answer.moved.length > 0) {
      const photos = count(answer.moved.length, 'fichier déplacé', 'fichiers déplacés')
      message = `${photos} vers ${quoted(answer.folder || rootName)}`
      result = answer
    }
    stopSelecting()
    onchanged()
  }

  function startUndoing() {
    if (result?.operation == null) return
    undoing = { operation: result.operation, photos: result.moved.length }
  }

  function undone(answer: UndoResult) {
    result = null
    message = count(answer.moved.length, 'fichier remis à sa place', 'fichiers remis à leur place')
    onchanged()
  }

  function onkeydown(event: KeyboardEvent) {
    // An open dialog uses Escape for itself.
    if (event.key === 'Escape' && !moving) stopSelecting()
  }
</script>

{#snippet parents()}
  <!-- Always there, so that the photos do not move from one folder to another. -->
  <div class="path" aria-label="Dossiers parents">
    {#each current.slice(0, -1) as step (step.path)}
      <button onclick={() => openFolder(step.path)}>{step.name}</button>
      <span aria-hidden="true">›</span>
    {/each}
  </div>
{/snippet}

{#snippet header()}
  {#if folder.children.length > 0}
    <ul>
      {#each folder.children as child (child.path)}
        <li>
          <button title={child.name} onclick={() => openFolder(child.path)}>
            <span class="cover">
              {#if child.cover}
                <img src={thumbnailUrl({ hash: child.cover })} alt="" loading="lazy" decoding="async" />
              {:else}
                <Icon name="folder" size={28} />
              {/if}
            </span>
            <span class="text">
              <span class="name">{child.name}</span>
              <small>{contentsOf(child)}</small>
              {#if child.unread > 0}
                <progress
                  max={child.total + child.unread}
                  value={child.total}
                  aria-label="Fichiers lus"
                ></progress>
              {/if}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if folder.ownUnread > 0}
    <p class={{ brief: folder.own > 0 }} role="status">
      {count(folder.ownUnread, 'fichier')} de ce dossier à lire.
      {scanning ? 'Affichage au fur et à mesure du scan.' : 'Reprenez le scan pour tout afficher.'}
    </p>
  {:else if groups && folder.children.length === 0 && folder.own === 0}
    <p>Aucune photo ni vidéo à afficher pour le moment.</p>
  {/if}
{/snippet}

<svelte:window {onkeydown} />

{#if error}
  <p role="alert">{error}</p>
{/if}
{#if groups}
  <div class="view">
    <div class="tree">
      <FolderTree {root} {current} onopen={openFolder} />
    </div>
    <div class="content">
      <ViewHeader title={folder.name} before={parents}>
        <SizeSlider />
        {#if folder.own > 0 && !selected}
          <button onclick={startSelecting}>Sélectionner</button>
        {/if}
      </ViewHeader>
      <div class="photos">
        <!-- Starts again at the top of each folder. -->
        {#key folder.path}
          <Gallery
            label="Photos et vidéos du dossier {folder.name}"
            groups={shown}
            {revision}
            titleOf={() => (folder.children.length > 0 ? 'Dans ce dossier' : 'Photos et vidéos')}
            {load}
            {header}
            {selected}
            onselect={select}
          />
        {/key}
      </div>
      <SelectionBar
        selected={selected && chosen.length}
        total={photos.length}
        {scanning}
        onall={() => (selected = new Set(photos.map(({ id }) => id)))}
        onmove={() => (moving = true)}
        oncancel={stopSelecting}
        {message}
        onopen={result ? () => openFolder(result?.folder ?? '') : undefined}
        onundo={result ? startUndoing : undefined}
      />
    </div>
  </div>
{/if}
{#if moving}
  <MoveDialog
    photos={chosen}
    source={folder.path}
    {rootName}
    onmoved={moved}
    oninterrupted={onchanged}
    onclose={() => (moving = false)}
  />
{/if}
{#if undoing}
  <UndoDialog
    {...undoing}
    onundone={undone}
    oninterrupted={onchanged}
    onclose={() => (undoing = null)}
  />
{/if}

<style>
  .view {
    display: grid;
    grid-template-columns: minmax(12rem, 17rem) minmax(0, 1fr);
    /* Without it, the row would grow with its content instead of scrolling. */
    grid-template-rows: minmax(0, 1fr);
    height: 100%;
  }

  .tree {
    min-height: 0;
  }

  .content {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .photos {
    flex: 1;
    min-height: 0;
  }

  .path {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.35rem;
    min-height: 1.4rem;
    color: var(--muted);
    font-size: 0.88rem;
  }

  .path button {
    min-height: 0;
    padding: 0;
    border: none;
    background: none;
  }

  .path button:hover {
    color: var(--text);
    text-decoration: underline;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: 0.75rem;
    margin: 0.4rem 0 0.75rem;
    padding: 0;
    list-style: none;
  }

  li button {
    display: flex;
    justify-content: flex-start;
    align-items: center;
    gap: 0.9rem;
    width: 100%;
    padding: 0.5rem;
    border-radius: 12px;
    text-align: left;
  }

  .cover {
    display: grid;
    flex: none;
    width: 5.5rem;
    height: 4rem;
    overflow: hidden;
    border-radius: 7px;
    background: var(--border);
    color: var(--muted);
    place-items: center;
  }

  .cover img {
    width: 100%;
    height: 4rem;
    object-fit: cover;
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .name,
  small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-weight: 600;
  }

  small {
    color: var(--muted);
    font-size: 0.88rem;
  }

  progress {
    width: 100%;
    margin-top: 0.3rem;
  }

  p {
    margin: 3rem 1rem;
    color: var(--muted);
    text-align: center;
  }

  .brief {
    margin: 0.6rem 0;
    text-align: left;
  }

  /* No room for the tree: the parents and the subfolders are enough to move. */
  @media (max-width: 1100px) {
    .view {
      grid-template-columns: minmax(0, 1fr);
    }

    .tree {
      display: none;
    }
  }
</style>
