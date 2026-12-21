# Éclairage et matières — 13. Écarts, risques, demandes, questions ; 14. Découpage en lots
Index : [Sommaire et validation](016-eclairage-et-matieres-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| T-RND-4 demande une « grille de lumières unique » ; DEC-346 la gardait « décrite hors des revendications ». La lecture entière de US 10,803,655 (rev. 1 et 11) montre qu'aucune grille de lumières n'y échappe : **aucune grille de lumières n'est écrite** ; l'arbre est le chemin unique (§3.24). DEC-293 (4) (groupé par grille optionnel) est tenu : le groupé par grille est absent | du bruit au-delà de `lighting.exact.max_lights` lumières de vue, filtré (§3.27) ; aucune lumière perdue | à B-lum-2 (seuil et tirages) ; relecture du conseil avant toute vente (DEC-350) |
| La grille sert aux décalcomanies seules (DEC-325 Q-6 « dans la grille ») | aucun : ni coût ni perte pour les lumières | — |
| Le taux d'ombrage en calcul (T-RND-10) est écrit et éteint | 1 à 2 ms possibles non pris (chiffre d'id Software, pas le nôtre) | à B-VRCS et à la lecture de US 9,934,606 et US 10,235,799 par le conseil (§3.12) |
| Le chemin `tile_split` (DEC-293 (3)) reste éteint hors banc jusqu'à l'avis sur US 2024/0412442 | le gain éventuel des GPU à tuiles attend | à l'avis du conseil |
| L'image des surfaces est `split` (16 o par pixel) par défaut (DEC-346, DEC-350) | 56 Mio à 2 560 × 1 440 ; la fusion n'est prise que par clé, si B-fusion la montre plus rapide | — (décidé) |
| T-RND-22 à T-RND-25 (peau, cheveux, yeux, tissu) ne sont pas écrits ici | aucun : le brief les range au chantier des personnages (DEC-159) | à ses designs ; les classes sont réservées |
| C-11 n'est pas mesuré en P3 (DEC-074) | captures côte à côte et B4 contre notre intégrateur | avec l'image complète |
| Les manifestes de `t3dd_material` et `t3dd_lighting` portent `design = "docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md"` | le contrôle de la porte lit un chemin ancien | au lot L1 (matières) et L3 (lumières), qui les repointent vers la tête de ce design |
| Le §3.10 bis de `032` attend des « reflets d'écran (015) » | aucun : les reflets d'écran sont à `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`, puis à `P10/022` | précision demandée au texte de `032` (§13.6) |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| La fusion manque de registres sur Apple8 (pas de mise en cache dynamique avant Apple9, étude `014` §2.7) et perd contre `split` | défaut `split` ; table par clé ; B-fusion par appareil ; chaque classe déclare son coût |
| `024` et `lumiere-indirecte` arrivent après L4 : pas d'ombres ni de terme indirect au début | interfaces fixées ici (§3.29), noms repris de `024` ; replis dits (visibilité 1, indirect 0) ; l'image reste juste pour ce qu'elle montre |
| Le bruit du mode arbre se bat avec le rejet d'historique de `032` (boîte min/max) | nombres brouillés neufs à chaque image, `light_resolve` avant l'historique ; mode exact sous le seuil ; B-lum-2 mesure la stabilité avec l'agrandisseur de `032` |
| Le mode arbre ne tient pas la cible C-10 (la moitié du temps d'Unreal) : Moreau et al. publient 2,0 à 2,6 ms par tirage à 1920 × 1080 sur RTX 2080 Ti (rayons compris) | seuil exact relevé, tirages baissés par le budget, premiers niveaux en mémoire de groupe ; B-lum-2 et `bench/cmp-eclairage` le disent ; aucune grille de lumières en recours (DEC-346) |
| Une décalcomanie immense charge un seul fil du comptage | travail réparti par somme préfixe sur la taille des boîtes (§3.30) ; B9 |
| Les commandes de calcul encodées par la carte demandent des pipelines créés « pour les tampons de commandes indirects » | demande G-E1 à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; sans elle, niveau 1 |
| La revendication 11 de US 10,803,655 est large (« liste d'indices qui affectent un pixel », sans tuile) | aucune liste formée, aucun tri, essai de structure `lighting_builds_no_light_list` ; analyse élément par élément au §3.24 ; conseil avant toute vente (DEC-350) |
| Les tables d'énergie à 32 × 32 laissent une erreur aux rugosités extrêmes | four blanc par lobe sur une grille fine ; `material.tables.rebuild` à une taille plus haute si B4 le demande (un format neuf, dit) |
| Une classe déclarée par un autre module dépasse 16 octets d'extension | la déclaration est refusée ; la classe doit être `fused` seulement, dit (`material.class_unknown`) |
| Les faits de ce design n'entrent pas dans l'interrupteur de vue de `014` avant la précision de son texte | nos faits montent la version de nos réglages de section, comptée par `settings_version` de `014` ; présent dans le jeu livré (§3.13) ; juste, compté |

### 13.3 Ce qui n'a pas pu être vérifié

- **Aucun chiffre n'est mesuré chez nous.** Ceux d'id Software (Xbox Series X, RTX 5080), de DFTS
  (RTX 4090), d'Unreal (PS5) sont les leurs.
- **US 10,803,655** : les 27 revendications lues sur Google Patents (2026-12-18), pas l'historique du
  dossier. **US 12,136,165**, **US 10,235,799** : revendications lues par extrait ou non lues. Aucun
  brevet trouvé sur les arbres de lumières de Conty Estevez et Kulla ni de Lin et Yuksel : une absence de
  résultat n'est pas une preuve. Pas un avis juridique.
- **La lecture des revendications 1, 6, 11 et 15 d'AMD** (§3.24) est la nôtre, élément par élément ;
  elle ne remplace pas l'avis du conseil, que DEC-350 place avant toute vente.
- **US 10,235,799** (Microsoft) : revendications 1 à 7 lues ; les suivantes, non.
- **Les coûts de l'arbre** : publiés sur RTX 2080 et 2080 Ti avec rayons d'ombre ; notre cas (ombres
  par cartes de `024`, Apple8) n'est pas publié ; B-lum-2.
- **Le défaut de `coat_ior` d'OpenPBR** : lu par un guide tiers qui cite la spécification ; à relire dans
  `open_pbr_surface.mtlx` au lot L1.
- **La licence du code d'EON** (dépôt `EON-diffuse`) : non lue ; ce design écrit d'après les formules de
  l'article (licence de l'article : CC BY-ND 3.0 sur JCGT, CC BY 4.0 sur arXiv).
- **Mara et McGuire, JCGT 2013** (boîte d'écran d'une sphère, pour les décalcomanies) : lu par extrait ;
  à relire au lot L6.
- **La disponibilité de `VK_EXT_device_generated_commands` avec liaison de pipelines de calcul**
  chez chaque fabricant : non relevée ; la capacité se lit.
- **Le coût des lancements indirects vides** sur Apple8 : non publié ; B-cmd le mesure.
- **Le comportement du pilote d'Apple** pour les blocs d'image de 16 octets par pixel à `tile_px = 32` :
  non publié ; B2.
- **Les interfaces de `024`** : reprises de son design brouillon du 2026-12-18 et de DEC-349 (soleil,
  `LightShadow`, `LightId` à `024`) ; à confirmer à sa validation. **`docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md`** : pas encore écrit.

### 13.4 Questions pour le mainteneur

Aucune. DEC-350 a tranché les trois dernières : l'arbre est codé dès maintenant, seul chemin, sans liste,
et un conseil relit avant toute vente ; le mode exact évalue toutes les lumières sous 16, seuil fixé par
B-lum-2 ; l'image intermédiaire de 16 octets (`split`) est le défaut.

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix. Utiles à `bench/cmp-eclairage` : le meilleur réglage raisonnable d'Unreal
5.8 sur Mac pour 1 000 lumières sans rayons matériels (chemin par lumière ou groupé par grille), et le
temps de ses passes d'éclairage direct par sa console de statistiques (lancé par le mainteneur,
DEC-068).

