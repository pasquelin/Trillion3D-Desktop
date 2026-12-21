# Design — Le document de scène

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 ; validé le 2026-11-19 (DEC-225). Les passes d'écriture avant la validation sont listées en §13 ; les précisions venues ensuite sont écrites dans le texte (§15, « Décisions intégrées »). |
| **Specs d'entrée** | `docs/specs/000-etudes/004-core-modele-objet/etude-reference.md` (4.7 à 4.10, S12 à S16, §7, CL-21 à CL-35, `OBJ-F25` à `OBJ-F37`, EX-21 à EX-31, Q-15 à Q-22) ; `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md` (EX-8, EX-10, EX-11, Q-3, Q-5, Q-10, Q-12) ; à connaître : `assets-registre-et-cook.md`, `assets-chargement-et-streaming.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; étude `docs/specs/000-etudes/007-pilotage-et-automatisation/etudes/trillion3d-actions-et-mcp.md` (§3.4, §4, §5) |
| **Crates concernées** | `t3dd_scene` |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (sa base : §3.15 ; `d26ac42`), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (`2b6b613`), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`d740c20`) et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`1773564`) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité, avec les treize points tranchés au tour d'accord final ; ce que ce design attend de chacun et lui fournit est en §13 |

Sources de ce design, lues le 2026-11-17 : les specs et l'étude ci-dessus ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md`
en entier ; les décisions DEC-060, DEC-063, DEC-066, DEC-083, DEC-086, DEC-091 à DEC-105 ; les six
designs de P1 ; la documentation des bibliothèques candidates à la version citée ; des pages
publiques citées là où elles servent (§8). Un essai compilé hors du dépôt (toolchain 1.99.1,
édition 2024, `toml` 1.2.1 et `toml_parser` 1.1.5) a vérifié trois points dont dépend la forme du
fichier : la forme de §3.4 est du TOML 1.1 valide, lu en entier par `toml` ; chaque bloc qui
commence par `[[object]]` se lit **seul**, sans le reste du fichier ; l'analyseur à événements
de `toml_parser` rend clés, valeurs et commentaires avec leur empan, sans construire d'arbre.
La seconde passe a ajouté deux lectures : le source de la bibliothèque standard au commit de la
toolchain du dépôt (1.99.1, `58cf8f9c35b3`), pour la durabilité d'un enregistrement (§3.13), et
la résolution des dépendances de `toml_edit` 0.25.19, construit sur le même `toml_parser` 1.1.5
(§3.4). Les vitesses de lecture et d'écriture du format sont mesurées hors du moteur par le banc
préparatoire `prep-scene-formats` (§12) ; les autres chiffres de vitesse sont des propositions,
marquées. Rien ici
ne vient du source de l'app de référence : les constats sur l'app de référence sont ceux de la spec, et aucun choix ne
repose sur ce qu'elle marque `[à vérifier]` (la détection d'identifiants en double, ce que son
éditeur montre d'une surcharge sans cible, l'usage du suivi par état de modification) : ce
design fait mieux dans tous les cas, quelle que soit la réponse.


## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md) | 94 | 2. Exigences reprises des specs … Ce que les autres designs attendent de celui-ci |
| [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md) | 502 | 3. Architecture … 3.7 Les valeurs sont gravées, pas héritées |
| [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md) | 317 | 3.8 Les identités … 3.10 Plusieurs documents |
| [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md) | 463 | 3.11 La projection … 3.13 L'enregistrement |
| [006-editions-annulation-et-reglages-de-scene.md](006-editions-annulation-et-reglages-de-scene.md) | 368 | 3.14 Les éditions et l'annulation … 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit |
| [007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md) | 463 | 3.18 Le multijoueur par défaut : mêmes identités partout, un serveur sans fenêtre (DEC-136) … 3.22 Troisième passe : cellules générées, écrans, pistes de son, effets, sauvegardes et rechargement (DEC-185 à DEC-206) |
| [008-api-publique.md](008-api-publique.md) | 221 | 4. API publique |
| [009-surface-de-commande.md](009-surface-de-commande.md) | 188 | 9. Surface de commande |
| [010-reglages-et-editeur.md](010-reglages-et-editeur.md) | 106 | Réglages … Dans l'éditeur |
| [011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md) | 294 | 12. Plan de tests et de mesures … Questions ouvertes des fiches de bancs : réponses (seconde passe) |
| [012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md) | 193 | 13. Écarts, risques, questions ouvertes … Troisième passe (2026-11-17) : la relecture de conformité de 35b7bf8 |
| [013-risques-reponses-et-attendus.md](013-risques-reponses-et-attendus.md) | 398 | Seconde passe (2026-11-17) : ce qui a changé, et où … Ce qui n'a pas pu être vérifié |
| [014-decoupage-en-lots.md](014-decoupage-en-lots.md) | 126 | 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design pose **le document de scène** : ce que l'éditeur ouvre et enregistre, ce que le jeu
charge, ce que les commandes et l'annulation modifient.

- **le modèle** : le document est la vérité, le monde de l'ECS en est la projection ; ce qui vit
  où selon qu'on édite, qu'on joue en développement ou qu'on joue un jeu livré ;
- **le format en source** : une forme canonique écrite en TOML 1.0 (lu aussi en 1.1), un objet par
  bloc, lisible, comparable ligne à ligne, fusionnable par git, lu en flux et en parallèle ;
- depuis DEC-143, **la fusion à trois voies** par objet, composant et champ, et le **pilote de
  fusion** que git appelle, avec un **diff sémantique** (déplacé, renommé, chemins lisibles) (§3.19) ;
- ce que le format **réserve** pour les usages à venir sans migration (pistes et courbes à temps
  entier, charge différée, clé de source, métadonnées libres, sous-couches, unités et axes, §3.20) ;
- **les versions et la migration** : une version de format, une version par type de composant,
  des pas de migration déclarés et testés ;
- **ce que le code ne connaît pas** : gardé tel quel, réécrit à l'identique, signalé avec le
  nom de son module ;
- **les valeurs gravées** : le fichier dit ce que l'auteur a, pas un écart à un défaut qui peut
  changer ;
- **les identités** : 128 bits par objet, sans horloge, sans coordination entre auteurs ;
- **les compositions** : un seul mécanisme (instance, variante, surcharge champ par champ,
  imbrication) au lieu de quatre ;
- **plusieurs documents**, la **projection** dans un ou plusieurs mondes, le **chargement**
  sans blocage, l'**enregistrement** sûr, l'**annulation** par document, **plusieurs clients**
  à la fois, les **réglages de scène** ;
- les commandes `scene.*` et la forme de l'historique (`history.*`).

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Le format cuit, lisible sans désérialisation, et le cook | P4, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` ; ce design lui donne une forme résolue et ses garanties (§3.17) |
| Les entrées-sorties asynchrones du système (Metal IO, io_uring) | P4, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` ; en P1 la lecture d'un fichier est une tâche de service déclarée bloquante (§3.12) |
| Le découpage d'un grand monde en cellules et leur streaming | P6, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` ; ce design lui prépare la lecture sélective et les tranches (§3.10) |
| Les panneaux de l'éditeur (arbre de scène, inspecteur) | P3b, `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` ; ils n'appellent que les commandes de §9 |
| L'écran qui montre les conflits d'une fusion et aide à les régler, la collaboration en direct entre machines | P8, `editeur-complet.md` (DEC-088, DEC-143) ; **la fusion à trois voies elle-même, sa commande et le pilote de fusion de git sont ici**, depuis DEC-143 (§3.19) |
| Le mode Play dans un processus enfant | P8, `mode-play.md` ; il reçoit le document ou sa forme résolue |
| La conversion vers le document de niveau de Trillion3D | P8b, `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (DEC-060) ; ce design ne l'empêche pas (§8, « Export web ») |
| Le profil de livraison d'un jeu (ce qu'il lie) | P7, `application-native.md` (§3.2) |
| La vie des assets et leurs références | P4, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` ; le document les stocke comme des valeurs |
| Le rechargement à chaud des types | P7, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` ; les alias et la migration en sont la base |

**En quoi ce système fait mieux que l'app de référence.** Le document ne touche ni à l'image ni au temps de
frame en régime établi : un module `scene` allumé et sans commande ne fait **aucun** travail par
frame (§3.11, §6) ; C-10 n'en reçoit qu'une garantie (aucun coût), C-11 est sans objet. Ses gains
se montrent sur le temps et la mémoire de l'édition et du chargement, et sur ce qui n'est jamais
perdu.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Rien n'est perdu en silence** : un composant d'un module absent, un type retiré, un champ inconnu, un bloc trop récent, une surcharge dont la cible a disparu, une référence pendante sont gardés tels quels, réécrits à l'identique et signalés avec leur module, leur fichier et leur ligne | `OBJ-F28`, CL-22, CL-25, CL-28 : la conservation des inconnues est éteinte par défaut, les surcharges orphelines sont élaguées sans trace | test `unknown_blocks_round_trip_bytes` : ouvrir puis enregistrer sans le module donne un fichier identique octet pour octet ; test `orphan_overrides_survive_base_change` |
| **Une identité qui ne dépend ni du nom, ni du fichier, ni de l'emplacement**, pour chaque objet de document : les liens survivent au renommage, au déplacement et à la fusion, sans redirection à entretenir ; le fichier d'un objet ne change pas quand on le renomme | `OBJ-F29`, `OBJ-F30`, `OBJ-F31`, `AST-F6` : liens par chemin de noms, fichier dérivé du nom, identité stable réservée à quelques familles d'objets | tests `rename_keeps_links`, `move_keeps_file` ; banc préparatoire `prep-scene-formats` Q-SC5 (fusions sans conflit artificiel) |
| **Une annulation qui coûte ce que coûte la modification** : un champ changé enregistre l'ancienne et la nouvelle valeur du champ, pas une copie de l'objet ; qu'un agent annule **son** pas sans celui d'une personne (l'annulation sélective) est bloqué en P1 jusqu'à la lecture des brevets (T-NON-55), levé en P8 | `OBJ-F36` : copie sérialisée complète de l'objet par transaction ; une seule pile | `bench/scene-document` (banc annoncé), B5 : ≤ 64 octets plus deux fois la taille du champ par pas ; test `selective_undo_blocked_until_patent_reading` (`commandes-L1`) |
| **Moins de mémoire par objet en édition** : un objet placé avec une référence de maillage, document et projection compris, pèse au moins cinq fois moins que la somme des membres d'un objet de jeu et de son composant de maillage dans l'éditeur de l'app de référence (3 168 octets, relevé de la spec) | spec §7 (tailles relevées en éditeur) ; `OBJ-F14` | `bench/scene-document`, B4 : ≤ 600 octets par objet `[à mesurer : bench/scene-document, B4]` |
| **Un chargement qui ne bloque jamais une frame** : lecture et décodage en tâches de service, application par tranches bornées **en durée** (pas en nombre d'objets), aucune collecte globale au retrait | `OBJ-F37`, CL-33, CL-34, `STR-F2` à `STR-F4` : mise en place par paquets de 10 composants avec échéance vérifiée entre paquets, collecte complète à chaque niveau retiré, chargement bloquant courant | `bench/scene-document`, B2 : part de la frame prise par l'application ≤ budget + coût d'un groupe, au p99 ; test `unload_touches_only_its_entities` |
| **Une scène s'ouvre plus vite que dans l'app de référence**, en édition comme en jeu, à contenu égal ; plancher : strictement plus vite ; cible : deux fois plus vite | spec 4.10 et §10 : mise en place sur le thread de jeu, par nombre d'objets ; chaque objet créé un à un, avec ses composants et ses index | banc annoncé `bench/cmp-scene-files`, sur les scènes de comparaison de P3 (DEC-050) : temps de l'ordre d'ouverture à la scène complète et interactive, des deux côtés (§12, B9) |
| **Ajouter un champ à un composant ne coûte qu'un geste** à l'auteur d'un jeu, et ses scènes restent exactes : le défaut est pris pour les documents anciens, signalé, puis écrit au prochain enregistrement | `OBJ-F25`, `OBJ-F26` : défaut qui suit en silence, migration écrite à la main | test `additive_field_filled_then_graved` (§3.5) |
| **Des migrations déclarées, rejouables et testées une à une**, dont l'état se lit sans lire le code ; un document plus récent que le moteur s'ouvre en lecture partielle au lieu d'être refusé en entier | `OBJ-F26`, `OBJ-F27` : conversions écrites à la main dans la lecture de chaque classe, refus du document entier | test `every_migration_step_has_a_fixture` ; commande `scene.migration.list` |

## 2. Exigences reprises des specs
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### `core-modele-objet.md`
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### `pilotage-et-automatisation.md`
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### Les specs d'assets et du monde (ce que ce design prépare)
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### L'étude de Trillion3D (propositions pesées)
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
### Ce que les autres designs attendent de celui-ci
[002-exigences-reprises-des-specs.md](002-exigences-reprises-des-specs.md)
## 3. Architecture
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.1 La crate et sa place
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.2 Module au choix ou socle (DEC-101)
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.3 Le document est la vérité : ce qui vit où
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.4 Le format source
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.5 Versions et migration
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.6 Ce que le code ne connaît pas
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.7 Les valeurs sont gravées, pas héritées
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.8 Les identités
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.9 Les compositions
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.10 Plusieurs documents
[003-architecture-format-et-migration.md](003-architecture-format-et-migration.md)
### 3.11 La projection
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.12 Le chargement
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.13 L'enregistrement
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.14 Les éditions et l'annulation
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.15 Un document, un écrivain ; plusieurs clients, plusieurs pistes
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.16 Les réglages de scène
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit
[005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md)
### 3.18 Le multijoueur par défaut : mêmes identités partout, un serveur sans fenêtre (DEC-136)
[007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md)
### 3.19 La fusion à trois voies, le diff sémantique et le pilote de git (DEC-143, T-DOC-5)
[007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md)
### 3.20 Ce que le format réserve pour les usages à venir (DEC-181)
[007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md)
### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)
[007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md)
### 3.22 Troisième passe : cellules générées, écrans, pistes de son, effets, sauvegardes et rechargement (DEC-185 à DEC-206)
[007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md)
## 4. API publique
[008-api-publique.md](008-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| commande `scene.*` de lecture sur un document | nœud de lecture partagé de la frontière de sa **piste d'édition** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, nœud 2) | début du pas de cette piste | lecture du monde de cette piste, donc de sa ressource privée |
| commande `scene.*` d'édition : plan, application au document, pas, projection dans ce monde | nœud exclusif de frontière de la piste d'édition (nœud 1), l'une après l'autre | début du pas | `&mut World` de cette piste, par `WorldAccess` (R1) |
| essai à blanc | idem, nœud de lecture | — | lecture seule ; le plan est pur |
| suite d'une édition longue (§3.14) | nœud 1 des frontières suivantes de la piste d'édition, comme suite interne | sous le budget des commandes, l'échéance vérifiée entre deux objets | `&mut World` ; les autres commandes sur le document attendent |
| relecture d'un document (`scene.reload`, `scene.changes.clear`) | travail de fond (lecture, décodage, différence ; pour `scene.changes.clear`, la copie du document abandonné aussi), puis nœud S4 de la piste d'édition (remplacement, `scene.reload`) ou frontière de la piste d'édition en tranches sous le budget (un pas, `scene.changes.clear`, A20) | après la commande | comme un chargement ; comme une édition longue |
| enregistrement : toutes les tranches sales par un seul `replace_files` (temporaires, synchronisation, fiche de reprise, copies gardées, renommages : `commandes.md` §3.4.1) | tâche déclarée bloquante, famille de service | après l'instantané | un enregistrement à la fois par document |
| paquets de projection vers un autre monde | produits par la frontière de la piste d'édition, appliqués par la frontière de la piste cible | premier pas que la cible n'a pas commencé | file datée de la piste cible, un consommateur (§3.15) |
| commandes globales (`scene.open`, `scene.list`, `scene.document.*`…) ; création et retrait d'une piste pour un document | lot de service de la piste principale, nœud S2 (commandes globales) | après le lot où elles sont acceptées | le catalogue, prêté au seul S2 : un écrivain |
| lecture et écriture d'un fichier | tâche déclarée bloquante, famille de service seulement | après `scene.open`, pendant `scene.save` | tampons possédés ; fin rendue par la fin du travail |
| découpage, décodage, migration, validation, résolution, préparation des lots, sérialisation | **travaux de fond en pas** (`ordonnanceur.md` §3.13) : famille de service, et workers de frame quand aucune étape ne tourne | pendant un chargement ou un enregistrement | chaque travail possède ses entrées et ses sorties (`'static`) ; `should_yield()` entre deux blocs ; aucun verrou |
| réservation des handles d'un chargement, installation d'un document, application d'une projection volumineuse ou d'un paquet en retard, retrait d'une scène, suite d'un instantané | nœud S4 « projection de scène » du **lot de service** de la piste (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8), demandé seulement si la boîte de la piste n'est pas vide (une lecture atomique) | entre deux lots de pas, sous `ecs.apply.batch_budget_fraction` du pas nominal, borné par ce qui reste de `frame.service.budget_fraction` | `&mut World`, entrée possédée du lot ; tout l'état par piste est dans ce monde |
| instantané pour l'enregistrement | frontière de la piste d'édition, sous `scene.save.snapshot_budget_fraction`, puis nœud S4 des lots de service | après `scene.save` | copie avant écriture des pages non copiées |
| index des documents | travail de fond | au démarrage du module, puis sur commande | résultat remis au catalogue par une suite interne, au nœud S2 de la piste principale |
| module allumé sans commande | **rien** | — | — |

