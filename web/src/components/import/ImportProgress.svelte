<!-- How far the comparison or the copy has got: as a whole, then for the file
     being read. A single video can take minutes. -->
<script lang="ts">
  import { untrack } from 'svelte'

  import type { CurrentFile } from '../../lib/api'
  import { pace, percent, remaining, withSample, type Sample } from '../../lib/pace'
  import { countOf, fileSize } from '../../lib/text'

  interface Props {
    label: string
    finished: number
    total: number
    bytesDone: number
    bytesTotal: number
    file: CurrentFile | null
    /** What happens to this file: "Lecture", "Copie"... */
    action: string
  }
  let { label, finished, total, bytesDone, bytesTotal, file, action }: Props = $props()

  let samples = $state.raw<Sample[]>([])
  // Runs at each answer of the server, even if nothing has moved: the pace must
  // then go down.
  $effect(() => {
    void file
    const sample = { at: Date.now(), bytes: bytesDone }
    untrack(() => (samples = withSample(samples, sample)))
  })

  const speed = $derived(pace(samples))
  const facts = $derived(
    [
      speed === null ? 'calcul du débit…' : `${fileSize(speed)}/s`,
      remaining(bytesTotal - bytesDone, speed),
    ].filter(Boolean),
  )
</script>

<section>
  <h3><span>Total</span><span>{percent(bytesDone, bytesTotal)}&nbsp;%</span></h3>
  <progress max={bytesTotal} value={bytesDone} aria-label={label}></progress>
  <p>{fileSize(bytesDone)} sur {fileSize(bytesTotal)} · {countOf(finished, total, 'fichier')}</p>
  <p class="pace">{facts.join(' · ')}</p>
</section>

{#if file}
  <section>
    <h3>
      <span>{action}</span><span>{percent(file.bytes_done, file.bytes_total)}&nbsp;%</span>
    </h3>
    <progress max={file.bytes_total} value={file.bytes_done} aria-label="Fichier en cours"></progress>
    <p class="path">{file.path}</p>
    <p>{fileSize(file.bytes_done)} sur {fileSize(file.bytes_total)}</p>
  </section>
{/if}

<style>
  section {
    margin-bottom: 1.25rem;
  }

  h3 {
    display: flex;
    justify-content: space-between;
    margin: 0 0 0.4rem;
    font-size: 1rem;
  }

  /* The figures change every second: they must not shake. */
  h3 span:last-child,
  p {
    font-variant-numeric: tabular-nums;
  }

  progress {
    width: 100%;
  }

  p {
    margin: 0.3rem 0 0;
    color: var(--muted);
  }

  .pace {
    color: var(--text);
  }

  .path {
    /* One line, whatever the name: the page must not move at each file. */
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
