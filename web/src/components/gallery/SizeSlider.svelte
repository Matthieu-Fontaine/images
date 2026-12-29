<!-- Size of the thumbnails, the same everywhere. -->
<script lang="ts">
  import { ROW_HEIGHTS } from '../../lib/layout'
  import { preferences } from '../../lib/preferences.svelte'
  import Icon from '../layout/Icon.svelte'
</script>

<label title="Taille des miniatures">
  <Icon name="image" size={15} />
  <input
    type="range"
    aria-label="Taille des miniatures"
    min="0"
    max={ROW_HEIGHTS.length - 1}
    bind:value={preferences.size}
  />
  <Icon name="image" size={22} />
</label>

<style>
  label {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    color: var(--muted);
  }

  input {
    width: 6rem;
    accent-color: var(--accent);
  }
</style>
