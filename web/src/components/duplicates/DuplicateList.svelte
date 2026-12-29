<!-- Groups of strictly identical photos or videos. Only shows them: nothing is moved. -->
<script lang="ts">
  import { getDuplicates, type Duplicates, type Status } from '../../lib/api'
  import { incompleteReason } from '../../lib/duplicates'
  import { count, fileSize } from '../../lib/text'
  import ViewHeader from '../layout/ViewHeader.svelte'
  import DuplicateGroup from './DuplicateGroup.svelte'

  interface Props {
    scan: Status['scan']
    /** Changes when a scan ends. During a scan, the list stays still. */
    revision: number
  }
  let { scan, revision }: Props = $props()

  /** A library copied twice has too many groups to draw them all at once. */
  const PAGE = 100

  let duplicates = $state.raw<Duplicates | null>(null)
  let error = $state('')
  let limit = $state(PAGE)

  $effect(() => {
    void revision
    // A slow answer must not replace a more recent one.
    let outdated = false
    getDuplicates().then(
      (answer) => {
        if (outdated) return
        duplicates = answer
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })

  const groups = $derived(duplicates?.groups ?? [])
  const hidden = $derived(groups.length - limit)
  const reclaimable = $derived(groups.reduce((total, group) => total + group.reclaimable, 0))
  const warning = $derived(duplicates ? incompleteReason(scan, duplicates.unread) : '')
  const title = $derived(
    groups.length > 0
      ? `${count(groups.length, 'groupe')}, ${fileSize(reclaimable)} en trop`
      : 'Doublons',
  )
</script>

<ViewHeader
  {title}
  text="Photos et vidéos strictement identiques, quel que soit leur nom. Cet onglet les affiche seulement : aucun fichier n'est déplacé ni supprimé."
/>
<div class="page">
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if warning}
    <p class="warning" role="status">{warning}</p>
  {/if}
  {#if duplicates}
    {#if groups.length === 0}
      <p>Aucune photo ni vidéo en double{warning ? " trouvée pour l'instant" : ''}.</p>
    {:else}
      <ul>
        {#each groups.slice(0, limit) as group (group.hash)}
          <li><DuplicateGroup {group} {revision} /></li>
        {/each}
      </ul>
      {#if hidden > 0}
        <button class="more" onclick={() => (limit += PAGE)}>
          Afficher {count(Math.min(hidden, PAGE), 'groupe')} de plus sur {count(
            hidden,
            'restant',
          )}
        </button>
      {/if}
    {/if}
  {/if}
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
    max-width: 60rem;
    margin: 0 0 1rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  .warning {
    color: var(--warning);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 27rem), 1fr));
    gap: 1rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more {
    display: flex;
    margin: 1.25rem auto 0;
  }
</style>
