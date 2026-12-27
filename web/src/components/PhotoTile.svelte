<!-- A square thumbnail. -->
<script lang="ts">
  import { thumbnailUrl, type Photo } from '../lib/api'
  import { dateAndTime } from '../lib/text'

  let { photo }: { photo: Photo } = $props()

  let broken = $state(false)
  const name = $derived(photo.path.split('/').pop())
  const details = $derived(
    [
      photo.path,
      dateAndTime(photo.taken_at) + (photo.date_is_estimated ? ' (date du fichier)' : ''),
      ...(photo.incomplete ? ["Image incomplète : la fin du fichier manque"] : []),
    ].join('\n'),
  )
</script>

<div class="tile" title={details}>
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
</div>

<style>
  .tile {
    position: relative;
    overflow: hidden;
    border-radius: 4px;
    background: var(--surface);
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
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
