// The tree of folders, rebuilt from the flat list sent by the server.

import type { FolderGroup } from './api.ts'
import { contents, count, countOf } from './text.ts'

export interface Folder {
  /** Relative to the library, separated by `/`; empty for the library itself. */
  path: string
  name: string
  /** Photos and videos directly in the folder that can be shown. */
  own: number
  /** Those directly in the folder that the scan has not read yet. */
  ownUnread: number
  /** Videos among all of them, read or not. */
  ownVideos: number
  /** The same three numbers, with everything under the folder. */
  total: number
  unread: number
  videos: number
  /** Hash of a photo that illustrates the folder, or its subfolders. */
  cover: string | null
  children: Folder[]
}

// "plage 2" before "plage 10", without regard to case, like the file explorer.
const order = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' })

/**
 * `groups` only has the folders that directly contain photos; those in between
 * are added, so that every folder can be reached from the root.
 */
export function buildTree(groups: FolderGroup[], rootName: string): Folder {
  const empty = { own: 0, ownUnread: 0, ownVideos: 0, total: 0, unread: 0, videos: 0, cover: null }
  const root: Folder = { path: '', name: rootName, ...empty, children: [] }
  const known = new Map([['', root]])

  const folderAt = (path: string): Folder => {
    const existing = known.get(path)
    if (existing) return existing
    const slash = path.lastIndexOf('/')
    const folder = { path, name: path.slice(slash + 1), ...empty, children: [] as Folder[] }
    known.set(path, folder)
    folderAt(path.slice(0, Math.max(0, slash))).children.push(folder)
    return folder
  }
  for (const { key, count, unread, videos, cover } of groups) {
    const folder = folderAt(key)
    folder.own = count
    folder.ownUnread = unread
    folder.ownVideos = videos
    folder.cover = cover
  }

  const finish = (folder: Folder) => {
    folder.children.sort((left, right) => order.compare(left.name, right.name))
    folder.total = folder.own
    folder.unread = folder.ownUnread
    folder.videos = folder.ownVideos
    for (const child of folder.children) {
      finish(child)
      folder.total += child.total
      folder.unread += child.unread
      folder.videos += child.videos
      folder.cover ??= child.cover
    }
  }
  finish(root)
  return root
}

/** How many photos and videos a folder has, and how many have been read. */
export function contentsOf({ total, unread, videos }: Folder): string {
  if (unread === 0) return contents(total, videos)
  // Which of them have been read is not known apart for photos and videos.
  const noun = videos === 0 ? 'photo' : videos === total + unread ? 'vidéo' : 'fichier'
  if (total === 0) return `${count(unread, noun)} à lire`
  return countOf(total, total + unread, noun)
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
