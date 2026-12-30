<!-- Room taken on the disk by the photos, the videos and the application. -->
<script lang="ts">
  import { getStorage, type Storage } from '../../lib/api'
  import { fileSize } from '../../lib/text'
  import { applicationDetails, applicationSize } from '../../lib/totals'

  interface Props {
    /** Changes when files may have come or gone. */
    revision: number
    /** Something is being done, which makes the application take more room. */
    working: boolean
  }
  let { revision, working }: Props = $props()

  const EVERY_MS = 60_000

  let storage = $state.raw<Storage | null>(null)

  const application = $derived(storage ? applicationSize(storage) : 0)

  $effect(() => {
    void revision
    let outdated = false
    const load = () =>
      getStorage().then(
        (answer) => {
          if (!outdated) storage = answer
        },
        // Without an answer, the latest sizes stay.
        () => {},
      )
    void load()
    const timer = working ? setInterval(load, EVERY_MS) : undefined
    return () => {
      outdated = true
      clearInterval(timer)
    }
  })
</script>

{#if storage}
  <dl>
    <dt>Photos</dt>
    <dd>{fileSize(storage.photos)}</dd>
    <dt>Vidéos</dt>
    <dd>{fileSize(storage.videos)}</dd>
    <dt title={applicationDetails(storage)}>Application</dt>
    <dd title={applicationDetails(storage)}>{fileSize(application)}</dd>
    <dt class="total">Total</dt>
    <dd class="total">{fileSize(storage.photos + storage.videos + application)}</dd>
  </dl>
{/if}

<style>
  dl {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 0.1rem 0.5rem;
    margin: 0;
    padding: 0.5rem 0;
    border-top: 1px solid var(--border);
    border-bottom: 1px solid var(--border);
    color: var(--muted);
  }

  dd {
    margin: 0;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }

  .total {
    color: var(--text);
    font-weight: 600;
  }

  /* The menu is too narrow for figures. */
  @media (max-width: 900px) {
    dl {
      display: none;
    }
  }
</style>
