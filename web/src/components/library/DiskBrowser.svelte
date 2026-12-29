<!-- Browses the disks to choose a folder. Nothing is changed on them. -->
<script lang="ts">
  import { getDiskFolders, type DiskFolders } from '../../lib/api'
  import { quoted } from '../../lib/text'
  import Icon from '../layout/Icon.svelte'

  interface Props {
    /** What choosing does: "Choisir" gives "Choisir « Photos »". */
    action: string
    /** Whether that button is the main one of the page. */
    primary?: boolean
    busy?: boolean
    onchosen: (path: string) => void
    oncancel?: (() => void) | undefined
  }
  let { action, primary = true, busy = false, onchosen, oncancel }: Props = $props()

  let current = $state.raw<DiskFolders | null>(null)
  let typed = $state('')
  let error = $state('')

  void open(null)

  /** `D:\Photos` gives "Photos"; a whole disk keeps its path. The field above
      shows the rest. */
  const shortName = (path: string) => path.split(/[\\/]/).filter(Boolean).slice(1).at(-1) ?? path

  async function open(path: string | null) {
    try {
      current = await getDiskFolders(path)
      typed = current.path ?? ''
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
  }

  function submit(event: SubmitEvent) {
    event.preventDefault()
    // Explorer's "Copy as path" adds quotes.
    void open(typed.trim().replace(/^"(.*)"$/, '$1') || null)
  }
</script>

<div class="browser">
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
            <Icon name="up" size={18} />
            {current.parent === null ? 'Tous les disques' : 'Dossier parent'}
          </button>
        </li>
      {/if}
      {#each current.folders as folder (folder.path)}
        <li>
          <button class="folder" onclick={() => open(folder.path)}>
            <Icon name={current.path === null ? 'disk' : 'folder'} size={18} />
            {folder.name}
          </button>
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
      class={{ primary }}
      disabled={busy || !current?.path}
      title={current?.path ?? undefined}
      onclick={() => current?.path && onchosen(current.path)}
    >
      {current?.path ? `${action} ${quoted(shortName(current.path))}` : `${action} ce dossier`}
    </button>
  </footer>
</div>

<style>
  .browser {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  form {
    display: flex;
    gap: 0.5rem;
  }

  input {
    flex: 1;
    min-width: 0;
    padding: 0.6rem 0.9rem;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--surface);
    color: inherit;
    font: inherit;
  }

  ul {
    flex: 1;
    min-height: 6rem;
    margin: 1rem 0;
    padding: 0.4rem;
    overflow-y: auto;
    border-radius: 12px;
    background: var(--side);
    list-style: none;
  }

  .folder {
    justify-content: flex-start;
    gap: 0.75rem;
    width: 100%;
    background: none;
    text-align: left;
  }

  .folder > :global(svg) {
    color: var(--muted);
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
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
  }

  footer button {
    overflow-wrap: anywhere;
  }
</style>
