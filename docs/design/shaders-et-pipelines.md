# Design — Shaders et pipelines : préparés au chargement, jamais attendus (`shader`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Date** | 2026-12-11 |
| **Specs d'entrée** | `docs/specs/shaders-et-pipelines.md` (relue en entier le 2026-12-11, §17 compris) ; pour ce qu'elles demandent à ce système : `docs/specs/rhi.md`, `docs/specs/render-graph.md`, `docs/specs/presentation-et-latence.md` |
| **Études d'entrée** | `docs/references/etude-gpu-shaders.md` (§2.7, R7, B-GPU-7, B-GPU-8) ; `etude-editeur.md` (T-EDI-11) ; `etude-export-web.md` (T-WEB-12, T-WEB-13, T-NON-65) ; `etude-effets-visuels.md` (lancement indirect, noyaux communs) |
| **Crates concernées** | `t3dd_shader` (couche 2 ; module `shader`, dans le jeu) ; `t3dd_shader_build` (**neuve**, couche des outils ; module `shader_build`, hôtes « outil » et « éditeur », jamais dans un jeu livré) ; par demande à leurs designs : `t3dd_gpu`, `t3dd_engine` (la façade) |
| **Designs dont celui-ci dépend** | `gpu.md` (VALIDÉ : §3.7, §3.14, §3.15, §13.6), `render-graph.md` (VALIDÉ, DEC-314 : demande S1), `presentation.md` (VALIDÉ : §3.11, §3.13, §13.6), `ordonnanceur.md` (VALIDÉ : §3.6, §3.13), `frame.md`, `core.md`, `reglages.md`, `commandes.md` |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Un shader est un petit programme que la carte graphique exécute pour chaque
sommet ou chaque pixel. Avant de s'en servir, le pilote de la carte doit le « cuire » avec l'état
du dessin (formats d'image, mélange, profondeur) en un **pipeline**. Cette cuisson prend de
quelques millisecondes à plus de cent : si elle arrive pendant le jeu, l'image saute. C'est la
saccade de compilation, le défaut D6.

**Ce qu'Unreal fait, et ce que nous faisons mieux.**

1. Unreal **devine** les pipelines utiles en reconstruisant « à blanc », passe par passe, l'état de
   chaque dessin ; un seul champ qui diffère et la préparation ne sert à rien, sans erreur. Ici,
   **un pipeline n'existe que par une recette déclarée une fois** : c'est la même recette qui sert
   à le préparer et à dessiner. Un écart n'est pas possible en silence : il est refusé à la
   compilation du graphe de rendu, avec son nom.
2. Quand un pipeline manque malgré tout, Unreal **fait attendre la carte** (l'image entière) ou
   retarde l'apparition de l'objet. Ici, **rien n'attend jamais** : chaque recette a une
   **variante à branchements** (un « ubershader »), préparée au chargement, qui dessine **la même
   image**, un peu plus lentement, le temps du cas imprévu. Le cas est noté, et il est préparé au
   chargement suivant. Unreal n'a ce repli que pour trois familles de passes ; ici, il vaut pour
   tout dessin.
3. **Aucun pipeline n'est créé après le chargement** dans un jeu dont l'inventaire est complet
   (C-3, compteur à l'appui, banc bloquant). Un changement de réglage qui demande des pipelines
   neufs les prépare d'abord, l'ancien rendu restant affiché jusque-là.
4. **Moins de programmes et moins de pipelines** : chaque dimension de variation dit si elle crée
   un programme, une constante fixée à la création du pipeline (sans recompiler le shader) ou un
   branchement ; un budget par source fait échouer la préparation du jeu s'il est dépassé ; les
   sommets sont lus par le shader (aucune « disposition des sommets » dans la clé).
5. **Les caches des trois systèmes sont alimentés à la préparation du jeu**, jamais par une
   session de jeu humaine : l'archive de Metal avec des binaires par famille de carte d'Apple, la
   base d'états de Windows (*Advanced Shader Delivery*), le cache de Vulkan relu par la couche de
   la carte. Rien n'est jamais évincé par une minuterie.

**Le compilateur des shaders ne tourne jamais dans le jeu.** Slang (langage des shaders du
moteur, DEC-031) et, au choix d'un projet, Rust (DEC-026) sont compilés à la préparation du jeu, par
des programmes lancés à part : aucun `unsafe`, et un compilateur qui plante n'emporte ni le jeu ni
l'éditeur. En développement, un service de compilation recompile en fond un shader modifié ;
l'ancien pipeline reste affiché jusqu'à ce que le nouveau soit prêt.

**Ce qui revient au mainteneur** (§13.4) : huit choix, chacun avec ma recommandation. Le plus
important : **ce que compte C-3 dans un monde ouvert**, où des matières neuves arrivent en cours de
partie (recommandé : zéro création « à la demande », et les créations faites d'avance par le
chargement progressif publiées à part).

**Les lots** (§14) : huit lots. Les deux premiers (`shader-L1`, le module du jeu, et
`shader-build-L1`, la chaîne de compilation Slang vers les trois API) donnent ce que `graphe-L1` et
le premier lot de `renderer.md` demandent.

## 1. Objectifs et non-objectifs

**Objectifs dans P2.**

- Une **chaîne de compilation** hors du jeu : Slang vers SPIR-V, DXIL et Metal ; Rust (option d'un
  projet) vers SPIR-V puis les deux autres ; une **forme commune** en sortie des deux langages
  (artefacts par API, notre réflexion, nos recettes), d'où tout le reste est commun (brief de P2).
- Des **recettes** déclarées une fois, avec leurs **axes de variation** et la **sorte** de chacun
  (programme, constante, branchement), un **budget** vérifié à la préparation (EX-3, EX-19, EX-20).
- Un **inventaire** de tous les pipelines d'un jeu, énumérable avant l'exécution et compté par
  plateforme (EX-2, Q-1), complété en développement par les cas imprévus captés.
- La **préparation au chargement** de tout pipeline requis (S1 de `render-graph.md`, C-3, EX-1),
  ordonnée par la première utilisation, sur toute la machine pendant un écran de chargement.
- Une **chaîne de repli** sans attente : variante spécialisée, puis variante à branchements de la
  même recette, puis matière neutre du moteur, puis la passe sautée avec son groupe (EX-21, Q-2).
- Des **paquets** de shaders scellés (une signature par paquet, une empreinte par artefact :
  `gpu.md` §3.14), lus sans désérialisation lourde (EX-7, D13).
- La **réflexion** calculée à la préparation et donnée à la couche de la carte avec le pipeline,
  pour que le graphe de rendu compare ce que lit le shader aux usages déclarés (S1, EX-14 de
  `render-graph.md`) ; la **disposition des données poussées** générée d'une seule source vers le
  shader et vers Rust, son empreinte vérifiée au chargement (EX-8, EX-12, EX-18).
- Les **exports vers les caches des systèmes** (archive de Metal, base d'états de Windows) à la
  préparation (EX-15, Q-6, T-GPU-5, T-GPU-13).
- Les **pipelines en morceaux** là où le système les porte (T-GPU-13).
- Le **rechargement à chaud** en développement (EX-9, T-EDI-11, D10).
- Tout pilotable (`shader.*`, `shader_build.*`), tout réglable, deux modules.

**Non-objectifs.**

| Ce qui n'est pas ici | Où |
|----------------------|----|
| Créer l'objet natif d'un pipeline, ses états, son compteur C-3, le cache du pilote sur la machine du joueur, la vérification du sceau | `gpu.md` §3.14 (VALIDÉ) ; ce design lui donne la description et les artefacts |
| Le contenu des passes et leurs shaders (profondeur, éclairage, culling) | `renderer.md` (P3) et les designs de rendu ; ils déclarent leurs recettes ici |
| Le graphe de matière et sa traduction en source | le design des matières (P3), la préparation des assets (P4) ; Q-8 est cadrée au §2 |
| La passe finale de sortie (tonalité, gamut) | contrat : `presentation.md` §3.13 ; contenu : `image-finale.md` (P3c) ; sa compilation et ses variantes : ici |
| Les pipelines de rayons et les graphes de travail | la forme de leurs paquets est prévue (§3.4) ; leur préparation s'écrit avec P3c et P10 |
| La surveillance générale des fichiers | P4 (`io-et-streaming.md`) ; en P2, le service de compilation relit ses seules sources (§3.12) |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Zéro pipeline créé après le chargement** dans un jeu à inventaire complet, et **aucun dessin qui attend** dans tous les cas : un cas imprévu dessine par la variante à branchements, la même image (Unreal : traduction de la liste retardée jusqu'à la fin de la compilation, ou objet retardé ; repli « uniforme » limité à trois familles) | SHD-F2, SHD-F3, SHD-F4, SHD-F21, CL-1, CL-2 | C-3, `bench/pipelines-chargement` (compteur de `gpu.md` à 0) ; `bench/pipelines-imprevus` : 100 cas imprévus injectés, aucune image au-delà de la période + 0,5 ms qui leur soit due, image égale à la variante spécialisée (écart ≤ 1/255 par canal) |
| **Une seule source** pour préparer et pour dessiner : aucun « collecteur » ; un écart de format ou d'état entre une passe et son pipeline est **refusé et nommé** à la compilation du graphe (Unreal : préparation inutile en silence, à un champ près) | SHD-F16, CL-11, CL-12, EX-13 | essais `target_mismatch_is_refused_at_graph_compile`, `prepared_key_is_the_drawn_key` |
| **Moins de pipelines par scène** : pas de disposition des sommets (lecture par le shader), états dynamiques retirés de la clé là où l'API les porte, axes « constante » au lieu de « programme » quand la mesure le permet ; nombre publié par scène et par API | SHD-F1, §17.3 (de 10 à 16 demandes par matière × famille de géométrie) | `bench/pipelines-chargement` : programmes et pipelines comptés par scène `cmp-*` (P3) ; seuil proposé : au plus la moitié du compte d'Unreal lu par sa statistique, scène par scène (lancé par le mainteneur, DEC-068) |
| **Caches alimentés à la préparation** et distribuables : archive de Metal avec binaires par famille de carte (Unreal : moissonnée à la main, valable pour un seul GPU) ; une mise à jour du pilote recompile **au chargement suivant**, jamais en jeu ; aucune éviction par minuterie | SHD-F7, SHD-F8, SHD-F9, SHD-F14, CL-8, CL-10, CL-15 | `bench/pipelines-chargement` : temps de chargement à froid, avec cache, avec archive ; essais `driver_change_recompiles_at_next_load_only`, `unload_releases_by_use_not_by_timer` |
| **Rechargement à chaud** d'un shader sans relancer, l'ancien pipeline affiché jusqu'au nouveau, l'erreur rattachée à sa ligne (Unreal : en éditeur seulement, matière par défaut affichée, cascades de compilations) | SHD-F5, CL-9, EX-9 | `bench/shader-rechargement` : de l'enregistrement du fichier au pipeline prêt ; seuil proposé : médiane ≤ 250 ms pour un shader de matière simple sur la machine de mesure |

**C-10 et C-11.** **C-10** : aucun dessin ne reste sur la variante à branchements au-delà d'un
chargement (Apple mesure, sur son exemple, 58 ms de passe de matières avec un « ubershader » contre
12,5 ms avec des variantes spécialisées : [WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/)) ;
le dessin pose un pipeline par son identifiant, sans recherche par empreinte (Unreal : une recherche
par changement de pipeline, §4.6 de la spec) ; des axes « constante » laissent le pilote replier le
code mort. **C-11** : aucun objet retardé, aucun dessin sauté, aucune matière de remplacement
visible à la première image d'une scène : l'image est complète dès la première image. Gagner des
images en rendant moins bien n'est pas recevable : la variante à branchements calcule la même
image, vérifiée par essai.

## 2. Exigences reprises des specs

### `shaders-et-pipelines.md` : les vingt et une exigences

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 aucun dessin n'attend une compilation | §3.8 (préparation au chargement), §3.9 (chaîne de repli) ; `gpu.md` refuse d'enregistrer un pipeline non prêt |
| EX-2 ensemble énumérable avant l'exécution, compté par plateforme | §3.6 (inventaire) ; `shader_build.variants.count`, `shader.inventory.get` |
| EX-3 nombre borné par construction, coût annoncé d'une dimension neuve | §3.5 (budgets, coût d'un axe neuf dit à la préparation) |
| EX-4 chaîne déterministe, clé = empreinte de l'entrée | §3.11 (clé des travaux, paquet indépendant de l'ordre) ; essai `same_sources_same_package_bytes` |
| EX-5 cache disque partageable, indépendant de l'ordre | §3.11 (cache des travaux adressé par contenu, dossier partagé en option) |
| EX-6 création hors du fil de rendu, politique explicite d'un pipeline non prêt | §3.8, §3.9 ; création par `gpu.md` §3.14 en fond |
| EX-7 chargement sans désérialisation lourde ni allocation sur le chemin chaud | §3.10 (paquet lu par `rkyv` vérifié une fois, hors image) ; §6 |
| EX-8 liaison validée au chargement, paramètre manquant = erreur | §3.7 (empreinte de disposition comparée au chargement, `shader.layout_mismatch`) |
| EX-9 itération à chaud, temps mesurés | §3.12 ; `bench/shader-rechargement` |
| EX-10 statistiques de saccade exploitables en test | §3.13 (compteurs par cause, événements, `shader.stats.read`) |
| EX-11 chaîne unique, forme intermédiaire commune, écarts explicites | §3.2, §3.3 (une chaîne par langage et par API, forme commune, table des capacités) |
| EX-12 disposition identique moteur et shader, vérifiée | §3.7 ; essai `push_layout_identical_on_all_targets` |
| EX-13 une seule source de vérité pour préparer et dessiner | §3.5 (recette), §3.9 (refus nommé à la compilation du graphe) |
| EX-14 création Metal bloquante placée hors de tout fil critique, durée mesurée | `gpu.md` §3.14 (compilateur de Metal 4 sur une file de qualité de service choisie, ou tâche de fond déclarée bloquante) ; durée par pipeline dans `shader.pipeline.list` |
| EX-15 cache alimentable hors ligne, invalidation détectée et signalée | §3.10 (archives à la préparation), `gpu.md` §3.14 (`DriverIdentity`) ; événement `shader.cache_invalidated` |
| EX-16 une chaîne par plateforme, table des capacités | §3.3 ; la chaîne de Metal est choisie par B-GPU-8 parmi trois et **une seule reste** |
| EX-17 compilation sur l'appareil = développement seulement | §3.12 : le service de compilation est du module `shader_build`, absent d'un jeu livré |
| EX-18 disposition générée d'une source, empreinte jointe et comparée | §3.7 |
| EX-19 budget par shader et par matière, affiché, dépassement = échec | §3.5 |
| EX-20 chaque axe dit sa sorte, coût mesuré par plateforme | §3.5 ; `shader.axis.measure`, `bench/shader-variantes` |
| EX-21 repli sans compilation neuve, pour tout dessin | §3.9 |

### Les douze questions

| Question | Réponse |
|----------|---------|
| Q-1 ensemble des pipelines connu comment | les deux : énumération statique (recettes × variantes déclarées × contenu des scènes) **et** capture des cas imprévus en développement, versée dans l'inventaire (§3.6) |
| Q-2 pipeline imprévu | jamais d'attente ni d'échec : variante à branchements de la même recette, compté (`shader.unforeseen`), capté, préparé au chargement suivant (§3.9) ; mesuré par `bench/pipelines-imprevus` |
| Q-3 spécialisation tardive jusqu'où | axe « constante » par défaut quand il ne change pas l'interface du shader, sous réserve de la mesure par plateforme (`bench/shader-variantes`) ; Unreal ne l'emploie que sur une passe (§17.1) |
| Q-4 durée de démarrage acceptable | chargement à chaud (cache du pilote ou archive) : proposé ≤ 1 s pour 2 000 pipelines sur la machine de mesure ; à froid : mesuré et publié, avec progression (`shader.prepare.status`) ; Unreal dit « moins d'une minute » ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine)) |
| Q-5 mise à jour du pilote | `DriverIdentity` change, le cache du pilote est vide une fois, les pipelines se recompilent **au chargement suivant** (barre de chargement), jamais en jeu ; les archives gardent leur forme intermédiaire, qu'Apple recompile quand le système invalide les binaires ([Metal binary archives](https://developer.apple.com/documentation/metal/metal-binary-archives)) |
| Q-6 archive de Metal | produite à la préparation à partir de l'inventaire (script de pipelines, outil hors ligne d'Apple), une tranche de binaires par famille de carte choisie plus la forme intermédiaire ; scellée ; lue en premier au chargement (§3.10) |
| Q-7 forme intermédiaire et outils | SPIR-V, DXIL, bibliothèque Metal par API, plus notre réflexion ; outils : `slangc`, DXC, outils Metal d'Apple, `spirv-val`, et pour Rust `rust-gpu` et `spirv-cross` ; aucun n'est lié au jeu (§10) |
| Q-8 graphe de matière | une matière est une recette : ses paramètres sont des axes « branchement » (valeurs dans le tampon de la matière), ses interrupteurs statiques des axes « constante », sa structure des axes « programme » ; le budget s'y applique (§3.5) ; le compilateur du graphe écrit la même déclaration que le code du moteur |
| Q-9 un seul mode bindless | oui (`gpu.md` §3.7) ; l'export web le réduit à la liaison bornée (§8, export) |
| Q-10 pipelines résidents, éviction | tous ceux du contenu chargé ; rendus quand plus aucun contenu ne les demande, après `shader.release.after_unload_ms` ; aucune minuterie d'inactivité ; plafond `gpu.objects.max_pipelines` (§3.8) |
| Q-11 repli pour tous les dessins | oui : chaque recette à axes a sa variante à branchements ; le bindless retire la contrainte « toutes les ressources liées » (une ressource non lue pointe la ressource neutre de `gpu.md`) |
| Q-12 constantes de spécialisation comme axe de série | oui : Vulkan (constantes de spécialisation), Metal (constantes de fonction) ; sous Direct3D 12, l'axe est développé à la préparation **pour les seules valeurs inscrites à l'inventaire** (§3.5) |

### Ce que les autres designs demandent à celui-ci

| Demande | Source | Réponse |
|---------|--------|---------|
| **S1** : préparer au chargement les pipelines de chaque forme ; donner la réflexion ; variantes de la passe de copie de `present` | `render-graph.md` §13.6 | §3.8 (tout pipeline passe par `shader`, toute demande faite avant la fin du chargement entre dans la porte de chargement) ; §3.7 (`PipelineReads`, gardé par `gpu` avec le pipeline : demande G-S2 au §13.6) ; §3.14 |
| artefacts par API et réflexion à `create_pipeline`, compilés contre `gpu.push_data_bytes` et le modèle de tables | `gpu.md` §13.6 | §3.4 (`PipelineDesc`), §3.7 |
| politique d'un pipeline non prêt, inventaire, cache sur disque, préchauffage, commandes du domaine `shader`, pipelines en morceaux | `gpu.md` §13.6 | §3.6, §3.8, §3.9, §3.10, §3.15, §9 |
| écrire et compiler les noyaux de `t3dd_gpu_kernels` | `gpu.md` §3.15 | la chaîne de `shader-build-L1` les compile ; les sources sont dans leur crate (§3.14) |
| artefacts scellés, table des empreintes et capacités exigées, signature hors du jeu, clé de build | `gpu.md` §3.14 | §3.10, §3.11 |
| variantes de la passe finale (une par profil de sortie) et noyau du verrou, au chargement | `presentation.md` §13.6, `P2-lots.md` | §3.14 |
| pipelines de l'interface (instances, courbes, part de la passe finale) | `interface-de-jeu.md` §13.6 point 15 | §3.14 |
| noyau de calcul de durée réglée, marque `development` | `mires.md` | §3.14 |

## 3. Architecture

### 3.1 Vue d'ensemble

```
   PRÉPARATION DU JEU (outil, éditeur)                         JEU (et éditeur)
   ─────────────────────────────────                           ──────────────────
   sources .slang ─┐                                            paquet scellé (fichier)
   crates Rust ────┤ t3dd_shader_build                              │ lu hors image, vérifié une fois
   manifestes ─────┘  front ends (processus à part)                 ▼
        │            → artefacts par API (SPIR-V, DXIL, Metal)   t3dd_shader (module `shader`)
        │            → réflexion, disposition, recettes, budgets   recettes, inventaire, porte de chargement
        │            → cache des travaux (adressé par contenu)     chaîne de repli, table des variantes
        │            → paquet, table signée, archives des systèmes │ PipelineDesc + artefacts scellés
        └─ liaisons Rust générées (versionnées, vérifiées)        ▼
                                                                t3dd_gpu : create_pipeline, sceau,
                                                                cache du pilote, compteur C-3
```

Deux crates, deux modules :

- **`t3dd_shader`** (module `shader`, hôtes `game` et `editor`) : lit les paquets, tient les
  recettes, l'inventaire et les tables de variantes, décide quoi préparer et quand, résout le
  pipeline d'un dessin et son repli, compte. Il ne compile rien : il donne à `gpu` des descriptions
  et des artefacts déjà compilés et scellés.
- **`t3dd_shader_build`** (module `shader_build`, hôtes `tool` et `editor`, jamais `game` ni
  `server`) : la chaîne de compilation, les liaisons générées, les budgets, le cache des travaux,
  l'écriture et la signature des paquets, les exports vers les caches des systèmes, et le service
  de compilation du rechargement à chaud. Il dépend de `t3dd_shader` pour la forme du paquet
  (une seule écriture des types du format).

**Module au choix ou socle (DEC-101).** `shader` est un module, **actif par défaut** (table de
`core.md` §3.2, ligne « shaders ») ; il requiert `gpu`. Un projet qui ne le prend pas n'a aucun
pipeline : seuls les chemins sans shader de `gpu` et de `present` (copie) restent ; une scène qui
nomme une matière est refusée avec `module_not_chosen`. Pris et sans demande, il ne coûte rien : il
n'a **aucun système par image** ; son travail se fait aux points de service quand une demande, un
paquet ou une fin de création arrive (essai `idle_shader_module_does_nothing_per_image`).
`shader_build` n'est jamais dans un jeu livré ; `dev.crate_graph.check` refuse qu'il entre dans le
graphe d'un hôte `game`.

### 3.2 La forme commune des deux langages (DEC-026, DEC-031, EX-11, R-20)

Le brief de P2 demande que Slang et Rust aboutissent à « la même forme intermédiaire ». Elle est
**notre forme de shader** : pour chaque point d'entrée, ses artefacts par API, son
**interface** (notre réflexion, §3.7), et les recettes qui le citent (§3.5). Tout ce qui suit la
compilation (réflexion, sortes d'axes, pipelines, inventaire, cache, sceau, repli) ne voit que cette
forme et ignore le langage d'origine.

| Langage | Front end (processus lancé à part) | Vers Vulkan | Vers Direct3D 12 | Vers Metal |
|---------|------------------------------------|-------------|------------------|------------|
| Slang (moteur, défaut d'un projet) | `slangc` | SPIR-V direct | DXIL direct (validateur interne de DXC) | la chaîne retenue par B-GPU-8 (§3.3) |
| Rust (option d'un projet) | `rust-gpu` (`cargo gpu`, chaîne de nuit épinglée) | SPIR-V direct | SPIR-V → HLSL (`spirv-cross`) → DXIL (DXC) | SPIR-V → MSL (`spirv-cross`) → bibliothèque Metal (outils d'Apple) |

**Une chaîne par langage et par API** : EX-16 visait la double chaîne de Metal d'Unreal pour un même
langage (SHD-F17) ; deux langages font deux front ends, jamais deux chemins pour un même couple.
La réflexion vient de `slangc -reflection-json` pour Slang
([référence des options](https://shader-slanggithubio-aidanfnv-wip.readthedocs.io/en/latest/external/slang/docs/command-line-slangc-reference.html)) ;
pour Rust, de la réflexion de `spirv-cross` sur le SPIR-V ; les deux sont traduites dans la même
`ShaderInterface`.

**Le chemin Rust n'est pas promis avant sa mesure** (brief de P2, R-20) : `rust-gpu` est en
0.10.0-alpha.1 (avril 2026, chaîne `nightly-2026-04-11`,
[README de spirv-builder](https://docs.rs/crate/spirv-builder/0.10.0-alpha.1/source/README.md)),
sans sortie directe vers Metal ni Direct3D 12. Il s'écrit dans son lot (`shader-rust`) ; chaque cible
reste **bloquée et visible** (`shader_build.status` : « rust → metal : bloqué, B-GPU-8 non passé »)
tant que la seconde partie de B-GPU-8 (couverture, temps de compilation, qualité du code) ne la
libère pas. Les mêmes garanties valent pour les deux langages : C-3, budgets, repli, sceau.

**Le choix est un réglage** : `shader.language.default` (projet) donne le langage des sources
neuves et des modèles ; chaque source déclare le sien dans son manifeste (§3.5), lisible par
`shader_build.source.list`.

### 3.3 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU, export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|------------------------|-----------------|------|
| Artefact du moteur | DXIL, modèle 6.6 au moins (plancher de `gpu.md`) | SPIR-V 1.6 (Vulkan 1.3) | bibliothèque Metal (forme intermédiaire d'Apple) | format du kit de la console, par l'interface de backend de `gpu.md` §3.23 | WGSL hors ligne (T-WEB-13) | — | Metal mesuré ici (B-GPU-8) ; autres conçus, vérifiés en CI (validateurs) |
| Chaîne de Metal | — | — | **à trancher par B-GPU-8** parmi : Slang → MSL → `metal` ; Slang → SPIR-V → `spirv-cross` → MSL → `metal` ; Slang → DXIL → convertisseur d'Apple ; une seule reste | — | — | aucune : la perdante est retirée | à mesurer ici (banc préparatoire, tiers seulement) |
| Axe « constante » | développé à la préparation pour les valeurs inscrites (aucune constante de spécialisation en DXIL) | constantes de spécialisation | constantes de fonction | selon le kit | constantes de pipeline de WGSL | axe « programme » | Metal mesuré ici ; conçu ailleurs |
| Variante à branchements | oui | oui | oui | oui | oui | — | mesuré ici |
| Pipelines en morceaux | programmes partiels (palier `D3D12_PARTIAL_GRAPHICS_PROGRAMS_TIER_1_0`, Agility 1.620, [annonce du 2026-10-28](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/)) | `VK_EXT_graphics_pipeline_library`, avec liaison rapide si `graphicsPipelineLibraryFastLinking` | Metal 4 : pipeline non spécialisé puis spécialisé, correspondance des sorties des attachements | selon le kit | non | pipelines entiers | conçu ; Metal 4 mesuré ici (B-GPU-7) |
| Archive préparée hors du jeu | base d'états (SODB) envoyée au magasin, compilée par carte (*Advanced Shader Delivery*) | aucune forme neutre de la carte ; cache du pilote relu par `gpu` (et binaires KHR quand lus) | archive binaire : forme intermédiaire plus binaires par famille de carte (`metal-tt`) | selon le kit | — | compilation au chargement | Metal mesuré ici ; SODB conçu, bloqué sans magasin |
| Cache sur la machine du joueur | `gpu.md` §3.14 | `gpu.md` §3.14 | `gpu.md` §3.14 (sérialiseur de Metal 4) | `gpu.md` §3.23 | — | vide : recompilation au chargement | conçu dans `gpu.md` |
| Rechargement à chaud | pipelines entiers | pipelines entiers ; objets de shader (`VK_EXT_shader_object`) en option de développement | pipelines entiers | — | — | — | Metal mesuré ici |
| États dynamiques hors de la clé | ceux que lit la capacité (biais, référence de gabarit…) | état dynamique étendu lu | profondeur, gabarit, culling, sens hors du pipeline par nature | selon le kit | — | dans la clé | conçu, lu par `gpu` |

Aucun chemin n'est remis à plus tard parce qu'il ne s'exécute pas ici : chaque cible est
compilée et validée en CI par son validateur ; une fonction que le matériel ne porte pas est bloquée
et dite (DEC-142).

### 3.4 L'artefact, la description du pipeline (la forme que `gpu-L6` attend)

`gpu-L6` attend « la forme des artefacts » de ce design. La voici.

- **Artefact** : les octets d'un point d'entrée pour une API (SPIR-V, DXIL ou bibliothèque Metal),
  son étage, son nom d'entrée, les **capacités qu'il exige** sous les noms de la table des chemins
  de `gpu.md` §3.5 (écrites dans la table signée, `gpu.md` §3.14), l'empreinte de son interface.
- **Recette** (§3.5) plus **valeurs des axes** donnent une **`PipelineDesc`** :

```rust
pub struct PipelineDesc<'p> {
    pub name: NameId,
    pub kind: PipelineKind<'p>,          // Render { vertex | mesh (+task), fragment } | Compute { kernel, group: [u32; 3] } | Tile { kernel }
    pub constants: &'p [ConstantValue],  // axes "constant": (id, u32); empty where the API has none (expanded at build)
    pub fixed: FixedState,               // raster, depth and stencil, blend per target, topology, samples
    pub targets: TargetShape,            // color formats, depth format; or flexible (Metal 4 attachment mapping)
    pub push_bytes: u16,                 // <= gpu.push_data_bytes
    pub reads: &'p PipelineReads,        // kept by gpu with the pipeline (request G-S2)
    pub pieces: PieceUse,                // Whole | FromPieces { pre_raster, fragment } (T-GPU-13)
    pub account: MemoryAccount,
}
pub struct ConstantValue { pub id: u16, pub value: u32 }
```

**Aucune disposition des sommets** : les sommets sont lus par le shader dans des tampons, par
indice (modèle de liaison unique de `gpu.md` §3.7). Une famille de géométrie ne change que du code,
donc un axe, jamais l'état du pipeline. C'est un terme entier de moins dans la clé que celle de
l'empreinte d'Unreal (§4.4 de la spec).

**Les états que l'API rend dynamiques sortent de la clé** : la réalisation de chaque API dit, par
capacité lue, quels champs de `FixedState` elle pose à l'enregistrement plutôt que dans le pipeline
(Metal : profondeur et gabarit, culling et sens sont des états de l'encodeur ; Vulkan : selon
l'état dynamique étendu lu ; Direct3D 12 : ce que lit sa capacité) ; `shader` déduplique ses
pipelines par la clé **repliée** que rend `gpu` (demande G-S3). Deux recettes qui ne diffèrent que
par un état dynamique partagent un pipeline sur cette carte.

### 3.5 Recettes, axes, sortes, budgets (EX-3, EX-13, EX-19, EX-20, Q-3, Q-8, Q-12)

**Une recette** est la seule déclaration d'un pipeline : ses points d'entrée (source et entrée par
étage), ses **axes de variation**, son état fixe, sa forme de cibles, sa disposition de données
poussées. Elle est écrite **une fois**, dans le **manifeste** de la crate qui possède les sources
(`shaders/manifest.toml`), ou par le compilateur du graphe de matière. La préparation en génère les
liaisons Rust (§3.7) : la recette existe donc dans le code sous une seule forme, générée.

**Un axe** porte un nom, son nombre de valeurs, sa **sorte**, et dit s'il change l'interface du
shader (ressources lues, sorties) :

| Sorte | Ce qu'elle donne | Coût | Défaut |
|-------|------------------|------|--------|
| `program` | un programme compilé par valeur | programmes × valeurs ; pipelines × valeurs | seulement pour un axe qui change l'interface |
| `constant` | un programme ; la valeur est fixée à la création du pipeline (le pilote replie le code mort) ; développé à la préparation sous Direct3D 12 pour les seules valeurs inscrites | pipelines × valeurs **utilisées** | tout axe qui ne change pas l'interface |
| `branch` | une valeur lue à l'exécution (données poussées ou tampon de la matière) | aucun programme ni pipeline de plus ; un shader plus lourd | paramètres de matière ; la variante de repli |

Unreal ne connaît que la permutation, plus la spécialisation sur une passe de la seule famille
Vulkan (§17.1 de la spec). Ici chaque axe dit sa sorte (EX-20), et la sorte se change par le réglage
`shader.axis.kind_overrides` (projet, par plateforme) après la mesure `shader.axis.measure`, qui
joue l'axe sous les trois sortes sur la carte ouverte et écrit temps de la carte, temps de création
et nombre de pipelines (`bench/shader-variantes`).

**La variante à branchements** d'une recette est générée par la préparation : tous ses axes
`constant` et `program` qui ne changent pas l'interface deviennent `branch`. Elle a la même
interface que les autres variantes (le bindless rend les ressources d'une option inutilisée
inoffensives : leur indice pointe la ressource neutre). Un axe qui change l'interface reste un
programme dans la variante à branchements : une recette a donc une variante à branchements par
valeur de ses axes d'interface, et ce nombre est compté.

**Budgets (EX-19, SHD-F18).** `shader.budget.programs_per_source` et
`shader.budget.pipelines_per_recipe` bornent ce qu'une source et une recette peuvent produire ; la
préparation compte avant de compiler et **échoue** au dépassement, en nommant l'axe qui fait le plus
grand facteur. **Le coût d'un axe neuf (EX-3)** : `shader_build.variants.count` compare la
déclaration au dernier paquet construit et dit « axe `x` : programmes × 2 (de 8 à 16), pipelines
bornés × 2 » ; la sortie de chaque préparation porte ce tableau.

### 3.6 L'inventaire (EX-2, Q-1, SHD-F3, SHD-F8)

L'inventaire est la liste de **tous** les pipelines d'un jeu, par API : recette, valeurs des axes,
clé repliée, statistiques (première image d'usage, nombre d'usages, durée de création mesurée).
Trois sources, fusionnées à la préparation :

1. **Les recettes du moteur et des modules** choisis par le projet, avec les valeurs que
   donnent les réglages déclarés (niveaux de rendu compris) ;
2. **Le contenu** : pour chaque scène et chaque asset, les matières × familles de géométrie ×
   passes que le renderer déclare (`renderer.md`) ;
3. **Les cas imprévus captés** en développement (`shader.inventory.capture`, actif par défaut dans
   l'hôte éditeur et dans une sortie de développement), exportés par `shader.inventory.export` et
   versés par `shader_build.inventory.import`. Une capture n'est jamais la seule source (Unreal :
   le cache de fichier dépend de la session de jeu, SHD-F8).

Le compte par API est écrit dans le paquet et lu par `shader.inventory.get` (EX-2). La capture est
un garde-fou : un cas imprévu dans un jeu livré est un défaut de déclaration, compté et nommé.

### 3.7 Interface, disposition des données poussées, réflexion (EX-8, EX-12, EX-18, S1)

**Une source pour la disposition.** La structure des données poussées est écrite en Slang ; la
préparation génère la structure Rust (`#[repr(C)]`, remplissage explicite, `bytemuck::Pod`) et une
constante `LAYOUT_HASH` (BLAKE3 des champs, types, décalages). Les fichiers générés sont versionnés
dans la crate qui possède les sources (`src/shaders/generated.rs`) — **aucun script de build**
(DEC-094) — et `shader_build.check` (étape `shaders` de `tools/check.sh`) échoue s'ils ne
correspondent plus aux sources. Chaque artefact porte l'empreinte de disposition de son interface ;
`ShaderSystem::declare` la compare à celle des liaisons compilées dans le jeu : un écart est refusé
**au chargement** (`shader.layout_mismatch`), jamais découvert au dessin.

**Règle de disposition.** Une seule, pour les trois API : alignement **scalaire** (chaque champ à
son alignement naturel, aucune règle de 16 octets par élément de tableau), dans la limite de
`gpu.push_data_bytes`. Unreal impose 16 octets par élément de tableau (§17.7 de la spec) ; sur 128
octets de données poussées, la règle scalaire en rend l'espace utile. Que les trois cibles
émettent la même disposition est vérifié par l'essai `push_layout_identical_on_all_targets`, qui lit
les trois réflexions (option de disposition scalaire de Slang pour SPIR-V : à confirmer au lot).

**La réflexion donnée au graphe de rendu (S1, EX-14 de `render-graph.md`).** `PipelineReads` dit,
pour chaque champ de données poussées qui est un indice de ressource, s'il est lu, et par quels
étages (sommet, fragment, calcul). Elle voyage dans `PipelineDesc` ; `gpu` la garde avec le pipeline
(demande G-S2) : `render_graph`, qui ne requiert que `gpu`, la lit sans dépendre de `shader`. La
correspondance jeton ↔ champ est au graphe : les structures générées ont un écrivain typé par champ
d'indice, que le graphe de rendu relie au jeton résolu (`PassContext::bind`) dans ses builds de
validation, hors du chemin chaud. Le graphe peut aussi comparer l'étage déclaré (`ReadStage`) à
l'étage réel.

### 3.8 Préparer au chargement : la porte (C-3, S1, EX-1, EX-6, Q-4, Q-10, CL-5)

**Tout pipeline passe par `shader`.** Un propriétaire de passes (renderer, présentation,
interface, noyaux) obtient ses `PipelineId` par `ShaderSystem::request(recette, valeurs, besoin)`.
`shader` crée le pipeline par `gpu.create_pipeline` (état `Pending`, création en fond par `gpu`),
ou rend celui qui existe. Le **besoin** dit quand :

| Besoin | Quand | Effet sur la porte de chargement |
|--------|-------|----------------------------------|
| `ForLoad` | demandé pendant un chargement | entre dans la porte : le chargement ne finit pas avant `Ready` ou `Failed` |
| `Ahead` | chargement progressif d'un asset prévu (P4, P6) | hors de la porte ; l'asset n'est « prêt à dessiner » qu'avec ses pipelines prêts |
| `OnDemand` | un dessin le découvre après le chargement | jamais de création par défaut (§3.9) |

**S1 tenu par construction** : chaque `PipelineId` qu'une forme du graphe déclare
(`PassDecl::pipeline`) a été obtenu de `shader` ; demandé pendant le chargement, il est dans la porte.
Le graphe n'a rien à transmettre. **La façade attend la porte** avant `GpuDevice::mark_loading_done`
(demande à `core.md`, §13.6) : `LoadGate::pending() == 0`.

**L'ordre de préparation** (`shader.prepare.order`) : par défaut, ce que la première image d'une
scène dessine d'abord (statistique de l'inventaire), puis par fréquence d'usage ; les programmes du
moteur (présentation, interface) en tête. **La largeur** : pendant un écran de chargement, toute la
machine (les créations de `gpu` sont des travaux de fond, que les workers de frame prennent entre
deux étapes, `ordonnanceur.md` §3.13 ; sous Metal 4, le compilateur répartit lui-même sur ses fils,
[documentation d'Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)).
Un chargement qui dépasse `shader.prepare.warn_after_ms` le dit, avec les pipelines restants ; il ne
coupe jamais.

**Un changement de réglage qui demande des pipelines neufs** (qualité des ombres, multiéchantillon)
est un **point de préparation** : les nouveaux pipelines sont demandés en `ForLoad` d'une porte de
reconfiguration ; l'ancien rendu reste jusqu'à ce qu'ils soient prêts, puis la bascule se fait à un
point de service. Unreal saccade dans ce cas (CL-5). Ces créations sont comptées sous la cause
`reconfigure` ; le banc C-3 ne change aucun réglage.

**Pipelines résidents (Q-10, SHD-F9, CL-8).** Chaque pipeline a un compte de propriétaires (contenu
chargé qui le demande). Quand il tombe à zéro, il est rendu après `shader.release.after_unload_ms` :
une scène qui revient tout de suite ne recompile rien. Aucune éviction par minuterie d'inactivité.
`shader.trim` rend tout de suite ce que plus rien ne demande.

### 3.9 Jamais d'attente : la chaîne de repli (EX-21, Q-2, Q-11, SHD-F2, SHD-F4, SHD-F21)

Au dessin, le propriétaire pose un `PipelineId` qu'il tient déjà. S'il découvre une combinaison
qu'il n'a pas demandée (un cas imprévu), il lit la **table des variantes** de la recette
(`VariantTable::get`, lecture d'un tableau trié publié au point de service, sans allocation ni
verrou) :

1. **la variante spécialisée**, si elle est prête ;
2. sinon **la variante à branchements** de la recette, préparée au chargement : **même image**, plus
   lente ; le cas est posé dans une file bornée (`BoundedQueue` de `core.md`), compté
   (`shader.unforeseen`), capté pour l'inventaire ;
3. sinon (recette entière inconnue, ou variante à branchements en échec) la **matière neutre** du
   moteur pour cette famille de géométrie et cette passe, préparée au chargement, comptée
   (`shader.fallback_neutral`) ;
4. sinon la passe est **sautée avec son groupe**, comme le graphe de rendu le fait déjà pour un
   pipeline non prêt (`gpu.pipeline_not_ready`), comptée.

**Après le chargement, rien n'est créé par défaut** (`shader.after_load.policy = never`) : le cas
imprévu est préparé **au prochain point de préparation** (chargement, reconfiguration). Deux autres
valeurs pour un éditeur ou un outil : `fast_link` (lier tout de suite à partir de morceaux déjà
compilés, là où l'API le porte, §3.15) et `background` (compiler la variante spécialisée en fond,
comme Godot 4.4 le fait, [documentation](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html)).
Les deux créent après le chargement et bougent le compteur de C-3 : ce n'est jamais le défaut d'un
jeu (§13.4, question 2).

**Un écart d'état n'est pas un cas imprévu** : si la forme des cibles d'une passe (formats, nombre
d'échantillons) diffère de celle de la recette d'un pipeline qu'elle déclare, la compilation du
graphe le **refuse en le nommant** (`shader.target_mismatch`, lu par `render_graph` dans
`PipelineReads` et `TargetShape`) — sauf recette à cibles flexibles sous Metal 4. Unreal laisse ce
cas devenir une préparation inutile en silence (CL-11).

**L'image égale** : l'essai `branching_matches_specialized_image` rend chaque recette du moteur
sous ses deux formes et compare (écart ≤ 1/255 par canal) ; une recette dont la variante à
branchements diffère est refusée à la préparation.

### 3.10 Paquets, archives, sceau (EX-7, EX-15, Q-5, Q-6, D13)

**Un paquet par API** (un jeu livré pour une plateforme ne porte que les artefacts de son API) :

| Partie | Contenu |
|--------|---------|
| en-tête | version du format, horodatage de construction, API, identité du compilateur |
| table signée | par artefact : empreinte BLAKE3, capacités exigées ; signée Ed25519 (`gpu.md` §3.14) |
| artefacts | octets par point d'entrée |
| interfaces | `ShaderInterface` : disposition, empreinte, `PipelineReads` |
| recettes | axes, sortes, état fixe, forme des cibles, variante à branchements |
| inventaire | §3.6, avec ses statistiques |
| archives | archive de Metal (scellée comme un artefact) ; sous Windows, la référence de la base d'états livrée par le magasin |

Le paquet est un fichier `rkyv` **lu d'un trait dans un tampon aligné** (tâche bloquante de la
famille de service, hors image), **vérifié une fois** (`rkyv` avec contrôle d'octets, puis
`gpu.verify_package` pour la signature), puis lu en place : aucune désérialisation par objet.
La projection en mémoire est écartée : elle est `unsafe` (`memmap2::Mmap::map`) et le gain est nul
pour quelques mégaoctets lus une fois. Pas de compression en P2 : elle appartient à la préparation
des assets (P4).

**Archive de Metal (Q-6, SHD-F14, CL-15).** À la préparation, l'inventaire est exporté en script de
pipelines ; l'outil hors ligne d'Apple (`metal-tt`) en tire des binaires pour les familles de cartes
de `shader.archive.metal.gpu_families`, à côté de la forme intermédiaire
([WWDC22 10102](https://developer.apple.com/videos/play/wwdc2022/10102/)). Au chargement, la
création cherche d'abord dans l'archive (`MTL4Archive`, en lecture seule, qui « peut contenir la
forme intermédiaire, des binaires propres au GPU et au système, ou les deux » :
[documentation](https://developer.apple.com/documentation/metal/mtl4archive)) ; un binaire refusé
retombe sur la forme intermédiaire, au chargement (`gpu.md` §3.2 P-10). Unreal moissonne son
archive à la main, pour un seul GPU (CL-15).

**Base d'états de Windows (Advanced Shader Delivery).** Le jeu soumet au magasin une base d'états
(SODB), « un fichier indépendant du GPU qui contient les shaders et les pipelines », que la
plateforme compile par famille de carte
([spécification SODB](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html),
[article de Microsoft du 2026-09-15](https://developer.microsoft.com/en-us/games/articles/2026/09/prepare-your-game-for-advanced-shader-delivery-asd/)).
`shader_build.archive.generate --sodb` l'écrit à partir de l'inventaire, par l'outil de Microsoft
lancé à part (sous Windows). Disponibilité : l'article la dit à la fois « seulement pour les jeux de
l'application Xbox sur PC » et « pleinement disponible » : **conflit non résolu**, chemin conçu et
bloqué sans magasin.

**Vulkan** n'a pas de forme préparée neutre de la carte : le cache du pilote et les binaires de
pipelines KHR quand ils sont lus sont à `gpu.md` §3.14.

**Invalidation (EX-15, Q-5, CL-10, CL-14).** La clé du cache du pilote est `DriverIdentity`
(`gpu.md`) ; un changement émet `shader.cache_invalidated` et la porte de chargement suivante
recompile, avec progression. Aucun cache n'est purgé d'un bloc au-delà d'un seuil (CL-14) : la
taille est bornée par `gpu.pipeline_cache.max_bytes`, écrit à neuf à chaque chargement.

### 3.11 La chaîne de compilation (EX-4, EX-5, EX-16, D10, D14)

**Des processus lancés à part, aucune liaison au compilateur.** `t3dd_shader_build` lance
`slangc` (et `cargo gpu`, `spirv-cross`, `spirv-val`, `metal`, `metal-tt`) par `std::process`. C'est la
réponse de DEC-083 : aucune bibliothèque C++ liée, donc aucun `unsafe`, et un compilateur qui plante
fait échouer un travail, pas l'éditeur (D11 dans l'esprit). Le prix est le lancement d'un processus
par travail : il est amorti en compilant **plusieurs points d'entrée et cibles par appel**, et mesuré
par `bench/shader-compilation` (lancement contre API en processus, banc préparatoire sur le seul
outil tiers). Si la latence du rechargement à chaud manque son seuil, une crate-frontière vers la
bibliothèque de Slang, hôte outil seulement, se demandera avec ce chiffre (§13.4, question 4).

**Clé d'un travail (EX-4)** : BLAKE3 de la fermeture des sources (chaque module importé, par nom,
ses octets), de l'entrée et de l'étage, de la cible et du profil, des options, des valeurs d'axes
développées, de l'identité du compilateur (empreinte de l'exécutable et version) et de la version de
notre format. **Cache des travaux (EX-5)** : un dossier adressé par contenu
(`shader.job_cache.dir`, plus un dossier partagé en lecture en option, `shader.job_cache.shared_dir`) :
un travail déjà vu ne se recompile jamais, quelle que soit la machine. **Indépendance de l'ordre** :
le paquet est assemblé dans l'ordre des clés, pas dans l'ordre de fin des travaux (essai
`same_sources_same_package_bytes`, travaux lancés dans deux ordres).

**Validation** : chaque artefact passe le validateur de son API avant d'entrer dans la table signée
(`spirv-val` ; validateur interne de DXC, que DXC emploie désormais toujours :
[notes de la version 1.9.2602](https://www.nuget.org/packages/microsoft.direct3d.dxc) ; bibliothèque
Metal compilée par l'outil d'Apple). **Signature** : clé privée de développement sur le poste de
l'auteur (`shader_build.key.create`), clé de livraison sur la machine de préparation ; la clé
publique est le réglage de build `gpu.shader.trust_key` (`gpu.md`).

**En parallèle** : les travaux sont des tâches déclarées bloquantes de la famille de service
(attente d'un processus), au plus `shader_build.workers` à la fois (règle : le nombre de cœurs
lus), jamais sur un worker de frame (`ordonnanceur.md` §3.13).

**Ce que Slang offre de plus, à mesurer** : la spécialisation à l'édition de liens et les modules
précompilés de Slang retirent l'analyse répétée des modules communs ; la documentation les dit
« expérimentaux »
([guide](https://shader-slanggithubio-aidanfnv-wip.readthedocs.io/en/latest/external/slang/docs/user-guide/10-link-time-specialization.html)) :
`bench/shader-compilation` les essaie ; ils ne sont pris que s'ils gagnent et passent la conformité.

### 3.12 Le rechargement à chaud (EX-9, EX-17, T-EDI-11, D10)

Le **service de compilation** (`shader_build.service.run`, hôtes outil et éditeur) tourne dans son
propre processus, détient la clé de développement, relit les sources de la fermeture des shaders
chargés (relève des dates toutes les `shader.reload.poll_ms`, jusqu'à la surveillance de P4), et à
un changement : recompile les seuls points d'entrée touchés (graphe des imports), signe un paquet
d'un artefact, l'écrit dans le dossier de développement et envoie `shader.package.reload` au jeu ou
à l'éditeur par le lien (`link`). Côté jeu, `shader` vérifie, crée le nouveau pipeline en fond et le
**substitue sous le même `PipelineId`** quand il est prêt (demande G-S1 à `gpu.md`, qui écrit déjà
l'essai `old_pipeline_stays_until_new_is_ready`) : le graphe de rendu ne voit aucun changement
d'identifiant. Une erreur ne remplace rien : l'événement `shader.reload.failed` porte le fichier, la
ligne et le message, que l'éditeur rattache à la ligne. Aucun service n'existe dans un jeu livré
(EX-17) ; un build de développement sans éditeur peut le joindre par le lien, marque `test`.

### 3.13 Compteurs, événements (EX-10)

Par appareil : pipelines demandés, prêts, en échec, par besoin et par cause (`load`, `ahead`,
`on_demand`, `reconfigure`, `reload`) ; cas imprévus ; usages de la variante à branchements et de la
matière neutre ; passes sautées ; durée de création par pipeline (p50, p99, max) ; progression de la
porte. Lus par `shader.stats.read` en JSON, testables (`bench/pipelines-chargement` échoue si
`on_demand` bouge). Le compteur C-3 lui-même reste celui de `gpu.md`.

### 3.14 Les premiers programmes demandés au moteur

Chacun vit dans la crate de son propriétaire (sources `.slang`, manifeste, liaisons générées) ; ce
design les compile, les scelle et les prépare au chargement :

| Programme | Propriétaire | Variantes |
|-----------|-------------|-----------|
| passe finale composée de `present` (copie, tonalité, gamut, interface au blanc de papier) | `t3dd_present` (`presentation-L4`) | une par profil de sortie (`sdr`, `extended_linear`, `hdr10_pq`, `hlg`) : axe `program` |
| noyau du verrou de la caméra par la carte | `t3dd_present` | une |
| instances et courbes de l'interface, sa part de la passe finale | `t3dd_ui_draw` (`ui-dessin-carte`) | formats de cible en axe `constant` |
| noyaux communs (lot indirect, somme préfixe, tri par base stable) | `t3dd_gpu_kernels` (`noyaux-L1`) | selon leur design |
| noyau de durée réglée de `cadence-under-load` | crate des mires, marque `development` | une |
| triangle de l'exemple | `examples/p2-fenetre` (`exemple-L3`) | une |
| matière neutre par famille de géométrie et par passe | `t3dd_renderer` (P3) | selon `renderer.md` |

**Précision sur `t3dd_gpu_kernels`** : la crate porte ses sources et ses liaisons générées ; ses
artefacts sont dans le paquet du moteur, lu au chargement (aucun script de build, DEC-094) ; demande
de clarification à `gpu.md` §3.15 (§13.6).

### 3.15 Pipelines en morceaux (T-GPU-13)

Là où la capacité est lue (§3.3), une recette se compile en **deux morceaux** : avant la
rastérisation (sommets ou mesh) et fragment. Ce que cela gagne : au chargement, N recettes qui
partagent un morceau ne le compilent qu'une fois, puis se lient ; après le chargement, la politique
`fast_link` (§3.9) lie un cas imprévu sans compiler de code. Vulkan : la liaison rapide doit coûter
« à peu près l'enregistrement d'une commande » quand `graphicsPipelineLibraryFastLinking` est vrai
([proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html)) ;
le pipeline final du chargement est lié **optimisé** (le temps de la carte prime). Direct3D 12 :
programmes partiels, dont seul le mélange se lie tard ; les formats de cibles sont dans le morceau
fragment ([billet du 2026-05-27](https://devblogs.microsoft.com/directx/partial-graphics-programs/)) ;
pilotes : AMD RX 7000 et 9000, les autres « dans un pilote à venir ». Metal 4 : pipeline non spécialisé
créé une fois, spécialisé par cible, et correspondance des sorties des attachements qui évite un
pipeline par disposition de cibles ([Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api)).
Le mode est `shader.pieces.mode` (`auto`, `whole`, `pieces`) ; B-GPU-7 compare, par API, temps de
chargement et temps de la carte des pipelines liés contre entiers ; `auto` prend le gagnant au-delà
du bruit (DEC-130).

### 3.16 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

Tout se lit au démarrage : cœurs, capacités de la carte, familles de cartes d'Apple, paliers de
Direct3D 12, extensions de Vulkan. **Deux cœurs** : la porte de chargement prépare sur deux workers ;
les archives et le cache du pilote y pèsent le plus, le temps à froid est publié tel quel. **Une
grosse machine** (64 cœurs, plusieurs cartes) : la préparation monte avec les workers ; chaque
appareil a son jeu de pipelines (un pipeline est un objet d'un appareil), l'inventaire est commun ;
le second GPU ne prépare que ce qui tourne chez lui. **Écran à haute cadence** : rien ne change ici,
aucune création n'ayant lieu en jeu. La machine de mesure ne sert que d'exemple.

## 4. API publique

Esquisses, en anglais comme le code. Aucun générique public entre crates.

```rust
// t3dd_shader — module `shader` (game, editor hosts)
pub struct ShaderSystem { /* packages, recipes, per device: variant tables, load gates, release clocks, miss ring, stats */ }
define_handle! { pub struct RecipeId; }
pub struct AxisValues(pub u64);                  // values of a recipe's axes packed by declared bit ranges
pub enum AxisKind { Program, Constant, Branch }
pub enum Need { ForLoad, Ahead, OnDemand }
pub enum PipelineQuality { Specialized, Branching, Neutral }
pub struct Resolved { pub pipeline: PipelineId, pub quality: PipelineQuality }
pub struct RecipeDecl { /* generated from the manifest: name, entries per stage, axes (name, values, kind, changes_interface), FixedState, TargetShape, push layout hash */ }

impl ShaderSystem {
    pub fn load_package(&mut self, bytes: AlignedBytes) -> Result<PackageId, ShaderError>;              // off the image; rkyv check, gpu.verify_package
    pub fn declare(&mut self, recipe: &RecipeDecl) -> Result<RecipeId, ShaderError>;                    // shader.layout_mismatch, shader.budget_exceeded, shader.unknown_entry
    pub fn request(&mut self, device: DeviceId, recipe: RecipeId, values: AxisValues, need: Need, owner: OwnerKey) -> Result<Resolved, ShaderError>;
    pub fn release(&mut self, device: DeviceId, owner: OwnerKey);                                        // the owner's pipelines lose one owner
    pub fn load_gate(&self, device: DeviceId) -> LoadGate;
    pub fn variant_table(&self, device: DeviceId) -> VariantTable;                                       // published at each service point
}
pub struct LoadGate { /* Send + Sync: atomic counts */ }
impl LoadGate { pub fn pending(&self) -> u32; pub fn failed(&self) -> u32; }
pub struct VariantTable { /* Send + Sync view: recipe -> sorted (values, PipelineId, quality); miss ring */ }
impl VariantTable { pub fn get(&self, recipe: RecipeId, values: AxisValues) -> Resolved; }  // no allocation, no lock; a miss gives Branching (or Neutral) and is queued, counted

// the form given to gpu (§3.4)
pub struct PipelineReads { /* per push field that is a resource index: read or not, stage mask; layout hash */ }
pub struct FixedState { /* raster, depth-stencil, blend per target, topology, samples */ }
pub struct TargetShape { /* color formats (up to the device limit), depth format, flexible: bool */ }

pub enum ShaderError { /* each with its code, shader.* */ }

// t3dd_shader_build — module `shader_build` (tool, editor hosts)
pub struct BuildRequest { /* sources (manifests), targets (apis), profile (development | release), key */ }
pub struct BuildReport { /* per source: programs, pipelines, cache hits, durations; per axis: factor; failures with file:line */ }
pub fn build(request: &BuildRequest, ctx: &mut JobContext) -> Result<BuildReport, BuildError>;          // a JobTask of the scheduler (BLOCKING children)
```

`NameKey`, `NameId`, `define_handle!`, `BoundedQueue` viennent de `core.md` ; `PipelineId`,
`DeviceId`, `MemoryAccount`, `SealedArtifact`, `VerifiedPackage` de `gpu.md` ; `JobTask`,
`JobContext` d'`ordonnanceur.md`.

## 5. Modèle d'exécution

- **Hors image, aux points de service** : lecture et vérification d'un paquet (tâche bloquante de
  service), déclarations, demandes, publication de la table des variantes, comptes de propriétaires,
  traitement de la file des cas imprévus.
- **Création des pipelines** : chez `gpu` (bande `Deferred`, ou compilateur de Metal 4 sur une file
  de qualité de service choisie, `gpu.md` §3.14) ; `shader` ne crée aucun fil.
- **Dans l'image** : seulement `VariantTable::get`, lecture d'un tableau trié (recherche dichotomique
  dans les variantes d'une recette), et le dépôt borné d'un cas imprévu. Aucune allocation, aucun
  verrou, aucune création.
- **Préparation du jeu** : travaux du module `shader_build`, tâches bloquantes de la famille de
  service, une par processus en cours.
- Rien ne se synchronise avec le rendu : la bascule d'un pipeline rechargé ou d'une reconfiguration
  se fait au point de service, quand le nouveau est `Ready`.

## 6. Mémoire

- Paquet : un tampon aligné par paquet, lu une fois, gardé tant qu'un pipeline en dépend (ses octets
  sont donnés à `gpu` à la création ; ensuite seules les tables restent utiles).
- Tables de variantes : tableaux plats triés par recette, refaits hors image ; publiés par échange
  atomique au point de service.
- File des cas imprévus : `shader.unforeseen.queue_slots` places ; pleine, le cas est compté et
  perdu pour la capture (jamais d'attente).
- Pipelines : ceux du contenu chargé ; leur mémoire se lit par `gpu.pipeline.list`.
- **Budget par image : zéro allocation** (essai `variant_lookup_allocates_nothing`, compteur de
  `core.md`). Quand rien ne change : aucun travail (essai `idle_shader_module_does_nothing_per_image`).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | aucun objet partagé par compteur : handles (`RecipeId`, `PipelineId`), comptes de propriétaires par clé | revue ; `clippy` sur `Rc`/`Arc` dans la crate |
| D2 | oui | préparation et compilation parallèles sur l'ordonnanceur ; aucun fil propre | `bench/pipelines-chargement` à 1 et à tous les workers |
| D3 | oui | rien dans l'image n'attend une création ; création en fond, bascule au point de service | essai `no_image_waits_on_a_pipeline` (horloge de l'image pendant 1 000 créations) |
| D4 | oui | lecture de la table des variantes sans allocation | `variant_lookup_allocates_nothing` |
| D5 | oui | réflexion calculée à la préparation, lue en place ; aucune réflexion à l'exécution | revue ; essai de lecture du paquet |
| D6 | oui | recettes, sortes d'axes, budgets, préparation au chargement, repli à branchements, caches préparés ; zéro création après le chargement | C-3 (`bench/pipelines-chargement`), `bench/pipelines-imprevus`, `budget_exceeded_fails_the_build` |
| D7 | oui | les recettes servent le rendu piloté par la carte : un pipeline par case de matières, noyaux de calcul préparés au chargement comme le graphique | `compute_pipelines_prepared_at_load` |
| D8 | sans objet | les synchronisations sont au graphe de rendu ; ce design donne seulement la réflexion qui vérifie les usages | — |
| D9 | sans objet | aucun script ; un graphe de matière décrit une apparence et devient une recette | — |
| D10 | oui | cache des travaux adressé par contenu, rechargement à chaud sans relance | `job_cache_hit_compiles_nothing`, `bench/shader-rechargement` |
| D11 | oui | compilateur dans un processus à part : son plantage fait échouer un travail, pas l'éditeur ni le jeu | essai `compiler_crash_fails_one_job` (exécutable factice qui s'arrête) |
| D12 | sans objet | — | — |
| D13 | oui | paquet lu d'un trait, vérifié une fois, lu en place ; artefacts compilés à la préparation | `package_read_is_one_pass` ; temps publié par `bench/pipelines-chargement` |
| D14 | oui | deux petites crates ; le compilateur hors du jeu ; aucun générique public | `dev.crate_graph.check` |
| D15 | oui | aucune saccade de compilation en jeu : images régulières | C-6 sur `bench/pipelines-imprevus` |
| D16 | oui | aucun système par image ; rien n'est relu ni recalculé sans changement | `idle_shader_module_does_nothing_per_image` |

**Défauts locaux de la spec**

| Défaut | Réponse | Vérification |
|--------|---------|--------------|
| SHD-F1 explosion | sortes d'axes, pas de disposition des sommets, états dynamiques hors clé, budgets | compte publié par scène |
| SHD-F2 le dessin attend | jamais : repli §3.9 ; `gpu` refuse un pipeline non prêt | `bench/pipelines-imprevus` |
| SHD-F3 préparation au meilleur effort | inventaire énumérable, une seule source | C-3 ; `prepared_key_is_the_drawn_key` |
| SHD-F4 pas de repli par dessin | repli pour tout dessin | `unforeseen_draws_with_branching` |
| SHD-F5 compilation à la volée en développement | compilation hors processus, cache des travaux, rechargement | `bench/shader-rechargement` |
| SHD-F6 création paresseuse bloquante | tout est créé à la porte de chargement | C-3 |
| SHD-F7 systèmes de préparation qui se chevauchent | un inventaire, une porte ; les caches des systèmes en sont des exports | revue |
| SHD-F8 cache construit par jeu humain | inventaire statique ; capture en complément | `inventory_complete_without_capture` |
| SHD-F9 éviction par minuterie | rendu par l'usage du contenu | `unload_releases_by_use_not_by_timer` |
| SHD-F10 dépendance au cache du pilote | préparation explicite au chargement ; archives ; aucune heuristique sur le pilote | `driver_change_recompiles_at_next_load_only` |
| SHD-F11 allocation et verrous au premier usage | rien au premier usage | `variant_lookup_allocates_nothing` |
| SHD-F12 compilation couplée aux données | compilation dans un outil à part, sources et manifestes en entrée | revue |
| SHD-F13 création Metal bloquante, calcul paresseux | création par le compilateur de Metal 4 en fond ; calcul préparé au chargement comme le graphique | `compute_pipelines_prepared_at_load` |
| SHD-F14 archive moissonnée à la main | archive produite à la préparation, par famille de carte | B-GPU-7 |
| SHD-F15 heuristiques du pilote | aucune | revue |
| SHD-F16 collecteurs dupliquant les passes | aucun collecteur : la recette est la seule déclaration | `target_mismatch_is_refused_at_graph_compile` |
| SHD-F17 deux chaînes pour Metal | une seule, choisie par B-GPU-8 | `shader_build.status` |
| SHD-F18 plafond par assertion | budgets réglables, échec nommé, coût d'un axe annoncé | `budget_exceeded_fails_the_build`, `new_axis_reports_its_cost` |
| SHD-F19 cache purgé en bloc | aucune purge en bloc | revue de `gpu.md` |
| SHD-F20 spécialisation partielle | axe « constante » sur Vulkan et Metal, développé sous Direct3D 12, mesuré | `bench/shader-variantes` |
| SHD-F21 repli limité à trois familles | repli pour toute recette | `branching_matches_specialized_image` |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-5 cache sur disque préchauffé au chargement, inventaire exporté | MUST | oui | §3.6, §3.8, §3.10 | mesuré ici (archive Metal, cache du pilote) ; SODB conçu |
| T-GPU-13 Slang chaîne unique, inventaire, morceaux, objets de shader pour l'itération | MUST | oui | §3.2, §3.6, §3.15 ; objets de shader en option de développement sous Vulkan | Metal mesuré ici ; le reste conçu |
| T-GPU-14 Rust-GPU en option, convertisseurs comme outils | SHOULD | oui, lot `shader-rust` | §3.2 ; bloqué avant B-GPU-8 | à mesurer ici |
| T-GPU-1 modèle de liaison unique | MUST | pour sa part | compilation contre les tables et les données poussées de `gpu.md` §3.7 | mesuré ici |
| T-EDI-11 recompilation en fond, ancien pipeline actif | MUST | oui | §3.12 | à mesurer ici |
| T-WEB-13 Slang vers WGSL hors ligne, refus nommé | MUST | prévu | cible WGSL de la chaîne au lot de l'export (P8b) ; un shader à rayons, mesh ou tessellation refusé avec sa capacité | conçu |
| T-NON-65 shader exotique passé en silence à l'export | à ne pas faire | tenu | refus nommé | conçu |
| T-GPU-2, T-GPU-3, T-GPU-4, T-LAT-* | MUST | sans objet ici | à `gpu.md`, `presentation.md` | — |

### État de l'art

Recherche faite le 2026-12-11 (DEC-313), après l'étude du 2026-11-18.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|-----------------------------------------------|
| Slang 2026.23.1 ; Metal « expérimental » (sommet, fragment, calcul, tâche, mesh) ; licence Apache-2.0 avec exception LLVM | [dépôt et README](https://github.com/shader-slang/slang), [versions, 2026-12-03](https://github.com/shader-slang/slang/releases) | une chaîne pour trois API | oui, langage du moteur ; la chaîne de Metal se tranche par banc | B-GPU-8 |
| Feuille de route de Slang : Metal et processeur annoncés « à partir de 2026.13 » | [diapositives Khronos](https://www.khronos.org/developers/linkto/slang-in-action-slides) (non relié à une version précise) | — | information ; ne remplace pas la mesure | B-GPU-8 |
| Spécialisation à l'édition de liens et modules précompilés de Slang (« expérimentaux ») | [guide de Slang](https://shader-slanggithubio-aidanfnv-wip.readthedocs.io/en/latest/external/slang/docs/user-guide/10-link-time-specialization.html) | moins de temps de compilation | plus tard, si le banc le montre | `bench/shader-compilation` |
| rust-gpu 0.10.0-alpha.1 (avril 2026), mesh, WGSL par naga, Vulkan 1.3 et 1.4 | [spirv-builder](https://docs.rs/crate/spirv-builder/0.10.0-alpha.1/source/README.md), [PenguinPulse](https://penguinpulse.pages.dev/news/2026-04-21-rust-gpu-v0100-alpha1-adds-mesh-shaders-wgsl-target-vulkan-1.html) | shaders tout en Rust | option, bloquée avant banc | B-GPU-8, partie 2 |
| Bibliothèques de pipelines Vulkan, liaison rapide | [proposition Khronos](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_graphics_pipeline_library.html) | chargement plus court, liaison sans compilation | oui (§3.15) | B-GPU-7 (sur une machine Vulkan) |
| Objets de shader : sans pipeline, mais un coût processeur toléré jusqu'à 150 % d'un dessin statique (étude du 2026-11-18) | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_EXT_shader_object.html), [couche d'émulation](https://vulkan.lunarg.com/doc/view/1.4.313.0/windows/shader_object_layer.html) | itération | développement seulement | — |
| `VK_KHR_pipeline_binary` (2024) : binaires par pipeline gérés par l'application ; RADV, puis ANV et NVK | [proposition](https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_pipeline_binary.html), [Phoronix](https://www.phoronix.com/news/Vulkan-1.3.294) | cache exact par pipeline | oui, à `gpu.md` (cache du pilote) | `bench/pipelines-chargement` |
| Metal 4 : compilateur explicite, files de qualité de service, pipelines non spécialisés, correspondance des sorties, sérialiseur et archives lisibles par Metal 3 et 4 | [Apple](https://developer.apple.com/documentation/metal/using-the-metal-4-compilation-api), [MTL4Archive](https://developer.apple.com/documentation/metal/mtl4archive) | création en fond, moins de pipelines, archives | oui | B-GPU-7 |
| Binaires de Metal préparés hors ligne par famille de carte (`metal-tt`), invalidés à une mise à jour du système et recompilés depuis la forme intermédiaire | [WWDC22 10102](https://developer.apple.com/videos/play/wwdc2022/10102/), [binary archives](https://developer.apple.com/documentation/metal/metal-binary-archives) | chargement à froid court sur Apple | oui (§3.10) | `bench/pipelines-chargement` |
| Spécialisé contre « ubershader » sur Apple : 58 ms contre 12,5 ms sur l'exemple ; l'ubershader en attendant les variantes | [WWDC23 10127](https://developer.apple.com/videos/play/wwdc2023/10127/) | justifie la chaîne : spécialisé normalement, branchements en repli seulement | oui (§3.9) | `bench/shader-variantes` |
| Direct3D 12 : programmes génériques dans les objets d'état ; programmes graphiques partiels (aperçu 1.721 en mai 2026, livrés en 1.620 en octobre 2026) | [Microsoft Learn](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/generic-programs), [billet](https://devblogs.microsoft.com/directx/partial-graphics-programs/), [1.620](https://devblogs.microsoft.com/directx/agilitysdk-1-620-retail-and-1-722-preview/) | morceaux partagés sous Windows | oui, par palier lu | conçu, sans machine Windows |
| *Advanced Shader Delivery* : base d'états (SODB) compilée par la plateforme par famille de carte, plusieurs bases par jeu (1.620) | [spécification](https://microsoft.github.io/DirectX-Specs/d3d/StateObjectDatabase.html), [article du 2026-09-15](https://developer.microsoft.com/en-us/games/articles/2026/09/prepare-your-game-for-advanced-shader-delivery-asd/) | zéro compilation au premier lancement sous Windows | oui, export (§3.10) ; disponibilité en conflit | conçu, bloqué sans magasin |
| Unreal 5.2 et après : préparation par collecte, objet retardé par défaut, repli de matière en option ; restent des saccades de programmes du moteur | [documentation d'Epic](https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine) ; billet d'Epic du 2025-02-04 ([lien](https://www.unrealengine.com/en-US/tech-blog/game-engines-and-shader-stuttering-unreal-engines-solution-to-the-problem), page refusée au robot, lue par extraits de recherche) | barre à dépasser | dépassée (§1) | C-3, `bench/pipelines-imprevus` |
| Fortnite : le billet d'Epic le cite comme cas où le cache groupé « convient mal » (contenu créé par les joueurs) ; « jusqu'à 10 000 pipelines par partie » (résumé de seconde main, non retenu) ; l'ancienne FAQ dit que la couverture n'y est jamais de 100 % | billet d'Epic ci-dessus ; [FAQ 4.26](https://docs.unrealengine.com/4.26/ko/SharingAndReleasing/PSOCaching/FAQ) | — | leçon : un inventaire doit suivre le contenu chargé, d'où le besoin `Ahead` (§3.8) | §13.4, question 1 |
| Unity 6 : trace des états puis préchauffage (synchrone, asynchrone ou progressif) ; ni calcul ni rayons | [manuel de Unity](https://docs.unity3d.com/6/Documentation/Manual/shader-pso-trace.html) | — | dépassé : inventaire statique, calcul compris | C-3 |
| Godot 4.4 : « ubershaders » par constantes de spécialisation, variantes optimisées compilées en fond pendant le jeu ; la 2D et un changement de multiéchantillon saccadent encore | [documentation](https://docs.godotengine.org/en/stable/tutorials/performance/pipeline_compilations.html) | — | retenu le repli ; dépassé : rien en fond après le chargement par défaut, reconfiguration préparée | `bench/pipelines-imprevus` |
| Bevy : cache de pipelines avec compilation asynchrone en tâche de fond ; wgpu : `PipelineCache` sous Vulkan seulement | [Bevy (DeepWiki, seconde main)](https://deepwiki.com/bevyengine/bevy/5.7-pipeline-specialization-and-caching), [wgpu](https://wgpu.rs/doc/wgpu/struct.PipelineCache.html) | — | non : compilation à la rencontre, un seul backend pour le cache | — |
| Validateur DXIL interne toujours employé par DXC (1.9.2602) ; empreinte du validateur publiée en 2024 | [NuGet](https://www.nuget.org/packages/microsoft.direct3d.dxc), [billet](https://devblogs.microsoft.com/directx/open-sourcing-dxil-validator-hash/) | plus de `dxil.dll` à part | oui | CI |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc |
|-----------------------------------------------------|--------------------------|--------------|
| Le moteur web compile ses pipelines par WebGPU, de façon asynchrone, et a des niveaux de rendu (`trillion3d-niveaux-de-rendu.md`) | dépassé : rien ne se crée en jeu ; un changement de niveau est un point de préparation (§3.8) | `setting_change_prepares_before_switching` |
| Familles de pipelines par capacité choisie à l'ouverture (export, T-WEB-12) | retenu pour l'export seulement | lot de P8b |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Shaders Slang | réduite | Slang vers WGSL hors ligne, validé par naga et Tint (T-WEB-13) ; liaison bornée |
| Shaders à rayons, mesh, tessellation | perdue | refus nommé avec la capacité (T-NON-65) |
| Axes « constante » | gardée | constantes de pipeline de WGSL |
| Archives, base d'états | perdue | sans objet dans le navigateur ; le moteur web prépare ses pipelines au chargement |
| Repli à branchements | gardée | même génération |
| Rechargement à chaud | perdue | sans objet à l'export |

## 9. Surface de commande

Domaines `shader` (module du jeu) et `shader_build` (module des outils). Verbes de la liste fermée
de `commandes.md` §9.3.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `shader.status` | `device?` | paquets, recettes, pipelines par état et par besoin, porte de chargement, politique après le chargement, chemins bloqués | lecture | non | — |
| `shader.pipeline.list` | `device?`, `state?`, `cursor?` | pipelines : recette, valeurs, qualité, durée de création, cause, propriétaires | lecture | non | — |
| `shader.pipeline.get` | `device`, `pipeline` | un pipeline, sa description et sa réflexion | lecture | non | — |
| `shader.recipe.list` | `source?` | recettes, axes et sortes, budget | lecture | non | — |
| `shader.recipe.get` | `recipe` | une recette, ses variantes, sa variante à branchements | lecture | non | — |
| `shader.inventory.get` | `api?` | l'inventaire du paquet : compte par API, statistiques | lecture | non | — |
| `shader.inventory.export` | `path` | chemin écrit | écrit les cas imprévus captés, en travail de fond | non (fichier neuf ; refus si existant sans `replace`) | `job.*` |
| `shader.inventory.clear` | — | — | vide la capture de la session | oui, capture seulement : « ne peut pas être annulée » (DEC-270) | — |
| `shader.prepare.run` | `device?`, `scope` (`scene`, `build`, `recipe`) | — | prépare un ensemble (porte de reconfiguration) | non | `shader.prepare.progress`, `shader.prepare.done` |
| `shader.prepare.status` | `device?` | restant, prêts, échecs, durée estimée | lecture (écran de chargement) | non | — |
| `shader.prepare.pause`, `shader.prepare.resume` | `device?` | — | suspend ou reprend une préparation `Ahead` | non | — |
| `shader.fallback.list` | `device?` | dessins en repli : recette, valeurs, niveau, nombre | lecture | non | — |
| `shader.package.list` | — | paquets chargés, API, signature, recettes | lecture | non | — |
| `shader.package.reload` | `path` | pipelines remplacés | relit un paquet, recrée en fond, substitue sous le même identifiant | non (l'ancien paquet se recharge) | `shader.reload.applied`, `shader.reload.failed` |
| `shader.axis.measure` | `recipe`, `axis`, `images?` | temps de la carte, temps de création, pipelines, par sorte | mesure en travail de fond sur la carte ouverte | non | `job.*` |
| `shader.stats.read` | `device?` | compteurs du §3.13 | lecture | non | — |
| `shader.trim` | `device?` | pipelines rendus | rend ce que plus aucun contenu ne demande | non | — |
| `shader.archive.export` | `path` | chemin écrit | sous Metal, écrit ce que le sérialiseur a moissonné en développement | non (fichier neuf) | `job.*` |
| `shader_build.run` | `sources?`, `apis?`, `profile` | rapport (§4) | compile, valide, scelle, écrit les paquets | non (paquets neufs) | `shader_build.finished`, `shader_build.failed` |
| `shader_build.check` | — | constats | liaisons générées à jour, budgets, déterminisme | non | — |
| `shader_build.status` | — | outils trouvés et versions, chaînes et chemins bloqués, cache des travaux | lecture | non | — |
| `shader_build.source.list` | — | sources, langage, recettes | lecture | non | — |
| `shader_build.variants.count` | `source?` | programmes et pipelines par axe, facteur d'un axe neuf | lecture | non | — |
| `shader_build.bindings.generate` | `source?` | fichiers écrits | écrit les liaisons Rust | non (fichiers régénérés, versionnés) | — |
| `shader_build.inventory.import` | `path` | entrées ajoutées | verse une capture dans l'inventaire | non | — |
| `shader_build.archive.generate` | `api`, `families?` | chemin écrit | archive de Metal ou base d'états | non | `job.*` |
| `shader_build.artifact.export` | `recipe`, `values`, `api`, `path` | chemin écrit | écrit le code intermédiaire ou cible d'une variante | non | — |
| `shader_build.job_cache.status`, `.trim`, `.clear` | — | taille, entrées | lit, rogne au plafond, vide | `.clear` oui (cache seulement, recalculable) | — |
| `shader_build.key.create` | `path` | clé publique | crée une clé de développement | non (refus si existante) | — |
| `shader_build.service.run`, `.stop`, `.status` | — | état | service de compilation du rechargement | non | `shader_build.service.*` |

**États lus sans commande propre** : les réglages par `setting.get` ; les événements par
`event.subscribe` (`shader.pipeline_ready`, `shader.unforeseen`, `shader.fallback_used`,
`shader.cache_invalidated`, `shader.layout_mismatch`, `shader.package_refused`,
`shader.target_mismatch`). **Ce qui n'est pas une commande** : déclarer une recette est le manifeste
d'une crate (des données), compilé par `shader_build.run`.

### Réglages

Ensemble `shader` (et `shader_build`) déclaré dans `SETTING_SETS` ; l'éditeur les montre sans rien
écrire. Sources `project, platform, user, session` sauf dit.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `shader.language.default` | choix `slang`, `rust` | `slang` ; DEC-031 | — | — | projet | immédiat (sources neuves) | — |
| `shader.after_load.policy` | choix `never`, `fast_link`, `background` | `never` ; C-3 ; §13.4 question 2 | — | — | projet, session | immédiat | — |
| `shader.unforeseen.fallback` | choix `branching`, `neutral`, `skip` | `branching` ; EX-21 | — | — | projet | immédiat | — |
| `shader.prepare.order` | choix `first_use`, `frequency`, `declared` | `first_use` ; raisonnement (§3.8), à mesurer | — | — | projet | au chargement suivant | — |
| `shader.prepare.warn_after_ms` | entier | 10 000 ; raisonnement : un chargement à froid long se dit | 100 à 600 000 | ms | projet | immédiat | — |
| `shader.prepare.ahead` | booléen | `true` ; Q-1 de §13.4 | — | — | projet | immédiat | — |
| `shader.inventory.capture` | booléen | `true` dans l'hôte éditeur et une sortie de développement, `false` dans un jeu livré ; raisonnement | — | — | projet, session | immédiat | — |
| `shader.unforeseen.queue_slots` | entier | 256 ; raisonnement : au-delà, le défaut de déclaration est déjà vu | 16 à 65 536 | places | global | rechargement (module) | — |
| `shader.release.after_unload_ms` | entier | 5 000 ; raisonnement : un aller-retour de scène ne recompile pas | 0 à 600 000 | ms | projet | immédiat | — |
| `shader.budget.programs_per_source` | entier | 256 ; raisonnement : un tiers du plafond par type relevé chez Unreal (832, §17.2), à mesurer | 1 à 65 536 | programmes | projet | build | — |
| `shader.budget.pipelines_per_recipe` | entier | 64 ; raisonnement, à mesurer sur `cmp-*` | 1 à 65 536 | pipelines | projet | build | — |
| `shader.axis.kind_overrides` | table (recette.axe → sorte) | vide ; la mesure `shader.axis.measure` la remplit | — | — | projet, plateforme | build | — |
| `shader.pieces.mode` | choix `auto`, `whole`, `pieces` | `auto` : la capacité lue et B-GPU-7 | — | — | plateforme | au chargement suivant | — |
| `shader.archive.metal.gpu_families` | liste | les familles d'Apple de la plateforme visée ; règle lue sur la plateforme | — | — | projet, plateforme | build | — |
| `shader.archive.sodb` | booléen | `true` pour une sortie Windows livrée ; raisonnement | — | — | projet, plateforme | build | — |
| `shader.compile.optimization` | choix `none`, `size`, `speed` | `speed` en livraison, `none` en développement | — | — | projet | build | — |
| `shader.compile.debug_info` | booléen | `true` en développement | — | — | projet | build | — |
| `shader.job_cache.dir` | chemin | sous `os.user_cache_dir` | — | — | utilisateur | immédiat | — |
| `shader.job_cache.shared_dir` | chemin | vide | — | — | projet, utilisateur | immédiat | — |
| `shader.job_cache.max_bytes` | entier | règle : 4 fois le dernier paquet complet | 16 Mio à 256 Gio | octets | utilisateur | immédiat | — |
| `shader_build.workers` | entier | règle : cœurs lus | 1 à 1 024 | travaux | utilisateur | immédiat | — |
| `shader_build.tools.slangc` (et `cargo_gpu`, `spirv_cross`, `spirv_val`, `metal`, `metal_tt`) | chemin | trouvé dans le kit épinglé, puis le chemin du système | — | — | utilisateur | immédiat | — |
| `shader_build.slang_version` | texte | la version épinglée par la CI (2026.23.1 à cette date) | — | — | projet | build | — |
| `shader.reload.enabled` | booléen | `true` dans l'hôte éditeur, absent d'un jeu livré | — | — | session | immédiat | — |
| `shader.reload.poll_ms` | entier | 100 ; raisonnement : sous le seuil de 250 ms du banc | 10 à 10 000 | ms | utilisateur | immédiat | — |
| `shader.package.dir` | chemin | dossier de sortie de la préparation du projet | — | — | projet | rechargement | — |

Aucune valeur n'est par niveau de rendu : les niveaux changent des valeurs d'axes, préparées au
chargement.

**Constantes gardées en dur**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format de paquet | entier | identifiant de format |
| taille des empreintes et de la signature | 32 et 64 octets | BLAKE3, Ed25519 |
| valeurs d'axes d'une variante | 64 bits | forme de `AxisValues` ; la préparation refuse une recette qui les dépasse |
| règle de disposition | scalaire | invariant de structure partagé par le shader et Rust |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Réglages `shader.*` | lignes de la fenêtre Réglages | `t3dd_editor` (générique) | `shader-L1` (déclaration) | `setting.get`, `setting.set` |
| Préparation en cours, pipelines par état, replis | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader.status`, `shader.prepare.status`, `shader.fallback.list` |
| Erreur de compilation rattachée à la ligne, état « en compilation » | diagnostic du fichier | `t3dd_editor` | `editeur-shaders` | `shader_build.service.status`, événements `shader.reload.*` |
| Budgets et coût des axes | vue de diagnostic | `t3dd_editor` | `editeur-shaders` | `shader_build.variants.count` |

Rien n'est accessible uniquement par ces vues.

## 10. Stack et dépendances

| Besoin du moteur (et chantier) | Candidate A | Candidate B | Si cela manque |
|--------------------------------|-------------|-------------|----------------|
| Compiler Slang (P2) | `slangc` lancé à part : offert, aucun `unsafe` | liaison `shader-slang` 0.1.0 (juillet 2025, MIT OR Apache-2.0, une version, build docs.rs en échec : [lib.rs](https://lib.rs/crates/shader-slang)) : demande une crate-frontière | A retenu ; B seulement si `bench/shader-compilation` le demande |
| Lire un paquet sans désérialisation (P2) | `rkyv` 0.8 (dans la pile) | `serde` (plus lent) | A |
| Vérifier et signer (P2) | `ed25519-compact` 2.6.1, MIT ([crates.io](https://crates.io/crates/ed25519-compact)) ; `blake3` (dans la pile) | — | — |
| Lire la réflexion JSON | `serde_json` (dans la pile) | — | — |

| Dépendance | Version | Options activées | Licence | Chaîne | Verdict |
|------------|---------|------------------|---------|--------|---------|
| `rkyv` | 0.8 | `bytecheck` | MIT | déjà contrôlée | admise |
| `ed25519-compact` | 2.6.1 | dans le jeu : `std` seul (vérification, déjà demandé par `gpu.md`) ; dans `t3dd_shader_build` : `std`, `random` | MIT | `getrandom` (MIT OR Apache-2.0, dans la pile) ; `ct-codecs` (MIT) écarté avec `pem` | admise ; `cargo deny` au lot |
| `blake3`, `serde`, `serde_json`, `bytemuck` | pile | — | — | déjà contrôlées | admises |

**Outils lancés à part, ni liés ni livrés** (hors de `deny.toml`, qui ne voit que les crates ; leur
licence est dite ici, DEC-061) : `slangc` (Apache-2.0 avec exception LLVM) ; DXC (licence open source
de l'Université de l'Illinois, NCSA, [dépôt](https://github.com/microsoft/DirectXShaderCompiler)) —
**une licence permissive absente de la liste blanche** : sans objet pour une crate, mais le mainteneur
décide si la CI peut l'installer (§13.4, question 7) ; `spirv-val` et `spirv-cross` (Apache-2.0) ;
`rust-gpu` (MIT OR Apache-2.0) ; outils Metal d'Apple (`metal`, `metal-tt`) et outil SODB de
Microsoft : outils propriétaires des systèmes, sur la machine de préparation seulement ; le
convertisseur d'Apple n'est employé que si B-GPU-8 le retient, et sa licence de redistribution n'est
pas écrite sur sa page ([Apple](https://developer.apple.com/metal/shader-converter)) : il ne serait
jamais livré.

### Frontières non Rust

**Aucune.** Le jeu ne parle à la carte que par `gpu` (crates-frontière déjà inscrites ou à venir de
`gpu.md`) ; les compilateurs sont des processus lancés par `std::process`, ce qui répond à DEC-083
sans `unsafe`. Recherche faite le 2026-12-11 : liaisons Rust de Slang (`shader-slang`, `slang`,
`minislang`) ; toutes passent par une liaison C, donc `unsafe`. La projection en mémoire du paquet
(`memmap2`) est écartée pour la même raison (§3.10). Bibliothèques tierces à `unsafe` interne :
`rkyv` (accès vérifié par `bytecheck`), `blake3` (SIMD), `ed25519-compact` ; éprouvées et déjà admises
par `gpu.md` et `core.md`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Compiler les shaders dans le jeu, à partir de la source | souplesse, contenu créé par les joueurs | compilateur livré, temps imprévisible au premier usage ; contraire à C-3 et EX-17 |
| Tout en « ubershaders » | aucun pipeline par variante | 58 ms contre 12,5 ms sur l'exemple d'Apple : C-10 perdu ; gardé comme repli seulement |
| Toutes les variantes en permutations | simple, une seule forme | l'explosion de SHD-F1 |
| Objets de shader de Vulkan comme chemin principal | plus de pipelines | coût processeur toléré jusqu'à 150 % d'un dessin statique ; Vulkan seul ; développement seulement |
| Collecteurs qui rejouent l'état des passes | pas de déclaration à écrire | SHD-F16 : divergences en silence |
| Inventaire tiré des seules sessions de jeu | couverture réelle | SHD-F8 ; gardé comme complément |
| Créer en fond le cas imprévu après le chargement, par défaut | variante rapide plus tôt | crée après le chargement (C-3) ; offert en réglage |
| Sauter le dessin ou retarder l'objet | simple | trou ou apparition tardive (C-11) ; reste le dernier niveau |
| Rechercher le pipeline par empreinte à chaque dessin | indépendant des propriétaires | coût processeur par dessin ; ici un identifiant tenu |
| Lier la bibliothèque de Slang dans l'outil | appels plus rapides | `unsafe` et plantage partagé ; repris si la mesure l'exige |
| `naga` comme chaîne commune | Rust pur | ne porte pas tout le modèle de liaison ni le mesh sur toutes les cibles (étude GPU) ; reste pour WGSL |
| Artefacts embarqués par script de build | un fichier de moins | DEC-094 |
| Purge des pipelines par minuterie | mémoire | SHD-F9, CL-8 |
| Heuristiques sur le cache du pilote | moins de créations | SHD-F15 |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-3 | scène chargée puis jouée 60 s, réglages par défaut ; compteur de `gpu.md` et `on_demand` | `bench/pipelines-chargement` ; essai `no_pipeline_created_after_load_with_complete_inventory` | 0, bloquant |
| D6, EX-21 | 100 cas imprévus injectés pendant le jeu | `bench/pipelines-imprevus` | 0 image au-delà de la période + 0,5 ms due à eux ; image égale (≤ 1/255) |
| Q-4 | temps de la porte : à froid, avec cache du pilote, avec archive ; à 1 worker et à tous | `bench/pipelines-chargement` | proposé ≤ 1 s pour 2 000 pipelines avec cache ou archive, machine de mesure |
| EX-20, Q-3 | axe joué en `program`, `constant`, `branch` | `bench/shader-variantes` | publié par API ; la sorte gagnante au-delà du bruit devient défaut (DEC-130) |
| EX-9 | enregistrement → pipeline prêt | `bench/shader-rechargement` | médiane ≤ 250 ms (proposé) |
| Temps de compilation | par travail, lancement contre API, cache | `bench/shader-compilation` (préparatoire, tiers seulement) | publié |
| B-GPU-7 | Metal 4 : création, archive, non spécialisé contre spécialisé, concurrence du sérialiseur | `bench/prep-gpu-pipelines` | publié ; décide `pieces.mode` |
| B-GPU-8 | trois chaînes vers Metal : temps, instructions, vitesse ; couverture de rust-gpu | `bench/prep-shaders-metal` (préparatoire, tiers seulement, avant `shader-build-L1`) | décide la chaîne de Metal et la libération du chemin Rust |
| C-6 | pendant `bench/pipelines-imprevus` | même banc | écart-type < 0,5 ms |

**Essais** (par lot au §14) : `same_sources_same_package_bytes`, `job_cache_hit_compiles_nothing`,
`budget_exceeded_fails_the_build`, `new_axis_reports_its_cost`, `bindings_out_of_date_fail_the_check`,
`push_layout_identical_on_all_targets`, `layout_mismatch_refused_at_load`,
`foreign_key_package_refused`, `compiler_crash_fails_one_job`, `package_read_is_one_pass`,
`variant_lookup_allocates_nothing`, `idle_shader_module_does_nothing_per_image`,
`no_image_waits_on_a_pipeline`, `unforeseen_draws_with_branching`, `branching_matches_specialized_image`,
`prepared_key_is_the_drawn_key`, `target_mismatch_is_refused_at_graph_compile`,
`compute_pipelines_prepared_at_load`, `setting_change_prepares_before_switching`,
`unload_releases_by_use_not_by_timer`, `driver_change_recompiles_at_next_load_only`,
`inventory_complete_without_capture`, `reload_keeps_old_pipeline_until_new_ready`,
`reload_error_points_to_file_and_line`, `rust_target_blocked_until_bench`.

**Module** : `idle_shader_module_does_nothing_per_image` prouve qu'éteint ou au repos il ne coûte
rien ; le poids de `t3dd_shader` dans un jeu livré est publié par le rapport, avec et sans lui.
**Exemple** : `examples/p2-fenetre` dessine son triangle par un pipeline préparé à la porte
(`exemple-L3`).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| Le chemin Rust n'est pas livré pour Metal et Direct3D 12 avant B-GPU-8 | un projet en Rust ne cible d'abord que Vulkan, dit et bloqué | à la seconde partie de B-GPU-8 |
| Direct3D 12, Vulkan, la base d'états et les morceaux ne sont pas mesurés sur la machine de mesure | chiffres « non mesuré » | à la première machine de ces API (DEC-148) |
| Les noyaux de `t3dd_gpu_kernels` ne sont pas « embarqués » dans la crate mais lus du paquet du moteur | un fichier à livrer | demandé à `gpu.md` comme précision (§13.6) |

### 13.2 Risques

| Risque | Ce qui le lève |
|--------|----------------|
| Le Metal de Slang est « expérimental » et le modèle de liaison sous Metal n'est pas vérifié pour lui | B-GPU-8 compare trois chaînes avant `shader-build-L1` ; la perdante est retirée |
| La variante à branchements d'une recette dépasse les registres et ralentit beaucoup | elle ne sert qu'à un cas imprévu, compté ; `bench/pipelines-imprevus` publie son coût |
| Le lancement d'un processus par travail rend le rechargement lent | `bench/shader-rechargement` ; crate-frontière hôte outil si le seuil est manqué |
| Le sérialiseur de Metal 4 plante sous plusieurs fils (fil 856142, macOS 27.2 bêta, étude GPU) | un seul fil écrit le sérialiseur (`gpu.md` : une seule tâche possède le cache) ; B-GPU-7 |
| Un inventaire incomplet dans un jeu livré | la capture en développement ; `inventory_complete_without_capture` sur les scènes du projet ; le repli dessine juste |
| La disposition scalaire n'est pas émise à l'identique par les trois cibles | `push_layout_identical_on_all_targets` ; repli : règle de Vulkan `std430`, par amendement |

### 13.3 Ce qui n'a pas pu être vérifié

- Que `slangc` produise directement une bibliothèque Metal compilée, et que ses constantes de
  spécialisation deviennent des constantes de fonction de Metal : non trouvé ; B-GPU-8.
- La disponibilité réelle d'*Advanced Shader Delivery* hors de l'application Xbox : sources en conflit.
- Le billet d'Epic du 2025-02-04 n'a été lu que par extraits (page refusée).
- La sortie exacte de la réflexion JSON de Slang sur l'usage des champs par étage (lu : l'option
  existe) : au lot `shader-build-L1`.
- La licence de redistribution du convertisseur d'Apple.
- La date et la version du pilote NVIDIA et Intel pour les programmes partiels.

### 13.4 Questions pour le mainteneur (recommandation en premier)

1. **Ce que compte C-3 dans un monde ouvert**, où des matières arrivent pendant la partie.
   (a) **Recommandé** : C-3 compte les créations **à la demande** après le chargement (zéro,
   bloquant) ; les créations **faites d'avance** par le chargement progressif (un asset n'est
   prêt à dessiner qu'avec ses pipelines) sont permises hors de l'image et publiées à part ;
   demande d'une cause au compteur de `gpu.md` ; (b) C-3 compte tout : tout l'inventaire du jeu se
   prépare au premier chargement (plus long, surtout au premier lancement d'un grand jeu).
2. **Un cas imprévu après le chargement.** (a) **Recommandé** : la variante à branchements tout de
   suite, la variante spécialisée au chargement suivant (aucune création en jeu) ; (b) la
   spécialisée en fond tout de suite (plus vite optimal, mais crée en jeu, comme Godot) ;
   (c) sauter le dessin.
3. **La chaîne de Metal.** (a) **Recommandé** : la trancher par B-GPU-8 entre trois (Slang direct,
   Slang par SPIR-V, Slang par DXIL et le convertisseur d'Apple), n'en garder qu'une ; (b) prendre
   tout de suite DXIL et le convertisseur d'Apple, plus mûr mais sans constantes de fonction, et la
   même chaîne qu'Unreal.
4. **Slang dans l'outil.** (a) **Recommandé** : lancer `slangc` à part (aucun `unsafe`, plantage
   isolé), mesuré ; (b) lier sa bibliothèque par une crate-frontière dès maintenant (plus rapide,
   `unsafe`).
5. **Les shaders en Rust.** (a) **Recommandé** : un lot à part, chaque cible bloquée et visible
   jusqu'au banc ; (b) le reporter à P7 (code de jeu).
6. **Les artefacts du moteur.** (a) **Recommandé** : un paquet construit par la préparation et lu
   au chargement, liaisons Rust versionnées ; (b) des artefacts versionnés dans le dépôt et
   embarqués (dépôt plus lourd, et un script de build).
7. **Les outils de compilation propriétaires ou sous une licence absente de la liste** (DXC sous
   licence NCSA, outils de Metal et de Microsoft), installés par la CI et sur le poste, jamais liés
   ni livrés. (a) **Recommandé** : les admettre comme outils de préparation ; (b) se limiter à Slang
   (pas de DXIL hors de Slang, pas de binaires par famille sous Metal).
8. **La sorte des axes par défaut.** (a) **Recommandé** : « constante » pour tout axe qui ne change
   pas l'interface, « programme » sinon, la mesure par plateforme corrigeant ; (b) tout en
   « programme » (plus simple, plus de programmes et de temps de préparation).

### 13.5 Questions pour le lecteur de specs

Aucune qui bloque. Une lecture utile à P3 : le nombre de pipelines d'Unreal sur les scènes `cmp-*`,
par sa statistique, lancé par le mainteneur (DEC-068), pour chiffrer le seuil du §1.

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte |
|--------|---------|--------------|
| `gpu.md` | **G-S1** : `GpuDevice::replace_pipeline(id, desc)` — même identifiant, l'objet natif changé au point de service quand le nouveau est prêt, l'ancien rendu après le compteur (ce que l'essai `old_pipeline_stays_until_new_is_ready` suppose) | amendement de `gpu.md`, avant `shader-rechargement` |
| `gpu.md` | **G-S2** : garder `PipelineReads` et `TargetShape` avec le pipeline, lisibles par `GpuDevice::pipeline_reads(id)` (pour le graphe de rendu) | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S3** : la clé repliée d'une description selon les états dynamiques que l'appareil porte (`GpuDevice::pipeline_key(&desc)`) ; la forme `PipelineDesc` du §3.4 | amendement, avant `gpu-L6` |
| `gpu.md` | **G-S4** (si la question 1 est (a)) : une cause donnée à `create_pipeline` (`load`, `ahead`, `on_demand`, `reconfigure`, `reload`), le compteur C-3 lisant `on_demand` | amendement |
| `gpu.md` | préciser §3.15 : `t3dd_gpu_kernels` porte ses sources et liaisons ; ses artefacts viennent du paquet du moteur | même amendement |
| `core.md` | la façade attend `LoadGate::pending() == 0` avant `mark_loading_done` | amendement de `core.md` |
| `render-graph.md` | rien de neuf : S1 tenu par construction ; lire `pipeline_reads` (G-S2) et refuser `shader.target_mismatch` à la compilation | le lot `graphe-L1` le dit à son départ |
| `renderer.md` | déclarer recettes et matières par manifeste ; lire les sommets par le shader ; demander ses pipelines en `ForLoad` ; une matière neutre par famille et par passe ; déclarer la variante à branchements dans `PassDecl::pipeline` | son design (DEC-312) |
| `presentation.md`, `interface-de-jeu.md`, `mires.md` | leurs programmes du §3.14 en manifestes | leurs lots |
| `commandes.md` | domaines `shader` et `shader_build` | au premier lot, par l'annuaire |
| `docs/architecture/crates.md` | ligne de `t3dd_shader_build` (« Shader build chain: Slang and Rust front ends run as separate processes, reflection, generated bindings, budgets, sealed packages, system caches export, hot-reload service ») | `shader-build-L1` |
| `workspace.md`, CI | étape `shaders` de `tools/check.sh` (`shader_build.check`) ; installation épinglée de Slang, `spirv-val`, DXC | `shader-build-L1`, exceptions dites au départ |

## 14. Découpage en lots

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `shader-L1` | **Le module du jeu, ce que `graphe-L1` et le premier lot du renderer demandent** : format du paquet (types partagés), lecture et vérification, recettes et axes (`program`, `branch` ; `constant` traité comme `program` jusqu'à `shader-constantes`), variante à branchements, `PipelineDesc` et `PipelineReads`, demandes et besoins, porte de chargement, ordre, comptes de propriétaires et rendu, table des variantes et file des cas imprévus, matière neutre (mécanisme), compteurs, commandes `status`, `pipeline.*`, `recipe.*`, `inventory.get/export/clear`, `prepare.*`, `fallback.list`, `package.list`, `stats.read`, `trim` ; réglages de son ensemble | `crates/t3dd_shader/**`, `docs/manual/shader.md` | `gpu-L6` ; G-S2 et G-S3 validés | essais `package_read_is_one_pass`, `foreign_key_package_refused`, `layout_mismatch_refused_at_load`, `variant_lookup_allocates_nothing`, `idle_shader_module_does_nothing_per_image`, `no_image_waits_on_a_pipeline`, `unforeseen_draws_with_branching`, `no_pipeline_created_after_load_with_complete_inventory`, `unload_releases_by_use_not_by_timer`, `setting_change_prepares_before_switching` (sur le backend de référence, paquets de test signés par une clé d'essai) |
| `shader-build-L1` | **La chaîne Slang** vers les trois API (chaîne de Metal retenue par B-GPU-8), validation, réflexion, liaisons générées, budgets et coût des axes, cache des travaux, assemblage et signature, clé de développement ; commandes `run`, `check`, `status`, `source.list`, `variants.count`, `bindings.generate`, `artifact.export`, `job_cache.*`, `key.create` | `crates/t3dd_shader_build/**` ; par exception dite au départ : l'étape `shaders` de `tools/check.sh`, les lignes d'installation de la CI, la ligne de `tools/crates.tsv` | `shader-L1` ; B-GPU-8 publié | `same_sources_same_package_bytes`, `job_cache_hit_compiles_nothing`, `budget_exceeded_fails_the_build`, `new_axis_reports_its_cost`, `bindings_out_of_date_fail_the_check`, `push_layout_identical_on_all_targets`, `compiler_crash_fails_one_job` ; un paquet du triangle accepté par `gpu` sur Metal ; SPIR-V et DXIL validés en CI |
| `shader-constantes` | axes `constant` : constantes de spécialisation (Vulkan), de fonction (Metal), développement des valeurs inscrites (Direct3D 12) ; `axis.measure` ; `kind_overrides` | `crates/t3dd_shader/src/axis/constants.rs`, `src/commands/axis.rs` (neufs), `crates/t3dd_shader_build/src/expand.rs` (neuf) | `shader-L1`, `shader-build-L1` | `branching_matches_specialized_image` sur Metal ; `bench/shader-variantes` publié |
| `shader-morceaux` | pipelines en morceaux par API, `pieces.mode`, politique `fast_link` | `crates/t3dd_shader/src/pieces.rs` (neuf), `tests/pieces.rs` | `shader-L1` ; les capacités de morceaux de `gpu.md` réalisées (`metal-L2`) | B-GPU-7 publié ; un cas imprévu lié sans compilation sous Metal 4 |
| `shader-archives` | archive de Metal par familles, base d'états, export du sérialiseur, import de la capture | `crates/t3dd_shader_build/src/archive/**` (neuf), `crates/t3dd_shader/src/commands/archive.rs` (neuf) | `shader-build-L1` ; `metal-L2` | `bench/pipelines-chargement` à froid, avec archive, avec cache ; `driver_change_recompiles_at_next_load_only` ; `inventory_complete_without_capture` |
| `shader-rechargement` | service de compilation, relève des sources, paquet d'un artefact, `package.reload`, substitution sous le même identifiant, diagnostics | `crates/t3dd_shader_build/src/service/**` (neuf), `crates/t3dd_shader/src/reload.rs` (neuf) | `shader-build-L1` ; G-S1 réalisé | `reload_keeps_old_pipeline_until_new_ready`, `reload_error_points_to_file_and_line` ; `bench/shader-rechargement` publié |
| `shader-rust` | front end Rust (`cargo gpu`), SPIR-V vers les deux autres par `spirv-cross` et DXC, réflexion, cibles bloquées jusqu'au banc | `crates/t3dd_shader_build/src/rust_front/**` (neuf) | `shader-build-L1` | `rust_target_blocked_until_bench` ; un shader Rust dessiné sous Vulkan en CI ; seconde partie de B-GPU-8 publiée |
| `editeur-shaders` (file unique de l'éditeur) | les vues du §9 « Dans l'éditeur » | à nommer par l'amendement d'`editeur.md` | P3b ; `shader-rechargement` | les vues n'appellent que des commandes du §9 |

**Avant le code**, un agent de mesures écrit et lance B-GPU-8 (`bench/prep-shaders-metal`) : il ne
porte que sur des outils tiers (chaînes de Slang vers Metal), c'est donc un banc préparatoire permis
avant la porte (`03-techniques-de-pointe.md`, « Mesurer avant la porte »).

**Le chemin de la vue 3D** : `gpu-L6` → `shader-L1` → `shader-build-L1` → (avec `graphe-L1`) → le
premier lot de `renderer.md`. Les autres lots partent après `shader-build-L1`, sur des fichiers
neufs ; chacun ajoute par exception dite à son départ la ligne `mod` de son module dans `lib.rs` de
la crate. Le code attend la validation de ce design et, comme tout P2 hors du chemin de la première
fenêtre, la porte de P1 (DEC-240, DEC-258), sauf décision du mainteneur.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
