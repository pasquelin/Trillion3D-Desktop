# Design — Le graphe de rendu : passes déclarées, compilées une fois, enregistrées seulement quand elles changent (`render_graph`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Date** | 2026-12-11 |
| **Specs d'entrée** | `docs/specs/render-graph.md` (relue en entier le 2026-12-11) ; pour ce qu'elles demandent à ce système : `docs/specs/rhi.md`, `docs/specs/presentation-et-latence.md`, `docs/specs/shaders-et-pipelines.md` |
| **Études d'entrée** | `docs/references/etude-gpu-shaders.md` (R2, R3, R4, §2.2 à §2.4) ; `etude-affichage-latence.md` (verrou de la caméra, reprojection) ; `etude-effets-visuels.md` (horodatages par effet, T-EFX-24) ; `etude-export-web.md` (chemin 2) ; `trillion3d-niveaux-de-rendu.md` (résolution par seizièmes) |
| **Crates concernées** | `t3dd_render_graph` (couche 2 ; bibliothèque et module `render_graph`) ; par demande à leurs designs : `t3dd_present`, `t3dd_frame`, `t3dd_gpu` |
| **Designs dont celui-ci dépend** | `gpu.md` (VALIDÉ, avec ses amendements, en particulier 10, 20, 21, 47 et 48), `presentation.md` (VALIDÉ, §3.11, §13.6, amendements 23 à 27), `frame.md` (VALIDÉ, §3.6, §3.16, amendements 36 et 39), `ordonnanceur.md` (VALIDÉ, §3.5, §3.7, §4), `core.md`, `reglages.md`, `commandes.md` |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Pour dessiner une image, la carte graphique enchaîne des dizaines d'étapes (les
« passes ») : dessiner la profondeur, éclairer, flouter, composer. Chaque passe lit et écrit des
images de travail. Entre deux passes, la carte doit être prévenue (« attends que l'écriture soit
finie avant de lire ») : ce sont les synchronisations. Le graphe de rendu est le chef d'orchestre :
chaque passe dit une fois ce qu'elle lit et écrit, et le graphe en déduit seul l'ordre, les
synchronisations et la mémoire.

**Ce qu'Unreal fait, et ce que nous faisons mieux.**

1. Unreal **jette et refait son graphe à chaque image**, même quand rien ne bouge. Ici, le graphe
   est **compilé une fois** et gardé ; il ne se recompile, en arrière-plan, que quand sa forme change
   (une passe ajoutée, une taille d'image qui dépasse sa marge). Une image ne paie que ce qui a changé.
2. Unreal **réenregistre toutes les commandes à chaque image**. Ici, une passe dont rien n'a changé
   **réemploie ses commandes de l'image d'avant** (la « bande gardée » de `gpu.md`) ; une passe dont
   la sortie est gardée et dont les entrées n'ont pas changé **n'est même pas envoyée à la carte**.
   C'est le cas de la vue 3D de l'éditeur quand seul un panneau change : zéro travail pour la vue.
3. Sur Mac, Unreal **ne partage pas la mémoire** entre images de travail qui ne vivent pas en même
   temps. Ici, elles se partagent la mémoire sur les trois API, Mac compris, et même entre les
   fenêtres d'une même carte.
4. Sur les puces d'Apple, Unreal **ne garde jamais les résultats dans la mémoire rapide de la puce**
   (la « tuile »). Ici, les passes voisines qui le permettent sont fusionnées en une seule, et leurs
   images intermédiaires n'existent même pas en mémoire : moins de trafic, donc plus d'images par
   seconde, et un anticrénelage plus fin pour presque rien.
5. Unreal **éteint sa détection d'erreurs** dès que l'enregistrement est parallèle, c'est-à-dire par
   défaut. Ici, une passe ne peut pas nommer une image qu'elle n'a pas déclarée (le compilateur Rust
   le refuse), et la couche de la carte vérifie les synchronisations dans le jeu livré lui-même.

**Ce qui revient au mainteneur** (§13.4) : six choix, chacun avec ma recommandation, dont le plus
important est de laisser le graphe **réordonner les passes** pour baisser la mémoire (recommandé), et
de **partager la mémoire de travail entre les fenêtres** d'une même carte (recommandé).

**Les lots** (§14) : sept lots. Le premier (`graphe-L1`) donne tout le socle : déclarer, compiler,
enregistrer en parallèle, garder, partager la mémoire, poser les nœuds de la carte dans l'ordre de
`gpu.md`, le verrou de la caméra, la marge de reprojection. Avec le deuxième (`graphe-sortie`, la
présentation qui passe par le graphe) et le remplacement d'un graphe en marche (`frame-graphe-remplace`),
c'est ce qu'il faut à la vue 3D de l'éditeur (`editeur.md`, pas 10) dès que le premier lot de
`renderer.md` dessine.

## 1. Objectifs et non-objectifs

**Objectifs dans P2.**

- Une API où **chaque passe déclare ses ressources et sa nature en un seul endroit** ; les
  coupures de synchronisation (`SyncCut` de `gpu.md` §3.9), l'ordre, les durées de vie, la mémoire
  et les dépendances entre files s'en déduisent seuls (EX-1, D8).
- Un graphe **compilé hors de l'image**, gardé, recompilé seulement quand sa forme change, en tâche
  de fond, et remplacé en place à un point de service (EX-2, D16).
- **Zéro allocation par image** sur tout le chemin du graphe, prouvé par essai (EX-3, D4).
- **Le partage de mémoire des transitoires** dans des tas de placement, sur Metal, Vulkan et
  Direct3D 12 (EX-4), choisi à la compilation par un placement « du plus gros au plus petit » sur
  les intervalles de vie.
- **La fusion des passes sur un GPU à tuiles** (T-GPU-8, MUST là où la capacité est lue), en passes
  de rendu à phases avec cibles sans mémoire.
- **Le calcul asynchrone** par une table de politique mesurée, jamais présumé, avec ses points de
  synchronisation et ses vies étendues au plus juste (EX-5, EX-13).
- **L'enregistrement parallèle** des passes, en blocs équilibrés par le coût mesuré de chaque passe,
  et **la garde** des bandes inchangées (EX-15, D16).
- La **validation** des déclarations à la compilation, toujours active, et le contrôle des accès de
  `gpu.md` en production, actif même en enregistrement parallèle (EX-6, EX-10, EX-11).
- Le **graphe de l'image d'une sortie** posé dans l'ordre que `gpu.md` amendement 47 fixe (prêt,
  encodage, soumission, reprise), avec le **nœud du verrou de la caméra juste avant la soumission**
  et le **nœud de l'avis juste après** (`presentation.md` §3.11, §13.6).
- Le **bloc de la caméra nommé par son adresse** dans l'anneau d'envoi, jamais par une copie faite
  à l'enregistrement (`presentation.md` §13.6).
- La **marge de bord de la reprojection** agrandit l'image rendue (`presentation.md` §3.11 point 4).
- Tout pilotable (`render_graph.*`), tout réglable, un module.

**Non-objectifs.**

| Ce qui n'est pas ici | Où |
|----------------------|----|
| Le contenu des passes (profondeur, éclairage, culling, image finale) | `renderer.md` (P3), `image-finale.md` (P3c) |
| Les shaders, leur réflexion, les pipelines, le cache | `shaders-et-pipelines.md` (P2) |
| Les primitives de la carte : bandes, coupures, tas, files, soumission, vérificateur | `gpu.md` (VALIDÉ) ; ce design s'en sert, il ne les refait pas |
| La présentation, le rythme, la lecture de la caméra au dernier instant | `presentation.md` (VALIDÉ) ; ce design pose ses nœuds dans le graphe de l'image |
| Le graphe des tâches du processeur (nœuds, exécution) | `ordonnanceur.md` (VALIDÉ) ; un graphe de rendu compilé **devient** un graphe de l'ordonnanceur |
| Un fil de rendu et sa file de commandes | rien : il n'y en a pas (Q-3) ; le découplage vient des étages de `frame.md` |
| Plusieurs GPU dans un même graphe | `gpu.md` §3.19, T-GPU-15 (module éteint) : un graphe par appareil, dit au §3.4 |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une image dont la forme du graphe ne change pas ne compile rien, n'alloue rien, et ne réenregistre que les passes changées : le coût processeur du graphe d'une image immobile est d'au plus **0,2 µs par passe** sur la machine de mesure, contre la reconstruction complète d'Unreal | RDG-F1, RDG-F2, RDG-F15, §4.3 | B-GPU-9 `bench/graphe-rendu` (scénarios « immobile », « caméra seule », « un panneau ») ; C-5 ; essai `still_image_records_nothing_and_allocates_nothing` |
| Les transitoires partagent la mémoire sur Metal (Unreal : aucun partage, objets entiers seulement) : pic de mémoire des transitoires au plus égal à la **largeur maximale** du graphe (la somme des ressources vivantes à la pire passe), non à la somme des tailles | RDG-F5, EX-4, §7 | B-GPU-5 `bench/prep-gpu-alias` et `bench/graphe-rendu` (pic, somme, largeur) |
| Fusion des passes en passes à phases avec cibles sans mémoire sur tout GPU à tuiles lu, Mac compris (Unreal : jamais sur Mac) ; fusion et asynchrone non exclusifs | RDG-F6, CL-4, CL-5, §17 | B-GPU-4 `bench/prep-gpu-tuiles` ; C-10 sur `cmp-*` (P3) |
| L'accès non déclaré est impossible à écrire en Rust sûr, et le contrôle des accès de la carte reste actif en enregistrement parallèle et en production (Unreal : détection éteinte par défaut) | RDG-F13, CL-13, EX-11 | essais `undeclared_resource_cannot_be_bound`, `verifier_runs_with_parallel_recording` (de `gpu.md`) |
| Le graphe réordonne les passes pour baisser le pic de mémoire et rapprocher les passes fusionnables (Unreal : l'ordre d'ajout, figé) | RDG-F12, Q-8, Q-13 | `bench/graphe-rendu` : pic de mémoire et temps GPU, ordre `declared` contre `memory` |

**C-10 et C-11.** Le graphe ne dessine aucun pixel ; il donne au renderer du temps et de la mémoire.
**C-10** : sur la machine de mesure, trois leviers mesurés : la fusion en tuile (bande passante
retirée, B-GPU-4), le temps processeur du graphe ramené à presque rien quand la forme ne change pas
(B-GPU-9), et les passes inchangées qui ne partent pas à la carte. **C-11** : la mémoire de travail
partagée et les cibles sans mémoire rendent abordables, à cadence égale, un anticrénelage multiéchantillon
résolu dans la tuile et des cibles intermédiaires en précision plus haute ; c'est au renderer de s'en
servir (`renderer.md`, `image-finale.md`), et C-11 se mesure en P3c. Gagner des images en rendant moins
bien n'est pas recevable : rien ici ne baisse la qualité.

## 2. Exigences reprises des specs

