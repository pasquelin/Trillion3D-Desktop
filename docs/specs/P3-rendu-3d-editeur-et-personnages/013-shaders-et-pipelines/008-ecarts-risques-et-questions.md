# Shaders et pipelines — 13. Écarts, risques, questions ouvertes … 13.6 Ce que ce design demande aux autres designs
Index : [Sommaire et validation](001-shaders-et-pipelines-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| **Seulement si la question 1 est tranchée (a)** : D6 du brief de P2 (« zéro compilation de pipeline après le chargement, compteur à l'appui »), C-3 de la règle 05, la recommandation R7 (g) de l'étude GPU et l'essai `no_pipeline_created_after_load` de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` comptent **toute** création après le chargement ; la lecture (a) ne compterait que les créations **à la demande**, les créations d'avance du chargement progressif étant publiées à part. C'est le retrait d'une promesse validée : il ne se fait que sur la réponse du mainteneur (DEC-264), par l'agent qui conduit, dans les quatre textes ensemble | un monde ouvert crée des pipelines pendant le jeu, sous plafond et budget, comptés et publiés ; C-6 mesuré avec et sans | sans objet si la réponse est (b) ou si la question reste ouverte : le design tient alors la promesse telle quelle (§3.8) |
| **Rust-GPU dans un outil isolé avec sa chaîne de nuit** (modèle de DEC-212, qui ne couvrait que l'export web) ; l'essai de T-WEB-10 étendu à cet outil | une chaîne de nuit de plus sur le poste ; les crates de shaders en Rust hors du workspace | quand rust-gpu tourne en stable ; ou question 5 si le mainteneur préfère P7 |
| **`slangc` lancé à part au lieu de la liaison `shader-slang` 0.1** que nomme `04-stack-imposee.md` | le lancement d'un processus par travail ; chiffré par `bench/shader-compilation` | règle de bascule du §3.11 |
| Le chemin Rust n'est pas livré pour Metal et Direct3D 12 avant B-GPU-8 | un projet en Rust ne cible d'abord que Vulkan, dit et bloqué | seconde partie de B-GPU-8 |
| Direct3D 12, Vulkan, la base d'états et les morceaux ne sont pas mesurés ici | « non mesuré » | première machine de ces API (DEC-148) |
| Les noyaux de `t3dd_gpu_kernels` lus du paquet du moteur, non « embarqués » | un fichier à livrer | précision demandée à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| Sans l'amendement d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, la porte prépare sous Vulkan et Direct3D 12 à la largeur de la famille de service (un seul worker sur un PC de seize cœurs d'un seul niveau) | chargement à froid plus long sur ces machines (publié à un worker) ; aucun effet sur Metal | à l'amendement, qui n'est le prérequis d'aucun lot |
| Une dépendance neuve, `notify` 9.0.0, dans une crate d'outil (jamais dans un jeu) | une crate et sa chaîne (§10), licences contrôlées | permise par DEC-317 ; montrée au mainteneur à son retour |

### 13.2 Risques

| Risque | Ce qui le lève |
|--------|----------------|
| Le Metal de Slang est « expérimental » | B-GPU-8 compare sans GPU les chaînes admises (trois, la quatrième après la question 7) ; `shader-build-L1` mesure leur vitesse sur le GPU et choisit (choix du mainteneur, 2026-12-21) |
| La variante à branchements dépasse la période (× 4,6 sur l'exemple d'Apple) | elle ne sert qu'au cas imprévu, compté ; bancs de C-6 et C-10 invalides s'il en reste (§1) |
| La première porte d'un très grand jeu est longue (tout l'inventaire, au défaut) | ordre « le plus long d'abord », archives et cache du pilote ; mesuré à froid et avec cache ; la question 1 si le mainteneur veut une autre lecture |
| Les créations d'avance pendant le jeu tiennent un worker de service (lecture (a)) | plafond et budget par seconde, C-6 mesuré |
| Le sérialiseur de Metal 4 plante sous plusieurs fils (fil 856142, étude GPU) | un seul fil l'écrit (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; B-GPU-7 |
| Un inventaire incomplet dans un jeu livré | capture en développement ; `inventory_complete_without_capture` ; repli juste |
| La disposition scalaire diffère selon la cible (les vecteurs à trois composantes de Metal) | `push_layout_identical_on_all_targets` ; repli : règle `std430` de Vulkan, par amendement |
| Un disque réseau ne donne aucun événement de fichier | le service le dit et passe au `PollWatcher` (§3.12) |
| La surface `ToolRuns` de `t3dd_process_transport` n'est pas écrite à temps | `shader-build-L1` l'attend ; elle reprend des modules déjà écrits et essayés, un lot court (§14) |

### 13.3 Ce qui n'a pas pu être vérifié

- Sous la chaîne 4 de Metal seulement (question 7) : les constantes de fonction, la disposition
  scalaire et les shaders de tuile. B-GPU-8 les a lus pour les chaînes 1, 2 et 3 (spec 324).
- Le billet de l'app de référence du 2025-02-04, lu par extraits.
- La sortie exacte de la réflexion JSON de Slang sur l'usage des champs par étage. **Vérifié en
  partie** le 2026-12-14 (`slangc` 2026.24, essai local) : elle donne décalages, tailles, liaisons et
  un champ `used` ; elle ne donne **pas** les capacités employées, d'où leur lecture dans les octets
  (§3.4).
- La liste exacte des bits de la partie `SFI0` que pose DXC : la page de LLVM renvoie à
  `DXContainerConstants.def` ; `shader-build-L1` relit ce fichier pour sa table, après la question 7.
- Les fonctions optionnelles de Metal que seule la ligne `// t3dd-needs:` peut dire : la liste se fait
  avec les premières recettes qui en emploient (les atomiques de 64 bits, en P3).
- Le registre `b2` des données poussées sous Direct3D 12 face à la signature racine : écrit par
  `d3d12-L2`, qui lit le registre dans la réflexion ; aucune machine Windows ici.
- Les licences du convertisseur d'Apple, de `metal`/`metal-tt` et de l'outil SODB : lues avant B-GPU-8.
- Les pilotes NVIDIA et Intel pour les programmes partiels.
- Le comportement réel d'Advanced Shader Delivery (des lecteurs du billet du 2026-10-21 disent n'avoir vu
  aucun gain avec un pilote NVIDIA) : aucune machine Windows ici.
