# Feuille de route

Le projet avance par fonctionnalités, désignées par leur nom. Chacune a sa branche et doit pouvoir servir sans les autres. L'ordre peut changer.

Une fonctionnalité est terminée quand ses critères sont vérifiés par moi, que les tests passent sur Windows et Linux et que le `CHANGELOG.md` est à jour. Elle est alors fusionnée dans `main`, avec une étiquette Git `fini-<nom>`.

| Fonctionnalité | État |
|---|---|
| [Bibliothèque](#bibliothèque) | Terminée le 27 décembre 2026 (étiquette `v0.1.0`) |
| [Doublons](#doublons) | Terminée le 27 décembre 2026 |
| [Rangement](#rangement) | Terminée le 28 décembre 2026 |
| [Carte hors ligne](#carte-hors-ligne) | Terminée le 28 décembre 2026 |
| [Vidéos](#vidéos) | Terminée le 29 décembre 2026 : [plan](plan-videos.md) |
| [Importation](#importation) | Terminée le 29 décembre 2026 : [plan](plan-importation.md) |
| [Refonte de l'interface](#refonte-de-linterface) | Terminée le 29 décembre 2026 |
| [Sélection dans la Chronologie](#sélection-dans-la-chronologie) | Terminée le 29 décembre 2026 |
| [Déplacement en plein écran](#déplacement-en-plein-écran) | Terminée le 29 décembre 2026 |
| [Importation depuis le téléphone](#importation-depuis-le-téléphone) | Terminée le 29 décembre 2026 |
| [Visages](#visages) | Terminée le 30 décembre 2026 : [plan](plan-visages.md) |
| [Réseau et Raspberry Pi](#réseau-et-raspberry-pi) | À faire |

Ce qui est remis à plus tard, hors de ces fonctionnalités, est dans [À régler plus tard](#à-régler-plus-tard).

**Aucune suppression.** L'application ne propose ni suppression ni corbeille, pour qu'une erreur ne puisse pas faire perdre de photos. Le plan d'une corbeille, étudié puis écarté, reste dans l'historique Git (`git show fini-doublons~1:docs/plan-0.2.md`).

## Bibliothèque
Scan, index, miniatures, galerie. Le détail des étapes est dans [architecture.md](architecture.md#steps-for-the-library). La lecture des photos HEIC reste à faire : la vraie collection en contient environ 930.
- [x] Je choisis un dossier et je vois la progression du scan.
- [x] J'interromps le scan et il reprend sans tout recommencer.
- [x] L'onglet Chronologie affiche les miniatures triées par date, semaine par semaine.
- [x] Un clic sur une photo l'affiche presque en plein écran.
- [x] L'onglet Dossiers reprend l'arborescence de l'explorateur.
- [x] Une photo déplacée ou renommée dans l'explorateur est retrouvée à sa nouvelle place après relancement.
- [x] Les fichiers illisibles sont listés.
- [x] Après un scan, mes fichiers sont inchangés (contenu, noms, dates).

## Doublons
Affichage seul.
- [x] Les photos identiques sont groupées, même avec des noms différents.
- [x] Je vois le chemin, la date et la taille de chaque exemplaire.
- [x] Aucun fichier n'est déplacé ni supprimé.

## Rangement
- [x] Je déplace des photos vers un autre dossier, et elles le sont vraiment sur le disque.
- [x] Aucun fichier existant n'est écrasé.
- [x] Un historique montre les derniers changements, même après un redémarrage.
- [x] Je peux annuler un déplacement.

## Carte hors ligne
- [x] Je vois combien de photos ont une position.
- [x] Un clic sur une pastille mène aux photos.
- [x] Les photos géolocalisées apparaissent au bon endroit.
- [x] La carte fonctionne sans connexion Internet.

## Vidéos
- [x] Les vidéos apparaissent dans la galerie et peuvent se lire.
- [x] Les vidéos identiques sont détectées (s'appuie sur Doublons).

## Importation
Depuis des dossiers ordinaires : disque dur, clé USB, carte SD (s'appuie sur Vidéos).
- [x] Je choisis un ou plusieurs dossiers sources.
- [x] Je vois combien de photos et de vidéos sont nouvelles avant de confirmer.
- [x] Seuls les fichiers absents de la bibliothèque sont copiés, en un seul exemplaire, dans un dossier « Import date heure ».
- [x] Les sources restent inchangées et aucun fichier n'est écrasé.

## Refonte de l'interface
Même application, plus agréable à regarder et plus pratique.
- [x] Les photos sont affichées entières, dans la taille que je choisis.
- [x] Je vais à une année ou un mois en un clic.
- [x] Depuis une photo, je vois ses informations et j'ouvre son dossier, la carte ou ses doublons.
- [x] Je vois où sont les exemplaires d'un doublon sans rien ouvrir.
- [x] Toutes les fonctions d'avant sont encore là.

Laissés de côté, à discuter : tri dans Dossiers, thème clair.

## Sélection dans la Chronologie
S'appuie sur Rangement et sur la refonte de l'interface.
- [x] Je sélectionne des photos et des vidéos de plusieurs semaines, ou une semaine entière.
- [x] Avant de déplacer, je vois de quels dossiers partent les fichiers, et combien.
- [x] Je peux annuler, et chaque fichier revient dans son dossier d'origine.

## Déplacement en plein écran
S'appuie sur Rangement et sur la refonte de l'interface.
- [x] Je déplace la photo ou la vidéo affichée, avec la même confirmation que d'habitude.
- [x] Dans un dossier, la suivante s'affiche et je peux continuer à trier.
- [x] Je peux annuler sans quitter le plein écran.

## Importation depuis le téléphone
Téléphone Android (Samsung) branché en USB au PC, plus tard l'option devra fonctionner meme est sur le Raspberry Pi (s'appuie sur Importation).
Lecture directe à essayer le moment venu. Solution de repli : copier le téléphone sur le PC, puis importer ce dossier.
- [x] Je choisis mon téléphone branché et seuls les fichiers nouveaux sont copiés.
- [x] Je peux importer plusieurs téléphones le même jour. Pas encore essayé avec un deuxième téléphone ; les tests vérifient que deux importations de dossiers ne se mélangent pas.

## Options de triage
Des fonctionnalités indépendantes, calculées en local. Le triage ne supprime ni ne modifie aucun fichier. Les albums sont les dossiers Windows (onglet Dossiers) : l'application n'en crée pas d'autres.
Trier par taille de fichier

### Photos ressemblantes
Rafales et prises presque identiques, que Doublons ne voit pas.
- [ ] Les photos qui se ressemblent sont présentées en groupes.
- [ ] Je règle le degré de ressemblance.

### Visages
- [x] Les photos d'une même personne sont regroupées.
- [x] Je donne un nom à un groupe et je corrige les erreurs.

### Recherche par contenu
- [ ] Je cherche en français (« arbre », « soirée ») et je vois les photos correspondantes.

### Favoris (envisagés)
- [ ] Je marque une photo comme favorite et je retrouve mes favoris.

## Réseau et Raspberry Pi
- [ ] Le serveur tourne sur le Raspberry Pi.
- [ ] L'accès depuis mon ordinateur demande un mot de passe.
- [ ] La bibliothèque déplacée de Windows vers le Pi est reconnue.

Pour le moment, les fonctionnalités sont conçues et essayées sur PC, sans prendre particulièrement en compte le Raspberry Pi. Ce qu'il faudra revoir pour les vidéos est dans [leur plan](plan-videos.md#à-revoir-pour-le-raspberry-pi).

## À régler plus tard
Liste des points mis de côté, à compléter au fil du travail. Rien n'est commencé, et chaque point sera discuté avant.

### Vidéos
- [ ] **FFmpeg** : le télécharger et le livrer avec l'application, dans son dossier `ffmpeg`. En attendant, les vidéos se lisent, mais sans miniature, sans durée et à la date du fichier. Le scan suivant les complétera sans les relire en entier.
- [ ] **Anciens formats** (avi, mpg, wmv, mov MJPEG, H.263 ; 430 vidéos) : le navigateur ne les lit pas. Conversion temporaire, sans toucher aux originaux : à décider.
- [ ] **HEVC** (710 vidéos) : une vidéo d'essai se lit dans Edge sur le PC. À vérifier avec de vraies vidéos.
- [ ] **Structure inhabituelle ou abîmée** (17 vidéos) : à regarder au cas par cas.
- [ ] **Carte** : y ajouter les vidéos qui ont une position, environ 950.
- [ ] **Heure de tournage** : souvent notée en UTC, elle peut être décalée pour une vidéo tournée à l'étranger.

### Photos
- [ ] **HEIC** (environ 930 photos) : les afficher.
- [ ] **Autres formats** (22 GIF, 3 DNG, 2 WebP, 1 BMP) : l'application les ignore. Les prendre en compte, ou non.
- [ ] **« Miniature absente » passagère** : vue une fois dans la Chronologie pendant un essai d'importation, alors que les miniatures existaient. Pas reproduite, cause inconnue.
- [ ] **Miniatures effacées** : un scan ne les refait pas si l'index existe encore.

### Bibliothèque
- [ ] **Fichiers introuvables** : 164 restent comptés, dont 163 images de l'ancien dossier `Films`. Pouvoir les oublier, sans toucher au disque.
- [ ] **Dossier `D:\Films`** : hors de la bibliothèque, donc ignoré. À exclure si la bibliothèque devient tout le disque.

### Raspberry Pi
- [ ] Revoir les choix faits pour le PC : [liste pour les vidéos](plan-videos.md#à-revoir-pour-le-raspberry-pi), et affichage de la carte.
