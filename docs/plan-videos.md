# Plan des vidéos

Écrit le 28 décembre 2026.

> **Raspberry Pi non pris en compte.** Les choix ci-dessous visent un usage sur PC. Rien n'a été étudié ni mesuré pour le Raspberry Pi : voir [À revoir pour le Raspberry Pi](#à-revoir-pour-le-raspberry-pi).

## La collection
Comptée en lecture seule : 2 296 vidéos, 236 Gio, la plus grosse fait 12 Gio.

| Format | Nombre | Lecture dans le navigateur |
|---|---|---|
| H.264 (mp4, mov) | 1 139 | Oui, sauf peut-être le son de quelques-unes |
| HEVC (mp4, mov) | 710 | Selon le navigateur et le PC, à essayer |
| Anciens : avi, mpg, wmv, mov MJPEG, H.263 | 430 | Non, sauf conversion |
| Structure inhabituelle ou abîmée | 17 | Au cas par cas |

**Films.** Le dossier `Films` est à côté de la bibliothèque, pas dedans : il n'est ni scanné ni compté. Si un jour la bibliothèque devient le disque entier, il faudra prévoir de l'exclure.

## Décisions prises
| Sujet | Choix | Écarté |
|---|---|---|
| Index | La table des photos, avec une colonne « photo ou vidéo » | Une table séparée : galerie, doublons et déplacements à écrire deux fois |
| Empreinte | Fichier entier, lu par blocs, arrêt possible en cours de fichier | Comparer seulement les tailles égales : plus rapide, mais une vidéo déplacée ne serait plus reconnue |
| Ordre du scan | Les photos d'abord, puis les vidéos, une par une | Tout ensemble : les photos attendraient derrière 236 Gio |
| Lecture | Envoi par morceaux (requêtes HTTP « Range ») | Envoi du fichier entier : trop de mémoire |
| Contrôle avant lecture | Taille et date identiques à l'index | Recalculer l'empreinte : trop long sur 12 Gio |
| Miniature, durée, date | FFmpeg, installé à part. Il lit l'original et renvoie l'image en mémoire, sans écrire de fichier. Sans lui, les vidéos restent visibles et lisibles | Décodeurs en Rust : aucun connu pour tous ces formats |
| Déplacement | Les vidéos se déplacent comme les photos, avec le même journal et la même annulation | Vidéos visibles mais bloquées dans Dossiers |
| Anciens formats | D'abord un message « format non lisible ici », conversion temporaire à décider ensuite | Convertir dès maintenant |
| Carte | Hors de cette fonctionnalité, bien qu'environ 950 vidéos aient une position | |

## Étapes
- [x] 1. **Inventaire et doublons** : vidéos dans l'index, empreintes, onglet Doublons.
- [x] 2. **Galerie et lecture** : Chronologie, Dossiers, lecteur dans la vue plein écran.
- [x] 3. **Miniatures, durée et date de tournage** avec FFmpeg.
- [x] 4. **Déplacement** des vidéos dans Rangement.
- [ ] 5. **Anciens formats** : conversion temporaire, à décider. Remise à plus tard : voir [À régler plus tard](feuille-de-route.md#à-régler-plus-tard).

## À savoir
- Le premier scan lit tout : environ 30 à 45 minutes à 100-150 Mo/s. Les suivants ne relisent rien.
- Beaucoup de vidéos notent leur heure en UTC. Elle sera convertie dans le fuseau du PC : une vidéo tournée à l'étranger peut être décalée.

## À revoir pour le Raspberry Pi
- Durée du premier scan : processeur et disque plus lents.
- FFmpeg : installation, durée d'extraction des miniatures.
- Conversion des anciens formats : peut-être trop lourde pour lui.
- Lecture des grosses vidéos à travers le réseau.
