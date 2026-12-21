# Terrain et végétation — 3.5 à 3.12 Modules, flux, machines, chemins ; 5. Modèle d'exécution ; 6. Mémoire
Index : [Sommaire et validation](020-terrain-et-vegetation-sommaire-et-validation.md)

### 3.5 Les modules et leurs crates (DEC-101)

Une crate porte un ou plusieurs blocs de module dans son manifeste (`[package.metadata.t3dd.module]`, comme
`t3dd_renderer` porte `render` et `render_dense`). La part processeur (autorité, données, commandes) est séparée de la
part carte (passes, programmes) : un serveur dédié prend la première sans la seconde (T-EFX-27, même règle).

| Module | Crate | Contenu | Dans un projet neuf | Requiert | Pourquoi ce défaut |
|---|---|---|---|---|---|
| `terrain` | `t3dd_terrain` (neuve, couche 4) | composant `Terrain`, format des tuiles, palette, opérations datées, requête de sol, projection de cellule, sortes de cuisson et d'exécution, commandes `terrain.*` hors édition | pris, actif | `ecs`, `scene`, `settings`, `asset`, `streaming` | un monde ouvert a un sol ; sans composant `Terrain` dans la scène, rien ne tourne |
| `terrain_edit` | `t3dd_terrain` | couches d'édition, pinceaux, splines, import et export, cuisson à la demande | pris dans l'éditeur ; **non pris** dans un jeu livré par défaut | `terrain`, `history` | les outils d'auteur ne pèsent rien dans le jeu livré (T-NON-53, même esprit) |
| `terrain_render` | `t3dd_terrain_render` (neuve, couche 4) | atlas des tuiles, choix des nœuds, source de paquets, programme `terrain_ground`, vues de diagnostic | pris, actif | `terrain`, `render`, `material` | le sol se voit |
| `terrain_contact` | `t3dd_terrain_render` | champ de contact torique, pousseurs | pris, actif | `terrain_render` | l'herbe qui se couche fait le réalisme ; sans pousseur, il ne coûte rien |
| `terrain_horizon` | `t3dd_terrain_render` | horizon cuit, fonction `terrain_horizon_visibility` | pris ; actif aux niveaux `moyen` et au-dessus | `terrain_render`, `shadows` | ombre lointaine (T-RND-39) ; aux niveaux `minimal` et `bas`, la tranche `far` de `024` suffit |
| `vegetation` | `t3dd_vegetation` (neuve, couche 4) | espèces, registre, règles de placement, collision des troncs, arbre sur sol creusé, imposteurs et estampe à la cuisson, commandes `vegetation.*` | pris, actif | `terrain`, `ecs`, `asset`, `streaming` | un monde ouvert a des plantes |
| `vegetation_render` | `t3dd_vegetation_render` (neuve, couche 4) | tri à étages, représentations, classe `thin_foliage`, programme `impostor_surface`, réponse au vent | pris, actif | `vegetation`, `render`, `material`, `weather` (lecture, facultative) | idem |
| `grass` | `t3dd_grass` (neuve, couche 4) | herbe sur la carte, espèces, couches de densité et de hauteur, programme `grass_blade`, régulateur, commandes `grass.*` | pris, actif | `terrain_render`, `render`, `material` ; `terrain_contact` et `weather` en lecture facultative | une herbe qui ne coûte rien sans terrain |

**Pourquoi cinq crates.** (1) Un serveur dédié ne prend aucune crate `*_render` ni `t3dd_grass`. (2) Deux lots ne
touchent jamais le même fichier (§14). (3) Le découpage provisoire de `docs/regles/16-decoupage-en-crates.md` (DEC-015)
nommait `t3dd_terrain` et `t3dd_vegetation` ; ce design les garde et y ajoute leurs parts carte et l'herbe. Le lot
`terrain-L0-crates` écrit les coquilles et leurs lignes de `tools/crates.tsv` et de `16-decoupage-en-crates.md`.

### 3.6 Module absent, module éteint (DEC-101)

