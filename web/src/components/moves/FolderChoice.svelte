<!-- Browses the folders of the library, to choose where photos go. A new folder
     is only created by the move itself. -->
<script lang="ts">
  import { untrack } from 'svelte'

  import { getLibraryFolders, type LibraryFolders } from '../../lib/api'
  import { inside } from '../../lib/moves'
  import { fileName } from '../../lib/text'

  interface Props {
    /** Folder of the photos, which cannot be the destination; undefined if there
        may be several. */
    source: string | undefined
    /** Folder shown first. */
    start: string
    rootName: string
    busy: boolean
    onchosen: (folder: string) => void
    oncancel: () => void
  }
  let { source, start, rootName, busy, onchosen, oncancel }: Props = $props()

  let current = $state.raw<LibraryFolders | null>(null)
  let newName = $state('')
  let error = $state('')

  const destination = $derived(current && inside(current.path, newName.trim()))
  /** Every folder from the library to the current one. */
  const steps = $derived.by(() => {
    const names = current?.path ? current.path.split('/') : []
    return [
      { name: rootName, path: '' },
      ...names.map((name, index) => ({ name, path: names.slice(0, index + 1).join('/') })),
    ]
  })

  void open(untrack(() => start))

  async function open(path: string) {
    try {
      current = await getLibraryFolders(path)
      newName = ''
      error = ''
    } catch (failure) {
      // The folder shown first may have disappeared: the others still can be chosen.
      if (current === null && path !== '') return open('')
      error = (failure as Error).message
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    if (destination !== null) onchosen(destination)
  }
</script>

{#if error}
  <p class="error" role="alert">{error}</p>
{/if}
<form onsubmit={submit}>
  {#if current}
    <div class="path" aria-label="Dossier d'arrivée">
      {#each steps as step, index (step.path)}
        {#if index > 0}<span aria-hidden="true">›</span>{/if}
        <button type="button" disabled={step.path === current.path} onclick={() => open(step.path)}>
          {step.name}
        </button>
      {/each}
    </div>
    <ul>
      {#each current.folders as folder (folder.path)}
        <li>
          <button type="button" class="folder" onclick={() => open(folder.path)}>
            {folder.name}
          </button>
        </li>
      {:else}
        <li class="empty">Aucun sous-dossier.</li>
      {/each}
    </ul>
    <label>
      Nouveau dossier à cet endroit (facultatif)
      <input bind:value={newName} spellcheck="false" autocomplete="off" />
    </label>
  {/if}
  <footer>
    <button type="button" onclick={oncancel}>Annuler</button>
    <button
      type="submit"
      class="primary"
      disabled={busy || destination === null || destination === source}
      title={destination === source ? 'Ces fichiers sont déjà dans ce dossier' : undefined}
    >
      Choisir « {destination ? fileName(destination) : rootName} »
    </button>
  </footer>
</form>

<style>
  .path {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.15rem;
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
    /* Does not change height from one folder to the next. */
    height: 16rem;
    margin: 0.5rem 0 1rem;
    padding: 0.25rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 10px;
    list-style: none;
  }

  .folder {
    justify-content: flex-start;
    width: 100%;
    border-color: transparent;
    background: none;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .folder:hover {
    background: var(--surface);
  }

  .empty {
    padding: 0.5rem 0.9rem;
    color: var(--muted);
  }

  label {
    display: grid;
    gap: 0.3rem;
    color: var(--muted);
  }

  input {
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }

  .error {
    color: var(--danger);
  }
</style>
