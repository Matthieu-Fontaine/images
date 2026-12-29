<!-- A face, in a circle. Its size is that of the text around it, times "--size". -->
<script lang="ts">
  import { portraitUrl, type Portrait } from '../../lib/api'
  import Icon from '../layout/Icon.svelte'

  /** Null for someone who is no longer in any photo. */
  let { portrait }: { portrait: Portrait | null } = $props()

  let broken = $state('')
  const address = $derived(portrait && portraitUrl(portrait))
</script>

<span>
  {#if address && address !== broken}
    <!-- Cut out of the original one by one: only those on screen are asked for. -->
    <img
      src={address}
      alt=""
      loading="lazy"
      decoding="async"
      draggable="false"
      onerror={() => (broken = address)}
    />
  {:else}
    <Icon name="face" size={32} />
  {/if}
</span>

<style>
  span {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: var(--size, 7.5rem);
    height: var(--size, 7.5rem);
    overflow: hidden;
    border-radius: 50%;
    background: var(--surface);
    color: var(--muted);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: filter 0.15s;
  }

  :global(button:hover) > span img {
    filter: brightness(1.12);
  }
</style>
