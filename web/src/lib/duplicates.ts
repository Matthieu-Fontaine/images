import type { Status } from './api.ts'
import { count } from './text.ts'

/**
 * Why duplicates may be missing from the list, as a sentence for the user, or
 * an empty text if the whole library was compared.
 *
 * `unread` is not enough: files added on the disk are unknown until the scan
 * has finished its inventory.
 */
export function incompleteReason(scan: Status['scan'], unread: number): string {
  if (scan.progress) {
    return 'Scan en cours : la liste est incomplète, elle sera mise à jour à la fin.'
  }
  if (scan.last?.outcome === 'interrupted') {
    return 'Scan interrompu : la liste est incomplète. Reprenez le scan pour comparer tous les fichiers.'
  }
  if (scan.last?.outcome === 'failed') {
    return "Le dernier scan a échoué : la liste peut ne plus correspondre à ce qu'il y a sur le disque."
  }
  if (unread > 0) {
    const files = count(unread, "fichier n'a pas pu être lu", "fichiers n'ont pas pu être lus")
    return `La liste est incomplète : ${files}. Voir l'onglet des problèmes.`
  }
  return ''
}
