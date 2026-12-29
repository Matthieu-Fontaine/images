<!-- Map of the world with the photos that have a position. Works offline. -->
<script lang="ts">
  import 'maplibre-gl/dist/maplibre-gl.css'
  import workerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?worker&url'
  import { Map as MapLibre, setWorkerUrl, type GeoJSONSource, type LngLat } from 'maplibre-gl'
  import { onMount, untrack } from 'svelte'

  import {
    getMapPhotos,
    getPhotosOfMap,
    type MapPhoto,
    type Photo,
    type Place,
    type Positions,
  } from '../../lib/api'
  import { absentPhotos, boundsOf, samePhotos, toFeatures } from '../../lib/map'
  import { count } from '../../lib/text'
  import Gallery from '../gallery/Gallery.svelte'
  import PhotoViewer from '../gallery/PhotoViewer.svelte'
  import { PhotoMarkers, type Cluster } from './markers'
  import { MAX_ZOOM, PHOTOS, worldStyle } from './world'

  interface Props {
    /** All the photos of the library, even without a position. */
    photoCount: number
    positions: Positions
    /** Changes when loaded photos may be out of date. */
    revision: number
    /** False while another tab hides the map: nothing is loaded then. */
    active: boolean
    /** Where to go, asked from another screen. */
    place: Place | null
  }
  let { photoCount, positions, revision, active, place }: Props = $props()

  /** Close enough to tell the place, with the outline of the country around. */
  const PLACE_ZOOM = 8

  /** During a scan, photos arrive every second, and the list can be long. */
  const RELOAD_DELAY_MS = 10_000

  let container: HTMLElement
  let map = $state.raw<MapLibre | null>(null)
  let markers: PhotoMarkers | undefined
  let drawn = $state(false)
  let photos = $state.raw<MapPhoto[] | null>(null)
  /** Numbers of the library when the list was requested. */
  let context = $state.raw<{ photoCount: number; positions: Positions } | null>(null)
  let error = $state('')
  /** Lasts as long as the map, unlike the error of a request. */
  let mapError = $state('')
  /** Photo shown almost full screen. */
  let opened = $state.raw<Photo | null>(null)
  /** Photos taken at the same place, shown beside the map. */
  let gathered = $state.raw<number[] | null>(null)

  const notice = $derived(
    photos && context
      ? absentPhotos(context.photoCount, photos.length, context.positions)
      : '',
  )

  // Without this, MapLibre would start its worker from an address of its own,
  // which the content policy of the page forbids.
  setWorkerUrl(workerUrl)

  onMount(() => {
    let created: MapLibre
    try {
      created = new MapLibre({
        container,
        style: worldStyle(),
        center: [10, 30],
        zoom: 1.5,
        minZoom: 0.5,
        maxZoom: MAX_ZOOM,
        renderWorldCopies: false,
        // North stays up: turning a map without names would only confuse.
        dragRotate: false,
        touchPitch: false,
        pitchWithRotate: false,
        attributionControl: false,
        locale: { 'Map.Title': 'Carte des photos' },
      })
    } catch (failure) {
      mapError = `La carte ne peut pas s'afficher : ${(failure as Error).message}`
      return
    }
    created.touchZoomRotate.disableRotation()
    created.keyboard.disableRotation()
    created.on('error', (event) => {
      mapError = `La carte est incomplète : ${event.error.message}`
    })
    const drawing = new PhotoMarkers(created, openPhoto, openCluster)
    markers = drawing
    created.on('render', () => drawing.update())
    created.once('load', () => (map = created))
    created.once('idle', () => (drawn = true))
    return () => created.remove()
  })

  let latestRequest = 0
  let requestedRevision: number | undefined
  let requestedAt = 0
  /** What the photos on the map correspond to. */
  let loadedVersion = ''
  let failures = $state(0)
  $effect(() => {
    if (!active) return
    void failures
    // A scan can add positions to photos that are already counted.
    const version = [revision, photoCount, positions.located].join()
    if (version === loadedVersion) return
    const elapsed = performance.now() - requestedAt
    const delay = revision === requestedRevision ? Math.max(0, RELOAD_DELAY_MS - elapsed) : 0
    const timer = setTimeout(() => load(version), delay)
    return () => clearTimeout(timer)
  })

  async function load(version: string) {
    const request = ++latestRequest
    const requested = { photoCount, positions }
    requestedRevision = revision
    requestedAt = performance.now()
    try {
      const answer = await getMapPhotos()
      // A slow answer must not replace a more recent one.
      if (request !== latestRequest) return
      loadedVersion = version
      context = requested
      if (!photos || !samePhotos(photos, answer)) photos = answer
      error = ''
    } catch (failure) {
      if (request !== latestRequest) return
      error = (failure as Error).message
      // Tried again after the usual delay.
      failures++
    }
  }

  let placed = false
  $effect(() => {
    if (!map || !photos) return
    markers?.clear()
    void map.getSource<GeoJSONSource>(PHOTOS)?.setData(toFeatures(photos))
    if (photos.length > 0) {
      if (!placed) showAll(false)
      placed = true
    }
    // Photos that have left the map leave the open gallery too.
    const present = new Set(photos.map(({ id }) => id))
    const open = untrack(() => gathered)
    const remaining = open?.filter((id) => present.has(id))
    if (open && remaining && remaining.length < open.length) {
      gathered = remaining.length > 0 ? remaining : null
    }
  })

  $effect(() => {
    if (!map || !place) return
    // The first photos to arrive must not move the map away.
    placed = true
    map.jumpTo({ center: [place.longitude, place.latitude], zoom: PLACE_ZOOM })
  })

  function showAll(animate: boolean) {
    const bounds = photos && boundsOf(photos)
    // "linear": the default is a flight that takes seconds from a close zoom.
    const travel = { animate, linear: true, duration: 800 }
    if (bounds) map?.fitBounds(bounds, { padding: 70, maxZoom: 6, ...travel })
  }

  let latestOpened = 0
  async function openPhoto(id: number) {
    const request = ++latestOpened
    try {
      const [photo] = await getPhotosOfMap([id])
      // The user has clicked on something else meanwhile. In a hidden tab, the
      // viewer would be invisible and still block the page.
      if (request !== latestOpened || !active) return
      error = ''
      if (photo) opened = photo
      else error = "Cette photo n'est plus dans la bibliothèque : cliquez sur « Actualiser »."
    } catch (failure) {
      error = (failure as Error).message
    }
  }

  // The photo shown may have been moved: its folder must follow.
  $effect(() => {
    void revision
    const id = untrack(() => opened?.id)
    if (id === undefined) return
    getPhotosOfMap([id]).then(
      ([photo]) => {
        if (photo && opened?.id === photo.id) opened = photo
      },
      () => {},
    )
  })

  /** Zooms until the group splits, or lists photos that nothing separates. */
  async function openCluster({ id, photos: size }: Cluster, center: LngLat) {
    const source = map?.getSource<GeoJSONSource>(PHOTOS)
    if (!map || !source) return
    try {
      const zoom = await source.getClusterExpansionZoom(id)
      if (zoom <= MAX_ZOOM) {
        map.easeTo({ center, zoom })
        return
      }
      const leaves = await source.getClusterLeaves(id, size, 0)
      gathered = leaves.map(({ properties }) => properties?.id)
    } catch {
      // The photos have just changed, and this group no longer exists.
    }
  }
