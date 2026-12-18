# Éclairage et matières — 13. Écarts, risques, demandes, questions ; 14. Découpage en lots
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| DEC-293 (4) dit « l'éclairage groupé par grille est un chemin optionnel » ; T-RND-4 (MUST) et EX-2 font de la grille le seul chemin ici : aucune passe par lumière n'est écrite | aucun en images ; une lecture de décision à confirmer | à la réponse du mainteneur (question 1) |
| Le mode par sous-tuiles est écrit mais **éteint** par défaut (lecture de US 12,299,801 par le conseil) | au-delà du seuil, la boucle exacte : plus lente, juste, dite | à l'avis du conseil et au banc B-lum-2 (question 4) |
| L'arbre de lumières (T-RND-4 « au-delà d'un seuil ») est un sous-module éteint jusqu'au banc | idem | à B-lum-2 (DEC-130) |
| Le taux d'ombrage en calcul (T-RND-10) est écrit et éteint | 1 à 2 ms possibles non pris (chiffre d'id Software, pas le nôtre) | à B-VRCS et à la lecture des brevets du taux d'ombrage |
| Le chemin `tile_split` (DEC-293 (3)) reste éteint hors banc jusqu'à l'avis sur US 2024/0412442 | le gain éventuel des GPU à tuiles attend | à l'avis du conseil |
| Le défaut sans mesure de l'image des surfaces est `split` (16 o par pixel), pas la fusion | 56 Mio à 2 560 × 1 440 jusqu'au banc | à B-fusion (question 3) |
| T-RND-22 à T-RND-25 (peau, cheveux, yeux, tissu) ne sont pas écrits ici | aucun : le brief les range au chantier des personnages (DEC-159) | à ses designs ; les classes sont réservées |
| C-11 n'est pas mesuré en P3 (DEC-074) | captures côte à côte et B4 contre notre intégrateur | avec l'image complète |
| Les manifestes de `t3dd_material` et `t3dd_lighting` portent `design = "docs/design/eclairage.md"` | le contrôle de la porte lit un chemin ancien | au lot L1 (matières) et L3 (lumières), qui les repointent vers la tête de ce design |
| Le §3.10 bis de `032` attend des « reflets d'écran (015) » | aucun : les reflets d'écran sont à `lumiere-indirecte.md`, puis à `P10/022` | précision demandée au texte de `032` (§13.6) |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| La fusion manque de registres sur Apple8 (pas de mise en cache dynamique avant Apple9, étude `014` §2.7) et perd contre `split` | défaut `split` ; table par clé ; B-fusion par appareil ; chaque classe déclare son coût |
| `024` et `lumiere-indirecte` arrivent après L4 : pas d'ombres ni de terme indirect au début | interfaces fixées ici (§3.29), noms repris de `024` ; replis dits (visibilité 1, indirect 0) ; l'image reste juste pour ce qu'elle montre |
| Le bruit des sous-tuiles se bat avec le rejet d'historique de `032` (boîte min/max) | brouillage décorrélé par image, reconstruction spatiale avant l'historique ; B-lum-2 mesure la stabilité avec l'agrandisseur de `032` |
| Une lumière immense (portée qui couvre l'écran) charge un seul fil du comptage | travail réparti par somme préfixe sur la taille des boîtes (§3.24) ; B-lum-3 |
| Les commandes de calcul encodées par la carte demandent des pipelines créés « pour les tampons de commandes indirects » | demande G-E1 à `gpu.md` ; sans elle, niveau 1 |
| La revendication de tête de US 10,803,655 couvre largement les listes par tuile | grappes sans masque, ombrage différé ; l'arbre en voie complète ; conseil (question 2) |
| Les tables d'énergie à 32 × 32 laissent une erreur aux rugosités extrêmes | four blanc par lobe sur une grille fine ; `material.tables.rebuild` à une taille plus haute si B4 le demande (un format neuf, dit) |
| Une classe déclarée par un autre module dépasse 16 octets d'extension | la déclaration est refusée ; la classe doit être `fused` seulement, dit (`material.class_unknown`) |
| Les faits de ce design n'entrent pas dans l'interrupteur de vue de `014` avant la précision de son texte | la vue est rallumée par une demande d'image quand un de nos faits bouge (§3.13) ; juste, compté |

### 13.3 Ce qui n'a pas pu être vérifié

- **Aucun chiffre n'est mesuré chez nous.** Ceux d'id Software (Xbox Series X, RTX 5080), de DFTS
  (RTX 4090), d'Unreal (PS5) sont les leurs.
- **US 10,803,655** : revendication de tête lue par l'extrait de Google Patents (le 2026-12-18), pas la
  liste complète ni l'historique du dossier. **US 12,136,165** : revendications lues par un extrait de
  recherche. Pas un avis juridique.
- **Le défaut de `coat_ior` d'OpenPBR** : lu par un guide tiers qui cite la spécification ; à relire dans
  `open_pbr_surface.mtlx` au lot L1.
- **La licence du code d'EON** (dépôt `EON-diffuse`) : non lue ; ce design écrit d'après les formules de
  l'article (licence de l'article : CC BY-ND 3.0 sur JCGT, CC BY 4.0 sur arXiv).
