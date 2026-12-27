<!-- A square thumbnail, which opens the photo. -->
<script lang="ts">
  import { thumbnailUrl, type Photo } from '../../lib/api'
  import { dateAndTime, fileName } from '../../lib/text'

  let { photo, onclick }: { photo: Photo; onclick: () => void } = $props()

  let broken = $state(false)
  const name = $derived(fileName(photo.path))
  const details = $derived(
    [
      photo.path,
      dateAndTime(photo.taken_at) + (photo.date_is_estimated ? ' (date du fichier)' : ''),
      ...(photo.incomplete ? ['Image incomplète : la fin du fichier manque'] : []),
    ].join('\n'),
  )
</script>

<button class="tile" title={details} {onclick}>
  {#if broken}
    <span class="broken">Miniature absente<br />{name}</span>
  {:else}
    <img
      src={thumbnailUrl(photo)}
      alt={name}
      decoding="async"
      draggable="false"
      onerror={() => (broken = true)}
    />
  {/if}
  {#if photo.incomplete}
    <span class="badge">Incomplète</span>
  {/if}
</button>

<style>
  .tile {
    position: relative;
    overflow: hidden;
    padding: 0;
    border: none;
    border-radius: 4px;
    background: var(--surface);
  }

  .tile:focus-visible {
    /* Inside, where the neighbouring tiles do not hide it. */
    outline-offset: -3px;
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    transition: filter 0.15s;
  }

  .tile:hover img {
    filter: brightness(1.12);
  }

  .broken {
    display: block;
    padding: 0.75rem;
    color: var(--muted);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }

  .badge {
    position: absolute;
    left: 6px;
    bottom: 6px;
    padding: 2px 7px;
    border-radius: 4px;
    background: var(--warning);
    color: #201400;
    font-size: 0.72rem;
    font-weight: 600;
  }
</style>
