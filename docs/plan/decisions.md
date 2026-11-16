# Décisions et questions ouvertes

> Journal des décisions qui précisent ou amendent `docs/00-brief.md`.
> Une décision du mainteneur l'emporte sur le brief. Une décision « de préparation » est
> un choix par défaut fait en préparant le dépôt : le mainteneur peut la renverser.

## Décisions du mainteneur

Toutes datées du 2026-11-16.

### Cadre du projet

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-001** | La machine de référence est le MacBook Pro M2 Max de développement. | Metal est le chemin prioritaire et mesuré. Voir `docs/regles/08-machine-de-reference.md`. |
| **DEC-002** | La préparation livre la documentation, l'arborescence, le squelette Cargo et la CI, sans logique Rust. | P0 se réduit à Tracy, à la mesure du temps de build et à la validation du squelette. |
| **DEC-003** | Les specs de lecture d'Unreal sont rédigées dès la préparation. | `docs/specs/` est rempli ; chaque chantier commence par relire et compléter ses specs. |
| **DEC-004** | Les consignes d'agents existent sous deux formes : briefs Markdown (source de vérité) et configuration Claude Code qui y renvoie. | `docs/agents/`, `docs/plan/`, `AGENTS.md`, `CLAUDE.md`, `.claude/`. |
| **DEC-006** | Les agents de lecture tournent sur le modèle Sonnet. | `.claude/agents/lecteur-spec.md`. |
| **DEC-046** | Architecte, implémenteur et conformité tournent sur le modèle le plus capable ; mesures sur Sonnet, comme les lecteurs. | `.claude/agents/`. Ferme O-8. |
| **DEC-043** | Les vérifications automatiques tournent sur GitHub Actions. | `.github/workflows/ci.yml`. Ferme O-6. |
| **DEC-044** | Le dépôt est privé ; il pourra devenir public plus tard. | Rien n'est poussé sans demande explicite. La licence du moteur se choisira à l'ouverture. Ferme O-11. |
| **DEC-045** | Compilateur Rust en version stable ; P0 mesure ce que la version expérimentale ferait gagner, et le mainteneur décide sur ces chiffres. | `rust-toolchain.toml`, P0. Ferme O-9. |
| **DEC-053** | Les jeux créés avec le moteur vivent dans des dépôts séparés ; ce dépôt ne garde que de petits exemples. | P7. Ferme O-12. |
| **DEC-058** | **Le moteur s'appelle Trillion3D Desktop** ; ses crates portent le préfixe `t3dd_`. « Trillion3D » seul désigne le moteur web et son éditeur. | Remplace DEC-008. Dépôt distant : `Trillion3D-Desktop`. Le dossier local garde son ancien nom tant que le mainteneur ne le renomme pas. |
| **DEC-059** | **Langues.** La documentation de développement (règles, plan, specs, études, designs, rapports) reste en français, telle quelle : elle est provisoire et sera supprimée quand le travail sera fait. La documentation d'utilisation s'écrit en anglais ; elle sera traduite plus tard, en une session dédiée. Le code reste en anglais. | Remplace DEC-007. `docs/manual/` ; `docs/regles/07-conventions-rust.md`. |

