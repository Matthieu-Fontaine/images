<!-- Says whether the application is running. The colour is never alone: the text
     says the same, aloud only when the menu is narrow. -->
<script lang="ts">
  import Icon from './Icon.svelte'

  let { answering }: { answering: boolean } = $props()
</script>

<p
  role="status"
  title={answering
    ? 'Application lancée'
    : "Application arrêtée. Relancez-la : la page se reconnectera toute seule."}
>
  <Icon name="server" size={18} />
  <span class={['light', { stopped: !answering }]}></span>
  <span class="label">{answering ? 'Application lancée' : 'Application arrêtée'}</span>
</p>

<style>
  p {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    margin: 0;
    padding: 0 0.75rem;
    color: var(--muted);
    font-size: 0.88rem;
  }

  .light {
    flex: none;
    width: 0.6rem;
    height: 0.6rem;
    border-radius: 50%;
    background: var(--running);
  }

  .stopped {
    background: var(--stopped);
  }

  .stopped + .label {
    color: var(--text);
  }

  @media (max-width: 900px) {
    p {
      justify-content: center;
      padding: 0;
    }

    .label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }
</style>
