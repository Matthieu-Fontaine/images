<!-- An icon with a ring that turns around it while something is being done. -->
<script lang="ts">
  import Icon, { type IconName } from './Icon.svelte'

  let { name, size = 20, active }: { name: IconName; size?: number; active: boolean } = $props()
</script>

<span class={{ active }}><Icon {name} {size} /></span>

<style>
  span {
    position: relative;
    display: flex;
    flex: none;
  }

  .active::after {
    position: absolute;
    inset: -6px;
    border: 2px solid currentColor;
    border-top-color: transparent;
    border-right-color: transparent;
    border-radius: 50%;
    content: '';
    animation: turn 1.2s linear infinite;
  }

  @keyframes turn {
    to {
      transform: rotate(1turn);
    }
  }

  /* The ring stays: it still says that something is being done. */
  @media (prefers-reduced-motion: reduce) {
    .active::after {
      animation: none;
    }
  }
</style>
