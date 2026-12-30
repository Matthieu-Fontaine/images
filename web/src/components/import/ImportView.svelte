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
  import { analysisStep, importStep, listedPart } from '../../lib/import'
  import { percent } from '../../lib/pace'
  import ProgressBar from '../layout/ProgressBar.svelte'
  import ImportProgress from './ImportProgress.svelte'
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
  const step = $derived(importStep(status))
  /** Part of the listing done, when it can be guessed. */
  const part = $derived(status.state === 'analysing' ? listedPart(status.progress) : null)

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

{#snippet heading()}
  <h2 class="step">{step.name}<small>étape {step.number} sur 3</small></h2>
{/snippet}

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
    {@render heading()}
    {#if status.progress.step === 'comparing'}
      <ImportProgress
        label="Comparaison"
        finished={status.progress.finished}
        total={status.progress.total}
        bytesDone={status.progress.bytes_read}
        bytesTotal={status.progress.bytes_total}
        file={status.progress.file}
        action="Lecture du fichier"
      />
      <p>
        Ces fichiers ont la même taille qu'un autre, dans la bibliothèque ou dans la source. Ils sont
        lus en entier pour savoir avec certitude s'ils sont identiques. Rien n'est copié pour
        l'instant.
      </p>
    {:else}
      <p role="status">{analysisStep(status.progress)}</p>
      {#if part === null}
        <div class="bar"><ProgressBar label="Recherche" /></div>
      {:else}
        <div class="bar"><ProgressBar label="Recherche" max={1} value={part} /></div>
        <p>Environ {percent(part, 1)}&nbsp;%, d'après la dernière recherche sur ce téléphone.</p>
      {/if}
      <p>Rien n'est copié pour l'instant.</p>
    {/if}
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
    {@render heading()}
    <ImportProgress
      label="Copie"
      finished={status.progress.finished}
      total={status.progress.total}
      bytesDone={status.progress.bytes_done}
      bytesTotal={status.progress.bytes_total}
      file={status.progress.file}
      action={status.progress.checking ? 'Vérification de la copie' : 'Copie du fichier'}
    />
    <p>
      {#if status.progress.folder}
        Dossier d'arrivée, dans la bibliothèque : <strong>{status.progress.folder}</strong>.<br />
      {/if}
      Les photos apparaîtront dans la galerie à la fin de la copie, après un scan automatique.
    </p>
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
    /* The same at each step, whatever the length of the text. */
    width: 100%;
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

  .step {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin: 0.5rem 0 1rem;
  }

  small {
    color: var(--muted);
    font-size: 0.9rem;
    font-weight: normal;
  }

  p {
    margin: 0 0 1rem;
    color: var(--muted);
  }

  strong {
    color: var(--text);
  }

  .error {
    color: var(--danger);
  }

  .bar {
    margin-bottom: 1rem;
  }

  footer {
    display: flex;
    justify-content: flex-end;
  }
</style>
