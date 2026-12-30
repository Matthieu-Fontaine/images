<!-- Faces found by the search, the latest first, arriving one by one. -->
<script lang="ts" module>
  import type { Portrait } from '../../lib/api'

  /** Found again after another tab. */
  let shown = $state.raw<Portrait[]>([])
</script>

<script lang="ts">
  import { onMount } from 'svelte'

  import { withLatest } from '../../lib/faces'
  import Face from './Face.svelte'

  /** Null until a face is found. */
  let { latest }: { latest: Portrait | null } = $props()

  /** Each face is cut out of its original photo: more often would slow the search. */
  const EVERY_MS = 3_000

  onMount(() => {
    // The start of another search, maybe in another folder.
    if (!latest) shown = []
    const add = () => (shown = withLatest(shown, latest))
    add()
    const timer = setInterval(add, EVERY_MS)
    return () => clearInterval(timer)
  })
</script>

{#if shown.length > 0}
  <div aria-hidden="true">
    {#each shown as portrait (`${portrait.photo} ${portrait.frame.left} ${portrait.frame.top}`)}
      <span><Face {portrait} /></span>
    {/each}
  </div>
{/if}

<style>
  /* As many as the width allows. */
  div {
    display: flex;
    gap: 0.65rem;
    margin-top: 0.8rem;
    overflow: hidden;
    --size: 4rem;
  }

  span {
    flex: none;
    width: var(--size);
    animation: arrive 0.5s ease-out;
  }

  @keyframes arrive {
    from {
      width: 0;
      margin-right: -0.65rem;
      opacity: 0;
      transform: scale(0.4);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    span {
      animation: none;
    }
  }
</style>