**Place dans le pipelining (D3).** Le module n'a **aucun système** dans le graphe de simulation :
il n'ajoute rien à l'étage N+1, rien à la préparation du rendu N, rien au GPU N-1. Son travail au
fil des frames se réduit aux commandes de la frontière et aux nœuds de lots de service, bornés en
durée ; le conducteur ne fait rien pour lui, sinon constater qu'un lot de service est demandé
(point 2 du tour d'accord).

## 6. Mémoire

**Le document (mode édition).**

| Partie | Disposition | Taille |
|--------|-------------|--------|
| enregistrements d'objets | un tableau dense d'`ObjectRecord` indexé par `ObjectSlot` (handle générationnel du document) : identité (16), parent (4), nom (`NameId`, 4), clé d'ordre (8 en ligne, plus longue dans une arène), révision (8), tranche et drapeaux (4), nombre de descendants (4, pour estimer une édition sans parcours, §3.14), liste des composants (4 couples type-ligne en ligne, au-delà dans une arène) | ≈ 84 octets `[à mesurer : bench/scene-document, B4]` |
| index identité → objet | `FastMap<StableId, ObjectSlot>` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | ≈ 32 octets par objet `[à mesurer : bench/scene-document, B4]` |
| valeurs des composants | **une colonne typée par type de composant** (`DetachedColumn` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.8 : `Vec<T>` derrière une colonne effacée, qui copie ses lignes vers celles d'un `CreationBatch`), avec l'objet propriétaire de chaque ligne | la taille du type, plus 4 octets |
| blocs gardés (inconnus, trop récents, invalides), commentaires | le texte d'origine dans une arène par document, des plages par objet | rare ; proportionnel à ce qui est gardé |
| surcharges | par instance, triées par cible ; valeurs encodées dans une arène | proportionnel aux surcharges |
| historique | arène d'octets par document, bornée par `history.max_bytes` | borné |
| carte de projection | un `EntityHandle` par objet et par cible | 8 octets par objet et par cible |

Aucun `Rc` ni `Arc` : les objets se désignent par `ObjectSlot` et `StableId`, les entités par
`EntityHandle` ; le document appartient au monde de sa piste d'édition (ressource privée, §3.15), et
n'est tenu que par qui tient ce monde : la frontière ou le nœud S4 de son lot de service. Les travaux de fond reçoivent des **copies possédées** (instantanés, tampons
de décodage), jamais une référence au document.

**Le chargement** : le texte d'une tranche est rendu dès qu'elle est décodée ; les tampons de
décodage d'une tâche sont repris d'un chargement à l'autre (capacité gardée) ; les lots de
création sont la seule copie des valeurs en mode jeu. Pointe : de l'ordre de deux fois les valeurs
de la scène le temps de l'application `[à mesurer : bench/scene-document, B2]`. La part du lecteur
est mesurée (Q-SC3, §12) : lire bloc par bloc ajoute 0,036 fois la taille du fichier (21,5 Mo pour
602,6 Mo) à ce que coûte le texte lui-même.

**Sur une petite machine** (DEC-105 ; faits `memory.allowed_bytes` et `memory.pressure` de
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `0ccf7b2`). Ce que deviennent les bornes de ce design quand le processus a peu de
mémoire :

| Borne | Règle | 512 Mio permis | 4 Gio permis |
|-------|-------|---------------:|-------------:|
| pointe d'un chargement (environ deux fois les valeurs, plus le texte d'une tranche par travail) | estimée avant de décoder, depuis la taille des fichiers (A27.3) : `scene.load.read_peak_ratio` fois le texte (le facteur relevé par Q-SC3, lecture : 1,04 fois le fichier, texte compris), plus deux copies des valeurs (les lots, puis le monde), chacune au plus la taille du texte ; B2 la vérifie ; le chargement n'est lancé que si elle tient dans `scene.load.memory_margin_fraction` de ce qui reste permis, sinon `scene.memory_insufficient` (estimation, place restante), avant toute allocation | une scène de l'ordre de 10⁵ objets `[à mesurer : B2]` | de l'ordre de 10⁶ |
| boîte sortante par cible | `scene.projection.outbox_max_bytes`, dérivée de `memory.allowed_bytes` | 8 Mio | 64 Mio |
| catalogue des documents | 64 Kio réservés, puis doublement | idem | idem |
| historique | `history.max_bytes` par document, `machine = none` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) : et, pour tous les historiques du processus, `history.max_total_bytes`, un huitième de `memory.allowed_bytes`, tenu par le nœud S5 de chaque piste (`commandes.md` §3.8.2, §9.4) | 64 Mio | 512 Mio |
| sous pression (`memory.pressure` haute) | un chargement nouveau attend que la pression retombe (`scene.status` le dit) ; `trim` rend les tampons de décodage gardés et les réserves de paquets | — | — |

**Budget d'allocation.**

