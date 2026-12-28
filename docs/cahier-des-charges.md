# Cahier des charges

Les règles permanentes (sécurité, langues, code, Git) sont dans [CLAUDE.md](../CLAUDE.md).

## Contexte
- Collection personnelle de photos, vidéos et films, environ 1 To, aujourd'hui sur un disque interne.
- Le dossier contient aussi des fichiers égarés (PDF, DOCX, etc.) : ils restent à leur place.

## Pourquoi mon propre outil
Les performances d'Immich ne me semblent pas satisfaisantes et je veux un outil plus proche de mes besoins. Objectifs, à égalité :
- un logiciel qui a une vraie valeur pour moi ;
- maîtriser et comprendre son code ;
- apprendre à bien travailler avec Claude Code.

## Cible
- Windows 11 pour le développement et les premiers usages.
- À terme : serveur sur un Raspberry Pi 4 (8 Go, ARM64), consulté depuis le navigateur de mon ordinateur.
- Le Raspberry Pi héberge l'application et les données (photos, vidéos, index). Toutes les actions passent par l'interface web.
- Décision du 28 décembre 2026 : pour le moment, les choix sont faits pour le PC. Le Raspberry Pi n'est pas particulièrement pris en compte, et sera étudié avec la fonctionnalité « Réseau et Raspberry Pi ».

## Fonctionnalités

### Bibliothèque
- Choisir un dossier à analyser, sous-dossiers compris.
- Scan avec progression, interruptible et repris, sans retraiter les fichiers inchangés.
- Galerie avec miniatures, en deux onglets :
  - « Chronologie » : par date de prise de vue, semaine par semaine ;
  - « Dossiers » : même arborescence que l'explorateur de fichiers, limitée aux dossiers qui contiennent des photos.
- Clic sur une photo : affichage presque en plein écran, avec passage à la photo précédente ou suivante.
- Scan automatique à l'ouverture de l'application, et bouton « Actualiser ».
- Une photo déplacée ou renommée dans l'explorateur est reconnue à sa nouvelle place.
- Les fichiers illisibles sont signalés sans arrêter le scan.

### Doublons
- Uniquement les fichiers strictement identiques (contenu binaire, quel que soit le nom).
- Présentation par groupes : aperçu, chemin, taille et date de chaque exemplaire.
- Affichage seul : l'application ne propose aucune suppression, pour qu'une erreur ne puisse pas faire perdre de photos.

### Rangement
- Déplacer des photos d'un dossier à un autre depuis l'application : elles sont réellement déplacées sur le disque.
- Uniquement sur action de l'utilisateur, avec confirmation, sans jamais écraser un fichier existant.
- Chaque déplacement est journalisé. Un historique montre les derniers changements et permet de revenir en arrière, même après un redémarrage.

### Importation
- Choisir un ou plusieurs dossiers sources et copier seulement ce qui n'est pas déjà dans la bibliothèque, d'après le contenu des fichiers.
- Les nouveaux fichiers vont dans un dossier « Import date heure », pour pouvoir importer plusieurs téléphones le même jour.
- Les sources ne sont jamais modifiées.
- D'abord depuis des disques et des dossiers, puis, juste après, depuis un téléphone Android (Samsung) branché au PC, même quand l'application est sur le Raspberry Pi.

### Carte
- Onglet « Carte » avec les photos qui ont des coordonnées GPS.
- Carte du monde sombre et hors ligne, pastilles de regroupement avec leur nombre, miniature pour une photo isolée, zoom, clic pour voir les photos (inspiration : Immich).
- Contours des pays seulement, sans autre détail. Fond de carte du domaine public (Natural Earth), intégré à l'application.

### Accès
- Par défaut, uniquement depuis la machine locale.
- L'accès depuis le réseau local s'active volontairement et exige un mot de passe.

### Plus tard (prévoir dans l'architecture, sans développer)
- Reconnaissance et tri par visage.
- Recherche en français par contenu (« arbre », « soirée »).
- Score de ressemblance entre photos.
- Favoris, éventuellement. Les albums sont les dossiers Windows : pas d'albums propres à l'application.
- Autre fond de carte possible, plus détaillé (villes, routes), à installer en local.
- IA locale, exécutable sur un PC plus puissant que le Raspberry Pi, qui ne fait que servir les résultats.

### Hors périmètre
- Reconnaître une même vidéo encodée dans des résolutions différentes.

## Performances
Objectifs proposés pour 100 000 fichiers, à confirmer, puis à mesurer quand je le demande. Ils ne passent jamais avant la sécurité des fichiers.
- Galerie affichée en moins d'une seconde une fois l'index construit, défilement sans à-coups.
- Nouveau scan sans changement en moins de 2 minutes sur le PC.
- Serveur au repos sous 300 Mo de RAM.
- Interface utilisable pendant un scan.

Un jeu de test généré automatiquement permet de rejouer ces mesures.

## Choix techniques proposés, à confirmer
Axum (serveur), SQLite (index), BLAKE3 (empreintes), Svelte avec TypeScript (interface), MapLibre GL avec les contours de Natural Earth (carte). À vérifier : lecture du format HEIC et compilation pour ARM64.