- **Absent du projet.** Ses commandes, réglages et composants n'existent pas. Une scène qui nomme `Terrain`,
  `PlantSpecies` ou un réglage `grass.*` se charge : le composant est gardé tel quel et dit « sans module » par
  `scene.status` (règle de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, comme `024` §3.2). Sans `terrain`, rien ne pose les plantes au sol :
  `vegetation` refuse son installation avec `vegetation.needs_terrain` (une plante n'a pas de sol où s'ancrer ; les
  rochers et arbres posés sur des maillages restent des instances de `014`).
- **Pris mais éteint pendant le jeu** (`terrain.enabled = false`, etc.). Aucun système ordonnancé, aucune passe
  déclarée, aucune mémoire de carte : l'atlas, les listes et les anneaux sont rendus à l'arrêt (`module.stop`).
  L'essai `module_off_costs_nothing` compte les passes (0), les octets de carte (0) et les systèmes (0).
- **Éteint pendant un chargement en vol** (leçon D-17 de Trillion3D). Les tickets de `017` en cours sont annulés ;
  les installations arrivées après l'arrêt sont rendues sans être posées ; l'essai
  `module_off_during_load_leaves_nothing` éteint le module entre `prepare` et `install`.
- **Document intact** : éteindre n'écrit rien dans la scène ni dans la source du terrain (EX-26).

### 3.7 Le flux d'une image

```text
piste du monde (pas fixe)
  entrées datées : terrain.op.add, vegetation.instance.remove ── rastérisation des opérations (§3.32)
                                                                 └─ physics.heightfield.set au même pas (027)
  systèmes : pousseurs déplacés → liste de capsules ; cellules entrées → collision des troncs (lot Cell)
point de service (avant PlanImageTask)
  017 : vœux de niveau des tuiles et des cellules ; installations sous budget (atlas, normales, cellules)
  faits : terrain_version, vegetation_version, foliage_animated (vent de la fenêtre), contact_version
carte, contribution d'une sortie
  Scene (une fois)
    ├─ envoi des tuiles arrivées et des écarts changés                 [si une tuile a changé]
    ├─ normales des tuiles arrivées                                     [si une tuile est arrivée]
    ├─ envoi des fiches des cellules arrivées (peuplées hors de l'image) [si une cellule est arrivée]
    └─ champ de contact : capsules des pousseurs déplacés              [si un pousseur a bougé]
  par vue
    Geometry
      phase 1 : nœuds du sol et plantes visibles à l'image d'avant (bits d'historique)
      pyramide (014)
      phase 2 : nœuds du sol, cellules → plantes → niveaux, tuiles d'herbe → brins
      tri par comptage, tramage des groupes (014)
    AfterGeometry : classement des matières (015) : classes standard, thin_foliage
    Shadows : vues d'ombre de 024 ; nos sources avec la caméra principale (§3.44, §3.52)
    Lighting : 015 ; ombre du soleil, horizon lointain (§3.27)
    Atmosphere, Translucent, Resolve, Finish (024, 032)
```

Chaque crochet entre crochets carrés est **le fait** qui allume la passe ; sans fait, la passe n'est pas soumise
(`optional`, interrupteur de `014` §3.17).

### 3.8 Les passes de ce design

