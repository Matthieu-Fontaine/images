// Position of every photo of a grouped gallery, computed without drawing it.
//
// With 100,000 photos, the browser can only cope if the page contains just the
// ones on screen. Knowing how many photos each group has is enough to give the
// scrollbar its final size and to know what is visible, before loading them.

import type { Group } from './api.ts'

export const GAP = 4
export const TITLE_HEIGHT = 52
const SPACE_BETWEEN_SECTIONS = 20

export interface Section {
  group: Group
  /** Distance from the top of the gallery. */
  top: number
  height: number
}

export interface Layout {
  columns: number
  /** Side of the square tiles. */
  tile: number
  sections: Section[]
  height: number
}

export function computeLayout(groups: Group[], width: number): Layout {
  const minimumTile = width < 600 ? 104 : 168
  const columns = Math.max(1, Math.floor((width + GAP) / (minimumTile + GAP)))
  // Rounded down: a sum wider than the page would push a tile out of the row.
  const tile = Math.max(1, Math.floor((width - GAP * (columns - 1)) / columns))

  let top = 0
  const sections = groups.map((group) => {
    const rows = Math.ceil(group.count / columns)
    const height = TITLE_HEIGHT + rows * (tile + GAP) + SPACE_BETWEEN_SECTIONS
    const section = { group, top, height }
    top += height
    return section
  })
  return { columns, tile, sections, height: top }
}

/** Index of the section at this height, or the closest one. */
export function sectionAt(layout: Layout, y: number): number {
  let low = 0
  let high = layout.sections.length - 1
  while (low < high) {
    const middle = Math.ceil((low + high) / 2)
    if (layout.sections[middle]!.top <= y) low = middle
    else high = middle - 1
  }
  return low
}

export function visibleSections(layout: Layout, top: number, bottom: number): Section[] {
  if (layout.sections.length === 0) return []
  return layout.sections.slice(sectionAt(layout, top), sectionAt(layout, bottom) + 1)
}

/** Distance from the top of the gallery to the row of this photo. */
export function photoTop(layout: Layout, section: Section, index: number): number {
  const row = Math.floor(index / layout.columns)
  return section.top + TITLE_HEIGHT + row * (layout.tile + GAP)
}

export interface VisibleRows {
  /** Distance from the top of the section. */
  top: number
  /** Photos to draw: from `start`, up to but not including `end`. */
  start: number
  end: number
}

/** Rows of a section to draw: a single week can hold thousands of photos. */
export function visibleRows(
  layout: Layout,
  section: Section,
  top: number,
  bottom: number,
): VisibleRows {
  const rowHeight = layout.tile + GAP
  const rowsTop = section.top + TITLE_HEIGHT
  const rowCount = Math.ceil(section.group.count / layout.columns)
  const clamp = (row: number) => Math.min(Math.max(row, 0), rowCount)

  const first = clamp(Math.floor((top - rowsTop) / rowHeight))
  const last = clamp(Math.ceil((bottom - rowsTop) / rowHeight))
  return {
    top: TITLE_HEIGHT + first * rowHeight,
    start: first * layout.columns,
    end: Math.min(last * layout.columns, section.group.count),
  }
}