| Chemin | Allocations |
|--------|-------------|
| frame sans commande `scene.*`, documents ouverts ou non | **0** (aucun système, aucune lecture) ; test `idle_scene_allocates_nothing` sous l'allocateur de comptage de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| un geste en cours (un glisser : chaque image écrit le même champ, `absorb` remplace en place) | **0**, y compris avec une seconde cible : le paquet est écrit dans un tampon pris d'une réserve par cible, rendu vide par la piste cible par une file de retour (un producteur, un consommateur), capacité gardée ; il voyage comme suite interne, valeur possédée de taille fixe déplacée dans l'entrée de la file, sans copie ni allocation (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1) ; test `gesture_edit_allocates_nothing` (une et deux cibles) |
| un pas nouveau (une commande d'édition hors geste) | **une** allocation : la boîte du pas (`Box<dyn UndoEntry>`, forme de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2, qui écrit qu'une commande `edit` n'est pas sans allocation) ; ses données vont dans l'arène de pas du document, réservée par blocs de `scene.edit.step_arena_block_bytes` ; les tables du document gardent leur capacité ; test `field_edit_allocates_one_step_box` (une et deux cibles) |
| une création d'objets | les tables du document grandissent par doublement, compté et visible (`scene.status`) |
| tranche d'application dans un lot de service | celles de l'ECS (`CreationBatch` : 0 tant qu'un bloc a de la place, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.11) |
| tâches de service | permises (hors frame), réutilisées d'un travail à l'autre |

**Quand rien ne change** : rien. Pas de sondage du disque, pas de comparaison périodique entre
document et monde, pas de minuterie ; l'index des documents ne se relit que sur commande en P1
(la surveillance des fichiers est à P4, `assets-registre-et-cook`, limites).

**Précision A10.1.** le nom d'un objet est rangé dans le texte du document (décalage et longueur), pas comme `NameId` du processus : un nom d'objet n'a pas à vivre plus longtemps que son document, et un nom long ne fait pas échouer l'ouverture

**Précision A11.3.** les tampons du document (liens, textes, blocs gardés, champs inconnus, commentaires, références) sont compactés à chaque enregistrement et dès que leur place morte dépasse leur place vivante (règle d'amortissement, comme la croissance d'un tableau) : la mémoire suit la taille du document, pas le nombre d'éditions

**Précision A11.4.** la liste des composants d'un objet est une plage d'un tableau commun du document (pas quatre couples rangés dans l'enregistrement)

**Précision A11.6.** une édition garde ses tampons de travail dans le document (capacité gardée) : le budget du §6 (une allocation par pas nouveau) vaut pour la résolution d'un chemin, la copie, le retrait d'un sous-arbre et le nom libre

**Précision A12.2.** l'écrivain lit le document sans le changer ; la sauvegarde (L6) appelle `Document::compact()` avant d'écrire ; après une modification, le compactage se fait de lui-même dès que la place morte dépasse la place vivante ; une référence rendue par le document vaut jusqu'au changement suivant (le compactage renumérote)

**Précision A12.7.** précise A12.2 : une copie partage avec sa source les textes de ses blocs gardés, champs inconnus et commentaires ; ces textes partagés ne comptent pas comme place morte quand l'un des deux objets est retiré ou remplacé (un texte partagé meurt avec son dernier porteur ; le compactage le déplace une seule fois et garde le partage ; il lève la marque quand plus aucun texte n'est partagé) : un coller suivi d'une annulation ne déclenche pas de compactage

**Précision A13.5.** remplace A10.6 : les tables `[[merge_conflict]]` après le dernier objet passent par l'arbre de l'objet ; le crochet est `Flush::trailer`, dans `src/format/syntax/read.rs` (exception à la propriété de L1, comme `format/records.rs`) ; L2 corrige aussi le commentaire périmé de `tests/format.rs` sur les infinis

**Précision A13.6.** une valeur qu'une colonne refuse à la lecture est gardée telle quelle (texte d'origine), signalée, et réécrite sans changement : jamais perdue à l'enregistrement suivant

**Précision A13.7.** le compactage se déclenche par tampon (celui dont la place morte dépasse la vivante), pas pour tout le document ; le facteur est la constante nommée `COMPACT_DEAD_FACTOR` (2), au tableau des constantes gardées en dur du §9

**Précision A13.10.** précise A13.7 (DEC-080) : chaque entrée des tampons annexes connaît son objet, une entrée morte est vidée au retrait ; compacter un tampon parcourt ses entrées, jamais tous les objets ; la sauvegarde ne compacte que les tampons qui ont de la place morte ; la table des références a son propre compte de place morte

**Précision A13.11.** (DEC-080) un index inverse des références (identité visée → valeurs qui la tiennent), construit à la lecture et tenu à jour par chaque écriture, donne les références laissées pendantes par un retrait sans parcourir le document

**Précision A13.16.** précise A13.11 (DEC-080) : dans l'index inverse, chaque liste est liée dans les deux sens et chaque maillon connaît sa cible ; les maillons d'une même valeur sont enchaînés, et une table (objet, type) donne le premier : oublier une valeur coûte le nombre de ses références, jamais la longueur de la liste d'une cible ni un parcours par réflexion

**Précision A13.18.** précise A13.7 : une marque par texte partagé — nom (`SHARED_NAME`), clé d'ordre (`SHARED_ORDER`), annexes (`SHARED_TEXTS`) —, posée seulement sur ce qu'une copie partage vraiment, levée dès que l'objet écrit un texte neuf à cette place, et par un compactage qui ne trouve aucun texte partagé ; seul un texte encore marqué ne compte pas comme place morte

**Précision A13.19.** précise A13.16 (DEC-080, mémoire) : un maillon de l'index inverse désigne sa cible par un numéro `u32` de case de tête, pas par l'identité (`u128`) ; la tête de la chaîne d'une valeur vit dans le lien de l'objet quand c'est possible, sinon dans une table : un maillon tient en 24 octets au plus

**Précision A13.23.** précise A13.6 : une valeur refusée par sa colonne est gardée en texte canonique (pas toujours le texte d'origine octet pour octet)

**Précision A14.7.** un ajout ou un retrait d'objet dans une source n'a pas de mise à jour incrémentale de la résolution dans L3 : `affected()` et `chain()` donnent à L4 de quoi ne projeter que ce qui change

**Précision A27.3.** **Réglage neuf `scene.load.read_peak_ratio`** (réel, 1,04, `measure:` Q-SC3, 1 à 4, rapport, projet ; auteur ; prochain chargement ; ligne ajoutée au §9) : le facteur de la lecture que le §6 nomme pour estimer la pointe d'un chargement ; une constante mesurée est refusée en dur (DEC-236). La pointe estimée est `read_peak_ratio` fois le texte, plus deux copies des valeurs (les lots, puis le monde), chacune au plus la taille du texte (`load::estimate_peak`, `admit_loading`) ; le §6 est accordé

**Précision A27.9.** **Les compteurs d'essai du document et de la résolution deviennent atomiques** (`document::StepCount`, sous `cfg(test)`) : un document gardé dans l'état d'un monde doit être `Sync` dans les essais aussi. Exceptions : `document/store.rs`, `document/mod.rs`, `compose/resolution.rs`, `compose/resolve.rs`

**Précision A28.5.** **Aucune allocation pour une édition sur une page déjà copiée** : `before_change` rend sans rien faire (essai `a_change_on_a_copied_page_allocates_nothing`, allocateur de comptage). La copie elle-même alloue la place de la copie : elle ne tourne qu'après `scene.save`, une commande, jamais dans une image sans commande (§6, « Budget d'allocation »)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Le document est un ensemble de tableaux indexés par handles générationnels (`ObjectSlot`) et par identités (`StableId`), sans `Rc`, `Arc` ni pointeur ; aucune collecte : un objet retiré l'est par la commande qui le retire, ses entités par la projection ; décharger une scène ne parcourt pas le monde | relecture du code (aucun `Rc`, `Arc`) ; test `unload_touches_only_its_entities` (compte des entités visitées) |
| D2 | oui | Lecture, décodage, migration, résolution et sérialisation en tâches de service parallèles, découpées en octets ; aucun thread à soi ; aucun verrou partagé | test `load_same_document_1_and_n_workers` (même document, même empreinte du monde) ; `bench/scene-document` B1 à 1, 2, 4, 8 workers |
| D3 | oui | Aucun système de scène dans le graphe de simulation ; seuls des nœuds de lot de service bornés en fraction du pas, entre deux lots de pas ; aucune attente entre étages | `bench/scene-document` B2 (part de la frame) ; C-5 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| D4 | oui | Aucune allocation quand aucune commande ne touche une scène ni pendant un geste ; une seule par pas nouveau (la boîte du pas) ; paquets dans des tampons recyclés ; colonnes typées, pas d'allocation par valeur ni par objet | tests `idle_scene_allocates_nothing`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box` (allocateur de comptage de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| D5 | oui | Lecture et écriture conduites par la réflexion statique de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : **aucune ligne de code par composant** ; migrations déclarées en données | test `new_component_round_trips_without_scene_code` (un type de test dérivé, jamais nommé dans `t3dd_scene`, s'écrit et se relit) |
| D6 | non | sans objet : aucun shader, aucun pipeline | — |
| D7 | non | sans objet : aucun rendu | — |
| D8 | non | sans objet : aucune ressource GPU | — |
| D9 | oui | Migrations, surcharges et variantes sont des données ou des fonctions Rust compilées ; aucun langage interprété ; un lot de commandes n'est pas un langage (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.2) | relecture ; aucun interpréteur dans les dépendances |
| D10 | oui | Itération rapide : une scène s'ouvre sans être réécrite ; un enregistrement ne réécrit que les tranches modifiées ; renommer un type ne demande pas de réécrire les documents (alias) ; une édition se projette en O(changement) | `bench/scene-document` B5, B7 ; test `rename_type_reads_old_documents` |
| D11 | non | relève de P8 (mode Play en processus enfant) ; ce design le prépare : le document est séparé de tout monde qui simule, et une partie tourne sur son propre monde (§3.11) | test `simulation_changes_not_saved` |
| D12 | oui | Positions `f64` écrites sans perte ; identités stables d'où dérive l'identité réseau, les mêmes sur toutes les machines ; tranches par identifiant et lecture sélective pour le monde partitionné | test d'aller-retour à 2⁴² unités de l'origine ; test `derived_ids_same_on_all_machines` (valeurs figées dans le test) ; depuis DEC-136 : `same_identities_any_composition`, `server_skips_client_only_modules_silently`, `document_fingerprint_is_stable` (§3.18) |
| D13 | oui | Chargement en tâches de service, lu en flux sans arbre, application par tranches ; le format cuit sans désérialisation vient en P4 depuis la forme résolue (§3.17) | `bench/scene-document` B1, B2 ; banc préparatoire `prep-scene-formats` Q-SC1 à Q-SC3, mesuré (§12) : lecture en flux bloc par bloc à 1,04 fois la taille du fichier en mémoire |
| D14 | oui | Une crate, sans macro procédurale, sans script de build ; six dépendances directes : `toml_parser`, `toml_writer`, déjà dans la chaîne de `toml_edit` que lie `t3dd_settings`, et, retenues par la mesure (§12), `zmij` et `memchr`, déjà dans `Cargo.lock`, `ryu` (DEC-221, une petite crate sans dépendance) et `unicode-normalization` (forme NFC des chemins, déjà dans `Cargo.lock`) ; `rustix` n'entre pas (règle 6) ; aucune API publique générique | C-1 ; `cargo xtask crate-graph` |
| D15 | oui | Tranches d'application bornées en **durée**, un groupe entier ou rien ; le mode `at_once` ne fait sa frame longue que quand on le demande ; aucune collecte globale au retrait | `bench/scene-document` B2 : p99 de la tranche ≤ budget + un groupe ; test `at_once_stops_only_its_track` (le mode `at_once` n'arrête que sa piste ; A21) |
| D16 | oui | Module sans commande : aucun travail ; une édition ne projette que ce qu'elle change ; un enregistrement sans changement n'écrit rien ; rien n'est sondé | tests `idle_scene_costs_nothing` (compteurs du module à zéro sur 10⁴ frames), `save_unchanged_writes_nothing` ; `bench/scene-document` B8 |