- **Thomas, GDC 2015** et **Mara et McGuire, JCGT 2013** : lus par extrait ; leurs formules sont à relire
  au lot L3.
- **La disponibilité de `VK_EXT_device_generated_commands` avec liaison de pipelines de calcul**
  chez chaque fabricant : non relevée ; la capacité se lit.
- **Le coût des lancements indirects vides** sur Apple8 : non publié ; B-cmd le mesure.
- **Le comportement du pilote d'Apple** pour les blocs d'image de 16 octets par pixel à `tile_px = 32` :
  non publié ; B2.
- **Les interfaces de `024`** : reprises de son design brouillon du 2026-12-18 ; à confirmer à sa validation. **`lumiere-indirecte.md`** : pas encore écrit.

### 13.4 Questions pour le mainteneur (recommandation en premier)

1. **La grille est-elle le seul chemin de l'éclairage direct ?** DEC-293 (4) dit le groupé par grille
   « optionnel » ; T-RND-4 (MUST) et EX-2 demandent un coût par case, pas par lumière.
   (a) **Recommandé** : oui, la grille est le seul chemin ; aucune passe par lumière n'existe ; DEC-293
   (4) se lit comme la passe plein écran d'Unreal, qui n'a pas d'équivalent ici. (b) Écrire aussi une
   passe par lumière, par défaut, la grille en option.
2. **Les brevets d'AMD sur les listes de lumières par tuile (US 10,803,655, actif jusqu'en 2036 ;
   US 12,136,165).** (a) **Recommandé** : grappes en profondeur sans masque de profondeur, ombrage différé
   en calcul ; le code avance ; le conseil lit les deux brevets avant toute vente ; l'arbre de lumières,
   sans liste par tuile, est écrit comme voie complète de repli. (b) Attendre l'avis du conseil avant
   de coder la grille ; d'ici là, l'arbre seul (bruité, à mesurer).
3. **Le défaut de l'image des surfaces avant le banc B-fusion.** (a) **Recommandé** : `split` (16 octets
   par pixel, la forme qu'id Software dit gagnante sur la plupart des plateformes) ; la fusion prise
   par clé dès que B-fusion la montre plus rapide. (b) `fused` d'abord, `split` en repli.
4. **Les sous-tuiles avant l'avis du conseil sur US 12,299,801.** (a) **Recommandé** : écrites, testées,
   mesurées, éteintes par défaut jusqu'à l'avis ; au-delà du seuil, la boucle exacte, dite. (b) Allumées
   dès que B-lum-2 les montre plus rapides.

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix. Utiles à `bench/cmp-eclairage` : le meilleur réglage raisonnable d'Unreal
5.8 sur Mac pour 1 000 lumières sans rayons matériels (chemin par lumière ou groupé par grille), et le
temps de ses passes d'éclairage direct par sa console de statistiques (lancé par le mainteneur,
DEC-068).

### 13.6 Ce que ce design demande aux autres designs

Chaque précision d'un texte validé s'écrit dans ce texte, sur la branche du lot nommé (DEC-322).

