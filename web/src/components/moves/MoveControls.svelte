<!-- What can be done with the selected photos: the floating bar, the move and its
     undo. Shared by the screens where photos can be selected. -->
<script lang="ts">
  import type { MoveResult, UndoResult } from '../../lib/api'
  import { count, quoted } from '../../lib/text'
  import MoveDialog from './MoveDialog.svelte'
  import SelectionBar from './SelectionBar.svelte'
  import UndoDialog from './UndoDialog.svelte'

  interface Props {
    /** Undefined when the user is not selecting. */
    selected: number[] | undefined
    /** The only folder where they can be; undefined if there may be several. */
    source?: string | undefined
    /** Name of the library's own folder. */
    rootName: string
    /** Nothing can move during a scan. */
    scanning: boolean
    /** Selects everything; undefined if it already is, absent if not offered. */
    onall?: (() => void) | undefined
    /** Ends the selection. */
    onstop: () => void
    onopenfolder: (path: string) => void
    /** Called when photos have changed place. */
    onchanged: () => void
  }
  let { selected, source, rootName, scanning, onstop, onopenfolder, onchanged, ...rest }: Props =
    $props()

  let moving = $state(false)
  /** Kept apart from the latest move, which is forgotten once undone. */
  let undoing = $state.raw<{ operation: number; photos: number } | null>(null)
  /** Latest move, which can be undone at once. */
  let result = $state.raw<MoveResult | null>(null)
  /** What was just done, until something else is. */
  let message = $state('')

  /** Hides what was just done. */
  export function forget() {
    result = null
    message = ''
  }

  $effect(() => {
    if (selected) forget()
  })

  function moved(answer: MoveResult) {
    if (answer.moved.length > 0) {
      const photos = count(answer.moved.length, 'fichier déplacé', 'fichiers déplacés')
      message = `${photos} vers ${quoted(answer.folder || rootName)}`
      result = answer
    }
    onstop()
    onchanged()
  }

  function startUndoing() {
    if (result?.operation == null) return
    undoing = { operation: result.operation, photos: result.moved.length }
  }

  function undone(answer: UndoResult) {
    result = null
    message = count(answer.moved.length, 'fichier remis à sa place', 'fichiers remis à leur place')
    onchanged()
  }

  function onkeydown(event: KeyboardEvent) {
    // An open dialog uses Escape for itself.
    if (event.key === 'Escape' && selected && !moving) onstop()
  }
</script>

<svelte:window {onkeydown} />

<SelectionBar
  selected={selected?.length}
  {scanning}
  {...rest}
  onmove={() => (moving = true)}
  oncancel={onstop}
  {message}
  onopen={result ? () => onopenfolder(result?.folder ?? '') : undefined}
  onundo={result ? startUndoing : undefined}
  onhide={forget}
/>
{#if moving}
  <MoveDialog
    photos={selected ?? []}
    {source}
    {rootName}
    onmoved={moved}
    oninterrupted={onchanged}
    onclose={() => (moving = false)}
  />
{/if}
{#if undoing}
  <UndoDialog
    {...undoing}
    onundone={undone}
    oninterrupted={onchanged}
    onclose={() => (undoing = null)}
  />
{/if}