Défauts locaux relevés par les specs (ceux du modèle objet en mémoire, `OBJ-F1` à `OBJ-F24`, sont
à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `OBJ-F25` une propriété non écrite suit le défaut courant | valeurs gravées (§3.7) ; une valeur qui doit suivre une source passe par une composition, où « fixé » est explicite | test `default_change_does_not_change_documents` |
| `OBJ-F26` migration écrite à la main dans chaque classe, sans test de vieux document | pas déclarés hors de la lecture du type, sur la valeur du bloc, avec exemple avant-après obligatoire (§3.5) | test `every_migration_step_has_a_fixture` |
| `OBJ-F27` refus du document entier ou arrêt du processus selon l'endroit | un seul comportement : le bloc fautif est gardé et nommé, le reste s'ouvre ; seul un format plus récent refuse l'ouverture, avec un message (§3.5) | tests `newer_block_opens_rest`, `format_too_new_is_refused_cleanly` |
| `OBJ-F28` la donnée inconnue disparaît en silence | §3.6 : gardée, réécrite à l'identique, signalée | test `unknown_blocks_round_trip_bytes` |
| `OBJ-F29` liens entre documents par chemin, redirections à entretenir | liens par identité de document et d'objet ; le chemin n'est qu'une indication (§3.10) | test `rename_keeps_links` |
| `OBJ-F30` le nom décide du chemin du fichier | la tranche dépend de l'identifiant seul (§3.4) | test `move_keeps_file` |
| `OBJ-F31` identité stable réservée à quelques familles et aux données d'édition | tout objet de document a la sienne ; elle passe dans le monde (`StableIdentity`) et dans la forme cuite (§3.8, §3.17) | test `every_object_has_identity_in_world` |
| `OBJ-F32` quatre mécanismes de composition aux garanties inégales | un seul : instance, surcharge, variante (§3.9) | relecture ; tests de §12 |
| `OBJ-F33` surcharges d'instance limitées (un niveau, élagage, pas de valeur fixée, source figée) | surcharges à toute profondeur, gardées même égales, orphelines listées, source changeable (§3.9) | tests `nested_override_any_depth`, `pinned_value_survives_base_change`, `orphan_overrides_survive_base_change` |
| `OBJ-F34` chaque instance charge sa copie de la source | une source ouverte une fois par session ; seules les entités projetées sont par instance (§3.9) | `bench/scene-document` B3 : mémoire du document pour 1 000 instances d'une source de 100 objets |
| `OBJ-F35` réinstanciation par remplacement d'objets et balayage du graphe | changer une source reprojette les entités dérivées des seuls objets touchés ; aucune référence à chercher : les entités gardent leurs handles quand l'objet reste (§3.11) | test `base_edit_reprojects_only_touched` |
| `OBJ-F36` annulation par copie complète de l'objet ; pertes silencieuses au-delà de la borne | pas = changement minimal et inverse ; borne annoncée (§3.14) | `bench/scene-document` B5 ; test `history_trim_is_announced` |
| `OBJ-F37` mise en place sur le thread de jeu par nombre d'objets, collecte complète au retrait | tâches de service ; tranches bornées en durée ; retrait des seules entités de la scène (§3.12) | `bench/scene-document` B2 ; test `unload_touches_only_its_entities` |
| `STR-F1` désérialisation par recopie champ par champ | en source, lecture en flux directement dans les colonnes ; la lecture sans copie est celle du cuit (P4) | banc préparatoire Q-SC1 ; P4 |
| `STR-F2` création sans point d'interruption | contrôle de l'échéance entre deux groupes ; décodage hors frame | `bench/scene-document` B2 |
| `STR-F3` post-initialisation sur le thread de jeu | aucune étape de scène ne demande le thread principal ; ce qu'un module fait à l'apparition d'un composant est une réaction de l'ECS (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6), ordonnancée comme les autres systèmes | relecture |
| `STR-F4` le chargement bloquant est courant | il n'existe pas : `scene.open` est un travail de fond ; même `at_once` décode hors de la frame | test `open_never_blocks_boundary` |
| `AST-F6` identité liée au chemin, redirections matérialisées | §3.10 | test `rename_keeps_links` |
| `AUT-F7` pas de transaction ni d'essai à blanc par défaut | chaque édition est un pas ; chaque commande d'édition a son plan (§3.14) | test de parité de `commandes.md` (`plan` exigé) |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement | MUST | oui | valeurs du document en colonnes par type ; enregistrements d'objets denses | mesurable |
| `T-CPU-2` SIMD | MUST | **oui, aux deux endroits, retenus par la mesure avant la porte** (règle 7, §12) | l'analyse du texte (option `simd` de `toml_parser`, qui active la recherche vectorisée de `winnow` par `memchr` : 3,70 s au lieu de 3,94 s pour 10⁶ objets dans la forme du moteur, au-delà du bruit de peu), et le découpage en blocs (recherche de `[[object]]` par `memchr::memmem` : 34,6 ms au lieu de 283 ms ; sans elle, le découpage pèserait 29 % de la lecture parallèle à 8 threads). Le reste n'est pas une boucle de calcul : la copie des colonnes vers les lots de création est un `memcpy` par colonne, déjà vectorisé par la bibliothèque standard | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui | arène d'octets par historique et pour les blocs gardés ; tampons de décodage réutilisés ; arène de tâche (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) pour le travail d'une tâche de service | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | oui, par l'ordonnanceur | tout le travail lourd sur la famille de service ; la frame garde ses cœurs | adaptée (classes de qualité de service) |
| `T-CPU-5` files sans verrou | MUST | oui | résultats des tâches par les files de fin ; aucun verrou entre la frame et les tâches | mesurable |
| `T-CPU-6` pas fixe | MUST | sans objet | le module n'a pas de système à pas fixe | — |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande table chaude parcourue à chaque frame | spécifiée seulement |
| `T-CPU-8` changements différés en lot | SHOULD | oui | la projection passe par `CreationBatch` et par les changements de l'ECS dans le lot de service | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | lecture, écriture, décodage, sérialisation hors frame ; tranches bornées | mesurable |
| `T-PIL-1` registre unique | MUST | oui | toutes les commandes de §9 déclarées par le mécanisme de `commandes.md` | mesurable |
| `T-PIL-2` sans fenêtre | MUST | oui | tout le module tourne dans un hôte sans fenêtre, et dans l'outil `t3dd` | mesurable |
| `T-PIL-3` parité des surfaces | MUST | oui | test de parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | mesurable |
| `T-REG-1` registre de réglages | MUST | oui | réglages de §9 déclarés par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-REG-3` couverture des réglages | MUST | oui | test de couverture de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-NET-1` réseau : mêmes identités sur le serveur et le client | SHOULD (P9) | préparé (DEC-136) | §3.18 : identités du document, modules sautés sur un hôte serveur, empreinte de la forme résolue | mesurable (le test d'identités) |
| `T-IO-1` E/S du système (P4) | MUST en P4 | plus tard (P4) | en P1, une tâche de service bloquante ; l'interface de lecture (`DocumentResolver`, tampons possédés) est celle que P4 branchera sur Metal IO | spécifiée en P1 |
| `T-IO-2` formats lisibles sans désérialisation, adressés par contenu (P4) | MUST en P4 | préparée | forme résolue canonique et empreintes par objet (§3.17) | spécifiée en P1 |
| `T-DOC-5` fusion à trois voies champ par champ et pilote de git | MUST | **oui** (seconde passe) | `merge3` sur l'arbre de source, conflits listés dans le document, `t3dd merge-driver`, diff sémantique (§3.19) | `prep-scene-fusion` mesurable ; tests `merge3_*` |
| `T-DOC-6` fichiers d'or ; écrire du TOML 1.0, lire le 1.1 | MUST | **oui** | `tests/golden/<version du format>/` ; écrivain 1.0, lecteur 1.1 (§3.4) ; le test d'un lecteur indépendant dans `cargo test` est remplacé par `golden_files_are_writer_output` (scene-L1, Rust seul : chaque fichier d'or réécrit à l'identique), et la lecture par `tomllib` est l'étape `toml-1-0` de `core-LT7` (DEC-189 ; règle 03 amendée dans ce sens) | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output` (L1) ; étape `toml-1-0` |
| `T-DOC-7` format cuit choisi en P4 sur mesures | SHOULD | **oui** | seules la forme résolue et son empreinte sont garanties (§3.17) | `prep-cuisson-formats` en P4 |
| `T-DOC-8` écriture sans perte par plateforme | SHOULD | **oui** | mécanisme commun de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 ; table de §3.21 | macOS mesuré ; Linux, Windows conçus (`prep-durable-plateforme`) |
| `T-REG-4` schéma des composants dans le projet, directive `#:schema` | SHOULD | **oui** | `scene.schema.generate`, directive en tête de fichier (§3.4, §3.19) | test `scene_schema_validates_golden_files` |
| `T-PIL-5` texte du document « non fiable » | MUST | **oui** | noms, textes des champs, commentaires, clés de source, métadonnées, blocs gardés : marqués `untrusted` dans les résultats de §9 | tests de schéma de `commandes.md` |
| `T-IO-3` identité d'asset indépendante du chemin | MUST | **oui** (sa part) | un lien vers un asset est un `AssetRef` de 128 bits, jamais un chemin (§3.10) ; le fichier d'accompagnement est à P4 | test `asset_path_refused` |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | temps des pistes en ticks entiers à une `Rate`, instants en `RationalTime` (§3.20) ; un code temporel s'écrit avec son format | `prep-pistes` ; fichiers d'or |
| `T-FILM-3` séquenceur à pistes : le format | MUST | **oui** (format) | `[[object.track]]` (cible par identité stable, propriété, courbe), `kind` de courbe ouvert, `time_offset`, `time_scale`, `sublayers` réservés (§3.20) ; le séquenceur est à P6e | `prep-pistes` ; `unknown_curve_kind_kept`, `track_merged_by_target` |
| `T-FILM-10` espace colorimétrique sur chaque couleur | MUST | **oui** (sa part) | une couleur du document s'écrit avec l'espace que sa réflexion déclare (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) ; jamais devinée à la lecture | tests du lecteur (L1) |
| `T-CAO-4` grandes maquettes, projection partielle | MUST | **oui** (sa part) | `load = "deferred"` et `scene.projection.add {objects}` (§3.20) ; instances pour les pièces répétées (§3.6) | `deferred_subtree_not_projected_until_added` (L4) ; `prep-grande-maquette` |
| `T-CAO-5` métadonnées de BIM et clé de la source | SHOULD | **oui** (sa part) | `[object.meta]` (le `meta.properties` de la technique), jamais projeté sauf à la demande ; `source_key` dans l'enregistrement d'objet (§3.20) | `meta_never_projected` (L4), `source_key_found` (L2) ; réimport : P4, P11 |
| `T-CAO-9` unités photométriques | SHOULD | **oui** (sa part) | une valeur s'écrit dans l'unité que la réflexion déclare, dont `PhotometricUnit` ; clés `meters_per_unit`, `source_units`, `up_axis` réservées (§3.20) | `reserved_keys_round_trip_bytes` (L1) |
| `T-MON-5` contenu d'autorité d'une cellule, chargement daté | MUST | **oui** (sa part) | empreinte de cellule, projection pure `project_cell`, entrée par l'origine `Cell` et non par S4 (§3.22.1) ; le service est à P6 | `cell_projection_is_pure` (L4) |
| `T-MON-7` identités des objets générés | MUST | **sa part** | `StableId` = empreinte (graine, clé, règle, index) par la fonction du socle (§3.22.1) | test du générateur (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| `T-MON-15` sauvegarde par écarts de cellule | MUST (P4, P6, P9) | **le format** | document `t3dd.cell_delta.v1` lu, gardé, fusionné ; base périmée gardée, jamais appliquée (§3.22.1) ; la migration et l'écriture par région sont à P4 et P6 | `cell_delta_round_trips`, `cell_delta_base_mismatch_kept` (L1) |
| `T-UI-9` interface en document à identités stables, clés de texte | MUST | **oui** (sa part) | écran `purpose = "ui_screen"`, chemin stable par élément, genre `text_key`, chaîne littérale refusée (§3.22.2) ; navigation et focus à P3b | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2) |
| `T-AUD-4` commandes sonores datées | MUST | **sa part** | piste de son : cible, propriété, courbe `event` en ticks d'une `Rate` (§3.22.3) | `sound_track_event_curve_round_trips` (L1) |
| `T-EFX-2` la sauvegarde ne porte jamais l'état des particules | MUST | **oui** (sa part) | l'effet se sauve par sa graine et son repère facultatif (§3.22.4) | `effect_instance_round_trips_seed` (L1) ; test de P6b |
| `T-JEU-5` le même pas de migration pour le fichier et le rechargement | MUST | **oui** | `SourceTree::from_world_saved`, champs `saved` seule frontière (§3.22.5) | `migration_same_from_file_and_memory` (L6) |
| `T-JEU-17` sauvegarde : photo à la frontière, écriture de fond atomique | MUST | **oui** (sa part) | document `t3dd.save.v1`, photo sous `scene.save_game.photo_budget_fraction`, écriture par `persist` (§3.22.6) ; emplacements et stockage à P7 | `save_photo_is_one_step`, `save_written_atomically` (L6) ; `prep-sauvegarde-fond` (P7) |
| `T-JEU-18` migrations de sauvegarde par version, fichiers d'or | MUST | **oui** | mêmes fonctions de migration, fichiers d'or par version, plus récente refusée, réécrite à la sauvegarde suivante (§3.22.6) | `save_golden_files_open_current`, `save_newer_than_game_refused` (L1) |
| `T-EDI-4` un historique par document, gestes fondus, entrées par tuiles, structures persistantes à nous | MUST | **sa part** | pas de scène par clés et par champ (§3.14) ; données lourdes de pinceau hors du texte, désignées par `AssetRef` (§3.22.7) ; l'historique et les tuiles sont à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.6 ; `rpds` et `imbl` refusés | `heavy_inline_refused_at_save` (L6) ; `tile_diff_entry_all_or_none` (`commandes-L1`) |
| `T-EDI-5` quatre états de champ, cible explicite pour « appliquer » et « rétablir », surcharges orphelines avec leur raison | MUST | **oui** (sa part) | `scene.object.field_state` (`own`, `inherited`, `overridden`, `mixed`), `scene.override.apply {level}` et `scene.override.remove {target \| all}` obligatoires, `scene.overrides_orphaned` (§3.22.7, §9) | `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` (L7) |
| `T-WEB-5` aucun accès direct aux fichiers dans le cœur ; une interface de stockage asynchrone (les deux chemins de DEC-215) | MUST | **oui** (sa part) | lecture et écriture par `StorageBackend` (§3.22.8) ; au chemin 1, la réalisation est le stockage de Trillion3D ; au chemin 2, `WebStorage` | `scene_round_trip_on_memory_storage` (L6) ; `prep-web-storage` (P8b) |

Proposition d'identifiants pour les techniques retenues ci-dessous (à ajouter à
`docs/regles/03-techniques-de-pointe/00-sommaire.md` une fois le design validé, à la demande du mainteneur) : `T-DOC-1`
format source canonique, un objet par bloc, lu en flux et en parallèle ; `T-DOC-2` identités tirées
par session, sans horloge ; `T-DOC-3` ordre des frères par indexation fractionnaire ; `T-DOC-4`
annulation sélective par pas (bloquée depuis la troisième passe jusqu'à la lecture des brevets,
T-NON-55 : seul son point d'accroche est en P1, P8 la lève).

### État de l'art

Lu le 2026-11-17. Le document de scène ne touche ni aux images par seconde ni à l'image : la
colonne « gain » dit ce qu'il apporte à l'édition et au chargement.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Scènes en « couches de correctifs » (BSN de Bevy 0.19, juin 2026 ; syntaxe revue en 0.20, octobre 2026) : une scène est un correctif posé sur des défauts et sur d'autres scènes ; scènes écrites en code ; pas encore de chargeur de fichier `.bsn` livré ; l'ancien format de scène renommé « sérialisation du monde » | https://bevy.org/news/bevy-0-19/ ; https://bevy.org/news/bevy-0-20/ | la composition par couches, des noms à portée locale | en partie : nos surcharges sont des couches explicites, mais **par identité**, pas par nom (BSN désigne une entité par un nom local), et sur un **fichier** lisible dès P1 ; nos valeurs sont gravées, là où un correctif BSN hérite des défauts | tests de §3.9 |
| Identifiants uniques de nœuds dans le format texte de Godot 4.6, en **repli** derrière les noms, pour que scènes héritées et instanciées gardent leurs références quand un nœud est renommé ou déplacé | https://docs.godotengine.org/cs/4.x/tutorials/migrating/upgrading_to_godot_4.6.html (GH-106837) | références qui survivent au renommage | **dépassé** : ici l'identité est la clé première, le nom une donnée ; Godot note de gros diffs à la première réécriture, que notre format n'a pas puisque l'identité est là dès la création | test `rename_keeps_links` |
| Surcharges de variantes par (identifiant de fichier, chemin de propriété), et fusion « intelligente » qui apparie les entrées de surcharge par cible (Unity 6.5) | https://docs.unity3d.com/Manual/yaml-prefab-serialization.html ; https://docs.unity3d.com/2021.2/Documentation/Manual/SmartMerge.html | surcharges fines, fusion par cible | **retenu et dépassé** : une surcharge par bloc, triées, gardées quand la cible disparaît (une source tierce rapporte que Unity les perd quand la cible est renommée ou déplacée dans la source, non vérifié) ; outil de fusion par champ renvoyé à P8 | Q-SC5 ; test `orphan_overrides_survive_base_change` |
| Composition d'OpenUSD : sept arcs ordonnés par force (sous-couches, héritages, ensembles de variantes, relocalisations, références, charges différées, spécialisations), opinions écrites seules | https://docs.nvidia.com/learn-openusd/latest/glossary.html ; https://docs.nvidia.com/learn-openusd/latest/creating-composition-arcs/strength-ordering/what-is-liverps.html | puissance de composition | **en partie** : trois notions (inclusion, instance, variante) et un ordre de force fixe suffisent aux jeux ; identité par chemin de primitive chez USD, par identifiant ici | relecture ; tests de §3.9 |
| Collaboration de Figma : objets identifiés par des identifiants que chaque client fabrique avec son propre identifiant de client ; la dernière valeur reçue l'emporte, propriété par propriété ; ordre des enfants par indices fractionnaires | https://madebyevan.com/figma/how-figmas-multiplayer-technology-works/ ; https://www.figma.com/blog/realtime-editing-of-ordered-sequences/ | aucune collision d'identifiants entre auteurs, ordres fusionnables | **retenu** : graine de session + rang (§3.8), dernière écriture par champ et garde de révision (§3.15), clés d'ordre (§3.8) | Q-SC5 ; tests de §3.8 |
| Indexation fractionnaire à longueur variable (David Greenspan, « Implementing Fractional Indexing », et ses portages) | https://github.com/rocicorp/fractional-indexing/ | insérer sans renuméroter | **retenu** (écrit chez nous, quelques dizaines de lignes, sans dépendance) | test `order_keys_total_and_stable` |
| Structures de données répliquées sans conflit pour l'édition collaborative : Eg-walker (EuroSys 2025), arbre déplaçable de Loro | https://arxiv.org/abs/2409.14252 ; https://loro.dev/blog/movable-tree | collaboration en direct entre machines, fusion sans conflit | **non en P1** : le document est un fichier texte fusionné par git, et les clients d'un même hôte passent par un ordre total ; ces structures ne rendent pas un fichier lisible ligne à ligne. À reconsidérer en P8 pour la collaboration en direct | — |
| Écriture des flottants au plus court par l'algorithme Schubfach et ses suites (`zmij`, portage Rust de l'implémentation de Victor Zverovich, 2025-2026, déjà utilisé par `serde_json`) | https://docs.rs/zmij ; https://lib.rs/crates/zmij | enregistrement plus rapide | **retenu** (règle 4) : deux à trois fois plus rapide que la bibliothèque standard, exact au bit près sur 10⁷ valeurs par type | banc préparatoire Q-SC4, mesuré (§12) |
| TOML 1.1 (décembre 2025) et l'analyseur à événements de `toml_parser` 1.1.5 (octobre 2026), qui garde la forme et n'exige aucun `unsafe` | https://toml.io/en/v1.1.0 ; https://docs.rs/toml_parser/latest/toml_parser/parser/trait.EventReceiver.html | lecture en flux d'un format standard, avec commentaires | **retenu**, mesuré (règle 1) : 163 Mo/s sur un thread dans la forme du moteur, avec son option `simd` | banc préparatoire Q-SC1 à Q-SC3 (§12) ; essai compilé (§1) |
| Requêtes conditionnelles (`If-Match`, étiquette d'entité) pour éviter les mises à jour perdues | RFC 9110, §13.1.1, https://www.rfc-editor.org/rfc/rfc9110 | refuser une écriture faite sur un état périmé | **retenu** (`expect_revision`, `expect_objects`, §3.15) | test `stale_edit_is_refused` |
| Pilotes de fusion de git par attributs de fichier | https://git-scm.com/docs/gitattributes | fusion champ par champ dans git | **oui, en P1** depuis DEC-143 (seconde passe) : `t3dd merge-driver`, installé par `project.vcs.generate` (§3.19) ; l'écran des conflits reste à P8 | `prep-scene-fusion` |
| Mergiraf 0.20.0 (2026-09-26) : pilote de git qui fusionne par arbre syntaxique, TOML compris ; GPL-3.0 | https://mergiraf.org/ ; https://docs.rs/crate/mergiraf/latest (lus par `etude-p1-commandes-reglages-scene.md` §2.8) | régler les modifications indépendantes d'un même élément | **non** comme dépendance (licence, DEC-061) ; **étalon** extérieur du banc | `prep-scene-fusion` |
| Le conflit comme donnée, pas comme fichier cassé (`jj`) | `docs/specs/P8-editeur-complet-export-web-et-ia/366-travail-en-equipe/002-etude-equipe-ce-que-le-mainteneur-a-decide-et-l.md` §2.6, §3.3 | un fichier toujours valide après une fusion | **oui** : table `[[merge_conflict]]` (§3.19) | `merge3_same_field_conflict_listed` |
| Temps rationnel (valeur et cadence) d'OpenTimelineIO ; échantillons, splines et décalages de couche d'USD (aperçu des splines depuis 25.08) | documentation d'OTIO et forum d'AOUSD, lus par `etude-usages-hors-jeu.md` §2.1 | un séquenceur sans migration des documents | **oui, en réserve** : temps en ticks entiers et `Rate`, pistes, types de courbes ouverts (§3.20) | `prep-pistes` |
| TOML 1.1 (décembre 2025) ; `tomllib` de Python lit le 1.0.0 jusqu'à 3.14 et le 1.1.0 à partir de 3.15 | https://toml.io/en/v1.1.0 ; https://docs.python.org/ko/3.15/library/tomllib.html (lu le 2026-11-18) | des fichiers que tout outil ouvre | **oui** : écrire du 1.0, lire le 1.1, lecteur de contrôle épinglé (§3.4, DEC-189) | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output` (L1) ; étape `toml-1-0` (`core-LT7`) |
| Schéma JSON désigné par une directive `#:schema` (Tombi) | https://tombi-toml.github.io/tombi/docs/json-schema (lu par l'étude) | coloration, complétion et erreurs dans tout éditeur de TOML | **oui** (§3.4, §3.19) | `scene_schema_validates_golden_files` |
| L'identité d'un objet placé dans une scène, la même sur le serveur et le client, tirée d'un hachage de son identité dans l'éditeur (Netcode for GameObjects : `GlobalObjectIdHash` ; les rapports d'anomalie montrent des hachages qui diffèrent entre l'éditeur, la scène et un serveur dédié) ; DEC-136 | https://docs.unity3d.com/Packages/com.unity.netcode.gameobjects@2.11/manual/components/core/networkobject.html (lu le 2026-11-18) ; https://issuetracker.unity3d.com/issues/the-globalobjectidhash-on-the-networkobject-component-is-different-from-its-prefab-when-the-prefab-is-put-into-the-hierarchy | un niveau chargé de la même façon partout | **oui, et au-delà** : l'identité est celle du document (`StableIdentity`), jamais tirée de la construction ni de l'hôte ; un module absent d'un hôte serveur est sauté sans changer une seule identité, et l'empreinte de la forme résolue le prouve (§3.18) | `same_identities_any_composition`, `scene.get_fingerprint` |

**C-10 et C-11.** Le module n'ajoute aucun système au graphe de frame et ne travaille pas quand rien
ne change : sa contribution à C-10 est nulle, ce que montre C-5 (`bench/scene-immobile-cpu` de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, scénario avec une scène ouverte). C-11 est sans objet.

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Le niveau est la source unique de vérité ; les éditions sont des fonctions pures ; le résultat d'une action se lit dans le document (étude §3.4, §5) | **retenu** (§3.3, §3.14) | `reproject_gives_same_content` |
| La projection compare toutes ses entrées au document à chaque synchronisation (étude §5) | **dépassé** : projection par ensemble de changements, O(changement) (§3.11) | `bench/scene-document` B6 |
| Exception « l'objet mène » pendant un glisser (étude §5) | **dépassé** : un glisser est un geste de commandes ; le document mène toujours (§3.11) | test `drag_is_one_step_document_leads` |
| Format JSON simple, version de format et migration à la lecture (`LEVEL_VERSION`, étude §5) | **dépassé** : une version de format **et** une par type, pas déclarés et testés ; commentaires gardés (JSON n'en a pas) | `every_migration_step_has_a_fixture` |
| Un historique par document ; pas nommé d'après l'action ; geste comme jeton ; une commande sans effet ne pousse rien (étude §4) | **retenu** (§3.14), avec l'annulation d'un pas précis en plus | tests de §12 |
| Deux appels d'agent sur les mêmes objets fusionnés en un seul pas, par identifiant de contenu (étude §4.6) | **dépassé** : l'identité du pas est celle de l'appel (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) ; le regroupement n'existe que dans un geste ouvert | `two_calls_same_objects_two_steps` |
| Limite de 100 pas par document (étude §4.1) | **dépassé** : borne en pas **et** en octets, réglable, perte annoncée | `history_trim_is_announced` |
| Un appel d'agent attend la fin d'un geste de personne, 3 s au plus (étude §4.4) | **retenu**, par objets touchés et non par appelant ; 3 s comme défaut (valeur du mainteneur, T3D-9) | test `agent_waits_for_gesture_on_same_objects` |
| Identifiants fabriqués avec l'horloge et le hasard (étude EX-17) | **dépassé** : graine de session et rang, rejouables (§3.8) | `replay_gives_same_file` |
| Document « propre » comparé par identité du pas (étude §4.1) | **retenu** (§3.14) | test `undo_to_saved_is_clean` |

### Export web

DEC-215 : deux chemins. **Chemin 1**, le principal : le projet est converti vers Trillion3D, et seule
la logique de jeu est compilée en WebAssembly. **Chemin 2**, plus tard (P8b, `export-web-webgpu.md`) :
notre moteur entier tourne dans le navigateur avec WebGPU, et lit nos documents lui-même.

| Fonction du système | Chemin 1 : conversion vers Trillion3D | Chemin 2 : notre moteur avec WebGPU (P8b) |
|---------------------|----------------------------------------|-------------------------------------------|
| objets, hiérarchie, noms, identités | gardés : `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` part de la forme résolue (§3.17) ; les identifiants deviennent les identifiants textuels du document de niveau de Trillion3D ; la table de correspondance des types de composants est à lui (DEC-060) | gardés tels quels : le document, ou sa forme cuite, est lu par la scène elle-même |
| positions `f64` | réduites à la précision du document de niveau ; avertissement si une position sort de la plage que la cible garde | gardées |
| compositions, variantes, surcharges, inclusions | aplaties par la forme résolue ; la structure d'instance est perdue côté web, signalé avant l'export (T3D-8) | gardées |
| composants sans équivalent web, blocs gardés (modules absents) | listés avant l'export, jamais perdus en silence | gardés (blocs gardés comme en natif, §3.6) |
| réglages de scène | gardés si la table de `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` a l'équivalent, sinon listés | gardés |
| historique, commentaires | perdus : sans objet côté web (le source reste le document natif) | perdus dans un jeu livré, comme en natif |
| stockage (T-WEB-5) | celui de Trillion3D, derrière `StorageBackend` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7), pour ce que le module de jeu lit ou sauve | `WebStorage` (OPFS et IndexedDB) derrière `StorageBackend` (§3.22.8) |
| mêmes identités dans toute composition, modules sautés sur un serveur (DEC-136) | gardées : la page charge la scène comme un jeu ; aucun hôte serveur à l'export | gardées |

**Précision A12.4.** une clé d'ordre comme `b0`, qui n'a pas de tête entière complète, se traite par ses octets

**Précision A29.11.** **Sources** (DEC-313, vérifiées le 2026-12-16) : (1) Figma, *How Figma's multiplayer technology works* (<https://www.figma.com/blog/how-figmas-multiplayer-technology-works/>) : l'annulation écrit l'historique de réfection au moment de l'annulation, et la suppression garde ses données dans le tampon d'annulation de qui l'a faite ; (2) Qt 6, `QUndoCommand::mergeWith` et `id()` (<https://doc.qt.io/qt-6/qundocommand.html>) : la compression des commandes successives d'un même geste ; (3) ProseMirror, `Step.invert(doc)` (<https://prosemirror.net/docs/ref/>) : l'inverse d'un pas fait avec le document tel qu'avant le pas ; (4) Rust, `std::boxed` (<https://doc.rust-lang.org/std/boxed/index.html>) : une boîte d'une valeur de taille nulle n'alloue pas. Ce que le lot fait mieux qu'eux : l'inverse ne garde que l'état d'avant, la valeur d'un champ courant dans la boîte même, et un glisser ne touche plus son pas

## 9. Surface de commande
[009-surface-de-commande.md](009-surface-de-commande.md)
### Réglages
[009-surface-de-commande.md](009-surface-de-commande.md)
### Dans l'éditeur
[009-surface-de-commande.md](009-surface-de-commande.md)
## 10. Stack et dépendances

**Le format des fichiers de scène**, pesé sur les trois critères de DEC-102. Capable : ce dont le
moteur a besoin, chantiers à venir compris (lu dans la documentation des bibliothèques aux versions
citées, et essayé pour TOML).

| Besoin du moteur (et le chantier où il arrive) | TOML 1.1 (`toml_parser` 1.1.5) | JSON Lines (`serde_json` 1.0.154) | RON (`ron` 0.12.3) | KDL 2 (`kdl` 6.7.1) | Grammaire à nous | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------------|-----------------------------------|--------------------|---------------------|------------------|-----------------------------------------------|
| commentaires de l'auteur, gardés à la réécriture (P1) | offert (événement `comment` avec son empan, essayé) | absent | offert à la lecture, perdu à l'écriture | offert (garde la forme) | à écrire | un format sans commentaires ne se complète pas |
| lecture en flux, sans arbre en mémoire, pour 10⁶ objets (P1, P6) | offert (analyseur à événements, essayé) | offert (`StreamDeserializer`) | absent (arbre ou `serde` d'un bloc) | absent (arbre `KdlDocument` avec la forme) | à écrire | écrire un lecteur à soi |
| un bloc lisible seul, pour lire en parallèle (P1) | offert (essayé) | offert (une ligne) | à découper soi-même | à découper soi-même | à écrire | — |
| même famille que les fichiers de réglages (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`), mêmes outils de l'auteur | offert | absent | absent | absent | absent | deux formats à apprendre |
| fusion ligne à ligne sans conflit artificiel (P1, P8) | offert avec la forme canonique (§3.4) ; mesuré (Q-SC5) : 5,0 % des essais en conflit, objets dans l'ordre de la hiérarchie | partiel : une ligne par objet, donc un conflit dès que deux champs d'un même objet changent | dépend de l'écrivain | dépend de l'écrivain | offert | — |
| nombres sans perte, types nommés | offert (entiers signés 64 bits ; flottants avec `inf`, `nan`) ; `u64` au-delà en texte | flottants sans `inf` ni `nan` | offert | offert | à écrire | — |
| erreurs avec ligne et colonne | offert (empans) | offert | offert | offert | à écrire | — |
| norme stable et outils tiers (coloration, validation) | offert (TOML 1.1) | offert | partiel (propre à Rust) | partiel (KDL 2, peu d'outils) | absent | — |
| Rust sûr | `forbid(unsafe_code)` sans son option `unsafe`, **non activée** ; `winnow` en contient (47 occurrences, lu) | `unsafe` éprouvé | — | aucun `unsafe` dans `kdl` (lu par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | sûr | — |
| vitesse de lecture, un thread, 10⁶ objets (Q-SC1, `bench/resultats/P1/prep-scene-formats.json`) | 163 Mo/s dans la forme du moteur (`simd`, bloc par bloc) ; 62,6 Mo/s en arbre par `toml` | 475 Mo/s | 130 Mo/s | 4,0 Mo/s (à 10⁴ et 10⁵ objets ; non lu à 10⁶, mémoire prévue au-delà de 8 Gio) | — | — |
| mémoire de pointe de la lecture, 10⁶ objets, en fois la taille du fichier, texte compris (Q-SC3) | 1,04 bloc par bloc ; 10,0 document entier ; 35,7 en arbre (`toml`) | 1,00 | 1,00 | 2,89 Go à 10⁵ objets (50 fois le fichier) | — | — |
| taille de 10⁶ objets (Q-SC7) | 602,6 Mo | 548,6 Mo | 729,1 Mo | 581,1 Mo | — | — |

**Choix** : TOML 1.1, lu par `toml_parser` (événements) et `ReflectReader` de `t3dd_reflect`
(événements de valeur, sans `serde`), écrit par le parcours de `t3dd_reflect` (`Reflect::visit`) et
notre forme canonique, clés et textes échappés par `toml_writer`.
C'est le **même analyseur de base** que celui des réglages (`toml_edit` 0.25.19 est construit sur
`toml_parser` 1.1.5 et `toml_writer` 1.2.0), avec une couche de syntaxe à chacun (§3.4). Contrat
commun avec `reglages.md` §3.11 : mêmes versions de `toml_parser`, `toml_writer` et `winnow`,
montées ensemble dans un seul lot ; `toml_parser` et `toml_writer` **épinglées** dans
`[workspace.dependencies]` (`=1.1.5`, `=1.2.0`), `winnow` **tenue par `Cargo.lock`** (une seule
version, celle que tire `toml_parser` ; aucune crate du moteur ne la nomme, elle n'a donc pas de
clé : A1). JSON
Lines était la seconde candidate, si la règle 2 (§12) la désignait : elle ne la désigne pas
(2,8 fois plus rapide sur un thread en débit, 3,1 en temps, mais sans commentaire ni écriture à la main : elle ne gagne
pas sur sa seule vitesse, DEC-102 ; et la lecture TOML de 10⁶ objets tient en 0,69 s sur 8 threads dans sa meilleure
lecture, sous le budget de 3 s). `toml_parser` est pris **avec son option `simd`**
(règle 7) ; aucun lecteur à nous (règle 1).
**Réversible** : le format ne vit que dans le module `format` de `t3dd_scene`, derrière
`RecordSink` (lecture) et l'écrivain (écriture) ; le reste du moteur ne voit que le document, les
éditions et la forme résolue. Changer de format, c'est réécrire ce module et convertir les fichiers
par `scene.migrate` (une version de format de plus) ; un test vérifie qu'aucun autre module de la
crate ne nomme `toml_parser`.

**Les formateurs des flottants** : **`ryu` pour les `f32` de scène, `zmij` pour tout le reste**
(DEC-221, 2026-11-19, qui remplace la réponse à la question 11). La mesure
(`prep-scene-formats.json`, `comparisons`) : sur les `f32` de scène, `ryu` écrit un nombre en
25,27 ns contre 27,58 ns pour `zmij`, au-delà du bruit (seuil 0,79 ns) ; `zmij` gagne sur les trois
autres jeux (`f64` de scène 25,21 contre 28,93 ns ; `f32` et `f64` quelconques) ; chacun sert donc
là où il est le plus rapide, comme DEC-130 le demande quand deux options gagnent chacune un point.
L'écrivain de la scène choisit le formateur par le type du champ, une fois, sans test par valeur.
`zmij` est déjà dans la chaîne de `serde_json`, que lie `t3dd_command` : il n'ajoute rien à
l'exécutable ; `ryu` ajoute une petite crate sans dépendance (ses tables `f64`, inutilisées, sont
retirées à l'édition de liens ; son poids se relève au rapport de P1 et par `bench/build-application`).
`t3dd_settings` et le JSON des commandes gardent `zmij`. Écartée : la bibliothèque standard (deux à
trois fois plus lente).

**Le découpage en blocs** : `memchr::memmem`, retenu par la règle 7 (§12) ; `memchr` est déjà dans
`Cargo.lock` et tiré par l'option `simd` de `toml_parser`.

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). Résolution faite le
2026-11-17 hors du dépôt, `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses
ok, sources ok` (refaite à la seconde passe avec `toml_edit`, `toml_writer` et `rustix`, ce dernier pour `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : toujours
`ok`). `t3dd_scene` ne dépend pas de `serde` : son lecteur de valeurs est `ReflectReader`, sans
`serde` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) ; `t3dd_reflect` ne prend son option `serde` que pour les commandes (JSON).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `toml_parser` | 1.1.5+spec-1.1.0 (publiée le 2026-10-09) | sans défaut ; `std`, **`simd`** (règle 7 ; active `winnow/simd`) ; option `unsafe` non activée | MIT OR Apache-2.0 | `winnow` 1.0.5 : MIT ; avec `simd`, `memchr` 2.8.3 : Unlicense OR MIT ; contrôlé par le banc avec ces options (`bans ok, licenses ok, sources ok`) | admise ; déjà dans la chaîne de `toml_edit` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |
| `toml_writer` | 1.2.0+spec-1.1.0 (publiée le 2026-11-04) | défaut | MIT OR Apache-2.0 | aucune dépendance ; `forbid(unsafe_code)` (lu dans son source) | admise ; déjà dans la chaîne de `toml_edit` |
| `zmij` (retenu, règle 4 ; les `f64`, DEC-221) | 1.0.23 (publiée le 2026-07-13) | défaut | MIT | aucune dépendance | admise ; déjà dans la chaîne de `serde_json` |
| `ryu` (retenu, DEC-221 : les `f32` de scène) | 1.0.23 (publiée le 2026-02-08, relue sur crates.io le 2026-11-19 ; la version mesurée par le banc) | sans option (la seule, `small`, n'est pas prise) | Apache-2.0 OR BSL-1.0 | aucune dépendance | admise (les deux branches sont dans la liste blanche de `deny.toml`) ; `cargo deny` au lot le confirme |
| `memchr` (retenu, règle 7 : `memmem` pour le découpage) | 2.8.3 | défaut | Unlicense OR MIT | aucune | admise (MIT) ; déjà dans `Cargo.lock`, et tirée par l'option `simd` de `toml_parser` |
| `unicode-normalization` (la forme NFC des chemins de l'index) | 0.1.26 | sans défaut | (MIT OR Apache-2.0) AND Unicode-3.0 | `tinyvec` 1.13.3 : Zlib OR Apache-2.0 OR MIT | admise (`cargo deny` du lot : `licenses ok`) ; déjà dans `Cargo.lock` |

Écartés par la mesure : la bibliothèque standard pour les flottants (règle 4) ; `toml` en arbre, `ron`, `kdl` et `serde_json` comme
forme de scène (règles 1 et 2, Q-SC3) ; `rustix` dans `t3dd_command` (règle 6 : `persist.sync`
reste `full`).

(A3.2 et DEC-234 : le manifeste ne déclare que ce que le code emploie ; le paragraphe qui suit dit la liste visée, pas l'ordre des lignes.) Dépendances du moteur reprises : `t3dd_base`, `t3dd_alloc`, `t3dd_collections` (dont BLAKE3 pour les
identités dérivées et les empreintes), `t3dd_journal`, `t3dd_reflect`, `t3dd_ecs`, `t3dd_tasks`,
`t3dd_command`, `t3dd_settings`, `t3dd_frame`, `t3dd_module`. Toutes sont déclarées au manifeste
par le lot L0, **sauf `t3dd_module`**, crate neuve de P1 qui n'existe qu'après `core-L6` : sa
seule ligne est ajoutée par L7, qui dépend de `core-L6` (§14). `t3dd_collections` (`core-L4`) et
`t3dd_journal` (`core-L5`), les deux autres crates neuves nommées, sont attendues par L0.

### Frontières non Rust

Aucune. Le module n'appelle aucun code qui ne soit pas du Rust, et ne demande aucune
crate-frontière. Bibliothèques tierces qui contiennent du `unsafe` : `winnow` (sous `toml_parser`),
analyseur éprouvé, utilisé par Cargo lui-même au travers de `toml` ; `zmij` (72 occurrences, des
écritures dans un tampon), utilisé par `serde_json`, dont il est le formateur par défaut ; `blake3`
(par `t3dd_collections`, voir `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Le `unsafe` de `toml_parser` n'existe que sous son option
`unsafe`, que ce design n'active pas ; `toml_writer` n'en a aucun. `t3dd_scene` ne dépend pas de
`rustix` : la synchronisation est faite par le mécanisme commun, et la règle 6 n'y fait pas entrer
`rustix` (`persist.sync` reste `full`, 77 ms pour 16 fichiers de 1 Mio, §12). `F_BARRIERFSYNC`
n'a d'interface sûre nulle part (§3.13) : elle n'est pas retenue, plutôt que d'écrire un `unsafe`.
`memchr`, retenu par la règle 7, contient du `unsafe` (ses recherches vectorisées) : bibliothèque
éprouvée, sous `regex` et une grande part de l'écosystème, et déjà dans `Cargo.lock`.

**Précision A3.2.** §10 et §14 suivent DEC-234 : un manifeste ne déclare que les dépendances que le code emploie ; une dépendance qui ne sert qu'au moteur s'écrit `optional = true` et entre dans l'option `engine` dans le même commit ; la ligne `t3dd_module` de L7 n'est plus une exception

**Précision A13.9.** `t3dd_scene` dépend de `t3dd_command` sous `engine` (dépendance publique), pour `Revision` et `command.id_conflict`

**Précision A26.7.** **La dépendance `t3dd_journal`**, optionnelle, entre par l'option `engine` (`Cargo.toml`, DEC-234) : pour la ligne `scene.internal_fault`

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Le monde d'édition **est** le document (on enregistre le monde) | une seule représentation, pas de projection | le monde ne sait pas garder ce qu'il ne connaît pas, ni la structure d'une instance (un objet du document, N entités), ni ce qui est « fixé » ; une simulation qui tourne écrirait le document (D11) |
| Garder le document dans le jeu en développement et dans le jeu livré | une seule façon d'ouvrir | mémoire payée pour rien : le jeu n'édite pas (§3.3) |
| `t3dd_scene` dans le socle (`core.md` §3.2) | toujours là, aucune question | un projet a monde, boucle et pilotage sans lui ; un jeu livré n'en a pas besoin (§3.2) ; DEC-101 |
| Deux crates, une qui charge, une qui édite | un jeu livré ne lierait que la première | un jeu livré lira des scènes cuites (P4), donc ni l'une ni l'autre ; les commandes `scene.*` vivraient dans deux domaines |
| N'écrire que ce qui diffère du défaut (l'app de référence, Godot, USD) | fichiers plus courts | un changement de défaut change le sens des documents en silence (`OBJ-F25`) |
| JSON, ou JSON Lines | rapide, universel, format de Trillion3D | aucun commentaire ; la virgule de fin d'un tableau JSON fait conflit dès que deux auteurs ajoutent en fin ; JSON Lines met un objet entier sur une ligne (deux champs du même objet = un conflit) ; la vitesse ne l'impose pas (règle 2, mesurée : 2,8 fois plus rapide que TOML sur un thread en débit, 3,1 en temps, seuil 4 ; TOML lit 10⁶ objets en 0,69 s sur 8 threads dans sa meilleure lecture, seuil 3 s) |
| RON (anciennes scènes de Bevy) | proche des types Rust | perd les commentaires à l'écriture, pas d'analyseur en flux, propre à Rust ; mesuré (Q-SC1, Q-SC7) : 130 Mo/s, fichier 21 % plus gros que TOML |
| KDL | belle syntaxe d'arbre, garde la forme | la bibliothèque bâtit un arbre de toute la forme : mesuré (Q-SC1, Q-SC3), 4,0 Mo/s et 2,89 Go pour 10⁵ objets, non lue à 10⁶ (mémoire prévue au-delà de 8 Gio) ; peu d'outils, une famille de format de plus que les réglages |
| Lire la scène en arbre (`toml`), ou lexer tout le document d'un coup par `toml_parser` | l'usage le plus simple des bibliothèques | mesuré (Q-SC3) : 35,7 et 10,0 fois la taille du fichier en mémoire, contre 1,04 bloc par bloc ; `toml` lit aussi deux fois et demie moins vite (62,6 Mo/s) |
| Un lecteur à nous de la forme canonique | plus rapide que `toml_parser` | inutile : `toml_parser` tient le seuil de la règle 1 (163 Mo/s, seuil 150) ; le design ne l'annonce plus |
| Un seul formateur pour tous les flottants (`zmij` seul, ou `ryu` seul) | une dépendance de moins, un seul chemin | chacun perd là où l'autre gagne au-delà du bruit (`ryu` sur les `f32` de scène, `zmij` sur les trois autres jeux) : DEC-221 combine les deux, par type de champ |
| YAML | répandu dans d'autres moteurs | typage implicite (« no » lu comme booléen), bibliothèques Rust déclarées obsolètes (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |
| Une grammaire à nous, hors de TOML | la plus compacte, la plus rapide à lire | perd tous les outils de l'auteur ; le gain de vitesse s'obtient aussi par un lecteur à nous de la forme canonique, qui reste du TOML (règle 1) |
| Un format source binaire | lecture la plus rapide | illisible, incomparable ligne à ligne ; la lecture rapide est celle du cuit (P4) |
| Un fichier par objet | aucun conflit entre objets | un million de fichiers : système de fichiers et git écrasés ; les tranches par identifiant ont les mêmes avantages pour la fusion |
| Objets triés par identifiant (le choix des passes précédentes) | l'ordre le plus simple, qui ne bouge pas quand un objet change de parent | mesuré (Q-SC5, règle 5) : 194 essais en conflit sur 1 000 (19,4 %), et une fusion propre mais fausse ; l'ordre de la hiérarchie en a 50 (5,0 %) et aucune fusion fausse. Retenu : l'ordre de la hiérarchie (§3.4) |
| Objets dans l'ordre de création (ajout en fin) | l'enregistrement le plus simple | mesuré (Q-SC5) : 1 000 essais en conflit sur 1 000 |
| Liste des enfants dans le parent | ordre explicite | deux ajouts d'enfants touchent la même ligne ; mesuré (Q-SC5) : dans l'ordre de la hiérarchie, 51 essais en conflit (contre 50 avec une clé par enfant, à égalité au sens de la règle 5) et 73 blocs en conflit (contre 51) ; la clé d'ordre par enfant est gardée (lecture de l'architecte, §13) |
| Une table des versions des types dans l'en-tête | une ligne par type au lieu d'une par bloc | fausse après une fusion partielle ; ligne que tout le monde touche |
| Migration écrite dans la lecture de chaque type (l'app de référence) | simple à écrire | branches oubliées, rien de testé, rien de lisible (`OBJ-F26`) |
| Refuser tout le document si un bloc est trop récent (l'app de référence) | simple | une équipe aux versions mêlées ne peut plus échanger (`OBJ-F27`) |
| Graine d'identifiants rangée dans le document | identifiants plus courts, compteur continu | deux auteurs partis du même commit tirent les mêmes identifiants |
| Identifiants à base d'heure (UUID version 7) ou de hasard pur | standards | l'horloge est interdite (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) et rend le rejeu impossible ; le hasard pur aussi |
| Identifiant tiré du contenu | pas de source à tenir | change quand le contenu change |
| Identité par chemin de noms (USD, Godot avant 4.6) | lisible | casse au renommage (`OBJ-F29`) |
| Annulation par instantané du document ou de l'objet | simple | O(document) ou O(objet) par pas (`OBJ-F36`) ; le partage de structure de Trillion3D demanderait des `Arc` dans le document |
| Une seule pile d'annulation par session | simple | un agent défait le travail d'une personne ; un document fermé emporte l'historique des autres |
| Annulation linéaire seulement, pour toujours | plus simple | un agent ne peut défaire son pas qu'en défaisant ce qu'une personne a fait après ; **c'est pourtant la seule écrite en P1** (troisième passe, T-NON-55) : la sélective par clés attend la lecture des brevets et sera levée en P8 |
| Structures répliquées sans conflit (Automerge, Loro) comme modèle du document | fusion automatique, collaboration en direct | fichier illisible ligne à ligne ; inutile pour des clients d'un même hôte ; reconsidéré en P8 |
| Projection par comparaison complète du document et du monde (Trillion3D) | simple, robuste | O(document) à chaque édition (D16) |
| Chargement découpé par nombre d'objets (l'app de référence) | simple | un objet lourd dépasse l'échéance (CL-34) ; ici, durée |
| Application au fil du décodage (sans attendre la fin) | premier objet visible plus tôt | une erreur tardive laisserait un monde à moitié chargé ; l'application après décodage permet `on_error = fail` sans rien défaire |
| Le document partagé avec les tâches d'enregistrement par `Arc` (copie à l'écriture) | instantané gratuit | des `Arc` dans le document ; la copie avant écriture par page, bornée par budget, donne le même résultat en Rust simple |
| Le document derrière un verrou, partagé par les frontières de toutes les pistes qui le projettent | une commande s'appliquerait à la frontière de n'importe quelle piste | aucun verrou n'est permis sur le chemin d'un pas ; deux frontières qui tournent en même temps se disputeraient le document ; l'ordre des commandes dépendrait de l'instant (§3.15) |
| Le document tenu par le seul lot de service (comme le registre des réglages) | un écrivain unique, hors de toute piste | chaque édition attendrait le lot de service suivant de la piste principale : un glisser à chaque image ne suit plus la main ; le document a, lui, une piste naturelle (celle où on l'édite), et `commandes.md` §3.15 l'y range déjà |
| Projeter dans tous les mondes cibles dans la même frontière | tous les mondes à jour au même instant | une frontière ne tient que le monde de sa piste (R1) ; écrire dans un autre monde demanderait de le tenir aussi |
| Pour un champ ajouté : un pas de migration écrit par l'outil à partir de la différence de forme | aucun geste à la main pour le pas | l'outil écrirait du Rust dans le code de l'auteur et monterait une version à chaque champ : des centaines de versions et de pas par type en un projet, pour un cas que la lecture sait traiter seule (§3.5) |
| Pour un champ ajouté : un état « en mise au point » du type, où le défaut est pris, refusé à la livraison | rien à faire pendant la mise au point | ne fait que **reporter** les gestes (version, pas, exemple) au moment de livrer, où ils s'accumulent ; la règle retenue garde les mêmes garanties sans ces gestes (§3.5) |
| Un cache local de la forme décodée dès P1 | ouverture en jeu plus rapide avant P4 | c'est le format cuit et le cache du cook de P4 écrits deux fois ; les scènes de P1 restent petites (§3.12) |
| Références entre objets notées dans le lot de création (forme offerte par la première version d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, retirée depuis, `15dd586`), au lieu de handles réservés d'avance | aucun aller et retour entre le lot de service et le travail de fond | une écriture réfléchie par référence, à l'application : au moins une par objet qui a un parent, payée dans les tranches budgétées de la piste ; la réservation ne coûte qu'un délai, une fois par chargement (§3.11) |
| Routage automatique d'une commande vers la piste d'édition de son document, par une table publiée lue au point d'entrée | le client n'a jamais à nommer une piste | le point d'entrée lirait un état propre à un module ; le cas qu'il sert (un document ouvert hors de la piste principale) se règle par un renvoi nommé (`scene.wrong_track`) ; reconsidéré si un outil en a besoin |
| Une « session de scène » prêtée par la façade au nœud S4, comme un module | un seul objet à prêter | deux pistes servies en même temps la voudraient toutes deux : il faudrait un verrou ou un prêt en série ; tout l'état par piste vit dans le monde de la piste, et l'état global (catalogue) n'est prêté qu'au S2 de la piste principale |
| Des réglages de l'historique qui suivent la mémoire de la machine | plus d'annulation sur une grosse machine | la même scène garderait des historiques de longueurs différentes sur deux postes ; un pas plus gros que la borne est gardé seul de toute façon (§9) |
| Un enregistrement ordonné par `F_BARRIERFSYNC` (barrière sans vidange) | l'ancienne ou la nouvelle tranche, pour moins cher que `full` | rien n'est durable quand la commande répond : une coupure juste après « enregistré » perd le travail ; et aucune interface sûre ne l'offre (`rustix` 1.1.6 n'a que `fcntl_fullfsync`) : il faudrait un `unsafe`, que rien ne justifie (DEC-083) ; elle s'ajoutera comme valeur `ordered` si une interface sûre existe (§3.13) |
| Un « document actif » de la session, valeur par défaut de l'argument `document` | un argument de moins à écrire | un état caché, que deux clients se disputeraient ; il faudrait des commandes pour le poser et le lire ; à la place, le seul document ouvert sur la piste, sinon une erreur qui liste les documents (§9) |
| Copie de secours par copie d'octets | marche partout | double les écritures d'un enregistrement ; le lien (`hard_link`) ne copie rien, et la copie ne sert que si le dossier des copies est sur un autre volume (§3.13) |
| `scene.save_as` qui déplace le fichier en gardant l'identité | un seul geste pour « renommer » | l'ancien fichier serait soit gardé (deux fichiers de même identité), soit effacé (une suppression sans corbeille) ; copier est `scene.save_as` ; déplacer, renommer et supprimer vont ensemble à P4 (§3.13) |
| Un plafond fixe du nombre de documents ouverts | une table de taille connue | un niveau qui instancie des centaines de compositions le dépasse ; la place réservée double, et seule une borne de sûreté reste (§3.10) |
| Une édition longue faite d'un bloc dans la frontière, au prix d'une frontière longue sur la piste d'édition | plus simple ; la piste d'édition ne simule pas | la frontière de cette piste sert aussi les autres commandes de tous les clients, et la piste d'édition peut être celle d'un jeu (`into` une piste qui joue) : découpée, aucune frontière ne dépasse son budget (§3.14) |
| Lire les valeurs par un adaptateur `serde` (un `Deserializer` par table de composant) | les outils de `serde` | une couche de traduction de plus, et une dépendance ; `toml_parser` donne déjà des événements avec leurs empans, que `ReflectReader` prend tels quels (§3.4) |

**Précision A21.5.** (contrôle des specs : **des essais cités comme preuves que personne ne porte**) Chaque essai cité au §11 (défauts évités) ou au §12 est maintenant porté par un lot, dont le critère de fin le **nomme** (une ligne de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` à compléter par l'agent qui conduit) : (a) `save_unchanged_writes_nothing` (D16 : un enregistrement d'un document propre n'écrit aucun octet, aucune copie) : **`scene-L6`** ; (b) `idle_scene_costs_nothing` (D16 : compteurs du module à zéro sur 10⁴ frames, documents ouverts ou non) : **`scene-L7`**, le module branché, seul propriétaire de cet essai ; `scene-L4` porte un essai à lui, `idle_projection_costs_nothing` (les compteurs de la projection à zéro sur 10⁴ frames), dans son propre fichier d'essais (`004-identites-compositions-et-documents.md` A21.8 (e) : un essai, un propriétaire) ; à ne pas confondre avec `idle_scene_allocates_nothing` (C-2, aucune allocation), qui reste où il est ; (c) `open_never_blocks_boundary` (`STR-F4` : aucune frontière ne dépasse son budget pendant une ouverture, même `at_once`) : **`scene-L4`** ; (d) `every_object_has_identity_in_world` (`OBJ-F31` : chaque objet projeté porte sa `StableIdentity`) : **`scene-L4`** ; la forme cuite le reprend en **P4**, dans le design des assets ; (e) `at_once_stops_only_its_track` (déjà à la liste du §12) : **`scene-L4`** ; la table des défauts citait « `at_once` », qui est un mode de chargement et pas un essai : la ligne D15 nomme maintenant l'essai (accordé en place) ; (f) `history_trim_is_announced` est à **`scene-L5`** (groupe « annulation et clients ») et `unload_touches_only_its_entities` à **`scene-L4`** (groupe « projection ») : leurs critères de fin ne nommaient que le groupe ; ils nomment désormais l'essai

**Précision A21.6.** (les essais écrits par le lot `scene-preuves`) **Les noms du design et du code sont les mêmes** : `rename_keeps_links` (`tests/compose.rs`), `default_change_does_not_change_documents` (`tests/identity.rs`), `move_keeps_file` (`tests/format.rs`), `newer_block_opens_rest` et `format_too_new_is_refused_cleanly` (`tests/migrate.rs`), ces deux derniers par renommage de `a_block_too_new_is_kept_and_the_rest_is_read` et `a_format_too_new_is_refused_properly`. Aucun nom du design ne change. Lot : `scene-preuves`

## 12. Plan de tests et de mesures
[011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md)
### Tests et bancs de la seconde passe
[011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md)
### Banc préparatoire `bench/prep-scene-formats` : ce qu'il mesure, et la règle qui décide
[011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md)
### Résultats de `prep-scene-formats`, et les décisions qu'ils donnent
[011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md)
### Tests et bancs de la troisième passe
[011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md)
### Questions ouvertes des fiches de bancs : réponses (seconde passe)
[011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### À trancher par la mesure (DEC-223, 2026-11-19)
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Passe de cohérence (2026-11-19) : ce qui a changé, et où
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Demandes nées de `prep-scene-formats` aux autres designs
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Troisième passe (2026-11-17) : la relecture de conformité de `35b7bf8`
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Seconde passe (2026-11-17) : ce qui a changé, et où
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Écarts au brief et aux règles
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Risques
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Réponses aux attendus des autres designs
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Tour de clôture (2026-11-17) : réponses reçues
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### `[à accorder]` qui restent : aucun
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Attendu des designs à venir
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Questions pour le mainteneur
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
### Ce qui n'a pas pu être vérifié
[012-ecarts-et-questions-ouvertes.md](012-ecarts-et-questions-ouvertes.md)
## 14. Découpage en lots
[014-decoupage-en-lots.md](014-decoupage-en-lots.md)
## 15. Décisions intégrées

Les anciens amendements 1 à 29 sont écrits dans le texte du design, à la place de la règle qu'ils précisent. Chaque précision porte son identifiant `A<amendement>.<point>`, repris dans les renvois. Le plus récent l'emporte quand deux précisions se contredisent. Cette table dit où retrouver chaque ancien amendement.

| Ancien amendement | Sujet | Précisions écrites dans |
|---|---|---|
| A1 | `winnow` tenue par `Cargo.lock`, option `simd` gardée (DEC-227) | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md) |
| A2 | `DocumentId`, `Revision`, `StepNumber` viennent de `t3dd_command` | [008-api-publique.md](008-api-publique.md) |
| A3 | `state.rs` et manifeste grandissent avec le code (DEC-234) | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A4 | descripteur `MODULE`, exports de `lib.rs`, build sans `engine` | [008-api-publique.md](008-api-publique.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A5 | lot L1 : erreurs, résumés de lecture, formes d'écriture | [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md), [008-api-publique.md](008-api-publique.md), [009-surface-de-commande.md](009-surface-de-commande.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A6 | relecture de L1, tour 1 : surface publique, tables refusées | [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [008-api-publique.md](008-api-publique.md) |
| A7 | relecture de L1, tour 3 : commentaires et champs mis de côté | [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md) |
| A8 | conformité de L1 : surface publique, essais, noms mis de côté | [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [008-api-publique.md](008-api-publique.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A9 | corrections de L1 : champs inconnus, jugement par bloc | [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md) |
| A10 | lot L2 : nom en texte, codes, index des documents | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [008-api-publique.md](008-api-publique.md), [009-surface-de-commande.md](009-surface-de-commande.md) |
| A11 | relecture de L2, tour 1 : tampons, copies, clés d'ordre | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md) |
| A12 | corrections de L2 : lecture seule, rendus, clés renouvelées | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [008-api-publique.md](008-api-publique.md) |
| A13 | conformité de L2 : chaînage, retraits, index inverse, surface | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [006-editions-annulation-et-reglages-de-scene.md](006-editions-annulation-et-reglages-de-scene.md), [008-api-publique.md](008-api-publique.md) |
| A14 | lot L3 : clés de composition du document, surcharges | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [008-api-publique.md](008-api-publique.md), [009-surface-de-commande.md](009-surface-de-commande.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A15 | relecture de L3, tour 1 : cycles, détachement, résolution chaude | [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md) |
| A16 | relecture de L3, tour 2 et 3 : réserve décodée, détachement | [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [008-api-publique.md](008-api-publique.md) |
| A17 | lot L8 : vingt sortes d'entrées du diff, codes | [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md), [008-api-publique.md](008-api-publique.md), [009-surface-de-commande.md](009-surface-de-commande.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A18 | relecture de L8 : diff, validation, comparaison de projection | [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md), [007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A19 | tout est réglable : réglages de la scène déclarés avant la fusion de `core-LT5` (DEC-236) | [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md), [009-surface-de-commande.md](009-surface-de-commande.md), [010-reglages-et-editeur.md](010-reglages-et-editeur.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A20 | abandonner les changements non enregistrés s'annule | [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md), [006-editions-annulation-et-reglages-de-scene.md](006-editions-annulation-et-reglages-de-scene.md), [009-surface-de-commande.md](009-surface-de-commande.md), [011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A21 | surcharge `parent` rétablie (DEC-264), essais, renommage | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [009-surface-de-commande.md](009-surface-de-commande.md), [011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A22 | `reload` et `close` gardent la version ; arrêt du moteur (DEC-270) | [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md), [006-editions-annulation-et-reglages-de-scene.md](006-editions-annulation-et-reglages-de-scene.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A23 | audit du code : gel du lecteur, références, renumérotation (DEC-243, DEC-090) | [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A24 | option `test-support` de `t3dd_scene` | [008-api-publique.md](008-api-publique.md) |
| A25 | précisions du code de l'audit : gel, refus, essais | [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md) |
| A26 | refus d'une valeur trop profonde, `scene.internal_fault` | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md) |
| A27 | lot L4 : projection, chargement, nœud S4, carte | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md), [008-api-publique.md](008-api-publique.md), [010-reglages-et-editeur.md](010-reglages-et-editeur.md), [011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md) |
| A28 | lot L6, première étape : instantané, enregistrement, rechargement | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [003-architecture-format-et-migration.md](003-architecture-format-et-migration.md), [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [005-projection-chargement-et-enregistrement.md](005-projection-chargement-et-enregistrement.md), [007-multijoueur-fusion-et-usages-a-venir.md](007-multijoueur-fusion-et-usages-a-venir.md), [010-reglages-et-editeur.md](010-reglages-et-editeur.md), [014-decoupage-en-lots.md](014-decoupage-en-lots.md) |
| A29 | lot L5 : éditions, pas d'annulation, gestes, surcharge `parent` | [001-scene-sommaire-et-validation.md](001-scene-sommaire-et-validation.md), [004-identites-compositions-et-documents.md](004-identites-compositions-et-documents.md), [006-editions-annulation-et-reglages-de-scene.md](006-editions-annulation-et-reglages-de-scene.md), [008-api-publique.md](008-api-publique.md), [009-surface-de-commande.md](009-surface-de-commande.md), [011-plan-de-tests-et-de-mesures.md](011-plan-de-tests-et-de-mesures.md) |

Passes d'écriture avant la validation du 2026-11-19 (DEC-225), dans l'ordre. Le mainteneur avait donné son accord le 2026-11-17 sur le commit `5c8df84` (DEC-125) ; le design a changé ensuite. Chaque passe a sa table au §13.

| Date | Commit | Passe |
|---|---|---|
| 2026-11-18 | `d3aea84` | audit des bancs préparatoires (SC-1, SC-2) : deux chiffres corrigés |
| 2026-11-18 | `7f7faa4` | DEC-136 (tout est multijoueur par défaut ; avec DEC-137, DEC-147, DEC-168, DEC-169) : §3.18 |
| 2026-11-18 | `502b202` | seconde passe (DEC-142 à DEC-184) : DEC-143 (fusion à trois voies), DEC-181 (pistes et courbes), DEC-188 (`[[merge_conflict]]`), DEC-154 |
| 2026-11-18 | `920ae5c` | troisième passe (DEC-185 à DEC-218) : §3.22 |
| 2026-11-18 | `d1f8ce1` | DEC-130 : Q-SC2 lue sans seuil de 10 % (grain de découpe au repli, 1 Mio) |
| 2026-11-19 | passe de cohérence | DEC-219, DEC-221 (`ryu` pour les `f32` de scène, `zmij` ailleurs) |
| 2026-11-19 | préparation à la validation | DEC-223 (points à trancher par la mesure), DEC-224 |

Lots qui ont porté des précisions : `lot/scene-L4`, `lot/scene-L5`, `lot/scene-L6`, `lot/ecs-verdicts-par-type`, `lot/doublons-2`, `lot/P1-audit-scene`. Commits de référence des audits : `996af51d2` (code lu pour A23), `940b963e6` (`develop` relu pour A23), `0b914482c` (conformité du lot de A25).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
