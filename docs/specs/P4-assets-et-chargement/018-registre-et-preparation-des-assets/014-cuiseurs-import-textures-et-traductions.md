# registre et cuisson — 3.39 à 3.50 : import, textures, maillages, scènes, sons, polices, traductions, vignettes
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

### 3.39 L'import : un seul chemin, hors processus (EX-39, EX-41, Q-20, DEC-328, AST-F21, AST-F22)

**Un seul chemin** (DEC-328). Un import est une suite d'actions de la cuisson, de sorte `import` :

| Pas | Où | Entrées | Sorties |
|-----|----|---------|---------|
| `scan_dependencies` | importeur `t3dd-import` | octets de la source | liste des fichiers liés (URI relatives d'un glTF, textures d'un FBX, sous-couches d'un USD) ; aucun gros volume lu |
| `translate` | importeur | octets de la source et des fichiers liés demandés | **graphe neutre** (§3.40), sans gros volumes |
| `extract_payload` (un par nœud qui en a) | importeur | source, graphe, rang du nœud | charge brute : `MeshData` (forme de `t3dd_geometry`), image décodée (RGBA, 8, 16 bits ou demi-flottants), échantillons PCM |
| `plan_products` | service (pur, sans bibliothèque tierce) | graphe, recette (§3.40) | liste des produits : sorte, identité (tirée une fois et écrite dans le fichier d'identité), réglages, nœuds lus |

- **Deux phases** pour les dépendances (Frostbite, `004-…` §6.3) : `scan_dependencies` déclare, puis
  `translate` lit ce qu'on lui donne. Une dépendance découverte plus tard suspend l'action (§3.20 de la
  partie 012).
- **Importeurs à part, toujours** (EX-41) : un fichier corrompu emporte l'importeur, jamais l'éditeur ;
  le travail rend `import.translator_crashed {source, exit_code}` ; un autre importeur reprend les
  imports suivants. Nombre : `import.workers.count` (défaut `auto`, 25 % des cœurs, au moins 1).
- **Aucune étape sur un fil de l'éditeur** (`AST-F10`, `AST-F20`) : l'éditeur ne voit que des
  événements et des sorties.
- **Messages typés** (CL-32) : chaque refus est un code nommé avec ses données (`import.unsupported_format`,
  `import.file_locked`, `import.name_taken`, `import.already_importing`, `import.translator_crashed`,
  `import.dependency_missing {uri}`) ; un refus n'arrête pas les autres fichiers d'un lot.
- **Annulation** : `job.cancel` du travail d'import ; les actions non commencées sont retirées ; une
  action en cours finit ou s'arrête au pas suivant ; rien n'est écrit dans le projet tant que l'import
  n'est pas fini (§3.41).

**Formats de la première version**, chacun une réalisation de `Translator` (trait objet) :

| Format | Bibliothèque | Licence | Remarque |
|--------|--------------|---------|----------|
| PNG | `png` 0.18.1 (clé existante) ou `zune-png` 0.5.3 : le banc `bench/import-isole` choisit | MIT OU Apache-2.0 (et Zlib) | — |
| JPEG | `zune-jpeg` 0.5.17 | MIT OU Apache-2.0 OU Zlib | — |
| OpenEXR | `exr` 1.74.3 | BSD-3-Clause | sans `unsafe` (description de la crate) |
| KTX2, DDS | `ktx2` 0.5.0 (clé existante), `ddsfile` 0.6.0 | Apache-2.0 ; MIT | blocs déjà compressés : gardés tels quels si le format est celui du profil, sinon décodés et réencodés |
| glTF 2.0 (`.gltf`, `.glb`) | `gltf` 1.4.1 (clé existante) | MIT OU Apache-2.0 | T-CAO-1 |
| FBX | `fbx-rs` 0.1.4 (Rust pur, « vérifié contre ufbx ») | MIT OU Apache-2.0 | aucune frontière, aucun `unsafe` chez nous (DEC-083) ; repère de vitesse publié : ufbx, 6,8 s contre 159 s pour le SDK propriétaire sur 2 Go (banc tiers, `005-…` §6) |
| OBJ | `tobj` 4.0.5 | MIT | — |
| USD (`.usda`, `.usdc`, `.usdz`) | `openusd` 0.9.0 | MIT | T-CAO-1 ; sans l'option de mappage (DEC-336) |
| Alembic (`.abc`, conteneur Ogawa) | **lecteur à nous, en Rust**, dans `t3dd_import` (§3.39.1) | — (notre code) | aucune frontière, aucun `unsafe` (DEC-083) ; la bibliothèque Alembic 1.8.13 (BSD-3-Clause) sert seulement d'**outil de test externe**, jamais liée |
| WAV, FLAC | `hound` 3.5.1, `claxon` 0.4.3 | Apache-2.0 | `symphonia` refusée (MPL-2.0) |
| TTF, OTF | `skrifa` (clé existante, `=0.49.0`) | MIT OU Apache-2.0 | lecture des tables seulement |
| Fluent (`.ftl`) | lecteur de T-UI-10 (`t3dd_ui`) | — | traductions (§3.48) |

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc ou essai |
|--------------------------------|--------------|--------------|---------------|
| deux chemins d'import, interrupteurs par format (`AST-F21`) | un seul chemin | un résultat ne dépend pas d'un interrupteur | revue |
| bibliothèque FBX dans le processus de l'éditeur, panne fatale non rattrapée (`AST-F22`) | importeur à part, `fbx-rs` en Rust pur | panne isolée ; import plus court | `translator_crash_leaves_editor_running` ; `bench/import-isole` |
| création de chaque asset par une tâche sur le fil de jeu, puis une autre (`AST-F20`) | aucun pas sur un fil de l'éditeur | éditeur sans saccade pendant 10³ assets | `bench/import-isole` : 0 image de l'éditeur au-delà de sa cible attribuable à l'import |
| moitié des travailleurs pour l'import | 25 % des cœurs (Unity), réglable | cœurs laissés à l'éditeur et à la cuisson | `bench/import-isole` |

### 3.39.1 L'import Alembic : cache de géométrie, maillage à peau, cheveux

**Le choix du lecteur**, après recherche du 2026-12-19 (crates.io, GitHub) :

| Voie | Licence | État | Verdict |
|---|---|---|---|
| `ogawa-rs` 0.4.0 | MIT OU Apache-2.0 | dernière version le 2023-04-14 ; « lecture de base et lecture partielle des courbes » (sa description) | rejetée : ne lit ni maillages ni transformations |
| crate `alembic` 0.1.0 | BSD-3-Clause | coquille vide (« placeholder ») | rejetée |
| bibliothèque Alembic en C++ (1.8.13, 2026-12-12, <https://github.com/alembic/alembic>) par une crate-frontière compilée par `cc` (DEC-344) | BSD-3-Clause (fichier `LICENSE.txt`), dans la liste blanche ; tire Imath (BSD-3-Clause) | mûre, la référence du format | rejetée pour l'import : une voie sans `unsafe` existe, il faut l'écrire (DEC-083) ; **gardée comme outil de test externe**, jamais liée, comme `libharfbuzz-gpu` pour l'interface (DEC-360) |
| **lecteur à nous en Rust**, Ogawa seul | notre code | à écrire : Ogawa est un conteneur simple (groupes et blocs de données à décalages), les schémas d'Alembic se posent dessus | **retenue** |

- **Ogawa seul.** L'ancien conteneur HDF5 est refusé avec un code lisible
  (`import.alembic_hdf5_unsupported`) : la personne réexporte en Ogawa, le défaut des outils depuis 2013.
- **Schémas lus** : transformations (`Xform`), maillages polygonaux et subdivisés (`PolyMesh`, `SubD`),
  courbes (`Curves`), points (`Points`), caméras, paramètres de géométrie (normales, coordonnées de
  texture, couleurs, `arbGeomParams`), échantillonnage du temps (uniforme, cyclique, irrégulier).
- **Lecture par plages.** `translate` ne lit que l'arbre des objets et l'en-tête des échantillons ;
  `extract_payload` lit les échantillons d'une plage d'images, par blocs, jamais le fichier entier en
  mémoire. Un cache de plusieurs gigaoctets s'importe à mémoire bornée (`cook.workers.memory_max_bytes`).
- **Oracle de test.** `abcls` et `abcecho` de la bibliothèque C++, lancés là où ils sont installés,
  donnent l'arbre et les comptes d'échantillons ; l'essai `alembic_import_matches_reference_tool` compare
  notre lecture sur un corpus public. Sans l'outil, l'essai est sauté et le dit.

**Ce que l'import produit**, selon la valeur de recette `as` (§3.51) :

| `as` | Quand | Produits | Cuiseur |
|---|---|---|---|
| `geometry_cache` (défaut pour un maillage animé) | toute topologie, constante ou variable | sorte `geometry_cache` : positions (et normales si présentes) par image, topologie par plage où elle ne change pas | le cuiseur compressé (quantification, prédiction entre images) est au design de l'animation (P6, `019-animation`) ; d'ici là, la sorte `geometry_cache` écrit les échantillons en flottants bruts, une plage d'images par étendue de la borne F-6 (≤ 256 Kio décodés), comme le son écrit du PCM jusqu'au cuiseur de l'audio (§3.46) |
| `static_mesh` | un maillage figé | sorte `mesh` (§3.44), à l'image `static_frame` | `t3dd_geometry` |
| `skinned` | topologie constante | sortes `mesh`, `skeleton`, `animation` : des os et des poids **ajustés** à la déformation par la décomposition en peau lisse à os rigides (Le et Deng, « Smooth Skinning Decomposition with Rigid Bones », SIGGRAPH Asia 2012, <https://graphics.cs.uh.edu/ble/papers/2012sa-ssdr/index.html>), écrite en Rust | pas `skin_decompose` du cuiseur `mesh`, dans un travailleur ; classe `Tolerant { reason: "itérations en flottants" }` jusqu'à ce que `bench/cuisson-reproductibilite` montre l'identité |
| `hair` | courbes (`Curves`) | sorte `hair_curves` : points, largeurs, guides, attributs par courbe et par point | le cuiseur des cheveux est au design qui les dessinera (pas encore écrit) ; d'ici là, données brutes par étendues |

- **Mieux que la voie « squelette » de l'app de référence.** Elle convertit un cache en maillage à
  squelette par une analyse en composantes principales : des formes de base gardées en cibles de
  morphose. Nous ajustons de vrais os : la mémoire ne croît pas avec le nombre de formes, et le résultat
  se joue par le chemin des personnages animés. La référence de l'algorithme est Dem Bones d'Electronic
  Arts (BSD-3-Clause, <https://github.com/electronicarts/dem-bones>), lue, pas liée. Brevet relevé le
  2026-12-19 : US 9,928,663 B2 (Technische Universiteit Delft, optimisation d'articulations par
  échantillonnage de poses), **éteint faute de paiement** (Google Patents) ; aucun autre relevé, le conseil
  relit avant le lot (DEC-332).
- **Nombre d'os et erreur.** Valeurs de recette `skin_bones_max` et `skin_error_mm` (§3.51) ;
  le rapport de l'asset (`cook.report`) publie l'erreur atteinte.
- **Codes** (§3.53) : `import.alembic_hdf5_unsupported`, `import.alembic_topology_varies` (demande
  `skinned` ou `static_mesh` sur une topologie variable : la recette repasse à `geometry_cache`).
- **Banc** `bench/import-alembic` : un cache public de 2 Gio et un groom public ; temps d'import, pic
  mémoire, images de l'éditeur au-delà de sa cible ; erreur de `skinned` contre le cache ; même fichier
  importé dans l'app de référence sur la même machine.

### 3.40 Le graphe neutre et la recette (Q-19, EX-39, EX-40, DEC-328)

**Le graphe neutre** (`NeutralGraph`) : nœuds (`ImportNodeId` : 64 bits, empreinte du chemin du nœud
dans la source, stable d'un import à l'autre tant que le nœud garde son nom et sa place), sorte
(`ImportNodeKind` : scène, maillage, matière, texture, squelette, animation, caméra, lumière, son,
police, table de textes), attributs typés (`ImportAttribute` : clé `NameKey`, valeur de la réflexion),
liens (parent, emplacement de matière, os), et pour les gros volumes une **désignation** (`PayloadRef`),
jamais les octets.

- **Gardé avec l'asset** (DEC-328) : écrit à côté de la source, `<source>.t3dd-graph` (binaire `rkyv`
  validé, déterministe, quelques Kio à quelques centaines de Kio), son empreinte dans le fichier
  d'identité. Il sert à **réimporter sans relire la source** quand seule la recette change, et à
  comparer avec les retouches de la personne. Il est aussi une sortie du magasin (clé : source,
  empreinte de l'importeur, réglages de traduction) : un clone neuf du projet le reconstruit si le
  fichier gardé manque.
- **La recette** (`ImportRecipe`, section `[recipe]` du fichier d'identité) : l'importeur, ses réglages
  (espace de couleurs, axes, unités, échelle), la pile d'étapes de recette et leurs réglages, les
  valeurs changées à la main par produit (`manual`). Texte lisible (EX-40).
- **Les étapes de recette** (`ImportRecipeStep`, trait objet, en Rust, enregistrées par les modules ;
  aucun script, D9) : pures, elles lisent le graphe et rendent des produits (sorte, nœuds, réglages).
  Ordre : la pile du projet par format (`import.recipe.<format>`), puis par sorte de produit. Une
  étape est une entrée de la clé de `plan_products` (empreinte de son code, §3.19 de la partie 012).

### 3.41 Le réimport (EX-40, EX-20)

- **Déclencheur** : l'empreinte de la source diffère de celle du fichier d'identité (jamais une date
  seule, EX-20) ; ou `import.reimport {asset, strategy?}`.
- **Stratégies** (`reimport`) : `source_only` (ne changer que les données ; garder produits et réglages),
  `apply_all` (rejouer la recette, écraser les valeurs à la main), `keep_manual` (défaut : rejouer la
  recette, sauf les valeurs de `manual`).
- **Produits** : un nœud dont l'`ImportNodeId` existe garde son identité ; un nœud neuf reçoit une
  identité neuve ; un nœud disparu laisse son produit `orphan` (jamais supprimé sans commande :
  `asset.delete`).
- **Tout ou rien** : le service écrit le nouveau fichier d'identité et le nouveau graphe gardé en
  fichiers temporaires, puis les renomme ensemble à la fin ; un réimport qui échoue ne touche rien
  (les sorties d'actions sont dans le magasin, adressées par contenu : rien à défaire).
- **Pas de réimport en cascade** : une texture inchangée citée par un glTF changé n'est ni réimportée ni
  réencodée (coupure précoce ; défaut relevé chez Godot, `004-…` §3).

### 3.42 Les textures : trois niveaux (DEC-332, T-IO-7)

DEC-332 : « trois niveaux : aperçu sur GPU, rapide, final en fond ».

| Niveau | Qui encode | Quand | Durée visée (à mesurer, `bench/encodeurs-textures`) | Partagé ? |
|--------|-----------|-------|-----------------------------------------------------|:---:|
| `preview` (N0) | **la carte**, encodeur à nous en Slang, **à mode fixe** (aucun choix de mode par modèle d'erreur : §8 de la tête, « Brevets cherchés ») : BC7 mode 6 (mode 5 avec opacité), extrémités sur l'axe principal et un affinage ; BC4, BC5 par extrémités min-max ; ASTC 4×4 une partition, un plan | tout de suite, à l'import ou au changement | une à quelques ms pour 1024² (bancs tiers : 0,147 ms sur RTX 4070, 1 ms sur M1 Max, `005-…` §3) | non : local, jetable |
| `fast` (N1) | processeur : `intel_tex_2` profil rapide (BC7), `rgbcx` (BC4, BC5), astcenc préréglage `fast`, sans RDO | en fond, après N0 | secondes par texture 4K | oui si `identical` (`cook.team_cache.share_fast`, défaut faux) |
| `final` (N2) | processeur : BC7 lent (`bc7e` ou `intel_tex_2` lent, le banc choisit) + RDO de `bc7enc_rdo` ; astcenc `thorough` + LZ-RDO | en fond (`cook.texture.background_final`, défaut vrai), et toujours pour une livraison | secondes à minutes par texture 4K | oui |

- **La clé contient le niveau** ; l'éditeur prend toujours **le meilleur niveau prêt** et ne l'attend
  jamais ; le navigateur et l'inspecteur affichent le niveau (« aperçu », « rapide », « final ») :
  l'aspect ne change jamais en silence (`005-…` §1).
- **Un changement de source** remplace aussitôt le niveau affiché par N0, puis N1, puis N2.
- **Sans carte de calcul**, N0 est bloqué et dit ; N1 vient d'abord.
- **Une livraison** exige N2 pour toute texture (`cook.release.texture_level = final`).

| L'app de référence fait (`005-…` §1) | Nous faisons | Gain attendu | Banc |
|--------------------------------------|--------------|--------------|------|
| « Fast » sur le processeur pour l'éditeur, « Final » avec Oodle à la cuisson ; un asset modifié repasse en « Fast » et change d'aspect en silence | aperçu sur la carte en ms, puis rapide, puis final en fond ; niveau affiché | texture visible plus tôt ; aucun changement silencieux | `bench/encodeurs-textures` : délai « source enregistrée → N0 à l'écran » sur Metal |
| Oodle Texture fermé, sans ASTC | encodeurs ouverts ; ASTC avec RDO | aucune dépendance fermée ; même qualité à taille égale (à mesurer) | `bench/encodeurs-textures` : FLIP, PSNR, taille après zstd |
| RDO éteint par défaut, compromis à 30 (flux 4) | RDO allumé en `final` : `cook.texture.bc_rdo_lambda` (défaut 1,0 en couleur, 0,5 en normales, échelle de `bc7enc_rdo`) et `cook.texture.astc_rdo_lambda` (défaut 20 en couleur, 10 en normales, conseil des auteurs d'astc-encoder, §8 de la tête ★) | disque plus petit | `bench/encodeurs-textures` |

### 3.43 Les formats par profil et les mips (DEC-334)

| Usage (recette) | PC et consoles (profils `windows-d3d12`, `linux-vulkan`, consoles) | Apple et mobiles (`macos-metal`, `ios-metal`, `android-vulkan`) |
|-----------------|--------------------------------------------------|---------------------------------------------|
| couleur (sRGB), couleur et opacité | BC7 | ASTC (bloc `cook.texture.astc_block_color`, défaut 6×6 ; à mesurer) |
| normales (deux canaux) | BC5 | ASTC 4×4 (deux canaux, mode L+A) |
| un canal (masque, rugosité) | BC4 | ASTC 4×4 ou 6×6 (un canal) |
| HDR (ciel, lumière) | BC6H par `intel_tex_2` (DEC-344) | ASTC HDR par astcenc (DEC-344), sans RDO (le RDO d'astcenc est LDR seulement) |
| interface (petites images, glyphes) | BC7 ou sans compression sous `cook.texture.uncompressed_max_texels` | idem en ASTC 4×4 |

- **Mips** : filtre de Kaiser en espace linéaire (`cook.texture.mip_filter`, défaut `kaiser`, en Rust,
  `libm`) ; les normales renormalisées ; la couverture d'opacité gardée par niveau pour les textures
  détourées (`cook.texture.preserve_coverage`).
- **Taille maximale** : `cook.texture.max_size` par profil (défaut 8 192), surchargeable par recette.
- **Aucune compression neuronale** (DEC-332, DEC-334).

#### 3.43.1 Les mips en tuiles : le chemin éparse de 017 et la réserve des textures virtuelles (DEC-334)

DEC-334 veut « des textures virtuelles pour la mémoire résidente » ; 017 monte un mip **droit dans des
tuiles** d'une texture éparse (017, partie 012 §3.29). La cuisson écrit donc les mips diffusés **dans
l'ordre des tuiles** :

- **Forme d'une tuile** : la tuile standard de 64 Kio du profil, déclarée par le profil de plateforme
  (`PlatformProfile::sparse_tile`) : pour un format à blocs de 16 octets (BC5, BC6H, BC7, ASTC), 4 096
  blocs, soit 256 × 256 texels en blocs 4×4 ; pour un format à blocs de 8 octets (BC4), 512 × 256
  texels (formes standard de Direct3D 12 et de Vulkan) ; ASTC 6×6 : la forme que le profil lit dans sa
  table `[à vérifier par le lot registre-cuisson-textures : forme de la tuile éparse standard de l'ASTC 6×6 sous Vulkan et sous
  Metal ; Metal donne aussi des tuiles de 16 Kio sur Apple ; une étendue en couvre au plus quatre (F-6)]`.
- **Disposition** : un mip plus grand qu'une tuile est rangé **tuile après tuile** (tuiles par lignes,
  blocs d'une tuile par lignes) et découpé en **plusieurs étendues de 1 à 4 tuiles** chacune : une tuile
  = un bloc logique de 64 Kio (T-IO-6), donc une étendue ≤ 256 Kio décodés (F-6 de 017) ; chaque étendue
  est une trame zstd (DEC-329) ; `blocks` = nombre de tuiles de l'étendue, `first_tile` = rang de sa
  première tuile dans le mip, `level` = le mip (partie 013, §3.32). Exemple : le mip 0 d'une texture
  4 096² en BC7 compte 256 tuiles, soit 64 étendues. Une étendue se lit et se décode seule, droit dans
  ses pages (`cook.texture.tiles_per_extent`, défaut 4, fixé par le banc des codecs de 017).
- **Queue de mips** : les mips plus petits qu'une tuile (pour une texture en tuiles, cette règle
  l'emporte sur `cook.texture.inline_max_texels`) sont rangés ensemble dans une étendue en ligne,
  comme la queue que le matériel ne découpe pas.
- **Bords** : un mip qui ne remplit pas sa dernière tuile est complété par répétition du dernier bloc
  (octets fixés : reproductibilité) ; `mem_bytes` compte la tuile entière.
- **Réserve pour la table de pages** (textures virtuelles, P10) : la table du conteneur garde une section
  réservée `vt_pages` (§3.30 de la partie 013), vide en P4 ; une recette marquée `virtual` (`cook.texture.virtual`,
  défaut faux) écrira plus tard ses pages avec bordure dans cette section, sans nouvelle version du format
  pour les autres textures. Le code de la table de pages reste au design des textures virtuelles (P10).

### 3.44 Les maillages (brief P4, `014-rendu-de-la-scene` §3.7)

Le cuiseur `mesh` **appelle** `t3dd_geometry`, qui existe déjà (paquets de triangles, simplificateur
à nous, chaîne de niveaux, hiérarchie de la géométrie dense, codage de disque) :

| Pas | Entrées | Sortie |
|-----|---------|--------|
| `build` | `MeshData` (charge du graphe), réglages de la recette (`render.mesh.*`, `render.meshlet.*`, nombre de niveaux, erreur par niveau, arêtes verrouillées) | `BuiltMesh` sérialisé (`rkyv`) |
| `build_dense` (si la recette le demande) | idem | la hiérarchie et ses groupes au format de la géométrie dense (DEC-320) |
| `assemble_package` | sorties ci-dessus, matières (identités) | le paquet |

- Les réglages du simplificateur entrent dans la clé : changer un seuil ne recuit que les maillages
  qui le lisent (brief P4).
- **Sources triangulées gardées** : la charge `MeshData` reste dans le magasin, épinglée pour l'export
  web (brief P4) ; `cook.output.get {asset, step: "extract_payload"}` la rend.
- Classe `identical` : `t3dd_geometry` calcule en Rust sans transcendantes de la plateforme
  (`t3dd_math`) `[à vérifier par le lot registre-cuisson-maillages : relire que t3dd_geometry n'appelle aucune fonction transcendante
  de std ; sinon demande à son design de passer par libm]`.

### 3.45 Les scènes (brief P4, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.12, §3.17, T-DOC-7)

- **Entrée** : la forme résolue (`resolve` de `t3dd_scene`, dans le travailleur) : à plat, à jour,
  déterministe, ses dépendances, une empreinte par objet (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.17).
- **Clé** : celle de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.12 (empreinte du fichier, formes et versions des types, version du
  format) est contenue dans la trace : `Source` (document et inclusions), `Kind` (table des types gelée).
- **Incrémental par objet** : une scène de plus de `cook.scene.chunk_objects` objets (défaut 4 096) se
  cuit par tranches d'objets voisins dans l'ordre du document ; une tranche dont les empreintes d'objets
  n'ont pas changé est servie du magasin.
- **Format cuit** : choisi par `bench/cuisson-formats` entre blocs bruts alignés, `rkyv`, `bitcode`,
  `wincode`, `postcard` sur de vraies scènes résolues (T-DOC-7, DEC-154) ; **`rkyv` validé** en défaut
  jusqu'au verdict.
- **Liens** : chaque `AssetRef` devient un lien `hard` du paquet (dans la clôture) ; une référence
  marquée souple, un lien `soft`.
- **Cache de la forme décodée** (attendu de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) : la scène cuite **est** ce cache ;
  `scene.open {mode: "play"}` d'un hôte de développement la lit par `cook.output.get` (demande au §2.8 de
  la partie 009).

### 3.46 Les sons (EX-35, Q-23, DEC-329, T-AUD-5)

- **Codec** : le codeur (Opus pour la musique et les voix, PCM ou codec court pour les impacts, T-AUD-5)
  est au design audio (P6) ; ce design écrit les **morceaux** et leur place. Jusqu'au cuiseur de l'audio,
  la sorte `sound` écrit du PCM 16 bits.
- **Morceaux** : premier morceau de la plus petite taille que le décodeur sait lire seul, puis morceaux
  de `cook.sound.chunk_max_bytes` au plus (défaut 256 Kio : la borne de F-6, une étendue zstd ≤ 256 Kio décodés, soit un morceau par étendue ; à affiner par banc),
  coupés aux frontières de trames du codec (pour l'Opus, les limites de paquets Opus, demande de `020-audio`) ; au-delà de `cook.sound.chunk_warn` morceaux (défaut 32),
  un avertissement.
- **Premier morceau dans le paquet par défaut** (DEC-329) : `cook.sound.first_chunk_inline_ms` par profil
  (défaut 500 ms de son, à mesurer) ; aucune lecture du disque au premier déclenchement.
- Le cache de lecture (au moins 32 voix) est à 017 (`stream.sound.min_voices`).
- **Fiche cuite d'un son** (demande de `020-audio`) : sa forme de lecture, sa tête décodée et ses
  descripteurs de sonie vivent dans l'étendue d'en-tête du paquet, en ligne, comme donnée riche de la
  sorte `sound` ; leurs champs sont écrits par le cuiseur de l'audio (lot `audio-cuisson`), qui reprend
  le `KindId` `sound` avec une empreinte de code neuve : tous les sons se recuisent alors, une fois.

### 3.47 Les polices et les images d'interface (EX-37, brief P4)

- Une face est une charge : **en ligne** si `font.load_policy = inline` (défaut pour les faces de moins
  de `cook.font.inline_max_bytes`, défaut 256 Kio), **diffusée** sinon, lue à la demande ; la politique
  se lit par `asset.get`.
- Les pages de glyphes précalculées (polices hors ligne) sont des textures de la sorte `texture`, usage
  `interface` ; leur table de caractères est une donnée riche du paquet.
- Le raccord de `t3dd_ui` (polices et images par le chargeur) est demandé à son design (partie 009,
  §2.8).

### 3.48 Les traductions (EX-38, Q-24, DEC-329, AST-F23)

- **Dans un paquet**, un texte n'est que (`namespace` : `name_head` 8 octets, `key` : `name_head` 8
  octets) ; **aucune chaîne source** (`AST-F23`), aucun identifiant de paquet.
- **Fichiers par langue et par morceau** (DEC-329 ; un morceau = un conteneur livré) : `loc/<culture>/<conteneur>.t3tx`, un par culture
  cuite (`cook.release.cultures`, défaut : la langue source seule, la seule qui existe tant qu'aucune traduction n'est écrite ; le
  projet en ajoute). Un fichier ne garde que les textes des assets de son conteneur ; les textes qui ne
  viennent d'aucun asset vont dans le fichier du conteneur de démarrage.
- **Format** `T3TX` : en-tête (magique, version u16, culture BCP 47 en 16 octets, comptes) ; table de
  recherche à adressage ouvert sur (`namespace`, `key`) comme §3.31 ; chaînes dédupliquées en UTF-8 ;
  la forme des messages (pluriels, choix) est celle de T-UI-10, lue par `t3dd_ui`. Une **version plus
  récente** que le lecteur est refusée (`text.format_version_unknown`) ; jamais lue comme ancienne.
- **Tables de textes** : sorte `text_table` ; les notes de développement ne sont jamais cuites.
- **Pseudo-localisation** : `cook.text.pseudo` produit une culture d'essai (T-UI-10).

### 3.49 Les vignettes (Q-18, DEC-328, T-EDI-10)

- **Cache à part, adressé par contenu** (DEC-328) : `thumbs/<empreinte>` dans le magasin, clé =
  `ContentHash(empreinte du cuiseur de vignettes, empreinte de sortie du paquet de l'asset, taille en
  pixels, style)`. Une vignette se refait **seulement** quand la sortie de son asset change.
- **Format** : RGBA 8 bits, `thumb.size_px` (défaut 256), compressé en zstd ; une vignette ≈ 30 à 80 Kio.
- **Qui la calcule** : les textures, par une action `thumbnail` d'un travailleur (réduction du niveau
  le meilleur prêt) ; les maillages, matières et scènes, par **l'éditeur**, dans une vue hors écran de
  son rendu, au repos de la vue principale, sous `editor.thumbnails.budget_ms` par image (défaut 1 ms),
  puis `thumb.put` les range ; jamais dans un paquet source ni cuit.
- **Affichage** : l'atlas de vignettes de l'éditeur (`editor.thumbnails.atlas_slots`, défaut 1 024
  places) ; une vignette absente montre l'icône de sa sorte jusqu'à son arrivée.

| L'app de référence fait (flux 6) | Nous faisons | Gain attendu | Essai |
|----------------------------------|--------------|--------------|-------|
| vignettes dans le paquet source et dans un cache externe ; pool de 4 096, 5 ms par image | cache adressé par contenu ; 1 ms par image au repos de la vue | paquet source sans vignette ; aucune vignette refaite à sortie égale | `thumbnail_follows_output_hash` |

### 3.50 Les sortes des autres chantiers (brief P4, études d'entrée DEC-150)

Ce design ne cuit pas leurs données ; il leur donne le contrat (`CookKind`), la clé, le magasin, le
cache, la vérification. Chacune déclare sa classe de déterminisme.

| Sorte | Design qui écrit le cuiseur | Règle posée ici |
|-------|------------------------------|-----------------|
| matière, instance de matière (EX-34) | matières (`015-eclairage-et-matieres`) | parent dans la clôture `hard` ; parent absent = `cook.parent_missing`, jamais un repli silencieux (`AST-F25`) ; pipelines listés (F-14) |
| collision cuite (EX-36) | physique (P5) | classe `identical` (DEC-298 (1)) ; un asset déclare « jamais de collision » ; deux assets identiques partagent la sortie (même clé) ; profil qui exige le cuit sans la donnée = erreur de cuisson |
| clips d'animation, os correctifs, reciblage de la foule | animation (P6, DEC-335) | `keep_on_platform_without(animation)` pour le mouvement racine |
| cache de géométrie (`geometry_cache`, import Alembic §3.39.1) | animation (P6, `019-animation`) | données brutes par étendues jusqu'à son cuiseur ; le cuiseur reprend le `KindId` avec une empreinte neuve |
| courbes de cheveux (`hair_curves`, import Alembic §3.39.1) | design qui dessinera les cheveux (pas encore écrit) | données brutes par étendues jusqu'à son cuiseur |
| navigation, terrain, cellules du monde, HLOD | navigation, terrain, monde (P6) | paquets générés (§3.29 de la partie 013) |
| sons encodés, sondes acoustiques | audio (P6, DEC-333, DEC-337) | morceaux (§3.46) |
| effets (flipbooks, explosions précalculées) | effets (P6) | sorte `texture` et données riches |
| traces de chargement (`RequestTrace`) | 017 les enregistre comme sources | sorte `request_trace` ici : cuite dans le paquet du niveau, lue pour l'ordre (§3.33 de la partie 013) |
| profil `web` (Basis) | export web (P8) | profil réservé ; cuiseur Basis de l'export |

### 3.51 Les valeurs de recette des importeurs de la première version

Chaque valeur est un réglage typé par la réflexion, avec son défaut déclaré ; la recette d'un asset ne
garde que les valeurs qui diffèrent du défaut.

| Importeur | Valeur | Défaut | Rôle |
|-----------|--------|--------|------|
| `image` | `color_space` | `srgb` pour l'usage couleur, `linear` sinon | lecture des pixels |
| `image` | `usage` | déduit du nom (`_n` normales, `_r` rugosité…) par `import.image.usage_rules`, sinon `albedo` | choix du format (§3.43) |
| `image` | `max_size` | `cook.texture.max_size` du profil | taille maximale |
| `image` | `flip_green` | faux | convention des normales |
| `image` | `premultiply` | faux | opacité |
| `gltf`, `fbx`, `obj`, `usd` | `scale` | 1,0 ; les unités de la source lues (glTF : mètre ; FBX et USD : unité déclarée) | échelle vers le mètre |
| idem | `up_axis` | lu dans la source ; sinon `y` | repère vers celui de `t3dd_math` |
| idem | `split_by_material` | faux | un maillage par matière ou un maillage à parties |
| idem | `import_cameras`, `import_lights`, `import_animations` | vrai | produits créés |
| idem | `smooth_edges_without_normals` | vrai | normales calculées quand la source n'en a pas |
| idem | `lod_count`, `lod_error_px` | ceux de `render.mesh.*` | réglages du simplificateur (`t3dd_geometry`) |
| idem | `dense` | faux | hiérarchie de la géométrie dense |
| `alembic` | `as` | `geometry_cache` si un maillage est animé, sinon `static_mesh` ; `hair` pour des courbes | sortes produites (§3.39.1) |
| `alembic` | `frame_range` | toute la plage de l'échantillonnage du temps | images importées |
| `alembic` | `static_frame` | la première image | image d'un `static_mesh` |
| `alembic` | `skin_bones_max` | 32 (`reasoning:` ordre de grandeur des exemples de Dem Bones pour un visage ; à mesurer par `bench/import-alembic`) | os ajustés de `skinned` |
| `alembic` | `skin_error_mm` | 1,0 (à mesurer, `bench/import-alembic`) | erreur visée de `skinned` |
| `alembic` | `scale`, `up_axis` | 1,0 ; `y` (Alembic n'a pas d'unité déclarée) | comme les autres formats de scène |
| `audio` | `streamed_above_ms` | 2 000 | au-delà, morceaux diffusés |
| `font` | `load_policy` | `inline` sous `cook.font.inline_max_bytes` | §3.47 |

### 3.52 Un import de bout en bout

Exemple : la personne dépose `maison.glb` (3 maillages, 2 matières, 4 textures intégrées) sur le
dossier `decor/` du navigateur.

| Pas | Où | Ce qui se passe |
|-----|----|-----------------|
| 1 | éditeur | `import.can_accept` : format `gltf` reconnu, dossier inscriptible ; le curseur accepte |
| 2 | éditeur → service | `import.files {files, folder}` : un travail long ; l'éditeur rend la main |
| 3 | service | copie de la source dans `decor/` (classe `persist`), empreinte, entrée `unimported` dans l'index |
| 4 | importeur | `scan_dependencies` : aucune dépendance externe (`.glb`) |
| 5 | importeur | `translate` : graphe de 12 nœuds (scène, 3 maillages, 2 matières, 4 textures, 2 nœuds de placement) |
| 6 | service | `plan_products` : 3 `mesh`, 2 `material`, 4 `texture`, 1 `scene` (composition de placement) ; 10 identités tirées |
| 7 | service | fichier d'identité et graphe gardé écrits ensemble (temporaire, puis renommage) ; `asset.changed` |
| 8 | importeurs | `extract_payload` des 3 maillages et 4 textures, en parallèle |
| 9 | travailleurs | textures : N0 sur la carte, puis N1 ; maillages : `build` ; matières : leur cuiseur ; scène : forme résolue |
| 10 | service | `assemble_package` par asset ; `cook.package_written` ; vignettes |
| 11 | éditeur | le navigateur montre 10 assets, d'abord en icône de sorte, puis en vignette ; niveau « aperçu », puis « rapide », puis « final » |

Aucune de ces étapes ne tourne sur un fil de l'éditeur ; une panne de l'importeur au pas 5 rend
`import.translator_crashed` et laisse la source copiée en état `unimported` (rien d'autre n'est écrit).

### 3.53 Les codes de l'import

| Code | Sens | Ce que voit la personne |
|------|------|-------------------------|
| `import.unsupported_format {extension}` | aucun traducteur n'accepte | refus avant le dépôt |
| `import.folder_read_only {folder}` | dossier non inscriptible | refus avant le dépôt |
| `import.file_locked {path}` | fichier encore écrit (Windows) ou instable | l'import attend l'accalmie, puis repart |
| `import.name_taken {path}` | un fichier du même nom existe dans le dossier | choix : remplacer (réimport), garder les deux (nom suffixé), annuler |
| `import.already_importing {path}` | un import de cette source est en cours | le second s'attache au premier |
| `import.translator_crashed {source, exit_code}` | l'importeur s'est arrêté | source en `unimported`, message lisible, nouvel essai possible |
| `import.dependency_missing {uri}` | un fichier lié manque | les produits qui ne le lisent pas sont créés ; les autres attendent la dépendance |
| `import.alembic_hdf5_unsupported {path}` | fichier Alembic au conteneur HDF5 | message : réexporter en Ogawa |
| `import.alembic_topology_varies {object}` | `skinned` ou `static_mesh` demandé sur une topologie qui change | la recette repasse à `geometry_cache`, dit dans le message |
| `import.translate_failed {message}` | la bibliothèque rend une erreur d'analyse | message de la bibliothèque, typé |

### 3.54 « Elle fait, nous faisons » : les cuiseurs

| L'app de référence fait (spec, flux 4 et 7) | Nous faisons | Gain attendu | Banc ou essai |
|---------------------------------------------|--------------|--------------|---------------|
| une boîte de dialogue d'options à chaque import (défaut) | recette par défaut du projet ; options seulement sur demande (`import.recipe.set`) | aucun import bloqué par une fenêtre | `bench/import-isole` |
| copie sérialisée du conteneur de nœuds dans une donnée d'éditeur de l'asset | graphe neutre gardé à côté de la source, adressé par empreinte | réimport sans relire la source ; diff lisible de la recette | `reimport_keeps_manual_values` |
| export d'import vide (coque) | aucune promesse d'export ici ; l'export web part des sorties du magasin | — | — |
| texte source écrit dans chaque paquet | clé seule ; fichiers par langue et par morceau | paquets plus petits | `cooked_text_holds_no_source_string` |
