import type { Operation } from './api.ts'
import { count } from './text.ts'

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
