<script lang="ts">
  import { onMount } from 'svelte'

  import DuplicateList from './components/duplicates/DuplicateList.svelte'
  import FolderPicker from './components/library/FolderPicker.svelte'
  import FolderView from './components/folders/FolderView.svelte'
  import ImportView from './components/import/ImportView.svelte'
  import History from './components/moves/History.svelte'
  import ProblemList from './components/library/ProblemList.svelte'
  import ScanBar from './components/library/ScanBar.svelte'
  import Timeline from './components/gallery/Timeline.svelte'
  import {
    getImport,
    getStatus,
    startScan,
    stopScan,
    type ImportStatus,
    type Status,
  } from './lib/api'
  import { importTab, isImporting } from './lib/import'
  import { positionSummary } from './lib/positions'
  import { count } from './lib/text'
  import { missingReason, totalOf } from './lib/totals'

  const POLL_WHILE_BUSY_MS = 1_000
  const POLL_AT_REST_MS = 5_000

  let status = $state.raw<Status | null>(null)
  let error = $state('')
  let view = $state<
    'timeline' | 'folders' | 'map' | 'duplicates' | 'import' | 'history' | 'problems'
  >('timeline')
  /** Folder open in the "Dossiers" tab. */
  let openFolder = $state('')
  /** The map is loaded on first use, then only hidden: it is slow to build, and
      the user finds it again as they left it. */
  let mapOpened = $state(false)
  let choosing = $state(false)
  let importStatus = $state.raw<ImportStatus>({ state: 'idle' })
  /** Folders chosen in the "Importer" tab. */
  let importSources = $state.raw<string[]>([])
  /** Incremented when photos already loaded may be out of date. */
  let revision = $state(0)

  const library = $derived(status?.library)
  /** Photos and videos that can be shown. */
  const fileCount = $derived(library ? library.photos.ready + library.videos.ready : 0)
  const scanFailure = $derived(
    status?.scan.progress === null && status.scan.last?.outcome === 'failed'
      ? status.scan.last.message
      : '',
  )
  /** The library is used by a scan or an import: nothing else can start. */
  const scanning = $derived(status != null && status.scan.progress !== null)
  const inUse = $derived(scanning || isImporting(importStatus))
  let mustReload = false
  let timer: ReturnType<typeof setTimeout> | undefined

  onMount(() => {
    void refresh()
    return () => clearTimeout(timer)
  })

  async function refresh() {
    try {
      // In this order: a copy that has just ended has already started its scan.
      importStatus = await getImport()
      status = await getStatus()
      error = ''
      if (inUse) {
        mustReload = true
      } else if (mustReload) {
        mustReload = false
        revision++
      }
    } catch (failure) {
      error = (failure as Error).message
      // The application may have been restarted when it answers again.
      mustReload = true
    }
    // Cleared again: a click may have started another refresh meanwhile.
    clearTimeout(timer)
    timer = setTimeout(refresh, inUse ? POLL_WHILE_BUSY_MS : POLL_AT_REST_MS)
  }

  /** Runs a command, then shows its effect without waiting for the next poll. */
  async function run(command: () => Promise<unknown>) {
    try {
      await command()
      // A short scan can be over before the next status request sees it.
      mustReload = true
      await refresh()
    } catch (failure) {
      error = (failure as Error).message
    }
  }

  function photosChanged() {
    revision++
    // After an error, the server starts a scan, whose result must be shown.
    mustReload = true
    void refresh()
  }

  /** `D:\Photos` gives "Photos", and a whole disk `D:`. */
  const folderName = (root: string) => root.split(/[\\/]/).filter(Boolean).at(-1) ?? root

  function chosen() {
    choosing = false
    view = 'timeline'
    openFolder = ''
    importSources = []
    mapOpened = false
    mustReload = true
    void refresh()
  }
</script>

