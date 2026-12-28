import type { Positions } from './api.ts'
import { count } from './text.ts'

/** How many photos the map could show, in one sentence. */
export function positionSummary({ located, located_hidden, unchecked }: Positions): string {
  // Before the first answers, saying that no photo has a position would mislead.
  if (unchecked > 0 && located + located_hidden === 0) {
    return `Positions pas encore cherchées dans ${count(unchecked, 'photo')}`
  }
  const have = (photos: number) =>
    count(photos, 'photo a une position', 'photos ont une position')
  let summary = 'Aucune photo n’a de position'
  if (located > 0) {
    summary = have(located)
    if (located_hidden > 0) {
      summary += ` · ${count(located_hidden, 'autre')} non affichée${located_hidden < 2 ? '' : 's'} (HEIC)`
    }
  } else if (located_hidden > 0) {
    summary = `${have(located_hidden)}, non affichée${located_hidden < 2 ? '' : 's'} (HEIC)`
  }
  return unchecked > 0 ? `${summary} · ${count(unchecked, 'photo')} à vérifier` : summary
}
