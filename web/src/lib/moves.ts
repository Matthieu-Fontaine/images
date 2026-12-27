import type { MoveCheck, PhotoCheck, PhotoToMove } from './api.ts'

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

/** Path of a folder inside another; both relative to the library. */
export function inside(folder: string, name: string): string {
  return folder && name ? `${folder}/${name}` : folder || name
}
