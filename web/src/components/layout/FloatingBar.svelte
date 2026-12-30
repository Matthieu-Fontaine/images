<!-- Floats over the bottom of the photos: what is selected, and what can be done. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  let { children }: { children: Snippet } = $props()
</script>

<div class="bar">{@render children()}</div>

<style>
  /* Light over dark: it must stand out from the photos behind it. */
  .bar {
    position: absolute;
    bottom: 1.25rem;
    left: 50%;
    z-index: 3;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    box-sizing: border-box;
    width: max-content;
    max-width: calc(100% - 2rem);
    padding: 0.6rem 0.6rem 0.6rem 1.25rem;
    border-radius: 16px;
    background: var(--text);
    color: var(--background);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.55);
    translate: -50% 0;
  }

  .bar :global(span) {
    flex: 0 1 auto;
    margin-right: 0.75rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .bar :global(button:not(.primary)) {
    background: rgb(0 0 0 / 0.08);
  }

  .bar :global(button.icon:not(.primary)) {
    background: none;
  }
</style>