| # | Passe | Section | Module | Lit | Écrit | Quand elle tourne |
|---|---|---|---|---|---|---|
| 1 | `terrain_tile_upload` | `Scene` | `terrain_render` | blocs de tuiles reçus de `017` | atlas des hauteurs, indices, trous, écarts | une tuile est arrivée ou un écart a changé |
| 2 | `terrain_tile_normals` | `Scene` | `terrain_render` | tuile arrivée | normales octaédriques de la tuile | idem |
| 3 | `terrain_select` | `Geometry` (phase 1 et 2) | `terrain_render` | table des tuiles résidentes, constantes de vue, pyramide (phase 2), bits d'historique | entrées de la liste visible (source « sol ») | la vue tourne |
| 4 | `vegetation_upload` | `Scene` | `vegetation_render` | fiches des cellules arrivées, peuplées par la règle légère dans l'étape `prepare` de `017` (§3.39) | registre de la carte (fiches de 16 o), table des cellules | une cellule est arrivée ou rendue |
| 5 | `vegetation_cull_cells` | `Geometry` (phase 1 et 2) | `vegetation_render` | cellules résidentes, pyramide | liste de cellules gardées, arguments indirects | la vue tourne |
| 6 | `vegetation_cull_plants` | `Geometry` | `vegetation_render` | fiches, espèces, tuiles (hauteur du sol), vent | listes par représentation ; entrées de la liste visible (sources « plante », « imposteur ») | la vue tourne |
| 7 | `grass_tiles` | `Geometry` (phase 2) | `grass` | tuiles d'herbe autour de la vue, densité maximale par bloc, pyramide | tuiles gardées, arguments indirects | la vue tourne et l'herbe est dans la portée |
| 8 | `grass_blades` | `Geometry` (phase 2) | `grass` | tuiles gardées, palette, couches de densité, vent, contact | fiches de brins par niveau, entrées de la liste visible (source « herbe ») | idem |
| 9 | `contact_stamp` | `Scene` | `terrain_contact` | capsules des pousseurs déplacés | champ de contact (texels touchés) | un pousseur a bougé |
| 10 | `terrain_debug` | `Helpers` | `terrain_render` | selon le mode | couleur de la vue | un mode est choisi |
| 11 | `vegetation_debug`, `grass_debug` | `Helpers` | leurs modules | selon le mode | couleur de la vue | un mode est choisi |

Le tramage, le classement des matières, l'éclairage et la vitesse sont ceux de `014` et `015` : ils lisent nos
entrées par les fonctions Slang de nos sources (`R-TV-1`). Aucune passe d'éclairage n'est à nous.

### 3.9 Les faits du processeur (D16)

| Fait | D'où il vient | Ce qu'il réveille |
|---|---|---|
| `terrain_version` | monte à chaque tuile installée, écart appliqué, palette changée, réglage du sol changé | les passes 1 à 3 des vues qui voient la région |
| `vegetation_version` | monte à chaque cellule installée ou rendue, instance ajoutée ou retirée, espèce changée | les passes 4 à 6 |
| `foliage_animated` | vrai si le vent de la fenêtre de `024` n'est pas nul dans la portée animée des plantes ou de l'herbe (fait demandé, `R-TV-4` (2)), ou si un pousseur bouge | toutes les passes de plantes et d'herbe de la vue ; la vue ne s'éteint pas tant qu'il est vrai |
| `contact_version` | monte quand une capsule a écrit le champ ; descend à l'état stable quand tout texel touché a fini de se relever (temps connu par le processeur : dernier écrit + `terrain.contact.relax_s` × 5) | la passe 9 ; l'herbe proche |
| `grass_layer_version` | couche de densité ou de hauteur retouchée | les passes 7 et 8 |

Un fait qui ne se connaît que par la carte ne règle **aucun** interrupteur (règle de `014` §3.17). Exemple : la fin
du relevé d'une herbe couchée est connue par le processeur, parce que la durée du relevé est un réglage et l'heure
d'écriture une donnée du processeur.

### 3.10 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Rien n'est supposé : capacités de la carte (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), largeur d'onde, mémoire de la carte, cœurs, temps mesurés
(capacité `timing`). Les valeurs ci-dessous sont ce que la règle donne ; elles ne sont pas des seuils.

