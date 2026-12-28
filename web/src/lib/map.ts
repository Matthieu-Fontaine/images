// What the map needs to know about photos, without drawing anything.

import type { FeatureCollection, Point } from 'geojson'

import type { MapPhoto, Positions } from './api.ts'
import { count } from './text.ts'

/** West, south, east, north, in degrees. */
export type Bounds = [number, number, number, number]

/** The form MapLibre expects. The hash names the thumbnail. */
export function toFeatures(
  photos: readonly MapPhoto[],
): FeatureCollection<Point, { id: number; hash: string }> {
  return {
    type: 'FeatureCollection',
    features: photos.map(({ id, hash, latitude, longitude }) => ({
      type: 'Feature',
      properties: { id, hash },
      geometry: { type: 'Point', coordinates: [longitude, latitude] },
    })),
  }
}

/** The smallest area with every photo; null without photos. */
export function boundsOf(photos: readonly MapPhoto[]): Bounds | null {
  if (photos.length === 0) return null
  const bounds: Bounds = [180, 90, -180, -90]
  for (const { latitude, longitude } of photos) {
    bounds[0] = Math.min(bounds[0], longitude)
    bounds[1] = Math.min(bounds[1], latitude)
    bounds[2] = Math.max(bounds[2], longitude)
    bounds[3] = Math.max(bounds[3], latitude)
  }
  return bounds
}

/** Diameter in pixels: grows with the number of digits, which it must hold. */
export const clusterSize = (photos: number) => 26 + 8 * String(photos).length

/** Whether drawing the second list instead of the first would change nothing. */
export const samePhotos = (before: readonly MapPhoto[], after: readonly MapPhoto[]) =>
  before.length === after.length &&
  before.every((photo, index) => {
    const other = after[index]
    return (
      photo.id === other?.id &&
      photo.hash === other.hash &&
      photo.latitude === other.latitude &&
      photo.longitude === other.longitude
    )
  })

/** What the map leaves out, so that nobody looks for these photos on it. */
export function absentPhotos(total: number, onMap: number, known: Positions): string {
  if (onMap > 0) {
    const absent = Math.max(0, total - onMap - known.unchecked)
    return [
      absent > 0 && `${count(absent, 'photo')} sans position`,
      known.unchecked > 0 && `${count(known.unchecked, 'photo')} à vérifier`,
    ]
      .filter(Boolean)
      .join(' · ')
  }
  // HEIC photos may have one, or photos that the scan has not reached yet.
  const none = known.located + known.located_hidden + known.unchecked === 0
  return none
    ? 'Aucune photo de cette bibliothèque n’a de position.'
    : 'Aucune photo à placer sur la carte pour l’instant.'
}
