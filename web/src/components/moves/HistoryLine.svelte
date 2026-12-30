<!-- One line of the history. Its files, if it has any, are requested when it is opened. -->
<script lang="ts" module>
  /** One file, with what became of it. */
  export interface Row {
    source: string
    destination: string
    outcome: string
  }
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'

  import { count, localDateAndTime } from '../../lib/text'

  interface Props {
    title: string
    /** `YYYY-MM-DDTHH:MM:SSZ`, UTC; null if it is not known. */
    startedAt: string | null
    /** What the user should know besides the title; can be empty. */
    notes: string
    /** Called again when what it reads changes. Without it, the line does not open. */
    load?: () => Promise<Row[]>
    /** Where the files come from and go to. */
    folders?: Snippet
    /** Button at the end of the line. */
    action?: Snippet
  }
  let { title, startedAt, notes, load, folders, action }: Props = $props()

  const PAGE = 100

  let open = $state(false)
  let rows = $state.raw<Row[]>([])
  let limit = $state(PAGE)
  let error = $state('')

  $effect(() => {
    if (!open || !load) return
    // A slow answer must not replace a more recent one.
    let outdated = false
    load().then(
      (answer) => {
        if (outdated) return
        rows = answer
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })
</script>

{#snippet heading()}
  <strong>{title}</strong>
  <span class="date">{startedAt === null ? 'date inconnue' : localDateAndTime(startedAt)}</span>
  {#if folders}<span class="folders">{@render folders()}</span>{/if}
  {#if notes}<span class="notes">{notes}</span>{/if}
{/snippet}

<div class="line">
  {#if load}
    <details bind:open>
      <summary>{@render heading()}</summary>
      {#if error}
        <p role="alert">{error}</p>
      {:else}
        <table>
          <thead>
            <tr><th>Départ</th><th>Arrivée</th><th>Résultat</th></tr>
          </thead>
          <tbody>
            {#each rows.slice(0, limit) as row}
              <tr>
                <td>{row.source}</td>
                <td>{row.destination}</td>
                <td>{row.outcome}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if rows.length > limit}
          <button onclick={() => (limit += PAGE)}>
            Afficher plus ({count(rows.length - limit, 'fichier restant', 'fichiers restants')})
          </button>
        {/if}
      {/if}
    </details>
  {:else}
    <div class="closed">{@render heading()}</div>
  {/if}
  {@render action?.()}
</div>

<style>
  .line {
    display: flex;
    gap: 1rem;
    align-items: flex-start;
    padding: 0.9rem 1rem;
    border-radius: 12px;
    background: var(--surface);
  }

  details,
  .closed {
    flex: 1;
    min-width: 0;
  }

  /* As if it had the arrow of the lines that open. */
  .closed {
    padding-left: 1rem;
  }

  .closed .notes {
    padding-left: 0;
  }

  .line > :global(button),
  details button {
    background: var(--border);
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
