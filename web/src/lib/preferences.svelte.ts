// Choices of the user about the interface, kept by the browser. Losing them
// costs nothing, so a failure to read or write them is ignored.

import { DEFAULT_SIZE, ROW_HEIGHTS } from './layout.ts'

const SIZE = 'photo-size'

function savedSize(): number {
  try {
    const size = Number(localStorage.getItem(SIZE) ?? DEFAULT_SIZE)
    return ROW_HEIGHTS[size] === undefined ? DEFAULT_SIZE : size
  } catch {
    return DEFAULT_SIZE
  }
}

let size = $state(savedSize())

export const preferences = {
  /** Index in ROW_HEIGHTS. */
  get size() {
    return size
  },
  set size(value: number) {
    size = value
    try {
      localStorage.setItem(SIZE, String(value))
    } catch {
      // The browser may refuse to store anything.
    }
  },
}
