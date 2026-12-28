import type { Changes, ScanEnd } from './api.ts'
import { count } from './text.ts'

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