<div class="app">
  {#if error}
    <p class="alert" role="alert">{error}</p>
  {/if}

  {#if status && (!library || choosing)}
    <main>
      <FolderPicker
        onchosen={chosen}
        oncancel={library ? () => (choosing = false) : undefined}
      />
    </main>
  {:else if status && library}
    <header>
      <nav>
        <button
          class="tab"
          aria-current={view === 'timeline' ? 'page' : undefined}
          onclick={() => (view = 'timeline')}
        >
          Chronologie
        </button>
        <button
          class="tab"
          aria-current={view === 'folders' ? 'page' : undefined}
          onclick={() => (view = 'folders')}
        >
          Dossiers
        </button>
        <button
          class="tab"
          aria-current={view === 'map' ? 'page' : undefined}
          onclick={() => {
            view = 'map'
            mapOpened = true
          }}
        >
          Carte
        </button>
        <button
          class="tab"
          aria-current={view === 'duplicates' ? 'page' : undefined}
          onclick={() => (view = 'duplicates')}
        >
          Doublons
        </button>
        <button
          class="tab"
          aria-current={view === 'import' ? 'page' : undefined}
          onclick={() => (view = 'import')}
        >
          {importTab(importStatus)}
        </button>
        <button
          class="tab"
          aria-current={view === 'history' ? 'page' : undefined}
          onclick={() => (view = 'history')}
        >
          Historique
        </button>
        {#if library.problems > 0 || view === 'problems'}
          <button
            class="tab"
            aria-current={view === 'problems' ? 'page' : undefined}
            onclick={() => (view = 'problems')}
          >
            {count(library.problems, 'problème')}
          </button>
        {/if}
      </nav>
      <div class="library">
        <strong title={library.root}>{library.root}</strong>
        <span title={missingReason(library.photos, library.videos)}>
          {totalOf(library.photos, 'photo')}, {totalOf(library.videos, 'vidéo')}{#if library.missing > 0}, {count(
              library.missing,
              'introuvable',
            )}{/if}
        </span>
        <span class="positions" title="Les photos HEIC ou abîmées ne peuvent pas être affichées">{positionSummary(library.positions)}</span>
        <button
          disabled={inUse}
          title="Choisir un autre dossier"
          onclick={() => (choosing = true)}
        >
          Changer
        </button>
      </div>
      <ScanBar
        scan={status.scan}
        busy={inUse}
        onstart={() => run(startScan)}
        onstop={() => run(stopScan)}
      />
    </header>
    {#if scanFailure}
      <p class="alert" role="alert">Scan impossible : {scanFailure}</p>
    {/if}
    <main>
      {#key library.root}
        {#if view === 'timeline'}
          <Timeline {fileCount} {revision} />
        {:else if view === 'folders'}
          <FolderView
            rootName={folderName(library.root)}
            bind:open={openFolder}
            {fileCount}
            {revision}
            phase={status.scan.progress?.phase}
            onchanged={photosChanged}
          />
        {:else if view === 'duplicates'}
          <DuplicateList scan={status.scan} {revision} />
        {:else if view === 'import'}
          <ImportView
            status={importStatus}
            bind:sources={importSources}
            {scanning}
            onrefresh={refresh}
            onopenfolder={(path) => {
              openFolder = path
              view = 'folders'
            }}
          />
        {:else if view === 'history'}
          <History
            {revision}
            scanning={inUse}
            copying={importStatus.state === 'copying'}
            onchanged={photosChanged}
          />
        {:else if view === 'problems'}
          <ProblemList {revision} />
        {/if}
        {#if mapOpened}
          <div class={['map', { away: view !== 'map' }]} inert={view !== 'map'}>
            {#await import('./components/map/PhotoMap.svelte') then { default: PhotoMap }}
              <PhotoMap
                photoCount={library.photos.ready}
                positions={library.positions}
                {revision}
                active={view === 'map'}
              />
            {:catch}
              <p class="alert" role="alert">La carte n'a pas pu être chargée. Rechargez la page.</p>
            {/await}
          </div>
        {/if}
      {/key}
    </main>
  {/if}
</div>

<style>
  .app {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  main {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .map {
    position: absolute;
    inset: 0;
  }

  /* Keeps its size, unlike with "display: none", which the map would follow. */
  .away {
    visibility: hidden;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 1.5rem;
    padding: 0.6rem 16px;
    border-bottom: 1px solid var(--border);
  }

  nav {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }

  .tab {
    border-color: transparent;
    background: none;
    color: var(--muted);
  }

  .tab[aria-current] {
    background: var(--surface);
    color: var(--text);
  }

  .library {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    min-width: 0;
    color: var(--muted);
    font-size: 0.9rem;
    white-space: nowrap;
  }

  /* The longest text of the header: goes to the next line on a narrow window. */
  .positions {
    white-space: normal;
  }

  .library strong {
    overflow: hidden;
    color: var(--text);
    font-weight: 500;
    text-overflow: ellipsis;
  }

  .alert {
    margin: 0;
    padding: 0.6rem 16px;
    background: var(--danger-background);
    color: var(--danger);
  }
</style>
