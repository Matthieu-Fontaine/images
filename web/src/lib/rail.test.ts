import assert from 'node:assert/strict'
import test from 'node:test'

import { heightOf, labelsOf, monthAt, monthOf, ticksOf, weekAt, weekFrom, yearsOf } from './rail.ts'

const week = (key: string, count = 1) => ({ key, count, videos: 0 })
const weeks = [week('2026-07-13', 4), week('2026-07-06', 2), week('2026-01-05'), week('2012-03-05')]
const years = yearsOf(weeks)

test('a week belongs to the month that has most of its days', () => {
  assert.deepEqual(monthOf('2026-06-29'), { year: 2026, month: 6 })
  assert.deepEqual(monthOf('2025-12-29'), { year: 2026, month: 0 })
})

test('only years with photos are on the scale', () => {
  assert.deepEqual(years.map(({ year }) => year), [2026, 2012])
  assert.equal(years[0]!.months[6], 6)
})

test('a place on the scale gives back its month', () => {
  for (const { year } of years) {
    for (let month = 0; month < 12; month++) {
      const place = heightOf(years, { year, month }) + 0.001
      assert.deepEqual(monthAt(years, place), { year, month })
    }
  }
  assert.deepEqual(monthAt(years, -1), { year: 2026, month: 11 })
  assert.deepEqual(monthAt(years, 2), { year: 2012, month: 0 })
  assert.equal(monthAt([], 0.5), undefined)
})

test('a month without photos leads to those just before it', () => {
  assert.equal(weekAt(weeks, { year: 2026, month: 6 }), '2026-07-13')
  assert.equal(weekAt(weeks, { year: 2026, month: 3 }), '2026-01-05')
  assert.equal(weekAt(weeks, { year: 2000, month: 0 }), '2012-03-05')
  assert.equal(weekAt([], { year: 2000, month: 0 }), undefined)
})

test('every step leads to other photos, until the end', () => {
  const july = { year: 2026, month: 6 }
  const january = { year: 2026, month: 0 }
  assert.equal(weekFrom(weeks, july, -1), '2026-01-05')
  assert.equal(weekFrom(weeks, january, 1), '2026-07-13')
  assert.equal(weekFrom(weeks, january, -12), '2012-03-05')
  assert.equal(weekFrom(weeks, july, 1), '2026-07-13')
  assert.equal(weekFrom(weeks, { year: 2012, month: 2 }, -1), '2012-03-05')
})

test('lines and names adapt to the room', () => {
  assert.equal(ticksOf(years, 800).length, 24)
  assert.equal(ticksOf(years, 20).length, 4)
  assert.equal(Math.max(...ticksOf(years, 800).map(({ length }) => length)), 1)
  const many = Array.from({ length: 40 }, (_, index) => ({ year: 2026 - index, months: [] }))
  assert.equal(labelsOf(many, 480).length, 20)
  assert.equal(labelsOf(years, 480).length, 2)
})
