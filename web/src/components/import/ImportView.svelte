<!-- Brings photos and videos of a phone or of other folders into the library: choice of the
     sources, summary to confirm, copy, result. The page asks for the state of the
     import, so that it goes on when another tab is open. -->
<script lang="ts">
  import {
    analysePhone,
    analyseSources,
    forgetImport,
    startCopy,
    stopImport,
    type ImportStatus,
  } from '../../lib/api'
  import { analysisStep } from '../../lib/import'
  import { countOf, fileSize } from '../../lib/text'
  import ImportResult from './ImportResult.svelte'
  import PhoneChoice from './PhoneChoice.svelte'
  import ImportSummary from './ImportSummary.svelte'
  import SourceChoice from './SourceChoice.svelte'

  interface Props {
    status: ImportStatus
    /** Kept by the page when it shows another tab. */
    sources: string[]
    /** A scan is using the library. */
    scanning: boolean
    /** Asks for the new state at once. */
    onrefresh: () => Promise<void>
    onopenfolder: (path: string) => void
  }
  let { status, sources = $bindable(), scanning, onrefresh, onopenfolder }: Props = $props()

  let error = $state('')
  /** From a click to the new state: a second click must do nothing. */
  let sending = $state(false)
  const busy = $derived(sending || scanning)

  // The refusal of a folder no longer applies once the list has changed.
  $effect(() => {
    void sources
    error = ''
  })

  async function run(request: () => Promise<unknown>) {
    sending = true
    error = ''
    try {
      await request()
      await onrefresh()
    } catch (failure) {
      error = (failure as Error).message
    } finally {
      sending = false
    }
  }

  const close = () => run(forgetImport)
</script>

<div class="page">
  <h1>Importer des photos et des vidéos</h1>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
  {#if scanning && (status.state === 'idle' || status.state === 'ready')}
    <p role="status">Un scan est en cours. Vous pourrez continuer dès qu'il sera terminé.</p>
  {/if}

  {#if status.state === 'idle'}
    <PhoneChoice {busy} onanalyse={(phone) => run(() => analysePhone(phone))} />
    <h2>Un dossier</h2>
    <SourceChoice bind:sources {busy} onanalyse={() => run(() => analyseSources(sources))} />
  {:else if status.state === 'analysing'}
    <p role="status">{analysisStep(status.progress)}</p>
    {#if status.progress.step === 'comparing'}
      <progress max={status.progress.bytes_total} value={status.progress.bytes_read} aria-label="Comparaison"></progress>
    {:else}
      <progress aria-label="Analyse"></progress>
    {/if}
    <p>Rien n'est copié pour l'instant.</p>
    <footer><button disabled={sending} onclick={() => run(stopImport)}>Arrêter</button></footer>
  {:else if status.state === 'ready'}
    <ImportSummary
      sources={status.sources}
      summary={status.summary}
      {busy}
      onconfirm={() => run(startCopy)}
      onclose={close}
    />
  {:else if status.state === 'copying'}
    <p role="status">
      Copie : {countOf(status.progress.finished, status.progress.total, 'fichier')},
      {fileSize(status.progress.bytes_done)} sur {fileSize(status.progress.bytes_total)}
    </p>
    <progress max={status.progress.bytes_total} value={status.progress.bytes_done} aria-label="Copie"></progress>
    <p>
      Chaque copie est relue et comparée à l'original. Vous pouvez regarder vos photos pendant ce
      temps, mais ne débranchez pas la source. Un téléphone doit rester déverrouillé.
    </p>
    <footer><button disabled={sending} onclick={() => run(stopImport)}>Arrêter</button></footer>
  {:else if status.state === 'done'}
    <ImportResult
      report={status.report}
      ignored={status.ignored}
      problems={status.problems}
      onopen={onopenfolder}
      onclose={close}
    />
  {:else}
    <p class="error" role="alert">Importation interrompue : {status.message}.</p>
    <p>
      N'effacez pas la source. Une nouvelle analyse retrouvera ce qui a déjà été copié.
    </p>
    <footer><button onclick={close}>Recommencer</button></footer>
  {/if}
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    box-sizing: border-box;
    max-width: 44rem;
    height: 100%;
    margin: 0 auto;
    padding: 1.5rem 1rem;
    overflow-y: auto;
  }

  h1 {
    margin: 0 0 0.75rem;
  }

  h2 {
    margin: 1.5rem 0 0.5rem;
    font-size: 1.1rem;
  }

  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  .error {
    color: var(--danger);
  }

  progress {
    width: 100%;
    margin-bottom: 1rem;
    accent-color: var(--accent);
  }

  footer {
    display: flex;
    justify-content: flex-end;
  }
</style>
