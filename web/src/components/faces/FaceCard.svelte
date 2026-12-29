<!-- One group in the list: a face, a name, the number of photos. -->
<script lang="ts">
  import type { FaceGroup } from '../../lib/api'
  import { count } from '../../lib/text'
  import Face from './Face.svelte'
  import NameField from './NameField.svelte'

  interface Props {
    group: FaceGroup
    editing: boolean
    onopen: () => void
    onedit: () => void
    onname: (name: string) => void
    oncancel: () => void
  }
  let { group, onopen, ...field }: Props = $props()
</script>

<li>
  <button
    class="face"
    aria-label={group.name === null ? 'Voir les photos de ce groupe' : `Voir les photos de ${group.name}`}
    onclick={onopen}
  >
    <Face portrait={group.portrait} />
  </button>
  <div class="name"><NameField name={group.name} {...field} /></div>
  <small>{count(group.photos, 'photo')}</small>
</li>

<style>
  li {
    display: flex;
    flex-direction: column;
    align-items: center;
    min-width: 0;
    text-align: center;
  }

  .face {
    min-height: 0;
    padding: 0;
    border: none;
    border-radius: 50%;
  }

  .name {
    max-width: 100%;
    margin-top: 0.45rem;
    font-weight: 600;
  }

  small {
    color: var(--muted);
    font-size: 0.88rem;
  }
</style>
