<!-- Files of the sources left out, folded: there can be many. -->
<script lang="ts">
  import type { Problem } from '../../lib/api'
  import { count } from '../../lib/text'

  let { title, problems }: { title: string; problems: Problem[] } = $props()

  /** Drawing thousands of lines would freeze the page. */
  const SHOWN = 200
</script>

{#if problems.length > 0}
  <details>
    <summary>{title}</summary>
    <ul>
      {#each problems.slice(0, SHOWN) as { path, reason }}
        <li>{path}<small>{reason}</small></li>
      {/each}
    </ul>
    {#if problems.length > SHOWN}
      <p>Et {count(problems.length - SHOWN, 'autre')}.</p>
    {/if}
  </details>
{/if}

<style>
  details {
    margin: 0 0 1rem;
  }

  summary {
    color: var(--warning);
    cursor: pointer;
  }

  ul {
    max-height: 16rem;
    margin: 0.5rem 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    padding: 0.4rem 0;
    border-bottom: 1px solid var(--border);
    overflow-wrap: anywhere;
  }

  small {
    display: block;
    color: var(--muted);
  }

  p {
    margin: 0;
    color: var(--muted);
  }
</style>
