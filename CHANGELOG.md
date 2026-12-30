# Journal des modifications

Par fonctionnalité, la plus récente en premier.

## Correctif : l'exe retrouve toujours ses données - 2026-12-30

### Corrigé
- L'application cherchait ses données là où on la lançait : un double-clic sur l'exe recommençait la lecture et la recherche des visages. Leur emplacement ne dépend plus que de la version.

### À savoir
- L'exe range ses données dans `%LOCALAPPDATA%\photo-app` (sur Linux, `~/.local/share/photo-app`). `cargo run` garde le dossier `.local` du projet : les noms donnés aux visages dans l'un n'apparaissent pas dans l'autre.
- Les photos, elles, sont communes : un déplacement fait avec `cargo run` déplace vraiment les fichiers.
- À sauvegarder : `%LOCALAPPDATA%\photo-app\visages`, qui contient les noms.
- L'emplacement s'affiche au démarrage, et en survolant « Application » en bas du menu.

## Correctif : actions sur les visages dans l'Historique - 2026-12-30

### Corrigé
- L'Historique montre aussi les noms donnés aux visages, les groupes réunis et les photos retirées ou données à quelqu'un d'autre, avec leur date. La dernière de ces actions peut y être annulée, puis la précédente. Une action annulée reste affichée, avec la date de son annulation.

### À savoir
- Ces actions sont affichées quel que soit le dossier ouvert.
- Celles faites avant ce correctif sont en bas de la liste, avec « date inconnue ». Celles qui avaient déjà été annulées n'ont pas été gardées.

## Espace disque occupé, dans le menu - 2026-12-30

### Ajouté
- En bas à gauche, la place occupée par les photos, les vidéos et l'application, avec le total. Survoler « Application » donne le détail : miniatures, modèles, visages et index.

### À savoir
- Les photos et les vidéos sont celles du dossier ouvert, doublons compris. L'application compte pour tous les dossiers déjà ouverts.

## Recherche des visages accélérée et animée - 2026-12-30

### À savoir
- La recherche des visages occupe tous les cœurs du processeur sauf un. La carte graphique n'est pas utilisée.
- La première compilation après cette mise à jour est plus longue que d'habitude.

### Ajouté
- Un anneau tourne autour de l'icône d'un travail en cours (visages, importation, scan) et un reflet passe sur sa barre de progression. Rien ne bouge si Windows est réglé pour réduire les animations.
- Pendant la recherche des visages, les visages trouvés arrivent un par un, toutes les 3 secondes.

### Modifié
- Recherche des visages plus rapide : plusieurs photos sont analysées en même temps, et l'application lancée avec `cargo run` n'est plus ralentie par la compilation de développement.

## Visages - 2026-12-30

### À savoir
- La recherche a besoin de deux modèles à placer dans `.local/models` ; s'il en manque un, l'onglet dit lequel. Tout est calculé sur l'ordinateur et les photos sont seulement lues.
- Compter environ 0,35 seconde par photo sur le PC. La recherche peut être arrêtée et reprise.
- Les visages, les noms et les corrections sont dans `.local/visages`, pour tous les dossiers ouverts. Rien ne peut recréer les noms : à inclure dans les sauvegardes.
- Une même personne à des âges éloignés peut former plusieurs groupes, à réunir en leur donnant le même nom.
- Les vidéos et les photos HEIC ne sont pas analysées.
- Une photo supprimée disparaît de l'onglet après un scan, mais ses visages restent dans le fichier : l'application ne peut pas la distinguer d'un disque débranché.

### Ajouté
- Onglet Visages : les visages qui se ressemblent sont réunis en groupes, à nommer. Le menu donne le pourcentage de la recherche.
- Photos d'une personne, semaine par semaine, avec un cadre autour de son visage.
- Donner un nom déjà pris propose de réunir les deux groupes. Deux groupes nommés ne sont jamais réunis automatiquement.
- Corrections : retirer des photos d'un groupe, ou dire qui c'est. Une nouvelle recherche ne les défait jamais.
- Annulation de toutes les corrections, de la dernière à la première, même après un redémarrage.
- En plein écran, le panneau d'informations donne les personnes présentes. En survoler une l'encadre, un clic ouvre ses photos.
- L'onglet indique les modèles utilisés : YuNet et AuraFace.

## Importation depuis le téléphone - 2026-12-29

### À savoir
- Le téléphone doit rester déverrouillé, en mode « Transfert de fichiers », jusqu'à la fin de la copie. S'il est débranché, relancer l'analyse : ce qui est déjà copié est reconnu.
- L'analyse porte sur tout le téléphone et peut durer plusieurs minutes. Les fichiers déjà lus ne sont pas relus la fois suivante.
- Les GIF, WebP et DNG ne sont pas copiés, comme pour un dossier.

