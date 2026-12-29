<!-- Phones plugged into the computer: each one introduces itself, and is only
     searched when the user asks for it. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { getPhoneCard, getPhones, type PhoneCard, type PluggedPhone } from '../../lib/api'
  import { fileSize } from '../../lib/text'

  let { busy, onanalyse }: { busy: boolean; onanalyse: (phone: string) => void } = $props()

  /** Quick enough for a phone that has just been plugged in. */
  const REFRESH_MS = 2_000

  /** Undefined until the first answer. */
  let phones = $state.raw<PluggedPhone[]>()
  /** By phone. */
  let cards = $state.raw<Record<string, PhoneCard>>({})
  let error = $state('')

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    let closed = false
    async function refresh() {
      try {
        const plugged = await getPhones()
        phones = plugged
        error = ''
        const known: Record<string, PhoneCard> = {}
        for (const { id } of plugged) {
          const card = cards[id]
          // Asked again until it is unlocked, then left alone.
          known[id] = card?.state === 'ready' ? card : await getPhoneCard(id)
        }
        // One that was unplugged is forgotten.
        cards = known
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
    {#each phones.map((phone) => ({ phone, card: cards[phone.id] })) as { phone, card } (phone.id)}
      <li>
        <div>
          <strong>{card?.state === 'ready' ? card.name : phone.name}</strong>
          {#if card?.state === 'ready'}
            <meter max={card.bytes_total} value={card.bytes_used} aria-label="Place utilisée"></meter>
            <small>{fileSize(card.bytes_used)} utilisés sur {fileSize(card.bytes_total)}</small>
          {:else if card}
            <small class="waiting" role="status">En attente : {card.reason}.</small>
          {:else}
            <small role="status">Connexion…</small>
          {/if}
        </div>
        <button
          class="primary"
          disabled={busy || card?.state !== 'ready'}
          onclick={() => onanalyse(phone.id)}
        >
          Rechercher les nouvelles photos
        </button>
      </li>
    {/each}
  </ul>
  <p>
    La recherche porte sur tout le téléphone et peut durer plusieurs minutes. Elle ne copie rien.
    Gardez-le déverrouillé. Rien n'y est jamais modifié.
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
    padding: 0.8rem 0.9rem;
    border-radius: 10px;
    background: var(--side);
  }

  li div {
    flex: 1;
  }

  li button {
    flex: none;
  }

  meter {
    display: block;
    width: 100%;
    height: 0.4rem;
    margin: 0.5rem 0 0.4rem;
    border: none;
    border-radius: 1rem;
    overflow: hidden;
    background: var(--surface-strong);
  }

  meter::-webkit-meter-inner-element {
    display: block;
  }

  meter::-webkit-meter-bar {
    height: 0.4rem;
    border: none;
    border-radius: 1rem;
    background: var(--surface-strong);
  }

  meter::-webkit-meter-optimum-value {
    background: var(--accent);
  }

  small {
    display: block;
    color: var(--muted);
  }

  .waiting {
    color: var(--warning);
  }
</style>
