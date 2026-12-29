<!-- The years beside the timeline: a click, a drag or the arrows lead to a month. -->
<script lang="ts">
  import type { Group } from '../../lib/api'
  import {
    heightOf,
    labelsOf,
    monthAt,
    ticksOf,
    weekAt,
    weekFrom,
    yearsOf,
    type Month,
  } from '../../lib/rail'
  import { monthTitle } from '../../lib/text'

  interface Props {
    weeks: Group[]
    current: Month
    onshow: (week: string) => void
  }
  let { weeks, current, onshow }: Props = $props()

  let rail: HTMLElement
  let height = $state(0)
  /** Month under the pointer. */
  let pointed = $state.raw<{ month: Month; place: number } | null>(null)

  const years = $derived(yearsOf(weeks))
  const ticks = $derived(ticksOf(years, height))
  const labels = $derived(labelsOf(years, height))
  const place = $derived(heightOf(years, current))

  function point(event: PointerEvent) {
    const box = rail.getBoundingClientRect()
    const place = Math.min(Math.max((event.clientY - box.top) / box.height, 0), 1)
    const month = monthAt(years, place)
    pointed = month ? { month, place } : null
    // A held button drags along the years.
    if (month && event.buttons === 1) show(month)
  }

  function show(month: Month) {
    const week = weekAt(weeks, month)
    if (week !== undefined) onshow(week)
  }

  function onkeydown(event: KeyboardEvent) {
    const steps: Record<string, number> = { ArrowUp: 1, ArrowDown: -1, PageUp: 12, PageDown: -12 }
    const step = steps[event.key]
    let target: string | undefined
    if (event.key === 'Home') target = weeks[0]?.key
    else if (event.key === 'End') target = weeks.at(-1)?.key
    else if (step !== undefined) target = weekFrom(weeks, current, step)
    else return
    event.preventDefault()
    if (target !== undefined) onshow(target)
  }
</script>

<div
  class="rail"
  role="slider"
  tabindex="0"
  aria-label="Aller à une date"
  aria-orientation="vertical"
  aria-valuemin="0"
  aria-valuemax="100"
  aria-valuenow={Math.round(place * 100)}
  aria-valuetext={monthTitle(current)}
  bind:this={rail}
  bind:clientHeight={height}
  onpointerdown={(event) => {
    // Goes on following the pointer outside of the rail.
    rail.setPointerCapture(event.pointerId)
    point(event)
  }}
  onpointermove={point}
  onpointerleave={() => (pointed = null)}
  {onkeydown}
>
  {#each labels as { year, place } (year)}
    <span class="year" style:top="{place * 100}%">{year}</span>
  {/each}
  {#each ticks as { place, length } (place)}
    <span class="tick" style:top="{place * 100}%" style:width="{4 + length * 28}px"></span>
  {/each}
  <span class="current" style:top="{(place + 0.5 / (12 * years.length)) * 100}%"></span>
  {#if pointed}
    <span class="pointed" style:top="{pointed.place * 100}%">{monthTitle(pointed.month)}</span>
  {/if}
</div>

<style>
  .rail {
    position: relative;
    flex: none;
    width: 5rem;
    margin: 0.75rem 0.75rem 1rem 0;
    border-radius: 6px;
    cursor: pointer;
    touch-action: none;
    user-select: none;
  }

  span {
    position: absolute;
    pointer-events: none;
  }

  .year {
    left: 0.4rem;
    color: var(--muted);
    font-size: 0.82rem;
    line-height: 1;
  }

  .tick {
    right: 0;
    height: 2px;
    margin-top: -1px;
    border-radius: 2px;
    background: var(--surface-strong);
  }

  .rail:hover .tick {
    background: var(--muted);
  }

  .current {
    right: 0;
    width: 2.6rem;
    height: 3px;
    margin-top: -1.5px;
    border-radius: 2px;
    background: var(--accent);
  }

  .pointed {
    right: calc(100% + 0.25rem);
    z-index: 3;
    padding: 0.3rem 0.7rem;
    border-radius: 8px;
    background: var(--text);
    color: var(--background);
    font-size: 0.88rem;
    font-weight: 600;
    white-space: nowrap;
    translate: 0 -50%;
  }

  /* Too narrow: the usual scrollbar remains. */
  @media (max-width: 700px) {
    .rail {
      display: none;
    }
  }
</style>