### Ajouté
- L'onglet Importer montre les téléphones Android branchés en USB, avec leur modèle et leur place utilisée. La recherche ne démarre que sur demande. Seules les photos et les vidéos absentes de la bibliothèque sont copiées, dans un dossier « Import date heure » puis un sous-dossier au nom du téléphone.
- Rien ne peut être écrit ni supprimé sur le téléphone.
- Le résumé donne le nombre de nouveaux fichiers par dossier, pour les dossiers ordinaires aussi.
- Barres de progression de la comparaison et de la copie : total, fichier en cours, débit et temps restant.
- Pendant la copie, l'écran donne le dossier d'arrivée et rappelle que la galerie se met à jour à la fin, après un scan automatique.

### Modifié
- Les miniatures et la corbeille d'Android ne sont plus importées, même depuis une copie du téléphone faite sur le PC.

## Correctif : état de l'application - 2026-12-29

### À savoir
- Le voyant peut mettre quelques secondes à changer de couleur.
- Si la page est rechargée quand l'application est arrêtée, c'est le navigateur qui affiche son erreur : la page vient de l'application.

### Modifié
- Un voyant en bas du menu dit si l'application est lancée (vert) ou arrêtée (rouge). Il remplace le bandeau « L'application ne répond pas », qui reste affiché quand le menu ne l'est pas ou après un clic resté sans réponse.

## Correctif : dossier déjà lu - 2026-12-29

### Corrigé
- Ouvrir un sous-dossier d'un dossier déjà analysé, ou le dossier qui le contient, ne relit plus les fichiers déjà connus et inchangés. Avant, tout était relu.

## Déplacement en plein écran - 2026-12-29

### À savoir
- Le lien est dans le panneau d'informations : s'il est masqué, le rouvrir avec le bouton « i ».

### Ajouté
- « Déplacer… » dans la vue plein écran, depuis la Chronologie, les Dossiers et la Carte, avec la même confirmation que pour une sélection.
- Dans un dossier, la photo suivante s'affiche après un déplacement. Ailleurs, la photo reste affichée avec son nouveau dossier.
- Le dernier dossier d'arrivée est proposé en premier pour la photo suivante.
- L'annulation est proposée juste après, même une fois la vue plein écran fermée.

### Corrigé
- Quand le dossier affiché en premier n'existe plus, la fenêtre de déplacement s'ouvre sur la bibliothèque au lieu de rester bloquée.

## Sélection dans la Chronologie - 2026-12-29

### À savoir
- La sélection peut contenir des fichiers qui ne sont plus à l'écran. Avant de déplacer, la fenêtre de confirmation donne chaque dossier d'origine et son nombre de fichiers.
- Maj+clic reste dans une même semaine.

### Ajouté
- Bouton « Sélectionner » dans la Chronologie : photos et vidéos de plusieurs semaines et de plusieurs dossiers, à déplacer ensemble.
- Une semaine entière se sélectionne avec le rond devant son titre.
- La sélection est gardée quand on change de filtre ou d'écran.
- Le message affiché après un déplacement peut être masqué, dans Dossiers aussi.

## Refonte de l'interface - 2026-12-29

### À savoir
- Rien ne change dans les fichiers, l'index ni l'historique : on peut revenir à la version précédente.
- Une vidéo dont la forme n'est pas connue est affichée au format 16:9, et peut donc être rognée dans la galerie. Elle reste entière en plein écran.

### Ajouté
- Frise des dates à droite de la Chronologie, pour aller directement à une année ou un mois.
- Filtre Tout, Photos ou Vidéos dans la Chronologie.
- Réglage de la taille des photos, retenu par le navigateur.
- Vue plein écran : bande des photos voisines et panneau d'informations (date, fichier, dossier, exemplaires, position), avec des liens vers le dossier, la carte et les doublons.
- Image de couverture pour les sous-dossiers.

### Modifié
- Menu latéral à la place des onglets, et nouvelles couleurs. L'état de la bibliothèque et du scan est en bas du menu.
- Les photos sont affichées entières au lieu d'être recadrées en carré, et les petites semaines sont côte à côte.
- Doublons : l'emplacement de chaque exemplaire est visible sans ouvrir le groupe, et mène à son dossier.
- La barre de sélection flotte au-dessus des photos.
- Mêmes titres et mêmes couleurs dans Importer, Historique et Problèmes.

## Importation - 2026-12-29

### À savoir
- Avant d'effacer une source, lire le résultat : il rappelle les fichiers qui n'ont pas été copiés. Les GIF, WebP, DNG, `.xmp` et autres formats que l'application ne gère pas restent sur la source.
- Une photo recompressée, par exemple par WhatsApp, n'est pas identique à l'originale : elle compte comme nouvelle.
- Une importation ne s'annule pas, car l'application ne supprime aucun fichier.
- Le journal de la bibliothèque (`.photo-journal`) change de format. Une version plus ancienne de l'application ne peut plus lire l'historique, ni déplacer de photos.
- L'historique ne s'affiche pas pendant une copie.

