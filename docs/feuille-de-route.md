# Feuille de route

Une version est terminée quand ses critères sont vérifiés par moi, que les tests passent sur Windows et Linux, que le `CHANGELOG.md` est à jour et que l'étiquette Git est posée.

**Dernière version terminée : 0.1, le 27 décembre 2026.** La 0.2 est en pause après sa première étape, le rangement passant en priorité ; son plan, validé le 27 décembre 2026, et l'avancement des étapes sont dans [plan-0.2.md](plan-0.2.md). La lecture des photos HEIC est en attente de vraies photos pour l'essayer. Le détail des étapes de la 0.1 est dans [architecture.md](architecture.md#steps-for-01).

## 0.1 : bibliothèque
Scan, index, miniatures, galerie.
- [x] Je choisis un dossier et je vois la progression du scan.
- [x] J'interromps le scan et il reprend sans tout recommencer.
- [x] L'onglet Chronologie affiche les miniatures triées par date, semaine par semaine.
- [x] Un clic sur une photo l'affiche presque en plein écran.
- [x] L'onglet Dossiers reprend l'arborescence de l'explorateur.
- [x] Une photo déplacée ou renommée dans l'explorateur est retrouvée à sa nouvelle place après relancement.
- [x] Les fichiers illisibles sont listés.
- [x] Après un scan, mes fichiers sont inchangés (contenu, noms, dates).

## 0.2 : doublons et corbeille
- [ ] Les photos identiques sont groupées, même avec des noms différents.
- [ ] Je choisis l'exemplaire à garder et je confirme.
- [ ] Il est impossible de supprimer tous les exemplaires d'un groupe.
- [ ] Je peux restaurer depuis la corbeille sans rien écraser.
- [ ] Après 15 jours, l'application me demande avant de supprimer.

## 0.3 : rangement
- [ ] Je déplace des photos vers un autre dossier, et elles le sont vraiment sur le disque.
- [ ] Aucun fichier existant n'est écrasé.
- [ ] Je peux annuler un déplacement.

## 0.4 : carte hors ligne
- [ ] Les photos géolocalisées apparaissent au bon endroit.
- [ ] La carte fonctionne sans connexion Internet.

## 0.5 : vidéos
- [ ] Les vidéos apparaissent dans la galerie et se lisent.
- [ ] Les vidéos identiques sont détectées.

## 0.6 : réseau et Raspberry Pi
- [ ] Le serveur tourne sur le Raspberry Pi.
- [ ] L'accès depuis mon ordinateur demande un mot de passe.
- [ ] La bibliothèque déplacée de Windows vers le Pi est reconnue.

## Ensuite
Visages, recherche par contenu, score de ressemblance.