### 13.6 Ce que ce design demande aux autres designs

Chaque précision d'un texte validé s'écrit dans ce texte, sur la branche du lot nommé (DEC-322).

| Design | Demande | Fichier et section | Lot qui la porte |
|--------|---------|--------------------|------------------|
| `014` | **E-R1** : aucune demande propre. La place de `Shadows` avant `Lighting` est `R-OCI-2` de `024`, portée par son seul lot `ombres-ciel-image-L1-visibilite` ; ce design en dépend | — | — |
| `014` | **E-R2** : un crochet de section donne ses faits du processeur (`SectionHook::facts`), qui entrent dans l'interrupteur de la vue | `005-groupes-de-tramage-et-dessins-indirects.md` §3.17 (table des faits) ; `007-api-publique.md` §4 (trait) | `eclairage-matieres-L2-classes-et-commandes` |
| `014` | **E-R3** : le champ « jeu de matières » de la fiche fixe porte l'indice de la poignée de session du jeu, que la table des jeux de ce design indexe | `003-architecture.md` §3.5 (table des tableaux) | `eclairage-matieres-L1-table-des-matieres` |
| `014` | **E-R4** : retirée. `material_classify` écrit les bits 0 à 4 dans l'octet de masques existant, après `velocity`, comme `014` §3.15 le permet (« écrits par les sections qui les connaissent ») ; le format validé ne change pas | — | — |
| `014` | **E-R5** : le nom `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md` désigne ce design (`015-eclairage-et-matieres/016-…`) ; la ligne `rendu-decoupe` dépend de `eclairage-matieres-L1-table-des-matieres` et importe `material_alpha_test` | `011-decoupage-en-lots.md` (ligne `rendu-decoupe`) ; `001-…` (non-objectifs) | `eclairage-matieres-L1-table-des-matieres` |
| `032` | **E-R6** : R-U5 **accordée** : `material_classify` est le seul écrivain de l'octet de masques (règle de `014` §3.15) ; il écrit les bits 0 à 4 et le bit 5 « mouvement inconnu », tiré du drapeau de la matière (§3.16, mot 2) ; la couleur résolue d'avant est lue par les reflets de `lumiere-indirecte` (puis `P10/022`), **pas** par ce design ; R-U5 : le fait `animated_materials_present` existe (§3.13) | `008-architecture-et-contrat.md` §3.3, §3.5, §3.10 bis | à l'agent qui conduit `032` (brouillon, pas de lot ici) |
| `024` | **E-R7** : ses demandes R-OCI-5 à R-OCI-8 sont accordées sous ses noms (`wetness_at`, bits du mot 2, `shadow_visibility`, lumières sans entité datées) ; R-OCI-7 « grille lisible par les froxels et les translucides » devient « arbre et `sample_lights` lisibles » (aucune grille de lumières, §3.24). En retour : importer `lighting_sample.slang` pour le translucide et le brouillard ; poser la direction des astres dans le placement de l'entité et leurs valeurs dans `CelestialLight` (éclairement hors atmosphère, DEC-349) ; appliquer la transmittance de l'air par pixel dans `shadow_visibility`, une seule fois ; garder `LightId` dans `t3dd_shadows` et `CelestialLight` dans `t3dd_sky`, sans dépendance vers `t3dd_lighting` ; l'état d'exposition dans la forme de `032` | son design brouillon (`010`, `011`, `013`, `016`) | — |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` | **E-R8** : fournir `indirect_light` par `AmbientProvider` (il lit la lumière du ciel de `024`) ; demander l'image des surfaces par `SurfaceNeed` s'il en a besoin ; porter les reflets d'écran | son design, à écrire | — |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-E1** : commandes de calcul encodées par la carte, pipeline par commande (Metal : tampon de commandes indirect de calcul ; Vulkan : `VK_EXT_device_generated_commands` avec ensemble d'exécution indirect), capacité `gpu_encoded_dispatch` lue | sa table des chemins et sa frontière | lot de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` à nommer par lui ; d'ici là, niveau 1 |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | rappels : G-R1 (`subgroup`, demandé par `014`) ; G-U1 (`float16`, demandé par `032`) | — | leurs lots |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | une valeur par niveau pour chaque réglage marqué dans la partie 022 | son design | — |
| `P10/022` | réutiliser l'arbre de lumières (§3.28), donner l'indirect par `AmbientProvider`, demander l'image des surfaces par `SurfaceNeed` | son design | — |
| chantier des personnages | déclarer peau, œil, cartes de cheveux, duvet par `ShadingClassDecl` (§3.20) ; demander l'image des surfaces pour la diffusion sous la surface | ses designs | — |
| P4 (`017`, `018`) | appeler `material_from_openpbr` ; lire IES et EULUMDAT en tables normalisées (§3.31) ; encoder les canaux du §3.19 ; donner la fonction de résidence des textures virtuelles | leurs designs | — |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | la table des modules connus gagne `material`, `lighting`, `lighting_decals`, `lighting_profiles`, `lighting_diag`, avec leurs hôtes par défaut (§3.3) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/` (table des modules) | L1 (`material`), L3 (`lighting`), puis chaque lot de sous-module |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | les domaines `material` et `lighting` à l'annuaire | annuaire | L1, L3 |
| `docs/regles/16-decoupage-en-crates.md`, `tools/crates.tsv` | les deux crates existent et leurs lignes aussi (DEC-226 : le lot qui crée une crate écrit sa ligne). Leurs descriptions changent : `t3dd_material` : « Surface model, material table, tile classes and pixel commands » (lot L1) ; `t3dd_lighting` : « Clustered lighting » contredit l'arbre de lumières et devient « Light table, light tree, direct lighting, decals » (lot L3, qui écrit le premier code de la crate) | lignes des deux crates | L1, L3 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` | la ligne `t3dd_indirect` de `tools/crates.tsv` et de `16-…` est écrite par **son** lot qui crée la crate (DEC-226), pas par ce design ; d'ici là, `AmbientProvider` n'a pas de fournisseur et le terme indirect vaut zéro, dit | son découpage | le lot de `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` qui crée `t3dd_indirect` |
| `026-particules` | **R-PTC-3 accordée** : (a) places de lumières écrites par la carte (`reserve_gpu_written`, drapeau du mot 6, `light_upload` les saute, `light_tree_build` les lit après `effects_lights_select`) ; (b) la même chose pour `DecalTable` ; DEC-354 : ses lumières comptent dans le seuil, plafonds 12 et 4 tenus seulement quand un effet lumineux vit | §3.23, §3.24, §3.30 | L3 (lumières), L6 (décalcomanies) |
| `019-animation` | **demande accordée** : la couche « décalque de personnage » ; il déclare `character_decal_sample` et sa variante neutre, ce design la lit quand le bit du mot 2 est levé | §3.16 | L4 (lecture dans le programme standard) |
| `docs/regles/03-techniques-de-pointe` | à la validation, lignes proposées : commandes de pixels et classes de tuiles ; fusion mesurée et image intermédiaire en repli ; arbre de lumières parfait construit sur la carte, tirage par descente sans liste, mode exact sous un seuil ; taux d'ombrage décidé sur l'image courante seule ; et en « à ne pas faire » : listes de lumières par tuile, par case ou par pixel (AMD US 10,803,655), ensembles tirés par cellule (NVIDIA US 12,299,801), taux d'ombrage tiré de l'image d'avant (Microsoft US 10,388,063) | — | à la demande du mainteneur |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` | un pas de la file unique de l'éditeur : `eclairage-matieres-editeur` (§9 « Dans l'éditeur ») | son découpage | sa file |

### 13.7 Ce qui changerait si `024` ou `032` changeaient

Les deux sont des brouillons ou des specs. S'ils changent :

| Si… | Ce qui change ici |
|-----|-------------------|
| `024` change la forme de `shadow_visibility` | l'appel change à un seul endroit (`lighting_sample.slang`) ; rien d'autre |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` tarde | le terme indirect reste à zéro, dit ; l'image reste juste pour la lumière directe |
| `024` place l'exposition après l'éclairage sans état dans l'image | la pré-exposition reste la constante de `032` (1, 1, 1, 0) ; D-33 tenu par la borne du format |
| `024` refuse d'importer `lighting_sample.slang` | son translucide et son brouillard écrivent une seconde boucle : un doublon, refusé par ce design ; la question remonte au mainteneur |
| `032` garde « recopiés par `velocity` » pour les masques | la règle validée de `014` §3.15 passe avant un brouillon ; la question remonte à l'agent qui conduit |
| `032` retire `previous_resolved` | aucun effet ici : le taux d'ombrage ne lit pas l'image d'avant (§3.12) |
| `024` change les champs de `CelestialLight` | `LightIntake` lit les nouveaux champs ; une ligne à changer dans `L/src/intake.rs` |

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
| passes des sections | `L/src/sections.rs` (L3) : la table `LIGHTING_PASSES` des fonctions de déclaration, par section (`Scene`, `Lighting`) | une ligne par lot : `shading_passes::declare` (L4), puis une par lot suivant |
| interrupteurs | `L/src/switches.rs` (L3) | une ligne par passe ajoutée |
| politique mesurée | `L/src/policy.rs` (L3) | une ligne par clé |
| prise des changements | `L/src/intake.rs` (L3) | une ligne d'appel (décalcomanies) |
| boucle d'une lumière | `L/shaders/lighting_sample.slang` (L4) | une ligne d'appel (profil, motif) |
| surface d'un pixel | `M/shaders/surface_write.slang`, `L/shaders/shade_split.slang` (L4) | une ligne d'appel (décalcomanies, taux d'ombrage) |
| compteurs | `M/shaders/classify.slang` (L2), `L/shaders/light_tree.slang` (L3) | une ligne d'écriture par compteur (L11) |
| manuel | `docs/manual/material.md` (L1), `docs/manual/lighting.md` (L3), `docs/help/en/rendering/materials.md` (L1), `docs/help/en/rendering/lighting.md` (L3) | sa section, sous son titre |

| Lot | Contenu | Fichiers possédés | Lignes hors de ses fichiers (coutures, précisions) | Dépend de | Critère de fin |
|-----|---------|-------------------|----------------------------------------------------|-----------|----------------|
| `eclairage-matieres-L1-table-des-matieres` | module `material` (manifeste, installation, point de service) ; `MaterialStore`, `MaterialRecord`, jeux, globaux, `MaterialParams` et son extraction, prise des changements, `material_upload` ; `material_from_openpbr` ; commandes `material.status`, `list`, `get`, `create`, `destroy`, `param.*`, `set.*`, `globals.*`, `import.openpbr` ; `material_alpha_test` | `M/Cargo.toml` (champ `design` repointé, bloc du module), `M/src/**` **sauf les fichiers neufs des autres lots**, `M/shaders/manifest.toml`, `M/shaders/material_record.slang`, `M/shaders/material.slang`, `M/tests/table.rs`, `M/tests/openpbr.rs`, `docs/manual/material.md`, `docs/help/en/rendering/materials.md` | E-R3, E-R5 (textes de `014`) ; lignes de `tools/crates.tsv`, `docs/regles/16-…`, table des modules de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, annuaire des domaines | ce design validé ; `rendu-L1` ; `shader-L1`, `shader-build-L1` ; `frame-consommateurs` | essais L1 du §12.2 ; `tools/check.sh` |
| `eclairage-matieres-L2-classes-et-commandes` | classes et traits, `ShadingClassDecl`, `material_classify`, `TileRecord`, `tile_lists`, programmes et paquets de pixels, lancements indirects de niveau 1, bits de masques dans l'octet de la cible de vitesse | `M/src/classes.rs`, `M/src/classify.rs`, `M/src/tile_lists.rs`, `M/src/programs.rs`, `M/shaders/tile.slang`, `M/shaders/classify.slang`, `M/shaders/tile_lists.slang`, `M/shaders/material_program.slang`, `M/tests/classes.rs` | E-R2 (texte de `014`) ; `M/src/lib.rs` ; manifeste | L1 ; `rendu-L2` ; `noyaux-L1` | essais L2 |
| `eclairage-matieres-L3-lumieres-et-arbre` | module `lighting` ; `LightSource` (forme `Directional` sans paramètre), unités, couleurs, portée ; table, quarantaine, `LightId`, `LightIntake`, `light_upload`, mouvement, lecture de `CelestialLight`, `add_transient` ; arbre parfait (`light_tree_build`, `light_tree_refit`) ; fait `light_count` et mode de l'appareil ; `sections.rs` et sa table `LIGHTING_PASSES` (sections `Scene` et `Lighting`), `switches.rs` ; politique ; commandes `lighting.status`, `light.*`, `tree.stats`, `policy.*` | `L/Cargo.toml` (champ `design` repointé), `L/src/**` **sauf les fichiers neufs des autres lots**, `L/shaders/manifest.toml`, `L/shaders/light_record.slang`, `L/shaders/light_tree.slang`, `L/shaders/light_tree_build.slang`, `L/tests/lights.rs`, `L/tests/tree.rs`, `docs/manual/lighting.md`, `docs/help/en/rendering/lighting.md` | lignes de `tools/crates.tsv`, `docs/regles/16-…`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, annuaire | L2 ; `noyaux-L1` (tri par base) ; `rendu-mobiles` pour l'interpolation des lumières (avant lui, la dernière position) | essais L3 |
| `eclairage-matieres-L4-eclairage-direct` | lobes et tables (EON, GGX, F82, compensation, LTC) ; `fit_tables` ; `sample_lights` (mode exact et descente de l'arbre, nombres brouillés) ; chemin `split` (`surface_write`, `light_apply`) ; image intermédiaire et réserve d'extension ; interfaces de `024` et leurs replis ; pré-exposition ; ligne `shading_passes::declare` à la couture de L3 ; `shade_plain` retirée de la section quand le module est pris ; l'exemple `examples/p3-eclairage` | `L/src/shading_passes.rs`, `L/src/surface_path.rs`, `L/src/providers.rs`, `L/shaders/lighting_sample.slang`, `L/shaders/ltc.slang`, `L/shaders/shade_split.slang`, `M/shaders/surface_model.slang`, `M/shaders/surface_image.slang`, `M/shaders/surface_write.slang`, `M/src/surface.rs`, `M/examples/fit_tables.rs`, `M/tables/**` (sauf `M/tables/subsurface/**`, de L13), `M/tests/furnace.rs`, `L/tests/shading.rs`, `examples/p3-eclairage/**` | `M/src/lib.rs`, `L/src/lib.rs`, `L/src/sections.rs`, `L/src/switches.rs` (une ligne chacun) ; manifestes ; membre de l'exemple au `Cargo.toml` racine | L3 | essais L4 ; **l'exemple montre sur la machine de mesure les lumières de la rue, sa capture égale l'ombrage de référence du processeur sur cent pixels tirés** |
| `eclairage-matieres-L5-fusion` | chemin `fused` et `fused_with_surface` ; chemin `tile_split` (Metal ; éteint hors banc) ; ligne `surface_path` ; `bench/matieres-fusion` | `L/src/fused.rs`, `L/src/tile_split.rs`, `L/shaders/shade_fused.slang`, `L/shaders/tile_split.slang`, `L/tests/fusion.rs`, `bench/matieres-fusion/**` | `L/src/sections.rs`, `L/src/policy.rs` ; manifeste | L4 | essais L5 ; table écrite sur la machine de mesure |
| `eclairage-matieres-L6-decalcomanies` | sous-module `lighting_decals` : `ProjectedDecal`, table, grille des décalcomanies sur un seul niveau (`decal_view_cull`, comptage, somme, remplissage, repli des cases pleines), tri, application, commandes `decal.*`, `lighting.decals.grid.stats` ; `bench/decalcomanies` | `L/src/decals/**`, `L/shaders/decals.slang`, `L/shaders/decal_grid.slang`, `L/shaders/decal_sort.slang`, `L/tests/decals.rs`, `bench/decalcomanies/**` | `L/src/intake.rs`, `L/src/sections.rs`, `M/shaders/surface_write.slang`, `L/shaders/shade_split.slang` (une ligne chacun) ; bloc du sous-module ; manifeste | L4 | essais L6 ; B9 lancé |
| `eclairage-matieres-L7-profils-et-motifs` | sous-module `lighting_profiles` : profils, textures projetées, atlas des motifs, `light_pattern_update` | `L/src/profiles.rs`, `L/src/patterns.rs`, `L/shaders/profiles.slang`, `L/shaders/light_pattern_update.slang`, `L/tests/profiles.rs` | `L/shaders/lighting_sample.slang`, `L/src/sections.rs` (une ligne chacun) ; bloc ; manifeste | L4 | essais L7 |
| `eclairage-matieres-L8-budget-et-arbre-a-deux-niveaux` | budget de temps (tirages baissés et remontés, hystérésis) ; option `tree.two_level` ; `bench/eclairage-lumieres` | `L/src/budget.rs`, `L/src/tree_two_level.rs`, `L/tests/budget.rs`, `bench/eclairage-lumieres/**` | `L/src/sections.rs`, `L/src/policy.rs` (une ligne chacun) ; manifeste | L4 ; `rendu-ids` (le mode de référence de `014` §3.19) | essais L8 ; B-lum-2 lancé |
| `eclairage-matieres-L9-reconstruction-du-bruit` | `light_resolve` : ondelette à trous (défaut) et bilatéral joint, démodulés, clé `resolve_filter` de la politique ; lumière démodulée transitoire | `L/src/resolve.rs`, `L/shaders/light_resolve.slang`, `L/tests/resolve.rs` | `L/src/sections.rs`, `L/shaders/lighting_sample.slang` (une ligne chacun) ; manifeste ; un scénario de `bench/eclairage-lumieres` (une ligne de sa liste) | L4 | essais L9 ; B-lum-2 relancé |
| `eclairage-matieres-L10-taux-d-ombrage` | `shading_rate` décidé sur l'image courante seule, partage démodulé dans le carré ; `bench/taux-d-ombrage` | `L/src/shading_rate.rs`, `L/shaders/shading_rate.slang`, `L/tests/shading_rate.rs`, `bench/taux-d-ombrage/**` | `L/shaders/shade_split.slang`, `L/src/sections.rs` (une ligne chacun) ; manifeste | L5 | essais L10 ; défaut éteint |
| `eclairage-matieres-L11-couts-et-diagnostic` | compteurs ; `lighting.cost.read`, `material.cost.read`, `lighting.debug.view` ; sous-module `lighting_diag` | `L/src/diag/**`, `L/src/cost.rs`, `L/shaders/diag.slang`, `L/shaders/cost.slang`, `M/src/commands/cost.rs`, `L/tests/diag.rs` | `M/shaders/classify.slang`, `L/shaders/light_tree.slang`, `L/src/sections.rs` (une ligne par compteur ou passe) ; bloc ; manifestes | L4 | essais L11 |
| `eclairage-matieres-L12-film-mince` | sous-module `material_thin_film` : classe `thin_film`, Fresnel à film mince préintégré (Belcour et Barla), table `thin_film_sensitivity`, conversion du métal, film spectral du mode de référence | `M/src/thin_film.rs`, `M/shaders/thin_film.slang`, `M/tests/thin_film.rs` | `M/src/lib.rs`, `M/src/openpbr.rs` (lignes `thin_film_*`), `M/examples/fit_tables.rs` et `M/tables/thin_film_sensitivity.bin` (une table) ; bloc du sous-module ; manifeste | L4 ; `rendu-ids` (mode de référence) | essais L12 ; B4 relancé |
| `eclairage-matieres-L13-diffusion-sous-la-surface` | sous-module `material_subsurface` : classe `subsurface`, `fit_subsurface_profiles`, table `subsurface_profiles`, passes `subsurface_scatter` et transmission ; `bench/sous-surface` ; écrit, **éteint** jusqu'à l'avis du conseil (DEC-166) | `M/src/subsurface.rs`, `M/shaders/subsurface.slang`, `M/examples/fit_subsurface_profiles.rs`, `M/tables/subsurface/**`, `M/tests/subsurface.rs`, `bench/sous-surface/**` | `M/src/lib.rs`, `M/src/openpbr.rs` (lignes `subsurface_*`), `L/src/sections.rs`, `L/shaders/lighting_sample.slang`, `L/shaders/shade_split.slang` (une ligne chacun) ; bloc ; manifeste | L4, L9 (les nombres brouillés) | essais L13 ; B-sss lancé |
| `eclairage-matieres-bancs-commandes` | `bench/matieres-commandes` (B-cmd, B-tuiles) et `bench/matieres-calibration` (B4) | `bench/matieres-commandes/**`, `bench/matieres-calibration/**` | — | L4 | idem |
| `eclairage-matieres-banc-cmp` | `bench/cmp-eclairage` ; côté Unreal lancé par le mainteneur | `bench/cmp-eclairage/**` | — | L4, L5, L6 | C-10 publié, captures côte à côte |
| `eclairage-matieres-editeur` (file unique de l'éditeur) | lignes d'inspecteur, panneau « Éclairage », menu de diagnostic (§9 « Dans l'éditeur ») | nommés à son départ par la file de l'éditeur | — | L11 ; le pas de l'éditeur qui porte l'inspecteur tiré de la réflexion | les vues n'appellent que des commandes du §9 |

**Ordre.** L1 → L2 → L3 → L4 (la première image éclairée) ; puis L5, L6, L7, L8, L9, L11 en parallèle
(fichiers disjoints, coutures nommées) ; L10 après L5 ; L12 après L4 ; L13 après L9. Les bancs suivent leur lot. Le second de deux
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
| `L/src/lib.rs`, `L/src/module.rs`, `L/src/light.rs`, `L/src/units.rs`, `L/src/table.rs`, `L/src/intake.rs`, `L/src/motion.rs`, `L/src/directionals.rs`, `L/src/tree.rs`, `L/src/mode.rs`, `L/src/policy.rs`, `L/src/sections.rs`, `L/src/switches.rs`, `L/src/errors.rs` | L3 |
| `L/src/settings/mod.rs`, `L/src/commands/mod.rs`, `L/src/commands/lights.rs`, `L/src/commands/tree.rs` | L3 |
| `L/shaders/manifest.toml`, `L/shaders/light_record.slang`, `L/shaders/light_tree.slang`, `L/shaders/light_tree_build.slang` | L3 |
| `L/tests/lights.rs`, `L/tests/tree.rs` | L3 |
| `L/src/shading_passes.rs`, `L/src/surface_path.rs`, `L/src/providers.rs` | L4 |
| `L/shaders/lighting_sample.slang`, `L/shaders/ltc.slang`, `L/shaders/shade_split.slang` | L4 |
| `L/tests/shading.rs` | L4 |
| `examples/p3-eclairage/**` | L4 |
| `L/src/fused.rs`, `L/src/tile_split.rs`, `L/shaders/shade_fused.slang`, `L/shaders/tile_split.slang`, `L/tests/fusion.rs` | L5 |
| `bench/matieres-fusion/**` | L5 |
| `L/src/decals/**`, `L/shaders/decals.slang`, `L/shaders/decal_grid.slang`, `L/shaders/decal_sort.slang`, `L/tests/decals.rs` | L6 |
| `bench/decalcomanies/**` | L6 |
| `L/src/profiles.rs`, `L/src/patterns.rs`, `L/shaders/profiles.slang`, `L/shaders/light_pattern_update.slang`, `L/tests/profiles.rs` | L7 |
| `L/src/budget.rs`, `L/src/tree_two_level.rs`, `L/tests/budget.rs` | L8 |
| `bench/eclairage-lumieres/**` | L8 |
| `L/src/resolve.rs`, `L/shaders/light_resolve.slang`, `L/tests/resolve.rs` | L9 |
| `L/src/shading_rate.rs`, `L/shaders/shading_rate.slang`, `L/tests/shading_rate.rs` | L10 |
| `M/src/thin_film.rs`, `M/shaders/thin_film.slang`, `M/tests/thin_film.rs` | L12 |
| `M/src/subsurface.rs`, `M/shaders/subsurface.slang`, `M/examples/fit_subsurface_profiles.rs`, `M/tables/subsurface/**`, `M/tests/subsurface.rs`, `bench/sous-surface/**` | L13 |
| `bench/taux-d-ombrage/**` | L10 |
| `L/src/diag/**`, `L/src/cost.rs`, `L/shaders/diag.slang`, `L/shaders/cost.slang`, `L/tests/diag.rs` | L11 |
| `bench/matieres-commandes/**`, `bench/matieres-calibration/**` | `eclairage-matieres-bancs-commandes` |
| `bench/cmp-eclairage/**` | `eclairage-matieres-banc-cmp` |
| `docs/manual/material.md`, `docs/help/en/rendering/materials.md` | L1 (les autres lots y ajoutent leur section) |
| `docs/manual/lighting.md`, `docs/help/en/rendering/lighting.md` | L3 (idem) |
| fichiers de la mire `lighting-calibration` | L4, nommés par le découpage de `mires` |
| fichiers de `t3dd_editor` du panneau « Éclairage » | `eclairage-matieres-editeur`, nommés par la file de l'éditeur |

Aucun fichier de `014`, `012`, `013` n'est possédé ici : les précisions E-R2, E-R3 et E-R5 sont des lignes de
texte dans leurs documents, écrites par le lot nommé, relues par la conformité (DEC-322).

### 14.2 Le chemin vers la première image éclairée

| Étape | Ce qu'il faut | État au 2026-12-18 |
|-------|---------------|--------------------|
| 1 | ce design validé (STOP-design) | ce document, `BROUILLON` |
| 2 | `rendu-L1` de `014` (sections, tampon de visibilité, `surface.slang`) | sur son chemin propre (`014` §14.1) |
| 3 | `shader-L1`, `shader-build-L1` de `013` (recettes, structures générées) | sur le chemin de `014` |
| 4 | `frame-consommateurs` (consommateur des emplacements, F-R3) | sur le chemin de `014` |
| 5 | L1 (table des matières) | attend 1 à 4 |
| 6 | `rendu-L2` de `014` (interrupteurs), `noyaux-L1` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (sommes préfixes) | sur le chemin de `014` |
| 7 | L2 (classes et commandes) | attend 5 et 6 |
| 8 | L3 (lumières et arbre) ; `noyaux-L1` pour le tri par base | attend 7 |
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
2. `material_classify` : un groupe par tuile ; `TileRecord` ; bits 0 à 4 de l'octet de masques de la
   cible de vitesse, après `velocity` (§3.8).
3. `tile_lists` : clés, comptage, somme, dispersion, arguments indirects ; paquets de pixels par
   programme, complétés à la largeur de vague lue (§3.9).
4. Programmes : enregistrement d'une recette de programme et de ses paramètres de repli (§3.20).
5. `SectionHook::facts` et les faits du §3.13 (E-R2).
6. Essais L2 ; `dispatch_count_does_not_grow_with_lights_or_materials`.

**`eclairage-matieres-L3-lumieres-et-arbre`**

1. Le manifeste de `t3dd_lighting` et le module `lighting` (`requires = ["material"]`) (§3.3).
2. `LightSource` (forme `Directional` sans paramètre, aucun champ d'ombre), conversions d'unités et de
   températures, portée automatique (§3.22).
3. `LightRecord`, `LightShapeRecord`, `LightId`, table, quarantaine, `LightIntake`, `light_upload`, table
   de mouvement, plage des directionnelles, lecture de `CelestialLight`, `add_transient` (§3.22, §3.23).
4. L'arbre : `LightTreeNode`, codes de Morton, tri par base, réduction par niveau, `light_tree_refit` ;
   importance de Conty Estevez et Kulla (§3.28).
5. Fait `light_count` et mode de l'appareil (exact ou arbre), fondu ; aucune passe de tri (§3.24).
6. `sections.rs` (crochets `Scene` et `Lighting`, table `LIGHTING_PASSES`) et `switches.rs` (§3.13) ;
   repli par la version des réglages de section.
7. Politique mesurée ; commandes `lighting.status`, `light.*`, `tree.stats`, `policy.*` ; essais L3,
   dont `lighting_builds_no_light_list`.

**`eclairage-matieres-L4-eclairage-direct`**

1. `surface_model.slang` : EON, GGX par le produit vectoriel, Smith corrélé, F82-tint, compensation,
   vernis, mouillé ; tables et `fit_tables` (§3.15).
2. `ltc.slang` : rectangle, disque, sphère, tube, directionnelle à disque, rectangle texturé ; volets
   (§3.26).
3. `lighting_sample.slang` : `sample_lights` ; directionnelles ; mode exact sur toute la table, sans
   tri ; descente de l'arbre avec un nombre brouillé ; fenêtre, canal, côté, projecteur ; lumière
   démodulée (§3.25, §3.27, §3.28).
4. `surface_image.slang`, `surface_write`, `light_apply` (chemin `split`) ; réserve d'extension (§3.10,
   §3.11).
5. l'appel de `shadow_visibility` avec le `LightId` (variante neutre sans `024`), `AmbientProvider`,
   `wetness_at`, et leurs replis ; état d'exposition ; pré-exposition et borne du format (§3.29).
6. `shading_passes::declare` à la couture de L3 ; `shade_plain` de `014` non déclarée quand le module
   est pris (`014` §3.16).
7. L'exemple `examples/p3-eclairage` ; la mire `lighting-calibration` ; essais L4.

**Les lots suivants** (L5 à L11) reprennent la même forme : leur ligne du tableau du §14, leurs sections,
leurs essais du §12.2, leurs bancs du §12.3. Chacun commence par relire l'état de l'art de son sujet sur
internet (DEC-313) et écrit au texte de ce design, sur sa branche, ce qu'il a trouvé de plus récent.