| Design | Demande | Fichier et section | Lot qui la porte |
|--------|---------|--------------------|------------------|
| `014` | **E-R1** : la section `Shadows` se range entre `AfterGeometry` et `Lighting` (les passes de visibilité de `024` précèdent l'éclairage) | `004-vues-et-niveaux-de-detail.md`, §3.9, table des sections | `eclairage-matieres-L3-lumieres-et-grille` |
| `014` | **E-R2** : un crochet de section donne ses faits du processeur (`SectionHook::facts`), qui entrent dans l'interrupteur de la vue | `005-groupes-de-tramage-et-dessins-indirects.md` §3.17 (table des faits) ; `007-api-publique.md` §4 (trait) | `eclairage-matieres-L2-classes-et-commandes` |
| `014` | **E-R3** : le champ « jeu de matières » de la fiche fixe porte l'indice de la poignée de session du jeu, que la table des jeux de ce design indexe | `003-architecture.md` §3.5 (table des tableaux) | `eclairage-matieres-L1-table-des-matieres` |
| `014` | **E-R4** : l'octet de masques de la vitesse est un plan à part (`R8Uint`) ; ses bits 0 à 4 sont écrits par `material_classify` de ce design | `005-…` §3.15 | `eclairage-matieres-L2-classes-et-commandes` |
| `014` | **E-R5** : le nom `eclairage.md` désigne ce design (`015-eclairage-et-matieres/016-…`) ; la ligne `rendu-decoupe` dépend de `eclairage-matieres-L1-table-des-matieres` et importe `material_alpha_test` | `011-decoupage-en-lots.md` (ligne `rendu-decoupe`) ; `001-…` (non-objectifs) | `eclairage-matieres-L1-table-des-matieres` |
| `032` | **E-R6** : les bits 0 à 4 des masques sont écrits par `material_classify` (pas recopiés par `velocity`) ; la couleur résolue d'avant est lue par les reflets de `lumiere-indirecte` (puis `P10/022`) et par `shading_rate` de ce design ; R-U5 : le fait `animated_materials_present` existe (§3.13) | `008-architecture-et-contrat.md` §3.3, §3.5, §3.10 bis | à l'agent qui conduit `032` (brouillon, pas de lot ici) |
| `024` | **E-R7** : ses demandes R-OCI-5 à R-OCI-8 sont accordées sous ses noms (`wetness_at`, bits du mot 2, `shadow_visibility`, lumières sans entité) ; en retour : importer `lighting_sample.slang` pour le translucide et le brouillard (une seule boucle de lumières) ; indexer sa table des ombres par notre place de lumière ; l'état d'exposition dans la forme de `032` | son design brouillon (`010`, `011`, `013`, `016`) | — |
| `lumiere-indirecte.md` | **E-R8** : fournir `indirect_light` par `AmbientProvider` (il lit la lumière du ciel de `024`) ; demander l'image des surfaces par `SurfaceNeed` s'il en a besoin ; porter les reflets d'écran | son design, à écrire | — |
| `gpu.md` | **G-E1** : commandes de calcul encodées par la carte, pipeline par commande (Metal : tampon de commandes indirect de calcul ; Vulkan : `VK_EXT_device_generated_commands` avec ensemble d'exécution indirect), capacité `gpu_encoded_dispatch` lue | sa table des chemins et sa frontière | lot de `gpu.md` à nommer par lui ; d'ici là, niveau 1 |
| `gpu.md` | rappels : G-R1 (`subgroup`, demandé par `014`) ; G-U1 (`float16`, demandé par `032`) | — | leurs lots |
| `niveaux-de-rendu.md` | une valeur par niveau pour chaque réglage marqué dans la partie 022 | son design | — |
| `P10/022` | réutiliser l'arbre de lumières (§3.28), donner l'indirect par `AmbientProvider`, demander l'image des surfaces par `SurfaceNeed` | son design | — |
| chantier des personnages | déclarer peau, œil, cartes de cheveux, duvet par `ShadingClassDecl` (§3.20) ; demander l'image des surfaces pour la diffusion sous la surface | ses designs | — |
| P4 (`017`, `018`) | appeler `material_from_openpbr` ; lire IES et EULUMDAT en tables normalisées (§3.31) ; encoder les canaux du §3.19 ; donner la fonction de résidence des textures virtuelles | leurs designs | — |
| `core.md` | la table des modules connus gagne `material`, `lighting`, `lighting_decals`, `lighting_profiles`, `lighting_tree`, `lighting_diag`, avec leurs hôtes par défaut (§3.3) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/` (table des modules) | L1 (`material`), L3 (`lighting`), puis chaque lot de sous-module |
| `commandes.md` | les domaines `material` et `lighting` à l'annuaire | annuaire | L1, L3 |
| `docs/regles/16-decoupage-en-crates.md`, `tools/crates.tsv` | `t3dd_material` : « Surface model, material table, tile classes and pixel commands, ours » ; `t3dd_lighting` : « Light table, light grid, direct lighting, decals, ours » | lignes des deux crates | L1, L3 |
| `docs/regles/03-techniques-de-pointe` | à la validation, lignes proposées : commandes de pixels et classes de tuiles ; fusion mesurée et image intermédiaire en repli ; listes exactes sans plafond par case et repli sur la liste de la vue ; sous-tuiles sans réservoir ; et en « à ne pas faire » : culling par masque de profondeur de tuile (AMD), capacité de liste fixée par une mémoire | — | à la demande du mainteneur |
| `editeur.md` | un pas de la file unique de l'éditeur : `eclairage-matieres-editeur` (§9 « Dans l'éditeur ») | son découpage | sa file |

### 13.7 Ce qui changerait si `024` ou `032` changeaient

Les deux sont des brouillons ou des specs. S'ils changent :

| Si… | Ce qui change ici |
|-----|-------------------|
| `024` change la forme de `shadow_visibility` | l'appel change à un seul endroit (`lighting_sample.slang`) ; rien d'autre |
| `lumiere-indirecte.md` tarde | le terme indirect reste à zéro, dit ; l'image reste juste pour la lumière directe |
| `024` place l'exposition après l'éclairage sans état dans l'image | la pré-exposition reste la constante de `032` (1, 1, 1, 0) ; D-33 tenu par la borne du format |
| `024` refuse d'importer `lighting_sample.slang` | son translucide et son brouillard écrivent une seconde boucle : un doublon, refusé par ce design ; la question remonte au mainteneur |
| `032` garde « recopiés par `velocity` » pour les masques | la passe `velocity` de `014` importe `material_masks` ; cela demande une dépendance de shaders de `t3dd_renderer` vers `t3dd_material`, que ce design évite ; à trancher par l'agent qui conduit |
| `032` retire `previous_resolved` | le taux d'ombrage (§3.12) reste éteint, sans autre effet |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le
même fichier. `M/` abrège `crates/t3dd_material/` et `L/` abrège `crates/t3dd_lighting/`. Noms de lots
en français, préfixés `eclairage-matieres-`.

**Les coutures** (la règle de `014` §14) : un lot qui suit L1 ou L3 n'écrit dans leurs fichiers que des
**lignes nommées** à sa ligne du tableau, dites à son départ.

| Couture | Fichier (possédé par) | Ce qu'un lot y ajoute |
|---------|-----------------------|-----------------------|
| modules de la crate | `M/src/lib.rs` (L1), `L/src/lib.rs` (L3) | la ligne `mod` de ses modules |
| réglages, commandes | `M/src/settings/mod.rs`, `M/src/commands/mod.rs` (L1) ; `L/src/settings/mod.rs`, `L/src/commands/mod.rs` (L3) | la ligne `mod` ; ses réglages et commandes dans ses fichiers neufs |
| recettes | `M/shaders/manifest.toml` (L1), `L/shaders/manifest.toml` (L3) | ses entrées |
| bloc de sous-module | `L/Cargo.toml` (L3) | le bloc de son sous-module |
| passes des sections | `L/src/sections.rs` (L4) | une ligne par passe ajoutée |
| interrupteurs | `L/src/switches.rs` (L4) | une ligne par passe ajoutée |
| politique mesurée | `L/src/policy.rs` (L3) | une ligne par clé |
| prise des changements | `L/src/intake.rs` (L3) | une ligne d'appel (décalcomanies) |
| grille | `L/shaders/grid.slang` (L3) | une ligne d'appel (liste des décalcomanies) |
| boucle d'une lumière | `L/shaders/lighting_sample.slang` (L4) | une ligne d'appel (profil, motif) |
| surface d'un pixel | `M/shaders/surface_write.slang`, `L/shaders/shade_split.slang` (L4) | une ligne d'appel (décalcomanies, taux d'ombrage) |
| compteurs | `M/shaders/classify.slang` (L2), `L/shaders/grid.slang` (L3) | une ligne d'écriture par compteur (L11) |
| manuel | `docs/manual/material.md` (L1), `docs/manual/lighting.md` (L3), `docs/help/en/rendering/materials.md` (L1), `docs/help/en/rendering/lighting.md` (L3) | sa section, sous son titre |

| Lot | Contenu | Fichiers possédés | Lignes hors de ses fichiers (coutures, précisions) | Dépend de | Critère de fin |
|-----|---------|-------------------|----------------------------------------------------|-----------|----------------|
| `eclairage-matieres-L1-table-des-matieres` | module `material` (manifeste, installation, point de service) ; `MaterialStore`, `MaterialRecord`, jeux, globaux, `MaterialParams` et son extraction, prise des changements, `material_upload` ; `material_from_openpbr` ; commandes `material.status`, `list`, `get`, `create`, `destroy`, `param.*`, `set.*`, `globals.*`, `import.openpbr` ; `material_alpha_test` | `M/Cargo.toml` (champ `design` repointé, bloc du module), `M/src/**` **sauf les fichiers neufs des autres lots**, `M/shaders/manifest.toml`, `M/shaders/material_record.slang`, `M/shaders/material.slang`, `M/tests/table.rs`, `M/tests/openpbr.rs`, `docs/manual/material.md`, `docs/help/en/rendering/materials.md` | E-R3, E-R5 (textes de `014`) ; lignes de `tools/crates.tsv`, `docs/regles/16-…`, table des modules de `core.md`, annuaire des domaines | ce design validé ; `rendu-L1` ; `shader-L1`, `shader-build-L1` ; `frame-consommateurs` | essais L1 du §12.2 ; `tools/check.sh` |
| `eclairage-matieres-L2-classes-et-commandes` | classes et traits, `ShadingClassDecl`, `material_classify`, `TileRecord`, `tile_lists`, programmes et paquets de pixels, lancements indirects de niveau 1, masques de l'agrandisseur | `M/src/classes.rs`, `M/src/classify.rs`, `M/src/tile_lists.rs`, `M/src/programs.rs`, `M/shaders/tile.slang`, `M/shaders/classify.slang`, `M/shaders/tile_lists.slang`, `M/shaders/material_program.slang`, `M/tests/classes.rs` | E-R2, E-R4 (textes de `014`) ; `M/src/lib.rs` ; manifeste | L1 ; `rendu-L2` ; `noyaux-L1` | essais L2 |
| `eclairage-matieres-L3-lumieres-et-grille` | module `lighting` ; `LightSource`, unités, couleurs, portée ; table, quarantaine, `LightIntake`, `light_upload`, mouvement ; soleils ; `lights_view_cull`, grille (bornes, comptage, somme, remplissage), repli des cases pleines, `tile_light_mode` ; politique ; commandes `lighting.status`, `light.*`, `grid.stats`, `policy.*` | `L/Cargo.toml` (champ `design` repointé), `L/src/**` **sauf les fichiers neufs des autres lots**, `L/shaders/manifest.toml`, `L/shaders/light_record.slang`, `L/shaders/lights_view_cull.slang`, `L/shaders/grid.slang`, `L/shaders/tile_light_mode.slang`, `L/tests/lights.rs`, `L/tests/grid.rs`, `docs/manual/lighting.md`, `docs/help/en/rendering/lighting.md` | E-R1 (texte de `014`) ; lignes de `tools/crates.tsv`, `docs/regles/16-…`, `core.md`, annuaire | L2 ; `rendu-mobiles` pour l'interpolation des lumières (avant lui, la dernière position) | essais L3 |
| `eclairage-matieres-L4-eclairage-direct` | lobes et tables (EON, GGX, F82, compensation, LTC) ; `fit_tables` ; chemin `split` (`surface_write`, `light_apply`) ; image intermédiaire et réserve d'extension ; interfaces de `024` et leurs replis ; pré-exposition ; crochet `Lighting` ; `shade_plain` retirée de la section quand le module est pris ; l'exemple `examples/p3-eclairage` | `L/src/sections.rs`, `L/src/switches.rs`, `L/src/surface_path.rs`, `L/src/providers.rs`, `L/shaders/lighting_sample.slang`, `L/shaders/ltc.slang`, `L/shaders/shade_split.slang`, `M/shaders/surface_model.slang`, `M/shaders/surface_image.slang`, `M/shaders/surface_write.slang`, `M/src/surface.rs`, `M/examples/fit_tables.rs`, `M/tables/**`, `M/tests/furnace.rs`, `L/tests/shading.rs`, `examples/p3-eclairage/**` | `M/src/lib.rs`, `L/src/lib.rs` ; manifestes ; membre de l'exemple au `Cargo.toml` racine | L3 | essais L4 ; **l'exemple montre sur la machine de mesure les lumières de la rue, sa capture égale l'ombrage de référence du processeur sur cent pixels tirés** |
| `eclairage-matieres-L5-fusion` | chemin `fused` et `fused_with_surface` ; chemin `tile_split` (Metal ; éteint hors banc) ; ligne `surface_path` ; `bench/matieres-fusion` | `L/src/fused.rs`, `L/src/tile_split.rs`, `L/shaders/shade_fused.slang`, `L/shaders/tile_split.slang`, `L/tests/fusion.rs`, `bench/matieres-fusion/**` | `L/src/sections.rs`, `L/src/policy.rs` ; manifeste | L4 | essais L5 ; table écrite sur la machine de mesure |
| `eclairage-matieres-L6-decalcomanies` | sous-module `lighting_decals` : `ProjectedDecal`, table, listes sur un seul niveau, tri, application, commandes `decal.*` ; `bench/decalcomanies` | `L/src/decals/**`, `L/shaders/decals.slang`, `L/shaders/decal_sort.slang`, `L/tests/decals.rs`, `bench/decalcomanies/**` | `L/src/intake.rs`, `L/shaders/grid.slang`, `M/shaders/surface_write.slang`, `L/shaders/shade_split.slang` (une ligne chacun) ; bloc du sous-module ; manifeste | L4 | essais L6 ; B9 lancé |
| `eclairage-matieres-L7-profils-et-motifs` | sous-module `lighting_profiles` : profils, textures projetées, atlas des motifs, `light_pattern_update` | `L/src/profiles.rs`, `L/src/patterns.rs`, `L/shaders/profiles.slang`, `L/shaders/light_pattern_update.slang`, `L/tests/profiles.rs` | `L/shaders/lighting_sample.slang`, `L/src/sections.rs` (une ligne chacun) ; bloc ; manifeste | L4 | essais L7 |
| `eclairage-matieres-L8-sous-tuiles` | mode par sous-tuiles, brouillage, réserve de lumière démodulée, `subtile_resolve` ; `bench/eclairage-lumieres` | `L/src/subtile.rs`, `L/shaders/subtile.slang`, `L/shaders/subtile_resolve.slang`, `L/tests/subtile.rs`, `bench/eclairage-lumieres/**` | `L/shaders/tile_light_mode.slang`, `L/src/sections.rs` (une ligne chacun) ; manifeste | L4 ; `rendu-ids` (le mode de référence de `014` §3.19) | essais L8 ; B-lum-2 lancé ; **défaut éteint** jusqu'à la question 4 |
| `eclairage-matieres-L9-arbre` | sous-module `lighting_tree` : construction, `tree_refit`, tirage, budget | `L/src/tree/**`, `L/shaders/tree.slang`, `L/shaders/tree_refit.slang`, `L/tests/tree.rs` | `L/shaders/tile_light_mode.slang`, `L/src/sections.rs` (une ligne chacun) ; bloc ; manifeste ; un scénario de `bench/eclairage-lumieres` (une ligne de sa liste) | L8 | essais L9 ; B-lum-2 relancé |
| `eclairage-matieres-L10-taux-d-ombrage` | `shading_rate`, partage démodulé dans le carré ; `bench/taux-d-ombrage` | `L/src/shading_rate.rs`, `L/shaders/shading_rate.slang`, `L/tests/shading_rate.rs`, `bench/taux-d-ombrage/**` | `L/shaders/shade_split.slang`, `L/src/sections.rs` (une ligne chacun) ; manifeste | L5 ; `previous_resolved` de `032` | essais L10 ; défaut éteint |
| `eclairage-matieres-L11-couts-et-diagnostic` | compteurs ; `lighting.cost.read`, `material.cost.read`, `lighting.debug.view` ; sous-module `lighting_diag` | `L/src/diag/**`, `L/src/cost.rs`, `L/shaders/diag.slang`, `L/shaders/cost.slang`, `M/src/commands/cost.rs`, `L/tests/diag.rs` | `M/shaders/classify.slang`, `L/shaders/grid.slang` (une ligne par compteur) ; bloc ; manifestes | L4 | essais L11 |
| `eclairage-matieres-bancs-grille` | `bench/eclairage-grille` (B-lum-3) | `bench/eclairage-grille/**` | — | L3 | fiche, commande, résultat versé (agent de mesures) |
| `eclairage-matieres-bancs-commandes` | `bench/matieres-commandes` (B-cmd, B-tuiles) et `bench/matieres-calibration` (B4) | `bench/matieres-commandes/**`, `bench/matieres-calibration/**` | — | L4 | idem |
| `eclairage-matieres-banc-cmp` | `bench/cmp-eclairage` ; côté Unreal lancé par le mainteneur | `bench/cmp-eclairage/**` | — | L4, L5, L6 | C-10 publié, captures côte à côte |
| `eclairage-matieres-editeur` (file unique de l'éditeur) | lignes d'inspecteur, panneau « Éclairage », menu de diagnostic (§9 « Dans l'éditeur ») | nommés à son départ par la file de l'éditeur | — | L11 ; le pas de l'éditeur qui porte l'inspecteur tiré de la réflexion | les vues n'appellent que des commandes du §9 |

**Ordre.** L1 → L2 → L3 → L4 (la première image éclairée) ; puis L5, L6, L7, L11 en parallèle (fichiers
disjoints, coutures nommées) ; L8 puis L9 ; L10 après L5. Les bancs suivent leur lot. Le second de deux
lots qui fusionnent reprend `develop` et accorde les lignes de couture.

**La porte du code.** Le code de ce design attend sa validation (STOP-design). Les lots de `014` dont il
dépend (`rendu-L1`, `rendu-L2`, `rendu-mobiles`, `rendu-occlusion`) et les lots de `013`
(`shader-L1`, `shader-build-L1`) gardent leurs propres portes. Les crates `t3dd_material` et
`t3dd_lighting` ne reçoivent aucun code avant : le contrôle de conformité le refuse.

**Le poids de chaque lot.** Chaque lot publie à son rapport la taille du binaire avec et sans son
module ou sous-module, le nombre de pipelines ajoutés à l'inventaire et sa mémoire de carte par vue.

### 14.1 Chaque fichier, un seul propriétaire

| Fichier | Lot propriétaire |
|---------|------------------|
| `M/Cargo.toml` | L1 |
| `M/src/lib.rs`, `M/src/module.rs`, `M/src/store.rs`, `M/src/record.rs`, `M/src/sets.rs`, `M/src/params.rs`, `M/src/intake.rs`, `M/src/upload.rs`, `M/src/openpbr.rs`, `M/src/errors.rs` | L1 |
| `M/src/settings/mod.rs`, `M/src/commands/mod.rs`, `M/src/commands/material.rs` | L1 |
| `M/src/shaders/generated.rs` (généré, puis écrit par `shader-build-L1`) | L1 |
| `M/shaders/manifest.toml`, `M/shaders/material_record.slang`, `M/shaders/material.slang` | L1 |
| `M/tests/table.rs`, `M/tests/openpbr.rs` | L1 |
| `M/src/classes.rs`, `M/src/classify.rs`, `M/src/tile_lists.rs`, `M/src/programs.rs` | L2 |
| `M/shaders/tile.slang`, `M/shaders/classify.slang`, `M/shaders/tile_lists.slang`, `M/shaders/material_program.slang` | L2 |
| `M/tests/classes.rs` | L2 |
| `M/src/surface.rs`, `M/shaders/surface_model.slang`, `M/shaders/surface_image.slang`, `M/shaders/surface_write.slang` | L4 |
| `M/examples/fit_tables.rs`, `M/tables/energy_ggx.bin`, `M/tables/energy_ggx_average.bin`, `M/tables/energy_f82.bin`, `M/tables/ltc_ggx.bin`, `M/tables/temperature.bin` | L4 |
| `M/tests/furnace.rs` | L4 |
| `M/src/commands/cost.rs` | L11 |
| `L/Cargo.toml` | L3 |
| `L/src/lib.rs`, `L/src/module.rs`, `L/src/light.rs`, `L/src/units.rs`, `L/src/table.rs`, `L/src/intake.rs`, `L/src/motion.rs`, `L/src/suns.rs`, `L/src/grid.rs`, `L/src/policy.rs`, `L/src/errors.rs` | L3 |
| `L/src/settings/mod.rs`, `L/src/commands/mod.rs`, `L/src/commands/lights.rs`, `L/src/commands/grid.rs` | L3 |
| `L/shaders/manifest.toml`, `L/shaders/light_record.slang`, `L/shaders/lights_view_cull.slang`, `L/shaders/grid.slang`, `L/shaders/tile_light_mode.slang` | L3 |
| `L/tests/lights.rs`, `L/tests/grid.rs` | L3 |
| `L/src/sections.rs`, `L/src/switches.rs`, `L/src/surface_path.rs`, `L/src/providers.rs` | L4 |
| `L/shaders/lighting_sample.slang`, `L/shaders/ltc.slang`, `L/shaders/shade_split.slang` | L4 |
| `L/tests/shading.rs` | L4 |
| `examples/p3-eclairage/**` | L4 |
| `L/src/fused.rs`, `L/src/tile_split.rs`, `L/shaders/shade_fused.slang`, `L/shaders/tile_split.slang`, `L/tests/fusion.rs` | L5 |
| `bench/matieres-fusion/**` | L5 |
| `L/src/decals/**`, `L/shaders/decals.slang`, `L/shaders/decal_sort.slang`, `L/tests/decals.rs` | L6 |
| `bench/decalcomanies/**` | L6 |
| `L/src/profiles.rs`, `L/src/patterns.rs`, `L/shaders/profiles.slang`, `L/shaders/light_pattern_update.slang`, `L/tests/profiles.rs` | L7 |
| `L/src/subtile.rs`, `L/shaders/subtile.slang`, `L/shaders/subtile_resolve.slang`, `L/tests/subtile.rs` | L8 |
| `bench/eclairage-lumieres/**` | L8 |
| `L/src/tree/**`, `L/shaders/tree.slang`, `L/shaders/tree_refit.slang`, `L/tests/tree.rs` | L9 |
| `L/src/shading_rate.rs`, `L/shaders/shading_rate.slang`, `L/tests/shading_rate.rs` | L10 |
| `bench/taux-d-ombrage/**` | L10 |
| `L/src/diag/**`, `L/src/cost.rs`, `L/shaders/diag.slang`, `L/shaders/cost.slang`, `L/tests/diag.rs` | L11 |
| `bench/eclairage-grille/**` | `eclairage-matieres-bancs-grille` |
| `bench/matieres-commandes/**`, `bench/matieres-calibration/**` | `eclairage-matieres-bancs-commandes` |
| `bench/cmp-eclairage/**` | `eclairage-matieres-banc-cmp` |
| `docs/manual/material.md`, `docs/help/en/rendering/materials.md` | L1 (les autres lots y ajoutent leur section) |
| `docs/manual/lighting.md`, `docs/help/en/rendering/lighting.md` | L3 (idem) |
| fichiers de la mire `lighting-calibration` | L4, nommés par le découpage de `mires` |
| fichiers de `t3dd_editor` du panneau « Éclairage » | `eclairage-matieres-editeur`, nommés par la file de l'éditeur |

Aucun fichier de `014`, `012`, `013` n'est possédé ici : les précisions E-R1 à E-R5 sont des lignes de
texte dans leurs documents, écrites par le lot nommé, relues par la conformité (DEC-322).

### 14.2 Le chemin vers la première image éclairée

| Étape | Ce qu'il faut | État au 2026-12-18 |
|-------|---------------|--------------------|
| 1 | ce design validé (STOP-design) | ce document, `BROUILLON` |
| 2 | `rendu-L1` de `014` (sections, tampon de visibilité, `surface.slang`) | sur son chemin propre (`014` §14.1) |
| 3 | `shader-L1`, `shader-build-L1` de `013` (recettes, structures générées) | sur le chemin de `014` |
| 4 | `frame-consommateurs` (consommateur des emplacements, F-R3) | sur le chemin de `014` |
| 5 | L1 (table des matières) | attend 1 à 4 |
| 6 | `rendu-L2` de `014` (interrupteurs), `noyaux-L1` de `gpu.md` (sommes préfixes) | sur le chemin de `014` |
| 7 | L2 (classes et commandes) | attend 5 et 6 |
| 8 | L3 (lumières et grille) | attend 7 |
| 9 | L4 (éclairage direct, chemin `split`, exemple `p3-eclairage`) | attend 8 : **la première image éclairée** ; sans `024`, sans ombres ni ciel, dit |

Ce qui peut partir sans attendre ces étapes : rien du code (la porte) ; les fiches des bancs se
rédigent ; le banc préparatoire « lancements indirects vides sur Apple8 » peut être demandé à l'agent de
mesures (appels de la plateforme seulement, `docs/regles/03`, « Mesurer avant la porte »).

### 14.3 Le contenu des quatre premiers lots, point par point

Pour qu'un implémenteur code sans question. Chaque point renvoie à sa section.

**`eclairage-matieres-L1-table-des-matieres`**

1. Le manifeste de `t3dd_material` : `kind = "module"`, bloc du module `material` (hôtes « jeu » et
   « éditeur », `requires = ["render", "shader"]`) ; champ `design` vers la tête de ce design (§3.3).
2. `MaterialRecord` (128 o), `MaterialSetHeader` (8 o) : sources Slang, structures générées, essai de
   disposition (§3.16, §3.17).
3. `MaterialStore` : blocs de `material.table.block_records`, quarantaine, bits sales, versions ;
   matière 0 neutre (§3.16, §3.18).
4. `MaterialParams` : composant réfléchi, extraction par lignes changées, canal `MaterialDelta`
   (32 o), prise par échange en tête de l'image (§3.18).
5. `material_upload` : passe de copie découpable dans la section `Scene` de `014`, éteinte sans bit
   sale (§3.18).
6. Jeux : tables des en-têtes et des emplacements ; l'indice de poignée dans la fiche fixe (E-R3).
7. `material.slang` : `pixel_material`, `material_record`, `material_traits`, `material_masks`,
   `material_alpha_test` (§3.16).
8. `material_from_openpbr` et `material.import.openpbr` (§3.21) ; relire le défaut de `coat_ior`.
9. Réglages et commandes de la tête (§9) qui relèvent de L1 ; manuel ; essais L1.

**`eclairage-matieres-L2-classes-et-commandes`**

1. Classes de base et traits ; `ShadingClassDecl` ; classe mixte ; rang de coût (§3.8, §3.20).
2. `material_classify` : un groupe par tuile ; `TileRecord` ; masques de l'agrandisseur dans le plan
   d'octets (E-R4) (§3.8).
3. `tile_lists` : clés, comptage, somme, dispersion, arguments indirects ; paquets de pixels par
   programme, complétés à la largeur de vague lue (§3.9).
4. Programmes : enregistrement d'une recette de programme et de ses paramètres de repli (§3.20).
5. `SectionHook::facts` et les faits du §3.13 (E-R2).
6. Essais L2 ; `dispatch_count_does_not_grow_with_lights_or_materials`.

**`eclairage-matieres-L3-lumieres-et-grille`**

1. Le manifeste de `t3dd_lighting` et le module `lighting` (`requires = ["material"]`) (§3.3).
2. `LightSource`, conversions d'unités et de températures, portée automatique (§3.22).
3. `LightRecord`, `LightShapeRecord`, table, quarantaine, `LightIntake`, `light_upload`, table de
   mouvement, soleils (§3.23).
4. `lights_view_cull`, `ViewLight`, boîtes d'écran ; `grid_bounds`, `grid_count`, `grid_scan`,
   `grid_fill` ; index empaquetés ; réserve, cases pleines et repli ; historiques (§3.24).
5. `tile_light_mode` (le mode exact seul, tant que L8 et L9 ne sont pas là ; le dépassement du seuil
   est dit) (§3.25, §3.27).
6. Politique mesurée (clé `grid_build`) ; commandes `lighting.status`, `light.*`, `grid.stats`,
   `policy.*` ; E-R1 ; essais L3.

**`eclairage-matieres-L4-eclairage-direct`**

1. `surface_model.slang` : EON, GGX par le produit vectoriel, Smith corrélé, F82-tint, compensation,
   vernis, mouillé ; tables et `fit_tables` (§3.15).
2. `ltc.slang` : rectangle, disque, sphère, tube, soleil, rectangle texturé ; volets (§3.26).
3. `lighting_sample.slang` : case, boucle exacte, tests de portée, de canal et de côté, fenêtre,
   projecteur ; lecture uniforme par vague (§3.25).
4. `surface_image.slang`, `surface_write`, `light_apply` (chemin `split`) ; réserve d'extension (§3.10,
   §3.11).
5. l'appel de `shadow_visibility` (variante neutre sans `024`), `AmbientProvider`, `wetness_at`, et leurs replis ; état d'exposition ; pré-exposition et borne
   du format (§3.29).
6. Crochet `Lighting` ; `shade_plain` de `014` non déclarée quand le module est pris (`014` §3.16).
7. L'exemple `examples/p3-eclairage` ; la mire `lighting-calibration` ; essais L4.

**Les lots suivants** (L5 à L11) reprennent la même forme : leur ligne du tableau du §14, leurs sections,
leurs essais du §12.2, leurs bancs du §12.3. Chacun commence par relire l'état de l'art de son sujet sur
internet (DEC-313) et écrit au texte de ce design, sur sa branche, ce qu'il a trouvé de plus récent.
