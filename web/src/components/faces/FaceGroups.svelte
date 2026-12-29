<!-- Every group: those with a name, those to name, then the faces alone. -->
<script lang="ts" module>
  /** What the user has unfolded, found again after looking at a group. */
  export interface Unfolded {
    /** Groups to name, beyond those shown at first. */
    more: number
    alone: boolean
    moreAlone: number
    scrollTop: number
  }

  export const folded = (): Unfolded => ({ more: 0, alone: false, moreAlone: 0, scrollTop: 0 })
</script>

<script lang="ts">
  import { onMount, type Snippet } from 'svelte'

  import type { FaceGroup } from '../../lib/api'
  import { firstShown, splitGroups } from '../../lib/faces'
  import { count } from '../../lib/text'
  import Face from './Face.svelte'
  import FaceCard from './FaceCard.svelte'

  interface Props {
    groups: FaceGroup[]
    /** Number of the group whose name is being typed. */
    editing: number | undefined
    unfolded: Unfolded
    /** Above the groups, and scrolls with them. */
    before: Snippet
    onopen: (group: FaceGroup) => void
    /** A face alone, whose photo is shown. */
    onphoto: (group: FaceGroup) => void
    onname: (group: FaceGroup, name: string) => void
  }
  let {
    groups,
    editing = $bindable(),
    unfolded = $bindable(),
    before,
    onopen,
    onphoto,
    onname,
  }: Props = $props()

  /** Drawing thousands of faces at once would freeze the page. */
  const PAGE = 200

  const { named, toName, alone } = $derived(splitGroups(groups))
  const shown = $derived(firstShown(toName) + unfolded.more)
  const next = $derived(Math.min(PAGE, toName.length - shown))
  const nextAlone = $derived(Math.min(PAGE, alone.length - PAGE - unfolded.moreAlone))

  let page: HTMLElement
  onMount(() => {
    page.scrollTop = unfolded.scrollTop
  })
</script>

{#snippet cards(groups: FaceGroup[])}
  <ul>
    {#each groups as group (group.number)}
      <FaceCard
        {group}
        editing={editing === group.number}
        onopen={() => onopen(group)}
        onedit={() => (editing = group.number)}
        onname={(name) => onname(group, name)}
        oncancel={() => (editing = undefined)}
      />
    {/each}
  </ul>
{/snippet}

<div
  class="page"
  bind:this={page}
  onscroll={(event) => (unfolded.scrollTop = event.currentTarget.scrollTop)}
>
  {@render before()}

  {#if named.length > 0}
    <h2>Avec un nom <small>{named.length.toLocaleString('fr-FR')}</small></h2>
    {@render cards(named)}
  {/if}

  {#if toName.length > 0}
    <h2>
      À nommer <small>{count(toName.length, 'groupe')}, du plus grand au plus petit</small>
    </h2>
    {@render cards(toName.slice(0, shown))}
    {#if next > 0}
      <button class="more" onclick={() => (unfolded.more += PAGE)}>
        {next === 1 ? 'Afficher le suivant' : `Afficher les ${next} suivants`}
      </button>
    {/if}
  {/if}

  {#if alone.length > 0}
    <details bind:open={unfolded.alone}>
      <summary>
        <strong>{count(alone.length, 'visage seul', 'visages seuls')}</strong>
        <span>
          · {alone.length === 1 ? 'il ne ressemble' : 'ils ne ressemblent'} à aucun autre
        </span>
      </summary>
      {#if unfolded.alone}
        <div class="alone">
          {#each alone.slice(0, PAGE + unfolded.moreAlone) as group (group.number)}
            <button aria-label="Voir la photo" onclick={() => onphoto(group)}>
              <Face portrait={group.portrait} />
            </button>
          {/each}
        </div>
        {#if nextAlone > 0}
          <button onclick={() => (unfolded.moreAlone += PAGE)}>
            {nextAlone === 1 ? 'Afficher le suivant' : `Afficher les ${nextAlone} suivants`}
          </button>
        {/if}
      {/if}
    </details>
  {/if}
</div>

<style>
  .page {
    box-sizing: border-box;
    flex: 1;
    min-height: 0;
    padding: 0 24px 2.5rem;
    overflow-y: auto;
  }

  h2 {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 0.6rem;
    margin: 1.4rem 0 0.8rem;
    font-size: 1.05rem;
    font-weight: 600;
  }

  h2 small,
  summary span {
    color: var(--muted);
    font-size: 0.88rem;
    font-weight: 400;
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
    gap: 1.4rem 0.75rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more {
    margin-top: 1.4rem;
  }

  details {
    margin-top: 1.8rem;
    border-top: 1px solid var(--border);
  }

  summary {
    padding: 1rem 0;
    cursor: pointer;
  }

  .alone {
    --size: 4rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    padding: 0.25rem 0 1rem;
  }

  .alone button {
    min-height: 0;
    padding: 0;
    border: none;
    border-radius: 50%;
  }
</style>
