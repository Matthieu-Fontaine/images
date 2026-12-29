import assert from 'node:assert/strict'
import test from 'node:test'

import { weeksOf } from './kinds.ts'

const weeks = [
  { key: '2026-07-13', count: 3, videos: 1, shapes: [150, 0, 75] },
  { key: '2026-07-06', count: 1, videos: 1, shapes: [0] },
]

test('a kind hides the files of the other one, and the weeks left empty', () => {
  assert.deepEqual(weeksOf(weeks, 'all'), weeks)
  assert.deepEqual(weeksOf(weeks, 'photos'), [
    { key: '2026-07-13', count: 2, videos: 0, shapes: [150, 75] },
  ])
  assert.deepEqual(weeksOf(weeks, 'videos'), [
    { key: '2026-07-13', count: 1, videos: 1, shapes: [0] },
    { key: '2026-07-06', count: 1, videos: 1, shapes: [0] },
  ])
})
