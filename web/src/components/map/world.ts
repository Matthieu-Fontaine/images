// The background of the map, and the source of the photos drawn over it.

import type { StyleSpecification } from 'maplibre-gl'

import countriesUrl from '../../assets/countries.json?url'
import { toFeatures } from '../../lib/map'

export const PHOTOS = 'photos'

/** Closer, the outlines of the countries would show their lack of detail. */
export const MAX_ZOOM = 12

/** In pixels: thumbnails and circles must not cover each other. */
const CLUSTER_RADIUS = 60

/** Everything comes from the application: no font, no image, no other server. */
export function worldStyle(): StyleSpecification {
  return {
    version: 8,
    sources: {
      // The worker of MapLibre needs a complete address.
      countries: { type: 'geojson', data: new URL(countriesUrl, location.href).href },
      [PHOTOS]: {
        type: 'geojson',
        data: toFeatures([]),
        cluster: true,
        clusterRadius: CLUSTER_RADIUS,
        // Photos still together at the closest zoom open as a gallery.
        clusterMaxZoom: MAX_ZOOM,
      },
    },
    layers: [
      { id: 'sea', type: 'background', paint: { 'background-color': '#0c0e0f' } },
      { id: 'land', type: 'fill', source: 'countries', paint: { 'fill-color': '#2a3031' } },
      {
        id: 'borders',
        type: 'line',
        source: 'countries',
        paint: {
          'line-color': '#5c6869',
          'line-width': ['interpolate', ['linear'], ['zoom'], 1, 0.4, 6, 1.2],
        },
      },
      // Photos are drawn as HTML elements; without a layer, MapLibre would not
      // compute their groups.
      { id: PHOTOS, type: 'circle', source: PHOTOS, paint: { 'circle-opacity': 0 } },
    ],
  }
}
