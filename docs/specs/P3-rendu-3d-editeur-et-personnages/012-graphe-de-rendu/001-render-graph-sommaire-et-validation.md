# Design — Le graphe de rendu : passes déclarées, compilées une fois, enregistrées seulement quand elles changent (`render_graph`)

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | **VALIDÉ** le 2026-12-11 par le mainteneur (DEC-314) |
| **Date** | 2026-12-11 |
| **Specs d'entrée** | `001-render-graph-sommaire-et-validation.md` (relue en entier le 2026-12-11) ; pour ce qu'elles demandent à ce système : `010-carte-graphique/001-gpu-sommaire-et-validation.md`, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` |
| **Designs d'entrée** | `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (verrou de la caméra, reprojection) ; `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (résolution par seizièmes) |
| **Crates concernées** | `t3dd_render_graph` (couche 2 ; bibliothèque et module `render_graph`) ; par demande à leurs designs : `t3dd_present`, `t3dd_frame`, `t3dd_gpu` |
| **Designs dont celui-ci dépend** | `010-carte-graphique/001-gpu-sommaire-et-validation.md` (VALIDÉ, avec ses amendements, en particulier 10, 20, 21, 47 et 48), `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (VALIDÉ, §3.11, §13.6, les anciens textes `023-comment-present-pose-ses-etages-et-atteint-l-appareil` (archive) à `027-la-boucle-des-fenetres-s-attache-a-la-premiere-vie-qui-vit` (archive)), `002-boucle-d-image/001-frame-sommaire-et-validation.md` (VALIDÉ, §3.6, §3.16, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A36 et `002-boucle-d-image/001-frame-sommaire-et-validation.md` A39), `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (VALIDÉ, §3.5, §3.7, §4), `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` |


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [002-architecture.md](002-architecture.md) | 485 | 3. Architecture … 3.9 Étendue, marge, variantes (EX-2, et la marge de reprojection) |
| [003-memoire-des-transitoires.md](003-memoire-des-transitoires.md) | 390 | 3.10 La mémoire des transitoires (EX-4, Q-4, Q-10, GRF-R3, GRF-R4, GRF-R5) … 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, GRF-R12) |
| [004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md) | 292 | 3.13 Ce qu'une image fait vraiment : empreintes, versions, bandes gardées, sorties gardées … 3.18 Table des chemins (DEC-142, DEC-148) |
| [005-api-publique.md](005-api-publique.md) | 317 | 4. API publique … la sortie branchée sur `present` (R5.1 à R5.11) |
| [006-surface-de-commande.md](006-surface-de-commande.md) | 204 | 9. Surface de commande … Dans l'éditeur |
| [007-plan-de-tests-et-de-mesures.md](007-plan-de-tests-et-de-mesures.md) | 156 | 12. Plan de tests et de mesures |
| [008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md) | 149 | 13. Écarts, risques, questions ouvertes … 13.6 Ce que ce design demande aux autres designs |
| [009-decoupage-en-lots.md](009-decoupage-en-lots.md) | 43 | 14. Découpage en lots |
| [010-compilation-en-fond.md](010-compilation-en-fond.md) | 225 | La compilation en travail de fond (R3.n, R4.n) |
| [011-retenue-de-chargement-et-depot-des-formes.md](011-retenue-de-chargement-et-depot-des-formes.md) | 22 | La retenue de chargement du module et le dépôt des formes (R2.n) |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Pour dessiner une image, la carte graphique enchaîne des dizaines d'étapes (les
« passes ») : dessiner la profondeur, éclairer, flouter, composer. Chaque passe lit et écrit des
images de travail. Entre deux passes, la carte doit être prévenue (« attends que l'écriture soit
finie avant de lire ») : ce sont les synchronisations. Le graphe de rendu est le chef d'orchestre :
chaque passe dit une fois ce qu'elle lit et écrit, et le graphe en déduit seul l'ordre, les
synchronisations et la mémoire.

**Les choix principaux.**

1. **Le graphe ne se refait pas à chaque image.** Il
   est **compilé une fois** et gardé ; il ne se recompile, en arrière-plan, que quand sa forme change
   (une passe ajoutée, une taille d'image qui dépasse sa marge). Une image ne paie que ce qui a changé.
2. **Les commandes ne se réenregistrent pas toutes à chaque image.** Une passe dont rien n'a changé
   **réemploie ses commandes de l'image d'avant** (la « bande gardée » de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) ; une passe dont
   la sortie est gardée et dont les entrées n'ont pas changé **n'est même pas envoyée à la carte**.
   C'est le cas de la vue 3D de l'éditeur quand seul un panneau change : zéro travail pour la vue.
3. **Les images de travail qui ne vivent pas en même temps partagent leur mémoire**,
   sur les trois API, Mac compris ; le partage entre les
   fenêtres d'une même carte est proposé, sa contrepartie en temps de la carte mesurée (§13.4,
   question 2).
4. **Les résultats restent dans la mémoire rapide d'une puce à tuiles** (la « tuile »)
   quand c'est possible. Les passes voisines qui le permettent sont fusionnées en une seule, et leurs
   images intermédiaires n'existent même pas en mémoire : moins de trafic, donc plus d'images par
   seconde, et un anticrénelage plus fin pour presque rien.
5. **La détection d'erreurs reste allumée**, même quand l'enregistrement est parallèle, c'est-à-dire par
   défaut. Une passe ne peut pas nommer une image qu'elle n'a pas déclarée (le compilateur Rust
   le refuse), et la couche de la carte vérifie les synchronisations dans le jeu livré lui-même.

Toutes les techniques qui dépendent de la carte (les synchronisations au plus juste, la fusion en
tuile, le calcul en parallèle) passent par une **table remplie par mesure, machine par machine** :
l'article le plus récent montre qu'une même technique gagne près d'un tiers de temps de la carte sur
deux cartes séparées et en fait **perdre 42 %** sur une carte intégrée (§3.11). Rien n'est présumé
gagnant.

**Ce qui revient au mainteneur** (§13.4) : huit choix, chacun avec ma recommandation, dont le plus
important est de laisser le graphe **réordonner les passes** pour baisser la mémoire (recommandé), et
de **partager la mémoire de travail entre les fenêtres** d'une même carte, sous réserve de la mesure
de son coût en temps (recommandé).

**Les lots** (§14) : dix lots. Le premier (`graphe-L1`) donne tout le socle : déclarer, compiler,
enregistrer en parallèle, garder, partager la mémoire, poser les nœuds de la carte dans l'ordre de
`010-carte-graphique/001-gpu-sommaire-et-validation.md`, le verrou de la caméra, la marge de reprojection. Avec le deuxième (`graphe-sortie`, la
présentation qui passe par le graphe) et le remplacement d'un graphe en marche (`frame-graphe-remplace`),
c'est ce qu'il faut à la vue 3D de l'éditeur (`009-editeur/009-editeur-sommaire-et-validation.md`, pas 10) dès que le premier lot de
`014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` dessine.

## 1. Objectifs et non-objectifs

**Objectifs dans P2.**

- Une API où **chaque passe déclare ses ressources et sa nature en un seul endroit** ; les
  coupures de synchronisation (`SyncCut` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9), l'ordre, les durées de vie, la mémoire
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
  `010-carte-graphique/001-gpu-sommaire-et-validation.md` en production, actif même en enregistrement parallèle (EX-6, EX-10, EX-11).
- Le **graphe de l'image d'une sortie** posé dans l'ordre que `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) fixe (prêt,
  encodage, soumission, reprise), avec le **nœud du verrou de la caméra juste avant la soumission**
  et le **nœud de l'avis juste après** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11, §13.6).
- Le **bloc de la caméra nommé par son adresse** dans l'anneau d'envoi, jamais par une copie faite
  à l'enregistrement (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6).
- La **marge de bord de la reprojection** agrandit l'image rendue (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11 point 4).
- Tout pilotable (`render_graph.*`), tout réglable, un module.

**Non-objectifs.**

