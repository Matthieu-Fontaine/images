<!-- Photos and videos week by week, most recent first. -->
<script lang="ts">
  import { getPhotosOfWeek, getWeeks, type Group } from '../../lib/api'
  import { weekTitle } from '../../lib/text'
  import Gallery from './Gallery.svelte'

  interface Props {
    /** Changes while a scan adds photos or videos. */
    fileCount: number
    /** Changes when loaded photos may be out of date. */
    revision: number
  }
  let { fileCount, revision }: Props = $props()

  let weeks = $state.raw<Group[] | null>(null)
  let error = $state('')

  $effect(() => {
    // Read only so that this runs again when they change.
    void fileCount
    void revision
    // A slow answer must not replace a more recent one.
    let outdated = false
    getWeeks().then(
      (answer) => {
        if (outdated) return
        weeks = answer
        error = ''
      },
      (failure: Error) => {
        if (!outdated) error = failure.message
      },
    )
    return () => (outdated = true)
  })
</script>

{#snippet header()}
  {#if error}
    <p class="message" role="alert">{error}</p>
  {:else if weeks?.length === 0}
    <p class="message">Aucune photo ni vidéo à afficher pour le moment.</p>
  {/if}
{/snippet}

<Gallery
  label="Chronologie"
  groups={weeks ?? []}
  {revision}
  titleOf={weekTitle}
  load={getPhotosOfWeek}
  {header}
/>

<style>
  .message {
    margin: 3rem 0;
    color: var(--muted);
    text-align: center;
  }
</style>
