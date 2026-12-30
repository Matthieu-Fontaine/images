import type { FileCounts, Storage } from './api.ts'
import { count, countOf, fileSize } from './text.ts'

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

export const applicationSize = ({ application }: Storage) =>
  Object.values(application).reduce((sum, bytes) => sum + bytes, 0)

/** What the application keeps, one line each. */
export const applicationDetails = ({ application, folder }: Storage) =>
  [
    `Miniatures : ${fileSize(application.thumbnails)}`,
    `Modèles de reconnaissance : ${fileSize(application.models)}`,
    `Visages et noms : ${fileSize(application.faces)}`,
    `Index : ${fileSize(application.index)}`,
    'Pour tous les dossiers déjà ouverts',
    `Rangé dans ${folder}`,
  ].join('\n')
