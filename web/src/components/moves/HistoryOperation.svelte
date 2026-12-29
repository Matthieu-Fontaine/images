<!-- A move in the history, with a way back. -->
<script lang="ts">
  import { getOperation, type Operation } from '../../lib/api'
  import { moveOutcome, operationNotes, operationTitle, remaining } from '../../lib/history'
  import { quoted } from '../../lib/text'
  import HistoryLine from './HistoryLine.svelte'

  interface Props {
    operation: Operation
    /** The library is in use. */
    scanning: boolean
    onundo: () => void
  }
  let { operation, scanning, onundo }: Props = $props()

  const root = 'la bibliothèque'

  async function load() {
    const entries = await getOperation(operation.id)
    return entries.map((entry) => ({ ...entry, outcome: moveOutcome(entry) }))
  }
</script>

<HistoryLine
  title={operationTitle(operation)}
  startedAt={operation.started_at}
  notes={operationNotes(operation)}
  {load}
>
  {#snippet folders()}
    {#if operation.source === null}
      de plusieurs dossiers
    {:else}
      de {quoted(operation.source || root)}
    {/if}
    {#if operation.destination === null}
      vers plusieurs dossiers
    {:else}
      vers {quoted(operation.destination || root)}
    {/if}
  {/snippet}
  {#snippet action()}
    {#if remaining(operation) > 0}
      <button
        disabled={scanning}
        title={scanning ? 'Possible une fois le scan ou l\'importation terminé' : undefined}
        onclick={onundo}
      >
        Annuler…
      </button>
    {/if}
  {/snippet}
</HistoryLine>
