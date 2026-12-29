<!-- What was moved or imported, latest first, with a way back for the moves. -->
<script lang="ts">
  import { getHistory, type HistoryEvent, type Operation } from '../../lib/api'
  import { lastOf, remaining } from '../../lib/history'
  import ViewHeader from '../layout/ViewHeader.svelte'
  import HistoryImport from './HistoryImport.svelte'
  import HistoryOperation from './HistoryOperation.svelte'
  import UndoDialog from './UndoDialog.svelte'

  interface Props {
    /** Changes when the history may be out of date. */
    revision: number
    /** Nothing can move during a scan or an import. */
    scanning: boolean
    /** Files are being imported: the server cannot read the history meanwhile. */
    copying: boolean
    /** Called when photos have changed place. */
    onchanged: () => void
  }
  let { revision, scanning, copying, onchanged }: Props = $props()

  /** Number of events the server sends at once. */
  const PAGE = 20

  let events = $state.raw<HistoryEvent[] | null>(null)
  let hasMore = $state(false)
  let error = $state('')
  let undoing = $state.raw<Operation | null>(null)

  $effect(() => {
    void revision
    if (copying) return
    // A slow answer must not replace a more recent one.
    let outdated = false
    getHistory().then(
      (answer) => {
        if (outdated) return
        events = answer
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
    const known = events
    if (!known) return
    try {
      const older = await getHistory(lastOf(known))
      // The list may have been loaded again meanwhile.
      if (events !== known) return
      events = [...known, ...older]
      hasMore = older.length === PAGE
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
  }
</script>

<ViewHeader
  title="Historique"
  text="Les déplacements et les importations faits avec l'application. Un déplacement peut être annulé, même après un redémarrage. Une importation ne le peut pas : l'application ne supprime aucun fichier."
/>
<div class="page">
  {#if copying}
    <p role="status">
      Une importation est en cours. L'historique sera affiché dès qu'elle sera terminée.
    </p>
  {:else if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if events && !copying}
    {#if events.length === 0}
      <p>Aucun déplacement ni importation pour l'instant.</p>
    {:else}
      <ul>
        {#each events as event (`${event.kind} ${event.id}`)}
          <li>
            {#if event.kind === 'import'}
              <HistoryImport imported={event} />
            {:else}
              <HistoryOperation
                operation={event}
                {scanning}
                onundo={() => (undoing = event)}
              />
            {/if}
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
    flex: 1;
    min-height: 0;
    padding: 0.75rem 24px 1.5rem;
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
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.6rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more {
    display: flex;
    margin: 1.25rem auto 0;
  }
</style>
