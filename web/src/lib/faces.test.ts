import assert from 'node:assert/strict'
import test from 'node:test'

import type { Correction, FaceAnalysis, FaceGroup, FaceStatus, Photo } from './api.ts'
import {
  analysisLabel,
  correctionText,
  expectedTime,
  facesTab,
  firstShown,
  frameInTile,
  sameName,
  splitGroups,
  weeksOfPhotos,
  withLatest,
} from './faces.ts'

const group = (number: number, photos: number, name: string | null = null): FaceGroup => ({
  number,
  name,
  photos,
  portrait: null,
})

test('groups are split by what can be done with them', () => {
  const groups = [group(1, 9), group(2, 4, 'Léa'), group(3, 2), group(4, 1), group(5, 0, 'Paul')]
  const { named, toName, alone } = splitGroups(groups)
  const numbers = (groups: FaceGroup[]) => groups.map(({ number }) => number)
  // Someone with a name is never put away with the unknown, even alone.
  // Paul is only in another folder.
  assert.deepEqual(numbers(named), [2])
  assert.deepEqual(numbers(toName), [1, 3])
  assert.deepEqual(numbers(alone), [4])
})

test('small groups are put away, unless there would be little to see', () => {
  const large = Array.from({ length: 12 }, (_, index) => group(index, 20 - index))
  assert.equal(firstShown([...large, group(20, 3), group(21, 2)]), 12)
  assert.equal(firstShown([group(1, 5), group(2, 3), group(3, 2)]), 8)
})

test('a name already given is recognised whatever its capital letters and spaces', () => {
  const groups = [group(1, 5, 'Mamie Élise'), group(2, 3), group(3, 2)]
  assert.equal(sameName(groups, 2, ' mamie  élise ')?.number, 1)
  assert.equal(sameName(groups, 1, 'MAMIE ÉLISE'), undefined)
  assert.equal(sameName(groups, 2, '  '), undefined)
  assert.equal(sameName(groups, 2, 'Élise'), undefined)
})

const photo = (id: number, taken_at: string, width = 300, height = 200) =>
  ({ id, taken_at, width, height }) as Photo

test('photos are put together by week, from Monday to Sunday', () => {
  const weeks = weeksOfPhotos([
    photo(1, '2025-07-20T23:59:59'),
    photo(2, '2025-07-14T00:00:00', 200, 300),
    photo(3, '2025-07-13T12:00:00'),
    photo(4, '2020-01-01T00:00:00'),
  ])
  assert.deepEqual(
    weeks.map(({ key, count, shapes }) => [key, count, shapes]),
    [
      ['2025-07-14', 2, [150, 66]],
      ['2025-07-07', 1, [150]],
      ['2019-12-30', 1, [150]],
    ],
  )
})

test('the frame follows a photo that is wider or taller than its tile', () => {
  const face = { left: 0.25, top: 0.5, width: 0.5, height: 0.25 }
  const percent = { left: 25, top: 50, width: 50, height: 25 }
  assert.deepEqual(frameInTile(face, { width: 300, height: 200 }, 1.5), percent)
  // Of a panorama twice as wide as its tile, a quarter is cut on each side.
  const wide = frameInTile(face, { width: 600, height: 100 }, 3)
  assert.deepEqual(wide, { left: 0, top: 50, width: 100, height: 25 })
  const tall = frameInTile(face, { width: 100, height: 400 }, 0.5)
  assert.deepEqual(tall, { left: 25, top: 50, width: 50, height: 50 })
})

const status = (
  counts: Partial<FaceStatus['counts']>,
  analysis: FaceAnalysis = { state: 'idle' },
): FaceStatus => ({
  analysis,
  models: { finding: 'A', recognising: 'B' },
  counts: { analysed: 0, remaining: 0, faces: 0, groups: 0, alone: 0, waiting: 0, ...counts },
})

test('the button says what remains to be done', () => {
  assert.equal(analysisLabel(status({ remaining: 12 })), 'Chercher les visages')
  assert.equal(analysisLabel(status({ analysed: 12 })), '')
  assert.equal(analysisLabel(status({ analysed: 5, waiting: 3 })), 'Terminer le regroupement')
  assert.equal(
    analysisLabel(status({ analysed: 5, remaining: 1 })),
    'Analyser 1 nouvelle photo',
  )
  const done = (stopped: boolean, skipped: number): FaceAnalysis => ({
    state: 'done',
    report: {
      analysed: 5,
      faces: 5,
      stopped,
      skipped: Array.from({ length: skipped }, () => ({ path: 'a.jpg', reason: '' })),
    },
  })
  const some = { analysed: 5, remaining: 2 }
  assert.equal(analysisLabel(status(some, done(true, 0))), 'Reprendre : 2 photos')
  assert.equal(analysisLabel(status(some, done(false, 2))), 'Réessayer 2 photos')
  assert.equal(analysisLabel(status(some, done(false, 1))), 'Analyser 2 nouvelles photos')
})

test('the menu shows how far the search has got, never 100 % before its end', () => {
  const running = (finished: number, total: number) =>
    facesTab({ state: 'running', finished, total, faces: 0, latest: null })
  assert.equal(facesTab({ state: 'idle' }), 'Visages')
  assert.equal(running(0, 0), 'Visages')
  assert.equal(running(4, 85), 'Visages (4\u00a0%)')
  assert.equal(running(85, 85), 'Visages (99\u00a0%)')
  assert.equal(facesTab({ state: 'grouping' }), 'Visages (99\u00a0%)')
})

test('each face found is shown once, the latest first', () => {
  const face = (photo: string, left = 0) => ({
    photo,
    frame: { left, top: 0, width: 0.1, height: 0.1 },
  })
  let shown = withLatest([], null)
  assert.deepEqual(shown, [])
  // The third is the same as the second: nothing was found meanwhile.
  for (const latest of [face('a'), face('b'), face('b'), face('b', 0.5)]) {
    shown = withLatest(shown, latest)
  }
  assert.deepEqual(shown, [face('b', 0.5), face('b'), face('a')])
  for (let index = 0; index < 100; index++) shown = withLatest(shown, face(`${index}`))
  assert.equal(shown.length, 40)
  assert.deepEqual(shown[0], face('99'))
})

test('the latest correction is told in a few words', () => {
  const text = (action: Correction['action'], before: string | null, after: string | null, faces = 0) =>
    correctionText({ id: 1, action, before, after, faces, made_at: null, undone_at: null }).replaceAll('\u00a0', ' ')
  assert.equal(text('name', null, 'Léa'), 'Nom « Léa » donné')
  assert.equal(text('name', 'Lea', 'Léa'), '« Lea » renommé en « Léa »')
  assert.equal(text('name', 'Léa', null), 'Nom « Léa » retiré')
  assert.equal(text('join', null, 'Léa', 12), '12 visages réunis à « Léa »')
  assert.equal(text('join', 'Lili', 'Léa', 12), '« Lili » réuni à « Léa »')
  assert.equal(text('remove', 'Léa', null, 1), '1 visage retiré de « Léa »')
  assert.equal(text('remove', null, null, 2), "2 visages retirés d'un groupe")
  assert.equal(text('give', 'Léa', 'Paul', 3), '3 visages donnés à « Paul »')
})

test('the time expected is a rough guess', () => {
  assert.equal(expectedTime(85), 'moins de 2 minutes')
  assert.equal(expectedTime(8_750), 'environ 30 minutes')
  assert.equal(expectedTime(17_955), 'environ 1 h')
  assert.equal(expectedTime(21_840), 'environ 1 h 15')
  assert.equal(expectedTime(175_000), 'environ 9 h 45')
})
