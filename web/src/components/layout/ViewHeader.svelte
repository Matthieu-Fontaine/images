<!-- Title of a screen, with its controls on the right. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  interface Props {
    title: string
    /** Above the title, such as the parent folders. */
    before?: Snippet
    /** Under the title. */
    text?: string
    children?: Snippet
  }
  let { title, before, text, children }: Props = $props()
</script>

<header>
  <div class="title">
    {@render before?.()}
    <h1>{title}</h1>
    {#if text}<p>{text}</p>{/if}
  </div>
  {#if children}<div class="controls">{@render children()}</div>{/if}
</header>

<style>
  header {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
    padding: 1rem 24px 0.6rem;
  }

  .title {
    flex: 1 1 14rem;
    min-width: 0;
  }

  h1 {
    overflow-wrap: anywhere;
  }

  p {
    max-width: 60rem;
    margin: 0.25rem 0 0;
    color: var(--muted);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1rem;
  }
</style>
