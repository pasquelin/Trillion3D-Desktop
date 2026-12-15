# Design — Shaders et pipelines : préparés au chargement, jamais attendus (`shader`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | **VALIDÉ** le 2026-12-14 par délégation du mainteneur (DEC-318), après quatre relectures de conformité ; à relire par lui à son retour, avec les questions 1, 5 et 7 du §13.4 |
| **Date** | 2026-12-11 ; seconde reprise le 2026-12-14, après la seconde lecture de conformité (C-3 tenu tel qu'il est promis aujourd'hui, compilateurs lancés par `t3dd_process_transport`, surveillance des sources par `notify`, chemin de la première image de DEC-316) ; **troisième reprise le 2026-12-14**, après la troisième lecture de conformité (G1, G2, M1 à M10, F1 à F6) : une seule clé de développement et une seule écriture de la table signée et de la recherche de `slangc`, partagées avec l'outillage (§3.11) ; capacités exigées API par API (§3.4) ; bloc des données poussées et convention de liaison (§3.7) ; lecture des paquets par travail de fond (§3.10) ; essais rangés sous le garde `sealed-draw` (§12) ; questions et chemin de la première image alignés sur DEC-318 et `renderer.md` §14.1 ; **quatrième reprise le 2026-12-14**, après la quatrième lecture de conformité (M-1 à M-8, F-1 à F-12) : `dev.program.launch` pose la clé pour lancer l'éditeur, l'éditeur sans la clé privée, le moteur de référence qui vérifie le sceau (G-S9), aucune installation de `slangc` dans la CI, empreintes des sources importées et du texte généré |
| **Specs d'entrée** | `docs/specs/shaders-et-pipelines.md` (relue en entier le 2026-12-11, §17 compris) ; pour ce qu'elles demandent à ce système : `docs/specs/rhi.md`, `docs/specs/render-graph.md`, `docs/specs/presentation-et-latence.md` |
| **Études d'entrée** | `docs/references/etude-gpu-shaders.md` (§2.7, R7, B-GPU-7, B-GPU-8) ; `etude-editeur.md` (T-EDI-11) ; `etude-export-web.md` (T-WEB-10, T-WEB-12, T-WEB-13, T-NON-65) ; `etude-effets-visuels.md` (lancement indirect, noyaux communs, T-EFX-23) ; `etude-usages-hors-jeu.md` (configurateurs, film, production virtuelle) ; `trillion3d-export-web.md` |
| **Crates concernées** | `t3dd_shader` (couche 2, `kind = "module"` : module `shader`, hôtes `game` et `editor`, dans le jeu) ; `t3dd_shader_package` (**neuve**, couche 2, **sans `kind`** : une bibliothèque ordinaire, le seul format du paquet et la seule écriture de la table signée ; elle ne dépend pas de `t3dd_gpu`) ; `t3dd_shader_build` (**neuve**, couche 5, `kind = "tool"` : jamais dans un jeu, refusée dans le graphe d'un jeu par le contrôle `tool-in-game` déjà écrit ; son option `signing` tient la clé de développement, la signature, la lecture de `// t3dd-needs:` et la recherche de `slangc`, que l'outillage prend) ; l'outillage (`xtask/src/test_shaders.rs`, `xtask/src/commands/check.rs`, `xtask/Cargo.toml`), qui appelle ces écritures au lieu des siennes (§3.11) ; par demande à leurs designs : `t3dd_gpu` (les types de la forme d'un pipeline), `t3dd_render_graph`, `t3dd_process_transport` (`core.md`), la façade |
| **Designs dont celui-ci dépend** | `gpu.md` (VALIDÉ : §3.7, §3.14, §3.15, §12, §13.6 ; amendement 62, lignes 13 (b) et 16 (b) : la forme de la table signée et la clé de développement ; amendement 65, ligne 4 (c), sur la branche `lot/metal-pont-dessin`, pas encore dans `develop` : la convention de liaison), `render-graph.md` (VALIDÉ, DEC-314 : demande S1, §3.6, §12), `presentation.md` (VALIDÉ : §3.11, §3.13, §13.6, amendement 18), `ordonnanceur.md` (VALIDÉ : §3.3, §3.6, §3.12, §3.13), `core.md` (VALIDÉ ; amendement 74, `t3dd_process_transport` ; **amendement 86, `ModuleOpener::spawn_background`**, le travail de fond d'un module, validé, lot `core-travail-de-fond`), `workspace.md` (VALIDÉ ; amendements 49 et 50 : la clé de développement de la machine, la forme de la table, le garde `sealed-draw`), `renderer.md` (VALIDÉ par délégation, DEC-317 : §14.1, le chemin de la première image, DEC-316), `frame.md`, `reglages.md`, `commandes.md` |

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
3. **Aucun pipeline n'est créé après le chargement** (C-3 tel qu'il est promis aujourd'hui : le
   compteur de la couche GPU ne bouge pas, essai bloquant). Tout ce que le contenu, les niveaux de
   rendu et les réglages du jeu peuvent atteindre est préparé au chargement ; un cas que personne
   n'a déclaré dessine par la variante à branchements, sans rien créer. Pour un monde ouvert trop
   grand pour tout préparer d'un coup, la question 1 propose une autre lecture de C-3 ; le design
   tient sous les deux réponses.
4. **Moins de programmes et moins de pipelines** : chaque dimension de variation dit si elle crée
   un programme, une constante fixée à la création du pipeline ou un branchement ; un budget fait
   échouer la préparation du jeu s'il est dépassé ; les sommets sont lus par le shader.
5. **Les caches des trois systèmes sont alimentés à la préparation du jeu**, jamais par une
   session de jeu humaine ; rien n'est évincé par une minuterie.

**Le compilateur des shaders ne tourne jamais dans le jeu.** Slang et, au choix d'un projet, Rust
sont compilés à la préparation, par des programmes lancés à part par l'outil commun du moteur
(`t3dd_process_transport`) : un compilateur qui pend est arrêté avec tout ce qu'il a lancé, à son
échéance ; aucun fil du moteur ne l'attend ; aucun `unsafe` ; un compilateur qui plante n'emporte ni
le jeu ni l'éditeur.

**La validation.** Vous l'avez déléguée à l'agent qui conduit (DEC-318), après trois lectures de
conformité. Il tranche aussi cinq des huit choix du §13.4 (2, 3, 4, 6 et 8), chacun consigné.

**Ce qui reste à vous** (§13.4), trois choix, chacun avec ma recommandation :

- **la question 1, ce que compte C-3 dans un monde ouvert** : elle retirerait une promesse écrite.
  Aujourd'hui, C-3 compte toute création après le chargement, et le design le tient tel quel.
  Recommandé : ne compter que les créations « à la demande » et publier à part celles que le
  chargement progressif fait d'avance ; cela change le brief de P2, la règle des critères et
  `gpu.md`, donc seulement si vous le dites ;
- **la question 5, les shaders écrits en Rust** : leur outil a besoin d'une version « de nuit » du
  compilateur, ce que DEC-212 ne permet aujourd'hui que pour l'export web ;
- **la question 7, DXC**, le compilateur de Microsoft vers Direct3D 12 : sa licence est permissive
  mais absente de la liste blanche.

**Les lots** (§14) : neuf lots de ce design (dont un seulement si la question 1 est tranchée (a)),
plus un banc qui peut partir tout de suite (`bench-prep-shaders-metal`, B-GPU-8 : le choix mesuré
de la chaîne vers Metal, parmi les chaînes dont l'outil est admis). Sur le chemin de la première image
3D (DEC-316, §14.1 de `renderer.md`) : `gpu-L6` (les types d'un pipeline), puis `shader-L1` (le
module du jeu), puis `shader-build-L1` (la chaîne Slang ; sa part vers Direct3D 12 attend la
question 7). Ils partent dès la validation de ce design par l'agent qui conduit.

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
- La **préparation au chargement** de tout pipeline que le jeu peut atteindre (S1 de
  `render-graph.md`, C-3, EX-1), les plus longs d'abord, à la largeur que chaque API permet.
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
- Les **compilateurs lancés** par l'outil commun du moteur, `t3dd_process_transport` (`core.md`
  amendement 74, une seule écriture, DEC-072) : arbre entier arrêté, fin attendue sans sondage.
- Tout pilotable (`shader.*`, `shader_build.*`), tout réglable ; un module (`shader`) et un outil
  (`shader_build`).

**Non-objectifs.**

| Ce qui n'est pas ici | Où |
|----------------------|----|
| Les types de la forme d'un pipeline (`PipelineDesc`, `PipelineKind`, `FixedState`, `TargetShape`, `PipelineReads`, `ConstantValue`, `PieceUse`), l'objet natif, ses états, le compteur C-3, le cache du pilote, le sceau | `gpu.md` (VALIDÉ), livrés par `gpu-L6` (demande G-S3) ; ce design les **remplit** |
| Le contenu des passes et leurs shaders | `renderer.md` (P3) et les designs de rendu ; ils déclarent leurs recettes ici |
| Le graphe de matière et sa traduction en source | le design des matières (P3), la préparation des assets (P4) ; Q-8 est cadrée au §2 |
| La passe finale de sortie (tonalité, gamut) | contrat : `presentation.md` §3.13 ; contenu : `image-finale.md` (P3c) ; compilation et variantes : ici |
| Les pipelines de rayons et les graphes de travail | la forme de leurs paquets est prévue ; leur préparation s'écrit avec P3c et P10 |
| La surveillance générale des fichiers | P4 (`io-et-streaming.md`) ; en P2, le service de compilation surveille ses seules sources, par `notify` (§3.12), la même bibliothèque que P4 est invité à reprendre (§13.6) |
| La compilation d'un graphe d'effet en source | le design des effets (P6b, T-EFX-23) ; la source qu'il produit devient une recette ici (§8) |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Zéro création après le chargement** au défaut (C-3 tel qu'il est promis), et **aucun dessin qui attend** dans tous les cas : un cas imprévu dessine par la variante à branchements, la même image (Unreal : traduction de la liste retardée, ou objet retardé ; repli « uniforme » limité à trois familles) | SHD-F2, SHD-F3, SHD-F4, SHD-F21, CL-1, CL-2 | C-3, `bench/pipelines-chargement` ; `bench/pipelines-imprevus` : 100 cas imprévus injectés, aucune image au-delà de la période + 0,5 ms qui leur soit due, image égale à la variante spécialisée (tolérance `shader.check.branching_tolerance`) |
| **Une seule source** pour préparer et pour dessiner : aucun « collecteur » ; un écart de cibles entre une passe et son pipeline est **refusé et nommé** à la compilation du graphe (Unreal : préparation inutile en silence, à un champ près) | SHD-F16, CL-11, CL-12, EX-13 | essais `target_mismatch_is_refused_at_graph_compile` (`render_graph`), `prepared_key_is_the_drawn_key` |
| **Moins de pipelines par scène** : pas de disposition des sommets, états dynamiques hors de la clé là où l'API les porte, axes « constante » au lieu de « programme » quand la mesure le permet ; nombre publié par scène et par API | SHD-F1, §17.3 (de 10 à 16 demandes par matière × famille de géométrie) | `bench/pipelines-chargement` sur les scènes `cmp-*` (P3) ; seuil proposé : au plus la moitié du compte d'Unreal lu par sa statistique, scène par scène (lancé par le mainteneur, DEC-068) |
| **Caches alimentés à la préparation**, distribuables : archive de Metal par famille de carte (Unreal : moissonnée à la main, pour un seul GPU) ; une mise à jour du pilote recompile **au chargement suivant** ; aucune éviction par minuterie | SHD-F7, SHD-F8, SHD-F9, SHD-F14, CL-8, CL-10, CL-15 | `bench/pipelines-chargement` à froid, avec cache, avec archive ; essais `driver_change_recompiles_at_next_load_only`, `pipelines_stay_resident_by_default` (et, sous la lecture (a), `release_after_unload_by_use_not_by_timer`) |
| **Rechargement à chaud** sans relancer, l'ancien pipeline affiché jusqu'au nouveau, l'erreur rattachée à sa ligne, l'éditeur fluide pendant ce temps (Unreal : matière par défaut affichée, cascades de compilations) | SHD-F5, CL-9, EX-9 | `bench/shader-rechargement` : de l'enregistrement au pipeline prêt (proposé : médiane ≤ 250 ms pour un shader de matière simple) ; temps d'image de l'éditeur pendant 20 compilations (p99 ≤ sa période) |
| **Un compilateur qui pend ne bloque rien** : arrêté avec tous ses descendants à son échéance, l'erreur nommée, le reste de la préparation continue (Unreal : processus ouvriers de compilation pendant le développement, que la spec ne dit pas arrêtés avec leurs descendants) | SHD-F5 | essai `hung_compiler_tree_stopped_at_deadline` |

**C-10 et C-11.** **C-10** : aucun dessin ne reste sur la variante à branchements au-delà du
chargement suivant, et les bancs de C-10 n'en admettent aucun ; le dessin pose un pipeline par son identifiant, sans recherche par empreinte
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
| EX-14 création Metal hors de tout fil critique, durée mesurée | spec §14 | §3.8 (compilateur de Metal 4 asynchrone ; sous Metal 3, création par fonction de fin et compilation concurrente maximale, demande G-S8) ; durée dans `gpu.pipeline.list` (§9) |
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
| Q-2 pipeline imprévu | spec §14 | jamais d'attente : variante à branchements, compté une fois par cas, capté, versé à l'inventaire et préparé au chargement suivant ; rien n'est créé après le chargement au défaut (§3.8, §3.9) |
| Q-3 spécialisation tardive jusqu'où | spec §14, §17.1 | axe « constante » par défaut quand il ne change pas l'interface, sous réserve de la mesure par plateforme (`bench/shader-variantes`) |
| Q-4 durée de démarrage acceptable | spec §14 | avec cache ou archive : proposé ≤ 1 s pour 2 000 pipelines sur la machine de mesure ; à froid : mesuré et publié, **à un worker et à tous**, avec progression ; la largeur dépend de l'API (§3.8) ; les plus longs d'abord |
| Q-5 mise à jour du pilote | spec §14 | `DriverIdentity` change, recompilation au chargement suivant, jamais en jeu ; les archives gardent la forme intermédiaire, qu'Apple recompile quand le système invalide les binaires ([Metal binary archives](https://developer.apple.com/documentation/metal/metal-binary-archives)) |
| Q-6 archive de Metal | spec §14 | produite à la préparation à partir de l'inventaire, binaires pour les familles de la cible de déploiement plus la forme intermédiaire ; scellée ; lue en premier (§3.10) |
| Q-7 forme intermédiaire et outils | spec §14 | SPIR-V, DXIL, bibliothèque Metal, plus notre réflexion ; outils lancés à part (§10) |
| Q-8 graphe de matière | spec §14 | une matière est une recette : paramètres en « branchement », interrupteurs statiques en « constante », structure en « programme » ; budget appliqué (§3.5) |
| Q-9 un seul mode bindless | spec §14 | oui (`gpu.md` §3.7) ; liaison bornée à l'export web |
| Q-10 pipelines résidents, éviction | spec §14 | au défaut, tout l'inventaire du jeu, préparé à la première porte, reste résident jusqu'à l'arrêt du module (le recréer serait une création après le chargement) ; sous la lecture (a) de la question 1, ceux du contenu chargé, rendus quand plus aucun contenu ne les demande ; jamais de minuterie d'inactivité (§3.8) |
| Q-11 repli pour tous les dessins | spec §14, §17.2 | oui ; le bindless retire la contrainte « toutes les ressources liées » |
| Q-12 constantes de spécialisation | spec §14, §17.1 | oui sous Vulkan et Metal ; sous Direct3D 12, développé à la préparation pour les seules valeurs inscrites (§3.5) |

### Ce que les autres designs demandent à celui-ci

