// Place of every photo of a grouped gallery, computed without drawing it.
//
// With 100,000 photos, the browser can only cope if the page contains just the
// ones on screen. Knowing the shape of each photo is enough to give the
// scrollbar its final size and to know what is visible, before loading them.
//
// Photos keep their shape: those of a row share a height, chosen so that the row
// fills the width. Groups too short to fill a row stand side by side.

import type { Group } from './api.ts'

export const GAP = 6
export const TITLE_HEIGHT = 48
const SPACE_BETWEEN_SECTIONS = 20
/** Between two groups that stand side by side. */
const SPACE_BESIDE = 32
/** Narrower, the title of a group that has a single photo would be cut. */
const MINIMUM_WIDTH = 230
/** A row that nothing fills grows this much at most, compared to the others. */
const MAXIMUM_GROWTH = 1.3

/** Shape given to a file whose own is unknown: most videos have it. */
const UNKNOWN_SHAPE = 16 / 9
/** Beyond, a panorama would leave no height to its row, and is cropped. */
const NARROWEST = 0.5
const WIDEST = 3

/** Heights of the rows the user can choose from, in pixels. */
export const ROW_HEIGHTS = [110, 150, 200, 270, 360]
export const DEFAULT_SIZE = 2

/** A group with what is needed to place its files. */
export interface ShapedGroup extends Group {
  /** As the server sends them. Absent, all the files are given the same. */
  shapes?: number[]
}

export interface Row {
  /** Files of the group: from `start`, up to but not including `end`. */
  start: number
  end: number
  /** Distance from the top of the section. */
  top: number
  height: number
  /** Of each file, in pixels. */
  widths: number[]
}

export interface Section {
  group: ShapedGroup
  /** Distance from the top of the gallery. */
  top: number
  left: number
  width: number
  /** The same for the groups that stand side by side. */
  height: number
  rows: Row[]
}

export interface Layout {
  /** By height; those that stand side by side have the same. */
  sections: Section[]
  height: number
}

/** Width of each file for a height of 1. */
export function ratiosOf({ count, shapes }: ShapedGroup): number[] {
  return Array.from({ length: count }, (_, index) => {
    const shape = shapes?.[index]
    return shape ? Math.min(Math.max(shape / 100, NARROWEST), WIDEST) : UNKNOWN_SHAPE
  })
}

/** Shape of a loaded file, as the server would send it with its group. */
export const shapeOf = ({ width, height }: { width: number | null; height: number | null }) =>
  width && height ? Math.max(1, Math.floor((width * 100) / height)) : 0

const sum = (values: number[]) => values.reduce((total, value) => total + value, 0)
const gapsOf = (ratios: number[]) => GAP * Math.max(0, ratios.length - 1)

/** Rows of a group: each fills the width, except the last if it is too short. */
function rowsOf(ratios: number[], width: number, target: number): Row[] {
  const rows: Row[] = []
  let top = TITLE_HEIGHT
  let start = 0
  let total = 0
  const close = (end: number, height: number) => {
    const widths = ratios.slice(start, end).map((ratio) => ratio * height)
    rows.push({ start, end, top, height, widths })
    top += height + GAP
    start = end
    total = 0
  }
  ratios.forEach((ratio, index) => {
    total += ratio
    const height = (width - GAP * (index - start)) / total
    if (height <= target) close(index + 1, height)
  })
  if (start < ratios.length) {
    const height = (width - GAP * (ratios.length - start - 1)) / total
    close(ratios.length, height <= target * MAXIMUM_GROWTH ? height : target)
  }
  return rows
}

