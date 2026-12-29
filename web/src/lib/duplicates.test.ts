import assert from 'node:assert/strict'
import test from 'node:test'

import type { ScanEnd } from './api.ts'
import { incompleteReason } from './duplicates.ts'

const none = { added: 0, modified: 0, moved: 0 }
const completed: ScanEnd = { outcome: 'completed', photos: none, videos: none, without_ffmpeg: 0 }

test('nothing to say once every photo was compared', () => {
  assert.equal(incompleteReason({ progress: null, last: completed }, 0), '')
})

test('a running scan is announced, even after a complete one', () => {
  // Nothing is unread during the inventory: new photos are not known yet.
  const progress = { phase: 'inventory', found: 12 } as const
  assert.match(incompleteReason({ progress, last: completed }, 0), /^Scan en cours/)
})

test('a scan that did not finish is announced', () => {
  const interrupted: ScanEnd = { outcome: 'interrupted' }
  assert.match(incompleteReason({ progress: null, last: interrupted }, 0), /^Scan interrompu/)
  const failed: ScanEnd = { outcome: 'failed', message: 'disque absent' }
  assert.match(incompleteReason({ progress: null, last: failed }, 0), /a échoué/)
})

test('files that could not be read are counted', () => {
  const reason = (unread: number) => incompleteReason({ progress: null, last: completed }, unread)
  assert.match(reason(1), /1 fichier n'a pas pu être lu\./)
  assert.match(reason(2), /2 fichiers n'ont pas pu être lus\./)
})
