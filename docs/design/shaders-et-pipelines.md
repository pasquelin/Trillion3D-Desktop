# Design — Shaders et pipelines : préparés au chargement, jamais attendus (`shader`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Date** | 2026-12-11 (reprise après la conformité du même jour : G1 à G4, M1 à M13, F1 à F16) |
| **Specs d'entrée** | `docs/specs/shaders-et-pipelines.md` (relue en entier le 2026-12-11, §17 compris) ; pour ce qu'elles demandent à ce système : `docs/specs/rhi.md`, `docs/specs/render-graph.md`, `docs/specs/presentation-et-latence.md` |
| **Études d'entrée** | `docs/references/etude-gpu-shaders.md` (§2.7, R7, B-GPU-7, B-GPU-8) ; `etude-editeur.md` (T-EDI-11) ; `etude-export-web.md` (T-WEB-10, T-WEB-12, T-WEB-13, T-NON-65) ; `etude-effets-visuels.md` (lancement indirect, noyaux communs) ; `etude-usages-hors-jeu.md` (configurateurs, film, production virtuelle) ; `trillion3d-export-web.md` |
| **Crates concernées** | `t3dd_shader` (couche 2 ; module `shader`, dans le jeu) ; `t3dd_shader_build` (**neuve**, couche 5 comme les autres outils de préparation ; module `shader_build`, hôtes « outil » et « éditeur », jamais dans un jeu livré) ; par demande à leurs designs : `t3dd_gpu` (les types de la forme d'un pipeline), `t3dd_render_graph`, `t3dd_tasks`, la façade |
| **Designs dont celui-ci dépend** | `gpu.md` (VALIDÉ : §3.7, §3.14, §3.15, §13.6), `render-graph.md` (VALIDÉ, DEC-314 : demande S1, §12), `presentation.md` (VALIDÉ : §3.11, §3.13, §13.6), `ordonnanceur.md` (VALIDÉ : §3.6, §3.12, §3.13), `frame.md`, `core.md`, `reglages.md`, `commandes.md` |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Un shader est un petit programme que la carte graphique exécute pour chaque
sommet ou chaque pixel. Avant de s'en servir, le pilote de la carte doit le « cuire » avec l'état
du dessin (formats d'image, mélange, profondeur) en un **pipeline**. Cette cuisson prend de
quelques millisecondes à plus de cent : si elle arrive pendant le jeu, l'image saute. C'est la
saccade de compilation, le défaut D6.

**Ce qu'Unreal fait, et ce que nous faisons mieux.**

1. Unreal **devine** les pipelines utiles en reconstruisant « à blanc », passe par passe, l'état de
   chaque dessin ; un seul champ qui diffère et la préparation ne sert à rien, sans erreur. Ici,
   **un pipeline n'existe que par une recette déclarée une fois** : la même recette sert à le
   préparer et à dessiner. Un écart de cibles entre une passe et son pipeline est **refusé et
   nommé** à la compilation du graphe de rendu.
2. Quand un pipeline manque malgré tout, Unreal **fait attendre la carte** ou retarde l'apparition de
   l'objet. Ici, **rien n'attend jamais** : chaque recette a une **variante à branchements** (un
   « ubershader »), préparée au chargement, qui dessine **la même image**, plus lentement (de
   l'ordre de quatre fois et demie sur l'exemple d'Apple), le temps du cas imprévu ; le cas est noté
   et préparé au chargement suivant. Unreal n'a ce repli que pour trois familles de passes.
3. **Aucun pipeline n'est créé à la demande après le chargement** dans un jeu à inventaire complet
   (C-3, compteur à l'appui, banc bloquant). Les variantes que les niveaux de rendu et les réglages
   du jeu peuvent atteindre sont préparées dès le chargement ; ce qui manquerait encore se prépare
   en fond, l'ancien rendu restant affiché.
4. **Moins de programmes et moins de pipelines** : chaque dimension de variation dit si elle crée
   un programme, une constante fixée à la création du pipeline ou un branchement ; un budget fait
   échouer la préparation du jeu s'il est dépassé ; les sommets sont lus par le shader.
5. **Les caches des trois systèmes sont alimentés à la préparation du jeu**, jamais par une
   session de jeu humaine ; rien n'est évincé par une minuterie.

**Le compilateur des shaders ne tourne jamais dans le jeu.** Slang et, au choix d'un projet, Rust
sont compilés à la préparation, par des programmes lancés à part et jamais attendus par un fil du
moteur : aucun `unsafe`, et un compilateur qui plante n'emporte ni le jeu ni l'éditeur.

**Ce qui revient au mainteneur** (§13.4) : huit choix, chacun avec ma recommandation. Le plus
important : **ce que compte C-3 dans un monde ouvert** (recommandé : zéro création « à la
demande » ; les créations faites d'avance par le chargement progressif et les reconfigurations
publiées à part ; la définition de C-3 s'amende en ce sens).

**Les lots** (§14) : huit lots. `shader-L1` (le module du jeu) et `shader-build-L1` (la chaîne Slang
vers les trois API) donnent ce que `graphe-L1` et le premier lot de `renderer.md` demandent ; ils
attendent `gpu-L6`, qui livre les types de la forme d'un pipeline.

## 1. Objectifs et non-objectifs

**Objectifs dans P2.**

- Une **chaîne de compilation** hors du jeu : Slang vers SPIR-V, DXIL (par DXC, appelé par
  `slangc`) et Metal ; Rust (option d'un projet, outil isolé) vers SPIR-V puis les deux autres ; une
  **forme commune** en sortie des deux langages, d'où tout le reste est commun (brief de P2).
- Des **recettes** déclarées une fois, avec leurs **axes de variation** et la **sorte** de chacun
  (programme, constante, branchement), un **budget** vérifié à la préparation (EX-3, EX-19, EX-20).
- Un **inventaire** de tous les pipelines d'un jeu, énumérable avant l'exécution et compté par
  plateforme (EX-2, Q-1), qui comprend toutes les variantes que le contenu, les niveaux de rendu et
  les réglages peuvent atteindre, complété en développement par les cas imprévus captés.
- La **préparation au chargement** de tout pipeline requis (S1 de `render-graph.md`, C-3, EX-1),
  ordonnée par la première utilisation, sur toute la machine pendant un écran de chargement.
- Une **chaîne de repli** sans attente : variante spécialisée, variante à branchements de la même
  recette, matière neutre du moteur, passe sautée avec son groupe (EX-21, Q-2).
- Des **paquets** de shaders scellés (`gpu.md` §3.14), lus sans désérialisation lourde (EX-7, D13).
- La **réflexion** calculée à la préparation et remise à `gpu` avec le pipeline (S1, EX-14 de
  `render-graph.md`) ; **toute structure partagée** entre shader et Rust générée d'une seule source,
  son empreinte vérifiée au chargement (EX-8, EX-12, EX-18).
- Les **exports vers les caches des systèmes** à la préparation (EX-15, Q-6, T-GPU-5, T-GPU-13) ;
  les **pipelines en morceaux** là où le système les porte (T-GPU-13).
- Le **rechargement à chaud** en développement, par pipelines et, sous Vulkan, par objets de
  shader (EX-9, T-EDI-11, T-GPU-13, D10).
- Tout pilotable (`shader.*`, `shader_build.*`), tout réglable, deux modules.

**Non-objectifs.**

| Ce qui n'est pas ici | Où |
|----------------------|----|
| Les types de la forme d'un pipeline (`PipelineDesc`, `PipelineKind`, `FixedState`, `TargetShape`, `PipelineReads`, `ConstantValue`, `PieceUse`), l'objet natif, ses états, le compteur C-3, le cache du pilote, le sceau | `gpu.md` (VALIDÉ), livrés par `gpu-L6` (demande G-S3) ; ce design les **remplit** |
| Le contenu des passes et leurs shaders | `renderer.md` (P3) et les designs de rendu ; ils déclarent leurs recettes ici |
| Le graphe de matière et sa traduction en source | le design des matières (P3), la préparation des assets (P4) ; Q-8 est cadrée au §2 |
| La passe finale de sortie (tonalité, gamut) | contrat : `presentation.md` §3.13 ; contenu : `image-finale.md` (P3c) ; compilation et variantes : ici |
| Les pipelines de rayons et les graphes de travail | la forme de leurs paquets est prévue ; leur préparation s'écrit avec P3c et P10 |
| La surveillance générale des fichiers | P4 (`io-et-streaming.md`) ; en P2, le service de compilation relève ses seules sources (§3.12) |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Zéro création à la demande après le chargement** dans un jeu à inventaire complet, et **aucun dessin qui attend** dans tous les cas : un cas imprévu dessine par la variante à branchements, la même image (Unreal : traduction de la liste retardée, ou objet retardé ; repli « uniforme » limité à trois familles) | SHD-F2, SHD-F3, SHD-F4, SHD-F21, CL-1, CL-2 | C-3, `bench/pipelines-chargement` ; `bench/pipelines-imprevus` : 100 cas imprévus injectés, aucune image au-delà de la période + 0,5 ms qui leur soit due, image égale à la variante spécialisée (tolérance `shader.check.branching_tolerance`) |
| **Une seule source** pour préparer et pour dessiner : aucun « collecteur » ; un écart de cibles entre une passe et son pipeline est **refusé et nommé** à la compilation du graphe (Unreal : préparation inutile en silence, à un champ près) | SHD-F16, CL-11, CL-12, EX-13 | essais `target_mismatch_is_refused_at_graph_compile` (`render_graph`), `prepared_key_is_the_drawn_key` |
| **Moins de pipelines par scène** : pas de disposition des sommets, états dynamiques hors de la clé là où l'API les porte, axes « constante » au lieu de « programme » quand la mesure le permet ; nombre publié par scène et par API | SHD-F1, §17.3 (de 10 à 16 demandes par matière × famille de géométrie) | `bench/pipelines-chargement` sur les scènes `cmp-*` (P3) ; seuil proposé : au plus la moitié du compte d'Unreal lu par sa statistique, scène par scène (lancé par le mainteneur, DEC-068) |
| **Caches alimentés à la préparation**, distribuables : archive de Metal par famille de carte (Unreal : moissonnée à la main, pour un seul GPU) ; une mise à jour du pilote recompile **au chargement suivant** ; aucune éviction par minuterie | SHD-F7, SHD-F8, SHD-F9, SHD-F14, CL-8, CL-10, CL-15 | `bench/pipelines-chargement` à froid, avec cache, avec archive ; essais `driver_change_recompiles_at_next_load_only`, `unload_releases_by_use_not_by_timer` |
| **Rechargement à chaud** sans relancer, l'ancien pipeline affiché jusqu'au nouveau, l'erreur rattachée à sa ligne, l'éditeur fluide pendant ce temps (Unreal : matière par défaut affichée, cascades de compilations) | SHD-F5, CL-9, EX-9 | `bench/shader-rechargement` : de l'enregistrement au pipeline prêt (proposé : médiane ≤ 250 ms pour un shader de matière simple) ; temps d'image de l'éditeur pendant 20 compilations (p99 ≤ sa période) |

**C-10 et C-11.** **C-10** : aucun dessin ne reste sur la variante à branchements au-delà d'un
point de préparation ; le dessin pose un pipeline par son identifiant, sans recherche par empreinte
(Unreal : une recherche par changement de pipeline, §4.6 de la spec) ; des axes « constante »
laissent le pilote replier le code mort. **C-11** : aucun objet retardé, aucun dessin sauté, aucune
matière de remplacement visible à la première image d'une scène ; la variante à branchements calcule
la même image, vérifiée par essai. **Quand le repli coûte trop** : sur l'exemple d'Apple, la passe
de matières passe de 12,5 ms spécialisée à 58 ms en « ubershader », soit environ **× 4,6**
([WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/)). Une image qui emploie un
repli peut donc dépasser sa période : elle n'attend toujours rien, mais C-6 peut être manqué le
temps du cas. Elle est comptée (`shader.fallback_used`, avec le temps de la passe), les bancs de C-6
et de C-10 exigent `shader.unforeseen = 0` (un passage qui en a est déclaré invalide et refait après
correction de l'inventaire), et l'éditeur montre le cas pour que l'auteur le déclare.

## 2. Exigences reprises des specs

### `shaders-et-pipelines.md` : les vingt et une exigences

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| EX-1 aucun dessin n'attend une compilation | spec §14 | §3.8, §3.9 ; `gpu.md` refuse d'enregistrer un pipeline non prêt |
| EX-2 ensemble énumérable avant l'exécution, compté par plateforme | spec §14 | §3.6 ; `shader_build.variants.list`, `shader.inventory.get` |
| EX-3 nombre borné, coût annoncé d'une dimension neuve | spec §14 | §3.5 |
| EX-4 chaîne déterministe, clé = empreinte de l'entrée | spec §14 | §3.11 ; essai `same_sources_same_package_bytes` |
| EX-5 cache disque partageable, indépendant de l'ordre | spec §14 | §3.11 |
| EX-6 création hors du fil de rendu, politique explicite d'un pipeline non prêt | spec §14 | §3.8, §3.9 |
| EX-7 chargement sans désérialisation lourde ni allocation sur le chemin chaud | spec §14 | §3.10, §6 |
| EX-8 liaison validée au chargement | spec §14 | §3.7 (`shader.layout_mismatch`) |
| EX-9 itération à chaud, temps mesurés | spec §14 | §3.12 ; `bench/shader-rechargement` |
| EX-10 statistiques de saccade exploitables en test | spec §14 | §3.13 |
| EX-11 chaîne unique, forme intermédiaire commune | spec §14 | §3.2, §3.3 |
| EX-12 disposition identique moteur et shader | spec §14 | §3.7 ; `push_layout_identical_on_all_targets`, `shared_struct_layout_checked_at_load` |
| EX-13 une seule source pour préparer et dessiner | spec §14 | §3.5, §3.9 |
| EX-14 création Metal hors de tout fil critique, durée mesurée | spec §14 | §3.8 (compilateur de Metal 4 asynchrone) ; durée dans `shader.pipeline.list` |
| EX-15 cache alimentable hors ligne, invalidation signalée | spec §14 | §3.10 ; `shader.cache_invalidated` |
| EX-16 une chaîne par plateforme, table des capacités | spec §14 | §3.3 (une seule chaîne de Metal reste après B-GPU-8) |
| EX-17 compilation sur l'appareil = développement seulement | spec §14 | §3.12 |
| EX-18 disposition générée d'une source, empreinte comparée | spec §14 | §3.7 |
| EX-19 budget par shader et par matière, dépassement = échec | spec §14 | §3.5 |
| EX-20 chaque axe dit sa sorte, coût mesuré par plateforme | spec §14 | §3.5 ; `shader.axis.measure`, `bench/shader-variantes` |
| EX-21 repli sans compilation neuve, pour tout dessin | spec §14, §17.2 | §3.9 |

### Les douze questions

| Question | Source | Réponse |
|----------|--------|---------|
| Q-1 ensemble connu comment | spec §14 | énumération statique (recettes × variantes que le contenu, les niveaux et les réglages atteignent) **et** capture des cas imprévus en développement (§3.6) |
| Q-2 pipeline imprévu | spec §14 | jamais d'attente : variante à branchements, compté une fois par cas, capté, préparé au point de préparation suivant (§3.9) |
| Q-3 spécialisation tardive jusqu'où | spec §14, §17.1 | axe « constante » par défaut quand il ne change pas l'interface, sous réserve de la mesure par plateforme (`bench/shader-variantes`) |
| Q-4 durée de démarrage acceptable | spec §14 | avec cache ou archive : proposé ≤ 1 s pour 2 000 pipelines sur la machine de mesure ; à froid : mesuré et publié, **à un worker et à tous**, avec progression ; la largeur dépend de l'API (§3.8) et de l'amendement demandé à `ordonnanceur.md` |
| Q-5 mise à jour du pilote | spec §14 | `DriverIdentity` change, recompilation au chargement suivant, jamais en jeu ; les archives gardent la forme intermédiaire, qu'Apple recompile quand le système invalide les binaires ([Metal binary archives](https://developer.apple.com/documentation/metal/metal-binary-archives)) |
| Q-6 archive de Metal | spec §14 | produite à la préparation à partir de l'inventaire, binaires pour les familles de la cible de déploiement plus la forme intermédiaire ; scellée ; lue en premier (§3.10) |
| Q-7 forme intermédiaire et outils | spec §14 | SPIR-V, DXIL, bibliothèque Metal, plus notre réflexion ; outils lancés à part (§10) |
| Q-8 graphe de matière | spec §14 | une matière est une recette : paramètres en « branchement », interrupteurs statiques en « constante », structure en « programme » ; budget appliqué (§3.5) |
| Q-9 un seul mode bindless | spec §14 | oui (`gpu.md` §3.7) ; liaison bornée à l'export web |
| Q-10 pipelines résidents, éviction | spec §14 | ceux du contenu chargé ; rendus quand plus aucun contenu ne les demande ; aucune minuterie d'inactivité (§3.8) |
| Q-11 repli pour tous les dessins | spec §14, §17.2 | oui ; le bindless retire la contrainte « toutes les ressources liées » |
| Q-12 constantes de spécialisation | spec §14, §17.1 | oui sous Vulkan et Metal ; sous Direct3D 12, développé à la préparation pour les seules valeurs inscrites (§3.5) |

### Ce que les autres designs demandent à celui-ci

| Demande | Source | Réponse |
|---------|--------|---------|
| **S1** : préparer au chargement les pipelines de chaque forme ; donner la réflexion ; variantes de la passe de copie de `present` | `render-graph.md` §13.6 | §3.8 (tout pipeline passe par `shader`, toute demande faite pendant un chargement entre dans la porte) ; §3.7 (`PipelineReads` remis à `gpu`) ; §3.14 ; la forme de S1 est écrite par l'amendement demandé à `render-graph.md` (§13.6) |
| artefacts par API et réflexion à `create_pipeline`, compilés contre `gpu.push_data_bytes` | `gpu.md` §13.6 | §3.4, §3.7 |
| politique d'un pipeline non prêt, inventaire, cache, préchauffage, commandes du domaine `shader`, morceaux | `gpu.md` §13.6 | §3.6, §3.8, §3.9, §3.10, §3.15, §9 |
| noyaux de `t3dd_gpu_kernels` | `gpu.md` §3.15 | §3.14 |
| artefacts scellés, table des empreintes et capacités exigées, signature hors du jeu | `gpu.md` §3.14 | §3.10, §3.11 |
| variantes de la passe finale et noyau du verrou, au chargement | `presentation.md` §13.6, `P2-lots.md` | §3.14 |
| pipelines de l'interface | `interface-de-jeu.md` §13.6 point 15 | §3.14 |
| noyau de durée réglée, marque `development` | `mires.md` | §3.14 |

## 3. Architecture

### 3.1 Vue d'ensemble

```
   PRÉPARATION DU JEU (outil, éditeur)                         JEU (et éditeur)
   ─────────────────────────────────                           ──────────────────
   sources .slang ─┐                                            paquet scellé (fichier)
   manifestes ─────┤ t3dd_shader_build                              │ lu hors image, vérifié une fois
   (crates Rust ───┘  outil isolé, chaîne de nuit)                  ▼
        │            processus lancés, jamais attendus          t3dd_shader (module `shader`)
        │            → artefacts par API, réflexion, budgets       recettes, inventaire, porte
        │            → cache des travaux, paquet signé, archives   chaîne de repli, table des variantes
        └─ structures Rust générées (versionnées, vérifiées)     │ remplit PipelineDesc (types de gpu)
                                                                ▼
                                                             t3dd_gpu : create_pipeline, sceau,
                                                             cache du pilote, compteur C-3
```

- **`t3dd_shader`** (module `shader`, hôtes `game` et `editor`) : lit les paquets, tient recettes,
  inventaire et tables de variantes, décide quoi préparer et quand, résout le pipeline d'un dessin
  et son repli, compte. Il ne compile rien ; il **remplit** les types de `gpu` et lui donne des
  artefacts compilés et scellés.
- **`t3dd_shader_build`** (module `shader_build`, hôtes `tool` et `editor`, jamais `game` ni
  `server`) : la chaîne de compilation, les structures générées, budgets, cache des travaux,
  paquets et signature, exports vers les caches des systèmes, service du rechargement à chaud. Il
  dépend de `t3dd_shader` pour la forme du paquet (une seule écriture des types du format).

**Module au choix ou socle (DEC-101).** `shader` est un module, **actif par défaut** (table de
`core.md` §3.2, ligne « shaders ») ; il requiert `gpu`. Un projet qui ne le prend pas n'a aucun
pipeline ; seuls les chemins sans shader de `gpu` et de `present` (copie) restent ; une scène qui
nomme une matière est refusée avec `module_not_chosen`. Pris et sans demande, il ne coûte rien :
**aucun système par image**, du travail aux seuls points de service où une demande, un paquet ou
une fin de création arrive (`idle_shader_module_does_nothing_per_image`). `shader_build` n'est
jamais dans un jeu livré (demandes à `core.md` §3.2 et à `workspace.md`, §13.6).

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

**Rust, dans un outil isolé (modèle de DEC-212).** `rust-gpu` exige une chaîne de nuit épinglée
(0.10.0-alpha.1 d'avril 2026, `nightly-2026-04-11` :
[README de spirv-builder](https://docs.rs/crate/spirv-builder/0.10.0-alpha.1/source/README.md)).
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
| Artefact du moteur | DXIL, modèle 6.6 au moins | SPIR-V 1.6 (Vulkan 1.3) | bibliothèque Metal | format du kit, par l'interface de backend de `gpu.md` §3.23 | WGSL hors ligne (T-WEB-13) | — | Metal mesuré ici ; autres conçus, validés en CI |
| Chaîne de Metal | — | — | **à trancher par B-GPU-8** parmi quatre : (1) Slang → `metallib` ou `metallib_4_0` directement par `slangc` ([cibles de slangc](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md)) ; (2) Slang → MSL → `metal` ; (3) Slang → SPIR-V → `spirv-cross` → MSL → `metal` ; (4) Slang → DXIL → convertisseur d'Apple ; une seule reste | — | — | aucune : les perdantes sont retirées | à mesurer ici (banc préparatoire) |
| Axe « constante » | développé à la préparation pour les valeurs inscrites | constantes de spécialisation | constantes de fonction | selon le kit | constantes de pipeline de WGSL | axe « programme » | Metal mesuré ici ; conçu ailleurs |
| Variante à branchements | oui | oui | oui | oui | oui | — | mesuré ici |
| Pipelines en morceaux | programmes partiels, palier `D3D12_PARTIAL_GRAPHICS_PROGRAMS_TIER_1_0` (Agility 1.620, [annonce du 2026-10-28](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/)) | `VK_EXT_graphics_pipeline_library`, liaison rapide si `graphicsPipelineLibraryFastLinking` | Metal 4 : pipeline non spécialisé puis spécialisé, correspondance des sorties des attachements | selon le kit | non | pipelines entiers | conçu ; Metal 4 mesuré ici (B-GPU-7) |
| Archive préparée hors du jeu | base d'états (SODB) envoyée au magasin | aucune forme neutre ; cache du pilote relu par `gpu` | archive binaire : forme intermédiaire plus binaires par famille (`metal-tt`) | selon le kit | — | compilation au chargement | Metal mesuré ici ; SODB conçu, bloqué sans magasin |
| Largeur de la préparation | un appel par pipeline, non coupable | un appel par pipeline, non coupable | le compilateur de Metal 4 répartit lui-même sur ses fils | selon le kit | — | — | §3.8 |
| Rechargement à chaud | pipelines entiers | objets de shader (`VK_EXT_shader_object`) si lus, sinon pipelines entiers | pipelines entiers | — | — | pipelines entiers | Metal mesuré ici |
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
est un défaut de déclaration, compté et nommé.

### 3.7 Structures partagées, réflexion (EX-8, EX-12, EX-18, S1)

**Une source pour toute structure partagée** entre shader et Rust : données poussées, mais aussi
**tampons lus par indice** (paramètres de matière, objets de la scène GPU, arguments de noyaux).
Chacune est écrite en Slang ; la préparation génère la structure Rust (`#[repr(C)]`, remplissage
explicite, `bytemuck::Pod`) et sa constante `LAYOUT_HASH` (BLAKE3 des champs, types, décalages). Les
fichiers générés sont versionnés dans la crate propriétaire (`src/shaders/generated.rs`), **sans
script de build** (DEC-094) ; `shader_build.check` (étape `shaders` de `tools/check.sh`) échoue s'ils
ne correspondent plus aux sources. Chaque interface porte l'empreinte de chaque structure qu'elle
lit ; `ShaderSystem::declare` les compare à celles compilées dans le jeu : un écart est refusé **au
chargement** (`shader.layout_mismatch`, avec le nom de la structure), jamais au dessin.

**Règle de disposition** : alignement **scalaire** sur les trois API, sans règle de 16 octets par
élément de tableau (Unreal l'impose, §17.7 de la spec). L'essai `push_layout_identical_on_all_targets`
lit les trois réflexions et compare ; repli écrit au §13.2.

**La réflexion remise au graphe de rendu.** `PipelineReads` est rempli par `shader` et gardé par
`gpu` avec le pipeline (G-S2) : `render_graph`, qui ne requiert que `gpu`, la lit sans dépendre de
`shader`. La correspondance jeton ↔ champ est au graphe : les structures générées ont un écrivain
typé par champ d'indice, que le graphe relie au jeton résolu dans ses builds de validation, hors du
chemin chaud.

### 3.8 Préparer : la porte de chargement, la largeur, les créations d'avance (C-3, S1, EX-1, EX-6, Q-4, Q-10)

**Tout pipeline passe par `shader`.** Un propriétaire de passes obtient ses `PipelineId` par
`ShaderSystem::request(recette, valeurs, besoin, propriétaire)`. `shader` remplit la description,
crée par `gpu.create_pipeline` (état `Pending`) avec une **cause**, ou rend le pipeline existant.

| Besoin | Quand | Cause donnée à `gpu` (G-S4) | Effet |
|--------|-------|-----------------------------|-------|
| `ForLoad` | pendant un chargement | `load` | entre dans la porte : le chargement ne finit pas avant `Ready` ou `Failed` |
| `Ahead` | chargement progressif d'un asset prévu (P4, P6), pendant le jeu | `ahead` | hors de la porte, sous budget (ci-dessous) ; l'asset n'est prêt à dessiner qu'avec ses pipelines |
| `Reconfigure` | un réglage changé demande malgré tout des pipelines neufs | `reconfigure` | en fond, sous le même budget ; l'ancien rendu reste jusqu'à ce qu'ils soient prêts, puis bascule au point de service |
| `OnDemand` | un dessin découvre une combinaison après le chargement | `on_demand` | **aucune création par défaut** (§3.9) |

**C-3 compte `on_demand` = 0** (décision de la conformité, question 1 du §13.4 pour son extension au
monde ouvert). Les créations `ahead`, `reconfigure` et `reload` sont publiées à part. Que C-3 lise
`on_demand` amende sa définition dans `docs/regles/05-criteres-chiffres.md` (aujourd'hui : « le
compteur ne bouge pas après la fin du chargement ») ; l'amendement est demandé au §13.6. L'essai de
`render-graph.md` §12 (`recompiling_the_graph_compiles_no_pipeline`) reste plus strict : aucune
création d'aucune cause pendant ses cent recompilations, ce qui est compatible.

**S1 tenu par construction** : chaque `PipelineId` qu'une forme du graphe déclare a été obtenu de
`shader` ; demandé pendant le chargement, il est dans la porte. **La façade attend la porte** avant
`GpuDevice::mark_loading_done` (demande à `core.md`).

**La largeur, API par API (G3).**

| API | Ce que fait une création | Largeur |
|-----|--------------------------|---------|
| Metal 4 | `MTL4Compiler` asynchrone, sur une file de qualité de service choisie ; « multithread par défaut, s'adapte au matériel » ([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)) | le compilateur répartit lui-même ; `gpu` n'y tient aucun worker |
| Metal 3 | création synchrone, bloquante | une tâche bloquante par création |
| Vulkan | un appel de création par pipeline, sur le fil appelant, **non coupable** | une tâche bloquante par création |
| Direct3D 12 | un appel de création par pipeline, **non coupable** | une tâche bloquante par création |

Un appel non coupable n'est pas un « travail en pas » au sens d'`ordonnanceur.md` §3.13 : il n'est
admis aujourd'hui que sur la famille de service. Sur un PC de seize cœurs d'un seul niveau, elle n'a
qu'un worker : la porte préparerait sur un seul fil. **Demande d'amendement à `ordonnanceur.md`**
(§13.6) : un travail non coupable déclaré « préparation » est admis sur les **workers de frame quand
aucune piste ne joue** (écran de chargement, porte de reconfiguration d'un éditeur arrêté), **et
seulement là** ; dès qu'une piste joue, il retourne à la famille de service. Le temps de la porte
est publié **à un worker et à tous** (`bench/pipelines-chargement`) : il dit ce que vaut l'amendement
et ce que vit une petite machine.

**Les créations d'avance pendant le jeu (M1 b).** `Ahead` et `Reconfigure` ont un **plafond** de
créations en cours (`shader.ahead.max_in_flight`, défaut 1 pendant le jeu) et un **budget** de
créations lancées par seconde (`shader.ahead.max_per_second`, à mesurer), parce qu'une création
non coupable sous Vulkan ou Direct3D 12 occupe un worker de service. Leur effet sur la régularité est
mesuré : scénario « chargement progressif » de `bench/pipelines-chargement`, C-6 publié avec et sans
créations d'avance.

**L'ordre** (`shader.prepare.order`) : par défaut ce que la première image dessine d'abord
(statistique de l'inventaire), puis par fréquence ; programmes du moteur en tête. **Escalade de
priorité** : `shader` ne remet à `gpu` qu'un nombre borné de créations à la fois
(`shader.prepare.in_flight`) et garde le reste dans sa propre file ; une demande `Ahead` dont l'asset
devient nécessaire plus tôt (le chargement progressif le dit) passe en tête de cette file. Un
chargement qui dépasse `shader.prepare.warn_after_ms` le dit, avec les pipelines restants ; il ne
coupe jamais.

**Pipelines résidents (Q-10, SHD-F9, CL-8).** Chaque pipeline a un compte de propriétaires. À zéro,
il est rendu après `shader.release.after_unload_ms` ; aucune minuterie d'inactivité ; `shader.trim`
rend tout de suite ce que plus rien ne demande.

### 3.9 Jamais d'attente : la chaîne de repli (EX-21, Q-2, Q-11, SHD-F2, SHD-F4, SHD-F21)

Au dessin, le propriétaire pose un `PipelineId` qu'il tient. S'il découvre une combinaison qu'il n'a
pas demandée, il lit la **table des variantes** (`VariantTable::get`, tableau trié publié au point de
service, sans allocation ni verrou) :

1. **la variante spécialisée**, si elle est prête ;
2. sinon **la variante à branchements** de la recette : **même image**, plus lente ; le cas est
   déposé dans une file bornée ;
3. sinon la **matière neutre** du moteur pour cette famille et cette passe, comptée ;
4. sinon la passe est **sautée avec son groupe** (`gpu.pipeline_not_ready`), comptée.

**Un cas déjà vu est compté une fois (M1 c).** Au point de service, `shader` range chaque cas dans un
ensemble de cas connus (capacité réservée, `shader.unforeseen.distinct_slots`) : `shader.unforeseen`
compte les cas **distincts**, inscrits une seule fois dans la capture ; les dépôts répétés d'un même
cas ne font que monter son compte d'usages en repli. La file de dépôt pleine perd un dépôt, compté
(`shader.unforeseen.dropped`), jamais une attente.

**Pour que le repli tienne avec le graphe de rendu** : chaque passe déclare, pour chaque recette
qu'elle pose, la variante spécialisée, **la variante à branchements et la matière neutre**
(`PassDecl::pipeline`) ; sinon `set_pipeline` du repli serait refusé (`undeclared_pipeline`). C'est
une règle demandée à `render-graph.md` (§13.6).

**Après le chargement, rien n'est créé à la demande par défaut** (`shader.after_load.policy = never`) :
le cas imprévu est préparé au point de préparation suivant. Autres valeurs, jamais le défaut d'un jeu
temps réel : `fast_link` (lier à partir de morceaux déjà compilés, §3.15), `background` (compiler la
spécialisée en fond, comme Godot 4.4 :
[documentation](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html)),
et `wait_offline`, réservée à une sortie dont l'horloge est hors temps réel (§3.17).

**Un écart de cibles n'est pas un cas imprévu** : si la forme des cibles d'une passe diffère de la
`TargetShape` d'un pipeline qu'elle déclare, la compilation du graphe **refuse en le nommant**, avec
un code du domaine `render_graph` (`render_graph.target_mismatch`), sauf cibles flexibles sous Metal 4
(demande à `render-graph.md`).

**L'image égale** : `branching_matches_specialized_image` rend chaque recette du moteur sous ses deux
formes et compare, à la tolérance `shader.check.branching_tolerance` ; une recette qui diffère est
refusée à la préparation. Cet essai exige une carte : en CI sans carte, il est **rapporté « non
exécuté : sans carte »**, jamais compté comme passé (§12).

### 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13)

**Un paquet par API** :

| Partie | Contenu |
|--------|---------|
| en-tête | version du format, API, identité du compilateur ; **aucun horodatage** : l'identité du paquet est l'empreinte de son contenu (deux constructions des mêmes sources donnent les mêmes octets) |
| table signée | par artefact : empreinte BLAKE3, capacités exigées ; signée Ed25519 (`gpu.md` §3.14) |
| artefacts | octets par point d'entrée |
| interfaces | `ShaderInterface` : structures et empreintes, réflexion |
| recettes | axes, sortes, état fixe, forme des cibles, variante à branchements |
| inventaire | §3.6, avec ses statistiques |
| archives | archive de Metal (scellée) ; sous Windows, la référence de la base d'états livrée par le magasin |

Le paquet est un fichier `rkyv` **lu d'un trait dans un tampon aligné** (tâche bloquante de service,
hors image), **vérifié une fois** (`rkyv` avec contrôle d'octets, puis `gpu.verify_package`), puis lu
en place. La projection en mémoire est écartée : elle est `unsafe` (`memmap2::Mmap::map`) et le gain
est nul pour un fichier lu une fois. Pas de compression en P2 (P4).

**Le poids du paquet, et la vie de ses octets.** Ordre de grandeur, à mesurer : le paquet du moteur
en P2 compte quelques dizaines de programmes, de l'ordre de 1 à 5 Mio par API ; un jeu de 2 000
programmes, de l'ordre de 20 à 60 Mio (SPIR-V et bibliothèques Metal de quelques dizaines de Kio
chacune). Les tables (recettes, interfaces, inventaire) restent en mémoire tant que le module vit ;
les **octets des artefacts** suivent `shader.package.keep_bytes` : `keep` (défaut : une
reconfiguration ou un `Ahead` recrée sans relire le disque) ou `release_after_load` (rendus une fois
la porte passée ; une création plus tardive relit le fichier, hors image). Le poids réel et la
mémoire tenue sont publiés par `bench/pipelines-chargement` ; le défaut se revoit sur cette mesure.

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
([spécification](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html),
[article du 2026-09-15](https://developer.microsoft.com/en-us/games/articles/2026/09/prepare-your-game-for-advanced-shader-delivery-asd/)).
`shader_build.archive.generate` l'écrit par l'outil de Microsoft lancé à part, sous Windows.
Disponibilité : l'article la dit à la fois « seulement pour l'application Xbox sur PC » et
« pleinement disponible » : conflit non résolu, chemin conçu et bloqué sans magasin.

**Vulkan** n'a pas de forme préparée neutre de la carte ; le cache du pilote et les binaires KHR sont
à `gpu.md` §3.14.

**Invalidation (EX-15, Q-5, CL-10, CL-14).** `DriverIdentity` change : `shader.cache_invalidated`,
recompilation au chargement suivant. Aucune purge en bloc.

**Le cache du pilote se vide par commande** (`shader.pipeline_cache.clear`), par une fonction de
`gpu` qui seule y touche (G-S5) ; **l'archive moissonnée en développement** par le sérialiseur de
Metal 4 s'exporte par `shader.archive.export`, par une fonction de `gpu` (G-S6) : la frontière est
seule à écrire ces fichiers (`gpu.md` §3.14).

### 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14)

**Des processus lancés, jamais attendus par un worker (M1 a).** `t3dd_shader_build` lance `slangc`
(et `cargo gpu`, `spirv-cross`, `spirv-val`, `metal`, `metal-tt`) par `std::process`, **sans
attendre** : le lancement se fait dans une tâche de service courte qui rend la main aussitôt ; la
sortie et les diagnostics sont écrits dans des **fichiers** (pas de tube qui pourrait se remplir) ;
la fin de chaque processus est **relevée aux points de service** (`Child::try_wait`, par un minuteur
de service de période `shader_build.poll_ms`, `ordonnanceur.md` §3.12). Aucun worker n'est tenu par
une attente ; le nombre de processus vivants est borné par `shader_build.max_processes` (règle : les
cœurs lus). C'est aussi la réponse de DEC-083 : aucune bibliothèque C++ liée, aucun `unsafe`, et un
compilateur qui plante fait échouer un travail, pas l'éditeur.

**Clé d'un travail (EX-4)** : BLAKE3 de la fermeture des sources (chaque module importé, ses octets),
de l'entrée, de l'étage, de la cible et du profil, des options, des valeurs d'axes développées, de
l'identité du compilateur (empreinte de l'exécutable, version) et de la version de notre format.
Aucune date, aucun chemin absolu. **Cache des travaux (EX-5)** : dossier adressé par contenu
(`shader_build.job_cache.dir`, plus un dossier partagé en lecture en option). **Indépendance de
l'ordre** : le paquet est assemblé dans l'ordre des clés (`same_sources_same_package_bytes`, travaux
lancés dans deux ordres).

**Validation** : `spirv-val` ; validateur interne de DXC, désormais toujours employé
([NuGet, à partir de 1.9.2602 ; dernière lue : 1.10.2611](https://www.nuget.org/packages/microsoft.direct3d.dxc)) ;
bibliothèque Metal compilée par l'outil d'Apple. **Signature** : clé de développement sur le poste de
l'auteur (`shader_build.key.create`), clé de livraison sur la machine de préparation ; la clé
publique est le réglage de build `gpu.shader.trust_key`.

**Ce que Slang offre de plus, à mesurer** : la spécialisation à l'édition de liens et les modules
précompilés retirent l'analyse répétée des modules communs ; le guide de Slang les présente
([dépôt de Slang](https://github.com/shader-slang/slang/blob/master/docs/user-guide/10-link-time-specialization.md))
et sa page de maturité les classe « expérimentaux » : `bench/shader-compilation` les essaie.

**Règle de bascule vers la bibliothèque de Slang (DEC-311, DEC-130, M11).** `04-stack-imposee.md`
nomme la liaison `shader-slang` 0.1 ; ce design lance `slangc` (écart au §13.1). La voie la plus
rapide au-delà du bruit est prise : si `bench/shader-compilation` montre la bibliothèque en processus
plus rapide au-delà du bruit (temps de préparation, ou latence du rechargement), elle est prise, par
une crate-frontière dédiée, **dans le seul processus du service de compilation et de l'outil**, jamais
dans l'éditeur ni le jeu ; l'isolation est pesée : un plantage du compilateur n'emporte alors que ce
processus. Sinon le lancement reste.

### 3.12 Le rechargement à chaud (EX-9, EX-17, T-EDI-11, T-GPU-13, D10)

Le **service de compilation** (`shader_build.service.run`) tourne dans son propre processus, détient
la clé de développement, et relève les sources de la fermeture des shaders chargés. **Relève par
dates, justifiée** : en P2 aucune surveillance du système n'est encore dans la pile (elle vient avec
P4) ; relever les dates de quelques centaines de fichiers toutes les `shader_build.service.poll_ms`
coûte de l'ordre de quelques centaines de microsecondes par relève sur la machine de mesure (à mesurer),
dans un processus à part ; la surveillance du système la remplace dès P4, sans changer la commande.
À un changement : recompilation des seuls points d'entrée touchés, paquet d'un artefact signé, écrit
dans le dossier de développement, puis `shader.package.reload` envoyé au jeu ou à l'éditeur par le
lien. Côté jeu, `shader` crée le nouveau pipeline en fond et le **substitue sous le même
`PipelineId`** quand il est prêt (G-S1). **Sous Vulkan**, quand `VK_EXT_shader_object` est lu, le
rechargement passe par des **objets de shader** (`shader.reload.vulkan_shader_objects`, défaut `auto`)
: plus de pipeline à créer pour itérer ; c'est l'usage que T-GPU-13 leur réserve. Une erreur ne
remplace rien : `shader.reload.failed` porte fichier, ligne, message. Aucun service dans un jeu livré
(EX-17). Le temps d'image de l'éditeur pendant N compilations est mesuré (`bench/shader-rechargement`).

### 3.13 Compteurs, événements (EX-10)

Par appareil : pipelines demandés, prêts, en échec, par besoin et par cause (`load`, `ahead`,
`reconfigure`, `on_demand`, `reload`) ; cas imprévus distincts et usages en repli ; dépôts perdus ;
passes sautées ; durée de création (p50, p99, max) ; progression de la porte ; statistiques par
variante (§3.6). Lus par `shader.stats.read` en JSON.

### 3.14 Les premiers programmes demandés au moteur

Chacun vit dans la crate de son propriétaire (sources, manifeste, structures générées) :

| Programme | Propriétaire | Variantes |
|-----------|-------------|-----------|
| passe finale composée de `present` | `t3dd_present` (`presentation-L4`) | une par profil de sortie (`sdr`, `extended_linear`, `hdr10_pq`, `hlg`) : axe `program` |
| noyau du verrou de la caméra | `t3dd_present` | une |
| instances et courbes de l'interface, sa part de la passe finale | `t3dd_ui_draw` (`ui-dessin-carte`) | une par forme de cibles (état du pipeline, pas un axe), ou une seule avec cibles flexibles sous Metal 4 |
| noyaux communs | `t3dd_gpu_kernels` (`noyaux-L1`) | selon leur design |
| noyau de durée réglée de `cadence-under-load` | crate des mires, marque `development` | une |
| triangle de l'exemple | `examples/p2-fenetre` (`exemple-L3`) | une |
| matière neutre par famille de géométrie et par passe | `t3dd_renderer` (P3) | selon `renderer.md` |

`t3dd_gpu_kernels` porte ses sources et ses structures générées ; ses artefacts viennent du paquet du
moteur (aucun script de build) : précision demandée à `gpu.md` §3.15.

### 3.15 Pipelines en morceaux (T-GPU-13)

Là où la capacité est lue, une recette se compile en deux morceaux (avant rastérisation, fragment).
Au chargement, des recettes qui partagent un morceau ne le compilent qu'une fois ; avec
`fast_link`, un cas imprévu se lie sans compiler de code. Vulkan : la liaison rapide doit coûter à peu
près l'enregistrement d'une commande quand `graphicsPipelineLibraryFastLinking` est vrai
([proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html)) ;
le pipeline du chargement est lié **optimisé**. Direct3D 12 : programmes partiels, seul le mélange se
lie tard, les formats de cibles sont dans le morceau fragment
([billet du 2026-05-27](https://devblogs.microsoft.com/directx/partial-graphics-programs/)) ; AMD RX
7000 et 9000, les autres fabricants « dans un pilote à venir » ; `gpu.md` les dit « annoncés, non
établis » : demande de mise à jour de sa capacité (G-S7). Metal 4 : pipeline non spécialisé puis
spécialisé, correspondance des sorties des attachements
([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)).
`shader.pieces.mode` (`auto`, `whole`, `pieces`) ; B-GPU-7 décide `auto` au-delà du bruit (DEC-130).

### 3.16 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Tout se lit au démarrage. **Deux cœurs** : la porte prépare sur deux workers si l'amendement
d'`ordonnanceur.md` est écrit, sur le seul worker de service sinon ; sous Metal 4 le compilateur
répartit de toute façon ; les archives et le cache du pilote y pèsent le plus ; le temps à froid à un
worker est publié. **PC de seize cœurs d'un seul niveau** : sans l'amendement, un seul worker de
service crée sous Vulkan et Direct3D 12 ; avec lui, seize pendant l'écran de chargement. **Grosse
machine** : la préparation monte avec les workers ; chaque appareil a son jeu de pipelines,
l'inventaire est commun ; le second GPU ne prépare que ce qui tourne chez lui. **Écran à haute
cadence** : aucune création à la demande en jeu ; les créations d'avance sont bornées par seconde.

### 3.17 Hors du jeu : configurateurs, film, production virtuelle

| Usage | Ce qui change | Politiques par défaut de l'hôte ou du profil |
|-------|---------------|----------------------------------------------|
| **Configurateur** (voitures, meubles, architecture) | toutes les options du catalogue sont connues : **toutes leurs variantes entrent dans l'inventaire** et dans la porte de chargement ; un choix de l'utilisateur ne crée jamais de pipeline | `after_load.policy = never` ; `prepare.ahead` pour les catalogues trop grands, découpés par gamme |
| **Film et rendu hors temps réel** (rendu image par image vers des fichiers) | la régularité ne compte pas, la qualité si : une image ne doit jamais sortir en repli | `after_load.policy = wait_offline` : la sortie attend la variante spécialisée avant de rendre une image ; permis seulement quand l'horloge de la sortie est hors temps réel (`frame.md`, source d'horloge extérieure) ; refusé sinon (`shader.policy_needs_offline_clock`) |
| **Production virtuelle** (écrans LED, caméra suivie, en direct) | une saccade est visible à l'écran du plateau : même exigence que le jeu | `never` ; les reconfigurations préparées hors du direct par `shader.prepare.run` ; toute variante d'une scène de tournage dans l'inventaire |

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates. Les types de la forme d'un
pipeline sont ceux de `gpu` (§3.4).

```rust
// t3dd_shader — module `shader` (game, editor hosts)
pub struct ShaderSystem { /* packages, recipes, per device: variant tables, load gates, known-miss set, release clocks, stats */ }
define_handle! { pub struct RecipeId; }
define_handle! { pub struct PackageId; }
pub struct OwnerKey(pub u64);                     // who holds pipelines: a module's content unit (scene, asset, output); counted per pipeline
pub struct AxisValues(pub u64);                   // a recipe's axis values packed by declared bit ranges
pub struct AlignedBytes { /* bytes read whole from a file, aligned for rkyv; owned */ }
pub enum AxisKind { Program, Constant, Branch }
pub enum Need { ForLoad, Ahead, Reconfigure, OnDemand }
pub enum PipelineQuality { Specialized, Branching, Neutral }
pub struct Resolved { pub pipeline: PipelineId, pub quality: PipelineQuality }
pub struct RecipeDecl { /* generated from the manifest: name, entries per stage, axes, FixedState, TargetShape, shared structure hashes */ }

impl ShaderSystem {
    pub fn load_package(&mut self, bytes: AlignedBytes) -> Result<PackageId, ShaderError>;   // off the image; rkyv check, gpu.verify_package
    pub fn declare(&mut self, recipe: &RecipeDecl) -> Result<RecipeId, ShaderError>;         // shader.layout_mismatch, shader.unknown_entry
    pub fn request(&mut self, device: DeviceId, recipe: RecipeId, values: AxisValues, need: Need, owner: OwnerKey) -> Result<Resolved, ShaderError>;
    pub fn release(&mut self, device: DeviceId, owner: OwnerKey);
    pub fn load_gate(&self, device: DeviceId) -> LoadGate;
    pub fn variant_table(&self, device: DeviceId) -> VariantTable;
}
pub struct LoadGate { /* Send + Sync: atomic counts */ }
impl LoadGate { pub fn pending(&self) -> u32; pub fn failed(&self) -> u32; }
pub struct VariantTable { /* Send + Sync view, swapped at service points */ }
impl VariantTable { pub fn get(&self, recipe: RecipeId, values: AxisValues) -> Resolved; }   // no allocation, no lock; a miss gives Branching or Neutral, deposited in a bounded queue
pub enum ShaderError { /* each with its code, shader.* */ }

// t3dd_shader_build — module `shader_build` (tool, editor hosts)
pub struct BuildRequest { /* manifests, apis, profile (development | release), signing key path */ }
pub struct BuildReport { /* per source: programs, pipelines, cache hits, durations; per axis: factor; failures with file:line */ }
pub struct BuildJob { /* launched processes (Child), their output files, pending keys */ }
impl BuildJob {
    pub fn start(request: &BuildRequest) -> Result<BuildJob, BuildError>;   // launches the first processes, returns at once
    pub fn poll(&mut self) -> BuildPoll;                                    // called at service points: try_wait on each child, launch the next ones
}
pub enum BuildPoll { Running { done: u32, total: u32 }, Finished(BuildReport), Failed(BuildError) }
```

`NameKey`, `NameId`, `define_handle!`, `BoundedQueue` viennent de `core.md` ; `PipelineId`,
`DeviceId`, `SealedArtifact`, `VerifiedPackage` et les types de la forme d'un pipeline de `gpu.md` ;
minuteurs et tâches de service d'`ordonnanceur.md`.

## 5. Modèle d'exécution

- **Hors image, aux points de service** : lecture d'un paquet (tâche bloquante de service), déclarations,
  demandes, file de préparation et escalade, publication de la table des variantes, comptes de
  propriétaires, cas imprévus.
- **Création des pipelines** : chez `gpu` ; largeur par API au §3.8.
- **Dans l'image** : seulement `VariantTable::get` et le dépôt borné d'un cas imprévu. Aucune
  allocation, aucun verrou, aucune création.
- **Préparation du jeu** : `BuildJob` lance des processus et relève leur fin aux points de service ;
  aucun worker tenu.
- La bascule d'un pipeline rechargé ou reconfiguré se fait au point de service, quand le nouveau est
  `Ready`.

## 6. Mémoire

- Paquet : tables gardées ; octets des artefacts selon `shader.package.keep_bytes` (§3.10).
- Tables de variantes : tableaux plats triés, refaits hors image, échangés au point de service.
- Ensemble des cas connus : capacité réservée (`shader.unforeseen.distinct_slots`) ; plein, un cas neuf
  est compté et non capté.
- Pipelines : ceux du contenu chargé ; mémoire lue par `gpu.pipeline.list`.
- **Zéro allocation par image** (`variant_lookup_allocates_nothing`) ; rien quand rien ne change
  (`idle_shader_module_does_nothing_per_image`).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | handles (`RecipeId`, `PipelineId`), comptes de propriétaires par clé ; aucun `Rc` ni `Arc` | revue |
| D2 | oui | préparation parallèle sur l'ordonnanceur, sans fil propre ; largeur par API (§3.8) | `bench/pipelines-chargement` à 1 et à tous les workers |
| D3 | oui | rien dans l'image n'attend une création | `no_image_waits_on_a_pipeline` |
| D4 | oui | lecture de la table des variantes sans allocation | `variant_lookup_allocates_nothing` |
| D5 | oui | réflexion calculée à la préparation, lue en place | `package_read_is_one_pass` |
| D6 | oui | recettes, sortes, budgets, porte de chargement, repli, caches préparés | C-3, `bench/pipelines-imprevus`, `budget_exceeded_fails_the_build` |
| D7 | oui | recettes au service du rendu piloté par la carte ; noyaux de calcul préparés comme le graphique | `compute_pipelines_prepared_at_load` |
| D8 | sans objet | les synchronisations sont au graphe de rendu ; ce design donne la réflexion qui vérifie les usages | — |
| D9 | sans objet | aucun script ; un graphe de matière devient une recette | — |
| D10 | oui | cache des travaux, rechargement à chaud | `job_cache_hit_compiles_nothing`, `bench/shader-rechargement` |
| D11 | oui | compilateur dans un processus à part | `compiler_crash_fails_one_job` |
| D12 | sans objet | ce système ne touche ni au monde ni au réseau ; les positions relatives à la caméra que lisent les shaders sont fournies par le renderer (`renderer.md`) | — |
| D13 | oui | paquet lu d'un trait, vérifié une fois | `package_read_is_one_pass` |
| D14 | oui | deux petites crates, le compilateur hors du jeu, aucun générique public | `dev.crate_graph.check` |
| D15 | oui | aucune saccade de compilation en jeu ; créations d'avance bornées | C-6 sur `bench/pipelines-imprevus` et le scénario progressif |
| D16 | oui | aucun système par image | `idle_shader_module_does_nothing_per_image` |

**Défauts locaux de la spec**

| Défaut | Réponse | Vérification |
|--------|---------|--------------|
| SHD-F1 | sortes d'axes, pas de disposition des sommets, états dynamiques hors clé, budgets | compte par scène |
| SHD-F2 | repli §3.9 | `bench/pipelines-imprevus` |
| SHD-F3 | inventaire énumérable, une seule source | C-3 ; `prepared_key_is_the_drawn_key` |
| SHD-F4 | repli pour tout dessin | `unforeseen_draws_with_branching` |
| SHD-F5 | compilation hors processus, cache, rechargement | `bench/shader-rechargement` |
| SHD-F6 | tout est créé à la porte | C-3 |
| SHD-F7 | un inventaire, une porte ; les caches sont des exports | revue |
| SHD-F8 | inventaire statique ; capture en complément | `inventory_complete_without_capture` |
| SHD-F9 | rendu par l'usage du contenu | `unload_releases_by_use_not_by_timer` |
| SHD-F10 | préparation explicite ; archives ; aucune heuristique | `driver_change_recompiles_at_next_load_only` |
| SHD-F11 | rien au premier usage | `variant_lookup_allocates_nothing` |
| SHD-F12 | compilation dans un outil à part | revue |
| SHD-F13 | Metal 4 asynchrone ; calcul préparé comme le graphique | `compute_pipelines_prepared_at_load` |
| SHD-F14 | archive produite à la préparation | B-GPU-7 |
| SHD-F15 | aucune heuristique | revue |
| SHD-F16 | aucun collecteur ; refus nommé d'un écart | `target_mismatch_is_refused_at_graph_compile` |
| SHD-F17 | une seule chaîne de Metal après B-GPU-8 | `shader_build.status` |
| SHD-F18 | budgets, échec nommé, coût d'un axe | `budget_exceeded_fails_the_build`, `new_axis_reports_its_cost` |
| SHD-F19 | aucune purge en bloc | revue de `gpu.md` |
| SHD-F20 | axe « constante » sur Vulkan et Metal, développé sous Direct3D 12 | `bench/shader-variantes` |
| SHD-F21 | repli pour toute recette | `branching_matches_specialized_image` |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-5 cache préchauffé, inventaire exporté | MUST | oui | §3.6, §3.8, §3.10 | mesuré ici (Metal) ; SODB conçu |
| T-GPU-13 Slang, inventaire, morceaux, objets de shader pour l'itération | MUST | oui | §3.2, §3.6, §3.15 ; objets de shader au rechargement sous Vulkan (§3.12, lot `shader-rechargement`) | Metal mesuré ici ; Vulkan conçu, essayé en CI sur pilote logiciel |
| T-GPU-14 Rust-GPU en option, convertisseurs comme outils | SHOULD | oui, lot `shader-rust` | outil isolé, bloqué avant B-GPU-8 | à mesurer ici |
| T-GPU-1 modèle de liaison unique | MUST | pour sa part | compilation contre `gpu.md` §3.7 | mesuré ici |
| T-EDI-11 recompilation en fond, ancien pipeline actif | MUST | oui | §3.12 | à mesurer ici |
| T-LAT-6 aucune compilation pendant une frame | MUST | oui | aucune création dans l'image ni à la demande ; les créations d'avance hors image, bornées | C-3 ; `no_image_waits_on_a_pipeline` |
| T-WEB-12 chemin 2 : familles de pipelines par capacité choisies à l'ouverture | MUST | pour sa part, au lot de l'export (P8b) | l'inventaire par API se décline par variante de capacités WebGPU ; la porte de chargement s'y applique | conçu |
| T-WEB-13 Slang vers WGSL hors ligne, deux validateurs, refus nommé | MUST | pour sa part, au lot de l'export (P8b) | cible WGSL de `shader_build` ; un shader à rayons, mesh ou tessellation refusé avec sa capacité | conçu |
| T-WEB-10 chaîne de nuit isolée | MUST | étendu | l'essai couvre aussi l'outil des shaders Rust (§3.2) | CI |
| T-NON-65 shader exotique passé en silence à l'export | à ne pas faire | tenu | refus nommé | conçu |
| T-GPU-2, T-GPU-3, T-GPU-4, autres T-LAT-* | MUST | sans objet ici | à `gpu.md`, `presentation.md` | — |

### État de l'art

Recherche faite le 2026-12-11 (DEC-313), après l'étude du 2026-11-18.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|-----------------------------------------------|
| Slang 2026.23.1 ; Metal « expérimental » ; cibles `metallib` et `metallib_4_0` de `slangc` ; licence Apache-2.0 avec exception LLVM | [dépôt et README](https://github.com/shader-slang/slang), [versions, 2026-12-03](https://github.com/shader-slang/slang/releases), [options de slangc](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md) | une chaîne pour trois API ; une voie directe vers Metal | oui ; la chaîne de Metal se tranche par banc | B-GPU-8 |
| Feuille de route de Slang : Metal « à partir de 2026.13 » | [diapositives Khronos](https://www.khronos.org/developers/linkto/slang-in-action-slides) | — | information | B-GPU-8 |
| Spécialisation à l'édition de liens et modules précompilés de Slang | [guide, dépôt de Slang](https://github.com/shader-slang/slang/blob/master/docs/user-guide/10-link-time-specialization.md) | moins de temps de compilation | plus tard, si le banc le montre | `bench/shader-compilation` |
| rust-gpu 0.10.0-alpha.1 (avril 2026) | [spirv-builder](https://docs.rs/crate/spirv-builder/0.10.0-alpha.1/source/README.md), [PenguinPulse](https://penguinpulse.pages.dev/news/2026-04-21-rust-gpu-v0100-alpha1-adds-mesh-shaders-wgsl-target-vulkan-1.html) | shaders en Rust | option, outil isolé, bloquée avant banc | B-GPU-8, partie 2 |
| Bibliothèques de pipelines Vulkan, liaison rapide | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html) | chargement plus court, liaison sans compilation | oui | B-GPU-7 (machine Vulkan) |
| Objets de shader de Vulkan | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_shader_object.html), [couche d'émulation](https://vulkan.lunarg.com/doc/view/1.4.313.0/windows/shader_object_layer.html) | itération sans pipeline | développement seulement (T-GPU-13), au rechargement | `bench/shader-rechargement` sur Vulkan |
| `VK_KHR_pipeline_binary` (2024) | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_pipeline_binary.html), [Phoronix](https://www.phoronix.com/news/Vulkan-1.3.294) | cache exact par pipeline | oui, à `gpu.md` | `bench/pipelines-chargement` |
| Metal 4 : compilateur explicite et asynchrone, pipelines non spécialisés, correspondance des sorties, archives lisibles par Metal 3 et 4 | [Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api), [MTL4Archive](https://developer.apple.com/documentation/metal/mtl4archive) | création en fond, moins de pipelines | oui | B-GPU-7 |
| Binaires de Metal préparés hors ligne par famille (`metal-tt`), recompilés depuis la forme intermédiaire après une mise à jour du système | [WWDC22 10102](https://developer.apple.com/videos/play/wwdc2022/10102/), [binary archives](https://developer.apple.com/documentation/metal/metal-binary-archives) | chargement à froid court | oui | `bench/pipelines-chargement` |
| Spécialisé contre « ubershader » : 58 ms contre 12,5 ms (× 4,6) sur l'exemple d'Apple ; l'ubershader en attendant les variantes | [WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/) | repli seulement, jamais en régime | oui (§3.9) | `bench/shader-variantes`, `bench/pipelines-imprevus` |
| Direct3D 12 : programmes génériques ; programmes partiels (aperçu en mai, livrés en 1.620 en octobre 2026) | [Microsoft Learn](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/generic-programs), [billet](https://devblogs.microsoft.com/directx/partial-graphics-programs/), [1.620](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/) | morceaux partagés | oui, par palier lu | conçu |
| *Advanced Shader Delivery* : SODB compilée par la plateforme ; plusieurs bases par jeu (1.620) | [spécification](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html), [article du 2026-09-15](https://developer.microsoft.com/en-us/games/articles/2026/09/prepare-your-game-for-advanced-shader-delivery-asd/) | zéro compilation au premier lancement sous Windows | oui ; disponibilité en conflit | conçu, bloqué sans magasin |
| DXC : validateur interne toujours employé (1.9.2602) ; version 1.10.2611 lue ; empreinte du validateur publiée en 2024 | [NuGet](https://www.nuget.org/packages/microsoft.direct3d.dxc), [billet](https://devblogs.microsoft.com/directx/open-sourcing-dxil-validator-hash/) | plus de `dxil.dll` à part | oui | CI |
| Unreal 5.2 et après : préparation par collecte, objet retardé par défaut, repli de matière en option ; restent des saccades de programmes du moteur | [documentation d'Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine) ; billet d'Epic du 2025-02-04 ([lien](https://www.unrealengine.com/en-US/tech-blog/game-engines-and-shader-stuttering-unreal-engines-solution-to-the-problem), refusé au robot, lu par extraits) | barre à dépasser | dépassée (§1) | C-3, `bench/pipelines-imprevus` |
| Fortnite : le billet d'Epic le cite comme cas où le cache groupé « convient mal » (contenu des joueurs) ; « jusqu'à 10 000 pipelines par partie » (seconde main, non retenu) ; l'ancienne FAQ : couverture jamais de 100 % | billet ci-dessus ; [FAQ 4.26](https://docs.unrealengine.com/4.26/ko/SharingAndReleasing/PSOCaching/FAQ) | — | leçon : l'inventaire suit le contenu chargé (`Ahead`) | §13.4, question 1 |
| Unity 6 : trace des pipelines employés, en build de développement seulement, puis préchauffage d'une collection ; API marquée expérimentale ; ni calcul ni rayons | [trace et collections](https://docs.unity3d.com/6/Documentation/Manual/shader-pso-trace.html), [introduction (6.6)](https://docs.unity.com/en-us/engine/current/manual/materials-and-shaders/shaders/shader-troubleshooting/shader-reduce-stalling/shader-prevent-stutter/shader-pso-trace-warming/shader-pso-introduction) | — | dépassé : inventaire statique, calcul compris | C-3 |
| Godot 4.4 : « ubershaders » par constantes de spécialisation, variantes optimisées compilées en fond pendant le jeu ; la 2D et un changement de multiéchantillon saccadent encore | [documentation](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html) | — | repli retenu ; dépassé : rien en fond à la demande, reconfiguration préparée | `bench/pipelines-imprevus` |
| Bevy : compilation asynchrone en tâche de fond à la rencontre d'une variante ; wgpu : `PipelineCache` sous Vulkan seulement | [Bevy (DeepWiki, seconde main)](https://deepwiki.com/bevyengine/bevy/5.7-pipeline-specialization-and-caching), [wgpu](https://wgpu.rs/doc/wgpu/struct.PipelineCache.html) | — | non | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc |
|-----------------------------------------------------|--------------------------|--------------|
| Un appareil sans les formats ou le calcul requis **refuse la scène avec un code nommé** (`WEBGPU_MATERIAL_PIPELINE_UNAVAILABLE`, `trillion3d-export-web.md` §4.3) | **retenu** : un artefact qui exige une capacité absente est refusé avant tout appel natif (`gpu.artifact_needs_unsupported`), et la recette concernée échoue en le nommant (`shader.pipeline_failed`, avec la capacité) ; jamais un dessin faux en silence | `missing_capability_is_named` |
| Le moteur web prépare ses pipelines par WebGPU et a des niveaux de rendu | dépassé : un changement de niveau ne crée rien, ses variantes sont à l'inventaire (§3.6) | `level_switch_creates_nothing` |
| Familles de pipelines par capacité choisie à l'ouverture (T-WEB-12) | retenu pour l'export | lot de P8b |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Shaders Slang | réduite | Slang vers WGSL hors ligne, validé par naga et Tint (T-WEB-13) ; liaison bornée |
| Shaders à rayons, mesh, tessellation | perdue | refus nommé avec la capacité (T-NON-65) |
| Axes « constante » | gardée | constantes de pipeline de WGSL |
| Archives, base d'états | perdue | sans objet dans le navigateur |
| Repli à branchements | gardée | même génération |
| Rechargement à chaud | perdue | sans objet à l'export |

## 9. Surface de commande

Domaines `shader` (module du jeu) et `shader_build` (module des outils) : **un domaine par module**,
réglages compris. Verbes de la liste fermée de `commandes.md` §9.3.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `shader.status` | `device?` | paquets, recettes, pipelines par état et par cause, porte, politiques, chemins bloqués | lecture | non | — |
| `shader.pipeline.list` | `device?`, `state?`, `cause?`, `cursor?` | pipelines : recette, valeurs, qualité, durée, cause, propriétaires | lecture | non | — |
| `shader.pipeline.get` | `device`, `pipeline` | description et réflexion | lecture | non | — |
| `shader.recipe.list` | `source?` | recettes, axes et sortes | lecture | non | — |
| `shader.recipe.get` | `recipe` | variantes, variante à branchements, statistiques par variante | lecture | non | — |
| `shader.inventory.get` | `api?` | compte par API, statistiques | lecture | non | — |
| `shader.inventory.export` | `path`, `replace?` (défaut `false`) | chemin écrit | écrit les cas imprévus captés, en travail de fond ; refusé si le fichier existe et que `replace` est faux (`shader.file_exists`) | non | `job.*` |
| `shader.inventory.clear` | — | — | vide la capture de la session | oui, capture seulement : « ne peut pas être annulée » (DEC-270) | — |
| `shader.prepare.run` | `device?`, `scope` (`scene`, `build`, `recipe`, `reconfigure`) | — | prépare un ensemble ; `reconfigure` en fond, l'ancien rendu gardé jusqu'à la bascule | non | `shader.prepare.progress`, `shader.prepare.done` |
| `shader.prepare.status` | `device?` | restant, prêts, échecs, par cause | lecture (écran de chargement) | non | — |
| `shader.prepare.pause`, `shader.prepare.resume` | `device?` | — | suspend ou reprend les créations `Ahead` et `Reconfigure` | non | — |
| `shader.fallback.list` | `device?` | cas en repli : recette, valeurs, niveau, usages | lecture | non | — |
| `shader.package.list` | — | paquets, API, signature, octets tenus | lecture | non | — |
| `shader.package.reload` | `path` | pipelines remplacés | relit, recrée en fond, substitue sous le même identifiant | non | `shader.reload.applied`, `shader.reload.failed` |
| `shader.axis.measure` | `recipe`, `axis`, `images?` | temps de la carte, temps de création, pipelines, par sorte | travail de fond | non | `job.*` |
| `shader.stats.read` | `device?` | compteurs du §3.13 | lecture | non | — |
| `shader.trim` | `device?` | pipelines rendus | rend ce que plus aucun contenu ne demande | non | — |
| `shader.pipeline_cache.clear` | `device?` | octets rendus | vide le cache du pilote par la fonction de `gpu` (G-S5) ; le chargement suivant recompile | oui (cache seulement, recalculable) : « ne peut pas être annulée » | `shader.cache_invalidated` |
| `shader.archive.export` | `path`, `replace?` | chemin écrit | sous Metal, l'archive moissonnée en développement, par la fonction de `gpu` (G-S6) | non | `job.*` |
| `shader_build.run` | `sources?`, `apis?`, `profile` | rapport | compile, valide, scelle, écrit les paquets (processus relevés aux points de service) | non | `shader_build.finished`, `shader_build.failed` |
| `shader_build.check` | — | constats | structures générées à jour, budgets, déterminisme | non | — |
| `shader_build.status` | — | outils et versions, chaînes et chemins bloqués, cache des travaux | lecture | non | — |
| `shader_build.source.list` | — | sources, langage, recettes | lecture | non | — |
| `shader_build.variants.list` | `source?` | programmes et pipelines par axe, facteur d'un axe neuf | lecture | non | — |
| `shader_build.bindings.generate` | `source?` | fichiers écrits | écrit les structures Rust | non (versionnés) | — |
| `shader_build.inventory.import` | `path` | entrées ajoutées | verse une capture | non | — |
| `shader_build.archive.generate` | `api`, `families?` | chemin écrit | archive de Metal ou base d'états | non | `job.*` |
| `shader_build.artifact.export` | `recipe`, `values`, `api`, `path`, `replace?` | chemin écrit | code intermédiaire ou cible d'une variante | non | — |
| `shader_build.job_cache.status`, `.trim`, `.clear` | — | taille, entrées | lit, rogne, vide | `.clear` oui (recalculable) | — |
| `shader_build.key.create` | `path` | clé publique | crée une clé de développement ; refus si existante | non | — |
| `shader_build.service.run`, `.stop`, `.status` | — | état | service du rechargement | non | `shader_build.service.*` |

**États lus sans commande propre** : réglages par `setting.get` ; événements par `event.subscribe`
(`shader.pipeline_ready`, `shader.unforeseen`, `shader.fallback_used`, `shader.cache_invalidated`,
`shader.layout_mismatch`, `shader.package_refused`). **Ce qui n'est pas une commande** : déclarer une
recette est le manifeste d'une crate, compilé par `shader_build.run`.

### Réglages

Ensembles `shader` et `shader_build`, déclarés dans `SETTING_SETS`. Sources `project, platform, user,
session` sauf dit.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `shader.after_load.policy` | choix `never`, `fast_link`, `background`, `wait_offline` | `never` ; C-3 ; `wait_offline` refusé hors horloge hors temps réel | — | — | projet, session | immédiat | — |
| `shader.unforeseen.fallback` | choix `branching`, `neutral`, `skip` | `branching` ; EX-21 | — | — | projet | immédiat | — |
| `shader.unforeseen.queue_slots` | entier | 256 ; raisonnement : au-delà, le défaut est déjà vu | 16 à 65 536 | places | global | rechargement (module) | — |
| `shader.unforeseen.distinct_slots` | entier | 4 096 ; raisonnement | 64 à 1 048 576 | cas | global | rechargement (module) | — |
| `shader.prepare.order` | choix `first_use`, `frequency`, `declared` | `first_use` ; à mesurer | — | — | projet | au chargement suivant | — |
| `shader.prepare.in_flight` | entier | règle : workers admis à préparer (§3.8) ; sous Metal 4, 2 fois les cœurs lus | 1 à 4 096 | créations | global | immédiat | — |
| `shader.prepare.warn_after_ms` | entier | 10 000 ; raisonnement | 100 à 600 000 | ms | projet | immédiat | — |
| `shader.prepare.ahead` | booléen | `true` ; §3.8 | — | — | projet | immédiat | — |
| `shader.ahead.max_in_flight` | entier | 1 pendant le jeu ; raisonnement : une création non coupable tient un worker de service | 0 à 64 | créations | projet, plateforme | immédiat | — |
| `shader.ahead.max_per_second` | entier | à mesurer (`bench/pipelines-chargement`, scénario progressif, C-6) ; 30 en attendant | 0 à 10 000 | créations par seconde | projet, plateforme | immédiat | — |
| `shader.inventory.capture` | booléen | `true` dans l'hôte éditeur et une sortie de développement, `false` dans un jeu livré | — | — | projet, session | immédiat | — |
| `shader.release.after_unload_ms` | entier | 5 000 ; raisonnement | 0 à 600 000 | ms | projet | immédiat | — |
| `shader.package.dir` | chemin | sortie de la préparation du projet | — | — | projet | rechargement | — |
| `shader.package.keep_bytes` | choix `keep`, `release_after_load` | `keep` ; à revoir sur la mesure du poids (§3.10) | — | — | projet, plateforme | rechargement | — |
| `shader.pieces.mode` | choix `auto`, `whole`, `pieces` | `auto` : capacité lue et B-GPU-7 | — | — | plateforme | au chargement suivant | — |
| `shader.reload.enabled` | booléen | `true` dans l'hôte éditeur ; absent d'un jeu livré | — | — | session | immédiat | — |
| `shader.reload.vulkan_shader_objects` | choix `auto`, `on`, `off` | `auto` : actif si l'extension est lue (T-GPU-13) | — | — | session | immédiat | — |
| `shader.check.branching_tolerance` | entier | 1 ; raisonnement : un pas de quantification sur 8 bits | 0 à 255 | 1/255 par canal | global | immédiat | — |
| `shader_build.language.default` | choix `slang`, `rust` | `slang` ; DEC-031 | — | — | projet | immédiat (sources neuves) | — |
| `shader_build.language.per_source` | table (source → langage) | vide | — | — | projet | build | — |
| `shader_build.budget.programs_per_source` | entier | **à mesurer** (`bench/shader-variantes` et les comptes des recettes de P3) ; 256 en attendant, raisonnement : un tiers du plafond par type relevé chez Unreal (832, §17.2) | 1 à 65 536 | programmes | projet | build | — |
| `shader_build.budget.pipelines_per_recipe` | entier | **à mesurer** sur `cmp-*` ; 64 en attendant | 1 à 65 536 | pipelines | projet | build | — |
| `shader_build.axis.kind_overrides` | table (recette.axe → sorte) | vide ; remplie par la mesure | — | — | projet, plateforme | build | — |
| `shader_build.archive.metal.gpu_families` | liste | les familles que porte la cible de déploiement du projet ; règle lue sur le projet | — | — | projet, plateforme | build | — |
| `shader_build.archive.sodb` | booléen | `true` pour une sortie Windows livrée | — | — | projet, plateforme | build | — |
| `shader_build.compile.optimization` | choix `none`, `size`, `speed` | `speed` en livraison, `none` en développement | — | — | projet | build | — |
| `shader_build.compile.debug_info` | booléen | `true` en développement | — | — | projet | build | — |
| `shader_build.job_cache.dir` | chemin | sous `os.user_cache_dir` | — | — | utilisateur | immédiat | — |
| `shader_build.job_cache.shared_dir` | chemin | vide | — | — | projet, utilisateur | immédiat | — |
| `shader_build.job_cache.max_bytes` | entier | règle : 4 fois le dernier paquet complet | 16 Mio à 256 Gio | octets | utilisateur | immédiat | — |
| `shader_build.max_processes` | entier | règle : cœurs lus | 1 à 1 024 | processus | utilisateur | immédiat | — |
| `shader_build.poll_ms` | entier | 5 ; raisonnement : sous le temps d'un petit travail | 1 à 1 000 | ms | utilisateur | immédiat | — |
| `shader_build.service.poll_ms` | entier | 100 ; raisonnement : sous le seuil de 250 ms du banc | 10 à 10 000 | ms | utilisateur | immédiat | — |
| `shader_build.tools.slangc` (et `cargo_gpu`, `spirv_cross`, `spirv_val`, `metal`, `metal_tt`, `sodb`) | chemin | trouvé dans le kit épinglé, puis le chemin du système | — | — | utilisateur | immédiat | — |
| `shader_build.slang_version` | texte | la version épinglée par la CI (2026.23.1 à cette date) | — | — | projet | build | — |

Aucune valeur par niveau de rendu : les niveaux changent des valeurs d'axes, toutes à l'inventaire.

**Constantes gardées en dur**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format de paquet | entier | identifiant de format |
| taille des empreintes et de la signature | 32 et 64 octets | BLAKE3, Ed25519 |
| valeurs d'axes d'une variante | 64 bits | forme de `AxisValues` ; une recette qui les dépasse est refusée |
| règle de disposition | scalaire | invariant partagé par le shader et Rust |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Réglages `shader.*` et `shader_build.*` | lignes de la fenêtre Réglages | `t3dd_editor` (générique) | `shader-L1`, `shader-build-L1` (déclarations) | `setting.get`, `setting.set` |
| Préparation, pipelines par état et par cause, replis | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader.status`, `shader.prepare.status`, `shader.fallback.list` |
| Erreur rattachée à la ligne, état « en compilation » | diagnostic du fichier | `t3dd_editor` | `editeur-shaders` | `shader_build.service.status`, événements `shader.reload.*` |
| Budgets et coût des axes | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader_build.variants.list` |

Rien n'est accessible uniquement par ces vues.

## 10. Stack et dépendances

| Besoin du moteur (et chantier) | Candidate A | Candidate B | Si cela manque |
|--------------------------------|-------------|-------------|----------------|
| Compiler Slang (P2) | `slangc` lancé à part : aucun `unsafe` | liaison `shader-slang` 0.1.0 (juillet 2025, MIT OR Apache-2.0, une version, build docs.rs en échec : [lib.rs](https://lib.rs/crates/shader-slang)) : crate-frontière | A ; B par la règle de bascule du §3.11 |
| Lire un paquet sans désérialisation (P2) | `rkyv` 0.8 (pile) | `serde` | A |
| Vérifier et signer (P2) | `ed25519-compact` 2.6.1, MIT ([crates.io](https://crates.io/crates/ed25519-compact)) ; `blake3` (pile) | — | — |
| Lire la réflexion JSON | `serde_json` (pile) | — | — |

| Dépendance | Version | Options activées | Licence | Chaîne | Verdict |
|------------|---------|------------------|---------|--------|---------|
| `rkyv` | 0.8 | `bytecheck` | MIT | déjà contrôlée | admise |
| `ed25519-compact` | 2.6.1 | dans `t3dd_shader_build` : `std`, `random` (sans `pem`, `x25519`) | MIT | `getrandom` (pile) | admise ; `cargo deny` au lot |
| `blake3`, `serde`, `serde_json`, `bytemuck` | pile | — | — | contrôlées | admises |

**Outils lancés à part, ni liés ni livrés.** DEC-158 admet déjà « les convertisseurs de shaders d'Apple
et de Microsoft comme outils de build seulement, après lecture des licences » : le convertisseur
d'Apple, `metal` et `metal-tt`, et l'outil SODB de Microsoft sont donc admis comme outils de
préparation, **leurs licences lues avant B-GPU-8** par l'agent de mesures qui l'écrit (consigne du
§14). `slangc` : Apache-2.0 avec exception LLVM ; `spirv-val` et `spirv-cross` : Apache-2.0 ;
`rust-gpu` : MIT OR Apache-2.0. **Reste en question** (§13.4, question 7) : **DXC**, sous la licence
open source de l'Université de l'Illinois (NCSA,
[dépôt](https://github.com/microsoft/DirectXShaderCompiler)), permissive mais absente de la liste
blanche de `deny.toml` ; DXIL est produit par DXC appelé par `slangc`.

### Frontières non Rust

**Aucune.** Le jeu ne parle à la carte que par `gpu` ; les compilateurs sont des processus lancés par
`std::process`, relevés sans attente. Recherche du 2026-12-11 : liaisons Rust de Slang (`shader-slang`,
`slang`, `minislang`) ; toutes passent par une liaison C, donc `unsafe`. La projection en mémoire est
écartée pour la même raison. Bibliothèques tierces à `unsafe` interne : `rkyv` (accès vérifié),
`blake3`, `ed25519-compact`, déjà admises. **B-GPU-8 mesure sans `unsafe` neuf** : les temps de
compilation par lancement des outils ; la vitesse sur la carte par l'interface sûre de
`t3dd_metal_bridge`, crate-frontière déjà inscrite.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Compiler dans le jeu, depuis la source | souplesse | compilateur livré, temps imprévisible ; contraire à C-3 et EX-17 |
| Tout en « ubershaders » | aucun pipeline par variante | × 4,6 sur l'exemple d'Apple : C-10 perdu ; repli seulement |
| Toutes les variantes en permutations | simple | SHD-F1 |
| Objets de shader comme chemin principal | moins de pipelines | Vulkan seul ; dessins moins rapides selon les fabricants (étude GPU) ; T-GPU-13 les réserve à l'itération |
| Collecteurs qui rejouent l'état des passes | rien à déclarer | SHD-F16 |
| Inventaire tiré des seules sessions de jeu | couverture réelle | SHD-F8 ; complément seulement |
| Créer en fond le cas imprévu, par défaut | spécialisée plus tôt | création à la demande (C-3) ; offert en réglage |
| Sauter le dessin ou retarder l'objet | simple | C-11 ; dernier niveau seulement |
| Recherche par empreinte à chaque dessin | indépendant des propriétaires | coût processeur par dessin |
| Attendre un processus fils dans une tâche | simple | tient un worker ; relève aux points de service à la place |
| Lier la bibliothèque de Slang | appels plus rapides | `unsafe` ; repris par la règle de bascule si la mesure l'exige |
| `naga` comme chaîne commune | Rust pur | modèle de liaison et mesh non couverts partout ; gardé pour WGSL |
| Artefacts embarqués par script de build | un fichier de moins | DEC-094 |
| Purge par minuterie | mémoire | SHD-F9 |
| Heuristiques sur le cache du pilote | moins de créations | SHD-F15 |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-3 | scène chargée puis jouée 60 s, réglages par défaut ; compteur `on_demand` | `bench/pipelines-chargement` ; `no_on_demand_creation_with_complete_inventory` | 0, bloquant |
| D6, EX-21 | 100 cas imprévus injectés | `bench/pipelines-imprevus` | aucune image au-delà de la période + 0,5 ms due à eux ; image égale à la tolérance |
| Q-4 | temps de la porte : à froid, avec cache, avec archive ; **à un worker et à tous** | `bench/pipelines-chargement` | proposé ≤ 1 s pour 2 000 pipelines avec cache ou archive |
| C-6 et créations d'avance | scénario « chargement progressif » avec et sans `Ahead` | `bench/pipelines-chargement` | C-6 tenu ; fixe `shader.ahead.max_per_second` |
| Poids du paquet | octets par API, mémoire tenue | `bench/pipelines-chargement` | publié ; revoit `keep_bytes` |
| EX-20, Q-3, budgets | axe joué sous trois sortes ; comptes des recettes | `bench/shader-variantes` | publié par API ; fixe les défauts des budgets |
| EX-9 | enregistrement → pipeline prêt ; temps d'image de l'éditeur pendant 20 compilations | `bench/shader-rechargement` | médiane ≤ 250 ms ; p99 de l'image ≤ sa période |
| Temps de compilation | par travail, lancement contre bibliothèque, cache | `bench/shader-compilation` (préparatoire) | règle de bascule du §3.11 |
| B-GPU-7 | Metal 4 : création, archive, non spécialisé contre spécialisé, sérialiseur | `bench/prep-gpu-pipelines` | décide `pieces.mode` |
| B-GPU-8 | quatre chaînes vers Metal ; couverture de rust-gpu | `bench/prep-shaders-metal` (préparatoire, avant `shader-build-L1`) | décide la chaîne de Metal et le chemin Rust |

**Les essais, par lot.** Un essai qui exige une carte et ne la trouve pas (CI sans carte) est
**rapporté « non exécuté : sans carte »** par le lanceur d'essais, jamais compté comme passé.

| Essai | Lot |
|-------|-----|
| `package_read_is_one_pass`, `foreign_key_package_refused`, `layout_mismatch_refused_at_load`, `shared_struct_layout_checked_at_load`, `variant_lookup_allocates_nothing`, `idle_shader_module_does_nothing_per_image`, `no_image_waits_on_a_pipeline`, `unforeseen_draws_with_branching`, `unforeseen_counted_once`, `no_on_demand_creation_with_complete_inventory`, `prepared_key_is_the_drawn_key`, `unload_releases_by_use_not_by_timer`, `reconfigure_keeps_old_render_until_ready`, `level_switch_creates_nothing`, `compute_pipelines_prepared_at_load`, `missing_capability_is_named`, `wait_offline_refused_on_real_time_clock` | `shader-L1` |
| `same_sources_same_package_bytes`, `job_cache_hit_compiles_nothing`, `budget_exceeded_fails_the_build`, `new_axis_reports_its_cost`, `bindings_out_of_date_fail_the_check`, `push_layout_identical_on_all_targets`, `compiler_crash_fails_one_job`, `no_worker_waits_on_a_process`, `branching_matches_specialized_image` (carte) | `shader-build-L1` |
| `constant_axis_creates_no_program` (carte), `axis_measure_writes_three_kinds` (carte) | `shader-constantes` |
| `fast_link_compiles_no_code` (carte) | `shader-morceaux` |
| `driver_change_recompiles_at_next_load_only`, `inventory_complete_without_capture`, `archive_hit_skips_compile` (carte) | `shader-archives` |
| `reload_keeps_old_pipeline_until_new_ready`, `reload_error_points_to_file_and_line`, `reload_uses_shader_objects_on_vulkan` (pilote logiciel de la CI) | `shader-rechargement` |
| `rust_target_blocked_until_bench`, `no_nightly_outside_isolated_tools` (extension de l'essai de T-WEB-10) | `shader-rust` |
| `target_mismatch_is_refused_at_graph_compile` | lot de `render-graph.md` (demande du §13.6) |

**Module** : le poids de `t3dd_shader` dans un jeu livré est publié avec et sans lui. **Exemple** :
`examples/p2-fenetre` dessine son triangle par un pipeline préparé à la porte (`exemple-L3`).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| **Rust-GPU dans un outil isolé avec sa chaîne de nuit** (modèle de DEC-212, qui ne couvrait que l'export web) ; l'essai de T-WEB-10 étendu à cet outil | une chaîne de nuit de plus sur le poste ; les crates de shaders en Rust hors du workspace | quand rust-gpu tourne en stable ; ou question 5 si le mainteneur préfère P7 |
| **`slangc` lancé à part au lieu de la liaison `shader-slang` 0.1** que nomme `04-stack-imposee.md` | le lancement d'un processus par lot de travaux ; chiffré par `bench/shader-compilation` | règle de bascule du §3.11 |
| Le chemin Rust n'est pas livré pour Metal et Direct3D 12 avant B-GPU-8 | un projet en Rust ne cible d'abord que Vulkan, dit et bloqué | seconde partie de B-GPU-8 |
| Direct3D 12, Vulkan, la base d'états et les morceaux ne sont pas mesurés ici | « non mesuré » | première machine de ces API (DEC-148) |
| Les noyaux de `t3dd_gpu_kernels` lus du paquet du moteur, non « embarqués » | un fichier à livrer | précision demandée à `gpu.md` |
| Sans l'amendement d'`ordonnanceur.md`, la porte prépare sous Vulkan et Direct3D 12 sur la seule famille de service | chargement à froid plus long sur une machine d'un seul niveau (publié à un worker) | à l'amendement |

### 13.2 Risques

| Risque | Ce qui le lève |
|--------|----------------|
| Le Metal de Slang est « expérimental » | B-GPU-8 compare quatre chaînes avant `shader-build-L1` |
| La variante à branchements dépasse la période (× 4,6 sur l'exemple d'Apple) | elle ne sert qu'au cas imprévu, compté ; bancs de C-6 et C-10 invalides s'il en reste (§1) |
| Les créations d'avance pendant le jeu tiennent un worker de service | plafond et budget par seconde, C-6 mesuré |
| Le sérialiseur de Metal 4 plante sous plusieurs fils (fil 856142, étude GPU) | un seul fil l'écrit (`gpu.md`) ; B-GPU-7 |
| Un inventaire incomplet dans un jeu livré | capture en développement ; `inventory_complete_without_capture` ; repli juste |
| La disposition scalaire diffère selon la cible | `push_layout_identical_on_all_targets` ; repli : règle `std430` de Vulkan, par amendement |

### 13.3 Ce qui n'a pas pu être vérifié

- Que les constantes de spécialisation de Slang deviennent des constantes de fonction de Metal, et le
  modèle de liaison de `gpu.md` sous chaque chaîne de Metal : B-GPU-8.
- La disponibilité réelle d'*Advanced Shader Delivery* : sources en conflit.
- Le billet d'Epic du 2025-02-04, lu par extraits.
- La sortie exacte de la réflexion JSON de Slang sur l'usage des champs par étage.
- Les licences du convertisseur d'Apple, de `metal`/`metal-tt` et de l'outil SODB : lues avant B-GPU-8.
- Les pilotes NVIDIA et Intel pour les programmes partiels.
- Le coût réel de la relève des dates du service (§3.12).
- Les liens officiels de la documentation de Slang (fichiers du dépôt) : la page de maturité qui dit
  « expérimental » n'a été lue que sur un miroir de la documentation.

### 13.4 Questions pour le mainteneur (recommandation en premier)

1. **Ce que compte C-3 dans un monde ouvert.** (a) **Recommandé** : C-3 compte les créations **à la
   demande** (`on_demand` = 0, bloquant) ; les créations d'avance, de reconfiguration et de
   rechargement sont publiées à part ; **cela amende la définition de C-3 dans
   `05-criteres-chiffres.md`** ; (b) C-3 compte tout : tout l'inventaire du jeu se prépare au premier
   chargement (plus long, surtout au premier lancement d'un grand jeu).
2. **Un cas imprévu après le chargement.** (a) **Recommandé** : variante à branchements tout de suite,
   spécialisée au point de préparation suivant ; (b) spécialisée en fond tout de suite (comme Godot ;
   création à la demande) ; (c) sauter le dessin.
3. **La chaîne de Metal.** (a) **Recommandé** : la trancher par B-GPU-8 entre quatre (`slangc` vers
   `metallib` directement, par MSL, par SPIR-V, par DXIL et le convertisseur d'Apple), n'en garder
   qu'une ; (b) prendre tout de suite DXIL et le convertisseur d'Apple (mûr, sans constantes de
   fonction, la chaîne d'Unreal).
4. **Slang dans l'outil.** (a) **Recommandé** : lancer `slangc` à part, puis la règle de bascule
   (DEC-311, DEC-130) : la bibliothèque par une crate-frontière si elle gagne au-delà du bruit, dans
   le seul processus de l'outil et du service ; (b) la bibliothèque tout de suite.
5. **Les shaders en Rust.** (a) **Recommandé** : un outil isolé avec sa chaîne de nuit, sur le modèle
   de DEC-212, l'essai de T-WEB-10 étendu, chaque cible bloquée jusqu'au banc ; (b) reporter le lot à
   P7 (code de jeu).
6. **Les artefacts du moteur.** (a) **Recommandé** : un paquet construit par la préparation et lu au
   chargement, structures Rust versionnées ; (b) des artefacts versionnés et embarqués (dépôt plus
   lourd, script de build).
7. **DXC, sous licence NCSA** (permissive, absente de la liste blanche), installé par la CI et sur le
   poste comme outil, jamais lié ni livré (les outils d'Apple et de Microsoft sont déjà admis par
   DEC-158). (a) **Recommandé** : l'admettre comme outil de préparation ; (b) pas de DXIL avant une
   autre voie (Direct3D 12 sans shaders).
8. **La sorte des axes par défaut.** (a) **Recommandé** : « constante » pour tout axe qui ne change pas
   l'interface, « programme » sinon, la mesure par plateforme corrigeant ; (b) tout en « programme ».

### 13.5 Questions pour le lecteur de specs

Aucune qui bloque. Utile à P3 : le nombre de pipelines d'Unreal sur les scènes `cmp-*`, par sa
statistique, lancé par le mainteneur (DEC-068).

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte |
|--------|---------|--------------|
| `gpu.md` | **G-S1** : `GpuDevice::replace_pipeline(id, desc)` — même identifiant, objet natif changé au point de service quand le nouveau est prêt | amendement, avant `shader-rechargement` |
| `gpu.md` | **G-S2** : garder `PipelineReads` et `TargetShape` avec le pipeline, lisibles par `GpuDevice::pipeline_reads(id)` et `pipeline_targets(id)` | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S3** (réécrite) : **`gpu-L6` livre les types de la forme d'un pipeline** — `PipelineDesc`, `PipelineKind` (étages en `SealedArtifact`), `FixedState`, `TargetShape`, `PipelineReads`, `ConstantValue`, `PieceUse`, avec le contenu du §3.4 — et `GpuDevice::pipeline_key(&desc)`, la clé repliée selon les états dynamiques portés | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S4** : une cause donnée à `create_pipeline` (`load`, `ahead`, `reconfigure`, `on_demand`, `reload`) ; les compteurs par cause ; C-3 lit `on_demand` | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S5** : vider le cache du pilote (`GpuDevice::clear_pipeline_cache`) ; **G-S6** : exporter l'archive moissonnée par le sérialiseur de Metal 4 vers un chemin donné (`GpuDevice::export_harvested_archive`) | amendement, avant `shader-archives` |
| `gpu.md` | **G-S7** : les programmes partiels de Direct3D 12 sont établis (Agility 1.620, palier `D3D12_PARTIAL_GRAPHICS_PROGRAMS_TIER_1_0`) : mettre à jour la capacité et l'objet de morceaux du §3.14 | amendement, avant `shader-morceaux` |
| `gpu.md` | §3.15 : `t3dd_gpu_kernels` porte ses sources et structures générées ; ses artefacts viennent du paquet du moteur | même amendement |
| `render-graph.md` | **amendement en trois points** : (1) **la forme de S1** : aucune liste n'est transmise ; chaque `PipelineId` déclaré vient de `shader`, et la compilation du graphe lit `pipeline_reads` et `pipeline_targets` de `gpu` (G-S2) ; (2) **le refus des cibles qui ne s'accordent pas** : code `render_graph.target_mismatch`, essai `target_mismatch_is_refused_at_graph_compile`, porté par `graphe-L1` si l'amendement est validé avant son départ, sinon par un lot `graphe-accord-pipelines` (fichiers neufs `src/compile/pipeline_targets.rs` et `tests/pipeline_targets.rs`) ; (3) **la règle de déclaration** : chaque passe déclare, pour chaque recette qu'elle pose, la variante spécialisée, la variante à branchements et la matière neutre, pour que la chaîne de repli tienne avec `undeclared_pipeline` | amendement de `render-graph.md`, avant `graphe-L1` |
| `ordonnanceur.md` | un travail **non coupable** déclaré « préparation » est admis sur les **workers de frame quand aucune piste ne joue** (écran de chargement), **et seulement là** ; il retourne à la famille de service dès qu'une piste joue | amendement, avant `shader-L1` |
| `core.md` | (1) la façade attend `LoadGate::pending() == 0` avant `mark_loading_done` ; (2) le module `shader_build` (hôtes outil et éditeur, jamais `game` ni `server`) dans la table de §3.2 des modules connus, hors du jeu par défaut | amendement |
| `workspace.md` | `dev.crate_graph.check` refuse `t3dd_shader_build` dans le graphe d'un hôte `game` ou `server` (motif d'exclusion des outils) ; étape `shaders` de `tools/check.sh` | amendement, avant `shader-build-L1` |
| `docs/regles/05-criteres-chiffres.md` | si la question 1 est (a) : C-3 devient « créations de pipeline **à la demande** après le chargement : 0 » ; les autres causes publiées | l'agent qui conduit, à la validation |
| `renderer.md` | recettes et matières par manifeste ; sommets lus par le shader ; demandes `ForLoad` ; une matière neutre par famille et par passe ; la règle de déclaration ci-dessus | son design (DEC-312) |
| `presentation.md`, `interface-de-jeu.md`, `mires.md` | leurs programmes du §3.14 en manifestes | leurs lots |
| `commandes.md` | domaines `shader` et `shader_build` | au premier lot, par l'annuaire |
| `docs/architecture/crates.md`, `tools/crates.tsv` | `t3dd_shader` : « Shader packages, recipes and pipeline preparation at load time; never waits: branching fallback » ; ligne neuve `t3dd_shader_build` (P2, couche 5, « Shader build chain: Slang and Rust front ends run as separate processes, reflection, generated structures, budgets, sealed packages, system caches export, hot-reload service ») | `shader-build-L1` |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail. Deux lots ne possèdent jamais le même fichier. **Exceptions
nommées** : chaque lot après `shader-L1` (ou `shader-build-L1`) ajoute, par exception dite à son
départ, une ligne `mod` dans `src/lib.rs`, `src/settings/mod.rs` et `src/commands/mod.rs` de la crate,
et sa section du manuel (`docs/manual/shader.md`) ; ses réglages et ses commandes vivent dans ses
propres fichiers neufs (`src/settings/<lot>.rs`, `src/commands/<lot>.rs`).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `shader-L1` | **Le module du jeu** : format du paquet (types partagés), lecture et vérification, recettes et axes (`program`, `branch` ; `constant` traité comme `program` jusqu'à `shader-constantes`), variante à branchements, **remplissage** des types de `gpu`, demandes, besoins et causes, porte de chargement, ordre et escalade, créations d'avance bornées, comptes de propriétaires, table des variantes et cas connus, matière neutre (mécanisme), politiques (dont `wait_offline`), compteurs, commandes `status`, `pipeline.*`, `recipe.*`, `inventory.get/export/clear`, `prepare.*`, `fallback.list`, `package.list`, `stats.read`, `trim` ; ses réglages | `crates/t3dd_shader/**` sauf les fichiers neufs des autres lots ; `docs/manual/shader.md` | `gpu-L6` (avec G-S2, G-S3, G-S4) ; l'amendement d'`ordonnanceur.md` | essais `shader-L1` du §12, sur le backend de référence, paquets de test signés par une clé d'essai |
| `shader-build-L1` | **La chaîne Slang** vers les trois API (chaîne de Metal retenue par B-GPU-8), processus relevés aux points de service, validation, réflexion, structures générées, budgets et coût des axes, cache des travaux, assemblage et signature, clé de développement ; commandes `run`, `check`, `status`, `source.list`, `variants.list`, `bindings.generate`, `artifact.export`, `job_cache.*`, `key.create` ; ses réglages | `crates/t3dd_shader_build/**` sauf les fichiers neufs des autres lots ; par exception dite au départ : l'étape `shaders` de `tools/check.sh`, les lignes d'installation de la CI, les lignes de `tools/crates.tsv` et de `docs/architecture/crates.md` | `shader-L1` ; B-GPU-8 publié ; l'amendement de `workspace.md` | essais `shader-build-L1` du §12 ; un paquet du triangle accepté par `gpu` sur Metal ; SPIR-V et DXIL validés en CI |
| `shader-constantes` | axes `constant` par API ; `axis.measure` ; `kind_overrides` | `crates/t3dd_shader/src/axis/constants.rs`, `src/commands/axis.rs`, `src/settings/constants.rs`, `crates/t3dd_shader/tests/constants.rs`, `crates/t3dd_shader_build/src/expand.rs` (neufs) | `shader-L1`, `shader-build-L1` | essais du lot ; `bench/shader-variantes` publié |
| `shader-morceaux` | morceaux par API, `pieces.mode`, politique `fast_link` | `crates/t3dd_shader/src/pieces.rs`, `src/settings/pieces.rs`, `crates/t3dd_shader/tests/pieces.rs` (neufs) | `shader-L1` ; G-S7 ; `metal-L2` | essais du lot ; B-GPU-7 publié |
| `shader-archives` | archive de Metal par familles, base d'états, export du sérialiseur, vidage du cache, import de la capture | `crates/t3dd_shader_build/src/archive/**`, `crates/t3dd_shader/src/commands/archive.rs`, `crates/t3dd_shader/tests/archives.rs` (neufs) | `shader-build-L1` ; G-S5, G-S6 ; `metal-L2` | essais du lot ; `bench/pipelines-chargement` à froid, avec archive, avec cache |
| `shader-rechargement` | service de compilation, relève des sources, `package.reload`, substitution sous le même identifiant, objets de shader sous Vulkan, diagnostics | `crates/t3dd_shader_build/src/service/**`, `crates/t3dd_shader/src/reload.rs`, `src/settings/reload.rs`, `crates/t3dd_shader/tests/reload.rs` (neufs) | `shader-build-L1` ; G-S1 | essais du lot ; `bench/shader-rechargement` publié |
| `shader-rust` | outil isolé : `cargo gpu` et sa chaîne de nuit, SPIR-V vers les deux autres, réflexion, cibles bloquées jusqu'au banc ; essai de T-WEB-10 étendu | `crates/t3dd_shader_build/src/rust_front/**` (neuf) ; par exception dite au départ : l'essai de T-WEB-10 | `shader-build-L1` ; question 5 tranchée | essais du lot ; un shader Rust dessiné sous Vulkan en CI ; seconde partie de B-GPU-8 publiée |
| `editeur-shaders` (file unique de l'éditeur) | les vues du §9 « Dans l'éditeur » | à nommer par l'amendement d'`editeur.md` | P3b ; `shader-rechargement` | les vues n'appellent que des commandes du §9 |

**Avant le code**, un agent de mesures lit les licences des outils d'Apple et de Microsoft (DEC-158),
puis écrit et lance B-GPU-8 (`bench/prep-shaders-metal`) : outils tiers seulement, mesure sur la carte
par l'interface sûre de `t3dd_metal_bridge`, donc un banc préparatoire permis avant la porte.

**Le chemin de la vue 3D** : `gpu-L6` → `shader-L1` → `shader-build-L1` → (avec `graphe-L1`) → le
premier lot de `renderer.md`. Les autres lots partent après `shader-build-L1`, sur des fichiers neufs.
Le code attend la validation de ce design et, comme tout P2 hors du chemin de la première fenêtre, la
porte de P1 (DEC-240, DEC-258), sauf décision du mainteneur.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
