<!-- The circle that says whether a photo, or a whole group, is selected. -->
<script lang="ts">
  import Icon from '../layout/Icon.svelte'

  let { checked }: { checked: boolean } = $props()
</script>

<span class={{ checked }} aria-hidden="true">
  {#if checked}<Icon name="check" size={16} />{/if}
</span>

<style>
  span {
    display: grid;
    flex: none;
    box-sizing: border-box;
    width: 1.5rem;
    height: 1.5rem;
    border: 2px solid white;
    border-radius: 50%;
    background: rgb(8 9 11 / 0.45);
    place-items: center;
  }

  .checked {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