### `render-graph.md` : les quinze exigences

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 déclaration unique, déduction seule | §3.6 : la passe déclare sa nature et chaque usage par une méthode typée ; le jeton rendu est la seule voie vers l'indice de liaison ; le compilateur déduit dépendances, vies, coupures, files (§3.8) |
| EX-2 graphe réutilisé quand rien ne change | §3.7 : compilé hors image, gardé ; recompilé seulement sur changement de forme ; marge d'étendue ; variantes gardées (§3.9) |
| EX-3 zéro allocation par image | §6 : tables réservées à la compilation ; essai `image_graph_allocates_nothing_once_warm` |
| EX-4 partage de mémoire sur Metal | §3.10 : tas de placement Metal (`gpu.md` §3.8), placement compilé, coupures `Alias` |
| EX-5 calcul asynchrone spécifié | §3.12 : bifurcation et jonction depuis la file principale, `Handoff` et attentes, vies étendues jusqu'au point de synchronisation qui suit le dernier usage |
| EX-6 validation systématique | §3.14 : à la compilation, toujours (lecture avant production, sortie jamais lue, cycle, fuite d'exportation) ; à la soumission, le contrôle des accès de `gpu.md` |
| EX-7 envoi ordonné, coût faible, sans verrou global | §3.3, Q-3 : pas de fil de rendu ni de file de commandes ; contributions par une file bornée sans verrou, appliquées au point de service ; données par image par la publication de `frame.md` et l'anneau d'envoi |
| EX-8 événements et statistiques sans coût sans écouteur | §3.15 : compteurs par image dans une table réservée ; événements émis seulement si un abonné existe (un atomique lu) |
| EX-9 surfaces de pilotage | §9 |
| EX-10 validation contrôlable à l'exécution | réglages `render_graph.debug.*`, prise d'effet à la recompilation suivante, lancée aussitôt (§9) |
| EX-11 détection active en parallèle | §3.6 (types) et `gpu.md` §3.9 (contrôle à la soumission, après l'enregistrement parallèle) |
| EX-12 refléter Metal sans calcul inutile | §3.11 : les états fins se calculent une fois, à la compilation ; aucun calcul par image ; sous Metal, aucune coupure `Layout` n'est même produite |
| EX-13 rien ne dépend de l'asynchrone | §3.12 : une file repliée donne le même graphe, sans changer une ligne d'appelant |
| EX-14 ressources inutilisées sans effet | §3.6 : une déclaration non employée par le shader (réflexion de `shaders-et-pipelines.md`) est dite et retirée des vies, sauf geste `keep_declared` |
| EX-15 « mes entrées n'ont pas changé » | §3.13 : l'empreinte d'une passe ; la sortie gardée ; la bande gardée |

### Les treize questions

| Question | Réponse |
|----------|---------|
| Q-1 grain de réutilisation | Trois grains : la **forme compilée** du graphe entier d'une sortie (gardée tant que les déclarations ne changent pas, §3.7) ; la **bande** de chaque unité d'enregistrement (gardée tant que l'empreinte de sa passe ne change pas, §3.13) ; la **sortie gardée** d'une passe (la passe n'est pas soumise, §3.13) |
| Q-2 « une passe n'a pas changé » | Par une **empreinte** que la passe rend à chaque image (`PassRecord::stamp`, un `u64` lu en quelques nanosecondes) combinée aux **versions** des ressources qu'elle lit, propagées dans l'ordre compilé (§3.13) ; aucune mise en place n'est refaite |
| Q-3 file de commandes séparée ? | Non. Le découplage jeu/rendu vient des étages de `frame.md` (pas N+1, image N, carte N-1) ; le graphe de l'image tourne sur les workers de frame ; aucune fermeture n'est envoyée d'un fil à l'autre (§3.3) |
| Q-4 partage de mémoire sur Metal | Tas de placement (`gpu.md` §3.8), décalages choisis à la compilation, coupure `Alias` à la première passe de l'occupant suivant (§3.10) |
| Q-5 fusion sur Apple ; exclusive de l'asynchrone ? | Oui, fusion en passes à phases dès que `tile_based` est lu (§3.11) ; **non exclusives** : une attente ou un transfert vers une autre file coupe seulement la chaîne fusionnée à cet endroit ; la table mesurée arbitre (§3.12) |
| Q-6 déclarations à la main | La nature de la passe se déduit des usages (rendu s'il a une cible, copie s'il ne fait que copier, sinon calcul) ; les accès sans liaison (arguments indirects, sources de copie) sont des usages typés ; « ne jamais éliminer » disparaît (une passe qui écrit une ressource importée ou exportée est une racine ; un effet hors graphe s'exprime en important la ressource) ; la charge se mesure ; le mode d'accès externe n'existe pas (§3.6) |
| Q-7 ressources externes, mode externe | Les importations sont nécessaires (image de sortie, historiques, scène GPU, tampons à plages) ; le mode d'accès externe ne l'est pas : tout travail hors graphe passe par `submit_background` de `gpu.md`, avec ses accès déclarés (§3.6) |
| Q-8, Q-13 ordre des passes | Le graphe **réordonne** dans les contraintes de dépendance : ordre `memory` par défaut (pic de mémoire, puis fusion, puis nombre de coupures ; l'ordre de déclaration départage), `declared` en réglage (§3.8, §13.4 question 1) |
| Q-9 visibilité de profilage | Une portée de temps et un marqueur par passe (`gpu.md` §3.21), lus au point de service ; compteurs par image ; événements à l'abonnement ; graphe compilé lisible et exportable (§3.15, §9) |
| Q-10 placement Metal sûr | Ressources non suivies dans des tas de placement ; synchronisation par nos coupures (`Alias` : barrière de file en Metal 4, fence en Metal 3, `gpu.md` §3.9) ; le contrôle des alias de `gpu.md` en essai (§3.10) |
| Q-11 même déclaration pour lier et informer | Oui, et mieux : la déclaration rend des **jetons** ; seul un jeton donne l'indice de liaison que la passe pousse au shader ; liaison et information ne peuvent pas diverger (§3.6) |
| Q-12 fermetures et durée de vie | Le code d'une passe est un objet (`Box<dyn PassRecord>`) fait hors image, possédé par la forme compilée, `'static` et `Send + Sync` : aucune borne de taille, aucun pointeur pendant possible en Rust sûr ; les données d'une image s'atteignent par poignées (§3.6) |

### Ce que `gpu.md` §13.6 demande à ce design

| Demande | Réponse |
|---------|---------|
| transitoires placés dans des tas ; état des ressources d'allocation propre lu avant de les nommer | §3.10 ; §3.13 (une importation `AwaitingResidency` saute sa passe et sa fermeture, comptée) |
| `claim_image_cases` puis `reserve_frame_pools` au début de chaque image, image sautée sur refus | §3.5, nœud `PlanImageTask` |
| coupure à la frontière de la passe qui accède, du côté de celle qui attend | §3.11 |
| coupures par frontière et en-tête des bandes (passe, ressources, accès) | §3.11 ; l'en-tête est une table faite à la compilation (§6) |
| recouvrements, fusion à phases, table de politique de l'asynchrone | §3.10, §3.11, §3.12 |
| enregistrer en tâches parallèles, garder, poser `NativeEncodeTask` et `SubmitTask`, découper une passe longue, sauter et dire une passe dont la bande est refusée | §3.5, §3.13 |
| portée de temps et marqueur par passe ; « rayons et mesh dans un même pipeline » lu | §3.15 ; §3.11 (une chaîne ne mêle pas ce que la capacité refuse) |
| seuil de C-5 côté graphe | §12 |
| l'appareil par la porte de l'image, prêt et reprise autour de l'encodage et de la soumission, une image à la fois par appareil | §3.5 (amendement 47 de `gpu.md` : `ImageAccess`, `ImageTapesSlot`, `LendTapesTask`, `TakeBackTapesTask` ; le groupe d'images de `frame.md` amendement 39) |
| (amendement 47 ligne 4 (c)) « un graphe qui enregistre en parallèle fait enregistrer ses passes dans leurs propres bandes, puis un seul nœud exclusif les ajoute à la liste dans l'ordre de soumission » | §3.5 : `GatherTapesTask` |

### Ce que `presentation.md` §13.6 demande à ce design

| Demande | Réponse |
|---------|---------|
| bloc de la caméra nommé par son adresse dans l'anneau d'envoi, jamais copié à l'enregistrement | §3.16 : les **blocs de l'image**, une tranche de l'anneau prise en tête d'image ; les passes en poussent l'adresse ; la demande d'une **racine d'image** à `gpu.md` pour que cette adresse ne soit plus écrite dans la bande (§13.6, demande G1) |
| nœud du verrou juste avant `SubmitTask`, nœud de l'avis juste après | §3.5 : `OutputHooks::before_submit` et `after_submit` |
| la marge de bord de la reprojection agrandit l'image rendue | §3.9 : l'étendue rendue d'une sortie est l'étendue de la surface agrandie de `present.reprojection.guard_band_permille` de chaque côté quand la reprojection est allumée |

### Ce que `frame.md` amendement 39 point 16 laisse à ce design

Le remplacement en place du graphe d'un étage « n'est pas écrit ici […] ; ce lot-là l'ajoute au
tableau, par la même file (une troisième sorte de demande), et le dit ». **Réponse** : §3.7, demande
F1 au §13.6 et lot `frame-graphe-remplace` au §14.

### Ce que `editeur.md` attend (§3.10, pas 10)

La vue 3D devient **une cible du rendu à la taille du trou**, composée sur la carte sans copie.
**Réponse** : §3.17. La vue est une contribution du renderer à la sortie de la fenêtre ; son image est
une ressource **gardée** que la composition de `present` lit ; quand la vue ne change pas, ses passes
ne partent pas (§3.13) ; un redimensionnement du trou reste dans la marge d'étendue sans recompiler
(§3.9).

## 3. Architecture

### 3.1 Vue d'ensemble

```
   hors de l'image                                         dans l'image (lot d'image, workers de frame)
   ───────────────                                         ─────────────────────────────────────────────
 contributeurs  ──PassSet──▶ registre de la sortie          tête de present (racine, apply_settings)
 (present, renderer,          │  (module render_graph,               │
  vues de l'éditeur)          │   point de service)        PlanImageTask   (exclusif : cases, réserves,
                              ▼                                       │      empreintes, sauts, blocs d'image)
                       compilation en tâche de fond         RecordPassesTask (parallèle : une bande par
                       (DAG, élimination, ordre, files,              │      unité à réenregistrer)
                        fusion, vies, placement, coupures,  GatherTapesTask (exclusif : la liste dans
                        plan d'enregistrement)                       │      l'ordre de soumission)
                              │                             LendTapesTask ─▶ NativeEncodeTask
                              ▼                                       │
                       forme compilée + graphe de           [nœud du verrou de present]
                       l'ordonnanceur lié                             │
                              │                             SubmitTask ─▶ TakeBackTapesTask
                              ▼                                       │
                 present le dépose ou le remplace           [nœud de l'avis de present]
                 au tableau des sorties (frame.md)
```

Trois idées portent tout le design :

1. **Une forme compilée par sortie**, faite hors de l'image et gardée (§3.7). Elle contient tout ce
   qu'une image demande, rangé dans des tables réservées : l'ordre des passes, leur file, leurs
   chaînes fusionnées, leurs coupures, l'en-tête de leurs bandes, la place de chaque transitoire dans
   la mémoire, le plan d'enregistrement. Elle **devient un graphe de l'ordonnanceur** (`GraphSpec`
   compilé, lié), que `present` dépose au tableau des sorties de `frame.md`.
2. **Une image ne fait que le nécessaire** (§3.13) : chaque passe rend une empreinte ; les passes
   inchangées réemploient leur bande gardée ; celles dont la sortie est gardée et les entrées
   inchangées ne partent pas du tout.
3. **Rien n'est fait deux fois ni à deux endroits** : les primitives sont celles de `gpu.md`
   (bandes, coupures, tas, nœuds de la carte, porte de l'image) ; le graphe des tâches est celui de
   l'ordonnanceur ; l'étage et son bail sont ceux de `frame.md` et de `present`. Ce design ne refait
   ni un allocateur, ni une file, ni un ordonnanceur.

Ce découpage **n'est pas** celui du moteur étudié : pas de constructeur recréé à chaque image, pas de
fil de rendu, pas de tuyau de commandes, pas de structure de paramètres de shader créée par image,
pas de pool de cibles à verrou global, pas de mode immédiat.

### 3.2 Module au choix ou socle (DEC-101)

`render_graph` est un **module au choix**, dans la crate `t3dd_render_graph` (couche 2), qui requiert
`gpu` (`requires = ["gpu"]`).

- **Pris par défaut** dans un nouveau projet des hôtes « jeu » et « éditeur » : `present` le requiert
  dès le lot `graphe-sortie` (§14), et `renderer` le requiert. Un hôte sans carte graphique (serveur
  de simulation, outil) ne le prend pas.
- **Non pris** : ses commandes, ses réglages et ses événements n'existent pas ; aucune scène ne le
  nomme (il ne porte aucun composant du monde) ; `present` ne peut pas être pris sans lui (le
  contrôle des modules le refuse par `requires`, `core.md` §3.6).
- **Pris mais sans sortie** (aucune fenêtre, aucun rendu hors écran) : aucune tâche, aucun nœud,
  aucune mémoire de la carte ; son point de service lit un mot de résumé et rend la main. Essai
  `render_graph_without_outputs_costs_nothing`.
- **Éteint en marche** (`module.disable`) : ses sorties lâchent leur forme compilée ; `present`,
  qui le requiert, s'arrête avant lui (ordre des modules, `core.md`).

### 3.3 Fils, données et découplage (Q-3, EX-7)

Il n'y a **ni fil de rendu, ni file de commandes de rendu**. Ce que le moteur étudié fait passer
d'un fil à l'autre par des fermetures sous verrou passe ici par trois voies, chacune sans verrou :

| Ce qui passe | Par où | Quand |
|--------------|--------|-------|
| la forme du rendu (passes, ressources, importations) | une **contribution** (`PassSet`), déposée par son auteur dans une file bornée du module (`BoundedQueue` de `t3dd_collections`, places réservées à l'ouverture) | hors image, n'importe quel fil ; appliquée au point de service du module |
| les données d'une image (caméra, objets, réglages de vue) | la **publication par pas** de `frame.md` §3.9, lue par les passes à leur enregistrement ; les données de la carte par les tampons à plages (`RangeBuffer`) et l'anneau d'envoi | dans le lot d'image |
| les petites mises à jour de la carte demandées par le jeu | les modules qui les possèdent, à leur point de service (`gpu.md` §3.8, `submit_background`) | hors image |

L'ordre est celui de chaque voie : la file bornée garde l'ordre de dépôt, la publication est par pas.
Le coût d'un dépôt : une comparaison-échange sur la file, un mot de résumé levé, un réveil du point de
service s'il dort. Une file pleine rend la contribution à son auteur, qui la redépose au point de
service suivant : jamais de perte, jamais d'attente (`render_graph.contribution_queue_full`).

### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)

| Ce qui dépend du matériel | Très petite machine | Très grosse machine | Comment le système monte |
|---------------------------|---------------------|---------------------|--------------------------|
| Cœurs du processeur | un worker de frame : l'enregistrement tient en un bloc, en série, sans fil de plus ; la compilation tourne en bande `Deferred` entre deux images | cent workers : autant de blocs d'enregistrement que le travail en remplit ; une passe longue se coupe en unités (§3.13) | le nombre de blocs suit `PlanInput::participants` de l'ordonnanceur à chaque image, jamais un nombre écrit |
| Mémoire de la carte | carte intégrée de 2 Gio : le partage de mémoire des transitoires et la mémoire commune à toutes les sorties d'un appareil (§3.10) baissent le pic ; à la pression `critical` de `gpu.md`, les variantes gardées lâchent leurs tas (§3.9) | carte séparée de 48 Gio : rien ne change dans la règle ; la marge d'étendue peut être plus grande (réglage) | le budget se lit (`gpu.memory.budget_bytes`) ; un pic au-delà de `render_graph.memory.warn_permille` du budget est dit à la compilation |
| GPU à tuiles ou à mémoire immédiate | capacité `tile_based` lue : fusion, cibles sans mémoire | mémoire immédiate : pas de fusion, partage de tas seul | une capacité lue au démarrage, jamais un nom de machine (§3.18) |
| Files de la carte | une seule file : tout se replie sur `Main`, rien ne change pour l'appelant | file de calcul distincte et table mesurée gagnante : passes en asynchrone | `gpu.queue.compute` et la table de politique (§3.12) |
| Plusieurs GPU | un appareil, un graphe par sortie | un graphe par sortie **et par appareil** ; une sortie vit sur l'appareil de sa fenêtre ; aucune passe ne franchit deux appareils dans ce chantier (T-GPU-15, module éteint) : une contribution qui nomme une ressource d'un autre appareil est refusée par son nom (`render_graph.wrong_device`) | la mémoire commune et les tables sont par appareil |
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz : le coût par image du graphe immobile (≤ 0,2 µs par passe) reste sous 1 % de la période pour 200 passes | aucun travail par image ne dépend de la cadence |

Aucun trait d'une machine n'est supposé : tout se lit au démarrage ou à l'ouverture de l'appareil.

### 3.5 Le graphe de l'image d'une sortie

Une **sortie** est ce que `present` dessine dans une fenêtre (ou hors écran) ; elle a un étage de
`frame.md` et un graphe de l'ordonnanceur. Ce design **fabrique ce graphe** à partir de la forme
compilée et des **crochets** que `present` lui donne (`OutputHooks`). Ordre, de la racine à la fin,
chaque nœud après le précédent sauf le nœud d'enregistrement, qui est parallèle :

| Rang | Nœud | Sorte | Écrit par | Ce qu'il fait |
|:---:|------|-------|-----------|---------------|
| 1 | tête de `present` (`OutputHooks::head`) | exclusif | `present` | `ImageInput::apply_settings()` d'abord (`frame.md` amendement 7 point 4), ce que `present` fait aujourd'hui à sa racine |
| 2 | `PlanImageTask` | exclusif | ce design | entre par la porte de l'image ; `claim_image_cases(region)` puis `reserve_frame_pools` (refus : `EndRun`, l'image est perdue, comptée, `gpu.pool_exhausted` dit) ; lit l'état des importations d'allocation propre ; calcule les empreintes et les versions (§3.13) ; décide, passe par passe, **enregistrer**, **reprendre la bande gardée** ou **sauter** ; ouvre la **bande de tête** de l'image (`begin_copy`, aucun accès déclaré), y prend par `upload` la tranche des **blocs de l'image** et y écrit ceux qui sont dus (§3.16) ; cette bande part la première ; remplit le plan du nœud suivant |
| 3 | `RecordPassesTask` | parallèle (`FrameTask`) | ce design | un bloc par unité à enregistrer (§3.13) ; chaque bloc ouvre un `PassRecorder` avec l'en-tête compilé de sa passe, pose les coupures compilées de sa frontière, appelle `PassRecord::record`, ferme, garde si la passe se garde ; écrit sa bande dans sa case d'un `BlockOutput` réservé |
| 4 | `GatherTapesTask` | exclusif | ce design | prend la liste de la case des bandes par `ImageTapesSlot::take_for_new_image` (premier nœud de l'image qui la touche, `gpu.md` amendement 48 ligne 2 (a)) ; y range, **dans l'ordre de soumission compilé**, les bandes enregistrées et les bandes gardées (`take_kept`, `push_kept` par rang) ; pose les attentes entre files (`ImageTapes::wait`) ; remet la liste dans sa case |
| 5 | `LendTapesTask` | exclusif | `gpu.md` | prête la liste à l'appareil |
| 6 | `NativeEncodeTask` | parallèle | `gpu.md` | encode par blocs équilibrés |
| 7 | nœud du verrou (`OutputHooks::before_submit`) | exclusif | `present` | relit l'entrée, réécrit le bloc de la caméra par `rewrite_before_submit` (`gpu.md` §3.20, P166) à l'adresse que lui donne `ImageBlocks` (§3.16) ; **juste avant** la soumission |
| 8 | `SubmitTask` | exclusif | `gpu.md` | soumet |
| 9 | `TakeBackTapesTask` | exclusif | `gpu.md` | reprend la liste, la vide, rend les bandes gardées à leurs rangs |
| 10 | nœud de l'avis (`OutputHooks::after_submit`) | exclusif | `present` | `ImageSubmitted` poussé au fil de présentation ; **juste après** la soumission et la reprise |

Les quatre nœuds de la carte (5, 6, 8, 9) sont **ceux de `gpu.md`**, construits par la porte de
l'image (`ImageAccess`) que `present` obtient à son point de service ; ce design les place, il n'en
écrit aucun. L'ordre 5 → 6 → 8 → 9 est celui de `gpu.md` amendement 47 ligne 4 (b) ; le verrou entre
6 et 8 et l'avis après 9 sont ceux de `presentation.md` §3.11 et §13.6. **Une seule image à la fois
par appareil** : la règle est tenue en amont par le groupe d'images de l'étage (`frame.md`
amendement 39 point 7, `presentation.md` amendement 23 ligne 4) ; ce graphe n'y ajoute rien.

**Pourquoi un seul nœud d'enregistrement parallèle et non un nœud par passe.** Le graphe de
l'ordonnanceur se compile hors de l'image ; un nœud par passe ferait un graphe de centaines de nœuds,
dont la plupart n'ont rien à faire à une image donnée (bande gardée, passe sautée), et chaque nœud
coûte une prise de compteur et un plan. Un seul nœud parallèle dont **le plan est le nombre d'unités
à réenregistrer à cette image** donne exactement le travail utile, découpé par l'ordonnanceur en
plages volées (`ordonnanceur.md` §3.7 point 3), avec un plan nul quand rien n'est à enregistrer (le
nœud finit sur place, sans file ni réveil). Les unités sont rangées par coût décroissant mesuré à
leur dernier enregistrement (le nombre de mots de leur bande), si bien que les plus longues partent
d'abord et que les blocs s'équilibrent sans indice écrit par l'auteur (contre les « 32 unités de
charge » figées du moteur étudié, §12 de la spec).

**Une passe en faute.** Une bande refusée (`gpu.tape_full`) ou un enregistrement qui rend une faute
(`RecordFault`) : la passe est **sautée avec sa fermeture** (§3.13 : les passes qui lisent ses
transitoires, de proche en proche) et comptée (`render_graph.pass_skipped`, raison `tape_full` ou
`record_fault`) ; si la fermeture atteint l'image de sortie, l'image est perdue
(`ExclusiveOutcome::EndRun` au nœud 4, `present` garde l'image d'avant à l'écran) et comptée ;
jamais un plantage, jamais une image à moitié faite présentée.

### 3.6 Déclarer : une passe, ses usages, ses jetons (EX-1, EX-11, EX-14, Q-6, Q-7, Q-11, Q-12)

Une contribution (`PassSet`) est faite **hors de l'image** par son auteur, avec un constructeur :

- **Ressources du graphe** : `texture(desc, name)`, `buffer(desc, name)` rendent une poignée de
  graphe (`GraphTexture`, `GraphBuffer`) ; leur taille peut être **relative à l'étendue de la sortie**
  (`Extent::OutputScaled { permille }`) : c'est ce qui permet de changer d'étendue sans recompiler
  (§3.9).
- **Importations** : une ressource de la carte qui vit hors du graphe (l'image de sortie de `present`,
  un historique temporel, la scène de la carte, un tampon à plages, un ensemble de textures liées par
  indice) entre par `import_texture`, `import_buffer` ou `import_set`, avec **l'usage avec lequel elle
  entre et celui avec lequel elle sort** (`Use`) ; une importation qui change d'une image en vol à
  l'autre (les images de sortie de `present`, une par image en vol) est une **importation variable**
  (`ImageVarying`) : une poignée par case d'image en vol, choisie par `PlanImageTask`.
- **Exportations** : `export(resource, use)` marque une ressource du graphe qui sort vers un autre
  graphe ou vers `present` (l'image de la vue de l'éditeur) ; une ressource exportée devient
  **gardée** (§3.10).
- **Passes** : `pass(name)` ouvre une déclaration ; chaque usage est une méthode **typée** qui rend un
  **jeton** :

| Méthode | Usage | Jeton |
|---------|-------|-------|
| `sample(tex, range?)` | lecture filtrée par un shader | `TextureRead` |
| `storage_read(res)`, `storage_write(res)`, `storage_rw(res)` | lecture ou écriture non ordonnée | `TextureRead`, `TextureWrite`, `BufferRead`, `BufferWrite` |
| `color(tex, load, store)`, `depth(tex, load, store, writes)` | cible de rendu | `TargetSlot` |
| `local_read(tex)` | lecture **au même pixel** d'une cible d'une passe d'avant (ce qui rend la fusion possible, §3.11) | `LocalRead` |
| `indirect_args(buf)`, `copy_from(res)`, `copy_to(res)`, `vertex_or_index(buf)` | accès sans liaison | `BufferRead`, `CopySource`, `CopyDest` |
| `reads_set(set)` | lecture des textures d'un ensemble importé, nommées par indice depuis la scène de la carte | `SetRead` |
| `accel_read(accel)`, `accel_build(accel)` | structure d'accélération (T-GPU-17) | `AccelRead`, `AccelWrite` |

  La **nature** de la passe se déduit : rendu si elle a une cible, copie si elle n'a que des usages de
  copie, calcul sinon ; elle n'est jamais déclarée à part (contre CL-1). Les **drapeaux** que l'auteur
  peut poser sont des propriétés, pas des corrections du graphe : `optional` (la passe peut être
  sautée à une image, §3.13), `async_candidate` (§3.12), `splittable(items)` (§3.13), `keeps_output`
  (la sortie gardée, §3.13).

**Le jeton est la seule voie vers un indice.** À l'enregistrement, `PassContext::bind(jeton)` rend
le `BindIndex` (ou l'emplacement de cible, ou la plage de tampon) de la ressource **pour cette passe
et cette image** ; un jeton porte le rang de sa passe et ne résout que dans elle (une comparaison
d'entiers, en essai et en production). Il n'existe **aucune** autre fonction qui donne l'indice d'une
ressource du graphe : nommer une ressource non déclarée **ne s'écrit pas** en Rust sûr (EX-11,
RDG-F13). Ce qui échappe aux types — un indice lu par le shader dans un tampon de la carte — passe
par un **ensemble importé** déclaré en lecture (`reads_set`) ; et le contrôle des accès de `gpu.md`
§3.9, actif en production et après l'enregistrement parallèle, refuse toute commande qui nomme une
ressource non déclarée dans l'en-tête de sa bande (`undeclared_direct_access_is_skipped`). Le jeton
**est** la déclaration de liaison : liaison et information du graphe ne peuvent pas diverger (Q-11).

**Une déclaration non employée** (EX-14, RDG-F17). Quand `shaders-et-pipelines.md` donne la réflexion
du pipeline qu'une passe pose (les paramètres qu'il lit), la compilation compare : un jeton jamais
résolu par l'enregistrement de la passe sur `render_graph.unused.window_images` images, ou un usage
que la réflexion dit inutilisé, est **dit** (`render_graph.declared_unused`, la passe et la
ressource) et **retiré des vies et des dépendances** à la recompilation suivante, sauf si l'auteur l'a
marqué `keep_declared` (geste volontaire). D'ici la réflexion, seule la première voie (le jeton jamais
résolu) s'applique.

**Le code d'une passe** est un objet que l'auteur fournit avec la déclaration :

```rust
pub trait PassRecord: Send + Sync + 'static {
    /// The stamp of what the recording depends on besides the graph: equal stamps, same commands.
    fn stamp(&self, image: &ImageFacts) -> Stamp;
    /// Records the commands of one unit (one item range of a splittable pass, or the whole pass).
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
```

Fait hors de l'image (une boîte par passe, à la contribution), possédé par la forme compilée, il ne
capture rien d'emprunté : ce qu'il lit à l'image, il l'atteint par une poignée (une donnée publiée,
un tampon à plages, un `WorkerLocal`) qu'il tient depuis sa création, comme un nœud de l'ordonnanceur
(`ordonnanceur.md` §4, `FrameTask`). Aucune borne de taille n'est nécessaire, aucun pointeur ne peut
pendre (Q-12) : c'est le compilateur Rust qui le garantit, non une règle d'auteur.

**Les importations et les vies hors graphe** (Q-7). L'usage d'entrée d'une importation est l'usage
de son dernier utilisateur hors du graphe ; l'usage de sortie, celui de son prochain. Le graphe émet
les coupures entre eux et ses passes comme entre deux passes. **Le mode d'accès externe n'existe
pas** : un travail qui touche une ressource hors du graphe est une soumission de fond de `gpu.md`
(`submit_background`), avec son en-tête d'accès, vérifiée par le même contrôle.

### 3.7 Compiler hors de l'image, garder, remplacer en place (EX-2, Q-1, RDG-F1)

**Quand.** Le module tient, par sortie, l'**ensemble des contributions** et sa **clé de forme** :
l'empreinte (`t3dd_collections`, hachage de contenu) des déclarations, des capacités lues de
l'appareil, des réglages qui changent la forme (ordre, fusion, asynchrone, partage de mémoire,
débogage) et de la **capacité d'étendue** (§3.9). À son point de service, si une contribution est
arrivée ou si un réglage de forme a changé, il calcule la clé :

- clé égale à la forme en place : rien ;
- clé égale à une **variante gardée** (§3.9) : la variante est reprise sans compiler ;
- sinon : **une tâche de compilation** part en bande `Deferred` (`Scheduler::spawn_boxed`, hors
  image : `ordonnanceur.md` §3.5) ; elle alloue librement, elle ne touche ni le monde ni la carte ;
  sa sortie est une **forme compilée** (`CompiledRenderGraph`) et le `GraphSpec` de l'ordonnanceur,
  compilé par le compilateur que le tableau des sorties prête (`OutputBoard::graph_compiler`).

**Pendant ce temps**, l'image continue avec la forme en place : une compilation n'arrête jamais
l'image (D15). Au point de service où la tâche a fini, le module :

1. crée les objets de la carte que la forme demande (tas des transitoires s'ils doivent grandir,
   ressources placées, gardées par empreinte de description et de décalage par `gpu.md` §3.8 : une
   forme qui recompile la même chose ne recrée rien) ;
2. lie le graphe (`CompiledGraph::bind`), hors pas ;
3. le donne à `present`, qui le **remplace en place** dans son étage par une troisième sorte de
   demande au tableau des sorties (`OutputBoard::replace_graph`, demande F1 à `frame.md`, §13.6) :
   le conducteur échange le graphe au retour du lot de service, quand l'image de l'étage est rentrée,
   comme il fait ses ajouts (un échange de pointeur, `install_graph`) ;
4. garde l'ancienne forme comme variante (§3.9), sans ses tas si la mémoire est sous pression.

Une compilation qui échoue (cycle, lecture avant production, importation incompatible, mémoire
au-delà du budget de l'appareil) laisse la forme en place, émet `render_graph.compile_failed` avec la
passe et la ressource en cause, et le statut le garde ; elle ne plante jamais et ne recommence pas à
chaque point de service (D16) : seule une contribution nouvelle ou un réglage changé la relance.

**Le coût d'une compilation** est un coût de chargement, hors de l'image, borné par la taille du
graphe ; son seuil proposé sur la machine de mesure est **1 ms pour 300 passes et 1 000 ressources**
(à mesurer, `bench/graphe-rendu`). Un graphe de rendu ordinaire change de forme quelques fois par
session (un niveau de rendu changé, une vue ouverte, une fenêtre qui grandit au-delà de sa marge).

### 3.8 Les étapes de la compilation

Chaque étape est une fonction pure de ce qu'elle reçoit, essayée seule.

1. **Rassembler.** Les contributions de la sortie, dans l'ordre de leur rang de contribution (fixé
   par le contributeur : `present` en dernier pour sa composition, le renderer avant), puis l'ordre de
   déclaration dans chacune. Les noms sont obligatoires et uniques dans la sortie
   (`render_graph.name_taken`).
2. **Dépendances.** Pour chaque ressource, la suite de ses usages dans l'ordre de déclaration donne
   les arêtes : lecture après écriture, écriture après lecture, écriture après écriture. Les usages
   se comparent par **plages de sous-ressources** (niveaux de détail, tranches, plans) tenues comme
   des intervalles, jamais comme des tableaux de la taille de la texture (contre RDG-F16) : une passe
   qui touche un niveau d'une texture de douze niveaux coûte un intervalle. Deux écritures non
   ordonnées marquées `concurrent` par l'auteur (deux passes qui écrivent des cases disjointes)
   n'ont pas d'arête entre elles et pas de coupure (CL-6), seulement s'il l'a dit.
3. **Élimination.** Les racines sont les passes qui écrivent une importation ou une exportation. Une
   passe dont aucun résultat n'atteint une racine est retirée ; **elle est dite**
   (`render_graph.pass_culled`, avec la ressource jamais lue), contre le retrait muet du moteur étudié
   (CL-16) ; une ressource lue sans avoir été produite **refuse la compilation**
   (`render_graph.read_before_write`) au lieu d'un avertissement.
4. **Groupes de saut.** Pour chaque passe `optional`, la fermeture des passes qui lisent ses
   transitoires (de proche en proche) : sauter la passe saute son groupe (§3.13). Une passe
   facultative dont le groupe atteint une racine sans repli déclaré est refusée
   (`render_graph.optional_reaches_output`) : l'auteur déclare son repli (une passe qui efface, ou
   une sortie gardée).
5. **Files** (§3.12). Chaque passe `async_candidate` reçoit sa file par la table de politique ;
   sinon `Main`. Les copies déclarées en lot de transfert peuvent aller sur `Copy` par la même table.
6. **Ordre** (Q-8, Q-13). Un **ordonnancement par liste** : à chaque pas, parmi les passes prêtes
   (toutes leurs dépendances placées), on choisit par la règle du réglage `render_graph.order` :
   - `memory` (défaut) : la passe qui **baisse le plus la mémoire vivante** (libère le plus, alloue
     le moins), puis celle qui **prolonge la chaîne fusionnable ouverte** quand la fusion est active,
     puis celle qui demande **le moins de coupures** à sa frontière, puis l'ordre de déclaration ;
     les passes de la file de calcul asynchrone sont avancées au plus tôt, leurs consommatrices
     reculées au plus tard (le recouvrement, §3.12) ;
   - `declared` : l'ordre de déclaration, respecté tel quel (le comportement du moteur étudié, gardé
     comme repli et pour le débogage).
   L'ordonnancement est **déterministe** : la même entrée donne toujours le même ordre. Il est sûr :
   les dépendances sont complètes, puisque tout accès est déclaré (§3.6) et que tout accès non
   déclaré est refusé à la soumission par `gpu.md`. Coût : O(P log P + A) pour P passes et A usages,
   à la compilation seulement.
7. **Chaînes fusionnées** (§3.11), sur l'ordre trouvé.
8. **Vies.** Pour chaque transitoire : première et dernière passe dans l'ordre, par file ; pour une
   ressource qui touche la file asynchrone, la vie s'étend **jusqu'au point de synchronisation de la
   file principale qui suit son dernier usage** (§3.12), et non sur toute la région entre la
   bifurcation et la jonction (INV-8 du moteur étudié, plus large).
9. **Placement** (§3.10).
10. **Coupures** (§3.11), par frontière de passe, pour la seule API de l'appareil.
11. **Plan d'enregistrement** : les unités (une passe, ou les tranches d'une passe `splittable`), leur
    rang dans l'ordre de soumission, leur rang de bande gardée, l'en-tête de chaque bande (passe,
    ressources déclarées et accès, étiquette de temps), et les tables réservées de l'image (§6).
12. **Graphe de l'ordonnanceur** : les nœuds du §3.5, compilés par `GraphCompiler`.

### 3.9 Étendue, marge, variantes (EX-2, et la marge de reprojection)

**L'étendue d'une sortie** se lit à chaque image (la taille de la fenêtre, du trou de la vue, ou la
fraction de résolution d'un contrôleur de charge). La forme compilée ne dépend que de sa
**capacité** : la plus grande étendue qu'elle accepte. Une ressource `OutputScaled` est créée à sa
taille à la capacité ; à l'image, ses passes reçoivent l'étendue réelle (zone de rendu et ciseau
posés par `PassContext`, les lancements de calcul comptés sur l'étendue réelle). Ainsi :

- **une étendue qui baisse ou remonte sous la capacité ne recompile rien** : un panneau de l'éditeur
  qu'on glisse, un contrôleur de résolution qui avance par seizièmes (la notion de Trillion3D, §8) ;
- **une étendue qui dépasse la capacité** lance une compilation, avec une capacité neuve égale à
  l'étendue agrandie de `render_graph.extent.headroom_permille` ; d'ici là, l'image rend à la capacité
  en place et `present` étire la composition (une image ou deux au plus, comptées) ;
- **une capacité trop grande** pour l'étendue lue depuis `render_graph.extent.shrink_after_ms`
  recompile plus petit, pour rendre la mémoire.

**La marge de bord de la reprojection.** Quand `present.reprojection.mode` n'est pas `off`, l'étendue
rendue d'une sortie est l'étendue de la surface **agrandie de `present.reprojection.guard_band_permille`
de la largeur (et de la hauteur) de chaque côté** ; `present` la donne dans la description de sa
sortie (`OutputDesc::guard_band_permille`), ce design l'applique au calcul de l'étendue, et la passe
finale composée de `present` en recadre et tourne l'image. Allumer ou éteindre la reprojection change
l'étendue, donc au plus la capacité.

**Les variantes gardées.** Les formes compilées précédentes d'une sortie (au plus
`render_graph.cache.variants`) sont gardées par leur clé de forme, sans leurs objets de la carte si la
mémoire est sous pression : revenir à un niveau de rendu, rouvrir une vue, rallumer une passe de
débogage reprend la variante sans compiler.

### 3.10 La mémoire des transitoires : placement compilé, partagé par appareil (EX-4, Q-4, Q-10, RDG-F3, RDG-F4, RDG-F5)

**Le placement** se fait à la compilation, par classe de tas que l'appareil exige (Direct3D 12 au
palier 1 : tampons, cibles, autres textures ; palier 2, Vulkan et Metal : une classe ; `gpu.md` §3.8).
Chaque transitoire a une taille et un alignement (lus par `gpu.md` : l'empreinte de sa description),
et un intervalle de vie (§3.8 étape 8). L'algorithme est le **placement « du plus gros au plus
petit »** sur les intervalles (Pisarchyk et Lee, *Efficient Memory Management for Deep Neural Net
Inference*, 2020 : il atteint dans la plupart des cas la borne basse, la largeur maximale) : les
ressources sont prises de la plus grosse à la plus petite ; chacune prend le plus petit décalage
aligné où aucune ressource déjà placée **dont la vie recoupe la sienne** n'occupe la plage. La taille
du tas est le plus haut décalage atteint ; la borne basse (la somme des tailles vivantes à la pire
passe) est publiée à côté, pour juger le placement. Coût : O(R²) au pire pour R transitoires, à la
compilation seulement (R est de quelques centaines).

**Les coupures d'alias.** Quand une ressource prend une plage qu'une autre a occupée, sa première
passe porte une coupure `Alias { before, after }` (§3.11) : barrière d'alias sous Direct3D 12,
barrière à disposition indéfinie sous Vulkan, barrière de file sous Metal 4 (ressources non suivies),
fence sous Metal 3 (`gpu.md` §3.9). Sous Metal, ce sont des **tas de placement**, que l'application
gère elle-même : Apple réserve la fonction qui rend une ressource « recouvrable » aux tas à allocation
automatique et renvoie aux tas de placement pour qui gère sa mémoire (*makeAliasable()*, documentation
Apple, lue le 2026-12-11) ; la sûreté vient donc entièrement de nos coupures, que le contrôle des alias
de `gpu.md` vérifie en essai (`gpu.validate.aliases`, `alias_without_cut_is_refused_when_checked`).

**La mémoire commune à un appareil.** Le graphe d'une sortie **commence et finit sur la file
principale** (toute bifurcation part d'un point de la file principale de la même image et toute
jonction y revient avant la fin, §3.12). La file principale exécutant les soumissions dans l'ordre,
deux images d'un même appareil — deux images en vol d'une sortie, ou les images de deux sorties —
n'emploient jamais en même temps la mémoire de leurs transitoires, quand la première passe de chaque
occupant porte sa coupure d'alias depuis « tout ce qui précède ». Ce design tient donc **un seul
réservoir de transitoires par appareil** (`TransientArena`), dimensionné au plus grand pic des formes
compilées en place sur cet appareil, et non un par sortie ni un par image en vol. Avec l'éditeur ouvert
sur cinq fenêtres, la mémoire des transitoires est celle de la plus gourmande, non la somme
(§13.4 question 2). Coût : la coupure d'entrée de chaque occupant porte les étages les plus larges en
« avant » (au plus une par ressource, à la première passe qui l'emploie), comptée dans
`bench/graphe-rendu`.

**Ce qui n'est pas transitoire** : les importations, les ressources exportées, et celles qu'une passe
`keeps_output` écrit (elles doivent survivre à l'image) ; elles sont **gardées**, chacune à sa place
dans le tas des ressources gardées de la sortie, jamais partagées.

**Ni pool à verrou, ni recherche linéaire** (RDG-F3, RDG-F4) : il n'y a pas de pool de cibles. Un
objet de la carte placé est retrouvé par l'empreinte de sa description et de son décalage, dans une
table de hachage du module, hors de l'image ; à l'image, la forme ne fait que lire des poignées.

### 3.11 Coupures, chaînes fusionnées, GPU à tuiles (EX-12, Q-5, RDG-F6, RDG-F14, T-GPU-8, T-GPU-9)

**Où sont les coupures.** À la frontière de la passe qui lit ou écrit, du côté de celle qui attend
(`gpu.md` §3.9 et §13.6) : c'est aussi la place qui laisse le plus de travail se recouvrir entre les
deux passes. Pour chaque frontière, la compilation fusionne en **une** coupure `Stages` l'union des
étages et des accès que la passe doit attendre (une seule écriture par lot de coupures, `gpu.md`), et
ajoute :

- `Layout` pour chaque plage de texture qui change de disposition, **seulement** sous Direct3D 12 et
  Vulkan : sous Metal, la compilation n'en produit aucune (EX-12, RDG-F14 : on ne paie pas un état que
  l'API ignore) ;
- `Alias` à la première passe d'un occupant de plage (§3.10) ;
- `Handoff` et une attente de file quand la ressource change de file (§3.12) ;
- `Discard` à la dernière passe d'un transitoire, là où l'API en tire quelque chose (cible sans
  mémoire, rejet du contenu sous Direct3D 12, disposition indéfinie sous Vulkan) ; ailleurs rien.

Tout cela est calculé **une fois**, à la compilation, pour l'API de l'appareil ; à l'image,
l'enregistreur pose la liste compilée de sa frontière (`PassRecorder::cuts`), une écriture. Aucun suivi
d'état par ressource n'existe sur le chemin de l'image (T-GPU-9, R2) : c'est l'étude *Blade*
(juillet 2026) qui montre que le placement des barrières compte plus que la finesse du suivi.

**Les barrières fractionnées** (début et fin séparés) ne sont pas employées : le contrat de `gpu.md`
n'en a pas, Metal ne les connaît pas, et la place des coupures du côté de la passe qui attend laisse
déjà travailler tout ce qui est entre les deux passes. Elles reviennent par amendement de `gpu.md` si
`bench/graphe-rendu` montre, sous Direct3D 12 ou Vulkan, un gain au-delà du bruit (§11).

**Les chaînes fusionnées** (T-GPU-8, MUST quand `tile_based` est lu ; `render_graph.fusion.mode`).
Sur l'ordre trouvé, des passes de rendu **voisines** forment une chaîne quand :

- elles ont les mêmes cibles (couleurs, profondeur), la même étendue, le même nombre d'échantillons et
  de vues ;
- toute lecture d'une cible d'une passe d'avant de la chaîne est une `local_read` (au même pixel) ;
- aucune n'écrit hors de ses cibles une ressource qu'une autre de la chaîne lit (une écriture non
  ordonnée lue plus loin coupe la chaîne, comme dans le moteur étudié) ;
- aucune attente ni transfert de file n'est nécessaire entre elles (§3.12) ;
- la capacité de l'appareil porte ce que la chaîne mêle (une passe à rayons et une passe à mesh ne
  partagent pas une passe de rendu sous Metal, `gpu.md` §3.18).

Une chaîne devient **une passe de rendu à phases** (`RenderPassDesc` à phases, `next_phase`, `gpu.md`
§3.16) : la première passe ouvre la passe de rendu et porte les coupures d'entrée de toute la chaîne,
chaque passe suivante commence par `next_phase`, la dernière ferme et porte les coupures de sortie.
Une cible qui ne vit que dans la chaîne (aucune lecture ni exportation après elle) devient une **cible
transitoire** (`TextureUsage::TRANSIENT` : sans mémoire sous Metal, allouée paresseusement sous
Vulkan, rejetée en fin de passe sous Direct3D 12) et **sort du placement** : elle ne coûte aucun
octet. C'est là que se gagne la bande passante sur Apple (lecture et écriture de la tuile vers la
mémoire évitées, documentation Apple, *Tailor your apps for Apple GPUs and tile-based deferred
rendering*) et sous Vulkan par la lecture locale du rendu dynamique (promue au cœur de Vulkan 1.4,
proposition `VK_KHR_dynamic_rendering_local_read`, Khronos).

**Fusion et asynchrone ne s'excluent pas** (Q-5, CL-4, RDG-F6). Le moteur étudié éteint l'asynchrone
dès que la fusion est active parce que ses barrières seraient déplacées au bord du bloc fusionné. Ici,
une attente ou un transfert vers une autre file **coupe la chaîne à cet endroit seulement** ; la
compilation, quand l'ordre `memory` est actif, regroupe d'abord les passes fusionnables avant les
points de synchronisation ; et si une passe asynchrone casse une chaîne qui gagnerait davantage
fusionnée, la table de politique (§3.12), mesurée, tranche paire par paire. Sous Metal, l'asynchrone
est replié par défaut (`gpu.md` §3.9, B-GPU-3) : la question ne se pose pas tant que B-GPU-3 n'a pas
montré de gain.

**Bande gardée d'une chaîne.** Une chaîne est une seule passe de rendu ; ses unités restent des
bandes séparées (une par passe), que l'encodage de `gpu.md` recoud par la suspension et la reprise de
la passe (`gpu.md` §3.10, « une passe de rendu découpée sur plusieurs bandes ») ; une passe inchangée
de la chaîne garde sa bande.

### 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, RDG-F12)

**Jamais présumé** (T-GPU-3, R3, B-GPU-3). Une passe marquée `async_candidate` part sur la file
`Compute` seulement si la **table de politique** (`AsyncPolicy`) le dit pour cette passe et l'appareil
lu ; la table est remplie **par mesure** : la commande `render_graph.async.measure` joue une paire de
passes ensemble et séparément sur l'appareil, en tâche de fond, et y écrit le gain ou la perte (au-delà
du bruit, DEC-103) ; une paire qui perd revient sur la file principale. `gpu.queue.compute` (`gpu.md`)
reste le maître : repliée, la file de calcul est la file principale, et le graphe compile **le même
ordre et les mêmes coupures** sans une ligne d'appelant changée (EX-13).

**Bifurcation et jonction.** Une passe asynchrone attend, sur la file de calcul, le point de la file
principale qui suit le dernier producteur de ce qu'elle lit (`ImageTapes::wait`) ; la première passe
principale qui lit ce qu'elle produit attend le point de la file de calcul qui suit ce dernier
producteur. Les ressources qui changent de file portent un `Handoff` (transfert de propriété de famille
sous Vulkan en mode exclusif, disposition commune sous Direct3D 12, rien de plus sous Metal que
l'attente, `gpu.md` §3.9). **Le graphe finit joint** : la dernière passe de l'image est sur la file
principale et attend toute file qui a travaillé (§3.10).

**Vies.** Une ressource qui touche la file asynchrone vit, pour le placement, jusqu'au point de
synchronisation de la file principale qui suit son dernier usage (§3.8 étape 8) ; c'est plus serré
que l'extension à toute la région entre bifurcation et jonction, et toujours sûr : au-delà de ce point,
plus rien sur aucune file ne peut toucher sa plage sans l'avoir attendu.

**Le réordonnancement** (Q-8) fait le recouvrement : l'ordre `memory` avance au plus tôt une passe
asynchrone et recule ses consommatrices au plus tard ; l'auteur n'a pas à déplacer ses déclarations ni
à poser une dépendance artificielle (contre RDG-F12).

### 3.13 Ce qu'une image fait vraiment : empreintes, versions, bandes gardées, sorties gardées (EX-2, EX-15, Q-2, RDG-F15, D16)

`PlanImageTask` parcourt les passes dans l'ordre compilé (une boucle sur des tables plates, aucune
allocation) :

1. **L'empreinte** de chaque passe : `PassRecord::stamp(&ImageFacts)`, un `u64` que la passe calcule
   de ce dont son enregistrement dépend hors du graphe (par exemple le compteur de changement d'un
   magasin de l'ECS, le numéro d'un réglage). **Une passe sans empreinte déclarée rend
   `Stamp::ALWAYS`** : elle s'enregistre à chaque image (le défaut sûr) et le statut la compte
   (`passes_without_stamp`), pour que l'auteur l'en dote (§13.4 question 3).
2. **La version** de chaque ressource : pour une importation, la version que son possesseur publie
   (un `u64` lu ; une importation sans version vaut « change à chaque image ») ; pour une ressource du
   graphe, le mélange (un hachage de 64 bits) de l'empreinte de sa passe productrice et des versions
   des ressources que cette passe lit. L'ordre compilé garantit que chaque version est calculée avant
   d'être lue. Coût : une passe sur P passes et A usages, quelques nanosecondes par usage.
3. **La décision**, passe par passe :
   - **sauter** : une passe `keeps_output` dont l'empreinte et les versions lues n'ont pas changé
     depuis sa dernière exécution, et dont la sortie gardée est toujours valide ; ou une passe
     `optional` que son auteur éteint pour cette image (`ImageFacts`), avec son groupe ; ou une passe
     qui nomme une importation d'allocation propre encore `AwaitingResidency` (`gpu.md` §3.8), avec
     son groupe, comptée (`not_resident_yet`) ;
   - **reprendre la bande gardée** : empreinte inchangée et bande gardée présente (pour une passe qui
     nomme une importation variable, la bande gardée **de cette case d'image en vol** : une bande par
     case, §6) ;
   - **enregistrer** : tout le reste ; l'unité entre au plan de `RecordPassesTask`.
4. **Rien n'est dû** : si aucune passe n'est à soumettre (tout est sauté), l'image n'a rien à
   encoder ; le graphe soumet alors la seule composition de `present` (qui relit les sorties gardées).
   Et quand rien du tout ne change, **aucune image n'est demandée** : c'est la règle de `frame.md`
   (redessin à la demande), que le graphe ne contredit jamais (il ne demande une image que quand une
   contribution change).

**La bande gardée** est celle de `gpu.md` §3.10 (`CommandTape::keep`, rendue par `TakeBackTapesTask`
à son rang de l'`ImageTapesSlot`, reprise par `take_kept`). Une bande qui nomme l'anneau d'envoi ne se
garde pas (`gpu.kept_tape_names_upload_ring`) : c'est pourquoi les blocs de l'image passent par une
racine d'image (§3.16, demande G1). Sous Metal, la forme native d'une bande gardée est un tampon de
commandes indirectes réexécuté, sous Vulkan et Direct3D 12 un tampon de commandes resoumis (`gpu.md`).

**Une passe longue** (`splittable(items)`) est coupée en unités de `items` contiguës, pour que
l'enregistrement se partage entre workers et que l'encodage reçoive des bandes de taille comparable :
le nombre d'unités d'une passe suit la cible d'un bloc (le nombre de mots de l'image divisé par les
participants, la règle de `gpu.md` §3.10), mesurée au dernier enregistrement de la passe ; aucun
nombre n'est écrit par l'auteur. Une unité inchangée garde sa bande comme une passe.

**Ce que coûte une image immobile mais demandée** (un panneau de l'éditeur a changé, la vue non) :
`PlanImageTask` (P empreintes, A versions), aucun enregistrement, le rassemblement des bandes gardées,
l'encodage des seules bandes non gardées (aucune), la soumission ; et côté carte, **aucune passe de la
vue** : elle est sautée, son image gardée est relue par la composition.

### 3.14 Validation (EX-6, EX-10, EX-11, RDG-F7, RDG-F8, RDG-F13, RDG-F18)

**À la compilation, toujours** (elle ne coûte rien à l'image) : cycle ; lecture avant production
(refus) ; sortie jamais lue (dite, passe retirée) ; importation dont l'usage d'entrée contredit la
première passe (refus, `render_graph.import_mismatch`) ; exportation jamais écrite (refus) ; jeton
d'une autre passe (refus) ; passe facultative sans repli (refus) ; ressource trop grande pour le budget
lu (refus, `render_graph.memory_over_budget`) ; et, en essai, **le rejeu de la forme compilée contre
le modèle le plus strict** (Direct3D 12 et Vulkan) même sur Metal, pour qu'un graphe juste sur Metal
ne soit jamais faux ailleurs (le piège relevé par `etude-gpu-shaders.md` §2.2).

**À la soumission** : le contrôle des accès déclarés de `gpu.md` §3.9, en production, après
l'enregistrement parallèle (`verifier_runs_with_parallel_recording`). **À l'enregistrement** : les
types (§3.6). Il n'existe **aucune passe sans paramètres** (RDG-F8) ni accès externe (RDG-F18) : il
n'y a donc pas de faille à combler.

**Les portes de débogage** sont des réglages, pris à la recompilation qu'ils lancent aussitôt
(EX-10), et **aucune n'ajoute un second chemin d'exécution** (contre le mode immédiat, §12 de la
spec) : `render_graph.debug.serial` (une passe par bande, une coupure « tout avant tout » à chaque
frontière, ni alias, ni fusion, ni asynchrone : c'est la même exécution, compilée sans optimisation, et
les marqueurs de passe de `gpu.md` §3.21 localisent une panne de la carte) ; `render_graph.debug.no_alias`
(un filtre de noms) ; `render_graph.debug.extend` (vies étendues à toute l'image, filtre) ;
`render_graph.debug.fill` (les transitoires remplis d'une valeur reconnaissable à leur première passe).
Une panne de la carte se retrouve par le rapport de plantage de `gpu.md` (dernière passe par file).

### 3.15 Mesures, événements, statistiques (EX-8, Q-9)

- **Par passe** : une portée de temps de la carte et un marqueur (`gpu.md` §3.21, `begin_timing`,
  `PassMarkers`), posés par l'enregistreur autour de chaque unité, dans la bande (donc gardés avec
  elle) ; lus au point de service par le module, dans un anneau réservé de
  `render_graph.stats.history_images` images ; c'est l'horodatage par effet que demande T-EFX-24.
- **Par image** : les compteurs (passes enregistrées, gardées, sautées par raison, unités, mots
  enregistrés, temps processeur des trois nœuds du graphe) écrits dans une table réservée par
  `PlanImageTask` et `GatherTapesTask`, sans allocation, lus par commande.
- **Par compilation** : la durée, les passes, les ressources, le pic et sa borne basse, les chaînes,
  les coupures par sorte, les éliminations, les déclarations non employées.
- **Événements** (`render_graph.compiled`, `render_graph.compile_failed`, `render_graph.pass_skipped`,
  `render_graph.variant_reused`, `render_graph.declared_unused`) : émis seulement quand un abonné
  existe (un atomique lu) ; `pass_skipped` est regroupé par point de service (un événement qui compte,
  jamais un par image).
- **Zones du profileur** (`t3dd_profiling`) : une zone par nœud du graphe de l'image, et les zones de
  la carte par passe (P2 branche les zones GPU de Tracy, brief de P2).

### 3.16 Les blocs de l'image : la caméra par son adresse (`presentation.md` §13.6)

Un contributeur déclare, à sa contribution, des **blocs de l'image** (`image_block(name, bytes)`) :
de petites données que la carte lit et qui changent à chaque image (la caméra d'une vue, l'heure).
La compilation leur donne un décalage dans **une seule tranche** de l'anneau d'envoi, prise par
`PlanImageTask` en tête de chaque image dans la bande de tête de l'image (`PassRecorder::upload`, une
prise, `gpu.md` §3.8) ; chaque
bloc a donc, à chaque image, **une adresse dans l'anneau** (`ImageBlockAddress` : région, décalage).
`PlanImageTask` écrit les blocs dont l'auteur a donné la valeur pour cette image (la caméra publiée).

- **Les passes nomment le bloc par son adresse**, résolue à l'enregistrement par
  `PassContext::image_block(id)` et poussée au shader ; **aucune passe ne copie la caméra** dans ses
  propres données.
- **Le nœud du verrou** de `present` (rang 7 du §3.5) reçoit, par `ImageBlocks::address(id)`, l'adresse
  du bloc de la caméra de l'image en cours, et le réécrit par `rewrite_before_submit` après l'encodage
  et avant la soumission (`gpu.md` §3.20, P166) : toutes les passes qui le lisent voient la caméra
  verrouillée, sans rien réenregistrer.
- **Une bande qui pousse cette adresse nomme l'anneau** et ne se garde pas (`gpu.md` §3.10). C'est
  pourquoi ce design demande à `gpu.md` une **racine d'image** (demande G1, §13.6) : une adresse que la
  frontière pose elle-même au début de chaque liste ou encodeur (comme elle pose déjà les liaisons de
  la table, P138), et que le shader lit au lieu d'un octet poussé ; la bande ne porte alors que le
  décalage du bloc **dans** la tranche, identique d'une image à l'autre, et se garde. Une caméra qui
  bouge sur une scène immobile ne réenregistre plus rien : seul le bloc s'écrit. D'ici G1, les passes
  qui lisent un bloc de l'image s'enregistrent à chaque image (correct, compté, mesuré par
  `bench/graphe-rendu` scénario « caméra seule »).

### 3.17 La sortie de `present` et la vue 3D de l'éditeur

**La sortie de `present`.** `present` reste le possesseur de l'étage et de son bail (`frame.md`
amendement 39). Au lot `graphe-sortie` (§14), au lieu de construire lui-même sa chaîne (`build_graph`,
`image_nodes` de `crates/t3dd_present/src/stage.rs`), il :

1. ouvre une sortie du graphe (`RenderGraphs::open_output(OutputDesc)`) avec sa porte de l'image et
   sa case des bandes, l'appareil, l'étendue, la marge de reprojection, le nombre d'images en vol ;
2. y contribue sa part : l'importation variable de ses images de sortie, et sa passe (la copie de la
   mire aujourd'hui, demain la composition qui lit les sorties des vues) ;
3. donne ses crochets (`OutputHooks` : sa tête, son nœud du verrou, son nœud de l'avis) ;
4. reçoit la forme liée à son point de service et la dépose (`add_stage`), ou la remplace
   (`replace_graph`, demande F1).

La reprise d'une faute de la liste des bandes reste celle de `gpu.md` amendement 48 et de
`presentation.md` amendement 23 ligne 5 : le premier nœud de l'image qui touche la case est ici
`GatherTapesTask`, qui la prend par `take_for_new_image`.

**La vue 3D de l'éditeur** (`editeur.md` §3.10, pas 10). Le renderer contribue, à la sortie de la
fenêtre de l'éditeur, les passes d'une vue dont la cible est une texture du graphe **exportée** à la
taille du trou (`Extent::Explicit`, sous la capacité de la sortie : un trou qui change de taille ne
recompile rien, §3.9) et marquée `keeps_output` ; la composition de `present` la lit par son jeton
(`sample`) et la pose dans le trou, **sur la carte, sans copie** (DEC-039, T-GPU-4) ; les rectangles
de l'interface sont l'autre entrée de la composition (`editeur.md` §3.10 point 2). Quand seule
l'interface change, les passes de la vue sont **sautées** (§3.13) : aucun travail de la carte pour la
vue. Le contributeur de la vue et sa forme sont à `renderer.md` ; ce design donne tout ce qu'elle
demande dès `graphe-L1`.

### 3.18 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU, chemin 2 de l'export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| partage de mémoire des transitoires (tas de placement) | ressources placées, barrière d'alias ; palier 1 : trois classes de tas | liaison de mémoire à un décalage, barrière à disposition indéfinie | tas de placement, ressources non suivies, barrière de file (Metal 4) ou fence (Metal 3) | réalisation de console (`gpu.md` §3.23) | aucun tas : réemploi d'objets entiers de même description | une ressource placée par transitoire, sans recouvrement (`render_graph.alias.mode = off`) | Metal : mesuré ici (B-GPU-5) ; autres : conçus sans être mesurés |
| fusion à phases, cibles sans mémoire | passes de rendu séparées (pas de relecture locale), contenu rejeté ; GPU à tuiles sous Windows ARM lu par l'architecture | lecture locale du rendu dynamique (Vulkan 1.4), mémoire allouée paresseusement | mélange programmable, shaders de tuile, blocs d'image, cibles sans mémoire | réalisation de console | aucune : passes séparées | passes séparées, cibles en mémoire | Metal : mesuré ici (B-GPU-4) ; Vulkan à tuiles : conçu sans être mesuré ; D3D12 : sans gain attendu, passes séparées |
| calcul asynchrone | file de calcul distincte, fences | famille de calcul distincte, sémaphores à compteur | seconde file, repliée par défaut (B-GPU-3) | réalisation de console | une seule file : repliée | file principale | Metal : à mesurer (B-GPU-3) ; autres : conçus sans être mesurés |
| coupures de disposition | barrières de texture renforcées | barrières d'image `synchronization2` | aucune (non produites) | réalisation de console | aucune | — | conçu ; Metal : mesuré ici (aucune coupure produite) |
| bande gardée réexécutée | liste fermée réexécutée | tampon de commandes resoumis | tampon de commandes indirectes | réalisation de console | réencodée à chaque image | réencodage à chaque image | Metal : mesuré ici (`bench/scene-immobile-gpu`) ; autres : conçus |
| racine d'image (demande G1) | constante de racine | adresse poussée par la frontière | adresse posée dans la table d'arguments de l'encodeur | réalisation de console | tampon uniforme par image | adresse poussée dans la bande, bande non gardée | à écrire dans `gpu.md` (G1) ; conçu sans être mesuré |
| horodatage par passe | requêtes d'horodatage | requêtes d'horodatage | compteurs d'échantillons aux bornes d'encodeur (`gpu.md` §3.21) | réalisation de console | requêtes d'horodatage si offertes | temps de l'image seul | Metal : mesuré ici ; autres : conçus |

Une fonction que l'appareil ne porte pas est **bloquée et dite** (`render_graph.status`, la capacité
et la raison, lues de `gpu.md` `PathState`), jamais absente.

## 4. API publique

Esquisses de signatures, en anglais comme le code. Aucun générique public entre crates : la
contribution est faite de types concrets et d'un trait objet (`PassRecord`) appelé une fois par
unité à enregistrer.

```rust
// t3dd_render_graph — outputs (module state; off the image)
pub struct RenderGraphs { /* per device: TransientArena; per output: contributions, shape key, in-place form, kept variants */ }
pub struct RenderOutputId(u32);                                   // with a generation; stale ids refused (render_graph.unknown_output)
pub struct OutputDesc {
    pub name: NameKey,
    pub access: ImageAccess,                                       // gpu.md amendment 47: the gate of the image; never an Arc<GpuDevice>
    pub tapes: ImageTapesSlot,                                     // gpu.md amendment 47 line 4
    pub images_in_flight: u32,
    pub extent: Extent2d,                                          // read each image through OutputExtent
    pub guard_band_permille: u32,                                  // present.reprojection.guard_band_permille when on, else 0
}
pub struct OutputHooks { pub head: Vec<NodeSpec>, pub before_submit: Option<NodeSpec>, pub after_submit: Vec<NodeSpec> }
impl RenderGraphs {
    pub fn open_output(&mut self, desc: OutputDesc, hooks: OutputHooks) -> Result<RenderOutputId, RenderGraphError>;
    pub fn close_output(&mut self, output: RenderOutputId) -> Result<(), RenderGraphError>;
    pub fn take_ready_graph(&mut self, output: RenderOutputId) -> Option<BoundGraph>;   // present deposits or replaces it
    pub fn extent_handle(&self, output: RenderOutputId) -> Result<OutputExtent, RenderGraphError>;
}
pub struct OutputExtent { /* one atomic word: width and height, written by its owner any time, read by PlanImageTask */ }
pub struct ContributionSink { /* clone of the module's bounded queue: Send + Sync; deposits never wait */ }
impl ContributionSink {
    pub fn deposit(&self, output: RenderOutputId, set: PassSet) -> Result<(), PassSet>;  // full: the set comes back (render_graph.contribution_queue_full)
    pub fn withdraw(&self, output: RenderOutputId, contribution: ContributionId) -> Result<(), ContributionId>;
}

// declaring (off the image)
pub struct PassSet { /* contribution id and rank, resources, imports, exports, image blocks, passes */ }
pub struct PassSetBuilder { /* allocates freely: off the image */ }
pub struct GraphTexture(u32);  pub struct GraphBuffer(u32);  pub struct GraphSet(u32);  pub struct GraphAccel(u32);
pub enum Extent { Explicit(Extent3d), OutputScaled { permille: u32 }, OutputFixed(Extent3d) }
pub struct ImageVarying { /* one TextureId (or BufferId) per image in flight, picked by the image's region */ }
pub enum Use { Sampled, StorageRead, StorageWrite, Color, DepthRead, DepthWrite, LocalRead, CopySource, CopyDest,
               IndirectArgs, VertexIndex, AccelRead, AccelWrite, Present, Undefined }
pub struct ImageBlockId(u16);
impl PassSetBuilder {
    pub fn new(contribution: ContributionId, rank: u16) -> Self;
    pub fn texture(&mut self, name: NameKey, desc: &GraphTextureDesc) -> GraphTexture;   // desc.extent: Extent
    pub fn buffer(&mut self, name: NameKey, desc: &GraphBufferDesc) -> GraphBuffer;
    pub fn import_texture(&mut self, name: NameKey, from: ImportedTexture, enter: Use, leave: Use) -> GraphTexture;
    pub fn import_buffer(&mut self, name: NameKey, from: ImportedBuffer, enter: Use, leave: Use) -> GraphBuffer;
    pub fn import_set(&mut self, name: NameKey, set: BindlessSet) -> GraphSet;
    pub fn export(&mut self, resource: GraphTexture, leave: Use) -> Result<(), RenderGraphError>;
    pub fn image_block(&mut self, name: NameKey, bytes: u32) -> ImageBlockId;
    pub fn pass(&mut self, name: NameKey, record: Box<dyn PassRecord>) -> PassDecl<'_>;
    pub fn finish(self) -> Result<PassSet, RenderGraphError>;
}
pub enum ImportedTexture { Fixed { texture: TextureId, version: Option<VersionCell> }, Varying(ImageVarying) }
pub struct VersionCell { /* an AtomicU64 shared with the owner: the content version it publishes */ }
pub struct PassDecl<'b> { /* the pass being declared */ }
impl PassDecl<'_> {
    pub fn sample(&mut self, tex: GraphTexture, range: Option<SubresourceRange>) -> TextureRead;
    pub fn storage_read(&mut self, tex: GraphTexture) -> TextureRead;
    pub fn storage_write(&mut self, tex: GraphTexture) -> TextureWrite;
    pub fn storage_read_buffer(&mut self, buf: GraphBuffer) -> BufferRead;
    pub fn storage_write_buffer(&mut self, buf: GraphBuffer) -> BufferWrite;
    pub fn color(&mut self, tex: GraphTexture, load: LoadAction, store: StoreAction) -> TargetSlot;
    pub fn depth(&mut self, tex: GraphTexture, load: LoadAction, store: StoreAction, writes: bool) -> TargetSlot;
    pub fn local_read(&mut self, tex: GraphTexture) -> LocalRead;
    pub fn indirect_args(&mut self, buf: GraphBuffer) -> BufferRead;
    pub fn copy_from(&mut self, res: GraphResource) -> CopySource;
    pub fn copy_to(&mut self, res: GraphResource) -> CopyDest;
    pub fn reads_set(&mut self, set: GraphSet) -> SetRead;
    pub fn accel_read(&mut self, accel: GraphAccel) -> AccelRead;
    pub fn accel_build(&mut self, accel: GraphAccel) -> AccelWrite;
    pub fn optional(&mut self) -> &mut Self;
    pub fn async_candidate(&mut self) -> &mut Self;
    pub fn splittable(&mut self, items: u32) -> &mut Self;
    pub fn keeps_output(&mut self) -> &mut Self;
    pub fn concurrent_writes(&mut self, with: NameKey) -> &mut Self;   // two writers of disjoint parts: no edge, no cut
    pub fn keep_declared(&mut self, token: DeclaredToken) -> &mut Self;
}
// tokens: Copy; each carries the rank of its pass and resolves only inside it
pub struct TextureRead(u32); pub struct TextureWrite(u32); pub struct BufferRead(u32); pub struct BufferWrite(u32);
pub struct TargetSlot(u32);  pub struct LocalRead(u32);    pub struct CopySource(u32); pub struct CopyDest(u32);
pub struct SetRead(u32);     pub struct AccelRead(u32);    pub struct AccelWrite(u32); pub struct DeclaredToken(u32);

// recording (hot path: concrete types, no allocation)
pub trait PassRecord: Send + Sync + 'static {
    fn stamp(&self, image: &ImageFacts) -> Stamp { let _ = image; Stamp::ALWAYS }
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
pub struct Stamp(pub u64);                                          // Stamp::ALWAYS: records every image
pub struct ImageFacts { /* image number, output extent, region, case of image in flight, the published step it reads; read only */ }
pub struct PassContext<'r> { /* the PassRecorder of gpu.md, the resolved table of this pass and image, the image blocks */ }
impl PassContext<'_> {
    pub fn recorder(&mut self) -> &mut PassRecorder<'_>;           // gpu.md §4; the cuts and the header are already set
    pub fn bind(&self, token: impl Into<DeclaredToken>) -> BindIndex;   // the only way to an index of a graph resource
    pub fn range(&self, token: BufferRead) -> BufferRange;
    pub fn image_block(&self, id: ImageBlockId) -> ImageBlockAddress;
    pub fn extent(&self) -> Extent2d;                              // the real extent of this image, under the capacity
    pub fn facts(&self) -> &ImageFacts;
}
pub struct RecordFault { pub code: ErrorCode }

// the image blocks, for present's lock node
pub struct ImageBlocks { /* cloneable view of the output's block table: Send + Sync */ }
pub struct ImageBlockAddress { pub region: u32, pub offset: u64 }
impl ImageBlocks { pub fn address(&self, id: ImageBlockId) -> Option<ImageBlockAddress>; }   // None before the image's PlanImageTask

// the nodes made by this crate (the four card nodes are gpu.md's)
pub struct PlanImageTask   { /* ExclusiveTask */ }
pub struct RecordPassesTask { /* FrameTask: plan = units to record this image */ }
pub struct GatherTapesTask { /* ExclusiveTask: take_for_new_image, push in submission order, waits, put back */ }

// the compiled form, readable by commands
pub struct CompiledRenderGraph { /* order, queues, chains, cuts per boundary, placement, record plan, tables */ }
pub struct AsyncPolicy { /* per device and per pass-name pair: Gain(permille) | Loss(permille) | Unmeasured */ }

pub enum RenderGraphError { /* each with its code, render_graph.* */ }
```

`NameKey`, `ErrorCode`, `define_handle!` viennent de `core.md` ; `NodeSpec`, `BoundGraph`,
`FrameTask`, `ExclusiveTask`, `BlockOutput` d'`ordonnanceur.md` ; `ImageAccess`, `ImageTapesSlot`,
`PassRecorder`, `SyncCut`, `TextureId`, `BufferId`, `BindIndex`, `BufferRange`, `Extent2d` de
`gpu.md` ; `OutputBoard` de `frame.md`. **`present` ne donne jamais l'appareil** : il donne sa porte
de l'image (`gpu.md` amendement 47 ligne 2) ; le module monte la référence de l'appareil seulement le
temps de créer ses objets, au point de service, et la lâche avant d'en sortir.

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| dépôt d'une contribution | le fil de son auteur | hors image | file bornée sans verrou ; mot de résumé |
| application des contributions, clé de forme, choix de variante | point de service du module (lot de service) | hors image | entrée possédée du lot |
| compilation | une tâche en boîte, bande `Deferred` | hors image, en fond | aucune : elle reçoit une copie des déclarations et rend une forme |
| création des objets de la carte de la forme, liaison du graphe | point de service | hors image | `gpu.md` (création hors image) |
| dépôt ou remplacement du graphe | point de service de `present` | hors image | tableau des sorties de `frame.md` |
| `PlanImageTask`, `GatherTapesTask` | workers de frame, nœuds exclusifs | dans le lot d'image | ordre du graphe |
| `RecordPassesTask` | workers de frame, nœud parallèle | dans le lot d'image | chaque bloc possède sa bande et sa case du `BlockOutput` |
| encodage, verrou, soumission, reprise, avis | nœuds de `gpu.md` et de `present` | dans le lot d'image | ceux de `gpu.md` |
| lecture des temps par passe, statistiques, événements | point de service | hors image | anneau réservé |
| mesure d'une paire asynchrone | travail de fond (`job`) | hors image, à la commande | soumission de fond de `gpu.md` |

**Place dans le recouvrement des étages (D3).** Pendant que la piste calcule le pas N+1, le lot
d'image prépare, enregistre et soumet l'image N, et la carte exécute l'image N-1. Le graphe n'ajoute
**aucune** attente : il ne lit rien de la carte dans l'image (les temps se lisent au point de service,
des images plus tard), et la borne d'images en vol reste celle de `present` (`gpu.md` §5).

**Points de synchronisation, et pourquoi.** `PlanImageTask` est exclusif parce qu'il décide pour
toutes les passes à partir d'empreintes et de versions qui se propagent dans l'ordre ; il est court
(une boucle sur des tables plates). `GatherTapesTask` est exclusif parce que l'ordre de soumission est
sériel et que la case des bandes se prend et se remet par un seul nœud (`gpu.md` amendement 47 ligne 4
(c)). Entre les deux, l'enregistrement est entièrement parallèle, sans rendez-vous ni verrou.

## 6. Mémoire

**La forme compilée** (une par sortie, plus ses variantes) : des tableaux plats rangés par l'ordre
compilé, faits à la compilation et jamais agrandis à l'image :

| Table | Taille par élément | Pour |
|-------|--------------------|------|
| passes (rang, file, chaîne, unités, rang de bande gardée, en-tête) | ≈ 64 octets | `PlanImageTask`, `RecordPassesTask` |
| usages (passe, ressource, plage, usage) | 16 octets | versions, en-têtes |
| coupures par frontière (`SyncCut` compilées) | ≈ 32 octets | l'enregistreur |
| ressources (description, placement, vie) | ≈ 64 octets | création au point de service |
| empreintes et versions de l'image (deux `u64` par passe, un par ressource) | 8 octets | `PlanImageTask` |
| plan d'enregistrement de l'image (rangs d'unités) | 4 octets par unité | `RecordPassesTask` |
| `BlockOutput<Option<CommandTape>>` | une case par unité, sur sa ligne de cache | les bandes enregistrées |
| table des bandes gardées | une place par unité **et par case d'image en vol** pour les unités qui nomment une importation variable, une par unité sinon (`ImageTapesSlot::new(access, kept_places)`) | `gpu.md` amendement 47 |

Pour un graphe de 300 passes, 1 000 ressources et 3 000 usages : environ 150 Kio par forme, hors des
boîtes `PassRecord` de l'auteur. Rien de cela n'est alloué à l'image.

**Les transitoires** : un tas par classe et par appareil, dimensionné au plus grand pic des formes en
place (§3.10), grandi au point de service par `gpu.md` (création hors image), rendu quand plus aucune
forme ne le demande depuis `render_graph.memory.release_after_ms`. Les ressources gardées : un tas par
sortie, à la somme de leurs tailles.

**Budget d'allocation par image : zéro**, sur `PlanImageTask`, `RecordPassesTask` (hors de ce que
l'auteur de la passe fait dans `record`, tenu par ses propres essais), `GatherTapesTask` ; prouvé par
`image_graph_allocates_nothing_once_warm` (l'allocateur de comptage de `core.md`, une fenêtre de cent
images après échauffement, avec et sans réenregistrement, avec une passe sautée et une bande refusée).

**Quand rien ne change** : aucune image n'est demandée (`frame.md`) ; aucune tâche du module ne tourne ;
son point de service lit un mot de résumé.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | Sans objet : aucun objet du monde ; les données de rendu sont des tables possédées par le module et des poignées générationnelles de `gpu.md` ; aucun `Rc`/`Arc` dans des données de jeu (les `Arc` de la porte de l'image et de la case des bandes sont de l'infrastructure de la carte, `gpu.md` amendement 47) | revue de code ciblée au lot `graphe-L1` |
| D2 | oui | Aucun fil de rendu : enregistrement parallèle sur les workers de frame, sans verrou ; compilation en fond ; contributions par file sans verrou | essais `recording_spreads_over_participants`, `contributions_never_wait` ; zones de Tracy au banc |
| D3 | oui | Le graphe tient dans le lot d'image de `frame.md` ; aucune lecture de la carte dans l'image ; compilation hors image, ancienne forme gardée pendant ce temps | essai `compilation_never_stalls_the_image` ; `bench/frame-pipeline` |
| D4 | oui | Tables réservées à la compilation ; aucune allocation par image | `image_graph_allocates_nothing_once_warm` |
| D5 | oui | Aucune réflexion d'exécution : la déclaration est faite de méthodes typées, aucun macro ni métadonnée lue à l'image ; la réflexion du shader (EX-14) est lue à la compilation | revue ; essai `declared_unused_is_reported_and_dropped` |
| D6 | non | Sans objet : aucun pipeline n'est compilé ici ; une forme ne demande que des pipelines déjà préparés (`shaders-et-pipelines.md`) ; une passe dont le pipeline n'est pas prêt est sautée avec son groupe, comptée (`gpu.pipeline_not_ready`) | essai `pipeline_not_ready_skips_its_group` |
| D7 | oui | Le graphe ne connaît ni objets ni draw : une passe enregistre des dessins indirects écrits par la carte (`gpu.md` §3.15) ; le découpage d'une passe longue est par tranches d'éléments, pas par objet | revue ; `bench/graphe-rendu` (nombre de commandes par passe indépendant du nombre d'objets) |
| D8 | oui | Barrières, vies, alias, fusion et asynchrone déduits de la déclaration ; aucune coupure écrite par un auteur ; accès non déclaré impossible en Rust sûr, et refusé à la soumission en production | essais `cuts_are_derived_never_written`, `undeclared_resource_cannot_be_bound`, `strict_replay_accepts_every_compiled_form` ; `gpu.md` `verifier_runs_with_parallel_recording` |
| D9 | non | Sans objet : aucune logique de jeu, aucun script | — |
| D10 | oui | Une contribution changée recompile en fond et remplace le graphe en place, sans fermer de fenêtre ni attendre une image ; le rechargement d'un module contributeur retire et redépose sa contribution | essai `module_reload_recompiles_in_place` |
| D11 | non | Sans objet : l'isolement du jeu dans son processus ne dépend pas du graphe ; une sortie du processus du jeu a son propre graphe | — |
| D12 | non | Sans objet : le rendu relatif à la caméra est au renderer ; le bloc de la caméra porte ce qu'il y met | — |
| D13 | non | Sans objet : aucune lecture de fichier ; la seule écriture de fichier (exportation d'une ressource, du graphe) est un travail de fond | — |
| D14 | oui | Une crate, aucun générique public entre crates, un seul trait objet appelé une fois par unité | `tools/check.sh` (contrôle des génériques publics) ; C-1 |
| D15 | oui | Aucune image n'attend une compilation ; une étendue qui change sous la capacité ne recompile rien ; une faute de passe perd au plus une image, l'image d'avant restant à l'écran ; le bloc de la caméra verrouillé juste avant la soumission | essais `extent_change_under_capacity_never_recompiles`, `a_refused_tape_loses_one_image_at_most` ; C-6 et C-7 par `bench/pacing` et `bench/latence` |
| D16 | oui | Forme gardée ; bandes gardées ; passes à sortie gardée sautées ; aucune image demandée par le graphe sans contribution changée | essai `still_image_records_nothing_and_allocates_nothing` ; C-5 par `bench/scene-immobile-gpu` et `bench/graphe-rendu` |

**Défauts locaux relevés par la spec.**

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| RDG-F1 graphe reconstruit à chaque image | forme compilée gardée, recompilée sur changement de forme seulement (§3.7) | `shape_unchanged_compiles_nothing` ; B-GPU-9 |
| RDG-F2 allocations massives à la construction | rien n'est construit à l'image ; la compilation alloue hors image (§6) | `image_graph_allocates_nothing_once_warm` |
| RDG-F3 verrous globaux sur pools et tuyau | ni pool, ni tuyau ; file bornée sans verrou ; objets placés retrouvés hors image (§3.3, §3.10) | revue ; `contributions_never_wait` |
| RDG-F4 recherche linéaire dans le pool | aucune recherche à l'image ; table de hachage hors image | revue |
| RDG-F5 aucun partage de mémoire sur Metal | tas de placement Metal, placement compilé (§3.10) | B-GPU-5 ; `aliased_transients_share_ranges_on_every_backend` |
| RDG-F6 fusion seulement à tuiles, exclusive de l'asynchrone | fusion sur toute capacité `tile_based` lue, Mac compris ; non exclusive (§3.11) | B-GPU-4 ; `fusion_and_async_coexist` |
| RDG-F7 déclarations à la main nombreuses | nature déduite ; accès sans liaison typés ; ni « ne jamais éliminer », ni charge, ni mode externe (§3.6) | revue de l'API ; `pass_kind_is_derived` |
| RDG-F8 passes sans paramètres | n'existent pas (§3.14) | revue de l'API |
| RDG-F9 chemin de commande hétérogène | une seule voie de contribution, aucune file de commandes de rendu (§3.3) | revue |
| RDG-F10 sondage dont l'état dépend de l'historique | aucun sondage : point de service réveillé par le mot de résumé ; un réglage s'applique par sa valeur lue, jamais par un rappel de changement (règle de `reglages.md`) | `render_graph_without_outputs_costs_nothing` |
| RDG-F11 réglages globaux comportementaux nombreux | réglages déclarés, bornés, décrits, par sortie quand il le faut ; leur combinaison entre dans la clé de forme, si bien qu'une combinaison donne toujours la même forme, essayée par profil | C-9 ; `every_setting_combination_compiles_the_strict_replay` (profils simulés) |
| RDG-F12 ordre figé | réordonnancement déterministe (§3.8) | `memory_order_lowers_the_peak` ; `bench/graphe-rendu` |
| RDG-F13 détection éteinte en parallèle | types et contrôle de `gpu.md` en production (§3.6, §3.14) | `undeclared_resource_cannot_be_bound` ; `verifier_runs_with_parallel_recording` |
| RDG-F14 asynchrone absent sur Metal, barrières grossières | Metal : seconde file écrite, repliée jusqu'à la mesure (B-GPU-3) ; aucune coupure de disposition ; coupures groupées par frontière (§3.11, §3.12) | B-GPU-3 ; `metal_form_has_no_layout_cut` |
| RDG-F15 cache « inchangé » par système | empreinte, version, sortie gardée, génériques (§3.13) | `kept_output_skips_its_passes` |
| RDG-F16 états de sous-ressources par passe | plages d'intervalles, à la compilation seulement (§3.8) | `one_mip_costs_one_range` |
| RDG-F17 ressources déclarées inutilement | dites et retirées (§3.6) | `declared_unused_is_reported_and_dropped` |
| RDG-F18 garde-fous contournés | aucun chemin hors graphe sans contrôle : le fond passe par `submit_background` vérifié (§3.6) | `gpu.md` `undeclared_direct_access_is_skipped` |

**Comportements discutables de la spec (§12), tenus à l'écart** : mode immédiat (non : réglage de
compilation sérielle, §3.14) ; variables globales de phases du compilateur (non : réglages déclarés,
dans la clé de forme) ; seuils figés (non : coûts mesurés, règles lues) ; passes hors suivi (non) ;
fermetures à règles de vie à la main (non : `'static` possédé) ; deux pools à politiques différentes
(non : aucun pool, un réservoir de transitoires par appareil) ; exclusion fusion/asynchrone (non).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-10 graphe compilé, gardé, réordonnant | MUST | oui | §3.7, §3.8, §3.10, §3.11 | mesuré ici (B-GPU-9, B-GPU-4, B-GPU-5) |
| T-GPU-9 pas de suivi par ressource en production | MUST | oui, pour sa part | coupures compilées, groupées par frontière (§3.11) ; le vérificateur est à `gpu.md` | mesuré ici (B-GPU-2, `gpu.md`) |
| T-GPU-8 architecture à tuiles | MUST (GPU à tuiles) | oui | chaînes fusionnées en passes à phases, cibles transitoires (§3.11) | à mesurer ici (B-GPU-4) |
| T-GPU-3 plusieurs files, asynchrone mesuré | MUST | oui, pour sa part | table de politique mesurée, bifurcation et jonction (§3.12) | Metal : replié jusqu'à B-GPU-3 ; autres : conçus sans être mesurés |
| T-GPU-1 bindless | MUST | oui, en usage | jetons qui rendent des `BindIndex` ; ensembles importés (§3.6) | mesuré ici (`gpu.md`) |
| T-GPU-4 un seul appareil pour la scène et l'interface | MUST | oui | la vue de l'éditeur et sa composition dans un même graphe, sur l'appareil de la fenêtre (§3.17) | mesuré ici au pas 10 de l'éditeur |
| T-GPU-11 pilotage par la carte, niveau 1 | MUST | oui, en usage | usage `indirect_args` typé ; aucune hypothèse de draw par objet (§3.6) | mesuré ici (`gpu.md`, B-GPU-6) |
| T-GPU-16 débogage en trois étages | MUST | oui, pour sa part | marqueur et portée par passe ; compilation sérielle de débogage ; rejeu strict (§3.14, §3.15) | mesuré ici (B-GPU-11) |
| T-GPU-17 structures d'accélération comme ressources du graphe | SHOULD | oui | usages `accel_read`, `accel_build` ; capacité lue (§3.6, §3.11) | conçu sans être mesuré (P3c, P10) |
| T-EFX-24 horodatages GPU par effet | MUST (chantier) | oui | une portée de temps par passe (§3.15) | mesuré ici |
| T-LAT-3 caméra verrouillée au plus tard | MUST | oui, pour sa part | blocs de l'image par adresse ; nœud du verrou avant la soumission (§3.16) | à mesurer ici (`bench/latence`) |
| T-LAT-14 reprojection de rotation | SHOULD (chantier) | oui, pour sa part | marge de bord appliquée à l'étendue rendue (§3.9) | conçu ; mesuré avec `presentation.md` (B3) |
| T-GPU-2, T-GPU-5, T-LAT-1, T-LAT-2, T-LAT-4 à T-LAT-6 | MUST | sans objet ici | aux designs `gpu.md`, `shaders-et-pipelines.md`, `presentation.md` | — |
| T-GPU-6 lectures sans attente | SHOULD | oui | exportation d'une ressource par l'anneau de lecture, sans attente (§9) | mesuré ici (`gpu.md`) |
| T-GPU-7 outils des fabricants | SHOULD | oui, pour sa part | noms de passes dans les marqueurs, lisibles par le débogueur de Metal, RenderDoc, PIX | adapté (outils d'Apple) |
| T-WEB-12 à T-WEB-14 export web | MUST (chantier) | oui, pour sa part | §8 « Export web » | conçu sans être mesuré |

Toute technique MUST du chantier est appliquée ou renvoyée à son design ; aucun écart.

### État de l'art

Lu le 2026-12-11.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Compilation du graphe mise en cache tant que le rendu ne change pas (le graphe d'un moteur grand public, depuis sa version 6) | Unity, *What's new in Core RP 17* et `RenderGraphGlobalSettings.enableCompilationCaching`, https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/whats-new-17.html | moins de temps processeur par image | **dépassée** : Unity redéclare encore le graphe à chaque image pour en calculer la clé ; ici la déclaration ne se refait pas, et les bandes sont gardées | B-GPU-9 |
| Fusion automatique des passes de rendu en une passe native sur GPU à tuiles | Unity, *Optimize a render graph* (URP 6), https://docs.unity.com/en-us/engine/6000.0/manual/render-pipelines/universal-render-pipeline/customizing-urp/render-graph/optimize | bande passante retirée, plus d'images | oui, avec en plus les cibles sans mémoire et la lecture locale, et sans exclure l'asynchrone | B-GPU-4 |
| Ordonnanceur de graphe qui choisit l'ordre selon le regroupement des barrières, l'empreinte mémoire, l'ordre d'entrée et les changements de file, avec un choix « garder l'ordre du programme » | AMD, *Introducing AMD Render Pipeline Shaders SDK*, GPUOpen, 15 décembre 2022, https://gpuopen.com/learn/rps_1_0/ | pic de mémoire plus bas, recouvrement | oui, en forme : ordre `memory` et `declared` (§3.8) ; la bibliothèque, en C++, n'est pas reprise (§10) | `bench/graphe-rendu` |
| Placement d'offsets « du plus gros au plus petit » sur des intervalles de vie, qui atteint la borne basse dans la plupart des cas | Pisarchyk, Lee, *Efficient Memory Management for Deep Neural Net Inference*, arXiv:2001.03288, 2020, https://arxiv.org/abs/2001.03288 | pic de mémoire des transitoires proche de la largeur maximale | oui (§3.10) | `bench/graphe-rendu` publie le pic et sa borne basse |
| Barrières globales aux frontières de passes, sans suivi par ressource ; le placement compte plus que la finesse | *Blade* (étude croisée, juillet 2026), résumé lu dans `etude-gpu-shaders.md` §2.2, https://huggingface.co/papers/2607.26506 | moins de barrières inutiles (jusqu'à 29 à 32 % sur des passes de calcul indépendantes, autres GPU) | oui (§3.11) | B-GPU-2 |
| Lecture locale au pixel dans le rendu dynamique de Vulkan, promue au cœur de Vulkan 1.4 | Khronos, proposition `VK_KHR_dynamic_rendering_local_read`, https://docs.vulkan.org/features/latest/features/proposals/VK_KHR_dynamic_rendering_local_read.html | fusion sous Vulkan sans objets de passe de rendu | oui (§3.11, table des chemins) | conçu sans être mesuré |
| Retour du pilote sur la fusion effective des sous-passes | Khronos, `VK_EXT_subpass_merge_feedback` (cité par le tutoriel Vulkan *Dynamic Rendering local read*) | diagnostic | plus tard : ce design n'emploie pas d'objets de passe de rendu ; à relire si un pilote Vulkan à tuiles le demande | — |
| Mémoire de tuile : blocs d'image, shaders de tuile, cibles sans mémoire | Apple, *Tailor your apps for Apple GPUs and tile-based deferred rendering*, https://developer.apple.com/documentation/metal/tailor-your-apps-for-apple-gpus-and-tile-based-deferred-rendering | bande passante et mémoire retirées ; anticrénelage multiéchantillon résolu dans la tuile (C-11) | oui (§3.11) | B-GPU-4 |
| Recouvrement de mémoire réservé aux tas automatiques sous Metal ; tas de placement gérés par l'application | Apple, *makeAliasable()*, https://developer.apple.com/documentation/metal/mtlresource/makealiasable() (lu par son résumé, le 2026-12-11) | partage de mémoire sûr sous Metal | oui : tas de placement et nos coupures (§3.10) | B-GPU-5 ; `alias_without_cut_is_refused_when_checked` |
| Graphes de rendu déclaratifs en Rust (forme à affectation unique, vies précises, partage agressif) | *myth-engine*, `docs/RenderGraph.md`, https://docs.rs/crate/myth-engine/latest/source/docs/RenderGraph.md | — | non : reconstruit à l'image, sans bandes gardées ni fusion ; une notion confirmée (vies précises) | — |

**Ce que la mesure faite ici vaut** : seulement pour la machine de mesure (Metal, M2 Max) ; les chemins
Vulkan et Direct3D 12 sont conçus sans être mesurés (DEC-148).

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| La résolution s'adapte à la charge par **seizièmes** de la fraction, en baisse dès que la médiane dépasse la cible, en remontée quatre secondes plus tard (`trillion3d-niveaux-de-rendu.md` §3.4) : des changements d'étendue fréquents | **dépassé** : l'étendue change à l'image sous la capacité compilée, sans recompiler ni recréer une ressource (§3.9) | `extent_change_under_capacity_never_recompiles` ; scénario « résolution qui glisse » de `bench/graphe-rendu` |
| La mesure du coût de l'appareil soumet **chaque passe seule** pour que les images voisines n'attendent qu'une passe (§3.2 de la même étude) | **dépassé** : le temps de chaque passe se lit par sa portée de temps, sans sérialiser l'image (§3.15) | essai `pass_timings_are_read_without_serializing` |
| Les niveaux de rendu allument et éteignent des passes par groupe | **retenu** comme notion : un niveau change la clé de forme ; la variante gardée revient sans compiler (§3.9) ; les niveaux eux-mêmes sont à `niveaux-de-rendu.md` | `level_switch_back_reuses_the_variant` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Chemin 1 (Trillion3D rend) | perdue | rien à exporter : Trillion3D fait son propre rendu ; le graphe ne part pas |
| Déclaration, ordre, coupures, vies (chemin 2, WebGPU) | gardée | la même forme compilée contre la capacité WebGPU (`gpu.md` §3.24) ; les coupures deviennent l'ordre implicite de l'API |
| Partage de mémoire des transitoires | réduite | réemploi d'objets entiers de même description, sans recouvrement ; le pic publié à l'export |
| Fusion à phases | perdue | passes séparées, dit par l'export |
| Calcul asynchrone | perdue | une seule file, repliée sans changement d'appelant |
| Bandes gardées | réduite | réencodées à chaque image |

## 9. Surface de commande

Domaine `render_graph` (le nom du module). Tous les verbes sont de la liste fermée de `commandes.md`
§9.3. Toute commande se joue au terminal, par MCP et par UTCP.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `render_graph.status` | — | état du module ; par appareil, le réservoir de transitoires (taille, pic, formes) ; par sortie, la clé de forme, l'étendue et la capacité, la compilation en cours ou échouée (code, passe, ressource), les compteurs de la dernière image, `passes_without_stamp`, les chemins bloqués (capacité, raison) | lecture | non | — |
| `render_graph.output.list` | — | les sorties : identifiant, nom, appareil, contributions, version de forme | lecture | non | — |
| `render_graph.graph.get` | `output`, `detail?` (`summary`, `passes`, `full`) | la forme compilée : ordre, file, chaîne, unités, coupures par frontière, ressources, vies, placement | lecture | non | — |
| `render_graph.graph.export` | `output`, `path`, `format` (`json`, `dot`) | le chemin écrit | écrit un fichier, en travail de fond | non (un fichier neuf ; refus si le fichier existe sans `replace`) | `job.*` |
| `render_graph.graph.check` | `output` | les constats de la validation et du rejeu strict, rejoués sur la forme en place | lecture, hors image | non | — |
| `render_graph.pass.list` | `output` | les passes : nom, contribution, nature déduite, file, chaîne, état de la dernière image (enregistrée, gardée, sautée et pourquoi), mots de sa bande | lecture | non | — |
| `render_graph.pass.get` | `output`, `pass` | une passe : ses usages, ses coupures d'entrée, son groupe de saut, son empreinte, ses temps | lecture | non | — |
| `render_graph.pass.enable`, `render_graph.pass.disable` | `output`, `pass` | — | allume ou éteint une passe `optional` (son groupe avec elle) ; refus `render_graph.not_optional` pour une autre | non (réversible par l'autre commande ; `undo` par l'historique générique) | `render_graph.pass_state_changed` |
| `render_graph.resource.list` | `output` | les ressources : nom, sorte (transitoire, gardée, importée, exportée), description, vie, placement, alias | lecture | non | — |
| `render_graph.resource.get` | `output`, `resource` | une ressource et ses usages | lecture | non | — |
| `render_graph.resource.export` | `output`, `resource`, `path`, `format` (`png`, `exr`, `raw`) | le chemin écrit | lit la ressource à la prochaine image qui la produit, par l'anneau de lecture de `gpu.md` (aucune attente), et l'écrit en travail de fond ; la ressource est étendue jusqu'à la copie pour cette image | non (un fichier neuf) | `job.*` |
| `render_graph.memory.get` | `output?` | le réservoir et ses classes de tas : taille, pic, borne basse, ressources par plage | lecture | non | — |
| `render_graph.timing.read` | `output`, `images?` (défaut : toutes celles de l'anneau) | temps de la carte par passe et temps processeur des trois nœuds, par image | lecture | non | — |
| `render_graph.stats.read` | `output` | compteurs par image et par compilation (§3.15) | lecture | non | — |
| `render_graph.async.list` | `device?` | la table de politique : paires, gain ou perte, date | lecture | non | — |
| `render_graph.async.measure` | `output`, `pass_a`, `pass_b`, `images?` | gain ou perte mesuré | joue la paire ensemble et séparée en travail de fond, écrit le résultat dans la table | non (une ligne de table ; l'ancienne gardée par `undo`) | `render_graph.async_measured`, `job.*` |
| `render_graph.async.set` | `device`, `pass_a`, `pass_b`, `choice` (`async`, `main`, `measured`) | — | force une paire (le choix de la mesure revient par `measured`) | non (`undo`) | `render_graph.compiled` (la forme change) |
| `render_graph.cache.clear` | `output?` | les variantes rendues | lâche les variantes gardées (et leurs tas) | oui, mémoire gardée seulement, aucune donnée : marque « ne peut pas être annulée » de DEC-270, rien à défaire (une variante se recompile au besoin) | — |
| `render_graph.memory.trim` | — | octets rendus | rend les tas de transitoires au-delà du pic en place | non | — |

**États lus sans commande propre** : les réglages par `setting.get` ; les événements par
`event.subscribe` (`render_graph.compiled`, `compile_failed`, `pass_skipped`, `variant_reused`,
`declared_unused`, `pass_state_changed`, `async_measured`).

**Ce qui n'est pas une commande, et pourquoi** : déclarer une passe ou une contribution est du code
d'un module (un objet `PassRecord`), comme un étage de `frame.md` (amendement 39 point 10) ; une
commande porte des données, pas du code. La règle 09 est tenue par les commandes des modules qui
contribuent (`window.create`, `renderer.view.*`, `module.enable`) et par toute la lecture ci-dessus.
**Une IA peut lire le graphe entier, l'exporter, mesurer, et voir chaque ressource** (exportation dans
un fichier) sans interface.

### Réglages

Ensemble `render_graph` (déclaré par la crate, entré dans `SETTING_SETS` : l'éditeur les montre sans
rien écrire). Sources `project, platform, user, session` sauf dit ; `writer = author`.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `render_graph.order` | choix `memory`, `declared` | `memory` ; raisonnement (§3.8) ; à mesurer (`bench/graphe-rendu`) : `declared` devient le défaut s'il gagne au-delà du bruit (DEC-130) | — | — | projet | immédiat (recompilation lancée aussitôt) | — |
| `render_graph.alias.mode` | choix `auto`, `off` | `auto` : actif là où les tas de placement sont lus ; règle lue sur le matériel | — | — | global | immédiat (recompilation) | — |
| `render_graph.fusion.mode` | choix `auto`, `on`, `off` | `auto` : actif si `tile_based` est lu (`gpu.tile.mode`) ; règle lue sur le matériel | — | — | global | immédiat (recompilation) | — |
| `render_graph.async.mode` | choix `auto`, `off`, `candidates` | `auto` : la table de politique ; `candidates` met toute passe candidate en asynchrone (essai) ; raisonnement (R3) | — | — | global | immédiat (recompilation) | — |
| `render_graph.async.min_gain_permille` | entier | 0 ; DEC-130 (tout gain au-delà du bruit compte) | 0 à 500 | ‰ | global | immédiat | — |
| `render_graph.extent.headroom_permille` | entier | 125 ; raisonnement : une fenêtre qu'on agrandit d'un huitième ne recompile pas ; à mesurer (`bench/graphe-rendu`, recompilations sur un glissé) | 0 à 1 000 | ‰ | projet, utilisateur | à la compilation suivante | — |
| `render_graph.extent.shrink_after_ms` | entier | 2 000 ; raisonnement : au-delà d'un geste de redimensionnement | 0 à 600 000 | ms | utilisateur | immédiat | — |
| `render_graph.cache.variants` | entier | 4 ; raisonnement : un niveau, une vue, un débogage, une marge | 0 à 64 | nombre | global | immédiat | — |
| `render_graph.memory.warn_permille` | entier | 250 ; raisonnement : des transitoires au-delà du quart du budget lu laissent peu à la scène | 1 à 1 000 | ‰ du budget de la carte | global | à la compilation suivante | — |
| `render_graph.memory.release_after_ms` | entier | 5 000 ; raisonnement : éviter de rendre puis recréer un tas pendant un changement de vue | 0 à 600 000 | ms | global | immédiat | — |
| `render_graph.kept.enabled` | booléen | `true` ; D16 | — | — | global | immédiat | — |
| `render_graph.skip_unchanged` | booléen | `true` ; D16 | — | — | global | immédiat | — |
| `render_graph.record.split` | booléen | `true` ; raisonnement (§3.13) | — | — | global | immédiat | — |
| `render_graph.unused.window_images` | entier | 120 ; raisonnement : deux secondes à 60 images | 1 à 100 000 | images | global | immédiat | — |
| `render_graph.stats.history_images` | entier | 120 ; raisonnement : deux secondes à 60 images | 8 à 4 096 | images | global | rechargement (module) | — |
| `render_graph.timing.per_pass` | booléen | `true` ; T-EFX-24 ; coût mesuré par B-GPU-11 | — | — | global | à la compilation suivante | — |
| `render_graph.events.per_pass` | booléen | `false` ; raisonnement : un événement regroupé par point de service suffit | — | — | session | immédiat | — |
| `render_graph.contribution_queue` | entier | 64 ; raisonnement : un éditeur qui rouvre sa disposition dépose une demi-douzaine de contributions par fenêtre | 4 à 4 096 | places | global | rechargement (module) | — |
| `render_graph.limits.passes` | entier | 4 096 ; raisonnement : dix fois un graphe de rendu complet | 16 à 65 535 | passes | global | à la compilation suivante | — |
| `render_graph.limits.resources` | entier | 16 384 ; raisonnement | 16 à 1 048 575 | ressources | global | à la compilation suivante | — |
| `render_graph.debug.serial` | booléen | `false` | — | — | session | immédiat (recompilation) | — |
| `render_graph.debug.no_alias` | texte (filtre de noms) | vide | 256 octets | — | session | immédiat (recompilation) | — |
| `render_graph.debug.extend` | texte (filtre de noms) | vide | 256 octets | — | session | immédiat (recompilation) | — |
| `render_graph.debug.fill` | booléen | `false` | — | — | session | immédiat (recompilation) | — |
| `render_graph.debug.fill_value` | entier | `0xFF00FF00` ; raisonnement : un magenta opaque reconnaissable | 0 à 2³² − 1 | motif | session | immédiat | — |

Aucune valeur n'est par niveau de rendu : les niveaux changent les passes (leurs contributions), non
le graphe.

**Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage.**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| taille d'une empreinte et d'une version | 64 bits | forme des tables ; un réglage changerait le format, pas un comportement |
| taille d'un jeton | 32 bits (rang de passe sur 16, rang d'usage sur 16) | forme du type, bornée par `render_graph.limits.passes` |
| ordre des nœuds de la carte dans le graphe de l'image | prêt, encodage, verrou, soumission, reprise, avis | contrat de `gpu.md` amendement 47 et de `presentation.md` §3.11 |

### Dans l'éditeur

Le premier éditeur existe (DEC-063) ; chaque réglage de l'ensemble `render_graph` y a sa ligne par la
règle « l'éditeur suit les réglages du moteur » (`editeur.md` amendement 9).

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| Les réglages `render_graph.*` | lignes de la fenêtre Réglages | `t3dd_editor` (déjà générique) | `graphe-L1` (déclaration dans `SETTING_SETS`) | `setting.get`, `setting.set` |
| Le graphe compilé d'une sortie : passes dans l'ordre, files, chaînes, coupures, sautées et gardées en couleur | vue de diagnostic | `t3dd_editor` | `editeur-graphe-rendu` (§14, file unique de l'éditeur, après P3b) | `render_graph.graph.get`, `render_graph.pass.list`, `render_graph.output.list` |
| La mémoire des transitoires : plages du tas dans le temps des passes | vue de diagnostic | `t3dd_editor` | `editeur-graphe-rendu` | `render_graph.memory.get`, `render_graph.resource.list` |
| Les temps par passe | vue de diagnostic (courbes) | `t3dd_editor` | `editeur-graphe-rendu` | `render_graph.timing.read` |
| Voir une ressource du graphe | outil de la vue 3D (choisir une ressource, l'afficher dans le trou) | `t3dd_editor` | `editeur-graphe-rendu` | `render_graph.resource.list`, `render_graph.resource.export` |

Rien n'est accessible uniquement par ces vues : elles n'appellent que des commandes de la table.

## 10. Stack et dépendances

**Aucune dépendance externe neuve.** `t3dd_render_graph` dépend de crates du dépôt seulement :
`t3dd_base`, `t3dd_collections` (files bornées, hachage de contenu, ensembles de bits), `t3dd_tasks`
(nœuds, `BlockOutput`, compilateur de graphe), `t3dd_frame` (`OutputBoard`, publication), `t3dd_gpu`
(bandes, coupures, porte de l'image, nœuds de la carte), `t3dd_gpu_module` (la dépendance que demande
`requires = ["gpu"]`, `core.md` §3.6), `t3dd_module`, `t3dd_settings`, `t3dd_command` et ses macros,
`t3dd_profiling`. L'exportation d'images en fichier (`png`, `exr`) passe par ce que le dépôt emploie
déjà pour les captures (`gpu-L3`, la mire en fichier image) : aucune bibliothèque de plus ; si le
lot `graphe-diagnostic` en demande une, elle se pèse et se contrôle à ce lot.

**Candidates pesées** (DEC-102).

| Besoin du moteur (et le chantier où il arrive) | Notre graphe sur `gpu.md` | Bibliothèque AMD de graphe de rendu (C++, MIT selon son miroir) | Graphe de Bevy (`bevy_render`) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|---------------------------|------------------------------------------------------|-------------------------------|-----------------------------------------------|
| Bandes et coupures de `gpu.md`, porte de l'image (P2) | offert | absent : son propre modèle de barrières, Direct3D 12 et Vulkan seulement | absent : passe par wgpu, qui suit les ressources | tout le modèle de `gpu.md` à recoudre ; Metal absent |
| Forme compilée gardée, bandes gardées (P2) | offert | partiel (graphe compilé à l'exécution par image) | absent (reconstruit par image) | — |
| Partage de mémoire sur Metal (P2) | offert | absent (pas de Metal) | absent | — |
| Fusion à phases sur tuiles (P2) | offert | absent | absent | — |
| Rust sûr, sans frontière (DEC-083) | offert | absent : une crate-frontière pour un C++ | offert | une frontière, un dossier `unsafe` |

Notre graphe est retenu : aucune candidate n'offre ce que `gpu.md` a déjà fixé, et la bibliothèque
d'AMD demanderait une frontière `unsafe` pour moins de capacités.

**Licences** : aucune dépendance tierce neuve ; rien à contrôler au-delà de ce que `deny.toml` contrôle
déjà pour les crates du dépôt employées.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| (aucune tierce) | — | — | — | — | — |

### Frontières non Rust

Aucune. Tout est du Rust sûr ; les appels à la carte passent par `t3dd_gpu` et ses crates-frontière
déjà inscrites. Aucun `unsafe`, aucune demande.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Reconstruire le graphe à chaque image (le moteur étudié) | simple ; tout changement est pris sans clé | RDG-F1 : coût constant même immobile ; D16 ; C-5 |
| Redéclarer à chaque image et réutiliser la compilation par clé (Unity 6) | évite la compilation | la déclaration, ses allocations et le calcul de la clé restent à chaque image ; ne garde pas les bandes |
| Un fil de rendu et une file de commandes | découple le jeu du rendu | les étages de `frame.md` le font sans fil de plus ; un fil de plus ajoute une latence et un verrou (RDG-F3, RDG-F9) |
| Suivi d'état par ressource à l'exécution (wgpu) | aucune coupure à calculer | T-GPU-9, *Blade* : coût sur le chemin chaud ; le graphe sait déjà |
| Réemploi d'objets entiers seulement (le moteur étudié sous Metal) | aucun tas de placement | EX-4 ; mémoire bien plus haute |
| Un réservoir de transitoires par sortie, ou par image en vol | aucune règle de file à tenir | la somme des sorties d'un éditeur à plusieurs fenêtres ; la file principale ordonnée rend le partage sûr (§3.10) |
| Placement optimal par programmation linéaire en nombres entiers | pic minimal garanti | durée de compilation non bornée ; le placement glouton atteint la borne basse dans la plupart des cas (Pisarchyk et Lee, 2020) |
| Un nœud de l'ordonnanceur par passe | parallélisme naturel par passe | centaines de nœuds dont la plupart n'ont rien à faire ; un nœud parallèle dont le plan est le travail utile coûte moins (§3.5) |
| Charges d'enregistrement indiquées par l'auteur (32 unités figées du moteur étudié) | simple | le coût mesuré (mots de la bande) est exact et suit la machine |
| Structure de paramètres générée par macro (dérivation), même forme que le shader | une seule déclaration | une crate de macros de plus (D14) ; le jeton typé donne la même garantie sans macro ; à reconsidérer avec la réflexion de `shaders-et-pipelines.md` si elle la rend gratuite |
| Mode immédiat (exécution de chaque passe à l'ajout) | retrouver la pile d'un assemblage | deux chemins d'exécution (spec §12) ; ici la déclaration est hors image, la pile est celle de la contribution ; la compilation sérielle et les marqueurs suffisent |
| Fusion et asynchrone exclusifs | barrières simples | perd l'un des deux gains sans mesure ; la coupure de chaîne au seul point de synchronisation suffit |
| Barrières fractionnées (début et fin séparés) | recouvrement fin sous Direct3D 12 et Vulkan | absentes du contrat de `gpu.md` et de Metal ; la coupure du côté de la passe qui attend recouvre déjà ; plus tard, si un banc le montre (§3.11) |
| Garder les bandes sans empreinte (tout gardé par défaut) | D16 maximal sans effort d'auteur | une passe qui dépend d'une donnée hors du graphe garderait des commandes fausses : une image fausse en silence ; le défaut sûr est compté et visible (§13.4 question 3) |
| La bibliothèque de graphe d'AMD, ou le graphe de Bevy | code existant | §10 : ni Metal, ni bandes gardées, ni modèle de `gpu.md` ; frontière `unsafe` pour l'une |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 (graphe, processeur) | une image demandée où aucune passe ne change : temps des trois nœuds du graphe | `bench/graphe-rendu` (scénario « immobile demandée ») | **proposé : au plus 0,2 µs par passe, et 10 µs au total pour 50 passes** sur la machine de mesure ; zéro enregistrement ; zéro allocation |
| C-5 (graphe, carte) | une image demandée où seule l'interface change : temps de la carte des passes de la vue | `bench/scene-immobile-gpu`, `bench/editeur-vue-3d` | **proposé : zéro passe de la vue soumise** ; seule la composition |
| C-5 (rien ne change) | aucune image demandée | `bench/scene-immobile-gpu` | zéro tâche du module, zéro soumission (seuil de `gpu.md` et de `frame.md`) |
| C-2 | allocateur de comptage, cent images après échauffement | `image_graph_allocates_nothing_once_warm` | 0 |
| C-6 | images régulières pendant une recompilation et un glissé de fenêtre | `bench/pacing` (scénario « recompilation en fond ») | écart-type < 0,5 ms |
| C-7 | le verrou de la caméra placé juste avant la soumission | `bench/latence` (avec `presentation.md`) | seuil de C-7 |
| C-8, C-9 | parité et réglages | essais de parité du registre | 100 % |
| C-10 | fusion (B-GPU-4), temps processeur du graphe (B-GPU-9), passes sautées | `bench/prep-gpu-tuiles`, `bench/graphe-rendu`, puis `cmp-*` en P3 | plancher : plus qu'Unreal ; cible : le double (P3) |
| C-11 | sans objet ici : aucun pixel changé ; captures côte à côte en P3 | — | — |
| B-GPU-9 graphe immobile | temps processeur par image et nombre d'enregistrements : immobile, caméra seule (avant et après G1), un panneau, résolution qui glisse, une passe changée sur 200 | `bench/graphe-rendu` (annoncé, écrit au lot `graphe-L1`) | publié ; décide `render_graph.order`, `extent.headroom_permille` |
| B-GPU-5 partage de mémoire | pic, borne basse, somme des tailles, ordre `memory` contre `declared` | `bench/prep-gpu-alias`, `bench/graphe-rendu` | publié |
| Compilation | durée pour 50, 300 et 1 000 passes | `bench/graphe-rendu` | proposé : 1 ms pour 300 passes et 1 000 ressources |

**Essais unitaires et d'intégration** (chacun avec sa faute posée, vue rouge) :

| Essai | Ce qu'il prouve |
|-------|-----------------|
| `cuts_are_derived_never_written` | toute coupure vient d'une déclaration ; aucune API n'en pose une à la main |
| `undeclared_resource_cannot_be_bound` | un jeton d'une autre passe ne résout pas (compile : essai de non-compilation pour l'absence d'API ; exécution : refus du jeton étranger) |
| `strict_replay_accepts_every_compiled_form` | chaque forme compilée, rejouée contre le modèle de Direct3D 12 et de Vulkan, ne manque aucune coupure, sur des graphes tirés au hasard (graine fixe) |
| `memory_order_lowers_the_peak` | sur un graphe connu, l'ordre `memory` baisse le pic sous l'ordre `declared` |
| `aliased_transients_share_ranges_on_every_backend` | deux transitoires de vies disjointes partagent une plage ; la coupure `Alias` est posée ; sur le backend de référence et Metal |
| `one_mip_costs_one_range` | une passe qui touche un niveau d'une texture de douze niveaux produit un seul intervalle |
| `fusion_and_async_coexist` | une chaîne coupée au seul point de synchronisation |
| `metal_form_has_no_layout_cut` | aucune coupure `Layout` dans une forme compilée pour Metal |
| `shape_unchanged_compiles_nothing` | une image sans contribution neuve ne lance aucune compilation |
| `extent_change_under_capacity_never_recompiles` | une étendue qui glisse sous la capacité ne recompile rien et ne recrée rien |
| `compilation_never_stalls_the_image` | une compilation longue (simulée) laisse les images partir avec l'ancienne forme |
| `module_reload_recompiles_in_place` | un contributeur rechargé : la forme est remplacée en place, la fenêtre gardée |
| `still_image_records_nothing_and_allocates_nothing` | empreintes inchangées : aucune bande enregistrée, zéro allocation |
| `kept_output_skips_its_passes` | une vue `keeps_output` inchangée n'est pas soumise ; la composition relit son image |
| `a_refused_tape_loses_one_image_at_most` | une bande refusée saute son groupe ; l'image est perdue si le groupe atteint la sortie ; l'image suivante passe |
| `pipeline_not_ready_skips_its_group` | une passe dont le pipeline n'est pas prêt saute avec son groupe, comptée |
| `declared_unused_is_reported_and_dropped` | un jeton jamais résolu est dit puis retiré des vies, sauf `keep_declared` |
| `pass_kind_is_derived` | la nature de la passe vient de ses usages |
| `image_nodes_in_gpu_order` | l'ordre tête, plan, enregistrement, rassemblement, prêt, encodage, verrou, soumission, reprise, avis |
| `lock_node_rewrites_the_camera_block_seen_by_every_pass` | le nœud du verrou réécrit le bloc ; toutes les passes qui le lisent voient la valeur verrouillée (backend de référence) |
| `guard_band_enlarges_the_rendered_extent` | la marge de reprojection agrandit l'étendue rendue de chaque côté |
| `recording_spreads_over_participants` | à 1, 4 et tous les workers, les unités se répartissent et la liste garde l'ordre de soumission |
| `contributions_never_wait` | file pleine : la contribution revient, rien n'attend |
| `render_graph_without_outputs_costs_nothing` | module pris sans sortie : aucune tâche, aucune allocation, aucun objet de la carte |
| `level_switch_back_reuses_the_variant` | une clé de forme déjà vue reprend la variante sans compiler |
| `pass_timings_are_read_without_serializing` | les temps par passe se lisent sans soumettre une passe seule |
| `every_setting_combination_compiles_the_strict_replay` | chaque combinaison des réglages de forme, sur les profils de capacités simulés de `gpu.md`, passe le rejeu strict |
| `image_graph_allocates_nothing_once_warm` | C-2 |

**Exemple exécutable** : `examples/p2-fenetre` (brief de P2) passe par le graphe au lot `graphe-sortie` :
la mire est une passe de copie déclarée ; la commande `render_graph.graph.get` la montre ; sans fenêtre,
l'exemple tourne hors écran.

**Module au choix** : `render_graph_without_outputs_costs_nothing` prouve qu'il ne coûte rien sans
sortie ; le poids du module dans un jeu livré (avec et sans lui) se mesure au lot `graphe-L1` par la
taille de l'exécutable de `examples/p2-fenetre`.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts au brief ou aux règles

| Écart | Coût | Quand il se ferme |
|-------|------|-------------------|
| La garde des bandes qui lisent un bloc de l'image attend la racine d'image (G1) | ces passes se réenregistrent à chaque image tant que G1 n'est pas codé (mesuré, scénario « caméra seule ») | au lot de `gpu.md` qui écrit G1 |
| EX-14 n'a que sa première voie (jeton jamais résolu) avant la réflexion des shaders | une déclaration employée une seule fois sur cent images n'est pas vue inutile | au premier lot de `shaders-et-pipelines.md` qui donne la réflexion |
| Aucune passe ne franchit deux appareils | un rendu sur deux GPU passe par deux sorties | T-GPU-15 (P10) |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| Le réordonnancement `memory` allonge le temps de la carte (moins de recouvrement naturel) | `bench/graphe-rendu` compare `memory` et `declared` ; DEC-130 décide |
| La mémoire commune à un appareil demande que toute forme commence et finisse sur la file principale ; une forme qui la violerait corromprait une autre sortie | invariant vérifié à la compilation (refus) et essai `every_form_starts_and_ends_on_the_main_queue` ; le contrôle des alias de `gpu.md` en essai |
| Une empreinte mal écrite par un auteur garde une bande fausse | le défaut est `Stamp::ALWAYS` ; `render_graph.kept.enabled = false` pour lever le doute ; essai de chaque passe du renderer avec et sans garde, images comparées |
| La fusion sous Metal 4 se heurte au déplacement par Metal du point d'application d'une barrière de file (`gpu.md` §3.9, non vérifié) | les coupures d'une chaîne sont à ses bords, jamais dedans ; B-GPU-4 |
| La compilation dépasse 1 ms sur un grand graphe | elle est en fond ; l'image n'attend pas ; un dépassement se mesure et se dit |

### 13.3 Ce qui n'a pas pu être vérifié

- La page d'Apple sur `makeAliasable()` a été lue par son résumé (le corps de la page ne s'est pas
  chargé) ; la règle retenue (tas de placement gérés par l'application) est celle de `gpu.md` §3.8,
  déjà établie.
- La forme exacte des options d'ordonnancement de la bibliothèque d'AMD (noms des drapeaux) : lue par
  l'article de présentation seul.
- Le gain chiffré de la fusion sur un GPU d'Apple : aucun chiffre public d'Apple ; B-GPU-4 le mesure.
- Le contenu de l'article de 2024 sur la fusion automatique des passes (cité par les résultats de
  recherche, page inaccessible).

### 13.4 Questions pour le mainteneur (recommandation en premier)

1. **L'ordre des passes.** (a) **Recommandé** : le graphe réordonne pour baisser la mémoire
   (`render_graph.order = memory`), la mesure pouvant rendre `declared` par défaut si elle gagne ;
   (b) garder l'ordre de déclaration, comme Unreal.
2. **La mémoire de travail commune à toutes les fenêtres d'une carte.** (a) **Recommandé** : un seul
   réservoir par carte, au plus grand besoin (l'éditeur à cinq fenêtres paie une fois) ; (b) un
   réservoir par fenêtre, plus simple, plus gourmand.
3. **Une passe qui ne dit pas de quoi elle dépend.** (a) **Recommandé** : elle se réenregistre à chaque
   image (toujours juste), et le statut la compte pour qu'on la corrige ; (b) elle se garde par défaut
   (plus rapide, mais une image fausse possible en silence).
4. **La « racine d'image » demandée à `gpu.md` (G1)**, pour qu'une caméra qui bouge sur une scène
   immobile ne réenregistre rien. (a) **Recommandé** : l'écrire par amendement de `gpu.md` avant le
   premier lot de `renderer.md` ; (b) la remettre à plus tard (les passes qui lisent la caméra se
   réenregistrent à chaque image en attendant).
5. **La présentation passe par le graphe** (`presentation.md`, demande P1) et **le remplacement d'un
   graphe en marche** (`frame.md`, demande F1). (a) **Recommandé** : les deux amendements, écrits par
   l'architecte après la validation de ce design, avant les lots `graphe-sortie` et
   `frame-graphe-remplace` ; (b) garder la chaîne de `present` à part et ne brancher le graphe que pour
   le renderer (deux façons de faire le graphe d'une image : un doublon).
6. **L'ordre des lots.** (a) **Recommandé** : `graphe-L1`, puis `frame-graphe-remplace` et
   `graphe-sortie`, avant le premier lot de `renderer.md` ; la fusion, l'asynchrone, le diagnostic et
   les variantes ensuite ; (b) tout le graphe d'un bloc avant le renderer (plus long avant la vue 3D).

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix : la spec suffit. Deux lectures resteraient utiles à la comparaison de
P3 : le coût mesuré, dans Unreal, de la mise en place et de la compilation de son graphe par image sur
une scène `cmp-*` (sa statistique de graphe, lancée par le mainteneur, DEC-068), pour chiffrer
RDG-F1 face à B-GPU-9.

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte jusque-là |
|--------|---------|------------------------|
| `gpu.md` | **G1, la racine d'image** : une adresse que la frontière pose au début de chaque liste ou encodeur (constante de racine sous Direct3D 12, adresse poussée par la frontière sous Vulkan, entrée de la table d'arguments de l'encodeur sous Metal), égale au début d'une tranche que la couche réserve en tête de chaque région de l'anneau d'envoi (`gpu.image_root_bytes`, réglage de build) ; le shader la lit sans octet poussé ; une bande qui n'emploie l'anneau que par elle **se garde** ; `rewrite_before_submit` s'applique à cette tranche ; pour une bande gardée sous Metal, le tampon de commandes indirectes hérite de la table de l'encodeur. Esquisse : `PassRecorder::image_root_offset(&mut self, offset: u32)` n'existe pas ; la racine est posée par la frontière, la couche donne `GpuDevice::image_root(region) -> UploadRegionSlice` au nœud du plan | un amendement de `gpu.md`, écrit après la validation de ce design (§13.4 question 4) |
| `gpu.md` | **G2** : lire dans `ImageTapesSlot` un nombre de places gardées par rang qui couvre une bande **par case d'image en vol** pour les unités qui nomment une importation variable (aucun changement de type : le rang devient `unité × cases + case`, déjà permis par `kept_places`) ; à confirmer seulement | le lot `graphe-L1`, qui le dit au départ |
| `frame.md` | **F1** : une troisième sorte de demande au tableau des sorties, `OutputBoard::replace_graph(&self, lease: &StageLease, graph: BoundGraph) -> Result<(), BoundGraph>`, appliquée par le conducteur au retour du lot de service quand l'image de l'étage est rentrée (`reserve_graph_slot` déjà tenu : `install_graph` sur la place de l'étage, l'ancien graphe vidé et rendu), avec son événement `frame.output_graph_replaced` ; c'est la demande que `frame.md` amendement 39 point 16 annonce | un amendement de `frame.md` ; lot `frame-graphe-remplace` (§14) |
| `presentation.md` | **P1** : `present` construit le graphe de chaque sortie par ce design (§3.17) : sa tête, son nœud du verrou et son nœud de l'avis en crochets ; sa copie (puis sa composition) en contribution ; l'adresse du bloc de la caméra lue par `ImageBlocks` ; la marge de bord donnée dans `OutputDesc` ; le module `present` requiert `render_graph` ; le premier nœud de l'image qui prend la case des bandes est `GatherTapesTask` (au lieu de la copie, `presentation.md` amendement 23 ligne 5) | un amendement de `presentation.md` ; lot `graphe-sortie` |
| `renderer.md` | lire la caméra **par l'adresse de son bloc de l'image** dans toute passe qui la lit (demande de `presentation.md` §13.6, rappelée) ; doter chaque passe d'une empreinte ; déclarer la vue de l'éditeur comme exportation `keeps_output` (§3.17) ; marquer `async_candidate` les passes que l'étude de rendu désigne | le brief de P3 et `P2-lots.md` |
| `shaders-et-pipelines.md` | donner, à la création d'un pipeline, la **réflexion** des paramètres qu'il lit, sous une forme que la compilation du graphe compare aux jetons d'une passe (EX-14) ; compiler au chargement les variantes de la passe de copie et de composition de `present` (déjà demandé par `presentation.md`) | son design (le prochain de P2, DEC-312) |
| `editeur.md` | un pas `editeur-graphe-rendu` dans la file unique, après P3b : les vues de diagnostic du §9 « Dans l'éditeur » | un amendement d'`editeur.md` au départ de P3b |
| `core.md` | rien : la file bornée, le hachage de contenu et l'allocateur de comptage existent | — |
| `ordonnanceur.md` | rien : `FrameTask`, `ExclusiveTask`, `BlockOutput`, `spawn_boxed` et `PlanInput::participants` suffisent | — |
| `docs/architecture/crates.md` (`tools/crates.tsv`) | la ligne de `t3dd_render_graph` dit « Render graph: passes declared once, compiled off the image, recorded only when they change; aliasing, tile fusion, async by measured policy » et le `kind = "module"` | le lot `graphe-L1` |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le
même fichier.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `graphe-L1` | **Le socle, ce que la vue 3D demande** : le module `render_graph` (manifeste, `requires = ["gpu"]`, installation, point de service, file des contributions) ; la déclaration (§3.6, jetons, importations fixes et variables, exportations, blocs de l'image) ; la compilation (§3.8 étapes 1 à 3, 6, 8 à 12 : dépendances par plages, élimination dite, ordre `memory` et `declared`, vies, placement glouton dans le réservoir par appareil, coupures par API, plan d'enregistrement, graphe de l'ordonnanceur) ; la clé de forme, la compilation en fond, la capacité d'étendue et la marge de reprojection (§3.9) ; les trois nœuds (§3.5) et l'ordre des nœuds de la carte avec les crochets ; empreintes, versions, sauts, bandes gardées, sorties gardées, unités d'une passe longue (§3.13) ; la validation à la compilation et le rejeu strict (§3.14) ; les mesures par passe et les compteurs (§3.15) ; les commandes `status`, `output.list`, `graph.get`, `graph.check`, `pass.list`, `pass.get`, `resource.list`, `resource.get`, `memory.get`, `stats.read`, `timing.read`, `memory.trim` ; les réglages sauf `async.*`, `fusion.*` et `debug.*` ; ses codes et événements ; `bench/graphe-rendu` | `crates/t3dd_render_graph/**` (sauf les fichiers des lots `graphe-tuiles`, `graphe-asynchrone`, `graphe-diagnostic`, `graphe-variantes`, chacun neuf et nommé à son lot), `bench/graphe-rendu/**`, `docs/manual/render-graph.md`, la ligne de `t3dd_render_graph` dans `tools/crates.tsv` et `docs/architecture/crates.md` | `gpu-porte-image`, `frame-etages-en-marche`, `presentation-L1` (fusionnés) ; le contrôle des accès déclarés de `gpu.md` (sa frontière, `metal-pont-L2`, et `gpu-L5`) pour les essais qui le lisent : tant qu'il n'est pas fusionné, ces essais le disent « en attente », les autres passent | tous les essais du §12 qui ne nomment pas la fusion, l'asynchrone, le diagnostic ni les variantes, verts sur le backend de référence et sur Metal ; `image_graph_allocates_nothing_once_warm` ; `bench/graphe-rendu` écrit et lancé une fois au calme, son résultat versé ; `tools/check.sh` |
| `frame-graphe-remplace` | la demande F1 : `OutputBoard::replace_graph`, son application par le conducteur, son retour arrière, `frame.output_graph_replaced`, le champ de `frame.status` | `crates/t3dd_frame/src/conductor/request.rs`, `src/conductor/output.rs` (la seule fonction d'échange), `crates/t3dd_frame/tests/graph_replaced.rs` (neuf), la section de `docs/manual/frame.md` sur le remplacement ; nommés exactement au départ, après l'amendement F1 de `frame.md` | l'amendement F1 validé ; `frame-etages-en-marche` fusionné | `a_replaced_graph_takes_over_once_its_image_is_home` (faute : graphe échangé image dehors, `task.graph_busy`) ; `replace_allocates_nothing_on_the_image` |
| `graphe-sortie` | la demande P1 : `present` construit son graphe par `RenderGraphs` (§3.17) ; sa copie devient une contribution ; ses crochets ; l'adresse du bloc de la caméra par `ImageBlocks` ; la marge de bord dans `OutputDesc` ; `requires = ["gpu", "render_graph"]` ; `examples/p2-fenetre` passe par le graphe | `crates/t3dd_present/src/stage.rs`, `crates/t3dd_present/src/stage_tests.rs`, `crates/t3dd_present/Cargo.toml`, les lignes de `crates/t3dd_present/src/module.rs` qui déposent et remplacent le graphe, `examples/p2-fenetre/src/main.rs` ; nommés exactement au départ, après l'amendement P1 de `presentation.md` | `graphe-L1`, `frame-graphe-remplace` ; l'amendement P1 validé | les essais de `presentation-L1` toujours verts sur le nouveau chemin ; `image_nodes_in_gpu_order`, `lock_node_rewrites_the_camera_block_seen_by_every_pass`, `guard_band_enlarges_the_rendered_extent` dans `present` ; la mire à l'écran, comparée à la capture d'avant (mêmes pixels) |
| `graphe-tuiles` | les chaînes fusionnées, les passes à phases, les cibles transitoires, `local_read`, `render_graph.fusion.mode` ; B-GPU-4 lu sur une forme compilée | `crates/t3dd_render_graph/src/compile/chains.rs` (neuf), `tests/chains.rs` (neuf) | `graphe-L1` ; `next_phase` et les cibles sans mémoire réalisés par `metal-L3` (`gpu.md` §14) | `fusion_and_async_coexist` (avec l'asynchrone simulé), une chaîne de trois passes à une cible transitoire sur Metal, `bench/prep-gpu-tuiles` relu sur le graphe |
| `graphe-asynchrone` | la table de politique, la file de calcul, bifurcation et jonction, vies serrées, `render_graph.async.*` (réglages et commandes, `measure` en travail de fond) | `crates/t3dd_render_graph/src/compile/queues.rs` (neuf), `src/commands/async_policy.rs` (neuf), `tests/queues.rs` (neuf) | `graphe-L1` ; l'amendement de `gpu.md` qui branche la table sur `select` (`gpu.md` amendement 10 ligne 7) | `every_form_starts_and_ends_on_the_main_queue` ; une paire mesurée puis forcée ; même forme en file repliée ; B-GPU-3 lu |
| `graphe-diagnostic` | `graph.export`, `resource.export`, les réglages `debug.*` (compilation sérielle, filtres, remplissage), `events.per_pass` | `crates/t3dd_render_graph/src/commands/export.rs` (neuf), `src/compile/debug.rs` (neuf), `tests/debug.rs` (neuf) | `graphe-L1` | une ressource exportée en fichier sans attente de l'image ; une forme sérielle rejouée juste ; aucun second chemin d'exécution |
| `graphe-variantes` | passes `optional` et groupes de saut, `pass.enable`, `pass.disable`, variantes gardées par clé, `cache.clear` | `crates/t3dd_render_graph/src/compile/skip_groups.rs` (neuf), `src/variants.rs` (neuf), `tests/variants.rs` (neuf) | `graphe-L1` | `level_switch_back_reuses_the_variant` ; une passe facultative éteinte saute son groupe ; `render_graph.optional_reaches_output` |
| `editeur-graphe-rendu` (file unique de l'éditeur) | les vues de diagnostic du §9 « Dans l'éditeur » | à nommer par l'amendement d'`editeur.md` | P3b ; `graphe-diagnostic` | les vues n'appellent que des commandes du §9 |

**Le chemin de la vue 3D de l'éditeur** : `graphe-L1` → `frame-graphe-remplace` et `graphe-sortie` →
le premier lot de `renderer.md` → `editeur-vue-rendu` (`editeur.md`, pas 10). `graphe-L1` donne à lui
seul tout ce que la vue demande au graphe (exportation gardée à la taille du trou, sortie sautée quand
la vue ne change pas, capacité d'étendue) ; `graphe-sortie` y ajoute la composition dans le même graphe.
`graphe-tuiles`, `graphe-asynchrone`, `graphe-diagnostic` et `graphe-variantes` partent en parallèle
après `graphe-L1`, sur des fichiers neufs disjoints. Chacun ajoute en plus, **par exception dite à son
départ**, la ligne `mod` de son module et l'appel de son étape dans `src/lib.rs` et `src/compile/mod.rs`
de la crate, fichiers de `graphe-L1` : une ou deux lignes, sans rien d'autre ; le second de deux lots
qui fusionnent reprend `develop` et accorde ces lignes. `graphe-L1` ne pose aucun point d'accroche vide
(aucun code mort) : sans `graphe-tuiles`, aucune chaîne n'est formée ; sans `graphe-asynchrone`, tout
est sur la file principale ; ce sont des formes justes, non des manques.

Ce que `graphe-L1` emploie de P1 et de P2 est fusionné (`frame-etages-en-marche`, `gpu-porte-image`,
`presentation-L1`). Le code attend la validation de ce design ; il ne part, comme tout P2 hors du
chemin de la première fenêtre, qu'après la porte de P1 (DEC-240, DEC-258), sauf décision du
mainteneur d'inscrire `graphe-L1` au chemin de la vue 3D.

## 15. Amendements

Aucun.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut :
- Date :
- Décision et remarques :
