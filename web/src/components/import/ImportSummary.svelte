<!-- What the analysis found, before the user decides. Nothing is copied yet. -->
<script lang="ts">
  import type { ImportSummary } from '../../lib/api'
  import { ignoredCount, ignoredFiles, newCount, setAside, tallied, talliedCount } from '../../lib/import'
  import { contents, count, fileSize } from '../../lib/text'
  import FileProblems from './FileProblems.svelte'

  interface Props {
    sources: string[]
    summary: ImportSummary
    busy: boolean
    onconfirm: () => void
    onclose: () => void
  }
  let { sources, summary, busy, onconfirm, onclose }: Props = $props()

  /** Drawing thousands of lines would freeze the page. */
  const SHOWN = 200

  const found = $derived(newCount(summary))
  const ignored = $derived(ignoredCount(summary.ignored))
  const aside = $derived(setAside(summary))
</script>

<h2>
  {#if found > 0}
    {tallied(summary, 'new')} à importer, {fileSize(summary.bytes_to_copy)}
  {:else}
    Rien de nouveau à importer
  {/if}
</h2>
<p class="sources">Depuis {sources.join(', ')}</p>

<ul>
  {#if talliedCount(summary, 'present') > 0}
    <li>Déjà dans la bibliothèque : {tallied(summary, 'present')}.</li>
  {/if}
  {#if talliedCount(summary, 'repeated') > 0}
    <li>En double dans les sources : {tallied(summary, 'repeated')}. Un seul exemplaire sera copié.</li>
  {/if}
  {#if aside}
    <li>Laissés de côté, car gérés par Android : {aside}.</li>
  {/if}
  {#if ignored > 0}
    <li class="warning">
      Ne seront pas copiés, car l'application ne les gère pas : {ignoredFiles(summary.ignored)}.
    </li>
  {/if}
</ul>
{#if summary.folders.length > 0}
  <details open={summary.folders.length <= 8}>
    <summary>Où sont les nouveaux fichiers : {count(summary.folders.length, 'dossier')}</summary>
    <ul class="folders">
      {#each summary.folders.slice(0, SHOWN) as { folder, photos, videos }}
        <li><span>{folder}</span><span>{contents(photos + videos, videos)}</span></li>
      {/each}
    </ul>
    {#if summary.folders.length > SHOWN}
      <p>Et {count(summary.folders.length - SHOWN, 'autre')}.</p>
    {/if}
  </details>
{/if}
<FileProblems
  title="{count(summary.problems.length, 'problème')} de lecture : à vérifier avant d'effacer la source"
  problems={summary.problems}
/>

{#if found > 0}
  <p>
    Les fichiers seront copiés dans un nouveau dossier « Import », daté d'aujourd'hui, avec leurs
    sous-dossiers. Rien n'est écrasé, et les sources ne sont pas modifiées.
  </p>
{/if}
<footer>
  <button onclick={onclose}>{found > 0 ? 'Annuler' : 'Retour'}</button>
  {#if found > 0}
    <button class="primary" disabled={busy} onclick={onconfirm}>
      Importer {count(found, 'fichier')}
    </button>
  {/if}
</footer>

<style>
  h2 {
    margin: 0 0 0.25rem;
    font-size: 1.2rem;
  }

  p {
    color: var(--muted);
  }

  .sources {
    margin: 0;
    overflow-wrap: anywhere;
  }

  ul {
    margin: 1rem 0;
    padding-left: 1.2rem;
  }

  li {
    margin: 0.4rem 0;
  }

  .warning {
    color: var(--warning);
  }

  details {
    margin: 0 0 1rem;
  }

  summary {
    cursor: pointer;
  }

  .folders {
    max-height: 16rem;
    margin: 0.5rem 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .folders li {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    margin: 0;
    padding: 0.4rem 0;
    border-bottom: 1px solid var(--border);
    color: var(--muted);
  }

  .folders span:first-child {
    overflow-wrap: anywhere;
  }

  .folders span:last-child {
    flex: none;
  }

  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.25rem;
  }
</style>
