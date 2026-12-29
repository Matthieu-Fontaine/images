import type { Changes, Progress, ScanEnd } from './api.ts'
import { count, countOf, fileSize } from './text.ts'

/** What to show of a running scan. No `max` nor `value`: duration unknown. */
export interface ScanStep {
  text: string
  /** Names the bar. */
  label: string
  value?: number
  max?: number
}

export function scanProgress(progress: Progress): ScanStep {
  if (progress.phase === 'inventory') {
    const found = count(progress.found, 'fichier trouvé', 'fichiers trouvés')
    return { text: `Inventaire : ${found}`, label: 'Inventaire' }
  }
  const { finished: value, total: max } = progress
  switch (progress.phase) {
    case 'positions':
      return { text: `Positions : ${countOf(value, max, 'photo')}`, label: 'Recherche des positions', value, max }
    case 'reading':
      return { text: `Lecture : ${countOf(value, max, 'photo')}`, label: 'Lecture des photos', value, max }
    case 'details':
      return { text: `Miniatures : ${countOf(value, max, 'vidéo')}`, label: 'Miniatures des vidéos', value, max }
    case 'videos': {
      // Measured by their size: one can weigh as much as a thousand others.
      const { bytes_read, bytes_total } = progress
      return {
        text: `Vidéos : ${countOf(value, max, 'vidéo')}, ${fileSize(bytes_read)} sur ${fileSize(bytes_total)}`,
        label: 'Lecture des vidéos',
        value: bytes_read,
        max: bytes_total,
      }
    }
  }
}

/** What the latest complete scan brought, or an empty text for the others. */
export function scanSummary(last: ScanEnd | null): string {
  if (last?.outcome !== 'completed') return ''
  const { photos, videos } = last
  const changes = [
    describe(photos, videos, 'added', 'ajoutée'),
    describe(photos, videos, 'modified', 'modifiée'),
    describe(photos, videos, 'moved', 'déplacée'),
  ].filter(Boolean)
  return changes.length > 0 ? `Dernier scan : ${changes.join(', ')}` : 'Bibliothèque à jour'
}

/** "40 photos et 5 vidéos ajoutées", without the kind that did not change. */
function describe(photos: Changes, videos: Changes, change: keyof Changes, verb: string): string {
  const parts = [
    photos[change] > 0 && count(photos[change], 'photo'),
    videos[change] > 0 && count(videos[change], 'vidéo'),
  ].filter(Boolean)
  if (parts.length === 0) return ''
  const plural = photos[change] + videos[change] > 1 ? 's' : ''
  return `${parts.join(' et ')} ${verb}${plural}`
}
