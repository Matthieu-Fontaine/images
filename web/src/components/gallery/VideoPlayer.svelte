<!-- Plays a video with the browser's own player, or says why it cannot. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import { checkVideo, videoUrl, type Photo } from '../../lib/api'
  import { fileName } from '../../lib/text'

  let { video }: { video: Photo } = $props()

  let player = $state<HTMLVideoElement>()
  let problem = $state('')
  let silentPicture = $state(false)

  // A player that is only removed from the page can go on loading for a while.
  onMount(() => {
    const element = player
    return () => {
      element?.removeAttribute('src')
      element?.load()
    }
  })

  /** The browser gives the same error for an absent disk and an unknown format. */
  async function explain() {
    try {
      await checkVideo(video)
      problem =
        "Ce navigateur ne peut pas lire cette vidéo : il ne connaît pas son format, ou le fichier est abîmé. Essayez de l'ouvrir depuis l'explorateur."
    } catch (failure) {
      problem = (failure as Error).message
    }
  }
</script>

{#if problem}
  <p role="alert">{problem}</p>
{:else}
  <!-- The videos of the library have no subtitles. -->
  <!-- svelte-ignore a11y_media_has_caption -->
  <video
    bind:this={player}
    src={videoUrl(video)}
    aria-label={fileName(video.path)}
    controls
    preload="metadata"
    onerror={explain}
    onloadedmetadata={(event) => (silentPicture = event.currentTarget.videoWidth === 0)}
  ></video>
  {#if silentPicture}
    <p role="alert">Ce navigateur ne lit que le son de cette vidéo : il ne connaît pas le format de l'image.</p>
  {/if}
{/if}

<style>
  video {
    display: block;
    max-width: 100cqw;
    max-height: 100cqh;
  }

  p {
    max-width: 34rem;
    padding: 0 4rem;
    color: var(--warning);
    text-align: center;
  }
</style>
