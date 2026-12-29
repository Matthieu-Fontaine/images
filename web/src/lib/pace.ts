import { count } from './text.ts'

/** How many bytes were done at a given time, in milliseconds. */
export interface Sample {
  at: number
  bytes: number
}

/** Long enough for a steady figure, short enough to follow a change of file. */
const WINDOW_MS = 10_000
/** Before that, the figure would jump. */
const MINIMUM_MS = 2_000

/** Adds a sample and forgets the oldest ones. Another step starts from zero. */
export function withSample(samples: Sample[], sample: Sample): Sample[] {
  const last = samples.at(-1)
  if (last && sample.bytes < last.bytes) return [sample]
  return [...samples.filter(({ at }) => sample.at - at <= WINDOW_MS), sample]
}

/** Bytes per second, or null when it is too early to tell. */
export function pace(samples: Sample[]): number | null {
  const [first, last] = [samples[0], samples.at(-1)]
  if (!first || !last || last.at - first.at < MINIMUM_MS) return null
  return ((last.bytes - first.bytes) * 1000) / (last.at - first.at)
}

/** "environ 12 min restantes"; empty when nothing moves. */
export function remaining(bytes: number, bytesPerSecond: number | null): string {
  if (!bytesPerSecond || bytes <= 0) return ''
  const minutes = Math.ceil(bytes / bytesPerSecond / 60)
  if (minutes <= 1) return "moins d'une minute restante"
  if (minutes < 60) return `environ ${minutes} min restantes`
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60]
  return `environ ${count(hours, 'heure')}${rest > 0 ? ` ${rest} min` : ''} ${minutes === 60 ? 'restante' : 'restantes'}`
}

/** Rounded down: 100 % would announce the end too early. */
export const percent = (part: number, total: number) =>
  total > 0 ? Math.min(100, Math.floor((part / total) * 100)) : 0
