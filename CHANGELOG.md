# Journal des modifications

Par fonctionnalité, la plus récente en premier.

## Doublons - 2026-12-27

### Modifié
- Les fonctionnalités portent un nom et non plus un numéro de version.
- La corbeille et la suppression sont écartées : l'application ne propose aucune suppression.

### Ajouté
- Onglet Doublons : photos strictement identiques, par groupes, avec le chemin, la date et la taille de chaque exemplaire. Affichage seulement, aucun fichier n'est déplacé.

## Bibliothèque (v0.1.0) - 2026-12-27

### À savoir
- Les photos HEIC et les vidéos ne sont pas encore affichées.

### Ajouté
- Outils de mesure : génération d'une bibliothèque d'essai et mesure des performances, vérifiées avec 100 000 photos.
- Squelette du projet : logique métier et application en Rust, interface en Svelte.
- Serveur local, accessible uniquement depuis cette machine.
- Onglet Dossiers : arborescence, sous-dossiers et photos du dossier ouvert.
- Affichage d'une photo presque en plein écran, avec navigation au clavier.
- Page web : choix du dossier, progression et arrêt du scan, chronologie semaine par semaine, liste des problèmes.
- API web : choix du dossier, scan en arrière-plan avec progression, photos par semaine et par dossier, miniatures.
- Scan automatique au démarrage de l'application.
- Refus des requêtes venant d'autres sites web.
- Arrêt propre du scan avec Ctrl+C, et reprise là où il s'était arrêté.
- Reconnaissance des photos déplacées ou renommées dans l'explorateur.
- Liste des fichiers illisibles, inaccessibles ou incomplets.
- Lecture de chaque photo JPEG ou PNG, une seule fois : empreinte du contenu, date de prise de vue et miniature.
- Inventaire d'un dossier (`photo-app scan <dossier>`) : photos nouvelles, modifiées, inchangées ou disparues.
- Index SQLite conservé si le disque est absent ou l'inventaire interrompu.
- Règle de vérification qui refuse les fonctions capables de modifier ou de supprimer des fichiers.
