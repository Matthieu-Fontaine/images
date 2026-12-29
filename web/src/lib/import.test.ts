import assert from 'node:assert/strict'
import test from 'node:test'

import type { ImportProgress, ImportReport, ImportSummary } from './api.ts'
import {
  analysisStep,
  ignoredFiles,
  importStep,
  importTab,
  isComplete,
  isImporting,
  listedPart,
  setAside,
  tallied,
  withSource,
} from './import.ts'

const copying = (bytes_done: number, bytes_total: number) =>
  ({
    state: 'copying',
    progress: { finished: 0, total: 1, bytes_done, bytes_total, file: null, checking: false },
  }) as const

const listing = (found: number, folders: number, folders_expected: number | null) =>
  ({ step: 'listing', found, folders, folders_expected }) as const

const comparing = {
  step: 'comparing',
  finished: 1,
  total: 3,
  bytes_read: 1024,
  bytes_total: 2048,
  file: { path: 'DCIM/a.jpg', bytes_done: 1, bytes_total: 2 },
} as const

test('the listing is measured against the last one, never announcing its end', () => {
  assert.equal(listedPart(listing(5, 10, null)), null)
  assert.equal(listedPart(listing(5, 10, 40)), 0.25)
  assert.equal(listedPart(listing(5, 60, 40)), 0.99)
  assert.equal(listedPart(comparing), null)
})

test('the user follows three steps', () => {
  const step = (progress: ImportProgress) => importStep({ state: 'analysing', progress }).number
  assert.equal(step({ step: 'connecting' }), 1)
  assert.equal(step(listing(0, 0, null)), 1)
  assert.equal(step(comparing), 2)
  assert.deepEqual(importStep(copying(0, 1)), { number: 3, name: 'Copie' })
})

test('the tab shows how far the copy is, never announcing its end too early', () => {
  assert.equal(importTab({ state: 'idle' }), 'Importer')
  assert.equal(importTab(copying(45, 100)), 'Importer (45\u00a0%)')
  assert.equal(importTab(copying(999, 1000)), 'Importer (99\u00a0%)')
  assert.equal(importTab(copying(0, 0)), 'Importer (0\u00a0%)')
})

test('the library is in use during an analysis and a copy only', () => {
  assert.ok(isImporting(copying(0, 1)))
  assert.ok(isImporting({ state: 'analysing', progress: listing(1, 0, null) }))
  assert.ok(!isImporting({ state: 'failed', message: '' }))
})

test('a source is added once', () => {
  assert.deepEqual(withSource(['E:\\'], 'F:\\DCIM'), ['E:\\', 'F:\\DCIM'])
  assert.deepEqual(withSource(['E:\\'], 'E:\\'), ['E:\\'])
})

test('what Android keeps for itself is named', () => {
  const left = (thumbnail_folders: number, trashed: number) =>
    setAside({ thumbnail_folders, trashed } as ImportSummary)
  assert.equal(left(0, 0), '')
  assert.equal(left(1, 0), '1 dossier de miniatures')
  assert.equal(left(3, 12), '3 dossiers de miniatures et 12 fichiers de la corbeille')
})

test('steps of the analysis', () => {
  assert.equal(analysisStep({ step: 'connecting' }), 'Connexion au téléphone')
  assert.equal(
    analysisStep(listing(2, 0, null)),
    '2 fichiers trouvés',
  )
  assert.equal(analysisStep(listing(248, 31, null)), '248 fichiers trouvés dans 31 dossiers')
  assert.equal(analysisStep(comparing), '1 sur 3 fichiers')
})

test('photos and videos are counted apart', () => {
  const tally = { new: 0, present: 0, repeated: 0 }
  const summary: ImportSummary = {
    photos: { ...tally, new: 12 },
    videos: { ...tally, new: 3, present: 1 },
    bytes_to_copy: 0,
    ignored: [],
    thumbnail_folders: 0,
    trashed: 0,
    folders: [],
    problems: [],
  }
  assert.equal(tallied(summary, 'new'), '12 photos et 3 vidéos')
  assert.equal(tallied(summary, 'present'), '1 vidéo')
})

test('ignored files are named by their extension, the rarest together', () => {
  assert.equal(
    ignoredFiles([
      { extension: 'gif', count: 24 },
      { extension: '', count: 3 },
    ]),
    '24 .gif, 3 sans extension',
  )
  const many = ['a', 'b', 'c', 'd', 'e', 'f', 'g'].map((extension) => ({ extension, count: 1 }))
  assert.equal(ignoredFiles(many), '1 .a, 1 .b, 1 .c, 1 .d, 1 .e, 2 autres')
})

test('an import is complete only if nothing was left behind', () => {
  const report: ImportReport = {
    folder: 'Import', photos: 1, videos: 0, refused: [], remaining: 0, stopped: null,
  }
  assert.ok(isComplete(report))
  assert.ok(!isComplete({ ...report, remaining: 1, stopped: 'importation arrêtée' }))
  assert.ok(!isComplete({ ...report, refused: [{ path: 'a.jpg', reason: 'illisible' }] }))
})
