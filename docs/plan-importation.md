# Plan de l'importation

Écrit le 29 décembre 2026. Couvre deux fonctionnalités, chacune avec sa branche : [Importation](#importation), puis [Importation depuis le téléphone](#importation-depuis-le-téléphone) une fois la première validée.

## Importation
Depuis un dossier, une clé USB ou une carte SD.

**Déroulement** : choix des sources, analyse sans rien écrire, résumé, confirmation, copie, puis scan automatique.

### Décisions prises
| Sujet | Choix | Écarté |
|---|---|---|
| Savoir si un fichier est nouveau | Comparer les tailles, puis les empreintes à taille égale : exact, et bien plus rapide | Tout lire avant de confirmer |
| Annoncer « déjà présent » | Vérifier que l'exemplaire de la bibliothèque est encore sur le disque, inchangé | Croire l'index : on pourrait vider le téléphone à tort |
| Copie | Fichier provisoire dans `.photo-journal`, relu et comparé à l'original, puis renommé sans écrasement possible | Écrire directement au nom final : une coupure laisserait une photo tronquée |
| Date du fichier | Conservée : elle sert de date aux vidéos et aux photos sans EXIF | Date de la copie |
| Dossier d'arrivée | `Import 2026-12-29 14h05` (Windows interdit « : ») | |
| Sous-dossiers | Gardés, pour séparer l'appareil photo, WhatsApp et les captures | Tout à plat, avec des noms numérotés |
| Interruption | Relancer l'import : ce qui est déjà copié est reconnu | Un système de reprise, plus complexe |
| Historique | Les imports y figurent, sans annulation : annuler voudrait dire supprimer | |
| GIF, WebP, DNG, `.xmp`, etc. | Comptés dans le résumé, pas copiés | Les copier : la bibliothèque ne les gère pas |

Une source qui contient la bibliothèque, ou qui se trouve dedans, est refusée.

Un scan inachevé n'empêche pas l'analyse : elle refait l'inventaire et lit elle-même les fichiers utiles. Elle est refusée seulement pendant un scan ou un déplacement.

### Étapes
- [x] 1. **Analyse** : ce qui est nouveau, déjà présent, en double ou ignoré. Rien n'est écrit.
- [x] 2. **Copie et journal**, avec des tests d'interruption.
- [x] 3. **Interface** : choix des sources, résumé, progression, résultat.
- [x] 4. **Historique** des imports.

## Importation depuis le téléphone
Un téléphone Android n'apparaît pas comme un disque : il faut passer par le protocole MTP. Bibliothèque retenue : `mtp-rs`, qui fonctionne sous Windows sans pilote à installer, et sous Linux. L'analyse et la copie restent celles de l'importation, seule la source change.

**But** : brancher le téléphone et copier toutes les photos et vidéos qui ne sont pas déjà dans la bibliothèque.

### Décisions prises
| Sujet | Choix | Écarté |
|---|---|---|
| Ce qui est lu | Tout le téléphone, WhatsApp et téléchargements compris ; le résumé donne le nombre par dossier | Choisir des dossiers |
| Accès | `mtp-rs`, dans un seul module, dont `clippy` interdit les fonctions d'écriture | Appeler Windows nous-mêmes : code `unsafe`, et rien pour Linux |
| Dossier d'arrivée | `Import 2026-12-29 14h05/Samsung SM-S911B/DCIM/…` : marque et modèle, car `mtp-rs` ne donne pas le nom choisi dans le téléphone | Sans le nom : on ne sait plus quel téléphone est lequel |
| Miniatures et corbeille d'Android | Écartées et comptées, pour les dossiers ordinaires aussi | Les copier |
| Deuxième import | Retenir l'empreinte des fichiers déjà lus, et toujours vérifier l'exemplaire de la bibliothèque | Tout relire |
| Téléphone débranché ou bloqué | Arrêt avec un message ; relancer copie ce qui manque | Attendre sans fin |
| Raspberry Pi | Pas pris en compte pour le moment | |

### Essai du 29 décembre 2026
Programme jetable, en lecture seule, sur un Galaxy S23 branché en USB 2 sous Windows. La lecture directe est retenue.
- Liste : 1 697 dossiers en 3 min 48 s, aucun refusé. `DCIM/Camera` seul : 0,4 s.
- 5 009 des quelque 10 800 images et vidéos sont des miniatures d'Android.
- Lecture entre 27 et 37 Mo/s. Trois photos identiques, octet pour octet, à celles copiées par l'explorateur. Pas encore vérifié pour une vidéo.
- Dates sans fuseau horaire ; une photo sur 20 a une heure d'écart avec sa date de prise de vue.
- Après un arrêt en pleine lecture, le téléphone répond de nouveau en 1,6 s.

### Étapes
- [x] 1. **Essai** sur le vrai téléphone.
- [x] 2. **Source commune** : l'importation accepte autre chose qu'un dossier.
- [x] 3. **Lecture du téléphone**, testée avec un téléphone virtuel.
- [x] 4. **Analyse et copie** : débranchement, blocage, fichiers déjà lus, fichiers à écarter.
- [x] 5. **Interface** : téléphones branchés, résumé par dossier.
- [x] 6. **Barres de progression** : total, fichier en cours, débit et temps restant.
- [x] 7. **Téléphone affiché avant la recherche**, avec son modèle et sa place utilisée.
- [x] 8. **Essai par moi** avec le vrai téléphone : 573 photos et 89 vidéos copiées (9,4 Go), aucune refusée, toutes dans la galerie.

### Risques
- **Bibliothèque jeune** (première version en février 2026) : l'essai a réussi, mais sur un seul téléphone.
- **Pas de mode lecture seule** : elle sait aussi supprimer. Un seul fichier de notre code l'utilisera, et `clippy` interdira ses fonctions d'écriture.
- **Lenteur** : Windows peut bloquer plusieurs minutes après un changement sur le téléphone. Un deuxième import relirait tout ce qui est déjà copié : retenir les fichiers déjà vus.
- **Dates** : le téléphone les donne souvent sans fuseau horaire.
- **Fichiers cachés** : Android garde des miniatures (`.thumbnails`) et des photos mises à la corbeille (`.trashed-…`) à côté des photos. À écarter.

### Écarté
- Envoi depuis le navigateur du téléphone : Android peut retirer la position GPS des photos.

**Repli** : copier le téléphone sur le PC, puis importer ce dossier.
