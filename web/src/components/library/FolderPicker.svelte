<!-- Chooses the library. -->
<script lang="ts">
  import { chooseLibrary } from '../../lib/api'
  import DiskBrowser from './DiskBrowser.svelte'

  interface Props {
    onchosen: () => void
    /** Absent when there is no library to go back to. */
    oncancel?: (() => void) | undefined
  }
  let { onchosen, oncancel }: Props = $props()

  let error = $state('')
  let busy = $state(false)

  async function choose(path: string) {
    busy = true
    error = ''
    try {
      await chooseLibrary(path)
      onchosen()
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      busy = false
    }
  }
</script>

<div class="page">
  <h1>Choisir le dossier de photos</h1>
  <p>
    Ses sous-dossiers sont inclus. L'analyse lit seulement vos fichiers : rien n'est modifié,
    déplacé ni supprimé.
  </p>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <DiskBrowser action="Choisir" {busy} onchosen={choose} {oncancel} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    max-width: 44rem;
    height: 100%;
    margin: 0 auto;
    padding: 2rem 1rem;
  }

  h1 {
    margin: 0 0 0.5rem;
    font-size: 1.4rem;
  }

  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }
</style>