### Unreal : une référence, jamais un modèle

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-017** | **Unreal est une base d'étude.** Tout agent peut lire son source pour comprendre comment mieux faire. On ne fait jamais pareil ; on fait toujours mieux. | Renverse DEC-011. `docs/regles/01`, §1 et §4 ; chaque design dit en quoi il fait mieux, mesure à l'appui. |
| **DEC-018** | **Nos noms, partout.** Aucun nom venu d'Unreal et aucune référence à Unreal dans le moteur : fonctions, variables, fichiers. Unreal n'est là que pour la comparaison. | `docs/regles/01`, §3 ; `docs/regles/07` ; contrôle automatique des noms. |
| **DEC-027** | **La couche GPU s'appelle « gpu ».** Le mot « RHI » est celui d'Unreal : il ne désigne plus rien dans le moteur. | Crates `t3dd_gpu*`, design `gpu.md`, techniques `T-GPU-*`. |
| **DEC-035** | **Le mot « cook » est gardé** pour la préparation des assets : terme courant du métier, pas un nom propre à Unreal. | Proposé en préparation, confirmé. |
| **DEC-037** | **Unreal reste une référence, pas un projet à copier — y compris à travers Trillion3D.** Ce que Trillion3D tient d'Unreal (des noms, des valeurs par défaut, l'architecture de la lumière indirecte et des ombres) y est en cours de correction et ne se reprend pas. | `docs/regles/11-trillion3d.md` : T3D-10, T3D-11. |
| **DEC-050** | Unreal 5.8 tourne sur la machine de référence. Un agent prépare les scènes de comparaison pendant P2 ; le mainteneur les lance. | P2, P3. Ferme O-10. |
| **DEC-056** | La licence du source Unreal a été vérifiée par le mainteneur : la démarche est compatible. | Ferme O-5. |

### Les règles du moteur

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-005** | **Règle n°3. Tout est pilotable.** Toute action du moteur, sans exception, est jouable depuis un terminal, gérable par MCP et utilisable par une IA via UTCP. | `docs/regles/09-tout-pilotable.md` ; critère C-8. |
| **DEC-029** | **Règle n°4. Tout est réglable.** Rien n'est en dur : toute valeur a un défaut et peut être modifiée. | `docs/regles/10-tout-reglable.md` ; critère C-9 ; design `reglages.md` en P1. |
| **DEC-010** | **Tout en Rust.** Ni Blueprint, ni script visuel, ni C++ dans les projets : le moteur, les outils et les jeux créés s'écrivent en Rust. | Amende D9, la stack et P7. |
| **DEC-042** | **Du Rust propre.** Aucun `unsafe`, rien qui contourne le compilateur. Seule exception : de petites crates-frontière qui enveloppent une bibliothèque non Rust, inscrites sur une liste que seul le mainteneur remplit. | `docs/regles/07-conventions-rust.md`, « Code propre » ; `tools/frontieres-autorisees.txt` ; contrôle automatique. |
| **DEC-026** | **Deux langages de shader, au choix.** Slang et Rust sont tous deux admis ; un réglage de configuration choisit. | P2, `shaders-et-pipelines.md`. |
| **DEC-031** | Les shaders du moteur lui-même sont écrits une seule fois, en Slang ; le Rust est ouvert aux shaders des projets. | Proposé en préparation, confirmé. |
| **DEC-052** | **Le graphe de matière est admis.** Un matériau se décrit en données comme un graphe de nœuds, compilé en shader à la préparation des assets. Il ne décrit que l'apparence : la logique de jeu reste en Rust. | Modèle en P3 (`eclairage.md`), éditeur visuel en P8. Ferme O-4. |

### Plateformes

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-047** | Vulkan et Direct3D 12 sont conçus dès P2 ; seul Metal est codé et mesuré. Ils seront codés quand une machine pourra les lancer. | P2, `gpu.md`. Ferme O-1. |
| **DEC-048** | Reflex, Anti-Lag 2, DLSS, XeSS, DirectStorage et io_uring restent obligatoires pour leur plateforme : conçus, et écrits « spécifié, non mesuré » dans les rapports. | P2, P3, P4. Ferme O-2. |
| **DEC-049** | Metal 3 est le plancher ; P2 mesure ce que Metal 4 apporte, adopté seulement si le gain est mesurable. | P2. Ferme O-7. |

