<!-- What was moved, imported or said of the faces, latest first, with a way back. -->
<script lang="ts">
  import { getHistory, undoCorrection, type HistoryEvent, type Operation } from '../../lib/api'
  import { correctionText } from '../../lib/faces'
  import { correctionNotes, lastOf, remaining, undoable } from '../../lib/history'
  import ViewHeader from '../layout/ViewHeader.svelte'
  import HistoryImport from './HistoryImport.svelte'
  import HistoryLine from './HistoryLine.svelte'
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
  /** Why a correction could not be undone. */
  let refusal = $state('')
  let sending = $state(false)
  /** Changes when a correction has been undone here. */
  let undone = $state(0)
  const latest = $derived(undoable(events ?? []))

  $effect(() => {
    void revision
    void undone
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

  async function undo(correction: number) {
    sending = true
    refusal = ''
    try {
      await undoCorrection(correction)
    } catch (failure) {
      refusal = (failure as Error).message
    }
    sending = false
    // Even after a refusal: the list was then out of date.
    undone++
  }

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
  text="Les déplacements, les importations, et les noms et corrections des visages. Un déplacement peut être annulé, même après un redémarrage. Les actions sur les visages aussi, en commençant par la dernière. Une importation ne le peut pas : l'application ne supprime aucun fichier."
/>
<div class="page">
  {#if copying}
    <p role="status">
      Une importation est en cours. L'historique sera affiché dès qu'elle sera terminée.
    </p>
  {:else if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if refusal}<p class="error" role="alert">{refusal}</p>{/if}
  {#if events && !copying}
    {#if events.length === 0}
      <p>Aucune action pour l'instant.</p>
    {:else}
      <ul>
        {#each events as event (`${event.kind} ${event.id}`)}
          <li>
            {#if event.kind === 'import'}
              <HistoryImport imported={event} />
            {:else if event.kind === 'correction'}
              <HistoryLine
                title={correctionText(event)}
                startedAt={event.made_at}
                notes={correctionNotes(event)}
              >
                {#snippet action()}
                  {#if event === latest}
                    <button disabled={sending} onclick={() => undo(event.id)}>Annuler</button>
                  {/if}
                {/snippet}
              </HistoryLine>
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
