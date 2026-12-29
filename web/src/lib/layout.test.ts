import assert from 'node:assert/strict'
import test from 'node:test'

import { computeLayout, GAP, placeOf, visibleRows, visibleSections } from './layout.ts'

const ROW = 200

/** Groups of these sizes, with shapes that vary but are always the same. */
const groups = (...counts: number[]) =>
  counts.map((count, index) => ({
    key: `${index}`,
    count,
    videos: 0,
    shapes: Array.from({ length: count }, (_, photo) => [150, 75, 133, 0, 178][photo % 5]!),
  }))

const used = (widths: number[]) =>
  widths.reduce((total, width) => total + width, 0) + GAP * (widths.length - 1)

test('rows fill the width without exceeding it, except the last', () => {
  for (const width of [90, 320, 599, 600, 1033, 1920, 3840]) {
    const { rows } = computeLayout(groups(200), width, ROW).sections[0]!
    for (const row of rows.slice(0, -1)) {
      assert.ok(Math.abs(used(row.widths) - width) < 0.01, `${width}: ${used(row.widths)}`)
    }
    assert.ok(used(rows.at(-1)!.widths) < width + 0.01)
  }
})

test('photos keep their shape', () => {
  const { rows } = computeLayout(groups(50), 1200, ROW).sections[0]!
  const [first, second] = rows[0]!.widths
  assert.ok(Math.abs(first! / rows[0]!.height - 1.5) < 0.001)
  assert.ok(Math.abs(second! / rows[0]!.height - 0.75) < 0.001)
})

test('every photo is in one row, in order', () => {
  for (const { group, rows } of computeLayout(groups(1, 50, 7, 1234), 1000, ROW).sections) {
    let next = 0
    for (const { start, end, widths } of rows) {
      assert.equal(start, next)
      assert.equal(widths.length, end - start)
      next = end
    }
    assert.equal(next, group.count)
  }
})

test('short groups stand side by side, without overlapping', () => {
  const layout = computeLayout(groups(1, 2, 1, 1, 2, 80, 1, 1), 1200, ROW)
  assert.equal(layout.sections[0]!.top, layout.sections[1]!.top)
  let previous
  for (const section of layout.sections) {
    assert.ok(section.left + section.width <= 1200.01)
    if (previous?.top === section.top) {
      assert.ok(section.left >= previous.left + previous.width)
      assert.equal(section.height, previous.height)
    } else if (previous) {
      assert.equal(section.top, previous.top + previous.height)
      assert.equal(section.left, 0)
    }
    previous = section
  }
  assert.equal(layout.height, previous!.top + previous!.height)
})

test('a panorama or a file of unknown shape does not break its row', () => {
  const shapes = [2000, 1, 0]
  const group = { key: 'a', count: 3, videos: 1, shapes }
  const [row] = computeLayout([group], 1200, ROW).sections[0]!.rows
  assert.ok(row!.height > 100)
  assert.ok(row!.widths.every((width) => width >= row!.height / 2))
})

test('scrolling anywhere draws every photo on screen, and few others', () => {
  const layout = computeLayout(groups(3, 5000, 1, 1, 2, 40, 12), 1200, ROW)
  const screen = 900

  for (let top = 0; top < layout.height; top += 137) {
    const drawn = new Set<string>()
    for (const section of visibleSections(layout, top, top + screen)) {
      for (const { start, end } of visibleRows(section, top, top + screen)) {
        for (let index = start; index < end; index++) drawn.add(`${section.group.key}/${index}`)
      }
    }
    for (const section of layout.sections) {
      for (let index = 0; index < section.group.count; index++) {
        const place = placeOf(section, index)
        const onScreen = place.top < top + screen && place.top + place.height > top
        if (onScreen) assert.ok(drawn.has(`${section.group.key}/${index}`), `at ${top}`)
      }
    }
    assert.ok(drawn.size < 80, `${drawn.size} at ${top}`)
  }
})

test('an empty gallery has nothing to draw', () => {
  assert.deepEqual(visibleSections(computeLayout([], 800, ROW), 0, 600), [])
})
