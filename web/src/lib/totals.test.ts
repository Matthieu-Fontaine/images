import assert from 'node:assert/strict'
import test from 'node:test'

import { applicationDetails, applicationSize, missingReason, totalOf } from './totals.ts'

const complete = { ready: 3, unread: 0, failed: 0 }
const partial = { ready: 10, unread: 5, failed: 2 }

test('the total includes what is not read and what cannot be shown', () => {
  assert.equal(totalOf(partial, 'photo'), '10 sur 17 photos')
  assert.equal(totalOf(complete, 'vidéo'), '3 vidéos')
})

test('the room taken by the application is added up and detailed', () => {
  const application = { thumbnails: 1024 ** 3, index: 1024, faces: 2048, models: 1024 ** 2 }
  const storage = { photos: 5, videos: 7, application, folder: 'C:\\data' }
  assert.equal(applicationSize(storage), 1024 ** 3 + 1024 ** 2 + 3 * 1024)
  assert.deepEqual(applicationDetails(storage).split('\n'), [
    'Miniatures : 1 Go',
    'Modèles de reconnaissance : 1 Mo',
    'Visages et noms : 2 Ko',
    'Index : 1 Ko',
    'Pour tous les dossiers déjà ouverts',
    'Rangé dans C:\\data',
  ])
})

test('the difference is explained', () => {
  assert.equal(missingReason(complete, complete), '')
  assert.equal(missingReason(complete, { ...complete, failed: 1 }), '1 vidéo illisible')
  assert.deepEqual(missingReason(partial, { ...complete, unread: 4 }).split('\n'), [
    '5 photos à lire',
    '2 photos non affichables (HEIC ou autre)',
    '4 vidéos à lire',
  ])
})
