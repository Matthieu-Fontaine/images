// Dates and numbers written in French.

const MONTHS = [
  'janvier', 'février', 'mars', 'avril', 'mai', 'juin',
  'juillet', 'août', 'septembre', 'octobre', 'novembre', 'décembre',
]

const DAYS = ['Dimanche', 'Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi']

// UTC everywhere: these are calendar dates, which the time zone of the computer
// must not shift by a day.
const day = (date: Date) => (date.getUTCDate() === 1 ? '1er' : `${date.getUTCDate()}`)
const month = (date: Date) => MONTHS[date.getUTCMonth()]

/**
 * `2025-07-14` gives "14 au 20 juillet 2025". The current year goes without
 * saying.
 */
export function weekTitle(monday: string, currentYear: number): string {
  const start = new Date(`${monday}T00:00:00Z`)
  const end = new Date(start)
  end.setUTCDate(end.getUTCDate() + 6)

  // The start only repeats what differs from the end.
  let from = day(start)
  if (start.getUTCMonth() !== end.getUTCMonth()) from += ` ${month(start)}`
  if (start.getUTCFullYear() !== end.getUTCFullYear()) from += ` ${start.getUTCFullYear()}`
  const year = end.getUTCFullYear() === currentYear ? '' : ` ${end.getUTCFullYear()}`
  return `${from} au ${day(end)} ${month(end)}${year}`
}

/** `{ year: 2026, month: 6 }` gives "Juillet 2026": months start from 0. */
export function monthTitle({ year, month }: { year: number; month: number }): string {
  const name = MONTHS[month] ?? ''
  return `${name.charAt(0).toUpperCase()}${name.slice(1)} ${year}`
}

/** `2019-07-14T10:30:00` gives "Dimanche 14 juillet 2019". */
export function fullDate(taken: string): string {
  const date = new Date(`${taken}Z`)
  return `${DAYS[date.getUTCDay()]} ${day(date)} ${month(date)} ${date.getUTCFullYear()}`
}

/** `2019-07-14T10:30:00` gives "14 juillet 2019 à 10:30". */
export function dateAndTime(taken: string): string {
  const date = new Date(`${taken}Z`)
  return `${day(date)} ${month(date)} ${date.getUTCFullYear()} à ${taken.slice(11, 16)}`
}

/** Same, for a moment given in UTC (`…Z`), shown in the time of this computer. */
export function localDateAndTime(moment: string): string {
  const date = new Date(moment)
  const local = new Date(date.getTime() - date.getTimezoneOffset() * 60_000)
  return dateAndTime(local.toISOString().slice(0, 19))
}

/** Between French quotes, which stay on the same line as the name. */
export const quoted = (name: string) => `«\u00a0${name}\u00a0»`

/** `Été/plage/a.jpg` gives "a.jpg". */
export const fileName = (path: string) => path.slice(path.lastIndexOf('/') + 1)

/** `Été/plage/a.jpg` gives "Été/plage"; empty at the root of the library. */
export const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf('/')))

/** `D:\Photos` gives "Photos", and a whole disk `D:`. */
export const folderName = (root: string) => root.split(/[\\/]/).filter(Boolean).at(-1) ?? root

const numbers = new Intl.NumberFormat('fr-FR')

/** `count(1234, 'photo')` gives "1 234 photos". */
export function count(value: number, noun: string, plural = `${noun}s`): string {
  // In French, 0 and 1 are singular.
  return `${numbers.format(value)} ${value < 2 ? noun : plural}`
}

/** `duration(65_000)` gives "1:05", and "1:01:05" beyond one hour. */
export function duration(milliseconds: number): string {
  const total = Math.round(milliseconds / 1000)
  const two = (value: number) => String(value).padStart(2, '0')
  const [hours, minutes, seconds] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60]
  return hours > 0 ? `${hours}:${two(minutes)}:${two(seconds)}` : `${minutes}:${two(seconds)}`
}

/** `contents(15, 3)`, of which 3 videos, gives "12 photos et 3 vidéos". */
export function contents(total: number, videos: number): string {
  if (videos === 0) return count(total, 'photo')
  if (videos === total) return count(videos, 'vidéo')
  return `${count(total - videos, 'photo')} et ${count(videos, 'vidéo')}`
}

/** `countOf(4, 18, 'photo')` gives "4 sur 18 photos", or "18 photos" for all. */
export function countOf(part: number, total: number, noun: string): string {
  const all = count(total, noun)
  return part === total ? all : `${numbers.format(part)} sur ${all}`
}

const sizes = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 })

/** `fileSize(1_572_864)` gives "1,5 Mo", counted as in the Windows explorer. */
export function fileSize(bytes: number): string {
  if (bytes < 1024) return count(bytes, 'octet')
  let value = bytes
  let unit = ''
  for (unit of ['Ko', 'Mo', 'Go', 'To']) {
    value /= 1024
    if (value < 1024) break
  }
  return `${sizes.format(value)} ${unit}`
}
