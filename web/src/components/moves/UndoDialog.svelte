<!-- Confirms the undo of a move, then tells which photos could not come back. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { undoOperation, type UndoResult } from '../../lib/api'
  import { count, fileName } from '../../lib/text'

  interface Props {
    /** In the history. */
    operation: number
    /** Photos to bring back. */
    photos: number
    /** Called once photos have come back, even if some could not. */
    onundone: (result: UndoResult) => void
    /** The undo stopped before the end: some photos may have come back. */
    oninterrupted: () => void
    onclose: () => void
  }
  let { operation, photos, onundone, oninterrupted, onclose }: Props = $props()

  let dialog: HTMLDialogElement
  let result = $state.raw<UndoResult | null>(null)
  let busy = $state(false)
  let error = $state('')

  onMount(() => dialog.showModal())

  async function confirm() {
    busy = true
    error = ''
    try {
      const answer = await undoOperation(operation)
      onundone(answer)
      if (answer.refused.length === 0) dialog.close()
      else result = answer
    } catch (failure) {
      error = (failure as Error).message
      oninterrupted()
    } finally {
      busy = false
    }
  }
</script>

<dialog
  class="question"
  bind:this={dialog}
  aria-labelledby="undo-title"
  {onclose}
  oncancel={(event) => {
    // Closing would hide the result of an undo that goes on.
    if (busy) event.preventDefault()
  }}
>
  {#if result}
    <h1 id="undo-title">
      {count(result.moved.length, 'fichier remis à sa place', 'fichiers remis à leur place')}
    </h1>
    <p>
      {count(
        result.refused.length,
        "fichier n'a pas pu revenir. Il n'a pas bougé",
        "fichiers n'ont pas pu revenir. Ils n'ont pas bougé",
      )} :
    </p>
    <ul>
      {#each result.refused as { path, reason } (path)}
        <li><strong title={path}>{fileName(path)}</strong> : {reason}</li>
      {/each}
    </ul>
    <p>Vous pourrez réessayer depuis l'historique.</p>
    <footer>
      <button class="primary" onclick={() => dialog.close()}>Fermer</button>
    </footer>
  {:else}
    <h1 id="undo-title">Annuler ce déplacement ?</h1>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <p>
      {count(
        photos,
        "fichier reviendra dans son dossier d'origine, sous son nom d'origine",
        "fichiers reviendront dans leur dossier d'origine, sous leur nom d'origine",
      )}. Aucun fichier ne sera écrasé : si une place est prise, le fichier concerné ne bouge pas.
    </p>
    <footer>
      <button disabled={busy} onclick={() => dialog.close()}>Ne rien changer</button>
      <button class="primary" disabled={busy} onclick={confirm}>
        {busy ? 'Annulation en cours…' : 'Annuler le déplacement'}
      </button>
    </footer>
  {/if}
</dialog>

<style>
  p {
    margin: 0 0 0.6rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  ul {
    max-height: 16rem;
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
</style>
