<!-- What takes the place of the groups while there are none. -->
<script lang="ts">
  import type { Snippet } from 'svelte'

  import Icon from '../layout/Icon.svelte'

  let { title, children }: { title: string; children: Snippet } = $props()
</script>

<div>
  <Icon name="face" size={56} />
  <h2>{title}</h2>
  {@render children()}
</div>

<style>
  div {
    max-width: 40rem;
    margin: 9vh auto 0;
    color: var(--muted);
    text-align: center;
  }

  h2 {
    margin: 1rem 0 0.5rem;
    color: var(--text);
    font-size: 1.3rem;
  }

  div :global(p) {
    margin: 0 0 1rem;
  }

  div :global(ul) {
    width: fit-content;
    margin: 0 auto 1.5rem;
    padding-left: 1.2rem;
    text-align: left;
  }

  div :global(code) {
    padding: 0.05rem 0.35rem;
    border-radius: 6px;
    background: var(--surface);
    color: var(--text);
    font-size: 0.92em;
    overflow-wrap: anywhere;
  }

  div :global(button) {
    color: var(--text);
  }

  div :global(button.primary) {
    color: var(--on-accent);
  }
</style>
