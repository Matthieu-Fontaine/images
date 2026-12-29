<!-- Chooses the folders to import from. -->
<script lang="ts">
  import { withSource } from '../../lib/import'
  import DiskBrowser from '../library/DiskBrowser.svelte'

  interface Props {
    sources: string[]
    busy: boolean
    onanalyse: () => void
  }
  let { sources = $bindable(), busy, onanalyse }: Props = $props()
</script>

<p>
  Disque dur, clé USB ou carte SD : ajoutez un ou plusieurs dossiers, sous-dossiers compris.
  L'analyse dira ce qui est nouveau avant toute copie. Les sources ne sont jamais modifiées.
</p>

{#if sources.length > 0}
  <ul aria-label="Dossiers à importer">
    {#each sources as source (source)}
      <li>
        <span>{source}</span>
        <button
          aria-label="Retirer {source} de la liste"
          onclick={() => (sources = sources.filter((other) => other !== source))}
        >
          Retirer
        </button>
      </li>
    {/each}
  </ul>
  <div class="next">
    <button class="primary" disabled={busy} onclick={onanalyse}>Analyser</button>
  </div>
{/if}

<DiskBrowser
  action="Ajouter"
  primary={sources.length === 0}
  onchosen={(path) => (sources = withSource(sources, path))}
/>

<style>
  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  ul {
    /* Leaves room to browse, however many folders are chosen. */
    flex: none;
    max-height: 9rem;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: 0.4rem;
    padding: 0.35rem 0.4rem 0.35rem 0.9rem;
    border-radius: 10px;
    background: var(--side);
  }

  li span {
    overflow-wrap: anywhere;
  }

  .next {
    display: flex;
    justify-content: flex-end;
    margin: 1rem 0 1.5rem;
  }
</style>