| Machine | Ce que la règle donne |
|---|---|
| carte intégrée modeste, mémoire partagée, 2 cœurs | niveau `minimal` : le sol lu s'arrête au niveau 1 de la pyramide (pas de 1 m pour une source cuite à 0,5 m), mailles de 4 px à l'écran, une phase d'occlusion si la politique de `014` l'a choisie, herbe au chemin `reduced` (3 segments au plus près, portée 40 m, 100 000 brins au plus), imposteurs dès 40 m, estampe dès 120 m ; aucun horizon ; budget de résidence du sol = 1/32 de la mémoire allouée à la carte |
| mobile à mémoire de tuile | même niveau ; aucune écriture de profondeur dans le fragment (élimination des surfaces cachées gardée, T-GPU-8) ; brins sans test d'alpha |
| carte de bureau moyenne | niveau `haut` : le sol lu va jusqu'au niveau 0 (0,5 m pour une source cuite à 0,5 m), mailles de 3 px, herbe 600 000 brins, portée 150 m, arbres en maillage jusqu'à l'erreur d'un pixel, horizon actif |
| grosse carte, écran à 240 Hz | niveau `sans plafond` : niveau 0 lu (0,25 m si le projet cuit ses tuiles à 257 échantillons), mailles de 2 px, herbe 2 000 000 brins, ombres de brins à 40 m ; la cadence haute rend l'extinction à l'arrêt encore plus rentable |
| règle commune aux lignes ci-dessus | le nombre d'échantillons d'une tuile (`terrain.tile.samples_per_side`) est un réglage **du projet**, pris à la cuisson : le niveau de rendu ne le change pas. Le niveau de rendu choisit seulement **le niveau de pyramide le plus fin qui est lu** (`terrain.lod.finest_level` : 1, 1, 0, 0, 0 du niveau `minimal` au niveau `sans plafond`) ; les tuiles plus fines ne sont ni voulues ni chargées (§3.19) |
| plusieurs cartes | chaque carte porte son atlas et son registre (`014` : une scène par appareil) ; les cellules sont peuplées une fois par carte, depuis les mêmes octets |
| beaucoup de cœurs, plusieurs nœuds mémoire | rastérisation des opérations, pinceaux, cuisson et règles lourdes en tâches par tuile ; l'ordonnanceur répartit ; aucun nombre de cœurs supposé |
| plusieurs vues (écran partagé, réalité virtuelle) | une sélection par vue ; les cellules et l'herbe sont semées par vue ; les vues d'un même œil (réalité virtuelle) partagent la liste de brins par le centre des deux yeux (réglage `grass.shared_eye_views`) |

### 3.11 Plusieurs vues et vues d'ombre

- **Une vue principale, une vue d'éditeur, une capture** : chacune choisit ses nœuds, ses plantes et ses brins ; la
  table des tuiles et le registre sont partagés par appareil.
- **Une vue `Shadow`** (`024`) joue nos sources avec la **position de la caméra principale** pour le fondu des sommets,
  le choix des représentations et la densité des brins (`terrain.lod.shadow_follows_main`, défaut vrai). Sinon le sol
  de l'ombre et le sol vu n'ont pas la même forme : une ombre qui ronge le sol (même leçon que D-13).
- **Distance de raccord** : la portée des brins dans l'ombre (`grass.shadow.dynamic_m`) et la bande figée des
  plantes (`vegetation.shadow.static_ring_cells`) sont lues par la vue d'ombre et par l'ombre de couvert du sol : aucune
  zone ombrée deux fois, aucun trou (règle de `024` §3.9, reprise).

### 3.11 bis Ce que change un module voisin absent

| Module voisin absent | Ce que devient ce système |
|---|---|
| `weather` (`024`) | vent nul partout ; herbe et plantes au repos ; aucune neige au sol (la neige est à `024`, DEC-351) ; `foliage_animated` faux ; dit par `grass.status` et `vegetation.status` |
| `sky` (`024`) | aucune date : la saison vient de `vegetation.season.value` ; soleil de la lumière simple de `014` (`render.plain_light.*`) |
| `shadows` (`024`) | aucune vue `Shadow` : nos sources n'y jouent pas ; l'horizon n'est pas lu ; ombre de couvert seule |
| `material` (`015`) | la lumière simple de `014` (`shade_plain`) éclaire le sol et les plantes avec leur couleur moyenne (`far_color`) ; la classe `thin_foliage` n'existe pas (dit) |
| `physics` (`027`) | aucune collision du sol ni des troncs ; les opérations datées changent le rendu et la requête de sol ; l'abattage fait disparaître la plante |
| `streaming` (`017`) | absent : le module `terrain_render` refuse de s'installer (`terrain.needs_streaming`) ; un terrain sans chargement ne tiendrait pas en mémoire |
| `virtual_texture` (`031`) | chemin direct de la matière du sol (§3.26) |
| `render_dense` (`014`) | les maillages d'arbres gardent leurs niveaux classiques |

