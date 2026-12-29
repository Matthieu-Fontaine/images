import assert from 'node:assert/strict'
import test from 'node:test'

import { scanProgress, scanSummary } from './scan.ts'

const none = { added: 0, modified: 0, moved: 0 }

test('a scan tells photos and videos apart', () => {
  const photos = { added: 40, modified: 1, moved: 0 }
  const videos = { added: 5, modified: 0, moved: 2 }
  assert.equal(
    scanSummary({ outcome: 'completed', photos, videos, without_ffmpeg: 0 }),
    'Dernier scan : 40 photos et 5 vidéos ajoutées, 1 photo modifiée, 2 vidéos déplacées',
  )
})

test('one photo and one video are plural together', () => {
  const one = { ...none, added: 1 }
  const summary = (photos: typeof one, videos: typeof one) =>
    scanSummary({ outcome: 'completed', photos, videos, without_ffmpeg: 0 })
  assert.equal(summary(one, one), 'Dernier scan : 1 photo et 1 vidéo ajoutées')
  assert.equal(summary(none, one), 'Dernier scan : 1 vidéo ajoutée')
})

test('nothing new, or no complete scan', () => {
  assert.equal(scanSummary({ outcome: 'completed', photos: none, videos: none, without_ffmpeg: 0 }), 'Bibliothèque à jour')
  assert.equal(scanSummary({ outcome: 'interrupted' }), '')
  assert.equal(scanSummary(null), '')
})

test('a running scan says how far it is', () => {
  assert.deepEqual(scanProgress({ phase: 'inventory', found: 2 }), {
    text: 'Inventaire : 2 fichiers trouvés',
    label: 'Inventaire',
  })
  const reading = scanProgress({ phase: 'reading', finished: 4, total: 18 })
  assert.equal(reading.text, 'Lecture : 4 sur 18 photos')
  // Videos are measured by their size, not by their number.
  const videos = scanProgress({
    phase: 'videos',
    finished: 1,
    total: 2,
    bytes_read: 1024,
    bytes_total: 4096,
  })
  assert.deepEqual([videos.value, videos.max], [1024, 4096])
})
