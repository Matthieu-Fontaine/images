<!-- What was moved, latest first, with a way back. -->
<script lang="ts">
  import { getHistory, type Operation } from '../../lib/api'
  import { remaining } from '../../lib/history'
  import HistoryOperation from './HistoryOperation.svelte'
  import UndoDialog from './UndoDialog.svelte'

  interface Props {
    /** Changes when the history may be out of date. */
    revision: number
    /** Nothing can move during a scan. */
    scanning: boolean
    /** Called when photos have changed place. */
    onchanged: () => void
  }
  let { revision, scanning, onchanged }: Props = $props()

  /** Number of operations the server sends at once. */
  const PAGE = 20

  let operations = $state.raw<Operation[] | null>(null)
  let hasMore = $state(false)
  let error = $state('')
  let undoing = $state.raw<Operation | null>(null)

  $effect(() => {
    void revision
    // A slow answer must not replace a more recent one.
    let outdated = false
    getHistory().then(
      (answer) => {
        if (outdated) return
        operations = answer
        hasMore = answer.length === PAGE
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })

  async function showMore() {
    const known = operations
    if (!known) return
    try {
      const older = await getHistory(known.at(-1)?.id)
      // The list may have been loaded again meanwhile.
      if (operations !== known) return
      operations = [...known, ...older]
      hasMore = older.length === PAGE
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
  }
</script>

<div class="page">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if operations}
    {#if operations.length === 0}
      <p>Aucun déplacement pour l'instant.</p>
    {:else}
      <p>
        Tous les déplacements faits avec l'application, du plus récent au plus ancien. Chacun peut
        être annulé, même après un redémarrage.
      </p>
      <ul>
        {#each operations as operation (operation.id)}
          <li>
            <HistoryOperation
              {operation}
              {scanning}
              onundo={() => (undoing = operation)}
            />
          </li>
        {/each}
      </ul>
      {#if hasMore}
        <button class="more" onclick={showMore}>Afficher les précédents</button>
      {/if}
    {/if}
  {/if}
</div>

{#if undoing}
  <UndoDialog
    operation={undoing.id}
    photos={remaining(undoing)}
    onundone={onchanged}
    oninterrupted={onchanged}
    onclose={() => (undoing = null)}
  />
{/if}

<style>
  .page {
    box-sizing: border-box;
    height: 100%;
    padding: 1rem 16px;
    overflow-y: auto;
  }

  p {
    max-width: 60rem;
    margin: 0 0 1rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more {
    display: block;
    margin: 1rem auto;
  }
</style>
