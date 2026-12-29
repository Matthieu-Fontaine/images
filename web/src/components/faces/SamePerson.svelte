<!-- Asked when the name typed is already that of another group. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import type { FaceGroup } from '../../lib/api'
  import { count, quoted } from '../../lib/text'
  import Face from './Face.svelte'

  interface Props {
    group: FaceGroup
    /** The one that has the name, and keeps it. */
    other: FaceGroup
    /** Joins them; an error is shown here. */
    onjoin: (group: FaceGroup, other: FaceGroup) => Promise<void>
    onrename: (group: FaceGroup) => void
    onclose: () => void
  }
  let { group, other, onjoin, onrename, onclose }: Props = $props()

  let dialog: HTMLDialogElement
  let busy = $state(false)
  let error = $state('')

  onMount(() => dialog.showModal())

  async function join() {
    busy = true
    error = ''
    try {
      await onjoin(group, other)
      dialog.close()
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      busy = false
    }
  }
</script>

<dialog class="question" bind:this={dialog} aria-labelledby="same-title" {onclose}>
  <h1 id="same-title">Est-ce la même personne&nbsp;?</h1>
  <p>
    Un groupe s'appelle déjà {quoted(other.name ?? '')}. Cela arrive par exemple quand quelqu'un a
    grandi. Une fois réunis, les deux groupes ne pourront pas encore être séparés.
  </p>
  <div class="both">
    {#each [group, other] as { number, portrait, photos } (number)}
      <div>
        <Face {portrait} />
        <span>{photos > 0 ? count(photos, 'photo') : 'Dans un autre dossier'}</span>
      </div>
    {/each}
  </div>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  <footer>
    <button
      disabled={busy}
      onclick={() => {
        dialog.close()
        onrename(group)
      }}
    >
      Non, choisir un autre nom
    </button>
    <button class="primary" disabled={busy} onclick={join}>Oui, les réunir</button>
  </footer>
</dialog>

<style>
  p {
    margin: 0;
  }

  .both {
    --size: 6rem;
    display: flex;
    justify-content: center;
    gap: 1.2rem;
    margin: 1.2rem 0 1rem;
  }

  .both div {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.4rem;
  }

  .both span {
    color: var(--muted);
    font-size: 0.88rem;
  }

  .error {
    color: var(--danger);
  }
</style>
