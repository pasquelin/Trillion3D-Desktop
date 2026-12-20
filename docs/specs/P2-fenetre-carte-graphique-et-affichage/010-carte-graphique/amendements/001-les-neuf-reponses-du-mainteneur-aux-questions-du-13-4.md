# Les neuf réponses du mainteneur aux questions du §13.4

Spec : [`001-gpu-sommaire-et-validation.md`](../001-gpu-sommaire-et-validation.md) · amendement 1 de cette spec.

**Précision (2026-11-27)** : les lignes 1 à 9 portent les neuf réponses du mainteneur aux
questions du §13.4 (**validées par DEC-241 et DEC-242**) ; les lignes 10 à 31 sont des
précisions écrites sans question (**DEC-233** : les dix demandes du design `presentation.md`,
son §13.6, un retour de l'auteur de `metal-pont-L1`, et les précisions de la relecture de cet
amendement), à consigner dans « Choix du mainteneur » des specs par l'agent qui conduit. Le statut et le
bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | Question 1 (a) : `tracel-ash` 0.39.5 à version exacte, dépendance de la seule crate-frontière Vulkan ; retour à `ash` dès qu'il publie les extensions de tête ; demande à `deny.toml` | §10, §13.1, §13.4, §13.6 |
| 2 | Question 2 (a) : `reopen` est le défaut décidé de `gpu.lost.policy` | §3.21, §9, §13.4 |
| 3 | Question 3 (a) : les trois crates-frontière partent avant la porte de P1, sur deux places de plus (DEC-242), la crate Metal en premier ; tout le reste attend la porte de P1 | §13.4, §14 |
| 4 | Question 4 (a) : famille Apple7 au moins (`APPLE_FAMILY_FLOOR`) ; un Mac à processeur Intel est refusé par son nom | §3.6, §9 (constantes), §11, §13.1, §13.4 |
| 5 | Question 5 (a) : macOS 15, iOS 18 et iPadOS 18 au moins (`APPLE_SYSTEM_FLOOR`) ; le chemin Metal 3 a toujours ses ensembles de résidence, et la déclaration des tas par encodeur n'est pas écrite | §3.6, §3.7, §3.11, §9, §13.4 |
| 6 | Question 6 (a) : `offload` actif par défaut ; la ligne de la table des modules de `core.md` §3.2 est demandée mot pour mot | §3.3, §13.4, §13.6 |
| 7 | Question 7 (a) : les deux seuils de C-5 sont fixés | §12, §13.4 |
| 8 | Question 8 (b) : le contrôle des accès déclarés, gardé en production. Il vit dans la crate-frontière, tourne dans `SubmitTask`, et garde un enregistrement d'accès par ressource (précisé ligne 21) ; il refuse par `gpu.cut_missing`, et l'encodage saute une commande qui nomme une ressource non déclarée (`gpu.access_undeclared`). Coût par image écrit, non mesuré, chiffré par `bench/gpu-soumission`. Réglage `gpu.validate.declared_accesses`, `true` : l'éteindre est une exception que le projet choisit. P58 passe au contrôle ; un accès non déclaré reste la limite connue | §1, §3.9, §3.15, §7 (D8), §8 (T-GPU-9), §9, §10 (classes, P58, P144, comptes), §12, §13.1 (écart partiel à T-GPU-9), §13.2, §13.4, §14 |
| 9 | Question 9 (a) : le cache du pilote est relu, et sa limite est déclarée | §3.14, §10, §13.4 |
| 10 | Demande 1 de `presentation.md`, acceptée : `GpuSurface` est `Send` ; sous Apple, les appels de la couche prennent un marqueur du fil principal ; recréation en deux temps | §3.20, §4, F21, P154 |
| 11 | Demande 2, acceptée : le lien d'affichage de Metal, son puits, l'image du lien non présentée (tenue), la présentation à une heure | §3.20, F21, P155 à P158 |
| 12 | Demande 3, acceptée : sous DXGI, l'objet d'attente borné, la latence k, la déchirure, les statistiques, le statut « occultée », la chaîne de composition (non vérifiée), les luminances et l'identité des sorties | §3.20, F21, P159 à P161 |
| 13 | Demande 4, acceptée : sous Vulkan, l'identifiant et l'attente de présentation, les heures de présentation, le mode FIFO « le plus récent prêt », le changement de mode sans recréer ; la libération sans présentation, écrite et bloquée jusqu'à `vulkan-L4` | §3.20, F21, P162 à P165 |
| 14 | Demande 5, acceptée : `present` à une heure visée, un ticket rattaché au numéro d'image, des heures marquées affichée, remplacée ou estimée | §3.20, §4, F21 |
| 15 | Demande 6, acceptée : F31 étendue (sommeil, mode, rapport des outils des fabricants), le sommeil refusé sur un worker de frame | §3.20, F31, P109 |
| 16 | Demande 7, acceptée : réécrire une région de l'anneau d'envoi avant la soumission ; une boîte aux lettres écrite après la soumission (non vérifiée) | §3.20, F12, P166, P167 |
| 17 | Demande 8, acceptée : `CommandTape` est `Send` | §3.20 |
| 18 | Demande 9, acceptée : `GpuAdapterInfo::displays` en `DisplayKey`, après l'amendement de `core.md` | §3.20 |
| 19 | Demande 10, **rendue au mainteneur** : les poignées natives pour OpenXR touchent l'invariant 1 du §10 ; deux voies écrites, rien d'écrit d'ici là | §3.20 |
| 20 | (retour de l'auteur de `metal-pont-L1` après le squelette de la crate, 2026-11-27 ; précision écrite par l'agent qui conduit, DEC-233) **`block2` 0.6.2 devient une dépendance directe de la crate-frontière Metal** : le bloc de notification des événements partagés (§3.11) se bâtit par ses types, que `objc2-metal` ne réexporte pas ; c'est la version que `objc2-metal` tire déjà (lue dans le cache de la machine : licence MIT, une seule dépendance, `objc2`). **La crate-frontière Metal prend `raw-window-handle`** (déjà à la table) pour recevoir la poignée de fenêtre, empruntée (`WindowHandle<'_>`, dont la construction depuis une valeur brute est `unsafe` dans cette crate), jamais une poignée brute : elle ne dépend d'aucune crate du moteur, le trait `SurfaceWindow` reste dans `t3dd_gpu`. La couche s'attache à la vue native par un message Objective-C direct (`objc2`), sans dépendance de plus (ni `objc2-app-kit` ni `objc2-ui-kit`) ; ses préconditions sont celles de l'audit (P83, P154, P169, P170) ; une poignée d'une autre sorte qu'AppKit ou UIKit est refusée par son nom (ligne 23). Lot : `metal-pont-L1` | §10 (table des dépendances), §3.11, §3.20 |
| 21 | Le contrôle des accès déclarés, précisé pour être codé : un enregistrement par ressource (le dernier écrivain, et les lectrices depuis lui, file par file), la règle de chaque cas, la coupure qui compte (celle de la frontière de la passe qui accède, demandée à `render-graph.md`), la taille (96 octets) et la table réservée (réglage `gpu.validate.access_memory_permille`, refus `gpu.access_records_full`) ; il vient avec `metal-pont-L2` (et les autres L2), jamais avec `metal-pont-L1` ; il n'est pas de la logique du moteur | §3.9, §9, §13.6, §14 |
| 22 | L'alias sans coupure `Alias` n'est pas tenu en production (P168, non tenue), et c'est dit ; la coupure donnée reste vérifiée (P60) | §3.9, §10 |
| 23 | La poignée de fenêtre de la frontière Metal : `WindowHandle<'_>` empruntée, sortes AppKit et UIKit seulement, toute autre refusée par son nom ; l'attache de la couche à la vue a ses lignes (P169, P170) | §3.20, §10, §14 |
| 24 | `MainThreadToken`, type de `t3dd_gpu` présent partout : `t3dd_gpu` ne nomme aucun type d'Apple, et la frontière refait sa propre vérification par `objc2` | §3.20, §4 |
| 25 | La table des objets natifs sans `unsafe` : des cases `ArcSwapOption` d'`arc-swap` 1.9.5 (Metal, Direct3D 12), des `AtomicU64` (Vulkan) ; la recherche et les pistes écartées sont écrites ; la case `UnsafeCell` n'est pas prise, et ne reviendrait que par un banc (DEC-086) | §10 (invariant 5, dépendances, les `unsafe` de structure), §6, §14 |
| 26 | Les marques `Send` et `Sync` posées à la main, une ligne d'audit chacune (P171 à P178), avec la règle d'Apple lue ou dite non vérifiée et ce qui la tient ; la voie « tout sur un fil » est écartée | §10, annexe, §14 |
| 27 | Le rendu en deux temps par l'époque notée après le nul (`K ≥ n`), sans relevé par case : exact contre le §3.12, jusqu'à deux points de service de plus | §3.12 point 6, §10 |
| 28 | Les règles d'emploi d'`arc-swap` sur l'encodage : amorçage de chaque worker hors image (demandé à `ordonnanceur.md`), une lecture tenue le temps d'un appel natif et jamais plus que les places rapides de la bibliothèque (`ARC_SWAP_FAST_SLOTS`, imposée par `arc-swap` 1.9.5), ni `load_full` ni `Arc` gardé ; la lecture `NativeRead` emprunte le jeton d'époque | §10 (invariant 5, constantes), §12, §13.6, §14 |
| 29 | Un objet rangé dans la table n'est changé qu'avant sa publication ou après son retrait (`Arc::get_mut`, `Arc::try_unwrap`), sinon refusé (`gpu.object_shared`) ; les tas, l'ensemble de résidence, les allocateurs, les tables d'arguments et les blocs ne sont pas dans la table et passent de main en main ; le bloc de notification est possédé par le fil de veille (`Send` seul) | §3.11, §10, P171, P172, P176 |
| 30 | La liste des types de `metal-pont-L1` est fermée (fences de Metal 3, états de profondeur et de gabarit, tables d'arguments de Metal 4, P179), et celle de `metal-pont-L2` (tas de compteurs, compilateur, archives) | §10, P171, P179 |
| 31 | P177 lue par `metal-pont-L1` ; « sept invariants » | §10, §14 |

Essais ajoutés (§12) :
- `missing_cut_is_refused_in_production`, `cross_queue_access_without_wait_is_refused`,
  `undeclared_direct_access_is_skipped`, `declared_access_check_allocates_nothing` ;
- `mac_with_intel_processor_is_refused_by_name` ;
- `surface_moves_between_threads`, `apple_layer_calls_need_the_main_thread` (essai de
  compilation), `display_link_drawable_is_held_when_not_presented`,
  `present_target_time_is_kept_or_said_estimated`, `rewrite_before_submit_refused_after_submission`,
  `vendor_sleep_refused_on_frame_workers`.

Réglage ajouté : `gpu.validate.declared_accesses`. Aucune question ouverte au §13.4 ; la demande 10
de `presentation.md` est rendue au mainteneur.
