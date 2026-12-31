# Shaders et pipelines — 3. Architecture … 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13) (partie 1/2)
Index : [Sommaire et validation](001-shaders-et-pipelines-sommaire-et-validation.md)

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

**Trois crates, et la sorte de chacune** (`[package.metadata.t3dd] kind`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 ; le contrôle
du graphe des crates ne connaît que `socle`, `module` et `tool`, `xtask/src/crate_graph/manifest.rs` ;
une crate sans `kind` est une bibliothèque ordinaire, comme `t3dd_gpu`) :

| Crate | Couche | `kind` | Ce qu'elle tient | Qui la lie |
|-------|:---:|--------|------------------|-----------|
| `t3dd_shader_package` | 2 | aucun (bibliothèque ordinaire) | **le seul format du paquet** (types `rkyv`, ordre d'écriture, version), sa lecture vérifiée (`read_package`), et, **sous son option `write`, l'écriture du paquet** (`write_package`, R3.3) ; la table signée, sa forme et son écrivain vivent dans `t3dd_gpu_words::seal` (R2.1) ; dépend de `rkyv`, de `t3dd_collections` (`ContentHash`) et de `t3dd_base` (codes d'erreur) seulement (R3.4). **Pas de `t3dd_gpu`** : la table porte les capacités sous leurs noms, en texte, et la frontière seule les traduit (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.14) ; le format n'emploie aucun type de `gpu`. Ainsi l'outillage et l'outil la prennent sans tirer la couche GPU | `t3dd_shader`, `t3dd_shader_build`, l'outillage (`xtask`), plus tard l'export web (P8b) |
| `t3dd_shader` | 2 | `module` (nom `shader`, hôtes `game` et `editor`, `requires = ["gpu"]`, actif par défaut) | recettes, inventaire, porte de chargement, chaîne de repli, table des variantes, comptes ; il ne compile rien et ne signe rien | le jeu, l'éditeur |
| `t3dd_shader_build` | 5 | `tool` | la chaîne de compilation, les structures générées, budgets, cache des travaux, assemblage, exports vers les caches des systèmes, service du rechargement ; **ses options** : `compile` (au défaut : la chaîne, `ToolRuns`, la table des chemins de `t3dd_gpu`, la réflexion), `signing` (seule, sans `compile` : la clé de développement de la machine, la signature, la lecture de `// t3dd-needs:`, la recherche de `slangc` et la lecture de sa version ; aucun lancement de processus), `service` (le service du rechargement : `compile`, `signing` et `notify`) (§3.11) | **avec l'option `signing`** : l'outil `t3dd`, le processus du service du rechargement (`shader_build.service.run`), seuls à tenir la clé privée, et l'outillage, qui ne prend que `signing` (`default-features = false, features = ["signing"]`) ; **sans `signing`** : l'éditeur (comme `t3dd_mcp`), qui lit l'état et les variantes et demande toute compilation au service, processus à part (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.14 : « le service de compilation, un processus à part qui détient la clé de développement ») : la clé privée n'entre jamais dans le processus de l'éditeur ; **jamais un jeu** : le contrôle `tool-in-game` de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` le refuse déjà, aucun amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` n'est demandé pour cela |

**Pourquoi le format a sa crate** : l'outil écrit le paquet, le module le lit, l'export web (P8b) le
relira ; s'il vivait dans le module, l'outil lierait le module entier (son installation, ses
réglages, ses commandes) pour quelques types ; une crate de module ne se lie pas sans ce qu'elle
déclare (D14). Le format n'a qu'une écriture (DEC-072).

**Pourquoi la signature reste dans l'outil, et la forme de la table dans le format.** Écrire les
octets d'une table ne donne aucun pouvoir : sans la clé privée, une table écrite ne passe pas la
frontière. La forme vit donc avec le format, que le jeu lit déjà. La **signature**, elle, et la
clé privée qu'elle emploie, ne vivent que dans `t3dd_shader_build`, qu'aucun jeu ne lie
(`tool-in-game`) : du code d'un jeu ne peut ni tirer la clé ni signer (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.14, P94).

**Module au choix ou socle (DEC-101).** `shader` est un module, **actif par défaut** (table de
`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2, ligne « shaders ») ; il requiert `gpu`. Un projet qui ne le prend pas n'a aucun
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
| Slang (moteur, défaut d'un projet) | `slangc` | SPIR-V direct | DXIL par DXC, appelé par `slangc` (validateur interne de DXC) | la chaîne choisie après la ligne 235 (§3.3 ; choix du mainteneur, 2026-12-21) |
| Rust (option d'un projet) | `cargo gpu` (rust-gpu), dans l'outil isolé | SPIR-V direct | SPIR-V → HLSL (`spirv-cross`) → DXIL (DXC) | SPIR-V → MSL (`spirv-cross`) → bibliothèque Metal (outils d'Apple) |

**Une chaîne par langage et par API** : EX-16 interdit une double chaîne de Metal pour un même
langage (SHD-R17). La réflexion vient de `slangc -reflection-json`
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
| Artefact du moteur | DXIL, modèle 6.6 au moins | SPIR-V 1.6 (Vulkan 1.3) | bibliothèque Metal | format du kit, par l'interface de backend de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.23 | WGSL hors ligne (T-WEB-13) | — | Metal mesuré ici ; SPIR-V validé sur la machine de mesure (`spirv-val`, sous le garde `sealed-draw`) ; DXIL après la question 7 ; les autres conçus, validés sur une machine de mesure de leur API (DEC-148), jamais par la CI, qui n'a ni `slangc` ni carte |
| Chaîne de Metal | — | — | **à trancher par `shader-build-L1` (spec 332)**, après B-GPU-8, parmi quatre : (1) Slang → bibliothèque Metal directement (`slangc -target metallib`, avec la capacité `metallib_4_0` ou `metallib_3_1` : ce sont des **capacités**, pas des cibles ; les cibles Metal sont `metal`, `metallib` et `metallib-asm`, [options de slangc](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md)) ; (2) Slang → MSL → `metal` ; (3) Slang → SPIR-V → `spirv-cross` → MSL → `metal` ; (4) Slang → DXIL → convertisseur d'Apple, qui attend la question 7 (DXC) et la lecture de la licence du convertisseur, et que le banc dit « non mesurée » d'ici là ; une seule reste. **Choix du mainteneur (2026-12-21) :** B-GPU-8 compare sans GPU ; les chaînes admises restent jusqu'à la mesure de leur vitesse sur le GPU, à la ligne du lot `shader-build-L1` (spec 332), qui choisit. **D'ici ce choix, la chaîne (2) sert par défaut** : la chaîne (1) ne donne pas les mêmes octets d'une compilation à l'autre (EX-4, §3.11) | — | — | aucune : les perdantes sont retirées après ce choix | à mesurer ici (banc préparatoire) |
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
qu'il exige** (noms de la table des chemins de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.5, écrits dans la table signée),
l'empreinte de son interface.

**D'où viennent les capacités exigées, API par API.** `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.14 le demande : « la chaîne qui
valide l'artefact écrit aussi ce qu'il exige ». La chaîne fait l'**union de trois sources**, dans cet
ordre, puis écrit chaque nom une fois, triés, dans la table signée :

| API | 1. Lu dans les octets validés | 2. Déduit de la recette | 3. Déclaré à la main |
|-----|-------------------------------|-------------------------|----------------------|
| Vulkan (SPIR-V) | chaque `OpCapability` et chaque `OpExtension` du module : ce sont, par la règle du format, les toutes premières instructions d'un module ([SPIR-V, §2.4 « Logical Layout of a Module »](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html) : « All OpCapability instructions », puis « Optional OpExtension instructions ») ; traduites par une table « capacité SPIR-V → nom de chemin », tirée de l'annexe *SPIR-V Environment* de Vulkan, que `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.14 cite déjà ; **toute capacité ou extension que porte chaque appareil du plancher** (DEC-241) est « sans nom » dans la table : listée, pour qu'elle ne soit pas refusée comme inconnue, mais n'exigeant rien (ainsi `Shader`, `DrawParameters` et l'extension `SPV_KHR_storage_buffer_storage_class`, que `slangc` 2026.24 écrit déjà pour un simple tampon lu, essai local du 2026-12-14) | l'étage et la sorte de pipeline (`PipelineKind`) : tâche et mesh donnent `mesh_shader`, les étages de rayons leur chemin | `// t3dd-needs:` |
| Direct3D 12 (DXIL) | le modèle de shader du conteneur, et le masque de 64 bits de sa partie `SFI0`, qui « dit quelles fonctions optionnelles le shader exige » ([LLVM, *DirectX Container*](https://www.llvm.org/docs/DirectX/DXContainer.html)) ; traduits par une table « bit de `SFI0` → nom de chemin », où les bits du plancher sont « sans nom » de même | idem | idem |
| Metal | **rien** : une bibliothèque Metal ne liste pas ce qu'elle emploie ; seule compte la version du langage **demandée** à `slangc` par la chaîne (la capacité `metallib_3_1` ou `metallib_4_0`, §3.3), qui donne son nom de chemin : elle n'est pas lue dans les octets, elle est connue parce que la chaîne l'a demandée | idem, plus la tuile (`PipelineKind::Tile`) | idem : **la seule source** d'une fonction optionnelle que les octets ne disent pas (par exemple les atomiques de 64 bits) |
| WebGPU (export, P8b) | les directives `enable` du WGSL produit | idem | idem |

**Ce que devient `// t3dd-needs:`** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md) point 6 : « `t3dd_shader_package`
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
`signing` et pas la couche GPU, ne juge que la forme d'un nom (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md) point 14).
La frontière juge toujours le nom au chargement (`verify_package`) : le refus de la préparation vient
plus tôt, il ne remplace pas celui de la frontière.

**Aucune disposition des sommets** : les sommets sont lus par le shader, par indice (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.7).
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

La permutation seule ne suffit pas, d'où ces trois sortes. La sorte se change par `shader_build.axis.kind_overrides` (projet, par
plateforme) après la mesure `shader.axis.measure`, qui joue l'axe sous les trois sortes sur la carte
ouverte (temps de la carte, temps de création, nombre de pipelines ; `bench/shader-variantes`).

**La variante à branchements** d'une recette est générée par la préparation : ses axes `constant` et
`program` qui ne changent pas l'interface deviennent `branch`. Le bindless rend les ressources d'une
option inutilisée inoffensives (leur indice pointe la ressource neutre). Un axe qui change
l'interface reste un programme ; le nombre de variantes à branchements est compté.

**Budgets (EX-19, SHD-R18).** `shader_build.budget.programs_per_source` et
`shader_build.budget.pipelines_per_recipe` bornent une source et une recette ; la préparation compte
avant de compiler et **échoue** au dépassement en nommant l'axe au plus grand facteur. Leurs défauts
sont **à mesurer** (§9). **Le coût d'un axe neuf (EX-3)** : `shader_build.variants.list` compare la
déclaration au dernier paquet et dit « axe `x` : programmes × 2 (de 8 à 16), pipelines bornés × 2 » ;
chaque préparation l'écrit dans son rapport.

### 3.6 L'inventaire (EX-2, Q-1, SHD-R3, SHD-R8)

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
   la seule source (SHD-R8).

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
- **avec `slangc`, sous le garde existant** (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md) point 6, amendement [`049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/049-ce-que-le-lot-outils-sceau-essai-a-trouve-en-codant-le-15-68.md)
  point 16) : `shared_structs_match_their_slang_source` (le nom que `014-rendu-de-la-scene`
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
(`014-rendu-de-la-scene`). `shader-build-L1` le **régénère** par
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
élément de tableau. L'essai `push_layout_identical_on_all_targets`
lit les trois réflexions et compare ; repli écrit au §13.2.

**Le bloc des données poussées, et la convention de liaison (M10).** La frontière lie trois choses,
et seulement elles : **les ressources à la liaison 0, les échantillonneurs à la liaison 1, les données
poussées à la liaison 2** (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61` (archive) ligne 4 (c)). Une source n'écrit jamais une liaison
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
`push_bytes` de la description (≤ `gpu.push_data_bytes`, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61` (archive) ligne 4 (d)). Les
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


#### Règles de réalisation

Chaque règle porte un identifiant stable `Rk.n`, cité par les autres parties.

**R3.3** **L'écriture du paquet** (`write_package`) vit dans `t3dd_shader_package`, sous l'option `write` (comme l'écrivain de la table l'était, R2) : le jeu et le module ne la prennent pas ; les essais de la crate la compilent sans l'option. Mêmes entrées, mêmes octets.

**R3.4** **Dépendances de `t3dd_shader_package`** : `rkyv` (options par défaut : `bytecheck`, `std`, `alloc` ; aucune option ajoutée), `t3dd_collections` (`ContentHash`, `CONTENT_HASH_BYTES`) et **`t3dd_base`** (les codes d'erreur, `error_codes!`, `HasErrorCode`) : `t3dd_base` s'ajoute à la liste R2.1, parce que les refus du paquet portent leur code, comme partout. `rkyv` 0.8 tire `bytecheck`, `ptr_meta`, `rancor`, `rend`, `munge` et leurs macros : licences MIT ou Apache-2.0, `cargo deny check licenses bans` passé.

**R3.11** **Le module** (`module.rs`, `kind = "module"`, nom `shader`, `requires = ["gpu"]`, hôtes `game` et `editor`, actif par défaut) : son état `ShaderState` dans le monde (le système, la table publiée, les réglages) ; **la lecture des paquets par `spawn_background`** (`ReadWork`, marqué bloquant : il lit des fichiers) et leur chargement à `background_done` ; **la table refaite hors du point de service** : le point de service ne copie que ce dont elle se construit (`table_builder`), un travail (`TableWork`) la construit, sa fin la publie ; une seule construction à la fois, la suivante demandée à sa fin. Au repos, le point de service ne coûte rien et n'alloue rien. Le module cesse de retenir le chargement quand les paquets de l'ouverture (`shader.package.dir`) sont lus et la porte ouverte ; la fin du chargement est celle de la couche (R4.4).

**R6.1** **Le mode des nombres réels** (§3.3, §3.5 ; besoin de `cull_instances`, spec 336). Un point d'entrée du manifeste prend la clé `math` : `"fast"`, le défaut, ou `"precise"`. En mode `precise`, l'outil garde les opérations telles qu'elles sont écrites : `slangc` reçoit `-fp-mode precise` et `metal` reçoit `-fno-fast-math`. En SPIR-V, `slangc` marque alors chaque opération `NoContraction`. Le mode entre dans l'identité du programme et dans la clé du travail. D'autres octets donnent une autre empreinte dans la table signée. Une source d'essai scellée est `precise` dès que le manifeste d'un fichier qu'elle inclut le demande : l'essai juge alors le programme livré. Essais : `two_modes_of_the_real_numbers_are_two_keys`, `the_precise_mode_reaches_the_compiler_of_metal`, `the_mode_a_manifest_asks_reaches_the_compiler`.

**R6.2** **Le module de liaison** (§3.7, `crates/t3dd_shader_build/shaders/t3dd_binding.slang`). Une source déclare son bloc de données poussées, écrit `#define T3DD_PUSH_BLOCK <structure>`, puis inclut ce module. Il offre `read_element`, `write_element`, `sample_texture`, `read_texel`, `read_uint_texel` (entiers), `read_depth_texel` (profondeur), `write_texel` (écriture par un calcul) et `texture_size`. Une texture écrite ne se lit pas par ce module : Vulkan ne demande alors que l'écriture sans format, que Vulkan 1.3 garantit. Les tampons lus et les tampons écrits partagent la même liaison de Vulkan. Sous Metal, le bloc est au rang 2, et `T3DD_TARGET_METAL` choisit cette forme.

**R6.3** **La forme des structures partagées** (§3.7). Les matrices sont rangées par colonnes ; `row_major` est refusé. Un booléen est refusé : sa taille change avec la cible. Un réel de 16 bits se lit en Rust comme un `u16`. Un bloc de données poussées tient dans 256 octets. Un champ de rang est dit lu par tous les étages de la recette.

**R6.4** **La variante à branchements** (§3.5) est comptée comme une valeur de plus des axes : ses programmes lisent la valeur dans les données poussées, au lieu d'une constante écrite à la compilation.

**R6.5** **Les capacités refusées** (§3.4). Une capacité de SPIR-V qui dépend d'une option de Vulkan est refusée par son numéro, tant qu'aucun chemin du moteur ne la nomme. `Int64` a son chemin, `shader_int64`. `Int16` n'en a pas encore. Le plancher compte l'indexation non uniforme des textures écrites, comme celle des autres ressources : la frontière de Vulkan doit l'activer.

**R6.14** **Les structures compilées dans le jeu** (§3.7) viennent des recettes déclarées. `ShaderSystem::declare` note l'empreinte de chaque structure que la recette lit, même si aucun paquet ne tient encore la recette. Un paquet lu ensuite se compare à ces empreintes à son chargement. Aucune liste écrite à la main n'existe : `t3dd_shader` est sous les crates qui portent ces structures.

**R6.16** **Ce que le jeu livré n'atteint pas** (§3.6). La clé `development_only` du manifeste le dit. `true` dans une recette vise toutes ses variantes. Une liste de valeurs dans un axe, `[1, 2, 3]`, vise les variantes de ces valeurs. La variante est compilée, scellée et dans le paquet ; l'inventaire la marque « seulement en développement ». La porte du jeu livré ne la crée pas ; celle d'un hôte de développement la prépare. Sans la clé, une variante est livrée. La variante à branchements reste livrée, car elle sert aussi les autres valeurs. La variante de repli d'une recette est la première que le jeu livré atteint : la porte la crée avec les autres. Sont refusés : une matière neutre, un axe `branch`, un axe dont toutes les valeurs sont écartées.
