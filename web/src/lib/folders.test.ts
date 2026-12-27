import assert from 'node:assert/strict'
import test from 'node:test'

import { buildTree, pathTo, treeRows } from './folders.ts'

const tree = () =>
  buildTree(
    [
      { key: '', count: 1 },
      { key: '2020/plage 10', count: 4 },
      { key: '2020/plage 2', count: 3 },
      { key: '2020/Été/soir/feu', count: 2 },
    ],
    'Photos',
  )

test('folders without photos of their own link the others to the root', () => {
  const root = tree()
  assert.deepEqual([root.name, root.own, root.total], ['Photos', 1, 10])
  const [year] = root.children
  assert.deepEqual([year?.path, year?.own, year?.total], ['2020', 0, 9])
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
