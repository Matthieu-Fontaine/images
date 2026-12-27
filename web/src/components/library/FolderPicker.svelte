<!-- Browses the disk to choose the library. Nothing is changed on it. -->
<script lang="ts">
  import { chooseLibrary, getDiskFolders, type DiskFolders } from '../../lib/api'

  interface Props {
    onchosen: () => void
    /** Absent when there is no library to go back to. */
    oncancel?: (() => void) | undefined
  }
  let { onchosen, oncancel }: Props = $props()

  let current = $state.raw<DiskFolders | null>(null)
  let typed = $state('')
  let error = $state('')
  let busy = $state(false)

  void open(null)

  async function open(path: string | null) {
    try {
      current = await getDiskFolders(path)
      typed = current.path ?? ''
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
  }

  async function choose(path: string) {
    busy = true
    try {
      await chooseLibrary(path)
      onchosen()
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      busy = false
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    // Explorer's "Copy as path" adds quotes.
    void open(typed.trim().replace(/^"(.*)"$/, '$1') || null)
  }
</script>

<div class="page">
  <h1>Choisir le dossier de photos</h1>
  <p>
    Ses sous-dossiers sont inclus. L'analyse lit seulement vos fichiers : rien n'est modifié,
    déplacé ni supprimé.
  </p>

  <form onsubmit={submit}>
    <input
      bind:value={typed}
      aria-label="Chemin du dossier"
      placeholder="Chemin du dossier, par exemple D:\Photos"
      spellcheck="false"
    />
    <button type="submit">Ouvrir</button>
  </form>

  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if current}
    <ul>
      {#if current.path !== null}
        <li>
          <button class="folder" onclick={() => open(current?.parent ?? null)}>
            ↑ {current.parent === null ? 'Tous les disques' : 'Dossier parent'}
          </button>
        </li>
      {/if}
      {#each current.folders as folder (folder.path)}
        <li>
          <button class="folder" onclick={() => open(folder.path)}>{folder.name}</button>
        </li>
      {:else}
        <li class="empty">Aucun sous-dossier.</li>
      {/each}
    </ul>
  {/if}

  <footer>
    {#if oncancel}
      <button onclick={oncancel}>Annuler</button>
    {/if}
    <button
      class="primary"
      disabled={busy || !current?.path}
      onclick={() => current?.path && choose(current.path)}
    >
      {current?.path ? `Choisir « ${current.path} »` : 'Choisir ce dossier'}
    </button>
  </footer>
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    max-width: 44rem;
    height: 100%;
    margin: 0 auto;
    padding: 2rem 1rem;
  }

  h1 {
    margin: 0 0 0.5rem;
    font-size: 1.4rem;
  }

  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  form {
    display: flex;
    gap: 0.5rem;
  }

  input {
    flex: 1;
    min-width: 0;
    padding: 0.5rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--surface);
    color: inherit;
    font: inherit;
  }

  ul {
    flex: 1;
    min-height: 6rem;
    margin: 1rem 0;
    padding: 0.25rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 6px;
    list-style: none;
  }

  .folder {
    width: 100%;
    border-color: transparent;
    background: none;
    text-align: left;
  }

  .folder:hover {
    background: var(--surface);
  }

  .empty {
    padding: 0.5rem 0.9rem;
    color: var(--muted);
  }

  .error {
    margin: 1rem 0 0;
    color: var(--danger);
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
  }
</style>
