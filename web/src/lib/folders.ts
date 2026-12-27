// The tree of folders, rebuilt from the flat list sent by the server.

import type { Group } from './api.ts'

export interface Folder {
  /** Relative to the library, separated by `/`; empty for the library itself. */
  path: string
  name: string
  /** Photos directly in the folder. */
  own: number
  /** Photos in the folder and everything under it. */
  total: number
  children: Folder[]
}

// "plage 2" before "plage 10", without regard to case, like the file explorer.
const order = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' })

/**
 * `groups` only has the folders that directly contain photos; those in between
 * are added, so that every folder can be reached from the root.
 */
export function buildTree(groups: Group[], rootName: string): Folder {
  const root: Folder = { path: '', name: rootName, own: 0, total: 0, children: [] }
  const known = new Map([['', root]])

  const folderAt = (path: string): Folder => {
    const existing = known.get(path)
    if (existing) return existing
    const slash = path.lastIndexOf('/')
    const folder = { path, name: path.slice(slash + 1), own: 0, total: 0, children: [] }
    known.set(path, folder)
    folderAt(path.slice(0, Math.max(0, slash))).children.push(folder)
    return folder
  }
  for (const { key, count } of groups) folderAt(key).own = count

  const finish = (folder: Folder): number => {
    folder.children.sort((left, right) => order.compare(left.name, right.name))
    folder.total = folder.children.reduce((sum, child) => sum + finish(child), folder.own)
    return folder.total
  }
  finish(root)
  return root
}

/** Folders from the root to this one. Stops at the last that still exists. */
export function pathTo(root: Folder, path: string): Folder[] {
  const chain = [root]
  for (;;) {
    const next = chain
      .at(-1)!
      .children.find((child) => path === child.path || path.startsWith(`${child.path}/`))
    if (!next) return chain
    chain.push(next)
  }
}

export interface TreeRow {
  folder: Folder
  depth: number
}

/** Lines of the tree, from top to bottom, given the folders that are unfolded. */
export function treeRows(root: Folder, unfolded: ReadonlySet<string>): TreeRow[] {
  const rows: TreeRow[] = []
  const add = (folder: Folder, depth: number) => {
    rows.push({ folder, depth })
    if (unfolded.has(folder.path)) {
      for (const child of folder.children) add(child, depth + 1)
    }
  }
  add(root, 0)
  return rows
}
