# Plan des visages

Écrit le 29 décembre 2026. Choix confirmés le 30 décembre 2026, après l'essai.

> **Raspberry Pi non pris en compte.** Les durées ci-dessous sont celles du PC.

## But
Regrouper les photos d'une même personne, donner un nom à chaque groupe et corriger les erreurs. Tout est calculé en local. Aucune photo n'est modifiée ni déplacée.

## Fonctionnement
1. Un bouton de l'onglet Visages lance l'analyse, qui ne fait que lire les photos. Elle peut être arrêtée et reprise.
2. Un premier modèle trouve les visages. Un second calcule l'empreinte de chacun : une liste de nombres, proche pour deux photos d'une même personne.
3. Les visages proches forment des groupes, que l'utilisateur nomme et corrige. Un nouveau calcul ne défait jamais ses corrections.

## Choix
| Sujet | Choix | Écarté |
|---|---|---|
| Trouver les visages | YuNet, version de mai 2026 (0,2 Mo, MIT) | Version de 2023 : limitée à 640 pixels, elle manque les petits visages ; SCRFD : non commercial |
| Reconnaître | AuraFace (Apache 2.0), en réglage prudent (seuil 0,32) | SFace : plus rapide, mais origine de ses photos d'entraînement non précisée ; modèles d'InsightFace : non commerciaux |
| Moteur de calcul | `rten` 0.24, entièrement en Rust | `ort` : bibliothèque C++ ; `rten` 0.28 : mêmes résultats, mais demande une version plus récente de Rust |
| Modèles | Dans `.local/models`, avec contrôle de leur empreinte | Dans Git : dépôt alourdi pour toujours |
| Image analysée | L'original, réduit à 1 280 pixels pour trouver les visages | La miniature : 480 pixels, trop peu pour un groupe |
| Lancement | À part du scan | Dans le scan : bien plus long |
| Visages, noms et corrections | Un seul fichier pour tous les dossiers, `.local/visages/faces.sqlite` : une photo analysée ou un nom donné dans un dossier est connu dans celui qui le contient | `.photo-journal` de chaque dossier, premier choix : tout était à refaire en passant d'un dossier à l'autre |
| Lien avec la photo | Son contenu, pas son chemin : un déplacement ne perd rien | Son chemin |

**Licence d'AuraFace, vérifiée** : Apache 2.0 autorise l'usage personnel et commercial, la modification et la redistribution, à condition de joindre la licence. Le fichier n'est pas celui d'InsightFace, qui porte le même nom : empreinte et taille différentes.

Les modèles doivent être utilisables à titre personnel et commercial. Les photos d'entraînement de ces modèles ne sont pas publiques : leurs auteurs disent « jeu de données commercial » pour AuraFace, et ne précisent rien sur la fiche de SFace.

Le moteur, l'installation des modèles et l'analyse en arrière-plan sont écrits à part des visages, pour servir aussi à la recherche par contenu. Celle-ci aura son propre modèle.

## Essai du 29 décembre 2026
Programme jetable, en lecture seule, sur 85 photos réelles. Les 92 fichiers du dossier sont inchangés (contenu, taille, date).

| Taille de l'image | Visages trouvés | Durée par photo |
|---|---|---|
| 640 | 96 | 46 ms |
| 1 280 | 129 | 107 ms |
| 1 920 | 133 | 197 ms |

S'y ajoutent 78 ms par photo pour lire et décoder.

Deux visages d'une même photo sont presque toujours deux personnes : les réunir est donc un signe d'erreur. Sur 128 visages d'au moins 40 pixels :

| Modèle | Seuil | Groupes | Visages seuls | Réunis dans une même photo | Durée par visage |
|---|---|---|---|---|---|
| AuraFace | 0,32 (prudent) | 23 | 57 | 1 | 75 ms |
| AuraFace | 0,25 (large) | 32 | 30 | 7 | 75 ms |
| SFace | 0,45 (prudent) | 26 | 54 | 2 | 10 ms |
| SFace | 0,363 (large) | 33 | 31 | 4 | 10 ms |

Ces chiffres ne départagent pas les modèles : l'échantillon est petit, et ils ne disent pas si un groupe est juste. C'est à l'utilisateur d'en juger : AuraFace prudent retenu.

## Étapes
- [x] 1. **Essai** : modèles, moteur, durée.
- [x] 2. **Analyse** : visages, empreintes, enregistrement, arrêt et reprise.
- [x] 3. **Regroupement** : seuil 0,32, jamais deux visages d'une même photo. Les nouveaux visages rejoignent les groupes existants.
- [x] 4. **Interface** : groupes, noms, photos d'une personne. Donner un nom déjà pris propose de réunir les deux groupes ; deux groupes nommés ne sont jamais réunis automatiquement.
- [x] 5. **Corrections** : retirer des photos d'un groupe ou les donner à quelqu'un d'autre. Toutes les corrections, noms et réunions compris, s'annulent de la dernière à la première, même après un redémarrage.
- [x] 6. **Plein écran** : personnes présentes sur la photo, dans le panneau d'informations. En survoler une l'encadre, un clic ouvre ses photos.

## Limites
- **Enfants** : une même personne à des âges éloignés formera sans doute plusieurs groupes, à fusionner. Pas mesuré.
- **Miroirs et montages** : une personne présente deux fois sur une photo est à réunir à la main.
- **Annulation** : dans l'ordre seulement, et sans « rétablir ».
- **Photo supprimée** : elle disparaît de l'onglet après un scan, mais ses visages restent dans le fichier. L'application ne peut pas distinguer une photo supprimée d'un disque débranché ou d'une photo rangée dans un autre dossier.
- **Vidéos et photos HEIC** : non analysées.
- **Photo modifiée** : son contenu change, elle est analysée comme une nouvelle photo.
- **Sauvegarde** : `%LOCALAPPDATA%\photo-app\visages` (`.local/visages` avec `cargo run`) contient les noms, que rien ne peut recréer. À inclure dans les sauvegardes, et à copier pour changer d'ordinateur.