- Le délai réel des événements de `notify` sous macOS (FSEvents regroupe ses événements) : mesuré par
  `bench/shader-rechargement`.
- Les liens officiels de la documentation de Slang (fichiers du dépôt) : la page de maturité qui dit
  « expérimental » n'a été lue que sur un miroir de la documentation.

### 13.4 Questions pour le mainteneur (recommandation en premier)

**Qui tranche (DEC-318).** Le mainteneur a délégué la validation de ce design à l'agent qui conduit.
**L'agent qui conduit tranche les questions 2, 3, 4, 6 et 8** à la validation, chaque choix consigné
dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et dans le rapport. **Trois restent au mainteneur** : **la 1**, qui retirerait
une promesse écrite (DEC-264) ; **la 7**, une licence hors de la liste blanche (DEC-061) ; **la 5**, qui
étend DEC-212 (une chaîne de nuit hors de l'export web). Tant qu'elles ne sont pas tranchées, le design
tient sans elles : C-3 reste tel qu'il est promis (question 1), la part DXIL de `shader-build-L1` et la
chaîne (4) du banc attendent (question 7), le lot `shader-rust` ne part pas (question 5).

1. **(au mainteneur) Ce que compte C-3 dans un monde ouvert.** Aujourd'hui, le brief de P2 (D6), la règle 05, l'étude
   (R7 g) et `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (essai `no_pipeline_created_after_load`) comptent **toute** création après le
   chargement ; le design le tient tel quel, et rien ne change si vous ne répondez pas. (a)
   **Recommandé** : C-3 ne compte que les créations **à la demande** (`on_demand` = 0, bloquant) ; les
   créations faites d'avance par le chargement progressif d'un monde ouvert, les reconfigurations et
   les rechargements sont publiés à part ; cela retire une promesse écrite, donc les quatre textes
   s'amendent ensemble (§13.1), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` reçoit G-S4 et un lot de plus (`shader-d-avance`) s'ajoute ;
   (b) garder C-3 tel qu'il est : tout l'inventaire du jeu se prépare au premier chargement (plus long
   au premier lancement d'un grand jeu, tous ses pipelines résidents).
2. **(à l'agent qui conduit) Un cas imprévu après le chargement.** (a) **Recommandé** : variante à branchements tout de suite,
   spécialisée au chargement suivant ; (b) spécialisée en fond tout de suite (comme Godot ; une
   création après le chargement, qui ferait bouger C-3) ; (c) sauter le dessin.
3. **(à l'agent qui conduit) La chaîne de Metal.** (a) **Recommandé** : la choisir à la ligne 235 (choix du mainteneur, 2026-12-21), après la comparaison de B-GPU-8, entre quatre (`slangc` vers
   `metallib` directement, par MSL, par SPIR-V, par DXIL et le convertisseur d'Apple), n'en garder
   qu'une ; la quatrième attend la question 7 et la lecture de la licence du convertisseur : le banc
   la dit « non mesurée », et le choix se fait entre les trois mesurées, sans conclure contre elle ;
   (b) prendre tout de suite DXIL et le convertisseur d'Apple (mûr, sans constantes de
   fonction, la chaîne de l'app de référence ; elle dépend alors de la question 7).
4. **(à l'agent qui conduit) Slang dans l'outil.** (a) **Recommandé** : lancer `slangc` à part, puis la règle de bascule
   (DEC-311, DEC-130) : la bibliothèque par une crate-frontière si elle gagne au-delà du bruit, dans
   le seul processus de l'outil et du service ; (b) la bibliothèque tout de suite.
5. **(au mainteneur) Les shaders en Rust.** (a) **Recommandé** : un outil isolé avec sa chaîne de nuit, sur le modèle
   de DEC-212, l'essai de T-WEB-10 étendu, chaque cible bloquée jusqu'au banc ; (b) reporter le lot à
   P7 (code de jeu).
6. **(à l'agent qui conduit) Les artefacts du moteur.** (a) **Recommandé** : un paquet construit par la préparation et lu au
   chargement, structures Rust versionnées ; (b) des artefacts versionnés et embarqués (dépôt plus
   lourd, script de build).
7. **(au mainteneur) DXC, sous licence NCSA** (permissive, absente de la liste blanche), installé sur les machines de mesure et sur le
   poste comme outil, jamais lié ni livré (les outils d'Apple et de Microsoft sont déjà admis par
   DEC-158). (a) **Recommandé** : l'admettre comme outil de préparation ; (b) pas de DXIL avant une
   autre voie (Direct3D 12 sans shaders).
8. **(à l'agent qui conduit) La sorte des axes par défaut.** (a) **Recommandé** : « constante » pour tout axe qui ne change pas
   l'interface, « programme » sinon, la mesure par plateforme corrigeant ; (b) tout en « programme ».

**Pour information, sans question** : `notify` 9.0.0 (CC0-1.0) est la seule bibliothèque neuve, permise
par DEC-317 ; sa chaîne est au §10.

### 13.5 Questions pour le lecteur de specs

Aucune qui bloque. Utile à P3 : le nombre de pipelines de l'app de référence sur les scènes `cmp-*`, par sa
statistique, lancé par le mainteneur (DEC-068).

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte, et quand |
|--------|---------|------------------------|
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S1** : `GpuDevice::replace_pipeline(id, desc)` — même identifiant, objet natif changé au point de service quand le nouveau est prêt | amendement, avant `shader-rechargement` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S2** : garder avec le pipeline `PipelineReads`, `TargetShape` et **ses deux replis** (variante à branchements, matière neutre), lisibles par `GpuDevice::pipeline_reads(id)`, `pipeline_targets(id)`, `pipeline_fallbacks(id)` | amendement, avant `gpu-L6` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S3** : **`gpu-L6` livre les types de la forme d'un pipeline** — `PipelineDesc` (avec un nom pour les outils, T-GPU-16), `PipelineKind` (étages en `SealedArtifact`), `FixedState`, `TargetShape`, `PipelineReads`, `ConstantValue`, `PieceUse`, avec le contenu du §3.4 — et `GpuDevice::pipeline_key(&desc)`, la clé repliée selon les états dynamiques portés. **Le gabarit et les échantillons multiples** : `FixedState` les porte dès `gpu-L6` (aucun champ retiré), mais sous Metal, tant que le lot `metal-gabarit-echantillons` (`gpu.md` amendement [`064-ce-que-le-lot-metal-pont-dessin-a-trouve-en-codant-15-61`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md), lignes 7 et 18) n'est pas fusionné, une description qui en demande est **refusée à la création, avant tout appel natif, par `gpu.stencil_or_samples_unsupported`** ; `shader` remonte ce refus tel quel (`shader.pipeline_failed`, avec le code de `gpu` et la recette), jamais un pipeline faux en silence ; les recettes de la première image n'en demandent aucun | amendement, avant `gpu-L6` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S4, seulement si la question 1 est tranchée (a)** : une cause donnée à `create_pipeline` (`load`, `ahead`, `reconfigure`, `on_demand`, `reload`) ; les compteurs par cause ; C-3 lit `on_demand`. **Sinon, rien** : `created_after_load` et `no_pipeline_created_after_load` restent tels qu'ils sont validés | amendement, avant `shader-d-avance` (jamais avant la réponse) |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S5** : vider le cache du pilote (`GpuDevice::clear_pipeline_cache`) ; **G-S6** : exporter l'archive moissonnée par le sérialiseur de Metal 4 vers un chemin donné (`GpuDevice::export_harvested_archive`) | amendement, avant `shader-archives` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S7** : les programmes partiels de Direct3D 12 sont établis (Agility 1.620, palier `D3D12_PARTIAL_GRAPHICS_PROGRAMS_TIER_1_0`, [spécification](https://microsoft.github.io/DirectX-Specs/d3d/PartialGraphicsPrograms.html)) : mettre à jour la capacité et l'objet de morceaux du §3.14 | amendement, avant `shader-morceaux` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S8** : (a) sous Metal 3, créer par la fonction de fin (`newRenderPipelineStateWithDescriptor:completionHandler:` et ses jumelles de calcul) au lieu d'une tâche par création, et allumer `shouldMaximizeConcurrentCompilation` de l'appareil pendant une porte, l'éteindre à `mark_loading_done` (WWDC23 10127) ; (b) sous Vulkan, essayer d'abord chaque création avec `VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT` (cœur de 1.3) : ce que le cache tient est servi tout de suite, le reste part en tâche de fond | amendement, avant `gpu-L6` pour (a) (chemin Metal 3 écrit, DEC-241) ; (b) avec la première machine Vulkan |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | §3.15 : `t3dd_gpu_kernels` porte ses sources et structures générées ; ses artefacts viennent du paquet du moteur | même amendement que G-S3 |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **G-S9** : **le moteur de référence vérifie le sceau** comme les frontières : `verify_package` (signature Ed25519 de la table sous `gpu.shader.trust_key`, par `ed25519-compact` sans option, comme la frontière), empreinte de chaque artefact comparée en lisant ses octets, capacités exigées comparées à celles qu'il porte ; mêmes refus (`gpu.artifact_unsealed`, `gpu.artifact_needs_unsupported`) ; il n'exécute pas les octets, il les empreinte ; essais `reference_refuses_an_unsealed_artifact`, `reference_refuses_a_foreign_key` | amendement, avant `gpu-L6`, qui le porte (il écrit la création des pipelines dans ce moteur) |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | **note jumelle à l'amendement 62 ligne 16 (b)** : la clé publique de développement pour l'éditeur et les exemples est posée par l'outillage (`dev.program.launch`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, demande (1) ci-dessous), avec le code de clé de ce design (`t3dd_shader_build`, option `signing`) ; la phrase « c'est elle qui pose la clé publique » est tenue ainsi, et la ligne 16 (b) renvoie à cette note | note de précision, avec l'amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, validable par l'agent qui conduit (DEC-233) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` | **Rien à changer pour S1** : la liste que tient la forme compilée, écrite par `graphe-L1` comme le design validé le dit, est reçue par `ShaderSystem::admit_shape` (§3.8). **Amendement en deux points**, porté par un lot neuf après `graphe-L1`, **`graphe-accord-pipelines`** (fichiers neufs `crates/t3dd_render_graph/src/compile/pipeline_accord.rs` et `crates/t3dd_render_graph/tests/pipeline_accord.rs` ; une ligne `mod` dans le module de compilation, couture nommée à son départ) : (2) **le refus des cibles qui ne s'accordent pas** à la compilation du graphe, lues par `pipeline_targets` (G-S2) : code `render_graph.target_mismatch`, sauf cibles flexibles sous Metal 4 ; essai `target_mismatch_is_refused_at_graph_compile` ; (3) **les replis déclarés d'eux-mêmes** : la compilation ajoute à chaque passe les replis de chaque pipeline qu'elle déclare (`pipeline_fallbacks`, G-S2) et les met dans la liste de la forme ; aucune règle d'auteur ; essai `fallbacks_declared_with_their_pipeline` | amendement de `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` écrit par l'architecte, validé par le mainteneur avec ce design ; le lot part après `graphe-L1` et `gpu-L6` |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | un travail **non coupable** déclaré « préparation » est admis sur les **workers de frame quand aucune piste ne joue** (écran de chargement), **et seulement là** ; il retourne à la famille de service dès qu'une piste joue | amendement ; **prérequis d'aucun lot** de ce design : il élargit la porte sous Vulkan et Direct3D 12 quand il est écrit |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | (1) la façade remet à `ShaderSystem::admit_shape` la liste de chaque forme compilée pendant un chargement, et attend `LoadGate::pending() == 0` avant `mark_loading_done` | amendement, avant `exemple-L3` et `rendu-L1` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | (2) **la surface `ToolRuns` de `t3dd_process_transport`**, sous une option `runs` (§3.11, esquisse au §4) : lancements ponctuels d'un programme quelconque, ses deux sorties dans deux fichiers créés par `create_new`, au plus `max_in_flight` à la fois (refus `Busy` au-delà), un fil d'attente par lancement en vol, échéance, annulation, arrêt de tout l'arbre et récolte, fin remise par `ServiceWaker` et lue par `take_ended` ; **les mêmes modules privés** de l'arbre et de l'attente que `ChildTransport` (aucune seconde écriture, DEC-072) ; rien de l'amendement 74 n'est retiré ; essais `tool_runs_start_and_end_without_polling`, `tool_run_past_its_deadline_stops_its_tree`, `tool_runs_past_capacity_answer_busy` | amendement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` écrit par l'architecte, validable par l'agent qui conduit (DEC-233 : il n'ajoute qu'une surface, ne retire rien) ; lot `core-lancements-ponctuels`, avant `shader-build-L1` |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | (3) **`programs_on_path` dans `t3dd_process_transport`**, hors de toute option (une fonction pure, sans `unsafe` : chaque dossier du chemin du système, joint au nom du programme, gardé s'il est un fichier), déplacée de `xtask/src/commands/check.rs`, qui l'appelle ensuite pour `bash` (`script_shell`, sous tous les systèmes) ; `t3dd_process_transport` devient une dépendance de l'outillage **pour toutes les cibles** (elle n'est aujourd'hui que sous `cfg(unix)`) ; ce lot touche donc `xtask/Cargo.toml` et `Cargo.lock` par exception ; la recherche de `slangc` de l'outil et de l'outillage l'appelle aussi (§3.11) : une seule écriture ; essai `programs_on_path_finds_the_first` | même amendement que (2), même lot `core-lancements-ponctuels` |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | (1) **remplacer une phrase de l'amendement 49 point 8.** La phrase « **Ni cet outil ni `tools/check.sh`** : `cargo run` de l'éditeur ou d'un exemple lit la variable de son shell » **est remplacée** par : « L'outillage pose la clé pour lancer l'éditeur ou un exemple en développement, par la commande `dev.program.launch` : elle lance `cargo run -p <paquet> [args]` avec `T3DD_GPU_SHADER_TRUST_KEY`, la clé publique de développement de la machine, dans l'environnement de l'enfant seul, tirée ou lue par la même fonction que le sceau ; elle ne compile aucun shader d'essai et refuse le profil `release`. » La ligne de la commande entre dans la table des commandes de l'outillage (esquisse au §3.11), avec ses codes `dev.program.*`, et le manuel de l'outillage gagne la section « Launch the editor or an example with the key of development: `dev.program.launch` ». Aucune promesse retirée : la demande de `gpu.md` amendement [`061-le-dessin-sous-metal-en-premier-deux-lots-courts-metal-pont`](../../P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md) ligne 16 (b) (« c'est elle qui pose la clé publique pour les builds de développement de l'éditeur et des exemples ») est tenue, par l'outillage, avec le code de clé de ce design ; (2) **noter** que `xtask/src/test_shaders.rs` et `xtask/Cargo.toml` appellent désormais `t3dd_shader_build` (option `signing`) et `t3dd_shader_package` (option `write`), par de fines enveloppes, et que la forme en dossier du paquet d'essai ne change pas | amendement de précision, écrit avec la validation de ce design, validable par l'agent qui conduit (DEC-233) ; (1) codé par un lot d'outillage neuf, **`outils-lancer-avec-la-cle`** (§14), qui peut partir dès l'amendement validé, sur la fonction de clé de l'outillage d'aujourd'hui, que `shader-build-L1` déplace ensuite sans en changer le nom ; (2) fait par `shader-build-L1`, par exception nommée |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | (3) plus tard, **le sceau cherche `slangc` aussi hors d'Apple**, pour que les modules scellés de `t3dd_shader_build` tournent sous Linux et Windows (SPIR-V, DXIL) sous le même garde | amendement ; **prérequis d'aucun lot** : avec une machine Vulkan ou Direct3D 12 (§12) |
| `docs/regles/05-criteres-chiffres.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/001-chantier-gpu-et-presentation.md`, l'étude `etude-gpu-shaders` (R7 g ; supprimée une fois la spec écrite) | **seulement si la question 1 est tranchée (a)** : C-3 et D6 deviennent « créations de pipeline **à la demande** après le chargement : 0 » ; les autres causes publiées | l'agent qui conduit, à la validation, sur la réponse du mainteneur |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | recettes et matières par manifeste ; sommets lus par le shader ; demandes `ForLoad` ; une matière neutre par famille et par passe | son design (DEC-312, DEC-316) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` | **mettre à jour son §14.1** d'après celui-ci (§14.1) : `shader-L1` n'attend plus l'amendement d'`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (il attend `gpu-L6` et `core-travail-de-fond`) ; `shader-build-L1` n'attend plus d'amendement de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (il attend `shader-L1`, `bench-prep-shaders-metal` publié et `core-lancements-ponctuels`, et sa part DXIL la question 7) ; « ses six demandes » deviennent : G-S2, G-S3, G-S8 (a) et G-S9 à `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, les points (1) à (3) de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (la façade, `ToolRuns`, `programs_on_path`), et l'amendement de précision de `workspace.md` (§13.6) ; G-S4 seulement sous la lecture (a) de la question 1 ; la porte de `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` est déléguée à l'agent qui conduit (DEC-318), et la question 10 est tranchée (DEC-318 : les lots du chemin se fusionnent avant la porte de P1) | amendement de précision de `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, écrit par l'architecte avec la validation de ce design, validable par l'agent qui conduit (DEC-233) |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` | leurs programmes du §3.14 en manifestes | leurs lots |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | domaines `shader` (module) et `shader_build` (crate d'outil, comme `mcp`) | au premier lot, par l'annuaire |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` (P4) | la surveillance générale des fichiers reprend `notify` 9.0.0 (ou mieux, mesure à l'appui), et le service du rechargement des shaders passe par elle : une seule écriture | son design |
| `docs/regles/16-decoupage-en-crates.md`, `tools/crates.tsv` | `t3dd_shader` : « Shader recipes, inventory and pipeline preparation at load time; never waits: branching fallback » ; lignes neuves `t3dd_shader_package` (P2, couche 2, « The one format of a shader package: sealed artifacts, interfaces, recipes, inventory, read once, checked; the one writing of the signed table ») et `t3dd_shader_build` (P2, couche 5, « Shader build chain: Slang and Rust front ends run as separate processes, reflection, generated structures, budgets, sealed packages, system caches export, hot-reload service ») | `shader-L1` (les deux premières), `shader-build-L1` (la troisième) |

