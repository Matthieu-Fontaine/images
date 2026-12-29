<!-- Phones plugged into the computer. The list follows what is plugged in, and
     asks nothing to the phones themselves. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { getPhones, type PluggedPhone } from '../../lib/api'

  let { busy, onanalyse }: { busy: boolean; onanalyse: (phone: string) => void } = $props()

  /** Quick enough for a phone that has just been plugged in. */
  const REFRESH_MS = 2_000

  /** Undefined until the first answer. */
  let phones = $state.raw<PluggedPhone[]>()
  let error = $state('')

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    let closed = false
    async function refresh() {
      try {
        phones = await getPhones()
        error = ''
      } catch (failure) {
        phones = []
        error = (failure as Error).message
      }
      // One request at a time, even if the answer is slow.
      if (!closed) timer = setTimeout(refresh, REFRESH_MS)
    }
    void refresh()
    return () => {
      closed = true
      clearTimeout(timer)
    }
  })
</script>

<h2>Un téléphone</h2>
{#if error}
  <p class="error">{error}</p>
{:else if phones && phones.length > 0}
  <ul aria-label="Téléphones branchés">
    {#each phones as phone (phone.id)}
      <li>
        <span>{phone.name}</span>
        <button class="primary" disabled={busy} onclick={() => onanalyse(phone.id)}>Analyser</button>
      </li>
    {/each}
  </ul>
  <p>
    Tout le téléphone est comparé à la bibliothèque, ce qui peut durer plusieurs minutes. Gardez-le
    déverrouillé. Rien n'y est jamais modifié.
  </p>
{:else if phones}
  <p>
    Branchez un téléphone Android en USB, déverrouillez-le et choisissez « Transfert de fichiers »
    sur son écran. Il apparaîtra ici.
  </p>
{/if}

<style>
  h2 {
    margin: 0 0 0.5rem;
    font-size: 1.1rem;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  ul {
    flex: none;
    margin: 0 0 0.5rem;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    margin-bottom: 0.4rem;
    padding: 0.35rem 0.4rem 0.35rem 0.9rem;
    border-radius: 10px;
    background: var(--side);
  }
</style>
