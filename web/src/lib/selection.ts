// Selected photos. Ids are listed in the order they are shown.

/** Adds the photo, or removes it if it was selected. */
export function toggled(selected: ReadonlySet<number>, id: number): Set<number> {
  const updated = new Set(selected)
  if (!updated.delete(id)) updated.add(id)
  return updated
}

/**
 * Adds everything between two photos, both included, as Shift+click does in the
 * file explorer. Without a known starting point, adds only the last one.
 */
export function extended(
  selected: ReadonlySet<number>,
  shown: number[],
  from: number | undefined,
  to: number,
): Set<number> {
  const end = shown.indexOf(to)
  const start = from === undefined ? -1 : shown.indexOf(from)
  if (start === -1 || end === -1) return new Set([...selected, to])
  return new Set([...selected, ...shown.slice(Math.min(start, end), Math.max(start, end) + 1)])
}

/** Adds a whole group, or removes it if all of it was selected. */
export function toggledGroup(selected: ReadonlySet<number>, group: number[]): Set<number> {
  const updated = new Set(selected)
  if (group.every((id) => selected.has(id))) for (const id of group) updated.delete(id)
  else for (const id of group) updated.add(id)
  return updated
}