| Demande | Source | Réponse |
|---------|--------|---------|
| **S1** : préparer au chargement les pipelines de chaque forme (la liste est donnée par le module) ; donner la réflexion ; variantes de la passe de copie de `present` | `render-graph.md` §3.6 et §13.6 | **tenue telle qu'elle est écrite** : la liste des pipelines que tient chaque forme compilée (celle que `graphe-L1` écrit) est remise à `ShaderSystem::admit_shape` au chargement, qui la fait entrer dans la porte (§3.8) ; §3.7 (`PipelineReads` remis à `gpu`) ; la passe de copie de `present` n'a pas de shader (§3.14) |
| artefacts par API et réflexion à `create_pipeline`, compilés contre `gpu.push_data_bytes` | `gpu.md` §13.6 | §3.4, §3.7 |
| politique d'un pipeline non prêt, inventaire, cache, préchauffage, commandes du domaine `shader`, morceaux | `gpu.md` §13.6 | §3.6, §3.8, §3.9, §3.10, §3.15, §9 |
| noyaux de `t3dd_gpu_kernels` | `gpu.md` §3.15 | §3.14 |
| artefacts scellés, table des empreintes et capacités exigées, signature hors du jeu | `gpu.md` §3.14 | §3.4 (d'où viennent les capacités, API par API), §3.10, §3.11 |
| signer par **la même paire de développement de la machine** que l'outillage, et **poser la clé publique** pour les builds de développement de l'éditeur et des exemples | `gpu.md` amendement 62 ligne 16 (b), `workspace.md` amendement 49 point 8 | §3.11 (une seule écriture de la clé, partagée avec l'outillage ; la clé posée par la commande de l'outillage `dev.program.launch`, dans l'environnement de l'enfant seul) |
| reprendre la forme de la table signée, et en déplacer l'écrivain dans la crate du format des paquets | `gpu.md` amendement 62 ligne 13 (b), `workspace.md` amendement 50 point 5 | §3.10 (la forme, telle quelle), §3.11, lot `shader-build-L1` |
| reprendre ou remplacer la ligne `// t3dd-needs:` | `workspace.md` amendement 50 point 6 | §3.4 (reprise : la seule déclaration à la main, lue par une seule écriture) |
| la convention de liaison : ressources 0, échantillonneurs 1, données poussées 2 | `gpu.md` amendement 65 ligne 4 (c) | §3.7 (le bloc des données poussées) |
| variantes de la passe finale et noyau du verrou, au chargement | `presentation.md` §13.6, `P2-lots.md` | §3.14 |
| pipelines de l'interface | `interface-de-jeu.md` §13.6 point 15 | §3.14 |
| noyau de durée réglée, marque `development` | `mires.md` | §3.14 |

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

### 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14)

**Des processus lancés par l'outil commun du moteur, jamais attendus par un worker.** Lancer un
programme, arrêter tout ce qu'il a lancé, attendre sa fin sans sonder : le moteur l'a déjà écrit une
fois, dans `t3dd_process_transport` (`core.md` amendement 74, fusionné ; `kind = "tool"`, comme
`t3dd_shader_build`). Ce design **le reprend** (DEC-072) et n'écrit ni lancement, ni attente, ni arrêt :

- **l'arbre entier** : chaque compilateur (`slangc`, `cargo gpu`, `spirv-cross`, `spirv-val`, `metal`,
  `metal-tt`, l'outil SODB) part dans un groupe à lui sous Unix (`process_group(0)`), dans un objet de
  tâche sous Windows (`process-wrap`) ; à sa fin, à son échéance ou à une annulation, **tout l'arbre**
  reçoit le dernier signal (`kill_process_group`, `JobObjectHandle::terminate`) ; sans groupe ni tâche,
  rien n'est lancé (`core.md` amendement 74, point 7) ;
- **la fin attendue sans sondage** : par l'attente sans récolte de la crate (`waitid` avec `EXITED` et
  `NOWAIT` sous Unix, l'attente de la poignée du chef sous Windows ; point 5), sur un fil d'attente
  dédié de la crate, jamais sur un worker de l'ordonnanceur ; la fin est remise au service par un
  réveil (`ServiceWaker`), et `BuildJob::advance` la lit au point de service suivant ;
- **les sorties dans des fichiers** créés par `File::create_new` (aucun tube : aucun programme n'attend
  qu'on le lise, et aucun tenant hérité ne retient une fin, la course de macOS du point 1 (c)) ;
- **une échéance par travail** (`shader_build.job.deadline_ms`) : un compilateur qui pend est arrêté
  avec tout son arbre à son échéance, le travail échoue en le disant (`shader_build.job_timed_out`,
  avec le réglage qui l'a fixée), les autres travaux continuent. Essai
  `hung_compiler_tree_stopped_at_deadline` : un faux compilateur qui lance un enfant puis dort ; à
  l'échéance, ni lui ni son enfant ne vivent, l'issue est `TimedOut`, aucun worker n'a été tenu.

**Ce que la surface publique de la crate n'offre pas encore, et qui se demande à `core.md`.**
L'amendement 74 n'ouvre que deux choses : le transport d'un **fournisseur de commandes**
(`ChildTransport`, qui implémente `ProviderTransport` : il lance `<programme> call <nom> --args …` et lit
une enveloppe) et l'attente sans récolte (`wait_for_end_unreaped`) ; l'arbre, les fils et l'échéance
sont privés. Un compilateur n'est pas un fournisseur de commandes : il a ses propres arguments, et
plusieurs tournent ensemble. **Demande à `core.md`** (§13.6) : ouvrir dans `t3dd_process_transport`,
sous une option `runs`, une surface de **lancements ponctuels** (`ToolRuns`, esquissée au §4), qui
reprend **les mêmes** modules privés de l'arbre et de l'attente (aucune seconde écriture) : lancer un
programme quelconque avec ses arguments, dans un dossier, ses deux sorties dans deux fichiers ; au plus
`max_in_flight` à la fois (au-delà, refus `Busy`, aussitôt, sans attente) ; un fil d'attente par
lancement en vol, né à la demande et gardé endormi ensuite ; échéance, annulation, arrêt de l'arbre et
récolte comme pour un appel ; la fin remise par `ServiceWaker`, lue par `take_ended`. Rien n'est
retiré de l'amendement 74. Le nombre de lancements vivants est borné par `shader_build.max_processes`
(défaut au §9). C'est aussi la réponse de DEC-083 : aucune bibliothèque C++ liée, aucun `unsafe` chez
nous (la crate n'en a pas : `rustix` et `process-wrap` offrent des fonctions sûres), et un compilateur
qui plante fait échouer un travail, pas l'éditeur.

**Clé d'un travail (EX-4)** : un `t3dd_collections::ContentHash`, fait en morceaux par
`ContentHasher` sans allocation, de la fermeture des sources (chaque module importé, ses octets),
de l'entrée, de l'étage, de la cible et du profil, des options, des valeurs d'axes développées, de
l'identité du compilateur (empreinte de l'exécutable, version) et de la version de notre format.
Aucune date, aucun chemin absolu. **Cache des travaux (EX-5)** : dossier adressé par contenu
(`shader_build.job_cache.dir`, plus un dossier partagé en lecture en option). **Indépendance de
l'ordre** : le paquet est assemblé dans l'ordre des clés (`same_sources_same_package_bytes`, travaux
lancés dans deux ordres).

**Validation** : `spirv-val` ; validateur interne de DXC, désormais toujours employé
([NuGet, à partir de 1.9.2602 ; dernière lue : 1.10.2611](https://www.nuget.org/packages/microsoft.direct3d.dxc)) ;
bibliothèque Metal compilée par l'outil d'Apple.

**Signature, clé, recherche de `slangc` : une seule écriture, partagée avec l'outillage (G1, G2, M2).**
L'outillage du dépôt scelle déjà les shaders d'essai (`dev.test_shaders.generate`, `workspace.md`
amendements 49 et 50, dans `xtask/src/test_shaders.rs`) : il tire la clé de développement de la
machine, écrit la table, signe, lit `// t3dd-needs:` et cherche `slangc`. Ce design ne réécrit rien de
cela : **`shader-build-L1` déplace ces écritures dans `t3dd_shader_build`, sous son option `signing`, et
l'outillage les appelle** ; la forme de la table va, elle, dans `t3dd_shader_package`, sous son option
`write` (§3.10).

| Ce qui est partagé | Où il vit après `shader-build-L1` | D'où il vient | Ce qu'il fait |
|--------------------|-----------------------------------|---------------|---------------|
| la clé de développement de la machine | `t3dd_shader_build::signing::machine_key`, `development_public_key` | `machine_key`, `development_public_key`, `seed_path`, `read_seed`, `publish_seed` et leurs aides de `xtask/src/test_shaders.rs` | lit, ou tire une fois, la graine `t3dd/dev-shader-key/seed` sous le dossier de données de la personne (`os.user_data_dir`, `t3dd_user_folders`) ; `create_new` puis lien dur, droits `0700` et `0600`, refus d'une clé aux droits larges : **le même comportement** que l'amendement 49 point 3 et l'amendement 50 points 2 et 13 ; seul le type d'erreur change (`SigningError`, au lieu de l'erreur de l'outillage) |
| la signature | `t3dd_shader_build::signing::sign` | `sign` de l'outillage | Ed25519 de `ed25519-compact`, sans bruit (RFC 8032) |
| la forme de la table | `t3dd_shader_package::signed_table_bytes` (option `write`), `SIGNED_TABLE_VERSION` | `table_bytes`, `TABLE_VERSION` de l'outillage | §3.10 ; erreur propre, `SignedTableError` |
| la lecture de `// t3dd-needs:` | `t3dd_shader_build::signing::needs_of` | `needs_of` de l'outillage | §3.4 |
| la recherche de `slangc` | `t3dd_shader_build::signing::find_slangc`, `SLANGC_VARIABLE` | `find_slangc`, `SLANGC_VARIABLE` de l'outillage | **un seul ordre** : le réglage de l'appelant (`dev.test_shaders.slangc` pour l'outillage, `shader_build.tools.slangc` pour l'outil : la fonction reçoit sa valeur et son nom), puis la variable `T3DD_SLANGC`, puis le chemin du système ; un chemin relatif se lit depuis la racine du dépôt ; un chemin nommé qui n'est pas un fichier est une erreur, seul un `slangc` que rien ne nomme et que le chemin n'a pas est une raison de ne rien compiler |
| la lecture de la version de `slangc` | `t3dd_shader_build::signing::slangc_version_of(output)`, `version_numbers`, `VERSION_NUMBERS` : **la lecture seule**, une fonction pure sur la sortie de `slangc -v` (sa première ligne non vide, sur l'une ou l'autre sortie) | la part « lecture » de `slangc_version` et `version_numbers` de l'outillage | **le lancement de `slangc -v` n'est pas partagé** : dans l'outil, il passe par `ToolRuns` comme tout compilateur (échéance, arbre arrêté, fin sans sondage) ; dans l'outillage, il reste à son lancement à lui (`xtask/src/process.rs`, celui qui lance déjà `slangc` pour compiler), hors de toute image, dans un processus d'outillage. Ainsi l'option `signing` ne lance aucun processus et ne tire pas `ToolRuns` dans l'outillage |
| la recherche d'un programme dans le chemin du système | `t3dd_process_transport::programs_on_path` (demande à `core.md`, §13.6, lot `core-lancements-ponctuels`) | `programs_on_path` de `xtask/src/commands/check.rs`, qui y cherche aussi `bash` (`script_shell`) | une seule écriture, que l'outillage et l'outil appellent ; **c'est `core-lancements-ponctuels` qui la déplace**, qui touche `check.rs`, et qui fait de `t3dd_process_transport` une dépendance de l'outillage **pour toutes les cibles** (elle ne l'est aujourd'hui que sous `cfg(unix)`, alors que `script_shell` cherche `bash` aussi sous Windows) |

**Ce que l'outillage garde** : ses réglages, la liste des sources, le lancement de `slangc` (vers
`metallib`, et `-v`), l'empreinte `made-from`, le verrou, la mise en place, `shell_exports` et sa
citation pour un shell (`bench_runner::quote`, la seule citation du dépôt, dans
`bench/shared/src/lib.rs`, que rien ne déplace), et **la forme en dossier du paquet d'essai**
(`<nom>.metallib` par source, `table`, `signature`, `made-from`, amendement 50 point 5), **inchangée** :
les essais scellés de `metal-pont-dessin` (et de `metal-dessin`) la lisent par `T3DD_TEST_SHADERS`, et
rien ne les oblige à lire le format `rkyv`. **Les fichiers de l'outillage que touche `shader-build-L1`** :
`xtask/src/test_shaders.rs` (les fonctions déplacées remplacées par des appels), `xtask/Cargo.toml`
(`t3dd_shader_build` avec `default-features = false, features = ["signing"]`, `t3dd_shader_package`
avec `features = ["write"]` ; la ligne `ed25519-compact` de l'outillage retirée, la dépendance passant
par `t3dd_shader_build`) et `Cargo.lock` ; **pas** `xtask/src/commands/check.rs`, qui est à
`core-lancements-ponctuels`. `xtask/Cargo.toml` et `Cargo.lock` sont touchés par les deux lots, l'un
après l'autre (`core-lancements-ponctuels` d'abord), chacun par exception dite à son départ.
`xtask/src/test_shaders.rs` garde, sous les mêmes noms et les mêmes signatures, **de fines enveloppes
qui traduisent `SigningError` en erreur de l'outillage** (`machine_key`, `development_public_key`,
`SLANGC_VARIABLE`, `version_numbers`, `VERSION_NUMBERS`, et `hex`, qui reste une fonction de l'outillage
sur `t3dd_base::write_hex`) : `xtask/src/shipped_build.rs` et `xtask/src/commands/test_shaders.rs` ne
changent pas. Les essais de l'outillage (`seal_*`, `shipped_build_refuses_the_development_key`) y
restent et doivent passer sans changement : c'est la preuve que le comportement n'a pas bougé. Les deux
crates ajoutent les essais propres à ce qu'elles reçoivent (`machine_key_is_the_one_of_the_tooling`
dans `t3dd_shader_build`, `signed_table_form_is_unchanged` dans `t3dd_shader_package`, §12).

**Qui tient la clé privée.** Seuls trois processus prennent l'option `signing` : **l'outil `t3dd`**
(préparation d'un jeu), **le service du rechargement** (`shader_build.service.run`, §3.12) et
**l'outillage**. **L'éditeur prend `t3dd_shader_build` sans `signing`** : il lit l'état, les variantes
et les budgets, et **toute compilation qu'il demande** (`shader_build.run`, `shader_build.check`, un
rechargement) **tourne dans le processus du service**, à part (`gpu.md` §3.14 : « le service de
compilation, un processus à part qui détient la clé de développement »). Le domaine `shader_build` de
l'éditeur est servi par ce processus comme un fournisseur de commandes, par le transport commun
(`t3dd_process_transport`, `ChildTransport`, `core.md` amendement 74) ; si le service ne tourne pas, la
commande le lance d'abord (`shader_build.service.run`). La clé privée n'entre jamais dans le processus
de l'éditeur, et un compilateur qui plante n'emporte que le service.

**Quelle clé signe.** Profil de développement : **la clé de la machine**, celle de l'outillage, la même
paire (`gpu.md` amendement 62 ligne 16 (b)). Profil de livraison : la graine que nomme le réglage
`shader_build.key.release_seed` (un fichier de la machine de préparation, jamais dans le dépôt, mêmes
droits exigés) ; vide, une préparation de livraison est refusée (`shader_build.release_key_missing`),
jamais signée par la clé de développement. `BuildRequest` ne porte aucun chemin de clé : la clé suit le
profil. `dev.shipped_build.check` refuse déjà un jeu livré qui ferait confiance à la clé de
développement (amendement 49 point 7). **`shader_build.key.create`** (§9) lit ou tire la clé de la
machine par `machine_key`, la même fonction que l'outillage : jamais une seconde graine, jamais un
remplacement.

**Qui pose `T3DD_GPU_SHADER_TRUST_KEY` pour lancer l'éditeur ou un exemple (M-3, forme (a)).**
L'outillage, par **une commande neuve, `dev.program.launch`**, qui lance elle-même
`cargo run -p <paquet> [args]` avec la clé publique de la machine **dans l'environnement de l'enfant
seul** (`std::process::Command::env`, qui « inserts or updates an explicit environment variable
mapping » pour le processus lancé, sans toucher celui de l'appelant : [Rust,
`Command::env`](https://doc.rust-lang.org/std/process/struct.Command.html#method.env)). Elle prend **la
même clé** que `tools/check.sh`, par **la même fonction** qui lit ou tire la graine (`machine_key`,
option `signing`). Elle **ne compile aucun shader d'essai**, n'a besoin ni d'`eval` ni d'`export`, et
marche à l'identique sous macOS, Linux et Windows. Esquisse de sa ligne de la table des commandes de
l'outillage : arguments `package` (texte, un paquet du dépôt qui a un exécutable), `args` (liste,
transmise telle quelle), `profile` (`dev` au défaut ; `release` refusé, `dev.program.release_refused` :
un livré ne fait jamais confiance à la clé de développement) ; résultat : le statut de fin de l'enfant,
la clé publique posée ; classe `external` (elle lance un programme) ; destructrice : non ; codes
`dev.program.key_unreadable` (la graine refusée, comme pour le sceau), `dev.program.launch_failed`.
L'enfant tourne au premier plan, ses sorties sur celles de la commande ; un arrêt de la commande
l'arrête avec son arbre, par `t3dd_process_transport`. Rien n'entre dans `.cargo/config.toml` (la clé y
serait donnée aussi au livré) ; comme la clé est celle des étapes de `tools/check.sh`, un lancement
après le contrôle ne reconstruit pas la frontière (amendement 50 point 8). Sans elle, un `cargo run`
nu ne crée aucun pipeline et le dit (`gpu.md` amendement 62 ligne 16 (b)). Le service du rechargement
signe par la même clé : l'éditeur ainsi lancé accepte ses paquets. **État de l'art du choix** : c'est
la pratique des chaînes qui signent en développement. Android Studio, à la première exécution,
« automatically creates the debug keystore and certificate in `$HOME/.android/debug.keystore` », signe
de lui-même chaque build de débogage avec ce certificat propre à la machine, et ce certificat « is
insecure by design », refusé des magasins ([Android, *Sign your app*](https://developer.android.com/studio/publish/app-signing),
lu le 2026-12-14) : une clé par machine, tirée une fois, posée par l'outil qui lance, jamais livrée ;
Apple fait de même avec un certificat de développement par machine (`workspace.md` amendement 49
point 11). Notre forme ajoute ce qu'aucune des deux ne dit : la clé n'est jamais dans un fichier de
configuration du projet ni dans l'environnement du terminal, seulement dans celui du programme lancé.
**Demandes** (§13.6) : à `workspace.md`, la commande et le remplacement de la phrase de l'amendement 49
point 8 ; à `gpu.md`, une note jumelle à son amendement 62 ligne 16 (b).

**Ce que Slang offre de plus, à mesurer** : la spécialisation à l'édition de liens et les modules
précompilés retirent l'analyse répétée des modules communs ; le guide de Slang les présente
([dépôt de Slang](https://github.com/shader-slang/slang/blob/master/docs/user-guide/10-link-time-specialization.md))
et sa page de maturité les classe « expérimentaux » : `bench/shader-compilation` les essaie.

**Règle de bascule vers la bibliothèque de Slang (DEC-311, DEC-130 ; la voie la plus rapide l'emporte).** `04-stack-imposee.md`
nomme la liaison `shader-slang` 0.1 ; ce design lance `slangc` (écart au §13.1). La voie la plus
rapide au-delà du bruit est prise : si `bench/shader-compilation` montre la bibliothèque en processus
plus rapide au-delà du bruit (temps de préparation, ou latence du rechargement), elle est prise, par
une crate-frontière dédiée, **dans le seul processus du service de compilation et de l'outil**, jamais
dans l'éditeur ni le jeu ; l'isolation est pesée : un plantage du compilateur n'emporte alors que ce
processus. Sinon le lancement reste.

### 3.12 Le rechargement à chaud (EX-9, EX-17, T-EDI-11, T-GPU-13, D10)

Le **service de compilation** (`shader_build.service.run`) tourne dans son propre processus, signe
par la clé de développement de la machine (lue par `machine_key`, §3.11), et **surveille** les sources
de la fermeture des shaders chargés par
**`notify` 9.0.0** (CC0-1.0, chaîne contrôlée au §10, téléchargement permis par DEC-317) : FSEvents sous
macOS (option par défaut `macos_fsevent`), inotify sous Linux, `ReadDirectoryChangesW` sous Windows.
**Pourquoi pas la relève des dates toutes les 100 ms** (le choix du premier brouillon) : la relève
coûte même quand rien ne change (D16), et elle ajoute en moyenne une demi-période, 50 ms, au délai
« enregistré → pipeline prêt » dont le banc vise une médiane de 250 ms ; la surveillance du système ne
coûte rien au repos et prévient en quelques millisecondes. **Comment il est employé**, sur les conseils
de sa documentation ([docs.rs, notify 9.0.0](https://docs.rs/notify/9.0.0/notify/)) : on surveille le
**dossier parent** de chaque source, sans descendre (`RecursiveMode::NonRecursive`), et l'on filtre par
chemin, parce qu'un éditeur qui **remplace** le fichier à l'enregistrement (écrire à côté, puis
renommer) ferait perdre la surveillance d'un fichier seul sous inotify ; un événement n'est qu'un
indice : le service relit l'empreinte du fichier (`ContentHash`) et ne recompile que si elle a changé ; les
événements d'un même fichier arrivés en moins de `shader_build.service.settle_ms` sont fondus en un.
Le gestionnaire de `notify` ne fait que déposer le chemin dans une file bornée et réveiller le service
(aucun travail sur le fil de `notify`). **Repli** : sur un disque réseau, où « les systèmes de fichiers
montés comme NFS peuvent n'émettre aucun événement » (même page), la surveillance native échoue ou se
tait ; le service le dit (`shader_build.service.watch_fallback`) et passe au `PollWatcher` de `notify`,
à la période `shader_build.service.fallback_poll_ms`, avec comparaison des contenus. **La surveillance
générale** de P4 (`io-et-streaming.md`, T-IO-11) est invitée à reprendre la même bibliothèque, et ce
service passera alors par elle (§13.6, une seule écriture).
À un changement : recompilation des seuls points d'entrée touchés, paquet d'un artefact signé, écrit
dans le dossier de développement, puis `shader.package.reload` envoyé au jeu ou à l'éditeur par le
lien. Côté jeu, `shader` crée le nouveau pipeline en fond et le **substitue sous le même
`PipelineId`** quand il est prêt (G-S1). **Sous Vulkan**, quand `VK_EXT_shader_object` est lu, le
rechargement passe par des **objets de shader** (`shader.reload.vulkan_shader_objects`, défaut `auto`)
: plus de pipeline à créer pour itérer ; c'est l'usage que T-GPU-13 leur réserve. Une erreur ne
remplace rien : `shader.reload.failed` porte fichier, ligne, message. Aucun service dans un jeu livré
(EX-17). Le temps d'image de l'éditeur pendant N compilations est mesuré (`bench/shader-rechargement`).

### 3.13 Compteurs, événements (EX-10)

Par appareil : pipelines demandés, prêts, en échec, par besoin (`ForLoad`, `Ahead`, `Reconfigure`,
`OnDemand`) et, sous la lecture (a) de la question 1 seulement, par cause de `gpu` (`load`, `ahead`,
`reconfigure`, `on_demand`, `reload`, G-S4) ; créés après le chargement (le compteur de `gpu`, relu) ;
cas imprévus distincts et usages en repli ; dépôts perdus ;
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

**La passe de copie de `present` n'a pas de shader.** S1 demande de « compiler au chargement les
variantes de la passe de copie de `present` » ; cette passe est une **commande de copie** de la couche
GPU (`presentation.md` amendement 18, la copie rangée par la réalisation, `gpu.md` amendement 17) :
aucun pipeline, rien à préparer. Ce que `present` dessine avec un shader, c'est sa passe finale
composée (première ligne du tableau), préparée à la porte comme tout pipeline.

### 3.15 Pipelines en morceaux (T-GPU-13)

Là où la capacité est lue, une recette se compile en deux morceaux (avant rastérisation, fragment).
Au chargement, des recettes qui partagent un morceau ne le compilent qu'une fois ; avec
`fast_link`, un cas imprévu se lie sans compiler de code. Vulkan : la liaison rapide doit coûter à peu
près l'enregistrement d'une commande quand `graphicsPipelineLibraryFastLinking` est vrai
([proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html)) ;
le pipeline du chargement est lié **optimisé**. Direct3D 12 : programmes partiels, seul le mélange se
lie tard, les formats de cibles sont dans le morceau fragment
([spécification](https://microsoft.github.io/DirectX-Specs/d3d/PartialGraphicsPrograms.html),
[billet du 2026-05-27](https://devblogs.microsoft.com/directx/partial-graphics-programs/)) ; AMD RX
7000 et 9000, les autres fabricants « dans un pilote à venir » ; `gpu.md` les dit « annoncés, non
établis » : demande de mise à jour de sa capacité (G-S7). Metal 4 : pipeline non spécialisé puis
spécialisé, correspondance des sorties des attachements
([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)).
`shader.pieces.mode` (`auto`, `whole`, `pieces`) ; B-GPU-7 décide `auto` au-delà du bruit (DEC-130).

### 3.16 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Tout se lit au démarrage. **Deux cœurs** : sous Vulkan et Direct3D 12, la porte prépare sur le seul
worker de service (sur deux si l'amendement demandé à `ordonnanceur.md` est un jour écrit) ; sous
Metal 4 et Metal 3 le système répartit de toute façon ; les archives et le cache du pilote y pèsent le plus ; le temps à froid à un
worker est publié. **PC de seize cœurs d'un seul niveau** : sans l'amendement, un seul worker de
service crée sous Vulkan et Direct3D 12 (publié par le banc à un worker) ; avec lui, seize pendant
l'écran de chargement. **Grosse
machine** : la préparation monte avec les workers ; chaque appareil a son jeu de pipelines,
l'inventaire est commun ; le second GPU ne prépare que ce qui tourne chez lui. **Écran à haute
cadence** : aucune création en jeu au défaut ; sous la lecture (a), les créations d'avance sont
bornées par seconde.

### 3.17 Hors du jeu : configurateurs, film, production virtuelle

| Usage | Ce qui change | Politiques par défaut de l'hôte ou du profil |
|-------|---------------|----------------------------------------------|
| **Configurateur** (voitures, meubles, architecture) | toutes les options du catalogue sont connues : **toutes leurs variantes entrent dans l'inventaire** et dans la porte de chargement ; un choix de l'utilisateur ne crée jamais de pipeline | `after_load.policy = never` ; tout le catalogue à la porte ; sous la lecture (a) de la question 1, `after_load.creations = ahead` pour un catalogue trop grand, découpé par gamme |
| **Film et rendu hors temps réel** (rendu image par image vers des fichiers) | la régularité ne compte pas, la qualité si : une image ne doit jamais sortir en repli | `after_load.policy = wait_offline` : la sortie attend la variante spécialisée avant de rendre une image ; permis seulement quand l'horloge de la sortie est hors temps réel (`frame.md`, source d'horloge extérieure) ; refusé sinon (`shader.policy_needs_offline_clock`) |
| **Production virtuelle** (écrans LED, caméra suivie, en direct) | une saccade est visible à l'écran du plateau : même exigence que le jeu | `never` ; les reconfigurations préparées hors du direct par `shader.prepare.run` ; toute variante d'une scène de tournage dans l'inventaire |

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates. Les types de la forme d'un
pipeline sont ceux de `gpu` (§3.4).

```rust
// t3dd_shader_package — no kind: an ordinary library; the one format of a package
pub struct PackageBytes { /* bytes read whole from a file, aligned for rkyv; owned */ }
pub struct PackageView<'p> { /* checked archived view: header, signed table, artifacts, interfaces, recipes, inventory, archives */ }
pub fn read_package(bytes: &PackageBytes) -> Result<PackageView<'_>, PackageError>;   // rkyv byte check, once
pub const PACKAGE_FORMAT_VERSION: u32;
pub enum PackageError { /* each with its code, shader.* */ }
pub const SIGNED_TABLE_VERSION: u32;                                                        // 1, read by the boundaries too
// option `write` only (t3dd_shader_build, the tooling; never the game nor the module): the one writing of
// the signed table (§3.10), moved from the tooling by shader-build-L1, in src/signed_table.rs; no signing here
pub struct SignedTableEntry<'a> { pub hash: ContentHash, pub needs: &'a [&'a str] }
pub enum SignedTableError { TooManyEntries, TooManyNeeds, NeedTooLong }                  // its own codes, shader_build.*
pub fn signed_table_bytes(entries: &[SignedTableEntry<'_>]) -> Result<Vec<u8>, SignedTableError>;

// t3dd_shader — kind = "module", module `shader` (game, editor hosts)
pub struct ShaderSystem { /* packages, recipes, per device: variant tables, load gates, known-miss set, owner counts, stats */ }
define_handle! { pub struct RecipeId; }
define_handle! { pub struct PackageId; }
pub struct OwnerKey(pub u64);                     // who holds pipelines: a compiled shape, an asset, an output
pub struct AxisValues(pub u64);                   // a recipe's axis values packed by declared bit ranges
pub enum AxisKind { Program, Constant, Branch }
pub enum Need { ForLoad, Ahead, Reconfigure, OnDemand }
pub enum PipelineQuality { Specialized, Branching, Neutral }
pub struct Resolved { pub pipeline: PipelineId, pub quality: PipelineQuality }
pub struct RecipeDecl { /* generated from the manifest: name, entries per stage, axes, FixedState, TargetShape, shared structure hashes */ }

impl ShaderSystem {
    // posts a background work (core.md amendment 86, ModuleOpener::spawn_background; blocking: it reads a file)
    // that reads and byte-checks the package; background_done hands PackageBytes back at a service point,
    // where gpu.verify_package runs and the recipes are declared
    pub fn begin_package_load(&mut self, opener: &ModuleOpener, path: PathBuf) -> Result<BackgroundTicket, ShaderError>;
    pub fn load_package(&mut self, bytes: PackageBytes) -> Result<PackageId, ShaderError>;   // at the service point, from background_done
    pub fn unload_package(&mut self, package: PackageId) -> Result<(), ShaderError>;         // refused while one of its pipelines has an owner
    pub fn declare(&mut self, recipe: &RecipeDecl) -> Result<RecipeId, ShaderError>;         // shader.layout_mismatch, shader.unknown_entry
    pub fn request(&mut self, device: DeviceId, recipe: RecipeId, values: AxisValues, need: Need, owner: OwnerKey) -> Result<Resolved, ShaderError>;
    pub fn admit_shape(&mut self, device: DeviceId, pipelines: &[PipelineId], owner: OwnerKey) -> Result<(), ShaderError>;   // S1: the list a compiled shape holds; shader.unknown_pipeline
    pub fn release(&mut self, device: DeviceId, owner: OwnerKey);
    pub fn load_gate(&self, device: DeviceId) -> LoadGate;
    pub fn variant_table(&self, device: DeviceId) -> VariantTable;
}
pub struct LoadGate { /* Send + Sync: atomic counts */ }
impl LoadGate { pub fn pending(&self) -> u32; pub fn failed(&self) -> u32; }
pub struct VariantTable { /* Send + Sync view, swapped at service points */ }
impl VariantTable {
    pub fn get(&self, recipe: RecipeId, values: AxisValues) -> Resolved;                    // no allocation, no lock; a miss gives Branching or Neutral, deposited in a bounded queue
    pub fn fill_list(&self, slots: &[(RecipeId, AxisValues)], out: &mut [PipelineId]) -> ListFill;   // a GPU-chosen list: same index per slot, best ready variant
}
pub enum ListFill { Ready, NotReady { slot: u32 } }
pub enum ShaderError { /* each with its code, shader.* */ }

// t3dd_shader_build — kind = "tool" (the t3dd tool, the editor; never a game)
pub struct BuildRequest { /* manifests, apis, profile (development | release); the key follows the profile (§3.11), never a path given here */ }
pub struct BuildReport { /* per source: programs, pipelines, cache hits, durations; per axis: factor; failures with file:line; timed-out jobs */ }
pub struct BuildJob { /* the runs in flight (t3dd_process_transport::ToolRuns), their output files, pending keys */ }
impl BuildJob {
    pub fn start(request: &BuildRequest, wake: Box<dyn ServiceWaker>) -> Result<BuildJob, BuildError>;   // launches the first compilers, returns at once
    pub fn advance(&mut self) -> BuildProgress;   // at a service point after a wake: reads the ended runs (no polling), launches the next ones
    pub fn cancel(&mut self);                     // every tree in flight stopped
}
pub enum BuildProgress { Running { done: u32, total: u32 }, Finished(BuildReport), Failed(BuildError) }

// t3dd_shader_build, option `signing` (the t3dd tool, the reload service, the tooling alone; never the editor):
// moved from xtask/src/test_shaders.rs, same behaviour, own error type; launches no process
pub mod signing {
    pub const SLANGC_VARIABLE: &str;                                                        // "T3DD_SLANGC"
    pub fn machine_key(data: Option<&Path>) -> Result<KeyPair, SigningError>;               // read, or draw once: t3dd/dev-shader-key/seed
    pub fn development_public_key(data: Option<&Path>) -> Option<String>;                   // never draws
    pub fn sign(key: &KeyPair, table: &[u8]) -> Signature;                                  // Ed25519, no noise
    pub fn needs_of(shown: &str, text: &str) -> Result<Vec<String>, SigningError>;          // the `// t3dd-needs:` head line
    // the caller's setting (value, name), then T3DD_SLANGC, then the system path (t3dd_process_transport::programs_on_path)
    pub fn find_slangc(root: &Path, setting: (&str, &str), variable: Option<&OsStr>, path: Option<&OsStr>) -> Result<Option<PathBuf>, SigningError>;
    pub fn slangc_version_of(output: &str) -> Option<&str>;                                 // pure: the first line that is not empty; each process launches `slangc -v` itself
    pub const VERSION_NUMBERS: usize;                                                       // 3
    pub fn version_numbers(version: &str) -> [u64; VERSION_NUMBERS];
}

// requested from core.md (t3dd_process_transport, option `runs`): one-shot launches, over the
// same private tree and wait modules as ChildTransport (one writing, DEC-072)
pub struct ToolRuns { /* its waiting threads (one per run in flight, born on demand), its lane of ends */ }
define_handle! { pub struct ToolRunId; }
pub struct ToolLaunch { pub program: PathBuf, pub folder: PathBuf, pub args: Vec<OsString>, pub stdout: PathBuf, pub stderr: PathBuf, pub deadline: Duration, pub deadline_setting: &'static str }
pub enum ToolRunEnd { Exited { status: ExitStatus }, TimedOut { waited_ms: u64, setting: &'static str }, Cancelled, NotLaunched { reason: String } }
impl ToolRuns {
    pub fn new(max_in_flight: NonZeroU32, wake: Box<dyn ServiceWaker>) -> ToolRuns;
    pub fn start(&self, launch: ToolLaunch) -> Result<ToolRunId, ToolRunRefused>;   // returns at once; Busy past max_in_flight
    pub fn cancel(&self, run: ToolRunId);                                            // the whole tree stopped
    pub fn take_ended(&self, into: &mut Vec<(ToolRunId, ToolRunEnd)>);               // at a service point, after a wake
}
```

`KeyPair` et `Signature` sont ceux de `ed25519-compact` (dans l'outil seulement) ; `ContentHash` de
`t3dd_collections` ; `ModuleOpener`, `BackgroundTicket` et `BackgroundWork` de `core.md` amendement 86 ;
`NameKey`, `NameId`, `define_handle!`, `BoundedQueue` viennent de `core.md` ; `ServiceWaker` de
`t3dd_command` (`commandes.md` amendement 87, celui que prend déjà `t3dd_process_transport`) ;
`PipelineId`, `DeviceId`, `SealedArtifact`, `VerifiedPackage` et les types de la forme d'un pipeline de
`gpu.md` ; tâches de service d'`ordonnanceur.md`.

## 5. Modèle d'exécution

- **Hors image, en travail de fond du module** (`core.md` amendement 86, `spawn_background`) :
  (a) la **lecture d'un paquet**, travail bloquant (il lit un fichier : l'étagère bloquante de la bande
  `Deferred`, au plus `task.service.max_blocking` à la fois), indivisible, priorité `Normal` ;
  (b) la **reconstruction d'une table des variantes** (après une fin de création, un rechargement, une
  reconfiguration), travail de calcul découpable, non bloquant, priorité `Normal`, qui reçoit une copie
  des listes prêtes et rend la table neuve. Une reconstruction plus récente **demande** l'annulation de
  l'ancienne par son ticket : si l'ancienne tourne encore, elle le voit à son pas suivant
  (`is_cancelled`) et rend `Cancelled` ; si elle a déjà fini, sa table, rendue au point de service, est
  jetée sans être échangée ; seule la table de la reconstruction la plus récente est échangée. Le
  travail déjà fait par l'ancienne est perdu, compté (`shader.variant_table.rebuilds_dropped`). Les deux reviennent par `background_done`, au point de service suivant, réveillé par
  `request_service` (aucun sondage). Au plus deux travaux par appareil et un par paquet en lecture :
  le défaut de `module.background_per_module` (16) suffit.
- **Hors image, aux points de service** : vérification de la signature d'un paquet reçu (`gpu.verify_package`),
  déclarations, demandes, admission des formes, file de préparation et escalade, échange de la
  table des variantes reçue, comptes de propriétaires, cas imprévus.
- **Création des pipelines** : chez `gpu` ; drapeau, plafond et largeur par API au §3.8 (aucun
  `BLOCKING` : une création calcule, elle ne dort pas).
- **Dans l'image** : seulement `VariantTable::get`, `VariantTable::fill_list` et le dépôt borné d'un
  cas imprévu. Aucune allocation, aucun verrou, aucune création.
- **Préparation du jeu** : `BuildJob` lance les compilateurs par `ToolRuns` ; leurs fins arrivent par
  un réveil, sur les fils d'attente de `t3dd_process_transport` ; `advance` les lit au point de
  service ; aucun worker tenu, aucun sondage.
- **Service du rechargement** : le fil de `notify` dépose un chemin et réveille ; tout le reste au
  point de service du processus du service.
- La bascule d'un pipeline rechargé ou reconfiguré se fait au point de service, quand le nouveau est
  `Ready`.

## 6. Mémoire

- Paquet : tables gardées ; octets des artefacts selon `shader.package.keep_bytes` (§3.10).
- Tables de variantes : tableaux plats triés, refaits hors image par un travail de fond (§5),
  échangés au point de service ; l'ancienne vit jusqu'à l'échange.
- Ensemble des cas connus : capacité réservée (`shader.unforeseen.distinct_slots`) ; plein, un cas neuf
  est compté et non capté.
- Pipelines : au défaut, tout l'inventaire du jeu, résident (§3.8) ; sous la lecture (a), ceux du
  contenu chargé ; mémoire lue par `gpu.pipeline.list`, publiée par `bench/pipelines-chargement`.
- Service du rechargement : une file bornée de chemins (`shader_build.service.queue_slots`) ; aucune
  mémoire dans le jeu.
- **Zéro allocation par image** (`variant_lookup_allocates_nothing`) ; rien quand rien ne change
  (`idle_shader_module_does_nothing_per_image`).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | handles (`RecipeId`, `PipelineId`), comptes de propriétaires par clé ; aucun `Rc` ni `Arc` | revue |
| D2 | oui | préparation parallèle sur l'ordonnanceur, sans fil propre au module ; largeur par API (§3.8) ; les fils d'attente des compilateurs sont ceux de `t3dd_process_transport`, listés par `core.md`, hors du jeu | `bench/pipelines-chargement` à 1 et à tous les workers ; `no_worker_waits_on_a_process` |
| D3 | oui | rien dans l'image n'attend une création | `no_image_waits_on_a_pipeline` |
| D4 | oui | lecture de la table des variantes et remplissage d'une liste choisie par la carte sans allocation | `variant_lookup_allocates_nothing` |
| D5 | oui | réflexion calculée à la préparation, lue en place | `package_read_is_one_pass` |
| D6 | oui | recettes, sortes, budgets, tout l'inventaire atteignable à la porte, repli sans création, caches préparés | C-3 : `no_pipeline_created_after_load` (`gpu.md`, gardé), `whole_inventory_prepared_before_load_done` ; `bench/pipelines-imprevus`, `budget_exceeded_fails_the_build` |
| D7 | oui | recettes au service du rendu piloté par la carte ; noyaux de calcul préparés comme le graphique | `compute_pipelines_prepared_at_load` |
| D8 | sans objet | les synchronisations sont au graphe de rendu ; ce design donne la réflexion qui vérifie les usages | — |
| D9 | sans objet | aucun script ; un graphe de matière devient une recette | — |
| D10 | oui | cache des travaux, rechargement à chaud | `job_cache_hit_compiles_nothing`, `bench/shader-rechargement` |
| D11 | oui | compilateur dans un processus à part, arrêté avec tout son arbre à son échéance | `compiler_crash_fails_one_job`, `hung_compiler_tree_stopped_at_deadline` |
| D12 | sans objet | ce système ne touche ni au monde ni au réseau ; les positions relatives à la caméra que lisent les shaders sont fournies par le renderer (`renderer.md`) | — |
| D13 | oui | paquet lu d'un trait, vérifié une fois | `package_read_is_one_pass` |
| D14 | oui | deux petites crates, le compilateur hors du jeu, aucun générique public | `dev.crate_graph.check` |
| D15 | oui | aucune saccade de compilation en jeu ; créations d'avance bornées | C-6 sur `bench/pipelines-imprevus` et le scénario progressif |
| D16 | oui | aucun système par image ; le service ne relève rien au repos (surveillance du système) | `idle_shader_module_does_nothing_per_image`, `idle_service_reads_no_file` |

**Défauts locaux de la spec**

| Défaut | Réponse | Vérification |
|--------|---------|--------------|
| SHD-F1 | sortes d'axes, pas de disposition des sommets, états dynamiques hors clé, budgets | compte par scène |
| SHD-F2 | repli §3.9 | `bench/pipelines-imprevus` |
| SHD-F3 | inventaire énumérable, une seule source | C-3 ; `prepared_key_is_the_drawn_key` |
| SHD-F4 | repli pour tout dessin | `unforeseen_draws_with_branching` |
| SHD-F5 | compilation hors processus, cache, rechargement | `bench/shader-rechargement` |
| SHD-F6 | tout est créé à la porte | C-3 (`no_pipeline_created_after_load`) |
| SHD-F7 | un inventaire, une porte ; les caches sont des exports | revue |
| SHD-F8 | inventaire statique ; capture en complément | `inventory_complete_without_capture` |
| SHD-F9 | jamais de minuterie : résident au défaut, rendu par l'usage du contenu sous la lecture (a) | `pipelines_stay_resident_by_default`, `release_after_unload_by_use_not_by_timer` |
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
| T-GPU-13 Slang, inventaire, morceaux, objets de shader pour l'itération | MUST | oui | §3.2, §3.6, §3.15 ; objets de shader au rechargement sous Vulkan (§3.12, lot `shader-rechargement`) | Metal mesuré ici ; Vulkan conçu, essayé sur une machine Vulkan quand elle existe (DEC-148) |
| T-GPU-14 Rust-GPU en option, convertisseurs comme outils | SHOULD | oui, lot `shader-rust` | outil isolé, bloqué avant B-GPU-8 | à mesurer ici |
| T-GPU-1 modèle de liaison unique | MUST | pour sa part | compilation contre `gpu.md` §3.7 | mesuré ici |
| T-EDI-11 recompilation en fond, ancien pipeline actif | MUST | oui | §3.12 | à mesurer ici |
| T-LAT-6 aucune compilation pendant une frame | MUST | oui | aucune création dans l'image ni à la demande ; les créations d'avance hors image, bornées | C-3 ; `no_image_waits_on_a_pipeline` |
| T-WEB-12 chemin 2 : familles de pipelines par capacité choisies à l'ouverture | MUST | pour sa part, au lot de l'export (P8b) | l'inventaire par API se décline par variante de capacités WebGPU ; la porte de chargement s'y applique | conçu |
| T-WEB-13 Slang vers WGSL hors ligne, deux validateurs, refus nommé | MUST | pour sa part, au lot de l'export (P8b) | cible WGSL de `shader_build` ; un shader à rayons, mesh ou tessellation refusé avec sa capacité | conçu |
| T-WEB-10 chaîne de nuit isolée | MUST | étendu | l'essai couvre aussi l'outil des shaders Rust (§3.2) | CI |
| T-NON-65 shader exotique passé en silence à l'export | à ne pas faire | tenu | refus nommé | conçu |
| T-GPU-8 architecture à tuiles (MUST là où la capacité « à tuiles » est lue) | MUST (tuiles) | pour sa part | les **pipelines de tuile** (`PipelineKind::Tile`) sont des recettes comme les autres, préparés à la porte ; leurs cibles sans mémoire sont dans `TargetShape` ; la fusion des passes est au graphe (`render-graph.md`) ; que la chaîne de Metal retenue sache écrire un shader de tuile est vérifié par B-GPU-8, sinon la recette de tuile est bloquée et dite | à mesurer ici (B-GPU-8, puis B-GPU-4 du graphe) |
| T-GPU-10 graphe de rendu compilé, gardé | MUST | pour sa part | une recompilation du graphe ne crée aucun pipeline (§3.8 : `admit_shape` ne fait qu'admettre des identifiants déjà prêts) ; la réflexion (`PipelineReads`) retire les usages inutiles (EX-14 du graphe) | `recompiling_the_graph_compiles_no_pipeline` (`render-graph.md`) |
| T-GPU-12 pilotage par la carte, niveau 2 | SHOULD | oui | liste de pipelines choisis par la carte : indices fixes, chaque case au meilleur pipeline prêt, liste non prête plutôt qu'une case vide (§3.9) | conçu ; `gpu_chosen_list_slot_falls_back_without_waiting` sur le backend de référence ; Metal mesuré par B-GPU-6 (partie niveau 2) |
| T-GPU-15 un appareil par GPU | SHOULD | oui | un jeu de pipelines et une table des variantes **par appareil** ; l'inventaire est commun ; le second GPU ne prépare que ce qui tourne chez lui (§3.16) | bloqué ici (un seul GPU) |
| T-GPU-7 RenderDoc, PIX, NVIDIA Aftermath (outils d'Apple sous Metal) | SHOULD | pour sa part | en développement, `slangc -g` (« include debug information in the generated code, where possible », niveaux 0 à 3, [options de slangc](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md)) écrit les informations de débogage que ces outils lisent, **à côté du paquet, jamais dans un paquet livré** (`shader_build.compile.debug_info`) ; chaque pipeline porte son nom de recette et de valeurs (T-GPU-16), que l'outil montre et que le rapport de plantage de la carte cite ; l'intégration aux outils eux-mêmes est à `gpu.md` | conçu ; essayé ici avec le débogueur Metal de Xcode |
| T-GPU-16 débogage en trois étages | MUST | pour sa part | chaque pipeline porte un **nom** (recette et valeurs d'axes) que `gpu` donne aux outils des fabricants et à ses marqueurs ; informations de débogage en développement (`shader_build.compile.debug_info`) ; validation en essai (`spirv-val`, validateur de DXC, compilateur de Metal) ; un rapport de plantage de la carte nomme le pipeline en vol par ce nom | conçu ; essayé ici avec les outils d'Apple |
| T-GPU-17 rayons, mesh | SHOULD | pour sa part | les capacités « rayons » et « mesh » d'un artefact sont lues **séparément** et refusées avant tout appel natif si absentes (`gpu.artifact_needs_unsupported`) ; sous Metal, les recettes de rayons et de mesh sont des pipelines séparés ; la préparation des pipelines de rayons s'écrit avec P3c et P10 | conçu |
| T-NON-8 à ne pas faire : objets de shader comme chemin principal, Rust-GPU comme langage par défaut, graphes de travail au cœur | à ne pas faire | tenu | objets de shader au seul rechargement (§3.12) ; Slang par défaut, Rust en option (§3.2) ; aucun graphe de travail ici | revue |
| T-IO-11 rechargement par poignées, permutation à la frontière d'image, empreinte, liste de pipelines écrite au cook | SHOULD (P4) | oui, pour les shaders, dès P2 | substitution **sous le même `PipelineId`** au point de service (G-S1) ; empreinte (`ContentHash`) du source avant toute recompilation ; l'ancien pipeline rendu par le retrait au compteur de `gpu` ; l'inventaire est la liste de pipelines écrite à la préparation (§3.6) | `bench/shader-rechargement` |
| T-EFX-23 graphe de valeurs d'un effet compilé en shader au chargement et en arrière-plan, jamais pendant une image | MUST (P6b) | pour sa part | **où se compile le graphe d'effet** : le design des effets (P6b) le traduit en source Slang **à la préparation** (comme le graphe de matière, Q-8) ; la source devient une recette d'ici, compilée par `t3dd_shader_build` dans son processus ; le pipeline est créé à la porte de chargement ; dans l'éditeur, une modification passe par le service du rechargement, en fond, l'ancien pipeline affiché jusqu'au nouveau ; un jeu livré ne compile jamais un graphe d'effet (EX-17) | conçu ; essayé avec P6b |
| T-GPU-2, T-GPU-3, T-GPU-4, autres T-LAT-* | MUST | sans objet ici | à `gpu.md`, `presentation.md` | — |

### État de l'art

Recherche faite le 2026-12-11 (DEC-313), après l'étude du 2026-11-18 ; revue le 2026-12-14 (versions de Slang et de rust-gpu, Advanced Shader Delivery, création asynchrone de Metal 3, surveillance des fichiers, ordre de la porte) ; complétée le 2026-12-14 à la troisième reprise (liaisons et disposition des données poussées sous Slang, capacités lues dans SPIR-V et DXIL, règles d'empaquetage de HLSL), avec un essai de `slangc` 2026.24 sur la machine de mesure.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|-----------------------------------------------|
| Slang **2026.24 (2026-12-11)**, précédée de 2026.23.1 (2026-12-03) ; ses notes ajoutent des corrections Metal (textures multiéchantillonnées, `WavePrefixCountBits`) et la validation des essais Metal par le compilateur de Metal ; Metal « expérimental » ; cibles Metal de `slangc` : `metal`, `metallib`, `metallib-asm` ; `metallib_4_0` et `metallib_3_1` sont des **capacités**, pas des cibles ; licence Apache-2.0 avec exception LLVM | [dépôt et README](https://github.com/shader-slang/slang), [versions, lues le 2026-12-14](https://github.com/shader-slang/slang/releases), [options de slangc](https://github.com/shader-slang/slang/blob/master/docs/command-line-slangc-reference.md) | une chaîne pour trois API ; une voie directe vers Metal | oui ; la chaîne de Metal se tranche par banc ; version épinglée 2026.24 | B-GPU-8 |
| Liaisons et données poussées sous Slang : `register(bN)` devient `[[buffer(N)]]` sous Metal ; `[[vk::push_constant]]` donne le bloc de constantes poussées de Vulkan, `std430` par défaut, un seul par point d'entrée ; un `float3` occupe 16 octets sous Metal (essai local, `slangc` 2026.24, 2026-12-14) ; la réflexion JSON donne décalages, tailles et liaisons, **pas** les capacités employées (même essai) | [Slang, Metal](https://github.com/shader-slang/slang/blob/master/docs/user-guide/a2-02-metal-target-specific.md), [Slang, SPIR-V](https://github.com/shader-slang/slang/blob/master/docs/user-guide/a2-01-spirv-target-specific.md), lus le 2026-12-14 | la convention de liaison 0, 1, 2 tenue par la source elle-même ; un bloc scalaire sur les trois API | oui (§3.7) | `push_layout_identical_on_all_targets`, `bindings_follow_the_convention` |
| Empaquetage des tampons de constantes de HLSL : aucune variable ne franchit 16 octets, chaque élément de tableau et chaque structure commence un vecteur de quatre | [Microsoft Learn](https://learn.microsoft.com/en-us/windows/win32/direct3dhlsl/dx-graphics-hlsl-packing-rules), lu le 2026-12-14 | la forme close du bloc des données poussées | oui (§3.7) | `push_block_outside_its_shape_is_refused` |
| Capacités dans les octets : `OpCapability` et `OpExtension` en tête de tout module SPIR-V ; masque de 64 bits de la partie `SFI0` d'un conteneur DXIL, « which optional features the shader requires » | [SPIR-V §2.4](https://registry.khronos.org/SPIR-V/specs/unified1/SPIRV.html), [LLVM, DirectX Container](https://www.llvm.org/docs/DirectX/DXContainer.html), lus le 2026-12-14 | les capacités exigées lues, pas devinées (§3.4) | oui | `capabilities_read_from_the_compiled_bytes` |
| Une clé de développement par machine, tirée une fois, posée par l'outil qui lance : Android Studio crée à la première exécution `$HOME/.android/debug.keystore` et signe de lui-même chaque build de débogage, certificat « insecure by design », refusé des magasins ; `Command::env` donne une variable au seul processus lancé | [Android, *Sign your app*](https://developer.android.com/studio/publish/app-signing), [Rust, `Command::env`](https://doc.rust-lang.org/std/process/struct.Command.html#method.env), lus le 2026-12-14 | une seule clé par machine pour l'outil, l'outillage et l'éditeur ; aucune clé dans la configuration du projet ni dans le terminal | oui (§3.11, `dev.program.launch`) | `machine_key_is_the_one_of_the_tooling`, `program_launch_gives_the_key_to_the_child_only` |
| Feuille de route de Slang : Metal « à partir de 2026.13 » | [diapositives Khronos](https://www.khronos.org/developers/linkto/slang-in-action-slides) | — | information | B-GPU-8 |
| Spécialisation à l'édition de liens et modules précompilés de Slang | [guide, dépôt de Slang](https://github.com/shader-slang/slang/blob/master/docs/user-guide/10-link-time-specialization.md) | moins de temps de compilation | plus tard, si le banc le montre | `bench/shader-compilation` |
| rust-gpu **0.11.0 (2026-10-13)**, chaîne `nightly-2026-08-15` ; avant elle 0.10.1 et 0.10.0 (octobre), 0.10.0-alpha.1 (avril, mesh et cible WGSL) | [versions de rust-gpu](https://github.com/Rust-GPU/rust-gpu/releases), [spirv-builder](https://docs.rs/crate/spirv-builder/0.10.0-alpha.1/source/README.md), [PenguinPulse (seconde main : un site d'actualités qui reprend les notes de version, lu pour la date de l'alpha seulement)](https://penguinpulse.pages.dev/news/2026-04-21-rust-gpu-v0100-alpha1-adds-mesh-shaders-wgsl-target-vulkan-1.html) | shaders en Rust | option, outil isolé, version épinglée 0.11.0, bloquée avant banc | B-GPU-8, partie 2 |
| Bibliothèques de pipelines Vulkan, liaison rapide | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html) | chargement plus court, liaison sans compilation | oui | B-GPU-7 (machine Vulkan) |
| Objets de shader de Vulkan | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_shader_object.html), [couche d'émulation](https://vulkan.lunarg.com/doc/view/1.4.313.0/windows/shader_object_layer.html) | itération sans pipeline | développement seulement (T-GPU-13), au rechargement | `bench/shader-rechargement` sur Vulkan |
| `VK_KHR_pipeline_binary` (2024) | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_pipeline_binary.html), [Phoronix](https://www.phoronix.com/news/Vulkan-1.3.294) | cache exact par pipeline | oui, à `gpu.md` | `bench/pipelines-chargement` |
| Metal 4 : compilateur explicite et asynchrone, pipelines non spécialisés, correspondance des sorties, archives lisibles par Metal 3 et 4 | [Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api), [MTL4Archive](https://developer.apple.com/documentation/metal/mtl4archive) | création en fond, moins de pipelines | oui | B-GPU-7 |
| Metal 3 : création asynchrone par fonction de fin (`newRenderPipelineStateWithDescriptor:completionHandler:`, « ces appels rendent la main tout de suite ») et `shouldMaximizeConcurrentCompilation` de l'appareil (« autant de fils que possible pour la compilation concurrente ») | [WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/) | aucune tâche bloquante par création ; la porte à la largeur que le système donne | oui (G-S8), au lieu d'une tâche par création | B-GPU-7 sous `gpu.metal.api = metal3` |
| Vulkan : création « d'essai » qui échoue au lieu de compiler (`VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT`, de `VK_EXT_pipeline_creation_cache_control`, cœur de Vulkan 1.3) | [page de référence de l'extension](https://registry.khronos.org/vulkan/specs/latest/man/html/VK_EXT_pipeline_creation_cache_control.html) | servir d'abord ce que le cache tient, sans tenir un worker | proposée à `gpu.md` (G-S8 b) | `bench/pipelines-chargement` (machine Vulkan) |
| Ordre « le plus long d'abord » pour finir un lot de tâches indépendantes sur m machines : fin au plus 4/3 − 1/(3m) de l'optimum | R. L. Graham, *Bounds on Multiprocessing Timing Anomalies*, SIAM J. Appl. Math. 17(2), 1969 | une porte plus courte à largeur égale | oui (`shader.prepare.order = longest_first`) | `bench/pipelines-chargement`, ordres comparés |
| Surveillance des fichiers par le système : `notify` 9.0.0 (2026-11-21, CC0-1.0) : FSEvents, inotify, `ReadDirectoryChangesW`, `PollWatcher` en repli ; conseil de surveiller le dossier parent ; NFS peut se taire | [docs.rs, notify 9.0.0](https://docs.rs/notify/9.0.0/notify/) | aucun coût au repos, délai de détection de quelques ms au lieu d'une demi-période de relève | oui (§3.12) | `bench/shader-rechargement`, `idle_service_reads_no_file` |
| Binaires de Metal préparés hors ligne par famille (`metal-tt`), recompilés depuis la forme intermédiaire après une mise à jour du système | [WWDC22 10102](https://developer.apple.com/videos/play/wwdc2022/10102/), [binary archives](https://developer.apple.com/documentation/metal/metal-binary-archives) | chargement à froid court | oui | `bench/pipelines-chargement` |
| Spécialisé contre « ubershader » : 58 ms contre 12,5 ms (× 4,6) sur l'exemple d'Apple ; l'ubershader en attendant les variantes | [WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/) | repli seulement, jamais en régime | oui (§3.9) | `bench/shader-variantes`, `bench/pipelines-imprevus` |
| Direct3D 12 : programmes génériques ; programmes partiels (aperçu en mai, livrés en 1.620 en octobre 2026) | [Microsoft Learn](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/generic-programs), [spécification des programmes partiels](https://microsoft.github.io/DirectX-Specs/d3d/PartialGraphicsPrograms.html), [billet](https://devblogs.microsoft.com/directx/partial-graphics-programs/), [1.620](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/) | morceaux partagés | oui, par palier lu | conçu |
| *Advanced Shader Delivery* : SODB compilée par la plateforme ; **disponible** sur AMD, Intel, NVIDIA et Qualcomm (billet du 2026-10-21), par le Microsoft Store et l'application Xbox sur PC, Steam et l'Epic Games Store « bientôt » ; plusieurs bases par jeu (1.620), **pas encore par Xbox** ; Unreal 5.8.4 l'intègre aussi (même billet) : la base n'est pas un avantage en soi ; le nôtre vient de ce qu'on y met, un inventaire déclaré et complet plutôt que collecté | [spécification](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html), [billet du 2026-10-21](https://devblogs.microsoft.com/directx/advanced-shader-delivery-is-available-now-across-hardware), [annonce 1.620](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/) | zéro compilation au premier lancement sous Windows | oui | conçu, non mesuré (aucune machine Windows) |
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

Domaines `shader` (module du jeu) et `shader_build` (crate d'outil, déclaré comme `mcp` l'est par
`t3dd_mcp`) : un domaine par crate, réglages compris. Verbes de la liste fermée de `commandes.md` §9.3.
**La colonne « Effet » est la classe d'effet de `commandes.md` §3.4** (`observe`, `control`, `edit`,
`persist`, `destroy`, `external`) ; pour une commande `control`, la colonne « Destructrice ? » nomme la
commande qui la défait. **Un argument `replace?` vaut `false` par défaut**, partout : un fichier qui
existe est alors refusé (`shader.file_exists`, `shader_build.file_exists`), jamais écrasé en silence.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `shader.status` | `device?` | paquets, recettes, pipelines par qualité et par besoin, porte, politiques, chemins bloqués | `observe` | non | — |
| `shader.pipeline.list` | `device?`, `quality?`, `need?`, `cursor?` | pour chaque pipeline, **ce que seul `shader` sait** : identifiant, recette, valeurs, qualité, besoin, propriétaires ; **l'état natif, la durée de création, la mémoire et « après le chargement » ne sont pas répétés** : ils sont à `gpu.pipeline.list` (une seule source), que la vue de l'éditeur joint par l'identifiant | `observe` | non | — |
| `shader.pipeline.get` | `device`, `pipeline` | description remplie et réflexion ; l'état natif est lu de `gpu` au moment de la réponse, jamais copié | `observe` | non | — |
| `shader.recipe.list` | `source?` | recettes, axes et sortes | `observe` | non | — |
| `shader.recipe.get` | `recipe` | variantes, variante à branchements, statistiques par variante | `observe` | non | — |
| `shader.inventory.get` | `api?` | compte par API, statistiques | `observe` | non | — |
| `shader.inventory.export` | `path`, `replace?` (défaut `false`) | chemin écrit | `persist` : écrit les cas imprévus captés, en travail de fond | non (refus si le fichier existe et `replace` faux) | `job.*` |
| `shader.inventory.clear` | — | — | `destroy` : vide la capture de la session | oui, capture seulement : « ne peut pas être annulée » (DEC-270) | — |
| `shader.prepare.run` | `device?`, `scope` (`scene`, `build`, `recipe`, `reconfigure`) | — | `control` : prépare un ensemble ; `reconfigure` en fond, l'ancien rendu gardé jusqu'à la bascule ; après le chargement, fait bouger le compteur de C-3 (outil de développement, §3.8) | non : défait par `shader.trim` | `shader.prepare.progress`, `shader.prepare.done` |
| `shader.prepare.status` | `device?` | restant, prêts, échecs, par besoin | `observe` | non | — |
| `shader.prepare.pause`, `shader.prepare.resume` | `device?` | — | `control` : suspend ou reprend les créations hors de la porte (`Ahead`, `Reconfigure`, sous la lecture (a)) | non : l'une défait l'autre | — |
| `shader.fallback.list` | `device?` | cas en repli : recette, valeurs, niveau, usages | `observe` | non | — |
| `shader.package.list` | — | paquets, API, signature, octets tenus | `observe` | non | — |
| `shader.package.load` | `path` | identifiant du paquet, recettes déclarées | `control` : lit, vérifie (signature, empreintes), déclare ses recettes ; ne crée aucun pipeline (une préparation le fait) | non : défait par `shader.package.unload` | `shader.package_loaded`, `shader.package_refused` |
| `shader.package.unload` | `package` | — | `control` : retire un paquet ; refusé si l'un de ses pipelines a un propriétaire (`shader.package_in_use`, avec les propriétaires) | non : défait par `shader.package.load` | `shader.package_unloaded` |
| `shader.package.reload` | `path` | pipelines remplacés | `control` : relit, recrée en fond, substitue sous le même identifiant | non : défait par `shader.package.reload` du paquet d'avant | `shader.reload.applied`, `shader.reload.failed` |
| `shader.axis.measure` | `recipe`, `axis`, `images?` | temps de la carte, temps de création, pipelines, par sorte | `control` : travail de fond ; crée des pipelines de mesure (outil de développement) | non : ses pipelines sont rendus à la fin | `job.*` |
| `shader.stats.read` | `device?` | compteurs du §3.13 | `observe` | non | — |
| `shader.trim` | `device?` | pipelines rendus | `control` : rend ce que plus aucun contenu ne demande | non : refait par `shader.prepare.run` | — |
| `shader.pipeline_cache.clear` | `device?` | octets rendus | `destroy` : vide le cache du pilote par la fonction de `gpu` (G-S5) ; le chargement suivant recompile | oui (cache seulement, recalculable) : « ne peut pas être annulée » | `shader.cache_invalidated` |
| `shader.archive.export` | `path`, `replace?` (défaut `false`) | chemin écrit | `persist` : sous Metal, l'archive moissonnée en développement, par la fonction de `gpu` (G-S6) | non | `job.*` |
| `shader_build.run` | `sources?`, `apis?`, `profile` | rapport | `persist` : compile, valide, scelle, écrit les paquets (compilateurs lancés par `ToolRuns`, fins lues sans sondage) | non | `shader_build.finished`, `shader_build.failed`, `shader_build.job_timed_out` |
| `shader_build.cancel` | — | travaux arrêtés | `control` : arrête le travail en cours, chaque compilateur avec tout son arbre | non : `shader_build.run` le relance | `shader_build.failed` |
| `shader_build.check` | — | constats | `observe` : structures générées à jour, budgets, déterminisme ; n'écrit que le cache des travaux (recalculable) | non | — |
| `shader_build.status` | — | outils et versions, chaînes et chemins bloqués, cache des travaux, travail en cours | `observe` | non | — |
| `shader_build.source.list` | — | sources, langage, recettes | `observe` | non | — |
| `shader_build.variants.list` | `source?` | programmes et pipelines par axe, facteur d'un axe neuf | `observe` | non | — |
| `shader_build.bindings.generate` | `source?` | fichiers écrits | `persist` : écrit les structures Rust (versionnées) | non | — |
| `shader_build.inventory.import` | `path` | entrées ajoutées | `persist` : verse une capture dans l'inventaire du projet | non | — |
| `shader_build.archive.generate` | `api`, `families?`, `replace?` (défaut `false`) | chemins écrits | `persist` : archive de Metal, ou base d'états (une par sortie Xbox, une par paquet de contenu ailleurs) | non | `job.*` |
| `shader_build.artifact.export` | `recipe`, `values`, `api`, `path`, `replace?` (défaut `false`) | chemin écrit | `persist` : code intermédiaire ou cible d'une variante | non | — |
| `shader_build.job_cache.status` | — | taille, entrées | `observe` | non | — |
| `shader_build.job_cache.trim` | — | octets rendus | `persist` : rogne au-delà de `job_cache.max_bytes`, les plus anciennes d'abord | non (recalculable) | — |
| `shader_build.job_cache.clear` | — | octets rendus | `destroy` : vide le cache des travaux | oui (recalculable) : « ne peut pas être annulée » | — |
| `shader_build.key.create` | — | clé publique de développement de la machine (64 caractères hexadécimaux), et si elle vient d'être tirée | `persist` : lit, ou tire une fois, la graine de la machine (`t3dd/dev-shader-key/seed` sous le dossier de données de la personne), par `machine_key`, **la même fonction que l'outillage** (§3.11) ; ne la remplace ni ne l'efface jamais ; une graine aux droits trop larges est refusée (`shader_build.key_unreadable`, avec la commande `chmod`) | non | — |
| `shader_build.service.run`, `shader_build.service.stop` | — | état | `control` : lance ou arrête le service du rechargement | non : l'une défait l'autre | `shader_build.service.started`, `shader_build.service.stopped`, `shader_build.service.watch_fallback` |
| `shader_build.service.status` | — | sources surveillées, mode de surveillance (système ou repli), compilations en cours, dernière erreur | `observe` | non | — |

**États lus sans commande propre** : réglages par `setting.get` ; événements par `event.subscribe`
(`shader.pipeline_ready`, `shader.unforeseen`, `shader.fallback_used`, `shader.cache_invalidated`,
`shader.layout_mismatch`, `shader.package_refused`). **Ce qui n'est pas une commande** : déclarer une
recette est le manifeste d'une crate, compilé par `shader_build.run`. **Parité (C-8)** : les essais
`parity_mcp_schemas` (`crates/t3dd_mcp/tests/surface.rs`) et `parity_utcp`
(`crates/t3dd_utcp/tests/manual.rs`), lancés par l'étape de parité des commandes, couvrent les deux
domaines dès leur premier lot.

### Réglages

Ensembles `shader` et `shader_build`, déclarés dans `SETTING_SETS`. **Tous ont `scope = global`** (une
valeur pour tout l'hôte, `reglages.md` §3.3 : aucun ne varie d'un monde à l'autre) ; la colonne
« Sources » dit qui peut les fixer (`reglages.md` §3.4 : `project`, `platform`, `user`, `session`).
**Couverture (C-9)** : l'essai `settings_coverage` (`crates/t3dd_settings/tests/commands_coverage.rs`)
vérifie défaut, bornes, description et les trois surfaces de chacun.

| Réglage | Type | Défaut, et son raisonnement (REG-3) | Bornes | Unité | Sources | Prise d'effet | Valeur par niveau de rendu |
|---------|------|-------------------------------------|--------|-------|---------|:---:|----------------------------|
| `shader.after_load.creations` | choix `none` (et `ahead` sous la lecture (a) de la question 1 seulement) | `none` : C-3 tel qu'il est promis (§3.8) ; rien d'autre n'est déclaré tant que la question n'est pas tranchée (a) | — | — | project, platform | au chargement suivant | — |
| `shader.after_load.policy` | choix `never`, `fast_link`, `background`, `wait_offline` | `never` : une création après le chargement fait bouger le compteur de C-3 ; `wait_offline` refusé hors horloge hors temps réel | — | — | project, session | immédiat | — |
| `shader.unforeseen.fallback` | choix `branching`, `neutral`, `skip` | `branching` : la même image (EX-21) | — | — | project | immédiat | — |
| `shader.unforeseen.queue_slots` | entier | 256 : la file est vidée à chaque point de service, donc elle ne tient que les cas neufs d'une image ; une matière neuve apporte un cas par famille de géométrie et par passe qu'elle touche (une dizaine), si bien que 256 tient plus de vingt matières neuves dans une même image ; 16 octets par place, 4 Kio ; un dépôt perdu revient au dessin suivant du même cas (retard d'une image, compté), jamais une perte de la capture | 16 à 65 536 | places | project | rechargement (module) | — |
| `shader.unforeseen.distinct_slots` | entier | 4 096 : deux fois les 2 000 pipelines du jeu de la cible de Q-4, si bien que même un inventaire tout entier manquant serait capté ; 16 octets par cas, 64 Kio ; au-delà, un cas neuf est compté et non capté | 64 à 1 048 576 | cas | project | rechargement (module) | — |
| `shader.prepare.order` | choix `longest_first`, `first_use`, `declared` | `longest_first` : la porte finit au plus à 4/3 de l'optimum avec m créateurs (Graham, 1969, §3.8) ; durée lue dans l'inventaire, à défaut la taille des artefacts ; les programmes du moteur toujours en tête ; `bench/pipelines-chargement` compare les trois ordres | — | — | project | au chargement suivant | — |
| `shader.prepare.in_flight` | entier ou `auto` | `auto`, une règle lue sur la machine : sous Vulkan et Direct3D 12, le nombre de workers admis à créer (la famille de service, §3.8) : en remettre plus à `gpu` n'irait pas plus vite et retarderait l'escalade ; sous Metal 3 et Metal 4, **deux fois les cœurs permis lus** (`cpu.allowed_units`) : le compilateur du système répartit sur ses propres fils, et pour qu'un fil qui finit trouve aussitôt la création suivante sans attendre notre prochain point de service, chaque fil doit avoir une création en cours et une qui attend, d'où deux par cœur ; au-delà, des demandes en file chez le système ne servent qu'à retarder l'escalade | 1 à 4 096 | créations | project, user | immédiat | — |
| `shader.prepare.warn_after_ms` | entier | 10 000 : une création coûte de quelques ms à plus de cent ; 2 000 pipelines (cible de Q-4) à 50 ms sur un seul worker durent 100 s, sur seize workers environ 6 s ; 10 s signale donc une porte anormale sur une machine ordinaire, sans crier à chaque lancement d'une petite machine, à qui le message dit seulement le nombre restant | 100 à 600 000 | ms | project, user | immédiat | — |
| `shader.ahead.max_in_flight` | entier | 1 (lecture (a) seulement) : une création non coupable tient un worker de service tout son temps ; sur une machine où la famille de service n'en a qu'un, une seule à la fois laisse le reste du fond avancer entre deux créations | 0 à 64 | créations | project, platform | immédiat | — |
| `shader.ahead.max_per_second` | entier ou `auto` | `auto` (lecture (a) seulement), une règle lue sur l'écran : **la moitié de la cadence de l'écran de la sortie** (lue par `frame`, arrondie vers le bas, au moins 1) : une création lancée au plus toutes les deux images laisse au worker de service une image sur deux pour le reste du fond, même quand une création dure une période entière ; 30 sur un écran de 60 Hz, 60 sur un de 120 Hz ; sans écran (sortie hors ligne), la moitié de la cadence visée de la sortie ; la règle est revue par `bench/pipelines-chargement`, scénario progressif, C-6 | 0 à 10 000 | créations par seconde | project, platform | immédiat | — |
| `shader.inventory.capture` | booléen | règle de l'hôte : `true` dans l'hôte éditeur et une sortie de développement (on y cherche les cas imprévus), `false` dans une sortie de livraison (aucun coût) | — | — | project, session | immédiat | — |
| `shader.release.after_unload_ms` | entier | 5 000 (lecture (a) seulement) : un asset qui sort du chargement progressif et revient vite (aller-retour à une frontière) ne doit pas faire recréer ses pipelines ; 5 s couvre un demi-tour de caméra à pied sans tenir la mémoire longtemps ; revu sur le scénario progressif | 0 à 600 000 | ms | project | immédiat | — |
| `shader.package.dir` | chemin | règle : la sortie de la préparation du projet, lue dans le projet | — | — | project | rechargement (module) | — |
| `shader.package.keep_bytes` | choix `keep`, `release_after_load` | règle : `release_after_load` quand rien ne peut créer après la porte (livraison, `after_load.creations = none`, sans rechargement), `keep` sinon (§3.10) | — | — | project, platform | rechargement (module) | — |
| `shader.pieces.mode` | choix `auto`, `whole`, `pieces` | `auto` : la capacité est lue, et B-GPU-7 dit si les morceaux gagnent au-delà du bruit (DEC-130) | — | — | platform | au chargement suivant | — |
| `shader.reload.enabled` | booléen | règle de l'hôte : `true` dans l'hôte éditeur, `false` ailleurs ; absent d'une sortie de livraison (EX-17) | — | — | session | immédiat | — |
| `shader.reload.vulkan_shader_objects` | choix `auto`, `on`, `off` | `auto` : actif si l'extension est lue (T-GPU-13), puisqu'il retire la création d'un pipeline par itération | — | — | session | immédiat | — |
| `shader.check.branching_tolerance` | entier | 1 : un pas de quantification de la cible (1/255 sur 8 bits, 1/1023 sur 10 bits), l'arrondi d'une seule opération fusionnée différemment (§3.9) | 0 à 255 | pas de la cible, par canal | project | immédiat | — |
| `shader.check.branching_tolerance_relative` | réel | 2⁻¹⁰ : l'écart entre deux flottants de 16 bits voisins autour de 1, soit un arrondi de différence ; plancher absolu 2⁻¹⁴, une propriété du format gardée en dur (table des constantes ci-dessous, §3.9) | 0 à 2⁻⁴ | écart relatif | project | immédiat | — |
| `shader_build.language.default` | choix `slang`, `rust` | `slang` : DEC-031 ; Rust est une option bloquée avant son banc | — | — | project | immédiat (sources neuves) | — |
| `shader_build.language.per_source` | table (source → langage) | vide : chaque source suit le défaut | — | — | project | au build | — |
| `shader_build.budget.programs_per_source` | entier | **à mesurer** (`bench/shader-variantes`, comptes des recettes de P3) ; 256 en attendant : un programme ne naît que d'un axe qui **change l'interface** (§3.5), et 256 = 2⁸ laisse huit tels axes binaires indépendants par source, plus qu'aucune recette du moteur n'en déclare ; au-delà, le temps de préparation d'une seule source passe la dizaine de secondes sur une machine de seize cœurs dès 0,5 s par programme (256 × 0,5 s ÷ 16), ce que le rechargement à chaud ne peut plus cacher | 1 à 65 536 | programmes | project | au build | — |
| `shader_build.budget.pipelines_per_recipe` | entier | **à mesurer** sur `cmp-*` ; 64 en attendant : 2⁶, soit par exemple quatre formes de cibles × seize combinaisons de constantes ; à 50 ms la création, 64 pipelines tiennent 0,2 s de porte par recette sur seize créateurs, si bien qu'une recette seule ne peut pas faire la porte | 1 à 65 536 | pipelines | project | au build | — |
| `shader_build.axis.kind_overrides` | table (recette.axe → sorte) | vide : la sorte par défaut du §3.5, jusqu'à ce que `shader.axis.measure` en montre une meilleure | — | — | project, platform | au build | — |
| `shader_build.archive.metal.gpu_families` | liste | règle : les familles que porte la cible de déploiement du projet (version minimale des systèmes d'Apple visés), lue dans le projet | — | — | project, platform | au build | — |
| `shader_build.archive.sodb` | booléen | règle : `true` pour une sortie Windows livrée par un magasin qui le prend (§3.10), `false` sinon | — | — | project, platform | au build | — |
| `shader_build.compile.optimization` | choix `none`, `size`, `speed` | règle du profil : `speed` en livraison (C-10), `none` en développement (compilation la plus courte pour le rechargement) | — | — | project | au build | — |
| `shader_build.compile.debug_info` | booléen | règle du profil : `true` en développement (T-GPU-16), `false` en livraison | — | — | project | au build | — |
| `shader_build.job_cache.dir` | chemin | règle : sous le dossier de cache de la personne (`os.user_cache_dir`) | — | — | user | immédiat | — |
| `shader_build.job_cache.shared_dir` | chemin | vide : aucun partage tant que le projet n'en nomme pas | — | — | project, user | immédiat | — |
| `shader_build.job_cache.max_bytes` | entier | règle : 4 fois le dernier paquet complet : la version courante plus trois autres (des changements de branche) se reconstruisent sans recompiler | 16 Mio à 256 Gio | octets | user | immédiat | — |
| `shader_build.max_processes` | entier ou `auto` | `auto`, une règle lue : les cœurs permis (`cpu.allowed_units`) : un compilateur de shaders tourne sur un fil ; plus de processus que de cœurs n'ajoute que des changements de contexte ; la mémoire de pointe d'un `slangc` est mesurée par `bench/shader-compilation`, et la règle s'amende si elle borne plus tôt | 1 à 1 024 | processus | user | immédiat | — |
| `shader_build.job.deadline_ms` | entier | 120 000 : au-delà de toute compilation légitime d'un point d'entrée (quelques secondes pour les plus gros, à mesurer : le p99 de `bench/shader-compilation` fois vingt fixera le défaut) ; borne haute `LONGEST_CALL_WAIT` de `t3dd_process_transport` (une heure) | 1 000 à 3 600 000 | ms | project, user | immédiat (travaux suivants) | — |
| `shader_build.service.settle_ms` | entier | 30 : un éditeur qui enregistre en écrivant à côté puis en renommant émet ses événements en quelques ms ; 30 ms les fond en un et ne coûte que 12 % des 250 ms visés par le banc du rechargement ; à mesurer par `bench/shader-rechargement` | 0 à 1 000 | ms | user | immédiat | — |
| `shader_build.service.queue_slots` | entier | 256 : un chemin par fichier changé entre deux points de service ; une sauvegarde de tout un dossier de shaders d'un projet moyen (quelques centaines de fichiers) y tient ; pleine, le service relit toute la fermeture une fois, compté | 16 à 65 536 | places | user | rechargement (service) | — |
| `shader_build.service.fallback_poll_ms` | entier | 1 000 : seulement quand la surveillance du système échoue (disque réseau) ; la période par défaut de `notify` est 30 s, trop lente pour itérer ; 1 s garde le rechargement sous deux secondes sans relire en boucle un disque distant | 100 à 60 000 | ms | user | immédiat | — |
| `shader_build.tools.slangc` | chemin | vide : la règle commune avec l'outillage (§3.11, `find_slangc`) : ce réglage s'il est rempli, sinon la variable `T3DD_SLANGC`, sinon le chemin du système ; un chemin relatif se lit depuis la racine du dépôt ; la machine de mesure a `slangc` sous `~/.local/bin`, une autre ailleurs | — | — | user | immédiat | — |
| `shader_build.tools.cargo_gpu` (et `spirv_cross`, `spirv_val`, `metal`, `metal_tt`, `sodb`) | chemin | vide : ce réglage s'il est rempli, sinon le chemin du système, par la même recherche (`programs_on_path`) ; aucune variable propre | — | — | user | immédiat | — |
| `shader_build.key.release_seed` | chemin | vide : aucune préparation de livraison n'est signée tant que le projet ne nomme pas sa graine de livraison (un fichier de la machine de préparation, hors du dépôt, mêmes droits exigés que la graine de développement) ; refus `shader_build.release_key_missing`, jamais la clé de développement à sa place (§3.11) | — | — | user | au build | — |
| `shader_build.slang_version` | texte | la version épinglée par le projet : 2026.24 à cette date (§8) | — | — | project | au build | — |
| `shader_build.rust_gpu_version` | texte | la version épinglée : 0.11.0, avec sa chaîne `nightly-2026-08-15` (§3.2) | — | — | project | au build | — |

Aucune valeur par niveau de rendu : les niveaux changent des valeurs d'axes, toutes à l'inventaire.

**Constantes gardées en dur**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format de paquet (`PACKAGE_FORMAT_VERSION`) | entier | identifiant de format |
| taille des empreintes et de la signature | 32 et 64 octets | BLAKE3 (`ContentHash`, `CONTENT_HASH_BYTES`), Ed25519 |
| valeurs d'axes d'une variante | 64 bits | forme de `AxisValues` ; une recette qui les dépasse est refusée |
| règle de disposition | scalaire | invariant partagé par le shader et Rust |
| plancher absolu de la tolérance des cibles flottantes (§3.9) | 2⁻¹⁴ | le plus petit flottant normal de 16 bits, une propriété du format ; seul l'écart relatif au-dessus (`shader.check.branching_tolerance_relative`) est un réglage |
| version de la table signée (`SIGNED_TABLE_VERSION`) | 1 | identifiant de format, partagé avec les frontières (§3.10) |
| convention de liaison | ressources 0, échantillonneurs 1, données poussées 2 | invariant partagé avec la frontière (`gpu.md` amendement 65 ligne 4 (c)), écrit une fois dans `t3dd_binding.slang` (§3.7) |
| forme du bloc des données poussées | mots de 32 bits, vecteurs de deux ou quatre alignés sur leur taille, sans vecteur de trois, tableau ni structure imbriquée | la seule forme commune aux quatre règles de disposition (§3.7) |
| tables « capacité SPIR-V → nom de chemin » et « bit de `SFI0` → nom de chemin » | — | identifiants de formats écrits par Khronos et Microsoft ; une entrée inconnue est refusée, jamais devinée (§3.4) |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Réglages `shader.*` et `shader_build.*` | lignes de la fenêtre Réglages | `t3dd_editor` (générique) | `shader-L1`, `shader-build-L1` (déclarations) | `setting.get`, `setting.set` |
| Préparation, pipelines (champs de `shader` joints à ceux de `gpu` par l'identifiant), replis | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader.status`, `shader.prepare.status`, `shader.pipeline.list`, `gpu.pipeline.list`, `shader.fallback.list` |
| Erreur rattachée à la ligne, état « en compilation », surveillance en repli | diagnostic du fichier | `t3dd_editor` | `editeur-shaders` | `shader_build.service.status`, `shader_build.cancel`, événements `shader.reload.*`, `shader_build.service.watch_fallback` |
| Budgets et coût des axes | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader_build.variants.list` |

Rien n'est accessible uniquement par ces vues.

## 10. Stack et dépendances

| Besoin du moteur (et chantier) | Candidate A | Candidate B | Si cela manque |
|--------------------------------|-------------|-------------|----------------|
| Compiler Slang (P2) | `slangc` lancé à part : aucun `unsafe` | liaison `shader-slang` 0.1.0 (juillet 2025, MIT OR Apache-2.0, une version, build docs.rs en échec : [lib.rs](https://lib.rs/crates/shader-slang)) : crate-frontière | A ; B par la règle de bascule du §3.11 |
| Lire un paquet sans désérialisation (P2) | `rkyv` 0.8 (pile) | `serde` | A |
| Lancer un compilateur, arrêter son arbre, attendre sa fin sans sonder (P2) | `t3dd_process_transport` (`core.md` amendement 74), surface `ToolRuns` demandée (§13.6) | `std::process` seul (pas d'arbre arrêté, sondage par `try_wait`) | A ; B rejetée (§11) |
| Savoir qu'une source a changé (P2, service seulement) | `notify` 9.0.0 | relève des dates (le premier brouillon) | A ; B en repli seulement (`PollWatcher` de `notify`) |
| Signer (P2, outil seulement) ; empreintes | `ed25519-compact` 2.6.1, MIT ([crates.io](https://crates.io/crates/ed25519-compact)), déjà dans `Cargo.lock` par `workspace.md` amendement 49 point 9 ; les empreintes par `t3dd_collections::ContentHash` (BLAKE3 du socle, la seule écriture) | — | — |
| Lire la réflexion JSON | `serde_json` (pile) | — | — |

| Dépendance | Version | Options activées | Licence | Chaîne | Verdict |
|------------|---------|------------------|---------|--------|---------|
| `rkyv` | 0.8 | `bytecheck` | MIT | déjà contrôlée | admise |
| `ed25519-compact` | 2.6.1, clé `[workspace.dependencies]` déjà écrite (amendement 49) | dans `t3dd_shader_build`, sous l'option `signing` seulement : `random` (sans `pem`, `x25519`) ; dépendance publique de cette option (`KeyPair`, `Signature` dans ses signatures), déclarée dans `public-deps` ; **retirée de `xtask/Cargo.toml`**, où elle passe désormais par `t3dd_shader_build` | MIT | `getrandom` 0.4.3 et sa chaîne, déjà dans `Cargo.lock` et relues par l'étape `deny` (amendement 49 point 9) | admise ; aucune licence neuve |
| `t3dd_collections` (`ContentHash`, `ContentHasher`) | du dépôt | — | — | `blake3`, déjà contrôlée | admise : `t3dd_shader_package` et `t3dd_shader_build` n'appellent pas `blake3` directement |
| `serde`, `serde_json`, `bytemuck` | pile | — | — | contrôlées | admises |
| `t3dd_gpu` | du dépôt | dans `t3dd_shader_build` sous son option `compile` seulement (pas sous `signing`) : la table des chemins, pour juger les noms de capacités (§3.4) | — | — | admise ; **pas** dans `t3dd_shader_package` |
| `notify` | `=9.0.0` (2026-11-21), épinglée | dans `t3dd_shader_build`, sous son option `service` seulement : options par défaut (`macos_fsevent`) ; ni `serde`, ni `tokio`, ni `futures`, ni `macos_kqueue` | CC0-1.0 | résolue le 2026-12-14 pour `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`, `x86_64-pc-windows-msvc` et toutes les cibles : `notify-types` 2.3.1 (MIT OR Apache-2.0), `walkdir` 2.5.1 et `same-file` 1.0.6 (Unlicense OR MIT), `xxhash-rust` 0.8.21 (BSL-1.0), `log` 0.4.35, `bitflags` 2.13.2, `libc` 0.2.191 (MIT OR Apache-2.0) ; macOS : `objc2-core-foundation` et `objc2-core-services` 0.3.2 (Zlib OR Apache-2.0 OR MIT) ; Linux : `inotify` 0.11.5 et `inotify-sys` 0.1.8 (ISC), `mio` 1.2.6 (MIT) ; BSD et iOS : `kqueue` 1.2.1, `kqueue-sys` 1.1.2 (MIT) ; Windows : `windows-sys` 0.61.2, `windows-link` 0.2.1 (MIT OR Apache-2.0), `winapi-util` 0.1.11 (Unlicense OR MIT) | admise : `cargo deny check licenses` avec le `deny.toml` du dépôt, **« licenses ok »** sur toutes les cibles (2026-12-14) ; CC0-1.0, BSL-1.0, ISC et Zlib sont dans la liste blanche ; téléchargement permis par DEC-317 (licence de la liste blanche, version épinglée, raison écrite : §3.12) ; aucun `unsafe` chez nous (API sûre) |
| `t3dd_process_transport` | du dépôt | option `runs` (demandée), sans l'option `provider` ; sous `signing` seule, sans option (`programs_on_path`, demandée, hors de toute option) | — | `rustix` (Unix), `process-wrap` 11.1.0 (Windows), déjà contrôlées par `core.md` amendement 74 point 15 | admise (crate du moteur) |
| `t3dd_user_folders` | du dépôt | sous `signing` : le dossier de données de la personne, où vit la graine | — | — | admise (le socle) |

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
`t3dd_process_transport`, qui n'a aucun `unsafe` (ses appels au système passent par `rustix` et
`process-wrap`, sûrs), et dont la fin arrive sans sondage. Recherche du 2026-12-11 : liaisons Rust de Slang (`shader-slang`,
`slang`, `minislang`) ; toutes passent par une liaison C, donc `unsafe`. La projection en mémoire est
écartée pour la même raison. Bibliothèques tierces à `unsafe` interne : `rkyv` (accès vérifié),
`blake3` (par `t3dd_collections`), `ed25519-compact`, déjà admises. **B-GPU-8 mesure sans `unsafe` neuf** : les temps de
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
| Attendre un processus fils dans une tâche | simple | tient un worker de l'ordonnanceur tout le temps de la compilation |
| Sonder la fin des compilateurs par `Child::try_wait` à chaque minuteur de service (le premier brouillon) | aucun fil de plus | un réveil toutes les quelques ms même quand rien ne finit (D16), un retard d'une demi-période sur chaque fin, et **aucun arrêt de l'arbre** : un compilateur qui lance des enfants (`cargo gpu`, `slangc` appelant DXC) les laisserait vivre après son arrêt ; une seconde écriture de ce que `t3dd_process_transport` fait déjà (DEC-072) |
| Relever les dates des sources toutes les 100 ms (le premier brouillon) | aucune dépendance | coûte au repos (D16) ; 50 ms de retard moyen sur un banc qui vise 250 ms ; `notify` est permis (DEC-317) et ne coûte rien au repos |
| Le format du paquet dans le module `t3dd_shader` | une crate de moins | l'outil lierait le module entier (installation, réglages, commandes) pour quelques types ; l'export web aussi (D14) |
| Une clé de développement propre à l'outil des shaders, à côté de celle de l'outillage (le brouillon d'avant : `shader_build.key.create <path>`) | l'outil maître de sa clé | deux clés publiques de confiance pour une même machine : l'éditeur, lancé sous l'une, refuserait les paquets de l'autre, et chaque alternance de la variable reconstruirait la frontière ; une seconde écriture du tirage et des droits (DEC-072) |
| Laisser l'écrivain de la table dans l'outillage et l'écrire une seconde fois dans l'outil | aucun déplacement | deux écritures d'une forme que lit une frontière : la première qui change casse l'autre en silence |
| Mettre la signature avec la forme de la table, dans `t3dd_shader_package` | une crate de moins à prendre pour l'outillage | une crate liée par le jeu porterait la signature et la clé privée : du code d'un jeu pourrait signer (`gpu.md` §3.14, P94) |
| `t3dd_shader_package` dépendant de `t3dd_gpu` (le brouillon d'avant) | les noms de capacités typés | le format n'emploie aucun type de `gpu` ; l'outillage tirerait la couche GPU pour écrire une table |
| Un bloc de données poussées libre, rempli par API par le générateur | toute forme permise | trois dispositions à générer et à garder égales ; la forme close du §3.7 suffit au bloc, les structures riches sont lues par indice |
| Poser la clé dans le terminal par `eval` des lignes `shell_exports` (le brouillon d'avant) | aucune commande neuve | un geste à la main à chaque terminal, propre aux shells POSIX (rien sous la console de Windows), et la clé laissée dans l'environnement de tout ce que le terminal lance ensuite ; `dev.program.launch` la donne au seul enfant, partout |
| Lancer `slangc` dans l'outillage par `ToolRuns` sous l'option `signing` | une seule voie de lancement | `signing` tirerait `ToolRuns` dans l'outillage, qui a déjà son lancement (`xtask/src/process.rs`) ; la part commune est la lecture de la sortie, pure, partagée ; dans l'outil, `slangc -v` passe par `ToolRuns` |
| Un état « non exécuté : sans carte » dans le lanceur d'essais (le brouillon d'avant) | un compte rendu plus fin | une seconde voie à côté du garde déjà écrit et essayé (`sealed_tests`, `sealed-draw`, `sealed_required_crates`) ; le garde existant dit déjà quand un essai n'a pas tourné |
| Lier la bibliothèque de Slang | appels plus rapides | `unsafe` ; repris par la règle de bascule si la mesure l'exige |
| `naga` comme chaîne commune | Rust pur | modèle de liaison et mesh non couverts partout ; gardé pour WGSL |
| Artefacts embarqués par script de build | un fichier de moins | DEC-094 |
| Purge par minuterie | mémoire | SHD-F9 |
| Heuristiques sur le cache du pilote | moins de créations | SHD-F15 |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-3 (tel qu'il est promis) | une sortie de livraison chargée puis jouée 60 s, réglages par défaut ; le compteur `created_after_load` de `gpu` (toutes causes) | `no_pipeline_created_after_load` (`gpu.md` §12, gardé tel quel, lot `gpu-L6`) ; `whole_inventory_prepared_before_load_done` (`shader-L1`) ; `bench/pipelines-chargement` | 0, bloquant |
| C-3 sous la lecture (a) de la question 1 (seulement si elle est tranchée ainsi) | la même scène, plus le scénario progressif ; le compteur par cause de `gpu` (G-S4) | `no_on_demand_creation_with_complete_inventory` (`shader-L1`, écrit seulement alors) ; `bench/pipelines-chargement` | `on_demand` = 0, bloquant ; les autres causes publiées |
| D6, EX-21 | 100 cas imprévus injectés | `bench/pipelines-imprevus` | aucune image au-delà de la période + 0,5 ms due à eux ; image égale à la tolérance du §3.9 |
| Q-4 | temps de la porte : à froid, avec cache, avec archive ; **à un worker et à tous** ; ordres `longest_first`, `first_use`, `declared` comparés | `bench/pipelines-chargement` | proposé ≤ 1 s pour 2 000 pipelines avec cache ou archive |
| C-6 et créations d'avance (lecture (a)) | scénario « chargement progressif » avec et sans `Ahead` | `bench/pipelines-chargement` | C-6 tenu ; fixe `shader.ahead.max_per_second` |
| Poids du paquet | octets par API, mémoire tenue, pipelines résidents | `bench/pipelines-chargement` | publié |
| EX-20, Q-3, budgets | axe joué sous trois sortes ; comptes des recettes | `bench/shader-variantes` | publié par API ; fixe les défauts des budgets |
| EX-9 | enregistrement → pipeline prêt ; temps d'image de l'éditeur pendant 20 compilations | `bench/shader-rechargement` | médiane ≤ 250 ms ; p99 de l'image ≤ sa période |
| Temps de compilation | par travail, lancement contre bibliothèque, cache ; mémoire de pointe d'un `slangc` ; p99 (fixe `job.deadline_ms`) | `bench/shader-compilation` (préparatoire) | règle de bascule du §3.11 |
| B-GPU-7 | Metal 4 : création, archive, non spécialisé contre spécialisé, sérialiseur ; Metal 3 : création par fonction de fin, compilation concurrente maximale allumée et éteinte | `bench/prep-gpu-pipelines` | décide `pieces.mode` |
| B-GPU-8 | les chaînes vers Metal dont l'outil est admis : (1) `slangc` vers `metallib` directement (capacité `metallib_4_0`), (2) par MSL et `metal`, (3) par SPIR-V et `spirv-cross` ; la chaîne (4), par DXIL et le convertisseur d'Apple, **attend la question 7** (DXC) et la lecture de la licence du convertisseur : déclarée « non mesurée », sans conclure contre elle ; disposition scalaire ; shaders de tuile ; couverture de rust-gpu 0.11.0 (seconde partie, après la question 5) | `bench/prep-shaders-metal` (préparatoire, lot `bench-prep-shaders-metal`, le nom de `renderer.md` §14.1 ; peut partir tout de suite) | décide la chaîne de Metal parmi les chaînes mesurées, et le chemin Rust |
| C-8 | parité des domaines `shader` et `shader_build` | `parity_mcp_schemas`, `parity_utcp` | 100 % |
| C-9 | couverture des réglages `shader.*` et `shader_build.*` | `settings_coverage` | 100 % |

**Un essai qui exige une carte, des shaders scellés ou `slangc` ne compte jamais comme passé sans
avoir tourné.** Il se range **sous le garde qui existe déjà** (`workspace.md` amendement 49 point 6,
amendement 50 points 7 et 16), sans étape neuve ni amendement :

1. **le module `sealed_tests`** de sa crate (`src/sealed_tests/mod.rs`, un fichier par lot dessous, `src/sealed_tests/<lot>.rs`, pour que deux lots ne possèdent jamais le même fichier ; compilé dans la bibliothèque, lu
   par `--lib`) ; chaque essai y porte `#[ignore = "run by the step sealed-draw of tools/check.sh, with
   the sealed test shaders"]` : ni `test` ni `test-all-features` ne le lancent ;
2. **l'étape `sealed-draw`** de `tools/check.sh` le lance, après avoir compté elle-même les essais du
   module (`--ignored --list`), et exige « N passed » et aucune ligne `skipped:` ;
3. **`sealed_crates` et `sealed_required_crates`** : le lot qui écrit le premier essai scellé d'une
   crate y ajoute la crate, une ligne dans chacune (la seule qu'il écrive dans le script, par exception
   dite à son départ) ; une crate de `sealed_required_crates` sans essai scellé fait échouer l'étape là
   où le sceau a compilé.

**Sans `slangc`**, l'essai lancé par son nom est **sauté et le dit** (`skipped: no slangc`, ou
`skipped: no sealed test shaders (run cargo xtask call dev.test_shaders.generate and export what it
says)` sans le paquet), comme le veut l'amendement 49 ; l'étape, sur un hôte d'Apple où le sceau n'a
pas trouvé `slangc`, ne lance rien et dit « not run, slangc is missing on this Apple host ». **Hors des
systèmes d'Apple**, les modules scellés de ces crates sont vides au premier temps (`#[cfg(target_vendor
= "apple")]`, comme ceux des crates de Metal) : la chaîne mesurée est celle de Metal, et le sceau ne
cherche pas `slangc` hors d'Apple (il y dit `not_apple`). Leurs essais sous Vulkan et Direct3D 12
viennent avec une machine de ces API (DEC-148), sous le même garde élargi alors (demande à
`workspace.md`, §13.6, prérequis d'aucun lot). **Les essais de `shader-L1` qui créent un pipeline** prennent la clé de la machine. Ils lisent le paquet
d'essai que fait l'outillage (`T3DD_TEST_SHADERS`) : **les sources de `dev.test_shaders.sources`**, au
défaut `crates/t3dd_metal_bridge/tests/shaders/` (`triangle.slang`, `depth_pair.slang`,
`write_args.slang`, écrites par `metal-pont-dessin`), compilées en `metallib` et signées par la clé de
la machine ; aucune source neuve. Ils l'enveloppent dans le format `rkyv` par `t3dd_shader_package`
**sans rien signer** (la table et sa signature reprises telles quelles) et le donnent au **moteur de
référence** de `t3dd_gpu`, construit sous la clé que posent les étapes de `tools/check.sh`. **Le moteur
de référence ne vérifie pas le sceau aujourd'hui** (`crates/t3dd_gpu/src/reference/` n'a pas de
`verify_package`) : **demande G-S9 à `gpu.md`** (§13.6), portée par **`gpu-L6`**, qui écrit déjà la
création des pipelines dans ce moteur : il vérifie le sceau comme les frontières (signature de la table
sous `gpu.shader.trust_key`, empreinte de chaque artefact comparée en lisant ses octets, capacités
comparées à celles qu'il porte), avec les mêmes refus (`gpu.artifact_unsealed`,
`gpu.artifact_needs_unsupported`) ; il n'exécute pas les octets `metallib`, il les empreinte seulement.
Sans G-S9, ces essais ne prouveraient rien du sceau : `shader-L1` attend donc `gpu-L6` avec G-S9.
**L'essai de la clé étrangère** (`foreign_key_package_refused`) signe sa table par une graine d'essai
fixe **au moyen de `t3dd_shader_build::signing::sign`**, la seule écriture de la signature, jamais un
appel direct à `ed25519-compact`. Il **vit dans `t3dd_shader_build`** (module scellé, lot
`shader-build-L1`), qui prend `t3dd_shader` et le moteur de référence en dépendances de développement,
et non dans `t3dd_shader` : une dépendance de développement de `t3dd_shader` (couche 2) vers
`t3dd_shader_build` (couche 5) serait refusée par le contrôle des couches, qui juge **toutes** les
arêtes, celles de développement comprises (`UpwardDependency`, `xtask/src/crate_graph/layers.rs`) ;
le contrôle `tool-in-game`, lui, ne suit que les dépendances normales. Le refus d'une clé étrangère par
le moteur de référence lui-même est essayé par `gpu-L6` (G-S9).

Dans la table, **(scellé)** marque un essai du module `sealed_tests`, sous le garde ci-dessus (il
exige une carte, des shaders scellés ou `slangc`) ; les autres sont des essais ordinaires.

| Essai | Lot |
|-------|-----|
| `package_read_is_one_pass` ; `signed_table_form_is_unchanged` (la forme de l'outillage, octet pour octet, sur une table fixée dans l'essai ; faute : un mot écrit gros-boutiste) | `t3dd_shader_package` : le premier à `shader-L1`, le second avec l'écrivain, à `shader-build-L1` |
| `layout_mismatch_refused_at_load`, `variant_lookup_allocates_nothing`, `idle_shader_module_does_nothing_per_image`, `unknown_pipeline_in_a_shape_is_refused`, `wait_offline_refused_on_real_time_clock`, `package_is_read_by_a_background_work` (la lecture posée par `spawn_background`, rendue par `background_done` ; faute : une lecture au point de service, l'essai compte les lectures faites hors du travail), `variant_table_rebuilt_off_the_service_point` ; et, **(scellé)**, ceux qui vérifient ou créent depuis le paquet d'essai de l'outillage : `shared_struct_layout_checked_at_load`, `no_image_waits_on_a_pipeline`, `unforeseen_draws_with_branching`, `unforeseen_counted_once`, `whole_inventory_prepared_before_load_done`, `nothing_created_after_load_by_default`, `shape_pipeline_list_admitted_into_the_gate`, `gpu_chosen_list_slot_falls_back_without_waiting`, `prepared_key_is_the_drawn_key`, `pipelines_stay_resident_by_default`, `reconfigure_keeps_old_render_until_ready`, `level_switch_creates_nothing`, `compute_pipelines_prepared_at_load`, `missing_capability_is_named`, `package_load_unload_round_trip`, `package_in_use_is_not_unloaded` | `shader-L1` |
| `same_sources_same_package_bytes`, `job_cache_hit_compiles_nothing`, `budget_exceeded_fails_the_build`, `new_axis_reports_its_cost`, `generated_files_follow_the_hash_of_their_sources`, `machine_key_is_the_one_of_the_tooling` (la graine lue par l'outil et par l'outillage dans un même dossier de données d'essai donne la même clé publique ; faute : une seconde graine), `compiler_crash_fails_one_job`, `hung_compiler_tree_stopped_at_deadline`, `cancel_stops_every_compiler_tree`, `no_worker_waits_on_a_process`, `slangc_found_in_the_shared_order` (réglage, puis variable, puis chemin) ; **(scellé)** : `foreign_key_package_refused` (une table signée par une graine d'essai fixe, par `signing::sign`, refusée par `gpu.verify_package` du moteur de référence), `shared_structs_match_their_slang_source`, `bindings_out_of_date_fail_the_check`, `push_layout_identical_on_all_targets`, `push_block_outside_its_shape_is_refused`, `bindings_follow_the_convention`, `capabilities_read_from_the_compiled_bytes` (SPIR-V : `OpCapability` traduites ; une capacité sans traduction refusée ; DXIL après la question 7), `branching_matches_specialized_image`, `float_targets_compared_with_relative_tolerance` | `shader-build-L1` |
| `tool_runs_start_and_end_without_polling`, `tool_run_past_its_deadline_stops_its_tree`, `tool_runs_past_capacity_answer_busy`, `programs_on_path_finds_the_first` | lot de `core.md` (`core-lancements-ponctuels`, demande du §13.6) |
| `constant_axis_creates_no_program` (scellé), `axis_measure_writes_three_kinds` (scellé) | `shader-constantes` |
| `fast_link_compiles_no_code` (scellé) | `shader-morceaux` |
| `driver_change_recompiles_at_next_load_only`, `inventory_complete_without_capture`, `archive_hit_skips_compile` (scellé), `one_state_database_per_xbox_output` | `shader-archives` |
| `reload_keeps_old_pipeline_until_new_ready`, `reload_error_points_to_file_and_line`, `reload_uses_shader_objects_on_vulkan` (scellé ; sur une machine Vulkan, DEC-148), `save_by_rename_is_seen_once`, `unchanged_content_compiles_nothing`, `idle_service_reads_no_file`, `watch_failure_falls_back_to_polling` | `shader-rechargement` |
| `rust_target_blocked_until_bench`, `no_nightly_outside_isolated_tools` (extension de l'essai de T-WEB-10) | `shader-rust` |
| `release_after_unload_by_use_not_by_timer`, `no_on_demand_creation_with_complete_inventory` | `shader-d-avance` (seulement si la question 1 est tranchée (a)) |
| `target_mismatch_is_refused_at_graph_compile`, `fallbacks_declared_with_their_pipeline` | `graphe-accord-pipelines` (`render-graph.md`, demande du §13.6) |

**Module** : le poids de `t3dd_shader` dans un jeu livré est publié avec et sans lui. **Exemple** :
`examples/p2-fenetre` dessine son triangle par un pipeline préparé à la porte (`exemple-L3`).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| **Seulement si la question 1 est tranchée (a)** : D6 du brief de P2 (« zéro compilation de pipeline après le chargement, compteur à l'appui »), C-3 de la règle 05, la recommandation R7 (g) de l'étude GPU et l'essai `no_pipeline_created_after_load` de `gpu.md` comptent **toute** création après le chargement ; la lecture (a) ne compterait que les créations **à la demande**, les créations d'avance du chargement progressif étant publiées à part. C'est le retrait d'une promesse validée : il ne se fait que sur la réponse du mainteneur (DEC-264), par l'agent qui conduit, dans les quatre textes ensemble | un monde ouvert crée des pipelines pendant le jeu, sous plafond et budget, comptés et publiés ; C-6 mesuré avec et sans | sans objet si la réponse est (b) ou si la question reste ouverte : le design tient alors la promesse telle quelle (§3.8) |
| **Rust-GPU dans un outil isolé avec sa chaîne de nuit** (modèle de DEC-212, qui ne couvrait que l'export web) ; l'essai de T-WEB-10 étendu à cet outil | une chaîne de nuit de plus sur le poste ; les crates de shaders en Rust hors du workspace | quand rust-gpu tourne en stable ; ou question 5 si le mainteneur préfère P7 |
| **`slangc` lancé à part au lieu de la liaison `shader-slang` 0.1** que nomme `04-stack-imposee.md` | le lancement d'un processus par travail ; chiffré par `bench/shader-compilation` | règle de bascule du §3.11 |
| Le chemin Rust n'est pas livré pour Metal et Direct3D 12 avant B-GPU-8 | un projet en Rust ne cible d'abord que Vulkan, dit et bloqué | seconde partie de B-GPU-8 |
| Direct3D 12, Vulkan, la base d'états et les morceaux ne sont pas mesurés ici | « non mesuré » | première machine de ces API (DEC-148) |
| Les noyaux de `t3dd_gpu_kernels` lus du paquet du moteur, non « embarqués » | un fichier à livrer | précision demandée à `gpu.md` |
| Sans l'amendement d'`ordonnanceur.md`, la porte prépare sous Vulkan et Direct3D 12 à la largeur de la famille de service (un seul worker sur un PC de seize cœurs d'un seul niveau) | chargement à froid plus long sur ces machines (publié à un worker) ; aucun effet sur Metal | à l'amendement, qui n'est le prérequis d'aucun lot |
| Une dépendance neuve, `notify` 9.0.0, dans une crate d'outil (jamais dans un jeu) | une crate et sa chaîne (§10), licences contrôlées | permise par DEC-317 ; montrée au mainteneur à son retour |

### 13.2 Risques

| Risque | Ce qui le lève |
|--------|----------------|
| Le Metal de Slang est « expérimental » | B-GPU-8 compare les chaînes admises (trois, la quatrième après la question 7) avant `shader-build-L1` |
| La variante à branchements dépasse la période (× 4,6 sur l'exemple d'Apple) | elle ne sert qu'au cas imprévu, compté ; bancs de C-6 et C-10 invalides s'il en reste (§1) |
| La première porte d'un très grand jeu est longue (tout l'inventaire, au défaut) | ordre « le plus long d'abord », archives et cache du pilote ; mesuré à froid et avec cache ; la question 1 si le mainteneur veut une autre lecture |
| Les créations d'avance pendant le jeu tiennent un worker de service (lecture (a)) | plafond et budget par seconde, C-6 mesuré |
| Le sérialiseur de Metal 4 plante sous plusieurs fils (fil 856142, étude GPU) | un seul fil l'écrit (`gpu.md`) ; B-GPU-7 |
| Un inventaire incomplet dans un jeu livré | capture en développement ; `inventory_complete_without_capture` ; repli juste |
| La disposition scalaire diffère selon la cible (les vecteurs à trois composantes de Metal) | `push_layout_identical_on_all_targets` ; repli : règle `std430` de Vulkan, par amendement |
| Un disque réseau ne donne aucun événement de fichier | le service le dit et passe au `PollWatcher` (§3.12) |
| La surface `ToolRuns` de `t3dd_process_transport` n'est pas écrite à temps | `shader-build-L1` l'attend ; elle reprend des modules déjà écrits et essayés, un lot court (§14) |

### 13.3 Ce qui n'a pas pu être vérifié

- Que les constantes de spécialisation de Slang deviennent des constantes de fonction de Metal, la
  disposition scalaire et les shaders de tuile sous chaque chaîne de Metal : B-GPU-8.
- Le billet d'Epic du 2025-02-04, lu par extraits.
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
dans `docs/plan/ETAT.md` et dans le rapport. **Trois restent au mainteneur** : **la 1**, qui retirerait
une promesse écrite (DEC-264) ; **la 7**, une licence hors de la liste blanche (DEC-061) ; **la 5**, qui
étend DEC-212 (une chaîne de nuit hors de l'export web). Tant qu'elles ne sont pas tranchées, le design
tient sans elles : C-3 reste tel qu'il est promis (question 1), la part DXIL de `shader-build-L1` et la
chaîne (4) du banc attendent (question 7), le lot `shader-rust` ne part pas (question 5).

1. **(au mainteneur) Ce que compte C-3 dans un monde ouvert.** Aujourd'hui, le brief de P2 (D6), la règle 05, l'étude
   (R7 g) et `gpu.md` (essai `no_pipeline_created_after_load`) comptent **toute** création après le
   chargement ; le design le tient tel quel, et rien ne change si vous ne répondez pas. (a)
   **Recommandé** : C-3 ne compte que les créations **à la demande** (`on_demand` = 0, bloquant) ; les
   créations faites d'avance par le chargement progressif d'un monde ouvert, les reconfigurations et
   les rechargements sont publiés à part ; cela retire une promesse écrite, donc les quatre textes
   s'amendent ensemble (§13.1), `gpu.md` reçoit G-S4 et un lot de plus (`shader-d-avance`) s'ajoute ;
   (b) garder C-3 tel qu'il est : tout l'inventaire du jeu se prépare au premier chargement (plus long
   au premier lancement d'un grand jeu, tous ses pipelines résidents).
2. **(à l'agent qui conduit) Un cas imprévu après le chargement.** (a) **Recommandé** : variante à branchements tout de suite,
   spécialisée au chargement suivant ; (b) spécialisée en fond tout de suite (comme Godot ; une
   création après le chargement, qui ferait bouger C-3) ; (c) sauter le dessin.
3. **(à l'agent qui conduit) La chaîne de Metal.** (a) **Recommandé** : la trancher par B-GPU-8 entre quatre (`slangc` vers
   `metallib` directement, par MSL, par SPIR-V, par DXIL et le convertisseur d'Apple), n'en garder
   qu'une ; la quatrième attend la question 7 et la lecture de la licence du convertisseur : le banc
   la dit « non mesurée », et le choix se fait entre les trois mesurées, sans conclure contre elle ;
   (b) prendre tout de suite DXIL et le convertisseur d'Apple (mûr, sans constantes de
   fonction, la chaîne d'Unreal ; elle dépend alors de la question 7).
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

Aucune qui bloque. Utile à P3 : le nombre de pipelines d'Unreal sur les scènes `cmp-*`, par sa
statistique, lancé par le mainteneur (DEC-068).

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte, et quand |
|--------|---------|------------------------|
| `gpu.md` | **G-S1** : `GpuDevice::replace_pipeline(id, desc)` — même identifiant, objet natif changé au point de service quand le nouveau est prêt | amendement, avant `shader-rechargement` |
| `gpu.md` | **G-S2** : garder avec le pipeline `PipelineReads`, `TargetShape` et **ses deux replis** (variante à branchements, matière neutre), lisibles par `GpuDevice::pipeline_reads(id)`, `pipeline_targets(id)`, `pipeline_fallbacks(id)` | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S3** : **`gpu-L6` livre les types de la forme d'un pipeline** — `PipelineDesc` (avec un nom pour les outils, T-GPU-16), `PipelineKind` (étages en `SealedArtifact`), `FixedState`, `TargetShape`, `PipelineReads`, `ConstantValue`, `PieceUse`, avec le contenu du §3.4 — et `GpuDevice::pipeline_key(&desc)`, la clé repliée selon les états dynamiques portés. **Le gabarit et les échantillons multiples** : `FixedState` les porte dès `gpu-L6` (aucun champ retiré), mais sous Metal, tant que le lot `metal-gabarit-echantillons` (`gpu.md` amendement 65, lignes 7 et 18) n'est pas fusionné, une description qui en demande est **refusée à la création, avant tout appel natif, par `gpu.stencil_or_samples_unsupported`** ; `shader` remonte ce refus tel quel (`shader.pipeline_failed`, avec le code de `gpu` et la recette), jamais un pipeline faux en silence ; les recettes de la première image n'en demandent aucun | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S4, seulement si la question 1 est tranchée (a)** : une cause donnée à `create_pipeline` (`load`, `ahead`, `reconfigure`, `on_demand`, `reload`) ; les compteurs par cause ; C-3 lit `on_demand`. **Sinon, rien** : `created_after_load` et `no_pipeline_created_after_load` restent tels qu'ils sont validés | amendement, avant `shader-d-avance` (jamais avant la réponse) |
| `gpu.md` | **G-S5** : vider le cache du pilote (`GpuDevice::clear_pipeline_cache`) ; **G-S6** : exporter l'archive moissonnée par le sérialiseur de Metal 4 vers un chemin donné (`GpuDevice::export_harvested_archive`) | amendement, avant `shader-archives` |
| `gpu.md` | **G-S7** : les programmes partiels de Direct3D 12 sont établis (Agility 1.620, palier `D3D12_PARTIAL_GRAPHICS_PROGRAMS_TIER_1_0`, [spécification](https://microsoft.github.io/DirectX-Specs/d3d/PartialGraphicsPrograms.html)) : mettre à jour la capacité et l'objet de morceaux du §3.14 | amendement, avant `shader-morceaux` |
| `gpu.md` | **G-S8** : (a) sous Metal 3, créer par la fonction de fin (`newRenderPipelineStateWithDescriptor:completionHandler:` et ses jumelles de calcul) au lieu d'une tâche par création, et allumer `shouldMaximizeConcurrentCompilation` de l'appareil pendant une porte, l'éteindre à `mark_loading_done` (WWDC23 10127) ; (b) sous Vulkan, essayer d'abord chaque création avec `VK_PIPELINE_CREATE_FAIL_ON_PIPELINE_COMPILE_REQUIRED_BIT` (cœur de 1.3) : ce que le cache tient est servi tout de suite, le reste part en tâche de fond | amendement, avant `gpu-L6` pour (a) (chemin Metal 3 écrit, DEC-241) ; (b) avec la première machine Vulkan |
| `gpu.md` | §3.15 : `t3dd_gpu_kernels` porte ses sources et structures générées ; ses artefacts viennent du paquet du moteur | même amendement que G-S3 |
| `gpu.md` | **G-S9** : **le moteur de référence vérifie le sceau** comme les frontières : `verify_package` (signature Ed25519 de la table sous `gpu.shader.trust_key`, par `ed25519-compact` sans option, comme la frontière), empreinte de chaque artefact comparée en lisant ses octets, capacités exigées comparées à celles qu'il porte ; mêmes refus (`gpu.artifact_unsealed`, `gpu.artifact_needs_unsupported`) ; il n'exécute pas les octets, il les empreinte ; essais `reference_refuses_an_unsealed_artifact`, `reference_refuses_a_foreign_key` | amendement, avant `gpu-L6`, qui le porte (il écrit la création des pipelines dans ce moteur) |
| `gpu.md` | **note jumelle à l'amendement 62 ligne 16 (b)** : la clé publique de développement pour l'éditeur et les exemples est posée par l'outillage (`dev.program.launch`, `workspace.md`, demande (1) ci-dessous), avec le code de clé de ce design (`t3dd_shader_build`, option `signing`) ; la phrase « c'est elle qui pose la clé publique » est tenue ainsi, et la ligne 16 (b) renvoie à cette note | note de précision, avec l'amendement de `workspace.md`, validable par l'agent qui conduit (DEC-233) |
| `render-graph.md` | **Rien à changer pour S1** : la liste que tient la forme compilée, écrite par `graphe-L1` comme le design validé le dit, est reçue par `ShaderSystem::admit_shape` (§3.8). **Amendement en deux points**, porté par un lot neuf après `graphe-L1`, **`graphe-accord-pipelines`** (fichiers neufs `crates/t3dd_render_graph/src/compile/pipeline_accord.rs` et `crates/t3dd_render_graph/tests/pipeline_accord.rs` ; une ligne `mod` dans le module de compilation, couture nommée à son départ) : (2) **le refus des cibles qui ne s'accordent pas** à la compilation du graphe, lues par `pipeline_targets` (G-S2) : code `render_graph.target_mismatch`, sauf cibles flexibles sous Metal 4 ; essai `target_mismatch_is_refused_at_graph_compile` ; (3) **les replis déclarés d'eux-mêmes** : la compilation ajoute à chaque passe les replis de chaque pipeline qu'elle déclare (`pipeline_fallbacks`, G-S2) et les met dans la liste de la forme ; aucune règle d'auteur ; essai `fallbacks_declared_with_their_pipeline` | amendement de `render-graph.md` écrit par l'architecte, validé par le mainteneur avec ce design ; le lot part après `graphe-L1` et `gpu-L6` |
| `ordonnanceur.md` | un travail **non coupable** déclaré « préparation » est admis sur les **workers de frame quand aucune piste ne joue** (écran de chargement), **et seulement là** ; il retourne à la famille de service dès qu'une piste joue | amendement ; **prérequis d'aucun lot** de ce design : il élargit la porte sous Vulkan et Direct3D 12 quand il est écrit |
| `core.md` | (1) la façade remet à `ShaderSystem::admit_shape` la liste de chaque forme compilée pendant un chargement, et attend `LoadGate::pending() == 0` avant `mark_loading_done` | amendement, avant `exemple-L3` et `rendu-L1` |
| `core.md` | (2) **la surface `ToolRuns` de `t3dd_process_transport`**, sous une option `runs` (§3.11, esquisse au §4) : lancements ponctuels d'un programme quelconque, ses deux sorties dans deux fichiers créés par `create_new`, au plus `max_in_flight` à la fois (refus `Busy` au-delà), un fil d'attente par lancement en vol, échéance, annulation, arrêt de tout l'arbre et récolte, fin remise par `ServiceWaker` et lue par `take_ended` ; **les mêmes modules privés** de l'arbre et de l'attente que `ChildTransport` (aucune seconde écriture, DEC-072) ; rien de l'amendement 74 n'est retiré ; essais `tool_runs_start_and_end_without_polling`, `tool_run_past_its_deadline_stops_its_tree`, `tool_runs_past_capacity_answer_busy` | amendement de `core.md` écrit par l'architecte, validable par l'agent qui conduit (DEC-233 : il n'ajoute qu'une surface, ne retire rien) ; lot `core-lancements-ponctuels`, avant `shader-build-L1` |
| `core.md` | (3) **`programs_on_path` dans `t3dd_process_transport`**, hors de toute option (une fonction pure, sans `unsafe` : chaque dossier du chemin du système, joint au nom du programme, gardé s'il est un fichier), déplacée de `xtask/src/commands/check.rs`, qui l'appelle ensuite pour `bash` (`script_shell`, sous tous les systèmes) ; `t3dd_process_transport` devient une dépendance de l'outillage **pour toutes les cibles** (elle n'est aujourd'hui que sous `cfg(unix)`) ; ce lot touche donc `xtask/Cargo.toml` et `Cargo.lock` par exception ; la recherche de `slangc` de l'outil et de l'outillage l'appelle aussi (§3.11) : une seule écriture ; essai `programs_on_path_finds_the_first` | même amendement que (2), même lot `core-lancements-ponctuels` |
| `workspace.md` | (1) **remplacer une phrase de l'amendement 49 point 8.** La phrase « **Ni cet outil ni `tools/check.sh`** : `cargo run` de l'éditeur ou d'un exemple lit la variable de son shell » **est remplacée** par : « L'outillage pose la clé pour lancer l'éditeur ou un exemple en développement, par la commande `dev.program.launch` : elle lance `cargo run -p <paquet> [args]` avec `T3DD_GPU_SHADER_TRUST_KEY`, la clé publique de développement de la machine, dans l'environnement de l'enfant seul, tirée ou lue par la même fonction que le sceau ; elle ne compile aucun shader d'essai et refuse le profil `release`. » La ligne de la commande entre dans la table des commandes de l'outillage (esquisse au §3.11), avec ses codes `dev.program.*`, et le manuel de l'outillage gagne la section « Launch the editor or an example with the key of development: `dev.program.launch` ». Aucune promesse retirée : la demande de `gpu.md` amendement 62 ligne 16 (b) (« c'est elle qui pose la clé publique pour les builds de développement de l'éditeur et des exemples ») est tenue, par l'outillage, avec le code de clé de ce design ; (2) **noter** que `xtask/src/test_shaders.rs` et `xtask/Cargo.toml` appellent désormais `t3dd_shader_build` (option `signing`) et `t3dd_shader_package` (option `write`), par de fines enveloppes, et que la forme en dossier du paquet d'essai ne change pas | amendement de précision, écrit avec la validation de ce design, validable par l'agent qui conduit (DEC-233) ; (1) codé par un lot d'outillage neuf, **`outils-lancer-avec-la-cle`** (§14), qui peut partir dès l'amendement validé, sur la fonction de clé de l'outillage d'aujourd'hui, que `shader-build-L1` déplace ensuite sans en changer le nom ; (2) fait par `shader-build-L1`, par exception nommée |
| `workspace.md` | (3) plus tard, **le sceau cherche `slangc` aussi hors d'Apple**, pour que les modules scellés de `t3dd_shader_build` tournent sous Linux et Windows (SPIR-V, DXIL) sous le même garde | amendement ; **prérequis d'aucun lot** : avec une machine Vulkan ou Direct3D 12 (§12) |
| `docs/regles/05-criteres-chiffres.md`, `docs/plan/P2-gpu-et-presentation.md`, `docs/references/etude-gpu-shaders.md` (R7 g) | **seulement si la question 1 est tranchée (a)** : C-3 et D6 deviennent « créations de pipeline **à la demande** après le chargement : 0 » ; les autres causes publiées | l'agent qui conduit, à la validation, sur la réponse du mainteneur |
| `renderer.md` | recettes et matières par manifeste ; sommets lus par le shader ; demandes `ForLoad` ; une matière neutre par famille et par passe | son design (DEC-312, DEC-316) |
| `renderer.md` | **mettre à jour son §14.1** d'après celui-ci (§14.1) : `shader-L1` n'attend plus l'amendement d'`ordonnanceur.md` (il attend `gpu-L6` et `core-travail-de-fond`) ; `shader-build-L1` n'attend plus d'amendement de `workspace.md` (il attend `shader-L1`, `bench-prep-shaders-metal` publié et `core-lancements-ponctuels`, et sa part DXIL la question 7) ; « ses six demandes » deviennent : G-S2, G-S3, G-S8 (a) et G-S9 à `gpu.md`, les points (1) à (3) de `core.md` (la façade, `ToolRuns`, `programs_on_path`), et l'amendement de précision de `workspace.md` (§13.6) ; G-S4 seulement sous la lecture (a) de la question 1 ; la porte de `shaders-et-pipelines.md` est déléguée à l'agent qui conduit (DEC-318), et la question 10 est tranchée (DEC-318 : les lots du chemin se fusionnent avant la porte de P1) | amendement de précision de `renderer.md`, écrit par l'architecte avec la validation de ce design, validable par l'agent qui conduit (DEC-233) |
| `presentation.md`, `interface-de-jeu.md`, `mires.md` | leurs programmes du §3.14 en manifestes | leurs lots |
| `commandes.md` | domaines `shader` (module) et `shader_build` (crate d'outil, comme `mcp`) | au premier lot, par l'annuaire |
| `io-et-streaming.md` (P4) | la surveillance générale des fichiers reprend `notify` 9.0.0 (ou mieux, mesure à l'appui), et le service du rechargement des shaders passe par elle : une seule écriture | son design |
| `docs/architecture/crates.md`, `tools/crates.tsv` | `t3dd_shader` : « Shader recipes, inventory and pipeline preparation at load time; never waits: branching fallback » ; lignes neuves `t3dd_shader_package` (P2, couche 2, « The one format of a shader package: sealed artifacts, interfaces, recipes, inventory, read once, checked; the one writing of the signed table ») et `t3dd_shader_build` (P2, couche 5, « Shader build chain: Slang and Rust front ends run as separate processes, reflection, generated structures, budgets, sealed packages, system caches export, hot-reload service ») | `shader-L1` (les deux premières), `shader-build-L1` (la troisième) |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail. Deux lots ne possèdent jamais le même fichier. **Exceptions
nommées** : chaque lot après `shader-L1` (ou `shader-build-L1`) ajoute, par exception dite à son
départ, une ligne `mod` dans `src/lib.rs`, `src/settings/mod.rs`, `src/commands/mod.rs` et `src/sealed_tests/mod.rs` de la crate (ses essais scellés dans son fichier neuf `src/sealed_tests/<lot>.rs`),
et sa section du manuel (`docs/manual/shader.md`) ; ses réglages et ses commandes vivent dans ses
propres fichiers neufs (`src/settings/<lot>.rs`, `src/commands/<lot>.rs`).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `bench-prep-shaders-metal` (agent de mesures ; le nom de `renderer.md` §14.1, qui remplace `bench-b-gpu-8`) | **B-GPU-8**, banc préparatoire : compare les chaînes vers Metal **dont l'outil est admis** — (1) `slangc` vers `metallib`, (2) par MSL et `metal`, (3) par SPIR-V et `spirv-cross` — (temps de compilation, instructions, vitesse sur la carte par l'interface sûre de `t3dd_metal_bridge`), la disposition scalaire, les shaders de tuile ; **la chaîne (4), par DXC et le convertisseur d'Apple, attend la question 7** et la lecture de la licence du convertisseur (DEC-158) : déclarée « non mesurée », sans conclure contre elle, mesurée par une reprise du banc quand elle est admise ; la couverture de rust-gpu 0.11.0 (seconde partie) attend la question 5 | `bench/prep-shaders-metal/**` (neuf) | **rien** : outils tiers seulement, aucune crate du moteur ; **peut partir tout de suite** (comme le dit `renderer.md` §14.1) | rapport publié, une chaîne retenue parmi les mesurées |
| `core-lancements-ponctuels` | la surface `ToolRuns` de `t3dd_process_transport`, et `programs_on_path` déplacée de l'outillage (demandes (2) et (3) à `core.md`, §13.6) | fichiers neufs de la crate, nommés par l'amendement de `core.md` ; par exception : `xtask/src/commands/check.rs` (l'appel à `programs_on_path`), `xtask/Cargo.toml` (`t3dd_process_transport` pour toutes les cibles) et `Cargo.lock` | l'amendement de `core.md` validé | ses quatre essais ; `tools/check.sh` |
| `outils-lancer-avec-la-cle` (outillage, place ordinaire, hors des portes comme les autres lots `outils-*`) | la commande `dev.program.launch` (§3.11) : `cargo run -p <paquet> [args]` lancé par l'outillage, la clé publique de la machine dans l'environnement de l'enfant seul, l'arbre de l'enfant arrêté avec la commande ; profil `release` refusé ; aucune compilation de shader | fichiers neufs `xtask/src/commands/program.rs` et ses essais ; par exception : `xtask/src/commands/mod.rs` (le `mod` et l'entrée dans `SETS`), `xtask/src/commands/events.rs` si la commande émet un sujet, `docs/help/en/tools/workspace-tools.md` (sa section) | l'amendement de `workspace.md` (§13.6 (1)) validé ; `core-lancements-ponctuels` (l'arrêt de l'arbre sous tous les systèmes) | essais `program_launch_gives_the_key_to_the_child_only` (la variable vue par l'enfant, absente de l'environnement de la commande ; faute : `std::env::set_var`), `program_launch_refuses_release`, `program_launch_uses_the_key_of_the_seal` (même clé que `dev.test_shaders.generate` dans un même dossier de données d'essai) ; `tools/check.sh` |
| `shader-L1` | **Le module du jeu** et **le format** : `t3dd_shader_package` (format, lecture vérifiée) ; `t3dd_shader` : recettes et axes (`program`, `branch` ; `constant` traité comme `program` jusqu'à `shader-constantes`), variante à branchements, **remplissage** des types de `gpu`, demandes et besoins, porte de chargement (tout l'inventaire atteignable à la première porte), `admit_shape`, ordre « le plus long d'abord » et escalade, comptes de propriétaires (résidents au défaut), table des variantes (refaite par un travail de fond), lecture des paquets par un travail de fond (`spawn_background`), liste choisie par la carte, cas connus, matière neutre (mécanisme), politiques (dont `wait_offline`), compteurs ; commandes `status`, `pipeline.*`, `recipe.*`, `inventory.get/export/clear`, `prepare.*`, `fallback.list`, `package.list/load/unload`, `stats.read`, `trim` ; ses réglages | `crates/t3dd_shader_package/**` (neuf) ; `crates/t3dd_shader/**` sauf les fichiers neufs des autres lots, son module `src/sealed_tests/mod.rs` et son fichier `src/sealed_tests/load.rs` compris ; `docs/manual/shader.md` ; par exception dite au départ : deux lignes de `tools/crates.tsv` et de `docs/architecture/crates.md`, et dans `tools/check.sh` `t3dd_shader` ajouté à `sealed_crates` et à `sealed_required_crates` | `gpu-L6` (avec G-S2, G-S3, G-S8 (a) et G-S9) ; `core-travail-de-fond` (`core.md` amendement 86) ; l'outillage du sceau, déjà fusionné (`outils-sceau-essai`) ; **rien d'autre** (l'amendement d'`ordonnanceur.md` n'en est plus un prérequis) | essais `shader-L1` du §12, sur le backend de référence ; les essais scellés sur la machine de mesure, par l'étape `sealed-draw`, avec **la clé de la machine** (le paquet d'essai de l'outillage, signé par elle, jamais par une clé du lot) |
| `shader-build-L1` | **La chaîne Slang** vers les trois API (chaîne de Metal retenue par B-GPU-8, Slang 2026.24 épinglé), compilateurs lancés par `ToolRuns` (fins sans sondage, arbres arrêtés, échéance), validation, réflexion, capacités lues dans les octets (§3.4), bloc des données poussées et convention de liaison (`t3dd_binding.slang`, §3.7), structures générées, budgets et coût des axes, cache des travaux, assemblage ; **l'option `signing`** (clé de la machine, signature, `// t3dd-needs:`, recherche de `slangc`), **déplacée de l'outillage** ; l'écrivain de la table déplacé dans `t3dd_shader_package` ; commandes `run`, `cancel`, `check`, `status`, `source.list`, `variants.list`, `bindings.generate`, `artifact.export`, `job_cache.*`, `key.create` ; ses réglages ; **sa part DXIL attend la question 7** (sans elle, la cible Direct3D 12 reste bloquée et dite par `shader_build.status`) | `crates/t3dd_shader_build/**` sauf les fichiers neufs des autres lots, son module `src/sealed_tests/mod.rs`, son fichier `src/sealed_tests/chain.rs` et `shaders/t3dd_binding.slang` compris ; dans `t3dd_shader_package`, le fichier neuf de l'écrivain de la table (`src/signed_table.rs`) et sa ligne `mod` ; **par exception dite au départ** : `xtask/src/test_shaders.rs`, `xtask/Cargo.toml` et `Cargo.lock` (§3.11 : les écritures déplacées remplacées par de fines enveloppes, `t3dd_shader_build` avec `signing` et `t3dd_shader_package` avec `write`, la ligne `ed25519-compact` de l'outillage retirée ; la forme en dossier du paquet d'essai **gardée** ; **pas** `xtask/src/commands/check.rs`, à `core-lancements-ponctuels`) ; `crates/t3dd_geometry/src/shaders/generated.rs` (régénéré), `crates/t3dd_geometry/shaders/manifest.toml` (neuf) et, dans `crates/t3dd_geometry/tests/build.rs`, le retrait de `meshlet_header_follows_its_slang_source` (§3.7) ; dans `tools/check.sh`, `t3dd_shader_build` ajouté à `sealed_crates` et à `sealed_required_crates` ; **aucune ligne d'installation de `slangc` ni de DXC dans la CI** (sinon `sealed-draw` lancerait les essais sur carte sur la machine macOS de la CI, qui n'a pas de carte utilisable : les essais scellés tournent sur la machine de mesure) ; une ligne de `tools/crates.tsv` et de `docs/architecture/crates.md` ; | `shader-L1` ; `bench-prep-shaders-metal` publié ; `core-lancements-ponctuels` ; l'amendement de précision de `workspace.md` (§13.6 (2)) ; la question 7 pour la part DXIL seulement ; **pas** d'amendement de `workspace.md` pour le refus d'une crate d'outil dans un jeu (il existe déjà, `tool-in-game`) | essais `shader-build-L1` du §12, les scellés par `sealed-draw` sur la machine de mesure ; les essais de l'outillage (`seal_*`, `shipped_build_refuses_the_development_key`) et les essais scellés de `metal-pont-dessin` passent **sans changement** ; un paquet du triangle accepté par `gpu` sur Metal ; SPIR-V validé par `spirv-val` sur la machine de mesure, DXIL après la question 7 |
| `shader-constantes` | axes `constant` par API ; `axis.measure` ; `kind_overrides` | `crates/t3dd_shader/src/axis/constants.rs`, `src/commands/axis.rs`, `src/settings/constants.rs`, `crates/t3dd_shader/tests/constants.rs`, `crates/t3dd_shader_build/src/expand.rs` (neufs) | `shader-L1`, `shader-build-L1` | essais du lot ; `bench/shader-variantes` publié |
| `shader-morceaux` | morceaux par API, `pieces.mode`, politique `fast_link` | `crates/t3dd_shader/src/pieces.rs`, `src/settings/pieces.rs`, `crates/t3dd_shader/tests/pieces.rs` (neufs) | `shader-L1` ; G-S7 ; `metal-L2` | essais du lot ; B-GPU-7 publié |
| `shader-archives` | archive de Metal par familles, base d'états (une par sortie Xbox), export du sérialiseur, vidage du cache, import de la capture | `crates/t3dd_shader_build/src/archive/**`, `crates/t3dd_shader/src/commands/archive.rs`, `crates/t3dd_shader/tests/archives.rs` (neufs) | `shader-build-L1` ; G-S5, G-S6 ; `metal-L2` | essais du lot ; `bench/pipelines-chargement` à froid, avec archive, avec cache |
| `shader-rechargement` | service de compilation, surveillance des sources par `notify` et son repli, `package.reload`, substitution sous le même identifiant, objets de shader sous Vulkan, diagnostics ; commandes `service.*` | `crates/t3dd_shader_build/src/service/**`, `crates/t3dd_shader/src/reload.rs`, `src/settings/reload.rs`, `crates/t3dd_shader/tests/reload.rs` (neufs) ; par exception dite au départ : la clé `notify = "=9.0.0"` de `[workspace.dependencies]` et `Cargo.lock` | `shader-build-L1` ; G-S1 | essais du lot ; `cargo deny` repassé ; `bench/shader-rechargement` publié |
| `shader-rust` | outil isolé : `cargo gpu` (rust-gpu 0.11.0) et sa chaîne de nuit, SPIR-V vers les deux autres, réflexion, cibles bloquées jusqu'au banc ; essai de T-WEB-10 étendu | `crates/t3dd_shader_build/src/rust_front/**` (neuf) ; par exception dite au départ : l'essai de T-WEB-10 | `shader-build-L1` ; question 5 tranchée | essais du lot ; un shader Rust dessiné sous Vulkan sur une machine Vulkan (DEC-148) ; seconde partie de B-GPU-8 publiée |
| `shader-d-avance` (**seulement si la question 1 est tranchée (a)**) | valeur `ahead` de `after_load.creations`, créations d'avance et de reconfiguration sous plafond et budget, causes données à `gpu`, rendu après déchargement | `crates/t3dd_shader/src/ahead.rs`, `src/settings/ahead.rs`, `crates/t3dd_shader/tests/ahead.rs` (neufs) | `shader-L1` ; G-S4 ; les quatre textes de C-3 amendés | essais du lot ; scénario progressif de `bench/pipelines-chargement` |
| `editeur-shaders` (file unique de l'éditeur) | les vues du §9 « Dans l'éditeur » | à nommer par l'amendement d'`editeur.md` | P3b ; `shader-rechargement` | les vues n'appellent que des commandes du §9 |

`graphe-accord-pipelines` appartient à `render-graph.md` (§13.6) et `core-lancements-ponctuels` à
`core.md` ; ils sont listés ici parce que ce design les demande.

### 14.1 Le chemin de la première image 3D (DEC-316)

**Aligné sur `renderer.md` §14.1 (VALIDÉ par délégation, DEC-317)**, mêmes lots, même ordre, mêmes
noms, avec ce que DEC-318 a changé depuis : **la validation de ce design est déléguée à l'agent qui
conduit**, après trois lectures de conformité, et **la question 10 de `renderer.md` est tranchée** :
les lots du chemin se fusionnent dès leur relecture complète, leur conformité et leur contrôle complet,
avant la porte de P1 (qui reste au mainteneur). Plus aucun lot du chemin n'attend le mainteneur, sauf
la part DXIL de `shader-build-L1` (question 7), hors du chemin de Metal. Ce qui suit reprend la table
de `renderer.md` pour les lots qui touchent les shaders, et dit ce que ce design y change ; la mise à
jour de `renderer.md` §14.1 est demandée au §13.6.

| Ordre | Lot | Design | Ce qu'il apporte à l'image | Attend | Sans le mainteneur ? |
|:---:|-----|--------|----------------------------|--------|:---:|
| 1 | `bench-prep-shaders-metal` | ce design (B-GPU-8) | le choix mesuré de la chaîne vers Metal, parmi les chaînes admises | un agent de mesures ; la chaîne (4) attend la question 7 | **oui, tout de suite** (banc préparatoire, outils tiers) |
| 1 | `graphe-L1` | `render-graph.md` | les passes déclarées, la liste de pipelines de chaque forme | lancé ; fusion permise par DEC-318 | oui ; rien n'y change (§3.8) |
| 1 | `metal-pont-dessin` | `gpu.md` (G-R2, amendements 62 et 65) | la frontière Metal qui dessine et calcule depuis des shaders scellés ; la convention de liaison 0, 1, 2 | G-R2 validé ; une place de frontière (DEC-242) | oui |
| 1 | `gpu-L7` | `gpu.md` | les portées de temps de la carte | `gpu-L3` (fusionné) | oui (DEC-318) |
| 1 | `core-travail-de-fond` | `core.md` (amendement 86) | le travail de fond d'un module, par lequel `shader` lit ses paquets et refait ses tables | l'amendement 86 validé ; la fusion de `lot/doublons-40-noms-restants` | oui |
| 1 | `core-lancements-ponctuels` | `core.md` (demandes (2) et (3), §13.6) | les compilateurs lancés sans attente, arbres arrêtés ; une seule recherche d'un programme dans le chemin | son amendement écrit et validé ; il peut l'être avant la validation de ce design | oui, une fois son amendement validé par l'agent qui conduit |
| 2 | `gpu-L5` | `gpu.md` | la soumission qui reçoit les accès déclarés des bandes | `gpu-L3` (fusionné) ; `metal-pont-dessin` | oui (DEC-318) |
| 2 | `gpu-L6` | `gpu.md` | les types d'un pipeline, sa création en fond | `gpu-L3` (fusionné) ; ce design validé ; G-S2, G-S3, G-S8 (a) et G-S9 écrits et validés (G-S4 **seulement** sous la lecture (a) de la question 1) | oui, après la validation par l'agent qui conduit |
| 3 | `shader-L1` | ce design | les pipelines demandés au chargement, jamais pendant le jeu | `gpu-L6`, `core-travail-de-fond` (**plus** l'amendement d'`ordonnanceur.md`) | oui |
| 3 | `metal-dessin` | `gpu.md` (G-R2) | les dessins et lancements encodés sous Metal | `metal-L1` (fusionné), `metal-pont-dessin`, `gpu-L6`, `gpu-L5`, `gpu-L7` | oui |
| 4 | `shader-build-L1` | ce design | les shaders écrits en Slang, compilés pour Metal, signés par la clé de la machine | `shader-L1`, `bench-prep-shaders-metal` publié, `core-lancements-ponctuels`, l'amendement de précision de `workspace.md` (**plus** l'amendement de `workspace.md` sur les essais sans carte) | oui pour Metal et Vulkan ; **la part DXIL attend la question 7** |
| 4 | `noyaux-L1` | `gpu.md` | somme préfixe, tri, encodage des arguments ; **pour `rendu-L2`, pas pour la première image** | `gpu-L6` ; ce design validé et son premier lot (`shader-L1`) | oui |
| 5 | `present-passe-finale` | `presentation.md` (P-R3) | la passe finale jouée dans l'image et copiée, en SDR | `shader-build-L1`, `graphe-sortie` | oui |
| 6 | **`rendu-L1`** | `renderer.md` | **la première image 3D** | tout ce qui précède, **sauf `noyaux-L1`** | oui (par ses dépendances) |
| après | `graphe-accord-pipelines` | `render-graph.md` (§13.6) | le refus nommé d'un écart de cibles, les replis déclarés d'eux-mêmes | `graphe-L1`, `gpu-L6` | oui ; **hors du chemin** : la première image a un inventaire complet et n'emploie pas le repli |

**DEC-319 (second questionnaire du 2026-12-14)** : la géométrie massive est avancée (une part de P10),
pour ne jamais être plus lent qu'Unreal sur la scène « énorme maillage » de CMP-2, au prix d'une première
image 3D plus tardive ; un architecte écrit d'abord ce qui est avancé et dans quel ordre. **Ce que cela
change ici** : rien à l'ordre des lots des shaders, qui restent des prérequis de `rendu-L1` ; la
géométrie avancée déclarera ses recettes (noyaux de calcul, passes de rastérisation des paquets) par
ce design comme toute autre, et entrera dans l'inventaire et la porte de chargement. Le lot
`outils-lancer-avec-la-cle` est **hors du chemin** : il sert à lancer l'éditeur et les exemples en
développement, pas à faire l'image.

Les autres lots de `renderer.md` §14.1 (`geometrie-L1`, `frame-consommateurs`, `frame-graphe-remplace`,
`graphe-sortie`, `present-consommateurs`, puis `rendu-L2` et la suite) ne touchent pas les shaders et
gardent la place que `renderer.md` leur donne.

**Ce que ce design change à la table de `renderer.md`** : `shader-L1` n'attend plus l'amendement
d'`ordonnanceur.md`, il attend `core-travail-de-fond` ; `shader-build-L1` n'attend plus d'amendement de
`workspace.md` sur les essais sans carte (les essais vont sous le garde `sealed-draw`, §12), il attend
`core-lancements-ponctuels` et une précision de `workspace.md` (la clé pour `cargo run`) ; G-S4 n'est
écrite que sous la lecture (a) de la question 1. Les autres lots de ce design partent après
`shader-build-L1`, sur des fichiers neufs.

## 15. Amendements

**Amendement 1, « La création sous Metal : le travail indivisible et la forme asynchrone, mesurés, la plus rapide gardée ; `shader.prepare.in_flight` suit la largeur de préparation »** — **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`)** (2026-12-14 ; écrit par l'architecte sur la branche `design/amendements-shaders`, partie de `develop` à `41401e338`, sur les décisions de l'agent qui conduit après la première lecture de conformité des amendements de ce design (G4, G5, G14), **repris après la seconde** (M5, M12, F8) **et après la troisième** (G2, sur la décision de l'agent qui conduit fondée sur DEC-311) ; jumelle de `gpu.md` amendement 67 (lignes 6 et 7) et d'`ordonnanceur.md` amendement 72 (point 2) ; **numéro** : 1, vérifié libre le 2026-12-14 sur `develop`, sur toutes les branches locales et distantes et dans les arbres de `git worktree list` ; **aucune promesse retirée (DEC-264)** : aucune création n'a lieu dans l'image ni après le chargement de plus qu'avant ; **la forme asynchrone de Metal promise au §3.8 est tenue** (écrite dans `t3dd_metal_bridge` avec son dossier de DEC-083, mesurée contre le travail indivisible, la plus rapide gardée, DEC-311) ; aucun réglage neuf (une règle de défaut précisée) ; aucun `unsafe` dans ce design, ceux de la forme asynchrone dans la crate-frontière déjà inscrite). Le statut et le bloc « Validation » ne changent pas.

1. **Le §3.8, table « La largeur, API par API », lignes Metal 4 et Metal 3, se lit ainsi** (G4, G14). Le code de `lot/metal-pont-dessin` (lu le 2026-12-14) crée par les appels **synchrones** (`newRenderPipelineStateWithDescriptor:compilerTaskOptions:error:` du compilateur de Metal 4, `newRenderPipelineStateWithDescriptor:error:` sous Metal 3, et leurs jumelles de calcul). **Dès `gpu-L6`, et jusqu'à ce que B-GPU-7 ait départagé les deux formes**, sous Metal 4 comme sous Metal 3, chaque création est donc **un travail indivisible non bloquant**, posé par `gpu-L6` comme sous Vulkan (`gpu.md` amendement 67 ligne 7) : elle n'occupe jamais un fil de l'image, et la fenêtre de préparation lui donne la largeur de la machine (`ordonnanceur.md` amendement 72). La compilation concurrente maximale de Metal 3 (`setShouldMaximizeConcurrentCompilation`, **une fonction sûre** d'`objc2-metal` 0.3.2) est allumée pendant une porte (`gpu.md` amendement 67 ligne 6 (b)). **Les formes asynchrones** (`..._completionHandler` sous Metal 4 et Metal 3), qui sont des **`unsafe fn`** d'`objc2-metal` 0.3.2, **s'écrivent aussi**, dans la crate-frontière `t3dd_metal_bridge`, avec leur dossier de DEC-083 (`gpu.md` amendement 67 ligne 6 (c), lot `metal-pipelines-asynchrones`) : **DEC-311** admet un `unsafe` justifié et veut la voie la plus rapide (« la performance prime ») ; **B-GPU-7** (`bench/prep-gpu-pipelines`, temps de la porte) les mesure contre les travaux indivisibles, et **la plus rapide est gardée** (DEC-130) : **la promesse du §3.8 est tenue** (repris G2). La colonne « Largeur » de ces deux lignes se lit : « la largeur de préparation de l'ordonnanceur ; le système répartit en plus l'intérieur de chaque compilation ». Les phrases du §3.16 « sous Metal 4 et Metal 3 le système répartit de toute façon » et la ligne EX-14 du §2 se lisent de même.
2. **`shader.prepare.in_flight = auto`** (§9, G5) : pendant une fenêtre de préparation, **la valeur `auto` lit `Scheduler::preparation_width()`** (`ordonnanceur.md` amendement 72, point 2), sur toutes les API tant que les créations sont des travaux indivisibles, plus un par fil pour qu'un fil qui finit trouve la création suivante : `2 × preparation_width()`, **et sous Metal `2 × min(preparation_width(), gpu.metal.compile_tasks)`**, le nombre de compilations concurrentes que l'appareil annonce (`gpu.md` amendement 67 ligne 6 (b), repris F8) ; hors fenêtre, la règle du §9 telle quelle (sous Vulkan et Direct3D 12, la famille de service ; sous Metal, la même règle que Vulkan tant que le travail indivisible est la forme gardée, deux fois les cœurs permis si la forme asynchrone l'emporte). La valeur est relue à chaque point de service de la porte (une lecture atomique) : elle suit la largeur quand des fils de préparation naissent ou que la pression mémoire la réduit. **Essai** `in_flight_follows_the_preparation_width` (`shader-L1`, sur le backend de référence : une fenêtre ouverte sur une largeur donnée par l'essai, le nombre de créations remises à `gpu` suit ; faute posée : la valeur lue une fois à l'ouverture). **Avant `taches-pret-de-preparation`**, `preparation_width()` n'existe pas : `shader-L1` écrit la seule lecture de la largeur dans **`crates/t3dd_shader/src/gate/width.rs`** (une fonction), où il lit le nombre de workers de service résolu ; `taches-pret-de-preparation`, qui part après `shader-L1`, possède ce fichier par exception dite et y lit `preparation_width()` (repris M5, `ordonnanceur.md` amendement 72 point 9).
3. **Défauts.** D6 et D13 : la porte prépare sur toute la largeur permise, sous Metal aussi. D14 (et la règle de DEC-083) : aucun `unsafe` neuf avant une mesure. D15, D16 : rien dans l'image ; rien sans demande. Les autres : sans objet. **État de l'art** : sources de `gpu.md` amendement 67 et d'`ordonnanceur.md` amendement 72.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-14
- Décision et remarques : validé par délégation du mainteneur (DEC-318, questionnaire du matin du 2026-12-14), après quatre relectures de conformité et la relecture par l'agent qui conduit des reprises de la quatrième (`9798b9118`). Les questions 2, 3, 4, 6 et 8 du §13.4 sont tranchées par la recommandation (a) (DEC-090). L'écart F-9 est accepté : l'essai de clé étrangère vit dans le module scellé de `t3dd_shader_build`, la règle des couches refusant une dépendance de développement montante. Les demandes du §13.6 (G-S1 à G-S9 à `gpu.md`, la note jumelle à son amendement 62, l'amendement de `workspace.md` avec `dev.program.launch`, les points (1) à (3) de `core.md`, le §14.1 de `renderer.md`, l'amendement d'`ordonnanceur.md`) s'écrivent chacune en amendement de son design, avant le lot qui en dépend. **Restent au mainteneur** : les questions 1 (C-3 dans un monde ouvert), 5 (shaders en Rust) et 7 (DXC) ; tant qu'elles restent ouvertes, le design tient comme le dit le §13.4.
