<!-- The library: its folder, how many files it has, and its scan, running or over.
     The reason of a failure can be long: the page shows it in its own banner. -->
<script lang="ts">
  import type { Library, Status } from '../../lib/api'
  import { positionSummary } from '../../lib/positions'
  import { scanProgress, scanSummary } from '../../lib/scan'
  import { count, folderName } from '../../lib/text'
  import { missingReason, totalOf } from '../../lib/totals'
  import Icon from '../layout/Icon.svelte'
  import ProgressBar from '../layout/ProgressBar.svelte'
  import Working from '../layout/Working.svelte'
  import StorageSize from './StorageSize.svelte'

  interface Props {
    library: Library
    scan: Status['scan']
    /** A scan or an import is using the library. */
    busy: boolean
    /** Same, or a search for faces is under way. */
    working: boolean
    /** Changes when photos already loaded may be out of date. */
    revision: number
    onstart: () => void
    onstop: () => void
    /** Asks for another folder. */
    onchange: () => void
  }
  let { library, scan, busy, working, revision, onstart, onstop, onchange }: Props = $props()

  const progress = $derived(scan.progress && scanProgress(scan.progress))
  const last = $derived(scan.last)
  const resumes = $derived(last?.outcome === 'interrupted')
  const details = $derived(
    [missingReason(library.photos, library.videos), positionSummary(library.positions)]
      .filter(Boolean)
      .join('\n'),
  )
</script>

<section aria-label="Bibliothèque">
  <div class="name">
    <span class="disk"><Working name="disk" size={18} active={progress !== null} /></span>
    <strong title={library.root}>{folderName(library.root)}</strong>
    {#if !progress}
      <button
        class="icon"
        disabled={busy}
        aria-label={resumes ? 'Reprendre le scan' : 'Actualiser'}
        title={resumes ? 'Reprendre le scan' : 'Actualiser : cherche ce qui a changé sur le disque'}
        onclick={onstart}
      >
        <Icon name="refresh" size={18} />
      </button>
    {/if}
  </div>

  <div class="details">
    <p title={details}>
      {totalOf(library.photos, 'photo')}<br />{totalOf(library.videos, 'vidéo')}
      {#if library.missing > 0}<br />{count(library.missing, 'introuvable')}{/if}
    </p>
    <StorageSize {revision} {working} />
    {#if progress}
      <p role="status">{progress.text}</p>
      <!-- Without a value, the bar shows an unknown duration. -->
      <ProgressBar label={progress.label} max={progress.max} value={progress.value} />
      <button onclick={onstop}>Arrêter</button>
    {:else}
      <p role="status">
        {#if last?.outcome === 'failed'}
          Scan impossible
        {:else if resumes}
          Scan interrompu : il reprendra où il s'est arrêté
        {:else}
          {scanSummary(last)}
        {/if}
      </p>
      {#if last?.outcome === 'completed' && last.without_ffmpeg > 0}
        <p
          class="missing"
          title="Les vidéos se lisent sans lui, mais n'ont ni miniature ni date de tournage. Placez ffmpeg et ffprobe dans un dossier « ffmpeg », à côté du dossier « data » de l'application (survolez « Application » ci-dessus pour savoir où), puis cliquez sur « Actualiser »."
        >
          FFmpeg introuvable : {count(last.without_ffmpeg, 'vidéo')} sans miniature
        </p>
      {/if}
      <button disabled={busy} title="Changer de dossier" onclick={onchange}>
        <Icon name="folder" size={18} /><span>Changer de dossier</span>
      </button>
    {/if}
  </div>
</section>

<style>
  section {
    padding: 0.5rem 0.5rem 0.5rem 0.75rem;
    border-radius: 12px;
    background: var(--surface);
    font-size: 0.88rem;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    min-height: 2.5rem;
  }

  strong {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    font-size: 0.95rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .disk {
    display: grid;
  }

  .details {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    padding-right: 0.25rem;
  }

  p {
    margin: 0;
    color: var(--muted);
  }

  p:empty {
    display: none;
  }

  .missing {
    color: var(--warning);
  }

  .details button {
    min-height: 2.25rem;
    padding: 0.25rem 0.5rem;
    background: var(--border);
    font-size: 0.88rem;
    white-space: nowrap;
  }

  /* The menu is too narrow for text: the tooltips still say it. */
  @media (max-width: 900px) {
    section {
      padding: 0;
    }

    .name {
      justify-content: center;
    }

    strong,
    .disk,
    .details p {
      display: none;
    }

    .details {
      padding: 0;
    }

    .details button {
      padding: 0.25rem;
      font-size: 0.75rem;
    }

    /* The symbol remains; the text is still read aloud. */
    .details button span {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }
</style>
