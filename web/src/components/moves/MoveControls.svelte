<!-- The floating bar, the move and its undo. Shared by the screens where photos can
     be selected, and by the viewer, which moves the photo it shows. -->
<script lang="ts">
  import type { MoveResult, UndoResult } from '../../lib/api'
  import { getArranging } from '../../lib/arranging'
  import { count, quoted } from '../../lib/text'
  import MoveDialog from './MoveDialog.svelte'
  import SelectionBar from './SelectionBar.svelte'
  import UndoDialog from './UndoDialog.svelte'

  interface Props {
    /** Undefined when the user is not selecting. */
    selected?: number[] | undefined
    /** The only folder where they can be; undefined if there may be several. */
    source?: string | undefined
    /** Selects everything; undefined if it already is, absent if not offered. */
    onall?: (() => void) | undefined
    /** Ends the selection. */
    onstop?: () => void
    onopenfolder: (path: string) => void
  }
  let { selected, source, onstop, onopenfolder, ...rest }: Props = $props()

  const arranging = getArranging()

  interface Move {
    photos: number[]
    source: string | undefined
    /** Folder shown first. */
    start?: string | undefined
  }

  /** What the user is choosing a folder for. */
  let moving = $state.raw<Move | null>(null)
  /** Kept apart from the latest move, which is forgotten once undone. */
  let undoing = $state.raw<{ operation: number; photos: number } | null>(null)

  const latest = $derived(arranging.latest)

  /** Asks where to move a photo that is not selected, but shown. */
  export function moveOne(id: number, folder: string) {
    moving = { photos: [id], source: folder, start: arranging.lastFolder }
  }

  function forget() {
    arranging.latest = null
  }

  $effect(() => {
    if (selected) forget()
  })

  function moved(answer: MoveResult) {
    if (answer.moved.length > 0) {
      const photos = count(answer.moved.length, 'fichier déplacé', 'fichiers déplacés')
      arranging.latest = {
        message: `${photos} vers ${quoted(answer.folder || arranging.rootName)}`,
        undo:
          answer.operation === null
            ? null
            : { operation: answer.operation, photos: answer.moved.length },
        folder: answer.folder,
      }
      arranging.lastFolder = answer.folder
    }
    onstop?.()
    arranging.photosChanged()
  }

  function undone(answer: UndoResult) {
    arranging.latest = {
      message: count(
        answer.moved.length,
        'fichier remis à sa place',
        'fichiers remis à leur place',
      ),
      undo: null,
      folder: null,
    }
    arranging.photosChanged()
  }

  function onkeydown(event: KeyboardEvent) {
    // An open dialog uses Escape for itself.
    if (event.key === 'Escape' && selected && !moving) onstop?.()
  }
</script>

<svelte:window {onkeydown} />

<SelectionBar
  selected={selected?.length}
  scanning={arranging.scanning}
  {...rest}
  onmove={() => (moving = { photos: selected ?? [], source })}
  oncancel={() => onstop?.()}
  message={latest?.message ?? ''}
  onopen={latest && latest.folder !== null
    ? () => onopenfolder(latest.folder ?? '')
    : undefined}
  onundo={latest?.undo ? () => (undoing = latest.undo) : undefined}
  onhide={forget}
/>
{#if moving}
  <MoveDialog
    {...moving}
    rootName={arranging.rootName}
    onmoved={moved}
    oninterrupted={arranging.photosChanged}
    onclose={() => (moving = null)}
  />
{/if}
{#if undoing}
  <UndoDialog
    {...undoing}
    onundone={undone}
    oninterrupted={arranging.photosChanged}
    onclose={() => (undoing = null)}
  />
{/if}
