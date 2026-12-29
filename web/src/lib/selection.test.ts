import assert from 'node:assert/strict'
import test from 'node:test'

import { extended, toggled, toggledGroup } from './selection.ts'

const shown = [10, 11, 12, 13, 14]

test('a click adds a photo, then removes it', () => {
  const once = toggled(new Set([10]), 12)
  assert.deepEqual([...once], [10, 12])
  assert.deepEqual([...toggled(once, 12)], [10])
})

test('extending adds everything in between, in both directions', () => {
  assert.deepEqual([...extended(new Set([11]), shown, 11, 13)].sort(), [11, 12, 13])
  assert.deepEqual([...extended(new Set([13]), shown, 13, 11)].sort(), [11, 12, 13])
  assert.deepEqual([...extended(new Set([10]), shown, 13, 14)].sort(), [10, 13, 14])
})

test('extending without a starting point adds one photo', () => {
  assert.deepEqual([...extended(new Set(), shown, undefined, 12)], [12])
  // The starting point has left the folder meanwhile.
  assert.deepEqual([...extended(new Set(), shown, 99, 12)], [12])
})

test('a group is completed first, then removed, and the others stay', () => {
  const completed = toggledGroup(new Set([99, 11]), shown)
  assert.deepEqual([...completed].sort((a, b) => a - b), [...shown, 99])
  assert.deepEqual([...toggledGroup(completed, shown)], [99])
})
