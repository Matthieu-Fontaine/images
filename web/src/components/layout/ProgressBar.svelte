<!-- How far a task has got. A light passes over the part that is done, so that a
     long task never looks stuck. -->
<script lang="ts">
  interface Props {
    label: string
    max?: number | undefined
    /** Without it, the duration is unknown and the browser moves the bar itself. */
    value?: number | undefined
  }
  let { label, max, value }: Props = $props()

  const share = $derived(max && value !== undefined ? Math.min(1, value / max) : 0)
</script>

<div>
  <progress {max} {value} aria-label={label}></progress>
  <span style:width="{share * 100}%"></span>
</div>

<style>
  div {
    position: relative;
    display: flex;
    overflow: hidden;
    border-radius: 1rem;
  }

  progress {
    width: 100%;
  }

  span {
    position: absolute;
    inset: 0 auto 0 0;
    overflow: hidden;
  }

  /* Only moved: the browser does it without drawing the page again. */
  span::after {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent, rgb(255 255 255 / 0.6), transparent);
    content: '';
    animation: pass 2s linear infinite;
  }

  @keyframes pass {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(100%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    span {
      display: none;
    }
  }
</style>
