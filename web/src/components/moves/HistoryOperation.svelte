<!-- One line of the history. Its photos are requested when it is opened. -->
<script lang="ts">
  import { getOperation, type HistoryEntry, type Operation } from '../../lib/api'
  import { operationNotes, operationTitle, remaining } from '../../lib/history'
  import { count, localDateAndTime, quoted } from '../../lib/text'

  interface Props {
    operation: Operation
    scanning: boolean
    onundo: () => void
  }
  let { operation, scanning, onundo }: Props = $props()

  const PAGE = 100

  let open = $state(false)
  let entries = $state.raw<HistoryEntry[]>([])
  let limit = $state(PAGE)
  let error = $state('')

  const notes = $derived(operationNotes(operation))
  const root = 'la bibliothèque'

  $effect(() => {
    // Also runs again when the operation changes, after an undo.
    const { id } = operation
    if (!open) return
    let outdated = false
    getOperation(id).then(
      (answer) => {
        if (outdated) return
        entries = answer
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })

  function outcome({ state, reason, undone }: HistoryEntry): string {
    if (state === 'moved') return undone ? 'déplacée, puis revenue' : 'déplacée'
    if (state === 'refused') return `restée en place : ${reason}`
    return "interruption : l'emplacement de cette photo est à vérifier"
  }
</script>

<div class="line">
  <details bind:open>
    <summary>
      <strong>{operationTitle(operation)}</strong>
      <span class="date">{localDateAndTime(operation.started_at)}</span>
      <span class="folders">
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
      </span>
      {#if notes}<span class="notes">{notes}</span>{/if}
    </summary>
    {#if error}
      <p role="alert">{error}</p>
    {:else}
      <table>
        <thead>
          <tr><th>Départ</th><th>Arrivée</th><th>Résultat</th></tr>
        </thead>
        <tbody>
          {#each entries.slice(0, limit) as entry}
            <tr>
              <td>{entry.source}</td>
              <td>{entry.destination}</td>
              <td>{outcome(entry)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if entries.length > limit}
        <button onclick={() => (limit += PAGE)}>
          Afficher plus ({count(entries.length - limit, 'photo restante', 'photos restantes')})
        </button>
      {/if}
    {/if}
  </details>
  {#if remaining(operation) > 0}
    <button
      disabled={scanning}
      title={scanning ? 'Possible une fois le scan terminé' : undefined}
      onclick={onundo}
    >
      Annuler…
    </button>
  {/if}
</div>

<style>
  .line {
    display: flex;
    gap: 1rem;
    align-items: flex-start;
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--border);
  }

  details {
    flex: 1;
    min-width: 0;
  }

  summary {
    cursor: pointer;
  }

  summary:hover strong {
    color: var(--accent);
  }

  strong {
    font-weight: 600;
  }

  .date,
  .folders {
    color: var(--muted);
  }

  .date {
    margin-left: 0.75rem;
  }

  .folders,
  .notes {
    display: block;
    padding-left: 1rem;
    overflow-wrap: anywhere;
  }

  .notes {
    color: var(--warning);
  }

  p {
    color: var(--danger);
  }

  table {
    width: 100%;
    margin: 0.75rem 0;
    border-collapse: collapse;
    font-size: 0.9rem;
  }

  th,
  td {
    padding: 0.35rem 1rem 0.35rem 0;
    border-top: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  th {
    color: var(--muted);
    font-weight: 500;
  }
</style>
