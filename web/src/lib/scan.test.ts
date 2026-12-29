import assert from 'node:assert/strict'
import test from 'node:test'

import { scanSummary } from './scan.ts'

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
