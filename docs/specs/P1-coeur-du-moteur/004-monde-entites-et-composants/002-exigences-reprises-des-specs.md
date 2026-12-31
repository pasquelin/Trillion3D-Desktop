# 2. Exigences reprises des specs … Ce que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` attend de ce design
Index : [sommaire et validation](001-ecs-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### `001-ecs-sommaire-et-validation.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` identité d'entité stable, comparable, sans coût mémoire notable, qui détecte la réutilisation | §3.3 : `EntityHandle`, handle de 8 octets (`define_handle!` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), génération retirée au lieu de reboucler |
| `EX-2` pas de pause liée à la taille du monde ; libération différée bornée par frame | aucune libération différée : une entité détruite l'est au point d'application de sa frame (§3.8) ; aucune passe globale (§3.6) |
| `EX-3` monde immobile : aucun travail proportionnel à sa taille | §3.6 (systèmes sautés, colonnes et blocs sautés) ; §6.5 |
| `EX-4` milliers de créations par frame sans allocation individuelle, sans verrou global, sans recherche de nom | §3.3 (entités en attente), §3.8 (voies différées), §6 (blocs de réserve) |
| `EX-5` parcours linéaire des données chaudes | §3.4 : colonnes par type, blocs contigus ; boucle chaude compilée en instructions vectorielles, sans contrôle de bornes (essai, §10) |
| `EX-6` transformations hiérarchiques sans propagation récursive immédiate ; cohérence à un point défini | §3.12 : propagation en un point du pas, par arbres sales ou par niveaux, sans suivre de liste chaînée ; placement global affine (cisaillement compris) |
| `EX-7` description des types sans coût sur les chemins chauds ; métadonnées d'éditeur absentes du jeu final | §3.14 : deux niveaux de description ; le niveau « textes » ne se compile que sur demande |
| `EX-8` valeurs par défaut par type, instanciation depuis un modèle, instances qui ne copient que les différences | §3.14 (défaut décrit par la réflexion) ; la politique d'écart d'une instance à son modèle est à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.15) |
| `EX-9` références souples par chemin vers des ressources non chargées, état « non chargée » explicite | jamais par chemin (DEC-145, T-IO-3) : un champ de genre `asset_ref` porte l'**identité d'asset** de 128 bits (`AssetRef(AssetId)`, §3.3), écrite telle quelle dans le document ; la **poignée générationnelle** d'un asset chargé (`AssetHandle`, §3.3) est une donnée `Copy` de rôle `runtime`, posée par P4 ; « non chargée » est l'état d'un `AssetRef` sans poignée ; la vie de l'asset est à `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (P4) |
| `EX-10` hiérarchie de scène : parent, enfants, local, monde, état sale | §3.12 |
| `EX-11` événements entre systèmes, coût borné par diffusion, sans allocation | §3.10 |
| `EX-12` référence invalide détectée à l'accès, jamais suivie | §3.3 : chaque lecture par handle compare la génération ; une référence périmée rend `Stale` |
| `EX-13` une entité détruite n'est plus atteignable par un identifiant gardé | §3.3 : génération + 1 à la destruction, retirée au bout du compteur |
| `EX-14` chemin lisible calculé ou stocké à part, sans coût pour ceux qui n'en ont pas besoin | §3.3 : `Name` et `StableId` sont des composants ; l'index par identifiant stable ne couvre que les entités qui en portent un ; le chemin est calculé par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| `EX-15` libération différée budgétable, indépendante du nombre de workers, sans travail quadratique | sans objet : aucune libération différée ni marquage |
| `EX-16` changement de composition pour un simple état : coût non proportionnel à la taille des données | §3.5 : commutateurs (un bit) et magasin par clé (aucun déplacement) |
| `EX-17` un système orienté données peut ne rien faire quand rien n'a changé | §3.6 |
| `EX-18` aucune dépendance à un modèle objet géré | les systèmes sont des fonctions, les types des valeurs simples, le monde une valeur ; aucune racine, aucun objet géré (§3) |
| `EX-19` ordre d'application défini, visibilité définie, sans allocation par commande | §3.8 |
| `EX-20` deux représentations d'une entité : propriété par donnée, pas de copie dans les deux sens | une seule représentation : le monde. Les données dérivées (placement global, état de rendu, corps de physique) ont un seul écrivain déclaré et se lisent ailleurs (§3.9) ; l'extraction vers le rendu copie dans un seul sens (§5) |
| `EX-21` à `EX-31` (document : versions, conversions, données inconnues, défauts, renommages, compositions, identités, liens entre documents, annulation, mise en place progressive) | `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`. Ce que ce design lui fournit pour y répondre : §3.15, ligne par ligne |

| Question | Réponse |
|----------|---------|
| `Q-1` services nécessaires à une entité pure (projectile) | S1 (`EntityHandle`), S2 (génération), S5 (requête par type), S11 (événements) : c'est tout ce qu'elle paie. S4, S7, S10, S14 (nom, défauts, hiérarchie, identité stable) ne coûtent qu'aux entités qui portent `Name`, `ParentLink`, `StableId` ; S6 (description) est statique, dans le binaire, pas dans l'entité |
| `Q-2` libération d'un asset partagé | pas la même règle qu'une entité : renvoi `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` ; le journal des changements de structure (§3.6) lui dit quand un composant qui tient une poignée d'asset apparaît ou disparaît |
| `Q-3` ressources externes libérées par un autre thread | un composant de rôle « exécution » (§3.5) retiré ou une entité détruite laisse un enregistrement au journal de structure ; le système qui possède la ressource (rendu, physique) la rend après les frames en vol, dans sa propre file (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`). Le monde ne retarde rien |
| `Q-4` granularité de l'identité hiérarchique | par entité (`StableId`) ; le chemin se calcule à la demande (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |
| `Q-5` où s'arrête la réflexion | niveau « exécution » partout, jeu livré compris (sérialisation des sauvegardes, réseau, commandes) ; niveau « textes » (documentation, catégories, libellés) seulement si le build le demande (§3.14) |
| `Q-6` modèles de valeurs par défaut avec des types connus à la compilation | le défaut est une fonction du type, décrite par la réflexion (`TypeDesc::default_value`) ; aucun objet par défaut créé au démarrage |
| `Q-7` contrat d'un événement | différé seulement : visible à partir de l'étape suivante de la même frame, jusqu'à la fin de la frame suivante (§3.10). Aucun rappel synchrone : les réactions sont des systèmes |
| `Q-8` une référence entre la mort et le retrait | il n'y a pas d'entre-deux : une destruction demandée prend effet au point d'application ; avant, l'entité vit et se lit ; après, toute lecture rend `Stale` (§3.3). Une entité créée n'est désignable avant l'application que par une entité en attente, que le type empêche de lire |
| `Q-9` référence à un asset sans possession | dans le document et dans les données `authored` : l'identité d'asset `AssetId` (128 bits, indépendante du chemin, DEC-145) ; dans les données `runtime` : une poignée générationnelle `AssetHandle`, `Copy`, 8 octets, qui ne sort jamais du processus (§3.3) ; la vie de l'asset est à `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` |
| `Q-10` données partagées par un groupe, données par bloc | pas de regroupement des blocs par valeur (il fragmente : CL-19). Une valeur partagée est une ressource (une table), désignée par un handle dans un composant. Les données par bloc ne sont pas retenues : ce qu'elles servent (bornes d'un bloc pour l'élimination) se calcule dans la structure du système qui en a besoin (P3) |
| `Q-11` données éparses ou archétypes plus nombreux | les deux mécanismes, au choix du composant : stockage dense par archétype (défaut) ou magasin par clé, hors archétype, pour ce qui s'ajoute et se retire souvent ou n'existe que sur quelques entités (§3.5) |
| `Q-12` taille de bloc | une règle, pas un nombre (DEC-105) : `ecs.chunk.target_bytes` = `auto`, une fraction du cache de données de premier niveau des cœurs de frame, lu sur la machine (§3.5) ; 64 Kio sur la machine de mesure, 16 Kio sur une machine à cache de 32 Kio ; la fraction ½ reste, par repli : le banc préparatoire n'a lu aucun écart hors du bruit entre les fractions (Q-ECS2, §12 ; question 7), et la remesure avec le second tour de Q-ECS1 `[à mesurer : second tour de prep-ecs, B1]` |
| `Q-13` niveaux de détail et cadence variable | au-dessus du socle : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (cadence par système) et P6 ; le socle fournit les commutateurs, qui retirent une entité d'un parcours sans la déplacer |
| `Q-14` hiérarchie de transformations pour des entités légères | dans le socle (§3.12) : table de hiérarchie en ordre de parcours, propagation par arbres sales ou par niveaux selon la part qui bouge |
| `Q-15` plus petit élément qui porte une identité stable | l'entité (`StableId`) ; un composant se désigne par (identité de l'entité, nom stable du type) ; un champ par (type, nom du champ). Le reste : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| `Q-16`, `Q-17`, `Q-18`, `Q-19`, `Q-20`, `Q-21` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (versions, défauts gravés ou hérités, compositions, fusion, annulation) ; ce design fournit la version de chaque type et ses alias (§3.14) |
| `Q-22` le nom lisible est-il une donnée comme une autre | oui : un composant `Name`, séparé de l'identité et de tout fichier |

