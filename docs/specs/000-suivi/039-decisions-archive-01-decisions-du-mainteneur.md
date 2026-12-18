# Archive des décisions — partie 1/13
Index : [decisions-archive.md](038-decisions-archive.md)

## Décisions du mainteneur

Toutes datées du 2026-11-16.

### Cadre du projet

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-001** | La machine de référence est le MacBook Pro M2 Max de développement. | Metal est le chemin prioritaire et mesuré. Voir `docs/regles/08-machine-de-reference.md`. |
| **DEC-002** | La préparation livre la documentation, l'arborescence, le squelette Cargo et la CI, sans logique Rust. | P0 se réduit à Tracy, à la mesure du temps de build et à la validation du squelette. |
| **DEC-003** | Les specs de lecture de l'app de référence sont rédigées dès la préparation. | `docs/specs/` est rempli ; chaque chantier commence par relire et compléter ses specs. |
| **DEC-004** | Les consignes d'agents existent sous deux formes : briefs Markdown (source de vérité) et configuration Claude Code qui y renvoie. | `.claude/agents/`, `docs/specs/000-suivi/`, `AGENTS.md`, `CLAUDE.md`, `.claude/`. |
| **DEC-006** | Les agents de lecture tournent sur le modèle Sonnet. | `.claude/agents/lecteur-spec.md`. Reprise par DEC-084. |
| **DEC-046** | Architecte, implémenteur et conformité tournent sur le modèle le plus capable ; mesures sur Sonnet, comme les lecteurs. | `.claude/agents/`. Ferme O-8. Remplacée par DEC-084. |
| **DEC-043** | Les vérifications automatiques tournent sur GitHub Actions. | `.github/workflows/ci.yml`. Ferme O-6. |
| **DEC-044** | Le dépôt est privé ; il pourra devenir public plus tard. | Rien n'est poussé sans demande explicite. La licence du moteur se choisira à l'ouverture. Ferme O-11. |
| **DEC-045** | Compilateur Rust en version stable ; P0 mesure ce que la version expérimentale ferait gagner, et le mainteneur décide sur ces chiffres. | `rust-toolchain.toml`, P0. Ferme O-9. |
| **DEC-053** | Les jeux créés avec le moteur vivent dans des dépôts séparés ; ce dépôt ne garde que de petits exemples. | P7. Ferme O-12. |
| **DEC-058** | **Le moteur s'appelle Trillion3D Desktop** ; ses crates portent le préfixe `t3dd_`. « Trillion3D » seul désigne le moteur web et son éditeur. | Remplace DEC-008. Dépôt distant : `Trillion3D-Desktop`. Le dossier local porte le même nom. |
| **DEC-059** | **Langues.** La documentation de développement (règles, plan, specs, études, designs, rapports) reste en français, telle quelle : elle est provisoire et sera supprimée quand le travail sera fait. La documentation d'utilisation s'écrit en anglais ; elle sera traduite plus tard, en une session dédiée. Le code reste en anglais. | Remplace DEC-007. `docs/help/` ; `docs/regles/07-conventions-rust.md`. |

