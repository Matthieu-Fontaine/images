import assert from 'node:assert/strict'
import test from 'node:test'

import { absentPhotos, boundsOf, clusterSize, samePhotos, toFeatures } from './map.ts'

const photo = (id: number, latitude: number, longitude: number) => ({
  id,
  hash: `h${id}`,
  latitude,
  longitude,
})

test('longitude comes first on the map, unlike in the index', () => {
  const [feature] = toFeatures([photo(7, 48.75, 2.5)]).features
  assert.deepEqual(feature?.geometry.coordinates, [2.5, 48.75])
  assert.deepEqual(feature?.properties, { id: 7, hash: 'h7' })
})

test('bounds contain every photo', () => {
  const photos = [photo(1, 48.75, 2.5), photo(2, -33.5, 151.25), photo(3, 40, -74)]
  assert.deepEqual(boundsOf(photos), [-74, -33.5, 151.25, 48.75])
  assert.deepEqual(boundsOf(photos.slice(0, 1)), [2.5, 48.75, 2.5, 48.75])
  assert.equal(boundsOf([]), null)
})

test('large numbers get larger circles', () => {
  assert.ok(clusterSize(2) < clusterSize(10) && clusterSize(10) < clusterSize(12_345))
})

test('photos missing from the map are counted', () => {
  const none = { located: 0, located_hidden: 0, unchecked: 0 }
  assert.equal(absentPhotos(1000, 317, none), '683 photos sans position')
  assert.equal(absentPhotos(10, 10, none), '')
  // Not looked at yet: nobody knows whether they have a position.
  const scanning = { located: 500, located_hidden: 0, unchecked: 400 }
  assert.equal(absentPhotos(1000, 500, scanning), '100 photos sans position · 400 photos à vérifier')
  // The list of photos can be more recent than their number.
  assert.equal(absentPhotos(9, 10, none), '')
  assert.equal(absentPhotos(10, 0, none), 'Aucune photo de cette bibliothèque n’a de position.')
})

test('an empty map does not mean that no photo has a position', () => {
  const later = 'Aucune photo à placer sur la carte pour l’instant.'
  assert.equal(absentPhotos(10, 0, { located: 0, located_hidden: 5, unchecked: 0 }), later)
  assert.equal(absentPhotos(10, 0, { located: 0, located_hidden: 0, unchecked: 9 }), later)
})

test('the same photos are not drawn again', () => {
  const photos = [photo(1, 48.75, 2.5), photo(2, -33.5, 151.25)]
  assert.ok(samePhotos(photos, structuredClone(photos)))
  assert.ok(!samePhotos(photos, photos.slice(0, 1)))
  assert.ok(!samePhotos(photos, [photo(1, 48.75, 2.5), photo(2, -33.5, 150)]))
})
