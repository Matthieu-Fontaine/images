import type { MoveCheck, PhotoCheck, PhotoToMove } from './api.ts'
import { folderOf } from './text.ts'

/** A photo whose name is taken, and the name it could have instead. */
export interface Renaming {
  id: number
  path: string
  freeName: string
}

export interface MoveSummary {
  /** Move under their own name. */
  ready: number[]
  /** Only move if the user accepts another name. */
  renamings: Renaming[]
  /** Stay where they are, whatever the user does. */
  blocked: PhotoCheck[]
  /** Names of the files that go with the photos, but are not moved. */
  companions: string[]
}

export function summarize(check: MoveCheck): MoveSummary {
  const summary: MoveSummary = { ready: [], renamings: [], blocked: [], companions: [] }
  for (const photo of check.photos) {
    if (photo.problem === null) summary.ready.push(photo.id)
    else if (photo.free_name !== null && photo.path !== null) {
      summary.renamings.push({ id: photo.id, path: photo.path, freeName: photo.free_name })
    } else summary.blocked.push(photo)
    summary.companions.push(...photo.companions)
  }
  return summary
}

/** What to ask the server: a new name is only sent if the user accepted it. */
export function photosToMove(summary: MoveSummary, accepted: ReadonlySet<number>): PhotoToMove[] {
  return [
    ...summary.ready.map((id) => ({ id })),
    ...summary.renamings
      .filter(({ id }) => accepted.has(id))
      .map(({ id, freeName }) => ({ id, name: freeName })),
  ]
}

/** Folders the photos would leave, with the number of photos, largest first. */
export function origins(check: MoveCheck, moving: PhotoToMove[]): { folder: string; count: number }[] {
  const ids = new Set(moving.map(({ id }) => id))
  const counts = new Map<string, number>()
  for (const { id, path } of check.photos) {
    if (path === null || !ids.has(id)) continue
    const folder = folderOf(path)
    counts.set(folder, (counts.get(folder) ?? 0) + 1)
  }
  return [...counts]
    .map(([folder, count]) => ({ folder, count }))
    .sort((a, b) => b.count - a.count || a.folder.localeCompare(b.folder, 'fr'))
}

/** Path of a folder inside another; both relative to the library. */
export function inside(folder: string, name: string): string {
  return folder && name ? `${folder}/${name}` : folder || name
}
