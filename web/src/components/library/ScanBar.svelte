<!-- Progress of the running scan, or result of the latest one. The reason of a
     failure can be long: the page shows it in its own banner. -->
<script lang="ts">
  import type { Status } from '../../lib/api'
  import { count } from '../../lib/text'

  interface Props {
    scan: Status['scan']
    onstart: () => void
    onstop: () => void
  }
  let { scan, onstart, onstop }: Props = $props()

  const progress = $derived(scan.progress)
  const last = $derived(scan.last)

  const result = $derived.by(() => {
    if (last?.outcome !== 'completed') return ''
    const changes = [
      last.added > 0 && count(last.added, 'nouveau', 'nouveaux'),
      last.modified > 0 && count(last.modified, 'modifié'),
      last.moved > 0 && count(last.moved, 'déplacé'),
    ].filter(Boolean)
    return changes.length > 0 ? `Fichiers : ${changes.join(', ')}` : 'Bibliothèque à jour'
  })
</script>

<div class="bar">
  {#if progress}
    <span role="status">
      {#if progress.phase === 'inventory'}
        Inventaire : {count(progress.found, 'photo trouvée', 'photos trouvées')}
      {:else if progress.phase === 'positions'}
        Positions : {progress.finished.toLocaleString('fr-FR')} sur {count(progress.total, 'photo')}
      {:else}
        Lecture : {progress.finished.toLocaleString('fr-FR')} sur {count(progress.total, 'photo')}
      {/if}
    </span>
    {#if progress.phase === 'inventory'}
      <progress aria-label="Inventaire"></progress>
    {:else}
      <progress
        max={progress.total}
        value={progress.finished}
        aria-label={progress.phase === 'positions' ? 'Recherche des positions' : 'Lecture des photos'}
      ></progress>
    {/if}
    <button onclick={onstop}>Arrêter</button>
  {:else}
    <span role="status">
      {#if last?.outcome === 'failed'}
        Scan impossible
      {:else if last?.outcome === 'interrupted'}
        Scan interrompu : il reprendra où il s'est arrêté
      {:else}
        {result}
      {/if}
    </span>
    <button onclick={onstart}>
      {last?.outcome === 'interrupted' ? 'Reprendre' : 'Actualiser'}
    </button>
  {/if}
</div>

<style>
  .bar {
    display: flex;
    /* Goes to the next line rather than covering its neighbours. */
    flex: 1 0 auto;
    align-items: center;
    justify-content: flex-end;
    gap: 0.75rem;
    color: var(--muted);
    font-size: 0.9rem;
  }

  progress {
    width: 10rem;
    accent-color: var(--accent);
  }
</style>
