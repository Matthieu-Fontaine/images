<!-- Photos arranged by folder, as on the disk. -->
<script lang="ts">
  import { getFolders, getPhotosOfFolder, type Group } from '../../lib/api'
  import { buildTree, pathTo } from '../../lib/folders'
  import { count } from '../../lib/text'
  import FolderTree from './FolderTree.svelte'
  import Gallery from '../gallery/Gallery.svelte'

  interface Props {
    /** Name of the library's own folder. */
    rootName: string
    /** Path of the open folder, kept by the page when it shows another tab. */
    open: string
    /** Changes while a scan adds photos. */
    photoCount: number
    /** Changes when loaded photos may be out of date. */
    revision: number
  }
  let { rootName, open = $bindable(), photoCount, revision }: Props = $props()

  let groups = $state.raw<Group[] | null>(null)
  let error = $state('')

  $effect(() => {
    // Read only so that this runs again when they change.
    void photoCount
    void revision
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
  const shown = $derived(folder.own > 0 ? [{ key: folder.path, count: folder.own }] : [])
</script>

{#snippet header()}
  <div class="path" aria-label="Dossier ouvert">
    {#each current as step, index (step.path)}
      {#if index > 0}<span aria-hidden="true">›</span>{/if}
      <button disabled={step === folder} onclick={() => (open = step.path)}>{step.name}</button>
    {/each}
  </div>
  {#if folder.children.length > 0}
    <ul>
      {#each folder.children as child (child.path)}
        <li>
          <button title={child.name} onclick={() => (open = child.path)}>
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M2 6a2 2 0 0 1 2-2h5l2 2h9a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z" />
            </svg>
            <span class="name">{child.name}</span>
            <small>{count(child.total, 'photo')}</small>
          </button>
        </li>
      {/each}
    </ul>
  {:else if groups && folder.own === 0}
    <p>Aucune photo à afficher pour le moment.</p>
  {/if}
{/snippet}

{#if error}
  <p role="alert">{error}</p>
{/if}
{#if groups}
  <div class="view">
    <div class="tree">
      <FolderTree {root} {current} onopen={(path) => (open = path)} />
    </div>
    <!-- Starts again at the top of each folder. -->
    {#key folder.path}
      <Gallery
        label="Photos du dossier {folder.name}"
        groups={shown}
        {revision}
        titleOf={() => folder.name}
        load={getPhotosOfFolder}
        {header}
      />
    {/key}
  </div>
{/if}

<style>
  .view {
    display: grid;
    grid-template-columns: minmax(12rem, 18rem) minmax(0, 1fr);
    /* Without it, the row would grow with its content instead of scrolling. */
    grid-template-rows: minmax(0, 1fr);
    height: 100%;
  }

  .tree {
    min-height: 0;
  }

  .path {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.15rem;
    margin-top: 0.6rem;
    color: var(--muted);
  }

  .path button {
    padding: 0.25rem 0.5rem;
    border-color: transparent;
    background: none;
    color: var(--muted);
  }

  .path button:disabled {
    color: var(--text);
    font-weight: 600;
    opacity: 1;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
    gap: 0.5rem;
    margin: 0.6rem 0 0.4rem;
    padding: 0;
    list-style: none;
  }

  li button {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0 0.7rem;
    width: 100%;
    text-align: left;
  }

  svg {
    grid-row: span 2;
    width: 1.9rem;
    fill: var(--warning);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  small {
    color: var(--muted);
  }

  p {
    margin: 3rem 1rem;
    color: var(--muted);
    text-align: center;
  }

  /* No room for the tree: the path and the subfolders are enough to move. */
  @media (max-width: 700px) {
    .view {
      grid-template-columns: minmax(0, 1fr);
    }

    .tree {
      display: none;
    }
  }
</style>
