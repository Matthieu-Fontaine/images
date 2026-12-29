<!-- One group of identical photos or videos, with the place of each copy. -->
<script lang="ts">
  import { getCopies, thumbnailUrl, type DuplicateGroup, type PhotoCopy } from '../../lib/api'
  import { getNavigation } from '../../lib/navigation'
  import { count, dateAndTime, fileName, fileSize, folderOf } from '../../lib/text'
  import Icon from '../layout/Icon.svelte'

  let { group, revision }: { group: DuplicateGroup; revision: number } = $props()

  const navigation = getNavigation()

  /** Beyond, the card would push the others off the screen. */
  const SHOWN = 4

  let all = $state(false)
  let broken = $state(false)
  let copies = $state.raw<PhotoCopy[]>([])
  let error = $state('')

  const shown = $derived(all ? copies : copies.slice(0, SHOWN))

  $effect(() => {
    void revision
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

<article>
  {#if broken}
    <!-- Usual for a video: FFmpeg may be absent, or unable to read it. -->
    <span class="preview">{group.is_video ? 'Vidéo' : 'Miniature absente'}</span>
  {:else}
    <!-- One preview for all the copies: their content is the same. -->
    <img
      class="preview"
      src={thumbnailUrl(group)}
      alt=""
      decoding="async"
      onerror={() => (broken = true)}
    />
  {/if}
  <div class="about">
    <h2>{count(group.copies, 'exemplaire')}</h2>
    <small>{fileSize(group.size)} chacun, {fileSize(group.reclaimable)} en trop</small>
    {#if error}
      <p role="alert">{error}</p>
    {/if}
    <!-- Its height is known before the copies: the cards below do not move. -->
    <ul style:min-height="{Math.min(group.copies, SHOWN) * 3}rem">
      {#each shown as copy (copy.path)}
        <li title="Fichier modifié le {dateAndTime(copy.modified_at)}">
          <button
            title="Ouvrir ce dossier"
            aria-label="Ouvrir le dossier de {copy.path}"
            onclick={() => navigation.openFolder(folderOf(copy.path))}
          >
            <Icon name="folder" size={18} />
            <span>
              {folderOf(copy.path).replaceAll('/', ' › ') || 'À la racine de la bibliothèque'}
            </span>
          </button>
          <small>{fileName(copy.path)}</small>
        </li>
      {/each}
    </ul>
    {#if copies.length > shown.length}
      <button class="more" onclick={() => (all = true)}>
        Afficher {count(copies.length - shown.length, 'autre')}
      </button>
    {/if}
  </div>
</article>

<style>
  article {
    display: flex;
    gap: 1.1rem;
    box-sizing: border-box;
    height: 100%;
    padding: 0.9rem;
    border-radius: 14px;
    background: var(--surface);
  }

  .preview {
    display: grid;
    flex: none;
    box-sizing: border-box;
    width: 10.5rem;
    height: 10.5rem;
    border-radius: 9px;
    background: var(--border);
    color: var(--muted);
    font-size: 0.88rem;
    object-fit: cover;
    place-items: center;
  }

  .about {
    flex: 1;
    min-width: 0;
  }

  h2 {
    margin: 0;
    font-size: 1.1rem;
    font-weight: 600;
  }

  small {
    color: var(--muted);
    font-size: 0.88rem;
    overflow-wrap: anywhere;
  }

  ul {
    margin: 0.5rem 0 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flow-root;
    min-height: 3rem;
  }

  li button {
    display: flex;
    justify-content: flex-start;
    align-items: flex-start;
    gap: 0.6rem;
    min-height: 0;
    padding: 0;
    border: none;
    text-align: left;
    overflow-wrap: anywhere;
  }

  li button > :global(svg) {
    margin-top: 0.15rem;
    color: var(--accent);
  }

  li button:hover span {
    text-decoration: underline;
  }

  li button span {
    min-width: 0;
  }

  li small {
    display: block;
    margin-left: calc(18px + 0.6rem);
  }

  p {
    margin: 0.5rem 0 0;
    color: var(--danger);
  }

  .more {
    min-height: 2.25rem;
    margin-top: 0.4rem;
    background: var(--border);
    font-size: 0.88rem;
  }

  @media (max-width: 600px) {
    .preview {
      width: 6rem;
      height: 6rem;
    }
  }
</style>