### Ajouté
- Onglet Importer : choix d'un ou plusieurs dossiers (disque dur, clé USB, carte SD), puis analyse. Le nombre de photos et de vidéos nouvelles est affiché avant de confirmer.
- Seuls les fichiers absents de la bibliothèque sont copiés, d'après leur contenu et quel que soit leur nom, en un seul exemplaire.
- Les copies vont dans un dossier « Import date heure », avec leurs sous-dossiers et leur date. Rien n'est écrasé et les sources ne sont pas modifiées.
- Chaque copie est relue et comparée à l'original avant de recevoir son nom.
- La copie continue quand on change d'onglet, et peut être arrêtée. Après un arrêt ou une coupure, relancer l'importation copie seulement ce qui manque.
- L'onglet Historique montre aussi les importations, avec le détail par fichier.

### Modifié
- Au moment de choisir la bibliothèque, le bouton porte le nom du dossier au lieu de son chemin complet.

## Vidéos - 2026-12-29

### À savoir
- Le premier scan lit toutes les vidéos en entier, ce qui peut durer plus d'une demi-heure. Les photos passent d'abord, et le scan peut être arrêté puis repris.
- Les miniatures, les durées et les dates de tournage demandent FFmpeg, à installer à part : placer `ffmpeg` et `ffprobe` dans le dossier `.local/ffmpeg`, puis cliquer sur « Actualiser ». Sans lui, les vidéos s'affichent avec leur nom, à la date du fichier, et se lisent quand même.
- C'est le navigateur qui lit les vidéos. Il ne connaît pas les anciens formats (avi, mpg, wmv) : un message le dit à l'ouverture.
- Une fois les dates de tournage trouvées, des vidéos changent de semaine dans la chronologie.

### Ajouté
- Les vidéos apparaissent dans Chronologie et Dossiers, avec les photos, et se lisent dans la vue plein écran.
- Miniature, durée et date de tournage des vidéos, sans relire celles déjà analysées.
- Les vidéos se déplacent comme les photos, avec le même historique et la même annulation.
- Les vidéos sont inventoriées, `.mpg`, `.mpeg` et `.wmv` compris. Leur nombre est affiché en haut de la page.
- L'onglet Doublons compare aussi les vidéos.
- Une vidéo déplacée ou renommée dans l'explorateur est reconnue.
- La progression du scan indique la quantité de vidéos déjà lue.
- En haut de la page, le nombre de photos et de vidéos est affiché avec le total présent sur le disque. Une info-bulle explique la différence.
- Le résultat du dernier scan distingue les photos et les vidéos ajoutées, modifiées ou déplacées. Il est juste aussi après une reprise.

## Correctif : dossiers en attente de lecture - 2026-12-28

### Corrigé
- L'onglet Dossiers montre tous les dossiers dès la fin de l'inventaire, avec une barre de progression et le nombre de photos déjà lues. Avant, un dossier restait invisible jusqu'à la lecture de ses premières photos.

## Carte hors ligne - 2026-12-28

### À savoir
- Au premier scan après la mise à jour, l'application lit l'en-tête de chaque photo pour y chercher sa position. Les miniatures ne sont pas refaites.

### Ajouté
- Onglet Carte : contours des pays, pastilles avec le nombre de photos, miniature pour une photo seule. La carte fonctionne sans Internet.
- Un clic sur une pastille zoome ; les photos prises au même endroit s'ouvrent à côté de la carte.
- Nombre de photos qui ont une position GPS, en haut de la page et dans le terminal. Celles que l'application ne sait pas afficher (HEIC, ou abîmées) sont comptées à part.

## Rangement - 2026-12-28

### À savoir
- Un déplacement est réel : les fichiers changent de dossier sur le disque, et l'explorateur les montre à leur nouvelle place.
- L'historique est gardé dans le dossier `.photo-journal`, à la racine de la bibliothèque. Le supprimer ne touche pas aux photos, mais plus aucun déplacement ne pourrait être annulé.
- Les fichiers `.xmp` et `.aae` ne suivent pas leur photo. Le résumé le signale avant chaque déplacement.

### Ajouté
- Déplacement de photos depuis l'onglet Dossiers, vers un dossier existant ou nouveau, avec un résumé à confirmer.
- Aucun fichier n'est écrasé : si le nom est pris, la photo ne bouge pas et un autre nom est proposé.
- Onglet Historique : tous les déplacements, avec le détail par photo, même après un redémarrage.
- Annulation de n'importe quel déplacement, depuis l'historique ou juste après l'avoir fait.
- Reprise après une coupure : au démarrage, l'application regarde où sont vraiment les photos et corrige son historique.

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