| Ce qui n'est pas ici | Où |
|----------------------|----|
| Le contenu des passes (profondeur, éclairage, culling, image finale) | `014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (P3), `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` (P3c) |
| Les shaders, leur réflexion, les pipelines, le cache | `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (P2) |
| Les primitives de la carte : bandes, coupures, tas, files, soumission, vérificateur | `010-carte-graphique/001-gpu-sommaire-et-validation.md` (VALIDÉ) ; ce design s'en sert, il ne les refait pas |
| La présentation, le rythme, la lecture de la caméra au dernier instant | `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (VALIDÉ) ; ce design pose ses nœuds dans le graphe de l'image |
| Le graphe des tâches du processeur (nœuds, exécution) | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (VALIDÉ) ; un graphe de rendu compilé **devient** un graphe de l'ordonnanceur |
| Un fil de rendu et sa file de commandes | rien : il n'y en a pas (Q-3) ; le découplage vient des étages de `002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| Plusieurs GPU dans un même graphe | `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.19, T-GPU-15 (module éteint) : un graphe par appareil, dit au §3.4 |

**Ce que ce système apporte.**

| Ce que le système apporte | Risque ou exigence visé | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Une image dont la forme du graphe ne change pas ne compile rien, n'alloue rien, et ne réenregistre que les passes changées : le coût processeur du graphe d'une image immobile, **tout compris** (empreintes, versions, rassemblement des bandes), est d'au plus **3 µs plus 30 ns par passe** sur la machine de mesure (9 µs pour 200 passes) | GRF-R1, GRF-R2, GRF-R15 | B-GPU-9 `bench/graphe-rendu` (scénarios « immobile », « caméra seule », « un panneau ») ; C-5 ; essai `still_image_records_nothing_and_allocates_nothing` |
| Les transitoires partagent la mémoire sur Metal : le pic de mémoire des transitoires est publié avec son **écart à la borne basse** (la somme des ressources vivantes à la pire passe) ; seuil proposé : **écart au plus 10 %** sur les graphes du banc, et l'écart à l'optimum exact mesuré par un placeur exact, hors du moteur | GRF-R5, EX-4 | B-GPU-5 `bench/prep-gpu-alias` et `bench/graphe-rendu` (pic, borne basse, somme, optimum) |
| Fusion des passes en passes à phases avec cibles sans mémoire sur tout GPU à tuiles lu, Mac compris ; fusion et asynchrone non exclusifs | GRF-R6, CL-4, CL-5 | B-GPU-4 `bench/prep-gpu-tuiles` ; C-10 sur `scene-*` (P3) |
| L'accès non déclaré est impossible à écrire en Rust sûr, et le contrôle des accès de la carte reste actif en enregistrement parallèle et en production | GRF-R13, CL-13, EX-11 | essais `undeclared_resource_cannot_be_bound`, `verifier_runs_with_parallel_recording` (de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) |
| Le graphe réordonne les passes pour baisser le pic de mémoire et rapprocher les passes fusionnables | GRF-R12, Q-8, Q-13 | `bench/graphe-rendu` : pic de mémoire et temps GPU, ordre `declared` contre `memory` |

**C-10 et C-11.** Le graphe ne dessine aucun pixel ; il donne au renderer du temps et de la mémoire.
**C-10** : sur la machine de mesure, quatre leviers mesurés : la fusion en tuile (bande passante
retirée, B-GPU-4), le temps processeur du graphe ramené à presque rien quand la forme ne change pas
(B-GPU-9), les passes inchangées qui ne partent pas à la carte, et les synchronisations choisies par
mesure sur chaque carte (§3.11). **C-11** : la mémoire de travail partagée, l'alias des historiques
dans le temps (§3.10) et les cibles sans mémoire rendent abordables, à cadence égale, un anticrénelage
multiéchantillon résolu dans la tuile par une phase de calcul de tuile (§3.11) et des cibles
intermédiaires en précision plus haute ; c'est au renderer de s'en
servir (`014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`), et C-11 se mesure en P3c. Gagner des images en rendant moins
bien n'est pas recevable : rien ici ne baisse la qualité.

## 2. Exigences reprises des specs

### `001-render-graph-sommaire-et-validation.md` : les quinze exigences

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 déclaration unique, déduction seule | §3.6 : la passe déclare sa nature et chaque usage par une méthode typée ; le jeton rendu est la seule voie vers l'indice de liaison ; le compilateur déduit dépendances, vies, coupures, files (§3.8) |
| EX-2 graphe réutilisé quand rien ne change | §3.7 : compilé hors image, gardé ; recompilé seulement sur changement de forme ; marge d'étendue ; variantes gardées (§3.9) |
| EX-3 zéro allocation par image | §6 : tables réservées à la compilation ; essai `image_graph_allocates_nothing_once_warm` |
| EX-4 partage de mémoire sur Metal | §3.10 : tas de placement Metal (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8), placement compilé, coupures `Alias` |
| EX-5 calcul asynchrone spécifié | §3.12 : bifurcation et jonction depuis la file principale, `Handoff` et attentes, vies étendues jusqu'au point de synchronisation qui suit le dernier usage |
| EX-6 validation systématique | §3.14 : à la compilation, toujours (lecture avant production, sortie jamais lue, cycle, fuite d'exportation) ; à la soumission, le contrôle des accès de `010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| EX-7 envoi ordonné, coût faible, sans verrou global | §3.3, Q-3 : pas de fil de rendu ni de file de commandes ; contributions par une file bornée sans verrou, appliquées au point de service ; données par image par la publication de `002-boucle-d-image/001-frame-sommaire-et-validation.md` et l'anneau d'envoi |
| EX-8 événements et statistiques sans coût sans écouteur | §3.15 : compteurs par image dans une table réservée ; événements émis seulement si un abonné existe (un atomique lu) |
| EX-9 surfaces de pilotage | §9 |
| EX-10 validation contrôlable à l'exécution | réglages `render_graph.debug.*`, prise d'effet à la recompilation suivante, lancée aussitôt (§9) |
| EX-11 détection active en parallèle | §3.6 (types) et `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9 (contrôle à la soumission, après l'enregistrement parallèle) |
| EX-12 refléter Metal sans calcul inutile | §3.11 : les états fins se calculent une fois, à la compilation ; aucun calcul par image ; sous Metal, aucune coupure `Layout` n'est même produite |
| EX-13 rien ne dépend de l'asynchrone | §3.12 : une file repliée donne le même graphe, sans changer une ligne d'appelant |
| EX-14 ressources inutilisées sans effet | §3.6 : un usage que la réflexion de `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` prouve inutilisé est dit et retiré des vies, sauf geste `keep_declared` ; un jeton seulement jamais résolu est dit, jamais retiré ; un jeton retiré qu'on lie rend l'indice neutre, compte, et recompile |
| EX-15 « mes entrées n'ont pas changé » | §3.13 : l'empreinte d'une passe ; la sortie gardée ; la bande gardée |

### Les treize questions

| Question | Réponse |
|----------|---------|
| Q-1 grain de réutilisation | Trois grains : la **forme compilée** du graphe entier d'une sortie (gardée tant que les déclarations ne changent pas, §3.7) ; la **bande** de chaque unité d'enregistrement (gardée tant que l'empreinte de sa passe ne change pas, §3.13) ; la **sortie gardée** d'une passe (la passe n'est pas soumise, §3.13) |
| Q-2 « une passe n'a pas changé » | Par une **empreinte** que la passe rend à chaque image (`PassRecord::stamp`, un `u64` lu en quelques nanosecondes) combinée aux **versions** des ressources qu'elle lit, propagées dans l'ordre compilé (§3.13) ; aucune mise en place n'est refaite |
| Q-3 file de commandes séparée ? | Non. Le découplage jeu/rendu vient des étages de `002-boucle-d-image/001-frame-sommaire-et-validation.md` (pas N+1, image N, carte N-1) ; le graphe de l'image tourne sur les workers de frame ; aucune fermeture n'est envoyée d'un fil à l'autre (§3.3) |
| Q-4 partage de mémoire sur Metal | Tas de placement (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.8), décalages choisis à la compilation, coupure `Alias` à la première passe de l'occupant suivant (§3.10) |
| Q-5 fusion sur Apple ; exclusive de l'asynchrone ? | Oui, fusion en passes à phases dès que `tile_based` est lu, dans le budget de tuile de l'appareil et sous la table de politique mesurée (§3.11) ; **non exclusives** : une attente ou un transfert vers une autre file coupe seulement la chaîne fusionnée à cet endroit ; la table mesurée arbitre (§3.12) |
| Q-6 déclarations à la main | La nature de la passe se déduit des usages (rendu s'il a une cible, copie s'il ne fait que copier, sinon calcul) ; les accès sans liaison (arguments indirects, sources de copie) sont des usages typés ; « ne jamais éliminer » disparaît (une passe qui écrit une ressource importée ou exportée est une racine ; un effet hors graphe s'exprime en important la ressource) ; la charge se mesure ; le mode d'accès externe n'existe pas (§3.6) |
| Q-7 ressources externes, mode externe | Les importations sont nécessaires (image de sortie, scène GPU, tampons à plages, image venue d'un autre processus) ; les historiques temporels deviennent des ressources du graphe à plusieurs couches (§3.10) ; le mode d'accès externe ne l'est pas : tout travail hors graphe passe par `submit_background` de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, avec ses accès déclarés (§3.6) |
| Q-8, Q-13 ordre des passes | Le graphe **réordonne** dans les contraintes de dépendance : ordre `memory` par défaut (pic de mémoire, puis fusion, puis nombre de coupures ; l'ordre de déclaration départage), avec des **ancres** que l'auteur pose sur les passes qu'il veut fixer ; `declared` en réglage et comme **ordre de référence** des essais (§3.8, §13.4 question 1) |
| Q-9 visibilité de profilage | Une portée de temps et un marqueur par passe (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.21), lus au point de service ; compteurs par image ; événements à l'abonnement ; graphe compilé lisible et exportable (§3.15, §9) |
| Q-10 placement Metal sûr | Ressources non suivies dans des tas de placement ; synchronisation par nos coupures (`Alias` : barrière de file en Metal 4, fence en Metal 3, `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.9) ; le contrôle des alias de `010-carte-graphique/001-gpu-sommaire-et-validation.md` en essai (§3.10) |
| Q-11 même déclaration pour lier et informer | Oui, et mieux : la déclaration rend des **jetons** ; seul un jeton donne l'indice de liaison que la passe pousse au shader ; liaison et information ne peuvent pas diverger (§3.6) |
| Q-12 fermetures et durée de vie | Le code d'une passe est un objet (`Box<dyn PassRecord>`) fait hors image, possédé par la forme compilée, `'static` et `Send + Sync` : aucune borne de taille, aucun pointeur pendant possible en Rust sûr ; les données d'une image s'atteignent par poignées (§3.6) |

### Ce que `010-carte-graphique/001-gpu-sommaire-et-validation.md` §13.6 demande à ce design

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
| l'appareil par la porte de l'image, prêt et reprise autour de l'encodage et de la soumission, une image à la fois par appareil | §3.5 (§15.46 de `010-carte-graphique/001-gpu-sommaire-et-validation.md` : `ImageAccess`, `ImageTapesSlot`, `LendTapesTask`, `TakeBackTapesTask` ; le groupe d'images de `002-boucle-d-image/001-frame-sommaire-et-validation.md` A39) |
| (`002-boucle-d-image/001-frame-sommaire-et-validation.md` A47 ligne 4 (c)) « un graphe qui enregistre en parallèle fait enregistrer ses passes dans leurs propres bandes, puis un seul nœud exclusif les ajoute à la liste dans l'ordre de soumission » | §3.5 : `GatherTapesTask` |

### Ce que `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6 demande à ce design

