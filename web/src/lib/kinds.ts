// Showing only the photos, or only the videos, of the timeline.

import type { Photo, Week } from './api.ts'

export type Kind = 'all' | 'photos' | 'videos'

/** The weeks as if the library only had files of this kind. */
export function weeksOf(weeks: Week[], kind: Kind): Week[] {
  if (kind === 'all') return weeks
  return weeks
    .map((week) => {
      // The server gives 0 as the shape of videos, and only of them.
      const shapes = week.shapes.filter((shape) => (shape === 0) === (kind === 'videos'))
      return { ...week, shapes, count: shapes.length, videos: kind === 'videos' ? shapes.length : 0 }
    })
    .filter(({ count }) => count > 0)
}

export const isOfKind = ({ is_video }: Photo, kind: Kind) =>
  kind === 'all' || is_video === (kind === 'videos')
