import type { Operation } from './api.ts'
import { count } from './text.ts'

/** Photos that undoing would try to bring back. */
export const remaining = (operation: Operation) =>
  operation.undoes === null ? operation.moved - operation.undone : 0

export function operationTitle({ moved, undoes }: Operation): string {
  return undoes === null
    ? count(moved, 'photo déplacée', 'photos déplacées')
    : count(moved, 'photo remise à sa place', 'photos remises à leur place')
}

/** What the user should know besides the title, or an empty text. */
export function operationNotes({ moved, undone, refused, uncertain }: Operation): string {
  const notes = [
    undone > 0 && (undone === moved ? 'annulé' : count(undone, 'photo revenue', 'photos revenues')),
    refused > 0 && count(refused, 'photo restée en place', 'photos restées en place'),
    uncertain > 0 && count(uncertain, 'photo à vérifier', 'photos à vérifier'),
  ]
  return notes.filter(Boolean).join(', ')
}
