import assert from 'node:assert/strict'
import test from 'node:test'

import { buildTree, pathTo, contentsOf, treeRows } from './folders.ts'

const tree = () =>
  buildTree(
    [
      { key: '', count: 1, unread: 0, videos: 1, cover: null },
      { key: '2020/plage 10', count: 4, unread: 0, videos: 0, cover: 'ten' },
      { key: '2020/plage 2', count: 3, unread: 5, videos: 2, cover: 'two' },
      { key: '2020/Été/soir/feu', count: 0, unread: 2, videos: 0, cover: null },
    ],
    'Photos',
  )

test('folders without photos of their own link the others to the root', () => {
  const root = tree()
  assert.deepEqual([root.name, root.own, root.total], ['Photos', 1, 8])
  const [year] = root.children
  assert.deepEqual([year?.path, year?.own, year?.total], ['2020', 0, 7])
})

test('a folder is illustrated by its subfolders if it has nothing itself', () => {
  const root = tree()
  const year = root.children[0]!
  assert.deepEqual(year.children.map(({ cover }) => cover), [null, 'two', 'ten'])
  // The first one in the order of the page.
  assert.deepEqual([root.cover, year.cover], ['two', 'two'])
})

test('photos not read yet are counted up to the root', () => {
  const root = tree()
  assert.deepEqual([root.ownUnread, root.unread], [0, 7])
  assert.deepEqual([root.ownVideos, root.videos], [1, 3])
  // toLocaleString separates thousands with a narrow space that cannot break.
  const text = (count: number, unread: number, videos = 0) =>
    contentsOf(buildTree([{ key: '', count, unread, videos, cover: null }], 'Photos')).replace(/\s/g, ' ')
  assert.equal(text(1200, 0), '1 200 photos')
  assert.equal(text(0, 1), '1 photo à lire')
  assert.equal(text(10_749, 9_251), '10 749 sur 20 000 photos')
  assert.equal(text(10, 0, 4), '6 photos et 4 vidéos')
  assert.equal(text(6, 4, 4), '6 sur 10 fichiers')
  assert.equal(text(0, 2, 2), '2 vidéos à lire')
})

test('folders are sorted as in the file explorer', () => {
  const names = tree().children[0]?.children.map((folder) => folder.name)
  assert.deepEqual(names, ['Été', 'plage 2', 'plage 10'])
})

test('a folder that has disappeared leads to its closest parent', () => {
  const paths = (path: string) => pathTo(tree(), path).map((folder) => folder.path)
  assert.deepEqual(paths('2020/plage 2'), ['', '2020', '2020/plage 2'])
  assert.deepEqual(paths('2020/plage 2/gone'), ['', '2020', '2020/plage 2'])
  // "plage 1" does not exist, and must not be taken for "plage 10".
  assert.deepEqual(paths('2020/plage 1'), ['', '2020'])
  assert.deepEqual(paths('gone'), [''])
})

test('only unfolded folders show their content', () => {
  const lines = (...unfolded: string[]) =>
    treeRows(tree(), new Set(unfolded)).map(({ folder, depth }) => `${depth} ${folder.name}`)
  assert.deepEqual(lines(), ['0 Photos'])
  assert.deepEqual(lines('', '2020'), ['0 Photos', '1 2020', '2 Été', '2 plage 2', '2 plage 10'])
})

test('an empty library is a single folder', () => {
  assert.deepEqual(buildTree([], 'Photos').children, [])
})
