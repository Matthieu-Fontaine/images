<!-- How far the search for faces has got. -->
<script lang="ts">
  import { untrack } from 'svelte'

  import type { FaceAnalysis } from '../../lib/api'
  import { analysisPercent } from '../../lib/faces'
  import { pace, remaining, withSample, type Sample } from '../../lib/pace'
  import { count, countOf } from '../../lib/text'
  import ProgressBar from '../layout/ProgressBar.svelte'
  import LatestFaces from './LatestFaces.svelte'

  interface Props {
    /** A new object at each answer of the server. */
    analysis: Extract<FaceAnalysis, { state: 'running' | 'grouping' }>
    /** Groups are already shown under this. */
    known: boolean
    onstop: () => void
  }
  let { analysis, known, onstop }: Props = $props()

  let samples = $state.raw<Sample[]>([])
  // Runs at each answer, even if nothing has moved: the pace must then go down.
  $effect(() => {
    if (analysis.state !== 'running' || analysis.total === 0) return
    const sample = { at: Date.now(), done: analysis.finished }
    untrack(() => (samples = withSample(samples, sample)))
  })

  /** Until the server has finished the photo it was looking at. */
  let stopping = $state(false)

  const facts = $derived.by(() => {
    if (analysis.state === 'grouping') return 'Les visages qui se ressemblent sont réunis.'
    const { finished, total, faces } = analysis
    if (total === 0) return 'Préparation…'
    return [
      finished === total ? count(total, 'photo') : countOf(finished, total, 'photo'),
      count(faces, 'visage trouvé', 'visages trouvés'),
      remaining(total - finished, pace(samples)),
    ]
      .filter(Boolean)
      .join(' · ')
  })
  const title = $derived.by(() => {
    if (analysis.state === 'grouping') return 'Regroupement des visages'
    return known ? 'Recherche des visages dans les nouvelles photos' : 'Recherche des visages'
  })
</script>

<section aria-label={title}>
  <div class="line">
    <strong>{title}</strong>
    <span>{analysisPercent(analysis)}</span>
    <button
      disabled={stopping}
      onclick={() => {
        stopping = true
        onstop()
      }}
    >
      {stopping ? 'Arrêt…' : 'Arrêter'}
    </button>
  </div>
  <div class="bar">
    {#if analysis.state === 'running' && analysis.total > 0}
      <ProgressBar label="Photos analysées" max={analysis.total} value={analysis.finished} />
    {:else}
      <ProgressBar label={title} />
    {/if}
  </div>
  <p>{facts}</p>
  {#if analysis.state === 'running' && analysis.total > 0}
    <LatestFaces latest={analysis.latest} />
  {/if}
</section>

<style>
  section {
    margin-top: 0.4rem;
    padding: 1rem 1.25rem;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: var(--side);
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 1rem;
  }

  strong {
    flex: 1;
  }

  /* The figures change every second: they must not shake. */
  span,
  p {
    font-variant-numeric: tabular-nums;
  }

  .bar {
    margin: 0.8rem 0 0.5rem;
  }

  p {
    margin: 0;
    color: var(--muted);
    font-size: 0.92rem;
  }
</style>