### Périmètre

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-022** | **Un chantier « animation, audio, interface en jeu »**, entre P6 et P7. | Chantier P6b. |
| **DEC-023** | **Audio : l'essentiel.** Lecture, mixage par bus, son spatialisé en 3D, streaming, thread dédié à faible latence, en Rust avec kira. | P6b, `audio.md`. |
| **DEC-024** | **Animation : complète et avancée.** Squelettes, skinning GPU, mélange, machines d'état en données, événements, cinématique inverse, reciblage, animation procédurale, ragdoll, visages. | P6b, `animation.md`. |
| **DEC-025** | **Interface en jeu : le plus performant et le moins gourmand sur un ordinateur.** Le web ne contraint pas ce choix. | P6b, `interface-de-jeu.md`. |
| **DEC-040** | **L'éditeur est bâti sur notre système d'interface**, le même que celui des jeux (`t3dd_ui`), et non sur egui. egui et egui_dock sortent de la stack. | Amende le brief. P6b livre le socle ; P8 construit dessus les composants de l'éditeur. |
| **DEC-039** | **L'éditeur ne coûte rien au rendu 3D.** La vue 3D au centre de l'application garde la performance qu'elle aurait sans l'éditeur autour. | P8 : `bench/editeur-vue-3d`. |
| **DEC-051** | Particules, navigation et IA, séquenceur, terrain, végétation : Trillion3D est étudié d'abord ; leur place dans le plan se décide à l'arrivée au chantier P6b. | Études dans `docs/references/`. Voir O-3. |
| **DEC-020** | **Deux exports.** Un jeu s'exporte en application native ; l'export vers le web est prévu, par Trillion3D. | Native : P7. Web : chantier P8b. |
| **DEC-021** | **Le build d'un jeu passe par l'outillage Rust** : une commande produit l'application, sans système de build externe. | P7, design `application-native.md`. |

### Trillion3D

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-057** | **Trillion3D sert au web et donne des notions.** Le moteur natif doit être bien plus puissant, et faire mieux qu'Unreal dans tous les cas. On ne bride qu'à l'export, selon ce que le moteur web sait faire. | Précise DEC-028. `docs/regles/11-trillion3d.md`. |
| **DEC-028** | Les difficultés que le mainteneur a rencontrées dans Trillion3D (LOD, HLOD, optimisation des triangles, reflets, lumière indirecte) et ce qu'il y a réglé servent de notions ; Trillion3D Desktop gère des niveaux de rendu comme lui. | Études dans `docs/references/` ; design `niveaux-de-rendu.md`. Lu à la lumière de DEC-057 : des notions, pas un plafond. |
| **DEC-019** | **L'interface suit le style de Trillion3D.** | `docs/references/trillion3d-interface.md` ; P8. |
| **DEC-054** | Les deux éditeurs partagent la même convention de nommage, et le même nom et les mêmes arguments quand une action existe des deux côtés ; une table de correspondance est tenue à jour. | P1, `commandes.md`. Ferme O-16. |
| **DEC-041** | **Pour le web, la logique de jeu en Rust est compilée en WebAssembly**, pas traduite en TypeScript. | P7 : l'interface entre le jeu et le moteur existe des deux côtés. P8b. |
| **DEC-055** | L'ajout nécessaire à Trillion3D (chargeur de module WebAssembly, liste des appels du jeu au moteur) est décrit dès P7 ; le mainteneur le réalise dans Trillion3D. | Livrable de P7 : `docs/references/demande-trillion3d-module-de-jeu.md`. Ferme O-15. |
| **DEC-038** | **La licence de Trillion3D ne bloque rien** : le mainteneur en est le propriétaire. | À revoir seulement si Trillion3D Desktop est diffusé à des tiers, ou si Trillion3D reçoit du code d'autres auteurs. |

### Organisation

Proposées pendant la préparation, confirmées en bloc par le mainteneur.

