import assert from 'node:assert/strict'
import test from 'node:test'

import { count, dateAndTime, fileName, folderOf, weekTitle } from './text.ts'

test('week titles only repeat what changes', () => {
  assert.equal(weekTitle('2025-07-14'), 'Semaine du 14 au 20 juillet 2025')
  assert.equal(weekTitle('2025-07-28'), 'Semaine du 28 juillet au 3 août 2025')
  assert.equal(weekTitle('2024-12-30'), 'Semaine du 30 décembre 2024 au 5 janvier 2025')
  assert.equal(weekTitle('2024-07-01'), 'Semaine du 1er au 7 juillet 2024')
})

test('dates are shown as the camera recorded them', () => {
  assert.equal(dateAndTime('2019-07-14T00:05:09'), '14 juillet 2019 à 00:05')
})

test('paths are split into folder and name', () => {
  assert.deepEqual([folderOf('Été/plage/a.jpg'), fileName('Été/plage/a.jpg')], ['Été/plage', 'a.jpg'])
  assert.deepEqual([folderOf('a.jpg'), fileName('a.jpg')], ['', 'a.jpg'])
})

test('zero and one are singular', () => {
  assert.equal(count(0, 'photo'), '0 photo')
  assert.equal(count(1, 'photo'), '1 photo')
  // The separator is a narrow no-break space.
  assert.equal(count(1234, 'photo').replace(/\s/g, ' '), '1 234 photos')
})
