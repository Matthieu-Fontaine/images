import type { FileCounts } from './api.ts'
import { count, countOf } from './text.ts'

/** How many files can be used, out of all those on the disk. */
export const totalOf = ({ ready, unread, failed }: FileCounts, noun: string) =>
  countOf(ready, ready + unread + failed, noun)

/** Why the first number is smaller than the second, or an empty text. */
export function missingReason(photos: FileCounts, videos: FileCounts): string {
  const reasons = [
    photos.unread > 0 && `${count(photos.unread, 'photo')} à lire`,
    photos.failed > 0 && `${count(photos.failed, 'photo non affichable', 'photos non affichables')} (HEIC ou autre)`,
    videos.unread > 0 && `${count(videos.unread, 'vidéo')} à lire`,
    videos.failed > 0 && count(videos.failed, 'vidéo illisible', 'vidéos illisibles'),
  ].filter(Boolean)
  return reasons.join('\n')
}
