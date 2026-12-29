<!-- The folders of the library, unfolded on demand. -->
<script lang="ts">
  import { untrack } from 'svelte'

  import { contentsOf, treeRows, type Folder } from '../../lib/folders'
  import Icon from '../layout/Icon.svelte'

  interface Props {
    root: Folder
    /** From the root to the open folder. */
    current: Folder[]
    onopen: (path: string) => void
  }
  let { root, current, onopen }: Props = $props()

  let unfolded = $state.raw<ReadonlySet<string>>(new Set(['']))
  const rows = $derived(treeRows(root, unfolded))
  const currentPath = $derived(current.at(-1)?.path)

  // Opening a folder from elsewhere must show it in the tree.
  $effect(() => {
    const parents = current.slice(0, -1).map(({ path }) => path)
    unfolded = new Set([...untrack(() => unfolded), ...parents])
  })

  function toggle(path: string) {
    const updated = new Set(unfolded)
    if (!updated.delete(path)) updated.add(path)
    unfolded = updated
  }
</script>

<nav aria-label="Dossiers">
  <ul>
    {#each rows as { folder, depth } (folder.path)}
      <li class={{ current: folder.path === currentPath }} style:padding-left="{depth * 16}px">
        {#if folder.children.length > 0}
          <button
            class="fold"
            aria-expanded={unfolded.has(folder.path)}
            aria-label="Sous-dossiers de {folder.name}"
            onclick={() => toggle(folder.path)}
          >
            <Icon name={unfolded.has(folder.path) ? 'down' : 'right'} size={15} />
          </button>
        {:else}
          <span class="fold"></span>
        {/if}
        <button
          class="name"
          title="{folder.name} : {contentsOf(folder)}"
          aria-current={folder.path === currentPath ? 'true' : undefined}
          onclick={() => onopen(folder.path)}
        >
          <span class={{ waiting: folder.total === 0 }}>{folder.name}</span>
          <small>
            {folder.total.toLocaleString('fr-FR')}{folder.unread > 0
              ? ` / ${(folder.total + folder.unread).toLocaleString('fr-FR')}`
              : ''}
          </small>
        </button>
      </li>
    {/each}
  </ul>
</nav>

<style>
  nav {
    box-sizing: border-box;
    height: 100%;
    padding: 1rem 0.75rem;
    overflow-y: auto;
    border-right: 1px solid var(--border);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    border-radius: 8px;
  }

  li:hover,
  .current {
    background: var(--surface);
  }

  button {
    min-height: 2.25rem;
    border: none;
    background: none;
    font-size: 0.95rem;
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .fold {
    flex: none;
    width: 1.6rem;
    padding: 0;
    color: var(--muted);
  }

  .name {
    display: flex;
    flex: 1;
    gap: 0.75rem;
    justify-content: space-between;
    min-width: 0;
    padding: 0.35rem 0.6rem 0.35rem 0.2rem;
    text-align: left;
  }

  .name span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name .waiting {
    color: var(--muted);
  }

  .current .name span {
    font-weight: 600;
  }

  small {
    flex: none;
    color: var(--muted);
  }
</style>
