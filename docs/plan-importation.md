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
- [ ] 3. **Interface** : choix des sources, résumé, progression, résultat.
- [ ] 4. **Historique** des imports.

## Importation depuis le téléphone
Un téléphone Android n'apparaît pas comme un disque : il faut passer par le protocole MTP. Bibliothèque envisagée : `mtp-rs`, qui fonctionne sous Windows sans pilote à installer, et sous Linux. L'analyse et la copie restent celles de l'importation, seule la source change.

### Risques
- **Bibliothèque jeune** (première version en février 2026) : commencer par un court essai de lecture sur le vrai téléphone.
- **Pas de mode lecture seule** : elle sait aussi supprimer. Un seul fichier de notre code l'utilisera, et `clippy` interdira ses fonctions d'écriture.
- **Lenteur** : Windows peut bloquer plusieurs minutes après un changement sur le téléphone. Un deuxième import relirait tout ce qui est déjà copié : retenir les fichiers déjà vus.
- **Dates** : le téléphone les donne souvent sans fuseau horaire.
- **Fichiers cachés** : Android garde des miniatures (`.thumbnails`) et des photos mises à la corbeille (`.trashed-…`) à côté des photos. À écarter.
- **Raspberry Pi** : rien n'est documenté. Au début, le téléphone se branche sur la machine qui fait tourner l'application.

### Écarté
- Envoi depuis le navigateur du téléphone : Android peut retirer la position GPS des photos.

**Repli** : copier le téléphone sur le PC, puis importer ce dossier.
