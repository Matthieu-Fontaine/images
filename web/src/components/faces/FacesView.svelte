<!-- People found in the photos: the search, the groups, their names. The search
     goes on when another tab is open. -->
<script lang="ts">
  import { onMount } from 'svelte'

  import {
    getFaceGroups,
    getFaces,
    getLatestCorrection,
    joinGroup,
    renameGroup,
    startFaceAnalysis,
    stopFaceAnalysis,
    takeOutOfGroup,
    undoCorrection,
    type Correction,
    type FaceGroup,
    type FaceStatus,
    type Photo,
  } from '../../lib/api'
  import {
    analysisLabel,
    cleanName,
    correctionText,
    expectedTime,
    isAnalysing,
    sameName,
    splitGroups,
  } from '../../lib/faces'
  import { count } from '../../lib/text'
  import FileProblems from '../import/FileProblems.svelte'
  import ViewHeader from '../layout/ViewHeader.svelte'
  import AnalysisProgress from './AnalysisProgress.svelte'
  import FaceGroups, { folded } from './FaceGroups.svelte'
  import GroupPhotos from './GroupPhotos.svelte'
  import Invitation from './Invitation.svelte'
  import SamePerson from './SamePerson.svelte'

  interface Props {
    /** Changes when loaded photos may be out of date. */
    revision: number
    /** Number of the open group, kept by the page when it shows another tab. */
    open: number | undefined
    /** Asks for the state shown in the menu at once. */
    onrefresh: () => Promise<void>
  }
  let { revision, open = $bindable(), onrefresh }: Props = $props()

  const POLL_WHILE_BUSY_MS = 1_000
  const POLL_AT_REST_MS = 5_000

  let status = $state.raw<FaceStatus | null>(null)
  let groups = $state.raw<FaceGroup[] | null>(null)
  /** Changes each time the groups are loaded: so may have their photos. */
  let version = $state(0)
  /** Why the last poll failed. */
  let error = $state('')
  /** Why the last command failed; kept until the next one. */
  let commandError = $state('')
  /** From a click to the new state: a second click must do nothing. */
  let sending = $state(false)

  /** Number of the group whose name is being typed. */
  let editing = $state<number>()
  /** Two groups that would have the same name. */
  let asking = $state.raw<{ group: FaceGroup; other: FaceGroup } | null>(null)
  let unfolded = $state(folded())
  /** The one that can be undone. */
  let latest = $state.raw<Correction | null>(null)

  const analysis = $derived(status?.analysis)
  const opening = $derived(groups?.find(({ number, photos }) => number === open && photos > 0))
  /** Someone is in the photos of this folder: there may be only names of others. */
  const known = $derived(groups?.some(({ photos }) => photos > 0) ?? false)
  const label = $derived(status ? analysisLabel(status) : '')
  /** Faces alone are not groups for the user. */
  const groupCount = $derived.by(() => {
    const { named, toName } = splitGroups(groups ?? [])
    return named.length + toName.length
  })
  const summary = $derived(
    status && known
      ? `${count(groupCount, 'groupe')} dans ${count(status.counts.analysed, 'photo analysée', 'photos analysées')} · Modèles : ${status.models.finding} et ${status.models.recognising}`
      : undefined,
  )
  const alert = $derived(
    commandError || error || (analysis?.state === 'failed' ? `Recherche impossible : ${analysis.message}.` : ''),
  )

  let gone = false
  let timer: ReturnType<typeof setTimeout> | undefined
  let wasAnalysing = false
  onMount(() => {
    void refresh()
    return () => {
      gone = true
      clearTimeout(timer)
    }
  })

  async function refresh() {
    try {
      const answer = await getFaces()
      const analysing = isAnalysing(answer.analysis)
      // Loaded before the new state is shown: the end of a search and its groups
      // appear together.
      if (wasAnalysing && !analysing) await loadGroups()
      wasAnalysing = analysing
      status = answer
      error = ''
    } catch (failure) {
      error = (failure as Error).message
    }
    if (gone) return
    // Cleared again: a click may have started another refresh meanwhile.
    clearTimeout(timer)
    timer = setTimeout(refresh, wasAnalysing ? POLL_WHILE_BUSY_MS : POLL_AT_REST_MS)
  }

  $effect(() => {
    // Read only so that this runs again when it changes.
    void revision
    loadGroups().catch((failure: Error) => (error = failure.message))
  })

  let latestRequest = 0
  async function loadGroups() {
    const request = ++latestRequest
    const [answer, correction] = await Promise.all([getFaceGroups(), getLatestCorrection()])
    // A slow answer must not replace a more recent one.
    if (request !== latestRequest) return
    groups = answer
    latest = correction
    version++
    // Joined to another, or left without a photo.
    if (!answer.some(({ number, photos }) => number === open && photos > 0)) open = undefined
  }

  /** Runs a command, then shows its effect without waiting for the next poll. */
  async function run(command: () => Promise<unknown>) {
    sending = true
    commandError = ''
    try {
      await command()
      await refresh()
    } catch (failure) {
      commandError = (failure as Error).message
    } finally {
      sending = false
    }
  }

  const start = () =>
    run(async () => {
      await startFaceAnalysis()
      await onrefresh()
    })

  async function rename(group: FaceGroup, typed: string) {
    editing = undefined
    const name = cleanName(typed)
    if (name === (group.name ?? '')) return
    const other = sameName(groups ?? [], group.number, name)
    if (other) {
      asking = { group, other }
      return
    }
    await run(async () => {
      await renameGroup(group.number, name)
      await loadGroups()
    })
  }

  async function join(group: FaceGroup, other: FaceGroup) {
    await joinGroup(group.number, other.number)
    // The open group no longer exists: goes on with the one that has its photos.
    if (open === group.number) open = other.number
    await loadGroups()
  }

  /** An error is left to the caller. */
  async function takeOut(group: FaceGroup, photos: Photo[], name: string | null) {
    await takeOutOfGroup(group.number, photos, name)
    await loadGroups()
  }

  const undo = (correction: Correction) =>
    run(async () => {
      await undoCorrection(correction.id)
      await loadGroups()
    })

  function show(group: number | undefined) {
    editing = undefined
    commandError = ''
    open = group
  }
