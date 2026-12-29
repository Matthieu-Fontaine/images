<!-- An import in the history. It cannot be undone: that would mean deleting. -->
<script lang="ts">
  import { getImportedFiles, type PastImport } from '../../lib/api'
  import { importNotes, importOutcome, importTitle } from '../../lib/history'
  import { quoted } from '../../lib/text'
  import HistoryLine from './HistoryLine.svelte'

  let { imported }: { imported: PastImport } = $props()

  async function load() {
    const files = await getImportedFiles(imported.id)
    return files.map((file) => ({ ...file, outcome: importOutcome(file) }))
  }
</script>

<HistoryLine
  title={importTitle(imported)}
  startedAt={imported.started_at}
  notes={importNotes(imported)}
  {load}
>
  {#snippet folders()}
    dans {quoted(imported.folder)}
  {/snippet}
</HistoryLine>