| Id | Décision | Pourquoi |
|----|----------|----------|
| **DEC-009** | Les chemins et noms de symboles Unreal ne sont jamais versionnés : ils vivent dans `.ue-ref/`, ignoré par git. La carte de lecture versionnée reste au niveau des modules. | Le brief interdit les noms de fichiers internes d'Unreal dans le dépôt. |
| **DEC-012** | Le socle de commande (registre, terminal, MCP, UTCP) est conçu en P1, dans `docs/design/commandes.md`. | Chaque système doit pouvoir y enregistrer ses actions dès sa première version. |
| **DEC-013** | Les crates de P0 sont dispensées de la porte « design validé » ; toutes les autres y sont soumises. | Le brief fait de P0 une création directe suivie d'un STOP. |
| **DEC-014** | Les rapports vont dans `docs/rapports/RAPPORT-Px.md`. | Le brief ne fixe pas l'emplacement. |
| **DEC-015** | Découpage en crates de `docs/architecture/crates.md` : provisoire, chaque design peut l'amender. | Le squelette devait exister avant les designs. |
| **DEC-016** | wasmtime reste dans la stack comme cible possible pour du code de jeu Rust isolé ; le design P7 tranche entre natif rechargé à chaud, WASM, ou les deux. | DEC-010 exclut le script visuel, pas la compilation de Rust vers WASM. |
| **DEC-030** | L'interface en jeu est un système à nous, en mode retenu : éléments dans l'ECS, dessin par le renderer du moteur, rien de recalculé ni de redessiné quand rien ne change. Crate `t3dd_ui`. | Lecture de DEC-025 faite en préparation, confortée par DEC-040. Le design doit le prouver par des mesures. |
| **DEC-032** | L'export web est le chantier P8b, après l'éditeur. | Il a besoin des assets, du monde, de l'interface, du code de jeu et de l'application native. |
| **DEC-033** | Le build d'une application native est conçu en P7 : design `application-native.md`, crate `t3dd_bundle`. | C'est en P7 qu'apparaît le premier vrai jeu. |
| **DEC-034** | Le registre de réglages est conçu en P1 (`reglages.md`, `t3dd_settings`) ; les niveaux de rendu en P3 (`niveaux-de-rendu.md`, `t3dd_render_levels`). | Chaque système déclare ses réglages dès sa première version ; un niveau de rendu est un jeu nommé de valeurs de réglages. |
| **DEC-036** | Les études de Trillion3D vivent dans `docs/references/` ; son chemin local est dans `.ue-ref/chemins.md`, non versionné. | Aucun chemin personnel dans le dépôt. |

## Décisions de préparation

Aucune en attente : toutes ont été confirmées ou remplacées par le mainteneur.

## Décisions renversées

| Id | Décision | Renversée par |
|----|----------|---------------|
| DEC-011 | L'agent qui implémente ne lit pas le source Unreal. | DEC-017 : tout agent peut le lire, pour comprendre et faire mieux. |
| DEC-007 | Documentation en français ; code et commits en anglais. | DEC-059 : la documentation de développement reste en français et provisoire ; la documentation d'utilisation s'écrit en anglais. |
| DEC-008 | Nom de travail « rust3D », préfixe `r3d_`. | DEC-058 : le moteur s'appelle Trillion3D Desktop, préfixe `t3dd_`. |

## Questions ouvertes

| Id | Question | Bloque | Proposition |
|----|----------|:---:|-------------|
| **O-3** | Particules, navigation et IA, séquenceur, terrain, végétation : dans quel chantier ? | à trancher en arrivant à P6b | Études de Trillion3D en main (DEC-051), choisir entre un chantier dédié avant P7, une répartition dans les chantiers existants, ou un chantier après P10. |

Les questions O-1, O-2, O-4 à O-16 sont closes : chacune est devenue une décision
ci-dessus. Les numéros ne sont pas réutilisés.

## Comment ajouter une décision

Une ligne dans la table adéquate, avec l'effet sur les documents. Si la décision amende
le brief, l'indiquer aussi en tête de `docs/00-brief.md` et corriger les règles
concernées. Une question tranchée quitte la table des questions ouvertes et devient une
décision.
