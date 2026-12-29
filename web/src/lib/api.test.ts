import assert from 'node:assert/strict'
import test, { afterEach } from 'node:test'

import { getStatus, NoAnswer } from './api.ts'

const realFetch = globalThis.fetch
afterEach(() => {
  globalThis.fetch = realFetch
})

test('an application that is not running is told apart from an error', async () => {
  globalThis.fetch = () => Promise.reject(new TypeError('Failed to fetch'))
  await assert.rejects(getStatus(), NoAnswer)
})

test('an application that answers with an error is running', async () => {
  globalThis.fetch = () =>
    Promise.resolve(Response.json({ error: 'Index illisible.' }, { status: 500 }))
  await assert.rejects(getStatus(), (failure: Error) => {
    assert.ok(!(failure instanceof NoAnswer))
    assert.equal(failure.message, 'Index illisible.')
    return true
  })
})
