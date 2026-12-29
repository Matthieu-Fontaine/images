import assert from 'node:assert/strict'
import test from 'node:test'

import { pace, percent, remaining, withSample, type Sample } from './pace.ts'

const MB = 1024 * 1024

test('the pace is that of the last seconds', () => {
  let samples: Sample[] = []
  // 10 MB/s for 20 seconds, then 40 MB/s for 10 seconds.
  for (let second = 0; second <= 20; second++) {
    samples = withSample(samples, { at: second * 1000, bytes: second * 10 * MB })
  }
  assert.equal(pace(samples), 10 * MB)
  for (let second = 1; second <= 10; second++) {
    samples = withSample(samples, { at: (20 + second) * 1000, bytes: (200 + second * 40) * MB })
  }
  assert.equal(pace(samples), 40 * MB)
  assert.ok(samples.length <= 11)
})

test('nothing is announced too early, and a new step starts again', () => {
  assert.equal(pace([]), null)
  const samples = [{ at: 0, bytes: 0 }, { at: 1000, bytes: 5 * MB }]
  assert.equal(pace(samples), null)
  assert.deepEqual(withSample(samples, { at: 2000, bytes: 0 }), [{ at: 2000, bytes: 0 }])
})

test('the time left is said in words', () => {
  assert.equal(remaining(600 * MB, 10 * MB), "moins d'une minute restante")
  assert.equal(remaining(7_000 * MB, 10 * MB), 'environ 12 min restantes')
  assert.equal(remaining(36_000 * MB, 10 * MB), 'environ 1 heure restante')
  assert.equal(remaining(75_000 * MB, 10 * MB), 'environ 2 heures 5 min restantes')
  assert.equal(remaining(MB, null), '')
  // The phone is thinking.
  assert.equal(remaining(MB, 0), '')
  assert.equal(remaining(0, 10 * MB), '')
})

test('100 % is only the end', () => {
  assert.equal(percent(999, 1000), 99)
  assert.equal(percent(1000, 1000), 100)
  assert.equal(percent(0, 0), 0)
  assert.equal(percent(12, 10), 100)
})