/** Height at which these groups, side by side, fill the width. */
function sharedHeight(band: number[][], width: number, target: number): number {
  const widthAt = (height: number) =>
    sum(band.map((ratios) => Math.max(MINIMUM_WIDTH, sum(ratios) * height + gapsOf(ratios)))) +
    SPACE_BESIDE * (band.length - 1)
  let low = target
  let high = target * MAXIMUM_GROWTH
  if (widthAt(high) <= width) return widthAt(high) > width * 0.98 ? high : target
  // The width only grows with the height: twenty halvings are exact enough.
  for (let step = 0; step < 20; step++) {
    const middle = (low + high) / 2
    if (widthAt(middle) <= width) low = middle
    else high = middle
  }
  return low
}

export function computeLayout(groups: ShapedGroup[], width: number, rowHeight: number): Layout {
  // On a phone, the usual height would leave one photo per row.
  const target = width < 600 ? rowHeight * 0.6 : rowHeight
  const sections: Section[] = []
  let top = 0

  let band: { group: ShapedGroup; ratios: number[] }[] = []
  let used = 0
  const closeBand = () => {
    if (band.length === 0) return
    const height = sharedHeight(band.map(({ ratios }) => ratios), width, target)
    let left = 0
    for (const { group, ratios } of band) {
      const widths = ratios.map((ratio) => ratio * height)
      const own = Math.max(MINIMUM_WIDTH, sum(widths) + gapsOf(ratios))
      const row = { start: 0, end: group.count, top: TITLE_HEIGHT, height, widths }
      const sectionHeight = TITLE_HEIGHT + height + SPACE_BETWEEN_SECTIONS
      sections.push({ group, top, left, width: own, height: sectionHeight, rows: [row] })
      left += own + SPACE_BESIDE
    }
    top += TITLE_HEIGHT + height + SPACE_BETWEEN_SECTIONS
    band = []
    used = 0
  }

  for (const group of groups) {
    const ratios = ratiosOf(group)
    const natural = Math.max(MINIMUM_WIDTH, sum(ratios) * target + gapsOf(ratios))
    if (natural <= width) {
      if (band.length > 0 && used + SPACE_BESIDE + natural > width) closeBand()
      used += (band.length > 0 ? SPACE_BESIDE : 0) + natural
      band.push({ group, ratios })
      continue
    }
    closeBand()
    const rows = rowsOf(ratios, Math.max(1, width), target)
    const last = rows.at(-1)
    const height = (last ? last.top + last.height : TITLE_HEIGHT) + SPACE_BETWEEN_SECTIONS
    sections.push({ group, top, left: 0, width, height, rows })
    top += height
  }
  closeBand()
  return { sections, height: top }
}

/** Index of the last item that starts at or above this height, or the first. */
function lastStartingBefore(items: { top: number }[], y: number): number {
  let low = 0
  let high = items.length - 1
  while (low < high) {
    const middle = Math.ceil((low + high) / 2)
    if (items[middle]!.top <= y) low = middle
    else high = middle - 1
  }
  return low
}

/** Index of the section at this height, or the closest one. Of those that stand
    side by side, the first. */
export function sectionAt(layout: Layout, y: number): number {
  let index = lastStartingBefore(layout.sections, y)
  while (index > 0 && layout.sections[index - 1]!.top === layout.sections[index]!.top) index--
  return index
}

export function visibleSections(layout: Layout, top: number, bottom: number): Section[] {
  if (layout.sections.length === 0) return []
  const end = lastStartingBefore(layout.sections, bottom) + 1
  return layout.sections.slice(sectionAt(layout, top), end)
}

/** Where a file is, from the top of the gallery. */
export function placeOf(section: Section, index: number): { top: number; height: number } {
  const row = section.rows.find(({ end }) => index < end)
  return { top: section.top + (row?.top ?? 0), height: row?.height ?? 0 }
}

/** Rows of a section to draw: a single week can hold thousands of photos. */
export function visibleRows(section: Section, top: number, bottom: number): Row[] {
  const { rows } = section
  if (rows.length === 0) return []
  const first = lastStartingBefore(rows, top - section.top)
  const last = lastStartingBefore(rows, bottom - section.top)
  return rows.slice(first, last + 1)
}