### 3.12 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres | Chemin de repli | État |
|---|---|---|---|---|---|---|---|
| calcul et dessin indirect (base de tout) | oui | oui | oui | non lu | — | aucun : requis | à mesurer ici (macOS) ; autres conçus |
| atomiques 32 bits sur tampon (compactions) | oui | oui | oui | non lu | — | — | requis |
| atomique de portée appareil, dernier groupe (pyramide en un lancement de `014`) | oui | oui | oui | non lu | — | un lancement par niveau | à mesurer ici |
| tableaux de textures R16 et R16UI (atlas des tuiles) | oui | oui | oui | non lu | — | tampons structurés, lecture manuelle bilinéaire | à mesurer ici |
| lecture de texture dans le shader de sommets | oui | oui | oui | non lu | — | — | requis |
| shaders de maillage (chemin `mesh` de `014`) | oui (capacité lue) | extension lue | dès Apple7 ; indirect dès Apple9 | non lu | — | chemin `instances` | Apple8 : direct à mesurer, indirect **bloqué ici** (famille manquante) ; autres conçus |
| graphes de travail, nœuds de maillage | D3D12 niveau 1.1 | expérimental | absent | non lu | — | chemin de calcul | suivi, jamais base ; conçu sans être mesuré |
| atomiques 64 bits (tramage logiciel des brins sous le pixel) | capacité lue | capacité lue | Apple8 : min/max sous macOS seulement | non lu | — | tramage matériel | option de banc B-herbe-8 |
| textures éparses (texture virtuelle du sol, `031`) | tuiles réservées | ressources éparses | textures éparses de Metal | non lu | — | chemin direct (quatre lectures d'indices) | conçu ; actif quand `031` existe |
| horodatage par passe (budgets, régulateur) | oui | oui | oui | non lu | — | budget en nombre de brins seulement, dit | à mesurer ici |
| calcul asynchrone (normales, peuplement) | file de calcul | file de calcul si présente | seconde file, mesurée | non lu | — | file principale | `MeasuredPolicy` de `012` |
| demi-flottants en calcul | oui | selon l'appareil | oui | non lu | — | flottants 32 bits | conçu |
| largeur d'onde lue (compaction par groupe) | oui | oui | oui (32) | non lu | — | variante 32 | conçu |
| double précision sur la carte | souvent | selon l'appareil | **absente** | non lu | — | rien n'en dépend : hauteurs dans le repère de la cellule | sans objet |

« PlayStation : non lu » : le kit n'est pas accessible ; le chemin est écrit sur les mêmes capacités et reste bloqué
et visible tant qu'aucune lecture ne le confirme (DEC-142).

### 3.12 bis Les dépendances des crates (D14, `docs/regles/16-decoupage-en-crates.md`)

Toutes en couche 4 ; elles ne dépendent que des couches 0 à 4, sans cycle (contrôle `dev.crate_graph.check`).

| Crate | Dépend de | Ne dépend pas de |
|---|---|---|
| `t3dd_terrain` | `t3dd_math`, `t3dd_base`, `t3dd_ecs`, `t3dd_scene`, `t3dd_settings`, `t3dd_command`, `t3dd_tasks`, `t3dd_asset`, `t3dd_streaming` ; `t3dd_physics` (lecture du type `PhysicsMaterialId` et appel de `physics.heightfield.set`) | aucune crate de rendu : un serveur dédié la prend seule |
| `t3dd_terrain_render` | `t3dd_terrain`, `t3dd_renderer`, `t3dd_geometry`, `t3dd_material`, `t3dd_render_graph`, `t3dd_shader`, `t3dd_gpu` ; `t3dd_weather` et `t3dd_shadows` en option (lecture) | `t3dd_vegetation*`, `t3dd_grass` |
| `t3dd_vegetation` | `t3dd_terrain`, `t3dd_math`, `t3dd_ecs`, `t3dd_scene`, `t3dd_settings`, `t3dd_command`, `t3dd_tasks`, `t3dd_asset`, `t3dd_streaming`, `t3dd_geometry` (lecture des maillages pour l'imposteur) ; `t3dd_physics` | aucune crate de rendu |
| `t3dd_vegetation_render` | `t3dd_vegetation`, `t3dd_terrain_render` (hauteur du sol dessiné, estampe), `t3dd_renderer`, `t3dd_material`, `t3dd_render_graph`, `t3dd_shader`, `t3dd_gpu` ; `t3dd_weather` en option | `t3dd_grass` |
| `t3dd_grass` | `t3dd_terrain`, `t3dd_terrain_render`, `t3dd_renderer`, `t3dd_material`, `t3dd_render_graph`, `t3dd_shader`, `t3dd_gpu` ; `t3dd_weather` en option | `t3dd_vegetation*` |

Les API publiques entre ces crates n'ont aucun générique (D14) : types concrets (`HeightTile`, `GroundQuery`,
`PlantRecord`) et traits objets aux frontières froides (`ResidencyClient`, `RuntimeKind`). Une option de crate n'allume aucune
dépendance cachée : la lecture du vent est une dépendance déclarée en option (`weather`), essayée allumée et éteinte en CI.

## 5. Modèle d'exécution

### 5.1 Ce qui tourne dans la piste du monde (simulation)

| Système | Quand | Accès | Parallèle | Coût |
|---|---|---|---|---|
| `terrain_apply_ops` | au nœud des entrées datées, quand une opération `terrain.op.add` arrive pour ce pas | écrit les écarts des tuiles actives (ressource du monde, prédite) | une tâche par tuile touchée | proportionnel aux échantillons touchés (un cratère de 5 m : 400 échantillons) |
| `terrain_feed_collision` | même pas, après le précédent | lit les écarts ; appelle `physics.heightfield.set` | une commande par rectangle | — |
| `vegetation_ground_check` | même pas, après `terrain_apply_ops` | lit les instances des tuiles touchées ; écrit les retraits et les entités qui tombent (lot différé) | une tâche par cellule | instances dans le rectangle |
| `vegetation_cell_authority` | à l'entrée datée d'une cellule (lot `Cell`) | crée l'entité de collision composée de la cellule | une tâche par cellule | capsules de la cellule |
| `contact_gather` | à chaque pas | lit `ContactPusher` changés (détection de changement de l'ECS) ; écrit la liste de capsules | une tâche | nombre de pousseurs déplacés |

Les opérations et les retraits sont **prédits et rejoués** : ils entrent par commande datée, comme toute écriture du
monde (DEC-330, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). Le retour en arrière remet les écarts des tuiles touchées en refaisant la rastérisation des
opérations jusqu'au pas visé (§3.32) : aucune photo de tuile entière.

### 5.2 Ce qui tourne au point de service (hors du pas)

- Les vœux de niveau de `017` (`ResidencyClient::evaluate`) pour les tuiles et les cellules de plantes : une tâche,
  sur la liste des unités touchées par les vues (§3.19).
- Les installations de `017` (`install`, sous budget en millisecondes) : copie dans l'atlas, lancement des passes
  1, 2 et 4 de l'image suivante.
- La cuisson à la demande dans l'éditeur (`terrain_edit`) : tâches de fond de `t3dd_cook`, jamais dans l'image.

### 5.3 Ce qui tourne sur la carte (rendu)

Les passes du §3.8, dans les sections de `014`. La passe 2 est `async_candidate` : elle ne lit que des tables ; la
politique mesurée de `012` décide. Le peuplement d'une cellule (règle légère) est une tâche du processeur dans
l'étape `prepare` de `017` (§3.39) : la carte ne reçoit que des fiches. Aucune passe ne lit un résultat de la carte sur le processeur dans
l'image : les compteurs (`terrain.stats.read`, `grass.stats.read`) sont lus en différé par l'anneau de lecture de
`gpu.md` §3.13.

### 5.3 bis Démarrage, chargement d'une scène, arrêt

| Moment | Ce qui se passe | Où |
|---|---|---|
| démarrage du module | déclare réglages, commandes, recettes (demandées à la porte de chargement de `013`), sortes de cuisson et d'exécution ; ne réserve aucune mémoire de carte | `module.start` |
| chargement d'une scène qui a un `Terrain` | réserve l'atlas (`terrain.atlas.max_tiles` tranches), les listes de la carte (plafonds du niveau de rendu), l'historique des vues ; demande à `017` le sommet de la pyramide | point de service, hors de l'image |
| première image | le sommet est résident (`load_blocking` permis seulement pour lui, journalisé par `017` si utilisé, DEC-327 Q-9) ; le sol est dessiné et solide au niveau le plus grossier | — |
| changement de niveau de rendu | les plafonds changent ; les listes sont réservées de nouveau au point de service, jamais dans l'image | `setting.set` |
| déchargement de la scène | atlas, registre, listes rendus après le compteur des images en vol | point de service |
| arrêt du module | idem ; tickets de `017` annulés ; aucun fichier écrit | `module.stop` |

### 5.4 Points de synchronisation

| Point | Pourquoi | Coût |
|---|---|---|
| fin de `terrain_apply_ops` avant `terrain_feed_collision` | la collision lit l'écart du même pas | une dépendance de systèmes déclarée |
| fin de `terrain_apply_ops` avant l'envoi des écarts à la carte | la carte voit le sol du pas publié | l'envoi part à l'image qui montre ce pas |
| installation d'une tuile avant son affinement | un nœud ne s'affine que si sa tuile est résidente (§3.19) | aucun : le nœud garde son niveau |
| pyramide de `014` avant la phase 2 | nos tests d'occlusion | celui de `014` |

## 6. Mémoire

### 6.1 Sur la carte

| Donnée | Taille | Durée de vie | Budget |
|---|---|---|---|
| tuile résidente : hauteurs R16 (129 × 129) | 33 282 o | tant que la tuile est voulue | `terrain.residency.gpu_budget_mib` |
| tuile résidente : indices R16UI (129 × 129) | 33 282 o | idem | idem |
| tuile résidente : second indice et poids (option) | 49 923 o | idem, tuiles qui l'ont seulement | idem |
| tuile résidente : trous, un bit par maille (128 × 128) | 2 048 o | idem | idem |
| tuile résidente : normales octaédriques RG8 (129 × 129) | 33 282 o | idem (calculées à l'installation) | idem |
| tuile résidente : écart R16 en mm (si opérations) | 33 282 o | idem, tuiles touchées seulement | idem |
| en-tête de tuile (plage, pas, version, drapeaux, bornes) | 32 o | idem | — |
| horizon d'une tuile de niveau ≥ 3 (65 × 65, quatre demi-flottants) | 33 800 o | idem | même budget |
| bits de visibilité des nœuds (historique de vue) | 1 bit par nœud possible des tuiles résidentes | une image | `014` |
| fiche de plante | 16 o | tant que la cellule est voulue | `vegetation.residency.gpu_budget_mib` |
| bits de visibilité des plantes (historique de vue) | 1 bit par plante résidente | une image | idem |
| liste des brins de l'image | 24 o × `grass.max_blades` (300 000 au niveau `moyen` : 7,2 Mo) | une image (transitoire du graphe) | plafond par niveau |
| champ de contact (64 m, 0,15 m : 427² texels × 8 o) | 1,46 Mo | tant que le module tourne | — |
| atlas d'imposteurs (par espèce : 8 × 8 vues, 128² texels, 4 couches compressées BC/ASTC) | ≈ 1 Mo par espèce | tant qu'une instance de l'espèce est résidente | `vegetation.residency.gpu_budget_mib` |

**Exemple de ce que la règle donne** (calcul, à mesurer par `bench/terrain-streaming`) : portée de 20 km, mailles de 3 px
à 1 440 lignes, tuiles de 129 échantillons. La règle de niveau (§3.21) garde de l'ordre de 60 tuiles par niveau sur
douze niveaux, soit ≈ 720 tuiles × 102 Ko ≈ 73 Mo, horizon compris pour les niveaux lointains. Budget par défaut :
`terrain.residency.gpu_budget_mib` = min(256 ; 1/16 de la mémoire allouée à la carte), règle lue sur le matériel.

### 6.2 Sur le processeur

| Donnée | Taille | Quand |
|---|---|---|
| hauteurs 32 bits des tuiles actives (collision, requête de sol) | 66 564 o par tuile | cellules actives de la physique seulement (DEC-330) |
| écart des tuiles actives (i32, 1/1024 m) | 66 564 o par tuile touchée | tuiles ayant des opérations |
| opérations | 32 o chacune | dans l'écart de la cellule (sauvegarde) |
| registre processeur des plantes collisionnables | 16 o par instance | cellules actives |
| couches d'édition (éditeur) | 4 o par échantillon touché, par blocs de 16 × 16 | `terrain_edit` seulement |

**Budget d'allocation par image : zéro.** Toutes les listes de la carte sont dimensionnées par leurs plafonds au
chargement du niveau de rendu ; les tâches de rastérisation écrivent dans les tampons de leurs tuiles, réservés à
l'installation. Essais `terrain_image_allocates_nothing`, `grass_image_allocates_nothing`,
`vegetation_image_allocates_nothing` (allocateur qui compte, C-2), caméra en mouvement et vent actif.

**Quand rien ne change** : aucune passe (faits du §3.9) ; aucune tâche ; la mémoire reste la même.

### 6.3 Sur le disque

| Donnée | Taille brute | Après compression (à mesurer, `prep-monde-cook`) |
|---|---|---|
| sol cuit, niveau 0, 0,5 m | 4 o par échantillon = 16 Mo/km² | zstd de `017` sur des lignes prédites : estimation 3 à 4 fois moins |
| pyramide | + 1/3 | idem |
| plantes posées | 16 o par instance | idem |
| plantes générées | 0 o (règle + graine) | — |
| imposteurs | ≈ 1 Mo par espèce | formats BC/ASTC de DEC-334 |
| estampe (où il y a des plantes basses) | 2 o par m² à 1 m | idem |

### 6.4 Sous pression mémoire

La pression mémoire du système (`memory.pressure` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) et le budget de la carte se lisent ; rien n'est supposé.

| Pression | Ce que fait ce design |
|---|---|
| normale | budgets du niveau de rendu |
| moyenne | `017` rend d'abord les tuiles fines les plus lointaines, puis les cellules de plantes les plus lointaines ; les nœuds gardent leur niveau grossier, les plantes passent à l'imposteur ou à l'estampe ; compté |
| forte | le plafond de brins baisse de moitié ; les imposteurs des espèces les moins vues sont rendus (l'estampe les remplace) ; les couches d'édition non visibles de l'éditeur sont écrites sur le disque et rendues |
| retour à la normale | les budgets remontent au point de service ; aucun saut : les tuiles et cellules reviennent par les vœux de `017` |

Rien ne disparaît en silence : chaque palier émet `terrain.residency_over_budget` ou `vegetation.cap_reached` avec les
octets voulus et le budget.

**Face à l'app de référence** (calcul de `001` §7, même pas de 1 m) : 4 o de hauteur et normale + 4 o par groupe de
4 couches ; à 8 couches, 12 o par échantillon contre 4 o ici ; ses copies de collision et d'herbe en plus (TVG-F13).