| Demande | Réponse |
|---------|---------|
| bloc de la caméra nommé par son adresse dans l'anneau d'envoi, jamais copié à l'enregistrement | §3.16 : les **blocs de l'image**, une tranche de l'anneau prise en tête d'image ; les passes en poussent l'adresse ; la demande d'une **racine d'image** à `010-carte-graphique/001-gpu-sommaire-et-validation.md` pour que cette adresse ne soit plus écrite dans la bande (§13.6, demande G1) |
| nœud du verrou juste avant `SubmitTask`, nœud de l'avis juste après | §3.5 : `OutputHooks::before_submit` et `after_submit` |
| la marge de bord de la reprojection agrandit l'image rendue | §3.9 : l'étendue rendue d'une sortie est l'étendue de la surface agrandie de `present.reprojection.guard_band_permille` de chaque côté quand la reprojection est allumée |

### Ce que `002-boucle-d-image/014-decoupage-en-lots.md` A39.16 laisse à ce design

Le remplacement en place du graphe d'un étage « n'est pas écrit ici […] ; ce lot-là l'ajoute au
tableau, par la même file (une troisième sorte de demande), et le dit ». **Réponse** : §3.7, demande
F1 au §13.6 et lot `frame-graphe-remplace` au §14.

### Ce que `009-editeur/009-editeur-sommaire-et-validation.md` attend (§3.10, pas 10)

La vue 3D devient **une cible du rendu à la taille du trou**, composée sur la carte sans copie.
**Réponse** : §3.17. La vue est une contribution du renderer à la sortie de la fenêtre ; son image est
une ressource **exportée et gardée**. La composition reste sur le chemin `compose` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.20,
jouée par le fil de présentation avec la rotation tardive (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11 point 4,
`009-editeur/009-editeur-sommaire-et-validation.md` §3.10 point 3) : le graphe exporte la vue, rien de plus. Quand la vue ne change pas, ses
passes ne partent pas (§3.13) ; un redimensionnement du trou reste dans la marge d'étendue sans recompiler
(§3.9).

