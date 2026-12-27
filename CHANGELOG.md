# Journal des modifications

## [Non publié]

### Ajouté
- Squelette du projet : logique métier et application en Rust, interface en Svelte.
- Serveur local, accessible uniquement depuis cette machine, qui affiche une page d'accueil vide.
- Lecture de chaque photo JPEG ou PNG, une seule fois : empreinte du contenu, date de prise de vue et miniature.
- Inventaire d'un dossier (`photo-app scan <dossier>`) : photos nouvelles, modifiées, inchangées ou disparues.
- Index SQLite conservé si le disque est absent ou l'inventaire interrompu.
- Règle de vérification qui refuse les fonctions capables de modifier ou de supprimer des fichiers.
