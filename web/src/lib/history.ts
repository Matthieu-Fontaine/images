import type {
  Correction,
  HistoryCursor,
  HistoryEntry,
  HistoryEvent,
  ImportedFile,
  Operation,
  PastImport,
} from './api.ts'
import { count, localDateAndTime } from './text.ts'

/** Photos that undoing would try to bring back. */
export const remaining = (operation: Operation) =>
  operation.undoes === null ? operation.moved - operation.undone : 0

export function operationTitle({ moved, undoes }: Operation): string {
  return undoes === null
    ? count(moved, 'fichier déplacé', 'fichiers déplacés')
    : count(moved, 'fichier remis à sa place', 'fichiers remis à leur place')
}

/** What the user should know besides the title, or an empty text. */
export function operationNotes({ moved, undone, refused, uncertain }: Operation): string {
  const notes = [
    undone > 0 && (undone === moved ? 'annulé' : count(undone, 'fichier revenu', 'fichiers revenus')),
    refused > 0 && count(refused, 'fichier resté en place', 'fichiers restés en place'),
    uncertain > 0 && count(uncertain, 'fichier à vérifier', 'fichiers à vérifier'),
  ]
  return notes.filter(Boolean).join(', ')
}

/** What became of one file of a move. */
export function moveOutcome({ state, reason, undone }: HistoryEntry): string {
  if (state === 'moved') return undone ? 'déplacé, puis revenu' : 'déplacé'
  if (state === 'refused') return `resté en place : ${reason}`
  return "interruption : l'emplacement de ce fichier est à vérifier"
}

export const importTitle = ({ copied }: PastImport) =>
  count(copied, 'fichier importé', 'fichiers importés')

export function importNotes({ refused, uncertain }: PastImport): string {
  const notes = [
    refused > 0 && count(refused, 'fichier non copié', 'fichiers non copiés'),
    uncertain > 0 && count(uncertain, 'fichier à vérifier', 'fichiers à vérifier'),
  ]
  return notes.filter(Boolean).join(', ')
}

/** What became of one file of an import. */
export function importOutcome({ state, reason }: ImportedFile): string {
  if (state === 'copied') return 'copié'
  if (state === 'refused') return `non copié : ${reason}`
  return 'interruption : la copie est à vérifier'
}

export const correctionNotes = ({ undone_at }: Correction) =>
  undone_at === null ? '' : `annulé le ${localDateAndTime(undone_at)}`

/** The only correction that can be undone: the latest that still stands. */
export const undoable = (events: HistoryEvent[]) =>
  events.find((event) => event.kind === 'correction' && event.undone_at === null)

/** Where the next page starts. */
export function lastOf(events: HistoryEvent[]): HistoryCursor {
  const last = (kind: HistoryEvent['kind']) => events.filter((event) => event.kind === kind).at(-1)?.id
  return { move: last('move'), import: last('import'), correction: last('correction') }
}
