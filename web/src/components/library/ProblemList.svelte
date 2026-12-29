<!-- Files that could not be read, or that are damaged. -->
<script lang="ts">
  import { getProblems, type Problem } from '../../lib/api'
  import ViewHeader from '../layout/ViewHeader.svelte'

  let { revision }: { revision: number } = $props()

  let problems = $state.raw<Problem[]>([])
  let error = $state('')

  $effect(() => {
    void revision
    getProblems().then(
      (answer) => {
        problems = answer
        error = ''
      },
      (failure: Error) => (error = failure.message),
    )
  })
</script>

<ViewHeader
  title="Problèmes"
  text="Ces fichiers sont restés à leur place et n'ont pas été modifiés."
/>
<div class="page">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <table>
    <thead>
      <tr><th>Fichier</th><th>Problème</th></tr>
    </thead>
    <tbody>
      {#each problems as problem}
        <tr>
          <td>{problem.path || 'Dossier de la bibliothèque'}</td>
          <td>{problem.reason}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>

<style>
  .page {
    box-sizing: border-box;
    flex: 1;
    min-height: 0;
    padding: 0.75rem 24px 1.5rem;
    overflow-y: auto;
  }

  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.6rem 0.75rem 0.6rem 0;
    border-bottom: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
    overflow-wrap: anywhere;
  }

  th {
    color: var(--muted);
    font-weight: 500;
  }
</style>