Risques qui pèsent ici : §7, risques locaux.

### `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (D12)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-21` réseau dans l'ECS dès le départ ; détection de changement service du monde | §3.13 : la réplication lit les marques de ligne et le journal de structure du monde ; aucun second mécanisme |
| `EX-22` identité réseau jamais réutilisée dans une session, indépendante de l'emplacement en mémoire ; même identité des deux côtés pour une entité du niveau, sans échange | §3.13 : `NetIdentity` (composant, posé par P9) ; pour une entité venue d'un document, elle dérive de son `StableId`, donc identique sur toutes les machines sans échange |
| `EX-23` autorité connue par machine, entité et composant | §3.13 : composant `Authority` (propriétaire de l'entité) et dérogations par type de composant, en données |
| `EX-24` membres répliqués connus du moteur ; aucun changement perdu par oubli | §3.14 : drapeau `replicated` par champ dans la réflexion ; §3.6 : la marque de ligne est posée par l'accès en écriture lui-même, pas par le code de jeu ; un type `replicated` est suivi ligne par ligne d'office dans un build qui a l'option `replication` (le module réseau la prend, §3.17), quel que soit `ecs.change.default_tracking` |
| `EX-25` chaque destinataire reçoit ce qui a changé depuis ce qu'il a reçu | §3.13 : une version acquittée par destinataire, comparée aux marques de ligne ; le journal de structure garde les créations, destructions, ajouts et retraits sur une fenêtre réglable |
| `EX-26` ce qui s'applique d'un bloc chez le client | §3.13 : au minimum une entité (ses composants s'appliquent au même point d'application) ; un groupe déclaré d'entités s'applique au même point |
| `EX-27` précision d'une position répliquée indépendante de la distance à l'origine ; quantification réglable | §3.12 : positions `f64` sans origine mobile ; la quantification est un réglage nommé par champ (§3.14), appliqué par P9 |
| `EX-28` pertinence calculée sur les seules données du monde | les positions, zones et groupes sont des composants ; rien n'est hors du monde |

| Question | Réponse |
|----------|---------|
| `Q-1` état répliqué : sous-ensemble déclaré ou tout avec exclusions | sous-ensemble déclaré : `replicated` sur le type de composant, dérogation par champ ; l'éditeur lit ces drapeaux par la réflexion |
| `Q-2` partage avec la détection de changement de D16 | c'est la même (§3.6) |
| `Q-4` granularité d'envoi | le composant (une marque de ligne par composant) ; le masque par champ se calcule à l'envoi par P9, seulement sur les lignes marquées |
| `Q-13` rôles local et distant | données de connexion chez P9 ; le monde ne garde que `Authority` |
| `Q-16` marquage produit par le stockage contre sondage membre par membre | marquage par le stockage : aucune ligne non marquée n'est comparée ; son coût d'écriture est mesuré (Q-ECS3, §12) : la marque par ligne coûte plus de 10 % à l'écriture (au-delà du bruit à 10 % de lignes changées), elle n'est donc pas le défaut de tout type, mais elle l'est **d'office pour tout composant répliqué** (§3.6) ; son gain se mesure sur le banc annoncé `bench/ecs-changement` |
| `Q-17` historique de versions par connexion ou un seul repère | un seul repère (la dernière version acquittée) suffit pour l'état courant ; l'historique des valeurs pour la compression par écart est à P9 |

Les autres questions de `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (transport, pertinence, prédiction, temps, sécurité)
relèvent de P9.

### `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` (ce qui touche au stockage des positions)

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-19` positions de jeu et de physique en double précision sur toute la plage | §3.12 : `WorldPosition` de `t3dd_math` (trois `f64`) dans `Placement` et `GlobalPlacement` |
| `EX-22` aucune dépendance au recentrage d'origine | aucun recentrage dans le monde (§3.12) |
| `EX-24` erreur sous un seuil réglable sur toute la plage ; les copies en précision réduite se déduisent de la position canonique | la position canonique est `f64` ; les copies `f32` se calculent depuis elle et ne sont jamais écrites dans le monde (§3.12). Chacune est **locale à un repère nommé**, jamais globale (seconde passe, PNJ et physique) : relative à la caméra pour le rendu (une par vue, §3.20), à la **tuile** pour la navigation (P6d), à la **cellule** pour la physique (P5, DEC-176 : `f32` dans la cellule, `f64` pour le monde) ; la physique réécrit la position canonique par `origine de la cellule + position locale`, en `f64` (P5) |
| `EX-25` une position dit si elle est absolue ou relative | deux types : `WorldPosition` (absolue) et `Vec3` (relative à quelque chose de nommé : parent, caméra) ; aucune conversion implicite entre eux (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/008-core-reversible-nos-types-la-bibli.md` §3.11.4) |
| `EX-26` aucune position lue ou écrite sans repère connu | même réponse ; la réflexion marque le champ comme position du monde (`ValueKind::WorldPosition`) pour la scène, les commandes et le réseau |

| Question | Réponse |
|----------|---------|
| `Q-13` aucune étape `f32` ne retire le gain de la double précision | tout ce qui est `f32` se déduit de la position canonique à chaque extraction ; rien de `f32` n'est réécrit dans le monde |
| `Q-16` positions absolues en `f64` ou relatives à une origine locale | absolues en `f64` (§3.12, avec le coût) |
| `Q-17` qui recalcule les dérivés de rendu | la propagation recalcule le placement global des seules lignes changées ; l'extraction (P2, P3) ne lit que les lignes marquées depuis sa dernière lecture |

### Ce que `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` attend de ce design

| Attendu (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.3.1, §13) | Réponse |
|--------------------------------------|---------|
| la réflexion porte la documentation des champs, les bornes, les unités, les motifs, et des noms identiques à ceux de `serde` | §3.14 : `FieldDesc` porte `doc` (niveau « textes »), `range`, `length`, `pattern`, `unit` ; noms en `snake_case` ; une seule source des noms, la réflexion, lue par un seul lecteur (§3.14) |
| le monde implémente `WorldAccess` : accès par type en lecture et en écriture, lectures parallèles à la frontière | §3.16 |
| l'empreinte du monde pour les tests (`effect_matches_reach`) | §3.16 : `World::fingerprint` |

