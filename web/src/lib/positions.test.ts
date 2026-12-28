import assert from 'node:assert/strict'
import test from 'node:test'

import { positionSummary } from './positions.ts'

const summary = (located: number, located_hidden = 0, unchecked = 0) =>
  positionSummary({ located, located_hidden, unchecked })

test('photos with a position are counted in one sentence', () => {
  assert.equal(summary(0), 'Aucune photo n’a de position')
  assert.equal(summary(1), '1 photo a une position')
  assert.equal(
    summary(320, 5, 1),
    '320 photos ont une position · 5 autres non affichées (HEIC) · 1 photo à vérifier',
  )
})

test('the sentence never says "none" when that is not certain', () => {
  assert.equal(summary(0, 1), '1 photo a une position, non affichée (HEIC)')
  assert.equal(summary(0, 0, 40), 'Positions pas encore cherchées dans 40 photos')
})
