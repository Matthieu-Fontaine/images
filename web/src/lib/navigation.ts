// Ways from a photo to the other screens. The page provides them to everything it
// contains, so that the components in between need not pass them on.

import { createContext } from 'svelte'

import type { Place } from './api.ts'

export interface Navigation {
  openFolder: (path: string) => void
  openMap: (place: Place) => void
  openDuplicates: () => void
  /** Photos of this group of faces. */
  openPerson: (group: number) => void
}

export const [getNavigation, setNavigation] = createContext<Navigation>()
