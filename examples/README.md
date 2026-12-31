# Exemples

Un exemple exécutable par chantier : chaque chantier livre le sien. Cinq existent :
`p0-profilage` (`cargo run -p p0-profilage -- --help` liste ses options ; comment le voir
dans Tracy, pas à pas : `docs/help/en/tools/profiling.md`), `p1-settings-host`, un hôte sans
fenêtre qui sert les réglages d'un projet par MCP sur son entrée et sa sortie standard (son
mode d'emploi : `docs/help/en/commands-and-automation/settings-host.md`), `p1-simulation`, une simulation sans fenêtre
menée par la façade et pilotée par commandes, `p2-image-d-essai`, qui écrit la mire
du moteur dans un fichier PNG sans fenêtre, sur le backend de référence ou sous Metal
(`--backend metal`), et qui, sous Metal, la montre dans une fenêtre sur demande (`--window <ms>`)
(son mode d'emploi : `docs/help/en/gpu-and-display/gpu-readback.md`, et `docs/help/en/gpu-and-display/gpu-surfaces.md` pour la
fenêtre), et `p2-fenetre`, le premier résultat visible : une fenêtre du moteur qui montre la
mire par le chemin `copy`, pilotée par commandes, lançable sans fenêtre (son mode d'emploi :
`docs/help/en/gpu-and-display/present.md`, « The first window example »).

## Règles

- Un exemple se lance depuis le terminal et se pilote par commandes (règle n°3).
- Quand c'est possible, il tourne aussi sans fenêtre.
- Il est court : il montre ce que le chantier apporte, pas tout ce que le moteur sait
  faire.
- Il est compilé et lancé par la CI dès qu'il existe.

## Exemples prévus

| Exemple | Chantier | Montre |
|---------|:---:|--------|
| `p0-profilage` | P0 | des zones et un marqueur de frame visibles dans Tracy |
| `p1-settings-host` | P1 | les réglages d'un projet listés, décrits, lus et écrits par MCP, sans fenêtre |
| `p1-simulation` | P1 | une simulation ECS sans fenêtre, chargée depuis un document de scène, pilotée par commandes |
| `p2-image-d-essai` | P2 | la mire du moteur écrite dans un fichier PNG sans fenêtre, sur le backend de référence ou sous Metal (`--backend metal`), par la commande `gpu.texture.export` ; sous Metal, montrée dans une fenêtre sur demande (`--window <ms>`) |
| `p2-fenetre` | P2 | une fenêtre qui montre la mire (fait) ; puis un rendu bindless minimal, une caméra à late latching |
| `p3-premiere-scene` | P3 | la première scène en 3D : un sol, vingt et une formes de base de couleurs différentes, une caméra qui tourne quand on le demande (`first_scene.turn_s`), dans une fenêtre ; l'image s'écrit dans un fichier PNG par `first_scene.capture`, avec ou sans fenêtre (`--set module.window.initial_state=off`) |
| `p3-scene` | P3 | une scène dense rendue par le GPU |
| `p3b-editeur` | P3b | ouvrir une scène, la modifier, annuler, enregistrer, avec et sans fenêtre |
| `p3c-image` | P3c | un soleil mobile, un ciel, des ombres, des surfaces transparentes |
| `p4-assets` | P4 | importer, cuire, charger et recharger à chaud un asset |
| `p5-physique` | P5 | un empilement et des requêtes de scène |
| `p6-monde` | P6 | un monde partitionné traversé par une caméra scriptée |
| `p6b-personnage` | P6b | un personnage animé, des sons spatialisés, un menu et un HUD |
| `p7-jeu` | P7 | un petit jeu en Rust modifié à chaud ; gabarit de projet de jeu |
| `p8-editeur-sans-fenetre` | P8 | une session d'éditeur complète, Play compris, par commandes |
| `p9-reseau` | P9 | un serveur et deux clients sans fenêtre |
| `p10-rendu-avance` | P10 | chaque système de rendu avancé activé par commande |
