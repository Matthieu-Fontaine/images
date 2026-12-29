import assert from 'node:assert/strict'
import test from 'node:test'

import type { Operation } from './api.ts'
import { operationNotes, operationTitle, remaining } from './history.ts'

const operation = (changes: Partial<Operation>): Operation => ({
  id: 1,
  started_at: '2026-12-27T22:43:00Z',
  undoes: null,
  source: 'a',
  destination: 'b',
  moved: 3,
  undone: 0,
  refused: 0,
  uncertain: 0,
  ...changes,
})

test('only what has not come back can be undone', () => {
  assert.equal(remaining(operation({})), 3)
  assert.equal(remaining(operation({ undone: 2 })), 1)
  assert.equal(remaining(operation({ undone: 3 })), 0)
  // An undo is not undone: the photos are moved again instead.
  assert.equal(remaining(operation({ undoes: 7 })), 0)
})

test('an undo does not look like a move', () => {
  assert.equal(operationTitle(operation({})), '3 fichiers déplacés')
  assert.equal(operationTitle(operation({ undoes: 7, moved: 1 })), '1 fichier remis à sa place')
})

test('notes tell what differs from a plain move', () => {
  assert.equal(operationNotes(operation({})), '')
  assert.equal(operationNotes(operation({ undone: 3 })), 'annulé')
  assert.equal(
    operationNotes(operation({ undone: 1, refused: 2, uncertain: 1 })),
    '1 fichier revenu, 2 fichiers restés en place, 1 fichier à vérifier',
  )
})
