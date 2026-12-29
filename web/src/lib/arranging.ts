// What moving photos needs to know, wherever they are shown. The page provides it
// to everything it contains: the viewer is deep in three screens.

import { createContext } from 'svelte'

/** What was just done, told until something else is. */
export interface LatestMove {
  message: string
  /** What can still be undone; null once it has been. */
  undo: { operation: number; photos: number } | null
  /** Where the photos went; null once they are back. */
  folder: string | null
}

export interface Arranging {
  /** Name of the library's own folder. */
  readonly rootName: string
  /** Nothing can move during a scan. */
  readonly scanning: boolean
  /** Shared, so that it is still told when the viewer closes. */
  latest: LatestMove | null
  /** Folder last chosen, offered first when photos are moved one by one. */
  lastFolder: string | undefined
  /** To call when photos have changed place. */
  photosChanged: () => void
}

export const [getArranging, setArranging] = createContext<Arranging>()
