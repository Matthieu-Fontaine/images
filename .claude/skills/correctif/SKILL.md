---
name: correctif
description: Corriger un problème signalé pendant un autre travail, sur une branche partie de main, puis reporter la correction dans main et dans la branche en cours. À utiliser quand l'utilisateur demande un correctif qui ne concerne pas la fonctionnalité en cours.
---

# Correctif pendant un autre travail

Problème signalé : $ARGUMENTS

Le but : corriger sans mélanger le correctif avec le travail en cours, ni déranger celui-ci.

## 1. Comprendre avant d'agir
- Noter la branche en cours, puis lancer `git status` et `git worktree list` : une autre session travaille peut-être dans le dépôt.
- Vérifier que le problème existe sur `main`. S'il n'existe que dans la fonctionnalité en cours, cette procédure ne s'applique pas : le corriger sur sa branche.
- Présenter la cause, le plan et les choix, puis **attendre l'accord**.

## 2. Corriger à part
- Ne pas changer de branche dans le dossier principal. Créer une copie de travail :
  `git worktree add .local/tmp/correctif-<nom> -b correctif-<nom> main`
- Y faire la correction, avec un test qui la couvre si c'est possible, et une ligne dans le `CHANGELOG.md`.
- Construire et vérifier : interface (`web/`), puis `cargo fmt`, `cargo clippy` et `cargo test`.
- Commiter sur `correctif-<nom>`.

## 3. Faire valider
- Dire quoi lire, comment vérifier, et montrer le résultat réel des tests.
- **Attendre la validation** avant toute fusion.

## 4. Fusionner dans `main`
- Dans la copie de travail : `git switch main`, puis `git merge --no-ff correctif-<nom>` avec un message « fusion du correctif … ».
- Pas d'étiquette `fini-` : elle est réservée aux fonctionnalités.

## 5. Reporter dans la branche en cours
- Seulement quand personne n'est en train d'y travailler. En cas de doute, demander.
- Dans le dossier principal : `git merge main`. Pas de `rebase`.
- Si des modifications non commitées gênent la fusion, ne pas les écarter ni les mettre de côté (`stash`) sans accord. Proposer de terminer et commiter l'étape en cours, puis de fusionner.
- En cas de conflit, le résoudre, puis montrer ce qui a été retenu.
- Relancer les tests sur la branche en cours.

## 6. Ranger et rendre compte
- `git worktree remove .local/tmp/correctif-<nom>`, une fois le correctif fusionné.
- Dire ce qui est dans `main`, ce qui est dans la branche en cours, et ce qui reste à faire.
- Ne rien envoyer vers GitHub sans demande.
