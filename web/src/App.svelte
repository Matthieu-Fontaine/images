<script lang="ts">
  import { onMount } from 'svelte'

  import DuplicateList from './components/duplicates/DuplicateList.svelte'
  import FacesView from './components/faces/FacesView.svelte'
  import FolderPicker from './components/library/FolderPicker.svelte'
  import FolderView from './components/folders/FolderView.svelte'
  import ImportView from './components/import/ImportView.svelte'
  import History from './components/moves/History.svelte'
  import ProblemList from './components/library/ProblemList.svelte'
  import LibraryCard from './components/library/LibraryCard.svelte'
  import Sidebar, { type View } from './components/layout/Sidebar.svelte'
  import Timeline from './components/gallery/Timeline.svelte'
  import {
    getImport,
    getStatus,
    NoAnswer,
    startScan,
    stopScan,
    type ImportStatus,
    type Place,
    type Status,
  } from './lib/api'
  import { setArranging, type Arranging, type LatestMove } from './lib/arranging'
  import { facesTab, isAnalysing } from './lib/faces'
  import { importTab, isImporting } from './lib/import'
  import { setNavigation } from './lib/navigation'
  import { folderName } from './lib/text'

  const POLL_WHILE_BUSY_MS = 1_000
  const POLL_AT_REST_MS = 5_000

  let status = $state.raw<Status | null>(null)
  /** Whether the application answered the last poll: shown in the menu. */
  let answering = $state(true)
  /** Why the last poll failed, when the application did answer. */
  let error = $state('')
  /** Why the last command failed; kept until the application answers a poll. */
  let commandError = $state('')
  let view = $state<View>('timeline')
  /** Week shown in the "Chronologie" tab, found again after another tab. */
  let week = $state<string>()
  /** Photos selected there. */
  let selected = $state.raw<ReadonlySet<number>>()
  /** Folder open in the "Dossiers" tab. */
  let openFolder = $state('')
  /** Group open in the "Visages" tab. */
  let openGroup = $state<number>()
  let latestMove = $state.raw<LatestMove | null>(null)
  /** The map is loaded on first use, then only hidden: it is slow to build, and
      the user finds it again as they left it. */
  let mapOpened = $state(false)
  /** Shown by the map; a new object for each request. */
  let mapPlace = $state.raw<Place | null>(null)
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
  const working = (view: View) =>
    (view === 'import' && isImporting(importStatus)) ||
    (view === 'faces' && status !== null && isAnalysing(status.faces))
  const inUse = $derived(scanning || isImporting(importStatus))
  const menuShown = $derived(library != null && !choosing)
  /** Without the menu, nothing else would say that the application is stopped. */
  const alert = $derived(
    commandError || error || (answering || menuShown ? '' : new NoAnswer().message),
  )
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
      answering = true
      error = ''
      commandError = ''
      if (inUse) {
        mustReload = true
      } else if (mustReload) {
        mustReload = false
        revision++
      }
    } catch (failure) {
      answering = !(failure instanceof NoAnswer)
      error = answering ? (failure as Error).message : ''
      // The application may have been restarted when it answers again.
      mustReload = true
    }
    // Cleared again: a click may have started another refresh meanwhile.
    clearTimeout(timer)
    const busy = inUse || (status !== null && isAnalysing(status.faces))
    timer = setTimeout(refresh, busy ? POLL_WHILE_BUSY_MS : POLL_AT_REST_MS)
  }

  /** Runs a command, then shows its effect without waiting for the next poll. */
  async function run(command: () => Promise<unknown>) {
    try {
      await command()
      // A short scan can be over before the next status request sees it.
      mustReload = true
      await refresh()
    } catch (failure) {
      commandError = (failure as Error).message
    }
  }

  function photosChanged() {
    revision++
    // After an error, the server starts a scan, whose result must be shown.
    mustReload = true
    void refresh()
  }

  function openView(target: View) {
    view = target
    arranging.latest = null
    if (target === 'map') mapOpened = true
  }

  function showFolder(path: string) {
    openFolder = path
    openView('folders')
  }

  const arranging: Arranging = {
    get rootName() {
      return library ? folderName(library.root) : ''
    },
    get scanning() {
      return scanning
    },
    get latest() {
      return latestMove
    },
    set latest(value) {
      latestMove = value
    },
    lastFolder: undefined,
    photosChanged,
  }
  setArranging(arranging)

  setNavigation({
    openFolder: showFolder,
    openMap(place) {
      mapPlace = { ...place }
      openView('map')
    },
    openDuplicates: () => openView('duplicates'),
    openPerson(group) {
      openGroup = group
      openView('faces')
    },
  })

  function chosen() {
    choosing = false
    view = 'timeline'
    week = undefined
    selected = undefined
    latestMove = null
    arranging.lastFolder = undefined
    openFolder = ''
    openGroup = undefined
    importSources = []
    mapOpened = false
    mapPlace = null
    mustReload = true
    void refresh()
  }
</script>

<div class="app">
  {#if alert}
    <p class="alert" role="alert">{alert}</p>
  {/if}

  {#if status && (!library || choosing)}
    <main>
      <FolderPicker
        onchosen={chosen}
        oncancel={library ? () => (choosing = false) : undefined}
      />
    </main>
  {:else if status && library}
    <div class="layout">
      <Sidebar
        {view}
        importLabel={importTab(importStatus)}
        facesLabel={facesTab(status.faces)}
        {working}
        problems={library.problems}
        {answering}
        onopen={openView}
      >
        <LibraryCard
          {library}
          scan={status.scan}
          busy={inUse}
          working={inUse || isAnalysing(status.faces)}
          {revision}
          onstart={() => run(startScan)}
          onstop={() => run(stopScan)}
          onchange={() => (choosing = true)}
        />
      </Sidebar>
      <div class="content">
        {#if scanFailure}
          <p class="alert" role="alert">Scan impossible : {scanFailure}</p>
        {/if}
        <main>
          {#key library.root}
            {#if view === 'timeline'}
              <Timeline
                {fileCount}
                {revision}
                bind:week
                bind:selected
              />
            {:else if view === 'folders'}
              <FolderView
                rootName={folderName(library.root)}
                bind:open={openFolder}
                {fileCount}
                {revision}
                phase={status.scan.progress?.phase}
              />
            {:else if view === 'faces'}
              <FacesView {revision} bind:open={openGroup} onrefresh={refresh} />
            {:else if view === 'duplicates'}
              <DuplicateList scan={status.scan} {revision} />
            {:else if view === 'import'}
              <ImportView
                status={importStatus}
                bind:sources={importSources}
                {scanning}
                onrefresh={refresh}
                onopenfolder={showFolder}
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
                    place={mapPlace}
                  />
                {:catch}
                  <p class="alert" role="alert">La carte n'a pas pu être chargée. Rechargez la page.</p>
                {/await}
              </div>
            {/if}
          {/key}
        </main>
      </div>
    </div>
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
    display: flex;
    flex: 1;
    flex-direction: column;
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

  .layout {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .alert {
    margin: 0;
    padding: 0.6rem 16px;
    background: var(--danger-background);
    color: var(--danger);
  }
</style>
