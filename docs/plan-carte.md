# Plan de la carte hors ligne

Écrit le 28 décembre 2026, pour pouvoir reprendre dans une autre conversation. Branche : `carte`.

## Décisions prises
| Sujet | Choix | Écarté |
|---|---|---|
| Fond de carte | Contours des pays de [Natural Earth](https://www.naturalearthdata.com/about/terms-of-use/), du domaine public, en précision fine (1:10 M) | Protomaps : rues et villes, mais 2,5 Go pour la France, et une mention obligatoire. Reste possible plus tard |
| Détails | Aucun : ni ville, ni route, ni nom | |
| Installation | La carte est intégrée à l'application. Pas de script, pas de téléchargement | PMTiles, polices et icônes à installer |
| Recherche des positions | Pendant le scan, juste après l'inventaire, en lisant seulement l'en-tête des fichiers | Remettre les photos « en attente » : tout serait relu et les miniatures refaites |
| Positions | Dans l'index | À l'ouverture de la carte : lent, et le disque doit être branché |
| HEIC | Comptées à part, puisqu'elles ne s'affichent pas encore | Les ignorer : la vraie collection en contient environ 930 |
| Comptage | Dans l'interface | Une commande `photo-app positions` : une option de plus à connaître |
| Vie privée | L'application n'affiche que des nombres à l'étape 1. Aucune vraie position dans le dépôt, les tests ou les captures | |

## Étapes
1. **Compter les positions** : les lire, les garder dans l'index, afficher « N photos ont une position ». *Faite.*
2. **Onglet « Carte »** : fond sombre, contours des pays, zoom, pastilles avec leur nombre, miniature pour une photo isolée. *Faite, à valider.*
3. **Clic sur les pastilles**, essai complet, documentation. *Faite, à valider.*

## Choix faits aux étapes 2 et 3
- **Affichage** : MapLibre 6 (zoom et regroupement déjà faits). Il est libre (BSD-3) ; sa licence est dans `/licences.md`.
- **Clics** : une pastille zoome ; des photos prises au même endroit s'ouvrent en galerie à côté de la carte.
- **Photos sans position** : on affiche leur nombre, sans placement à la main.

## À savoir
- Fichier : `geojson/ne_10m_admin_0_countries.geojson` du dépôt [natural-earth-vector](https://github.com/nvkelso/natural-earth-vector). Il compte 258 pays et territoires et 548 000 points. Réduit aux contours et arrondi à 3 décimales (environ 100 m), il pèse 8,9 Mo, ou 2,6 Mo compressé.
- Une variante suit le point de vue français sur les frontières contestées : `ne_10m_admin_0_countries_fra`. Exemple : la Crimée est rattachée à la Russie dans la version standard, à l'Ukraine dans cette variante. Changer de version ne demande que de relancer `scripts/build-countries.mjs`.
- Reste à mesurer sur le Raspberry Pi : la fluidité, et le temps d'envoi du fond de carte.
