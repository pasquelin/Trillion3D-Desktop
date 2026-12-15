# Design — Le graphe de rendu : passes déclarées, compilées une fois, enregistrées seulement quand elles changent (`render_graph`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | **VALIDÉ** le 2026-12-11 par le mainteneur (DEC-314) |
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
   temps. Ici, elles se partagent la mémoire sur les trois API, Mac compris ; le partage entre les
   fenêtres d'une même carte est proposé, sa contrepartie en temps de la carte mesurée (§13.4,
   question 2).
4. Sur les puces d'Apple, Unreal **ne garde jamais les résultats dans la mémoire rapide de la puce**
   (la « tuile »). Ici, les passes voisines qui le permettent sont fusionnées en une seule, et leurs
   images intermédiaires n'existent même pas en mémoire : moins de trafic, donc plus d'images par
   seconde, et un anticrénelage plus fin pour presque rien.
5. Unreal **éteint sa détection d'erreurs** dès que l'enregistrement est parallèle, c'est-à-dire par
   défaut. Ici, une passe ne peut pas nommer une image qu'elle n'a pas déclarée (le compilateur Rust
   le refuse), et la couche de la carte vérifie les synchronisations dans le jeu livré lui-même.

Toutes les techniques qui dépendent de la carte (les synchronisations au plus juste, la fusion en
tuile, le calcul en parallèle) passent par une **table remplie par mesure, machine par machine** :
l'étude la plus récente montre qu'une même technique gagne près d'un tiers de temps de la carte sur
deux cartes séparées et en fait **perdre 42 %** sur une carte intégrée (§3.11). Rien n'est présumé
gagnant.

**Ce qui revient au mainteneur** (§13.4) : huit choix, chacun avec ma recommandation, dont le plus
important est de laisser le graphe **réordonner les passes** pour baisser la mémoire (recommandé), et
de **partager la mémoire de travail entre les fenêtres** d'une même carte, sous réserve de la mesure
de son coût en temps (recommandé).

**Les lots** (§14) : dix lots. Le premier (`graphe-L1`) donne tout le socle : déclarer, compiler,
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
- **Les choix qui dépendent de la carte** (coupures au plus juste ou larges, fusion, portée du
  réservoir de mémoire) par une table de politique mesurée par carte, jamais présumés (DEC-148) ; les
  **historiques temporels** possédés par le graphe, pour partager leurs trous.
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
| Une image dont la forme du graphe ne change pas ne compile rien, n'alloue rien, et ne réenregistre que les passes changées : le coût processeur du graphe d'une image immobile, **tout compris** (empreintes, versions, rassemblement des bandes), est d'au plus **3 µs plus 30 ns par passe** sur la machine de mesure (9 µs pour 200 passes), contre la reconstruction complète d'Unreal | RDG-F1, RDG-F2, RDG-F15, §4.3 | B-GPU-9 `bench/graphe-rendu` (scénarios « immobile », « caméra seule », « un panneau ») ; C-5 ; essai `still_image_records_nothing_and_allocates_nothing` |
| Les transitoires partagent la mémoire sur Metal (Unreal : aucun partage, objets entiers seulement) : le pic de mémoire des transitoires est publié avec son **écart à la borne basse** (la somme des ressources vivantes à la pire passe) ; seuil proposé : **écart au plus 10 %** sur les graphes du banc, et l'écart à l'optimum exact mesuré par un placeur exact, hors du moteur | RDG-F5, EX-4, §7 | B-GPU-5 `bench/prep-gpu-alias` et `bench/graphe-rendu` (pic, borne basse, somme, optimum) |
| Fusion des passes en passes à phases avec cibles sans mémoire sur tout GPU à tuiles lu, Mac compris (Unreal : jamais sur Mac) ; fusion et asynchrone non exclusifs | RDG-F6, CL-4, CL-5, §17 | B-GPU-4 `bench/prep-gpu-tuiles` ; C-10 sur `cmp-*` (P3) |
| L'accès non déclaré est impossible à écrire en Rust sûr, et le contrôle des accès de la carte reste actif en enregistrement parallèle et en production (Unreal : détection éteinte par défaut) | RDG-F13, CL-13, EX-11 | essais `undeclared_resource_cannot_be_bound`, `verifier_runs_with_parallel_recording` (de `gpu.md`) |
| Le graphe réordonne les passes pour baisser le pic de mémoire et rapprocher les passes fusionnables (Unreal : l'ordre d'ajout, figé) | RDG-F12, Q-8, Q-13 | `bench/graphe-rendu` : pic de mémoire et temps GPU, ordre `declared` contre `memory` |

**C-10 et C-11.** Le graphe ne dessine aucun pixel ; il donne au renderer du temps et de la mémoire.
**C-10** : sur la machine de mesure, quatre leviers mesurés : la fusion en tuile (bande passante
retirée, B-GPU-4), le temps processeur du graphe ramené à presque rien quand la forme ne change pas
(B-GPU-9), les passes inchangées qui ne partent pas à la carte, et les synchronisations choisies par
mesure sur chaque carte (§3.11). **C-11** : la mémoire de travail partagée, l'alias des historiques
dans le temps (§3.10) et les cibles sans mémoire rendent abordables, à cadence égale, un anticrénelage
multiéchantillon résolu dans la tuile par une phase de calcul de tuile (§3.11) et des cibles
intermédiaires en précision plus haute ; c'est au renderer de s'en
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
| EX-14 ressources inutilisées sans effet | §3.6 : un usage que la réflexion de `shaders-et-pipelines.md` prouve inutilisé est dit et retiré des vies, sauf geste `keep_declared` ; un jeton seulement jamais résolu est dit, jamais retiré ; un jeton retiré qu'on lie rend l'indice neutre, compte, et recompile |
| EX-15 « mes entrées n'ont pas changé » | §3.13 : l'empreinte d'une passe ; la sortie gardée ; la bande gardée |

### Les treize questions

