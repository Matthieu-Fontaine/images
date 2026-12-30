// The "Visages" tab: which groups to show, and what to say of the analysis.

import type {
  Area,
  Correction,
  FaceAnalysis,
  FaceGroup,
  FaceStatus,
  Photo,
  Portrait,
} from './api.ts'
import { shapeOf, type ShapedGroup } from './layout.ts'
import { percent } from './pace.ts'
import { count, quoted } from './text.ts'

/** More than the widest page can show in a row. */
const LATEST_FACES = 40

/** Smaller groups are often mistakes or passers-by: shown on request. */
const LARGE_GROUP = 4
/** Unless there would be almost nothing to see. */
const FIRST_GROUPS = 8

/** Measured on an ordinary computer with 8 cores, with photos of 12 megapixels. */
const SECONDS_PER_PHOTO = 0.2

/** Each keeps the order of the list. Someone who is only in another folder is not
    shown, but their name still counts in `sameName`. */
export function splitGroups(groups: FaceGroup[]) {
  const others = groups.filter(({ name }) => name === null)
  return {
    named: groups.filter(({ name, photos }) => name !== null && photos > 0),
    toName: others.filter(({ photos }) => photos > 1),
    /** In a single photo of this folder. */
    alone: others.filter(({ photos }) => photos === 1),
  }
}

/** How many groups without a name are shown at first, the largest first. */
export const firstShown = (toName: FaceGroup[]) =>
  Math.max(FIRST_GROUPS, toName.filter(({ photos }) => photos >= LARGE_GROUP).length)

/** As the server keeps it. */
export const cleanName = (typed: string) => typed.trim().replace(/\s+/g, ' ')

/** The other group that already has this name, whatever the capital letters. */
export function sameName(groups: FaceGroup[], group: number, name: string) {
  const wanted = cleanName(name).toLowerCase()
  if (wanted === '') return undefined
  return groups.find(({ number, name }) => number !== group && name?.toLowerCase() === wanted)
}

export interface PhotoWeek extends ShapedGroup {
  photos: Photo[]
}

/** `2025-07-16T10:30:00`, a Wednesday, gives "2025-07-14". */
function mondayOf(taken: string): string {
  // UTC: this is a calendar date, whatever the time zone of the computer.
  const date = new Date(`${taken.slice(0, 10)}T00:00:00Z`)
  date.setUTCDate(date.getUTCDate() - ((date.getUTCDay() + 6) % 7))
  return date.toISOString().slice(0, 10)
}

/** Photos given latest first, week by week, for the gallery. */
export function weeksOfPhotos(photos: Photo[]): PhotoWeek[] {
  const weeks = new Map<string, Photo[]>()
  for (const photo of photos) {
    const monday = mondayOf(photo.taken_at)
    const week = weeks.get(monday)
    if (week) week.push(photo)
    else weeks.set(monday, [photo])
  }
  return [...weeks].map(([key, photos]) => ({
    key,
    count: photos.length,
    videos: 0,
    shapes: photos.map(shapeOf),
    photos,
  }))
}

/** Where a face is on a tile, in percent. `tile` is its width for a height of 1:
    a panorama is wider than its tile, which only shows the middle. */
export function frameInTile(
  { left, top, width, height }: Area,
  photo: { width: number | null; height: number | null },
  tile: number,
): Area {
  const shape = photo.width && photo.height ? photo.width / photo.height : tile
  const across = Math.max(1, shape / tile)
  const down = Math.max(1, tile / shape)
  const place = (start: number, zoom: number) => ((start - 0.5) * zoom + 0.5) * 100
  return {
    left: place(left, across),
    top: place(top, down),
    width: width * across * 100,
    height: height * down * 100,
  }
}

/** The latest first. The same list if there is nothing new. */
export function withLatest(shown: Portrait[], latest: Portrait | null): Portrait[] {
  if (!latest) return shown
  const known = shown.some(
    ({ photo, frame }) =>
      photo === latest.photo && frame.left === latest.frame.left && frame.top === latest.frame.top,
  )
  return known ? shown : [latest, ...shown].slice(0, LATEST_FACES)
}

/** "3 visages retirés de « Camille »" */
export function correctionText({ action, before, after, faces }: Correction): string {
  switch (action) {
    case 'name':
      if (after === null) return `Nom ${quoted(before ?? '')} retiré`
      return before === null
        ? `Nom ${quoted(after)} donné`
        : `${quoted(before)} renommé en ${quoted(after)}`
    case 'join':
      return before === null
        ? `${count(faces, 'visage réuni', 'visages réunis')} à ${quoted(after ?? '')}`
        : `${quoted(before)} réuni à ${quoted(after ?? '')}`
    case 'remove':
      return `${count(faces, 'visage retiré', 'visages retirés')} ${before === null ? "d'un groupe" : `de ${quoted(before)}`}`
    case 'give':
      return `${count(faces, 'visage donné', 'visages donnés')} à ${quoted(after ?? '')}`
  }
}

export const isAnalysing = ({ state }: FaceAnalysis) => state === 'running' || state === 'grouping'

/** "45 %"; empty while there is nothing to measure. */
export function analysisPercent(analysis: FaceAnalysis): string {
  if (analysis.state === 'running' && analysis.total > 0) {
    // Once every photo is read, the faces still have to be grouped.
    return `${Math.min(99, percent(analysis.finished, analysis.total))}\u00a0%`
  }
  return analysis.state === 'grouping' ? '99\u00a0%' : ''
}

/** Shown even when another tab is open: "Visages" or "Visages (45 %)". */
export function facesTab(analysis: FaceAnalysis): string {
  const done = analysisPercent(analysis)
  return done ? `Visages (${done})` : 'Visages'
}

/** What the button that starts an analysis says; empty if there is nothing to do. */
export function analysisLabel({ analysis, counts }: FaceStatus): string {
  const { analysed, remaining, waiting } = counts
  if (remaining === 0) return waiting > 0 ? 'Terminer le regroupement' : ''
  if (analysed === 0) return 'Chercher les visages'
  if (analysis.state === 'done') {
    const { stopped, skipped } = analysis.report
    if (stopped) return `Reprendre : ${count(remaining, 'photo')}`
    if (skipped.length >= remaining) return `Réessayer ${count(remaining, 'photo')}`
  }
  return `Analyser ${count(remaining, 'nouvelle photo', 'nouvelles photos')}`
}

/** `expectedTime(21_840)` gives "environ 1 h 15". */
export function expectedTime(photos: number): string {
  const minutes = Math.ceil((photos * SECONDS_PER_PHOTO) / 60)
  if (minutes <= 1) return 'moins de 2 minutes'
  if (minutes < 60) return `environ ${minutes} minutes`
  // To the nearest five minutes: it is only a guess.
  const rounded = Math.round(minutes / 5) * 5
  const rest = rounded % 60
  return `environ ${Math.floor(rounded / 60)} h${rest > 0 ? ` ${String(rest).padStart(2, '0')}` : ''}`
}
