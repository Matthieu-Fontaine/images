<!-- One group of identical photos or videos. Its copies are requested when it is opened. -->
<script lang="ts">
  import { getCopies, thumbnailUrl, type DuplicateGroup, type PhotoCopy } from '../../lib/api'
  import { count, dateAndTime, fileName, fileSize, folderOf } from '../../lib/text'

  let { group, revision }: { group: DuplicateGroup; revision: number } = $props()

  let open = $state(false)
  let broken = $state(false)
  let copies = $state.raw<PhotoCopy[]>([])
  let error = $state('')

  $effect(() => {
    void revision
    if (!open) return
    let outdated = false
    getCopies(group.hash).then(
      (answer) => {
        if (outdated) return
        copies = answer
        error = ''
      },
      (failure: Error) => {
        if (outdated) return
        copies = []
        error = failure.message
      },
    )
    return () => (outdated = true)
  })
</script>

<details bind:open>
  <summary>
    {#if broken}
      <!-- Usual for a video: FFmpeg may be absent, or unable to read it. -->
      <span class={['preview', { video: group.is_video }]}>
        {group.is_video ? 'Vidéo' : 'Miniature absente'}
      </span>
    {:else}
      <!-- One preview for all the copies: their content is the same. -->
      <img
        class="preview"
        src={thumbnailUrl(group)}
        alt=""
        loading="lazy"
        decoding="async"
        onerror={() => (broken = true)}
      />
    {/if}
    <span>
      <strong>{count(group.copies, 'exemplaire')}</strong>
      <small>{fileSize(group.size)} chacun, {fileSize(group.reclaimable)} en trop</small>
    </span>
  </summary>
  {#if error}
    <p role="alert">{error}</p>
  {:else if copies.length > 0}
    <table>
      <thead>
        <tr><th>Exemplaire</th><th>Fichier modifié le</th><th>Taille</th></tr>
      </thead>
      <tbody>
        {#each copies as copy (copy.path)}
          <tr>
            <td>
              <strong>{fileName(copy.path)}</strong>
              <small>{folderOf(copy.path) || 'À la racine de la bibliothèque'}</small>
            </td>
            <td>{dateAndTime(copy.modified_at)}</td>
            <td>{fileSize(copy.size)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</details>

<style>
  details {
    border-bottom: 1px solid var(--border);
  }

  summary {
    display: flex;
    align-items: center;
    gap: 1rem;
    padding: 0.5rem 0;
    cursor: pointer;
  }

  /* "display: flex" removes the browser's own arrow. */
  summary::before {
    content: '›';
    width: 0.8rem;
    color: var(--muted);
    font-size: 1.4rem;
    text-align: center;
  }

  details[open] > summary::before {
    rotate: 90deg;
  }

  summary:hover strong {
    color: var(--accent);
  }

  .preview {
    flex: none;
    box-sizing: border-box;
    width: 6rem;
    height: 6rem;
    border-radius: 4px;
    background: var(--surface);
    object-fit: cover;
  }

  span.preview {
    padding: 0.5rem;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .video {
    display: grid;
    place-items: center;
  }

  strong {
    display: block;
    font-weight: 600;
  }

  small {
    color: var(--muted);
  }

  p {
    margin: 0 0 1rem 1.8rem;
    color: var(--danger);
  }

  table {
    width: calc(100% - 1.8rem);
    margin: 0 0 1rem 1.8rem;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 0.5rem 1rem 0.5rem 0;
    border-top: 1px solid var(--border);
    text-align: left;
    vertical-align: top;
  }

  th {
    color: var(--muted);
    font-weight: 500;
  }

  td:first-child {
    overflow-wrap: anywhere;
  }

  th:not(:first-child),
  td:not(:first-child) {
    width: 1%;
    white-space: nowrap;
  }
</style>