### L'app de référence : une référence, jamais un modèle

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-017** | **L'app de référence est une base d'étude.** Tout agent peut lire son source pour comprendre comment mieux faire. On ne fait jamais pareil ; on fait toujours mieux. | Renverse DEC-011. `docs/regles/01`, §1 et §4 ; chaque design dit en quoi il fait mieux, mesure à l'appui. |
| **DEC-018** | **Nos noms, partout.** Aucun nom venu de l'app de référence et aucune référence à l'app de référence dans le moteur : fonctions, variables, fichiers. L'app de référence n'est là que pour la comparaison. | `docs/regles/01`, §3 ; `docs/regles/07` ; contrôle automatique des noms. |
| **DEC-027** | **La couche GPU s'appelle « gpu ».** Le mot « RHI » est celui de l'app de référence : il ne désigne plus rien dans le moteur. | Crates `t3dd_gpu*`, design `gpu.md`, techniques `T-GPU-*`. |
| **DEC-035** | **Le mot « cook » est gardé** pour la préparation des assets : terme courant du métier, pas un nom propre à l'app de référence. | Proposé en préparation, confirmé. |
| **DEC-037** | **L'app de référence reste une référence, pas un projet à copier — y compris à travers Trillion3D.** Ce que Trillion3D tient de l'app de référence (des noms, des valeurs par défaut, l'architecture de la lumière indirecte et des ombres) y est en cours de correction et ne se reprend pas. | `docs/regles/11-trillion3d.md` : T3D-10, T3D-11. |
| **DEC-050** | L'app de référence tourne sur la machine de référence. Un agent prépare les scènes de comparaison pendant P2 ; le mainteneur les lance. | P2, P3. Ferme O-10. |
| **DEC-056** | La licence du source de l'app de référence a été vérifiée par le mainteneur : la démarche est compatible. | Ferme O-5. |

### Les règles du moteur

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-005** | **Règle n°3. Tout est pilotable.** Toute action du moteur, sans exception, est jouable depuis un terminal, gérable par MCP et utilisable par une IA via UTCP. | `docs/regles/09-tout-pilotable.md` ; critère C-8. |
| **DEC-029** | **Règle n°4. Tout est réglable.** Rien n'est en dur : toute valeur a un défaut et peut être modifiée. | `docs/regles/10-tout-reglable.md` ; critère C-9 ; design `reglages.md` en P1. |
| **DEC-010** | **Tout en Rust.** Ni Blueprint, ni script visuel, ni C++ dans les projets : le moteur, les outils et les jeux créés s'écrivent en Rust. | Amende D9, la stack et P7. |
| **DEC-042** | **Du Rust propre.** Aucun `unsafe`, rien qui contourne le compilateur. Seule exception : de petites crates-frontière qui enveloppent une bibliothèque non Rust, inscrites sur une liste que seul le mainteneur remplit. | `docs/regles/07-conventions-rust.md`, « Code propre » ; `tools/frontieres-autorisees.txt` ; contrôle automatique. Complétée par DEC-083 : la condition pour qu'un `unsafe` soit admis. Amendée par DEC-086 : l'agent qui conduit le chantier inscrit la crate, dossier fait. |
| **DEC-026** | **Deux langages de shader, au choix.** Slang et Rust sont tous deux admis ; un réglage de configuration choisit. | P2, `shaders-et-pipelines.md`. |
| **DEC-031** | Les shaders du moteur lui-même sont écrits une seule fois, en Slang ; le Rust est ouvert aux shaders des projets. | Proposé en préparation, confirmé. |
| **DEC-052** | **Le graphe de matière est admis.** Un matériau se décrit en données comme un graphe de nœuds, compilé en shader à la préparation des assets. Il ne décrit que l'apparence : la logique de jeu reste en Rust. | Modèle en P3 (`eclairage.md`), éditeur visuel en P8. Ferme O-4. |

### Plateformes

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-047** | Vulkan et Direct3D 12 sont conçus dès P2 ; seul Metal est codé et mesuré. Ils seront codés quand une machine pourra les lancer. | P2, `gpu.md`. Ferme O-1. Remplacée par DEC-148 (5) : les trois backends s'implémentent en P2. |
| **DEC-048** | Reflex, Anti-Lag 2, DLSS, XeSS, DirectStorage et io_uring restent obligatoires pour leur plateforme : conçus, et écrits « spécifié, non mesuré » dans les rapports. | P2, P3, P4. Ferme O-2. |
| **DEC-049** | Metal 3 est le plancher ; P2 mesure ce que Metal 4 apporte, adopté seulement si le gain est mesurable. | P2. Ferme O-7. |

### Périmètre

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-022** | **Un chantier « animation, audio, interface en jeu »**, entre P6 et P7. | Chantier P6b. Le socle d'interface est remonté en P3b par DEC-063 ; P6b en livre les lots propres aux jeux. |
| **DEC-023** | **Audio : l'essentiel.** Lecture, mixage par bus, son spatialisé en 3D, streaming, thread dédié à faible latence, en Rust avec kira. | P6b, `audio.md`. Le périmètre tient ; le choix de kira est remis en question par DEC-061 et se tranche en P6b (DEC-064, O-17). |
| **DEC-024** | **Animation : complète et avancée.** Squelettes, skinning GPU, mélange, machines d'état en données, événements, cinématique inverse, reciblage, animation procédurale, ragdoll, visages. | P6b, `animation.md`. |
| **DEC-025** | **Interface en jeu : le plus performant et le moins gourmand sur un ordinateur.** Le web ne contraint pas ce choix. | `interface-de-jeu.md`, en P3b pour le socle (DEC-063), en P6b pour les lots propres aux jeux. |
| **DEC-040** | **L'éditeur est bâti sur notre système d'interface**, le même que celui des jeux (`t3dd_ui`), et non sur egui. egui et egui_dock sortent de la stack. | Amende le brief. Le socle et le premier éditeur sont livrés en P3b ; P8 achève l'éditeur (DEC-063). |
| **DEC-039** | **L'éditeur ne coûte rien au rendu 3D.** La vue 3D au centre de l'application garde la performance qu'elle aurait sans l'éditeur autour. | P3b, remesuré en P8 : `bench/editeur-vue-3d`. |
| **DEC-051** | Particules, navigation et IA, séquenceur, terrain, végétation : Trillion3D est étudié d'abord ; leur place dans le plan se décide à l'arrivée au chantier P6b. | Études dans `docs/references/`. Voir O-3. Remplacée par DEC-139 (particules, terrain, végétation), DEC-170 (navigation et IA) et DEC-182 (séquenceur) : chacun a son chantier. |
| **DEC-020** | **Deux exports.** Un jeu s'exporte en application native ; l'export vers le web est prévu, par Trillion3D. | Native : P7. Web : chantier P8b. |
| **DEC-021** | **Le build d'un jeu passe par l'outillage Rust** : une commande produit l'application, sans système de build externe. | P7, design `application-native.md`. |

### Trillion3D

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-057** | **Trillion3D sert au web et donne des notions.** Le moteur natif doit être bien plus puissant, et faire mieux que l'app de référence dans tous les cas. On ne bride qu'à l'export, selon ce que le moteur web sait faire. | Précise DEC-028. `docs/regles/11-trillion3d.md`. |
| **DEC-028** | Les difficultés que le mainteneur a rencontrées dans Trillion3D (LOD, HLOD, optimisation des triangles, reflets, lumière indirecte) et ce qu'il y a réglé servent de notions ; Trillion3D Desktop gère des niveaux de rendu comme lui. | Études dans `docs/references/` ; design `niveaux-de-rendu.md`. Lu à la lumière de DEC-057 : des notions, pas un plafond. |
| **DEC-019** | **L'interface suit le style de Trillion3D.** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` ; P3b, P8. Le style, pas les noms : panneaux, modes et outils portent des noms à nous (DEC-060). Amendée par DEC-081 : l'interface de l'éditeur reprend aussi les panneaux et la disposition de l'éditeur web. |
| **DEC-041** | **Pour le web, la logique de jeu en Rust est compilée en WebAssembly**, pas traduite en TypeScript. | P7 : l'interface entre le jeu et le moteur existe des deux côtés. P8b. |
| **DEC-055** | L'ajout nécessaire à Trillion3D (chargeur de module WebAssembly, liste des appels du jeu au moteur) est décrit dès P7 ; le mainteneur le réalise dans Trillion3D. | Livrable de P7 : `docs/references/demande-trillion3d-module-de-jeu.md`. Ferme O-15. |
| **DEC-038** | **La licence de Trillion3D ne bloque rien** : le mainteneur en est le propriétaire. | À revoir seulement si Trillion3D Desktop est diffusé à des tiers, ou si Trillion3D reçoit du code d'autres auteurs. |

### Organisation

Proposées pendant la préparation, confirmées en bloc par le mainteneur.

| Id | Décision | Pourquoi |
|----|----------|----------|
| **DEC-009** | Les chemins et noms de symboles de l'app de référence ne sont jamais versionnés : ils vivent dans `.ue-ref/`, ignoré par git. La carte de lecture versionnée reste au niveau des modules. | Le brief interdit les noms de fichiers internes de l'app de référence dans le dépôt. |
| **DEC-012** | Le socle de commande (registre, terminal, MCP, UTCP) est conçu en P1, dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`. | Chaque système doit pouvoir y enregistrer ses actions dès sa première version. |
| **DEC-013** | Les crates de P0 sont dispensées de la porte « design validé » ; toutes les autres y sont soumises. | Le brief fait de P0 une création directe suivie d'un STOP. |
| **DEC-014** | Les rapports vont dans `docs/rapports/RAPPORT-Px.md`. | Le brief ne fixe pas l'emplacement. |
| **DEC-015** | Découpage en crates de `docs/regles/crates.md` : provisoire, chaque design peut l'amender. Cela vaut aussi pour les cinq crates et les cinq noms de designs posés le 2026-11-16 pour porter DEC-063, DEC-065 et DEC-066 : `t3dd_scene`, `t3dd_shadows`, `t3dd_sky`, `t3dd_final_image`, `t3dd_editor_tools`. | Le squelette devait exister avant les designs. |
| **DEC-016** | wasmtime reste dans la stack comme cible possible pour du code de jeu Rust isolé ; le design P7 tranche entre natif rechargé à chaud, WASM, ou les deux. | DEC-010 exclut le script visuel, pas la compilation de Rust vers WASM. |
| **DEC-030** | L'interface en jeu est un système à nous, en mode retenu : éléments dans l'ECS, dessin par le renderer du moteur, rien de recalculé ni de redessiné quand rien ne change. Crate `t3dd_ui`. | Lecture de DEC-025 faite en préparation, confortée par DEC-040. Le design doit le prouver par des mesures. |
| **DEC-032** | L'export web est le chantier P8b, après l'éditeur. | Il a besoin des assets, du monde, de l'interface, du code de jeu et de l'application native. |
| **DEC-033** | Le build d'une application native est conçu en P7 : design `application-native.md`, crate `t3dd_bundle`. | C'est en P7 qu'apparaît le premier vrai jeu. |
| **DEC-034** | Le registre de réglages est conçu en P1 (`reglages.md`, `t3dd_settings`) ; les niveaux de rendu en P3 (`niveaux-de-rendu.md`, `t3dd_render_levels`). | Chaque système déclare ses réglages dès sa première version ; un niveau de rendu est un jeu nommé de valeurs de réglages. |
| **DEC-036** | Les études de Trillion3D vivent dans `docs/references/` ; son chemin local est dans `.ue-ref/chemins.md`, non versionné. | Aucun chemin personnel dans le dépôt. |

### Seconde revue de préparation (2026-11-16)

Décisions prises après la relecture complète des specs, des études et du socle. Elles
amendent le brief et les règles aux endroits cités.

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-060** | **Trillion3D est une cible d'export, pas une source de noms.** C'est une plateforme de sortie, comme le serait une console : on prévoit l'export vers elle, rien de plus. Nos noms l'emportent partout (DEC-018) ; la correspondance entre une action de Trillion3D Desktop et son équivalent Trillion3D se fait **à l'export**, dans une table tenue par `export-web.md`. | Remplace DEC-054 et l'esprit de T3D-7 : plus d'alignement de noms dans le moteur. `docs/regles/11-trillion3d.md` (T3D-7 réécrit), `commandes.md`, `export-web.md`. |
| **DEC-061** | **Licences : refus de MPL-2.0 et CDLA-Permissive-2.0.** La liste blanche de `deny.toml` ne change pas : seules les licences permissives franches sont admises. Chaque dépendance qui en tire une est traitée au cas par cas dans le design qui l'introduit. | Effets immédiats : `rs-utcp` (tire `rhai`/`smartstring`, MPL) sort de la stack, le manuel UTCP est généré directement ; `quinn` reste en coupant l'option `platform-verifier` ; `kira` est à trancher en P6b (DEC-064). `Cargo.toml`, `04-stack-imposee.md`, `09-tout-pilotable.md`. |
| **DEC-062** | **Lots d'implémentation en arbres de travail séparés.** Chaque lot a son arbre git et sa branche ; un agent peut committer sur **sa** branche de lot. Jamais sur `main`, jamais de push, jamais de fusion sans demande du mainteneur. | Lève le blocage « clippy/tests partagés » du travail en parallèle. `docs/regles/12-lancer-les-agents.md`, `implementeur.md`, `CLAUDE.md`, `AGENTS.md`. Amendée par DEC-079 : l'agent qui conduit le chantier committe sur `main` et y fusionne les lots relus sans attendre de demande ; l'implémenteur reste sur sa branche. |
| **DEC-063** | **Un premier éditeur après P3, chantier P3b.** Le socle d'interface `t3dd_ui` remonte de P6b à P3b ; P3b livre la vue 3D, l'arbre de scène, l'inspecteur et l'annulation. Chaque chantier suivant arrive avec son panneau. **P8 devient l'éditeur complet et le mode Play.** | Chantier P3b, brief `P3b-premier-editeur.md` : designs `interface-de-jeu.md` (`t3dd_ui`) et `editeur.md` (`t3dd_editor`). P6b garde l'animation, l'audio et les lots de jeu de l'interface. P8 : designs `editeur-complet.md` (`t3dd_editor_tools`) et `mode-play.md`. À partir de P4, chaque design a une section « Dans l'éditeur » ; depuis la création de P3c par DEC-065, c'est P3c, premier chantier après P3b, qui ouvre cette obligation (confirmé par le mainteneur le 2026-11-16, DEC-088). |
| **DEC-064** | **Audio : kira ou mixage maison, tranché en P6b.** kira dépend obligatoirement de `triple_buffer` (MPL, refusée par DEC-061). `audio.md` instruit les deux voies — exception nommée pour cette crate, ou audio écrit sur `cpal` (permissive) — avec leurs coûts, et le mainteneur tranche à la porte. | Amende DEC-023. Question ouverte O-17. `P6b`, `audio.md`, `risques.md`. Remplacée par DEC-185 : le mélangeur est écrit par nous sur `cpal`, O-17 est fermée. |
| **DEC-065** | **Un chantier « image complète » après le premier éditeur, P3c.** Ombres classiques (cascades, projection), ciel et atmosphère, nuages et brouillard, post-traitement (exposition, tonemapping, bloom), transparence : aucune spec ni aucun design ne les couvre. P3c les porte, avec sa propre spec `ombres-ciel-et-image.md`. | Chantier P3c, après P3b, brief `P3c-image-complete.md` : designs `ombres.md` (`t3dd_shadows`), `ciel-et-atmosphere.md` (`t3dd_sky`), `image-finale.md` (`t3dd_final_image`). Jusqu'à P3c, la comparaison avec l'app de référence se fait sans ombres ni ciel des deux côtés (`05-criteres-chiffres.md`). |
| **DEC-066** | **Le format de scène est conçu en P1, avec l'ECS.** Le document que l'éditeur ouvre et enregistre, et que le jeu charge, se conçoit avec l'ECS, la réflexion et les commandes dont il dépend (annulation, rejeu). Le format cuit suit en P4. | Septième design de P1 : `scene.md`, crate `t3dd_scene`, rédigé après `ecs.md`. `P1-coeur.md` ; `assets.md` (format cuit, P4) ; `export-web.md` (conversion vers Trillion3D). |
| **DEC-067** | **Le code livré n'est pas lisible.** Un jeu est livré en exécutable natif, sans interpréteur ni script (déjà le cas, P7) : du code machine, bien plus coûteux à lire qu'un script ou qu'un bytecode interprété. Le build de livraison **retire les symboles** ; l'export web est du WebAssembly. Le moteur reste en dépôt privé (DEC-044). | `application-native.md` (profils de livraison, retrait des symboles), profil release de `Cargo.toml`, `P7`. |
| **DEC-068** | **Lancer de l'app de référence est permis pour comprendre.** Un agent peut ouvrir et exécuter de l'app de référence sur la machine de référence pour en saisir le fonctionnement d'ensemble, quand la lecture du source ne suffit pas. Lecture et exécution seulement : rien n'en sort, aucun nom, aucune structure (règle n°1). | `docs/regles/06-methode-lecture-ue.md`. |

### Troisième revue de préparation (2026-11-16)

Décisions prises par le mainteneur après la relecture indépendante de toute la
préparation. Elles amendent le brief et les règles aux endroits cités.

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-069** | **L'app de référence est le minimum à faire : toujours plus d'images par seconde que lui, pour une image bien plus belle.** L'app de référence reste un point de comparaison, jamais un lien dans le code. L'exemple donné par le mainteneur : « quand lui est à 60 images par seconde, nous devons réussir à être à 120 ». | Deux critères s'ajoutent. **C-10** : sur chaque scène de comparaison, plus d'images par seconde que l'app de référence, en moyenne comme sur le 1 % le plus lent ; le plancher est « strictement plus », la cible est le double. **C-11** : une image plus belle et plus juste que celle de l'app de référence, mesurée face à une image de référence. La vitesse ne se compare qu'à qualité d'image égale ou supérieure : gagner des images par seconde en rendant moins bien n'est pas recevable. `05-criteres-chiffres.md`, gabarits de design, de banc et de rapport, briefs P2, P3, P3c et P10. Confirmé par le mainteneur le 2026-11-16 (questionnaire) : le double est une cible publiée à chaque rapport, pas un seuil qui ferait échouer un chantier. Deux lectures d'agent, confirmées par le mainteneur le 2026-11-16 (second questionnaire, DEC-088) : « plus belle » se mesure par l'écart à une image de référence (le goût, lui, se juge sur les captures côte à côte), et la cible du double se lit sur la moyenne, le 1 % le plus lent étant publié à côté. Calendrier et référence : DEC-074, DEC-075. Question ouverte O-18 pour la mesure de l'image. |
| **DEC-070** | **Toutes les techniques les plus récentes.** La liste du brief est un plancher, pas un plafond. | Chaque design fait l'état de l'art à sa date, sources citées, et retient toute technique plus récente qui gagne en images par seconde ou en qualité d'image sur la machine de référence, mesure à l'appui. Des techniques s'ajoutent à la liste, dont l'exploitation de l'architecture à tuiles des GPU Apple, que le backend Mac de l'app de référence laisse de côté. `03-techniques-de-pointe.md`, gabarit de design, `.claude/agents/architecte.md`. Confirmé par le mainteneur le 2026-11-16 (questionnaire) : tous les designs y sont tenus, pas seulement ceux du rendu. Le choix des six techniques ajoutées et leur niveau sont une proposition d'agent, que chaque design confirme ou écarte par la mesure. |
| **DEC-071** | **On ne copie pas : on s'inspire et on fait mieux — y compris à travers le code de Trillion3D.** Rien de ce que Trillion3D tient de l'app de référence n'entre dans Trillion3D Desktop : ni nom, ni valeur, ni architecture, ni code. | Précise DEC-037 et amende T3D-14 : le code Rust de Trillion3D ne se reprend que pour ce qui est du mainteneur ; une crate dont une partie est reprise de l'app de référence ne s'importe pas telle quelle, la partie reprise se reconçoit. C'est le cas du simplificateur et de la forme de la hiérarchie de clusters de sa crate de géométrie, que l'étude signale comme repris. Précise T3D-5 : des niveaux de rendu, on garde le mécanisme ; l'échelle, les noms et le découpage en groupes, que l'étude dit venir de l'app de référence, ne se reprennent pas. *Précision du 2026-11-16, après relecture de l'étude : l'échelle, les groupes et leurs valeurs sont établis venir de l'app de référence ; l'origine des cinq étiquettes n'a pas pu l'être. Le moteur a de toute façon ses noms (DEC-060).* `11-trillion3d.md`, `trillion3d-geometrie-et-lod.md`, `trillion3d-niveaux-de-rendu.md`, P3, P4, P10. |
| **DEC-072** | **Les maths sont communes, et tout ce qui est commun a une place prévue.** Une seule crate, `t3dd_math`, porte les maths de tout le moteur ; aucune autre crate ne dépend directement d'une bibliothèque de maths. La bibliothèque de maths de Trillion3D est candidate, pour éviter de refaire ce qui existe. | Crate `t3dd_math` ajoutée au socle (couche 0, chantier P1, design `core.md`). `core.md` mesure la bibliothèque de Trillion3D face à `glam` sur la machine de référence et retient chacune là où elle gagne. Constat de lecture du 2026-11-16 : cette bibliothèque est écrite pour donner les mêmes résultats au bit près que ses jumeaux du moteur web ; elle calcule en scalaire, surtout en `f64`, sans voie SIMD en natif, et ne contient aucun `unsafe`. Elle est donc d'abord indiquée là où l'identité des résultats compte (préparation des assets, export web) ; les boucles chaudes du natif se décident sur la mesure. `core.md` dit aussi où vit chaque besoin commun du socle (`P1-coeur.md`, « Le socle commun »). `04-stack-imposee.md`, `07-conventions-rust.md`, `tools/crates.tsv`. |

### Questionnaire du 2026-11-16

Réponses du mainteneur aux questions laissées par la relecture de conformité des
changements des deuxième et troisième revues.

| Id | Décision | Effet |
|----|----------|-------|
| **DEC-073** | **Une origine non établie est un indice permis.** Quand une étude de Trillion3D ne peut pas dire si un nom, une valeur ou une architecture vient de l'app de référence, le moteur natif peut s'en servir comme point de départ, à mesurer avant tout usage. | Confirme la règle 11 (T3D-9) contre les formulations plus strictes de plusieurs études, de la consigne de l'architecte et de R-24, qui sont alignées. Ce qu'une étude **établit** venir de l'app de référence reste jamais repris (DEC-071). Chaque étude range chaque élément dans une de trois classes : établi venir de l'app de référence, origine à établir, du mainteneur. |
| **DEC-074** | **La qualité d'image se mesure en P3c, P6 et P10.** | C-11 commence avec l'image complète. En P3, le rapport publie les captures côte à côte et écrit C-11 « non mesuré ». En P4 et P5, qui ne changent pas l'image, C-10 se lit face au dernier C-11 mesuré. P6 le remesure : les niveaux de détail lointains changent l'image. `05-criteres-chiffres.md`, briefs P2 à P6 et P10, gabarits de banc et de rapport, `.claude/agents/mesures.md`. |
| **DEC-075** | **L'image de référence est le rendu hors temps réel de l'app de référence lui-même.** Le biais joue contre le moteur : si le moteur gagne, c'est incontestable. | Ferme la première moitié de O-18. P2 essaie ce rendu sur la machine de référence ; s'il n'y tourne pas, le mainteneur choisit une autre référence. Le rendu de référence du moteur (T-RND-18) vérifie nos rendus temps réel, il ne juge pas la comparaison. Restent à `image-finale.md` : la mesure d'écart et la mesure de stabilité. |
| **DEC-076** | **Allocateur de test : une bibliothèque d'abord.** Compter les allocations par frame (C-2) demande un trait que Rust marque `unsafe`. Le design cherche une bibliothèque éprouvée ; s'il n'en trouve pas de convenable, il demande une crate-frontière dédiée, que le mainteneur inscrit lui-même. | Élargit la définition d'une crate-frontière à ce seul cas (`07-conventions-rust.md`). `P1-coeur.md`, `core.md`. |
| **DEC-077** | **L'export web lance le compilateur d'assets de Trillion3D comme un programme séparé.** Rien de ce compilateur n'est lié ni copié dans ce dépôt. | Le compilateur contient un simplificateur de maillages que l'étude dit repris de l'app de référence : il reste chez Trillion3D. T3D-14, `P8b-export-web.md`, `P4-assets.md`, `export-web.md`. Sans effet sur DEC-072 : la bibliothèque de maths de Trillion3D, qui est du mainteneur et où la lecture n'a rien trouvé de l'app de référence, reste candidate. |

