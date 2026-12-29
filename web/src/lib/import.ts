import type { IgnoredFiles, ImportProgress, ImportReport, ImportStatus, ImportSummary } from './api.ts'
import { percent } from './pace.ts'
import { contents, count, countOf } from './text.ts'

export const isImporting = ({ state }: ImportStatus) => state === 'analysing' || state === 'copying'

/** Shown even when another tab is open: "Importer" or "Importer (45 %)". */
export function importTab(status: ImportStatus): string {
  if (status.state !== 'copying') return 'Importer'
  const { bytes_done, bytes_total } = status.progress
  return `Importer (${percent(bytes_done, bytes_total)}\u00a0%)`
}

/** Adds a folder, once. */
export const withSource = (sources: string[], path: string) =>
  sources.includes(path) ? sources : [...sources, path]

/** What the analysis is doing, before it compares. */
export function analysisStep(progress: ImportProgress): string {
  switch (progress.step) {
    case 'connecting':
      return 'Connexion au téléphone'
    case 'library':
      return `Vérification de la bibliothèque : ${count(progress.found, 'fichier')}`
    case 'listing': {
      const found = count(progress.found, 'fichier trouvé', 'fichiers trouvés')
      return progress.folders > 0 ? `${found} dans ${count(progress.folders, 'dossier')}` : found
    }
    case 'comparing':
      return countOf(progress.finished, progress.total, 'fichier')
  }
}

/** Part of the listing done, from 0 to 1, guessed from the last time. Null when
    there is nothing to guess from. */
export function listedPart(progress: ImportProgress): number | null {
  if (progress.step !== 'listing' || !progress.folders_expected) return null
  // There may be more folders than the last time: never announce the end.
  return Math.min(progress.folders / progress.folders_expected, 0.99)
}

/** The user follows three steps, whatever the application does in each. */
export function importStep(status: ImportStatus): { number: number; name: string } {
  if (status.state === 'copying') return { number: 3, name: 'Copie' }
  const comparing = status.state === 'analysing' && status.progress.step === 'comparing'
  return comparing ? { number: 2, name: 'Comparaison' } : { number: 1, name: 'Recherche' }
}

export const newCount = ({ photos, videos }: ImportSummary) => photos.new + videos.new

/** "12 photos et 3 vidéos", for the files counted under this name. */
export function tallied({ photos, videos }: ImportSummary, name: 'new' | 'present' | 'repeated'): string {
  return contents(photos[name] + videos[name], videos[name])
}

export const talliedCount = ({ photos, videos }: ImportSummary, name: 'present' | 'repeated') =>
  photos[name] + videos[name]

const SHOWN_EXTENSIONS = 5

/** "24 .gif, 3 .xmp, 1 sans extension", then the others together. */
export function ignoredFiles(ignored: IgnoredFiles[]): string {
  const total = (files: IgnoredFiles[]) => files.reduce((sum, { count }) => sum + count, 0)
  const parts = ignored
    .slice(0, SHOWN_EXTENSIONS)
    .map(({ extension, count }) =>
      `${count.toLocaleString('fr-FR')} ${extension ? `.${extension}` : 'sans extension'}`,
    )
  const others = total(ignored.slice(SHOWN_EXTENSIONS))
  if (others > 0) parts.push(count(others, 'autre'))
  return parts.join(', ')
}

export const ignoredCount = (ignored: IgnoredFiles[]) =>
  ignored.reduce((sum, { count }) => sum + count, 0)

/** What Android keeps for itself. Empty if there is nothing. */
export function setAside({ thumbnail_folders, trashed }: ImportSummary): string {
  const parts = []
  if (thumbnail_folders > 0) {
    parts.push(count(thumbnail_folders, 'dossier de miniatures', 'dossiers de miniatures'))
  }
  if (trashed > 0) {
    parts.push(count(trashed, 'fichier de la corbeille', 'fichiers de la corbeille'))
  }
  return parts.join(' et ')
}

/** Whether something in the sources is still not in the library. */
export const isComplete = (report: ImportReport) =>
  report.remaining === 0 && report.refused.length === 0

export const copiedCount = ({ photos, videos }: ImportReport) => photos + videos