</script>

<div class="page">
  <div class="map">
    <div class="canvas" bind:this={container}></div>
    {#if !drawn && !mapError}
      <p class="notice loading" role="status">Dessin de la carte…</p>
    {/if}
    {#if notice}
      <p class="notice">{notice}</p>
    {/if}
    {#if mapError || error}
      <p class="notice error" role="alert">{mapError || error}</p>
    {/if}
    {#if map}
      <div class="controls">
        <button aria-label="Zoomer" title="Zoomer" onclick={() => map?.zoomIn()}>+</button>
        <button aria-label="Dézoomer" title="Dézoomer" onclick={() => map?.zoomOut()}>−</button>
        <button disabled={!photos?.length} onclick={() => showAll(true)}>Tout voir</button>
      </div>
    {/if}
  </div>

  {#if gathered}
    <aside aria-label="Photos prises au même endroit">
      <header>
        <strong>{count(gathered.length, 'photo prise', 'photos prises')} ici</strong>
        <button onclick={() => (gathered = null)}>Fermer</button>
      </header>
      <div class="gallery">
        {#key gathered}
          <Gallery
            label="Photos prises au même endroit"
            groups={[{ key: 'place', count: gathered.length, videos: 0 }]}
            {revision}
            titleOf={() => 'Les plus récentes en premier'}
            load={() => getPhotosOfMap(gathered ?? [])}
          />
        {/key}
      </div>
    </aside>
  {/if}
</div>

{#if opened}
  <PhotoViewer
    photo={opened}
    nearby={[]}
    onprevious={undefined}
    onnext={undefined}
    onclose={() => (opened = null)}
  />
{/if}

<style>
  .page {
    display: flex;
    height: 100%;
  }

  .map {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .canvas {
    height: 100%;
    /* That of the sea, in world.ts. */
    background: #0c0e0f;
  }

  .notice {
    position: absolute;
    bottom: 12px;
    left: 12px;
    max-width: calc(100% - 24px);
    box-sizing: border-box;
    margin: 0;
    padding: 0.3rem 0.7rem;
    border-radius: 8px;
    background: var(--veil);
    color: var(--muted);
    font-size: 0.88rem;
  }

  .loading {
    top: 12px;
    bottom: auto;
  }

  .error {
    top: 12px;
    bottom: auto;
    background: var(--danger-background);
    color: var(--danger);
  }

  .controls {
    position: absolute;
    top: 12px;
    right: 12px;
    display: flex;
    gap: 0.4rem;
  }

  aside {
    display: flex;
    flex-direction: column;
    width: min(45%, 40rem);
    border-left: 1px solid var(--border);
  }

  aside header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0.6rem 16px;
    border-bottom: 1px solid var(--border);
  }

  .gallery {
    flex: 1;
    min-height: 0;
  }

  /* Created by MapLibre, outside of this component. Its own element is moved
     with a transform: only its content can be animated. */
  .map :global(.map-marker) {
    padding: 0;
    border: none;
    border-radius: 50%;
    background: none;
  }

  .map :global(.map-marker > *) {
    transition: transform 0.12s;
  }

  .map :global(.map-marker:hover > *) {
    transform: scale(1.1);
  }

  .map :global(.map-cluster > span) {
    display: grid;
    box-sizing: border-box;
    border: 2px solid rgb(255 255 255 / 0.85);
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 0.85rem;
    font-weight: 700;
    place-items: center;
  }

  .map :global(.map-photo),
  .map :global(.map-photo > img) {
    border-radius: 8px;
  }

  .map :global(.map-photo > img) {
    display: block;
    box-sizing: border-box;
    width: 52px;
    height: 52px;
    border: 2px solid rgb(255 255 255 / 0.85);
    background: var(--surface);
    object-fit: cover;
  }
</style>
