# shaders-et-pipelines — 3. Architecture … 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13)
Index : [shaders-et-pipelines.md](../shaders-et-pipelines.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```
   PRÉPARATION DU JEU (outil, éditeur)                         JEU (et éditeur)
   ─────────────────────────────────                           ──────────────────
   sources .slang ─┐                                            paquet scellé (fichier)
   manifestes ─────┤ t3dd_shader_build (kind = "tool")              │ lu hors image, vérifié une fois
   (crates Rust ───┘  compilateurs lancés par                       ▼   (format : t3dd_shader_package)
        │             t3dd_process_transport, jamais attendus    t3dd_shader (module `shader`)
        │            → artefacts par API, réflexion, budgets       recettes, inventaire, porte
        │            → cache des travaux, paquet signé, archives   chaîne de repli, table des variantes
        └─ structures Rust générées (versionnées, vérifiées)     │ remplit PipelineDesc (types de gpu)
                                                                ▼
                                                             t3dd_gpu : create_pipeline, sceau,
                                                             cache du pilote, compteur C-3
```

**Trois crates, et la sorte de chacune** (`[package.metadata.t3dd] kind`, `core.md` §3.2 ; le contrôle
du graphe des crates ne connaît que `socle`, `module` et `tool`, `xtask/src/crate_graph/manifest.rs` ;
une crate sans `kind` est une bibliothèque ordinaire, comme `t3dd_gpu`) :

| Crate | Couche | `kind` | Ce qu'elle tient | Qui la lie |
|-------|:---:|--------|------------------|-----------|
| `t3dd_shader_package` | 2 | aucun (bibliothèque ordinaire) | **le seul format du paquet** (types `rkyv`, ordre d'écriture, version), sa lecture vérifiée (`read_package`), et, **sous son option `write`, la seule écriture de la table signée** (`signed_table_bytes`, sa forme au §3.10 ; déplacée de l'outillage par `shader-build-L1` ; le jeu et le module ne prennent pas `write`) ; dépend de `rkyv` et de `t3dd_collections` (`ContentHash`) seulement. **Pas de `t3dd_gpu`** : la table porte les capacités sous leurs noms, en texte, et la frontière seule les traduit (`gpu.md` §3.14) ; le format n'emploie aucun type de `gpu`. Ainsi l'outillage et l'outil la prennent sans tirer la couche GPU | `t3dd_shader`, `t3dd_shader_build`, l'outillage (`xtask`), plus tard l'export web (P8b) |
| `t3dd_shader` | 2 | `module` (nom `shader`, hôtes `game` et `editor`, `requires = ["gpu"]`, actif par défaut) | recettes, inventaire, porte de chargement, chaîne de repli, table des variantes, comptes ; il ne compile rien et ne signe rien | le jeu, l'éditeur |
| `t3dd_shader_build` | 5 | `tool` | la chaîne de compilation, les structures générées, budgets, cache des travaux, assemblage, exports vers les caches des systèmes, service du rechargement ; **ses options** : `compile` (au défaut : la chaîne, `ToolRuns`, la table des chemins de `t3dd_gpu`, la réflexion), `signing` (seule, sans `compile` : la clé de développement de la machine, la signature, la lecture de `// t3dd-needs:`, la recherche de `slangc` et la lecture de sa version ; aucun lancement de processus), `service` (le service du rechargement : `compile`, `signing` et `notify`) (§3.11) | **avec l'option `signing`** : l'outil `t3dd`, le processus du service du rechargement (`shader_build.service.run`), seuls à tenir la clé privée, et l'outillage, qui ne prend que `signing` (`default-features = false, features = ["signing"]`) ; **sans `signing`** : l'éditeur (comme `t3dd_mcp`), qui lit l'état et les variantes et demande toute compilation au service, processus à part (`gpu.md` §3.14 : « le service de compilation, un processus à part qui détient la clé de développement ») : la clé privée n'entre jamais dans le processus de l'éditeur ; **jamais un jeu** : le contrôle `tool-in-game` de `workspace.md` le refuse déjà, aucun amendement de `workspace.md` n'est demandé pour cela |

**Pourquoi le format a sa crate** : l'outil écrit le paquet, le module le lit, l'export web (P8b) le
relira ; s'il vivait dans le module, l'outil lierait le module entier (son installation, ses
réglages, ses commandes) pour quelques types ; une crate de module ne se lie pas sans ce qu'elle
déclare (D14). Le format n'a qu'une écriture (DEC-072).

**Pourquoi la signature reste dans l'outil, et la forme de la table dans le format.** Écrire les
octets d'une table ne donne aucun pouvoir : sans la clé privée, une table écrite ne passe pas la
frontière. La forme vit donc avec le format, que le jeu lit déjà. La **signature**, elle, et la
clé privée qu'elle emploie, ne vivent que dans `t3dd_shader_build`, qu'aucun jeu ne lie
(`tool-in-game`) : du code d'un jeu ne peut ni tirer la clé ni signer (`gpu.md` §3.14, P94).

**Module au choix ou socle (DEC-101).** `shader` est un module, **actif par défaut** (table de
`core.md` §3.2, ligne « shaders ») ; il requiert `gpu`. Un projet qui ne le prend pas n'a aucun
pipeline ; seuls les chemins sans shader de `gpu` et de `present` (la copie, §3.14) restent ; une
scène qui nomme une matière est refusée avec `module_not_chosen`. Pris et sans demande, il ne coûte
rien : **aucun système par image**, du travail aux seuls points de service où une demande, un paquet
ou une fin de création arrive (`idle_shader_module_does_nothing_per_image`). `shader_build` n'est pas
un module : c'est une crate d'outil, que seuls l'outil `t3dd` et l'éditeur lient ; ses réglages et
son domaine de commandes sont déclarés comme ceux de `t3dd_mcp` (§9).

### 3.2 La forme commune des deux langages (DEC-026, DEC-031, EX-11, R-20)

La « même forme intermédiaire » du brief de P2 est **notre forme de shader** : pour chaque point
d'entrée, ses artefacts par API, son **interface** (§3.7), et les recettes qui le citent (§3.5).
Tout ce qui suit la compilation ne voit que cette forme.

| Langage | Front end (processus lancé à part) | Vers Vulkan | Vers Direct3D 12 | Vers Metal |
|---------|------------------------------------|-------------|------------------|------------|
| Slang (moteur, défaut d'un projet) | `slangc` | SPIR-V direct | DXIL par DXC, appelé par `slangc` (validateur interne de DXC) | la chaîne retenue par B-GPU-8 (§3.3) |
| Rust (option d'un projet) | `cargo gpu` (rust-gpu), dans l'outil isolé | SPIR-V direct | SPIR-V → HLSL (`spirv-cross`) → DXIL (DXC) | SPIR-V → MSL (`spirv-cross`) → bibliothèque Metal (outils d'Apple) |

**Une chaîne par langage et par API** : EX-16 visait la double chaîne de Metal d'Unreal pour un même
langage (SHD-F17). La réflexion vient de `slangc -reflection-json`
([référence des options, dépôt de Slang](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md))
pour Slang, et de la réflexion de `spirv-cross` pour Rust ; les deux sont traduites dans la même
`ShaderInterface`.

**Rust, dans un outil isolé (modèle de DEC-212).** `rust-gpu` exige une chaîne de nuit épinglée :
la dernière version, **0.11.0, du 2026-10-13**, demande `nightly-2026-08-15`
([versions de rust-gpu, lues le 2026-12-14](https://github.com/Rust-GPU/rust-gpu/releases)) ; chaque
version n'accepte que sa chaîne exacte
([README de spirv-builder](https://docs.rs/crate/spirv-builder/0.10.0-alpha.1/source/README.md)).
Comme la variante web à fils de DEC-212, cette chaîne vit **hors du reste** : les crates de shaders en
Rust d'un projet ne sont pas membres du workspace ; seul l'outil `cargo gpu`, lancé par
`t3dd_shader_build`, les compile avec sa chaîne, rangée dans son propre cache. L'essai de T-WEB-10
(« aucune chaîne de nuit hors de l'outil d'export web ») est **étendu** à cet outil : aucune chaîne
de nuit hors de ces deux outils. C'est un écart (§13.1) et une question (§13.4, question 5). Le
chemin n'est pas promis avant sa mesure : chaque cible reste **bloquée et visible** tant que la
seconde partie de B-GPU-8 ne la libère pas.

**Le choix du langage est un réglage**, par projet et par shader (DEC-026) :
`shader_build.language.default` donne le langage des sources neuves ;
`shader_build.language.per_source` (table source → langage) fixe celui d'une source qui existe dans
les deux langues, et se lit et s'écrit par `setting.get` et `setting.set` ;
`shader_build.source.list` dit le langage de chaque source.

### 3.3 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU, export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|------------------------|-----------------|------|
| Artefact du moteur | DXIL, modèle 6.6 au moins | SPIR-V 1.6 (Vulkan 1.3) | bibliothèque Metal | format du kit, par l'interface de backend de `gpu.md` §3.23 | WGSL hors ligne (T-WEB-13) | — | Metal mesuré ici ; SPIR-V validé sur la machine de mesure (`spirv-val`, sous le garde `sealed-draw`) ; DXIL après la question 7 ; les autres conçus, validés sur une machine de mesure de leur API (DEC-148), jamais par la CI, qui n'a ni `slangc` ni carte |
| Chaîne de Metal | — | — | **à trancher par B-GPU-8** parmi quatre : (1) Slang → bibliothèque Metal directement (`slangc -target metallib`, avec la capacité `metallib_4_0` ou `metallib_3_1` : ce sont des **capacités**, pas des cibles ; les cibles Metal sont `metal`, `metallib` et `metallib-asm`, [options de slangc](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md)) ; (2) Slang → MSL → `metal` ; (3) Slang → SPIR-V → `spirv-cross` → MSL → `metal` ; (4) Slang → DXIL → convertisseur d'Apple, qui attend la question 7 (DXC) et la lecture de la licence du convertisseur, et que le banc dit « non mesurée » d'ici là ; une seule reste | — | — | aucune : les perdantes sont retirées | à mesurer ici (banc préparatoire) |
| Axe « constante » | développé à la préparation pour les valeurs inscrites | constantes de spécialisation | constantes de fonction | selon le kit | constantes de pipeline de WGSL | axe « programme » | Metal mesuré ici ; conçu ailleurs |
| Variante à branchements | oui | oui | oui | oui | oui | — | mesuré ici |
| Disposition des structures partagées (§3.7) | **scalaire** : tampons structurés et tampons lus par octets (alignement de 4 octets, aucun tampon de constantes à pas de 16 octets) | **scalaire** : caractéristique `scalarBlockLayout` lue, option `-fvk-use-scalar-layout` de `slangc` (« disposition scalaire » pour SPIR-V, mêmes options de slangc) | **scalaire** : types empaquetés de MSL pour les vecteurs à trois composantes des tampons lus par indice (`slangc` 2026.24 écrit déjà `packed_float4` pour un `StructuredBuffer`, essai local du 2026-12-14 ; le reste à vérifier par B-GPU-8 sur la chaîne retenue) ; le bloc des données poussées n'a aucun vecteur de trois (§3.7) | selon le kit | règles de WGSL : la structure garde la disposition du moteur par remplissage explicite, sinon refus nommé | règle `std430` de Vulkan pour tous, par amendement (§13.2) | Metal mesuré ici, SPIR-V comparé sur la machine de mesure (`push_layout_identical_on_all_targets`, sous le garde `sealed-draw`) ; DXIL après la question 7 |
| Pipelines en morceaux | programmes partiels, palier `D3D12_PARTIAL_GRAPHICS_PROGRAMS_TIER_1_0` ([spécification](https://microsoft.github.io/DirectX-Specs/d3d/PartialGraphicsPrograms.html) ; livrés par Agility 1.620, [annonce du 2026-10-28](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/)) | `VK_EXT_graphics_pipeline_library`, liaison rapide si `graphicsPipelineLibraryFastLinking` | Metal 4 : pipeline non spécialisé puis spécialisé, correspondance des sorties des attachements | selon le kit | non | pipelines entiers | conçu ; Metal 4 mesuré ici (B-GPU-7) |
| Archive préparée hors du jeu | base d'états (SODB) envoyée au magasin ; **plusieurs bases par jeu** depuis Agility 1.620, **sauf par Xbox**, qui « ne les prend pas encore » (même annonce) : une seule base pour une sortie Xbox | aucune forme neutre ; cache du pilote relu par `gpu` | archive binaire : forme intermédiaire plus binaires par famille (`metal-tt`) | selon le kit | — | compilation au chargement | Metal mesuré ici ; SODB conçu, non mesuré (aucune machine Windows) |
| Largeur de la préparation (§3.8) | un appel par pipeline, non coupable, sur une tâche de fond de `gpu` | un appel par pipeline, non coupable, sur une tâche de fond de `gpu` | Metal 4 : le compilateur répartit lui-même ; Metal 3 : création par fonction de fin, compilation concurrente maximale (G-S8) | selon le kit | — | — | Metal mesuré ici ; autres conçus |
| Rechargement à chaud | pipelines entiers | objets de shader (`VK_EXT_shader_object`) si lus, sinon pipelines entiers | pipelines entiers | — | — | pipelines entiers | Metal mesuré ici |
| Surveillance des sources (§3.12, outil seulement) | `ReadDirectoryChangesW`, par `notify` | inotify (Linux), par `notify` ; Android : sans objet (pas d'outil) | FSEvents (macOS), par `notify` ; iOS : sans objet | sans objet | sans objet | relève par dates de `notify` (`PollWatcher`), seulement si la surveillance du système est refusée (disque réseau) | macOS essayé ici ; Linux et Windows par les essais ordinaires du service dans la CI (ils n'exigent ni `slangc` ni carte : un faux compilateur) |
| États dynamiques hors de la clé | ceux que lit la capacité | état dynamique étendu lu | profondeur, gabarit, culling, sens : états de l'encodeur | selon le kit | — | dans la clé | conçu, lu par `gpu` |

### 3.4 L'artefact, et la description qu'on remplit (types livrés par `gpu-L6`)

**Les types de la forme d'un pipeline vivent dans `t3dd_gpu`** et sont livrés par `gpu-L6` (demande
G-S3 réécrite, §13.6) : `PipelineDesc`, `PipelineKind` (dont chaque étage est un
`SealedArtifact`), `FixedState`, `TargetShape`, `PipelineReads`, `ConstantValue`, `PieceUse`.
`t3dd_shader` ne fait que les remplir à partir d'une recette et des valeurs de ses axes. Ce que ce
design demande qu'ils portent :

| Type | Contenu demandé |
|------|-----------------|
| `PipelineDesc` | nom, `PipelineKind`, constantes, `FixedState`, `TargetShape`, taille des données poussées (≤ `gpu.push_data_bytes`), `PipelineReads`, `PieceUse`, compte mémoire |
| `PipelineKind` | rendu (sommets ou mesh avec tâche, fragment), calcul (noyau, taille de groupe), tuile ; chaque étage un `SealedArtifact` |
| `ConstantValue` | identifiant de constante (16 bits) et valeur (32 bits) ; vide là où l'API n'en a pas |
| `FixedState` | rastérisation, profondeur et gabarit, mélange par cible, topologie, échantillons |
| `TargetShape` | formats de couleur, format de profondeur, ou « flexible » (correspondance des sorties de Metal 4) |
| `PipelineReads` | par champ de données poussées ou de structure lue par indice qui est un indice de ressource : lu ou non, étages ; empreintes de disposition |
| `PieceUse` | entier, ou fait de morceaux (avant rastérisation, fragment) |

**L'artefact** : les octets d'un point d'entrée pour une API, son étage, son entrée, les **capacités
qu'il exige** (noms de la table des chemins de `gpu.md` §3.5, écrits dans la table signée),
l'empreinte de son interface.

**D'où viennent les capacités exigées, API par API.** `gpu.md` §3.14 le demande : « la chaîne qui
valide l'artefact écrit aussi ce qu'il exige ». La chaîne fait l'**union de trois sources**, dans cet
ordre, puis écrit chaque nom une fois, triés, dans la table signée :

| API | 1. Lu dans les octets validés | 2. Déduit de la recette | 3. Déclaré à la main |
|-----|-------------------------------|-------------------------|----------------------|
| Vulkan (SPIR-V) | chaque `OpCapability` et chaque `OpExtension` du module : ce sont, par la règle du format, les toutes premières instructions d'un module ([SPIR-V, §2.4 « Logical Layout of a Module »](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html) : « All OpCapability instructions », puis « Optional OpExtension instructions ») ; traduites par une table « capacité SPIR-V → nom de chemin », tirée de l'annexe *SPIR-V Environment* de Vulkan, que `gpu.md` §3.14 cite déjà ; **toute capacité ou extension que porte chaque appareil du plancher** (DEC-241) est « sans nom » dans la table : listée, pour qu'elle ne soit pas refusée comme inconnue, mais n'exigeant rien (ainsi `Shader`, `DrawParameters` et l'extension `SPV_KHR_storage_buffer_storage_class`, que `slangc` 2026.24 écrit déjà pour un simple tampon lu, essai local du 2026-12-14) | l'étage et la sorte de pipeline (`PipelineKind`) : tâche et mesh donnent `mesh_shader`, les étages de rayons leur chemin | `// t3dd-needs:` |
| Direct3D 12 (DXIL) | le modèle de shader du conteneur, et le masque de 64 bits de sa partie `SFI0`, qui « dit quelles fonctions optionnelles le shader exige » ([LLVM, *DirectX Container*](https://www.llvm.org/docs/DirectX/DXContainer.html)) ; traduits par une table « bit de `SFI0` → nom de chemin », où les bits du plancher sont « sans nom » de même | idem | idem |
| Metal | **rien** : une bibliothèque Metal ne liste pas ce qu'elle emploie ; seule compte la version du langage **demandée** à `slangc` par la chaîne (la capacité `metallib_3_1` ou `metallib_4_0`, §3.3), qui donne son nom de chemin : elle n'est pas lue dans les octets, elle est connue parce que la chaîne l'a demandée | idem, plus la tuile (`PipelineKind::Tile`) | idem : **la seule source** d'une fonction optionnelle que les octets ne disent pas (par exemple les atomiques de 64 bits) |
| WebGPU (export, P8b) | les directives `enable` du WGSL produit | idem | idem |

**Ce que devient `// t3dd-needs:`** (`workspace.md` amendement 50 point 6 : « `t3dd_shader_package`
la reprend ou la remplace »). **Elle est reprise**, telle qu'elle est lue aujourd'hui (parmi les
premières lignes de commentaire, la marque d'ordre des octets et les lignes vides sautées ; chaque nom
une fois ; un nom qui n'est pas un segment de nom du moteur, ou une ligne `t3dd-needs` mal formée ou
hors de la tête, refusés). C'est la **seule déclaration à la main** d'une capacité : aucun champ du
manifeste ne la double. Elle reste dans la source, à côté du code qui en a besoin, et fait partie de
ses octets : la changer change la clé du travail (§3.11). Sa lecture **déménage** de l'outillage vers
l'option `signing` de `t3dd_shader_build` (`needs_of`, §4), que l'outillage appelle : une seule
écriture. Elle vit dans l'outil, pas dans `t3dd_shader_package`, parce que lire une source est un
travail de préparation, et que le format ne voit que des noms déjà écrits.

**Qui juge un nom.** La chaîne complète (`t3dd_shader_build` sous son option `compile`) lit la table des
chemins de `t3dd_gpu` (`crates/t3dd_gpu/src/model/path.rs`) et **refuse dès la préparation** un nom
inconnu, une capacité SPIR-V ou un bit de `SFI0` sans traduction (`shader_build.unknown_capability`,
qui nomme l'artefact et la capacité) : rien n'est ignoré en silence. L'outillage, qui ne prend que
`signing` et pas la couche GPU, ne juge que la forme d'un nom (`workspace.md` amendement 50 point 14).
La frontière juge toujours le nom au chargement (`verify_package`) : le refus de la préparation vient
plus tôt, il ne remplace pas celui de la frontière.

**Aucune disposition des sommets** : les sommets sont lus par le shader, par indice (`gpu.md` §3.7).
Une famille de géométrie ne change que du code, donc un axe, jamais l'état du pipeline.

**Les états que l'API rend dynamiques sortent de la clé** : `gpu` rend la clé **repliée** d'une
description selon les états dynamiques que l'appareil porte (G-S3) ; `shader` déduplique ses
pipelines par cette clé.

### 3.5 Recettes, axes, sortes, budgets (EX-3, EX-13, EX-19, EX-20, Q-3, Q-8, Q-12)

**Une recette** est la seule déclaration d'un pipeline : points d'entrée par étage, **axes de
variation**, état fixe, forme des cibles, structures partagées. Elle est écrite **une fois**, dans le
**manifeste** de la crate qui possède les sources (`shaders/manifest.toml`), ou par le compilateur du
graphe de matière. La préparation génère les déclarations Rust : la recette existe dans le code sous
une seule forme, générée.

**Un axe** porte un nom, son nombre de valeurs, sa **sorte**, et dit s'il change l'interface du
shader (ressources lues, sorties). Un **format de cible n'est pas un axe** : il appartient à la forme
des cibles (`TargetShape`), donc à l'état du pipeline ; une recette dessinée dans deux formats a deux
pipelines (ou un seul sous Metal 4 avec des cibles flexibles).

| Sorte | Ce qu'elle donne | Coût | Défaut |
|-------|------------------|------|--------|
| `program` | un programme compilé par valeur | programmes × valeurs ; pipelines × valeurs | seulement pour un axe qui change l'interface |
| `constant` | un programme ; valeur fixée à la création du pipeline ; développé à la préparation sous Direct3D 12 pour les seules valeurs inscrites | pipelines × valeurs **utilisées** | tout axe qui ne change pas l'interface (sous réserve de la question 8) |
| `branch` | une valeur lue à l'exécution | aucun programme ni pipeline de plus ; un shader plus lourd | paramètres de matière ; la variante de repli |

Unreal ne connaît que la permutation, plus la spécialisation sur une passe de la seule famille
Vulkan (§17.1 de la spec). La sorte se change par `shader_build.axis.kind_overrides` (projet, par
plateforme) après la mesure `shader.axis.measure`, qui joue l'axe sous les trois sortes sur la carte
ouverte (temps de la carte, temps de création, nombre de pipelines ; `bench/shader-variantes`).

**La variante à branchements** d'une recette est générée par la préparation : ses axes `constant` et
`program` qui ne changent pas l'interface deviennent `branch`. Le bindless rend les ressources d'une
option inutilisée inoffensives (leur indice pointe la ressource neutre). Un axe qui change
l'interface reste un programme ; le nombre de variantes à branchements est compté.

**Budgets (EX-19, SHD-F18).** `shader_build.budget.programs_per_source` et
`shader_build.budget.pipelines_per_recipe` bornent une source et une recette ; la préparation compte
avant de compiler et **échoue** au dépassement en nommant l'axe au plus grand facteur. Leurs défauts
sont **à mesurer** (§9). **Le coût d'un axe neuf (EX-3)** : `shader_build.variants.list` compare la
déclaration au dernier paquet et dit « axe `x` : programmes × 2 (de 8 à 16), pipelines bornés × 2 » ;
chaque préparation l'écrit dans son rapport.

### 3.6 L'inventaire (EX-2, Q-1, SHD-F3, SHD-F8)

L'inventaire est la liste de **tous** les pipelines d'un jeu, par API : recette, valeurs des axes,
clé repliée, et des **statistiques par variante** (première image d'usage, nombre d'usages, durée de
création mesurée, usages en repli). Trois sources :

1. **Les recettes du moteur et des modules** choisis, avec **toutes les valeurs que les niveaux de
   rendu et les réglages déclarés du projet peuvent atteindre** (un réglage déclare les valeurs
   d'axes qu'il commande ; la préparation en fait le produit borné par le budget) ;
2. **Le contenu** : pour chaque scène et chaque asset, les matières × familles de géométrie × passes
   que le renderer déclare ; pour un configurateur, toutes les options de son catalogue (§3.17) ;
3. **Les cas imprévus captés** en développement (`shader.inventory.capture`), exportés par
   `shader.inventory.export` et versés par `shader_build.inventory.import`. Une capture n'est jamais
   la seule source (SHD-F8).

Le compte par API est écrit dans le paquet (`shader.inventory.get`). Un cas imprévu dans un jeu livré
est un défaut de déclaration, compté et nommé. **Au défaut, la partie atteignable de l'inventaire est
préparée tout entière à la première porte** (§3.8) : le paquet en marque chaque entrée (atteignable
par le jeu livré, ou seulement en développement), et la porte prend toutes les entrées atteignables,
pas seulement celles de la première scène.

### 3.7 Structures partagées, réflexion (EX-8, EX-12, EX-18, S1)

**Une source pour toute structure partagée** entre shader et Rust : données poussées, mais aussi
**tampons lus par indice** (paramètres de matière, objets de la scène GPU, arguments de noyaux).
Chacune est écrite en Slang ; la préparation génère la structure Rust (`#[repr(C)]`, remplissage
explicite, `bytemuck::Pod`) et sa constante `LAYOUT_HASH` (un `t3dd_collections::ContentHash` des
champs, types et décalages, fait par `ContentHasher` : la seule empreinte de contenu du moteur, aucun
appel direct à `blake3`), plus deux empreintes que l'essai ordinaire relit : **`SOURCE_HASH`**, le `ContentHash` de **la fermeture de ses sources** (la source Slang de la structure et chaque module qu'elle importe, de proche en proche, dans l'ordre de leurs chemins relatifs : un module importé changé change l'empreinte), et **`GENERATED_HASH`**, le `ContentHash` du texte généré lui-même, cette ligne exclue (un fichier retouché à la main ne lui correspond plus). Les
fichiers générés sont versionnés dans la crate propriétaire (`src/shaders/generated.rs`), **sans
script de build** (DEC-094). **Deux gardes, rangés selon ce qu'ils exigent** :

- **sans `slangc`, partout** : l'essai ordinaire `generated_files_follow_the_hash_of_their_sources` de
  `t3dd_shader_build` relit chaque fichier généré de l'espace de travail, refait l'empreinte de la
  fermeture de ses sources d'aujourd'hui et celle de son propre texte, et les compare à `SOURCE_HASH` et
  à `GENERATED_HASH` ; une source ou un module importé changés sans régénération, comme un fichier
  généré retouché à la main, le font tomber, sur toutes les machines et dans la CI, sans compilateur
  (le parcours des imports lit les lignes `import` du texte, sans compiler) ;
- **avec `slangc`, sous le garde existant** (`workspace.md` amendement 49 point 6, amendement 50
  point 16) : `shared_structs_match_their_slang_source` (le nom que `renderer.md` amendement 1 point 12
  réserve) régénère chaque fichier depuis la réflexion de `slangc` et le compare octet pour octet, et
  `bindings_out_of_date_fail_the_check` vérifie que `shader_build.check` échoue sur un fichier en
  retard ; tous deux vivent dans le module `sealed_tests` de `t3dd_shader_build`, ignorés par défaut
  et lancés par l'étape `sealed-draw` ; **sans `slangc`, ils sont sautés et le disent** (`skipped: no
  slangc`, lancés par leur nom ; l'étape, elle, dit « not run, slangc is missing » et ne prétend
  jamais qu'ils ont tourné). Aucune étape neuve de `tools/check.sh`.

Chaque interface porte l'empreinte de chaque structure qu'elle
lit ; `ShaderSystem::declare` les compare à celles compilées dans le jeu : un écart est refusé **au
chargement** (`shader.layout_mismatch`, avec le nom de la structure), jamais au dessin.

**Le fichier fait à la main de `t3dd_geometry`** (M9). `crates/t3dd_geometry/src/shaders/generated.rs`
(`MeshletHeader`, miroir de `shaders/meshlet.slang`) est écrit à la main en attendant ce design
(`renderer.md` amendement 1 point 12). `shader-build-L1` le **régénère** par
`shader_build.bindings.generate` (avec `LAYOUT_HASH`, `SOURCE_HASH` et `GENERATED_HASH`), et ajoute la déclaration de la
structure au manifeste de la crate (`crates/t3dd_geometry/shaders/manifest.toml`, neuf) : deux fichiers
de `t3dd_geometry`, nommés **par exception** dans sa ligne du §14. **L'essai
`meshlet_header_follows_its_slang_source`** (`crates/t3dd_geometry/tests/build.rs`), qui relit le texte
de la source à la main, **est retiré par le même lot**, dans le même commit que la régénération : ce
qu'il promettait (la structure suit sa source, champ pour champ, en alignement scalaire) est tenu
plus fort par les deux gardes ci-dessus (la réflexion du compilateur lui-même, et l'empreinte de la
source partout) ; le garder serait une seconde lecture de la même source (DEC-072). Aucune promesse
n'est retirée (DEC-264) : l'essai change d'écriture, pas de promesse.

**Règle de disposition** : alignement **scalaire** sur les trois API, sans règle de 16 octets par
élément de tableau (Unreal l'impose, §17.7 de la spec). L'essai `push_layout_identical_on_all_targets`
lit les trois réflexions et compare ; repli écrit au §13.2.

**Le bloc des données poussées, et la convention de liaison (M10).** La frontière lie trois choses,
et seulement elles : **les ressources à la liaison 0, les échantillonneurs à la liaison 1, les données
poussées à la liaison 2** (`gpu.md` amendement 65 ligne 4 (c)). Une source n'écrit jamais une liaison
elle-même : elle importe le module Slang du moteur **`t3dd_binding.slang`** (une seule écriture, rangée
dans `crates/t3dd_shader_build/shaders/`, mise sur le chemin d'import de chaque compilation par la
chaîne), qui déclare les trois. **Exception nommée** : les shaders d'essai de la frontière
(`crates/t3dd_metal_bridge/tests/shaders/`, `triangle.slang`, `depth_pair.slang`, `write_args.slang`,
écrits par `metal-pont-dessin`) **gardent leurs propres déclarations**, qui suivent la même convention
à la main : la frontière et ses essais ne dépendent d'aucun fichier de l'outil, scellés par
l'outillage avant que `t3dd_shader_build` existe ; leurs essais de dessin prouvent la convention (un
bloc mal lié dessine faux). Ils ne passent à `t3dd_binding.slang` que si un lot le demande, par
exception dite. Pour le bloc des données poussées, le module du moteur déclare :

```slang
// t3dd_binding.slang (sketch): the push block of an entry point, at binding 2 on every API
[[vk::push_constant]] ConstantBuffer<PushBlock> push : register(b2);
```

- **Metal** : `slangc` traduit `register(bN)` en `[[buffer(N)]]` ([Slang, *Metal-specific
  functionalities*](https://github.com/shader-slang/slang/blob/master/docs/user-guide/a2-02-metal-target-specific.md) :
  « Slang will map `register(tN)`, `register(uN)` and `register(bN)` to `[[buffer(N)]]` ») : le bloc
  arrive à l'indice 2, celui que pose la frontière. Vérifié sur la machine de mesure le 2026-12-14 avec
  `slangc` 2026.24 : la source ci-dessus donne `PushBlock constant* push [[buffer(2)]]`, et une
  ressource déclarée `register(t0)` donne `[[buffer(0)]]`.
- **Vulkan** : `[[vk::push_constant]]` en fait le bloc de constantes poussées ; « All push constants
  follow the std430 layout by default », et un point d'entrée n'en emploie qu'un
  ([Slang, *SPIR-V specific functionalities*](https://github.com/shader-slang/slang/blob/master/docs/user-guide/a2-01-spirv-target-specific.md)).
- **Direct3D 12** : un tampon de constantes au registre `b2`, que la signature racine de `d3d12-L2`
  présente en constantes racine, au registre lu dans la réflexion.

**Pour rester scalaire sur les trois API**, le bloc des données poussées suit une **forme close**, la
seule où les quatre règles en jeu (scalaire, `std430` de Vulkan, empaquetage des tampons de
constantes de HLSL, alignement naturel de MSL) donnent les mêmes décalages : **des mots de 32 bits**
(`uint`, `int`, `float`), **des vecteurs de deux ou de quatre** de ces mots, chacun **aligné sur sa
propre taille** (8 ou 16 octets) ; **ni vecteur de trois, ni tableau, ni structure imbriquée** ; la
taille totale arrondie à 16 octets par un remplissage écrit. Pourquoi : HLSL « packs data so that it
does not cross a 16-byte boundary », « every element in an array is stored in a four-component
vector » et chaque structure « forces the next variable to start on the next four-component vector »
([Microsoft, *Packing rules for constant variables*](https://learn.microsoft.com/en-us/windows/win32/direct3dhlsl/dx-graphics-hlsl-packing-rules)) ;
sous Metal, un `float3` occupe 16 octets : vérifié le 2026-12-14 avec `slangc` 2026.24, un bloc
`{ float3 a; float b; }` donne `b` au décalage 16 sous Metal, 12 en scalaire. Un vecteur aligné sur
sa taille ne franchit jamais une frontière de 16 octets, d'où les mêmes décalages partout. La chaîne
**refuse** tout autre bloc à la préparation, en nommant le champ (`shader_build.push_block_shape`) ;
la structure Rust générée est identique, son `LAYOUT_HASH` comparé au chargement ; sa taille est le
`push_bytes` de la description (≤ `gpu.push_data_bytes`, `gpu.md` amendement 65 ligne 4 (d)). Les
structures plus riches (paramètres de matière, objets de la scène, arguments de noyaux) ne passent pas
par ce bloc : elles sont **lues par indice** dans des tampons structurés, où la règle scalaire du §3.3
s'applique (`-fvk-use-scalar-layout` sous Vulkan). La chaîne lit aussi, dans la réflexion de chaque
point d'entrée, que ses liaisons sont 0, 1 et 2 et rien d'autre ; une autre est refusée
(`shader_build.binding_outside_convention`). Essais `push_block_outside_its_shape_is_refused`,
`bindings_follow_the_convention` (`shader-build-L1`).

**La réflexion remise au graphe de rendu.** `PipelineReads` est rempli par `shader` et gardé par
`gpu` avec le pipeline (G-S2) : `render_graph`, qui ne requiert que `gpu`, la lit sans dépendre de
`shader`. La correspondance jeton ↔ champ est au graphe : les structures générées ont un écrivain
typé par champ d'indice, que le graphe relie au jeton résolu dans ses builds de validation, hors du
chemin chaud.

### 3.8 Préparer : la porte de chargement, la largeur, les créations d'avance (C-3, S1, EX-1, EX-6, Q-4, Q-10)

**Tout pipeline passe par `shader`.** Un propriétaire de passes obtient ses `PipelineId` par
`ShaderSystem::request(recette, valeurs, besoin, propriétaire)`. `shader` remplit la description,
crée par `gpu.create_pipeline` (état `Pending`), ou rend le pipeline existant.

**C-3, tel qu'il est promis aujourd'hui, et tenu sans rien retirer.** La promesse est écrite à quatre
endroits : `gpu.md` §3.14 (le compteur `created_after_load`, qui compte **toute** création après
`GpuDevice::mark_loading_done`) et §12 (l'essai bloquant `no_pipeline_created_after_load`), la règle 05
(« le banc échoue si le compteur bouge après la fin du chargement »), la recommandation R7 (g) de
l'étude GPU, et le brief de P2 (D6 : « zéro compilation de pipeline après le chargement »). Ce design
la tient **telle quelle** : au défaut (`shader.after_load.creations = none`), aucune création, d'aucune
sorte, n'a lieu dans un jeu livré après la fin du chargement. Pour cela :

1. **Toute la partie atteignable de l'inventaire est demandée `ForLoad` à la première porte** (§3.6 :
   le contenu de toutes les scènes du jeu, toutes les valeurs que les niveaux de rendu et les réglages
   déclarés peuvent prendre, toutes les options d'un catalogue) ; elle reste résidente jusqu'à l'arrêt
   du module (Q-10).
2. **Après la porte, `request` ne crée plus rien** : une demande `Ahead` ou `Reconfigure` trouve son
   pipeline déjà prêt, puisqu'il est à l'inventaire ; une combinaison absente de l'inventaire est un
   **cas imprévu** (§3.9) : repli, compté, capté, jamais créé.
3. **Les créations du développement** (rechargement à chaud, `shader.axis.measure`, `shader.prepare.run`
   lancé à la main) n'existent que dans l'hôte éditeur et une sortie de développement ; elles font
   bouger le compteur, honnêtement. Le banc de C-3 joue une sortie de livraison, aux réglages par
   défaut, et n'en lance aucune.
4. **Les politiques qui créeraient après le chargement** (`shader.after_load.policy = fast_link` ou
   `background`, §3.9) ne sont jamais le défaut d'un jeu ; un projet qui les choisit fait bouger le
   compteur, et le banc de C-3 le dit.

Le coût de cette lecture est le temps de la première porte d'un très grand jeu (tout l'inventaire
d'un coup) : il est mesuré et publié (Q-4, `bench/pipelines-chargement`, à un worker et à tous).

| Besoin | Quand | Effet au défaut (`after_load.creations = none`) | Effet sous la lecture (a) de la question 1 (`after_load.creations = ahead`) |
|--------|-------|----------------------------------------------|------------------------------------------------------------------------------|
| `ForLoad` | pendant un chargement | entre dans la porte : le chargement ne finit pas avant `Ready` ou `Failed` | idem |
| `Ahead` | chargement progressif d'un asset prévu (P4, P6), pendant le jeu | rend le pipeline déjà prêt ; absent de l'inventaire : cas imprévu (§3.9) | création hors de la porte, cause `ahead`, sous plafond et budget (ci-dessous) ; l'asset n'est prêt à dessiner qu'avec ses pipelines |
| `Reconfigure` | un réglage changé demande un autre jeu de variantes | rend les pipelines déjà prêts (toutes les valeurs atteignables sont à l'inventaire) ; l'ancien rendu reste jusqu'à la bascule au point de service | création en fond, cause `reconfigure`, même budget ; l'ancien rendu reste jusqu'à ce qu'elles soient prêtes |
| `OnDemand` | un dessin découvre une combinaison après le chargement | **aucune création** : repli (§3.9) | idem, cause `on_demand` si une politique non défaut en crée |

**Si le mainteneur répond (a) à la question 1** (et seulement alors) : la demande G-S4 à `gpu.md` entre
en vigueur (une cause par création, des compteurs par cause), la définition de C-3 s'amende dans la
règle 05 et dans le brief de P2 (« créations **à la demande** après le chargement : 0 », les autres
causes publiées à part : écart déclaré au §13.1), et la valeur `ahead` de
`shader.after_load.creations` est déclarée, offerte à un projet dont le monde ne tient pas en une
porte ; le défaut d'un projet neuf reste `none`. **Tant que la question n'est pas tranchée, ou si elle
l'est en (b)**, G-S4 n'est pas écrite, la valeur `ahead` n'existe pas, et l'essai
`no_pipeline_created_after_load` de `gpu.md` reste le juge de C-3, tel qu'il est validé. L'essai de
`render-graph.md` §12 (`recompiling_the_graph_compiles_no_pipeline`) est tenu sous les deux réponses.

**S1, tenue telle que `render-graph.md` (VALIDÉ) l'écrit.** `graphe-L1`, en cours de code sur la
branche `lot/graphe-L1`, écrit ce que dit §3.6 de `render-graph.md` : chaque passe déclare ses
pipelines (`PassDecl::pipeline(id)`), et **la forme compilée en tient la liste**, « donnée à
`shaders-et-pipelines.md` au chargement ». Ce design **reçoit cette liste**, sans rien demander de la
changer : la façade, à chaque forme compilée pendant un chargement, la remet à
`ShaderSystem::admit_shape(device, pipelines, owner)`. `shader` y vérifie que chaque identifiant vient
de lui (un identifiant inconnu est refusé, `shader.unknown_pipeline`, avec la forme qui le déclare),
fait entrer dans la porte ceux qui ne sont pas prêts, et compte la forme comme propriétaire de chacun
(Q-10). Une forme compilée **après** le chargement (cent recompilations de l'essai du graphe) passe
par la même fonction : ses pipelines sont déjà prêts, rien n'est créé ; un identifiant non prêt y est
compté et la passe est sautée avec son groupe, comme `render-graph.md` le dit. La liste n'est donc
pas une seconde source : les identifiants viennent de `shader` (`request`), la liste les rattache à la
forme et à la porte. Les deux autres points demandés à `render-graph.md` (le refus nommé d'un écart de
cibles, la déclaration des variantes de repli) partent dans un lot à part, `graphe-accord-pipelines`
(§13.6, §14), sur des fichiers neufs, après `graphe-L1` : rien de `graphe-L1` n'est à refaire.

**La façade attend la porte** avant `GpuDevice::mark_loading_done` (demande à `core.md`).

**La largeur, API par API.** Qui fait le travail d'une création, et sur quel fil :

| API | Ce que fait une création | Drapeau de la tâche, plafond | Largeur |
|-----|--------------------------|------------------------------|---------|
| Metal 4 | `MTL4Compiler` asynchrone, sur une file de qualité de service choisie ; « multithread par défaut, s'adapte au matériel » ([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)) | aucune tâche du moteur : la fonction de fin de Metal prévient `gpu` | le compilateur répartit lui-même |
| Metal 3 | **création asynchrone** : `newRenderPipelineStateWithDescriptor:completionHandler:` « rend la main tout de suite », la fonction de fin est appelée quand le pipeline est prêt ; `shouldMaximizeConcurrentCompilation` de l'appareil fait employer « autant de fils que possible » à la compilation ([WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/)) ; demande G-S8 à `gpu.md` | aucune tâche du moteur | le système répartit ; la compilation maximale est allumée pendant la porte et éteinte dès `mark_loading_done`, pour rendre les cœurs à l'image |
| Vulkan | un appel de création par pipeline, sur le fil appelant, **non coupable** | tâche de fond de `gpu` (bande `Deferred`, `gpu.md` §3.14), **sans** `TaskFlags::BLOCKING` : elle calcule, elle ne dort pas (le drapeau est réservé à un fil qui s'endort sur une entrée-sortie, `ordonnanceur.md` §3.13) ; `task.service.max_blocking` ne s'applique donc pas | les workers de la famille de service (`s` de `ordonnanceur.md` §3.3) |
| Direct3D 12 | un appel de création par pipeline, **non coupable** | idem | idem |

**Ce que cela donne selon la machine.** Une création non coupable ne peut pas tourner sur un worker de
frame (elle n'est pas un « travail en pas », `ordonnanceur.md` §3.13). Sur un PC de seize cœurs d'un
seul niveau, la règle de §3.3 de l'ordonnanceur donne `s = 1` : la porte préparerait sous Vulkan et
Direct3D 12 **sur un seul fil**. Sur la machine de mesure (Metal), rien de cela ne joue. **Demande
d'amendement à `ordonnanceur.md`** (§13.6), qui **n'est le prérequis d'aucun lot de ce design** : un
travail non coupable déclaré « préparation » est admis sur les workers de frame **quand aucune piste
ne joue** (écran de chargement, porte d'un éditeur arrêté), et seulement là ; dès qu'une piste joue, il
retourne à la famille de service. Le temps de la porte est publié **à un worker et à tous**
(`bench/pipelines-chargement`) : il dit ce que vaudrait l'amendement et ce que vit une petite machine.
Vulkan offre aussi la création « d'essai » qui échoue au lieu de compiler si le pipeline n'est pas
dans le cache (`VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT`, cœur de Vulkan 1.3) :
proposée à `gpu.md` (G-S8 b) pour servir d'abord, en quelques microsecondes, ce que le cache tient.

**Les créations d'avance pendant le jeu** (lecture (a) seulement). `Ahead` et `Reconfigure` ont un
**plafond** de créations en cours (`shader.ahead.max_in_flight`, défaut 1) et un **budget** de
créations lancées par seconde (`shader.ahead.max_per_second`), parce qu'une création non coupable
sous Vulkan ou Direct3D 12 occupe un worker de service. Leur effet sur la régularité est mesuré :
scénario « chargement progressif » de `bench/pipelines-chargement`, C-6 publié avec et sans créations
d'avance.

**L'ordre** (`shader.prepare.order`). Le but de la porte est sa **fin** : avec m créateurs, lancer
**les créations les plus longues d'abord** (durée lue dans les statistiques de l'inventaire, §3.6 ; à
défaut, la taille des artefacts) borne la fin à 4/3 de l'optimum (ordonnancement « LPT » de Graham,
*Bounds on Multiprocessing Timing Anomalies*, SIAM J. Appl. Math. 17(2), 1969) ; lancer dans l'ordre
de la première image laisserait une création longue partir en dernier et allonger seule la fin. Les
programmes du moteur passent en tête (sans eux, aucune image). **Escalade de priorité** : `shader` ne
remet à `gpu` qu'un nombre borné de créations à la fois (`shader.prepare.in_flight`) et garde le reste
dans sa propre file ; une demande `Ahead` dont l'asset devient nécessaire plus tôt passe en tête. Un
chargement qui dépasse `shader.prepare.warn_after_ms` le dit, avec les pipelines restants ; il ne coupe
jamais.

**Pipelines résidents (Q-10, SHD-F9, CL-8).** Chaque pipeline a un compte de propriétaires (formes,
assets, sorties). Au défaut, tout l'inventaire reste résident jusqu'à l'arrêt du module : rendre un
pipeline obligerait à le recréer, donc à créer après le chargement. Sous la lecture (a), un pipeline
sans propriétaire est rendu après `shader.release.after_unload_ms`. Jamais de minuterie
d'inactivité ; `shader.trim` rend tout de suite ce que plus rien ne demande (un outil de
développement : sous le défaut, ce qui est rendu ne revient qu'au chargement suivant, et le dit).

### 3.9 Jamais d'attente : la chaîne de repli (EX-21, Q-2, Q-11, SHD-F2, SHD-F4, SHD-F21)

Au dessin, le propriétaire pose un `PipelineId` qu'il tient. S'il découvre une combinaison qu'il n'a
pas demandée, il lit la **table des variantes** (`VariantTable::get`, tableau trié publié au point de
service, sans allocation ni verrou) :

1. **la variante spécialisée**, si elle est prête ;
2. sinon **la variante à branchements** de la recette : **même image**, plus lente ; le cas est
   déposé dans une file bornée ;
3. sinon la **matière neutre** du moteur pour cette famille et cette passe, comptée ;
4. sinon la passe est **sautée avec son groupe** (`gpu.pipeline_not_ready`), comptée.

**Un cas déjà vu est compté une fois.** Au point de service, `shader` range chaque cas dans un
ensemble de cas connus (capacité réservée, `shader.unforeseen.distinct_slots`) : `shader.unforeseen`
compte les cas **distincts**, inscrits une seule fois dans la capture ; les dépôts répétés d'un même
cas ne font que monter son compte d'usages en repli. La file de dépôt pleine perd un dépôt, compté
(`shader.unforeseen.dropped`), jamais une attente.

**Pour que le repli tienne avec le graphe de rendu.** `render-graph.md` refuse à l'enregistrement un
pipeline qu'une passe n'a pas déclaré (`undeclared_pipeline`) : le repli d'une passe qui ne déclare que
la variante spécialisée serait refusé. **Aucune règle d'auteur n'est demandée** : `gpu` garde, avec
chaque pipeline, ses deux replis (la variante à branchements de sa recette et la matière neutre de sa
famille et de sa passe, G-S2), que `shader` lui donne à la création ; la compilation du graphe **ajoute
d'elle-même** à la déclaration d'une passe les replis de chaque pipeline qu'elle déclare, lus par
`GpuDevice::pipeline_fallbacks(id)`, et les met dans la liste de la forme (donc dans la porte). C'est
le point (3) de la demande à `render-graph.md`, porté par le lot `graphe-accord-pipelines` (§13.6,
§14). **Avant lui**, le repli d'un pipeline non déclaré est refusé et compté, la passe dessine sans ce
dessin : une perte comptée, jamais une attente ; la première image (§14.1) ne l'emploie pas, son
inventaire étant complet.

**Une liste de pipelines choisis par la carte** (pilotage de niveau 2, T-GPU-12 ; `gpu.md` §3.15 :
tampon indirect dont chaque commande pose son pipeline sous Metal, commandes générées sous Vulkan,
sans objet sous Direct3D 12). Le propriétaire n'y pose pas un pipeline : la carte choisit un **indice**
dans une liste. **Règle** : chaque case de la liste reçoit, par la même chaîne, le meilleur pipeline
prêt de sa recette et de ses valeurs (spécialisé, sinon à branchements, sinon la matière neutre) ;
**l'indice d'une case ne change jamais**, seul son contenu monte en qualité. `shader` remplit les cases
par `VariantTable::fill_list` (sans allocation, dans un tableau que tient le propriétaire) ; quand une
variante spécialisée devient prête, il le dit au point de service, et le propriétaire refait la liste
de `gpu` (`create_pipeline_list`) avec les mêmes indices ; l'ancienne vit jusqu'à son dernier usage
par la carte (retrait au compteur, `gpu.md`). Une case pour laquelle aucun des trois n'est prêt rend
la liste **non prête** : la passe est sautée avec son groupe, comptée, comme un pipeline non prêt
(`gpu.pipeline_not_ready`) ; jamais une case vide, que la carte lirait. Essai
`gpu_chosen_list_slot_falls_back_without_waiting` (`shader-L1`).

**Après le chargement, rien n'est créé par défaut** (`shader.after_load.policy = never`) : le cas
imprévu est capté, versé à l'inventaire (§3.6) et préparé au chargement suivant. Autres valeurs, jamais le défaut d'un jeu
temps réel, et chacune fait bouger le compteur de C-3 quand elle crée : `fast_link` (lier à partir de morceaux déjà compilés, §3.15), `background` (compiler la
spécialisée en fond, comme Godot 4.4 :
[documentation](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html)),
et `wait_offline`, réservée à une sortie dont l'horloge est hors temps réel (§3.17).

**Un écart de cibles n'est pas un cas imprévu** : si la forme des cibles d'une passe diffère de la
`TargetShape` d'un pipeline qu'elle déclare, la compilation du graphe **refuse en le nommant**, avec
un code du domaine `render_graph` (`render_graph.target_mismatch`), sauf cibles flexibles sous Metal 4
(point (2) de la demande à `render-graph.md`, lot `graphe-accord-pipelines`).

**L'image égale** : `branching_matches_specialized_image` rend chaque recette du moteur sous ses deux
formes et compare ; une recette qui diffère est refusée à la préparation. **La tolérance dépend de la
cible** : cible normalisée sur n bits (8 bits, 10 bits de HDR10, 16 bits) : au plus
`shader.check.branching_tolerance` pas de quantification de **cette** cible par canal (1 pas : 1/255 sur
8 bits, 1/1023 sur 10 bits) ; **cible flottante** (16 ou 32 bits, image linéaire étendue ou HDR) : écart
relatif au plus `shader.check.branching_tolerance_relative` (défaut 2⁻¹⁰, l'écart entre deux nombres
voisins d'un flottant de 16 bits autour de 1), avec un plancher absolu de 2⁻¹⁴ (le plus petit
flottant normal de 16 bits) pour les valeurs proches de zéro. **Pourquoi pas zéro** : les deux formes
font les mêmes calculs, mais le compilateur du pilote peut fusionner une multiplication et une
addition dans l'une et pas dans l'autre, d'où un arrondi de différence par chaîne d'opérations. Cet
essai exige une carte et des shaders compilés : il vit dans le module `sealed_tests` de sa crate,
sous le garde existant de l'étape `sealed-draw` (§12) ; **jamais compté comme passé sans avoir
tourné**.

### 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13)

**Un paquet par API** :

| Partie | Contenu |
|--------|---------|
| en-tête | version du format, API, identité du compilateur ; **aucun horodatage** : l'identité du paquet est l'empreinte de son contenu (deux constructions des mêmes sources donnent les mêmes octets) |
| table signée | ses octets, tels quels (forme ci-dessous), et sa signature Ed25519 (64 octets, `gpu.md` §3.14) |
| artefacts | octets par point d'entrée |
| interfaces | `ShaderInterface` : structures et empreintes, réflexion |
| recettes | axes, sortes, état fixe, forme des cibles, variante à branchements |
| inventaire | §3.6, avec ses statistiques |
| archives | archive de Metal (scellée) ; sous Windows, la référence de la base d'états livrée par le magasin |

**La forme de la table signée, reprise telle quelle** (`workspace.md` amendement 50 point 5 ;
`gpu.md` amendement 62 ligne 13 (b)) : **un mot de 32 bits petit-boutiste, la version `1`** ; **le
nombre d'artefacts** (mot de 32 bits petit-boutiste) ; puis **par artefact**, dans l'ordre des
artefacts du paquet, **son empreinte BLAKE3** (32 octets, un `t3dd_collections::ContentHash`), **le
nombre de ses capacités** (mot de 32 bits), et **chacune, sa longueur** (mot de 32 bits) **avant ses
octets UTF-8**. La signature est déterministe (RFC 8032, sans bruit) : une même table et une même clé
donnent la même signature. **Un seul lecteur** : `verify_package` des frontières (`seal.rs` de
`t3dd_metal_bridge`, et ses pendants Vulkan et Direct3D 12 à leurs lots L2) ; **un seul écrivain** :
`t3dd_shader_package::signed_table_bytes`, **sous l'option `write` de la crate, que le jeu et le module `shader` ne prennent pas** (seuls `t3dd_shader_build` et l'outillage l'allument : le jeu livré ne contient pas l'écrivain), avec sa propre erreur, `SignedTableError`, dans le même fichier neuf `src/signed_table.rs` (rien n'est ajouté à `PackageError`, fichier de `shader-L1`), où `shader-build-L1` déplace celui de l'outillage
(`xtask/src/test_shaders.rs`, `table_bytes` et `TABLE_VERSION`) sans en changer un octet ; l'outillage
l'appelle ensuite. « L'ordre des artefacts du paquet » est l'ordre des clés des travaux (§3.11) dans
un paquet du moteur, l'ordre des sources dans le paquet d'essai de l'outillage : la forme ne dit que
l'ordre, l'écrivain le reçoit. Un changement de forme ne toucherait que ces deux places, et ferait
monter la version.

Le paquet est un fichier `rkyv` **lu d'un trait dans un tampon aligné**, **vérifié une fois** (`rkyv`
avec contrôle d'octets, puis `gpu.verify_package`), puis lu en place. **La lecture est un travail de
fond du module** (`core.md` amendement 86 : `ModuleOpener::spawn_background`, validé) : `shader` pose
un `BackgroundWork` qui possède le chemin, lit le fichier et fait le contrôle d'octets de `rkyv` ;
ses `JobTraits` le disent **bloquant** (il dort sur une lecture de fichier : l'étagère bloquante de la
bande `Deferred`, au plus `task.service.max_blocking` à la fois, amendement 86 point 4) ; jamais un
worker de frame, jamais un pas de l'image. Le module reçoit `PackageBytes` dans `background_done`, au
point de service, appelle `gpu.verify_package` (une vérification de signature, une fois par paquet)
et déclare les recettes. Un second chargement du même chemin annule le premier par son ticket.
La projection en mémoire est écartée : elle est `unsafe` (`memmap2::Mmap::map`) et le gain
est nul pour un fichier lu une fois. Pas de compression en P2 (P4).

**Le poids du paquet, et la vie de ses octets.** Ordre de grandeur, à mesurer : le paquet du moteur
en P2 compte quelques dizaines de programmes, de l'ordre de 1 à 5 Mio par API ; un jeu de 2 000
programmes, de l'ordre de 20 à 60 Mio (SPIR-V et bibliothèques Metal de quelques dizaines de Kio
chacune). Les tables (recettes, interfaces, inventaire) restent en mémoire tant que le module vit ;
les **octets des artefacts** suivent `shader.package.keep_bytes` : `release_after_load` (rendus une
fois la porte passée) ou `keep`. **Le défaut est une règle** : `release_after_load` quand plus rien ne
peut créer après la porte (sortie de livraison, `after_load.creations = none`, aucun rechargement),
puisque les octets n'y servent plus ; `keep` sinon (hôte éditeur, rechargement, lecture (a) de la
question 1), pour recréer sans relire le disque ; une création tardive qui les trouve rendus relit le
fichier par le même travail de fond, hors image. Le poids réel et la mémoire tenue sont publiés par `bench/pipelines-chargement`.

**Archive de Metal (Q-6, SHD-F14, CL-15).** À la préparation, l'inventaire est exporté en script de
pipelines ; `metal-tt` en tire des binaires pour les familles de `shader_build.archive.metal.gpu_families`
(défaut : **les familles que porte la cible de déploiement** du projet, version minimale des systèmes
d'Apple visés), à côté de la forme intermédiaire
([WWDC22 10102](https://developer.apple.com/videos/play/wwdc2022/10102/)). Au chargement, la création
cherche d'abord dans l'archive (`MTL4Archive` : forme intermédiaire, binaires propres au GPU et au
système, ou les deux, [documentation](https://developer.apple.com/documentation/metal/mtl4archive)) ;
un binaire refusé retombe sur la forme intermédiaire, au chargement.

**Base d'états de Windows (Advanced Shader Delivery).** Une SODB est « un fichier indépendant du GPU
qui contient les shaders et les pipelines », compilé par la plateforme par famille de carte
([spécification](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html)).
`shader_build.archive.generate` l'écrit par l'outil de Microsoft lancé à part, sous Windows.
**Disponibilité, tranchée par le billet de Microsoft du 2026-10-21** : « largement disponible dans
l'écosystème Windows », sur cartes AMD (RDNA 1 à 4), Intel (Arc B570, B580, Core Ultra séries 2 et 3),
NVIDIA (toutes les RTX) et Qualcomm (Snapdragon X2), Windows 11 24H2 au moins, par le Microsoft Store
et l'application Xbox sur PC, « bientôt » par l'Epic Games Store et Steam
([billet](https://devblogs.microsoft.com/directx/advanced-shader-delivery-is-available-now-across-hardware)).
**Plusieurs bases par jeu** (découpées par contenu téléchargeable) depuis Agility 1.620, mais « la
prise en charge de plusieurs bases par titre depuis Xbox n'est pas disponible pour l'instant »
([annonce du 2026-10-28](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/)) :
`shader_build.archive.generate` écrit **une base par sortie Xbox**, une par paquet de contenu
ailleurs. Le chemin est conçu, non mesuré (aucune machine Windows ici) ; il ne dépend plus que du
magasin choisi par le projet.

**Vulkan** n'a pas de forme préparée neutre de la carte ; le cache du pilote et les binaires KHR sont
à `gpu.md` §3.14.

**Invalidation (EX-15, Q-5, CL-10, CL-14).** `DriverIdentity` change : `shader.cache_invalidated`,
recompilation au chargement suivant. Aucune purge en bloc.

**Le cache du pilote se vide par commande** (`shader.pipeline_cache.clear`), par une fonction de
`gpu` qui seule y touche (G-S5) ; **l'archive moissonnée en développement** par le sérialiseur de
Metal 4 s'exporte par `shader.archive.export`, par une fonction de `gpu` (G-S6) : la frontière est
seule à écrire ces fichiers (`gpu.md` §3.14).

