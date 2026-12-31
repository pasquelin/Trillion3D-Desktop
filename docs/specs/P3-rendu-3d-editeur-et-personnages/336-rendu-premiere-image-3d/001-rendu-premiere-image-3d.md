# 336 — `rendu-L1`

- **Famille** : P3
- **État** : FAIT (fusionné le 2026-12-23)
- **Ce que c'est** : ce design

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/012-chemin-de-la-premiere-image.md`

- **Ordre** : 6
- **Lot** : **`rendu-L1`**
- **Design** : ce design
- **Ce qu'il apporte à l'image** : **la première image 3D**
- **Attend** : tout ce qui précède, **sauf `noyaux-L1`** ; **avec `porte-chargement-modules`**
- **Sans le mainteneur ?** : oui (par ses dépendances)

## Ce que le lot attend, vérifié le 2026-12-21

Le contenu, les fichiers et le critère de fin sont dans la spec du rendu : [partie 011](../014-rendu-de-la-scene/011-decoupage-en-lots.md),
ligne `rendu-L1`, et [R2.11 à R2.20](../014-rendu-de-la-scene/003-architecture.md) (validées le 2026-12-21).

- Fusionnés : `geometrie-L1`, `graphe-L1`, `gpu-L5`, `gpu-L6`, `gpu-L7`, `metal-pont-dessin`, `metal-dessin`, `shader-L1`,
  `frame-consommateurs`, `frame-canaux-modules`, `porte-chargement-modules`.
- Fusionnés depuis, le 2026-12-22 : `frame-graphe-remplace` (400), `present-consommateurs` (401),
  `present-passe-finale` (335). `gpu-besoins-du-rendu` (G-R3) et `gpu-empreinte` (G6) le sont aussi, sans dossier.
- Encore une ligne au plan : `graphe-sortie` (345), `bench-prep-shaders-metal` (324), `shader-build-L1` (332).

## Rapport

### Ce qui est fait

- **Le module `render`** (`crates/t3dd_renderer`) : manifeste, réglages, point de service, erreurs et événements.
- **Le composant `RenderedMesh`** : sept formes de base, un maillage nommé, ou un asset. L'asset reste « non chargé » avant P4.
- **La scène de la carte** : elle reste sur la carte. Le processeur n'envoie que les différences. La place grandit par blocs.
- **Les maillages** : une tâche de fond les construit. Deux objets de même forme partagent un maillage.
- **Les vues** : `Main` et `Editor`, en perspective ou orthographiques. Les vues d'une sortie partagent une élimination.
- **L'image** : élimination des instances puis des paquets, tampon de visibilité, lumière simple `shade_plain`.
- **La reprise** : une tête d'image manquée ou une croissance refusée se redemandent. Un pas perdu se redemande aussi, sauf si l'anneau d'envoi ne peut pas grandir pour une publication complète (demande 196). Rien n'attend la carte.
- **Le changement d'appareil** : les vues suivent la sortie de leur fenêtre. Les anciennes images sont oubliées.
- **Le pilotage** : commandes `render.*`, réglages `render.*`, page `Rendering` de l'éditeur, page d'aide en anglais.
- **L'exemple** `examples/p3-premiere-scene` : un sol, vingt et une formes, une caméra qui tourne, une capture en PNG. La caméra immobile (`first_scene.turn_s` à 0), la simulation dort et aucune image n'est dessinée ; un réglage ou une taille changés redessinent. La caméra suit les réglages de son monde : une valeur écrite pour sa piste seule l'emporte sur la valeur commune (demande 247, essai `the_camera_follows_the_settings_of_its_world`). Il se lance aussi sans fenêtre, sans surface d'affichage.

### Comment c'est prouvé

- Sans carte : `src/module/image_tests.rs`, `src/module/step_tests.rs` et les essais de chaque fichier. GitHub les lance.
- Sur la carte : `src/module/sealed_tests/`, étape `sealed-draw`. GitHub ne la lance pas : une personne la lance sur un Mac.
- L'image de comparaison vient d'un lancer de rayons du processeur, sans code commun avec le rendu.

### Le critère de fin

- Étape `sealed-draw` : 127 essais réussis sur la vraie carte, aucun échec, le 2026-12-22, sur `cee175d1f`.
- Images enregistrées de la première scène : 25 avec une image en vol, 25 avec deux. Aucune n'est noire.
- Tête finale du lot : `3279d4d72`, le 2026-12-23. Sur la vraie carte : `sealed-draw` 129 essais, `gpu-metal` 430, `bridge-alloc` 22,
  aucun échec. Les comptes de la carte avancent à chacune de huit ouvertures (demande 236).
- La capture n'égalait pas la référence : le PNG contenait la marge de la texture (demande 176). La capture écrit
  maintenant la seule partie dessinée (`region` de `gpu.texture.export`). Refait sur la carte le
  2026-12-23 : avec et sans fenêtre, à 1280 × 720, les deux fichiers sont identiques à l'octet, entiers et sans marge.

### Ce qui reste

- Un seul groupe de tramage, opaque à une face. Les deux faces, le tri et le cône de faces arrière sont dans `rendu-L2`.
- Un monde autre que le principal est refusé (`render.capability_missing`).
- Aucun mobile n'est interpolé entre deux pas.
- La largeur d'une grille de groupes (65 535) est écrite dans `t3dd_renderer` et dans `t3dd_gpu_kernels`. La réunir demande une constante publique de `t3dd_gpu`.
- Le numéro de triangle prend toujours 7 bits dans le tampon de visibilité. `rendu-chemins` le déduira du réglage.
- Quatre commandes rendent une partie de leur ligne. La partie 008 nomme le lot de chaque reste.
- Défauts suivis par une issue : demande 171, demande 172, demande 176 (corrigé ici, à fermer après la fusion), demande 178, demande 179, demande 180, demande 184, demande 196.

### Mesures

Aucune. Ce lot ne publie aucun chiffre. Le premier banc du rendu, `bench/rendu-1m-instances`, est dans `rendu-L2`.