## 3. Architecture
[002-architecture.md](002-architecture.md)
### 3.1 Vue d'ensemble
[002-architecture.md](002-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[002-architecture.md](002-architecture.md)
### 3.3 Fils, données et découplage (Q-3, EX-7)
[002-architecture.md](002-architecture.md)
### 3.4 Très petite et très grosse machine (DEC-105, DEC-141, DEC-148)
[002-architecture.md](002-architecture.md)
### 3.5 Le graphe de l'image d'une sortie
[002-architecture.md](002-architecture.md)
### 3.6 Déclarer : une passe, ses usages, ses jetons (EX-1, EX-11, EX-14, Q-6, Q-7, Q-11, Q-12)
[002-architecture.md](002-architecture.md)
### 3.7 Compiler hors de l'image, garder, remplacer en place (EX-2, Q-1, GRF-R1)
[002-architecture.md](002-architecture.md)
### 3.8 Les étapes de la compilation
[002-architecture.md](002-architecture.md)
### 3.9 Étendue, marge, variantes (EX-2, et la marge de reprojection)
[002-architecture.md](002-architecture.md)
### 3.10 La mémoire des transitoires : placement compilé, partagé par appareil (EX-4, Q-4, Q-10, GRF-R3, GRF-R4, GRF-R5)
[002-architecture.md](002-architecture.md)
### 3.11 Coupures, chaînes fusionnées, GPU à tuiles (EX-12, Q-5, GRF-R6, GRF-R14, T-GPU-8, T-GPU-9)
[002-architecture.md](002-architecture.md)
### 3.12 Le calcul asynchrone (EX-5, EX-13, Q-8, GRF-R12)
[002-architecture.md](002-architecture.md)
### 3.13 Ce qu'une image fait vraiment : empreintes, versions, bandes gardées, sorties gardées (EX-2, EX-15, Q-2, GRF-R15, D16)
[004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md)
### 3.14 Validation (EX-6, EX-10, EX-11, GRF-R7, GRF-R8, GRF-R13, GRF-R18)
[004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md)
### 3.15 Mesures, événements, statistiques (EX-8, Q-9)
[004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md)
### 3.16 Les blocs de l'image : la caméra par son adresse (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §13.6)
[004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md)
### 3.17 La sortie de `present` et la vue 3D de l'éditeur
[004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md)
### 3.18 Table des chemins (DEC-142, DEC-148)
[004-empreintes-et-bandes-gardees.md](004-empreintes-et-bandes-gardees.md)
## 4. API publique
[005-api-publique.md](005-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| dépôt d'une contribution | le fil de son auteur | hors image | file bornée sans verrou ; mot de résumé |
| application des contributions, clé de forme, choix de variante | point de service du module (lot de service) | hors image | entrée possédée du lot |
| compilation | un travail de fond du module, aux priorités de R3.5 | hors image, hors du lot de service, en fond | aucune : il reçoit ce que dit R3.3 et rend une forme |
| création des objets de la carte de la forme, liaison du graphe, graphe de l'ordonnanceur (étape 12) | point de service (`background_done`) | hors image | `010-carte-graphique/001-gpu-sommaire-et-validation.md` (création hors image) |
| dépôt ou remplacement du graphe | point de service de `present` | hors image | tableau des sorties de `002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| `PlanImageTask`, `GatherTapesTask` | workers de frame, nœuds exclusifs | dans le lot d'image | ordre du graphe |
| `RecordPassesTask` | workers de frame, nœud parallèle | dans le lot d'image | chaque bloc possède sa bande et sa case du `BlockOutput` |
| encodage, verrou, soumission, reprise, avis | nœuds de `010-carte-graphique/001-gpu-sommaire-et-validation.md` et de `present` | dans le lot d'image | ceux de `010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| lecture des temps par passe, statistiques, événements | point de service | hors image | anneau réservé |
| mesure d'une table de politique (asynchrone, coupures, fusion, réservoir) | travail de fond (`job`) | hors image, à la commande ou à la première ouverture d'un appareil jamais mesuré, si `render_graph.policy.measure_on_first_open` | soumission de fond de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; la table s'écrit au point de service, une recompilation suit |

**Place dans le recouvrement des étages (D3).** Pendant que la piste calcule le pas N+1, le lot
d'image prépare, enregistre et soumet l'image N, et la carte exécute l'image N-1. Le graphe n'ajoute
**aucune** attente : il ne lit rien de la carte dans l'image (les temps se lisent au point de service,
des images plus tard), et la borne d'images en vol reste celle de `present` (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §5).

**Points de synchronisation, et pourquoi.** `PlanImageTask` est exclusif parce qu'il décide pour
toutes les passes à partir d'empreintes et de versions qui se propagent dans l'ordre ; il est court
(une boucle sur des tables plates). `GatherTapesTask` est exclusif parce que l'ordre de soumission est
sériel et que la case des bandes se prend et se remet par un seul nœud (`010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) ligne 4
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
| table des bandes gardées | une place par unité **et par case d'image en vol** pour les unités qui nomment une importation variable, **et par rang de couche** pour celles qui touchent un historique, une par unité sinon (`ImageTapesSlot::new(access, kept_places)`, le rang devenant `unité × cases + case`) | `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive) |
| placements des historiques (§3.10) | un décalage par ressource et par rang de couche | `PlanImageTask` |
| listes de consommateurs (passage en arrière, §3.13) | 4 octets par arête | `PlanImageTask` |

Pour un graphe de 300 passes, 1 000 ressources et 3 000 usages : environ 150 Kio par forme, hors des
boîtes `PassRecord` de l'auteur. Rien de cela n'est alloué à l'image.

**Les transitoires** : un tas par classe et par appareil, dimensionné au plus grand pic des formes en
place (§3.10), grandi au point de service par `010-carte-graphique/001-gpu-sommaire-et-validation.md` (création hors image), rendu quand plus aucune
forme ne le demande depuis `render_graph.memory.release_after_ms`. Les ressources gardées : un tas par
sortie, à la somme de leurs tailles.

**Budget d'allocation par image : zéro**, sur `PlanImageTask`, `RecordPassesTask` (hors de ce que
l'auteur de la passe fait dans `record`, tenu par ses propres essais), `GatherTapesTask` ; prouvé par
`image_graph_allocates_nothing_once_warm` (l'allocateur de comptage de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, une fenêtre de cent
images après échauffement, avec et sans réenregistrement, avec une passe sautée et une bande refusée).

**Quand rien ne change** : aucune image n'est demandée (`002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; aucune tâche du module ne tourne ;
son point de service lit un mot de résumé.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | Sans objet : aucun objet du monde ; les données de rendu sont des tables possédées par le module et des poignées générationnelles de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; aucun `Rc`/`Arc` dans des données de jeu (les `Arc` de la porte de l'image et de la case des bandes sont de l'infrastructure de la carte, `010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `046-l-appareil-jusqu-au-graphe-de-l-image-la-porte-de-l-image` (archive)) | revue de code ciblée au lot `graphe-L1` |
| D2 | oui | Aucun fil de rendu : enregistrement parallèle sur les workers de frame, sans verrou ; compilation en fond ; contributions par file sans verrou | essais `recording_spreads_over_participants`, `contributions_never_wait` ; zones de Tracy au banc |
| D3 | oui | Le graphe tient dans le lot d'image de `002-boucle-d-image/001-frame-sommaire-et-validation.md` ; aucune lecture de la carte dans l'image ; compilation hors image, ancienne forme gardée pendant ce temps | essai `compilation_never_stalls_the_image` ; `bench/frame-pipeline` |
| D4 | oui | Tables réservées à la compilation ; aucune allocation par image | `image_graph_allocates_nothing_once_warm` |
| D5 | oui | Aucune réflexion d'exécution : la déclaration est faite de méthodes typées, aucun macro ni métadonnée lue à l'image ; la réflexion du shader (EX-14) est lue à la compilation | revue ; essai `declared_unused_is_reported_and_dropped` |
| D6 | oui, pour sa part | Chaque passe déclare ses pipelines (`PassDecl::pipeline`) ; chaque forme en donne la liste à `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, qui les prépare **au chargement** (demande S1) ; une recompilation du graphe ne crée aucun pipeline, elle lit leur état ; une passe dont un pipeline n'est pas prêt est sautée avec son groupe et comptée (`gpu.pipeline_not_ready`) ; un pipeline non déclaré est refusé à l'enregistrement | essais `pipeline_not_ready_skips_its_group`, `recompiling_the_graph_compiles_no_pipeline` (le compteur de C-3 de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ne bouge pas pendant cent recompilations) |
| D7 | oui | Le graphe ne connaît ni objets ni draw : une passe enregistre des dessins indirects écrits par la carte (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.15) ; le découpage d'une passe longue est par tranches d'éléments, pas par objet | revue ; `bench/graphe-rendu` (nombre de commandes par passe indépendant du nombre d'objets) |
| D8 | oui | Barrières, vies, alias, fusion et asynchrone déduits de la déclaration ; aucune coupure écrite par un auteur ; accès non déclaré impossible en Rust sûr, et refusé à la soumission en production | essais `cuts_are_derived_never_written`, `undeclared_resource_cannot_be_bound`, `strict_replay_accepts_every_compiled_form` ; `010-carte-graphique/001-gpu-sommaire-et-validation.md` `verifier_runs_with_parallel_recording` |
| D9 | non | Sans objet : aucune logique de jeu, aucun script | — |
| D10 | oui | Une contribution changée recompile en fond et remplace le graphe en place, sans fermer de fenêtre ni attendre une image ; le rechargement d'un module contributeur retire et redépose sa contribution | essai `module_reload_recompiles_in_place` |
| D11 | oui, pour sa part | L'image du processus du jeu entre dans le graphe de l'éditeur comme une importation d'un autre processus (T-EDI-1) ; quand ce processus tombe, son possesseur marque la cellule de version perdue et le graphe lit la texture neutre à sa place, sans sauter une passe ni perdre une image (§3.6) ; le graphe du jeu, lui, vit dans son processus | essai `a_lost_import_from_another_process_reads_the_neutral_texture` |
| D12 | non | Sans objet : le rendu relatif à la caméra est au renderer ; le bloc de la caméra porte ce qu'il y met | — |
| D13 | non | Sans objet : aucune lecture de fichier ; la seule écriture de fichier (exportation d'une ressource, du graphe) est un travail de fond | — |
| D14 | oui | Une crate, aucun générique public entre crates, un seul trait objet appelé une fois par unité | `tools/check.sh` (contrôle des génériques publics) ; C-1 |
| D15 | oui | Aucune image n'attend une compilation ; une étendue qui change sous la capacité ne recompile rien ; une faute de passe perd au plus une image, l'image d'avant restant à l'écran ; le bloc de la caméra verrouillé juste avant la soumission | essais `extent_change_under_capacity_never_recompiles`, `a_refused_tape_loses_one_image_at_most` ; C-6 et C-7 par `bench/pacing` et `bench/latence` |
| D16 | oui | Forme gardée ; bandes gardées ; passes à sortie gardée sautées, avec tout ce qui ne sert qu'à elles (passage en arrière) ; aucune image demandée par le graphe sans contribution changée | essai `still_image_records_nothing_and_allocates_nothing` ; C-5 par `bench/scene-immobile-gpu` et `bench/graphe-rendu` |

**Risques propres au graphe de rendu.**

| Risque | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| GRF-R1 graphe reconstruit à chaque image | forme compilée gardée, recompilée sur changement de forme seulement (§3.7) | `shape_unchanged_compiles_nothing` ; B-GPU-9 |
| GRF-R2 allocations massives à la construction | rien n'est construit à l'image ; la compilation alloue hors image (§6) | `image_graph_allocates_nothing_once_warm` |
| GRF-R3 verrous globaux sur pools et tuyau | ni pool, ni tuyau ; file bornée sans verrou ; objets placés retrouvés hors image (§3.3, §3.10) | revue ; `contributions_never_wait` |
| GRF-R4 recherche linéaire dans le pool | aucune recherche à l'image ; table de hachage hors image | revue |
| GRF-R5 aucun partage de mémoire sur Metal | tas de placement Metal, placement compilé (§3.10) | B-GPU-5 ; `aliased_transients_share_ranges_on_every_backend` |
| GRF-R6 fusion seulement à tuiles, exclusive de l'asynchrone | fusion sur toute capacité `tile_based` lue, Mac compris ; non exclusive (§3.11) | B-GPU-4 ; `fusion_and_async_coexist` |
| GRF-R7 déclarations à la main nombreuses | nature déduite ; accès sans liaison typés ; ni « ne jamais éliminer », ni charge, ni mode externe (§3.6) | revue de l'API ; `pass_kind_is_derived` |
| GRF-R8 passes sans paramètres | n'existent pas (§3.14) | revue de l'API |
| GRF-R9 chemin de commande hétérogène | une seule voie de contribution, aucune file de commandes de rendu (§3.3) | revue |
| GRF-R10 sondage dont l'état dépend de l'historique | aucun sondage : point de service réveillé par le mot de résumé ; un réglage s'applique par sa valeur lue, jamais par un rappel de changement (règle de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | `render_graph_without_outputs_costs_nothing` |
| GRF-R11 réglages globaux comportementaux nombreux | réglages déclarés, bornés, décrits, par sortie quand il le faut ; leur combinaison entre dans la clé de forme, si bien qu'une combinaison donne toujours la même forme, essayée par profil | C-9 ; `every_setting_combination_compiles_the_strict_replay` (profils simulés) |
| GRF-R12 ordre figé | réordonnancement déterministe (§3.8) | `memory_order_lowers_the_peak` ; `bench/graphe-rendu` |
| GRF-R13 détection éteinte en parallèle | types et contrôle de `010-carte-graphique/001-gpu-sommaire-et-validation.md` en production (§3.6, §3.14) | `undeclared_resource_cannot_be_bound` ; `verifier_runs_with_parallel_recording` |
| GRF-R14 asynchrone absent sur Metal, barrières grossières | Metal : seconde file écrite, repliée jusqu'à la mesure (B-GPU-3) ; aucune coupure de disposition ; coupures groupées par frontière (§3.11, §3.12) | B-GPU-3 ; `metal_form_has_no_layout_cut` |
| GRF-R15 cache « inchangé » par système | empreinte, version, sortie gardée, génériques (§3.13) | `kept_output_skips_its_passes` |
| GRF-R16 états de sous-ressources par passe | plages d'intervalles, à la compilation seulement (§3.8) | `one_mip_costs_one_range` |
| GRF-R17 ressources déclarées inutilement | dites, et retirées sur la preuve de la réflexion (§3.6) | `declared_unused_is_reported_and_dropped`, `binding_a_removed_token_gives_the_neutral_index_and_recompiles` |
| GRF-R18 garde-fous contournés | aucun chemin hors graphe sans contrôle : le fond passe par `submit_background` vérifié (§3.6) | `010-carte-graphique/001-gpu-sommaire-et-validation.md` `undeclared_direct_access_is_skipped` |

**Comportements tenus à l'écart** : mode immédiat (non : réglage de
compilation sérielle, §3.14) ; variables globales de phases du compilateur (non : réglages déclarés,
dans la clé de forme) ; seuils figés (non : coûts mesurés, règles lues) ; passes hors suivi (non) ;
fermetures à règles de vie à la main (non : `'static` possédé) ; deux pools à politiques différentes
(non : aucun pool, un réservoir de transitoires par appareil) ; exclusion fusion/asynchrone (non).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-GPU-10 graphe compilé, gardé, réordonnant | MUST | oui | §3.7, §3.8, §3.10, §3.11 | mesuré ici (B-GPU-9, B-GPU-4, B-GPU-5) |
| T-GPU-9 pas de suivi par ressource en production | MUST | oui, pour sa part | coupures compilées, groupées par frontière (§3.11) ; le vérificateur est à `010-carte-graphique/001-gpu-sommaire-et-validation.md` | mesuré ici (B-GPU-2, `010-carte-graphique/001-gpu-sommaire-et-validation.md`) |
| T-GPU-8 architecture à tuiles | MUST (GPU à tuiles) | oui | chaînes fusionnées en passes à phases, cibles transitoires (§3.11) | à mesurer ici (B-GPU-4) |
| T-GPU-3 plusieurs files, asynchrone mesuré | MUST | oui, pour sa part | table de politique mesurée, bifurcation et jonction (§3.12) | Metal : replié jusqu'à B-GPU-3 ; autres : conçus sans être mesurés |
| T-GPU-1 bindless | MUST | oui, en usage | jetons qui rendent des `BindIndex` ; ensembles importés (§3.6) | mesuré ici (`010-carte-graphique/001-gpu-sommaire-et-validation.md`) |
| T-GPU-4 un seul appareil pour la scène et l'interface | MUST | oui | la vue de l'éditeur rendue par le graphe de la sortie de sa fenêtre et composée par le chemin `compose`, sur le même appareil (§3.17) | mesuré ici au pas 10 de l'éditeur |
| T-GPU-11 pilotage par la carte, niveau 1 | MUST | oui, en usage | usage `indirect_args` typé ; aucune hypothèse de draw par objet (§3.6) | mesuré ici (`010-carte-graphique/001-gpu-sommaire-et-validation.md`, B-GPU-6) |
| T-GPU-16 débogage en trois étages | MUST | oui, pour sa part | marqueur et portée par passe ; compilation sérielle de débogage ; rejeu strict (§3.14, §3.15) | mesuré ici (B-GPU-11) |
| T-GPU-17 structures d'accélération comme ressources du graphe | SHOULD | oui | usages `accel_read`, `accel_build` ; capacité lue (§3.6, §3.11) | conçu sans être mesuré (P3c, P10) |
| T-EFX-24 horodatages GPU par effet | MUST (chantier) | oui | une portée de temps par passe (§3.15) | mesuré ici |
| T-LAT-3 caméra verrouillée au plus tard | MUST | oui, pour sa part | blocs de l'image par adresse ; nœud du verrou avant la soumission (§3.16) | à mesurer ici (`bench/latence`) |
| T-LAT-14 reprojection de rotation | SHOULD (chantier) | oui, pour sa part | marge de bord appliquée à l'étendue rendue (§3.9) | conçu ; mesuré avec `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (B3) |
| T-GPU-2, T-GPU-5, T-LAT-1, T-LAT-2, T-LAT-4 à T-LAT-6 | MUST | sans objet ici | aux designs `010-carte-graphique/001-gpu-sommaire-et-validation.md`, `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | — |
| T-GPU-6 lectures sans attente | SHOULD | oui | exportation d'une ressource par l'anneau de lecture, sans attente (§9) | mesuré ici (`010-carte-graphique/001-gpu-sommaire-et-validation.md`) |
| T-GPU-7 outils des fabricants | SHOULD | oui, pour sa part | noms de passes dans les marqueurs, lisibles par le débogueur de Metal, RenderDoc, PIX | adapté (outils d'Apple) |
| T-WEB-12 à T-WEB-14 export web | MUST (chantier) | oui, pour sa part | §8 « Export web » | conçu sans être mesuré |
| T-GPU-15 un appareil par GPU, second GPU | SHOULD | pour sa part | un graphe par sortie et par appareil ; une contribution qui nomme une ressource d'un autre appareil est refusée par son nom ; le passage d'un appareil à l'autre est une importation d'allocation exportable (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.19), jamais une passe qui franchit deux appareils (§3.4) | bloqué (B-GPU-10 exige deux GPU) |
| T-EDI-1 « Jouer » dans un processus enfant, image par surface partagée | MUST (chantier) | pour sa part | l'image du jeu est une importation d'un autre processus, perdue sans dommage (§3.6, D11) | conçu ; mesuré avec `prep-editeur-image-partagee` |
| T-EDI-6 une surface et un rythme par fenêtre, aucun rendu au repos | MUST (chantier) | pour sa part | une sortie et un graphe par fenêtre ; aucune image demandée par le graphe sans contribution changée ; la mémoire de travail commune aux fenêtres d'une carte (§3.10) | mesuré ici avec l'éditeur (`bench/editeur-au-repos`) |
| T-XR-1 « vues » au pluriel, T-XR-5 reprojection de rotation | MUST, SHOULD (chantier) | pour sa part | `OutputDesc::views` ; une sortie de casque (`SurfaceTarget::Runtime` de `010-carte-graphique/001-gpu-sommaire-et-validation.md`) est une sortie comme une autre ; la fusion ne mêle que des passes du même nombre de vues ; la marge de bord vaut pour la reprojection d'un casque comme d'un écran (§3.9) | conçu sans être mesuré (simulateur du runtime) |
| T-XR-6 regard et mains jamais journalisés | MUST (chantier) | sans objet ici | le graphe ne lit ni ne journalise aucune donnée de suivi ; un bloc de l'image qui en porte n'est jamais exporté par `render_graph.resource.export` sans l'accord de `xr` | — |

Toute technique MUST du chantier est appliquée ou renvoyée à son design ; aucun écart.

### État de l'art

Lu le 2026-12-11, par l'architecte et par la recherche du même jour (DEC-313 : toujours
vérifier sur internet la meilleure technique). Chaque chiffre porte son matériel quand la source le
donne ; aucun n'est une mesure de ce moteur.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Retirer les barrières inutiles, sans suivi par ressource ; **mais** une perte sur carte intégrée | Malyshau, *Global Pass Barriers Without Per-Resource RHI Tracking: A Cross-Vendor Study with Blade*, arXiv 2607.26506, 29 juillet 2026, https://arxiv.org/abs/2607.26506 : entre 16 passes de calcul indépendantes, durée de la carte −29,3 % (RTX 5070) et −32,3 % (RX 7900 XT) ; passes de rendu indépendantes −32,4 % et −7,3 % ; **+42,4 %** sur une Radeon 780M (carte intégrée) à 32 passes ; aucun effet établi sur des chaînes dépendantes ; l'écart de coût avec une couche qui suit chaque ressource « ne peut pas être attribué au suivi seul » ; sous Metal, la question n'est pas tranchée | moins de temps de la carte là où la mesure le montre | oui, **sous une table mesurée par carte** (`cuts.mode`, §3.11) : la règle des cartes séparées n'est jamais imposée à une carte intégrée | `render_graph.cuts.measure` ; B-GPU-2 |
| L'étage de lecture précis dans une barrière | Khronos, *Using pipeline barriers efficiently* (exemple), https://docs.vulkan.org/samples/latest/samples/performance/pipeline_barriers/README.html : −13 % de temps d'image en passant l'étage de destination des sommets aux fragments (matériel non dit) | temps de la carte | oui : `ReadStage` dans chaque usage (§3.6), sous la même table (une carte qui préfère les barrières larges les prend) | `bench/graphe-rendu` |
| Compilation du graphe mise en cache tant que le rendu ne change pas | principe connu : ne recompiler le graphe que quand le rendu diffère de l'image d'avant | moins de temps processeur par image | oui, et plus : la déclaration ne se refait pas et les bandes sont gardées | B-GPU-9 |
| Graphe reconstruit à chaque image, mais très vite | principe connu | — | **non** : l'enregistrement des commandes serait refait à chaque image, ce qui coûte bien plus que la compilation ; ici la compilation par image vaut **zéro**, et le coût total du graphe immobile, enregistrement compris, est de **3 µs plus 30 ns par passe** (§12), mesuré au banc sur le temps total du graphe et de l'enregistrement | `bench/graphe-rendu` (scénario « immobile demandée ») |
| Graphe de rendu Vulkan avec fusion en sous-passes, cibles transitoires, alias d'images entières, et réordonnancement pour le recouvrement | Granite (H.-K. Arntzen), *Render graphs and Vulkan — a deep dive*, 15 août 2017, https://themaister.net/blog/2017/08/15/render-graphs-and-vulkan-a-deep-dive/ : fusion des passes voisines aux dépendances « par région » ; cible transitoire sans mémoire sur tuiles ; alias d'objets entiers de même taille et format, historiques exclus ; réordonnancement pour le recouvrement, les candidates à la fusion en premier | bande passante, mémoire | oui, et plus : ici l'alias est au niveau de la mémoire (tailles et formats différents), les historiques ont leurs trous partagés (§3.10), et la fusion passe par une table mesurée | B-GPU-4, B-GPU-5 |
| Fusion automatique des passes de rendu en une passe native sur GPU à tuiles | principe connu des GPU à tuiles | bande passante retirée | oui, avec en plus les cibles sans mémoire, la phase de calcul dans la tuile, et sans exclure l'asynchrone | B-GPU-4 |
| La fusion peut faire perdre ; budget de tuile ; tuile non garantie par la lecture locale | Arm, *Vulkan subpasses: the good, the bad and the ugly*, 6 novembre 2025, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/vulkan-subpasses-the-good-the-bad-and-the-ugly ; Arm, *Framebuffer fetch in Vulkan*, 30 janvier 2024, https://developer.arm.com/community/arm-community-blogs/b/mobile-graphics-and-gaming-blog/posts/framebuffer-fetch-in-vulkan ; Khronos, exemple *Subpasses* (Mali-G76), https://docs.vulkan.org/samples/latest/samples/performance/subpasses/README.html | éviter une perte | oui : table mesurée de la fusion, budget de tuile lu (G3), `VK_EXT_shader_tile_image` là où il garantit la tuile (§3.11) | B-GPU-4 ; `render_graph.fusion.measure` |
| Lecture locale au pixel dans le rendu dynamique, au cœur de Vulkan 1.4 | Khronos, page de référence `VK_KHR_dynamic_rendering_local_read`, https://docs.vulkan.org/refpages/latest/refpages/source/VK_KHR_dynamic_rendering_local_read.html (lue le 2026-12-11 : « promue à Vulkan 1.4 » ; le cœur n'exige que les ressources de stockage et les cibles de couleur à un échantillon) | fusion sous Vulkan sans objets de passe de rendu | oui, avec les deux propriétés lues (§3.11) | conçu sans être mesuré |
| Calcul dans la tuile : shaders de tuile, blocs d'image, cibles sans mémoire | Apple, *Tailor your apps for Apple GPUs and tile-based deferred rendering*, https://developer.apple.com/documentation/metal/tailor-your-apps-for-apple-gpus-and-tile-based-deferred-rendering ; Apple, *MTLStorageMode.memoryless*, https://developer.apple.com/documentation/metal/mtlstoragemode/memoryless (lue le 2026-12-11) | bande passante et mémoire retirées ; résolution multiéchantillon sur mesure dans la tuile (C-11) | oui : phase `tile_dispatch` (§3.11, demande G4) | à mesurer ici |
| Alias des historiques dans le temps | Birtwistle, Durand, présentation publique à REAC, juin 2023, https://enginearchitecture.org/downloads/reac2023_task_graph_renderer.pdf : « plusieurs dizaines de mégaoctets », surtout aux très hautes définitions (matériel non dit) ; la même source juge non viable, sur carte à tuiles, de couper une longue passe en plusieurs tampons | mémoire, donc des historiques plus fins à mémoire égale (C-11) | oui : `history` dès `graphe-L1`, trous au lot `graphe-historiques` (§3.10) ; la coupe des longues passes mesurée par B-GPU-4 (§3.11) | `bench/graphe-rendu` |
| Squelette d'ordre explicite plutôt qu'un ordre entièrement libre | présentation publique à REAC, 2025 : ordre de base explicite, passes ajoutées par dépendance, ordres asynchrones par plateforme ; l'ordre guidé par les données pose des « défis de stabilité » | stabilité de l'ordre | oui : ancres `anchor_after` et `declared` comme ordre de référence des essais (§3.8) | `memory_and_declared_orders_give_the_same_image` |
| Ordonnanceur de graphe qui pèse barrières, mémoire, ordre d'entrée et changements de file | AMD, *Introducing AMD Render Pipeline Shaders SDK*, GPUOpen, 15 décembre 2022, https://gpuopen.com/learn/rps_1_0/ (aucun chiffre dans l'article) | pic de mémoire plus bas | oui, en forme : ordre `memory` et `declared` (§3.8) ; la bibliothèque (C++, Direct3D 12 et Vulkan, sans Metal) n'est pas reprise (§10) | `bench/graphe-rendu` |
| Tri par niveaux et regroupement par sorte de commande | principe connu | temps de la carte | à mesurer : critère du banc, retenu s'il gagne (§3.8) | `bench/graphe-rendu` |
| Placement d'offsets « du plus gros au plus petit » sur des intervalles de vie | Pisarchyk, Lee, *Efficient Memory Management for Deep Neural Net Inference*, arXiv:2001.03288, 2020, https://arxiv.org/abs/2001.03288 : jusqu'à 11 % de mémoire en moins que les meilleures méthodes d'alors (résumé ; article non relu en entier) | pic de mémoire proche de la borne basse | oui, avec le plus petit trou qui tient (§3.10) ; écart à la borne basse publié, seuil 10 % | `bench/graphe-rendu` |
| Placeur exact de mémoire statique | MiniMalloc, Google, ASPLOS 2023, https://github.com/google/minimalloc (Apache-2.0) | mesurer l'écart de notre placement à l'optimum | oui, **comme outil du banc** seulement, jamais une dépendance | `bench/graphe-rendu` |
| Initialiser une ressource placée à sa première utilisation | AMD, *RDNA Performance Guide*, 22 mars 2023, https://gpuopen.com/learn/rdna-performance-guide/ : sinon blocage ou corruption | justesse | oui : règle de première utilisation (§3.10) | `first_use_of_an_aliased_resource_initializes_it` |
| Alias et files multiples : vies disjointes sur deux files, course | règle à nous | justesse | oui : règle et essai (§3.10) | `aliased_transients_on_two_queues_never_overlap_in_time` |
| Recouvrement d'une image à l'autre par le calcul asynchrone | NVIDIA, *Advanced API Performance: Async Compute and Overlap*, https://developer.nvidia.com/blog/advanced-api-performance-async-compute-and-overlap | temps de la carte, là où l'on présente depuis la file de calcul | **non** : écart voulu (§3.12, §13.1), rouvert si B-GPU-3 gagne | B-GPU-3 |
| Encodeur de calcul unifié de Metal 4 ; passe de rendu suspendue et reprise sur plusieurs tampons | Apple, *Understanding the Metal 4 core API*, https://developer.apple.com/documentation/metal/understanding-the-metal-4-core-api | temps processeur de l'encodage | oui : groupes d'encodeur (§3.11, demande G5), pris s'ils gagnent | `bench/gpu-enregistrement` |
| Recouvrement de mémoire réservé aux tas automatiques sous Metal ; tas de placement gérés par l'application | Apple, *makeAliasable()*, https://developer.apple.com/documentation/metal/mtlresource/makealiasable() (page lue en entier le 2026-12-11) | partage de mémoire sûr sous Metal | oui : tas de placement et nos coupures (§3.10) | B-GPU-5 |
| Graphes de rendu déclaratifs en Rust, forme à affectation unique | *myth-engine* (même source que plus haut) | — | non : reconstruit à l'image, sans bandes gardées ni fusion en tuile ; une notion confirmée (vies précises) | — |
| Retour du pilote sur la fusion effective | Khronos, `VK_EXT_subpass_merge_feedback` | diagnostic | plus tard : ce design n'emploie pas d'objets de passe de rendu | — |

**Ce que la mesure faite ici vaut** : seulement pour la machine de mesure (Metal, M2 Max) ; les chemins
Vulkan et Direct3D 12 sont conçus sans être mesurés (DEC-148). Les tables de politique sont par carte :
ce qui gagne sur une carte n'est jamais présumé sur une autre.

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| La résolution s'adapte à la charge par **seizièmes** de la fraction, en baisse dès que la médiane dépasse la cible, en remontée quatre secondes plus tard : des changements d'étendue fréquents | **dépassé** : l'étendue change à l'image sous la capacité compilée, sans recompiler ni recréer une ressource (§3.9) | `extent_change_under_capacity_never_recompiles` ; scénario « résolution qui glisse » de `bench/graphe-rendu` |
| La mesure du coût de l'appareil soumet **chaque passe seule** pour que les images voisines n'attendent qu'une passe | **dépassé** : le temps de chaque passe se lit par sa portée de temps, sans sérialiser l'image (§3.15) | essai `pass_timings_are_read_without_serializing` |
| Les niveaux de rendu allument et éteignent des passes par groupe | **retenu** comme notion : un niveau change la clé de forme ; la variante gardée revient sans compiler (§3.9) ; les niveaux eux-mêmes sont à `369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | `level_switch_back_reuses_the_variant` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Chemin 1 (Trillion3D rend) | perdue | rien à exporter : Trillion3D fait son propre rendu ; le graphe ne part pas |
| Déclaration, ordre, coupures, vies (chemin 2, WebGPU) | gardée | la même forme compilée contre la capacité WebGPU (`010-carte-graphique/001-gpu-sommaire-et-validation.md` §3.24) ; les coupures deviennent l'ordre implicite de l'API |
| Partage de mémoire des transitoires | réduite | réemploi d'objets entiers de même description, sans recouvrement ; le pic publié à l'export |
| Fusion à phases | perdue | passes séparées, dit par l'export |
| Calcul asynchrone | perdue | une seule file, repliée sans changement d'appelant |
| Bandes gardées | réduite | réencodées à chaque image |

## 9. Surface de commande
[006-surface-de-commande.md](006-surface-de-commande.md)
### Réglages
[006-surface-de-commande.md](006-surface-de-commande.md)
### Dans l'éditeur
[006-surface-de-commande.md](006-surface-de-commande.md)
## 10. Stack et dépendances

**Aucune dépendance externe neuve.** Le placeur exact MiniMalloc (Apache-2.0) ne sert qu'au banc
`bench/graphe-rendu`, lancé comme un outil à part sur des graphes exportés en fichier : il n'entre ni
dans le moteur ni dans `Cargo.lock` ; s'il devait être lié, sa licence et sa chaîne se contrôleraient à
ce lot. `t3dd_render_graph` dépend de crates du dépôt seulement :
`t3dd_base`, `t3dd_collections` (files bornées, hachage de contenu, ensembles de bits), `t3dd_tasks`
(nœuds, `BlockOutput`, compilateur de graphe), `t3dd_frame` (`OutputBoard`, publication), `t3dd_gpu`
(bandes, coupures, porte de l'image, nœuds de la carte), `t3dd_gpu_module` (la dépendance que demande
`requires = ["gpu"]`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6), `t3dd_module`, `t3dd_settings`, `t3dd_command` et ses macros,
`t3dd_profiling`. L'exportation d'images en fichier (`png`, `exr`) passe par ce que le dépôt emploie
déjà pour les captures (`gpu-L3`, la mire en fichier image) : aucune bibliothèque de plus ; si le
lot `graphe-diagnostic` en demande une, elle se pèse et se contrôle à ce lot.

**Candidates pesées** (DEC-102).

| Besoin du moteur (et le chantier où il arrive) | Notre graphe sur `010-carte-graphique/001-gpu-sommaire-et-validation.md` | Bibliothèque AMD de graphe de rendu (C++, MIT selon son miroir) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|---------------------------|------------------------------------------------------|-----------------------------------------------|
| Bandes et coupures de `010-carte-graphique/001-gpu-sommaire-et-validation.md`, porte de l'image (P2) | offert | absent : son propre modèle de barrières, Direct3D 12 et Vulkan seulement | tout le modèle de `010-carte-graphique/001-gpu-sommaire-et-validation.md` à recoudre ; Metal absent |
| Forme compilée gardée, bandes gardées (P2) | offert | partiel (graphe compilé à l'exécution par image) | — |
| Partage de mémoire sur Metal (P2) | offert | absent (pas de Metal) | — |
| Fusion à phases sur tuiles (P2) | offert | absent | — |
| Rust sûr, sans frontière (DEC-083) | offert | absent : une crate-frontière pour un C++ | une frontière, un dossier `unsafe` |

Notre graphe est retenu : aucune candidate n'offre ce que `010-carte-graphique/001-gpu-sommaire-et-validation.md` a déjà fixé, et la bibliothèque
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
| Reconstruire le graphe à chaque image | simple ; tout changement est pris sans clé | GRF-R1 : coût constant même immobile ; D16 ; C-5 |
| Redéclarer à chaque image et réutiliser la compilation par clé | évite la compilation | la déclaration, ses allocations et le calcul de la clé restent à chaque image ; ne garde pas les bandes |
| Un fil de rendu et une file de commandes | découple le jeu du rendu | les étages de `002-boucle-d-image/001-frame-sommaire-et-validation.md` le font sans fil de plus ; un fil de plus ajoute une latence et un verrou (GRF-R3, GRF-R9) |
| Suivi d'état par ressource à l'exécution (wgpu) | aucune coupure à calculer | T-GPU-9, *Blade* : coût sur le chemin chaud ; le graphe sait déjà |
| Réemploi d'objets entiers seulement | aucun tas de placement | EX-4 ; mémoire bien plus haute |
| Un réservoir de transitoires par sortie, ou par image en vol | aucune règle de file à tenir | la somme des sorties d'un éditeur à plusieurs fenêtres ; la file principale ordonnée rend le partage sûr (§3.10) |
| Placement optimal par programmation linéaire en nombres entiers | pic minimal garanti | durée de compilation non bornée ; le placement glouton atteint la borne basse dans la plupart des cas (Pisarchyk et Lee, 2020) |
| Un nœud de l'ordonnanceur par passe | parallélisme naturel par passe | centaines de nœuds dont la plupart n'ont rien à faire ; un nœud parallèle dont le plan est le travail utile coûte moins (§3.5) |
| Charges d'enregistrement indiquées par l'auteur (un nombre figé d'unités) | simple | le coût mesuré (mots de la bande) est exact et suit la machine |
| Structure de paramètres générée par macro (dérivation), même forme que le shader | une seule déclaration | une crate de macros de plus (D14) ; le jeton typé donne la même garantie sans macro ; à reconsidérer avec la réflexion de `013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` si elle la rend gratuite |
| Mode immédiat (exécution de chaque passe à l'ajout) | retrouver la pile d'un assemblage | deux chemins d'exécution ; ici la déclaration est hors image, la pile est celle de la contribution ; la compilation sérielle et les marqueurs suffisent |
| Fusion et asynchrone exclusifs | barrières simples | perd l'un des deux gains sans mesure ; la coupure de chaîne au seul point de synchronisation suffit |
| Coupures au plus juste partout, sans table | la règle qui gagne sur les cartes séparées | *Blade* (2026) : +42,4 % de durée sur une carte intégrée AMD ; DEC-148 demande les cartes intégrées à égalité |
| Fusion toujours dès que `tile_based` est lu | la puce est faite pour | Arm (2025) : la fusion peut perdre (début des fragments retardé, caches, élimination des tuiles vides) ; la table mesurée décide |
| Historiques importés par le renderer | plus simple | leurs trous ne se partagent pas ; des dizaines de mégaoctets perdus aux hautes définitions (REAC, 2023) |
| Recouvrement d'une image à l'autre par l'asynchrone | un gain possible fort (NVIDIA) | il casse la mémoire commune d'un appareil et la reprise des bandes par image ; l'asynchrone est replié sous Metal ; écart voulu, rouvert sur mesure (§13.1) |
| Composer la vue et l'interface dans le graphe | une passe de plus dans le même graphe | la composition doit suivre la rotation tardive au moment de présenter, sur le fil de présentation (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §3.11) : elle reste sur le chemin `compose` de `010-carte-graphique/001-gpu-sommaire-et-validation.md` |
| Retirer une déclaration sur la seule observation (jamais liée pendant un temps) | EX-14 plus tôt | un cas rare (un réglage, une branche) lirait ensuite une ressource non vivante ; seule la preuve de la réflexion retire |
| Barrières fractionnées (début et fin séparés) | recouvrement fin sous Direct3D 12 et Vulkan | absentes du contrat de `010-carte-graphique/001-gpu-sommaire-et-validation.md` et de Metal ; la coupure du côté de la passe qui attend recouvre déjà ; plus tard, si un banc le montre (§3.11) |
| Garder les bandes sans empreinte (tout gardé par défaut) | D16 maximal sans effort d'auteur | une passe qui dépend d'une donnée hors du graphe garderait des commandes fausses : une image fausse en silence ; le défaut sûr est compté et visible (§13.4 question 3) |
| La bibliothèque de graphe d'AMD | code existant | §10 : ni Metal, ni bandes gardées, ni modèle de `010-carte-graphique/001-gpu-sommaire-et-validation.md` ; frontière `unsafe` pour l'une |

## 12. Plan de tests et de mesures
[007-plan-de-tests-et-de-mesures.md](007-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
### 13.1 Écarts au brief ou aux règles
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
### 13.2 Risques, et ce qui les lève
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
### 13.3 Ce qui n'a pas pu être vérifié
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
### 13.4 Questions pour le mainteneur (recommandation en premier)
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
### 13.5 Questions pour le lecteur de specs
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
### 13.6 Ce que ce design demande aux autres designs
[008-ecarts-risques-et-questions.md](008-ecarts-risques-et-questions.md)
## 14. Découpage en lots

[009-decoupage-en-lots.md](009-decoupage-en-lots.md)

## 15. Décisions intégrées

Les règles venues des anciens amendements sont écrites dans le texte des parties ; chacune porte un identifiant stable `Rk.n`.

| Ancien amendement | Sujet | Partie qui le porte |
|---|---|---|
| 1 | ce que le premier lot a trouvé en codant : API, jetons, mémoire, coupures, bandes, commandes, essais (R1.1 à R1.54) | [002](002-architecture.md) à [009](009-decoupage-en-lots.md), section « Règles de réalisation » de chacune |
| 2 | retenue de chargement du module et dépôt des formes (R2.1 à R2.9) | [011](011-retenue-de-chargement-et-depot-des-formes.md) |
| 3 | compilation en travail de fond, techniques connues, alternatives rejetées (R3.2 à R3.14) | [010](010-compilation-en-fond.md) |
| 4 | déclarations partagées avec la compilation en vol, forme périmée lâchée (R4.1 à R4.10) | [010](010-compilation-en-fond.md) |

Les règles R5.1 à R5.11 (la sortie branchée sur `present`, [005](005-api-publique.md)) sont une précision du 2026-12-21, validée le même jour par l'agent qui conduit : elles ne viennent d'aucun ancien amendement.

L'agent qui conduit a validé les règles de cette table (DEC-233). L'annulation d'un travail qui n'a pas commencé, avec la non-famine d'un travail commencé, a été choisie en son absence (DEC-090) ; elle est écrite dans R3.4.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-11
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-12-11 vers 2 h (DEC-314) : (1) l'ordre des passes : « Oui, avec des ancres » ; (2) la mémoire de travail : « Commune, puis mesurée » ; (3) les techniques qui dépendent de la carte : « Table mesurée par carte » ; (4) le design avec les autres recommandations du §13.4 (passe sans empreinte réenregistrée, racine d'image G1 dans `010-carte-graphique/001-gpu-sommaire-et-validation.md` avant le renderer, amendements P1 et F1, historiques possédés par le graphe dès `graphe-L1`, `graphe-L1` d'abord) : « Validé » ; le code attend la porte de P1. Lignes écrites à sa demande par l'agent qui conduit, comme pour `009-editeur/009-editeur-sommaire-et-validation.md` (DEC-289).
