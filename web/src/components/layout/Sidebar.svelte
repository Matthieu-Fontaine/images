<!-- The menu: what is for looking at photos, then what is for looking after them. -->
<script lang="ts" module>
  export type View =
    | 'timeline'
    | 'folders'
    | 'map'
    | 'faces'
    | 'import'
    | 'duplicates'
    | 'history'
    | 'problems'
</script>

<script lang="ts">
  import type { Snippet } from 'svelte'

  import type { IconName } from './Icon.svelte'
  import RunningLight from './RunningLight.svelte'
  import Working from './Working.svelte'

  interface Props {
    view: View
    /** Name of the import tab, which gives the progress of a copy. */
    importLabel: string
    /** Same, for the search for faces. */
    facesLabel: string
    /** Whether something is being done in a tab, which may not be the open one. */
    working: (view: View) => boolean
    problems: number
    /** Whether the application answers. */
    answering: boolean
    onopen: (view: View) => void
    /** Under the menu: the library and its scan. */
    children: Snippet
  }
  let { view, importLabel, facesLabel, working, problems, answering, onopen, children }: Props = $props()
</script>

{#snippet item(target: View, icon: IconName, label: string, number?: number)}
  <button
    class="item"
    title={label}
    aria-current={view === target ? 'page' : undefined}
    onclick={() => onopen(target)}
  >
    <Working name={icon} active={working(target)} />
    <span class="label">{label}</span>
    {#if number}<span class="number">{number.toLocaleString('fr-FR')}</span>{/if}
  </button>
{/snippet}

<div class="side">
  <nav aria-label="Menu">
    <h2>Regarder</h2>
    {@render item('timeline', 'timeline', 'Chronologie')}
    {@render item('folders', 'folder', 'Dossiers')}
    {@render item('map', 'map', 'Carte')}
    {@render item('faces', 'face', facesLabel)}
    <h2>Entretenir</h2>
    {@render item('import', 'import', importLabel)}
    {@render item('duplicates', 'duplicates', 'Doublons')}
    {@render item('history', 'history', 'Historique')}
    {#if problems > 0 || view === 'problems'}
      {@render item('problems', 'problem', 'Problèmes', problems)}
    {/if}
  </nav>
  <div class="bottom">
    <RunningLight {answering} />
    {@render children()}
  </div>
</div>

<style>
  .side {
    display: flex;
    flex: none;
    flex-direction: column;
    justify-content: space-between;
    gap: 1rem;
    box-sizing: border-box;
    width: 14rem;
    padding: 0.75rem;
    overflow-y: auto;
    background: var(--side);
  }

  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .bottom {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  h2 {
    margin: 1.25rem 0.75rem 0.4rem;
    color: var(--muted);
    font-size: 0.88rem;
    font-weight: 400;
  }

  h2:first-child {
    margin-top: 0.5rem;
  }

  .item {
    justify-content: flex-start;
    gap: 0.75rem;
    min-height: 2.75rem;
    padding: 0 0.75rem;
    background: none;
    font-weight: 500;
    text-align: left;
  }

  .item:hover {
    background: var(--surface);
  }

  .item[aria-current] {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .label {
    flex: 1;
  }

  .number {
    color: var(--muted);
    font-size: 0.88rem;
  }

  .item[aria-current] .number {
    color: inherit;
  }

  /* Symbols alone: the photos need the room. */
  @media (max-width: 900px) {
    .side {
      width: 4.25rem;
    }

    h2 {
      height: 1px;
      margin: 0.6rem 0.5rem;
      overflow: hidden;
      background: var(--border);
      color: transparent;
    }

    h2:first-child {
      display: none;
    }

    .item {
      justify-content: center;
      padding: 0;
    }

    .label,
    .number {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }
</style>
