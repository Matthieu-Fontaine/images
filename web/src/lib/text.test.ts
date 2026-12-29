import assert from 'node:assert/strict'
import test from 'node:test'

import { contents, count, countOf, dateAndTime, duration, fileName, fileSize, folderOf, fullDate, localDateAndTime, monthTitle, quoted, weekTitle } from './text.ts'

test('week titles only say what is useful', () => {
  assert.equal(weekTitle('2025-07-14', 2026), '14 au 20 juillet 2025')
  assert.equal(weekTitle('2025-07-28', 2026), '28 juillet au 3 août 2025')
  assert.equal(weekTitle('2024-12-30', 2026), '30 décembre 2024 au 5 janvier 2025')
  assert.equal(weekTitle('2024-07-01', 2024), '1er au 7 juillet')
  assert.equal(weekTitle('2025-12-29', 2026), '29 décembre 2025 au 4 janvier')
  assert.equal(monthTitle({ year: 2026, month: 7 }), 'Août 2026')
})

test('dates are shown as the camera recorded them', () => {
  assert.equal(dateAndTime('2019-07-14T00:05:09'), '14 juillet 2019 à 00:05')
  assert.equal(fullDate('2019-07-14T00:05:09'), 'Dimanche 14 juillet 2019')
})

test('moments are shown in local time', () => {
  // Built from local time, so that the test holds in every time zone.
  const moment = new Date(2026, 6, 1, 0, 5).toISOString()
  assert.equal(localDateAndTime(moment), '1er juillet 2026 à 00:05')
})

test('quotes stay with the name', () => {
  assert.equal(quoted('Été'), '«\u00a0Été\u00a0»')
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

test('durations look like those of a player', () => {
  assert.equal(duration(400), '0:00')
  assert.equal(duration(65_000), '1:05')
  assert.equal(duration(59_600), '1:00')
  assert.equal(duration(3_665_000), '1:01:05')
})

test('photos and videos are told apart, without the kind that is absent', () => {
  assert.equal(contents(15, 3), '12 photos et 3 vidéos')
  assert.equal(contents(2, 1), '1 photo et 1 vidéo')
  assert.equal(contents(12, 0), '12 photos')
  assert.equal(contents(3, 3), '3 vidéos')
  assert.equal(contents(0, 0), '0 photo')
})

test('a part is shown with its total, unless it is complete', () => {
  assert.equal(countOf(4, 18, 'photo'), '4 sur 18 photos')
  assert.equal(countOf(0, 1, 'vidéo'), '0 sur 1 vidéo')
  assert.equal(countOf(18, 18, 'photo'), '18 photos')
})

test('sizes use the largest unit that fits', () => {
  assert.equal(fileSize(0), '0 octet')
  assert.equal(fileSize(1023), '1 023 octets'.replace(' ', '\u202f'))
  assert.equal(fileSize(1024), '1 Ko')
  assert.equal(fileSize(1.5 * 1024 ** 2), '1,5 Mo')
  assert.equal(fileSize(1024 ** 3), '1 Go')
  assert.equal(fileSize(5000 * 1024 ** 4).replace(/\s/g, ' '), '5 000 To')
})
