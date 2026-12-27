import assert from 'node:assert/strict'
import test from 'node:test'

import { computeLayout, GAP, TITLE_HEIGHT, visibleRows, visibleSections } from './layout.ts'

const groups = (...counts: number[]) => counts.map((count, index) => ({ key: `${index}`, count }))

test('tiles fill the width without exceeding it', () => {
  for (const width of [90, 320, 599, 600, 1033, 1920, 3840]) {
    const { columns, tile } = computeLayout(groups(10), width)
    const used = columns * tile + (columns - 1) * GAP
    assert.ok(used <= width && used > width - columns, `${width}: ${used}`)
  }
})

test('sections follow one another without overlapping', () => {
  const layout = computeLayout(groups(1, 50, 7), 1000)
  let expected = 0
  for (const section of layout.sections) {
    assert.equal(section.top, expected)
    expected += section.height
  }
  assert.equal(layout.height, expected)
})

test('scrolling anywhere draws every photo on screen, and few others', () => {
  const layout = computeLayout(groups(3, 5000, 1, 40, 12), 1200)
  const screen = 900
  const row = layout.tile + GAP

  for (let top = 0; top < layout.height; top += 137) {
    const drawn = new Set<string>()
    for (const section of visibleSections(layout, top, top + screen)) {
      const rows = visibleRows(layout, section, top, top + screen)
      for (let index = rows.start; index < rows.end; index++) {
        drawn.add(`${section.group.key}/${index}`)
      }
    }
    for (const section of layout.sections) {
      for (let index = 0; index < section.group.count; index++) {
        const y = section.top + TITLE_HEIGHT + Math.floor(index / layout.columns) * row
        const onScreen = y < top + screen && y + layout.tile > top
        if (onScreen) assert.ok(drawn.has(`${section.group.key}/${index}`), `at ${top}`)
      }
    }
    assert.ok(drawn.size <= (Math.ceil(screen / row) + 1) * layout.columns)
  }
})

test('an empty gallery has nothing to draw', () => {
  assert.deepEqual(visibleSections(computeLayout([], 800), 0, 600), [])
})