</script>

{#snippet before()}
  {#if alert && (known || analysis?.state !== 'failed')}
    <p class="error" role="alert">{alert}</p>
  {/if}
  {#if status && (analysis?.state === 'running' || analysis?.state === 'grouping')}
    <AnalysisProgress
      {analysis}
      known={groupCount > 0}
      onstop={() => run(stopFaceAnalysis)}
    />
  {:else if analysis?.state === 'missing_model' && known}
    <p class="error" role="alert">
      Il manque un fichier : {analysis.file}, à placer dans le dossier {analysis.folder}.
    </p>
  {:else if analysis?.state === 'done'}
    <FileProblems
      title={count(
        analysis.report.skipped.length,
        "photo n'a pas pu être analysée",
        "photos n'ont pas pu être analysées",
      )}
      problems={analysis.report.skipped}
    />
  {/if}
{/snippet}

{#snippet invitation({ counts, models }: FaceStatus)}
  {#if analysis?.state === 'running' || analysis?.state === 'grouping'}
    <p class="meanwhile">
      Les groupes apparaîtront à la fin. Vous pouvez continuer à utiliser l'application, ou arrêter
      et reprendre plus tard&nbsp;: rien n'est perdu.
    </p>
  {:else if analysis?.state === 'missing_model'}
    <Invitation title="Il manque un fichier">
      <p>
        La recherche des visages a besoin de deux modèles, à placer dans le dossier
        <code>{analysis.folder}</code>. Fichier absent&nbsp;: <code>{analysis.file}</code>
      </p>
      <button disabled={sending} onclick={start}>Réessayer</button>
    </Invitation>
  {:else if analysis?.state === 'failed'}
    <Invitation title="La recherche n'a pas pu se terminer">
      <p>{alert}</p>
      <button disabled={sending} onclick={start}>Réessayer</button>
    </Invitation>
  {:else if label}
    <Invitation title="Retrouver les photos d'une même personne">
      <p>
        L'application cherche les visages dans vos photos et réunit ceux qui se ressemblent. Vous
        leur donnez ensuite un nom.
      </p>
      <ul>
        <li>Tout se passe sur cet ordinateur.</li>
        <li>Vos photos sont seulement lues, jamais modifiées.</li>
        <li>
          Modèles utilisés&nbsp;: {models.finding} trouve les visages, {models.recognising} les
          reconnaît.
        </li>
        {#if counts.analysed > 0}
          <li>{count(counts.analysed, 'photo déjà analysée', 'photos déjà analysées')}.</li>
        {/if}
        {#if counts.remaining > 0}
          <li>
            Pour {count(counts.remaining, 'photo')}, comptez {expectedTime(counts.remaining)}.
          </li>
        {/if}
      </ul>
      <button class="primary" disabled={sending} onclick={start}>{label}</button>
    </Invitation>
  {:else if counts.analysed > 0}
    <Invitation title="Aucun visage trouvé">
      <p>{count(counts.analysed, 'photo analysée', 'photos analysées')}.</p>
    </Invitation>
  {:else}
    <Invitation title="Aucune photo à analyser pour le moment">
      <p>Les visages se cherchent dans les photos déjà lues par le scan.</p>
    </Invitation>
  {/if}
{/snippet}

<div class="view">
  {#if opening}
    {#key opening.number}
      <GroupPhotos
        group={opening}
        {version}
        editing={editing === opening.number}
        onedit={() => (editing = opening.number)}
        onname={(name) => rename(opening, name)}
        oncancel={() => (editing = undefined)}
        onback={() => show(undefined)}
        people={groups?.flatMap(({ number, name }) => (name && number !== open ? [name] : [])) ?? []}
        ontakeout={(photos, name) => takeOut(opening, photos, name)}
      />
    {/key}
    {#if commandError || error}
      <p class="error below" role="alert">{commandError || error}</p>
    {/if}
  {:else if groups && known}
    <ViewHeader title="Visages" text={summary}>
      {#if status && label && !isAnalysing(status.analysis)}
        <button class="primary" disabled={sending} onclick={start}>{label}</button>
      {/if}
    </ViewHeader>
    <FaceGroups
      {groups}
      bind:editing
      bind:unfolded
      {before}
      onopen={({ number }) => show(number)}
      onname={rename}
    />
  {:else}
    <ViewHeader title="Visages" />
    <div class="empty">
      {@render before()}
      {#if status && groups}{@render invitation(status)}{/if}
    </div>
  {/if}
  {#if latest && known}
    <p class="latest">
      <span>Dernière correction&nbsp;: {correctionText(latest)}</span>
      <button disabled={sending} onclick={() => latest && undo(latest)}>Annuler</button>
    </p>
  {/if}
</div>

{#if asking}
  <SamePerson
    {...asking}
    onjoin={join}
    onrename={(group) => (editing = group.number)}
    onclose={() => (asking = null)}
  />
{/if}

<style>
  .view {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .empty {
    flex: 1;
    min-height: 0;
    padding: 0 24px 2rem;
    overflow-y: auto;
  }

  .meanwhile {
    max-width: 40rem;
    margin: 7vh auto 0;
    color: var(--muted);
    text-align: center;
  }

  .error {
    margin: 0.4rem 0 0;
    color: var(--danger);
  }

  .latest {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.75rem;
    margin: 0;
    padding: 0.5rem 24px;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 0.92rem;
  }

  .latest span {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .latest button {
    flex: none;
    min-height: 2rem;
    color: var(--text);
  }

  .below {
    padding: 0.6rem 24px;
  }
</style>
