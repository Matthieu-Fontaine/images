<!-- Asks who is on the photos taken out of a group. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { cleanName } from '../../lib/faces'
  import { count, quoted } from '../../lib/text'

  interface Props {
    /** How many are taken out. */
    photos: number
    /** Name of the group they leave. */
    from: string | null
    /** Names already given, to choose from. */
    people: string[]
    /** An error is shown here. */
    ongive: (name: string) => Promise<void>
    onclose: () => void
  }
  let { photos, from, people, ongive, onclose }: Props = $props()

  let dialog: HTMLDialogElement
  let typed = $state('')
  let busy = $state(false)
  let error = $state('')
  const name = $derived(cleanName(typed))

  onMount(() => dialog.showModal())

  async function give(event: SubmitEvent) {
    event.preventDefault()
    if (name.toLowerCase() === from?.toLowerCase()) {
      error = `Ces photos sont déjà dans le groupe ${quoted(from)}.`
      return
    }
    busy = true
    error = ''
    try {
      await ongive(name)
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      busy = false
    }
  }
</script>

<dialog class="question" bind:this={dialog} aria-labelledby="who-title" {onclose}>
  <form onsubmit={give}>
    <h1 id="who-title">Qui est-ce&nbsp;?</h1>
    <p>
      {count(photos, 'photo quittera', 'photos quitteront')}
      {from === null ? 'ce groupe' : quoted(from)} pour rejoindre cette personne.
    </p>
    <!-- svelte-ignore a11y_autofocus -->
    <input
      autofocus
      bind:value={typed}
      oninput={() => (error = '')}
      placeholder="Prénom"
      aria-label="Nom"
      list="people"
      maxlength="100"
      autocomplete="off"
      spellcheck="false"
    />
    <datalist id="people">
      {#each people as person (person)}<option value={person}></option>{/each}
    </datalist>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <footer>
      <button type="button" disabled={busy} onclick={() => dialog.close()}>Annuler</button>
      <button class="primary" disabled={busy || name === ''}>Valider</button>
    </footer>
  </form>
</dialog>

<style>
  p {
    margin: 0 0 1rem;
  }

  input {
    box-sizing: border-box;
    width: 100%;
    min-height: 2.5rem;
    padding: 0.3rem 0.8rem;
    border: 1px solid var(--accent);
    border-radius: 10px;
    background: var(--surface);
    color: inherit;
    font: inherit;
  }

  .error {
    margin: 0.75rem 0 0;
    color: var(--danger);
  }
</style>
