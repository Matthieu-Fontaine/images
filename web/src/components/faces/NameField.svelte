<!-- The name of a group, which becomes a field when clicked. -->
<script lang="ts">
  import { tick } from 'svelte'

  interface Props {
    name: string | null
    editing: boolean
    onedit: () => void
    /** Called with what was typed, even if it is the same name. */
    onname: (name: string) => void
    oncancel: () => void
  }
  let { name, editing, onedit, onname, oncancel }: Props = $props()

  let button = $state<HTMLButtonElement>()

  /** Leaving the field saves, except when it closes for another reason. */
  let closing = false

  function start(input: HTMLInputElement) {
    closing = false
    input.focus()
    input.select()
  }

  function close(end: () => void) {
    if (closing) return
    closing = true
    end()
  }

  function onkeydown(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
    if (event.key !== 'Enter' && event.key !== 'Escape') return
    // Not left to the rest of the page, which has its own use of these keys.
    event.stopPropagation()
    // Otherwise the same press would also answer the question that may open.
    event.preventDefault()
    const { value } = event.currentTarget
    close(event.key === 'Enter' ? () => onname(value) : oncancel)
    // The keyboard goes on from the same place, unless a question is asked.
    void tick().then(() => button?.focus())
  }
</script>

{#if editing}
  <input
    {@attach start}
    value={name ?? ''}
    placeholder="Prénom"
    aria-label="Nom"
    maxlength="100"
    autocomplete="off"
    spellcheck="false"
    {onkeydown}
    onblur={(event) => {
      const { value } = event.currentTarget
      close(() => onname(value))
    }}
  />
{:else}
  <button
    bind:this={button}
    class={{ none: name === null }}
    title={name === null ? undefined : 'Changer le nom'}
    onclick={onedit}
  >
    {name ?? 'Ajouter un nom'}
  </button>
{/if}

<style>
  button,
  input {
    box-sizing: border-box;
    max-width: 100%;
    min-height: 2rem;
    padding: 0.1rem 0.6rem;
    font: inherit;
    overflow-wrap: anywhere;
  }

  button {
    background: none;
  }

  .none {
    color: var(--accent);
    font-weight: 500;
  }

  input {
    width: var(--width, 9rem);
    border: 1px solid var(--accent);
    border-radius: 10px;
    background: var(--surface);
    color: inherit;
    text-align: inherit;
  }
</style>
