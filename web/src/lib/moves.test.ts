import assert from 'node:assert/strict'
import test from 'node:test'

import type { MoveCheck, PhotoCheck } from './api.ts'
import { inside, origins, photosToMove, summarize } from './moves.ts'

const photo = (id: number, changes: Partial<PhotoCheck> = {}): PhotoCheck => ({
  id,
  path: `x/${id}.jpg`,
  problem: null,
  free_name: null,
  companions: [],
  ...changes,
})

const check: MoveCheck = {
  folder: 'to',
  is_new: false,
  photos: [
    photo(1, { companions: ['1.xmp'] }),
    photo(2, { problem: 'nom pris', free_name: '2 (2).jpg' }),
    photo(3, { problem: 'nom pris', free_name: '3 (2).jpg' }),
    photo(4, { problem: 'introuvable', path: null }),
  ],
}

test('photos are sorted by what the user must decide', () => {
  const summary = summarize(check)
  assert.deepEqual(summary.ready, [1])
  assert.deepEqual(summary.renamings.map(({ id }) => id), [2, 3])
  assert.deepEqual(summary.blocked.map(({ id }) => id), [4])
  assert.deepEqual(summary.companions, ['1.xmp'])
})

test('a photo is never renamed without the agreement of the user', () => {
  const summary = summarize(check)
  assert.deepEqual(photosToMove(summary, new Set()), [{ id: 1 }])
  // Accepting a photo that cannot move has no effect.
  assert.deepEqual(photosToMove(summary, new Set([3, 4])), [{ id: 1 }, { id: 3, name: '3 (2).jpg' }])
})

test('folder paths are joined without an empty part', () => {
  assert.equal(inside('Été', 'plage'), 'Été/plage')
  assert.equal(inside('', 'plage'), 'plage')
  assert.equal(inside('Été', ''), 'Été')
})

test('every folder that photos would leave is listed, but not those of the photos that stay', () => {
  const several: MoveCheck = {
    ...check,
    photos: [
      photo(1, { path: 'a.jpg' }),
      photo(2, { path: '2020/x/b.jpg' }),
      photo(3, { path: '2020/x/c.jpg' }),
      photo(4, { path: 'to/d.jpg', problem: 'déjà là' }),
      photo(5, { path: 'y/a.jpg', problem: 'nom pris', free_name: 'a (2).jpg' }),
    ],
  }
  const list = (accepted: number[]) =>
    origins(several, photosToMove(summarize(several), new Set(accepted)))
  const sure = [{ folder: '2020/x', count: 2 }, { folder: '', count: 1 }]
  assert.deepEqual(list([]), sure)
  assert.deepEqual(list([5]), [...sure, { folder: 'y', count: 1 }])
})
