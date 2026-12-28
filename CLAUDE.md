# Gestionnaire local de photos et de vidéos

Outil personnel pour gérer environ 1 To de photos et de vidéos précieuses. Backend Rust, interface web. Windows aujourd'hui, Linux (Raspberry Pi 4, 8 Go) à terme.

Avant de travailler, lire `docs/cahier-des-charges.md` (le besoin) et `docs/feuille-de-route.md` (la fonctionnalité en cours).

## Méthode de travail
- Toujours réfléchir avant d'agir : présenter le plan et les choix (avec les options écartées), puis attendre mon accord.
- Une fonctionnalité à la fois, désignée par son nom et non par un numéro, aussi indépendante des autres que possible. Ne pas commencer la suivante sans ma validation.
- Petits changements, relisibles en une fois.
- Après chaque étape : dire quoi lire en priorité, comment vérifier, et montrer le résultat réel des tests.
- Discuter en français. Je suis technique mais débutant en Rust : expliquer les notions nouvelles.
- Signaler la bonne pratique Claude Code quand elle est utile.

## Sécurité des fichiers (non négociable, prime sur tout le reste)
**L'application ne propose aucune suppression, ni corbeille.** Les règles 3, 4 et 6 ne serviraient que si je changeais d'avis.

1. Aucun fichier supprimé, déplacé ou modifié sans une action explicite de l'utilisateur.
2. Les originaux ne sont jamais ouverts en écriture.
3. « Supprimer » = déplacer vers une corbeille sur le même disque, restaurable.
4. Après 15 jours, demander avant la suppression définitive. Sans réponse, ne rien faire.
5. Ne jamais écraser un fichier existant.
6. Avant de mettre un doublon à la corbeille, revérifier son contenu et garder au moins un exemplaire.
7. Journaliser chaque opération ; une interruption ne doit rien perdre.
8. Un disque absent n'est pas une suppression.
9. Ne jamais toucher aux fichiers qui ne sont ni photos ni vidéos.
10. Les tests n'utilisent que des fichiers temporaires, jamais la collection réelle.

## Contraintes
- Aucun accès à Internet à l'exécution (ni CDN, ni police distante, ni télémétrie).
- Interface en français ; code, commentaires et documentation technique en anglais.
- Chaque fonctionnalité compile et passe les tests sur Windows et Linux.

## Code
- Modules aux responsabilités claires ; la logique métier ne dépend ni du serveur web, ni de la base, ni du système.
- Rust simple et idiomatique, noms explicites, commentaires qui expliquent le pourquoi.
- Pas de `unwrap()` hors des tests. `cargo fmt` et `cargo clippy` sans avertissement.
- Chemins stockés relativement à la racine de la bibliothèque.
- Peu de dépendances, chacune justifiée.

## Git
- Messages de commit en français et parlants (« ajout du système de reconnaissance faciale »).
- Une branche par fonctionnalité, fusionnée dans `main` après ma validation, avec une étiquette `fini-<nom>`.
- Problème sans rapport avec la fonctionnalité en cours : suivre la procédure `/correctif` (`.claude/skills/correctif/SKILL.md`).
- Un commit par changement cohérent, `CHANGELOG.md` en français, par fonctionnalité.
