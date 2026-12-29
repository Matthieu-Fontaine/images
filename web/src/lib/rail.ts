// The scale of dates beside the timeline: the most recent year at the top.
//
// Each year that has photos takes the same room, whatever the number of photos:
// years without any would only push the others together.

import type { Group } from './api.ts'

export interface Month {
  year: number
  /** From 0 to 11. */
  month: number
}

export interface Year {
  year: number
  /** Number of files of each month, from January. */
  months: number[]
}

/** The month that has most of the days of this week: that of its Thursday. */
export function monthOf(monday: string): Month {
  const thursday = new Date(`${monday}T00:00:00Z`)
  thursday.setUTCDate(thursday.getUTCDate() + 3)
  return { year: thursday.getUTCFullYear(), month: thursday.getUTCMonth() }
}

/** `weeks` from the most recent to the oldest, like the result. */
export function yearsOf(weeks: Group[]): Year[] {
  const years: Year[] = []
  for (const { key, count } of weeks) {
    const { year, month } = monthOf(key)
    if (years.at(-1)?.year !== year) years.push({ year, months: Array(12).fill(0) })
    years.at(-1)!.months[month]! += count
  }
  return years
}

/** Place of a month on the scale, from 0 at the top to 1 at the bottom. */
export function heightOf(years: Year[], { year, month }: Month): number {
  const index = years.findIndex((other) => other.year === year)
  return index === -1 ? 0 : (index + (11 - month) / 12) / years.length
}

/** Month at this place of the scale. */
export function monthAt(years: Year[], place: number): Month | undefined {
  const months = years.length * 12
  if (months === 0) return undefined
  const index = Math.min(Math.max(Math.floor(place * months), 0), months - 1)
  return { year: years[Math.floor(index / 12)]!.year, month: 11 - (index % 12) }
}

/** Months counted from year 0, to compare and add them. */
const rank = ({ year, month }: Month) => year * 12 + month

/** The week to show for this month: its latest, or that of the closest month
    before it. */
export function weekAt(weeks: Group[], month: Month): string | undefined {
  const found = weeks.find(({ key }) => rank(monthOf(key)) <= rank(month))
  return (found ?? weeks.at(-1))?.key
}

/** The week that many months later, or earlier if negative. Months without
    photos are skipped, so that every step moves. */
export function weekFrom(weeks: Group[], current: Month, months: number): string | undefined {
  const target = rank(current) + months
  if (months < 0) return weekAt(weeks, { year: Math.floor(target / 12), month: target % 12 })
  const next = weeks.filter(({ key }) => rank(monthOf(key)) >= target).at(-1)
  return next ? weekAt(weeks, monthOf(next.key)) : weeks[0]?.key
}

export interface Tick {
  /** From 0 to 1, like the length. */
  place: number
  length: number
}

/** A line for each part of a year: months, or fewer parts if room is short. */
export function ticksOf(years: Year[], height: number): Tick[] {
  const room = height / Math.max(1, years.length)
  const parts = [12, 6, 4, 2, 1].find((parts) => room / parts >= 5) ?? 1
  const size = 12 / parts
  const ticks = years.flatMap(({ months }, index) =>
    Array.from({ length: parts }, (_, part) => {
      const end = 12 - part * size
      const files = months.slice(end - size, end).reduce((total, count) => total + count, 0)
      return { place: (index + (part + 0.5) / parts) / years.length, files }
    }),
  )
  const most = Math.max(1, ...ticks.map(({ files }) => files))
  // The square root keeps quiet months visible beside a holiday.
  return ticks.map(({ place, files }) => ({ place, length: Math.sqrt(files / most) }))
}

/** Years to write, so that their names do not touch. */
export function labelsOf(years: Year[], height: number): { year: number; place: number }[] {
  const every = Math.max(1, Math.ceil((24 * years.length) / Math.max(1, height)))
  return years
    .map(({ year }, index) => ({ year, place: index / years.length }))
    .filter((_, index) => index % every === 0)
}
