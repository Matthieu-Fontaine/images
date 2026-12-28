// Circles with the number of photos, and thumbnails of single photos. They are
// ordinary buttons, so that they can be reached with the keyboard.

import { LngLat, Marker, type Map as MapLibre } from 'maplibre-gl'

import { thumbnailUrl } from '../../lib/api'
import { clusterSize } from '../../lib/map'
import { count } from '../../lib/text'
import { PHOTOS } from './world'

export interface Cluster {
  id: number
  photos: number
}

export class PhotoMarkers {
  #map: MapLibre
  #onphoto: (id: number) => void
  #oncluster: (cluster: Cluster, center: LngLat) => void
  #shown = new Map<string, Marker>()

  constructor(
    map: MapLibre,
    onphoto: (id: number) => void,
    oncluster: (cluster: Cluster, center: LngLat) => void,
  ) {
    this.#map = map
    this.#onphoto = onphoto
    this.#oncluster = oncluster
  }

  /** Follows what MapLibre has grouped at the current zoom. */
  update() {
    // Between two zoom levels, both sets of groups would be mixed.
    if (!this.#map.isSourceLoaded(PHOTOS)) return
    const wanted = new Map<string, Marker>()
    // The same photo can be in several tiles.
    for (const { geometry, properties } of this.#map.querySourceFeatures(PHOTOS)) {
      if (geometry.type !== 'Point') continue
      // Near the edges of the map, a tile gives places seen from the other side.
      const place = LngLat.convert(geometry.coordinates as [number, number]).wrap()
      const cluster: number | undefined = properties.cluster_id
      const key = cluster === undefined ? `photo ${properties.id}` : `group ${cluster}`
      if (wanted.has(key)) continue
      let marker = this.#shown.get(key)
      if (marker) {
        // Tiles round places, less and less as the user zooms in.
        marker.setLngLat(place)
      } else {
        const element =
          cluster === undefined
            ? this.#photo(properties.id, properties.hash)
            : this.#cluster({ id: cluster, photos: properties.point_count }, key)
        marker = new Marker({ element }).setLngLat(place).addTo(this.#map)
      }
      wanted.set(key, marker)
    }
    for (const [key, marker] of this.#shown) {
      if (!wanted.has(key)) marker.remove()
    }
    this.#shown = wanted
  }

  /** To call when the photos change: groups are numbered again. */
  clear() {
    for (const marker of this.#shown.values()) marker.remove()
    this.#shown.clear()
  }

  #photo(id: number, hash: string): HTMLElement {
    const image = document.createElement('img')
    image.src = thumbnailUrl({ hash })
    image.alt = ''
    image.draggable = false
    return button('map-photo', 'Ouvrir la photo', image, () => this.#onphoto(id))
  }

  #cluster(cluster: Cluster, key: string): HTMLElement {
    const circle = document.createElement('span')
    circle.textContent = cluster.photos.toLocaleString('fr-FR')
    circle.style.width = circle.style.height = `${clusterSize(cluster.photos)}px`
    const label = count(cluster.photos, 'photo')
    return button('map-cluster', label, circle, () => {
      const marker = this.#shown.get(key)
      if (marker) this.#oncluster(cluster, marker.getLngLat())
    })
  }
}

function button(kind: string, label: string, content: HTMLElement, onclick: () => void) {
  const element = document.createElement('button')
  element.className = `map-marker ${kind}`
  element.title = label
  element.setAttribute('aria-label', label)
  element.append(content)
  element.addEventListener('click', onclick)
  return element
}