| Question | Réponse |
|----------|---------|
| Q-1 grain de réutilisation | Trois grains : la **forme compilée** du graphe entier d'une sortie (gardée tant que les déclarations ne changent pas, §3.7) ; la **bande** de chaque unité d'enregistrement (gardée tant que l'empreinte de sa passe ne change pas, §3.13) ; la **sortie gardée** d'une passe (la passe n'est pas soumise, §3.13) |
| Q-2 « une passe n'a pas changé » | Par une **empreinte** que la passe rend à chaque image (`PassRecord::stamp`, un `u64` lu en quelques nanosecondes) combinée aux **versions** des ressources qu'elle lit, propagées dans l'ordre compilé (§3.13) ; aucune mise en place n'est refaite |
| Q-3 file de commandes séparée ? | Non. Le découplage jeu/rendu vient des étages de `frame.md` (pas N+1, image N, carte N-1) ; le graphe de l'image tourne sur les workers de frame ; aucune fermeture n'est envoyée d'un fil à l'autre (§3.3) |
| Q-4 partage de mémoire sur Metal | Tas de placement (`gpu.md` §3.8), décalages choisis à la compilation, coupure `Alias` à la première passe de l'occupant suivant (§3.10) |
| Q-5 fusion sur Apple ; exclusive de l'asynchrone ? | Oui, fusion en passes à phases dès que `tile_based` est lu, dans le budget de tuile de l'appareil et sous la table de politique mesurée (§3.11) ; **non exclusives** : une attente ou un transfert vers une autre file coupe seulement la chaîne fusionnée à cet endroit ; la table mesurée arbitre (§3.12) |
| Q-6 déclarations à la main | La nature de la passe se déduit des usages (rendu s'il a une cible, copie s'il ne fait que copier, sinon calcul) ; les accès sans liaison (arguments indirects, sources de copie) sont des usages typés ; « ne jamais éliminer » disparaît (une passe qui écrit une ressource importée ou exportée est une racine ; un effet hors graphe s'exprime en important la ressource) ; la charge se mesure ; le mode d'accès externe n'existe pas (§3.6) |
| Q-7 ressources externes, mode externe | Les importations sont nécessaires (image de sortie, scène GPU, tampons à plages, image venue d'un autre processus) ; les historiques temporels deviennent des ressources du graphe à plusieurs couches (§3.10) ; le mode d'accès externe ne l'est pas : tout travail hors graphe passe par `submit_background` de `gpu.md`, avec ses accès déclarés (§3.6) |
| Q-8, Q-13 ordre des passes | Le graphe **réordonne** dans les contraintes de dépendance : ordre `memory` par défaut (pic de mémoire, puis fusion, puis nombre de coupures ; l'ordre de déclaration départage), avec des **ancres** que l'auteur pose sur les passes qu'il veut fixer ; `declared` en réglage et comme **ordre de référence** des essais (§3.8, §13.4 question 1) |
| Q-9 visibilité de profilage | Une portée de temps et un marqueur par passe (`gpu.md` §3.21), lus au point de service ; compteurs par image ; événements à l'abonnement ; graphe compilé lisible et exportable (§3.15, §9) |
| Q-10 placement Metal sûr | Ressources non suivies dans des tas de placement ; synchronisation par nos coupures (`Alias` : barrière de file en Metal 4, fence en Metal 3, `gpu.md` §3.9) ; le contrôle des alias de `gpu.md` en essai (§3.10) |
| Q-11 même déclaration pour lier et informer | Oui, et mieux : la déclaration rend des **jetons** ; seul un jeton donne l'indice de liaison que la passe pousse au shader ; liaison et information ne peuvent pas diverger (§3.6) |
| Q-12 fermetures et durée de vie | Le code d'une passe est un objet (`Box<dyn PassRecord>`) fait hors image, possédé par la forme compilée, `'static` et `Send + Sync` : aucune borne de taille, aucun pointeur pendant possible en Rust sûr ; les données d'une image s'atteignent par poignées (§3.6) |

### Ce que `gpu.md` §13.6 demande à ce design

| Demande | Réponse |
|---------|---------|
| transitoires placés dans des tas ; état des ressources d'allocation propre lu avant de les nommer | §3.10 ; §3.13 (une texture importée `AwaitingResidency` est lue par la texture neutre de la couche jusqu'au point de service ; un tampon en attente voit ses seules commandes sautées et comptées ; l'image n'est jamais perdue pour cela) |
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
une ressource **exportée et gardée**. La composition reste sur le chemin `compose` de `gpu.md` §3.20,
jouée par le fil de présentation avec la rotation tardive (`presentation.md` §3.11 point 4,
`editeur.md` §3.10 point 3) : le graphe exporte la vue, rien de plus. Quand la vue ne change pas, ses
passes ne partent pas (§3.13) ; un redimensionnement du trou reste dans la marge d'étendue sans recompiler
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
- **Son manifeste** porte `kind = "module"` dans `[package.metadata.t3dd]` et le bloc
  `[package.metadata.t3dd.module]` (`requires = ["gpu"]`, hôtes, plateformes, `active-by-default`),
  écrits par `graphe-L1`.

**Son nom, à côté du domaine `render`.** Le domaine `render` est réservé au module du rendu
(`commandes.md` §9.3, `renderer.md`). Le graphe ne peut pas en être un sous-domaine : `present` le
requiert sans le renderer (la mire de `examples/p2-fenetre`), si bien que ce sont deux modules. Il
prend donc son propre domaine, `render_graph`, de même nom que le module (la règle de `commandes.md`),
en un segment : ses commandes se lisent `render_graph.pass.list`, jamais `render.*`.

### 3.3 Fils, données et découplage (Q-3, EX-7)

Il n'y a **ni fil de rendu, ni file de commandes de rendu**. Ce que le moteur étudié fait passer
d'un fil à l'autre par des fermetures sous verrou passe ici par trois voies, chacune sans verrou :

| Ce qui passe | Par où | Quand |
|--------------|--------|-------|
| la forme du rendu (passes, ressources, importations) | une **contribution** (`PassSet`), déposée par son auteur dans une file bornée du module (`BoundedQueue` de `t3dd_collections`, places réservées à l'ouverture) | hors image, n'importe quel fil ; appliquée au point de service du module |
| les données d'une image (caméra, objets, réglages de vue) | la **publication par pas** de `frame.md` §3.9, lue par les passes à leur enregistrement ; les données de la carte par les tampons à plages (`RangeBuffer`) et l'anneau d'envoi | dans le lot d'image |
| les petites mises à jour de la carte demandées par le jeu | les modules qui les possèdent, à leur point de service (`gpu.md` §3.8, `submit_background`) | hors image |
| les données à téléverser pour une image (rôle 9 de la spec) | une passe de copie déclarée (`copy_to`), qui écrit ses octets par `PassContext::upload` directement dans l'anneau d'envoi, au moment de son enregistrement : aucune copie de plus, aucune règle de vie à tenir (contre CL-9) ; plusieurs écritures d'un même tampon dans une image sont permises, ordonnées par le graphe comme toute écriture (INV-6 du moteur étudié n'a plus de raison) ; les grosses données durables passent par un tampon à plages importé avec sa version | dans le lot d'image |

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
| Écran à haute cadence | 60 Hz : coût par image négligeable | 480 Hz (période de 2 083 µs) : le coût par image du graphe immobile, 3 µs plus 30 ns par passe, vaut 9 µs pour 200 passes, soit 0,43 % de la période | aucun travail par image ne dépend de la cadence |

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
`record_fault`) ; une passe dont l'enregistrement est en faute n'est plus gardée et se réenregistre à
l'image suivante ; si la fermeture atteint l'image de sortie, l'image est perdue
(`ExclusiveOutcome::EndRun` au nœud 4, `present` garde l'image d'avant à l'écran) et comptée ;
jamais un plantage, jamais une image à moitié faite présentée.

### 3.6 Déclarer : une passe, ses usages, ses jetons (EX-1, EX-11, EX-14, Q-6, Q-7, Q-11, Q-12)

Une contribution (`PassSet`) est faite **hors de l'image** par son auteur, avec un constructeur :

- **Ressources du graphe** : `texture(desc, name)`, `buffer(desc, name)` rendent la poignée d'une
  ressource **déclarée** dans le graphe (`DeclaredTexture`, `DeclaredBuffer`) ; leur taille peut être
  **relative à l'étendue de la sortie** (`Extent::OutputScaled { permille }`) : c'est ce qui permet de
  changer d'étendue sans recompiler (§3.9).
- **Historiques** : `history(name, desc, layers)` déclare une ressource **à plusieurs couches** que le
  graphe possède et fait tourner d'une image à l'autre (l'historique d'un anticrénelage temporel :
  `layers = 2`) ; la passe lit la couche d'avant par `previous(history)` et écrit la couche courante
  par `current(history)`. C'est le graphe, non l'auteur, qui la possède : c'est ce qui permet de
  placer d'autres transitoires dans ses trous (§3.10). Cette forme est tranchée **dès `graphe-L1`**,
  avant que le renderer ne s'écrive (§13.4, question 7) ; le partage des trous vient au lot
  `graphe-historiques`.
- **Importations** : une ressource de la carte qui vit hors du graphe (l'image de sortie de `present`,
  la scène de la carte, un tampon à plages, un ensemble de textures liées par indice, l'image d'un
  autre processus) entre par `import_texture`, `import_buffer` ou `import_set`, avec **l'usage avec
  lequel elle entre et celui avec lequel elle sort** (`Use`), et une **cellule de version**
  (`VersionCell`) que son possesseur publie ; une importation qui change d'une image en vol à l'autre
  (les images de sortie de `present`, une par image en vol) est une **importation variable**
  (`ImageVarying`) : une poignée par case d'image en vol, choisie par `PlanImageTask`.
  - **L'image de l'interface de l'éditeur**, quand `t3dd_ui` dessinera par la carte et que ses passes
    entreront dans le graphe : ses rectangles copiés (`editeur.md`, pas 1) arrivent par une importation
    versionnée ; l'éditeur monte sa version à chaque rectangle changé ; sans changement, les passes de
    l'interface sont sautées comme celles de la vue (§3.13). Aujourd'hui l'interface ne passe pas par
    le graphe : elle entre dans la composition du chemin `compose` (§3.17).
  - **Une importation dont le producteur disparaît** (l'image du processus du jeu lancé par « Jouer »,
    une surface partagée entre processus, T-EDI-1, `gpu.md` §3.19) : son possesseur passe la cellule de
    version à l'état **perdu** ; `PlanImageTask` lie alors la **texture neutre** de la couche à sa place
    (une poignée lue, aucune commande sautée), compte `import_lost` et émet
    `render_graph.import_lost` une fois ; l'image de l'éditeur continue, le panneau du jeu montre la
    texture neutre jusqu'à ce que la contribution soit retirée ou l'importation remplacée. Une panne du
    jeu ne touche donc jamais le graphe de l'éditeur (D11).
- **Exportations** : `export_texture(resource, use)` et `export_buffer(resource, use)` marquent une
  ressource du graphe qui sort vers un autre graphe ou vers le chemin `compose` de `present` (l'image
  de la vue de l'éditeur) ; une ressource exportée devient **gardée** (§3.10).
- **Passes** : `pass(name)` ouvre une déclaration ; chaque usage est une méthode **typée** qui rend un
  **jeton** :

| Méthode | Usage | Jeton |
|---------|-------|-------|
| `sample(tex, stage, range?)` | lecture filtrée par un shader, **à l'étage qui lit** (`ReadStage::Vertex`, `Fragment`, `Compute`) | `TextureRead` |
| `storage_read(res, stage)`, `storage_write(res, stage)`, `storage_rw(res, stage)` | lecture, écriture, ou les deux, non ordonnées, à l'étage qui y touche | `TextureRead`, `TextureWrite`, `TextureReadWrite`, `BufferRead`, `BufferWrite`, `BufferReadWrite` |
| `color(tex, load, store)`, `depth(tex, load, store, writes)` | cible de rendu | `TargetSlot` |
| `local_read(tex)` | lecture **au même pixel** d'une cible d'une passe d'avant (ce qui rend la fusion possible, §3.11) | `LocalRead` |
| `tile_dispatch(groups)` | une phase de **calcul dans la tuile** sur les cibles de la passe (§3.11) | `TilePhase` |
| `previous(history)`, `current(history)` | les deux couches d'un historique | `TextureRead`, `TextureWrite` |
| `indirect_args(buf)`, `vertex_or_index(buf)`, `copy_from(res)`, `copy_to(res)` | accès sans liaison | `BufferRead`, `CopySource`, `CopyDest` |
| `reads_set(set)` | lecture des textures d'un ensemble importé, nommées par indice depuis la scène de la carte | `SetRead` |
| `accel_read(accel)`, `accel_build(accel)` | structure d'accélération (T-GPU-17) | `AccelRead`, `AccelWrite` |

  La **nature** de la passe se déduit : rendu si elle a une cible, copie si elle n'a que des usages de
  copie, calcul sinon ; elle n'est jamais déclarée à part (contre CL-1). **L'étage de lecture** est dit
  par l'usage, si bien que la coupure n'attend que l'étage qui lit (une image lue par les seuls
  fragments n'arrête pas les sommets : 13 % de temps d'image en moins dans l'exemple de Khronos
  *Using pipeline barriers efficiently*, matériel non dit), ou l'étage large si la table des coupures
  de la carte le préfère (§3.11). Les **drapeaux** que l'auteur peut poser sont des propriétés, pas des
  corrections du graphe : `optional` (la passe peut être sautée à une image, §3.13), `async_candidate`
  (§3.12), `splittable(items)` (§3.13), `keeps_output` (la sortie gardée, §3.13), `anchor_after(name)`
  (une **ancre** d'ordre : la passe reste après celle nommée, sans arête de données, §3.8), et
  `full_write(token)` (l'écriture couvre toute la ressource, ce qui l'initialise après un alias,
  §3.14).

**Le jeton est la seule voie vers un indice.** Chaque jeton typé se convertit en un `UseToken` (un
type concret, aucun générique public, D14). À l'enregistrement, `PassContext::bind(token)` rend
le `BindIndex` (ou l'emplacement de cible, ou la plage de tampon) de la ressource **pour cette passe
et cette image** ; un jeton porte le rang de sa passe et ne résout que dans elle (une comparaison
d'entiers, en essai et en production). Il n'existe **aucune** autre fonction qui donne l'indice d'une
ressource du graphe : nommer une ressource non déclarée **ne s'écrit pas** en Rust sûr (EX-11,
RDG-F13). Ce qui échappe aux types — un indice lu par le shader dans un tampon de la carte — passe
par un **ensemble importé** déclaré en lecture (`reads_set`) ; et le contrôle des accès de `gpu.md`
§3.9, actif en production et après l'enregistrement parallèle, refuse toute commande qui nomme une
ressource non déclarée dans l'en-tête de sa bande (`undeclared_direct_access_is_skipped`). Le jeton
**est** la déclaration de liaison : liaison et information du graphe ne peuvent pas diverger (Q-11).

**Une déclaration non employée** (EX-14, RDG-F17). Deux voies, de force différente :

- **La preuve de la réflexion.** Quand `shaders-et-pipelines.md` donne la réflexion des pipelines
  qu'une passe déclare poser (§3.6, `PassDecl::pipeline`), la compilation compare : un usage lié au
  shader que **tous** ces pipelines disent inutilisé est **dit** (`render_graph.declared_unused`) et
  **retiré des vies et des dépendances**, sauf `keep_declared` (geste volontaire). Seule cette preuve
  retire.
- **L'observation.** Un jeton jamais résolu par l'enregistrement de la passe pendant
  `render_graph.unused.window_ms` est **dit seulement** : il peut servir dans un cas rare (un réglage,
  une branche). Avant la réflexion, c'est la seule voie, et rien n'est retiré.

**Un jeton retiré qu'on lie quand même** (la réflexion s'est trompée, ou le code de la passe a changé
sans que son pipeline change) : `bind` rend l'indice de la **texture neutre** (ou du tampon neutre) de
la couche, jamais un indice faux ; le refus est compté (`bind_of_removed`), dit une fois par
`render_graph.declared_unused` avec `removed_but_bound`, et la sortie est **recompilée** avec l'usage
rétabli et marqué conservé pour la vie du processus. L'image en cours est juste pour tout le reste ;
la passe a lu la ressource neutre une fois.

**Le code d'une passe** est un objet que l'auteur fournit avec la déclaration :

```rust
pub trait PassRecord: Send + Sync + 'static {
    /// The stamp of what the recording depends on besides the graph: equal stamps, same commands.
    /// Not written by the author: Stamp::ALWAYS, the pass records every image (§3.13).
    fn stamp(&self, image: &ImageFacts) -> Stamp { let _ = image; Stamp::ALWAYS }
    /// Records the commands of one unit (one item range of a splittable pass, or the whole pass).
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
```

Fait hors de l'image (une boîte par passe, à la contribution), possédé par la forme compilée, il ne
capture rien d'emprunté : ce qu'il lit à l'image, il l'atteint par une poignée (une donnée publiée,
un tampon à plages, un `WorkerLocal`) qu'il tient depuis sa création, comme un nœud de l'ordonnanceur
(`ordonnanceur.md` §4, `FrameTask`). Aucune borne de taille n'est nécessaire, aucun pointeur ne peut
pendre (Q-12) : c'est le compilateur Rust qui le garantit, non une règle d'auteur.

**Les pipelines d'une passe** (D6, C-3). Une passe déclare les pipelines qu'elle peut poser
(`PassDecl::pipeline(id)`). La forme compilée en tient la liste ; elle est donnée à
`shaders-et-pipelines.md` **au chargement** pour qu'ils soient préparés avant la fin du chargement
(demande S1, §13.6). Une recompilation du graphe ne crée **aucun** pipeline : elle ne fait que lire
leur état ; une passe dont un pipeline n'est pas prêt est sautée avec son groupe et comptée
(`gpu.pipeline_not_ready`), jamais une compilation en marche. Poser à l'enregistrement un pipeline non
déclaré est refusé par `PassContext` et compté (`undeclared_pipeline`).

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

**Les bandes gardées ne survivent pas à un changement de forme** (F7). Une bande porte les poignées
des ressources placées, les coupures et l'en-tête de **sa** forme : à l'échange, les bandes gardées de
l'ancienne forme sont rendues par sa case des bandes (`ImageTapesSlot` de l'ancienne forme, lâchée avec
elle au retour de son dernier graphe ; `gpu.md` amendement 48 ligne 1) et la première image de la
nouvelle forme enregistre tout. Une variante reprise (§3.9) repart elle aussi sans bandes gardées. Le
coût, une image d'enregistrement complet par changement de forme, est mesuré par `bench/graphe-rendu`
(scénario « recompilation »). Essai `kept_tapes_do_not_survive_a_new_form`.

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
   par le contributeur : le renderer avant, `present` en dernier pour sa copie), puis l'ordre de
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
   **Les ancres** (`anchor_after`) fixent une passe après une autre sans arête de données, dans les
   deux ordres : c'est le « squelette d'ordre explicite » qu'un moteur livré garde (Ubisoft, *Anvil
   Rendering Architecture*, REAC 2025), sans passer tout le graphe en `declared`. **L'ordre de
   référence** : `declared` est celui contre lequel les essais comparent les images ; une image qui
   change avec l'ordre est une faute de déclaration (essai `memory_and_declared_orders_give_the_same_image`,
   au pixel près sur le backend de référence).
   L'ordonnancement est **déterministe** : la même entrée donne toujours le même ordre. Il est sûr :
   les dépendances sont complètes, puisque tout accès est déclaré (§3.6) et que tout accès non
   déclaré est refusé à la soumission par `gpu.md`. Coût : O(P log P + A) pour P passes et A usages,
   à la compilation seulement. Le banc compare en plus un troisième critère, le regroupement par sorte
   de commande (copie, dessin, calcul), que Godot 4.3 emploie avec un gain d'images qu'il n'attribue
   pas à ce seul critère (*Rendering acyclic graph*, 16 février 2024) : retenu seulement s'il gagne.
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
  en place et la composition du chemin `compose` de `present` l'étire (une image ou deux au plus,
  comptées) ;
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
débogage reprend la variante sans compiler. Le nombre de variantes se mesure (`bench/graphe-rendu`,
scénario « allers et retours de niveaux » : compilations évitées contre mémoire du processeur tenue).

### 3.10 La mémoire des transitoires : placement compilé, partagé par appareil (EX-4, Q-4, Q-10, RDG-F3, RDG-F4, RDG-F5)

**Le placement** se fait à la compilation, par classe de tas que l'appareil exige (Direct3D 12 au
palier 1 : tampons, cibles, autres textures ; palier 2, Vulkan et Metal : une classe ; `gpu.md` §3.8).
Chaque transitoire a une taille et un alignement (lus par `gpu.md` : l'empreinte de sa description),
et un intervalle de vie (§3.8 étape 8). L'algorithme est le **placement « du plus gros au plus
petit »** sur les intervalles (Pisarchyk et Lee, *Efficient Memory Management for Deep Neural Net
Inference*, 2020 ; leur résumé annonce jusqu'à 11 % de mémoire en moins que l'état de l'art d'alors ;
l'article n'a pas été relu en entier, et rien ici ne suppose qu'il atteigne la borne basse) : les
ressources sont prises de la plus grosse à la plus petite ; chacune prend, parmi les trous alignés que
laissent les ressources déjà placées **dont la vie recoupe la sienne**, **le plus petit trou qui la
tient**, et sinon la place au-dessus de la plus haute. La taille du tas est le plus haut décalage
atteint ; la **borne basse** (la somme des tailles vivantes à la pire passe) est publiée à côté, avec
l'écart du placement à elle ; seuil proposé : **10 % au plus** sur les graphes du banc. Le banc mesure
aussi l'écart à l'optimum exact, calculé hors du moteur par un placeur exact (MiniMalloc, Google,
ASPLOS 2023, Apache-2.0 : un outil du banc, jamais une dépendance). Coût : O(R²) au pire pour R
transitoires, à la compilation seulement (R est de quelques centaines).

**Deux transitoires aliasées sur deux files.** Leurs vies sont disjointes dans l'ordre de leur file,
mais rien ne les ordonne entre files sans une attente : la règle des vies du §3.8 (étape 8) les étend
jusqu'au point de synchronisation de la file principale ; à défaut d'un tel point entre elles, le
placement **les sépare**. Essai `aliased_transients_on_two_queues_never_overlap_in_time` (le cas exact
corrigé dans un moteur ouvert, *Muyo*, PR 107).

**L'alias des historiques dans le temps** (C-11). Un historique à `n` couches (§3.6) n'a, à chaque
image, que deux couches vivantes sur une partie de l'image : la couche d'avant jusqu'à sa dernière
lecture, la couche courante depuis sa première écriture. Dans ces trous, le placement met d'autres
transitoires, et le placement **tourne d'une image à l'autre** avec la couche courante : la forme
compile `n` placements, un par rang de couche, et l'image prend celui de son rang (ses bandes gardées
sont tenues par rang, comme une importation variable, §6). Activision rapporte « plusieurs dizaines de
mégaoctets » gagnés ainsi, surtout aux très hautes définitions (*Task Graph Renderer at Activision*,
REAC 2023, matériel non dit) ; sur l'écran du mainteneur, de l'ordre de 4 112 × 2 658 pixels, un
historique en demi-précision à quatre canaux pèse 87 Mio par couche. L'API (`history`) est dans
`graphe-L1` ; les trous viennent au lot `graphe-historiques`.

**Les coupures d'alias.** Quand une ressource prend une plage qu'une autre a occupée, sa première
passe porte une coupure `Alias { before, after }` (§3.11) : barrière d'alias sous Direct3D 12,
barrière à disposition indéfinie sous Vulkan, barrière de file sous Metal 4 (ressources non suivies),
fence sous Metal 3 (`gpu.md` §3.9). Sous Metal, ce sont des **tas de placement**, que l'application
gère elle-même : Apple réserve la fonction qui rend une ressource « recouvrable » aux tas à allocation
automatique, renvoie aux tas de placement pour qui gère sa mémoire, et demande un événement ou une
barrière pour protéger les accès aux ressources aliasées (*makeAliasable()*, documentation Apple, page
lue en entier par l'étude du 2026-12-11) ; la sûreté vient donc entièrement de nos coupures.

**Ce qui vérifie un alias, et ce qui ne le vérifie pas** (F6). Le contrôle des alias de `gpu.md`
(`gpu.validate.aliases`) le vérifie **en essai**, pas dans le jeu livré : `gpu.md` P168 le dit, son
coût en production restant à mesurer (`bench/gpu-alias-controle`). En production, la sûreté d'un
alias repose sur la compilation : (1) chaque premier occupant d'une plage porte sa coupure `Alias`,
par construction, et la compilation refuse une forme où ce n'est pas le cas ; (2) le rejeu strict de
chaque forme compilée (§3.14) contre le modèle de Direct3D 12 et de Vulkan, en essai sur des graphes
tirés au hasard ; (3) la règle de première utilisation ci-dessous.

**La première utilisation d'une ressource aliasée l'initialise** (AMD, *RDNA Performance Guide*,
22 mars 2023 : une ressource placée doit être entièrement initialisée, par un effacement, un rejet ou
une copie, avant tout usage, sinon blocage ou corruption). La compilation exige que la première passe
d'un occupant de plage **écrive toute la ressource** : une cible avec l'action de chargement
« effacer » ou « ne rien garder », une copie entière, ou une écriture non ordonnée marquée
`full_write` ; sinon elle ajoute elle-même un `Discard` d'entrée (Vulkan : disposition indéfinie ;
Direct3D 12 : rejet ; Metal : action de chargement « ne rien garder ») si la première passe n'en lit
rien, et **refuse** la forme si la première passe lit le contenu (`render_graph.aliased_read_uninitialized`).
Essai `first_use_of_an_aliased_resource_initializes_it`.

**La mémoire commune à un appareil.** Le graphe d'une sortie **commence et finit sur la file
principale** (toute bifurcation part d'un point de la file principale de la même image et toute
jonction y revient avant la fin, §3.12). La file principale exécutant les soumissions dans l'ordre,
deux images d'un même appareil — deux images en vol d'une sortie, ou les images de deux sorties —
n'emploient jamais en même temps la mémoire de leurs transitoires, quand la première passe de chaque
occupant porte sa coupure d'alias depuis « tout ce qui précède ». Ce design tient donc **un seul
réservoir de transitoires par appareil** (`TransientArena`), dimensionné au plus grand pic des formes
compilées en place sur cet appareil, et non un par sortie ni un par image en vol. Avec l'éditeur ouvert
sur cinq fenêtres, la mémoire des transitoires est celle de la plus gourmande, non la somme
(§13.4 question 2).

**Son coût en temps de la carte, chiffré.** La coupure d'entrée de chaque premier occupant d'une
image attend « tout ce qui précède » sur la file : elle empêche la carte de commencer cette passe
pendant que la fin de l'image d'avant (ou de l'autre sortie) s'exécute encore. C'est le cas que
mesure l'étude *Blade* (Malyshau, juillet 2026) : entre 16 passes de calcul **indépendantes**, retirer
15 barrières inutiles baisse la durée de la carte de 29,3 % sur une RTX 5070 et de 32,3 % sur une
RX 7900 XT ; mais sur une carte intégrée (Radeon 780M), la durée **monte de 42,4 %** à 32 passes ; et
aucun effet n'est établi sur des passes dépendantes. Une barrière de plus entre deux images n'a donc
pas un coût connu d'avance : sur une carte séparée, jusqu'à de l'ordre de 30 % de la durée des
passes qu'elle sépare quand elles auraient pu se recouvrir ; sur une carte intégrée, possiblement un
gain. **Le banc tranche** : `bench/graphe-rendu` (scénario « réservoir ») compare un réservoir par
appareil à un réservoir **par image en vol** (sans coupure d'entrée entre deux images), temps de la
carte et pic de mémoire, sur la machine de mesure ; le réglage `render_graph.arena.scope` (`device`,
`image`) prend la forme qui gagne, par appareil, par la même table de politique que les coupures
(§3.11). Défaut : `device` (la mémoire d'abord), à confirmer par le banc (§13.4 question 2).

**Quand le réservoir change, les bandes gardées qui le nomment tombent.** Le réservoir change de
taille (une forme plus gourmande, `render_graph.memory.trim`, la pression `critical`) : ses ressources
placées sont refaites à leurs nouveaux décalages, donc avec de nouvelles poignées. Règle : chaque forme
tient la **génération du réservoir** sur laquelle elle a été placée ; au point de service qui installe
un réservoir neuf, toute forme de l'appareil est replacée (sans recompiler : ses intervalles et ses
décalages relatifs ne changent pas), sa génération montée, et ses bandes gardées rendues ; la première
image qui suit les réenregistre. L'ancien réservoir est retiré par `gpu.md` §3.12 après le compteur
des images qui l'emploient encore. Essai `arena_change_drops_the_kept_tapes_of_its_forms` (faute
posée : une bande gardée d'une génération passée soumise ; le contrôle des accès la refuse par une
poignée périmée et l'essai tombe).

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
d'état par ressource n'existe sur le chemin de l'image (T-GPU-9, R2). L'étude *Blade* (juillet 2026)
appuie ce choix avec réserve : elle compare une couche sans suivi à une couche qui suit chaque
ressource, mais écrit elle-même que l'écart de coût « ne peut pas être attribué au suivi seul » (la
validation, la forme des barrières et la machinerie des commandes diffèrent aussi) ; elle laisse au
moteur l'alias, l'usage entre files et les arêtes arbitraires, ce que ce design fait.

**Des coupures au plus juste, ou larges : une table mesurée par carte** (DEC-148). La même étude
montre que retirer les barrières inutiles gagne près d'un tiers sur deux cartes séparées et **perd
42,4 %** sur une carte intégrée AMD (chiffres ci-dessus, §3.10). Les coupures ne sont donc pas
présumées « au plus juste » partout. Le réglage `render_graph.cuts.mode` vaut `auto` : la **table de
politique** de l'appareil (`MeasuredPolicy`, la même que l'asynchrone et la fusion) dit, pour cette
carte, `precise` (les coupures au besoin, les étages de lecture du §3.6) ou `coarse` (une coupure
« tout avant tout » à chaque frontière de passe, comme la couche de *Blade*) ; la commande
`render_graph.cuts.measure` joue les deux sur la forme en place, en travail de fond, et écrit le
résultat ; une carte jamais mesurée prend `precise` (le cas que les deux cartes séparées et l'exemple
de Khronos donnent gagnant), et le statut dit « non mesuré ». La forme `coarse` reste juste par
construction ; elle ne change que le recouvrement.

**Sous Metal, le suivi du pilote coupé** (nos tas de placement ont des ressources non suivies) : la
même étude rapporte qu'une option qui coupe le suivi du pilote sous Metal a coûté cher aux passes
**dépendantes**. C'est un risque suivi (§13.2) : `bench/prep-gpu-barrieres` (B-GPU-2, `gpu.md`)
compare nos coupures au suivi du pilote Metal 3 sur une chaîne dépendante, avant que la table de
Metal ne soit remplie.

**Les barrières fractionnées** (début et fin séparés) ne sont pas employées : le contrat de `gpu.md`
n'en a pas, Metal ne les connaît pas, et la place des coupures du côté de la passe qui attend laisse
déjà travailler tout ce qui est entre les deux passes. Elles reviennent par amendement de `gpu.md` si
`bench/graphe-rendu` montre, sous Direct3D 12 ou Vulkan, un gain au-delà du bruit (§11).

**Les chaînes fusionnées** (T-GPU-8, MUST quand `tile_based` est lu ; `render_graph.fusion.mode`).
La fusion **n'est pas toujours gagnante** : Arm écrit qu'elle retarde le début du travail des
fragments, charge davantage les caches, peut couper l'élimination des tuiles vides, et que des
fabricants la coupent dans leurs pilotes pour d'anciennes puces (*Vulkan subpasses: the good, the bad
and the ugly*, 6 novembre 2025) ; Apple documente que la carte peut commencer les sommets d'une passe
pendant que les fragments de la précédente finissent, recouvrement qu'une fusion supprime. Elle passe
donc, elle aussi, par la **table de politique** de l'appareil : `fusion.mode = auto` fusionne sur une
carte à tuiles que la table ne dit pas perdante (B-GPU-4 la remplit sur la machine de mesure ;
`render_graph.fusion.measure` ailleurs). Sur l'ordre trouvé, des passes de rendu **voisines** forment
une chaîne quand :

- elles ont les mêmes cibles (couleurs, profondeur), la même étendue, le même nombre d'échantillons et
  de vues (« vues » au pluriel : une passe multivue pour un casque, T-XR-1, fusionne avec une passe
  du même nombre de vues) ;
- la chaîne tient dans le **budget de tuile** de l'appareil : un nombre de cibles et un nombre de
  bits par pixel au plus, lus de la carte quand l'API les donne (demande G3 à `gpu.md`, §13.6) ; pour
  ordre de grandeur, Arm donne sur Mali au plus 8 cibles et 128 bits par pixel (256 sur des puces
  récentes), un format plus gros doublant le nombre de tuiles (exemple Khronos *Subpasses*,
  Mali-G76) ; sans valeur lue, la règle prudente est celle de Vulkan : une seule cible multiéchantillon
  n'est relue que si l'appareil le dit ;
- toute lecture d'une cible d'une passe d'avant de la chaîne est une `local_read` (au même pixel) ;
- aucune n'écrit hors de ses cibles une ressource qu'une autre de la chaîne lit (une écriture non
  ordonnée lue plus loin coupe la chaîne, comme dans le moteur étudié) ;
- aucune attente ni transfert de file n'est nécessaire entre elles (§3.12) ;
- la capacité de l'appareil porte ce que la chaîne mêle (une passe à rayons et une passe à mesh ne
  partagent pas une passe de rendu sous Metal, `gpu.md` §3.18) ;
- **sous Vulkan**, la lecture locale du rendu dynamique est au cœur de Vulkan 1.4, mais le cœur
  n'exige que les ressources de stockage et les cibles de couleur à un échantillon ; la lecture d'une
  profondeur ou d'une cible multiéchantillon dépend de deux propriétés de l'appareil
  (`dynamicRenderingLocalReadDepthStencilAttachments`, `dynamicRenderingLocalReadMultisampledAttachments`,
  page de référence Khronos de `VK_KHR_dynamic_rendering_local_read`, lue le 2026-12-11), que la
  compilation lit ; et la lecture locale **ne garantit pas** la mémoire de tuile (« peut être gardée
  dans la mémoire de tuile ou dans des caches », Arm, *Framebuffer fetch in Vulkan*, 30 janvier 2024) :
  là où `VK_EXT_shader_tile_image` est offert, c'est lui qui est pris, parce qu'il la garantit ; sinon
  la lecture locale, sous la table de politique.

**Une phase de calcul dans la tuile** (Apple). Une chaîne peut contenir une phase `tile_dispatch`
(§3.6) : un shader de tuile, fonction de calcul qui s'exécute dans la passe de rendu et lit et écrit la
mémoire de tuile, avec un bloc d'image qui persiste entre les dessins et les lancements (Apple,
*Tailor your apps for Apple GPUs and tile-based deferred rendering*). C'est la voie de la **résolution
multiéchantillon sur mesure** dans la tuile (un meilleur filtre que la moyenne fixe, C-11), de
l'éclairage par tuile et de la transparence sans ordre, sans aller-retour avec la mémoire. Sous Vulkan
et Direct3D 12, il n'y a pas d'équivalent garanti : la phase devient une passe de calcul séparée
après la chaîne (même résultat, bande passante payée), dit par la table des chemins. Demande G4 à
`gpu.md` (une commande de phase de tuile dans la bande, réalisée sous Metal), lot `graphe-tuiles`.

Une chaîne devient **une passe de rendu à phases** (`RenderPassDesc` à phases, `next_phase`, `gpu.md`
§3.16) : la première passe ouvre la passe de rendu et porte les coupures d'entrée de toute la chaîne,
chaque passe suivante commence par `next_phase`, la dernière ferme et porte les coupures de sortie.
Une cible qui ne vit que dans la chaîne (aucune lecture ni exportation après elle) devient une **cible
transitoire** (`TextureUsage::TRANSIENT` : sans mémoire sous Metal, allouée paresseusement sous
Vulkan, rejetée en fin de passe sous Direct3D 12) et **sort du placement** : elle ne coûte aucun
octet. C'est là que se gagne la bande passante sur Apple (lecture et écriture de la tuile vers la
mémoire évitées, documentation Apple, *Tailor your apps for Apple GPUs and tile-based deferred
rendering* ; et *MTLStorageMode.memoryless* : « les ressources sans mémoire emploient la mémoire de
tuile, n'existent que le temps d'une passe », et la plupart des passes n'ont pas à garder leur
profondeur ni leurs cibles multiéchantillon, lu le 2026-12-11) et sous Vulkan par la voie ci-dessus.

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
la passe (`gpu.md` §3.10, « une passe de rendu découpée sur plusieurs bandes » ; Metal 4 le prévoit,
Apple, *Understanding the Metal 4 core API*) ; une passe inchangée de la chaîne garde sa bande.
**Réserve** : Activision écrit que couper ainsi une longue passe sur plusieurs tampons de commandes
« n'était pas viable » sur une carte à tuiles (une pénalité de performance, REAC 2023, matériel non
dit). B-GPU-4 mesure donc un scénario « longue passe coupée en 1, 2, 4, 8 bandes » sur la machine de
mesure ; la règle de coupe d'une passe `splittable` (§3.13) prend sur une carte à tuiles le nombre de
bandes que le banc montre sans perte (au besoin, une seule).

**Les passes de calcul et de copie voisines dans un seul encodeur, sous Metal 4.** Metal 4 réunit
calcul, copie et construction d'accélération dans un même encodeur (Apple, *Understanding the Metal 4
core API*). La compilation marque les suites de passes voisines de calcul et de copie, sur une même
file, sans phase de rendu entre elles, comme **un groupe d'encodeur** ; leurs coupures deviennent des
barrières internes à l'encodeur. L'en-tête de chaque bande porte ce marquage ; c'est `gpu.md` qui
encode (demande G5, §13.6). L'étude *Blade* rapporte, sous Metal sur une Apple M3, un coût processeur
de 68 à 85 µs pour 16 passes avec un encodeur par passe, sans isoler la part de l'encodeur : le gain
est un candidat de banc (`bench/gpu-enregistrement`), pris s'il gagne au-delà du bruit.

### 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, RDG-F12)

**Jamais présumé** (T-GPU-3, R3, B-GPU-3). Une passe marquée `async_candidate` part sur la file
`Compute` seulement si la **table de politique** de l'appareil (`MeasuredPolicy`, la même que pour les
coupures et la fusion, §3.11) le dit pour cette paire de passes et l'appareil lu ; la table est remplie **par mesure** : la commande `render_graph.async.measure` joue une paire de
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
à poser une dépendance artificielle (contre RDG-F12). Les passes asynchrones restent courtes devant
celles qu'elles recouvrent, pour ne jamais faire attendre la file principale (NVIDIA, *Advanced API
Performance: Async Compute and Overlap*) : la mesure d'une paire le voit.

**Pas de recouvrement d'une image à l'autre** (un écart voulu, §13.1). NVIDIA cite le recouvrement
du post-traitement de l'image N avec le début de l'image N+1 comme un gain possible fort, quand on peut
présenter depuis la file de calcul. Ce design l'écarte : le graphe finit joint, parce que la mémoire
commune d'un appareil (§3.10) et la reprise des bandes par image (`gpu.md` amendement 47) en dépendent.
Sous Metal, l'asynchrone est replié de toute façon (B-GPU-3). Le gain perdu n'est pas chiffré ; la
question se rouvre si B-GPU-3, ou une machine de mesure à file de calcul réelle, montre un gain.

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
   - **sauter** (premier passage, dans l'ordre) : une passe `keeps_output` dont l'empreinte et les
     versions lues n'ont pas changé depuis sa dernière exécution, et dont la sortie gardée est
     toujours valide ; ou une passe `optional` que son auteur éteint pour cette image (`ImageFacts`),
     avec son groupe ;
   - **sauter** (second passage, **en arrière**, de la dernière passe à la première) : une passe qui
     n'écrit ni importation ni exportation et dont **tous les consommateurs sont sautés** est sautée à
     son tour. Ainsi une vue gardée et inchangée ne soumet **aucune** de ses passes : ni la passe qui
     écrit son image, ni la profondeur, l'éclairage ou le culling qui ne servent qu'à elle. Coût : une
     seconde boucle sur les passes et leurs consommateurs, sans allocation (les listes de
     consommateurs sont des tables de la forme). Essai `unchanged_view_submits_none_of_its_passes` ;
   - **reprendre la bande gardée** : empreinte inchangée et bande gardée présente (pour une passe qui
     nomme une importation variable ou une couche d'historique, la bande gardée **de cette case** :
     une bande par case d'image en vol ou par rang de couche, §6) ;
   - **enregistrer** : tout le reste ; l'unité entre au plan de `RecordPassesTask`.
   **Une importation qui attend sa résidence** (`AwaitingResidency`, ressource d'allocation propre,
   `gpu.md` §3.8 et §13.6) ne fait sauter aucune passe : une **texture** est lue par la texture neutre
   de la couche, que la vue tient jusqu'au point de service qui la rend prête ; un **tampon** ne peut
   pas avoir de vue en attente, et les seules commandes qui le nomment sont sautées par la couche et
   comptées (`gpu.not_resident_yet`) ; le reste de la passe s'exécute. L'image est présentée ; une
   image est redemandée au point de service où la ressource est prête (`gpu.md`, `request_all`).
   Compté par `render_graph.status` (`not_resident_yet`). Essai
   `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image`.
4. **Rien n'est dû** : si aucune passe n'est à soumettre (tout est sauté), la liste de l'image ne
   porte que la bande de tête des blocs de l'image ; la composition, elle, est jouée par le fil de
   présentation sur le chemin `compose` de `gpu.md` §3.20 (§3.17), qui relit les sorties gardées.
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
nombre n'est écrit par l'auteur ; sur une carte à tuiles, le nombre d'unités d'une passe de rendu est
borné par ce que B-GPU-4 montre sans perte (§3.11). Une unité inchangée garde sa bande comme une
passe.

**Ce que coûte une image immobile mais demandée** (un panneau de l'éditeur a changé, la vue non) :
`PlanImageTask` (P empreintes, A versions, le passage en arrière), aucun enregistrement, le
rassemblement des bandes gardées, l'encodage de la seule bande de tête, la soumission ; et côté carte,
**aucune passe de la vue** : elle est sautée avec tout ce qui ne sert qu'à elle, son image gardée est
relue par la composition du chemin `compose`.

### 3.14 Validation (EX-6, EX-10, EX-11, RDG-F7, RDG-F8, RDG-F13, RDG-F18)

**À la compilation, toujours** (elle ne coûte rien à l'image) : cycle ; lecture avant production
(refus) ; sortie jamais lue (dite, passe retirée) ; importation dont l'usage d'entrée contredit la
première passe (refus, `render_graph.import_mismatch`) ; exportation jamais écrite (refus) ; jeton
d'une autre passe (refus) ; passe facultative sans repli (refus) ; ressource trop grande pour le budget
lu (refus, `render_graph.memory_over_budget`) ; première utilisation d'une ressource aliasée qui lit
son contenu (refus, `render_graph.aliased_read_uninitialized`, §3.10) ; forme qui ne commence pas et
ne finit pas sur la file principale (refus, §3.10) ; premier occupant d'une plage sans coupure
`Alias` (refus : une faute du compilateur lui-même, vue en essai) ; et, en essai, **le rejeu de la forme compilée contre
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
  elle) ; lus au point de service par le module, dans un anneau réservé qui couvre
  `render_graph.stats.history_ms` ; le nombre de places de l'anneau est cette durée divisée par la
  période de la plus rapide des sorties (la cadence de l'écran, lue), relu quand elle change ; c'est
  l'horodatage par effet que demande T-EFX-24.
- **Par image** : les compteurs (passes enregistrées, gardées, sautées par raison, unités, mots
  enregistrés, temps processeur des trois nœuds du graphe) écrits dans une table réservée par
  `PlanImageTask` et `GatherTapesTask`, sans allocation, lus par commande.
- **Par compilation** : la durée, les passes, les ressources, le pic et sa borne basse, les chaînes,
  les coupures par sorte, les éliminations, les déclarations non employées.
- **Événements** (`render_graph.compiled`, `render_graph.compile_failed`, `render_graph.pass_skipped`,
  `render_graph.variant_reused`, `render_graph.declared_unused`, `render_graph.import_lost`) : émis seulement quand un abonné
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
2. y contribue sa part : l'importation variable de ses images de sortie, et sa passe de copie de la
   mire (l'exemple `p2-fenetre`) ; **la composition n'est pas une passe du graphe** : elle reste sur le
   chemin `compose` de `gpu.md` §3.20, jouée par le fil de présentation au moment de présenter, avec
   la rotation tardive de la reprojection (`presentation.md` §3.11 point 4, `editeur.md` §3.10 point 3),
   et lit les exportations du graphe ;
3. donne ses crochets (`OutputHooks` : sa tête, son nœud du verrou, son nœud de l'avis) ;
4. reçoit la forme liée à son point de service et la dépose (`add_stage`), ou la remplace
   (`replace_graph`, demande F1).

La reprise d'une faute de la liste des bandes reste celle de `gpu.md` amendement 48 et de
`presentation.md` amendement 23 ligne 5 : le premier nœud de l'image qui touche la case est ici
`GatherTapesTask`, qui la prend par `take_for_new_image`.

**La vue 3D de l'éditeur** (`editeur.md` §3.10, pas 10). Le renderer contribue, à la sortie de la
fenêtre de l'éditeur, les passes d'une vue dont la cible est une texture du graphe **exportée** à la
taille du trou (`Extent::Explicit`, sous la capacité de la sortie : un trou qui change de taille ne
recompile rien, §3.9) et marquée `keeps_output`. **Le graphe exporte la vue, rien de plus** : son
exportation dit l'usage dans lequel elle sort (lue par les fragments) ; la composition du chemin
`compose` de `present`, sur le fil de présentation, la pose dans le trou, **sur la carte, sans copie**
(DEC-039, T-GPU-4), avec les rectangles de l'interface (`editeur.md` §3.10 points 2 et 3) ; l'ordre
entre l'écriture de la vue et sa lecture par la composition est celui de la file principale (la
composition est soumise après l'image), et le contrôle des accès de `gpu.md` le vérifie. Quand seule
l'interface change, les passes de la vue sont **sautées**, avec tout ce qui ne sert qu'à elle
(§3.13) : aucun travail de la carte pour la vue. Le contributeur de la vue et sa forme sont à `renderer.md` ; ce design donne tout ce qu'elle
demande dès `graphe-L1`.

### 3.18 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (WebGPU, chemin 2 de l'export) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| partage de mémoire des transitoires (tas de placement) | ressources placées, barrière d'alias ; palier 1 : trois classes de tas | liaison de mémoire à un décalage, barrière à disposition indéfinie | tas de placement, ressources non suivies, barrière de file (Metal 4) ou fence (Metal 3) | réalisation de console (`gpu.md` §3.23) | aucun tas : réemploi d'objets entiers de même description | une ressource placée par transitoire, sans recouvrement (`render_graph.alias.mode = off`) | Metal : mesuré ici (B-GPU-5) ; autres : conçus sans être mesurés |
| fusion à phases, cibles sans mémoire, dans le budget de tuile, sous la table mesurée | passes de rendu séparées (pas de relecture locale), contenu rejeté ; GPU à tuiles sous Windows ARM lu par l'architecture | `VK_EXT_shader_tile_image` (tuile garantie) si offert, sinon lecture locale du rendu dynamique (Vulkan 1.4 ; profondeur et multiéchantillon selon deux propriétés lues), mémoire allouée paresseusement | mélange programmable, blocs d'image, cibles sans mémoire | réalisation de console | aucune : passes séparées | passes séparées, cibles en mémoire | Metal : mesuré ici (B-GPU-4) ; Vulkan à tuiles : conçu sans être mesuré ; D3D12 : sans gain attendu, passes séparées |
| phase de calcul dans la tuile (`tile_dispatch`) | passe de calcul après la chaîne | passe de calcul après la chaîne | shader de tuile dans la passe de rendu (demande G4) | réalisation de console | passe de calcul séparée | passe de calcul séparée | Metal : à mesurer ici ; autres : repli, conçu |
| coupures au plus juste ou larges (`cuts.mode`, table mesurée) | barrières renforcées, étages lus ou globales | `synchronization2`, étages lus ou barrière globale | barrière de file aux étages lus ou à tous | réalisation de console | ordre implicite de l'API | `precise` sans mesure | Metal : à mesurer ici ; autres : conçus sans être mesurés |
| passes de calcul et de copie voisines dans un encodeur | listes inchangées | inchangé | un encodeur de calcul de Metal 4 pour le groupe, barrières internes (demande G5) | réalisation de console | sans objet | un encodeur par passe | Metal 4 : à mesurer ici (`bench/gpu-enregistrement`) |
| réservoir de transitoires par appareil ou par image en vol (`arena.scope`) | les deux | les deux | les deux | réalisation de console | sans objet (pas de tas) | `device` | à mesurer ici (`bench/graphe-rendu`) ; autres : conçus |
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
unité à enregistrer ; les jetons typés se convertissent en un type concret (`UseToken`) par une
méthode, jamais par un paramètre générique.

```rust
// t3dd_render_graph — outputs (module state; off the image)
pub struct RenderGraphs { /* per device: TransientArena and its generation, MeasuredPolicy; per output: contributions, shape key, in-place form, kept variants */ }
pub struct RenderOutputId(u32);                                   // with a generation; stale ids refused (render_graph.unknown_output)
pub struct OutputDesc {
    pub name: NameKey,
    pub access: ImageAccess,                                       // gpu.md amendment 47: the gate of the image; never an Arc<GpuDevice>
    pub tapes: ImageTapesSlot,                                     // gpu.md amendment 47 line 4
    pub images_in_flight: u32,
    pub extent: Extent2d,                                          // read each image through OutputExtent
    pub guard_band_permille: u32,                                  // present.reprojection.guard_band_permille when on, else 0
    pub views: u32,                                                // 1, or the views of a headset (T-XR-1)
}
pub struct OutputHooks { pub head: Vec<NodeSpec>, pub before_submit: Option<NodeSpec>, pub after_submit: Vec<NodeSpec> }
impl RenderGraphs {
    pub fn open_output(&mut self, desc: OutputDesc, hooks: OutputHooks) -> Result<RenderOutputId, RenderGraphError>;
    pub fn close_output(&mut self, output: RenderOutputId) -> Result<(), RenderGraphError>;
    pub fn take_ready_graph(&mut self, output: RenderOutputId) -> Option<BoundGraph>;   // present deposits or replaces it
    pub fn extent_handle(&self, output: RenderOutputId) -> Result<OutputExtent, RenderGraphError>;
    pub fn image_blocks(&self, output: RenderOutputId) -> Result<ImageBlocks, RenderGraphError>;
}
pub struct OutputExtent { /* one atomic word: width and height, written by its owner any time, read by PlanImageTask */ }
pub struct ContributionSink { /* clone of the module's bounded queue: Send + Sync; deposits never wait */ }
impl ContributionSink {
    pub fn deposit(&self, output: RenderOutputId, set: PassSet) -> Result<(), PassSet>;  // full: the set comes back (render_graph.contribution_queue_full)
    pub fn withdraw(&self, output: RenderOutputId, contribution: ContributionId) -> Result<(), ContributionId>;
}

// declaring (off the image)
pub struct PassSet { /* contribution id and rank, resources, histories, imports, exports, image blocks, passes */ }
pub struct PassSetBuilder { /* allocates freely: off the image */ }
pub struct DeclaredTexture(u32);  pub struct DeclaredBuffer(u32);  pub struct DeclaredSet(u32);
pub struct DeclaredAccel(u32);    pub struct DeclaredHistory(u32);
pub enum DeclaredResource { Texture(DeclaredTexture), Buffer(DeclaredBuffer) }
pub enum Extent { Explicit(Extent3d), OutputScaled { permille: u32 }, OutputFixed(Extent3d) }
pub struct ImageVarying { /* one TextureId (or BufferId) per image in flight, picked by the image's region */ }
pub enum ReadStage { Vertex, Fragment, Compute, Any }
pub enum Use { Sampled(ReadStage), StorageRead(ReadStage), StorageWrite(ReadStage), StorageReadWrite(ReadStage),
               Color, DepthRead, DepthWrite, LocalRead, CopySource, CopyDest, IndirectArgs, VertexIndex,
               AccelRead, AccelWrite, Present, Undefined }
pub struct ImageBlockId(u16);
pub struct VersionCell { /* an AtomicU64 shared with the owner: the content version it publishes; one value means lost */ }
impl VersionCell { pub fn new() -> Self; pub fn publish(&self, version: u64); pub fn mark_lost(&self); }
pub enum ImportedTexture { Fixed { texture: TextureId, version: VersionCell }, Varying(ImageVarying) }
pub enum ImportedBuffer  { Fixed { buffer: BufferId, version: VersionCell }, Varying(ImageVarying) }
impl PassSetBuilder {
    pub fn new(contribution: ContributionId, rank: u16) -> Self;
    pub fn texture(&mut self, name: NameKey, desc: &DeclaredTextureDesc) -> DeclaredTexture;   // desc.extent: Extent
    pub fn buffer(&mut self, name: NameKey, desc: &DeclaredBufferDesc) -> DeclaredBuffer;
    pub fn history(&mut self, name: NameKey, desc: &DeclaredTextureDesc, layers: u8) -> DeclaredHistory;   // owned by the graph, rotated each image
    pub fn import_texture(&mut self, name: NameKey, from: ImportedTexture, enter: Use, leave: Use) -> DeclaredTexture;
    pub fn import_buffer(&mut self, name: NameKey, from: ImportedBuffer, enter: Use, leave: Use) -> DeclaredBuffer;
    pub fn import_set(&mut self, name: NameKey, set: BindlessSet, version: VersionCell) -> DeclaredSet;
    pub fn export_texture(&mut self, resource: DeclaredTexture, leave: Use) -> Result<(), RenderGraphError>;
    pub fn export_buffer(&mut self, resource: DeclaredBuffer, leave: Use) -> Result<(), RenderGraphError>;
    pub fn image_block(&mut self, name: NameKey, bytes: u32) -> ImageBlockId;
    pub fn pass(&mut self, name: NameKey, record: Box<dyn PassRecord>) -> PassDecl<'_>;
    pub fn finish(self) -> Result<PassSet, RenderGraphError>;
}
pub struct PassDecl<'b> { /* the pass being declared */ }
impl PassDecl<'_> {
    pub fn sample(&mut self, tex: DeclaredTexture, stage: ReadStage, range: Option<SubresourceRange>) -> TextureRead;
    pub fn storage_read(&mut self, tex: DeclaredTexture, stage: ReadStage) -> TextureRead;
    pub fn storage_write(&mut self, tex: DeclaredTexture, stage: ReadStage) -> TextureWrite;
    pub fn storage_rw(&mut self, tex: DeclaredTexture, stage: ReadStage) -> TextureReadWrite;
    pub fn storage_read_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferRead;
    pub fn storage_write_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferWrite;
    pub fn storage_rw_buffer(&mut self, buf: DeclaredBuffer, stage: ReadStage) -> BufferReadWrite;
    pub fn color(&mut self, tex: DeclaredTexture, load: LoadAction, store: StoreAction) -> TargetSlot;
    pub fn depth(&mut self, tex: DeclaredTexture, load: LoadAction, store: StoreAction, writes: bool) -> TargetSlot;
    pub fn local_read(&mut self, tex: DeclaredTexture) -> LocalRead;
    pub fn tile_dispatch(&mut self, groups: [u32; 2]) -> TilePhase;           // Metal tile shaders; elsewhere a compute pass after the chain
    pub fn previous(&mut self, history: DeclaredHistory, stage: ReadStage) -> TextureRead;
    pub fn current(&mut self, history: DeclaredHistory) -> TextureWrite;
    pub fn indirect_args(&mut self, buf: DeclaredBuffer) -> BufferRead;
    pub fn vertex_or_index(&mut self, buf: DeclaredBuffer) -> BufferRead;
    pub fn copy_from(&mut self, res: DeclaredResource) -> CopySource;
    pub fn copy_to(&mut self, res: DeclaredResource) -> CopyDest;
    pub fn reads_set(&mut self, set: DeclaredSet, stage: ReadStage) -> SetRead;
    pub fn accel_read(&mut self, accel: DeclaredAccel, stage: ReadStage) -> AccelRead;
    pub fn accel_build(&mut self, accel: DeclaredAccel) -> AccelWrite;
    pub fn pipeline(&mut self, pipeline: PipelineId) -> &mut Self;           // every pipeline the pass may set (D6, C-3)
    pub fn optional(&mut self) -> &mut Self;
    pub fn async_candidate(&mut self) -> &mut Self;
    pub fn splittable(&mut self, items: u32) -> &mut Self;
    pub fn keeps_output(&mut self) -> &mut Self;
    pub fn anchor_after(&mut self, pass: NameKey) -> &mut Self;              // order anchor, no data edge
    pub fn concurrent_writes(&mut self, with: NameKey) -> &mut Self;         // two writers of disjoint parts: no edge, no cut
    pub fn full_write(&mut self, token: UseToken) -> &mut Self;              // the write covers the whole resource: it initializes an aliased one
    pub fn keep_declared(&mut self, token: UseToken) -> &mut Self;
}
// tokens: Copy; each carries the rank of its pass and resolves only inside it; each has fn token(self) -> UseToken
pub struct UseToken(u32);
pub struct TextureRead(u32); pub struct TextureWrite(u32); pub struct TextureReadWrite(u32);
pub struct BufferRead(u32);  pub struct BufferWrite(u32);  pub struct BufferReadWrite(u32);
pub struct TargetSlot(u32);  pub struct LocalRead(u32);    pub struct TilePhase(u32);
pub struct CopySource(u32);  pub struct CopyDest(u32);     pub struct SetRead(u32);
pub struct AccelRead(u32);   pub struct AccelWrite(u32);

// recording (hot path: concrete types, no allocation)
pub trait PassRecord: Send + Sync + 'static {
    /// Not written: Stamp::ALWAYS, the pass records every image (the safe default, counted).
    fn stamp(&self, image: &ImageFacts) -> Stamp { let _ = image; Stamp::ALWAYS }
    fn record(&self, ctx: &mut PassContext<'_>, items: core::ops::Range<u32>) -> Result<(), RecordFault>;
}
pub struct Stamp(pub u64);                                          // Stamp::ALWAYS: records every image
pub struct ImageFacts { /* image number, output extent, region, case of image in flight, history layer, the published step it reads; read only */ }
pub struct PassContext<'r> { /* the PassRecorder of gpu.md, the resolved table of this pass and image, the image blocks, the declared pipelines */ }
impl PassContext<'_> {
    pub fn recorder(&mut self) -> &mut PassRecorder<'_>;           // gpu.md §4; the cuts and the header are already set
    pub fn bind(&self, token: UseToken) -> BindIndex;              // the only way to an index of a graph resource; a removed token gives the neutral index, counted, and recompiles (§3.6)
    pub fn range(&self, token: BufferRead) -> BufferRange;
    pub fn set_pipeline(&mut self, pipeline: PipelineId) -> Result<(), RenderGraphError>;   // refused if not declared by the pass (render_graph.undeclared_pipeline)
    pub fn upload(&mut self, to: CopyDest, bytes: usize, write: &mut dyn FnMut(&mut UploadBytes<'_>)) -> Result<(), RenderGraphError>;  // per-image bytes into the upload ring, copied by the pass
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
pub struct CompiledRenderGraph { /* order, queues, chains, encoder groups, cuts per boundary, placement and arena generation, record plan, tables */ }
pub enum PolicyChoice { Measured { gain_permille: i32 }, Forced, Unmeasured }
pub struct MeasuredPolicy { /* per device: cuts (precise | coarse), fusion (per chain shape), async (per pass-name pair), arena scope (device | image): each a PolicyChoice and its date */ }

pub enum RenderGraphError { /* each with its code, render_graph.* */ }
```

`NameKey`, `ErrorCode`, `define_handle!` viennent de `core.md` ; `NodeSpec`, `BoundGraph`,
`FrameTask`, `ExclusiveTask`, `BlockOutput` d'`ordonnanceur.md` ; `ImageAccess`, `ImageTapesSlot`,
`PassRecorder`, `UploadBytes`, `SyncCut`, `TextureId`, `BufferId`, `PipelineId`, `BindIndex`,
`BufferRange`, `Extent2d` de `gpu.md` ; `OutputBoard` de `frame.md`. **`present` ne donne jamais
l'appareil** : il donne sa porte de l'image (`gpu.md` amendement 47 ligne 2) ; le module monte la
référence de l'appareil seulement le temps de créer ses objets, au point de service, et la lâche avant
d'en sortir.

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
| mesure d'une table de politique (asynchrone, coupures, fusion, réservoir) | travail de fond (`job`) | hors image, à la commande ou à la première ouverture d'un appareil jamais mesuré, si `render_graph.policy.measure_on_first_open` | soumission de fond de `gpu.md` ; la table s'écrit au point de service, une recompilation suit |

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
| table des bandes gardées | une place par unité **et par case d'image en vol** pour les unités qui nomment une importation variable, **et par rang de couche** pour celles qui touchent un historique, une par unité sinon (`ImageTapesSlot::new(access, kept_places)`, le rang devenant `unité × cases + case`) | `gpu.md` amendement 47 |
| placements des historiques (§3.10) | un décalage par ressource et par rang de couche | `PlanImageTask` |
| listes de consommateurs (passage en arrière, §3.13) | 4 octets par arête | `PlanImageTask` |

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
| D6 | oui, pour sa part | Chaque passe déclare ses pipelines (`PassDecl::pipeline`) ; chaque forme en donne la liste à `shaders-et-pipelines.md`, qui les prépare **au chargement** (demande S1) ; une recompilation du graphe ne crée aucun pipeline, elle lit leur état ; une passe dont un pipeline n'est pas prêt est sautée avec son groupe et comptée (`gpu.pipeline_not_ready`) ; un pipeline non déclaré est refusé à l'enregistrement | essais `pipeline_not_ready_skips_its_group`, `recompiling_the_graph_compiles_no_pipeline` (le compteur de C-3 de `gpu.md` ne bouge pas pendant cent recompilations) |
| D7 | oui | Le graphe ne connaît ni objets ni draw : une passe enregistre des dessins indirects écrits par la carte (`gpu.md` §3.15) ; le découpage d'une passe longue est par tranches d'éléments, pas par objet | revue ; `bench/graphe-rendu` (nombre de commandes par passe indépendant du nombre d'objets) |
| D8 | oui | Barrières, vies, alias, fusion et asynchrone déduits de la déclaration ; aucune coupure écrite par un auteur ; accès non déclaré impossible en Rust sûr, et refusé à la soumission en production | essais `cuts_are_derived_never_written`, `undeclared_resource_cannot_be_bound`, `strict_replay_accepts_every_compiled_form` ; `gpu.md` `verifier_runs_with_parallel_recording` |
| D9 | non | Sans objet : aucune logique de jeu, aucun script | — |
| D10 | oui | Une contribution changée recompile en fond et remplace le graphe en place, sans fermer de fenêtre ni attendre une image ; le rechargement d'un module contributeur retire et redépose sa contribution | essai `module_reload_recompiles_in_place` |
| D11 | oui, pour sa part | L'image du processus du jeu entre dans le graphe de l'éditeur comme une importation d'un autre processus (T-EDI-1) ; quand ce processus tombe, son possesseur marque la cellule de version perdue et le graphe lit la texture neutre à sa place, sans sauter une passe ni perdre une image (§3.6) ; le graphe du jeu, lui, vit dans son processus | essai `a_lost_import_from_another_process_reads_the_neutral_texture` |
| D12 | non | Sans objet : le rendu relatif à la caméra est au renderer ; le bloc de la caméra porte ce qu'il y met | — |
| D13 | non | Sans objet : aucune lecture de fichier ; la seule écriture de fichier (exportation d'une ressource, du graphe) est un travail de fond | — |
| D14 | oui | Une crate, aucun générique public entre crates, un seul trait objet appelé une fois par unité | `tools/check.sh` (contrôle des génériques publics) ; C-1 |
| D15 | oui | Aucune image n'attend une compilation ; une étendue qui change sous la capacité ne recompile rien ; une faute de passe perd au plus une image, l'image d'avant restant à l'écran ; le bloc de la caméra verrouillé juste avant la soumission | essais `extent_change_under_capacity_never_recompiles`, `a_refused_tape_loses_one_image_at_most` ; C-6 et C-7 par `bench/pacing` et `bench/latence` |
| D16 | oui | Forme gardée ; bandes gardées ; passes à sortie gardée sautées, avec tout ce qui ne sert qu'à elles (passage en arrière) ; aucune image demandée par le graphe sans contribution changée | essai `still_image_records_nothing_and_allocates_nothing` ; C-5 par `bench/scene-immobile-gpu` et `bench/graphe-rendu` |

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
| RDG-F17 ressources déclarées inutilement | dites, et retirées sur la preuve de la réflexion (§3.6) | `declared_unused_is_reported_and_dropped`, `binding_a_removed_token_gives_the_neutral_index_and_recompiles` |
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
| T-GPU-4 un seul appareil pour la scène et l'interface | MUST | oui | la vue de l'éditeur rendue par le graphe de la sortie de sa fenêtre et composée par le chemin `compose`, sur le même appareil (§3.17) | mesuré ici au pas 10 de l'éditeur |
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
| T-GPU-15 un appareil par GPU, second GPU | SHOULD | pour sa part | un graphe par sortie et par appareil ; une contribution qui nomme une ressource d'un autre appareil est refusée par son nom ; le passage d'un appareil à l'autre est une importation d'allocation exportable (`gpu.md` §3.19), jamais une passe qui franchit deux appareils (§3.4) | bloqué (B-GPU-10 exige deux GPU) |
| T-EDI-1 « Jouer » dans un processus enfant, image par surface partagée | MUST (chantier) | pour sa part | l'image du jeu est une importation d'un autre processus, perdue sans dommage (§3.6, D11) | conçu ; mesuré avec `prep-editeur-image-partagee` |
| T-EDI-6 une surface et un rythme par fenêtre, aucun rendu au repos | MUST (chantier) | pour sa part | une sortie et un graphe par fenêtre ; aucune image demandée par le graphe sans contribution changée ; la mémoire de travail commune aux fenêtres d'une carte (§3.10) | mesuré ici avec l'éditeur (`bench/editeur-au-repos`) |
| T-XR-1 « vues » au pluriel, T-XR-5 reprojection de rotation | MUST, SHOULD (chantier) | pour sa part | `OutputDesc::views` ; une sortie de casque (`SurfaceTarget::Runtime` de `gpu.md`) est une sortie comme une autre ; la fusion ne mêle que des passes du même nombre de vues ; la marge de bord vaut pour la reprojection d'un casque comme d'un écran (§3.9) | conçu sans être mesuré (simulateur du runtime) |
| T-XR-6 regard et mains jamais journalisés | MUST (chantier) | sans objet ici | le graphe ne lit ni ne journalise aucune donnée de suivi ; un bloc de l'image qui en porte n'est jamais exporté par `render_graph.resource.export` sans l'accord de `xr` | — |

Toute technique MUST du chantier est appliquée ou renvoyée à son design ; aucun écart.

### État de l'art

Lu le 2026-12-11, par l'architecte et par l'étude de recherche du même jour (DEC-313 : toujours
vérifier sur internet la meilleure technique). Chaque chiffre porte son matériel quand la source le
donne ; aucun n'est une mesure de ce moteur.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Retirer les barrières inutiles, sans suivi par ressource ; **mais** une perte sur carte intégrée | Malyshau, *Global Pass Barriers Without Per-Resource RHI Tracking: A Cross-Vendor Study with Blade*, arXiv 2607.26506, 29 juillet 2026, https://arxiv.org/abs/2607.26506 : entre 16 passes de calcul indépendantes, durée de la carte −29,3 % (RTX 5070) et −32,3 % (RX 7900 XT) ; passes de rendu indépendantes −32,4 % et −7,3 % ; **+42,4 %** sur une Radeon 780M (carte intégrée) à 32 passes ; aucun effet établi sur des chaînes dépendantes ; l'écart de coût avec une couche qui suit chaque ressource « ne peut pas être attribué au suivi seul » ; sous Metal, la question n'est pas tranchée | moins de temps de la carte là où la mesure le montre | oui, **sous une table mesurée par carte** (`cuts.mode`, §3.11) : la règle des cartes séparées n'est jamais imposée à une carte intégrée | `render_graph.cuts.measure` ; B-GPU-2 |
| L'étage de lecture précis dans une barrière | Khronos, *Using pipeline barriers efficiently* (exemple), https://docs.vulkan.org/samples/latest/samples/performance/pipeline_barriers/README.html : −13 % de temps d'image en passant l'étage de destination des sommets aux fragments (matériel non dit) | temps de la carte | oui : `ReadStage` dans chaque usage (§3.6), sous la même table (une carte qui préfère les barrières larges les prend) | `bench/graphe-rendu` |
| Compilation du graphe mise en cache tant que le rendu ne change pas | Unity, *What's new in Core RP 17* (Unity 6), https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/whats-new-17.html : le graphe n'est recompilé que quand le rendu diffère de l'image d'avant | moins de temps processeur par image | **dépassée** : la page ne dit rien de la déclaration ; d'après l'API publique de Unity, la déclaration se refait à chaque image (une inférence, non écrite sur cette page) ; ici la déclaration ne se refait pas et les bandes sont gardées | B-GPU-9 |
| Graphe reconstruit à chaque image, mais très vite | *myth-engine*, `docs/architecture/render-graph.md` de son dépôt, https://github.com/panxinmiao/myth/blob/main/docs/architecture/render-graph.md : « la compilation complète par image ne prend qu'environ **1,6 µs** dans des scènes complexes » | — | **dépassée** : ce chiffre ne couvre que la compilation, l'enregistrement des commandes étant refait à chaque image, ce qui coûte bien plus ; ici la compilation par image vaut **zéro**, et le coût total du graphe immobile, enregistrement compris, est de **3 µs plus 30 ns par passe** (§12) ; la comparaison juste se fait au banc, sur le temps total du graphe et de l'enregistrement | `bench/graphe-rendu` (scénario « immobile demandée ») |
| Graphe de rendu Vulkan avec fusion en sous-passes, cibles transitoires, alias d'images entières, et réordonnancement pour le recouvrement | Granite (H.-K. Arntzen), *Render graphs and Vulkan — a deep dive*, 15 août 2017, https://themaister.net/blog/2017/08/15/render-graphs-and-vulkan-a-deep-dive/ : fusion des passes voisines aux dépendances « par région » ; cible transitoire sans mémoire sur tuiles ; alias d'objets entiers de même taille et format, historiques exclus ; réordonnancement pour le recouvrement, les candidates à la fusion en premier | bande passante, mémoire | **dépassée** : ici l'alias est au niveau de la mémoire (tailles et formats différents), les historiques ont leurs trous partagés (§3.10), et la fusion passe par une table mesurée | B-GPU-4, B-GPU-5 |
| Fusion automatique des passes de rendu en une passe native sur GPU à tuiles | Unity, *Optimize a render graph* (URP 6), https://docs.unity.com/en-us/engine/6000.0/manual/render-pipelines/universal-render-pipeline/customizing-urp/render-graph/optimize | bande passante retirée | oui, avec en plus les cibles sans mémoire, la phase de calcul dans la tuile, et sans exclure l'asynchrone | B-GPU-4 |
| La fusion peut faire perdre ; budget de tuile ; tuile non garantie par la lecture locale | Arm, *Vulkan subpasses: the good, the bad and the ugly*, 6 novembre 2025, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/vulkan-subpasses-the-good-the-bad-and-the-ugly ; Arm, *Framebuffer fetch in Vulkan*, 30 janvier 2024, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/framebuffer-fetch-in-vulkan ; Khronos, exemple *Subpasses* (Mali-G76), https://docs.vulkan.org/samples/latest/samples/performance/subpasses/README.html | éviter une perte | oui : table mesurée de la fusion, budget de tuile lu (G3), `VK_EXT_shader_tile_image` là où il garantit la tuile (§3.11) | B-GPU-4 ; `render_graph.fusion.measure` |
| Lecture locale au pixel dans le rendu dynamique, au cœur de Vulkan 1.4 | Khronos, page de référence `VK_KHR_dynamic_rendering_local_read`, https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_dynamic_rendering_local_read.html (lue le 2026-12-11 : « promue à Vulkan 1.4 » ; le cœur n'exige que les ressources de stockage et les cibles de couleur à un échantillon) | fusion sous Vulkan sans objets de passe de rendu | oui, avec les deux propriétés lues (§3.11) | conçu sans être mesuré |
| Calcul dans la tuile : shaders de tuile, blocs d'image, cibles sans mémoire | Apple, *Tailor your apps for Apple GPUs and tile-based deferred rendering*, https://developer.apple.com/documentation/metal/tailor-your-apps-for-apple-gpus-and-tile-based-deferred-rendering ; Apple, *MTLStorageMode.memoryless*, https://developer.apple.com/documentation/metal/mtlstoragemode/memoryless (lue le 2026-12-11) | bande passante et mémoire retirées ; résolution multiéchantillon sur mesure dans la tuile (C-11) | oui : phase `tile_dispatch` (§3.11, demande G4) | à mesurer ici |
| Alias des historiques dans le temps | Birtwistle, Durand, *Task Graph Renderer at Activision*, REAC, juin 2023, https://enginearchitecture.org/downloads/reac2023_task_graph_renderer.pdf : « plusieurs dizaines de mégaoctets », surtout aux très hautes définitions (matériel non dit) ; la même source juge non viable, sur carte à tuiles, de couper une longue passe en plusieurs tampons | mémoire, donc des historiques plus fins à mémoire égale (C-11) | oui : `history` dès `graphe-L1`, trous au lot `graphe-historiques` (§3.10) ; la coupe des longues passes mesurée par B-GPU-4 (§3.11) | `bench/graphe-rendu` |
| Squelette d'ordre explicite plutôt qu'un ordre entièrement libre | Lopez, Bouchard, *Anvil Rendering Architecture*, REAC 2025, https://enginearchitecture.org/downloads/REAC_2025_Anvil.pdf : ordre de base explicite, passes ajoutées par dépendance, ordres asynchrones par plateforme ; l'ordre guidé par les données pose des « défis de stabilité » | stabilité de l'ordre | oui : ancres `anchor_after` et `declared` comme ordre de référence des essais (§3.8) | `memory_and_declared_orders_give_the_same_image` |
| Ordonnanceur de graphe qui pèse barrières, mémoire, ordre d'entrée et changements de file | AMD, *Introducing AMD Render Pipeline Shaders SDK*, GPUOpen, 15 décembre 2022, https://gpuopen.com/learn/rps_1_0/ (aucun chiffre dans l'article) | pic de mémoire plus bas | oui, en forme : ordre `memory` et `declared` (§3.8) ; la bibliothèque (C++, Direct3D 12 et Vulkan, sans Metal) n'est pas reprise (§10) | `bench/graphe-rendu` |
| Tri par niveaux et regroupement par sorte de commande | Godot, *Rendering acyclic graph*, 16 février 2024, https://godotengine.org/article/rendering-acyclic-graph/ : 5 à 15 % de temps d'image en moins sur des scènes chargées en post-traitement (RTX 3090 Ti, 1920 × 1080), sans attribuer le gain au seul regroupement ; le graphe sous 1 % du temps processeur | temps de la carte | à mesurer : critère du banc, retenu s'il gagne (§3.8) | `bench/graphe-rendu` |
| Placement d'offsets « du plus gros au plus petit » sur des intervalles de vie | Pisarchyk, Lee, *Efficient Memory Management for Deep Neural Net Inference*, arXiv:2001.03288, 2020, https://arxiv.org/abs/2001.03288 : jusqu'à 11 % de mémoire en moins que l'état de l'art d'alors (résumé ; article non relu en entier) | pic de mémoire proche de la borne basse | oui, avec le plus petit trou qui tient (§3.10) ; écart à la borne basse publié, seuil 10 % | `bench/graphe-rendu` |
| Placeur exact de mémoire statique | MiniMalloc, Google, ASPLOS 2023, https://github.com/google/minimalloc (Apache-2.0) | mesurer l'écart de notre placement à l'optimum | oui, **comme outil du banc** seulement, jamais une dépendance | `bench/graphe-rendu` |
| Initialiser une ressource placée à sa première utilisation | AMD, *RDNA Performance Guide*, 22 mars 2023, https://gpuopen.com/learn/rdna-performance-guide/ : sinon blocage ou corruption | justesse | oui : règle de première utilisation (§3.10) | `first_use_of_an_aliased_resource_initializes_it` |
| Alias et files multiples : vies disjointes sur deux files, course | moteur ouvert *Muyo*, PR 107, https://github.com/v3c70r/Muyo/pull/107 | justesse | oui : règle et essai (§3.10) | `aliased_transients_on_two_queues_never_overlap_in_time` |
| Recouvrement d'une image à l'autre par le calcul asynchrone | NVIDIA, *Advanced API Performance: Async Compute and Overlap*, https://developer.nvidia.com/blog/advanced-api-performance-async-compute-and-overlap | temps de la carte, là où l'on présente depuis la file de calcul | **non** : écart voulu (§3.12, §13.1), rouvert si B-GPU-3 gagne | B-GPU-3 |
| Encodeur de calcul unifié de Metal 4 ; passe de rendu suspendue et reprise sur plusieurs tampons | Apple, *Understanding the Metal 4 core API*, https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api | temps processeur de l'encodage | oui : groupes d'encodeur (§3.11, demande G5), pris s'ils gagnent | `bench/gpu-enregistrement` |
| Recouvrement de mémoire réservé aux tas automatiques sous Metal ; tas de placement gérés par l'application | Apple, *makeAliasable()*, https://developer.apple.com/documentation/metal/mtlresource/makealiasable() (page lue en entier par l'étude du 2026-12-11) | partage de mémoire sûr sous Metal | oui : tas de placement et nos coupures (§3.10) | B-GPU-5 |
| Graphes de rendu déclaratifs en Rust, forme à affectation unique | *myth-engine* (même source que plus haut) | — | non : reconstruit à l'image, sans bandes gardées ni fusion en tuile ; une notion confirmée (vies précises) | — |
| Retour du pilote sur la fusion effective | Khronos, `VK_EXT_subpass_merge_feedback` | diagnostic | plus tard : ce design n'emploie pas d'objets de passe de rendu | — |

**Ce que la mesure faite ici vaut** : seulement pour la machine de mesure (Metal, M2 Max) ; les chemins
Vulkan et Direct3D 12 sont conçus sans être mesurés (DEC-148). Les tables de politique sont par carte :
ce qui gagne sur une carte n'est jamais présumé sur une autre.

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
| `render_graph.resource.export` | `output`, `resource`, `path`, `format` (`png`, `exr`, `raw`) | le chemin écrit | compile en fond une **variante de capture** de la forme en place : une passe de copie vers l'anneau de lecture de `gpu.md`, juste après le dernier écrivain de la ressource (sa vie s'étend jusqu'à elle dans cette variante seulement) ; la variante sert à une image, la lecture se fait sans attente, le fichier s'écrit en travail de fond, puis la forme d'avant revient (variante gardée, sans recompiler) ; les bandes gardées repartent à chaque changement de forme (§3.7) : deux images enregistrées en entier, comptées | non (un fichier neuf) | `job.*` |
| `render_graph.memory.get` | `output?` | le réservoir et ses classes de tas : taille, pic, borne basse, ressources par plage | lecture | non | — |
| `render_graph.timing.read` | `output`, `images?` (défaut : toutes celles de l'anneau) | temps de la carte par passe et temps processeur des trois nœuds, par image | lecture | non | — |
| `render_graph.stats.read` | `output` | compteurs par image et par compilation (§3.15) | lecture | non | — |
| `render_graph.policy.list` | `device?` | la table de politique de chaque appareil : coupures, fusion par forme de chaîne, paires asynchrones, portée du réservoir ; pour chaque ligne le choix, le gain ou la perte, la date, « non mesuré » | lecture | non | — |
| `render_graph.async.measure` | `output`, `pass_a`, `pass_b`, `images?` | gain ou perte mesuré | joue la paire ensemble et séparée en travail de fond, écrit le résultat dans la table | non (une ligne de table ; l'ancienne gardée par `undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.cuts.measure` | `output`, `images?` | gain ou perte de `precise` contre `coarse` | joue la forme en place sous les deux, en travail de fond, et écrit la table | non (`undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.fusion.measure` | `output`, `chain?`, `images?` | gain ou perte de chaque chaîne fusionnée contre ses passes séparées | idem | non (`undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.arena.measure` | `device`, `images?` | temps de la carte et pic de mémoire d'un réservoir par appareil contre un par image en vol | idem | non (`undo`) | `render_graph.policy_measured`, `job.*` |
| `render_graph.policy.set` | `device`, `kind` (`cuts`, `fusion`, `async`, `arena`), `key?` (paire de passes, forme de chaîne), `choice` (`measured` ou la valeur forcée) | — | force une ligne de la table (le choix de la mesure revient par `measured`) | non (`undo`) | `render_graph.compiled` (la forme change) |
| `render_graph.cache.clear` | `output?` | les variantes rendues | lâche les variantes gardées (et leurs tas) | oui, mémoire gardée seulement, aucune donnée : marque « ne peut pas être annulée » de DEC-270, rien à défaire (une variante se recompile au besoin) | — |
| `render_graph.memory.trim` | — | octets rendus | rend les tas de transitoires au-delà du pic en place | non | — |

**États lus sans commande propre** : les réglages par `setting.get` ; les événements par
`event.subscribe` (`render_graph.compiled`, `compile_failed`, `pass_skipped`, `variant_reused`,
`declared_unused`, `pass_state_changed`, `policy_measured`, `import_lost`).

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
| `render_graph.cuts.mode` | choix `auto`, `precise`, `coarse` | `auto` : la table de politique ; une carte non mesurée prend `precise` ; *Blade* 2026 (gain sur deux cartes séparées, perte sur une intégrée) | — | — | global | immédiat (recompilation) | — |
| `render_graph.arena.scope` | choix `auto`, `device`, `image` | `auto` : la table de politique ; non mesuré, `device` ; raisonnement (§3.10), à mesurer | — | — | global | au point de service suivant (le réservoir est refait, les bandes gardées de ses formes repartent) | — |
| `render_graph.policy.measure_on_first_open` | booléen | `false` ; raisonnement : une mesure de fond ne part pas sans qu'on la demande ; l'éditeur la propose à l'ouverture d'une carte jamais mesurée | — | — | utilisateur | immédiat | — |
| `render_graph.extent.headroom_permille` | entier | 125 ; raisonnement : une fenêtre qu'on agrandit d'un huitième ne recompile pas ; à mesurer (`bench/graphe-rendu`, recompilations sur un glissé) | 0 à 1 000 | ‰ | projet, utilisateur | à la compilation suivante | — |
| `render_graph.extent.shrink_after_ms` | entier | 2 000 ; raisonnement : au-delà d'un geste de redimensionnement | 0 à 600 000 | ms | utilisateur | immédiat | — |
| `render_graph.cache.variants` | entier | 4 ; raisonnement : un niveau, une vue, un débogage, une capture ; à mesurer (`bench/graphe-rendu`, scénario « allers et retours de niveaux » : compilations évitées contre mémoire tenue) | 0 à 64 | nombre | global | immédiat | — |
| `render_graph.memory.warn_permille` | entier | 250 ; raisonnement : des transitoires au-delà du quart du budget lu laissent peu à la scène | 1 à 1 000 | ‰ du budget de la carte | global | à la compilation suivante | — |
| `render_graph.memory.release_after_ms` | entier | 5 000 ; raisonnement : éviter de rendre puis recréer un tas pendant un changement de vue | 0 à 600 000 | ms | global | immédiat | — |
| `render_graph.kept.enabled` | booléen | `true` ; D16 | — | — | global | immédiat | — |
| `render_graph.skip_unchanged` | booléen | `true` ; D16 | — | — | global | immédiat | — |
| `render_graph.record.split` | booléen | `true` ; raisonnement (§3.13) | — | — | global | immédiat | — |
| `render_graph.unused.window_ms` | entier | 2 000 ; raisonnement : au-delà d'un geste et d'un changement de vue ; une durée, quelle que soit la cadence de l'écran | 100 à 600 000 | ms | global | immédiat | — |
| `render_graph.stats.history_ms` | entier | 2 000 ; raisonnement : deux secondes de temps par passe ; le nombre de places de l'anneau est cette durée divisée par la période de la plus rapide des sorties, lue (§3.15) | 100 à 60 000 | ms | global | au point de service suivant (anneau refait hors image) | — |
| `render_graph.timing.per_pass` | booléen | `true` ; T-EFX-24 ; coût mesuré par B-GPU-11 | — | — | global | à la compilation suivante | — |
| `render_graph.events.per_pass` | booléen | `false` ; raisonnement : un événement regroupé par point de service suffit | — | — | session | immédiat | — |
| `render_graph.contribution_queue` | entier | 64 ; raisonnement : un éditeur qui rouvre sa disposition dépose une demi-douzaine de contributions par fenêtre | 4 à 4 096 | places | global | rechargement (module) | — |
| `render_graph.compile.retry_after_ms` *(amendement 3, brouillon, point 9)* | entier | 20 ; raisonnement : une place de la réserve des travaux, ou une case d'une vie finie, se libère à la fin d'un travail ; au pire une à deux images de 60 Hz de plus avec l'ancienne forme ; à mesurer si un banc remplit la réserve | 1 à 10 000 | ms | global | immédiat (la prochaine échéance) | — |
| `render_graph.limits.passes` | entier | 4 096 ; raisonnement : dix fois un graphe de rendu complet | 16 à 65 535 | passes | global | à la compilation suivante | — |
| `render_graph.limits.resources` | entier | 16 384 ; raisonnement | 16 à 1 048 575 | ressources | global | à la compilation suivante | — |
| `render_graph.debug.serial` | booléen | `false` | — | — | session | immédiat (recompilation) | — |
| `render_graph.debug.no_alias` | texte (filtre de noms) | vide | 256 octets | — | session | immédiat (recompilation) | — |
| `render_graph.debug.extend` | texte (filtre de noms) | vide | 256 octets | — | session | immédiat (recompilation) | — |
| `render_graph.debug.fill` | booléen | `false` | — | — | session | immédiat (recompilation) | — |
| `render_graph.debug.fill_value` | entier | `0xFF00FF00` ; raisonnement : un magenta opaque reconnaissable | 0 à 2³² − 1 | motif | session | immédiat | — |

Aucune valeur n'est par niveau de rendu : les niveaux changent les passes (leurs contributions), non
le graphe. `render_graph.async.min_gain_permille` n'existe pas : un gain au-delà du bruit suffit
(DEC-130), et le bruit est la règle commune des bancs (DEC-103).

**Le lot qui déclare chaque réglage** (chaque réglage naît dans le lot qui le lit) :

| Lot | Réglages |
|-----|----------|
| `graphe-L1` | `order`, `alias.mode`, `cuts.mode`, `arena.scope`, `policy.measure_on_first_open`, `extent.headroom_permille`, `extent.shrink_after_ms`, `memory.warn_permille`, `memory.release_after_ms`, `kept.enabled`, `skip_unchanged`, `record.split`, `unused.window_ms`, `stats.history_ms`, `timing.per_pass`, `contribution_queue`, `limits.passes`, `limits.resources` |
| `graphe-tuiles` | `fusion.mode` |
| `graphe-politiques` | `async.mode` |
| `graphe-diagnostic` | `events.per_pass`, `debug.serial`, `debug.no_alias`, `debug.extend`, `debug.fill`, `debug.fill_value` |
| `graphe-variantes` | `cache.variants` |
| `graphe-compilation-de-fond` *(amendement 3, brouillon)* | `compile.retry_after_ms` |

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

**Aucune dépendance externe neuve.** Le placeur exact MiniMalloc (Apache-2.0) ne sert qu'au banc
`bench/graphe-rendu`, lancé comme un outil à part sur des graphes exportés en fichier : il n'entre ni
dans le moteur ni dans `Cargo.lock` ; s'il devait être lié, sa licence et sa chaîne se contrôleraient à
ce lot. `t3dd_render_graph` dépend de crates du dépôt seulement :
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
| Coupures au plus juste partout, sans table | la règle qui gagne sur les cartes séparées | *Blade* (2026) : +42,4 % de durée sur une carte intégrée AMD ; DEC-148 demande les cartes intégrées à égalité |
| Fusion toujours dès que `tile_based` est lu | la puce est faite pour | Arm (2025) : la fusion peut perdre (début des fragments retardé, caches, élimination des tuiles vides) ; la table mesurée décide |
| Historiques importés par le renderer | plus simple | leurs trous ne se partagent pas ; des dizaines de mégaoctets perdus aux hautes définitions (Activision, 2023) |
| Recouvrement d'une image à l'autre par l'asynchrone | un gain possible fort (NVIDIA) | il casse la mémoire commune d'un appareil et la reprise des bandes par image ; l'asynchrone est replié sous Metal ; écart voulu, rouvert sur mesure (§13.1) |
| Composer la vue et l'interface dans le graphe | une passe de plus dans le même graphe | la composition doit suivre la rotation tardive au moment de présenter, sur le fil de présentation (`presentation.md` §3.11) : elle reste sur le chemin `compose` de `gpu.md` |
| Retirer une déclaration sur la seule observation (jamais liée pendant un temps) | EX-14 plus tôt | un cas rare (un réglage, une branche) lirait ensuite une ressource non vivante ; seule la preuve de la réflexion retire |
| Barrières fractionnées (début et fin séparés) | recouvrement fin sous Direct3D 12 et Vulkan | absentes du contrat de `gpu.md` et de Metal ; la coupure du côté de la passe qui attend recouvre déjà ; plus tard, si un banc le montre (§3.11) |
| Garder les bandes sans empreinte (tout gardé par défaut) | D16 maximal sans effort d'auteur | une passe qui dépend d'une donnée hors du graphe garderait des commandes fausses : une image fausse en silence ; le défaut sûr est compté et visible (§13.4 question 3) |
| La bibliothèque de graphe d'AMD, ou le graphe de Bevy | code existant | §10 : ni Metal, ni bandes gardées, ni modèle de `gpu.md` ; frontière `unsafe` pour l'une |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-5 (graphe, processeur) | une image demandée où aucune passe ne change : temps des trois nœuds du graphe, rassemblement et encodage de la bande de tête compris | `bench/graphe-rendu` (scénario « immobile demandée ») | **proposé : au plus 3 µs plus 30 ns par passe** sur la machine de mesure (9 µs pour 200 passes, 0,43 % de la période à 480 Hz) ; zéro enregistrement ; zéro allocation ; zéro compilation (contre 1,6 µs de compilation seule par image annoncés par *myth-engine*, qui réenregistre en plus tout) |
| C-5 (graphe, carte) | une image demandée où seule l'interface change : passes de la vue soumises, et temps de la carte de la liste du graphe (horodatages de `gpu.md` autour de la bande de tête) | `bench/scene-immobile-gpu`, `bench/editeur-vue-3d` | **proposé : zéro passe de la vue soumise**, et au plus **20 µs** de temps de la carte pour la liste du graphe (la bande de tête seule) ; la composition du chemin `compose` est comptée à part, par `presentation.md` |
| C-5 (rien ne change) | aucune image demandée | `bench/scene-immobile-gpu` | zéro tâche du module, zéro soumission (seuil de `gpu.md` et de `frame.md`) |
| C-3 | cent recompilations du graphe après la fin du chargement (étendue, niveau, variante, capture) | `recompiling_the_graph_compiles_no_pipeline` ; `bench/pipelines-chargement` | **une recompilation du graphe ne compile aucun pipeline** : le compteur de `gpu.md` ne bouge pas |
| C-2 | allocateur de comptage, cent images après échauffement | `image_graph_allocates_nothing_once_warm` | 0 |
| C-6 | images régulières pendant une recompilation et un glissé de fenêtre | `bench/pacing` (scénario « recompilation en fond ») | écart-type < 0,5 ms |
| C-7 | le verrou de la caméra placé juste avant la soumission | `bench/latence` (avec `presentation.md`) | seuil de C-7 |
| C-8, C-9 | parité et réglages | essais de parité du registre | 100 % |
| C-10 | fusion (B-GPU-4), temps processeur du graphe (B-GPU-9), passes sautées, coupures par carte | `bench/prep-gpu-tuiles`, `bench/graphe-rendu`, puis `cmp-*` en P3 | plancher : plus qu'Unreal ; cible : le double (P3) |
| C-11 | sans objet ici : aucun pixel changé ; captures côte à côte en P3 | — | — |
| B-GPU-9 graphe immobile | temps processeur par image et nombre d'enregistrements : immobile, caméra seule (avant et après G1), un panneau, résolution qui glisse, une passe changée sur 200, recompilation, allers et retours de niveaux | `bench/graphe-rendu` (annoncé, écrit au lot `graphe-L1`) | publié ; décide `order`, `extent.headroom_permille`, `cache.variants` |
| B-GPU-5 partage de mémoire | pic, borne basse, écart à elle, écart à l'optimum exact (MiniMalloc, outil du banc), somme des tailles, ordre `memory` contre `declared`, regroupement par sorte de commande | `bench/prep-gpu-alias`, `bench/graphe-rendu` | **écart à la borne basse au plus 10 %** (proposé) |
| Réservoir par appareil contre par image en vol | temps de la carte et pic, deux sorties et une | `bench/graphe-rendu` (scénario « réservoir ») ; `render_graph.arena.measure` | décide `arena.scope` sur la machine de mesure |
| Coupures `precise` contre `coarse` | temps de la carte d'une forme réelle | `render_graph.cuts.measure` ; B-GPU-2 | décide la ligne de la table de la machine de mesure |
| Fusion, et longue passe coupée en 1, 2, 4, 8 bandes sur tuiles | temps de la carte | B-GPU-4 `bench/prep-gpu-tuiles` | décide la table de la fusion et la coupe des passes `splittable` sur tuiles |
| Compilation | durée pour 50, 300 et 1 000 passes | `bench/graphe-rendu` | proposé : 1 ms pour 300 passes et 1 000 ressources |

**Essais unitaires et d'intégration** (chacun avec sa faute posée, vue rouge) :

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `cuts_are_derived_never_written` | toute coupure vient d'une déclaration ; aucune API n'en pose une à la main | `graphe-L1` |
| `undeclared_resource_cannot_be_bound` | un jeton d'une autre passe ne résout pas (compile : essai de non-compilation pour l'absence d'API ; exécution : refus du jeton étranger) | `graphe-L1` |
| `strict_replay_accepts_every_compiled_form` | chaque forme compilée, rejouée contre le modèle de Direct3D 12 et de Vulkan, ne manque aucune coupure, sur des graphes tirés au hasard (graine fixe) | `graphe-L1` |
| `memory_order_lowers_the_peak` | sur un graphe connu, l'ordre `memory` baisse le pic sous l'ordre `declared` | `graphe-L1` |
| `memory_and_declared_orders_give_the_same_image` | l'ordre de référence : les deux ordres donnent la même image, au pixel près, sur le backend de référence | `graphe-L1` |
| `anchors_hold_in_both_orders` | une passe ancrée reste après son ancre, en `memory` comme en `declared` | `graphe-L1` |
| `aliased_transients_share_ranges_on_every_backend` | deux transitoires de vies disjointes partagent une plage ; la coupure `Alias` est posée ; sur le backend de référence et Metal | `graphe-L1` |
| `aliased_transients_on_two_queues_never_overlap_in_time` | deux transitoires aliasées sur deux files différentes sans attente entre elles : séparées par le placement, ou leur vie étendue jusqu'au point de synchronisation | `graphe-politiques` (deux files) ; sa forme à une file dans `graphe-L1` |
| `first_use_of_an_aliased_resource_initializes_it` | la première passe d'un occupant écrit tout, ou reçoit un `Discard` d'entrée ; une première passe qui lit est refusée | `graphe-L1` |
| `arena_change_drops_the_kept_tapes_of_its_forms` | un réservoir refait rend les bandes gardées de ses formes ; aucune bande d'une génération passée n'est soumise | `graphe-L1` |
| `kept_tapes_do_not_survive_a_new_form` | à l'échange d'une forme, ses bandes gardées sont rendues ; la première image enregistre tout | `graphe-L1` |
| `one_mip_costs_one_range` | une passe qui touche un niveau d'une texture de douze niveaux produit un seul intervalle | `graphe-L1` |
| `metal_form_has_no_layout_cut` | aucune coupure `Layout` dans une forme compilée pour Metal | `graphe-L1` |
| `coarse_cuts_compile_a_correct_form` | `cuts.mode = coarse` passe le rejeu strict et donne la même image | `graphe-L1` |
| `shape_unchanged_compiles_nothing` | une image sans contribution neuve ne lance aucune compilation | `graphe-L1` |
| `extent_change_under_capacity_never_recompiles` | une étendue qui glisse sous la capacité ne recompile rien et ne recrée rien | `graphe-L1` |
| `compilation_never_stalls_the_image` | une compilation longue (simulée) laisse les images partir avec l'ancienne forme | `graphe-compilation-de-fond` *(amendement 3, brouillon, point 10 ; d'abord `graphe-L1`, preuve partielle, amendement 1 point 42)* |
| *(amendement 3, brouillon, point 10)* `at_most_one_compilation_in_flight_per_output`, `a_new_demand_cancels_an_idle_compilation_by_its_ticket`, `a_cancelled_compilation_gives_back_its_work_and_keeps_the_form`, `a_cancel_by_command_keeps_the_form_until_a_new_demand`, `an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand`, `steady_demands_never_starve_the_form`, `compile_priority_follows_what_the_person_sees`, `a_busy_module_posts_again_at_its_next_service`, `cases_held_by_an_ended_life_are_waited_by_the_retry_delay`, `a_full_job_table_posts_again_after_the_retry_delay`, `a_stopping_scheduler_is_never_asked_again`, `outputs_past_the_cap_take_their_turn_by_priority_then_age`, `a_new_arena_alone_binds_again_without_compiling`, `a_code_deposited_during_the_flight_enters_with_the_form`, `a_compilation_end_downcasts_to_its_work`, `a_cancelled_work_compiles_nothing`, `status_says_the_compilation_in_flight`, `stats_read_counts_posted_cancelled_interrupted_and_refused` | la compilation en travail de fond : une en vol par sortie, la dernière demande, l'annulation d'un travail qui n'a pas commencé, la non-famine, la priorité, les poses refusées, la surface (chaque faute posée à l'amendement 3 point 10) | `graphe-compilation-de-fond` |
| `module_reload_recompiles_in_place` | un contributeur rechargé : la forme est remplacée en place, la fenêtre gardée | `graphe-sortie` |
| `still_image_records_nothing_and_allocates_nothing` | empreintes inchangées : aucune bande enregistrée, zéro allocation | `graphe-L1` |
| `kept_output_skips_its_passes` | une vue `keeps_output` inchangée n'est pas soumise ; son exportation garde son image, que la lecture d'un consommateur d'essai (à la place de la composition du chemin `compose`) retrouve intacte | `graphe-L1` |
| `unchanged_view_submits_none_of_its_passes` | le passage en arrière saute aussi les passes qui ne servent qu'à la vue (profondeur, éclairage d'essai) ; aucune n'est soumise | `graphe-L1` |
| `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` | une texture importée en attente est lue par la texture neutre ; l'image est présentée ; une image est redemandée | `graphe-L1` (Metal : en attente de `metal-L2`) |
| `a_lost_import_from_another_process_reads_the_neutral_texture` | une importation marquée perdue est lue par la texture neutre ; aucune passe sautée, aucune image perdue | `graphe-L1` |
| `a_refused_tape_loses_one_image_at_most` | une bande refusée saute son groupe ; l'image est perdue si le groupe atteint la sortie ; l'image suivante passe | `graphe-L1` |
| `pipeline_not_ready_skips_its_group` | une passe dont le pipeline n'est pas prêt saute avec son groupe, comptée | `graphe-L1` (en attente de `gpu-L6` sur une carte) |
| `recompiling_the_graph_compiles_no_pipeline` | C-3 | `graphe-L1` (en attente de `gpu-L6`) |
| `declared_unused_is_reported_and_dropped` | un usage que la réflexion dit inutilisé est retiré, sauf `keep_declared` ; un jeton seulement jamais résolu est dit, jamais retiré | `graphe-L1` (la voie de la réflexion : en attente de `shaders-et-pipelines.md`) |
| `binding_a_removed_token_gives_the_neutral_index_and_recompiles` | `bind` d'un jeton retiré rend l'indice neutre, compte, et la sortie est recompilée avec l'usage rétabli | `graphe-L1` |
| `pass_kind_is_derived` | la nature de la passe vient de ses usages | `graphe-L1` |
| `read_stage_narrows_the_cut` | une lecture par les seuls fragments donne une coupure qui n'arrête pas les sommets, en `precise` | `graphe-L1` |
| `optional_pass_skips_its_group` | une passe facultative éteinte saute son groupe ; `render_graph.optional_reaches_output` sans repli | `graphe-L1` |
| `image_nodes_in_gpu_order` | l'ordre tête, plan, enregistrement, rassemblement, prêt, encodage, verrou, soumission, reprise, avis | `graphe-L1` (crochets d'essai) |
| `lock_node_rewrites_the_camera_block_seen_by_every_pass` | un **nœud de verrou d'essai** posé en crochet réécrit le bloc ; toutes les passes qui le lisent voient la valeur verrouillée (backend de référence) | `graphe-L1` ; le nœud réel de `present` : son essai au lot `presentation-L4` |
| `guard_band_enlarges_the_rendered_extent` | la marge de reprojection agrandit l'étendue rendue de chaque côté | `graphe-L1` |
| `recording_spreads_over_participants` | à 1, 4 et tous les workers, les unités se répartissent et la liste garde l'ordre de soumission | `graphe-L1` |
| `contributions_never_wait` | file pleine : la contribution revient, rien n'attend | `graphe-L1` |
| `render_graph_without_outputs_costs_nothing` | module pris sans sortie : aucune tâche, aucune allocation, aucun objet de la carte | `graphe-L1` |
| `pass_timings_are_read_without_serializing` | les temps par passe se lisent sans soumettre une passe seule | `graphe-L1` (Metal : en attente de `gpu-L7` et `metal-L2`) |
| `every_setting_combination_compiles_the_strict_replay` | chaque combinaison des réglages de forme, sur les profils de capacités simulés de `gpu.md`, passe le rejeu strict | `graphe-L1`, puis chaque lot qui ajoute un réglage de forme |
| `every_form_starts_and_ends_on_the_main_queue` | aucune forme ne bifurque hors de la file principale de son image ni ne finit sans jonction | `graphe-politiques` |
| `fusion_and_async_coexist` | une chaîne coupée au seul point de synchronisation | `graphe-tuiles` |
| `chain_respects_the_tile_budget` | une chaîne qui dépasserait le budget de tuile lu est coupée ; une cible multiéchantillon n'est relue sous Vulkan que si l'appareil le dit | `graphe-tuiles` |
| `tile_phase_resolves_multisample_in_the_tile` | une phase `tile_dispatch` de résolution sous Metal ; ailleurs, une passe de calcul après la chaîne, même image | `graphe-tuiles` |
| `history_holes_hold_other_transients` | un historique à deux couches : d'autres transitoires dans ses trous, placement tourné à chaque image, mêmes images | `graphe-historiques` |
| `encoder_group_gives_one_encoder_under_metal4` | des passes de calcul et de copie voisines partagent un encodeur sous Metal 4 | `graphe-encodeurs` |
| `level_switch_back_reuses_the_variant` | une clé de forme déjà vue reprend la variante sans compiler | `graphe-variantes` |
| `image_graph_allocates_nothing_once_warm` | C-2 | `graphe-L1` |

Un essai dit « en attente » d'un lot de `gpu.md` tourne sur le backend de référence dès son lot, et
sur Metal dès que le lot nommé est fusionné.

*(Amendement 1, validé, point 53.)* Toutes les mesures de cette table et du §8 qui citent
`bench/graphe-rendu` (C-5, le pic et la borne basse, l'ordre, le réservoir, la résolution qui glisse)
sont **transférées au lot `graphe-banc`**, avec le banc, ses fichiers et son critère ; `graphe-L1`
n'en écrit aucune.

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
| EX-14 ne retire rien avant la réflexion des shaders | une déclaration inutile allonge des vies jusqu'à la réflexion ; elle est dite | au premier lot de `shaders-et-pipelines.md` qui donne la réflexion |
| Aucune passe ne franchit deux appareils | un rendu sur deux GPU passe par deux sorties | T-GPU-15 (P10) |
| **Pas de recouvrement d'une image à l'autre** (écart voulu) : le graphe finit joint sur la file principale | le gain du recouvrement du post-traitement d'une image avec le début de la suivante, que NVIDIA dit possiblement fort quand on présente depuis la file de calcul ; non chiffré pour nous | rouvert si B-GPU-3, ou une machine à file de calcul réelle, montre un gain de l'asynchrone ; il demanderait alors un réservoir par image en vol (§3.10) |
| Coupures, fusion, asynchrone et portée du réservoir non mesurés sur Vulkan et Direct3D 12 | les tables de ces cartes restent « non mesuré », avec leur défaut sûr | à la première machine de mesure de ces API (DEC-148) |

### 13.2 Risques, et ce qui les lève

| Risque | Ce qui le lève |
|--------|----------------|
| Le réordonnancement `memory` allonge le temps de la carte (moins de recouvrement naturel) | `bench/graphe-rendu` compare `memory` et `declared` ; DEC-130 décide ; les ancres fixent ce qui doit l'être |
| La mémoire commune à un appareil coûte du temps de la carte par sa coupure d'entrée | la table `arena.scope`, remplie par `render_graph.arena.measure` ; repli `image` |
| La mémoire commune demande que toute forme commence et finisse sur la file principale | refus à la compilation ; essai `every_form_starts_and_ends_on_the_main_queue` ; le contrôle des alias de `gpu.md` en essai |
| Un alias sans coupure n'est pas vérifié en production (`gpu.md` P168) | coupure posée par construction, refus à la compilation, rejeu strict en essai, règle de première utilisation (§3.10) |
| Sous Metal, nos ressources non suivies : *Blade* rapporte qu'une option qui coupe le suivi du pilote sous Metal a coûté cher aux passes dépendantes | B-GPU-2 compare nos coupures au suivi du pilote Metal 3 sur une chaîne dépendante avant de remplir la table de Metal ; repli possible : une classe de ressources suivies pour les chaînes dépendantes, par amendement de `gpu.md` si la mesure le demande |
| Les coupures au plus juste perdent sur une carte intégrée (*Blade*, +42,4 %) | table `cuts.mode` par carte ; repli `coarse` |
| La fusion perd sur certaines puces à tuiles (Arm) | table de la fusion par carte ; repli passes séparées |
| Une empreinte mal écrite par un auteur garde une bande fausse | le défaut est `Stamp::ALWAYS` ; `render_graph.kept.enabled = false` pour lever le doute ; essai de chaque passe du renderer avec et sans garde, images comparées |
| La fusion sous Metal 4 se heurte au déplacement par Metal du point d'application d'une barrière de file (`gpu.md` §3.9, non vérifié) | les coupures d'une chaîne sont à ses bords, jamais dedans ; B-GPU-4 |
| Une longue passe coupée en plusieurs bandes coûte sur tuiles (Activision) | B-GPU-4 (scénario dédié) ; la coupe se règle sur la mesure |
| La compilation dépasse 1 ms sur un grand graphe | elle est en fond ; l'image n'attend pas ; un dépassement se mesure et se dit |

### 13.3 Ce qui n'a pas pu être vérifié

- La forme exacte des options d'ordonnancement de la bibliothèque d'AMD (noms des drapeaux), et sa
  licence (MIT d'après son dépôt, qui cite aussi une licence d'évaluation d'AMD) : sans effet, la
  bibliothèque n'est pas reprise.
- Le gain chiffré de la fusion sur un GPU d'Apple : aucun chiffre public d'Apple ; B-GPU-4 le mesure.
- L'article de Pisarchyk et Lee n'a été lu que par son résumé.
- Les chiffres de Qualcomm sur le rendu en tuiles et l'extension `VK_QCOM_tile_shading` : non lus.
- Le coût d'un tampon Vulkan resoumis encore en vol (`SIMULTANEOUS_USE`) pour une bande gardée : à
  `gpu.md`, non relu ici.
- Le contenu de l'article de 2024 sur la fusion automatique des passes (page inaccessible).

La page d'Apple sur `makeAliasable()` a été lue en entier par l'étude du 2026-12-11 ; la règle retenue
y est confirmée mot pour mot.

### 13.4 Questions pour le mainteneur (recommandation en premier)

1. **L'ordre des passes.** (a) **Recommandé** : le graphe réordonne pour baisser la mémoire
   (`render_graph.order = memory`), avec des ancres pour fixer ce qui doit l'être et l'ordre déclaré
   comme référence des essais ; la mesure peut rendre `declared` par défaut si elle gagne ; (b) garder
   l'ordre de déclaration, comme Unreal et comme le squelette d'ordre d'Anvil.
2. **La mémoire de travail commune à toutes les fenêtres d'une carte, et à ses images en vol.**
   Le gain : l'éditeur à cinq fenêtres paie la mémoire de travail une fois au lieu de cinq ; sur
   l'écran du mainteneur, une seule image de travail en demi-précision pèse de l'ordre de 87 Mio. Le
   coût : une synchronisation de plus au début de chaque image, qui empêche la carte de commencer
   pendant la fin de l'image d'avant ; l'étude la plus récente chiffre ce genre de synchronisation à
   **29 à 32 %** de la durée de passes indépendantes sur deux cartes séparées, et son retrait à
   **+42 %** sur une carte intégrée AMD : le signe dépend de la carte. (a) **Recommandé** : un
   réservoir par carte par défaut, et une mesure par carte (`render_graph.arena.measure`) qui garde
   la forme gagnante, réservoir par carte ou par image en vol ; (b) un réservoir par image en vol,
   plus gourmand, sans synchronisation de plus ; (c) un par fenêtre.
3. **Une passe qui ne dit pas de quoi elle dépend.** (a) **Recommandé** : elle se réenregistre à
   chaque image (toujours juste), et le statut la compte pour qu'on la corrige ; (b) elle se garde par
   défaut (plus rapide, mais une image fausse possible en silence).
4. **La « racine d'image » demandée à `gpu.md` (G1)**, pour qu'une caméra qui bouge sur une scène
   immobile ne réenregistre rien. (a) **Recommandé** : l'écrire par amendement de `gpu.md` avant le
   premier lot de `renderer.md` ; (b) la remettre à plus tard (les passes qui lisent la caméra se
   réenregistrent à chaque image en attendant).
5. **La présentation construit son graphe par le graphe de rendu** (`presentation.md`, demande P1,
   sans toucher à la composition, qui reste sur le chemin `compose`) et **le remplacement d'un graphe
   en marche** (`frame.md`, demande F1). (a) **Recommandé** : les deux amendements, écrits par
   l'architecte après la validation de ce design, avant les lots `graphe-sortie` et
   `frame-graphe-remplace` ; (b) garder la chaîne de `present` à part et ne brancher le graphe que pour
   le renderer (deux façons de faire le graphe d'une image : un doublon).
6. **L'ordre des lots.** (a) **Recommandé** : `graphe-L1`, puis `frame-graphe-remplace` et
   `graphe-sortie`, avant le premier lot de `renderer.md` ; les tuiles, les politiques, les
   historiques, les encodeurs, le diagnostic et les variantes ensuite ; (b) tout le graphe d'un bloc
   avant le renderer (plus long avant la vue 3D).
7. **Les historiques temporels possédés par le graphe**, à trancher avant que le renderer ne
   s'écrive. (a) **Recommandé** : oui, dès `graphe-L1` (`history`), pour que leurs trous puissent
   recevoir d'autres images de travail (des dizaines de mégaoctets d'après Activision, plus sur un
   écran de 4 112 × 2 658) ; le partage des trous au lot `graphe-historiques` ; (b) les laisser
   importés par le renderer (plus simple, rien ne se partage).
8. **Les techniques qui dépendent de la carte décidées par une mesure par carte** (synchronisations
   au plus juste ou larges, fusion en tuile, calcul en parallèle, portée du réservoir). (a)
   **Recommandé** : une seule table par carte, remplie par des commandes de mesure, avec un défaut sûr
   quand la carte n'est pas mesurée et la mesure proposée par l'éditeur à la première ouverture ;
   (b) une règle fixe par famille de cartes (plus simple, mais une carte intégrée peut perdre 42 %).

### 13.5 Questions pour le lecteur de specs

Aucune qui pèse sur un choix : la spec suffit. Deux lectures resteraient utiles à la comparaison de
P3 : le coût mesuré, dans Unreal, de la mise en place et de la compilation de son graphe par image sur
une scène `cmp-*` (sa statistique de graphe, lancée par le mainteneur, DEC-068), pour chiffrer
RDG-F1 face à B-GPU-9.

### 13.6 Ce que ce design demande aux autres designs

| Design | Demande | Qui la porte jusque-là |
|--------|---------|------------------------|
| `gpu.md` | **G1, la racine d'image** : une adresse que la frontière pose au début de chaque liste ou encodeur (constante de racine sous Direct3D 12, adresse poussée par la frontière sous Vulkan, entrée de la table d'arguments de l'encodeur sous Metal), égale au début d'une tranche que la couche réserve en tête de chaque région de l'anneau d'envoi (`gpu.image_root_bytes`, réglage de build) ; le shader la lit sans octet poussé ; une bande qui n'emploie l'anneau que par elle **se garde** ; `rewrite_before_submit` s'applique à cette tranche ; pour une bande gardée sous Metal, le tampon de commandes indirectes hérite de la table de l'encodeur ; la couche donne `GpuDevice::image_root(region)` au nœud du plan | un amendement de `gpu.md`, écrit après la validation de ce design (§13.4 question 4) |
| `gpu.md` | **G2**, à confirmer seulement : `ImageTapesSlot` tient une place gardée par unité et par case d'image en vol ou par rang de couche (le rang devient `unité × cases + case`, déjà permis par `kept_places`) | le lot `graphe-L1`, qui le dit au départ |
| `gpu.md` | **G3, le budget de tuile** : publier dans les capacités un nombre de cibles et un nombre de bits par pixel au plus pour une passe à phases, lus de l'API quand elle les donne (Metal : la taille de bloc d'image et les limites de cibles par famille ; Vulkan : les propriétés de la lecture locale et de `VK_EXT_shader_tile_image`), « inconnu » sinon | un amendement de `gpu.md`, avant `graphe-tuiles` |
| `gpu.md` | **G4, la phase de calcul dans la tuile** : une commande de bande qui lance un shader de tuile dans la passe de rendu ouverte (Metal) ; bloquée et dite ailleurs | idem, avant `graphe-tuiles` ; réalisée par `metal-L3` |
| `gpu.md` | **G5, les groupes d'encodeur** : un marquage de l'en-tête de bande « même encodeur que la bande d'avant » que la réalisation de Metal 4 honore (passes de calcul et de copie voisines dans un encodeur de calcul, barrières internes) ; ignoré ailleurs | un amendement de `gpu.md`, avant `graphe-encodeurs` |
| `frame.md` | **F1** : une troisième sorte de demande au tableau des sorties, `OutputBoard::replace_graph(&self, lease: &StageLease, graph: BoundGraph) -> Result<(), BoundGraph>`, appliquée par le conducteur au retour du lot de service quand l'image de l'étage est rentrée (`install_graph` sur la place de l'étage, l'ancien graphe vidé et rendu), avec son événement `frame.output_graph_replaced` ; c'est la demande que `frame.md` amendement 39 point 16 annonce | un amendement de `frame.md` ; lot `frame-graphe-remplace` (§14) |
| `presentation.md` | **P1** : `present` construit le graphe de chaque sortie par ce design (§3.17) : sa tête, son nœud du verrou et son nœud de l'avis en crochets ; sa copie de la mire en contribution ; l'adresse du bloc de la caméra lue par `ImageBlocks` ; la marge de bord donnée dans `OutputDesc` ; le module `present` requiert `render_graph` ; le premier nœud de l'image qui prend la case des bandes est `GatherTapesTask` (au lieu de la copie, `presentation.md` amendement 23 ligne 5). **La composition ne change pas** : elle reste sur le chemin `compose` de `gpu.md` §3.20, jouée par le fil de présentation, et lit les exportations du graphe | un amendement de `presentation.md` ; lot `graphe-sortie` |
| `renderer.md` | lire la caméra **par l'adresse de son bloc de l'image** dans toute passe qui la lit (demande de `presentation.md` §13.6, rappelée) ; doter chaque passe d'une empreinte ; déclarer la vue de l'éditeur comme exportation `keeps_output` (§3.17) ; déclarer ses historiques par `history` ; dire l'étage qui lit ; déclarer les pipelines de chaque passe ; marquer `async_candidate` les passes que l'étude de rendu désigne | le brief de P3 et `P2-lots.md` |
| `shaders-et-pipelines.md` | **S1** : préparer **au chargement** les pipelines que chaque forme déclare (la liste est donnée par le module) ; donner, à la création d'un pipeline, la **réflexion** des paramètres qu'il lit, sous une forme que la compilation du graphe compare aux usages d'une passe (EX-14) ; compiler au chargement les variantes de la passe de copie de `present` (déjà demandé par `presentation.md`) | son design (le prochain de P2, DEC-312) |
| `editeur.md` | un pas `editeur-graphe-rendu` dans la file unique, après P3b : les vues de diagnostic du §9 « Dans l'éditeur », et la proposition de mesurer une carte jamais mesurée | un amendement d'`editeur.md` au départ de P3b |
| `gpu.md` | *(amendement 1, validé)* **G6, l'empreinte d'une ressource** : `GpuDevice::footprint(ResourceDesc) -> Result<Footprint, GpuError>`, publique (point 5 (a)) ; sans elle, une forme qui tient une transitoire est refusée par son budget | un amendement de `gpu.md` ; `graphe-sortie` l'attend |
| `gpu.md` | *(amendement 1, validé)* **G7** : `CommandTape::try_keep(self) -> Result<KeptTape, CommandTape>`, ou la lecture publique de « la bande nomme l'anneau d'envoi » (point 14) | un amendement de `gpu.md` ; d'ici là, une bande qui lit un bloc s'enregistre à chaque image |
| `gpu.md` | *(amendement 1, validé)* **G8** (faible) : une texture et un tampon neutres publics de la couche (point 30) | un amendement de `gpu.md` ; d'ici là, les objets neutres du module |
| `gpu.md` | *(amendement 1, validé)* **G9** : la couche rouvre elle-même la région d'une image une fois la carte passée (point 31) | un amendement de `gpu.md` ; d'ici là, chaque image qui porte des blocs demande le service du module |
| `gpu.md` | *(amendement 1, validé)* **G10** : l'état de résidence d'une texture importée, lu par le plan (point 42) | un amendement de `gpu.md` ; l'essai `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` part avec lui |
| `reglages.md` | *(amendement 1, validé)* **R1** : une déclaration « pas encore lu » d'un réglage, que `setting.set` rend en avertissement (point 45, REG-14) | un amendement de `reglages.md` ; d'ici là, la description du réglage le dit |
| `commandes.md` | *(amendement 1, validé)* **Un événement en champs nommés** : un événement porte des champs nommés et décrits, au lieu de six mots (point 54) | un amendement de `commandes.md`, lot **`commandes-evenements-nommes`** ; d'ici là, les six mots, décrits par le résumé de chaque sujet |
| `core.md` | *(amendement 1, validé ; remplace « rien »)* **le travail de fond d'un module** (`core.md` amendements 86 et 88, validés : `spawn_background`, `background_done`, l'annulation, l'étagère des pas indivisibles) pour la compilation en fond (point 11) ; **le mélangeur unique du socle** (`core.md` amendement 87, validé avec l'amendement 1, précisé par l'amendement 97 : `t3dd_base::mix`, avec `xorshift` et `GAMMA`, point 50) ; *(amendement 3, brouillon)* **l'annulation d'un travail qui n'a pas commencé et la lecture d'un ticket** (`core.md` amendement 100, brouillon : `cancel_background_idle`, `BackgroundTicket::case` et `::sequence`, `test_support::ticket` ; amendement 3 points 4 et 8). La file bornée, le hachage de contenu et l'allocateur de comptage existent | le lot `graphe-compilation-de-fond` pour les amendements 86 et 100 ; `graphe-L1` pour l'amendement 87 |
| `ordonnanceur.md` | rien : `FrameTask`, `ExclusiveTask`, `BlockOutput`, `spawn_boxed` et `PlanInput::participants` suffisent | — |
| `docs/architecture/crates.md` (`tools/crates.tsv`) | la ligne de `t3dd_render_graph` dit « Render graph: passes declared once, compiled off the image, recorded only when they change; aliasing, tile fusion, cuts and async by measured policy » ; le manifeste porte `kind = "module"` dans `[package.metadata.t3dd]` | le lot `graphe-L1` |

## 14. Découpage en lots

Chaque lot vit dans son arbre de travail, sur sa branche (DEC-062). Deux lots ne possèdent jamais le
même fichier. Les réglages de chaque lot sont nommés au §9 (« Le lot qui déclare chaque réglage ») ;
ses essais, au §12.

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `graphe-L1` | **Le socle, ce que la vue 3D demande** : le module `render_graph` (manifeste avec `kind = "module"` et `requires = ["gpu"]`, installation, point de service, file des contributions) ; la déclaration (§3.6 : jetons et `UseToken`, étages de lecture, historiques sans partage de leurs trous, importations fixes, variables et versionnées, importation perdue, exportations de textures et de tampons, blocs de l'image, pipelines déclarés, ancres, `full_write`) ; la compilation (§3.8 étapes 1 à 6 et 8 à 12 : dépendances par plages, élimination dite, groupes de saut, ordre `memory` et `declared` avec ancres, vies, placement du plus petit trou dans le réservoir par appareil ou par image en vol, règle de première utilisation, coupures par API en `precise` et `coarse`, plan d'enregistrement, graphe de l'ordonnanceur) ; la table de politique (sa structure, `policy.list`, `policy.set`, ses lignes « non mesuré ») ; la clé de forme, la compilation en fond, la capacité d'étendue et la marge de reprojection (§3.9) ; les trois nœuds (§3.5) et l'ordre des nœuds de la carte avec les crochets ; empreintes, versions, deux passages de saut, bandes gardées et leur chute au changement de forme ou de réservoir, sorties gardées, unités d'une passe longue (§3.13) ; jeton retiré rendu neutre ; la validation à la compilation et le rejeu strict (§3.14) ; les mesures par passe et les compteurs (§3.15) ; les commandes `status`, `output.list`, `graph.get`, `graph.check`, `pass.list`, `pass.get`, `pass.enable`, `pass.disable`, `resource.list`, `resource.get`, `memory.get`, `stats.read`, `timing.read`, `memory.trim`, `policy.list`, `policy.set` ; ses réglages (§9) ; ses codes et événements ; *(amendement 1, validé : la compilation en fond va à `graphe-compilation-de-fond`, point 11 ; le banc à `graphe-banc`, point 53)* | `crates/t3dd_render_graph/**` (sauf les fichiers neufs des autres lots, nommés à leur ligne), `docs/help/en/rendering/render-graph.md`, la ligne de `t3dd_render_graph` dans `tools/crates.tsv` et `docs/architecture/crates.md` | `gpu-porte-image`, `frame-etages-en-marche`, `presentation-L1` (fusionnés). Essais « en attente » (§12) tant que ne sont pas fusionnés : le contrôle des accès déclarés de `gpu.md` (sa frontière, `metal-pont-L2`, et `gpu-L5`) ; `metal-L2` (bandes gardées en tampons indirects, dessins, portées de temps sous Metal) ; `gpu-L6` (états des pipelines, compteur de C-3) ; `gpu-L7` (horodatages) | tous ses essais du §12 verts sur le backend de référence ; *(amendement 1, validé, point 51)* sur Metal, ceux qui jouent une image en attente de `metal-pont-dessin` et `metal-dessin`, ceux de la compilation et du plan verts ; `image_graph_allocates_nothing_once_warm` ; `tools/check.sh` |
| `graphe-compilation-de-fond` *(amendement 1, validé, point 11 ; ligne remplacée par l'amendement 3, brouillon, points 1 (e) et 11)* | la compilation d'une forme en travail de fond (amendement 3) : le travail `CompileWork` posé par `spawn_background` avec la copie des déclarations, `CompileInput` lu au point de service et la source des empreintes en `Arc` figée, aux traits `indivisible`, non bloquant, `preparation: false`, à la priorité `Interactive` ou `Normal` des faits du point 5 ; au plus un en vol par sortie, la dernière demande gardée, l'annulation par ticket d'un travail qui n'a pas commencé (`core.md` amendement 100), un travail commencé mené au bout (non-famine) ; `background_done` qui fait l'étape 12 et les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` qui laissent la forme ; les poses refusées (`module.background_busy`, `task.job_table_full`, `task.stopping`) ; la reliaison sans compilation d'une génération neuve du réservoir ; « la compilation en cours » de `render_graph.status` et les compteurs de `stats.read` ; le réglage `render_graph.compile.retry_after_ms` | `crates/t3dd_render_graph/src/compile_work.rs` (neuf), `src/graphs.rs`, `src/graphs_tests.rs`, `src/module.rs`, `src/commands.rs`, `src/commands_tests.rs`, `src/settings.rs`, `src/lib.rs`, `crates/t3dd_render_graph/Cargo.toml` (la dépendance d'essai `t3dd_module` avec `test-support`), `docs/help/en/rendering/render-graph.md` ; par exception dite au départ, les sept fichiers de `t3dd_module` de `core.md` amendement 100 point 7 et une ligne de `crates/t3dd_editor/tests/fixtures/declared-names.txt` | `graphe-L1`, `core-travail-de-fond` (fusionnés) ; la fusion de `taches-pret-de-preparation`, de `lot/doublons-45-verrou` et de `lot/doublons-48-conversions` ; cet amendement et `core.md` amendement 100 validés | les essais de l'amendement 3 point 10, chacun rouge avec sa faute posée puis vert, `compilation_never_stalls_the_image` complet (une compilation en fond pendant que les images tournent, son annulation, la forme gardée) ; ceux de `core.md` amendement 100 point 5 ; les essais d'avant verts ; `tools/check.sh` ; le point 11 de l'amendement 1 fermé |
| `graphe-banc` *(amendement 1, validé, point 53)* | `bench/graphe-rendu` : les scénarios du §12 (C-5 « immobile demandée », pic et borne basse, ordre `declared` contre `memory`, réservoir par appareil contre par image en vol, résolution qui glisse) ; *(amendement 3, brouillon, point 7 (c))* « recompilation pendant un chargement » (l'âge d'une compilation `Normal` et `Interactive` pendant des créations de pipelines sur l'étagère des pas indivisibles) | `bench/graphe-rendu/**` | `graphe-L1` fusionné ; le « après » de sa mesure de la compilation attend `graphe-compilation-de-fond` | le banc écrit et lancé une fois au calme, son résultat versé ; les seuils du §12 lus |
| `frame-graphe-remplace` | la demande F1 : `OutputBoard::replace_graph`, son application par le conducteur, son retour arrière, `frame.output_graph_replaced`, le champ de `frame.status` | `crates/t3dd_frame/src/conductor/request.rs`, `src/conductor/output.rs` (la seule fonction d'échange), `crates/t3dd_frame/tests/graph_replaced.rs` (neuf), la section de `docs/help/en/frame/frame.md` sur le remplacement ; nommés exactement au départ, après l'amendement F1 de `frame.md` | l'amendement F1 validé ; `frame-etages-en-marche` fusionné | `a_replaced_graph_takes_over_once_its_image_is_home` (faute : graphe échangé image dehors, `task.graph_busy`) ; `replace_allocates_nothing_on_the_image` |
| `graphe-sortie` | la demande P1 : `present` construit son graphe par `RenderGraphs` (§3.17) ; sa copie de la mire devient une contribution ; ses crochets ; l'adresse du bloc de la caméra par `ImageBlocks` ; la marge de bord dans `OutputDesc` ; `requires = ["gpu", "render_graph"]` ; `examples/p2-fenetre` passe par le graphe ; **la composition reste sur le chemin `compose`**, inchangée | `crates/t3dd_present/src/stage.rs`, `crates/t3dd_present/src/stage_tests.rs`, `crates/t3dd_present/Cargo.toml`, les lignes de `crates/t3dd_present/src/module.rs` qui déposent et remplacent le graphe, `examples/p2-fenetre/src/main.rs` ; nommés exactement au départ, après l'amendement P1 de `presentation.md` | `graphe-L1`, `frame-graphe-remplace` ; l'amendement P1 validé | les essais de `presentation-L1` toujours verts sur le nouveau chemin ; `module_reload_recompiles_in_place` ; `image_nodes_in_gpu_order` avec les crochets réels de `present` (son nœud de verrou réel, s'il n'existe pas encore, est essayé par `presentation-L4`) ; la mire à l'écran, comparée à la capture d'avant (mêmes pixels) ; *(amendement 1, validé, point 54)* la taille de l'anneau des temps relue de la période de la sortie la plus rapide, dès que `present` la donne (`render_graph.stats.history_images` n'en est plus que le plancher) ; *(point 52)* les réglages `render_graph.*` dans la fenêtre des réglages de l'éditeur (`engine_host.rs`, `MODULES`) |
| `graphe-tuiles` | chaînes fusionnées, passes à phases, cibles transitoires, `local_read`, budget de tuile (G3), voie `VK_EXT_shader_tile_image`, phase `tile_dispatch` (G4), table de la fusion et `render_graph.fusion.measure`, `fusion.mode` ; scénarios de B-GPU-4 (fusion, longue passe coupée) lus sur une forme compilée | `crates/t3dd_render_graph/src/compile/chains.rs` (neuf), `src/commands/fusion.rs` (neuf), `tests/chains.rs` (neuf) | `graphe-L1` ; G3 et G4 validés ; `metal-L3` (`gpu.md` §14) | `fusion_and_async_coexist` (asynchrone simulé), `chain_respects_the_tile_budget`, `tile_phase_resolves_multisample_in_the_tile`, une chaîne de trois passes à une cible transitoire sur Metal, B-GPU-4 relu sur le graphe |
| `graphe-politiques` | la file de calcul (bifurcation, jonction, vies serrées), `async.mode`, et les commandes de mesure `async.measure`, `cuts.measure`, `arena.measure` (travaux de fond, écriture de la table) | `crates/t3dd_render_graph/src/compile/queues.rs` (neuf), `src/commands/measure.rs` (neuf), `tests/queues.rs` (neuf) | `graphe-L1` ; l'amendement de `gpu.md` qui branche la table sur `select` (`gpu.md` amendement 10 ligne 7) | `every_form_starts_and_ends_on_the_main_queue`, `aliased_transients_on_two_queues_never_overlap_in_time` ; une paire mesurée puis forcée ; même forme en file repliée ; une mesure de coupures et une de réservoir écrites sur la machine de mesure |
| `graphe-historiques` | les trous des historiques partagés, placements tournés par rang de couche, bandes gardées par rang | `crates/t3dd_render_graph/src/compile/history_holes.rs` (neuf), `tests/history.rs` (neuf) | `graphe-L1` | `history_holes_hold_other_transients` ; le gain publié par `bench/graphe-rendu` |
| `graphe-encodeurs` | les groupes d'encodeur marqués dans l'en-tête (G5) | `crates/t3dd_render_graph/src/compile/encoder_groups.rs` (neuf), `tests/encoder_groups.rs` (neuf) | `graphe-L1` ; G5 validé et réalisé par Metal | `encoder_group_gives_one_encoder_under_metal4` ; `bench/gpu-enregistrement` relu : gardé s'il gagne, retiré sinon |
| `graphe-diagnostic` | `graph.export`, `resource.export` (variante de capture), les réglages `debug.*` (compilation sérielle, filtres, remplissage), `events.per_pass` | `crates/t3dd_render_graph/src/commands/export.rs` (neuf), `src/compile/debug.rs` (neuf), `tests/debug.rs` (neuf) | `graphe-L1` | une ressource exportée en fichier sans attente de l'image, la forme d'avant revenue ; une forme sérielle rejouée juste ; aucun second chemin d'exécution |
| `graphe-variantes` | variantes gardées par clé, `cache.clear`, `cache.variants` | `crates/t3dd_render_graph/src/variants.rs` (neuf), `tests/variants.rs` (neuf) | `graphe-L1` | `level_switch_back_reuses_the_variant` ; la mesure de `cache.variants` versée |
| `editeur-graphe-rendu` (file unique de l'éditeur) | les vues de diagnostic du §9 « Dans l'éditeur », la proposition de mesure d'une carte | à nommer par l'amendement d'`editeur.md` | P3b ; `graphe-diagnostic` | les vues n'appellent que des commandes du §9 |

**Le chemin de la vue 3D de l'éditeur** : `graphe-L1` → `frame-graphe-remplace` et `graphe-sortie` →
le premier lot de `renderer.md` → `editeur-vue-rendu` (`editeur.md`, pas 10). `graphe-L1` donne à lui
seul tout ce que la vue demande au graphe (exportation gardée à la taille du trou, passes de la vue et
tout ce qui ne sert qu'à elle sautés quand la vue ne change pas, capacité d'étendue) ; la composition
reste celle du chemin `compose` de `present`. `graphe-tuiles`, `graphe-politiques`,
`graphe-historiques`, `graphe-encodeurs`, `graphe-diagnostic` et `graphe-variantes` partent en
parallèle après `graphe-L1`, sur des fichiers neufs disjoints. Chacun ajoute en plus, **par exception
dite à son départ**, la ligne `mod` de son module et l'appel de son étape dans `src/lib.rs`,
`src/compile/mod.rs` ou `src/commands/mod.rs` de la crate, fichiers de `graphe-L1` : une ou deux
lignes, sans rien d'autre ; le second de deux lots qui fusionnent reprend `develop` et accorde ces
lignes. `graphe-L1` ne pose aucun point d'accroche vide (aucun code mort) : sans `graphe-tuiles`,
aucune chaîne n'est formée ; sans `graphe-politiques`, tout est sur la file principale et les tables
restent « non mesuré » ; ce sont des formes justes, non des manques.

Ce que `graphe-L1` emploie de P1 et de P2 est fusionné (`frame-etages-en-marche`, `gpu-porte-image`,
`presentation-L1`). Le code attend la validation de ce design ; il ne part, comme tout P2 hors du
chemin de la première fenêtre, qu'après la porte de P1 (DEC-240, DEC-258), sauf décision du
mainteneur d'inscrire `graphe-L1` au chemin de la vue 3D.

## 15. Amendements

### Amendement 1 — ce que le premier lot a trouvé en codant (validé par l'agent qui conduit le 2026-12-14, DEC-233, après deux lectures de conformité et sa relecture des reprises, `a7e832d65`)

Écrit par l'implémenteur de `graphe-L1` le 2026-12-14. Le texte validé ci-dessus est inchangé ;
chaque point dit l'écart, sa raison et ce que le code fait en attendant la validation.

1. **Le code d'une passe se donne à la fin de sa déclaration.** Le §4 écrit
   `PassSetBuilder::pass(name, record: Box<dyn PassRecord>) -> PassDecl` : le code est fait avant
   les usages, si bien qu'il ne peut pas connaître les jetons que ses usages rendent, et le jeton est
   la seule voie vers un indice (§3.6). Le code écrit `pass(name) -> PassDecl<'_>`, puis
   `PassDecl::record(self, Box<dyn PassRecord>)`, qui clôt la déclaration ; une passe sans code est
   refusée par `finish` (`render_graph.pass_without_record`). Aucun générique public (D14).
2. **Le code d'une passe est partagé entre les formes.** Il est tenu en `Arc<dyn PassRecord>`
   (infrastructure du module, jamais une donnée du monde, D1) : une recompilation reçoit une copie des
   déclarations (§5) et la forme d'avant garde le sien jusqu'à l'échange. L'API publique reçoit
   toujours une `Box`.
3. **`PassContext::range` rend `Option<BufferRange>`** : un jeton étranger n'a pas de plage neutre ;
   il est compté comme pour `bind`, qui garde `&self` (compteur en `Cell`).
4. **Une passe qui emploie une même plage d'une texture dans deux dispositions** (une cible lue dans
   sa propre passe) est refusée à la compilation (`render_graph.conflicting_uses`) : aucune disposition
   ne sert les deux, et le rejeu strict la verrait fausse.
5. **Ce que la crate ne peut pas encore écrire, faute d'un type ou d'une lecture d'un autre design** :
   (a) **G6, l'empreinte d'une ressource**, demandée à `gpu.md` : `GpuDevice::footprint(ResourceDesc)
   -> Result<Footprint, GpuError>`, publique (la lecture existe dans la couche, derrière
   `ObjectBackend::footprint`, sans voie publique) ; la compilation la prend par le trait
   `FootprintSource`, que le point de service réalisera par elle. **Tant que G6 n'est pas fait, toute
   forme qui tient une transitoire (ou une ressource à elle) est refusée par son budget**
   (`NoFootprints`, `render_graph.memory_over_budget`) : seules les formes faites d'importations
   passent ; **`graphe-sortie` attend G6**, la vue 3D et la mire passant par des transitoires ; (b) **`import_set`, `reads_set`,
   `DeclaredSet`** attendent le type d'ensemble de textures liées par indice (`BindlessSet`), absent
   de `gpu.md` ; (c) **`accel_read`, `accel_build`, `DeclaredAccel`** attendent une voie de
   déclaration d'une structure d'accélération (le §4 n'a pas de méthode qui rende un
   `DeclaredAccel`) ; (d) **`Extent::OutputFixed`** n'est pas écrit : le §4 ne dit pas en quoi il
   diffère d'`Explicit` ; à préciser ; (e) **les niveaux et les couches d'une texture importée** sont
   pris à un : `import_texture` ne les porte pas ; une importation à plusieurs niveaux demande
   qu'elle les porte.
6. **Les usages d'une texture du graphe se déduisent** (`TextureUsage` : lecture, écriture, cible,
   copie), au lieu d'être déclarés dans sa description : une déclaration de moins, et la description
   ne peut pas contredire les passes.
7. **Les classes de tas** se lisent de l'API : trois sous Direct3D 12 (le palier 1, toujours juste au
   palier 2), une ailleurs ; la capacité ne dit pas le palier. Une lecture du palier par `gpu.md`
   rendrait une classe au palier 2.
8. **Les coupures d'une ressource qui sort** (importation, exportation, historique) se posent à la
   sortie de sa dernière passe (`exit`), vers l'usage de sortie ; une ressource gardée entre à chaque
   image depuis son usage de sortie, la disposition de la première image comprise.
9. **Les crochets d'une sortie sont un objet qui fabrique ses nœuds** (`OutputHooks`, un trait aux
   trois méthodes `head`, `before_submit`, `after_submit`), et non trois listes de `NodeSpec` : un
   nœud appartient au graphe qui le reçoit, si bien qu'une recompilation, qui fait un nouveau graphe,
   doit en refaire.
10. **`OutputDesc` ne porte pas la case des bandes** (`tapes`) : le graphe la fait lui-même pour chaque
    forme (`ImageTapesSlot::new(access, form.kept_places())`), parce que le nombre de places gardées
    n'est connu qu'après la compilation (la réponse à G2) et que les bandes gardées d'une forme
    tombent avec elle (§3.7).
11. **La compilation, sa place aujourd'hui et sa place promise.** *(Repris par l'amendement 3,
    brouillon, qui dit comment le lot `graphe-compilation-de-fond` le code.)*
    (1) **Ce qui est codé** : la compilation tourne au point de service du module, hors de l'image ;
    c'est un **retrait provisoire du §3.7**, décidé par l'agent qui conduit (DEC-264 : la promesse
    reste). L'image n'attend jamais cette compilation ; le lot de service, si.
    (2) **L'entrée de l'inventaire du travail attendu** (`core.md` amendement 86 point 4 (b)) :
    **`Interactive`**, non bloquante et indivisible, pour une compilation causée par un changement que
    la personne voit (la taille d'une fenêtre ou d'une vue, une vue ouverte, un niveau de rendu ou un
    réglage de forme changé par une personne) ; **`Normal`**, en bande `Deferred`, pour tout le reste
    (les variantes préparées d'avance, une forme qu'aucune image ne montre).
    (3) **Ce qui attend `core-travail-de-fond`** (`core.md` amendement 86 et `ordonnanceur.md`
    amendement 70, validés sur `develop`) : la compilation posée par `spawn_background`, avec une copie
    des déclarations et le compilateur prêté ; une contribution nouvelle pendant une compilation annule
    l'ancienne par son ticket, et `Cancelled(work)` rend le compilateur prêté ; `background_done` fait
    les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` laissent la forme en place, la compilation
    se reposant à la contribution ou au réglage suivant (D16).
    (4) **Report à `graphe-compilation-de-fond`**, le lot qui ferme ce point, inscrit au §14. Après la
    fusion de `graphe-L1`, les fichiers `crates/t3dd_render_graph/src/graphs.rs` et
    `crates/t3dd_render_graph/src/module.rs` **passent à ce lot**, qui les possède pour y poser la
    compilation en fond.
12. **Les régions de l'anneau d'envoi des images** sont ouvertes par le point de service du module
    (`GpuDevice::begin_upload_region`, « au point de service seulement ») pour chaque appareil dont
    une forme porte des blocs de l'image ; la tranche des blocs est prise par le plan de chaque image
    dans la bande de tête. `reserve_frame_pools`, que nomme le §3.5, n'existe pas dans `t3dd_gpu` :
    seul `claim_image_cases` est appelé.
13. **L'adresse d'un bloc pour le nœud du verrou se lit par son nom** (`OutputImage::image_block(name)`),
    un `ImageBlockId` n'étant unique que dans sa contribution ; une passe qui lit un bloc
    s'enregistre à chaque image (sa bande nomme la tranche de l'image) jusqu'à G1.
14. **Une bande recordée se garde seulement si sa passe a une empreinte propre**, ne lit aucun bloc
    et n'écrit aucune lecture en retour : `CommandTape::keep` jette la bande qu'il refuse, et la
    couche ne dit pas d'avance si une bande nomme l'anneau d'envoi (`names_upload_ring` n'est pas
    publique). **Demande G7 à `gpu.md`** : `CommandTape::try_keep(self) -> Result<KeptTape,
    CommandTape>`, ou la lecture publique de ce fait.
15. **Le réglage `arena.scope = image`** donne le réservoir par image en vol (choix (b) de la question 2
    du mainteneur) : chaque sortie a un jeu de tas **par région de l'anneau d'envoi de son appareil**
    (les images en vol de l'appareil), et chaque transitoire un objet dans chacun ; une image prend le
    jeu de la région que l'appareil lui donne (`claim_image_cases`), et non son numéro modulo les images
    en vol de la sortie : l'appareil ne rend une région qu'une fois finie l'image d'avant sur elle,
    toutes ses sorties ensemble, si bien que l'attente par région couvre l'image qui a tenu ces objets,
    même avec plusieurs sorties sur un appareil ou une sortie qui a moins d'images en vol que de
    régions (`an_arena_per_image_follows_the_region_of_the_image`, deux sorties sur un appareil). Aucune
    image n'attend à son entrée l'image d'avant ; une transitoire ne porte une coupure d'alias que si une
    autre de la même image partage ses octets. Les places de bandes gardées d'une passe sont son
    **cycle** (cases d'une importation variable, couches d'un historique : leur plus petit commun
    multiple) fois ses **tours de région** (les régions, quand elle touche une transitoire de ce
    réservoir ; sinon un) : l'image `n` sur la région `r` prend la place `n mod cycle + cycle × (r mod
    tours)` (`FormPass::cycle`). `CompileInput` porte la portée et les régions (`regions`, lues de
    l'appareil, constantes pour sa vie : hors de la clé de forme). Le budget, son avertissement et
    `arena_bytes` comptent un réservoir par région (`an_arena_per_image_counts_every_case_against_the_budget`).
    **Une forme neuve placée dans les tas de la forme d'avant de sa sortie** (des tas assez grands,
    gardés) les reprend : à la première image de chaque région, pour chaque passe, toute transitoire
    placée qui n'a pas de coupure d'alias en reçoit une, depuis « tout ce qui précède » (ses octets sont
    ceux d'un objet de la forme d'avant) ; les bandes de cette image ne sont pas gardées, et la passe
    perd sa reprise sur cette région une fois son image soumise
    (`a_new_form_on_the_heaps_of_the_one_before_takes_them_over`). La reprise se tient **par passe et
    par région**, non par case : l'objet d'une transitoire ne dépend que de la région, et une passe d'un
    cycle de plus d'une image ne visite pas toutes ses cases
    (`a_new_form_takes_the_heaps_over_once_per_region_whatever_its_cycle`). `ImagePlan::case_of`
    devient `pub(crate)` : il prend la passe (son cycle et ses tours de région), qui n'est pas publique.
    `render_graph.memory.get` montre l'ensemble des réservoirs (`arena_bytes`) et celui d'une région
    (`region_arena_bytes`).
    Les tas de chaque case sont rendus à la fermeture comme au changement de forme
    (`the_heaps_of_every_case_are_given_back`). La mesure qui choisit entre les deux portées
    (`render_graph.arena.measure`) reste au lot `graphe-politiques`.
16. **Les coupures d'une passe de rendu** sont posées juste après l'ouverture de la passe (le
    recorder de `gpu.md` ouvre la passe de rendu dans `begin_render`) ; la réalisation les hisse
    devant la passe (`HeadCuts`). À confirmer par `gpu.md`.
17. **Le nombre d'unités au plus d'une passe longue** est le plus petit de ses éléments et des
    participants de la machine, lus à l'ouverture des sorties (`available_parallelism`) : il fixe
    ses places de bandes gardées, réservées à la compilation. À chaque image, ses unités suivent les
    mots qu'elle a enregistrés la dernière fois contre les mots de l'image divisés par ces
    participants ; une passe coupée autrement que la fois d'avant s'enregistre (ses bandes gardées
    ne vont plus). La borne de B-GPU-4 sur une carte à tuiles reste au lot `graphe-tuiles`.
18. **`render_graph.policy_measured`** n'est pas déclaré : il dit une mesure de la table, et les
    mesures sont au lot `graphe-politiques`, qui le déclare avec elles.
19. **`render_graph.pass_skipped` compte** les passes sautées depuis le point de service d'avant ;
    **`render_graph.import_lost`** se dit une fois, puis de nouveau quand une perte suit un retour ;
    **`render_graph.pass_state_changed`** se dit au point de service qui suit la commande.
20. **Le banc `bench/graphe-rendu` n'est pas écrit.** Le cadre à deux constructions de
    `bench/shared` (`bench_runner::pair`) compare la crate de la tête à celle de la référence ; sur
    `develop`, `t3dd_render_graph` est encore vide, si bien que le programme mesuré ne se construit
    pas contre la référence avant la fusion de ce lot. Le banc s'écrit après cette fusion, ou, si le
    conducteur le veut avant, en une construction qui compare les réglages (`order`, `kept.enabled`,
    `skip_unchanged`) dans un même bâti.

21. **Un jeton porte sa contribution** (écart à la constante du §9, « taille d'un jeton : 32 bits ») :
    `UseToken` tient l'identifiant de sa contribution (32 bits) et son mot (rang de passe sur 16,
    rang d'usage sur 16), soit 64 bits ; `ImageBlockId` tient aussi sa contribution. Sans elle, un
    jeton ou un bloc d'une autre contribution, aux mêmes rangs, se résolvait dans la passe (relecture
    complète du 2026-12-14). Un refus est compté (`tokens_refused`) et rend la texture neutre.
22. **`PassContext::texture(token)` et `PassContext::buffer(token)`** rendent l'objet de la carte
    d'un usage, pour une passe de copie (la copie de la mire de `present`) ; un refus est compté.
23. **`storage_read`, `storage_write`, `storage_rw` d'une texture prennent une plage**
    (`Option<SubresourceRange>`, comme `sample`) : un niveau d'une chaîne de niveaux s'écrit seul.
    Un accès non ordonné, lu ou écrit, prend la disposition générale (une vue de stockage la demande).
24. **Une profondeur en lecture seule dont le chargement n'est pas `Load`** (un effacement) est une
    écriture entière de la ressource.
25. **Une ressource gardée par une passe `keeps_output`, sans exportation**, sort de chaque image par
    son dernier usage dans l'ordre compilé, et y rentre de même : jamais « indéfinie » (une disposition
    depuis l'indéfini jetterait son contenu). Elle reste dans le graphe : aucune coupure de sortie. Une
    importation, une exportation, un historique sortent (`exits`) ; leurs coupures de sortie portent
    les écritures d'avant, celles de la passe ou d'une passe antérieure, vers l'usage de sortie, et,
    quand cet usage la réécrit (une écriture, un changement de disposition), toutes les lectures depuis
    la dernière écriture qui la couvre entière, comme l'entrée d'une passe ; une ressource seulement
    lue, qui sort dans la même disposition vers une lecture, n'en porte aucune.
26. **Un changement de disposition compte comme une écriture** pour les étapes, entre deux lectures
    comme vers `Present` (une coupure vers un usage sans étage, la présentation, ordonne quand même le
    changement après la passe) ; le rejeu strict le vérifie, ainsi que la sortie de chaque ressource.
27. **La coupure d'alias** est posée, en portée `device`, à la première passe de toute transitoire
    placée : ses octets sont ceux des images en vol d'avant et ceux des autres sorties ; en portée
    `image`, à celle d'une transitoire dont une autre de l'image partage les octets, et, à la première
    image de chaque région, **pour chaque passe**, d'une forme qui reprend les tas de la forme d'avant,
    à toute transitoire placée (point 15 : la reprise se tient par passe et par région). **En portée
    `device`, elle ne nomme aucun occupant** (« tout ce qui précède ») : d'autres images et d'autres
    sorties ont tenu les mêmes octets (`aliased_transients_share_ranges_on_every_backend`). En portée
    `image`, elle nomme l'unique ancien occupant quand il n'y en a qu'un, fini avant dans l'image et
    tenant **tous** ses octets ; sinon aucun. Le rejeu strict
    refuse une transitoire placée sans sa coupure. Un `Discard` d'entrée ne se pose que sur une texture.
28. **Une passe qui touche une importation variable et un historique** a pour **cycle** le plus petit
    commun multiple de leurs cases ; ses places sont ce cycle fois ses tours de région (point 15) :
    l'image `n` sur la région `r` prend la place `n mod cycle + cycle × (r mod tours)`, et chaque objet
    son tour `n mod cases` dans le cycle (au lieu du plus grand des deux).
29. **Les couches d'un historique neuf, et toute texture gardée ou exportée** faite avec sa forme,
    passent une fois, hors de l'image, de l'indéfini à la disposition que leur première image suppose
    (une bande de fond, `submit_background`, au point de service qui les crée), sous Direct3D 12, Vulkan
    et une console ; sous Metal, rien.
30. **Les objets neutres sont ceux de l'appareil, faits par le module** (`NeutralObjects`) : une texture
    1 × 1, lue et destination de copie, et un **tampon neutre**, chacun avec sa vue. **La taille du tampon
    est un réglage déclaré**, `render_graph.neutral.buffer_bytes` (256 octets par défaut, un bloc de
    constantes tel qu'un shader en lit d'un coup ; de 16 à 65 536 ; arrondie au mot de son
    remplissage ; prise au rechargement du module) : la couche ne publie ni l'alignement des vues de
    constantes ni la plus grande plage liée, auxquels la rattacher ; quand `gpu.md` publiera l'une ou
    l'autre, le défaut s'y rattache. Leur valeur (zéro) y est mise une fois hors de l'image, par une bande de
    fond (la copie d'un texel, le remplissage du tampon), puis la texture passe à la disposition d'une
    lecture ; tant qu'aucune région de fond de l'anneau n'est libre (le premier service de `gpu` les
    ouvre), la bande est retentée à chaque point de service. La couche n'en publie pas. Demande à
    `gpu.md` (G8, faible) : une texture et un tampon neutres publics de la couche rendraient ceux-ci
    inutiles.
31. **Les régions de l'anneau d'envoi des images** ne s'ouvrent qu'au point de service (`gpu.md`
    §3.8) ; chaque image d'une forme qui porte des blocs demande donc le service du module, qui les
    rouvre. **Demande à `gpu.md` (G9)** : que la couche rouvre elle-même la région d'une image une fois
    la carte passée (à la reprise des bandes, ou au service de `gpu`), ce qui retirerait cette demande
    par image. Une image perdue après la prise de ses cases rend sa prise (`claims`) : l'image suivante
    reprend la même région, dans l'ordre ; les réserves prises restent à la région, libres pour son
    image suivante (`gpu.md` §3.10, vérifié dans `t3dd_gpu`). Cette demande de service par image
    relève de l'écart du §13.1 « La garde des bandes qui lisent un bloc de l'image attend la racine
    d'image (G1) » : **à porter au mainteneur avec G9**.
32. **Les réglages et leur lecteur** : `render_graph.unused.window_ms` est lu par l'observation des
    usages jamais liés (§3.6), écrite dans ce lot avec l'événement `render_graph.declared_unused` (une
    cible, posée par le graphe lui-même, n'est jamais dite ; la fenêtre d'une passe part de son premier
    enregistrement) ; `render_graph.timing.per_pass` pose une
    portée de temps par unité enregistrée, nommée par la passe (`begin_timing`) ; **la lecture de ces
    temps et l'anneau de `render_graph.stats.history_ms`** attendent la lecture des horodatages de la
    couche (`gpu-L7`) : leur lecteur est ce lot-là, ou un lot de ce design qui le suit ;
    **`render_graph.policy.measure_on_first_open`** est lu par la mesure de la table de politique, au
    lot `graphe-politiques`. Aucun n'est retiré. `kept.enabled`, `skip_unchanged` et `record.split`
    sont lus par chaque image sans recompiler ; la clé de forme ne tient que ce qui change une forme
    (le **contenu** des contributions, point 48, capacité, images en vol, ordre, alias, coupures et portée résolues par la table de
    l'appareil, seuil d'avertissement, limites, portées de temps) : un réglage ou une ligne de la table
    ne recompile que les sorties qu'il touche.
33. **Les bascules des passes facultatives** sont des atomiques de l'image, gardées par la sortie d'une
    forme à la suivante ; `pass.enable` et `pass.disable` ne sont jamais « occupées » et ne disent rien
    pour une bascule sans effet ; les décisions de la dernière image se lisent à tout moment.
34. **Retirer une contribution, c'est la déposer vide** (`ContributionSink::withdraw` inchangé) ; une
    sortie sans contribution reçoit une forme vide, qui arrête la précédente et rend son réservoir.
35. **Les objets d'une forme remplacée** sont rendus quand son propriétaire prend le nouveau graphe ;
    les tas d'un réservoir remplacé, quand toutes les sorties de l'appareil ont pris un graphe lié aux
    tas en place. Avec la portée `image`, chaque sortie a ses tas, grandis seulement au besoin. Un refus
    rend tout ce que l'essai avait fait ; l'essai (clé et génération du réservoir) est noté, réussi ou
    non. La fin du module rend tout (sorties, tas, texture neutre). Une pression de mémoire
    (`trim`) rend les réservoirs au point de service qu'elle demande.
36. **Codes** : `render_graph.device_ended` (la porte de l'appareil fermée) ; `RenderGraphError::Refused`
    porte le code de la couche qui a refusé (la carte, l'ordonnanceur) ; `render_graph.unknown_anchor`
    dit aussi une déclaration d'écritures concurrentes qui ne nomme aucune passe.
    `render_graph.policy.set` refuse un appareil sans sortie ou un choix d'une autre sorte ;
    `render_graph.policy.list` écrit chaque ligne `appareil sorte choix comment`, dans les mots que
    `policy.set` lit.
37. **Le bloc de l'image pour le nœud du verrou** se résout une fois, hors de l'image
    (`OutputImage::block_slot(name)`), puis se lit à chaque image (`block_address(slot)`, deux lectures
    atomiques) ; la tranche des blocs n'est plus remise à zéro à chaque image : chaque bloc est écrit par
    son auteur ou par le verrou (§3.16). Précise le point 13.
38. **L'ordre à pic mémoire bas, pistes du banc** (DEC-313, sources vérifiées) : le programme linéaire
    en nombres entiers d'arXiv 2308.13898 (Zhong et al., 2023 : l'ordre optimal d'un graphe de calcul,
    l'ordre seulement), MemoriaNova (ACM TACO 22(1), 2025), les ordres certifiés d'arXiv 2610.23328
    (Fomin et al., 2026) ; `bench/graphe-rendu` compare leurs pics à celui de l'ordre `memory`.
    **`lower_bound` est le pic de l'ordre retenu** (la somme des tailles vivantes à sa pire passe), la
    borne basse du placement de cet ordre, **pas l'optimum** sur tous les ordres.
39. **Une passe sans usage** est une passe de calcul, jamais une copie ; **`PassKind` est celui de
    `t3dd_gpu`**, et la table de politique prend `Option` pour « par la table » (pas de type propre).
40. **Une plage sur une importation est refusée** (`render_graph.range_on_import`) : `import_texture`
    ne porte pas les niveaux et couches de l'importation (point 5 (e)), si bien qu'une importation
    s'emploie entière, jusqu'à ce que sa déclaration les porte.
41. **Une image perdue rend sa prise** seulement si aucune autre prise n'est venue entre-temps
    (`compare_exchange`) ; sinon rien n'est défait, le tour avance.

42. **Les essais du §12** (critère de fin) :
    - écrits dans ce lot : `compilation_never_stalls_the_image` (la compilation tourne au point de
      service, point 11 : l'essai montre l'ancienne forme qui continue, ses objets tenus, jusqu'à la
      prise du nouveau graphe ; **la preuve est partielle** : il ne montre pas une compilation en
      fond pendant que l'image tourne, ni son annulation ; **l'essai complet va au lot
      `graphe-compilation-de-fond`**), `guard_band_enlarges_the_rendered_extent`,
      `recording_spreads_over_participants` (à un et quatre participants, les unités et leurs
      éléments dans l'ordre de soumission, enregistrées dans le désordre),
      `every_setting_combination_compiles_the_strict_replay` (ordre, coupures, alias, portée, sur
      les cinq colonnes simulées), `kept_tapes_do_not_survive_a_new_form`,
      `a_refused_tape_loses_one_image_at_most`, la forme à une file de
      `aliased_transients_on_two_queues_never_overlap_in_time`, `undeclared_resource_cannot_be_bound`
      (avec son essai de non-compilation), `lock_node_rewrites_the_camera_block_seen_by_every_pass`,
      `declared_unused_is_reported_not_removed` (la voie de l'observation de
      `declared_unused_is_reported_and_dropped` : un usage jamais lié est dit, jamais retiré),
      `a_lost_import_from_another_process_reads_the_neutral_texture` (une importation perdue est
      lue par l'objet neutre de sa sorte, texture ou tampon, à chaque image, jusqu'à son retour ;
      la passe qui l'écrit est sautée ; point 47) ;
    - **ne peuvent pas encore s'écrire**, chacun avec ce qui le portera :
      `memory_and_declared_orders_give_the_same_image` — comparer deux images au pixel près demande
      des passes qui dessinent (pipelines, `gpu-L6`) et la relecture d'une ressource du graphe
      (`render_graph.resource.export`, lot `graphe-diagnostic`) ; avec des effacements et des copies
      seuls, l'égalité est vraie par construction ; il part avec `graphe-diagnostic` ;
      `binding_a_removed_token_gives_the_neutral_index_and_recompiles` et
      `declared_unused_is_reported_and_dropped` lui-même, sa voie de retrait — toujours promis : aucun
      jeton n'est retiré sans la réflexion des
      pipelines (`shaders-et-pipelines.md`, demande S1) ; ils partent avec son premier lot ;
      `a_texture_awaiting_residency_reads_the_neutral_texture_and_keeps_the_image` — la couche ne
      publie que le compte des ressources en attente (`awaiting_residency`), pas l'état d'une
      ressource : **demande G10 à `gpu.md`** (l'état de résidence d'une texture importée, lu par
      le plan) ; il part avec elle ; `pipeline_not_ready_skips_its_group` et
      `recompiling_the_graph_compiles_no_pipeline` — la couche n'a pas encore d'état des pipelines
      ni le compteur de C-3 (`gpu-L6`) ; `pass_timings_are_read_without_serializing` — les portées
      de temps sont posées (point 32), leur relecture attend `gpu-L7` ; la forme à deux files de
      `aliased_transients_on_two_queues_never_overlap_in_time` part avec `graphe-politiques` ;
    - la valeur vue par chaque passe dans `lock_node_rewrites_the_camera_block_seen_by_every_pass` :
      l'essai vérifie que chaque passe lit l'adresse que le verrou réécrit ; la réécriture elle-même
      (`rewrite_before_submit`, P166) n'est pas publique dans la couche : la valeur lue part avec le
      lot de `gpu.md` qui la publie.
43. **Le poids du module dans un jeu livré** (§12, « Module au choix ») se mesure au lot
    `graphe-sortie`, quand `examples/p2-fenetre` passe par le graphe.
44. **`keep_declared`** est tenu par chaque usage et montré par `render_graph.pass.get`
    (`ressource:disposition:kept`) ; son lecteur, le retrait sur preuve de la réflexion, attend la
    réflexion des shaders (point 42).
45. **Un réglage sans lecteur encore** (`render_graph.policy.measure_on_first_open` ;
    `render_graph.stats.history_ms` est lu depuis le point 54) le dit dans sa description (« not read yet: it
    arrives with … ») ; l'avertissement de `setting.set` qu'exige REG-14 n'a pas de voie dans le
    registre des réglages : **demande R1 à `reglages.md`** — une déclaration « pas encore lu » d'un
    réglage, que `setting.set` rend en avertissement.
46. **Les empreintes de l'image** prennent le mélangeur unique du socle (`t3dd_base::mix`, la
    finalisation de SplitMix64 : Steele, Lea et Flood, *Fast splittable pseudorandom number
    generators*, OOPSLA 2014, doi:10.1145/2660193.2660195 ; aussi pris par `t3dd_tasks`) ; la clé de forme, le hachage de contenu
    de `t3dd_collections` (§3.7). Un jeton d'une autre sorte donné à `texture`, `buffer` ou `range`
    est compté comme un refus. Une unité et un compte d'unités tiennent seize bits : le nombre
    d'unités d'une passe y est borné à la compilation.

47. **Une importation perdue** (son producteur parti) : une passe qui la **lit** par un shader reçoit
    l'objet neutre de sa sorte (point 30) par `bind` et `range` — la texture neutre pour une texture, le
    tampon neutre et sa plage entière pour un tampon (la taille que dit le réglage
    `render_graph.neutral.buffer_bytes`, 256 octets par défaut), jamais l'indice d'une texture pour un tampon ;
    aucune image n'est perdue pour elle. **Une copie n'en reçoit jamais** : `texture` et `buffer`
    refusent une importation perdue, comptée (`tokens_refused`), l'étendue de l'objet neutre n'étant pas
    celle de l'importation. Une passe qui l'**écrit** ou **copie depuis elle** est sautée
    (`SkipReason::ImportLost`, dite `skipped_import_lost`) et ses bandes gardées sont oubliées dès que la
    perte est vue, même si la passe, facultative, est éteinte à la même image
    (`a_switched_off_writer_of_a_lost_import_forgets_its_tapes`) : elle s'enregistre de nouveau à son
    retour. La perte entre dans les entrées de toute passe qui touche l'importation, lue ou écrite :
    aucune bande gardée n'est reprise de part et d'autre de la perte
    (`a_lost_import_from_another_process_is_counted_and_skips_its_writer`).
    **La lecture d'un tampon perdu est bornée** : la vue que `bind` donne est celle du tampon neutre
    lui-même, de 256 octets, et `range` en rend la plage entière ; un shader qui lit par la plage qu'on
    lui donne n'en sort jamais. Un shader qui lirait au-delà, d'après la taille qu'il suppose à
    l'importation, sort de la vue liée : l'accès robuste de Vulkan et de Direct3D 12 y lit zéro ; sous
    Metal, qui ne le garantit pas, la règle est de lire par la plage donnée.
    **Notés, sans correction, faute d'appelant aujourd'hui** (relecture du 2026-12-14, tour 5) :
    (a) un échec d'envoi d'une bande (`push` refusé) marque sa passe cassée, pas encore ses lecteurs,
    qui liraient ce qu'elle n'a pas écrit — la règle à tenir : les marquer comme pour une faute ;
    (b) les coupures et l'en-tête d'une passe qui lit une importation perdue nomment encore l'objet de
    l'importation, et non l'objet neutre — la règle à tenir : des coupures et un en-tête de repli, liés
    à l'objet neutre, choisis comme `taking_over` ; (c) une passe sautée parce qu'elle écrit une
    importation perdue, qui écrit aussi une transitoire, laisse ses lecteurs lire des octets jamais
    écrits — **la règle à tenir quand le premier appelant arrivera : sauter aussi le groupe de la
    passe** (elle et ce qui lit ses transitoires, comme une passe facultative éteinte).
48. **La clé de forme** (§3.7) : son premier mot est le **contenu des déclarations** des
    contributions (`content_word`, le hachage de contenu de leurs ressources, importations et cellules
    de version, passes, usages, drapeaux, pipelines, ancres, blocs de l'image), et non un numéro de
    dépôt : **une contribution identique déposée de nouveau ne recompile rien** et garde la forme, ses
    objets et son placement (D16) ; une variante se retrouvera par sa clé (`graphe-variantes`). **Le
    code des passes, lui, est toujours pris du nouveau dépôt** (décision de l'agent qui conduit,
    2026-12-14) : au point de service, hors de l'image, le module fait une nouvelle image de la même
    forme, où chaque passe reçoit le code de son rang (sa contribution, son rang dans elle, son nom),
    sur les mêmes objets et les mêmes tables liées ; son propriétaire la prend comme tout graphe neuf
    (`ServeReport::codes_taken`). **Les bandes gardées de l'ancien code ne sont jamais rejouées** : le
    §3.13 fait de l'empreinte ce dont l'enregistrement dépend *hors du graphe* et ne dit pas qu'elle
    couvre un changement du code lui-même ; le plus sûr est retenu — la nouvelle image part sans bande
    gardée, chaque passe s'enregistre une fois avec son nouveau code, puis garde sa bande comme avant.
    Un dépôt prend la place de la contribution d'avant, à son rang : l'ordre, donc le contenu, ne bouge
    pas (`the_same_contribution_deposited_again_keeps_its_form_and_takes_its_code`). **Le code n'est
    pris que si le contenu du dépôt est celui dont la forme en place a été compilée** (le mot de
    contenu de l'image en place, gardé avec elle) : jamais greffé sur une forme d'autres déclarations
    (`a_refused_contribution_deposited_again_is_never_grafted_onto_the_form_in_place`). **Une sortie en
    refus qui reçoit de nouveau les mêmes déclarations est réessayée** : son essai est oublié, un refus
    passager (la carte, l'ordonnanceur) ne reste pas. Les cellules de version sont nommées dans le
    contenu par un numéro tiré d'un compteur à leur création, jamais par leur adresse, qu'une cellule
    neuve pourrait reprendre. L'essai d'une sortie
    (`tried`) garde ses onze mots tels quels, comparés exactement à chaque point de service ; la clé
    (le hachage des onze mots) n'est calculée que quand ils changent, et `render_graph.output.list` la
    montre (`shape_key`, en hexadécimal). Rien n'est refait quand rien ne change
    (`the_shape_key_is_hashed_only_when_its_words_change`).
49. **Les transitoires qui partagent des octets** (le choix des coupures d'alias) : en portée
    `device`, toute transitoire placée, sans liste ni tri ; en portée `image`, un tri par classe et par
    adresse d'une liste des placements, puis un seul balayage qui garde la fin la plus haute de la
    série en cours (O(T log T) au lieu de comparer chaque paire) : le balayage de Shamos et Hoey
    (*Geometric intersection problems*, FOCS 1976, doi:10.1109/SFCS.1976.16), ici en une dimension
    (DEC-313, vérifié le 2026-12-14). La compilation et le rejeu strict appellent le même calcul ; le
    rejeu lui donne les placements de la forme sans les recopier d'abord (la liste triée est la seule
    qu'il fait) (`aliased_ranges_are_found_by_one_sweep`). Sans partage (`alias.mode = off`), chaque
    transitoire se pose au-dessus du haut courant de sa classe, tenu à mesure, sans relire celles
    déjà posées.
50. **Le mélangeur unique du socle** reste la seule écriture de SplitMix64 dans le moteur (Steele, Lea
    et Flood, *Fast splittable pseudorandom number generators*, OOPSLA 2014,
    doi:10.1145/2660193.2660195). **`t3dd_base` gagne le module `mix`** : `finalize` (la finalisation
    seule), `split_mix` (un pas depuis une valeur), `mix_into` (une valeur mêlée à un état) et `next`
    (le pas suivant d'une suite : l'état avancé de son incrément, puis finalisé). Le format de scène y
    mélange ses identités en éclats, **avec les mêmes bits** (mêmes constantes, mêmes décalages :
    vérifié par `shards_keep_the_bits_of_the_format`) ; les tirages d'essai de l'horloge et des
    graphes tirés de ce lot passent par `next` (la même suite qu'avant, aux mêmes valeurs) ; les
    scripts du monde de l'ECS par `split_mix`. **Exceptions de fichiers hors du lot**, pour cette seule
    raison : `crates/t3dd_base/src/mix.rs` (neuf), `crates/t3dd_base/src/lib.rs` (sa ligne `pub mod
    mix`), `crates/t3dd_tasks/src/graph/run.rs` (le brassage de l'ordre des nœuds prend `split_mix`, sa
    copie retirée), `crates/t3dd_scene/src/format/syntax/write.rs`, `crates/t3dd_frame/src/clock/real.rs`,
    `crates/t3dd_ecs/tests/common/mix.rs` et `crates/t3dd_ecs/tests/l5_architectures/reference.txt`
    (les empreintes de référence, remises une fois : le monde de l'essai tire ses corps par
    `split_mix`, et non plus par son mélangeur à lui ; `next` ne les touche pas, vérifié). **Note
    jumelle** : `core.md` amendement 87 (validé avec cet amendement ; précisé par l'amendement 97 : `xorshift` et `GAMMA`, amendement 3 point 13). Pour les autres designs, une phrase chacun :
    **`ordonnanceur.md`** — le brassage d'essai de l'ordre des nœuds (`task.shuffle`) tire par
    `t3dd_base::mix::split_mix`, mêmes bits ; **`scene.md`** — l'éclat d'une identité se calcule par
    `t3dd_base::mix::finalize`, bits du format inchangés ; **`frame.md`** — rien de son comportement, un
    tirage d'essai de l'horloge seulement ; **`ecs.md`** — rien de son comportement, le mélangeur des
    essais de `l5_world` et `l5_architectures` seulement. Reste hors du moteur
    `bench/shared/src/split_mix.rs`, le générateur des bancs, qui ne dépend d'aucune crate du moteur
    (deux constructions comparées).

51. **Metal** (critère de fin du §14) : le vrai backend Metal n'exécute pas encore de dessin ni de
    copie enregistrés par une bande — les lots `metal-pont-dessin` (la frontière qui pose les commandes
    de rendu) et `metal-dessin` (leur réalisation) ne sont pas fusionnés. **Sont en attente sur Metal**,
    pour cette raison, tous les essais qui jouent une image sur un appareil : ceux de `nodes_tests`
    (le plan, l'enregistrement, le rassemblement, les bandes gardées, les unités d'une passe longue,
    `lock_node_rewrites_the_camera_block_seen_by_every_pass`,
    `a_lost_import_from_another_process_reads_the_neutral_texture`,
    `a_refused_tape_loses_one_image_at_most`, `recording_spreads_over_participants`,
    `image_graph_allocates_nothing_once_warm`) et ceux de `graphs_tests` qui font des objets et jouent
    des images (`compilation_never_stalls_the_image`, `kept_tapes_do_not_survive_a_new_form`,
    `undeclared_resource_cannot_be_bound`, les réservoirs par image en vol, les objets neutres), en
    attente de **`metal-pont-dessin` puis `metal-dessin`**. Les essais de la compilation et du plan
    (`compile/tests.rs`, `image_tests.rs`), sans appareil, tournent partout. Le critère de fin du §14
    le dit.

52. **Les réglages dans l'éditeur** : ils sont déclarés et listés par `setting.list` ; ils n'entrent
    dans la fenêtre des réglages de l'éditeur qu'avec le module dans l'hôte du moteur de l'éditeur :
    **`graphe-sortie` les y fait entrer** (`crates/t3dd_editor/src/engine_host.rs`, sa liste `MODULES`),
    avec le module lui-même. Le manuel le dit.

53. **Le banc** `bench/graphe-rendu`, ses fichiers et son critère sont **transférés au lot
    `graphe-banc`** (§12, §14), qui le mesure avant et après `graphe-compilation-de-fond` (`core.md`
    amendement 86 point 12 bis). Le point 20 se ferme ainsi.

54. **Les commandes du §9 que ce lot écrit**, complétées telles que la table les promet (conformité du
    2026-12-14, G3) : `status` (par appareil, son réservoir, sa taille et son pic ; par sortie, sa clé de
    forme, son étendue, sa capacité, son dernier refus avec son code, sa passe et sa ressource, ses
    compteurs ; les chemins bloqués, chacun ce qui manque et pourquoi) ; `output.list` (appareil,
    contributions, version de forme par sa clé) ; `graph.get` (`detail?` : `summary`, `passes`,
    `full`) ; `pass.list` (contribution, nature, file, chaîne, unités, état de la dernière image, mots
    de sa bande) ; `pass.get` (argument `pass` ; usages, coupures, groupe de saut, empreinte) ;
    `pass.enable` et `pass.disable` (argument `pass`) ; `resource.list` (sorte, description, vie,
    place, alias) ; `resource.get` (argument `resource` ; ses usages) ; `memory.get` (`output?` :
    sans lui, chaque appareil, ses tas par classe, son pic, sa génération, et chaque sortie ; ses
    ressources par plage) ; `timing.read` (`images?` ; **le temps processeur des trois nœuds par
    image**, mesuré par nœud au chronomètre de son fil, gardé dans un anneau fait avec la forme,
    sans allocation à l'image, rendu dans la fenêtre de `render_graph.stats.history_ms`) ;
    `stats.read` (chaque compte nommé, ceux des compilations avec eux) ; `policy.list` (`device?` ;
    chaque ligne en champs : sorte, choix, décision, gain mesuré) ; `policy.set` (`key?`, refusé sur
    `cuts` et `arena`, qui n'ont qu'une ligne). Un essai par commande sur le backend de référence
    (`commands_tests.rs`). **Le nombre d'images de l'anneau** est un réglage déclaré,
    `render_graph.stats.history_images` (256), et non la durée divisée par la période de la sortie la
    plus rapide (§9) : le graphe ne lit aucune période de sortie ; `history_ms` borne ce que rend la
    lecture. **La promesse du §3.15 et du §9 n'est pas retirée** (décision de l'agent qui conduit,
    DEC-264) : la taille de l'anneau égale à `history_ms` divisé par la période de la sortie la plus
    rapide, relue quand elle change, est **reportée au lot `graphe-sortie`**, qui branche les sorties
    et lira leur période dès que `present` la donne ; d'ici là, `history_images` est un **plancher
    provisoire**. **Ce que le moteur renvoie ne nomme ni lot ni demande du plan** : les chemins
    bloqués de `status`, `card_why` et les descriptions des champs disent ce qui manque en mots
    d'utilisation, en anglais. Le résumé du plan de `memory.trim` dit ce qu'il fait : le réservoir
    d'un appareil tenu au-delà de ce que ses formes demandent est lâché, refait à leur taille au point
    de service suivant, ses sorties liées de nouveau ; les réservoirs d'une sortie par image en vol
    n'y sont pas. Il prend effet au **rechargement du module** (le plus simple : l'anneau est fait avec
    l'image de chaque forme, jamais sur le chemin d'une image). `status` dit aussi la phrase d'un refus
    (`failed_message`) ; `graph.get` avec `passes` donne les usages de chaque passe ; `pass.get` ne
    donne pas d'empreinte pour une passe qui n'en a pas à elle (`Stamp::ALWAYS`) ; `resource.get` écrit
    ses usages comme `pass.get` (`passe:disposition`, puis `:kept`). **Reporté par écrit, avec le lot qui le porte** : les temps de la carte par passe
    (`pass.get`, `timing.read`) — `gpu-L7`, la relecture des horodatages ; la date d'une mesure de la
    table (`policy.list`) — `graphe-politiques`, qui écrit les mesures ; « la compilation en cours »
    (`status`) — `graphe-compilation-de-fond`, une compilation n'étant jamais en cours hors du point de
    service aujourd'hui ; la file et la chaîne (`pass.list`) disent `main` et rien tant que
    `graphe-politiques` et `graphe-tuiles` ne sont pas là. **Les mots des événements** restent les six
    mots que la couche des événements émet (`TopicEmitter::emit`) : leur donner des noms change le
    format des événements de tous les modules, non quelques lignes — reporté au lot
    **`commandes-evenements-nommes`**, par un amendement de `commandes.md` (un événement porte des
    champs nommés ; demande inscrite au §13.6). Un tampon de l'anneau d'envoi demandé par `buffer` pour
    une copie est refusé et compté, comme un jeton refusé.

### Amendement 2 — la retenue de chargement du module et ses dépôts de formes (note jumelle de `core.md` amendement 90, point 5 (a)) (2026-12-14 ; **validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`)** : il ajoute un comportement du module et ne retire rien ; écrit par l'architecte sur la branche `design/amendements-shaders`, partie de `develop` à `41401e338`, sur la décision de l'agent qui conduit du 2026-12-14, **repris deux fois le même jour**, après la première lecture de conformité (G11, G12, M11, M15) puis après la seconde (M9, et G-N1 de `core.md` 90 : son `done` réveille `shader`) ; **numéro** : 2, vérifié libre le 2026-12-14 sur `develop` (aucun amendement), sur toutes les branches locales et distantes (l'amendement 1 est sur `lot/graphe-L1`, validé, non fusionné : l'agent qui conduit range 1 puis 2 à la fusion) et dans les fichiers des seize arbres de `git worktree list` ; **aucune promesse retirée (DEC-264)** : S1 reste tenue telle que le §3.6 l'écrit, la forme compilée tient la liste de ses pipelines et une recompilation n'en crée aucun ; aucun réglage, aucune commande, aucun code d'erreur, aucune dépendance neufs ; aucun `unsafe`). Le statut et le bloc « Validation » ne changent pas.

1. **Pourquoi.** Le §3.6 dit que la liste des pipelines d'une forme compilée est « donnée à `shaders-et-pipelines.md` au chargement ». Comme la façade ne dépend d'aucun module et que `shader` ne dépend pas de ce module (`shaders-et-pipelines.md` §3.7), la remise passe par la **fenêtre de chargement** et le **dépôt** du contrat des modules (`core.md` amendement 90, points 2 et 3). Cet amendement dit ce que fait ce module ; rien de la compilation, des formes ni de la liste ne change.
2. **Les déclarations.** Le module déclare qu'il dépose dans `render.shape_pipelines` (`Declarations::loading_depot_posts`) et prend **une retenue de chargement** à son installation (`ModuleOpener::loading_hold`). Sans module `shader` présent, le dépôt n'a pas de preneur (`LoadingDepot::taken()` faux) : le module ne dépose rien et ne fait rien de plus qu'aujourd'hui (D16).
3. **Ce qu'il dépose.** (a) **Chaque forme compilée qui entre en place ou en variante gardée** (§3.7, §3.9), au point de service où elle est reçue : une valeur `t3dd_gpu::ShapePipelines { device, owner, pipelines }`, où `pipelines` est la liste que la forme tient déjà et `owner` l'identité de cette forme : **les 8 bits de tête sont le préfixe du graphe de rendu** (`OWNER_PREFIX_RENDER_GRAPH`, `Fixed (structure)`), pour que l'espace des propriétaires d'`OwnerKey` (formes, assets, sorties, `shaders-et-pipelines.md` §4) ne se recouvre jamais entre modules ; les 56 bits suivants, la place de la sortie et le numéro de la forme, jamais réemployés pendant la vie du module (repris F5). **Demande de suivi à `shaders-et-pipelines.md`** : chaque autre propriétaire d'`OwnerKey` prend son propre préfixe, et la table des préfixes vit avec `OwnerKey`. (b) **Chaque forme lâchée** — variante évincée au-delà de `render_graph.cache.variants`, sortie retirée, module éteint (§2, « Éteint en marche ») — : `t3dd_gpu::ShapeReleased { device, owner }`. Une variante gardée sans ses objets de la carte (mémoire sous pression, §3.9) n'est pas lâchée : ses pipelines restent demandés. (c) **Pendant et hors d'une fenêtre**, par la même voie : une forme compilée après le chargement trouve ses pipelines déjà prêts (`shaders-et-pipelines.md` §3.8), rien n'est créé. (d) **Dépôt plein** (`module.loading_depot_full`) : la valeur rendue est gardée dans une liste du module et redéposée à son point de service suivant, dans l'ordre ; jamais perdue ; **ce point de service est demandé par le preneur** quand il libère de la place (`core.md` amendement 90, point 3 (c), repris M9) ; essai `full_depot_poster_is_woken_when_room_returns`. Une forme qui part de la place avant que son dépôt soit pris est déposée quand même, puis lâchée : `shader` voit les deux dans l'ordre. (e) **Un preneur tardif ou relancé** (repris G11) : à chaque point de service, le module lit `LoadingDepot::taker_life()` (`core.md` amendement 90, point 3) ; quand le numéro change (`shader` démarré après les formes, rallumé ou relancé), il **redépose toutes ses formes vivantes**, en place et variantes gardées, dans l'ordre de leurs sorties.
4. **Quand il dit « fini ».** À l'ouverture d'une fenêtre `e` (lue par `LoadingWatch::phase()` au point de service), le module note les sorties qui ont une compilation en cours ou une contribution en attente ; il dit `done(e)` quand **chacune a sa forme en place pour la configuration de la fenêtre et qu'elle est déposée** (aucune valeur dans sa liste de redépôt) ; `set_pending` donne le nombre de sorties restantes. Une sortie sans contribution ne retient rien. **Une compilation interrompue ou annulée pendant une fenêtre ouverte** (`Cancelled` ou `Interrupted`, amendement 1 point 11, qui la laisse se reposer à la contribution suivante) **est relancée d'office** au point de service suivant, sans attendre une contribution : sinon la sortie retiendrait la fenêtre pour toujours (repris G12). **Une compilation refusée** (§3.14) compte pour finie : la sortie garde sa forme d'avant, et l'erreur est dite par son code ; la fenêtre ne reste pas ouverte pour elle. La fin de la fenêtre attend ensuite la porte de `shader` (`core.md` amendement 90, point 5 (b)) ; **son `done(e)` réveille `shader`**, preneur de son dépôt (`core.md` amendement 90, point 2 (e), repris G-N1).
5. **Coût.** Par forme compilée, une boîte et une copie de sa liste de pipelines, au point de service, hors de l'image ; par ouverture de fenêtre, une lecture par sortie ; dans l'image, rien. Essais (lot `porte-chargement-modules`) : `compiled_shape_is_posted_with_its_pipelines`, `dropped_variant_is_posted_released`, `full_depot_reposts_in_order`, `hold_done_once_every_output_has_its_shape`, `refused_compilation_does_not_hold_the_window`, `interrupted_compilation_is_restarted_during_a_window` (une compilation annulée par l'essai pendant une fenêtre ouverte, aucune contribution de plus : la fenêtre se ferme quand même ; faute posée : la relance retirée, la fenêtre reste ouverte jusqu'à l'échéance de l'essai), `late_taker_receives_every_live_shape`, `restarted_taker_receives_them_again`, `no_taker_posts_nothing`.
6. **Le lot.** Écrit par **`porte-chargement-modules`** (`core.md` amendement 90, point 6 (b)) : fichier neuf `crates/t3dd_render_graph/src/loading.rs` et ses essais ; par exception, dite au départ, la ligne de déclaration et de retenue dans `src/module.rs` et les deux appels (forme reçue, forme lâchée) dans `src/graphs.rs`. Ces deux fichiers passent au lot `graphe-compilation-de-fond` après `graphe-L1` (amendement 1, point 11 (4)) : **`porte-chargement-modules` part après la fusion de `graphe-L1` et de `graphe-compilation-de-fond`**.
7. **Défauts.** **D6** : `mark_loading_done` n'arrive qu'après que les formes du chargement sont déposées et leurs pipelines prêts. **D13** : l'image continue pendant la fenêtre, la compilation reste en fond. **D16** : sans preneur ou sans changement, rien n'est déposé ni lu. **D4** : rien n'est alloué dans l'image. Les autres : sans objet pour cette note ; le §7 tient. **État de l'art (DEC-313)** : sans objet propre ; la méthode (suivi d'achèvement avant transition, sans minuterie) est sourcée dans `core.md` amendement 90.
8. **L'accusé d'un remplacement de pipeline** (pour `gpu.md` amendement 67 ligne 4, repris M11). Le module prend `GpuDevice::register_reads_reader()` à son installation ; au sujet `gpu.pipeline.replaced` avec `reads_differ: true`, il recompile les formes qui déclarent ce pipeline (une contribution de forme, §3.7), relit ses lectures, et rend `ReadsReader::acknowledge(id, generation)` quand la forme neuve est en place, ou `ReadsReader::refuse(id, generation)` si sa validation (§3.14) la refuse ; la bascule de `gpu` n'a lieu qu'après l'accusé. Écrit par **`graphe-accord-pipelines`** (point 9). Essais `replaced_reads_are_acknowledged_after_recompile`, `refused_reads_are_reported_to_gpu`.
9. **Ligne de suivi pour le §13.6 de ce design : l'amendement en deux points que `shaders-et-pipelines.md` §13.6 demande pour le lot `graphe-accord-pipelines`** (repris M15) : (2) le refus des cibles qui ne s'accordent pas (`render_graph.target_mismatch`, sauf cibles flexibles sous Metal 4, lues par `pipeline_targets`), (3) les replis déclarés d'eux-mêmes (lus par `pipeline_fallbacks` et mis dans la liste de la forme), avec ses fichiers (`src/compile/pipeline_accord.rs`, `tests/pipeline_accord.rs`) et ses essais, tels que `shaders-et-pipelines.md` §13.6 les écrit ; plus l'accusé du point 8. **Il s'écrit en amendement de ce design avant le départ de `graphe-accord-pipelines`**, qui attend `graphe-L1` et `gpu-L6` et n'est pas sur le chemin de la première image ; d'ici là, le §13.6 de `shaders-et-pipelines.md` en tient le contenu.

### Amendement 3 — la compilation en travail de fond, telle que le lot `graphe-compilation-de-fond` la code (validé par l'agent qui conduit le 2026-12-15 (DEC-233), après une lecture de conformité, sa reprise et la relecture de la porte par l'agent qui conduit, `3c87193b8`)

**Brouillon, à valider par l'agent qui conduit (DEC-233).** Écrit le 2026-12-15 par l'architecte sur
la branche `design/render-graph-compilation-de-fond`, partie de `develop` à `705162e00`, sur la
consigne de l'agent qui conduit, après la lecture de conformité du point 11 de l'amendement 1 (écarts
G1, M1 à M8). **Il reprend** le point 11 de l'amendement 1 (validé), sa ligne
`graphe-compilation-de-fond` du §14 et la part du point 54 qui lui est renvoyée (« la compilation en
cours » de `render_graph.status`), pour que ce lot se code tel quel. **Numéro** : 3, vérifié libre le
2026-12-15 par `git log --all -S "Amendement 3" -- docs/design/render-graph.md` (aucun commit) et dans
les fichiers de `docs/design/render-graph.md` des onze arbres de `git worktree list` (deux
amendements au plus). **Note jumelle** : `core.md` amendement 100 (brouillon, même branche), pour deux
ajouts à `t3dd_module` (l'annulation d'un travail qui n'a pas commencé ; la lecture d'un ticket).
**Aucune promesse retirée (DEC-264)** : la compilation hors de l'image et hors du lot de service (§3.7,
amendement 1 point 11 (3)), l'annulation par ticket à une contribution nouvelle, la forme gardée sur
`Cancelled` et `Interrupted`, les deux priorités de l'inventaire (amendement 1 point 11 (2)), « la
compilation en cours » de `render_graph.status` (§9) sont tenues, et précisées ; les seuls mots retirés
sont ceux d'un mécanisme, « le compilateur prêté », qui n'a plus d'objet (point 2), et la sortie de la
tâche, qui ne compile plus le graphe de l'ordonnanceur (point 2) : ce que la personne obtient ne change
pas. **Précision d'un mécanisme** (décision de l'agent qui conduit, DEC-090 ; ce n'est pas un retrait
de promesse) : l'amendement 1 point 11 (3) disait « une contribution nouvelle pendant une compilation
annule l'ancienne par son ticket » ; désormais l'annulation est **toujours demandée par le ticket**,
mais elle ne prend effet que sur un travail dont aucun pas n'a tourné (`core.md` amendement 100 point 1),
et un travail dont le pas a commencé va au bout, sa forme mise en place (point 4 (c)). Raisons : un pas
indivisible déjà commencé ne pouvait de toute façon pas s'arrêter (`core.md` amendement 86 point 6 (c) :
« un pas indivisible déjà lancé finit son calcul ») ; et ce que la personne obtient s'améliore : la forme
avance pendant un glissé au lieu d'être jetée à chaque demande (point 4 (c), alternative (A)). **Un réglage neuf** (`render_graph.compile.retry_after_ms`, point 9) ; aucune commande, aucun code
d'erreur, aucun événement, aucune dépendance neufs ; aucun `unsafe`. Le statut et le bloc « Validation »
ne changent pas.

**Ce que la personne verra.** Rien, et c'est le but : quand une fenêtre grandit au-delà de sa marge,
qu'une vue s'ouvre ou qu'un niveau de rendu change, le plan du rendu se refait à côté ; les images
continuent avec l'ancien plan, puis prennent le nouveau ; le point de service de la piste principale ne
s'allonge plus du temps de la compilation. `render_graph.status` dit, par sortie, la compilation en
cours, sa priorité, son âge et son ticket.

**Ce que l'amendement fait mieux.** (a) **Contre le moteur étudié** (la spec, RDG-F1) : son graphe se
reconstruit et se compile à chaque image, sur le fil qui le soumet ; ici, une compilation par
changement de forme, hors de l'image **et** hors du lot de service, et jamais deux pour une même sortie
en même temps. (b) **C-10** : le pas de la piste principale ne porte plus la compilation (jusqu'à 1 ms
pour 300 passes et 1 000 ressources, le seuil du §3.7) ; **C-6** : le glissé d'une fenêtre ne coûte plus
une compilation par point de service. **C-11** : sans objet direct (même image) ; un graphe plus riche
se paie hors du temps de l'image. (c) **Mesure** : `bench/graphe-rendu`, scénario « recompilation »
(lot `graphe-banc`) : la durée du lot de service pendant un changement de forme au p99, avant (code de
`graphe-L1`) et après ce lot, seuil de `core.md` amendement 86 point 12 bis (le lot de service tient sa
part du pas) ; `bench/pacing`, scénario « recompilation en fond » (C-6, §12). Mesuré sur la machine de
mesure du moment ; ailleurs, conçu sans être mesuré (DEC-148).

**État de l'art (DEC-313)**, vérifié sur internet le 2026-12-15 : comment recompiler en fond sans
affamer la forme ni bloquer l'image.

| Moteur ou outil | Ce qu'il fait | Ce qu'on retient ou dépasse |
|-----------------|---------------|-----------------------------|
| Unity, Core RP 17, « compilation caching » du graphe de rendu (https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.0/manual/whats-new-17.html ; `RenderGraphGlobalSettings.enableCompilationCaching`, https://docs.unity3d.com/Packages/com.unity.render-pipelines.core@17.3/api/UnityEngine.Rendering.RenderGraphGlobalSettings.html, lus le 2026-12-15) | « to prevent Unity compiling the render graph each frame, there's now a caching system so Unity only compiles when the rendering is different from the previous frame » ; la compilation reste sur le fil qui prépare l'image | **retenu** : ne compiler qu'au changement (la clé de forme, §3.7) ; **dépassé** : la compilation quitte le fil de l'image et le lot de service ; la forme en place sert pendant ce temps |
| Bevy 0.20.1, `PipelineCache::process_queue` (https://docs.rs/bevy/latest/bevy/render/render_resource/struct.PipelineCache.html, lu le 2026-12-15) | « process the pipeline queue and create all pending pipelines if possible », appelé à chaque pas de rendu | **dépassé** : aucune file relue à chaque image ; la fin d'un travail réveille le point de service (`core.md` amendement 86, D16) |
| Java 21, `Future.cancel(boolean)` (https://docs.oracle.com/en/java/javase/21/docs/api/java.base/java/util/concurrent/Future.html, lu le 2026-12-15) | « if this task has not started when cancel is called, this task should never run » ; avec `false`, « in-progress tasks are allowed to complete », **mais le résultat est perdu** : `isCancelled()` rend vrai et `get()` lève `CancellationException` « if the computation was cancelled » | **retenu** : seulement « ce qui n'a pas commencé ne tourne jamais » (l'annulation d'un travail au repos, point 4 (c)) ; **dépassé** : jeter le résultat d'un calcul commencé, puis en relancer un autre, affame la forme quand les demandes viennent plus vite qu'un calcul ; ici un travail dont un pas a tourné n'est pas annulé, va au bout, et sa forme est employée |
| Kotlin, kotlinx.coroutines, `Flow.conflate()` (https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines.flow/conflate.html, lu le 2026-12-15) | « emitter is never suspended due to a slow collector, but collector always gets the most recent value emitted » : un seul traitement à la fois, mené au bout, puis la valeur la plus récente ; dans l'exemple de la page, un collecteur dix fois plus lent que l'émetteur traite 1, 10, 20, 30 | **retenu, c'est l'appui de la non-famine** : un seul travail à la fois par sortie, la dernière demande gardée, le travail en cours mené au bout et son résultat employé (point 4 (c)) ; **dépassé** : aucune file ni coroutine de plus, la demande se relit de l'état de la sortie |
| Kotlin, kotlinx.coroutines, `Flow.collectLatest` (https://kotlinlang.org/api/kotlinx.coroutines/kotlinx-coroutines-core/kotlinx.coroutines.flow/collect-latest.html, lu le 2026-12-15) | « when the original flow emits a new value then the action block for the previous value is cancelled » : dans l'exemple de la page, « 1 collected » n'est jamais écrit | **dépassé** : c'est la famine que la règle évite (alternative (A)) ; on n'annule qu'un travail dont aucun pas n'a tourné |
| tokio 1.54.2, canal `watch` (https://docs.rs/tokio/latest/tokio/sync/watch/index.html, lu le 2026-12-15) | « a multi-producer, multi-consumer channel that only retains the last sent value » | **retenu** : la dernière demande seule est gardée, les demandes intermédiaires se fondent ; **dépassé** : la demande n'est pas une valeur copiée ; elle se relit de l'état de la sortie au moment de la pose (point 4 (b)), sans canal ni allocation |
| tokio-util 0.7.20, `CancellationToken` (https://docs.rs/tokio-util/latest/tokio_util/sync/struct.CancellationToken.html, lu le 2026-12-15) | une annulation coopérative : la tâche lit le jeton | **retenu** : le travail lit `is_cancelled` en tête de son pas (point 3) ; un pas commencé n'est pas coupé (indivisible) |

Rien de cette table n'est propre à une plateforme : la règle tient sur toute machine, à toute largeur
de l'ordonnanceur (DEC-148) ; le cas d'une machine sans worker de service est au point 7 (d).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les passages amendés, cités** (M8 ; aucun n'est retiré, chacun se lit désormais comme suit). (a) **§3.7** : « sinon : **une tâche de compilation** part en bande `Deferred` (`Scheduler::spawn_boxed`, hors image : `ordonnanceur.md` §3.5) ; elle alloue librement, elle ne touche ni le monde ni la carte ; sa sortie est une **forme compilée** (`CompiledRenderGraph`) et le `GraphSpec` de l'ordonnanceur, compilé par le compilateur que le tableau des sorties prête (`OutputBoard::graph_compiler`) » se lit : **un travail de fond du module** (`ModuleOpener::spawn_background`, `core.md` amendement 86 ; non `spawn_boxed`, que l'amendement 86 point 16 garde à la façade et à l'hôte) part à la priorité du point 5 (`Interactive` : les workers attendus d'abord, puis l'étagère des pas indivisibles ; `Normal` : l'étagère des pas indivisibles de la bande `Deferred`, `core.md` amendement 88 point 1) ; il alloue librement, il ne touche ni le monde ni la carte ; **sa sortie est la forme compilée seule** (étapes 1 à 11 du §3.8) ; le graphe de l'ordonnanceur (étape 12) est compilé au point de service, à la reprise (point 2). La suite du §3.7, « Au point de service où la tâche a fini, le module : 1. crée les objets de la carte […] 4. garde l'ancienne forme comme variante », est tenue telle quelle, à `background_done`. (b) **§5**, ligne « compilation » : « une tâche en boîte, bande `Deferred` \| hors image, en fond \| aucune : elle reçoit une copie des déclarations et rend une forme » se lit : un travail de fond du module, aux priorités du point 5 \| hors image, hors du lot de service, en fond \| aucune : il reçoit ce que dit le point 3 et rend une forme ; la ligne suivante, « création des objets de la carte de la forme, liaison du graphe \| point de service », gagne le graphe de l'ordonnanceur (étape 12) et se fait à `background_done`. (c) **§3.4**, ligne « Cœurs du processeur », colonne « Très petite machine » : « la compilation tourne en bande `Deferred` entre deux images » se lit : sans worker de service, la compilation est prise par le participant attaché (le fil du conducteur) **hors de toute exécution ouverte** seulement (`core.md` amendement 88 point 1) ; le point 7 (d) dit ce qu'il en coûte. (d) **L'amendement 1, point 11 (3)** : « la compilation posée par `spawn_background`, avec une copie des déclarations et le compilateur prêté ; une contribution nouvelle pendant une compilation annule l'ancienne par son ticket, et `Cancelled(work)` rend le compilateur prêté ; `background_done` fait les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` laissent la forme en place, la compilation se reposant à la contribution ou au réglage suivant (D16) » se lit par les points 2 à 6 ci-dessous. (e) **Sa ligne du §14** (le lot `graphe-compilation-de-fond` : « `spawn_background` avec la copie des déclarations et le compilateur prêté, aux priorités `Interactive` et `Normal` de l'inventaire ; l'annulation par ticket à une contribution nouvelle ; `Cancelled(work)` qui rend le compilateur ; `background_done` qui fait les étapes 1 à 4 du §3.7 ; `Cancelled` ou `Interrupted` qui laissent la forme ») est remplacée au §14 par la ligne que dit le point 11, marquée. (f) **Le point 54** : « « la compilation en cours » (`status`) — `graphe-compilation-de-fond` » se ferme par le point 8. | §3.4, §3.7, §5, §14 ; amendement 1 points 11 et 54 |
| 2 | **Ce qui tourne où** (M1). **Dans le travail** : `compile(&sets, &input, footprints)` (`crates/t3dd_render_graph/src/compile/mod.rs`), soit les étapes 1 à 11 du §3.8 (rassembler, dépendances, élimination, groupes de saut, files, ordre, chaînes, vies, placement, coupures, plan d'enregistrement), et rien d'autre : une fonction pure de ce qu'elle reçoit. **À `background_done`** (`RunningModule::background_done`, au nœud S3, avant `serve`) : ce que fait aujourd'hui `RenderGraphs::make` après `compile` (`crates/t3dd_render_graph/src/graphs.rs`) — les tas du réservoir grandis s'il le faut, les objets neutres, les objets de la carte de la forme et sa liaison (`build`, `bind`, les premières dispositions de ses historiques soumises en fond), la case des bandes (`ImageTapesSlot`), l'image (`image_of`), **l'étape 12** (`image_graph`, `crates/t3dd_render_graph/src/nodes.rs`, compilé par le `GraphCompiler` que `ctx.output` prête à cet instant), puis **le dépôt** : le graphe prêt (`ready`), que son propriétaire prend (`take_ready_graph`) et remplace en place (§3.7, points 3 et 4), les objets de la forme remplacée gardés jusqu'à cette prise. **Pourquoi là** : les objets de la carte se créent au point de service (`gpu.md` §3.8, et `make` le fait déjà là) ; l'étape 12 lit l'image, qui tient ces objets. **« Le compilateur prêté » n'a plus d'objet** : `GraphCompiler` est `Copy` (`crates/t3dd_tasks/src/graph/api.rs`) et ne sert qu'à l'étape 12 ; le travail n'en tient aucun, n'emprunte rien au module, et `Cancelled(work)` ne rend rien que le module doive garder (point 4 (d)) ; sa lecture dans `core.md` est l'amendement 100 point 4. **Sans tableau des sorties à la reprise** (`ctx.output` absent, un hôte sans image) : rien n'est fait de la forme, qui est lâchée ; la demande reste en attente et se repose au premier `serve` qui a son compilateur (aujourd'hui, `serve` ne fait rien sans lui). | §3.7, §3.8 ; `graphs.rs`, `module.rs` |
| 3 | **Ce que reçoit le travail** (M2), et rien d'autre (`core.md` amendement 86 point 3). Esquisse (`crates/t3dd_render_graph/src/compile_work.rs`, neuf) : `pub struct CompileWork { output: RenderOutputId, sets: Vec<PassSet>, input: CompileInput, footprints: Arc<dyn FootprintSource + Send + Sync>, words: [u64; SHAPE_WORDS], capacity: [u32; t3dd_gpu::EXTENT_AXES], cuts: CutsMode, scope: ArenaScope, priority: JobPriority, clock: MonotonicClock, form: Option<Result<CompiledRenderGraph, RenderGraphError>>, took_ns: u64 }` (champs privés), qui réalise `BackgroundWork`. **Une fonction interne `fn run(&mut self, cancelled: bool)`** fait le travail : annulé, rien n'est compilé ; sinon elle compile, range le résultat et sa durée (`took_ns`, pour les compteurs du §3.15, lue sur `clock`, la copie de l'horloge du moteur que le module lui donne à la pose : `MonotonicClock` est `Copy`, `crates/t3dd_base/src/time.rs`) ; `step` appelle `self.run(ctx.is_cancelled())` **en tête**, puis rend `Done` ; le faux poseur des essais appelle `run` de même ; `name` rend `"render_graph.compile"`. (a) **La copie des déclarations** : `output.sets.clone()`, un `Vec<PassSet>` dont le code des passes est en `Arc<dyn PassRecord>` (amendement 1 point 2 : une copie compte les références, ne copie aucun code) ; la forme en place garde le sien jusqu'à l'échange. (b) **`CompileInput`** (`Copy`), lu **au point de service, avant la pose**, comme `make` le lit aujourd'hui (l'appareil entré, son profil, ses régions de l'anneau d'envoi, les réglages, la capacité, les coupures et la portée résolues) ; un appareil fini refuse avant toute pose (`render_graph.device_ended`, la forme gardée, comme aujourd'hui). (c) **La source des empreintes** : `RenderGraphs` la tient en `Arc<dyn FootprintSource + Send + Sync>` (aujourd'hui `Option<Box<…>>`, `None` remplacé par la source `NoFootprints` du module, en `Arc`), **une valeur figée** : elle rend toujours la même empreinte pour la même forme de ressource, ne tient aucun état de marche, et sert à plusieurs sorties en vol à la fois par un clone de l'`Arc` (une incrémentation atomique par pose) ; quand G6 viendra (`gpu.md`), la lecture de l'appareil se donne ainsi. (d) **Les mots de la forme** (`words`), sa capacité, ses coupures et sa portée : ceux de la demande posée, pour la reprise. **`Sync`** (amendement 86 point 7 (c)) : chaque champ l'est (`PassSet`, `CompileInput`, `CompiledRenderGraph`, un `Arc` de `Send + Sync`) ; le compilateur le vérifie. **Coût de la pose** : la copie des déclarations, en O(passes + usages + ressources), deux boîtes (`core.md` amendement 86 point 10), le clone de l'`Arc` : au point de service, quelques fois par session, sous le coût de la compilation qu'elle évite au lot de service. | §3.7, §4 ; `compile_work.rs` |
| 4 | **Au plus une compilation en vol par sortie ; la dernière demande gardée** (M4). (a) **L'état d'une sortie** (`Output`, `graphs.rs`) gagne `in_flight: Option<InFlight>` (`InFlight { ticket: BackgroundTicket, words: [u64; SHAPE_WORDS], priority: JobPriority, posted_ns: u64, cancel_tried: bool, cancel_asked: bool }`) et `waiting: Option<Waiting>` (`Waiting { priority: JobPriority, since_ns: u64, retry_at_ns: Option<u64>, refused: Option<ErrorCode> }`). (b) **Une demande** : au point de service, les mots de forme calculés (comme aujourd'hui) diffèrent de ceux de la forme en place et de ceux du travail en vol. **La demande ne copie rien** : quand la pose viendra, elle relira l'état de la sortie à cet instant ; la dernière demande est donc toujours celle qui part, les intermédiaires fondues (le canal `watch` de l'état de l'art, sans canal). (c) **Une demande pendant une compilation en vol** : `waiting` est levé (sa priorité la plus haute des deux, point 5), et, **une seule fois par travail en vol** (`cancel_tried`), le module appelle `cancel_background_idle(ticket)` (`core.md` amendement 100 point 1) : vrai, aucun pas n'avait commencé et aucun ne commencera, `cancel_asked` est levé ; faux, un pas a commencé, et le travail **va jusqu'au bout**. **Pas de famine** : une compilation commencée n'est jamais annulée par le module, elle aboutit et sa forme est mise en place ; la demande suivante part à sa fin. Une suite de demandes plus rapide qu'une compilation (un glissé de fenêtre sur un grand graphe) donne donc une forme par durée de compilation, jamais aucune. Aucune fenêtre : l'annulation au repos et le premier pas se départagent par une seule comparaison-échange sur la porte de la case (`core.md` amendement 100 point 1) ; l'un des deux gagne, jamais les deux. L'appui de cette règle est `Flow.conflate()` de la table d'état de l'art (un traitement à la fois, mené au bout, puis la valeur la plus récente). (d) **La fin, au nœud S3** (`background_done`, avant `serve`) ; le module retrouve la sortie par le ticket (`in_flight.ticket == done.ticket` ; un ticket inconnu, d'une sortie fermée entre-temps : la fin est lâchée). **`Finished(work)`** : le travail reprend son type (`downcast::<CompileWork>`) ; une forme : les étapes du point 2 (refusée par la carte ou l'ordonnanceur à cet instant : la forme d'avant reste, le refus dit comme aujourd'hui) ; un refus de la compilation (§3.14) : la forme gardée, `failed` posé, `render_graph.compile_failed` dit, comme aujourd'hui ; puis `in_flight` vidé. **Si une contribution est venue pendant le vol avec les mêmes déclarations** (le même mot de contenu, un code de passes neuf), la forme qui arrive prend le code des contributions présentes (`CompiledRenderGraph::with_records`, comme `take_code`) avant son image : le code d'avant la pose n'entre jamais en place. **`Cancelled(work)`** : si le module l'a demandé (`cancel_asked`), rien n'est mis en place et la boîte est lâchée sur le lot de service ; si la commande `module.background.cancel` l'a fait (`cancel_asked` faux : une personne ou une IA a voulu l'arrêter), la sortie est traitée comme pour `Interrupted`. **Un résultat trouvé dans un travail annulé n'est jamais employé** (`core.md` amendement 86 point 2, « et seulement cela »). **`Interrupted`** (une panique dans la compilation, écrite au journal par l'ordonnanceur ; l'ordonnanceur qui s'arrête) : la forme gardée ; **seuls les mots du travail interrompu sont bloqués**, comme `tried` bloque aujourd'hui ceux d'une forme refusée : ils sont notés dans `tried`, avec la marque **interrompue**. Ces mots-là ne se reposent qu'à une contribution déposée — **même de déclarations égales**, comme le fait déjà une contribution redéposée après un refus (`retried`) — ; jamais d'eux-mêmes (D16 : une compilation qui panique ne boucle pas). **Toute demande de mots différents repart** normalement : une étendue au-delà de la capacité, une sortie neuve, une capacité rendue, un réglage de forme, une contribution changée. `waiting` est **gardé s'il porte d'autres mots** que ceux du travail interrompu (une demande venue pendant le vol), et la pose suivante le prend ; il n'est vidé que s'il porte les mêmes. **Exception écrite** : pendant une fenêtre de chargement ouverte, la relance d'office de l'amendement 2 point 4, codée par `porte-chargement-modules`. (e) **La pose suivante** : dans le même passage du nœud S3, le `serve` qui suit la reprise (`core.md` amendement 88 point 8 : une fin remise appelle `serve`) recalcule les mots et pose la dernière demande s'ils diffèrent de la forme en place. (f) **Une sortie fermée** (`close_output`, signature inchangée) note le ticket de son travail en vol dans une petite liste du module, que le `serve` suivant vide par `cancel_background_idle` ; sa fin, quelle qu'elle soit, est lâchée à son arrivée. (g) **Une génération neuve du réservoir seule** (les mots de forme égaux à ceux de la forme en place ; un autre a fait grandir le réservoir de l'appareil, ou `memory.trim`) **ne recompile rien** : la forme en place est refaite sur les tas neufs au point de service (les étapes 1 à 4 du §3.7 sur la forme en place, comme la prise du code), sans travail ; aujourd'hui `make` la recompile (`tried` compare aussi la génération) : une compilation de moins par sortie à chaque croissance du réservoir. **Les déclencheurs d'une demande, nommés** : une **contribution** qui change le contenu des déclarations (dépôt ou retrait) ; un **réglage de forme** changé (`render_graph.order`, `alias.mode`, `cuts.mode`, `arena.scope`, `memory.warn_permille`, `limits.passes`, `limits.resources`, `timing.per_pass`, et ceux des lots suivants qui entrent dans les mots ; une ligne forcée par `render_graph.policy.set`) ; une **étendue au-delà de la capacité** ; une **sortie neuve** (sa première contribution) ; une **capacité rendue** (`render_graph.extent.shrink_after_ms` écoulé). **L'essai de non-famine** : `steady_demands_never_starve_the_form` (point 10). (h) **Le plafond `module.background_per_module`** (16 au défaut, `core.md` amendement 86 point 8) : le module n'a jamais plus d'un travail par sortie ; au-delà de 16 sorties qui compilent à la fois, les suivantes attendent (`waiting`, refus `module.background_busy`, point 6) et partent **par priorité puis par ancienneté** de leur attente (`since_ns`), jamais dans l'ordre des places : une sortie de place haute n'est pas affamée par celles de place basse. Essai `outputs_past_the_cap_take_their_turn_by_priority_then_age`. | §3.7 ; `graphs.rs`, `module.rs` |
| 5 | **La priorité, en faits que le module observe** (M5 ; la règle de l'amendement 1 point 11 (2), traduite). **`Interactive`** (une personne attend la fin ; `core.md` amendement 86 point 4 (b)) : (1) la sortie **n'a pas de forme en place** (une sortie neuve : une fenêtre ou une vue qui s'ouvre attend sa première image) ; (2) **l'étendue rendue ne tient plus dans la capacité** (`fits(rendered, capacity)` faux : une fenêtre ou une vue grandie au-delà de sa marge) ; (3) **le contenu des déclarations a changé** (un niveau de rendu changé, une passe ajoutée par une vue : l'image visible change) ; (4) **un réglage de forme a changé** (`apply_settings` qui change les mots, `render_graph.policy.set`), par une personne, une commande ou un projet chargé. **`Normal`** (personne n'attend ; la forme en place est juste) : (5) **la capacité rendue** après `render_graph.extent.shrink_after_ms` (la mémoire rendue, l'image déjà juste) ; (6) une **variante préparée d'avance** (§3.9 ; lot `graphe-variantes`, qui l'emploiera). **Plusieurs causes fondues** dans une demande : la plus haute (`Interactive` l'emporte). **Une demande reposée** après un refus (point 6) garde sa priorité. Le travail l'emporte avec lui (`CompileWork::priority`) et `render_graph.status` la dit. **Essai** : `compile_priority_follows_what_the_person_sees` (point 10). | §3.7 ; `graphs.rs` |
| 6 | **Une pose refusée** (M3), chaque code avec sa règle. Le travail refusé est lâché par l'hôte (`core.md` amendement 86, « A work refused is dropped, caught ») ; le module n'y perd rien : il a gardé ses déclarations et repose une copie. **La forme en place reste toujours.** (a) **`module.background_busy`** (le plafond) : `waiting` gardé avec son code ; la demande se repose au `serve` suivant, **sans boucle**. **Si le module tient au moins un travail en vol de sa vie** (une autre sortie qui compile), **aucune échéance** : la fin de ce travail sera remise au module, et une fin remise appelle `serve` (`core.md` amendement 86 point 5 (c), amendement 88 point 8) ; aucune pose n'est tentée entre deux fins (D16). **S'il n'en tient aucun**, les cases sont prises par les travaux d'une vie finie (un rechargement du module pendant un vol : amendement 86 point 6 (c), « une vie nouvelle peut trouver moins de cases, le temps d'un pas ») ; leurs fins demandent bien le passage du module, mais **n'appellent pas `serve`** (amendement 88 point 8 : « un passage venu pour une fin d'une autre vie, lâchée sans un mot, n'appelle pas `serve` ») : le module arme alors l'échéance du (b), une pose au plus par échéance, le temps qu'un pas d'une vie finie s'achève. (b) **`task.job_table_full`** (la réserve commune `task.job_slots` du processus, pleine) : `waiting` gardé, et **une échéance** à `render_graph.compile.retry_after_ms` (point 9), portée par `next_due` et `service_due` (le chemin des échéances du module) ; une pose au plus par échéance, tant que le refus dure ; aucune fin du module n'annoncerait qu'une place s'est libérée dans la réserve, d'où l'échéance ; une pose refusée coûte deux boîtes faites et lâchées, au point de service, jamais pendant une image. (c) **`task.stopping`** (l'ordonnanceur s'arrête ; `ordonnanceur.md` amendement 75 : après l'arrêt, toute pose est refusée) et **`task.owner_revoked`** (la vie du module finit) : **rien ne se repose**, `waiting` vidé, la forme gardée ; reposer ne ferait que boucler jusqu'à l'arrêt du module, qui suit. (d) **`task.blocking_without_worker`** ne peut pas venir (`blocking: false`, point 7) ; s'il venait, il suit (c). Chaque refus compte une fois (`refused_to_post`, point 8), **par demande et non par essai** ; le dernier code se lit dans `render_graph.status`. **Essais** : `a_busy_module_posts_again_at_its_next_service`, `cases_held_by_an_ended_life_are_waited_by_the_retry_delay`, `a_full_job_table_posts_again_after_the_retry_delay`, `a_stopping_scheduler_is_never_asked_again` (point 10). | §3.7 ; `graphs.rs` |
| 7 | **Les traits du travail** (M6) : `JobTraits { priority, blocking: false, indivisible: true, preparation: false }`. (a) **`indivisible: true`** : la compilation est un seul calcul, qui ne lit pas `should_yield` ; elle ne tourne donc jamais sur un worker de frame, ni sur le conducteur pendant une exécution ouverte (`ordonnanceur.md` amendements 70 et 71 ; `core.md` amendement 88 point 1) ; son pas n'est pas compté contre le budget d'un pas. (b) **`preparation: false`**, écrit à la main : `JobTraits` n'a pas de `Default`, et le marqueur `JobTraits::preparation` (`ordonnanceur.md` amendement 72 points 4 et 9) désigne les **créations de pipelines** que prennent les fils de préparation ; la compilation d'une forme n'en est pas une : (1) en jeu, ces fils sont à la plus basse priorité du système (`task.preparation.in_play_class`) et une compilation `Interactive` qu'ils prendraient pourrait attendre sans borne, contre la règle des workers attendus ; (2) la borne de mémoire des fils de préparation (amendement 72 point 6) compte les octets d'une création de pipeline, pas ceux d'une compilation ; (3) une compilation dure au plus de l'ordre de la milliseconde (§3.7), une création de 1 à plus de 100 ms : les mêler ne gagne rien. **L'ordre des lots** : le lot `taches-pret-de-preparation` (en cours) ajoute ce champ à toutes les constructions qui existent à son départ ; **ce lot passe après sa fusion**, et écrit `preparation: false` dans la seule construction qu'il ajoute. (c) **L'étagère des pas indivisibles est partagée** avec les créations de pipelines (`core.md` amendement 88 point 1 ; `ordonnanceur.md` amendement 72 point 1) : pendant un écran de chargement, une compilation `Normal` peut attendre derrière des créations de pipelines prises par les workers de service ; les fils de préparation, eux, ne prennent que les pas marqués `preparation` et laissent la compilation aux workers de service ; une compilation `Interactive` va d'abord aux workers attendus, tant qu'un vit (`core.md` amendement 86 point 4 (a)), et ne fait pas la queue derrière les pipelines. L'attente se lit à l'âge du travail (`render_graph.status`, point 8, et `module.background.list`) et se mesure par un scénario que le lot `graphe-banc` ajoute à `bench/graphe-rendu`, « recompilation pendant un chargement » (sa ligne du §14 le dit, marquée). (d) **Sans worker de service** (`task.service_workers = 0`) : aucun worker attendu n'existe (`ordonnanceur.md` amendement 42, `core.md` amendement 88 point 1) ; la compilation, quelle que soit sa priorité, va à l'étagère des pas indivisibles, prise par le participant attaché (le fil du conducteur) **seulement quand aucune exécution n'est ouverte** ; un pas commencé dans la fenêtre entre la lecture des exécutions et la prise peut retarder l'image suivante jusqu'à sa fin (au plus le coût d'une compilation, ce que coûte aujourd'hui la compilation au point de service) : **c'est l'écart ouvert de `ordonnanceur.md` amendement 39 point 6, que cet amendement ne tranche pas** ; et un hôte dont les exécutions se chevauchent sans trou ne prend jamais le pas : le module le voit à l'âge qui grandit dans `render_graph.status`, la forme d'avant restant en place. Aucun repli au point de service n'est écrit : il rendrait la compilation au lot de service, ce que l'amendement 86 retire. | §3.4, §3.7 ; `compile_work.rs` |
| 8 | **La surface** (G1 ; le point 54 de l'amendement 1 renvoyait ici « la compilation en cours » de `render_graph.status`). (a) **`render_graph.status`**, par sortie (`OutputStatus`, `crates/t3dd_render_graph/src/commands.rs`), un champ neuf `compilation` (`CompilationStatus`) : `state` (`idle` ; `in_flight` ; `waiting`, une demande sans travail en vol, refusée ou en attente d'échéance) ; `priority` (`interactive`, `normal`, vide au repos) ; `age_ms` (depuis la pose, ou depuis le début de l'attente) ; `ticket_case` et `ticket_sequence` (les nombres que `module.background.list` montre et que `module.background.cancel` prend, lus par `BackgroundTicket::case` et `::sequence`, `core.md` amendement 100 point 2) ; `cancel_asked` ; `waiting` (une demande plus récente attend la fin du travail en vol) et sa priorité ; `retry_in_ms` (l'échéance d'une pose refusée pour la réserve, 0 sinon) ; `refused_code` (le code du dernier refus de pose tant qu'il tient, vide sinon). L'âge se lit sur l'horloge du moteur que tient le module : `RenderGraphState` gagne une copie de son `MonotonicClock` (champ non reflété), que la commande lit. (b) **`render_graph.stats.read`**, par sortie, quatre compteurs neufs depuis son ouverture, à côté de `compiled` et `refused` (`ImageCountsEntry`) : `compilations_posted`, `compilations_cancelled` (annulées par le module ou par la commande), `compilations_interrupted`, `compilations_refused_to_post` (une fois par demande, point 6) ; et la durée de la dernière compilation (`last_compile_us`, de `took_ns`), que le §3.15 promet (« par compilation : la durée »). (c) **Aucune commande neuve** : l'annulation par une personne passe par `module.background.cancel` (le ticket de `status`) ; la liste par `module.background.list`. **Essais** (`crates/t3dd_render_graph/src/commands_tests.rs`) : `status_says_the_compilation_in_flight` (faute posée : le champ rempli de la forme en place, sans le travail en vol ; l'essai pose un travail retenu par le faux poseur et lit `in_flight`, sa priorité, son ticket et un âge qui grandit) ; `stats_read_counts_posted_cancelled_interrupted_and_refused` (faute : un compteur jamais incrémenté). | §3.15, §9 ; `commands.rs`, `commands_tests.rs` |
| 9 | **Le réglage neuf**, déclaré par ce lot (`crates/t3dd_render_graph/src/settings.rs`, ensemble `render_graph`) : **`render_graph.compile.retry_after_ms`** — entier ; défaut **20** ; raisonnement : une place de la réserve des travaux, ou une case tenue par une vie finie (point 6 (a)), se libère à la fin d'un travail ou d'un pas, de l'ordre de la milliseconde à quelques dizaines ; 20 ms laissent au pire une à deux images de 60 Hz de plus avec l'ancienne forme, pour au plus cinquante poses refusées par seconde, chacune de deux boîtes au point de service ; à mesurer si un banc montre la réserve pleine (aucun ne le montre aujourd'hui) ; bornes **1 à 10 000** ; ms ; portée globale ; sources `project, platform, user, session`, `writer = author` ; prise d'effet immédiate (la prochaine échéance) ; aucune valeur par niveau de rendu. Il paraît dans l'éditeur par sa déclaration (la page du rendu porte déjà l'ensemble, `b5098b695`), et sa ligne entre dans `crates/t3dd_editor/tests/fixtures/declared-names.txt` (exception dite au départ, une ligne). | §9 « Réglages » |
| 10 | **Les essais**, chacun nommé par la faute qu'il attrape, vu rouge avant le code, sa faute posée. **Le faux poseur** des essais (dans `compile_work.rs`, un module `#[cfg(test)]` que `graphs_tests.rs` et `commands_tests.rs` partagent, jamais dans une construction livrée) réalise `CompilePoster` (point 11) : il garde les travaux posés, rend des tickets faits par `t3dd_module::test_support::ticket` (`core.md` amendement 100 point 3), dit « commencé » ou non à la demande de l'essai, refuse avec un code donné, et joue un travail sur un autre fil ; une aide `serve_through` (même module) pose, joue et reprend tout ce qui est posé, pour les essais d'avant qui servent et prennent une forme dans le même appel, ceux de `graphs_tests.rs` et le banc d'essai de `commands_tests.rs` (ils gardent leur sens). Dans `crates/t3dd_render_graph/src/graphs_tests.rs` : **`compilation_never_stalls_the_image`**, complet (faute : la compilation faite dans `serve`) : une contribution déposée, `serve` pose un travail et ne fait aucune forme (`compiled == 0`, un travail posé) ; le travail tourne sur un autre fil, retenu au milieu par la source des empreintes (une barrière) ; pendant ce temps, des images partent avec l'ancienne forme, ses objets tenus ; la barrière levée, la fin reprise, le nouveau graphe est prêt ; l'essai vérifie que le fil qui compile n'est pas celui de `serve`. **`at_most_one_compilation_in_flight_per_output`** (faute : une pose par demande ; trois demandes pendant un vol donnent un seul travail posé et une demande en attente). **`a_new_demand_cancels_an_idle_compilation_by_its_ticket`** (faute : l'annulation sans ticket, ou d'un autre ticket ; le travail d'avant n'est pas annulé et sa forme vient en place). **`a_cancelled_compilation_gives_back_its_work_and_keeps_the_form`** (faute : `Cancelled` traité comme `Finished` ; la forme du travail annulé vient en place ; l'essai vérifie aussi que la boîte rendue est lâchée et que la source des empreintes revient à une seule référence). **`a_cancel_by_command_keeps_the_form_until_a_new_demand`** (faute : un travail annulé par la commande reposé aussitôt). **`an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand`** (deux fautes posées, chacune vue rouge : une repose d'office à `Interrupted`, et un blocage de toute demande après lui ; dix services sans contribution ne posent rien, une contribution de déclarations égales en pose une ; une étendue au-delà de la capacité venue après l'interruption pose un travail de mots différents ; une demande venue pendant le vol, d'autres mots, part à la fin interrompue). **`steady_demands_never_starve_the_form`** (faute : l'annulation d'un travail commencé ; une demande neuve à chaque service, chaque compilation durant trois services : avec la faute, aucune forme ne vient en place en trente services ; sans elle, au moins sept). **`compile_priority_follows_what_the_person_sees`** (faute : toute demande en `Normal` ; une sortie neuve, une étendue au-delà de la capacité, une contribution changée, un réglage de forme donnent `Interactive` ; la capacité rendue après `shrink_after_ms` donne `Normal` ; deux causes fondues donnent `Interactive`). **`a_busy_module_posts_again_at_its_next_service`** (faute : une échéance armée alors qu'un travail du module est en vol, ou une pose à chaque service ; la demande part au service qui suit une fin, une seule tentative entre-temps) ; **`cases_held_by_an_ended_life_are_waited_by_the_retry_delay`** (faute : aucune échéance quand le module n'a aucun travail en vol ; le faux poseur refuse `module.background_busy` sans fin à venir, et la demande ne repart jamais). **`a_full_job_table_posts_again_after_the_retry_delay`** (faute : aucune échéance ; la demande ne repart jamais sans contribution). **`a_stopping_scheduler_is_never_asked_again`** (faute : une échéance armée pour `task.stopping`). **`outputs_past_the_cap_take_their_turn_by_priority_then_age`** (faute : les poses dans l'ordre des places ; vingt sorties sous un plafond de seize, la plus ancienne attente part d'abord, `Interactive` avant `Normal`). **`a_new_arena_alone_binds_again_without_compiling`** (faute : un travail posé pour une génération neuve du réservoir). **`a_code_deposited_during_the_flight_enters_with_the_form`** (faute : la forme qui arrive avec le code d'avant la pose). Dans `crates/t3dd_render_graph/src/compile_work.rs` (essais en bas du fichier) : **`a_compilation_end_downcasts_to_its_work`** (la conversion de `BackgroundEnd` en fin du graphe que fait `module.rs` ; faute : un autre type accepté) et **`a_cancelled_work_compiles_nothing`** (l'essai appelle `run(true)` ; faute : la lecture de l'annulation retirée de `run` ; le compte des appels de la source des empreintes reste à zéro). Dans `commands_tests.rs` : les deux du point 8. **Gardés verts sans retouche de leur sens** : les essais de `graphs_tests.rs`, `nodes_tests.rs`, `image_tests.rs`, `compile/tests.rs`, `commands_tests.rs`, `image_graph_allocates_nothing_once_warm` ; le modèle `loom` et les essais de `t3dd_module` ; `tools/check.sh`. Sur Metal, ceux qui jouent une image restent en attente de `metal-pont-dessin` et `metal-dessin` (amendement 1 point 51). | §12 |
| 11 | **Les fichiers du lot**, nommés exactement (M7). **`t3dd_render_graph`** : `src/compile_work.rs` (**neuf** : `CompileWork`, sa réalisation de `BackgroundWork`, le trait `CompilePoster` — `pub trait CompilePoster { fn post(&mut self, work: Box<CompileWork>, traits: JobTraits) -> Result<BackgroundTicket, EngineError>; fn cancel_idle(&mut self, ticket: BackgroundTicket) -> bool; }`, un objet de trait, aucun générique public (D14) —, `pub enum CompileEnd { Finished(Box<CompileWork>), Cancelled(Box<CompileWork>), Interrupted }` et la conversion d'une fin `BackgroundEnd` en `CompileEnd`, le faux poseur et `serve_through` sous `#[cfg(test)]`, ses essais) ; `src/graphs.rs` (l'état de vol et d'attente, la demande, la pose, la reprise découpée de `make`, la reliaison sans compilation, l'échéance de `next_due`, la source des empreintes en `Arc`, `serve(&mut self, compiler: &GraphCompiler, now_ns: u64, poster: &mut dyn CompilePoster)` et `compile_ended(&mut self, ticket: BackgroundTicket, end: CompileEnd, compiler: &GraphCompiler, now_ns: u64)`) ; `src/graphs_tests.rs` (les essais du point 10, et ceux d'avant passés par `serve_through`) ; `src/module.rs` (`background_done`, le poseur fait de l'ouvreur, la copie de l'horloge dans `RenderGraphState`, `device_footprints` en `Arc`) ; `src/commands.rs` et `src/commands_tests.rs` (point 8) ; `src/settings.rs` (point 9) ; `src/lib.rs` (la ligne `pub mod compile_work;` et sa réexportation) ; `Cargo.toml` (une ligne de `[dev-dependencies]` : `t3dd_module = { path = "../t3dd_module", features = ["test-support"] }`, pour `test_support::ticket`, comme la crate le fait déjà pour les aides d'essai de `t3dd_base`, `t3dd_gpu` et `t3dd_tasks`). **Documentation d'utilisation** : `docs/help/en/rendering/render-graph.md`, une section « Compiling in the background » (en anglais : quand le module compile, à quelle priorité, ce que disent `render_graph.status` et `stats.read`, l'annulation par `module.background.cancel`, le réglage). **Exceptions dites au départ** : les sept fichiers de `t3dd_module` de `core.md` amendement 100 point 7 ; une ligne de `crates/t3dd_editor/tests/fixtures/declared-names.txt`. **Il part après la fusion** de `taches-pret-de-preparation` (point 7 (b)), de `lot/doublons-45-verrou` et de `lot/doublons-48-conversions` (session des doublons : ils touchent `t3dd_module/src/background.rs`, et le second `t3dd_render_graph/src/commands.rs`), et après la validation de cet amendement et de `core.md` amendement 100 ; `graphe-L1` et `core-travail-de-fond` sont fusionnés. **Passent après lui** : `porte-chargement-modules` (amendement 2 point 6 : `loading.rs` et ses deux lignes dans `module.rs` et `graphs.rs`), et le « après » de la mesure de `graphe-banc`. L'agent qui conduit revérifie les branches ouvertes au départ. **Recherche de la meilleure technique au départ du lot** (DEC-313) : revérifier la table d'état de l'art ci-dessus. | §14 |
| 12 | **Les mentions périmées, mises à jour dans le corps** (M8) : au §13.6, les marques « *(amendement 1, brouillon)* » deviennent « *(amendement 1, validé)* », et la ligne de `core.md` dit l'amendement 87 **validé** (avec l'amendement 1, puis précisé par l'amendement 97) et ajoute l'amendement 100 (brouillon, ce point-ci) ; au §14, les marques des lignes `graphe-L1`, `graphe-banc` et `graphe-sortie` deviennent « amendement 1, validé », et la ligne `graphe-compilation-de-fond` est remplacée (point 11), marquée « amendement 3, brouillon » ; au §12, la note « *(Amendement 1, brouillon, point 53.)* » devient « validé », la ligne `compilation_never_stalls_the_image` passe au lot `graphe-compilation-de-fond`, et les essais du point 10 y entrent, marqués ; au §9, le réglage du point 9 entre dans la table des réglages et dans celle du lot qui déclare chaque réglage, marqué ; au §14, la ligne `graphe-banc` gagne le scénario « recompilation pendant un chargement » (point 7 (c)), marqué ; au point 50 de l'amendement 1, « `core.md` amendement 87 (brouillon) » devient « validé ». Aucun de ces changements ne touche un comportement. | §9, §12, §13.6, §14 ; amendement 1 point 50 |
| 13 | **Le point 50 de l'amendement 1, précisé** (`core.md` amendement 97, validé) : le module `mix` de `t3dd_base` tient aussi **`xorshift(state: &mut u64) -> u64`**, le seul pas de xorshift de 64 bits du moteur (décalages 13, 7, 17), et **`GAMMA`**, public, la seule écriture de la partie fractionnaire du nombre d'or sur 64 bits (`0x9E37_79B9_7F4A_7C15`), l'incrément de SplitMix64 ; toute copie de l'un ou de l'autre dans le graphe de rendu se retire à leur profit. Le graphe n'en écrit aucune aujourd'hui (relevé de l'amendement 97 point 1) ; ce lot n'en ajoute aucune. | amendement 1 point 50 |
| 14 | **Dans l'éditeur** : pas de panneau neuf ; le réglage du point 9 paraît par sa déclaration ; la compilation en cours se lit par `render_graph.status` dans la console, et le panneau des tâches, quand il viendra, la montrera par `module.background.list`. **Notions tirées de Trillion3D ; export web** : sans objet (un mécanisme interne du module ; le moteur web compile son graphe à sa façon, et l'export ne change pas ce qu'une contribution déclare). | — |

**Défauts évités** (les seize, pour ce que l'amendement touche ; le §7 tient pour le reste) :

| # | Évité | Comment | Vérifié par |
|---|:-----:|---------|-------------|
| D1 | oui | aucune donnée de jeu dans le travail ; l'`Arc` de la source des empreintes et ceux du code des passes sont de l'infrastructure du module (amendement 1 point 2) | relecture |
| D2 | oui | la compilation quitte le lot de service pour les workers de service ou attendus, en parallèle des images | `bench/graphe-rendu`, scénario « recompilation » |
| D3 | oui | l'image continue avec la forme en place pendant tout le vol | `compilation_never_stalls_the_image` |
| D4 | oui | aucune allocation dans l'image ; la pose et la reprise allouent au point de service (copie, boîtes), la reprise de l'hôte n'alloue rien (`core.md` amendement 86) | `image_graph_allocates_nothing_once_warm`, inchangé |
| D5 | sans objet | aucune réflexion | — |
| D6 | oui | une recompilation ne compile aucun pipeline (§12, C-3) ; le travail n'est pas marqué `preparation` | `recompiling_the_graph_compiles_no_pipeline` (§12) |
| D7 | sans objet | le rendu reste piloté par la carte tel que la forme le décrit ; l'amendement ne change que l'endroit où la forme se compile, aucun dessin | — |
| D8 | sans objet | les coupures restent celles de la forme | — |
| D9 | sans objet | aucun script : le travail est du Rust compilé, et une contribution déclare du code Rust (`PassRecord`) | — |
| D10 | oui | une sortie fermée ou un module arrêté pendant un vol ne laisse rien : la fin est lâchée, la case rendue par l'hôte | point 4 (f) ; `stopping_cancels_the_works_of_the_life` (`t3dd_module`) |
| D11 | sans objet | le mode Play et son processus enfant ne sont pas touchés ; une panique de la compilation est attrapée par l'ordonnanceur et rend `Interrupted`, sans emporter le module (point 4 (d)) | — |
| D12 | sans objet | ni partition du monde ni réseau : le travail ne lit aucune donnée du monde, seulement les déclarations du rendu | — |
| D13 | oui | aucune entrée-sortie ; une attente de la réserve se règle par une échéance, jamais par une attente | `a_full_job_table_posts_again_after_the_retry_delay` |
| D14 | oui | `CompilePoster` est un objet de trait ; aucun générique public | relecture de l'API |
| D15 | oui | aucune compilation sur un worker de frame ni sur le conducteur pendant une exécution ; un travail commencé n'est jamais attendu ; l'écart sans worker de service est nommé (point 7 (d)) | `compilation_never_stalls_the_image` ; essais de l'ordonnanceur (`an_indivisible_job_never_runs_on_a_frame_worker`) |
| D16 | oui | une compilation par changement de forme ; aucune sur une génération neuve seule ; aucune repose d'elle-même après `Interrupted` ; un refus de pose ne boucle pas ; personne n'interroge le travail | `a_new_arena_alone_binds_again_without_compiling`, `an_interrupted_compilation_keeps_the_form_and_waits_for_a_new_demand`, `a_busy_module_posts_again_at_its_next_service` |

**Techniques** : T-CPU-5 (aucun verrou sur le chemin d'une image ; la fin passe par la file bornée de
l'hôte), T-CPU-4 (les workers de service et attendus suivent la topologie), par les chemins de
`t3dd_tasks` et `t3dd_module` existants ; mesurées par `bench/graphe-rendu` sur la machine de mesure du
moment ; ailleurs, conçues sans être mesurées (DEC-148).

**Alternatives rejetées.** (A) **Annuler à chaque demande, commencé ou non** (la lecture littérale de
l'amendement 1 point 11 (3) ; `Flow.collectLatest` de l'état de l'art) : une suite de demandes plus rapide qu'une compilation n'en laisse aboutir
aucune, la forme ne change jamais pendant un glissé (famine) ; et un résultat d'un travail annulé ne
s'emploie pas (`core.md` amendement 86 point 2). (B) **Ne jamais annuler** : un travail `Normal` en file
derrière des créations de pipelines compilerait une demande périmée, puis la suivante attendrait de
nouveau en file ; et la promesse de l'annulation par ticket serait retirée (DEC-264). (C) **Une pose
par demande** : plusieurs compilations d'une même sortie en vol, l'ordre de leurs fins non promis
(`core.md` amendement 86 point 5 (b)) ; une forme plus ancienne pourrait arriver après une plus
récente. (D) **Partager les déclarations par un `Arc` copié à l'écriture** (`Arc<Vec<PassSet>>`, copie
au dépôt seulement si un travail les tient) : une copie de moins par pose, quelques microsecondes au
plus pour un graphe de quelques centaines de passes, quelques fois par session ; un type de plus à
toutes les écritures des contributions, pour un gain que rien ne mesure ; à reprendre si
`bench/graphe-rendu` montre la copie. (E) **Faire l'étape 12 dans le travail** (le `GraphCompiler`
prêté) : le graphe de l'ordonnanceur lit l'image, faite des objets de la carte, que seul le point de
service crée. (F) **Un indicateur « commencé » partagé par un atomique** entre le travail et le module :
interdit (`core.md` amendement 86 point 7 (b) : ce que le travail rend passe par sa fin seulement) ;
la porte de la case, tenue par l'hôte et non par le module (`core.md` amendement 100 point 1), le remplace. (G) **Un repli au
point de service** quand la réserve est pleine ou qu'il n'y a pas de worker de service : il rendrait
au lot de service la compilation que l'amendement 86 en retire. (H) **Une échéance pour tout
`module.background_busy`** : une pose tentée pour rien quand le module tient un travail en vol, dont la
fin appelle déjà `serve` ; l'échéance est gardée pour le seul cas où les cases sont prises par une vie
finie (point 6 (a)).

**Ce qui n'est pas sûr, et qui se tranche au lot ou à la mesure.** (1) Le défaut de 20 ms de
`render_graph.compile.retry_after_ms` n'est pas mesuré : aucun banc ne remplit la réserve. (2)
L'attente d'une compilation `Normal` derrière des créations de pipelines pendant un chargement se
mesure à `graphe-banc` ; si elle dépasse une image, la règle de priorité se revoit par amendement.
(3) Sans worker de service, l'écart de `ordonnanceur.md` amendement 39 point 6 reste ouvert.

Le statut et le bloc « Validation » ne changent pas.


## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-11
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-11 vers 2 h (DEC-314) : (1) l'ordre des passes : « Oui, avec des ancres » ; (2) la mémoire de travail : « Commune, puis mesurée » ; (3) les techniques qui dépendent de la carte : « Table mesurée par carte » ; (4) le design avec les autres recommandations du §13.4 (passe sans empreinte réenregistrée, racine d'image G1 dans `gpu.md` avant le renderer, amendements P1 et F1, historiques possédés par le graphe dès `graphe-L1`, `graphe-L1` d'abord) : « Validé » ; le code attend la porte de P1. Lignes écrites à sa demande par l'agent qui conduit, comme pour `editeur.md` (DEC-289).
