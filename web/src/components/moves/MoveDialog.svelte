<!-- Moves the selected photos: choice of the folder, summary, then result. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { checkMove, movePhotos, type MoveCheck, type MoveResult } from '../../lib/api'
  import { photosToMove, summarize } from '../../lib/moves'
  import { count, fileName, folderOf } from '../../lib/text'
  import FolderChoice from './FolderChoice.svelte'

  interface Props {
    /** Photos of a single folder. */
    photos: number[]
    /** Where they are now. */
    source: string
    /** Name of the library's own folder. */
    rootName: string
    /** Called once photos have moved, even if some were refused. */
    onmoved: (result: MoveResult) => void
    /** The move stopped before the end: some photos may have moved. */
    oninterrupted: () => void
    onclose: () => void
  }
  let { photos, source, rootName, onmoved, oninterrupted, onclose }: Props = $props()

  let dialog: HTMLDialogElement
  let check = $state.raw<MoveCheck | null>(null)
  let result = $state.raw<MoveResult | null>(null)
  /** Photos the user agrees to rename. */
  let accepted = $state.raw<ReadonlySet<number>>(new Set())
  let busy = $state(false)
  let error = $state('')

  const summary = $derived(check && summarize(check))
  const chosen = $derived(summary ? photosToMove(summary, accepted) : [])
  const folderName = (path: string) => path || rootName

  // As a modal dialog, the browser handles Escape and the keyboard focus.
  onMount(() => dialog.showModal())

  async function run(work: () => Promise<void>) {
    busy = true
    error = ''
    try {
      await work()
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      busy = false
    }
  }

  const choose = (folder: string) =>
    run(async () => {
      accepted = new Set()
      check = await checkMove(folder, photos)
    })

  const confirm = () =>
    run(async () => {
      if (!check) return
      const answer = await movePhotos(check.folder, chosen).catch((failure) => {
        oninterrupted()
        throw failure
      })
      onmoved(answer)
      // Refusals must be read; otherwise the page shows the result.
      if (answer.refused.length === 0) dialog.close()
      else result = answer
    })

  function accept(id: number, agreed: boolean) {
    const updated = new Set(accepted)
    if (agreed) updated.add(id)
    else updated.delete(id)
    accepted = updated
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="move-title"
  {onclose}
  oncancel={(event) => {
    // Closing would hide the result of a move that goes on.
    if (busy) event.preventDefault()
  }}
>
  <h1 id="move-title">
    {#if result}
      {count(result.moved.length, 'photo déplacée', 'photos déplacées')}
    {:else}
      Déplacer {count(photos.length, 'photo')}
    {/if}
  </h1>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if result}
    <p>
      {count(
        result.refused.length,
        "photo est restée à sa place d'origine",
        "photos sont restées à leur place d'origine",
      )}, sans changement :
    </p>
    <ul>
      {#each result.refused as { id, path, reason } (id)}
        <li><strong>{path ? fileName(path) : 'Photo inconnue'}</strong> : {reason}</li>
      {/each}
    </ul>
    <footer>
      <button class="primary" onclick={() => dialog.close()}>Fermer</button>
    </footer>
  {:else if check && summary}
    <dl>
      <dt>De</dt>
      <dd>{folderName(source)}</dd>
      <dt>Vers</dt>
      <dd>
        <strong>{folderName(check.folder)}</strong>{check.is_new ? ' (nouveau dossier)' : ''}
      </dd>
    </dl>
    <p>Les fichiers seront réellement déplacés sur le disque. Aucun fichier ne sera écrasé.</p>

    {#if summary.renamings.length > 0}
      <h2>
        {count(summary.renamings.length, 'nom déjà pris', 'noms déjà pris')} dans le dossier d'arrivée
      </h2>
      <p>Sans votre accord, ces photos restent à leur place.</p>
      <ul>
        {#each summary.renamings as { id, path, freeName } (id)}
          <li>
            <label>
              <input
                type="checkbox"
                checked={accepted.has(id)}
                disabled={busy}
                onchange={(event) => accept(id, event.currentTarget.checked)}
              />
              <span>Déplacer <strong>{fileName(path)}</strong> sous le nom {freeName}</span>
            </label>
          </li>
        {/each}
      </ul>
      {#if summary.renamings.length > 1}
        <button
          disabled={busy || accepted.size === summary.renamings.length}
          onclick={() => (accepted = new Set(summary.renamings.map(({ id }) => id)))}
        >
          Accepter tous ces noms
        </button>
      {/if}
    {/if}

    {#if summary.blocked.length > 0}
      <h2>
        {count(summary.blocked.length, 'photo restera à sa place', 'photos resteront à leur place')}
      </h2>
      <ul>
        {#each summary.blocked as { id, path, problem } (id)}
          <li><strong>{path ? fileName(path) : 'Photo inconnue'}</strong> : {problem}</li>
        {/each}
      </ul>
    {/if}

    {#if summary.companions.length > 0}
      <h2>Fichiers liés qui ne seront pas déplacés</h2>
      <p>
        Ces fichiers de retouche accompagnent des photos, mais l'application ne déplace que les
        photos : ils resteront dans le dossier d'origine.
      </p>
      <ul>
        {#each summary.companions as name}
          <li>{name}</li>
        {/each}
      </ul>
    {/if}

    <footer>
      <button disabled={busy} onclick={() => (check = null)}>Changer de dossier</button>
      <button disabled={busy} onclick={() => dialog.close()}>Annuler</button>
      <button class="primary" disabled={busy || chosen.length === 0} onclick={confirm}>
        {busy ? 'Déplacement en cours…' : `Déplacer ${count(chosen.length, 'photo')}`}
      </button>
    </footer>
  {:else}
    <FolderChoice
      {source}
      start={folderOf(source)}
      {rootName}
      {busy}
      onchosen={choose}
      oncancel={() => dialog.close()}
    />
  {/if}
</dialog>

<style>
  dialog {
    box-sizing: border-box;
    width: min(40rem, calc(100vw - 2rem));
    max-height: calc(100vh - 4rem);
    padding: 1.25rem 1.5rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--background);
    color: var(--text);
  }

  dialog::backdrop {
    background: rgb(8 9 11 / 0.7);
  }

  h1 {
    margin: 0 0 1rem;
    font-size: 1.25rem;
  }

  h2 {
    margin: 1.25rem 0 0.25rem;
    font-size: 1rem;
  }

  p {
    margin: 0 0 0.6rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.25rem 1rem;
    margin: 0 0 1rem;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  ul {
    max-height: 12rem;
    margin: 0 0 0.6rem;
    padding: 0.5rem 0.75rem;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: 6px;
    list-style: none;
  }

  li {
    padding: 0.15rem 0;
    overflow-wrap: anywhere;
  }

  label {
    display: flex;
    gap: 0.6rem;
    align-items: baseline;
    cursor: pointer;
  }

  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
