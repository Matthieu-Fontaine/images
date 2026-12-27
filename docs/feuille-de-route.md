# Feuille de route

Le projet avance par fonctionnalités, désignées par leur nom. Chacune a sa branche et doit pouvoir servir sans les autres. L'ordre peut changer.

Une fonctionnalité est terminée quand ses critères sont vérifiés par moi, que les tests passent sur Windows et Linux et que le `CHANGELOG.md` est à jour. Elle est alors fusionnée dans `main`, avec une étiquette Git `fini-<nom>`.

| Fonctionnalité | État |
|---|---|
| [Bibliothèque](#bibliothèque) | Terminée le 27 décembre 2026 (étiquette `v0.1.0`) |
| [Doublons](#doublons) | Terminée le 27 décembre 2026 |
| [Rangement](#rangement) | En cours : [plan et étapes](plan-rangement.md) |
| [Carte hors ligne](#carte-hors-ligne) | À faire |
| [Vidéos](#vidéos) | À faire |
| [Réseau et Raspberry Pi](#réseau-et-raspberry-pi) | À faire |

**Aucune suppression.** L'application ne propose ni suppression ni corbeille, pour qu'une erreur ne puisse pas faire perdre de photos. Le plan d'une corbeille, étudié puis écarté, reste dans l'historique Git (`git show fini-doublons~1:docs/plan-0.2.md`).

## Bibliothèque
Scan, index, miniatures, galerie. Le détail des étapes est dans [architecture.md](architecture.md#steps-for-the-library). La lecture des photos HEIC attend de vraies photos pour l'essayer.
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
- [ ] Je déplace des photos vers un autre dossier, et elles le sont vraiment sur le disque.
- [ ] Aucun fichier existant n'est écrasé.
- [ ] Un historique montre les derniers changements, même après un redémarrage.
- [ ] Je peux annuler un déplacement.

## Carte hors ligne
- [ ] Les photos géolocalisées apparaissent au bon endroit.
- [ ] La carte fonctionne sans connexion Internet.

## Vidéos
- [ ] Les vidéos apparaissent dans la galerie et se lisent.
- [ ] Les vidéos identiques sont détectées (s'appuie sur Doublons).

## Réseau et Raspberry Pi
- [ ] Le serveur tourne sur le Raspberry Pi.
- [ ] L'accès depuis mon ordinateur demande un mot de passe.
- [ ] La bibliothèque déplacée de Windows vers le Pi est reconnue.

## Ensuite
Visages, recherche par contenu, score de ressemblance.
