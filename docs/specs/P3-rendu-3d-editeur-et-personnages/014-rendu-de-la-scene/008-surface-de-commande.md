# Rendu de la scène — 9. Surface de commande … Dans l'éditeur
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

## 9. Surface de commande

Domaine `render` (réservé au module du rendu, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3). Les sous-modules ajoutent leurs
commandes sous le même domaine, et elles n'existent que s'ils sont pris.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `render.status` | — | modules pris, appareils, chemins retenus par capacité et leur raison (`PathState`), politique (`RenderPolicy`), compteurs de l'image (changements appliqués, places d'attente, mobiles, débordements, maillages en attente), passes sans empreinte | lecture | non | — |
| `render.scene.get` | `device?` | instances (immobiles, mobiles, en attente), maillages, paquets, triangles, capacités, mémoire par tableau, octets envoyés à la dernière image, version de la scène | lecture | non | — |
| `render.instance.list` | `page`, `filter?` (maillage, calque, mobilité, visible dans une vue) | entités et leur place, page suivante | lecture | non | — |
| `render.instance.get` | `entity` | place, maillage, jeu de matières, drapeaux, mobilité réelle, bloc, niveau retenu et visibilité par vue | lecture | non | — |
| `render.mesh.list` | `page` | maillages, état (en construction, prêt, en échec), propriétaires | lecture | non | — |
| `render.mesh.get` | `mesh` (clé ou nom) | niveaux, erreurs, paquets, triangles, remplissage moyen des paquets, mémoire | lecture | non | — |
| `render.mesh.create` | `name`, `shape` ou `generator` (`{recipe, seed, size}`, pour les bancs et les mires) | clé du maillage | construit en fond, puis écrit au point de service | non | `render.mesh_ready`, `render.mesh_failed` |
| `render.mesh.destroy` | `name` | — | rendu après le dernier propriétaire et les images en vol | oui (les instances qui le nomment ne se dessinent plus, comptées) | — |
| `render.view.list` | `output?` | vues, sorte, sortie, étendue, image dernière | lecture | non | — |
| `render.view.get` | `view` | description, règles, sections et leurs crochets, ressources, coût de la dernière image par passe | lecture | non | — |
| `render.view.open` | `ViewDesc` (sortie, sorte, projection, caméra, étendue, calques, règles) | `ViewOutputId` | dépose la contribution, recompilée en fond | non | `render.view_opened` |
| `render.view.close` | `view` | — | retire la contribution | oui (la vue disparaît) | `render.view_closed` |
| `render.view.set` | `view`, changement (projection, caméra, étendue, calques, règles, passes d'identifiants) | état relu | immédiat sous la capacité ; sinon recompilation en fond | non | — |
| `render.view.capture` | `view`, `planes` (couleur, visibilité, profondeur, vitesse, identifiants), `path` | numéro de la capture | lecture différée de la carte, fichier écrit hors image, jamais attendu | non | `render.capture_done` |
| `render.view.pick` | `view`, `x`, `y` | numéro de la demande | une passe de la vue lit l'identifiant d'objet et la profondeur au pixel ; réponse en différé, jamais attendue (§3.20) | non | `render.picked` |
| `render.view.pick_rect` | `view`, `rect` | numéro de la demande | idem, les objets du rectangle, marqués sur la carte | non | `render.picked` |
| `render.cull.read` | `view?`, `images?` | par phase : blocs, instances, paquets testés et gardés, éliminés par raison, triangles, dessins, débordements | lecture | non | — |
| `render.cull.freeze` (`render_diag`) | `view`, `on` | état | garde les listes et les bits de la vue | non | — |
| `render.debug.view` (`render_diag`) | `view`, `mode` (`none`, `visibility`, `meshlets`, `instances`, `blocks`, `pyramid {level}`, `velocity`, `lod`, `movers`, `triangles`, `plain_light`) | état | une passe de diagnostic remplace la section `Lighting` de la vue (`plain_light` : la lumière simple, §3.16) | non | — |
| `render.helpers.add` | `view`, `kind`, `items`, `depth`, `duration_ms?` | identifiant du lot | dépose un lot d'aide (pour un agent ou un script qui veut montrer quelque chose dans la vue) | non | — |
| `render.helpers.clear` | `view`, `batch?` | les lots retirés, que `render.helpers.add` reprend | retire des lots d'aide | oui (les lots retirés) | — |
| `render.policy.list` | `device?` | la table : chemin de tramage, stockage de la visibilité, forme de l'occlusion ; mesurée, forcée ou non mesurée, et la date | lecture | non | — |
| `render.policy.set` | `device`, `key`, `value` | état | force une ligne (`auto` la rend à la mesure) | non | — |
| `render.policy.measure` | `device`, `key?` | numéro de la mesure | joue les options sur la scène en place, en travail de fond, écrit la table, recompile | non | `render.policy_measured` |
| `render.reference.render` (`render_ids`) | `view`, `samples`, `path` | numéro du rendu | rendu de référence de la vue (§3.19), écrit en fichier | non | `render.capture_done` |
| `render.scene.trim` | `device?` | octets rendus | rend tout de suite les blocs et les capacités vides (au-delà de la marge) | non | — |
| `render.stats.read` | `images?` | par image : changements appliqués, octets envoyés, passes enregistrées, gardées, sautées, temps de la carte par passe | lecture | non | — |
| `render.mesh.get` (géométrie dense, ce qui s'ajoute) | `mesh` | **en plus** : la hiérarchie (niveaux, groupes, paquets, nœuds, profondeur, octets par triangle de source en mémoire et sur disque, racines, groupes résidents, groupes calés, temps de construction, conteneur), ou pourquoi il n'y en a pas | lecture | non | — |
| `render.scene.get` (géométrie dense, ce qui s'ajoute) | `device?` | **en plus** : mémoire résidente des maillages à hiérarchie (racines, blocs, place perdue, tableaux), le budget et sa règle, temps de flux par image, chemin de lecture pris, demandes pendantes, bits de la vue | lecture | non | — |
| `render.mesh.rebuild` (`render_dense`) (géométrie dense) | `mesh` | numéro de la construction | reconstruit en fond ; l'ancien reste dessiné jusqu'au point de service qui pose le neuf | non | `render.mesh_ready`, `render.mesh_failed` |
| `render.cull.read` (géométrie dense, ce qui s'ajoute) | `view?`, `images?` | **en plus** : tours, nœuds par tour, rejets, groupes à affiner, paquets de la coupe, paquets et triangles par voie, pixels du dessin logiciel, débordements par cause, régions grossières, instances en racines seules, groupes plus grossiers faute de résidence | lecture | non | — |
| `render.debug.view` (`render_diag`) (géométrie dense, ce qui s'ajoute) | `mode` | **en plus** : `meshlets` (les paquets de la coupe pour un maillage à hiérarchie), `meshlet_groups`, `cut_level`, `residency`, `raster_path` | une passe de diagnostic | non | — |
| `render.policy.list`, `render.policy.set`, `render.policy.measure` (géométrie dense, ce qui s'ajoute) | `key` | **en plus** : `micro_raster`, `soft_clear`, `traversal`, `traversal_occlusion`, `disk_codec` | comme au §9 | non | `render.policy_measured` |
| `render.status` (géométrie dense, ce qui s'ajoute) | — | **en plus** : `render_dense` pris ou non, chaque chemin du point 14 et sa raison | lecture | non | — |

Toutes les actions du rendu existent ici ou dans les
réglages. Ajouter, retirer, interroger une primitive côté rendu, vider
le cache, lire le nombre de dessins et d'instances d'une vue sont des commandes : `render.instance.*`,
`render.scene.trim`, `render.cull.read`. **Ajouter ou retirer un objet** se fait par les commandes du
monde (`entity.*`, `component.*`, `004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) et de la scène (`scene.object.*`) : le renderer n'a pas de
second chemin. Rien n'est accessible uniquement par l'interface graphique.

**Événements** : `render.view_opened`, `render.view_closed`, `render.mesh_ready`, `render.mesh_failed`,
`render.capture_done`, `render.picked`, `render.policy_measured`, `render.scene_over_budget`,
`render.cull_overflow`, `render.cull_room_reduced`, `render.movers_pool_full`, `render.view_section_failed`,
`render.view_latched_after_off`, `render.mesh_trimmed` (géométrie dense, avec sa cause) ; émis seulement si un abonné existe ; ceux qui
peuvent se répéter (débordements, réserve pleine) sont regroupés par point de service, jamais un par
image.

**Fait publié** : `render.working_color_space`, de type `ColorSpace` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.13), fournisseur `render`, valeur de départ `LinearSrgb` : l'espace de la couleur des vues, lu par la passe finale de `present` (§3.20) ; `015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` ou `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` le changent par un amendement de ce design ; sa ligne de `KNOWN_FACTS` est écrite par `rendu-L1`.

**Codes** : `render.unknown_view`, `render.unknown_mesh`, `render.unknown_entity`,
`render.scene_over_budget`, `render.view_over_capacity`, `render.capability_missing` (avec la
capacité), `render.policy_unmeasured`, `render.module_not_chosen` ; ajoutés par `rendu-L2` :
`render.mesh_invalid` (un nom ou une forme qu'aucun maillage ne prend), `render.scene_busy` (une image lit la
scène à cet instant : demandez encore), `render.unknown_device` (aucune carte de ce numéro n'est servie) ; `geometry.*` pour la construction, dont `geometry.build_over_budget` (géométrie dense).

#### Précisions de réalisation des commandes (`rendu-L1`)

- **Écrites** : `render.status`, `render.scene.get`, `render.mesh.list`, `render.cull.read`,
  `render.view.open`, `render.view.set`, `render.view.close`, `render.view.get`, `render.view.list`. Quatre
  d'entre elles ne rendent pas encore toute leur ligne du tableau. Le lot nommé apporte le reste :

  | Commande | Ce qu'elle rend déjà, en plus des comptes | Ce qui reste | Lot |
  |----------|-------------------------------------------|--------------|-----|
  | `render.status` | l'état de chaque pipeline, les chemins retenus et leur raison, `policy` (`unmeasured`), `changes_applied`, `waiting`, `mesh_pending`, `overflow`, les passes toujours enregistrées | les mobiles | `rendu-mobiles` |
  | `render.scene.get` | `triangles`, `visible_capacity`, `sent_bytes` (la dernière image partie), la mémoire par tableau | les parts immobile et mobile des instances | `rendu-mobiles` |
  | `render.view.get` | `resources` (textures et listes, leur place, leurs octets), `drawn_px`, `card` (les temps de la carte par passe de sa dernière image mesurée, sans les passes des autres vues) | — | — |
  | `render.cull.read` | `images?` : les dernières images, la plus récente d'abord ; une seule sans cet argument | les blocs ; les comptes par phase | `rendu-blocs` ; `rendu-occlusion` |
- **Nom de la lecture de l'élimination** : `render.cull.read`. Le dernier mot d'une commande est un verbe de la
  liste fermée (`t3dd_command::grammar::VERBS`) ; « stats » n'en est pas un, et la compilation le refuse.
- **Unité de `render.plain_light.exposure_ev`** : `count(stops)`, la forme d'un compte dans la liste fermée des unités.
- **Codes ajoutés** : `render.unknown_output`, `render.views_full`, `render.view_invalid`,
  `render.unknown_hook`, `render.scene_not_there`, `render.scene_replaced`, `render.mesh_table_full`,
  `render.mesh_build_lost`, `render.mesh_name_fingerprint` (un second nom de maillage de même empreinte),
  `render.scene_not_arrived` (la tête de l'image a manqué la scène avant l'arrivée des tableaux sur la carte).
- **Événement ajouté** : `render.scene_republished`, quand la scène demande une publication complète.
- `render.view.get` et `render.view.list` donnent `image_texture`, que `gpu.texture.export` accepte. Un script
  capture ainsi la vue avant `render.view.capture`.
- Le module `render` demande `present`, `render_graph`, `screen_pass` et `shader`.

#### Précisions de réalisation des commandes (`rendu-L2`)

- **Écrites** : `render.instance.list`, `render.instance.get`, `render.mesh.get`, `render.mesh.create`,
  `render.mesh.destroy`, `render.scene.trim`, `render.stats.read`, `render.policy.list`, `render.policy.set`.
- **Noms** : cette spec disait `render.mesh.register` et `render.mesh.unregister`. Ces verbes ne sont pas dans
  la liste fermée (`t3dd_command::grammar::VERBS`). `create` et `destroy` y sont, avec le même sens.
- `render.mesh.create` garde la forme sous son nom. Le maillage se construit en fond dès qu'une vue montre un
  monde, dans la scène de ce monde, qu'une entité le nomme ou non : c'est le nom, nouveau, qui lance la tâche
  (partie 003, « L'enregistrement d'un maillage »). Il se dessine quand une entité le nomme.
- **`render.instance.list`** avance par `cursor`, sans attendre une image. Une page peut rendre moins
  d'instances que demandé avant la dernière. Le filtre par mobilité vient avec `rendu-mobiles`.
- **Visibilité par vue** : `may_show` dit si les calques et les drapeaux permettent de voir l'instance. La
  carte ne rend pas encore ce qu'elle a écarté, instance par instance : les bits viennent avec `rendu-occlusion`.
- `level` vaut 0 et `mobility` vaut `not_ranged`, tant que les niveaux et les mobiles n'existent pas.
- **`render.scene.trim`** refait les tableaux de la scène à leur juste taille. Les objets reviennent à
  l'image à mesure que les tableaux s'envoient.
- **`render.stats.read`** compte par sortie : changements, octets envoyés, passes enregistrées, gardées et
  sautées, images perdues. `card` rend les temps de la carte de la dernière image de l'entrée : l'image
  entière et chaque passe (demande 319). Le numéro que le conducteur donne à l'image et l'étage de la sortie
  relient les deux. `card_why` dit pourquoi un temps manque, et `untimed` le dit de chaque passe. La lecture se fait à la commande, hors de l'image,
  sans attendre la carte (`GpuDevice::card_times`).
- **`render.policy.set`** force une ligne pour la session. Elle refuse un choix que rien ne dessine encore.
- **`render.policy.list`** ne rend pas encore la date de la mesure, que le tableau promet. Aucune ligne n'est
  mesurée aujourd'hui. La date vient avec `render.policy.measure`, dans le lot `rendu-occlusion`.
- **`render.mesh.create`** rend le nom, la forme et la clé du maillage (`key`). `render.mesh.get` accepte le nom,
  la clé ou la place. La place du maillage n'existe pas encore à ce moment : `render.mesh.get` la donne quand une
  vue montre le monde.
- **`render.mesh.create`** refuse tout de suite une forme que la construction refuse (`render.mesh_invalid`).

### Réglages

Chaque réglage est déclaré par le lot qui l'emploie (colonne « Lot » du §14). « À mesurer » : la
valeur écrite est le point de départ, le banc nommé la fixe.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `render.scene.block_slots` | entier | 4 096 ; à mesurer (`bench/rendu-1m-instances` : envois et croissance) | 256 à 65 536 | places | projet, plateforme | rechargement (la scène est réécrite au point de service) | — |
| `render.scene.headroom_permille` | entier | 250 ; à mesurer (rafales d'ajouts du banc) | 0 à 4 000 | ‰ du vivant | projet | immédiat (point de service) | — |
| `render.scene.upload_unit_slots` | entier | 4 096 (un bloc de places) ; à mesurer (taille d'unité de `scene_upload` où le parallélisme gagne) | 256 à 65 536 | places | moteur | immédiat | — |
| `render.scene.upload_share_permille` | entier | 750 ; à mesurer (rafales de `bench/rendu-1m-instances`) : un quart de région tient les valeurs de nombreuses vues | 50 à 950 | ‰ d'une région | projet, plateforme, utilisateur, session | immédiat | — |
| `render.scene.waiting_capacity` | entier | 4 096 ; à mesurer | 0 à 10⁶ | places | projet | immédiat (point de service) | — |
| `render.scene.retry_least_ms` | entier | 100 ; quelques images : un refus passager ne se voit pas | 1 à 60 000 | ms | projet, plateforme, utilisateur, session | immédiat (point de service) | — |
| `render.scene.retry_most_ms` | entier | 4 000 ; la place rendue par un autre module se voit en quelques secondes ; au moins la première attente | 1 à 600 000 | ms | projet, plateforme, utilisateur, session | immédiat (point de service) | — |
| `render.scene.come_back_us` | entier | 1 000 ; le travail laissé à la carte est repris bien avant l'image suivante (demande 370) | 100 à 16 000 | µs | projet, plateforme, utilisateur, session | immédiat | — |
| `render.movers.capacity` | entier | règle : 1 % des places vivantes, au moins 1 024 ; grandit seule | 0 à 2³² − 2 | cases | projet | immédiat (point de service) | — |
| `render.movers.states` | entier ou `auto` | `auto` : le nombre de pas par image de la sortie la plus lente, plus deux, au moins 3 ; règle : le τ de chaque vue et le τ de son image d'avant tombent entre deux états gardés (§3.6) | 3 à 64 | états | moteur | point de service (la réserve est refaite) | — |
| `render.cull.occlusion` | booléen | vrai ; à confirmer par `bench/rendu-occlusion` | — | — | projet, vue | immédiat | une valeur par niveau |
| `render.cull.occlusion_shape` | choix (`auto`, `two_phase`, `single`) | `auto` : la table mesurée ; sans mesure, `two_phase` | — | — | appareil | recompilation en fond | — |
| `render.cull.block_instances` | entier | 128 ; à mesurer (de 32 à 1 024) | 16 à 4 096 | instances | projet | point de service (rangement refait en fond) | — |
| `render.cull.block_levels_from` | entier | 65 536 ; à mesurer | 1 024 à 2²⁴ | blocs | moteur | point de service | — |
| `render.cull.still_after_steps` | entier | 120 ; à mesurer (rangements par seconde contre blocs marqués) | 1 à 10⁶ | pas | projet | immédiat | — |
| `render.cull.meshlet_bits_budget_mib` | entier | règle : 1 % de `gpu.memory.budget_bytes` | 0 à 4 096 | Mio | appareil | point de service | une valeur par niveau |
| `render.cull.visible_capacity` | entier facultatif | vide : la règle de la liste visible (§3.14) : avant `rendu-niveaux`, les paquets de toutes les instances de la scène ; ensuite, un paquet pour 8 pixels de la plus grande vue (règle de départ : un paquet couvre en moyenne plusieurs pixels quand l'erreur est sous le pixel ; à mesurer par `bench/rendu-1m-instances` et la mire `object-detail`) ; bornée par `B` ; grandit seule au point de service | 2¹⁰ à `B` (2²⁵ au défaut de 124 triangles, 2²⁶ à 64 ; `rendu-L1` s'arrête à 2²⁵, §3.14) | paquets | projet, plateforme, utilisateur, session ; une vue a la sienne par sa règle `visible_capacity` (`render.view.open`, `render.view.set`), et celle de l'éditeur par `editor.view.visible_capacity` | point de service | — |
| `render.cull.visible_capacity_total` | entier facultatif | vide : ce que tient le plus grand tampon que la carte lit ; la somme des listes des vues d'un monde d'une sortie (§3.14) | 2¹⁸ à 2³¹ | paquets | projet, plateforme, utilisateur, session | point de service | — |
| `render.cull.occlusion_texels` | choix (2, 4, 8) | 2 ; à mesurer (`bench/rendu-occlusion` : temps du test contre paquets éliminés en plus) | 2 à 8 | cases par côté | projet, appareil | recompilation en fond | — |
| `render.cull.backface_cone` | booléen | vrai ; provenance : un test conservateur (le cône borne les normales du paquet), qui ne retire jamais un triangle visible ; le gain se mesure par `bench/geometrie-paquets` (partie « sur la carte ») | — | — | projet, plateforme, utilisateur, session | immédiat | — |
| `render.cull.small_meshlets` | booléen | vrai ; provenance : la règle « aucun centre de pixel couvert », dans le respect de la gigue (§3.10, leçon de Trillion3D), conservatrice ; gain mesuré par `bench/rendu-1m-instances` | — | — | projet, plateforme, utilisateur, session | immédiat | — |
| `render.cull.overflow_coarsen_px` | flottant | 0,5 ; à mesurer (images où la vue reste en débordement) | 0,05 à 16 | pixels par image | vue | immédiat | — |
| `render.cull.overflow_release_permille` | entier | 750 ; à mesurer (va-et-vient sous une demande proche de la capacité) | 100 à 1 000 | ‰ de la capacité | vue | immédiat | — |
| `render.raster.triangle_cull` | choix (`auto`, `on`, `off`) | `auto` : la table mesurée ; sans mesure, `off` sur une carte à tuiles, `on` ailleurs (Vulkanised 2026, Adreno) | — | — | appareil | recompilation en fond | — |
| `render.late.capacity` | entier | 64 ; règle : quelques entités tardives par joueur ; grandit seule au point de service | 1 à 65 536 | entités | projet | point de service | — |
| `render.cull.ordered` | booléen | faux ; vrai dans les profils « film » et « production virtuelle », et pour le mode de référence | — | — | projet, vue | recompilation en fond | — |
| `render.lod.error_px` | flottant | 1,0 ; indice de Trillion3D, à mesurer en natif par la mire `object-detail` | 0 à 64 | pixels | projet, vue | immédiat | **une valeur par niveau** (`369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`) |
| `render.lod.hysteresis` | flottant | 0,15 ; à mesurer (mire `object-detail` : bascules par seconde sous caméra oscillante) | 0 à 0,5 | fraction | projet | immédiat | — |
| `render.lod.bias_eighths` | entier | 0 | −64 à 64 | huitièmes de niveau | projet, vue | immédiat | une valeur par niveau |
| `render.lod.forced` | entier facultatif | aucun | 0 à 15 | niveau | moteur, vue | immédiat | — |
| `render.lod.dither` | booléen | faux ; à mesurer (`object-detail`) | — | — | projet | immédiat | — |
| `render.lod.dither_ms` | entier | 500 ; indice publié (environ 0,5 s) | 0 à 5 000 | ms | projet | immédiat | — |
| `render.raster.path` | choix (`auto`, `instances`, `indices`, `mesh`) | `auto` : la table mesurée ; sans mesure, `instances` | — | — | appareil | recompilation en fond | — |
| `render.visibility.storage` | choix (`auto`, `two_planes`, `packed64`) | `auto` : la table mesurée ; sans mesure, `two_planes` | — | — | appareil | recompilation en fond | — |
| `render.views.max_per_image` | entier | règle : la mémoire de l'état de vue tient sous 1 % du budget | 1 à 256 | vues | appareil | immédiat | — |
| `render.view.near_m` | flottant | 0,05 ; choisi pour la vue à la première personne, à confirmer par la mire `fine-detail-flicker` | 10⁻⁴ à 10 | m | vue | immédiat | — |
| `render.velocity.mode` | choix (`auto`, `always`, `off`) | `auto` : écrite quand une section la lit | — | — | vue | recompilation en fond | — |
| `render.plain_light.sun_direction` | vecteur | la direction du soleil de la vue provisoire de l'éditeur (`009-editeur/009-editeur-sommaire-et-validation.md` §3.10) ; l'éditeur écrit celle de sa scène | unitaire | — | scène | immédiat | — |
| `render.plain_light.sun_color` | couleur linéaire | blanc, intensité 3,0 ; provenance : une face blanche face au soleil vaut alors environ 0,95 (diffus de Lambert, 3,0 / π), juste sous 1, au-dessus du seuil de compression de la tonalité neutre (0,76) : l'image est lisible sans exposition (§3.16, §3.20) | 0 à 10⁴ | relative | scène | immédiat | — |
| `render.plain_light.sky_color`, `render.plain_light.ground_color` | couleur linéaire | bleu clair 0,3 et brun 0,1 ; provenance : une ombre propre (face opposée au soleil) à environ un dixième de la face éclairée, un rapport ordinaire de lumière d'ambiance à soleil direct, choisi comme point de départ ; à revoir sur les captures côte à côte | 0 à 10⁴ | relative | scène | immédiat | — |
| `render.plain_light.exposure_ev` | flottant | 0 ; provenance : les valeurs de la lumière simple sont déjà choisies pour qu'une face blanche vaille environ 0,95 sans exposition (§3.16) | −20 à 20 | EV | scène | immédiat | — |
| `render.helpers.line_width_px` | flottant | 1,5 ; à mesurer (lisibilité à 100 et 200 % d'échelle) | 0,5 à 16 | pixels | utilisateur | immédiat | — |
| `render.helpers.capacity` | entier | 4 096 ; à mesurer (128 Kio sur la carte par vue qui a des aides) | 64 à 16 384 | enregistrements | projet | immédiat | — |
| `render.helpers.circle_segments` | entier | 32 (demande 370) | 8 à 256 | segments | utilisateur | immédiat | — |
| `render.helpers.arrow_shaft` | flottant | 0,8 : la part du corps dans une flèche (demande 370) | 0,1 à 0,95 | — | utilisateur | immédiat | — |
| `render.helpers.arrow_head` | flottant | 4 largeurs de trait (demande 370) | 1 à 16 | — | utilisateur | immédiat | — |
| `render.helpers.softness_px` | flottant | 1 : le bord doux d'un trait (demande 370) | 0,25 à 8 | pixels | utilisateur | immédiat | — |
| `render.helpers.depth_slack` | flottant | 0,0005 : un trait posé sur une surface la recouvre (demande 370) | 0 à 0,01 | — | projet | immédiat | — |
| `render.helpers.grid_sizes` | entier | 5 (grille ajoutée par une commande) | 1 à 8 | tailles | projet | à la grille suivante | — |
| `render.helpers.grid_major` | entier | 10 (grille ajoutée par une commande) | 2 à 100 | cellules | projet | à la grille suivante | — |
| `render.helpers.grid_fade_whole_px` | flottant | 16 ; à mesurer (grille ajoutée par une commande) | 8 à 256 | pixels | projet | à la grille suivante | — |
| `render.helpers.grid_fade_gone_px` | flottant | 4 ; à mesurer (grille ajoutée par une commande) | 2 à 7,5 | pixels | projet | à la grille suivante | — |
| `render.helpers.grid_haze_start` | flottant | 20 ; à mesurer (grille ajoutée par une commande) | 1 à 50 | hauteurs d'œil | projet | à la grille suivante | — |
| `render.helpers.grid_haze_end` | flottant | 60 ; à mesurer (grille ajoutée par une commande) | 51 à 10 000 | hauteurs d'œil | projet | à la grille suivante | — |
| `render.meshlet.max_triangles` | entier | 124 ; à mesurer parmi 64, 96, 124, 128 (`bench/rendu-chemins`, `bench/geometrie-paquets`) | 32 à 128 | triangles | projet | rechargement (les maillages se reconstruisent en fond) | — |
| `render.meshlet.max_vertices` | entier | 64 ; à mesurer (64 ou 128) | 32 à 256 | sommets | projet | rechargement | — |
| `render.meshlet.cone_weight` | flottant | 0,5 ; point de départ (R1.14), à mesurer par `bench/geometrie-paquets` | 0 à 1 | — | projet | rechargement (les maillages se reconstruisent en fond) | — |
| `render.mesh.max_shape_triangles` | entier | 2²⁴ ; deux écrans 4K à un triangle par pixel (R1.15) | 12 (une boîte) à 2³² − 1 | triangles | projet | immédiat (la forme suivante) | — |
| `render.mesh.position_precision_m` | flottant | 0,000 1 ; à mesurer (indice de Trillion3D : 2⁻⁷ cm, environ 0,08 mm) | 10⁻⁶ à 0,01 | m | projet | rechargement | — |
| `render.lod.levels` | entier | 8 ; à mesurer (`geometrie-niveaux`) | 1 à 16 | niveaux | projet | rechargement | — |
| `render.lod.reduction_permille` | entier | 500 ; à mesurer | 100 à 900 | ‰ des triangles | projet | rechargement | — |
| `render.lod.thin_part_weight` | flottant | 1,0 : la disparition d'une partie mince coûte autant d'erreur que l'aire qu'elle couvrait (même unité que l'erreur géométrique de la quadrique), point de départ raisonné ; ajusté sur le corpus des cas minces de Trillion3D (leçon D-4) par `geometrie-niveaux` | 0 à 100 | — | projet | rechargement | — |
| `render.view.always_on` (`render_diag`) | booléen | faux ; un diagnostic : aucune passe d'une vue n'est éteinte (§3.17), pour lever un doute sur un interrupteur | — | — | vue | immédiat | — |
| `render.stats.history_ms` | entier | 2 000 ; provenance : de l'ordre de deux secondes, assez pour couvrir plusieurs points de service et les lectures différées de la carte (plusieurs images de retard) à toute cadence ; à revoir sur l'usage du panneau « Rendu » | 0 à 60 000 | ms | projet, plateforme, utilisateur, session | immédiat | — |
| `render.dense.min_triangles` (géométrie dense, `rendu-hierarchie`) | entier | 16 384 ; en deçà, une centaine de paquets, le choix objet par objet suffit ; à mesurer (`bench/rendu-dense`, scène « beaucoup d'instances ») | 0 à 2³² − 1 | triangles | projet | rechargement (reconstruction en fond) | — |
| `render.dense.group_target` (géométrie dense, `rendu-hierarchie`) | entier | 16 ; indice publié : `partition_size` 16 de l'en-tête `clusterlod` (meshoptimizer, MIT) ; à mesurer | 2 à 64 | paquets | projet | rechargement | — |
| `render.dense.stall_permille` (géométrie dense, `rendu-hierarchie`) | entier | 850 ; indice publié : `simplify_threshold` 0,85 de `clusterlod` ; à mesurer | 500 à 1 000 | ‰ | projet | rechargement | — |
| `render.dense.roots_max_permille` (géométrie dense, `rendu-hierarchie`) | entier | 10 ; une hiérarchie qui ne se réduit pas sous le centième de sa source est mal construite ; à mesurer | 1 à 1 000 | ‰ de la source | projet | rechargement | — |
| `render.dense.normal_error_weight` (géométrie dense, `rendu-hierarchie`) | flottant | 1,0 ; un écart d'angle compte autant que l'écart géométrique qu'il produirait ; borné par la plus longue arête du groupe ; à mesurer (écart d'image et mémoire, `bench/rendu-dense`) | 0 à 16 | — | projet | rechargement | — |
| `render.dense.tree_arity` (géométrie dense, `rendu-hierarchie`) | entier | 32 ; la largeur d'un groupe SIMD sur Apple, NVIDIA et AMD en 32 voies, lue de l'appareil quand G-R1 est là ; à mesurer parmi 8, 16, 32, 64 | 2 à 64 | enfants | projet | rechargement | — |
| `render.dense.build_budget_mib` (géométrie dense, `rendu-hierarchie`) | entier | règle : le quart de la mémoire du système lue au démarrage (DEC-105) | 64 à 2²⁰ | Mio | moteur | la construction suivante | — |
| `render.dense.normal_bits` (géométrie dense, `rendu-hierarchie`) | entier | 16 ; le format validé ; 10 est l'option mesurée | 6 à 16 | bits par axe | projet | rechargement | — |
| `render.dense.tangent_angle_bits` (géométrie dense, `rendu-hierarchie`) | entier | 12 ; repère compact (zeux.io, avril 2026), plus fin que le SNORM de 10 bits ; à mesurer | 6 à 16 | bits | projet | rechargement | — |
| `render.dense.tangents` (géométrie dense, `rendu-hierarchie`) | choix (`stored`, `derived`) | `stored` (quand le maillage les donne) ; le format validé ; `derived` est l'option mesurée | — | — | projet | rechargement | — |
| `render.dense.uv_bits` (géométrie dense, `rendu-hierarchie`) | entier | 16 ; le format validé (16 bits sur la plage du paquet) ; 10 est l'option mesurée | 8 à 16 | bits | projet | rechargement | — |
| `render.dense.hysteresis` (géométrie dense, `rendu-hierarchie`) | flottant | 0,15 ; point de départ ; réglé par `bench/rendu-dense` entre 0 et 0,3 | 0 à 0,5 | fraction | projet | immédiat | — |
| `render.dense.traversal` (géométrie dense, `rendu-hierarchie`) | choix (`auto`, `levels`, `persistent`) | `auto` : la ligne `traversal` de la table, mesurée carte par carte ; `persistent` permis sous toutes les API par l'attente bornée ; sans mesure, `levels` | — | — | appareil | recompilation en fond | — |
| `render.dense.persistent_spin_limit` (géométrie dense, `rendu-hierarchie`) | entier | 64 ; point de départ : quelques centaines de cycles d'attente, de l'ordre du temps d'une poussée d'un autre groupe ; levée là où la garantie de progression est lue ; à mesurer (`bench/rendu-dense` : la part rendue à la forme par tours) | 1 à 65 536 | tours d'attente | appareil | recompilation en fond | — |
| `render.dense.traversal_occlusion` (géométrie dense, `rendu-hierarchie`) | choix (`auto`, `off`, `reject_lists`) | `reject_lists` (G-A) ; `auto` prend la table quand le banc l'a écrite | — | — | appareil, vue | recompilation en fond | — |
| `render.dense.queue_capacity` (géométrie dense, `rendu-hierarchie`) | entier | règle : au moins le nombre de nœuds du plus grand arbre de niveau des maillages enregistrés, et le nombre de nœuds visités à la plus grande vue, avec la marge de `render.scene.headroom_permille` ; grandit au point de service | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — |
| `render.dense.candidate_capacity` (géométrie dense, `rendu-hierarchie`) | entier | règle : au moins le nombre de paquets du plus grand maillage enregistré, et quatre fois `render.cull.visible_capacity` ; grandit au point de service | 2¹⁰ à 2³⁰ | paquets | appareil | point de service | — |
| `render.dense.reject_capacity` (géométrie dense, `rendu-hierarchie`) | entier | règle : `render.dense.queue_capacity` ; le banc publie la part employée | 2¹⁰ à 2³⁰ | entrées | appareil | point de service | — |
| `render.dense.coarse_regions` (géométrie dense, `rendu-hierarchie`) | entier | 256 ; point de départ : un débordement par sous-arbre, rare par construction (point 4.5) ; à mesurer | 0 à 65 536 | régions | appareil | point de service | — |
| `render.dense.resident_bytes_per_pixel` (géométrie dense, `rendu-hierarchie`) | entier | 41 ; le calcul du point 4.7 au format par défaut, tangentes comprises (de 12 à 41 octets par pixel ; 36 sans tangentes) ; à mesurer : la plus petite règle qui tient les budgets d'image et d'arrivée du détail | 1 à 1 024 | octets par pixel | projet, appareil | point de service | une valeur par niveau |
| `render.dense.resident_overflow` (géométrie dense, `rendu-hierarchie`) | choix (`grow`, `coarsen`) | `grow` : garder l'image d'abord (« la beauté prime »), la réserve grandissant par pages dans la limite du budget de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, puis `coarsen`, compté et dit ; `coarsen` garde le budget et montre plus grossier, dit | — | — | projet | point de service | — |
| `render.dense.reserve_page_mib` (géométrie dense, `rendu-hierarchie`) | entier | 64 ; point de départ : quelques milliers de blocs par page, peu de pages pour une réserve de quelques centaines de Mio ; à mesurer (pages ajoutées, place perdue en fin de page) | 4 à 4 096 | Mio | appareil | point de service | — |
| `render.dense.resident_headroom_permille` (géométrie dense, `rendu-hierarchie`) | entier | 200 ; réserve pour le mouvement ; à mesurer | 0 à 2 000 | ‰ | projet | point de service | — |
| `render.dense.resident_budget_mib` (géométrie dense, `rendu-hierarchie`) | entier facultatif | aucun : la règle par pixel ; donné, il la remplace | 16 à 2²⁰ | Mio | projet, appareil | point de service | une valeur par niveau |
| `render.dense.prefetch_permille` (géométrie dense, `rendu-hierarchie`) | entier | 250 ; demander quand l'erreur atteint les trois quarts du seuil ; à mesurer (images d'arrivée contre octets lus) | 0 à 900 | ‰ du seuil | projet | immédiat | — |
| `render.dense.prefetch_ahead_ms` (géométrie dense, `rendu-hierarchie`) | entier | 100 ; la latence d'une lecture et d'une installation ; 0 éteint l'anticipation par le mouvement ; à mesurer | 0 à 2 000 | ms | projet | immédiat | — |
| `render.dense.request_capacity` (géométrie dense, `rendu-hierarchie`) | entier | 4 096 ; quelques centaines de groupes demandés par image en mouvement, avec une marge ; à mesurer ; grandit au point de service | 64 à 2²⁰ | demandes | appareil | point de service | — |
| `render.dense.evict_min_age_images` (géométrie dense, `rendu-hierarchie`) | entier | règle : le retard de lecture de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.13, lu, plus deux | 1 à 1 024 | images | moteur | immédiat | — |
| `render.dense.block_fineness_log2` (géométrie dense, `rendu-hierarchie`) | entier | 4 : 16 sous-classes par octave, la finesse de l'allocateur de `010-carte-graphique/001-gpu-sommaire-et-validation.md` (`SUBDIVISION_BITS`) ; une valeur plus grossière se prend si le banc la montre meilleure (place perdue et temps publiés par `bench/rendu-dense`) ; demande (d) | 0 à 4 (le champ de 16 bits des listes) | log₂ des sous-classes par octave | appareil | création de la réserve (au point de service) | — |
| `render.dense.read_merge_gap_kib` (géométrie dense, `rendu-flux-geometrie`) | entier | 64 ; point de départ : lire jusqu'à 64 Kio de blocs non demandés pour regrouper deux demandes voisines coûte moins qu'une requête de plus ; à mesurer (lectures par image contre octets lus) | 0 à 4 096 | Kio | appareil | immédiat | — |
| `render.dense.metal_chunk_kib` (géométrie dense, `rendu-flux-geometrie`) | entier | 8 ; la taille moyenne d'un groupe sur disque, pour qu'un groupe se lise en ses seuls morceaux ; à mesurer (facteur de lecture et place perdue sur disque) | 4 à 256 | Kio | projet (variante Apple du conteneur) | à la construction suivante | — |
| `render.dense.stream_ms_per_image` (géométrie dense, `rendu-flux-geometrie`) | flottant | règle : le temps qu'il faut pour 16 Mio de format en mémoire par image (le plafond visé), mesuré au démarrage sur un bloc d'essai ; point de départ 24 ms sur le repli par tâches bloquantes, 12 ms ailleurs ; temps **cumulé** de tous les fils de service | 0,1 à 1 000 | ms cumulées par image | appareil | immédiat | — |
| `render.dense.disk_codec` (géométrie dense, `rendu-flux-geometrie`) | choix (`auto`, `none`, `lz4`, `zstd`, `gdeflate`, `metal_lz4`, `metal_lzbitmap`) | `auto` : la couche générale que le banc a choisie, par chemin de plateforme, qui tient les planchers du disque et de l'arrivée du détail (point 4.8) ; sans mesure, `lz4` ; les deux choix `metal_*` sont hors de la liste de T-IO-6, dits ; **`gdeflate` n'est offert qu'après la fusion de `flux-gdeflate`** (f-4) | — | — | projet | à la construction suivante | — |
| `render.dense.micro_raster` (géométrie dense, `rendu-tramage-micro`) | choix (`auto`, `hardware`, `software`) | `auto` : la table ; sans mesure, `hardware` ; `software` prend le plan B sans atomique de 64 bits | — | — | appareil | recompilation en fond | — |
| `render.dense.micro_max_px` (géométrie dense, `rendu-tramage-micro`) | flottant | 16 ; 124 triangles sur un disque de 16 pixels font environ 1,6 pixel par triangle ; à mesurer (`bench-prep-tramage-micro`) | 1 à 128 | pixels | projet, appareil | immédiat | — |
| `render.dense.subpixel_bits` (géométrie dense, `rendu-tramage-micro`) | entier | 8 ; la précision du circuit sous Direct3D ; sous Vulkan, la valeur lue (`subPixelPrecisionBits`) ; sous Metal, non publiée, vérifiée par `no_gap_between_soft_and_hard_clusters` | 4 à 12 | bits | moteur | recompilation en fond | — |
| `render.dense.soft_clear` (géométrie dense, `rendu-tramage-micro`) | choix (`auto`, `full`, `tiles`) | `auto` : la table ; sans mesure, `full` | — | — | appareil | recompilation en fond | — |
| `render.dense.soft_clear_tile_px` (géométrie dense, `rendu-tramage-micro`) | entier | 8 ; une carte de 1 bit pour 64 pixels (21 Kio à 4 112 × 2 658) ; à mesurer | 4 à 64 | pixels | appareil | recompilation en fond | — |

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille de l'en-tête de paquet | 64 octets | version du format (`MESHLET_FORMAT_VERSION`), partagé avec la cuisson de P4 et P10 |
| triangles par paquet, borne dure | 128 | invariant de structure : 7 bits du tampon de visibilité |
| sommets par paquet, borne dure | 256 | invariant de structure : indice local sur 8 bits |
| place « aucune » | `u32::MAX` | invariant de structure de la table entité → place |
| taille de `DrawDelta` | 64 octets | format du canal, généré d'une source (§3.4 : la somme de ses champs) |
| taille de la fiche fixe (`InstanceRecord`) | 32 octets | format de la carte, généré d'une source (§3.5) ; c'est elle qu'un changement de matière ou de maillage envoie |
| taille de `TransformRecord` | 64 octets | format de `002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| répartition des bits de la charge utile | déduite de `render.meshlet.max_triangles` ; 7 bits fixes jusqu'à `rendu-chemins` (§3.14) | invariant de structure déduit d'un réglage, dit à la compilation de la vue |
| « aucun groupe », `NO_GROUP` (géométrie dense) | `u32::MAX` | invariant de structure du champ `group` de l'en-tête et des origines |
| tailles de `MeshletGroup` et de `TreeNode`, répartition d'une référence (géométrie dense) | 32, 48 octets ; 16 bits | formats générés d'une source, versionnés par `MESHLET_FORMAT_VERSION` |

### Dans l'éditeur

Avant P3c la section n'est pas exigée ; elle est remplie parce que le renderer est sur le chemin de la
vue 3D de P3b.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| la première scène du rendu (`examples/p3-premiere-scene`) lancée depuis l'éditeur, en volet ou dans sa fenêtre, avant la vue 3D (E-R1) | ligne du calibreur | `t3dd_editor` (`calibrator.rs`, lot `calibreur-apercu`) | le temps 2b « Première scène du rendu » de `calibreur-apercu` | `render.status`, `render.scene.get`, `render.view.set` (par le lien de l'enfant) |
| la vue 3D sur le rendu du moteur, composée sans copie, la grille et les poignées en aides | outil de la vue 3D | `t3dd_editor` (`view.rs`, `009-editeur/009-editeur-sommaire-et-validation.md` pas 10) | `editeur-vue-rendu` | `render.view.open`, `render.view.set`, `render.view.close`, `render.helpers.*` |
| les lignes de `RenderedMesh` dans l'inspecteur (maillage, teinte, calques, drapeaux, indication de mouvement, niveau, distance) | lignes d'inspecteur (réflexion) | `t3dd_editor` | P3b (l'inspecteur tiré de la réflexion) | `component.set` |
| le menu de diagnostic de la vue (visibilité, paquets, instances, blocs, pyramide, vitesse, niveau, mobiles) et « figer l'élimination » | vue de diagnostic | `t3dd_editor` | `editeur-rendu-diagnostic` | `render.debug.view`, `render.cull.freeze` |
| désigner un objet au clic, sélection par rectangle (T-EDI-7) | outil de la vue 3D | `t3dd_editor` | P3b (sélection), sur `rendu-designation` | `render.view.pick`, `render.view.pick_rect` |
| le panneau « Rendu » : comptes de la scène, statistiques d'élimination par vue, table de politique et le bouton qui la mesure, mémoire | panneau | `t3dd_editor` | `editeur-rendu-diagnostic` | `render.status`, `render.scene.get`, `render.cull.read`, `render.policy.*`, `render.stats.read` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes du tableau
ci-dessus.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Fils des triangles** | montrer les arêtes des triangles | à la demande | personne | oui | tout | spec 014 (issue 331) |
| **Coût de la matière et des recouvrements** | colorer selon le coût d'un point de l'image | à la demande | personne | oui | tout | spec 014 (issue 331) |
| **Couleur par niveau de détail** | colorer chaque objet, groupe ou maquette lointaine selon son niveau | à la demande | personne | oui | tout | spec 014 (issue 331) |
| **Données de l'image** | montrer couleur, relief, brillance, profondeur ou une autre donnée | à la demande | personne | oui | tout | spec 014 (issue 331) |
| **Niveau de détail forcé** | choisir le niveau de détail montré, ou le laisser automatique | auto | personne | oui | tout | spec 014 (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Objets fixes** | montrer ou cacher les objets fixes et leurs répétitions | montrés | personne | oui | tout | spec 014 (issue 332) |
| **Transparence** | montrer ou cacher les objets transparents | montrés | personne | oui | tout | spec 014 (issue 332) |
| **Déformation à travers le verre** | montrer ou cacher la réfraction | montrée | personne | oui | tout | spec 014 (issue 332) |
| **Détail automatique** | allumer ou éteindre le changement de niveau de détail | allumé | personne | oui | tout | spec 014 (issue 332) |
| **Objets trop loin** | montrer aussi les objets cachés par la distance | non | personne | oui | tout | spec 014 (issue 332) |
| **Objets masqués** | montrer aussi les objets cachés par d'autres | non | personne | oui | tout | spec 014 (issue 332) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Distance du plan proche** `render.view.near_m` | choisir la plus petite distance dessinée | 0,1 m | projet, scène | oui | le code prend 0,05 m, 0,1 m est exigé ; il manque la portée scène | spec 014 (issue 338) |

### Rendu, lumière et image

**But (issue 341), à prouver par un essai** : La personne choisit comment la scène se dessine et s'éclaire. Une technique éteinte ne coûte rien.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Ordre du rendu** | éclairer après avoir rassemblé la surface, ou pendant le dessin | après | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Précision des données de surface** | choisir la place prise par point | moyenne | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Profondeur dessinée d'abord** | choisir quand dessiner la profondeur en premier | auto | projet | oui | tout | spec 014 (issue 341) |
| **Vitesse des objets** | choisir à quel moment écrire le mouvement des objets | auto | projet | oui | tout | spec 014 (issue 341) |
| **Dessin à taux variable** | dessiner moins finement les zones peu visibles | si la carte le permet | projet, plateforme | oui | tout | spec 014, 015 (issue 341) |
| **Contours et masques d'objets** | écrire une image de masque pour des effets | à la demande | projet | oui | tout | spec 014 (issue 341) |
| **Plan de coupe pour tout** | couper la scène par un plan, pour un miroir | non | projet | oui | tout | spec 014 (issue 341) |
| **Objets cachés par d'autres** | ne pas dessiner ce qui est caché | oui | projet | oui | tout | spec 014 (issue 341) |
| **Finesse du tri des objets cachés** | choisir les seuils de caméra, de taille et de durée | auto | projet | oui | tout | spec 014 (issue 341) |
| **Passage doux entre détails** | mêler deux niveaux de détail | oui | projet | oui | tout | spec 014 (issue 341) |
| **Données de forme inversées** | garder une copie pour dessiner l'envers plus vite | oui | projet | oui | tout | spec 014 (issue 341) |
| **Transparence sans tri** | allumer le tri par point | non | projet | oui | tout | spec 014, 024 (issue 341) |
| **Tri des objets transparents** | trier par distance, par profondeur ou par axe | distance | projet | oui | tout | spec 014 (issue 341) |
| **Transparence dessinée à part** | garder nets les objets transparents devant un flou | oui | projet | oui | tout | spec 014 (issue 341) |
| **Lumières et ombres sur le verre** | choisir ce que reçoit un objet transparent | lampes simples | projet | oui | tout | spec 014 (issue 341) |
| **Peau et corps, valeurs avancées** | choisir niveau, mémoire et calcul sur la carte | selon le palier | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Objets répétés, valeurs avancées** | choisir groupement, tri et mise à jour | auto | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Objets cachés, valeurs avancées** | choisir méthode, seuils et cadence | auto | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Dessins regroupés, valeurs avancées** | choisir regroupement et calcul en parallèle | auto | plateforme | oui | tout | spec 014 (issue 341) |
| **Formes déformées par le vent, une courbe ou un champ** | choisir portée et cadence | moyenne | projet, plateforme | oui | tout | (issue 341) |
| **Transparence, valeurs avancées** | choisir finesse, éclairage, tri et déformation | selon le palier | projet, scène, plateforme | oui | tout | spec 014 (issue 341) |
| **Marques collées, valeurs avancées** | choisir distance, fondu et nombre | auto | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Dessin à taux variable, valeurs avancées** | choisir passes admises, seuil et aperçu | éteint | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Caméra au premier plan et vue sans fuite** | régler champ des bras, vue parallèle et plan proche | éteints | projet, scène | oui | tout | spec 014 (issue 341) |
| **Vue capturée dans une texture** | choisir finesse, cadence et effets admis | moyenne | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Rendu sur téléphone, valeurs avancées** | choisir finesse, ombres, effets et tuiles | selon l'appareil | projet, plateforme | oui | tout | spec 014 (issue 341) |
| **Rendu, valeurs avancées restantes** | ouvrir chaque borne utile du dessin dans une partie avancée | livrées | projet, plateforme | oui | tout | spec 014 (issue 341) |

### Paliers de qualité et appareils

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Déformation par palier** | choisir la qualité de la réfraction | par palier | projet, personne | oui | tout | spec 014, 024 (issue 342) |
| **Lumière sur le verre par palier** | choisir taille et adoucissement du volume de lumière | par palier | projet, personne | oui | tout | spec 014 (issue 342) |
| **Objets cachés par palier** | choisir la méthode du tri | par palier | projet, personne, plateforme | oui | tout | spec 014 (issue 342) |

### Terrain, eau et végétation

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Rendu de l'eau** | choisir ombre de nuage, motifs, profondeur et mouvement | auto | projet | oui | tout | spec 014 (issue 350) |

### Modélisation, peinture et outils de forme

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Nuages de points dessinés** | choisir dessin rapide, lissage et rayons | rapide | projet | oui | tout | (issue 361) |
