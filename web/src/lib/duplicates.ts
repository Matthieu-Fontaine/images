import type { Status } from './api.ts'
import { count } from './text.ts'

/**
 * Why duplicates may be missing from the list, as a sentence for the user, or
 * an empty text if the whole library was compared.
 *
 * `unread` is not enough: photos added on the disk are unknown until the scan
 * has finished its inventory.
 */
export function incompleteReason(scan: Status['scan'], unread: number): string {
  if (scan.progress) {
    return 'Scan en cours : la liste est incomplète, elle sera mise à jour à la fin.'
  }
  if (scan.last?.outcome === 'interrupted') {
    return 'Scan interrompu : la liste est incomplète. Reprenez le scan pour comparer toutes les photos.'
  }
  if (scan.last?.outcome === 'failed') {
    return "Le dernier scan a échoué : la liste peut ne plus correspondre à ce qu'il y a sur le disque."
  }
  if (unread > 0) {
    const photos = count(unread, "photo n'a pas pu être lue", "photos n'ont pas pu être lues")
    return `La liste est incomplète : ${photos}. Voir l'onglet des problèmes.`
  }
  return ''
}
