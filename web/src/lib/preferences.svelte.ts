// Choices of the user about the interface, kept by the browser. Losing them
// costs nothing, so a failure to read or write them is ignored.

import { DEFAULT_SIZE, ROW_HEIGHTS } from './layout.ts'

const SIZE = 'photo-size'
const DETAILS = 'photo-details'

function read(name: string): string | null {
  try {
    return localStorage.getItem(name)
  } catch {
    return null
  }
}

function write(name: string, value: string) {
  try {
    localStorage.setItem(name, value)
  } catch {
    // The browser may refuse to store anything.
  }
}

function savedSize(): number {
  const size = Number(read(SIZE) ?? DEFAULT_SIZE)
  return ROW_HEIGHTS[size] === undefined ? DEFAULT_SIZE : size
}

let size = $state(savedSize())
let details = $state(read(DETAILS) !== 'hidden')

export const preferences = {
  /** Index in ROW_HEIGHTS. */
  get size() {
    return size
  },
  set size(value: number) {
    size = value
    write(SIZE, String(value))
  },
  /** Whether the viewer tells about the photo beside it. */
  get details() {
    return details
  },
  set details(value: boolean) {
    details = value
    write(DETAILS, value ? 'shown' : 'hidden')
  },
}
