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


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md) | 325 | 3. Architecture … 3.7 Structures partagées, réflexion (EX-8, EX-12, EX-18, S1) |
| [03-01-p2-3-8-preparer-la-porte-de-chargement.md](shaders-et-pipelines/03-01-p2-3-8-preparer-la-porte-de-chargement.md) | 275 | 3.8 Préparer : la porte de chargement, la largeur, les créations d'avance (C-3, S1, EX-1, EX-6, Q-4, Q-10) … 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13) |
| [03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md) | 262 | 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14) … 3.17 Hors du jeu : configurateurs, film, production virtuelle |
| [04-01-4-api-publique.md](shaders-et-pipelines/04-01-4-api-publique.md) | 102 | 4. API publique |
| [09-01-9-surface-de-commande.md](shaders-et-pipelines/09-01-9-surface-de-commande.md) | 136 | 9. Surface de commande … Dans l'éditeur |
| [12-01-12-plan-de-tests-et-de-mesures.md](shaders-et-pipelines/12-01-12-plan-de-tests-et-de-mesures.md) | 84 | 12. Plan de tests et de mesures |
| [13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md) | 134 | 13. Écarts, risques, questions ouvertes … 13.6 Ce que ce design demande aux autres designs |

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
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.1 Vue d'ensemble
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.2 La forme commune des deux langages (DEC-026, DEC-031, EX-11, R-20)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.3 Table des chemins (DEC-142, DEC-148)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.4 L'artefact, et la description qu'on remplit (types livrés par `gpu-L6`)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.5 Recettes, axes, sortes, budgets (EX-3, EX-13, EX-19, EX-20, Q-3, Q-8, Q-12)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.6 L'inventaire (EX-2, Q-1, SHD-F3, SHD-F8)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.7 Structures partagées, réflexion (EX-8, EX-12, EX-18, S1)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.8 Préparer : la porte de chargement, la largeur, les créations d'avance (C-3, S1, EX-1, EX-6, Q-4, Q-10)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.9 Jamais d'attente : la chaîne de repli (EX-21, Q-2, Q-11, SHD-F2, SHD-F4, SHD-F21)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13)
[03-01-p1-3-architecture.md](shaders-et-pipelines/03-01-p1-3-architecture.md)
### 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14)
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
### 3.12 Le rechargement à chaud (EX-9, EX-17, T-EDI-11, T-GPU-13, D10)
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
### 3.13 Compteurs, événements (EX-10)
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
### 3.14 Les premiers programmes demandés au moteur
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
### 3.15 Pipelines en morceaux (T-GPU-13)
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
### 3.16 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
### 3.17 Hors du jeu : configurateurs, film, production virtuelle
[03-02-3-11-la-chaine-de-compilation-ex-4-ex.md](shaders-et-pipelines/03-02-3-11-la-chaine-de-compilation-ex-4-ex.md)
## 4. API publique
[04-01-4-api-publique.md](shaders-et-pipelines/04-01-4-api-publique.md)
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
[09-01-9-surface-de-commande.md](shaders-et-pipelines/09-01-9-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](shaders-et-pipelines/09-01-9-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](shaders-et-pipelines/09-01-9-surface-de-commande.md)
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
[12-01-12-plan-de-tests-et-de-mesures.md](shaders-et-pipelines/12-01-12-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.1 Écarts au brief ou aux règles
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.2 Risques
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.3 Ce qui n'a pas pu être vérifié
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.4 Questions pour le mainteneur (recommandation en premier)
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.5 Questions pour le lecteur de specs
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
### 13.6 Ce que ce design demande aux autres designs
[13-01-13-ecarts-risques-questions-ouvertes.md](shaders-et-pipelines/13-01-13-ecarts-risques-questions-ouvertes.md)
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
