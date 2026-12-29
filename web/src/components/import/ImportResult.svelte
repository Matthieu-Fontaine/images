<!-- What an import did. The user may erase the source because of this page, so it
     says plainly when something was left behind. -->
<script lang="ts">
  import type { IgnoredFiles, ImportReport, Problem } from '../../lib/api'
  import { copiedCount, ignoredFiles, isComplete } from '../../lib/import'
  import { contents, count, quoted } from '../../lib/text'
  import FileProblems from './FileProblems.svelte'

  interface Props {
    report: ImportReport
    /** What the analysis had left out. */
    ignored: IgnoredFiles[]
    problems: Problem[]
    onopen: (folder: string) => void
    onclose: () => void
  }
  let { report, ignored, problems, onopen, onclose }: Props = $props()

  const copied = $derived(copiedCount(report))
  const leftOut = $derived(ignored.length > 0 || problems.length > 0)
</script>

<h2>
  {#if copied > 0}
    {contents(copied, report.videos)} dans {quoted(report.folder)}
  {:else}
    Aucun fichier copié
  {/if}
</h2>
{#if report.stopped !== null}
  <p class="warning" role="alert">
    Arrêt avant la fin : {report.stopped}. Il reste {count(report.remaining, 'fichier')} à copier.
    Relancez une analyse pour continuer : ce qui est déjà copié sera reconnu.
  </p>
{/if}
<FileProblems
  title={count(report.refused.length, 'fichier non copié', 'fichiers non copiés')}
  problems={report.refused}
/>
{#if isComplete(report)}
  <p>Chaque copie a été relue et comparée à l'original. Les sources n'ont pas été modifiées.</p>
{:else}
  <p class="warning">
    N'effacez pas la source : certaines de ses photos ou vidéos ne sont pas dans la bibliothèque.
  </p>
{/if}
{#if leftOut}
  <p class="warning">
    Avant d'effacer la source, vérifiez ce qui n'a pas été
    copié{ignored.length > 0 ? ` : ${ignoredFiles(ignored)}` : ''}.
  </p>
  <FileProblems title={count(problems.length, 'fichier illisible', 'fichiers illisibles')} {problems} />
{/if}
<footer>
  <button onclick={onclose}>Nouvelle importation</button>
  {#if copied > 0}
    <button class="primary" onclick={() => onopen(report.folder)}>Voir le dossier</button>
  {/if}
</footer>

<style>
  h2 {
    margin: 0 0 1rem;
    font-size: 1.2rem;
    overflow-wrap: anywhere;
  }

  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  .warning {
    color: var(--warning);
  }

  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
