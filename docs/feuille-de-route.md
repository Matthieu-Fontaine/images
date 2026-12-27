# Feuille de route

Une version est terminée quand ses critères sont vérifiés par moi, que les tests passent sur Windows et Linux, que le `CHANGELOG.md` est à jour et que l'étiquette Git est posée.

**Version en cours : 0.1, en développement.** Plan et avancement dans [architecture.md](architecture.md).

## 0.1 : bibliothèque
Scan, index, miniatures, galerie.
- [ ] Je choisis un dossier et je vois la progression du scan.
- [ ] J'interromps le scan et il reprend sans tout recommencer.
- [ ] La galerie affiche les miniatures triées par date.
- [ ] Les fichiers illisibles sont listés.
- [ ] Après un scan, mes fichiers sont inchangés (contenu, noms, dates).

## 0.2 : doublons et corbeille
- [ ] Les photos identiques sont groupées, même avec des noms différents.
- [ ] Je choisis l'exemplaire à garder et je confirme.
- [ ] Il est impossible de supprimer tous les exemplaires d'un groupe.
- [ ] Je peux restaurer depuis la corbeille sans rien écraser.
- [ ] Après 15 jours, l'application me demande avant de supprimer.

## 0.3 : carte hors ligne
- [ ] Les photos géolocalisées apparaissent au bon endroit.
- [ ] La carte fonctionne sans connexion Internet.

## 0.4 : vidéos
- [ ] Les vidéos apparaissent dans la galerie et se lisent.
- [ ] Les vidéos identiques sont détectées.

## 0.5 : réseau et Raspberry Pi
- [ ] Le serveur tourne sur le Raspberry Pi.
- [ ] L'accès depuis mon ordinateur demande un mot de passe.
- [ ] La bibliothèque déplacée de Windows vers le Pi est reconnue.

## Ensuite
Visages, recherche par contenu, score de ressemblance.
