# Design — Le document de scène

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (troisième passe, après la relecture de conformité du commit `35b7bf8` ; ce qui a changé à chaque passe est listé en §13 ; les choix qui portaient `[à mesurer : banc préparatoire, Q-SC…]` sont tranchés depuis la mesure du banc préparatoire `prep-scene-formats` (`bench/resultats/P1/prep-scene-formats.json`, commit `6515a8d`, DEC-124 ; décisions et chiffres au §12, « Résultats de `prep-scene-formats` ») ; la table et les règles sont en §12, ceux marqués `[à mesurer : bench/…]` les bancs annoncés ; aucun point ne reste à accorder avec un autre design, §13 ; puis les réponses du mainteneur du 2026-11-17 reportées, DEC-108 et DEC-116, §13 ; puis deux chiffres corrigés après l'audit des bancs préparatoires de P1, points SC-1 et SC-2, sans décision changée, §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : mêmes identités sur un serveur et chez un client, empreinte d'un document pour la connexion, chargement sur un serveur sans fenêtre ; §3.18 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : liste des modules que l'hôte n'accueille pas reçue par le chargement, sans dépendance à `t3dd_module`, état de l'art ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (chargement d'une paire en pause, `scene.pair_running`) ; puis la troisième relecture de conformité de DEC-136 reprise (DEC-169) ; puis la neuvième relecture de conformité de DEC-136 reprise (lots du nœud S4 d'origine service) ; puis la onzième relecture de conformité de DEC-136 reprise (éditions et projections vers une paire en marche refusées) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission (DEC-142 à DEC-184 ; études `etude-p1-commandes-reglages-scene.md`, `etude-equipe.md`, `etude-debug.md`, `etude-usages-hors-jeu.md`, `etude-assets-streaming.md`, `etude-pnj-navigation.md`) : fusion à trois voies et pilote de fusion de git en P1 (DEC-143), diff sémantique, écrire du TOML 1.0 et lire le 1.1, fichiers d'or, schéma des composants dans le projet, lien vers un asset par son identité, migration seulement des objets touchés, pistes et courbes à temps entier, charge différée, clé de source et métadonnées libres, clés réservées pour la suite, texte non fiable, table des chemins par plateforme, et la condition « paire en marche » refaite à l'application d'un paquet (remarque R-a) ; §3.19 à §3.21 nouvelles, table en tête du §13 ; puis la relecture de conformité de la seconde passe reprise : format des codes temporels, nom unique du budget d'une famille, techniques de DEC-150 au §8, tables par plateforme à une colonne par plateforme, réponses aux questions des fiches de bancs au §12 ; puis, le 2026-11-18, la **troisième passe d'amendement** (DEC-185 à DEC-210 ; études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels, du code de jeu et de l'éditeur ; familles T-AUD, T-UI, T-MON, T-EFX, T-JEU de la règle 03) : cellules et écarts, projection pure d'une cellule, écrans en documents à clés de texte, piste de son, effets sauvés par leur graine, migration en mémoire, sauvegarde de partie, points d'accroche de l'éditeur ; §3.22 nouvelle ; table en tête du §13) ; **2026-11-19, passe de cohérence** : le design **repasse devant le mainteneur** (DEC-219 : l'accord de DEC-125 portait sur le commit `5c8df84`, le bloc « Validation » n'a jamais été rempli, le statut reste `SOUMIS`) ; §15 « Amendements » rempli (tout ce qui a changé depuis `5c8df84`) ; flottants : `ryu` pour les `f32` de scène, `zmij` ailleurs (DEC-221) ; `zmij` et `memchr` dits retenus ; commandes `history.*` renvoyées à la table de `commandes.md` §9.1 ; domaine `task` au singulier ; règles 1, 2 et 7 du banc préparatoire relues avec DEC-130 ; table en tête du §13 |
| **Specs d'entrée** | `docs/specs/core-modele-objet.md` (4.7 à 4.10, S12 à S16, §7, CL-21 à CL-35, `OBJ-F25` à `OBJ-F37`, EX-21 à EX-31, Q-15 à Q-22) ; `docs/specs/pilotage-et-automatisation.md` (EX-8, EX-10, EX-11, Q-3, Q-5, Q-10, Q-12) ; à connaître : `assets-registre-et-cook.md`, `assets-chargement-et-streaming.md`, `monde.md` ; étude `docs/references/trillion3d-actions-et-mcp.md` (§3.4, §4, §5) |
| **Crates concernées** | `t3dd_scene` |
| **Designs dont celui-ci dépend** | `ecs.md` (sa base : §3.15 ; `d26ac42`), `frame.md` (`d740c20`), `reglages.md` (`2b6b613`), `ordonnanceur.md` (`d740c20`), `core.md` (`d740c20`) et `commandes.md` (`1773564`) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité, avec les treize points tranchés au tour d'accord final ; ce que ce design attend de chacun et lui fournit est en §13 |

Sources de ce design, lues le 2026-11-17 : les specs et l'étude ci-dessus ; `docs/plan/P1-coeur.md`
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
ne vient du source d'Unreal : les constats sur Unreal sont ceux de la spec, et aucun choix ne
repose sur ce qu'elle marque `[à vérifier]` (la détection d'identifiants en double, ce que son
éditeur montre d'une surcharge sans cible, l'usage du suivi par état de modification) : ce
design fait mieux dans tous les cas, quelle que soit la réponse.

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
| Le format cuit, lisible sans désérialisation, et le cook | P4, `assets.md` ; ce design lui donne une forme résolue et ses garanties (§3.17) |
| Les entrées-sorties asynchrones du système (Metal IO, io_uring) | P4, `io-et-streaming.md` ; en P1 la lecture d'un fichier est une tâche de service déclarée bloquante (§3.12) |
| Le découpage d'un grand monde en cellules et leur streaming | P6, `monde.md` ; ce design lui prépare la lecture sélective et les tranches (§3.10) |
| Les panneaux de l'éditeur (arbre de scène, inspecteur) | P3b, `editeur.md` ; ils n'appellent que les commandes de §9 |
| L'écran qui montre les conflits d'une fusion et aide à les régler, la collaboration en direct entre machines | P8, `editeur-complet.md` (DEC-088, DEC-143) ; **la fusion à trois voies elle-même, sa commande et le pilote de fusion de git sont ici**, depuis DEC-143 (§3.19) |
| Le mode Play dans un processus enfant | P8, `mode-play.md` ; il reçoit le document ou sa forme résolue |
| La conversion vers le document de niveau de Trillion3D | P8b, `export-web.md` (DEC-060) ; ce design ne l'empêche pas (§8, « Export web ») |
| Le profil de livraison d'un jeu (ce qu'il lie) | P7, `application-native.md` (§3.2) |
| La vie des assets et leurs références | P4, `assets.md` ; le document les stocke comme des valeurs |
| Le rechargement à chaud des types | P7, `code-de-jeu.md` ; les alias et la migration en sont la base |

**En quoi ce système fait mieux qu'Unreal.** Le document ne touche ni à l'image ni au temps de
frame en régime établi : un module `scene` allumé et sans commande ne fait **aucun** travail par
frame (§3.11, §6) ; C-10 n'en reçoit qu'une garantie (aucun coût), C-11 est sans objet. Ses gains
se montrent sur le temps et la mémoire de l'édition et du chargement, et sur ce qui n'est jamais
perdu.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Rien n'est perdu en silence** : un composant d'un module absent, un type retiré, un champ inconnu, un bloc trop récent, une surcharge dont la cible a disparu, une référence pendante sont gardés tels quels, réécrits à l'identique et signalés avec leur module, leur fichier et leur ligne | `OBJ-F28`, CL-22, CL-25, CL-28 : la conservation des inconnues est éteinte par défaut, les surcharges orphelines sont élaguées sans trace | test `unknown_blocks_round_trip_bytes` : ouvrir puis enregistrer sans le module donne un fichier identique octet pour octet ; test `orphan_overrides_survive_base_change` |
| **Une identité qui ne dépend ni du nom, ni du fichier, ni de l'emplacement**, pour chaque objet de document : les liens survivent au renommage, au déplacement et à la fusion, sans redirection à entretenir ; le fichier d'un objet ne change pas quand on le renomme | `OBJ-F29`, `OBJ-F30`, `OBJ-F31`, `AST-F6` : liens par chemin de noms, fichier dérivé du nom, identité stable réservée à quelques familles d'objets | tests `rename_keeps_links`, `move_keeps_file` ; banc préparatoire `prep-scene-formats` Q-SC5 (fusions sans conflit artificiel) |
| **Une annulation qui coûte ce que coûte la modification** : un champ changé enregistre l'ancienne et la nouvelle valeur du champ, pas une copie de l'objet ; qu'un agent annule **son** pas sans celui d'une personne (l'annulation sélective) est bloqué en P1 jusqu'à la lecture des brevets (T-NON-55), levé en P8 | `OBJ-F36` : copie sérialisée complète de l'objet par transaction ; une seule pile | `bench/scene-document` (banc annoncé), B5 : ≤ 64 octets plus deux fois la taille du champ par pas ; test `selective_undo_blocked_until_patent_reading` (`commandes-L1`) |
| **Moins de mémoire par objet en édition** : un objet placé avec une référence de maillage, document et projection compris, pèse au moins cinq fois moins que la somme des membres d'un objet de jeu et de son composant de maillage dans l'éditeur d'Unreal (3 168 octets, relevé de la spec) | spec §7 (tailles relevées en éditeur) ; `OBJ-F14` | `bench/scene-document`, B4 : ≤ 600 octets par objet `[à mesurer : bench/scene-document, B4]` |
| **Un chargement qui ne bloque jamais une frame** : lecture et décodage en tâches de service, application par tranches bornées **en durée** (pas en nombre d'objets), aucune collecte globale au retrait | `OBJ-F37`, CL-33, CL-34, `STR-F2` à `STR-F4` : mise en place par paquets de 10 composants avec échéance vérifiée entre paquets, collecte complète à chaque niveau retiré, chargement bloquant courant | `bench/scene-document`, B2 : part de la frame prise par l'application ≤ budget + coût d'un groupe, au p99 ; test `unload_touches_only_its_entities` |
| **Une scène s'ouvre plus vite que dans Unreal**, en édition comme en jeu, à contenu égal ; plancher : strictement plus vite ; cible : deux fois plus vite | spec 4.10 et §10 : mise en place sur le thread de jeu, par nombre d'objets ; chaque objet créé un à un, avec ses composants et ses index | banc annoncé `bench/cmp-scene-files`, sur les scènes de comparaison de P3 (DEC-050) : temps de l'ordre d'ouverture à la scène complète et interactive, des deux côtés (§12, B9) |
| **Ajouter un champ à un composant ne coûte qu'un geste** à l'auteur d'un jeu, et ses scènes restent exactes : le défaut est pris pour les documents anciens, signalé, puis écrit au prochain enregistrement | `OBJ-F25`, `OBJ-F26` : défaut qui suit en silence, migration écrite à la main | test `additive_field_filled_then_graved` (§3.5) |
| **Des migrations déclarées, rejouables et testées une à une**, dont l'état se lit sans lire le code ; un document plus récent que le moteur s'ouvre en lecture partielle au lieu d'être refusé en entier | `OBJ-F26`, `OBJ-F27` : conversions écrites à la main dans la lecture de chaque classe, refus du document entier | test `every_migration_step_has_a_fixture` ; commande `scene.migration.list` |

## 2. Exigences reprises des specs

### `core-modele-objet.md`

Les exigences EX-1 à EX-20 sont celles du monde : `ecs.md` y répond (§2 de `ecs.md`). Ce design
répond à celles du document.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-21` un document ancien se relit ; ce que le code ne sait pas lire n'est jamais lu de travers en silence ; le refus nomme le domaine et la version | §3.5 : version de format et version par bloc de composant ; un bloc qu'aucune migration ne sait monter, ou plus récent que le code, est gardé tel quel, en lecture seule, et nommé (type, version lue, version du code, fichier, ligne) ; le reste du document s'ouvre |
| `EX-22` chaque conversion couverte par un test sur un document de chaque version ; l'état de conversion se lit sans lire le code | §3.5 : un pas de migration est déclaré avec son exemple avant et après ; un test exige un exemple par pas ; `scene.describe` et `scene.migration.list` |
| `EX-23` ce que le code ne connaît pas est conservé ou signalé, jamais perdu sans message | §3.6 |
| `EX-24` changer un défaut ne change pas en silence le sens des documents | §3.7 : valeurs gravées ; un champ nouveau est rempli par un pas de migration qui déclare sa valeur |
| `EX-25` un renommage n'empêche pas de relire un ancien document et ne coûte rien à qui n'ouvre que des documents à jour | §3.5 : alias de type, de champ et de variante (`ecs.md` §3.14), consultés seulement quand un nom lu est inconnu |
| `EX-26` une instance distingue ce que l'auteur a fixé de ce qui vient de la source ; ce qui ne peut plus s'appliquer est listé | §3.9 : surcharges explicites, gardées même égales à la source ; orphelines gardées et listées |
| `EX-27` réutiliser des classes, des niveaux et des sous-ensembles, avec imbrication, sans dupliquer les données de la source | §3.9 : un document sert de composition ; une seule copie en mémoire par document source, quel que soit le nombre d'instances ; imbrication à toute profondeur |
| `EX-28` une identité qui ne dépend ni du nom, ni de l'emplacement, ni du fichier ; une copie reçoit une identité neuve ; l'identité désigne le même objet dans deux versions | §3.8 |
| `EX-29` un renommage ou un déplacement ne casse aucun lien et ne laisse rien à entretenir | §3.8, §3.10 : liens par identifiant ; le chemin d'un fichier n'est qu'une indication rafraîchie |
| `EX-30` annulation proportionnelle à la modification ; toute action d'outil annulable ; mémoire bornée, perte annoncée | §3.14 |
| `EX-31` ajout au monde borné en temps par frame, indépendant de la taille du monde ; sortie sans collecte globale | §3.11, §3.12 |
| S12 versions et migration ; S13 composition à écarts ; S14 identité d'édition ; S15 annulation ; S16 mise en place progressive | §3.5 ; §3.9 ; §3.8 ; §3.14 ; §3.12 |

| Question | Réponse |
|----------|---------|
| `Q-15` plus petit élément qui porte une identité stable | l'**objet** du document (`StableId`) ; un composant se désigne par (objet, nom stable du type), un champ par (objet, type, chemin de champ) ; une surcharge par (chaîne d'instances, objet cible, type, champ). Aucune autre famille d'identités (§3.8) |
| `Q-16` une version unique ou une par domaine ; que faire d'un domaine inconnu | les deux, à deux niveaux : une version du **format** (la grammaire du fichier) et une version **par type de composant**, écrite sur chaque bloc ; un type inconnu est gardé tel quel (§3.5, §3.6) |
| `Q-17` défaut gravé ou hérité | **gravé** (§3.7) ; un changement de défaut ne touche pas les documents existants ; une valeur partagée qui doit suivre une source passe par une composition |
| `Q-18` lien vivant avec la source ou copie | vivant par défaut (instance) ; détacher (`scene.instance.set {detach}`) copie les objets dans le document avec des identités neuves, sur demande, comme un pas d'annulation (§3.9) |
| `Q-19` montrer ce qui n'a pas pu se réappliquer | liste par instance (`scene.instance.get`, `scene.override.list {orphaned}`), événement `scene.overrides_orphaned` à l'ouverture et quand la source change ; rien n'est retiré sans commande (§3.9) |
| `Q-20` fusionner deux versions sans outil dédié | oui, ligne à ligne par git, le plus souvent, tant que deux auteurs ne touchent pas le même champ (des insertions voisines peuvent encore se heurter, §3.8) : un objet par bloc, objets dans l'ordre de la hiérarchie, un champ par ligne, ordre des frères par clé (§3.4) ; mesuré (Q-SC5, §12) : 5,0 % des essais en conflit dans cet ordre, contre 19,4 % triés par identifiant ; et, depuis DEC-143, **le pilote de fusion du moteur** fusionne par identité, composant et champ ce que git rate (deux champs voisins d'un même objet : 1 000 conflits sur 1 000 avec git seul), sans marque de conflit dans le fichier ; un même champ changé des deux côtés vers deux valeurs devient un conflit **listé dans le document** (§3.19) ; l'écran qui aide à le régler est à P8 |
| `Q-21` annulation par journal de commandes ou copie d'état ; une action qui n'est pas une commande | ni l'un ni l'autre : un pas garde le changement minimal **et son inverse**, calculés à l'application (§3.14). Toute modification du document est une commande `scene.*` : il n'existe pas d'autre chemin d'écriture |
| `Q-22` le nom lisible est-il une donnée comme une autre | oui : un champ de l'objet, séparé de l'identité et du fichier ; projeté dans le composant `Name` de `ecs.md` |

### `pilotage-et-automatisation.md`

Les autres exigences (déclaration, surfaces, sécurité, réglages) sont à `commandes.md` et
`reglages.md`.

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `EX-8` commandes destructrices marquées, essai à blanc, transaction annulable ; appels de modification d'un client externe transactionnels par défaut | toute modification du document est une commande `edit` : un pas par appel et par document, sans rien à demander (§3.14) ; l'essai à blanc rend le changement calculé par l'édition pure, sans l'appliquer (§3.14) ; les commandes `destroy` sont rares et nommées (§9) |
| `EX-10` événements abonnables, dont le changement de scène | `scene.changed`, `scene.opened`, `scene.loaded`, `scene.saved`… (§9) |
| `EX-11` une suite de commandes se rejoue avec le même résultat | identités tirées de la source du contexte de commande, mêmes identifiants au rejeu ; refaire ne tire rien de neuf (§3.8, §3.14) |
| `Q-3` commandes, tampons différés et transactions | une commande `scene.*` change le document à la frontière, pousse un pas, puis projette dans le monde par les mêmes changements que tout le monde (`insert_reflected`, `CreationBatch`) ; le tampon différé de l'ECS n'est pas un pas (`commandes.md` §3.8.1) |
| `Q-5` garanties sur plusieurs commandes | `command.batch {atomic}` de `commandes.md` : un pas par document touché ; ce design fournit l'inverse de chaque pas pour le retour arrière (`StepSink::rollback_scope`) |
| `Q-10` référence stable à une entité pour une IA | `ObjectRef` : identifiant stable, chemin dans un document, ou poignée de session ; formes textuelles en §3.8 |
| `Q-12` essai à blanc d'un effet qui dépend de la simulation | le plan d'une commande `scene.*` décrit le document après l'édition et les entités que la projection créerait, retirerait ou toucherait ; il ne simule aucune frame (`commandes.md` §3.6) |

### Les specs d'assets et du monde (ce que ce design prépare)

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `assets-registre-et-cook` EX-1, Q-1, Q-2 : identité d'un asset qui survit au renommage, sans redirection | un document de scène est un fichier du projet : son identité est le `StableId` écrit dans son en-tête, pas son chemin (§3.10) ; P4 étend la règle aux autres assets |
| `assets-registre-et-cook` EX-13 : cook déterministe | la forme résolue d'un document est canonique et déterministe (§3.17) |
| `assets-registre-et-cook` EX-17 : collision d'identifiants détectée à la création | un identifiant en double dans un document ou entre deux documents est signalé dès l'ouverture, avec les deux emplacements (§3.8) |
| `assets-registre-et-cook` Q-6, Q-7 : données dérivées de l'éditeur, format de développement distinct | le format source se lit en flux, sans copie optimisée à côté ; le format livré est celui de P4, tiré de la forme résolue (§3.17) |
| `assets-chargement-et-streaming` EX-1, EX-6, Q-3 : ne jamais bloquer au-delà du budget, budget exprimé comment | §3.12 : budget en fraction du pas, par lot de service ; lectures en tâches de service, décodage en travaux de fond en pas |
| `assets-chargement-et-streaming` EX-2, Q-10 : lire sans désérialiser ; part évolutive du format | en source, chaque bloc porte ses noms et sa version (la part évolutive) ; la lecture sans désérialisation est celle du cuit (P4) |
| `assets-chargement-et-streaming` EX-7, EX-10, EX-12 : déchargement déterministe, aucune allocation par objet, annulation qui libère tout | §3.12 : retrait des seules entités de la scène ; colonnes typées, pas d'allocation par objet ; `job.cancel` défait ce qui est appliqué |
| `monde` EX-2 : un descripteur léger par objet sans le charger | lecture sélective : seuls les types demandés sont décodés, les autres blocs sautés (§3.10) |
| `monde` EX-14, EX-16, Q-14 : contenu injecté à chaud ; instance intégrée ou à part ; un ou deux modèles de composition | inclusions et instances (§3.9, §3.10) ; un seul modèle de composition, le choix « intégré ou à part » revient au cuit et au streaming de P6 |
| `monde` EX-17, Q-15 : un paquet par cellule, cook incrémental sans charger chaque objet | la forme résolue porte une empreinte de contenu par objet (§3.17) ; les tranches source sont indépendantes des cellules |

### L'étude de Trillion3D (propositions pesées)

| Proposition | Prise en compte |
|-------------|-----------------|
| `EX-6` une action d'édition = un pas, identité du pas par l'appel | §3.14, avec `commandes.md` §3.8.1 |
| `EX-7` historique lisible et pilotable par document | `history.*` (§9) |
| `EX-8` le document est la vérité, le moteur la projection, résultat lu dans le document | §3.3, §3.11 ; l'exception « l'objet mène pendant un glisser » n'existe pas ici (§3.11) |
| `EX-17` source d'identifiants et de temps injectable, session exportable | §3.8 : aucune horloge ni hasard dans le module ; la graine vient du contexte |
| `EX-18` essai à blanc général | §3.14 |
| `EX-20` migration de format à la lecture, version explicite | §3.5, avec des versions par type en plus |
| `Q-3` conventions de données (unités, axes, angles, couleurs, chemins, identifiants) | le format n'a **pas de convention à lui** : chaque valeur s'écrit dans l'unité que la réflexion déclare pour son champ (`#[reflect(unit)]`, `ecs.md` §3.14), dans le repère des maths du moteur (`t3dd_math`) ; les rotations s'écrivent en quaternion (aucun ordre d'angles à deviner), les positions en `f64` sans perte, les chemins relatifs au projet, les identifiants en `<16 hex>-<16 hex>` (§3.4, §3.8). Les conversions vers les conventions de Trillion3D (mètres, degrés en angles d'Euler XYZ, y vers le haut, `#rrggbb`) se font à l'export (P8b, `export-web.md`) |
| `Q-4` format de projet et de scène | le moteur n'ouvre pas le format de scène de Trillion3D ; il a le sien (§3.4) ; produire le format de Trillion3D relève de l'export (P8b), depuis la forme résolue (§3.17) |
| `Q-10` ce qui est annulable, et le sens de l'historique | est annulable toute commande `edit` sur un document, un pas par appel et par document (§3.14) ; ne le sont pas les commandes `control` sur le monde vivant (`entity.*`, `component.*`, de `ecs.md`), ni les changements différés de l'ECS, ni les transactions de l'éditeur autres que des lots de commandes (`command.batch`, un pas par document touché). `history.list` et `history.undo {step, cascade}` ont **le même sens pour tous les documents** (scènes, puis matières et interfaces), parce que la pile est générique (`commandes.md` §3.8.2) ; ce que Trillion3D appelle « revenir à un pas » est `history.undo {step, cascade: true}` |

### Ce que les autres designs attendent de celui-ci

La réponse point par point est en §13 (« Réponses aux attendus
des autres designs »).

| Attendu | Réponse |
|---------|---------|
| `commandes.md` §3.8.1, §3.15, §13 : `StepSink` et `UndoEntry`, l'édition pure qui sert le plan d'un essai à blanc, la forme textuelle d'`ObjectRef`, la source d'identifiants d'un document, l'historique propre à la piste qui tient le document ; la ligne « document de scène » de son §3.15 | §3.14, §3.8, §3.15, §4, §9 |
| `core.md` §3.9 : état restaurable de la source d'identifiants ; ce qui est gardé d'un composant d'un module absent | §3.8, §3.6 |
| `ecs.md` §3.15 : format, versions, migration, inconnues, défauts, compositions, identités, liens, annulation, projection, calendrier de chargement, chemin lisible, fusion ; le lecteur à événements `ReflectReader` et son réceptacle des champs inconnus ; la forme de réservation des handles ; quelle commande crée un monde et sa piste | §3.3 à §3.15 |
| `reglages.md` §13 : source « scène » par monde, `scope = track` seulement ; `scene.setting.*` ; rien de perdu ; un lecteur de valeurs commun | §3.16, §3.4 |
| `frame.md` §3.4, §3.8, §13 : une piste naît avec son monde, en pause ; quand la relancer ; le nœud S4 du lot de service ; le mode `at_once` ; un écrivain par document | §3.11, §3.12, §3.15 |

## 3. Architecture

### 3.1 La crate et sa place

```text
couche 0  t3dd_base (StableId, IdSource), t3dd_alloc, t3dd_collections (FastMap, ContentHash, NameId),
          t3dd_journal
couche 1  t3dd_reflect (lecteur à événements ReflectReader et parcours d'écriture, sans serde),
          t3dd_ecs (World, CreationBatch, StableIdentity, Name, ParentLink, Placement),
          t3dd_tasks, t3dd_command (StepSink, gestes, historique générique), t3dd_settings,
          t3dd_frame, t3dd_module
          t3dd_scene   le document de scène, module « scene »
                       ← base, alloc, collections, journal, reflect (sans serde), ecs, tasks,
                         command, settings, frame, module ;
                         toml_parser (lecture), toml_writer (clés et textes),
                         ryu (f32 de scène) et zmij (f64), retenus par la règle 4
                         et DEC-221 ; memchr (memmem), retenu par la règle 7
```

Une seule crate, `t3dd_scene`, sans script de build (DEC-094), sans macro procédurale à elle :
les composants sont décrits par `t3dd_reflect`, lus par son lecteur à événements
(`ReflectReader`) et écrits par son parcours (`Reflect::visit`) ; point 6 du tour d'accord, §3.4.
`t3dd_scene` ne dépend pas de `serde` ; les migrations se déclarent par une macro déclarative (§3.5).
L'historique d'annulation n'est pas à elle : la pile générique vit dans `t3dd_command` (point
10), `t3dd_scene` en fournit les pas (§3.14). Ses modules internes suivent les lots (§14) : `state` (les deux
états du module, `EditedDocuments` et `SceneCatalog`, faits de champs dont chaque type vit dans le
module de son lot), `format` (lecture, écriture, forme canonique), `migrate`, `document`, `identity`,
`index` (index des documents du projet), `compose`, `project`, `load`, `save`, `edit`, `diff`,
`commands`, `settings`, et `module.rs` (le descripteur du module).

Une seconde crate n'est pas demandée : séparer « ce qui charge » de « ce qui édite » ne
retirerait rien d'un jeu livré, qui ne lira que des scènes cuites (§3.2), et obligerait les
commandes `scene.*` à vivre dans deux domaines.

### 3.2 Module au choix ou socle (DEC-101)

**Le document de scène est un module, pas le socle**, pris par défaut dans chaque nouveau
projet : décidé par le mainteneur (question 1 de §13, DEC-108 ; point 11 du tour d'accord : les
sept designs l'écrivent ainsi ; `core.md` §3.2 l'avait accepté sous cette réserve, `1d68a3f`).
La raison : le socle est
ce sans quoi « un projet n'a ni monde, ni boucle, ni pilotage ». Un projet sans document de
scène a tout cela : il crée ses entités par code ou par commandes `entity.*`, et, à partir de P4,
il charge des scènes **cuites** par le chargeur d'assets, qui ne dépend que du monde
(`CreationBatch`, index des identités stables). Le document, son format source, sa migration, son
annulation et ses commandes d'édition ne servent qu'à qui **édite** ou lit des sources.

| | |
|---|---|
| Identifiant du module | `scene` ; domaine possédé : `scene`. Le domaine `history` est au socle (`t3dd_command`, point 10 du tour d'accord) ; sans le module, il n'a simplement aucun document de scène à servir |
| Hôtes | `editor`, `tool`, `game`, et depuis DEC-136 `server` : un serveur de simulation (P9b) charge les mêmes niveaux que ses clients (§3.18) |
| Actif par défaut dans un nouveau projet | **oui** : chaque projet édite et charge ses scènes en développement ; l'exemple `p1-simulation` en dépend |
| État initial | allumé en développement ; dans un jeu livré, voir ci-dessous |
| Dépend de | le socle seul |
| Ce qui se passe quand le projet ne le prend pas | ses commandes n'existent pas (`module_absent` : « les commandes `scene.*` viennent du module `scene` ») ; un `ObjectRef` en forme de chemin rend `module_absent`, les deux autres formes marchent (index du monde) ; la source « scène » des réglages reste vide ; les scènes cuites (P4) se chargent quand même |
| Pris mais éteint | aucun document ouvert, aucune tâche, aucune mémoire hors du code ; ses commandes rendent `module_off`. L'éteindre est refusé tant qu'un document a des changements non enregistrés (`command.unavailable`, avec la commande qui enregistre) : le refus est tenu par l'hôte des modules, qui lit `unsaved_work` du module puis, à l'acte, `close_edits` (`core.md` amendement 25 points 271 et 274 ; amendement 22 point 11), y compris pour un document ouvert dans une autre piste ; de même une `cascade` qui l'éteindrait et `module.reopen` ; les entités déjà projetées restent dans le monde : elles appartiennent au monde |
| Pris, allumé, sans commande | **rien** : aucun système dans le graphe de frame, aucune tâche, aucune lecture à chaque frame. Le module ne travaille qu'à la réception d'une commande, dans le lot de service d'une piste quand une projection attend (§3.15), et dans ses travaux de chargement et d'enregistrement |

**Un jeu livré.** À partir de P4, ses scènes sont cuites : il n'a pas besoin du module, et le
profil de livraison de P7 ne devrait pas le lier. Le moyen est celui de `core.md` §3.2 :
`project.module.add {"name": "scene", "only_in": "development"}` le range dans l'option
`t3dd-development` du jeu, qu'une livraison n'active jamais (la commande de livraison est à
`application-native.md`, P7) ; ce design n'en dépend pas en P1.
Un jeu qui charge des niveaux écrits par ses joueurs en source (mods) le prend dans son profil de
livraison. Avant P4, aucun jeu n'est livré.

### 3.3 Le document est la vérité : ce qui vit où

**Le contrat.** Le document est ce que l'auteur a écrit ; le monde de l'ECS en est une
**projection**, qu'on peut jeter et refaire. Quatre garanties en découlent, chacune avec son
test :

| Garantie | Ce qui la tient | Test |
|----------|-----------------|------|
| Le monde se refait à l'identique depuis le document | la projection est une fonction du document (§3.11) | `reproject_gives_same_content` : projeter, vider le monde, reprojeter ; empreintes `content` de `ecs.md` égales |
| La simulation n'écrit jamais le document | le document n'a qu'un chemin d'écriture : les commandes `scene.*` (§3.14) ; aucun système n'y a accès | lecture de code ; test `systems_cannot_reach_document` : le document est rangé dans le monde de sa piste d'édition comme une ressource **privée** du module (§3.15) ; son type n'est pas exporté, donc aucun système d'un autre module ne peut déclarer d'accès à lui, et le module `scene` ne déclare aucun système |
| Tout l'état écrit par l'auteur se lit sans faire tourner le monde | les lectures `scene.*` lisent le document | `scene_reads_without_world` (hôte outil, aucune piste) |
| Enregistrer écrit le document, pas le monde | `scene.save` sérialise le document ; ce qui vient du monde y entre seulement par `scene.world.import` (§3.11) | `simulation_changes_not_saved` |

**Ce qui vit où, selon ce qu'on fait.** Le choix structurant (point 1 du brief) : seul celui qui
édite paie le document.

| Situation | Ouverture | Ce qui vit en mémoire | Ce qui n'y vit pas |
|-----------|-----------|------------------------|--------------------|
| L'éditeur, un outil, un agent qui édite | `scene.open {mode: "edit"}` | le **document** (enregistrements, colonnes typées, blocs inconnus, surcharges, commentaires) et son historique, dans le monde de sa **piste d'édition** (§3.15) ; une carte de projection dans chaque monde cible (8 octets par objet et par monde) ; les mondes projetés | le texte du fichier |
| Un jeu en développement (l'exemple, une partie lancée par l'outil) | `scene.open {mode: "play"}` | **rien du document** une fois chargé : le décodage remplit directement les lots de création de l'ECS ; il reste un petit état de scène chargée (identifiant, nombre d'entités, réglages de scène, erreurs) | le document, l'historique, les blocs inconnus (signalés, puis oubliés : rien ne sera réécrit) |
| Un jeu livré (P7, scènes cuites de P4) | chargeur de `assets.md` | le monde seul | le module `scene` |

**Ce que cela coûte, et comment on le saura** (`bench/scene-document`, banc annoncé, §12) :

| Coût | En édition | En jeu | Mesure |
|------|-----------|--------|--------|
| mémoire par objet | document (≈ 84 octets d'enregistrement + 32 d'index + la taille des valeurs, §6) **plus** la projection dans le monde | la projection seule ; `StableIdentity` (16 octets) et son entrée d'index gardés par défaut (`scene.play.stable_ids`) | B4 |
| une édition d'un champ | changer la valeur dans le document, calculer et garder l'inverse, projeter une valeur : O(taille du champ) | sans objet | B5, B6 |
| une ouverture | décoder, bâtir le document, projeter : environ deux copies des valeurs, la seconde par colonnes | décoder, projeter : une copie | B1, B2 |
| un enregistrement | sérialiser les tranches modifiées seulement, hors de la frame | sans objet | B7 |
| rien ne change | **zéro** | zéro | B8 ; test `idle_scene_costs_nothing` |

### 3.4 Le format source

**Choix : du TOML (lu en 1.1, écrit en 1.0 depuis la seconde passe), sous une forme canonique
que le moteur écrit toujours de la même façon.** Le choix est pesé sur les trois critères de DEC-102 au §10 ; la mesure le confirme
(banc préparatoire `prep-scene-formats`, règles 1 et 2, §12) : `toml_parser` lit la forme du
moteur à 163 Mo/s sur un thread, en ne prenant que 1,04 fois la taille du fichier en mémoire,
texte compris ; JSON Lines, 2,8 fois plus rapide en débit (3,1 en temps), ne couvre pas ce que la scène demande (commentaires, fichier écrit à la main, fusion ligne à ligne : règle 2, DEC-102), et la lecture TOML tient son budget absolu. Il **partage** le choix de `reglages.md` (§3.11 de ce design-là) : même famille de fichiers
pour tout ce que l'auteur écrit, mêmes outils (coloration, validation), et la table des réglages
de scène a la forme d'un fichier de réglages (§3.16). Il y ajoute ce qu'une grosse scène exige :
lecture en flux sans arbre, découpage en blocs lus en parallèle, écriture canonique.

**Écrire du TOML 1.0, lire le 1.1** (seconde passe, DEC-154, T-DOC-6). TOML 1.1 est neuf (publié en
décembre 2025) et tous les outils ne le lisent pas encore ; `etude-p1-commandes-reglages-scene.md`
§2.7 n'a rien trouvé pour Taplo, l'affichage de GitHub ni certains analyseurs. Le **lecteur**
accepte tout TOML 1.1 valide ; l'**écrivain** n'écrit que du TOML **1.0** valide : aucune table en
ligne sur plusieurs lignes, aucune virgule finale dans une table en ligne, aucun des deux nouveaux
échappements (`\e`, `\xHH` : l'écrivain écrit `\u001B`), aucune heure sans secondes. Une scène que
le moteur a écrite s'ouvre donc dans tout outil TOML. Deux preuves, de deux joueurs différents :
- **dans `cargo test`, sans Python** (scene-L1) : `writer_emits_no_toml_1_1_construct` (la grammaire
  de sortie de l'écrivain, éprouvée sur des valeurs tirées au hasard de chaque genre) et
  `golden_files_are_writer_output` (chaque fichier d'or, relu puis réécrit, redonne les mêmes octets :
  les fichiers d'or **sont** des sorties de l'écrivain) ; le test de la crate ne dépend d'aucun outil
  hors de Rust ;
- **dans l'étape `toml-1-0` de `tools/check.sh` et de la CI** (lot `core-LT7`, `workspace.md` §14),
  hors de `cargo test` : les fichiers d'or et tout fichier TOML écrit par le moteur dans le dépôt sont
  lus par un **lecteur indépendant**, le module `tomllib` de Python 3.11 à 3.14, qui lit le TOML 1.0.0
  selon sa documentation (à partir de 3.15, il lit le 1.1.0 : la version est épinglée dans l'étape,
  qui échoue en le disant si elle ne la trouve pas). Comme le test Rust prouve que les fichiers d'or
  sont des sorties de l'écrivain, l'étape couvre l'écrivain. Python n'est qu'un outil de contrôle,
  jamais lié (DEC-189 : `tomllib` retenu comme lecteur de contrôle, avec notre propre contrôle de
  l'écrivain).

**Un fichier, en entier :**

```toml
#:schema ../.t3dd/schema/scene.schema.json
format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

[settings.values]
"frame.sim.rate_hz" = 60

[[include]]
document = "77aa00bb11cc22dd-0000000000000003"
path = "scenes/terrain.scene.toml"

# A crate on the floor
[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."spatial.placement@1"]
position = [12.5, 0.0, -3.25]   # metres
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[object."anim.curve@3"]
rate = "24000/1001"             # time in whole ticks of this rate, never a float
kind = "hermite"
keys = [
  { t = 0, v = 1.0 },
  { t = 24024, v = 0.1 },
]

[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002b"
name = "Tower A"
instance_of = { document = "291f00000000beef-0000000000000001", path = "scenes/props/tower.scene.toml" }
variant = "ruined"

[[object.override]]
target = "291f00000000beef-0000000000000003"
component = "render.mesh_ref@4"
field = "material"
value = "5d0c11aa22bb33cc-0000000000000010"
```

**La forme canonique** (ce que l'écrivain produit ; le lecteur accepte tout TOML 1.1 valide qui
respecte le schéma, et le remet dans cette forme au prochain enregistrement) :

| Règle | Pourquoi |
|-------|----------|
| En tête : `format`, `id` (identité du document), `layout` si les objets sont en tranches ; puis `[settings.*]`, les `[[include]]`, les `[[variant]]` (§3.9), puis les objets | l'en-tête change rarement : il n'est presque jamais en conflit |
| **Un objet par bloc** `[[object]]`, avec ses clés propres (`id`, `name`, `parent`, `order`, `instance_of`, `variant`), puis un tableau `[object."<type>@<version>"]` par composant, puis ses surcharges `[[object.override]]` | un bloc est un document TOML valide à lui seul (essai, §1) : il se lit seul, en parallèle ; deux auteurs qui touchent deux objets touchent deux blocs |
| **Objets dans l'ordre de la hiérarchie** : un parent avant ses enfants, les frères dans l'ordre de leur clé `order` (à clé égale, par identifiant), les racines de même ; un objet dont le parent n'est pas dans le document se range comme une racine ; dans une disposition en tranches, chaque tranche garde ce même ordre, restreint à ses objets. Composants triés par nom stable de type ; champs dans l'ordre de déclaration du type ; surcharges triées par (cible, type, champ) | l'ordre ne dépend que du contenu, pas de l'ordre des éditions : un objet inchangé s'écrit à l'identique ; deux auteurs qui ajoutent des objets sous des parents différents écrivent à des endroits différents (§3.8). **Mesuré** (Q-SC5, règle 5, §12) : 50 essais en conflit sur 1 000 (5,0 %, intervalle à 95 % : 3,8 à 6,5 %) dans cet ordre, contre 194 (19,4 %) triés par identifiant et 1 000 dans l'ordre de création. Un parent écrit avant ses enfants est aussi l'ordre où le chargement les crée. Déplacer un objet dans la hiérarchie déplace son bloc dans le fichier : un retrait et un ajout dans le diff |
| **Un champ par ligne** ; une liste de valeurs composées : un élément par ligne, virgule finale | un changement de champ est un changement d'une ligne ; ajouter un élément en fin de liste ne touche pas la ligne d'avant |
| **L'ordre des frères est une clé par enfant** (`order`), pas une liste d'enfants dans le parent | deux auteurs qui ajoutent chacun un enfant au même parent ne touchent pas la même ligne (indexation fractionnaire, §3.8) |
| **La version du type est sur chaque bloc** (`@N`), pas dans une table d'en-tête | un document fusionné dont une moitié a été migrée et l'autre non reste exact : chaque bloc dit sa version ; aucune ligne que tous les auteurs touchent |
| Nombres flottants : l'écriture la plus courte qui se relit **au bit près dans le type du champ** (un `f32` s'écrit comme un `f32`), toujours avec une partie décimale ou un exposant ; `inf`, `-inf`, `-0.0` gardés ; un NaN s'écrit `nan` et perd sa charge (signalé à l'écriture) | sans perte, stable d'une écriture à l'autre, d'une machine à l'autre. **Formateurs, un par type, chacun là où il est le plus rapide** (règle 4, §12 ; DEC-221, qui combine les deux, DEC-130) : **`ryu` pour les `f32`** (25,3 contre 27,6 ns pour `zmij` et 55,9 pour la bibliothèque standard, au-delà du bruit), **`zmij` pour les `f64`** (25,2 contre 28,9 ns pour `ryu` et 68,9 pour la bibliothèque standard) ; 10⁷ valeurs par type relues au bit près par les deux ; fichier de 10⁶ objets écrit en 0,82 s avec `zmij` seul (0,81 s avec `ryu` seul, dans le bruit) au lieu de 1,30 s avec la bibliothèque standard. Les deux donnent les mêmes chiffres (l'écriture la plus courte est unique) ; l'écrivain canonique fixe lui-même la **forme** (partie décimale, seuil de l'exposant, `e` minuscule), pour que le texte d'un nombre ne dépende pas du formateur (test `float_text_shape_same_for_both_formatters`, L1). Comme tous les formateurs mesurés, ils écrivent un NaN `NaN`, qui n'est pas du TOML : l'écrivain écrit lui-même `nan` |
| Entiers en décimal ; un `u64` au-delà de `i64::MAX` en texte décimal (TOML n'a que des entiers signés de 64 bits) | sans perte ; le type du champ est connu de la réflexion |
| Textes : chaînes TOML échappées ; un texte qui contient des fins de ligne en chaîne multiligne | lisible, comparable ligne à ligne |
| Identifiants, références d'entité : texte `"<16 hex>-<16 hex>"` (§3.8) ; lien vers un objet d'un autre document : `{ document = "…", object = "…" }` | lisible, cherchable, trié |
| Énumérations : une variante sans donnée en texte (`"dynamic"`) ; avec données, en table en ligne (`{ capsule = { radius = 0.4, height = 1.8 } }`) | un nom, pas un rang : réordonner les variantes ne change pas le sens |
| `Option` : la clé absente signifie « aucune valeur » ; toute autre clé est écrite, même égale au défaut (§3.7) | TOML n'a pas de valeur nulle ; l'absence d'un champ non optionnel reçoit le défaut **en le disant** (`scene.field_filled`, §3.5), puis la valeur est écrite au prochain enregistrement |
| Extension `.scene.toml` ; encodage UTF-8, fins de ligne `\n` | un seul format sur les trois systèmes |
| **TOML 1.0 à l'écriture** (seconde passe) : rien de ce que 1.1 ajoute | tout outil TOML ouvre le fichier (ci-dessus) |
| **Une directive `#:schema` en première ligne** (seconde passe, T-REG-4), chemin relatif au fichier vers le schéma des composants écrit dans le projet (`scene.schema.generate`, §3.19) ; réglage `scene.file.schema_directive` | coloration, complétion et erreurs dans tout éditeur de TOML qui lit la directive (Tombi : https://tombi-toml.github.io/tombi/docs/json-schema, lu par l'étude) ; un commentaire pour les autres |
| **Le temps d'une courbe ou d'une piste en entiers** (ticks) d'une cadence rationnelle écrite à côté (`rate = "24000/1001"`, forme textuelle de `Rate`, `core.md`), jamais en flottant (seconde passe, DEC-181, §3.20) | aucune dérive ; 23,976 et 29,97 images par seconde exacts |
| **Une référence d'asset est une identité** de 32 chiffres hexadécimaux minuscules (`AssetId(u128)` de `t3dd_base`, `core.md` §3.3 ; genre `asset_ref`, `ecs.md` §3.3), **jamais un chemin** (DEC-145, §3.9) | renommer ou déplacer un asset ne casse aucune scène |

**Les commentaires sont gardés.** Un commentaire est rattaché à l'élément qui le suit (objet,
composant, champ) ou à la ligne qu'il termine ; le document le garde et l'écrivain le remet à sa
place. Ce qui n'est pas gardé : les lignes vides et l'alignement, que l'écrivain normalise. Un
commentaire dont l'élément est supprimé part avec lui. C'est mieux que RON, JSON et la plupart
des formats de scène, qui perdent tout commentaire à la réécriture.

**Une scène, un fichier ou plusieurs.** Deux dispositions, même grammaire :

| Disposition | Fichiers | Quand |
|-------------|----------|-------|
| `single` (défaut) | `<nom>.scene.toml` | toute scène tant que l'auteur ne choisit pas autre chose |
| `sharded` | un dossier `<nom>.scene/` : `scene.toml` (en-tête, réglages, inclusions, variantes) et `objects/<xx>.toml`, une **tranche** par valeur d'une fonction fixe de l'identifiant (mélange des 128 bits, modulo le nombre de tranches, puissance de deux écrite dans l'en-tête) | les grosses scènes, sur commande (`scene.layout.set`) ; l'écrivain le propose quand un fichier dépasse `scene.file.shard_warn_bytes` |

La tranche d'un objet ne dépend **que de son identifiant** : le renommer, le déplacer dans la
hiérarchie ou dans le monde ne change pas son fichier (contraire de `OBJ-F30`, CL-29). Une scène
d'un million d'objets en 256 tranches fait des fichiers de l'ordre du mégaoctet (mesuré, Q-SC7 :
602,6 Mo pour 10⁶ objets du jeu du banc, soit environ 2,4 Mo par tranche, calculé), que git et un éditeur
de texte supportent ;
un enregistrement ne réécrit que les tranches modifiées. Un fichier par objet (un million de
fichiers) est écarté (§11). Changer le nombre de tranches réécrit toutes les tranches : c'est une
commande explicite, jamais un effet de bord.

**La lecture : un seul lecteur de valeurs, une couche de syntaxe à elle** (§3.12 ; point 6 du
tour d'accord). Trois étages, dont un seul est propre à la scène :

| Étage | Qui le fournit | Ce qu'il fait |
|-------|----------------|---------------|
| analyseur de base | `toml_parser` 1.1.5, **le même** que celui sur lequel `toml_edit` 0.25.19 est construit (vérifié par la résolution de ses dépendances le 2026-11-17) : la scène et les réglages lisent donc le TOML avec un seul analyseur, aux mêmes règles et aux mêmes positions d'erreur | événements (ouverture de table, clé, valeur, commentaire), chacun avec son empan, sans arbre |
| couche de syntaxe | **la scène** : un lecteur de blocs (`[[object]]`, `[object."<type>@<version>"]`, surcharges) qui traduit les événements de `toml_parser` en **événements de valeur** de `t3dd_reflect` (`ValueEvent` : table, clé, liste, scalaire avec son genre et son empan), **une table de composant** à la fois | découpe en blocs, rattache les commentaires, reconnaît les en-têtes, décode les scalaires (`toml_parser` les décode), pousse les événements de chaque table de composant au lecteur de valeurs |
| lecteur de valeurs | **`ReflectReader`** de `t3dd_reflect` (`ecs.md` §3.14), un lecteur à événements **sans `serde`** : le même que celui des réglages (nourri par l'arbre de `toml_edit`) et des commandes (nourri par `serde_json` au travers d'un adaptateur) | construit la valeur depuis le défaut du type, la remplit champ par champ en une passe, vérifie genres et bornes, rend les erreurs avec le chemin du champ, la plage et l'empan ; un champ inconnu est rendu au **réceptacle** de la scène (mode « garder ») avec son chemin et l'empan de toute sa valeur (§3.6) |

**Pourquoi la scène ne lit pas par `toml_edit` comme les réglages.** `toml_edit` bâtit un
document qui garde toute la forme : c'est ce qu'il faut pour un fichier de réglages, petit, écrit à
la main, où une écriture ne doit changer qu'une ligne. Pour une scène, ce document coûterait
plusieurs fois la taille du fichier en mémoire, et la scène n'en a pas besoin (mesuré, Q-SC3, sur
un fichier de 10⁶ objets de 602,6 Mo : l'arbre de `toml` prend 35,7 fois la taille du fichier ;
`toml_parser` qui lexe tout le document d'un coup, 10,0 fois ; `toml_parser` bloc par bloc,
1,04 fois, texte du fichier compris) : son
écrivain est canonique, il réécrit, il ne retouche pas. Deux couches au-dessus du même
analyseur, donc, chacune à la taille de son fichier.

**Les champs inconnus gardés tels quels.** Quand `ReflectReader` rencontre un champ inconnu en mode
« garder », il saute sa valeur et rend au réceptacle de la scène (`UnknownSink`) le chemin du champ
et l'**empan de toute la valeur** ; la scène découpe ce texte dans son tampon et le garde, l'écrivain
le remet à l'identique (accepté par `ecs.md` §13, `5734fe3`).

**Les blocs anciens** passent d'abord par un arbre de valeurs (`BlockValue`, §3.5), y subissent
leurs pas de migration, puis sont présentés au même `ReflectReader` par un parcours de cet arbre qui
émet les mêmes événements (les empans d'origine sont gardés pour les erreurs). Seuls les blocs à
migrer paient cet arbre.

**Pourquoi des événements et pas `serde`.** `toml_parser` pousse des événements avec leurs empans,
sans arbre ni `serde` ; les donner directement à `ReflectReader` évite une couche de traduction et
toute dépendance de la scène à `serde` (tranché par `ecs.md` §3.14 après le tour d'accord).

**En parallèle, et toujours bloc par bloc.** Le fichier est d'abord découpé en blocs (les lignes
qui commencent par `[[object]]`, avec les commentaires qui les précèdent), par une recherche
vectorisée (`memchr::memmem`, retenue par la règle 7 : 34,6 ms au lieu de 283 ms pour 10⁶ objets),
puis les blocs sont lus en travaux de fond découpés en pas (§3.12), par tranches de
`scene.load.chunk_bytes`. **Un document n'est jamais lexé d'un seul coup**, même petit ou sur un
seul thread : `toml_parser` lexe tout ce qu'on lui donne avant de l'analyser, et la mesure montre
ce que cela coûte (10,0 fois la taille du fichier, contre 1,04 fois bloc par bloc). `toml_parser`,
avec son option `simd` (règle 7), est le seul lecteur : il tient le seuil de la règle 1 (163 Mo/s
dans la forme du moteur, seuil 150), aucun lecteur à nous n'est écrit.

**Une erreur se lit** : fichier, ligne, colonne (calculées depuis l'empan, seulement quand il y a
une erreur), identifiant de l'objet s'il est connu, type et champ, code stable et raison ; un
marqueur de conflit de fusion laissé dans le fichier (`<<<<<<<`) a son propre message. Une erreur
dans un bloc n'empêche pas les autres de se lire (§3.12).

**L'écriture** est canonique et déterministe : mêmes données, mêmes octets, quel que soit l'ordre
des éditions, la machine ou le nombre de workers. Les valeurs passent par **le parcours de la
réflexion** de `t3dd_reflect` (`Reflect::visit`, champ par champ dans l'ordre de déclaration, avec
les noms stables), vers un visiteur de la scène (`ValueVisitor`) qui pose la forme canonique (un champ par ligne, un élément de liste composée par ligne,
nombres de §3.4) ; les clés et les textes sont échappés par `toml_writer` 1.2.0, celui que
`toml` et `toml_edit` emploient (même échappement que les réglages). Elle se fait en travaux de
fond sur un instantané (§3.13).

### 3.5 Versions et migration

**Deux niveaux de version.**

| Version | Où | Qui la pose | Ce qu'elle couvre |
|---------|----|-------------|-------------------|
| du **format** | `format = "t3dd.scene.v1"` en tête | ce design | la grammaire du fichier : clés de l'en-tête, forme des blocs, des surcharges, des inclusions |
| du **type** | `@N` sur chaque bloc de composant | l'auteur du type (`#[reflect(version = N)]`, `ecs.md` §3.14) | le **sens** des champs d'un type et le **genre** des champs existants ; un champ ajouté ou retiré ne la change pas (ci-dessous, « Ce qui demande une version ») |

**Une migration est une suite de pas déclarés.** Un pas monte un type de la version `n` à `n + 1`.
Il est déclaré par le module qui possède le type, à son étape `declare`, comme une donnée
statique :

```rust
// in the module that owns physics.rigid_body (sketch)
scene_migrations! {
    "physics.rigid_body": 2 => 3, "mass is now in kilograms, was in grams",
        ops: [ScaleNumber { field: "mass", factor: 0.001 }],
        fixture: (r#"mass = 2000.0"#, r#"mass = 2.0"#);
    "physics.rigid_body": 3 => 4, "friction split into static and dynamic",
        run: split_friction,                                   // fn(&mut BlockValue) -> Result<(), MigrationError>
        fixture: (r#"friction = 0.5"#, "static_friction = 0.5\ndynamic_friction = 0.5");
}
```

| Forme d'un pas | Exemples | Ce qu'elle reçoit |
|----------------|----------|-------------------|
| **opérations déclarées** (données) | renommer un champ, retirer un champ (gardé comme inconnu si `keep = true`), **ajouter un champ avec une valeur écrite dans le pas**, changer d'unité par un facteur, renommer une valeur d'énumération | la valeur du bloc, en arbre de valeurs (`BlockValue` : tables ordonnées, listes, scalaires avec leur texte d'origine) |
| **fonction pure** | ce qu'aucune opération ne dit | la même valeur ; aucun accès au monde, au disque, à l'horloge |
| **pas d'objet** | répartir un composant en deux, en fusionner deux | la valeur de tous les blocs d'un objet ; rare, déclaré comme tel |

Les pas opèrent sur la **valeur du bloc avant qu'elle ne devienne le type Rust**, parce que la
forme ancienne n'existe plus dans le code. C'est ce qui permet d'écrire une migration sans garder
l'ancien type, et sans branche dans la lecture du type actuel (contraire de `OBJ-F26`).

**Rejouable et testé.** Un pas est une fonction pure de la valeur : le même bloc donne le même
résultat. Chaque pas porte son **exemple avant et après** ; le test
`every_migration_step_has_a_fixture` parcourt tous les pas déclarés par les modules présents et
échoue s'il en manque un, ou si l'exemple ne donne pas le résultat écrit. La chaîne entière d'un
type (de sa plus vieille version encore lue à la version courante) est rejouée sur l'exemple de
chaque pas (EX-22). Les pas de la **version du format** vivent dans `t3dd_scene`, avec leurs
exemples.

**Ce qui se passe à la lecture.**

| Cas | Ce qui est fait | Signalé |
|-----|-----------------|---------|
| bloc à la version courante | lu | — |
| bloc plus ancien, chaîne de pas complète | pas appliqués en mémoire, puis lu ; le fichier n'est **pas** réécrit à l'ouverture | `scene.describe` : par type, versions trouvées et pas en attente ; l'enregistrement suivant écrit la version courante, et le diff le montre |
| bloc plus ancien, un pas manque | bloc **gardé tel quel**, non projeté, en lecture seule | `scene.migration_missing` (type, version lue, version du code, fichier, ligne) |
| bloc **plus récent** que le code (un coéquipier a un moteur plus récent) | bloc gardé tel quel, non projeté, en lecture seule ; le reste du document s'ouvre et s'édite | `scene.type_version_too_new` |
| **format** plus récent que le moteur | le document ne s'ouvre pas : la grammaire elle-même peut avoir changé | `scene.format_too_new`, avec la version lue et celle du moteur ; aucun fichier n'est jamais réécrit par un moteur plus ancien |
| nom de type inconnu mais alias connu | résolu par l'alias, écrit sous le nouveau nom à l'enregistrement | `scene.describe` le liste comme renommage en attente |

Unreal refuse un document entier dès qu'un domaine est plus récent (`OBJ-F27`) ; ici seul le
bloc l'est, et il n'est jamais détruit.

**Migrer en lot.** `scene.migrate {paths, dry_run}` ouvre, migre et enregistre une liste de
documents (classe `persist`), et rend par document les pas appliqués, les blocs gardés et ce qui
reste à faire ; l'essai à blanc rend ce plan sans rien écrire.

**Ce qui demande une version, et ce qui n'en demande pas.** L'auteur d'un jeu ajoute des champs à
ses composants plusieurs fois par jour en mettant son jeu au point. Lui demander à chaque fois une
version, un pas et son exemple serait le prix de la règle des valeurs gravées (§3.7) ; ce design
le retire, sans retirer la règle : **seul ce que la lecture ne peut pas deviner demande une
version**.

| Changement d'un type | Version et pas ? | Ce que fait la lecture d'un bloc ancien | Signalé | Gestes de l'auteur (première passe → maintenant) |
|----------------------|:---:|------------------------------------------|---------|-------------------------------|
| **ajouter un champ** (avec son défaut, comme tout champ) | non | le champ absent reçoit le **défaut actuel du type**, le bloc est noté « rempli » ; l'enregistrement suivant **écrit** la valeur : elle est alors gravée | `scene.field_filled` (type, champ, valeur prise, nombre de blocs), une fois par document ; `scene.describe` le liste tant que le document n'est pas enregistré | 4 (champ, version, pas, exemple) → **1** (le champ) |
| ajouter un champ `Option` | non | absent = aucune valeur, comme toujours | — | 4 → **1** |
| **retirer un champ** | non | l'ancienne valeur devient un champ inconnu, gardé tel quel et réécrit (§3.6) ; elle ne se perd que par `scene.migrate {drop_unknown_fields}`, l'ancien fichier restant dans les copies de secours (§3.13) | `scene.field_unknown` | 3 → **1** (plus 1, facultatif, pour effacer) |
| ajouter une variante d'énumération | non | rien | — | 4 → **1** |
| renommer un champ, un type, une variante | non | l'alias (`#[reflect(alias)]`) le résout | renommage en attente (`scene.describe`) | 3 → **2** (le nom, l'alias) |
| changer le **genre** d'un champ existant (`f32` devient une énumération), son **unité**, son **sens** ; répartir un composant | **oui** : version et pas, avec son exemple | les pas de migration | pas en attente | 4 → **4**, et c'est voulu : le moteur ne peut pas deviner la conversion |

**Ce que cela garantit encore.** Une valeur que le document a écrite ne change jamais par un
défaut (EX-24 tient). La seule fenêtre où un défaut agit encore sur un document est celle qui va
de l'ajout du champ au premier enregistrement du document par un moteur qui le connaît : si
l'auteur change le défaut **pendant** cette fenêtre, un document pas encore réenregistré prend le
nouveau défaut. Ce n'est jamais silencieux : chaque ouverture le dit (`scene.field_filled`, avec la
valeur prise). Et la fenêtre se ferme par un geste : `scene.migrate {grave_filled: true}` sur le
projet écrit toutes les valeurs remplies ; `scene.validate {deny: ["filled"]}` la fait exiger par
la vérification du projet avant une livraison, et le cook de P4 grave de toute façon (le format cuit
porte toutes les valeurs, §3.17).

**Ce que cela demande à `ecs.md`, et sa réponse.** Son contrôle de compilation (« une empreinte de forme qui
change sans que la version change est refusée », son §3.14) se resserre sur ce qui est dangereux :
il refuse un champ **existant** (par son nom ou un alias) dont le **genre** change sans que la
version change ; un champ ajouté ou retiré passe sans version. **Accepté** (`ecs.md` §3.14 et §13,
`5734fe3`).

Pourquoi pas les deux autres formes proposées : un pas **écrit par l'outil** à partir de la
différence de forme écrirait du Rust dans le code de l'auteur et monterait une version à chaque
champ (des centaines de versions et de pas par type en un projet) ; un état « en mise au point »
pendant lequel le défaut est pris, refusé à la livraison, ne fait que **reporter** les quatre
gestes au moment de livrer, où ils s'accumulent. Les deux sont en §11.

### 3.6 Ce que le code ne connaît pas

| Donnée | Gardée | Projetée | Éditable | Signalée |
|--------|--------|----------|----------|----------|
| composant d'un **module absent** (le préfixe `module.` du nom stable désigne un module de l'annuaire que le projet ne prend pas) | le bloc, **octet pour octet**, commentaires compris | non : le monde ne stocke pas ce qu'il ne connaît pas (`ecs.md` §3.2) | non (lecture seule) ; supprimer l'objet le supprime avec lui | `scene.module_missing {document, module, types, count}`, une fois par document et par module (`core.md` §3.10) ; `project.module.suggest` le liste |
| composant d'un module **inconnu de l'annuaire** (moteur plus récent, module d'un tiers) | idem | non | non | `scene.type_unknown` |
| type **retiré** par un module présent (déclaré retiré, ou simplement absent) | idem | non | non, sauf le retirer (`scene.component.remove`) | `scene.type_retired`, avec la raison si le module l'a déclarée ; dans un document ouvert, `scene.component.remove` le retire comme un pas annulable ; sur des fichiers, `scene.migrate {drop_retired}` le retire (`persist` : l'ancien fichier reste dans les copies de secours, §3.13) |
| **champ inconnu** d'un type connu | la ligne, rattachée au bloc, réécrite après les champs connus dans son ordre d'origine | le reste du composant oui | le reste oui | `scene.field_unknown` |
| **valeur invalide** (hors bornes, mauvais genre ; un champ absent, lui, est rempli par son défaut, §3.5) | le bloc tel quel | non (le composant n'est pas projeté, l'objet l'est) | en remplaçant la valeur par commande | `scene.value_invalid` (fichier, ligne, champ, plage admise) |
| réglage de scène d'un module absent | la ligne de la table | non | non | `scene.setting_unknown` (§3.16) |

**Quand le module revient** (le projet le reprend et reconstruit) : à la prochaine ouverture,
les blocs gardés sont relus avec leur type, les migrations s'appliquent, et ils sont projetés
comme les autres. Rien n'a été perdu entre-temps, même si le document a été édité et enregistré
plusieurs fois sans le module. Un module pris mais éteint, lui, a ses types déclarés : ses
composants sont connus, gardés dans le document et dans le monde (`ecs.md` §3.2, rôle
`authored`).

**En mode jeu**, rien n'est gardé (rien ne sera réécrit) : les mêmes signalements partent, une
fois par scène chargée.

### 3.7 Les valeurs sont gravées, pas héritées

**Règle.** Le fichier écrit **tous** les champs enregistrés (`saved`) des composants de rôle
`authored`, même ceux qui valent le défaut du type. Le défaut d'un type ne sert qu'à **créer**
un composant (`scene.component.add` sans valeur) ; ensuite la valeur est celle du document.

| Ce qui change | Effet sur les documents existants | Ce que voit l'auteur |
|---------------|-----------------------------------|----------------------|
| le défaut d'un champ dans le code | **aucun** : la valeur écrite reste | rien à voir : le sens n'a pas changé (EX-24) |
| un champ ajouté au type | les documents anciens reçoivent le défaut à la lecture, puis il est écrit au prochain enregistrement : gravé dès lors (§3.5, « Ce qui demande une version ») | `scene.field_filled` à chaque ouverture tant que le document n'est pas réenregistré ; le diff de l'enregistrement suivant montre le champ ajouté |
| un champ retiré | l'ancienne valeur est gardée comme champ inconnu, réécrite telle quelle | `scene.field_unknown` |

Pourquoi : Unreal, Godot et USD n'écrivent que ce qui diffère d'un défaut ou d'une valeur de
repli ; un changement de défaut change alors en silence tous les documents où la valeur n'était
pas écrite, et un choix de l'auteur égal au défaut n'est pas gardé (`OBJ-F25`, CL-21). Une valeur
qui doit suivre une source commune passe par une **composition** (§3.9), où ce qui suit la
source et ce que l'auteur a fixé sont explicites.

Le prix : un fichier plus long (chaque champ écrit). Le banc préparatoire a mesuré la taille de la
forme entière (Q-SC7 : 602,6 Mo pour 10⁶ objets, 9,8 % de plus que le même contenu en JSON Lines),
pas la part des valeurs égales au défaut, que son jeu de données ne distingue pas : elle se lira
sur `bench/scene-document` (B4). Il est stable, puisque l'écrivain est canonique : écrire tous les
champs n'ajoute aucune ligne de diff aux enregistrements suivants.

### 3.8 Les identités

**L'identité d'un objet est un `StableId` de 128 bits** (`core.md` §3.3), écrite dans son bloc.
Elle ne dépend ni du nom, ni du parent, ni du fichier, ni de la tranche. Deux familles, que l'on
distingue par un bit (le bit de poids fort de la part de session vaut 0 pour une graine tirée ;
tranché au point 13 du tour d'accord, `core.md` l'écrit) :

| Famille | Forme | Qui la crée | Quand |
|---------|-------|-------------|-------|
| **tirée** | 64 bits de graine de session, 64 bits de rang | la source d'identifiants du **contexte de commande** (`commandes.md` §3.8.3) : celle de la session, ou celle du script en cours de rejeu | à la création d'un objet par commande (`scene.object.create`, copie, détachement d'une instance) ; jamais à la lecture, jamais dans une frame |
| **dérivée** | empreinte de 128 bits (BLAKE3 de `core.md`, `ContentHash`) de la chaîne des identifiants d'instance et de l'identifiant d'origine, bit de poids fort à 1 | la projection et la résolution d'une composition (§3.9) | à chaque projection ; jamais écrite dans un fichier source ; même valeur sur toutes les machines, sans échange |

**Pourquoi la graine est celle de la session, pas celle du document.** Deux personnes qui
partent du même commit et créent chacune des objets dans le même document doivent obtenir des
identifiants différents : une graine et un compteur rangés dans le document leur donneraient les
mêmes. La graine de session est tirée par la façade au démarrage (`core.md` ; 63 bits d'entropie
une fois le bit de famille réservé), ou fixée par `id.session_seed` ; deux sessions données ont
une chance sur 2⁶³ de tirer la même graine (et une collision serait détectée, ci-dessous). Rien ne
passe par l'horloge.

**État restaurable, rejeu identique.** Le module ne garde aucune source à lui : il prend
celle que le contexte de commande lui donne (`EditCtx`, accepté par `commandes.md` §3.8.1). Un pas d'annulation garde les identifiants qu'il a tirés ; **refaire** les
réutilise au lieu d'en tirer de neufs. Rejouer un script depuis le même document, avec sa graine
et son rang de départ, redonne les mêmes identifiants (`frame.md` §3.11).

**Formes textuelles** (pour le fichier, les commandes et `ObjectRef`, que `commandes.md` attend) :

| Forme | Exemple | Sens |
|-------|---------|------|
| identifiant stable | `1f2c4a1b7e3d5f60-000000000000002a` | 16 chiffres hexadécimaux minuscules, un tiret, 16 chiffres : 33 caractères, triables comme du texte (point 13 du tour d'accord) |
| chemin | `/Level/Props/Crate` | depuis la racine du document visé (argument `document` ; à défaut, le seul document ouvert en édition sur la piste de l'enveloppe, sinon `scene.document_required`, §9) ; segments séparés par `/` ; `\/` et `\\` échappent un `/` et un `\` dans un nom |
| poignée de session | `17v3` | `EntityHandle` de `ecs.md` ; valable le temps du processus ; périmée, rend `stale_reference` |

Un `ObjectRef` accepte les trois ; un résultat rend toujours l'identifiant **et** le chemin
**et** la poignée de l'entité projetée dans le monde visé, quand elle existe. Un chemin qui
désigne plusieurs objets rend `scene.ambiguous_path` avec la liste de leurs identifiants.

**Noms et chemins.** Le nom est un champ de l'objet. Deux frères peuvent porter le même nom (une
fusion peut en produire, et on ne refuse pas d'ouvrir un document pour cela) ; une création par
commande, elle, reçoit un nom libre parmi ses frères (« Crate 2 ») quand
`scene.names.auto_unique` est vrai. Le chemin est **calculé** à la demande (EX-14), jamais stocké.

**L'ordre des frères** est une clé d'ordre par enfant (`order`), un texte comparé
lexicographiquement sur l'alphabet `0-9A-Za-z` : insérer entre deux frères choisit une clé
entre les leurs, sans renuméroter personne (indexation fractionnaire, §8). Deux insertions
concurrentes au même endroit peuvent recevoir la même clé : l'égalité se départage par
l'identifiant, l'ordre reste total et identique partout.

**Après une fusion par git, une copie, une erreur de manipulation.**

| Situation | Détection | Ce qui est fait | Ce que voit l'auteur |
|-----------|-----------|-----------------|----------------------|
| deux auteurs ont créé des objets en même temps | git | rien : graines différentes, identifiants différents ; leurs blocs tombent sous leur parent, dans l'ordre de la hiérarchie, en général à des endroits différents du fichier, mais deux objets neufs qui s'insèrent au même endroit (même parent, clés voisines) donnent à git un conflit d'insertion (deux blocs entiers, sans perte, à garder tous les deux) | le plus souvent une fusion propre : mesuré (Q-SC5, règle 5, §12), 950 essais sur 1 000 propres et exacts, 50 en conflit, aucune fusion propre mais fausse ; sinon un conflit d'insertion, que l'ouverture nomme (`scene.parse_failed`) |
| deux auteurs ont changé le même champ du même objet | git, puis le pilote (§3.19) | conflit réel : avec le pilote, le fichier reste **valide**, garde la valeur de « notre » côté et range le conflit dans une table `[[merge_conflict]]` du document (base, nôtre, leur) ; git voit le fichier en conflit tant qu'on ne l'a pas réglé | `scene.conflicts_present` à l'ouverture ; `scene.conflict.list`, `scene.conflict.set` ; sans le pilote, le marqueur de git |
| deux auteurs ont changé **deux champs voisins** du même composant (la position et la rotation d'un même objet) | git, puis **le pilote de fusion du moteur** (DEC-143, §3.19) | git seul voit deux lignes voisines changées et rend un conflit dans 1 000 essais sur 1 000 (Q-SC5, règle 5, §12), bien que les deux changements ne se gênent pas ; le pilote, que `project.vcs.generate` branche dans git, fusionne par identité, composant et champ : les deux changements passent, sans marque | une fusion propre ; sans le pilote (un clone sans le moteur), git retombe sur sa fusion de texte : le marqueur, que `scene.parse_failed` nomme à l'ouverture |
| un même identifiant apparaît deux fois dans un document (copie de texte, fusion mal faite) | à l'ouverture | les deux blocs sont gardés ; le premier est projeté ; les deux sont en lecture seule | `scene.object_id_duplicate` avec les deux lignes ; `scene.identity.set {object, occurrence: 2, new: "draw"}` donne une identité neuve à l'un, comme un pas annulable |
| une référence (parent, champ de genre `entity_ref`, lien vers un autre document, cible de surcharge) désigne un objet absent | à l'ouverture et après chaque édition qui retire un objet | la valeur (l'identifiant) est **gardée** telle quelle ; projetée comme une référence pendante (`EntityHandle` sentinelle qui rend toujours `Stale`, ou `None` pour une `Option`) ; un objet dont le parent manque est projeté à la racine | `scene.reference_dangling` (objet, type, champ, identifiant visé) ; une restauration ou une fusion qui ramène la cible répare le lien sans rien faire |
| un fichier de scène copié à la main (deux documents de même identité, mêmes objets) | index des documents (§3.10) | les deux s'ouvrent ; aucune projection commune ne mélange leurs entités (ci-dessous) | `scene.document_id_duplicate` avec les deux chemins ; `scene.identity.set {document, scope: "document"}` donne au document et à tous ses objets des identités neuves, références internes remappées |
| copie d'objets dans l'éditeur | — | identités neuves tirées ; les références **internes** à la copie sont remappées vers les copies, les références vers l'extérieur restent | EX-28 |

**Identité dans le monde.** Une entité projetée porte `StableIdentity` (`ecs.md` §3.3) : l'identité
de l'objet pour un objet propre au document, l'identité dérivée pour un objet d'instance. Si un
monde reçoit une identité déjà présente (deux copies d'un document chargées ensemble),
la projection ne remplace rien : elle donne à la seconde entité l'identité dérivée de
(chargement, objet) et le signale (`scene.identity_collision`) : l'index rend une erreur au lieu de
remplacer (`IdentityTaken`, `ecs.md` §3.3). L'identité réseau (P9) dérive de `StableIdentity`, donc
la même sur toutes les machines (`ecs.md` §3.13).

### 3.9 Les compositions

**Un seul mécanisme, au lieu de quatre** (`OBJ-F32`). Tout document de scène peut servir de
**composition** ; un objet d'un autre document peut en être une **instance**. Une variante, une
composition imbriquée, un niveau réutilisé, un assemblage d'objets : tout s'exprime avec les
mêmes trois notions.

| Notion | Ce que c'est | Dans le fichier |
|--------|--------------|-----------------|
| **instance** | un objet qui porte `instance_of = { document, path }` ; projeté, il devient une entité (sa propre transformation) dont les objets racines de la composition sont les enfants | clés de l'objet |
| **surcharge** | un écart **posé par l'auteur** sur un objet de la composition, vu depuis l'instance : changer un champ, ajouter ou retirer un composant, ajouter un objet (enfant d'un objet de la composition), retirer un objet (et son sous-arbre), changer un parent | un bloc `[[object.override]]` par écart : `target` (chaîne d'identifiants, §ci-dessous), `component`, `field`, et `value`, `add`, `remove` ou `parent` |
| **variante** | un ensemble nommé de surcharges déclaré **dans la composition** (`[[variant]]`, `name`, puis ses `[[variant.override]]`) ; une instance en choisit une par `variant = "…"` | en tête de la composition |

Ordre d'application, du plus faible au plus fort : la composition, puis la variante choisie, puis
les surcharges de l'instance. Un **document dérivé** d'un autre (une variante de document, au
sens de « même tour, mais en ruine, comme document à part ») est simplement un document dont un
objet racine est une instance de la base : aucune notion de plus.

**Une surcharge est explicite et gardée, même égale à la source.** Mettre une valeur égale à la
source n'efface pas la surcharge : l'auteur a **fixé** la valeur, et elle ne suivra plus la
source. Retirer une surcharge se fait par commande (`scene.override.remove`), qui la rend à la
source. Unreal écarte une surcharge égale à son parent et ne sait pas « fixer » une valeur
(`OBJ-F33`, B.5.g de la spec) ; USD distingue les opinions, mais sans liste d'orphelines.

**L'identité d'un objet dans une instance.** Un objet de la composition a son identité
d'**origine** (celle de son bloc dans le document source). Vu depuis l'instance `I`, il a
l'identité **dérivée** `derive(I, origine)` ; dans une instance imbriquée `I → J`, `derive(I, J,
origine)`. La cible d'une surcharge s'écrit par la chaîne des **identifiants d'origine** depuis
l'instance qui porte la surcharge : `"<J>/<origine>"` pour un objet d'une instance imbriquée.
Conséquences :

- une surcharge et une référence vers un objet d'instance survivent au renommage et au
  déplacement de l'objet dans la source (ses identifiants ne changent pas) ;
- dupliquer l'instance donne une identité neuve à la copie, donc des identités dérivées neuves
  pour son contenu ; ses surcharges, écrites en identifiants d'origine, restent valables ;
- on surcharge **à toute profondeur** depuis l'instance extérieure (Unreal : un niveau
  d'imbrication à la fois, `OBJ-F33`).

**Quand la source change.**

| Changement dans la source | Ce que deviennent les instances |
|---------------------------|---------------------------------|
| un objet ajouté | il apparaît dans chaque instance, à sa place |
| un objet **retiré** | il disparaît des instances ; les surcharges qui le visaient deviennent **orphelines** : **gardées** dans le document de l'instance, non appliquées, listées (`scene.override.list {orphaned: true}`, `scene.instance.get`), annoncées (`scene.overrides_orphaned`). Elles se réappliquent si l'objet revient (annulation dans la source, fusion). Les retirer est une commande (`scene.override.remove {orphaned: true}`), annulable |
| un objet renommé, déplacé, réordonné | rien ne casse : les surcharges visent des identifiants |
| un type renommé | l'alias le résout (§3.5) |
| un type monté de version | la valeur d'une surcharge porte la version du type (`component = "render.mesh_ref@4"`) ; les mêmes pas de migration la montent ; un champ qui n'existe plus rend la surcharge orpheline (gardée, listée) |
| une valeur que l'instance a fixée change dans la source | l'instance garde sa valeur (c'est le sens de « fixée ») |
| le document source disparaît ou ne s'ouvre pas | l'instance est projetée vide (une entité seule, à sa place) ; ses surcharges sont gardées ; `scene.document_not_found` ou l'erreur d'ouverture de la source |

Unreal élague en silence les surcharges d'un objet retiré de la source, et retire avec une seule
ligne de journal celles d'un composant hérité supprimé (CL-25, CL-28) ; rien de cela n'existe ici.

**Détacher** une instance (`scene.instance.set {detach: true}`) remplace l'instance par une copie
de ses objets, surcharges appliquées, avec des identités tirées neuves : c'est un pas annulable,
et la seule façon de couper le lien (Q-18).

**Cycles.** Une composition qui s'instancierait elle-même, directement ou par une chaîne, est
refusée : à l'ouverture (parcours en profondeur du graphe des documents, O(liens)), et par la
commande qui la créerait (`scene.composition_cycle`, avec la chaîne). La profondeur d'imbrication
est bornée par `scene.composition.max_depth`.

**Ce que cela coûte, et quand.**

| Moment | Coût |
|--------|------|
| à l'édition | chaque document source est ouvert **une fois** et partagé par toutes ses instances : mémoire O(source), pas O(instances × source) (EX-27 ; contraire de `OBJ-F34`) ; la résolution d'une instance coûte O(objets de la source + surcharges) ; changer la source reprojette les instances ouvertes, O(instances × objets touchés) |
| à la projection | chaque objet d'instance devient une vraie entité (le monde n'a pas d'entités virtuelles) ; les identités dérivées coûtent une empreinte par objet `[à mesurer : bench/scene-document, B3]` |
| à la cuisson (P4) | une fois : la forme résolue est aplatie (§3.17) ; le format cuit peut garder « composition cuite + surcharges » pour les compositions très instanciées, choix de P4 |
| au chargement en jeu (source, P1 à P3) | la résolution se fait au décodage, en tâches de service |

### 3.10 Plusieurs documents

**Une session tient plusieurs documents ouverts**, chacun avec son identité (`DocumentKey` : le
`StableId` de son en-tête), sa poignée de session (`DocumentId`), son chemin, sa révision, son
historique. Les sources de compositions ouvertes pour une instance sont des documents comme les
autres (ouverts en lecture, sans projection propre, comptés) : un niveau qui instancie mille
compositions différentes tient mille documents ouverts. Le catalogue n'a donc **pas de plafond
fixe** : `scene.documents.capacity` est la place réservée à l'allumage du module (aucune
allocation tant qu'elle suffit) ; au-delà, la table **double**, au nœud S2, hors de toute étape, et
c'est dit (`scene.catalog_grown`, avec la nouvelle capacité). La seule limite est
`scene.documents.limit`, une borne de sûreté contre une composition qui s'ouvrirait sans fin : au-delà,
`scene.open` (ou la résolution qui ouvre une source) rend `scene.too_many_documents` avec le compte
et la chaîne qui y mène, et rien n'est ouvert à moitié.

**Trouver un document par son identité.** Un lien (`instance_of`, `[[include]]`, champ de lien vers
un objet d'un autre document) porte l'identité du document **et** un chemin, qui n'est qu'une
indication. La résolution passe par l'**index des documents** du projet (identité → chemin),
bâti par une tâche de service qui lit l'en-tête de chaque fichier `*.scene.toml` sous les dossiers
de `scene.index.roots`, sans lire les objets. Si l'index ne connaît pas l'identité, l'indication
est essayée, et l'en-tête du fichier doit porter la bonne identité. Renommer ou déplacer un
fichier ne casse donc aucun lien (EX-29) et ne laisse aucun objet de redirection (contraire de
`OBJ-F29`, `AST-F6`) ; les indications périmées sont rafraîchies au prochain enregistrement du
document qui les porte. En P4, le registre d'assets remplace cet index derrière la même interface
(`DocumentResolver`) : une exigence transmise à `assets.md` (P4, §13 « Attendu des designs à
venir »), qui n'existe pas encore.

**Trois sortes de liens.**

| Lien | Sens | Projection |
|------|------|------------|
| `[[include]]` | le document en **inclut** un autre : ses objets font partie du même monde, sans transformation ni surcharge ; chacun garde son fichier, son historique, ses auteurs | les objets des deux documents dans le même monde ; les réglages de scène sont ceux du document racine seul (§3.16) |
| `instance_of` | composition (§3.9) | expansion avec identités dérivées |
| champ de lien vers un objet d'un autre document | une donnée de jeu (une porte qui mène au point d'arrivée d'une autre scène) : `ObjectLink { document, object }`, valeur de 32 octets, type de `t3dd_ecs` (module `identity`, genre de réflexion `object_link`, `ecs.md` §3.3) | résolu quand le document visé est chargé (`world.find_stable`) ; sinon état « non chargé » explicite (EX-9 de `core-modele-objet`) |
| **champ de lien vers un asset** (seconde passe, DEC-145, T-IO-3) | un maillage, une matière, un clip : `AssetRef(AssetId)`, 16 octets, genre `asset_ref` (`ecs.md` §3.3) ; le fichier écrit **l'identité de 128 bits, jamais un chemin** ; un chemin trouvé à la place (un fichier écrit à la main) est refusé à l'ouverture (`scene.asset_path_refused`, avec la ligne), gardé tel quel et non projeté ; l'identité vient du fichier d'accompagnement de l'asset, dont la forme est arrêtée avec l'architecte de P4 (`assets.md`, demande écrite au §13 « Attendu des designs à venir ») | la valeur est projetée telle quelle ; la poignée de session (`AssetHandle`) est posée par P4 ; sans registre d'assets (P1), l'asset est « non chargé », dit, jamais une erreur |

**Les grands mondes** (`monde.md`, P6) : ce design ne conçoit pas les cellules ; il leur prépare
quatre choses.

1. **Lecture sélective** : le lecteur ne décode que les types demandés et saute les autres blocs
   sans les décoder ; lire les placements et la partition d'un million d'objets coûte la lecture
   de ces seuls blocs (le « descripteur léger » de `monde` EX-2).
2. **Tranches par identifiant** (§3.4) : des fichiers stables quand les objets bougent, lisibles
   un par un.
3. **Inclusions** : plusieurs auteurs sur plusieurs parties d'un même monde, chacun dans son
   document.
4. **Document partiel** : le modèle du document sait qu'une tranche n'est pas chargée ; éditer un
   objet d'une tranche absente la charge d'abord. Le calendrier (quelles tranches, quand) est à
   P6, avec la question « éditer un monde plus grand que ce qui est chargé » de `docs/plan/ETAT.md`.

La disposition des sources (tranches par identifiant) et celle du monde cuit (cellules par
position) sont **indépendantes** : un objet qui bouge change de cellule à la cuisson, jamais de
fichier source.

**Découper par zone avant de découper par hachage** (seconde passe, `etude-equipe.md` §3.5, §4
point 3). Les tranches éparpillent des objets voisins dans 256 fichiers : bon pour la taille et la
vitesse, mauvais pour savoir qui possède quoi (aucune règle de revue par dossier, aucun verrou par
zone). La règle d'usage, écrite dans la page du format (`docs/manual/scene-format.md`) et dans le
message de `scene.file.shard_warn_bytes` : **une scène par zone de travail** (la ville, le donjon,
l'éclairage, les PNJ), assemblées par `[[include]]`, pour le travail humain ; **les tranches pour
les données denses générées**. Deux zones incluses n'ont pas de conflit d'identités : chaque objet
garde son identité tirée, et deux documents de même identité sont signalés (§3.8).

**Pas d'index de cases dans le document** (seconde passe, `etude-pnj-navigation.md` §8). La
perception, l'évitement, la pertinence du réseau et la physique lisent **un seul** index de cases,
qui vit dans le monde : les groupes d'un composant de case que P6 déclare (`ecs.md` §3.19). Le
document n'en écrit aucun : une case se calcule de la position, et la mettre dans le fichier ferait
changer un objet de bloc chaque fois qu'il bouge.

### 3.11 La projection

**Une cible de projection** est un monde de l'ECS (une piste de `frame.md`) et une **carte**
objet → entité (un `EntityHandle` par objet, 8 octets). Un document peut avoir plusieurs cibles :
le monde d'édition de l'éditeur, un aperçu, une partie en cours dans l'éditeur, des vignettes.
Chacune a sa carte ; aucune ne connaît les autres.

**La projection initiale** (ouverture, ajout d'une cible) :

1. résoudre les compositions et les inclusions (§3.9, §3.10) en une suite d'enregistrements à
   plat : identité, parent, rang d'ordre, nom, valeurs des composants connus et valides ;
2. réserver les `EntityHandle` de tous les objets par `World::reserve_entities(out)` (`ecs.md`
   §3.3, `15dd586` : l'appelant fournit la tranche à remplir, aucune allocation dans le monde), au
   nœud S4 « projection de scène » du lot de service de la piste cible (`frame.md` §3.8), le seul
   endroit où le chargeur tient le monde ; **par tranches** : chaque passage au nœud S4 réserve au
   plus ce que son budget permet (12 octets écrits par entité ; le compte d'une tranche suit la
   durée mesurée de la précédente, contrôlée entre deux tranches de `scene.load.reserve_chunk`
   entités), et le reste au passage suivant ; la tranche de handles est un tampon que le travail
   de fond possède et rend (capacité gardée d'un chargement à l'autre). Les handles sont de vrais
   `EntityHandle`, connus d'avance, dans un ordre qui ne dépend que de la table (le même à chaque
   partie) ;
3. dès qu'une tranche de handles est réservée, le travail de fond remplit, **hors de la frame**, les
   champs `entity_ref` et `ParentLink` des objets de cette tranche vers n'importe quel objet déjà
   réservé ; un objet dont la cible n'est pas encore réservée attend la tranche suivante (les
   tranches suivent l'ordre « parents d'abord », donc un parent est toujours réservé avant ses
   enfants ; seules les références croisées entre champs `entity_ref` attendent) ; réservation et
   remplissage avancent ainsi **en même temps**, une tranche d'écart ;
4. ranger les enregistrements par archétype, en **groupes** : un objet et son sous-arbre, ou un
   ensemble déclaré, jamais coupés ; parents avant enfants (profondeur croissante) ;
5. remplir les colonnes des `CreationBatch` depuis les colonnes typées du document (une copie par
   colonne, pas par valeur) ;
6. appliquer dans le **lot de service** de la piste cible, au nœud S4 (`frame.md` §3.8 ; point 2 du
   tour d'accord) : `apply_pending(track, &mut World, budget)`, sous
   `ecs.apply.batch_budget_fraction` du pas nominal (0,125, `ecs.md`), borné par ce qui reste du
   budget du lot (`frame.service.budget_fraction`, un quart du pas), groupe par groupe (§3.12).

**Pourquoi réserver d'avance.** `ecs.md` (`15dd586`) ne garde que cette forme ; la première
(`5734fe3`) en offrait une seconde, des références notées dans le lot et écrites à l'application,
que ce design avait déjà écartée : elle coûtait une **écriture réfléchie par référence**, à
l'application, au moins une par objet qui a un parent (10⁶ objets : 10⁶ écritures de plus dans les
tranches que la piste paie à chaque pas, D13). La réservation ne coûte que 12 octets écrits par
entité au nœud S4, découpés en tranches sous budget, et un délai : un lot de service de la piste
entre la première tranche réservée et le premier remplissage, **une fois par chargement**, puisque
les tranches suivantes se recouvrent avec le remplissage. Le délai est compté dans B9 (ouvrir face à
Unreal) `[à mesurer : bench/cmp-scene-files, B9]`. Un chargement annulé rend ses réservations
restantes (génération avancée, `ecs.md` §3.3). Une édition qui crée des objets à la frontière
réserve dans la même frontière, dans la tranche de son tampon d'édition (capacité gardée) ; une piste
qui reçoit un **paquet** (§3.15) réserve elle-même, à sa frontière ou à son nœud S4.

Chaque entité reçoit : les composants `authored` connus de l'objet ; `StableIdentity` ; `Name`
si l'objet a un nom ; `ParentLink` si l'objet a un parent ; son `Placement` (le monde calcule
`GlobalPlacement` et `HierarchyLinks`, `ecs.md` §3.12). Rien de ce que l'ECS dérive n'est écrit
par la scène.

**La projection incrémentale** (une édition, D16). Une commande `scene.*` produit un **ensemble de
changements** (§3.14) : objets créés ou retirés, composants ajoutés, retirés ou changés (champ
par champ), parents, noms, surcharges, instances. La projection le traduit en opérations
minimales, pour chaque cible : un champ changé devient une écriture de ce seul composant
(`insert_reflected`), qui marque la ligne changée dans l'ECS et ne réveille que les systèmes qui
la lisent ; un objet créé, une création ; une surcharge changée, l'écriture sur la seule entité
dérivée qu'elle vise ; une source de composition changée, les seules entités dérivées des objets
touchés, dans chaque instance. Coût : O(changements), jamais O(document) (Trillion3D compare
toutes les entrées de sa projection à chaque synchronisation, étude §5).

**Où et quand chaque monde reçoit sa projection** (détail en §3.15) : le monde de la **piste
d'édition** du document la reçoit dans la frontière même de la commande, tant que le budget de
la frontière le permet, et le reste dans le lot de service suivant de cette piste ; chaque **autre
monde cible** la reçoit sous forme d'un **paquet de changements** déposé dans sa file, appliqué à
sa propre frontière (ou à son lot de service s'il est gros). Le document, lui, est à jour dès la
frontière de la piste d'édition : une lecture `scene.*` voit toujours la dernière révision.
L'événement `scene.projected {document, world, revision}` dit quand un monde la reflète.

**Du monde vers le document : jamais implicitement.**

| Cas | Ce qui se passe |
|-----|-----------------|
| la simulation déplace un objet dans un monde projeté | le document n'est pas touché ; `scene.projection.diff {document, world}` liste les champs `authored` qui diffèrent |
| un glisser dans la vue 3D (P3b) | un geste de commandes `scene.object.set` à chaque frame (`commandes.md` §3.8.1) : le document mène, la projection suit, un seul pas d'annulation ; aucune exception « l'objet mène » (Trillion3D en a une, étude §5) |
| l'auteur veut garder ce que la simulation a fait (positions au repos après la physique) | `scene.world.import {document, world, objects, types}` : lit les composants `authored` dans le monde (`read_reflected`) et les écrit dans le document, comme un pas annulable |
| un jeu tourne dans l'éditeur | il tourne sur **son propre monde** (une autre cible, ou le processus enfant de P8) ; le monde d'édition n'avance pas (`frame.md` §3.4) ; ce que le jeu change n'atteint jamais le document. Une édition faite pendant la partie se projette aussi dans le monde de la partie si `scene.play.live_edit` est vrai |

Ce qui est enregistré est le document, donc seulement les composants de rôle `authored` et
leurs champs `saved` (`ecs.md` §3.15) : ce qui est `runtime` ou `derived` n'y entre jamais.

### 3.12 Le chargement

**Le chemin**, de la commande à la dernière entité :

| Étape | Où | Coût | Ce qui ne peut pas arriver |
|-------|----|------|----------------------------|
| 1. `scene.open` est une commande de portée globale (`commandes.md` §3.15) : acceptée à la frontière de la piste principale, exécutée dans le lot de service qui suit ; elle inscrit le document au catalogue (§3.15) et lance un travail de fond (`commandes.md` §3.7.1) | lot de service de la piste principale | une entrée de catalogue, un travail | — |
| 2. lire le fichier (ou les tranches) | tâche **déclarée bloquante**, famille de service seulement (`ordonnanceur.md` §3.10, plafond `task.service.max_blocking`) ; P4 la remplace par des lectures asynchrones | taille du fichier | aucune lecture de fichier sur un worker de frame |
| 3. découper en blocs | travail de fond en pas | une recherche de motif sur le texte | — |
| 4. décoder les blocs, migrer, valider | **travail de fond en pas**, sur tous les workers qui en prennent (ci-dessous), une tranche de `scene.load.chunk_bytes` par travail, chacun avec son tampon possédé | O(octets) ; mesuré (Q-SC1, Q-SC2, §12) : 163 Mo/s par travail dans la forme du moteur, et 10⁶ objets (602,6 Mo) lus en 0,73 s sur 8 threads avec les tranches de 1 Mio du défaut, découpage compris (0,69 s avec des tranches de 64 Kio ; accélération 5,4 à 5,7 fois) | aucun verrou partagé : chaque travail rend ses résultats par sa fin |
| 5. ouvrir les compositions et les inclusions (récursivement, une fois chacune), détecter les cycles, résoudre | travail de fond en pas | O(liens + objets des sources) | — |
| 6. bâtir le document (édition) ; compter les objets et ranger les groupes | travail de fond en pas | une copie des valeurs | — |
| 7. fin du travail de fond : suite interne de `scene.open` (commande globale) au nœud S2 du lot de service de la piste principale (`commandes.md` §3.7.1) ; S2 crée la piste si `into: new_track` (**en pause**, `frame.md` §3.8) et pose le chargement prêt dans son monde neuf ; pour une piste existante, il le dépose dans la file datée de cette piste (suite interne `scene.projection.set`), que sa frontière range dans sa ressource ; puis le nœud S4 de la piste cible réserve les handles **par tranches** sous son budget (§3.11, étape 2) | S2 de la piste principale ; frontière et S4 de la piste cible | une entrée de file ; 12 octets par entité | aucun travail réfléchi dans la frame |
| 8. remplir les colonnes des lots de création avec les handles réservés, tranche par tranche, pendant que les tranches suivantes se réservent | travail de fond en pas | une copie par colonne | — |
| 9. installer le document dans le monde de sa piste d'édition (§3.15) et appliquer la projection | **lot de service** de la piste, nœud S4, sous `ecs.apply.batch_budget_fraction` du pas nominal, borné par ce qui reste du lot ; un groupe entier ou rien ; ce qui reste continue au lot de service suivant | O(entités du groupe) par lot | jamais plus d'un groupe au-delà du budget |
| 10. fin : reprendre la piste créée selon `scene.load.resume` (ci-dessous) | lot de service, puis la réponse | — | `scene.loaded` (ou `scene.opened`), résultat du travail |

Le nœud 1(e) de la frontière de `frame.md` §3.7 (« un `CreationBatch` de chargement sous son
budget ») n'est pas employé par la scène : tout ce qu'elle applique en volume passe par le lot de
service (point 2 du tour d'accord).

**Rien ne bloque une frame** (D13, T-LAT-6) : les étapes 2 à 6 et 8 tournent hors de toute étape ;
une piste ne voit que les nœuds S4 des étapes 7 et 9, bornés en **durée**, contrôlés entre deux
groupes (un groupe est petit : un objet et son sous-arbre). Unreal borne la mise en place par un
nombre d'objets entre deux contrôles d'échéance : un objet lourd dépasse (CL-34).

**Des travaux de fond écrits en pas, pour que toute la machine charge** (`ordonnanceur.md` §3.13,
seconde passe). Quand aucune étape ne tourne (un écran de chargement), les workers de frame
prennent aussi le travail de fond ; pendant le jeu, ils ne le prennent qu'entre deux étapes. Pour
être pris ainsi, chaque travail de décodage, de résolution et de préparation respecte trois
règles :

1. il est **écrit en pas** : chaque appel traite des blocs **un par un** et rend `Continue` dès que
   `should_yield()` le demande, sinon `Done` à la fin de sa tranche ; un bloc n'est jamais coupé ;
2. la durée d'un pas est bornée par `task.background_step_budget_fraction` (`ordonnanceur.md`
   §3.13 : un seizième de la période d'image visée, environ 0,52 ms à 120 images par seconde,
   1,04 ms à 60) : le test de
   `should_yield()` se fait **à chaque objet**, entre deux blocs (la règle de `ordonnanceur.md` :
   « au moins à chaque objet ou à chaque millier d'octets »), et un bloc se décode en quelques
   microsecondes (mesuré, Q-SC1 : 3,7 µs par objet d'environ 600 octets, un thread, forme du
   moteur) ; un bloc plus gros
   que `scene.load.large_block_bytes` (une longue liste dans un composant) est décodé à part, par
   un travail de la seule famille de service, pour qu'aucun pas ne dépasse son budget ;
3. il ne fait **aucune entrée-sortie** : la lecture des fichiers (étape 2) est un autre travail,
   déclaré bloquant, qui ne tourne que sur la famille de service ;
4. il est **reprenable** (un curseur dans ses propres données : tranche, rang du bloc), **possède**
   ses entrées et ses sorties, ne touche à aucun monde, lit `is_cancelled()` entre deux pas ; sa
   fin revient dans la piste cible comme une **suite interne** déposée dans sa file datée
   (`commandes.md` §3.7.1), que la frontière reçoit et laisse au nœud S4. Un travail qui dépasse
   son budget trois fois de suite est rangé à la famille de service jusqu'à sa fin
   (`ordonnanceur.md` §3.13) : c'est compté, et B10 le surveille.

**Ce qu'on voit pendant le chargement** (`scene.load.reveal`) :

| Mode | Effet | Pour |
|------|-------|------|
| `progressive` (défaut) | les groupes apparaissent dans le monde au fil des lots de service, parents d'abord ; chaque groupe est entier ; la ressource d'état de la scène dit « en chargement » jusqu'à la fin | un monde ouvert, un chargement pendant le jeu |
| `at_once` | tout est décodé et préparé hors de toute étape, puis appliqué dans **un seul** lot de service, au-delà de son budget ; **seulement pour une piste en pause** (`frame.md` §3.8) : demandé pour une piste qui joue, le chargement passe en `progressive` et la réponse le dit (`scene.reveal_downgraded`) | un écran de chargement |

**Quand une piste créée pour le document se met à jouer** (`scene.load.resume`, demandé par
`frame.md` §3.8 : la piste naît en pause et c'est la scène qui la relance). Défaut `at_end` : la
scène la relance (`frame.resume`) au lot de service qui applique le dernier groupe, jamais avant :
un monde qui simulerait avec la moitié de ses objets jouerait une autre partie (un objet qui tombe
parce que son sol n'est pas encore là). `never` : la piste reste en pause et l'appelant la relance
(un aperçu figé, un outil). Une **piste d'édition** créée pour le document n'est jamais relancée :
un monde d'édition n'avance pas (`frame.md` §3.4) ; `scene.load.resume` ne s'applique qu'à une
cible de jeu.

**Ce que fait `at_once` aux autres pendant ce lot long** (`frame.md` §3.8). Seule la piste qu'on
charge attend, et elle est de toute façon en pause : la durée du lot est relevée
(`frame.service.overrun`). Les
**autres pistes** continuent leurs lots sur les autres workers (le lot de service n'occupe que les
workers de ses nœuds, un par magasin au plus pour l'application de l'ECS) ; sur une machine à peu de
cœurs, leurs pas peuvent prendre du retard, compté comme tout retard. L'**étage d'images**
continue de présenter avec les emplacements déjà publiés ; l'interpolation de la piste chargée
reste sur son dernier pas, et les images sans nouveauté de cette piste sont comptées
(`frame.image_skipped`, `frame.md` §3.8). Conséquence pour l'auteur d'un jeu : un écran de
chargement **animé** vit dans une autre piste (ou dans l'interface, à partir de P3b), pas dans la
piste qu'on charge ; c'est ce que dit la documentation d'utilisation du réglage.

**Annuler** (`job.cancel` sur le travail du chargement) : les travaux s'arrêtent au pas suivant ;
ce qui est déjà appliqué est retiré du monde, par lots de service sous budget ; le monde revient à
son état d'avant. Le résultat le dit (`stopped`, entités retirées). Un document ouvert en édition
et annulé n'est pas ouvert.

**Les erreurs** : en **édition**, un document abîmé s'ouvre toujours (c'est pour le réparer) :
chaque bloc fautif est gardé tel quel et listé ; en **jeu**, `scene.load.on_error` décide : `fail`
(défaut : rien n'est appliqué, et la décision se prend avant l'étape 7, parce que l'application
ne commence qu'après le décodage complet) ou `continue` (ce qui se lit est chargé, le reste
signalé). Au plus `scene.load.max_reported_errors` erreurs détaillées, puis un compte.

**Un million d'entités.** Mesuré sur le jeu du banc (Q-SC7, Q-SC1, Q-SC2) : un fichier de
602,6 Mo ; sa lecture prend 3,7 s sur un thread et 0,73 s sur 8, aux tranches de 1 Mio du défaut (sans la réflexion ni la
projection, que mesurera `bench/scene-document`) ; décodage proportionnel aux octets, réparti sur les workers qui prennent le travail de fond ; application par l'ECS en
parallèle par magasin (`ecs.md` §3.8). Seuils proposés en §12 (B1, B2, B9). La mémoire de pointe
d'une ouverture en jeu est d'environ deux fois les valeurs (les lots, puis le monde) le temps de
l'application ; le texte du fichier est rendu dès le décodage de sa tranche.

**Rien ne suppose le nombre de cœurs** (DEC-105). Le travail est découpé en **octets**, pas en
nombre de workers : un fichier donne `taille / chunk_bytes` travaux, que les workers prennent à
mesure, quel que soit leur nombre, et même s'il change pendant le chargement.

| Machine | Ce que donne la règle |
|---------|-----------------------|
| un cœur | un worker de frame et la famille de service se partagent le cœur ; sur un écran de chargement, le worker de frame prend les pas de chargement ; pendant le jeu, ils passent entre deux étapes ; aucune frame n'attend un verrou |
| deux à quatre cœurs | sur un écran de chargement, tous les workers chargent ; pendant le jeu, la famille de service seule, plus les creux entre étapes |
| la machine de mesure (exemple, pas un défaut) | sur un écran de chargement, les douze workers chargent (huit de frame, quatre de service : `ordonnanceur.md` §3.13) ; pendant le jeu, les quatre de service et les creux |
| 32 à 64 cœurs et plus | autant de travaux que de tranches (un fichier de 256 Mio en tranches de 1 Mio : 256 travaux) ; l'étape séquentielle restante est le plan d'application de l'ECS, O(objets), que `ecs.md` découpe par archétype s'il devient le goulot (son §13) |

**Relire le texte à chaque lancement ?** Jusqu'à P4, chaque lancement d'un jeu en développement
relit et décode le texte de ses scènes. Un **cache local de la forme décodée**, hors du dépôt,
adressé par l'empreinte du fichier, a été pesé :

| | |
|---|---|
| Ce qu'il rendrait | le décodage du texte remplacé par la lecture d'une forme binaire en colonnes ; sur 10⁶ objets, le décodage est l'essentiel du temps d'ouverture en jeu `[à mesurer : bench/scene-document, B1]` ; le reste (lire le fichier pour en calculer l'empreinte, appliquer au monde) demeure |
| Sa clé | l'empreinte du fichier (`ContentHash`, déjà calculée pour détecter un fichier changé, §3.13), plus les empreintes de forme et les versions des types utilisés, plus la version du format : un type changé ou un moteur différent ne relit jamais un cache périmé |
| Ce qu'il coûterait en P1 | un format binaire en colonnes, son écrivain et son lecteur, ses règles d'éviction et de taille sur le disque ; c'est, à la compression près, le format cuit de P4 (§3.17) et le cache local de son cook (`assets-registre-et-cook` EX-10) ; l'écrire en P1, c'est l'écrire deux fois |
| Ce qu'il change en P1 | peu : les scènes de P1 (l'exemple, les tests, les bancs) comptent de 10³ à 10⁵ objets ; le seuil proposé pour 10⁵ objets en jeu est 0,5 s (§12, B1) |

**Décision** : ne pas l'écrire en P1 ; **P4 le fournit**, par le cache local de son cook, adressé
par la même clé, et `scene.open {mode: "play"}` dans un hôte de développement le consultera d'abord.
Ce que P1 prépare : la clé (définie ici) et la forme résolue (§3.17). Si `bench/scene-document`
montre qu'une scène de 10⁵ objets dépasse son seuil en P1, la question se repose avant P4.

**Décharger** (`scene.close` en mode jeu, ou retrait d'une cible) : le module connaît les
entités de la scène (sa carte ou la liste rendue par le chargement) ; il les détruit par
tranches dans le lot de service de la piste. Aucune collecte globale, aucun parcours du monde (contraire de
`OBJ-F37`, CL-33).

### 3.13 L'enregistrement

| Étape | Où | Ce qui se passe |
|-------|----|-----------------|
| 1. `scene.save` | frontière de la **piste d'édition** du document (§3.15) | rien à faire si la révision est celle du dernier enregistrement : `unchanged`, aucun fichier touché. Sinon : les **tranches sales** (celles qui contiennent un objet modifié, ou l'en-tête) sont listées |
| 2. instantané | frontière de la piste d'édition, sous `scene.save.snapshot_budget_fraction` du pas nominal ; ce qui reste, au nœud S4 des lots de service suivants de la piste | chaque page d'objets d'une tranche sale est **copiée** (enregistrements et valeurs, en binaire, par colonnes) dans un tampon possédé, remis à un travail de fond. Une édition qui touche une page pas encore copiée la copie d'abord : l'instantané est l'état au moment de `scene.save`, sans verrou et sans arrêter l'édition |
| 3. sérialiser | travail de fond en pas, un par tranche (§3.12) | écrivain canonique ; texte en mémoire |
| 4. écrire | tâche déclarée bloquante, famille de service | **un seul** `PersistCtx::replace_files` pour toutes les tranches sales de l'enregistrement, le fichier racine en dernier (`commandes.md` §3.4.1, ci-dessous) ; la commande ne répond qu'après |
| 5. fin | suite interne du travail (`commandes.md` §3.7.1), appliquée à la frontière de la piste d'édition | révision enregistrée, document propre si aucune édition n'a eu lieu entre-temps ; `scene.saved {document, revision, files, bytes}` |

**Ce que fait une synchronisation sous macOS** (lu le 2026-11-17 dans le source de la bibliothèque
standard au commit de la toolchain du dépôt, 1.99.1, `58cf8f9c35b3`, fichier
`library/std/src/sys/fs/unix.rs` ; et dans la page de manuel `fcntl(2)` de la machine) :

| Appel | Sous macOS | Ce que dit le système |
|-------|-----------|-----------------------|
| `File::sync_all` | `fcntl(fd, F_FULLFSYNC)` (sur toute plateforme Apple ; `fsync` ailleurs) | « fait ce que fait `fsync`, puis demande au disque d'écrire sur le support permanent tout ce qu'il garde en tampon » ; comme elle **vide toute la file du disque** et fait **barrière**, « les données passées par `fsync` sur le même disque auparavant sont garanties durables quand l'appel revient » ; disponible sur APFS |
| `File::sync_data` | **la même chose** : `F_FULLFSYNC` (la bibliothèque standard n'offre pas de synchronisation plus légère sur une plateforme Apple) | — |
| `fsync` seul (la page `fsync(2)`) | les données quittent la machine pour le disque, mais le disque peut les garder en tampon et les écrire dans le désordre : après une coupure, « seulement une partie, ou rien » | — |

Sous **Linux** (page `fsync(2)`, https://man7.org/linux/man-pages/man2/fsync.2.html, lue le
2026-11-17), `sync_all` est `fsync`, qui « écrit au travers du cache du disque, s'il y en a un » ;
la page ajoute que `fsync` ne rend pas durable l'**entrée de dossier** du fichier, et qu'il faut pour
cela un `fsync` du dossier. Sous **Windows** (source de la bibliothèque standard au même commit,
`library/std/src/sys/fs/windows.rs`), `sync_all` et `sync_data` sont `FlushFileBuffers`, et
`fs::rename` est `MoveFileExW` avec `MOVEFILE_REPLACE_EXISTING`, **sans** `MOVEFILE_WRITE_THROUGH` ;
la documentation de `FlushFileBuffers`
(https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-flushfilebuffers) ne parle
que des fichiers et des volumes (ce dernier réservé à un administrateur), pas des dossiers. Linux et
Windows sont **conçus sans être mesurés** (machine de mesure : macOS seul).

**Comment la scène écrit ses fichiers : par le mécanisme commun** (`commandes.md` §3.4.1 ;
DEC-072). Un enregistrement écrit toutes ses tranches sales par **un seul**
`PersistCtx::replace_files`, dans l'ordre de ce mécanisme : temporaires sous verrou, synchronisés
selon `persist.sync` ; la version précédente de chaque tranche gardée dans la réserve commune (par
**lien dur** quand le système le permet, sinon par copie, jamais zéro copie) ; une fiche de
reprise ; avec `full` et `once`, sous macOS et Linux, les dossiers des temporaires, de la réserve
et des fiches synchronisés **avant le premier renommage** ; les renommages, puis la synchronisation
des dossiers d'arrivée ; enfin la fiche retirée. La scène n'a ni fiche, ni réglage de
synchronisation, ni réglage ou commande de copie à elle : `persist.sync`, `persist.backups_kept`,
`persist.backup_dir`, `backup.list`, `backup.restore`, `persist.pending.list` et
`persist.pending.resume` sont communs. Ce que promet chaque valeur de `persist.sync` après une
coupure, par système, est la table de `commandes.md` §3.4.1, qui s'appuie sur les tables
ci-dessus ; son défaut est décidé par Q-SC6 et la règle 6 (§12) : **`full`**, puisque 16 fichiers
de 1 Mio s'enregistrent en 77 ms (médiane, écart interquartile 6,6 ms, p95 82 ms), sous le seuil de
200 ms ; `rustix` n'entre pas. Ce que cela coûte à une grosse scène en tranches : 256 tranches de
1 Mio réécrites d'un coup prennent 1,29 s avec `full` (0,13 s avec `once`), en travail de fond, sans
toucher la frame ; un enregistrement courant ne réécrit que les tranches sales.

**Ce que voit l'ouverture d'un document dont l'enregistrement a été coupé.** Un document en
tranches n'est jamais écrit d'un bloc : une coupure pendant les renommages laisse des tranches
nouvelles et des anciennes, et c'est la fiche du mécanisme commun qui permet de terminer ou de
revenir. L'ouverture est une **lecture** : pour chaque fichier du document, elle interroge
`persist::pending_write(path)` (une lecture du dossier `pending/`), ne **réécrit rien**, lit la
version que la reprise laissera, et dit ce qu'elle a trouvé, au niveau du document :

| Ce que `pending_write` dit | Ce que l'ouverture lit | Le document s'ouvre | Ce qui est dit |
|----------------------------|------------------------|---------------------|----------------|
| rien pour aucun fichier du document | les fichiers | normalement | — |
| une écriture coupée qui se **terminera** (temporaires synchronisés et intacts) | les versions nouvelles, que la reprise mettra en place | **éditable** : le prochain `scene.save` passe par le mécanisme, qui termine d'abord l'écriture coupée (`persist.write_interrupted` dans sa réponse) | avertissement et événement `scene.save_interrupted {document, batch, tranches, outcome: "completes"}` |
| une écriture coupée qui **reviendra** (un temporaire absent ou abîmé, ou temporaires non synchronisés : `persist.sync = none`, quand la fiche de reprise a survécu) | les versions précédentes, que la reprise remettra | **éditable**, pour la même raison | `scene.save_interrupted {…, outcome: "rolls_back"}` : les éditions du dernier enregistrement sont perdues, et la réponse le dit |
| un fichier qui n'a ni l'empreinte ancienne ni la nouvelle (changé par un autre outil depuis), ou une tranche déjà renommée dont la copie gardée est absente ou abîmée, quand l'écriture ne peut pas se terminer : l'état `persist.write_torn` du mécanisme | les fichiers tels qu'ils sont | **en lecture seule** : écrire par-dessus mélangerait trois versions | `scene.save_torn {document, batch, tranches}` ; on en sort par `persist.pending.resume {batch, accept: true}` (garder le disque tel qu'il est) puis `scene.reload`, ou par `scene.reload {backup: n}` (remettre dans le document la version gardée de chaque tranche) |

**Avec `persist.sync = none`**, la promesse est celle de `commandes.md` §3.4.1, et la même ici :
après un arrêt du processus seul, une écriture coupée se termine ou revient ; après une coupure de
courant ou un arrêt du système, **rien n'est promis**, ni le contenu ni la détection : si la fiche
de reprise a survécu, l'écriture coupée est signalée (`scene.save_interrupted`), et ramenée à la
version gardée si celle-ci est intacte. Quand la fiche n'a pas survécu, une tranche vide ou tronquée
se voit comme une erreur de lecture (`scene.parse_failed`), rien de plus.

Pourquoi deux codes de la scène en plus de ceux du mécanisme : `persist.write_interrupted` et
`persist.write_resumed` parlent **d'une écriture**, au moment où elle est reprise ; les codes de la
scène parlent **d'un document**, au moment où on l'ouvre (quelles tranches, éditable ou non, et ce
que l'auteur perd ou garde). Une même coupure donne donc d'abord `scene.save_interrupted` à
l'ouverture, puis `persist.write_resumed` au prochain enregistrement.

Tests : ceux du mécanisme (`persist_cut_before_first_rename_keeps_old`,
`persist_cut_between_renames_completes`, `persist_cut_between_renames_unsynced_rolls_back`,
`persist_read_reports_without_writing`, `persist_torn_file_untouched`, `persist_keeps_backup` :
`commandes.md` §3.4.1) ; et ceux qui éprouvent la scène, par le point d'échec de test du mécanisme :
`scene_open_after_cut_reads_what_resume_leaves` (coupure entre deux renommages : l'ouverture lit
les versions nouvelles, n'écrit rien, dit `scene.save_interrupted`, et le `scene.save` suivant
termine puis enregistre) ; `scene_open_after_unsynced_cut_reads_previous` (`none`, la fiche
de reprise ayant survécu : versions précédentes, `outcome: "rolls_back"`) ; `scene_torn_opens_read_only` (lecture seule, puis sortie
par `persist.pending.resume {accept}` et par `scene.reload {backup: 1}`) ;
`scene_save_is_one_batch` (toutes les tranches d'un enregistrement dans un seul lot, la racine en
dernier).

**`F_BARRIERFSYNC`, pesée.** La même page `fcntl(2)` décrit une barrière **sans vidange** :
« ordonner deux phases d'opérations sur un ensemble de fichiers et garantir qu'aucun fichier ne peut
être rendu persistant avec l'effet de la seconde phase sans l'effet de la première » (`fsync` de
chaque fichier, une barrière, puis la seconde phase), « implémentée sur HFS et APFS ». C'est
exactement « l'ancienne ou la nouvelle tranche », sans la vidange. Elle n'est pas retenue, pour
deux raisons écrites en §11 : elle ne rend **rien durable** quand la commande répond (une
personne qui voit « enregistré » puis subit une coupure perd son travail) ; et aucune
bibliothèque admise ne l'offre derrière une interface sûre (`rustix` 1.1.6 n'a que
`fcntl_fullfsync`, lu dans son source) : l'appeler demanderait un `unsafe`, que rien ne justifie
ici (DEC-083). Si une interface sûre existe un jour, elle se proposera comme valeur de
`persist.sync` (`commandes.md`).

**Remettre une copie dans un document ouvert** : c'est ce que la scène garde en propre.
`backup.restore` (commun) remet un **fichier** sur le disque ; `scene.reload {document, backup: n}`
remet dans le **document ouvert** la copie de rang `n` du document, prise dans la réserve commune,
et un `scene.save` l'écrit ensuite. Le rang se compte en **groupes** (amendement 20 point 6 (d) ;
`commandes.md` amendement 43 point 61 (d)) : c'est l'état de chacun de ses fichiers juste avant le
n-ième groupe le plus récent qui en a touché un, jamais des versions de dates différentes ; un
groupe incomplet rend `backup.unknown_copy` avec le fichier qui manque. Toute commande qui remplace un fichier de scène
(`scene.save`, `scene.migrate`, `scene.save_as` sur un chemin qui existe) passant par
`replace_files`, ces commandes sont récupérables, donc `persist` : `scene.save {overwrite}` (les changements de
l'autre outil sont dans la réserve), `scene.migrate {drop_retired, drop_unknown_fields}` (les blocs
effacés sont dans la réserve).

**Un fichier changé par quelqu'un d'autre.** À l'ouverture, le module garde l'empreinte
(`ContentHash`) de chaque fichier lu ; avant d'écrire, il la compare à celle du fichier sur le
disque. Si le fichier a changé (un `git pull`, un autre outil), l'enregistrement est refusé
(`conflict`, « le fichier a changé depuis l'ouverture », avec `scene.reload` dans `hint_command`) ;
l'option `overwrite` passe outre, explicitement, l'autre version allant dans la réserve de copies commune.

**Relire depuis le disque** (`scene.reload {document, backup?}`, classe `control`). Refusée si le
document a des changements non enregistrés (`scene.unsaved_changes`, avec `scene.changes.clear`,
classe `destroy`, pour qui veut les abandonner) : elle ne perd donc rien d'écrit nulle part ailleurs.
Sans `backup`, un fichier qui porte encore l'empreinte gardée à l'ouverture ou au dernier
enregistrement rend `unchanged`, sans rien toucher, historique compris (amendement 20 point 6 (c)). Sinon, le fichier
est relu par un travail de fond, comme une ouverture ; **ce travail garde d'abord la version en mémoire
des fichiers qu'un autre outil a réécrits** (leur empreinte n'est plus celle gardée), seule version qui
en reste : sérialisée par l'écrivain de `scene.save` (les seules tranches dont le fichier a changé),
copie d'origine `discarded` dans la réserve commune, un groupe ; si elle ne s'écrit pas, rien n'est
remplacé (amendement 22 point 2) ; puis, au nœud S4 de la piste d'édition, le
nouveau document remplace l'ancien : l'**historique est vidé** (`history.changed` ; ses pas parlent
d'un état qui n'existe plus : l'une des deux exclusions écrites de PIL-9, `commandes.md` amendement
43 point 60 (c) ; l'essai à blanc compte les pas qui partiront), la révision avance, et la **projection** suit par la différence entre l'ancien et le
nouveau document, calculée par identité dans le travail de fond (seuls les objets changés sont
touchés dans chaque monde cible, par groupes, comme un chargement).

**Enregistrer sous** (`scene.save_as {document, path, switch?}`) : écrit le document à `path` avec
une **identité de document neuve** et des identités d'objets neuves, références internes remappées
(une copie). Le fichier d'origine **n'est pas touché** : ni effacé, ni modifié ; les liens des autres
documents vers lui restent valides. Avec `switch` (vrai par défaut), la session continue sur le
nouveau fichier ; sinon, sur l'ancien. Ce n'est jamais un déplacement. **Déplacer, renommer et supprimer** un fichier de scène ne sont pas
des commandes de P1 : ce sont des opérations sur les fichiers du projet, qui vont ensemble à
`assets.md` (P4), avec corbeille et reprise ; en P1, le système de fichiers et le contrôle de
version. Un fichier de scène déplacé ou renommé hors du moteur est **retrouvé par son identité** :
l'index des documents (§3.10) le relit au prochain `scene.document.list {refresh}` ou à la
prochaine résolution d'un lien qui échoue ; l'indication de chemin des liens qui le visent est
rafraîchie au prochain enregistrement des documents qui les portent ; s'il n'est plus sous
`scene.index.roots`, le lien rend `scene.document_not_found`, avec l'identité cherchée.

### 3.14 Les éditions et l'annulation

**Une édition est une fonction pure.** Chaque commande `scene.*` de classe `edit` décrit son
effet par une **édition** (`Edit`, une valeur), que la fonction pure `plan(&DocumentView, &Edit)`
transforme en **ensemble de changements** (`ChangeSet`) sans rien modifier. C'est ce qui sert :

- l'**essai à blanc** (`commandes.md` §3.6) : le plan est le `ChangeSet`, plus les entités que la
  projection créerait, retirerait ou toucherait ;
- l'**application** : le `ChangeSet` est appliqué au document, son **inverse** est calculé au même
  moment (anciennes valeurs, objets retirés avec tout leur contenu), la projection suit (§3.11) ;
- la **validation** : une édition qui laisserait le document invalide (cycle, valeur hors bornes,
  parent inexistant) est refusée par `plan`, avant toute modification.

**Un pas d'annulation** (`UndoEntry`) = le `ChangeSet` appliqué et son inverse, avec les clés qu'il
touche (objet, type, champ). Il garde des valeurs **encodées** (un encodage binaire compact piloté
par la réflexion), dans l'arène de l'historique du document : un champ changé coûte son ancienne
et sa nouvelle valeur, pas une copie de l'objet (contraire de `OBJ-F36`).

| Opération | Ce que garde le pas |
|-----------|---------------------|
| changer un champ | (objet, type, chemin de champ), ancienne valeur, nouvelle valeur |
| ajouter, retirer un composant | la valeur ajoutée, ou la valeur retirée |
| créer des objets | leurs enregistrements et valeurs, **et les identifiants tirés** (refaire les réutilise) |
| retirer des objets | leur contenu entier : composants, blocs inconnus, surcharges, commentaires, sous-arbre |
| changer de parent, d'ordre, de nom | anciennes et nouvelles valeurs |
| poser, retirer une surcharge ; choisir une variante | la surcharge avant et après |
| réglage de scène | la valeur avant et après |

**L'historique est par document**, une pile de pas, chacun avec un numéro (`StepNumber`, croissant
dans le document, le même au rejeu), le nom de la commande la plus extérieure, sa révision. Les
règles de `commandes.md` §3.8.1 s'appliquent : un appel produit au plus un pas par document
touché ; deux appels sont deux pas (`two_calls_same_objects_two_steps`) ; un lot atomique est un
pas par document ; une commande sans effet rend `unchanged` et ne pousse rien.

**Les éditions longues : découpées, jamais d'un bloc dans la frontière** (D13, D15). Une édition
peut toucher un million d'objets : `scene.object.destroy` d'une racine, `scene.identity.set
{scope: "document"}`, `scene.instance.set {detach}` d'une grosse instance, `scene.world.import`,
`history.undo {cascade}`. Aucune n'est faite en entier dans la frontière :

| Temps | Où | Borne |
|-------|----|-------|
| validation (existence, droits, cycles) sur les seuls objets **nommés** par la commande ; taille estimée sans parcours (chaque enregistrement d'objet garde le nombre de ses descendants, tenu à jour à chaque changement de parent en O(profondeur)) | frontière de la piste d'édition | O(objets nommés) |
| application au document, objet par objet, avec le pas d'annulation qui grandit en place | frontière, sous le budget des commandes (`command.boundary_budget_permille`), l'échéance vérifiée entre deux objets ; ce qui reste continue comme **suite interne** aux frontières suivantes de la même piste (`commandes.md` §3.7.1 : « une application longue se découpe en suites successives, une par frontière ; le pas d'annulation reste un seul pas ») | un objet au-delà du budget, au plus |
| projection | comme toute projection : la part qui tient dans le budget, puis le nœud S4 | un groupe au-delà du budget, au plus |

Pendant qu'une édition longue est en cours, le document est **en cours d'édition** : toute autre
commande qui le nomme (lectures comprises, pour ne jamais lire un état à moitié écrit) attend sa
fin dans la file de la piste, dans son ordre, et rend `pending` si l'appelant n'attend pas ;
`scene.status` la montre avec sa progression. Une édition longue ne peut pas être annulée au
milieu : elle va au bout, puis `history.undo` la défait, découpée de la même façon : le pas de
scène rend `UndoProgress::Continue` à `revert` et `reapply` tant qu'il n'a pas fini, et le même pas
continue comme suite interne à la frontière suivante (`commandes.md` §3.8.2, `b561a7d`). L'essai
à blanc d'une édition longue rend les comptes (tirés des nombres de descendants) et les
`scene.diff.max_entries` premiers changements, pas la liste entière. B6 mesure la latence de
frontière jusqu'à 10⁶ objets : aucune frontière ne dépasse son budget de plus d'un objet.

**Ce qui relit le disque** (`scene.changes.clear`, `scene.reload`) ne le fait jamais dans la
frontière : la relecture est un travail de fond, comme une ouverture ; le remplacement du document
par `scene.reload` se fait au nœud S4 (§3.13), et le pas de `scene.changes.clear` s'applique comme
une édition longue (amendement 20).

**Regrouper un glisser.** Un geste (`gesture.open` … `gesture.close`) fait un seul pas de tous ses
appels sur un même document. Dans ce pas, deux écritures successives du même champ ne gardent que
la première ancienne valeur et la dernière nouvelle (remplacement en place, sans croissance) : un
glisser de dix secondes à 120 images par seconde reste un pas de quelques dizaines d'octets.

**Annuler, en P1 : linéaire.** `history.undo {document}` défait le dernier pas ; `history.undo
{document, step, cascade: true}` défait du plus récent jusqu'à ce pas compris, dans l'ordre.
`history.redo` refait le dernier pas défait ; une nouvelle édition vide la pile de ce qui peut être
refait. **Défaire un pas précis sans les suivants** (l'annulation sélective par clés : un agent qui
défait son pas sans défaire ce qu'une personne a fait après) est **bloqué** depuis la troisième passe
(T-NON-55, T-EDI-14) : le point d'accroche reste (les `keys` de chaque pas, l'argument `step` sans
`cascade`), mais le chemin n'est pas écrit et rend `history.selective_undo_blocked` avec sa raison,
jusqu'à la lecture des brevets d'édition collaborative par le conseil ; P8 le lève par amendement
(`commandes.md` §3.8.2). La scène n'a rien à changer pour cela : ses pas portent déjà leurs clés.

**Bornes, annoncées.** L'historique d'un document est borné en nombre de pas
(`history.max_steps`) et en octets (`history.max_bytes`). Au-delà, les pas les plus anciens sont
retirés ; la réponse de la commande qui l'a causé porte l'avertissement, et `history.trimmed`
part (EX-30 ; contraire de CL-32, où la perte est silencieuse). Un pas plus gros que la borne à lui
seul (retirer un million d'objets, de l'ordre de 150 Mio `[à mesurer : bench/scene-document, B5]`) est gardé seul, les autres partent, et c'est dit.

**Propre ou modifié.** Le document est propre quand le pas courant est celui de l'enregistrement
(par identité du pas, pas par compteur) : défaire jusqu'à l'état enregistré rend le document
propre.

**Ce qui n'est pas un pas d'édition, et comment on revient** (titre et lignes accordés par
l'amendement 20, point 6 (e)).

| Action | Classe | Comment on revient |
|--------|--------|--------------------|
| `scene.save`, `scene.save_as`, `scene.migrate` | `persist` | elles écrivent hors du processus, par `replace_files`, qui garde la version précédente dans la réserve commune (`commandes.md` §3.4.1) ; `backup.restore` remet un fichier, `scene.reload {backup}` une copie dans le document ouvert : récupérables |
| `scene.changes.clear` (oublier les changements non enregistrés) | `destroy` | **annulable** (amendement 20) : un pas, que `history.undo` défait, et une copie de ce qui est abandonné dans la réserve commune ; la seule commande `destroy` de ce design (ci-dessous) |
| `history.clear` | `control` (`commandes.md` §3.8.2) | il ne perd rien : les pas retirés vont dans la réserve du document, d'où `history.restore` les remet |
| `scene.open`, `scene.create`, `scene.projection.add` | `control` | état de session ; n'ajoutent que |
| `scene.close`, `scene.reload`, `scene.projection.remove` | `control`, marquées destructrices | refusées si le document a des changements non enregistrés ; le contenu d'un document propre est son fichier : `scene.open` le rouvre, `scene.projection.add` reprojette ; quand un autre outil a réécrit le fichier depuis l'ouverture, `scene.close` et `scene.reload` gardent d'abord la version en mémoire en copie (`scene.reload {backup}` la remet ; amendement 22 point 2) ; l'historique d'un document propre part (exclusion écrite, `commandes.md` amendement 43 point 60 (c)), et c'est dit |
| les lectures | `observe` | — |

Tout le reste (créer, retirer, changer, surcharger, instancier, inclure, réglages de scène,
identités) est `edit` : un pas par appel.

**`scene.changes.clear` : abandonner, et pouvoir revenir** (amendement 20 ; `commandes.md`
amendement 43 points 60 et 61 : PIL-9 fait foi). C'est la seule commande `destroy` de ce design. Elle ne
vide plus l'historique et ne remplace plus le document d'un bloc : elle **pousse un pas**, calculé
en comparant **enregistrement par enregistrement**, sur tout ce que l'écrivain écrit (commentaires,
blocs gardés, champs inconnus, table des conflits, disposition et clés d'ordre compris), le document
ouvert et son fichier relu (amendement 20 point 6 (a) : l'égalité au fichier tient par construction,
essai `changes_clear_matches_file`), jamais par les pas passés (ni la pile de ce qui peut être refait ni un pas déjà sorti sous la borne ne sont
nécessaires) ; ce pas s'applique comme une édition longue (découpé sous le budget, ci-dessus), son
inverse est calculé au même moment, et le document devient propre (le pas de l'enregistrement est ce
pas). Avant d'appliquer, son travail de fond garde le document abandonné en **copie dans la réserve
commune** (`commandes.md` §3.4.1, origine `discarded`) ; si la copie ne s'écrit pas, rien n'est
abandonné. `history.undo` remet les changements abandonnés, `history.redo` les abandonne de nouveau ;
après une fermeture, un rognage de l'historique ou un redémarrage, `scene.reload {backup}` remet la
copie. L'essai à blanc dit ce qui sera abandonné (comptes, premières entrées de la différence) et si
le fichier a changé depuis l'ouverture.

**Où vit l'historique.** Les règles ci-dessus ne sont pas propres aux scènes : les matières (P3),
les interfaces (P3b) et les autres documents à venir auront chacun leur historique (étude de
Trillion3D, §4.2). **La pile par document est donc générique et vit au socle**, dans
`t3dd_command`, avec `StepSink` et les commandes `history.*` (point 10 du tour d'accord) ;
`t3dd_scene` en fournit les pas (`UndoEntry` de scène, §4). Physiquement, la pile d'un document
de scène est rangée **avec lui**, dans le monde de sa piste d'édition (§3.15) : la frontière de
cette piste est son seul écrivain, comme le dit la ligne « historique d'annulation d'un
document » de `commandes.md` §3.15.

**Rejeu identique.** Les pas sont déterministes : même document de départ, mêmes commandes, mêmes
identifiants tirés, mêmes numéros de pas, mêmes octets enregistrés (test
`replay_gives_same_file`).

### 3.15 Un document, un écrivain ; plusieurs clients, plusieurs pistes

**Le problème.** Un document a plusieurs mondes cibles, donc plusieurs pistes (édition, aperçu,
partie en cours) ; leurs lots tournent en parallèle, chacun avec sa frontière (`commandes.md`
§3.15, `frame.md` §3.4). Deux commandes sur le même document peuvent arriver au même instant sur
deux frontières. Aucun verrou n'est permis. La réponse suit celle du registre des réglages
(`reglages.md` §3.10 : un écrivain, des paquets déposés dans la file de chaque piste, le pas
d'application relevé pour le rejeu), dans le cadre de `commandes.md` §3.15.

**Où vit le document : dans le monde de sa piste d'édition.** Chaque document ouvert en édition a
**une** piste d'édition, choisie à l'ouverture (`into`) : son monde porte le document, son
historique, sa carte de projection et sa boîte de paquets sortants, dans une **ressource privée
du module** (`EditedDocuments` ; son type n'est pas exporté, aucun système ne peut la déclarer).
Le document voyage donc avec ce monde, comme entrée possédée de ses lots (R1, point 1 du tour
d'accord) : il est tenu en `&mut` par celui qui tient ce monde en exclusif, et par personne
d'autre. Son **seul écrivain** est, à chaque instant, soit le nœud de frontière de cette piste
(commandes), soit le nœud S4 « projection de scène » du lot de service de cette piste (`frame.md`
§3.8 : installation, projection en attente, suite d'un instantané d'enregistrement). Les deux ne
coexistent jamais : un monde est dans un lot à la fois.

**La ligne « document de scène » de `commandes.md` §3.15, définitive** (ce texte fait foi) :

| Donnée | Qui l'écrit | Comment c'est sans verrou |
|--------|-------------|---------------------------|
| document de scène ouvert en édition, son historique, ses révisions | la **frontière de sa piste d'édition** (toute commande qui nomme le document, `scope = track` sur cette piste), ou le **nœud S4 du lot de service de cette même piste** (installation, projection en attente, suite d'un instantané) ; **jamais** la tâche des commandes globales (S2) : une commande globale qui concerne un document ouvert (fermer les documents à la fermeture du projet ou à l'arrêt du module) dépose une demande que le S4 de la piste d'édition exécute | le document vit dans le monde de sa piste d'édition (ressource privée du module) : il a l'écrivain de ce monde, par possession (R1) |

**Comment les commandes atteignent la ressource.** `WorldAccess` ne rend pas de référence nue sur
une ressource : l'accès passe par une fermeture (`with_resource`, `with_resource_mut`, `ecs.md`
§3.16 ; `EditCtx` s'y aligne). Une édition se fait donc en trois temps, sans allocation : (1) dans
la fermeture sur `EditedDocuments`, `plan`, application au document, pas d'annulation, et les
opérations de projection écrites dans un **tampon de projection** que la ressource garde, qui est
**sorti** de la ressource à la fin de la fermeture (`std::mem::take` d'un `Vec` dont la capacité
est gardée) ; (2) hors de la fermeture, ces opérations sont appliquées au monde ; (3) une seconde
fermeture remet le tampon vidé à sa place. Le monde et le document ne sont jamais empruntés en
même temps, et aucun tampon n'est réalloué en régime établi.

| Donnée | Où elle vit | Son seul écrivain | Comment c'est sans verrou |
|--------|-------------|-------------------|---------------------------|
| document, historique, révisions | ressource privée du monde de la piste d'édition | la frontière de cette piste, ou le nœud S4 de son lot de service | possession du monde (R1) |
| carte de projection d'un monde cible, état de la scène chargée | ressource privée de **ce** monde | la frontière ou le nœud S4 de cette piste | idem |
| paquets de changements vers un autre monde | boîte sortante (dans le monde de la piste d'édition), puis **file d'entrée datée de la piste cible**, comme suite interne d'une commande (`commandes.md` §3.7.1) | produits par la frontière de la piste d'édition ; consommés par la frontière de la piste cible | la file d'entrée de `commandes.md` §3.15 : plusieurs producteurs, un consommateur |
| travail en attente d'une piste (chargement prêt, reste d'un paquet, suite d'un instantané) | ressource privée du monde de cette piste | posé par sa frontière (qui reçoit la suite interne de fin d'un travail de fond), consommé par son nœud S4 | possession du monde ; un drapeau atomique par piste dit au conducteur qu'un S4 est à demander |
| catalogue des documents ouverts (identité → piste d'édition, chemin, état) et index des documents | état du module, hors de tout monde, prêté au lot de service de la piste principale comme un module (`frame.md` §3.8) | le nœud S2 (commandes globales) du lot de service de la piste principale | un écrivain ; ses lecteurs sont les commandes globales, au même nœud ; capacité réservée à l'allumage du module (`scene.documents.max_open`) |
| fichiers | le disque | les travaux d'écriture de §3.13, un par tranche | un fichier par tâche |

**À quelle frontière une commande prend son rang.**

| Commande | Portée (`commandes.md` §3.15) | Où elle prend son rang | Où elle s'exécute |
|----------|-------------------------------|------------------------|-------------------|
| toute commande qui nomme un document ouvert en édition : `scene.*` d'édition et de lecture, `history.*` | `track`, la piste **d'édition du document** | la frontière de cette piste : `(piste d'édition, pas, rang)` ; toutes les commandes sur un même document, de tous les clients, passent par cette seule file : **ordre total par document** | la même frontière (écritures au nœud 1, lectures au nœud 2 de `frame.md` §3.7) |
| `scene.open`, `scene.create`, `scene.list`, `scene.document.*`, `scene.migrate`, `scene.validate` et `scene.diff` sur des chemins | `global` | la frontière de la piste principale | le lot de service qui suit (`commandes.md` §3.15) ; un travail de fond pour le lourd |
| `scene.close` d'une scène chargée en jeu, `scene.projection.*` | `track`, la piste du monde visé | sa frontière | sa frontière, puis son lot de service |

**Comment une commande arrive à la bonne piste.** Par l'enveloppe, comme toute commande
`scope = track` (`commandes.md` §3.15, « Nommer sa piste ») : elle porte `track`, la piste
principale par défaut. Trois règles suffisent, sans rien demander de plus au point d'entrée :

1. un document s'ouvre par défaut dans la **piste principale** (`into` absent) : le cas courant —
   un éditeur, un agent, un document — ne nomme jamais de piste ;
2. `scene.open` rend la piste d'édition du document, et `scene.list` la donne pour chaque document
   ouvert : un client qui a ouvert ailleurs sait où envoyer ;
3. une commande qui nomme un document dont la piste d'édition n'est pas celle de l'enveloppe rend
   `scene.wrong_track`, avec la bonne piste dans `hint_command` ; un document fermé, ou dont la
   piste d'édition a changé entre-temps, rend la même erreur : jamais une écriture au mauvais
   endroit, et le client renvoie sans rien perdre.

Un **routage automatique** (le point d'entrée lit la piste d'édition dans une table publiée par le
module) est écarté pour P1 (§11) : il ferait lire au point d'entrée un état propre à un module, et
ne retire qu'un renvoi dans le cas rare d'un document ouvert hors de la piste principale.

**Comment chaque monde cible reçoit sa projection, et à quel pas.**

| Monde | Quand | Comment |
|-------|-------|---------|
| celui de la **piste d'édition** | au pas où la commande est appliquée | dans la même frontière, après la commande, tant que le budget de la frontière (`command.boundary_budget_permille`) n'est pas dépassé, changement par changement, l'échéance vérifiée entre deux changements ; ce qui reste passe au lot de service qui suit ce pas. C'est ce que devient « la projection petite dans la même frontière » : une borne en durée, et non plus en nombre de changements |
| un **autre monde cible** (aperçu, partie en cours avec `scene.play.live_edit`) | au **premier pas que sa piste n'a pas encore commencé** quand le paquet est déposé | la frontière de la piste d'édition produit, pour chaque cible, un **paquet** : le `ChangeSet` de la révision, valeurs encodées, possédé, marqué `(document, révision)` ; elle le dépose dans la **file d'entrée datée de la piste cible** comme une **suite interne** (`commandes.md` §3.7.1 : un appel de `scene.projection.set`, qui n'est pas offert aux clients ; le tampon du paquet est une valeur possédée de taille fixe, déplacée dans l'entrée de la file, sans copie ni allocation) ; la frontière de la cible l'applique au nœud 1, sous le budget des commandes, et laisse le reste à son nœud S4 ; les paquets d'un document s'appliquent dans l'ordre des révisions (une seule piste les produit, une seule file les reçoit). File pleine : le paquet attend dans la boîte sortante, la cible prend du retard et le dit (`scene.projection.list`) ; au-delà de `scene.projection.outbox_max_bytes`, la cible est reprojetée depuis un instantané |
| un monde cible **ajouté** (`scene.projection.add`) | quand sa projection initiale est prête | le nœud S4 de la piste d'édition prend un instantané du document (comme §3.13), un travail de fond prépare les lots de création, le lot de service de la cible les applique ; les paquets de révision postérieure à l'instantané suivent |

**Ce que lit un `scene.*` venu d'une autre piste** : rien d'une autre piste. Toute lecture qui nomme
un document passe par sa piste d'édition, au nœud de lecture partagé de sa frontière ; elle voit le
document **après** les écritures de ce pas. Le monde d'une autre piste se lit, lui, par `entity.*`
et `component.*` sur cette piste (la projection, pas le document).

**Le rejeu redonne le même document et les mêmes mondes.**

1. Chaque commande sur un document est relevée par sa piste d'édition avec `(pas, rang)`
   (`commandes.md` §3.8.2) ; rejouées à leur pas, elles redonnent le même document, les mêmes
   identifiants tirés (§3.8), les mêmes numéros de pas d'annulation, donc les mêmes paquets.
2. Chaque paquet arrive dans la piste cible comme une **suite interne**, donc comme un appel : le
   relevé des appels de la cible l'inscrit avec `(piste, pas, rang)` (`commandes.md` §3.8.3), comme
   toute commande. Le rejeu remet chaque appel dans la file de sa piste, à son pas (`frame.md`
   §3.11) : le paquet est appliqué à ce pas, ni avant ni après ; si la piste d'édition rejouée ne
   l'a pas encore produit à cet instant, la cible l'attend à ce pas, comme elle attend un appel du
   script. Rien de propre à la scène n'est ajouté au rejeu ; ce que le nœud S4 applique ensuite
   suit l'ordre des groupes, le même à chaque partie, et son pas est relevé avec la tranche.
3. Les commandes globales (`scene.open`…) ont leur pas et leur rang dans l'ordre de la piste
   principale ; la fin d'un chargement arrive dans la piste cible comme une suite interne, relevée
   avec son pas comme un paquet ; l'installation du document au nœud S4 suit.

Test `replay_two_tracks_same_documents_and_worlds` : un document projeté dans deux mondes, des
commandes de deux clients, rejoué au plus vite sur un worker ; empreintes du document et des deux
mondes égales à chaque pas relevé.

**Plusieurs clients sur le même document.** Une personne dans l'éditeur, un ou plusieurs agents
par MCP : toutes leurs commandes sur un document passent par la file de sa piste d'édition et
sont appliquées dans **un ordre total**. Chaque commande voit l'état laissé par la précédente :
il n'y a jamais de lecture d'un état à moitié écrit.

**Une révision par document, une par objet.** Le document a une révision (`Revision`, entier
croissant à chaque pas, à chaque annulation et à chaque réfection) ; chaque objet garde la
révision de sa dernière modification. Toute commande d'édition accepte, au choix :

| Argument | Contrôle | Si le contrôle échoue |
|----------|----------|------------------------|
| aucun | — | appliquée sur l'état courant : la dernière écriture gagne, champ par champ |
| `expect_revision` | la révision du document vaut celle donnée | `conflict`, avec la révision courante et la liste des pas depuis (numéro, commande, objets touchés) pour relire ce qui a changé |
| `expect_objects {objet: révision}` | chaque objet nommé n'a pas changé depuis | `conflict`, avec les objets en cause et leur révision : deux agents qui travaillent sur des objets différents ne se gênent pas |

C'est la forme des requêtes conditionnelles de HTTP (§8). Les lectures rendent toujours la
révision du document et celle de chaque objet rendu.

**Une personne au milieu d'un geste.** Les gestes ouverts sont propres à la piste (`commandes.md`
§3.15) ; ceux d'un document sont donc tous dans sa piste d'édition. Une commande d'un autre
appelant qui touche des objets qu'un geste ouvert est en train de modifier attend la fin du geste,
au plus `scene.edit.gesture_wait_ms` (elle rend `pending` si l'appelant n'attend pas) ; au-delà,
elle rend `conflict` (« une modification en cours touche ces objets »). Une commande qui touche
d'autres objets passe tout de suite : son pas se range avant celui du geste, et les deux se défont
indépendamment (clés disjointes). La règle porte sur les objets, pas sur qui appelle.

**Ce que l'appelant reçoit**, en plus de l'enveloppe de `commandes.md` : la révision après la
commande, le numéro du pas, les identifiants créés, et les avertissements (historique coupé,
références devenues pendantes, surcharges devenues orphelines).

**Une piste naît avec son monde** (`frame.md` §3.4 et §3.8, `ecs.md` §13). C'est
`scene.open {into: "new_track"}` qui la demande : à la fin du travail de fond, une commande
globale « piste nouvelle pour ce document » passe au nœud S2 du lot de service de la piste
principale, qui crée un monde neuf (`World::new`) et la piste, **en pause** ; la projection
initiale arrive ensuite par S4 ; la scène la relance selon `scene.load.resume` (§3.12). Fermer le
document (`scene.close`) retire la piste s'il l'a créée et que rien d'autre ne s'y trouve : une
commande globale au nœud S2, au retour du monde (`frame.md` §3.8). Ni `world.create` ni
`frame.track.create` n'existent : une piste naît avec le monde que crée la commande qui en a
besoin.

### 3.16 Les réglages de scène

La source « scène » de `reglages.md` (rang 4) est **par monde** : c'est la table `[settings]` du
**document racine de chaque monde** (celui qu'on a ouvert ou chargé dans la piste, pas ceux qu'il
inclut ou instancie) : `[settings.values]` (valeurs directes) et `[settings.select]` (choix de
profils), mêmes clés et même sens que les sections `[values]` et `[select]` du format
`t3dd.settings.v1`. Elle ne porte que des réglages `scope = track` (`reglages.md` §3.4).

| Règle | |
|-------|---|
| un réglage global dans la table d'une scène | `scene.setting.set` le refuse (`setting.source_not_allowed`, code de `reglages.md`) ; trouvé dans un fichier, il est **gardé** tel quel et signalé, jamais appliqué |
| un document inclus ou instancié qui porte des réglages | ses réglages ne sont pas appliqués ; `scene.settings_ignored` le dit une fois (REG-14 : rien sans effet en silence) ; ils redeviennent actifs s'il est ouvert comme racine d'un monde |
| au chargement | la table est lue par le **même lecteur de valeurs** que les fichiers de réglages (`ReflectReader`, §3.4), avec la position de chaque entrée (document, ligne, colonne), puis remise comme une source préparée (`reglages.md` §3.11) ; une valeur refusée est gardée telle quelle dans le document et signalée avec sa position, une erreur par entrée |
| un monde qui **naît** de son document (`into: new_track`, ou ouverture dans une piste vide) | la table, validée par le travail de fond du chargement, est donnée à la naissance de la piste par le nœud des réglages du lot de service qui l'installe : elle vaut **dès le pas 0** (`reglages.md` §3.11) |
| un document ouvert dans une piste qui joue déjà | la version qui en sort vaut à l'étape 1c du premier pas de cette piste pas encore commencé, relevé pour le rejeu |
| un réglage d'un module absent | gardé tel quel, signalé (`setting.module_absent_kept`, `reglages.md` §3.11), reprend effet si le module est ajouté (EX-18 de `pilotage`) |
| prise d'effet | au pas où la piste applique la version (`reglages.md` §3.10, étape 1c), relevé pour le rejeu |
| commandes | `scene.setting.set`, `scene.setting.clear`, `scene.setting.list` : classe `edit`, un pas par appel, à la frontière de la piste d'édition (§3.15) ; la nouvelle table part ensuite, comme une source préparée, vers la tâche de réglages |

### 3.17 Ce que ce design laisse au format cuit, et ce qu'il lui garantit

**Laissé à `assets.md` (P4)** : la disposition binaire, la lecture sans désérialisation, la
compression, le regroupement par cellule, les variantes par plateforme, le choix de garder ou non
les compositions très instanciées sous forme « cuite + surcharges ».

**Garanti** : tout document se réduit, par `resolve`, à une **forme résolue** que le cook consomme :

| Garantie | |
|----------|---|
| à plat | compositions, variantes, surcharges et inclusions appliquées ; identités finales (tirées ou dérivées) ; références d'entité en identités stables |
| à jour | toutes les valeurs à la version courante de leur type ; la version et l'empreinte de forme de chaque type utilisé sont listées, pour que le lecteur cuit vérifie qu'il a le même code (contraire de CL-24, le document « sans version ») |
| déterministe | même document et mêmes types : même forme, mêmes octets (cook adressé par contenu, `assets-registre-et-cook` EX-11, EX-13) |
| complet ou dit | ce qui n'est pas projetable (inconnu, invalide, trop récent) n'y est pas, et la liste en est rendue ; le cook décide d'échouer ou non |
| ses dépendances | documents inclus et instanciés ; types et modules utilisés ; table des réglages de scène |
| par objet | une empreinte de contenu (`ContentHash`) par objet résolu, pour un cook incrémental qui ne refait que ce qui a changé (`monde` Q-15) |

**Le format cuit se choisit par banc en P4** (seconde passe, DEC-154, T-DOC-7) : P1 ne garantit que
la forme résolue et son empreinte ; blocs bruts alignés, `rkyv`, `bitcode`, `wincode` et `postcard`
se départagent sur de vraies scènes résolues par `prep-cuisson-formats` (début de P4), et aucun
chiffre d'une autre machine ne ferme la porte avant.

### 3.18 Le multijoueur par défaut : mêmes identités partout, un serveur sans fenêtre (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Ce que la scène porte
pour cela est déjà presque tout là ; cette section le dit, et ajoute trois choses.

**Les mêmes identités, sans échange, quelle que soit la composition** (déjà là, §3.8 : l'identité
tirée est écrite dans le fichier, l'identité dérivée se calcule de la chaîne des instances).
Ce qui le rend vrai aussi entre un serveur et un client, qui n'ont pas les mêmes modules : ni
l'une ni l'autre ne dépend des composants présents, de l'ordre de chargement, des handles ni
de la machine. Un serveur sans module de rendu et un client avec donnent donc aux mêmes objets
les mêmes `StableIdentity`, d'où `ecs.md` dérive la même `NetIdentity` (§3.8, `ecs.md` §3.13).
Ce que ce design ajoute : le test qui le prouve (`same_identities_any_composition`, §12).

**L'empreinte d'un document, pour la connexion.** La forme résolue est déterministe (§3.17 :
même document et mêmes types, mêmes octets). `scene.get_fingerprint {document}` rend son
empreinte (`ContentHash` de la forme résolue, documents inclus et instanciés compris, versions
et empreintes de forme des types utilisés) : un client et un serveur qui ont la même chargent le
même niveau. P9 la compare à l'ouverture d'une connexion et refuse un client qui ne l'a pas,
avec un message clair ; en P1, l'accord des pistes appariées la vérifie. Calculée en travail de
fond, à la demande, jamais dans un pas.

**Charger sur un serveur sans fenêtre.** Un serveur (hôte `HostKind::Server`, `core.md` §3.12) n'a
ni rendu ni son : les composants de ces modules sont, pour lui, ceux d'un module absent, gardés
dans le document et jamais dans le monde (§3.6, déjà). Ce qui change : leur absence y est
**attendue**. Le chargement (lot L4) reçoit, à la création du service de scène, la **liste des
modules que cet hôte n'accueille pas** (`ModulesNotHosted`, une liste de noms, vide par défaut) ;
le descripteur du module (lot L7, qui seul dépend de `t3dd_module`) la remplit à son démarrage
d'après l'annuaire (`KnownModule::hosts`, `core.md` §3.6). Ainsi L4 ne nomme pas `t3dd_module`.
Quand le module manquant est dans cette liste, la scène ne lève pas `scene.module_missing` : elle
compte ces blocs (`skipped_for_host` dans le résultat de `scene.open` et dans `scene.status`),
sans avertissement. Un module qui devrait être là (il nomme
`server`) et qui manque reste signalé comme avant. Le chargement lui-même ne change pas : mêmes
travaux de fond, même nœud S4, aucune entrée-sortie dans un pas.

**Ouvrir un niveau dans deux pistes appariées** (option `paired-tracks` de `frame.md`). La règle
d'une paire est que tout ce qui change ses mondes y entre **au même pas** (`frame.md` §3.15). Un
chargement est un travail de fond qui finit quand il finit : il ne peut donc pas entrer au même
pas dans deux pistes qui jouent. D'où deux règles :

- **on charge une paire en pause** : `scene.open {into: <piste>}` dans chacune ; même document,
  même suite de changements : mêmes identités, mêmes handles, mêmes mondes. L'ordre dans lequel
  les deux chargements finissent n'importe pas, parce qu'aucun pas ne joue : `frame.resume` ne
  reprend la paire que si les empreintes par composant des deux mondes sont égales
  (`frame.pairing_out_of_step` sinon, `frame.md` §9), si bien que le niveau entre au pas 0 des
  deux mondes ;
- **sur une paire en marche, les éditions et les projections vers elle sont refusées aussi** :
  chaque piste applique un paquet de projection à son propre pas, et le miroir est en avance ;
  une édition projetée dans une paire en marche entrerait à des pas différents dans les deux
  mondes. Une commande d'édition (`scene.*` qui change un document) dont le document est projeté
  vers une piste d'un groupe en marche est refusée par la même condition, avec le même code
  (`scene.pair_running`, et `frame.pause` pour débloquer) ; en pause, l'édition entre dans les
  deux mondes, et la reprise l'accepte (empreintes égales). L'édition datée viendra avec le
  chargement daté de P9 (DEC-169). Test `pair_edit_refused_while_running` (lot L7) ;
- **la condition est refaite au moment d'appliquer chaque paquet** (seconde passe, remarque R-a de
  la dernière relecture). Le contrôle de la commande d'édition a lieu à la frontière de la piste
  d'édition ; le paquet, lui, est appliqué plus tard, à la frontière de chaque piste cible. Entre
  les deux, la paire peut avoir repris : si **aucune** des deux pistes n'avait encore appliqué son
  paquet, les empreintes étaient égales, la reprise passait, et les deux paquets entraient ensuite
  à des pas différents. Ce trou se ferme ainsi : au nœud 1 de la piste cible, avant d'appliquer un
  paquet (suite interne `scene.projection.set`), la scène relit le rôle et le groupe de la piste
  (`TrackRole`, `TrackGroup`, `frame-L1`) ; si la piste appartient à un groupe de plus d'une piste
  qui n'est pas en pause, le paquet **n'est pas appliqué** : il reste dans la ressource de travail en
  attente de la piste, la projection vers elle est dite « retenue par une paire en marche »
  (`scene.projection.list`, champ `held_by_running_pair`, et l'avertissement-événement
  `scene.projection_held {document, track, revision}`), et il s'applique à la première frontière
  où le groupe est en pause — toutes ses pistes arrêtées au même pas, donc au même pas dans les deux
  mondes, et la reprise suivante compare des empreintes qui le contiennent des deux côtés. Les deux
  mondes ne divergent donc jamais par la scène : au pire ils restent tous deux sans l'édition
  pendant que la paire joue. Au-delà de `scene.projection.outbox_max_bytes`, la cible est reprojetée
  depuis un instantané à la pause suivante, comme pour toute cible en retard. Ce qui n'est pas
  demandé à `frame.md` : faire attendre la reprise ; la condition refaite suffit à elle seule, et
  la reprise reste une affaire de la seule frame. Test `pair_projection_held_until_pause` (lot L7 :
  une édition acceptée en pause, la paire reprise avant que l'une ou l'autre piste n'applique son
  paquet ; aucune n'applique tant que la paire joue ; à la pause, les deux appliquent au même pas ;
  empreintes par composant égales à la reprise suivante) ;
- **sur une paire en marche, `scene.open` est refusé** : une condition de disponibilité de la
  commande (étape 3 de la porte, `commandes.md` §3.5.1), posée par le lot L7, lit le rôle et le
  groupe de la piste visée (`TrackRole`, `TrackGroup`, `frame.md`, lot `frame-L1`, sans l'option)
  et rend `scene.pair_running` si la piste appartient à un groupe de plus d'une piste qui n'est
  pas en pause, avec la commande qui débloque (`frame.pause`). Un chargement daté, qui entrerait
  au même pas dans les deux mondes, est à P9 (l'arrivée d'un client en cours de partie en a
  besoin) : DEC-169, choix du mainteneur du 2026-11-18 sur la question posée par ce design —
  en P1, un niveau se charge dans une paire en pause ; le chargement daté vient ensuite.

**Une partie éditée en direct ne se rembobine pas avant sa dernière édition** (limite de P1) :
chaque paquet de projection ou édition appliqué au nœud 1 (e) est un lot d'origine
`Service { owner: scene }`, qui fait monter le plancher du retour (`ecs.md` §3.17.2) ; un retour
plus ancien rend `ecs.rollback_before_load`, qui nomme `scene`.

Tests : `pair_load_refused_while_running` (lot L7 : une piste de rôle `mirror` dans un groupe de
deux, créée sans l'option par le test, en marche puis en pause) ; `pair_edit_refused_while_running`
(lot L7 : une édition d'un document projeté vers ce groupe, en marche, rend `scene.pair_running` ;
en pause, elle entre dans les deux mondes, dont les empreintes par composant sont égales) ; l'accord d'un niveau chargé dans
une paire est prouvé par `pair_resumes_only_when_worlds_match` (`frame.md`, `frame-L9`) et par
`bench/session-solo`, partie « accord » (`frame.md` §12), qui charge la scène de l'exemple dans les
deux pistes.

**Ce qui n'entre jamais dans un document** : l'état de prédiction (commutateur `Predicted`,
colonnes d'ombre, segments), les identités provisoires de P9, la table des joueurs : tous de rôle
`runtime` (`ecs.md` §3.2), donc jamais enregistrés.

**Ce qui reste à P9 et P9b**, et pourquoi : l'état complet d'un monde envoyé à un client qui
arrive en cours de partie, et la sauvegarde d'un serveur (P9b) — le même écrivain servira les
deux, à partir d'une copie figée du monde, sans bloquer un pas ; c'est un format d'état de partie,
qui dépend de ce que P9 réplique, pas du document de l'auteur.

### 3.19 La fusion à trois voies, le diff sémantique et le pilote de git (DEC-143, T-DOC-5)

**Pourquoi en P1.** Git fusionne seul 95 % des cas (Q-SC5, §12) ; mais deux auteurs qui touchent
deux champs **voisins** d'un même objet (la position et la rotation) ont un conflit 1 000 fois sur
1 000, et un artiste qui voit `<<<<<<<` dans un fichier arrête de travailler (`etude-equipe.md`
§3.2). Le mainteneur a placé l'algorithme et le pilote en P1, l'écran de résolution en P8
(DEC-143). Chaque objet a une identité stable, chaque bloc un type et une version, chaque champ une
clé : fusionner **par identité, composant et champ** est plus simple et plus sûr qu'une fusion de
syntaxe, sans arbre à deviner.

**Où vit l'algorithme : sur l'arbre de source, sans monde.** Le lecteur de L1 a deux étages (§3.4) :
la **syntaxe** (blocs, clés, valeurs décodées par `toml_parser`, commentaires, empans) et le
**sens** (`ReflectReader`). La fusion et le diff ne lisent que la syntaxe, rangée en un **arbre de
source** par fichier : l'en-tête, la table des réglages par clé, les inclusions, les variantes, et
les objets **par identité**, chacun avec ses clés propres (`name`, `parent`, `order`,
`instance_of`, `variant`, `load`, `source_key`), ses blocs de composant **par nom stable de type**
(avec la version lue), leurs champs **par clé** (un scalaire décodé, ou le texte d'une valeur
composée), ses surcharges et ses pistes par `(cible, composant, champ)`, sa table `meta` par clé,
ses commentaires rattachés, et les blocs inconnus en texte. Ni monde, ni réflexion, ni module : la
fusion marche **sans hôte**, sur une machine où le jeu n'est pas construit. `t3dd_scene` gagne
pour cela l'option Cargo `engine` (active par défaut) : sans elle, seuls `format::syntax`, `merge`
et `diff::tree` se compilent, avec `t3dd_base`, `t3dd_collections`, `toml_parser`, `toml_writer`,
`memchr`, `ryu` et `zmij` ; l'outil `t3dd` lie `t3dd_scene` ainsi, pour son pilote (`commandes.md`
§3.12.1).

**La règle, feuille par feuille** (une feuille : un champ, une clé d'objet, une surcharge, une
entrée de piste, une entrée de `meta`, un commentaire, un bloc inconnu) :

| Base → nôtre, leur | Résultat | Conflit |
|--------------------|----------|---------|
| inchangée des deux côtés | la base | — |
| changée d'un seul côté | ce côté | — |
| changée des deux côtés vers la **même** valeur | cette valeur | — |
| changée des deux côtés vers deux valeurs **différentes** | **la nôtre**, dans un fichier valide | `field` (ou `key`, `override`, `track`, `meta`) listé |
| ajoutée d'un seul côté | ajoutée | — |
| un objet retiré d'un côté, inchangé de l'autre | retiré | — |
| un objet retiré d'un côté, changé de l'autre | l'objet changé est gardé | `removed_and_changed` listé |
| deux objets neufs de même identité, différents | le nôtre | `duplicate_id` listé |
| un objet déplacé d'un côté (`parent`, `order`), changé de l'autre | les deux : ce ne sont que des clés différentes | — |
| un bloc à deux versions : un côté inchangé depuis la base | le côté changé, migré ou non | — |
| un bloc à deux versions, changé des deux côtés | le nôtre ; dans un hôte, `scene.merge {migrate: true}` monte d'abord les deux côtés à la version du code (les pas de §3.5), puis fusionne champ par champ | `version_split` listé (sans hôte) |
| un commentaire changé des deux côtés | le nôtre | `comment` listé, **non bloquant** |
| un document en tranches dont le nombre de tranches change d'un côté | le nôtre, fichier par fichier | `layout_changed` : à refaire par `scene.merge` sur les documents entiers, dans un hôte |

**Le résultat est toujours un fichier valide, et les conflits sont une donnée.** L'écrivain
canonique écrit l'arbre fusionné (mêmes octets pour les mêmes entrées), sans aucune marque de
conflit ; chaque conflit est rangé dans une table `[[merge_conflict]]` du document, en fin de
fichier : `{ kind, object, component, field, base, ours, theirs }`, les valeurs en texte TOML tel
qu'écrit (l'idée de `jj` : le conflit est une donnée, pas un fichier cassé, `etude-equipe.md`
§3.3). Le document s'ouvre normalement, dit `scene.conflicts_present` à l'ouverture, se lit par
`scene.conflict.list` et se règle par `scene.conflict.set {conflict, pick: base | ours | theirs |
value}` (classe `edit`, un pas d'annulation, qui retire l'entrée et applique le choix) ; c'est ce
qu'appellera l'écran de P8. `scene.validate {deny: ["merge_conflict"]}` (et la vérification du
projet de `etude-equipe.md` §3.10, `project.validate` de `commandes.md` §9.2, DEC-188) refuse un document qui en
garde un. La table se fusionne elle-même comme les autres (par `(kind, object, component, field)`).

**Le pilote que git appelle.** `t3dd merge-driver %O %A %B %P` est un **point d'entrée de
processus** de l'outil `t3dd` (git l'appelle comme un programme, avec trois chemins et un statut de
sortie, sans hôte : `commandes.md` §3.12.1) ; il lit les trois fichiers, choisit d'après leur clé
`format` (`t3dd.scene.v1` ici ; `t3dd.settings.v1` pour un fichier de réglages, `reglages.md`
§3.11), écrit le résultat dans `%A` et sort à 0 sans conflit, à 1 avec (git garde alors le fichier
en conflit, mais valide). Un fichier qu'il ne sait pas lire (format inconnu ou plus récent, texte
qui n'est pas du TOML) est laissé à la fusion de texte de git, par le programme `git` du système
(`git merge-file`, `etude-equipe.md` §3.7 : git appelé par son programme, jamais par une
bibliothèque), avec un avertissement : jamais un résultat inventé. **L'installation** est à
`project.vcs.generate` (`core.md`, DEC-145) : la ligne du pilote dans `.git/config` et, dans
`.gitattributes` (versionné), `*.scene.toml merge=t3dd`, `*.scene/**/*.toml merge=t3dd`,
`settings/**/*.toml merge=t3dd`. Une machine sans le moteur retombe sur la fusion de texte de git :
rien n'est cassé, il y a seulement plus de conflits.

**Juste, prouvé.** Une fusion propre mais fausse est pire qu'un conflit : test
`merge3_random_against_oracle` (10 000 fusions tirées au hasard, comparées à un modèle naïf écrit à
part : la base et les deux ensembles de changements appliqués comme des tables) ; tests
`merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`,
`merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`,
`merge3_version_split_migrated_in_host`, `merge3_output_is_canonical` (L10). Banc
`prep-scene-fusion` (T-DOC-5) : il rejoue Q-SC5 « deux champs voisins » (1 000 essais), les objets
différents, le déplacement d'un côté et la modification de l'autre, avec `git merge-file`, avec
Mergiraf 0.20.0 en pilote **extérieur** (GPL-3.0 : un étalon installé hors du dépôt, jamais une
dépendance, DEC-061), et avec notre pilote ; règle : **zéro conflit** sur les champs voisins et
**zéro fusion fausse** pour le nôtre ; Mergiraf publié comme étalon, qu'il gagne ou non. Le banc
n'est pas écrit : sa partie `git` et Mergiraf se mesure **après la validation** (DEC-223 : aucun
nouveau banc avant), la partie « notre pilote » après L10, comme un banc annoncé. **À trancher par
la mesure** (TM-S1 et TM-S2, §13) : **défaut**, la fusion `merge3` champ par champ telle
qu'écrite ici ; L10 ne l'attend plus, les quatre cas du banc (champs voisins, objets différents,
déplacé et changé, même champ changé des deux côtés) sont déjà ses tests `merge3_*`. Règle : notre
pilote doit tenir les deux seuils absolus ci-dessus ; un cas que Mergiraf fusionne juste et que
`merge3` laisse en conflit est un défaut de `merge3`, corrigé par amendement ; la durée d'une fusion
est publiée, et une forme plus rapide au-delà du bruit remplace celle en place (DEC-130). Les
brevets « semantic diff and automerge » relevés par l'étude se relisent avant une sortie
commerciale (DEC-154).

**Le diff sémantique** (`scene.diff`, L8 ; `etude-equipe.md` §3.4). Le même parcours, à deux
entrées : chaque différence est une entrée typée — `object_added`, `object_removed`,
`object_moved` (parent ou rang changés), `object_renamed`, `component_added`,
`component_removed`, `component_migrated` (version), `field_changed` (avant, après),
`override_*`, `track_*`, `meta_changed`, `settings_changed` — avec le **chemin lisible** de
l'objet de chaque côté (`/Level/Props/Crate`, calculé des noms et des parents de l'arbre). Deux
formes de sortie : `entries` (structurée, pour l'éditeur et un agent) et `text` (une ligne par
entrée, pour un terminal ou le commentaire d'une demande de fusion en CI). Un déplacement n'est
donc plus « un retrait et un ajout » (§3.4).

**Migrer sans réécrire tout le fichier** (`etude-equipe.md` §4, point 6). Un enregistrement ne
réécrit que les tranches sales (§3.13), mais il réécrivait, dans une tranche sale, tous les blocs
anciens à la version du code : un gros diff que personne n'a voulu. Désormais
`scene.save.migrate = touched` (défaut) : le bloc ancien d'un objet **que la session n'a pas
touché** est réécrit **à partir de son texte d'origine**, gardé comme celui d'un bloc inconnu ; seul
un objet touché passe à la version du code. `all` migre tout ; `scene.migrate` aussi. Test
`save_migrates_only_touched_objects` (L6). Et l'écriture canonique se vérifie sur tout le dépôt :
`scene.validate {check_canonical: true}` signale tout fichier que la relecture puis la réécriture
changeraient (une étape de contrôle, demandée au lot d'outillage de `core.md`).

**Le schéma des composants dans le projet** (T-REG-4, DEC-154). `scene.schema.generate {path?}`
écrit `.t3dd/schema/scene.schema.json` : un JSON Schema 2020-12 de l'en-tête, des objets et des
tables `"<type>@<version>"` des types présents (motifs de clés, tirés de la réflexion par le
rédacteur de schémas de `commandes.md` §3.3.1). Il se recalcule, donc il n'est **pas versionné** :
`.t3dd/` est dans le `.gitignore` que `project.create` écrit (`core.md`), et l'éditeur le
regénère à l'ouverture d'un projet. Chaque fichier écrit le désigne par sa directive `#:schema`
(§3.4). Test `scene_schema_validates_golden_files` (L7 : les fichiers d'or, lus par notre lecteur
puis présentés à un validateur JSON Schema indépendant, `jsonschema`, de test seulement, comme dans
`commandes.md` §3.3.1).

### 3.20 Ce que le format réserve pour les usages à venir (DEC-181)

Les usages hors du jeu (`etude-usages-hors-jeu.md` §9.4) demandent des choix de **format** : les
faire après coup coûterait une migration de chaque document. Rien de ce qui suit n'a de code de
jeu en P1 ; chaque ligne est lue, gardée, réécrite, fusionnée et comparée dès P1.

| Ce qui est réservé | Dans le fichier | Ce que fait P1 | Qui s'en servira |
|--------------------|-----------------|----------------|------------------|
| **le temps en entiers** | tout temps sur une ligne de temps s'écrit en ticks entiers (`i64`) d'une cadence rationnelle écrite à côté (`rate = "24000/1001"`, forme textuelle de `Rate`, `core.md`) : le couple est un **`RationalTime`** de `core.md` (`{ value: i64, rate: Rate }`), l'instant de séquence que commandes et pistes partagent, comparé d'une cadence à l'autre sans arrondi ; un code temporel s'écrit avec son format (`TimecodeFormat`, `ecs.md` §3.14) ; jamais de secondes flottantes, qui dérivent (le moteur web le savait déjà, `trillion3d-sequenceur-et-navigation.md` §2.1) | la réflexion porte les genres `rate` et `timecode` (`ecs.md` §3.14) ; l'exemple de §3.4 est écrit ainsi | P6b, P6e |
| **la piste** : une cible par identité, une propriété, une courbe | `[[object.track]]` : `target` (chaîne d'identifiants d'origine, comme une surcharge, §3.9 ; absente : l'objet lui-même), `component` (`<type>@<version>`), `field` (chemin), et la courbe en sous-table **`[object.track.curve]`** : `kind`, `rate`, `before`, `after`, `keys` (une liste sur plusieurs lignes, une table en ligne par clé), chaque clé `{ t = <ticks>, v = <valeur du champ>, … }` ; une clé `hermite` porte `slope_in` et `slope_out`, en **valeur par seconde** (la pente ne change pas quand la cadence de la courbe change) ; une clé `bezier` porte `handle_in` et `handle_out`, chacune `[part, valeur]` : le temps de la poignée en **part de l'intervalle** entre deux clés (de 0 à 1, ce qui garde la courbe croissante en temps), sa valeur en écart à la valeur de la clé. L'écrivain écrit la sous-table, parce qu'une table en ligne doit tenir sur une seule ligne en TOML 1.0, que l'écrivain produit (DEC-154) ; le lecteur accepte aussi `curve = { … }` sur une ligne (correction de la préparation à la validation, relevée par le banc `prep-pistes`) | lue, gardée, fusionnée par `(cible, composant, champ)`, comparée ; **pas projetée** (aucun évaluateur en P1) ; `scene.object.get` la rend | le séquenceur, P6e |
| **les types de courbes extensibles** | `kind` est un texte ouvert : P1 connaît `step`, `linear`, `hermite`, `bezier`, et depuis la troisième passe `event` (clés discrètes, une par déclenchement, §3.22.3) ; `before` et `after` (bords : `hold`, `repeat`, `extend`) de même | un `kind` inconnu est gardé, jamais évalué, signalé (`scene.curve_kind_unknown`) | P6b, P6e ; les splines d'USD (aperçu depuis 25.08) |
| **la charge différée** | clé d'objet `load = "deferred"` (absente : `eager`) | la projection saute l'objet et son sous-arbre, et n'ouvre pas la source d'une instance différée ; `scene.projection.add {document, into, objects}` les projette à la demande, `scene.projection.remove {objects}` les retire ; en mode jeu, seuls l'empan de leurs blocs et leur fichier sont gardés, décodés à la demande | très grandes maquettes (P4, P6, P11) ; `ecs.md` §3.20 |
| **la clé de source** | clé d'objet facultative `source_key = "…"` (texte, au plus `scene.source_key.max_bytes`) : l'identifiant de l'objet dans son fichier d'origine (GUID d'IFC, identifiant de produit STEP) | gardée, fusionnée, comparée, **non fiable** dans les résultats ; `scene.object.search {source_key}` | la réimportation par différence, P4 |
| **les métadonnées libres** | table `[object.meta]` : clés et valeurs TOML quelconques, non typées par le moteur | gardée à l'identique, fusionnée par clé, lue par `scene.object.get {meta: true}` (non fiable) ; **jamais projetée** en P1 | BIM et configurateurs (P4, P11), par un composant `keyed` projeté à la demande (`ecs.md` §3.20) |
| **le décalage et l'échelle de temps d'une instance** | clés `time_offset`, `time_scale` dans `instance_of` | **réservées** : un lecteur v1 les garde telles quelles et le dit (`scene.reserved_key_kept`), l'écrivain les remet | sous-séquences et plans, P6e |
| **les sous-couches** (empiler des opinions sans instance, comme des départements) | clé d'en-tête `sublayers` | réservée, de même | l'import USD, P4 |
| **unités et axes de la CAO** | clés d'en-tête `up_axis`, `meters_per_unit`, `source_units` | réservées, de même ; le document reste dans la convention du moteur (`Q-3`, §2) : l'import convertit et **note** les unités d'origine | les imports CAO et BIM, P4 |
| **la surcharge d'un élément de liste** (USD l'a, `etude-p1-commandes-reglages-scene.md` §2.7) | `field` d'une surcharge pourra porter un chemin d'élément (`keys[3]`) | rien n'est figé qui l'empêche : une surcharge dont le chemin ne se résout pas est orpheline, gardée et listée (§3.9) | P3 ou P3b, au premier besoin |

Bancs `prep-pistes` (B4 de l'étude : évaluer 10⁵ courbes de 10 clés par image, temps en ticks
entiers contre flottants ; erreur d'aller-retour de l'écriture du document ; un évaluateur écrit
dans le banc, sans code du moteur) et `prep-grande-maquette` (B3, avec `ecs.md` §3.20 : 10⁶ et
10⁷ objets en projection partielle). Tests `reserved_keys_round_trip_bytes`,
`unknown_curve_kind_kept`, `deferred_subtree_not_projected_until_added`, `meta_never_projected`,
`source_key_found` (L1, L3, L4, L7).

**À trancher par la mesure** (DEC-223 ; TM-S3 à TM-S9, §13). Le format est décidé et L1 le code
sans attendre `prep-pistes` : rien de ce que le banc mesure ne change le fichier, sauf un défaut
d'aller-retour, qui se corrige. Ce qu'il chiffre concerne l'**évaluateur** des courbes, qui n'existe
pas en P1 (P6b, P6e) ; ce design lui laisse ces défauts : l'instant de l'image converti en ticks
**une fois par cadence et par image**, partagé par toutes les courbes de cette cadence, au lieu
d'une conversion de 128 bits par courbe ; un `bezier` résolu par **4 pas de Newton** (réglage de
l'évaluateur, à déclarer par son design) ; sur une carte graphique sans entiers de 64 bits dans ses
shaders, les ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la
séquence, et une courbe trop longue pour ce décalage évaluée sur le processeur, jamais retirée
(DEC-142) ; sur le web, le même évaluateur en ticks.

### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| écrire un fichier sans le perdre (T-DOC-8), par le mécanisme commun de `commandes.md` §3.4.1 | `FlushFileBuffers`, puis `MoveFileExW` avec remplacement, sans `MOVEFILE_WRITE_THROUGH` (bibliothèque standard, §3.13) | l'interface de sauvegarde du constructeur (P7, sous sa licence) | `fsync` du fichier puis du dossier (`fsync(2)`) | dans le dossier de l'application, `fsync` du fichier puis du dossier | `sync_all` (`F_FULLFSYNC`) du fichier puis des dossiers | dans le dossier de l'application, `F_FULLFSYNC` | l'interface de sauvegarde du constructeur (P7) | chemin 1 : le stockage de Trillion3D ; chemin 2 : `WebStorage` (OPFS et IndexedDB, persistance demandée ; P8b, `commandes.md` §3.18.7) | `persist.sync = none` (essais et bancs seulement) | macOS mesuré (77 ms pour 16 fichiers de 1 Mio) ; Linux et Windows **conçus sans être mesurés**, `prep-durable-plateforme` dès qu'une machine les exécute (`persist.sync = full` partout sauf dépassement publié de 200 ms pour 16 fichiers de 1 Mio) ; téléphones, consoles et web conçus |
| fins de ligne : l'écrivain écrit `\n` partout | le lecteur accepte `\r\n` (TOML le permet) ; `.gitattributes` force `eol=lf` (`project.create`, `core.md`) : sans lui, `core.autocrlf` réécrirait chaque ligne et chaque fusion serait un conflit | sans objet : un jeu livré lit la forme cuite | `\n` | sans objet | `\n` | sans objet | sans objet | sans objet | — | macOS mesuré ; Windows conçu |
| longueur des chemins : les chemins de tranches restent courts (`<nom>.scene/objects/<xx>.toml`) | 260 caractères sans les chemins longs | sans objet | 4 096 octets, 255 par nom | sans objet | 1 024 octets, 255 par nom | sans objet | sans objet | sans objet | un chemin trop long pour le système est refusé à l'enregistrement, avec le chemin (`scene.path_too_long`) | conçu sans être mesuré hors macOS |
| casse des noms de fichiers : l'identité d'un document est dans son en-tête, jamais dans son chemin (§3.10) | NTFS l'ignore par défaut | sans objet | ext4 la respecte | selon le stockage | APFS l'ignore par défaut | sans objet | sans objet | sans objet | deux fichiers qui ne diffèrent que par la casse sont signalés par l'index (`scene.document_path_case_clash`) | conçu |
| recherche vectorisée des blocs : `memchr::memmem`, qui choisit à l'exécution | SSE2 ou AVX2 (x86-64), NEON (ARM) | SSE2 ou AVX2 | SSE2 ou AVX2, NEON | NEON | NEON | NEON | SSE2 ou AVX2 | SIMD de 128 bits de WebAssembly s'il est là | le chemin scalaire de `memchr` | NEON mesuré (34,6 ms pour 10⁶ objets) ; x86-64 conçu |
| lecture de fichiers : une tâche de service déclarée bloquante en P1 | DirectStorage en P4 | l'interface du kit (P4) | io_uring en P4 | `pread` | Metal IO en P4 | Metal IO en P4 | l'interface du kit (P4) | la lecture du navigateur (P8b) | `pread` | P4 la remplace par l'interface de lecture unique (T-IO-8) |
| lecteur TOML 1.0 de contrôle : `tomllib` de Python 3.11 à 3.14, dans l'étape `toml-1-0` (`core-LT7`, DEC-189) | sur la CI | sans objet | sur la CI | sans objet | sur la CI | sans objet | sans objet | sans objet | l'étape échoue en le disant si la version manque | sur la CI ; pas un composant du moteur |

### 3.22 Troisième passe : cellules générées, écrans, pistes de son, effets, sauvegardes et rechargement (DEC-185 à DEC-206)

P1 prévoit le **format** et les fonctions pures dont P6, P6b, P3b et P7 auront besoin, pour qu'aucun
document ne se migre plus tard ; le code de ces chantiers y reste. Chaque ligne dit ce qu'elle coûte
éteinte (DEC-101).

#### 3.22.1 Les cellules d'un monde, générées ou cuites, et leurs écarts (T-MON-5, T-MON-7, T-MON-15, DEC-195, DEC-196)

- **L'empreinte de cellule.** Le contenu d'autorité d'une cellule (objets de jeu, physique statique,
  navigation) a une empreinte : le `ContentHash` de sa forme canonique cuite et de la version de sa
  génération. C'est le **niveau de départ** d'un écart, et la `version` de l'origine de lot
  `BatchOrigin::Cell` (`ecs.md` §3.22.2), avec l'empreinte de l'écart.
- **Les identités stables des objets générés** : l'empreinte `(graine du monde, clé de cellule,
  règle, index)` par la fonction du socle (`core.md`, le seul générateur, à compteur), écrite dans un
  `StableId` ; un objet cuit garde l'identité de son document. Ni l'un ni l'autre ne dépend d'un
  ordre de chargement.
- **Le document d'écart** (`format = "t3dd.cell_delta.v1"`) : un en-tête `cell = "L3:12,-4,0"` (forme
  textuelle de `CellKey`, `ecs.md` §3.22.1) et `base = "<empreinte de cellule>"` ; puis, comme les
  surcharges (§3.9), des changements de champ par `(cible StableId, composant, champ)` comme une surcharge, des retraits
  (`[[removed]] target = …`) et des objets ajoutés (avec leur propre identité). Il se lit, se garde,
  se réécrit, se compare et se fusionne comme une scène dès P1 (§3.19) ; un écart dont la `base`
  n'est plus l'empreinte courante de la cellule est **gardé, jamais appliqué**, et dit
  (`scene.cell_delta_base_changed`) : sa migration déclarée est à P4 et P6 (T-MON-15).
- **La projection d'une cellule, une fonction pure** : `project_cell(source, delta) -> CreationBatch`
  rend, pour une même source canonique et un même écart, **le même lot octet pour octet** (mêmes
  groupes, même ordre, références internes en rangs du lot, aucun handle choisi hors de
  l'application) : c'est ce que demande l'origine `Cell`, rejouée par le retour en arrière. Elle
  tourne hors du pas (une tâche de fond du service de cellules de P6).
- **Le nœud S4 n'est pas le chemin des cellules.** Une cellule entre par l'événement daté de
  `frame.md` et l'origine `Cell`, au nœud 1, coupée par des comptes ; la limite « un chargement par
  S4 fait monter le plancher » (§3.11, §3.12, `ecs.md` §3.17.2) **tombe pour ce cas** et reste pour les
  chargements de scène et l'édition en direct.
- **Coût éteint** : sans monde ouvert, aucune cellule ; le format `cell_delta` est un lecteur de plus
  dans `format::syntax`, appelé seulement pour ce format.

Tests : `cell_delta_round_trips`, `cell_delta_base_mismatch_kept` (L1) ; `cell_projection_is_pure`
(L4 : la même cellule projetée deux fois, à 1 et à N workers, donne les mêmes octets et la même
empreinte du lot).

#### 3.22.2 Un écran d'interface est un document (T-UI-9, DEC-192)

- Un écran est un document de scène (clé d'en-tête réservée `purpose = "ui_screen"`, gardée par un
  lecteur qui ne la connaît pas), dont chaque élément a une
  **identité stable** : le **chemin stable** d'un élément, celui des commandes `ui.*`
  (`commandes.md` §3.18), est la suite des identités de la racine de l'écran à lui
  (`<écran>/<id>/<id>`), qui ne change ni quand on réordonne les frères ni quand on renomme.
- **Jamais de chaîne en dur** : un texte montré au joueur est un champ du genre de réflexion
  `text_key` (`ecs.md` §3.14, troisième passe), dont la valeur est une **clé de texte**
  (`"menu.start"`) que la localisation résout (P3b, P4, Fluent) ; une chaîne littérale dans un champ
  `text_key` est refusée à l'ouverture (`scene.literal_text_refused`, avec la ligne), gardée telle
  quelle et non projetée.
- Projeter un écran donne un `CreationBatch` (l'arbre par le lien ordonné de `ecs.md` §3.22.3) ; le
  fermer, une destruction de sa racine.
- **Coût éteint** : sans module `ui`, aucun écran ; le genre `text_key` n'est vérifié que sur les
  champs qui le portent.

Tests : `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2).

#### 3.22.3 La piste « son » (T-AUD-4, T-FILM-3)

Une piste de son est une piste de §3.20 comme les autres : **cible** (l'objet qui porte l'émetteur),
**propriété** (`component = "audio.emitter@1"`, `field = "event"` ou un champ continu comme
`gain_db`), **courbe**. Pour un déclenchement, la courbe est de genre `event` : des clés discrètes
`{ t = <ticks>, v = { event = "weapon.rifle.fire" } }`, chacune jouée à son tick ; le nom est un
**événement sonore nommé** (`commandes.md` §3.16), jamais un chemin (`scene.asset_path_refused`
s'applique). Le temps est en ticks d'une `Rate`, un `RationalTime` (§3.20), pour que l'audio le
place à l'échantillon. P1 lit, garde, fusionne et compare ; l'évaluation est à P6b et P6e. Test
`sound_track_event_curve_round_trips` (L1).

#### 3.22.4 Un effet visuel se sauve par sa graine (T-EFX-2)

Un effet est une entité (`ecs.md` §3.22.5) : son composant `effects.instance` (type par `AssetRef`,
graine, pas de naissance) est `saved` ; **l'état des particules ne l'est jamais** (il n'existe pas
dans le monde). Un effet à état (une grille de fumée) se sauve par un **repère facultatif** : un champ
`saved` que P6b définit, qui désigne un état réduit, jamais les particules. Test
`effect_instance_round_trips_seed` (L1, avec un type d'effet de test).

#### 3.22.5 Le même pas de migration pour le fichier et le rechargement (T-JEU-5, DEC-203)

- Le pas de migration de §3.5 a **deux entrées et une seule logique** : un fichier lu, ou l'état d'un
  monde **sérialisé en mémoire** (`SourceTree::from_world_saved(world, types)`, le mode « sérialiser
  en mémoire »), par le même écrivain canonique, sans fichier. Le rechargeur de P7 s'en sert quand la
  disposition d'un type change (`ecs.md` §3.22.6) : c'est **ce pas de migration** que relit le crochet
  `ServiceHook::CodeSwap` du lot de service (`frame.md` §3.17, point 5) ; il appartient à ce design,
  `frame.md` ne fait que l'appeler entre deux pas.
- **Les champs `saved` sont la seule frontière de l'état rechargé** : ce qui n'est pas `saved` se
  recalcule (rôle `derived`) ou repart de son défaut (rôle `runtime`).
- Test `migration_same_from_file_and_memory` (L6 : un monde de 10⁴ entités sauvé en fichier puis
  relu, et sérialisé en mémoire puis relu, à travers une migration de test : mêmes empreintes).
- **Coût éteint** : une fonction ; un jeu livré sans rechargeur ne l'appelle que pour ses
  sauvegardes.

#### 3.22.6 La sauvegarde de partie, seconde classe de document (T-JEU-17, T-JEU-18, DEC-137)

- **Format** : `format = "t3dd.save.v1"`, la même forme canonique que les scènes (TOML 1.0 à
  l'écriture, §3.4), restreinte aux **champs `saved`** de l'autorité ; un monde ouvert y range ses
  écarts de cellule (§3.22.1). Le serveur écrit le même format (DEC-137).
- **La photo, seule sur le chemin de l'image** : à la frontière de la piste d'autorité (nœud 1,
  `frame.md`), la copie des champs `saved` (copies de blocs des colonnes qui en portent) dans une
  réserve à capacité gardée, sous `scene.save_game.photo_budget_fraction` du pas nominal ; au-delà,
  la photo est prise entière quand même (une sauvegarde doit être d'un seul pas) et le dépassement est
  dit (`scene.save_game_photo_over_budget`). **L'écriture** se fait par une **tâche bloquante de la
  famille de service** (`ordonnanceur.md` §3.24, point 3 : la bande de fond, sans risque pour l'image),
  par l'écriture atomique de `persist` (`commandes.md` §3.4.1, `PersistCtx::replace_files`) : c'est la
  seconde classe de document de `persist`, à côté des scènes.
- **Migrations de sauvegarde** : les mêmes fonctions Rust déclarées par type et par version que pour
  les scènes (§3.5) ; chacune testée sur un **fichier d'or par version publiée**
  (`tests/golden/save/<version>/`) ; une sauvegarde plus récente que le jeu est refusée avec un
  message clair (`scene.save_newer_than_game`, versions nommées) ; une sauvegarde migrée n'est
  réécrite qu'à la sauvegarde suivante.
- **Ce qui reste à P7** : les emplacements, les commandes `save.*` (domaine du module `save`, pris par
  défaut, `core.md` §3.2), l'interface de stockage par plateforme (T-JEU-19) ; à P6 : la sauvegarde par
  écarts de région.
- **Coût éteint** : sans module `save`, aucune photo n'est prise ; la réserve n'est allouée qu'à la
  première sauvegarde.

Tests : `save_photo_is_one_step` (L6 : des écritures au pas suivant n'entrent pas dans la
sauvegarde), `save_written_atomically` (L6, point d'échec de test de `persist`),
`save_golden_files_open_current`, `save_newer_than_game_refused` (L1) ; banc `prep-sauvegarde-fond`
(P7 ; dès P1, `bench/scene-document` mesure la photo à 10⁴ et 10⁶ entités).

#### 3.22.7 Ce que l'éditeur demande au document (étude `etude-editeur.md` §5, DEC-207 à DEC-210)

Les demandes de l'étude sont des inférences ; ne sont gardées ici que celles qui servent de point
d'accroche dès P1 (P3b et P8 écrivent l'éditeur) :

| Point d'accroche | Ce que P1 offre | Coût éteint | Test (lot) |
|------------------|-----------------|-------------|------------|
| l'état d'un champ pour l'inspecteur, pour N objets en un appel | `scene.object.field_state {document, objects, fields?}` (`observe`) : pour chaque champ, `own` (valeur posée sur l'objet), `inherited` (venue de l'instance ou de la variante, §3.9), `overridden` (une surcharge la remplace) ou `mixed` (les N objets ne s'accordent pas, sur la valeur ou sur l'état) ; lu dans le document et son index, sans relire la source entière ; au plus `scene.field_state.max_objects` objets par appel | une commande | `field_state_reports_mixed` (L7) |
| « appliquer » et « rétablir » ont toujours une cible | `scene.override.apply {instance, target, level, type?, field?}` pousse une surcharge vers un **niveau nommé** de la composition (`level` : le document source de l'instance, ou une variante nommée), obligatoire ; `scene.override.remove` (rétablir) demande `target` (la chaîne d'identités, §3.9) **ou** `all: true` dit en toutes lettres ; sans l'un ni l'autre, refus (`scene.target_required`), jamais un niveau ni un ensemble deviné | rien | `override_apply_requires_level`, `override_remove_requires_target` (L7) |
| l'empreinte et la vignette d'un document | l'empreinte de contenu (§3.18) et une **vignette** facultative par `AssetRef` (clé d'en-tête réservée `thumbnail`, gardée par un lecteur qui ne la connaît pas) vivent dans le document ou dans l'index des documents (§3.10), jamais dans un fichier à part ; la vignette elle-même est un asset (P4) | une clé | `thumbnail_key_round_trips` (L1) |
| présence et sélection jamais dans un document | la sélection, les caméras des autres et la présence sont un état de l'éditeur (P3b, P8), classe `control` ; aucun champ ni aucune clé de document ne les porte ; les identités stables servent de clés à la sélection | rien | `selection_never_written` (L6 : une sélection posée, un enregistrement, le fichier identique) |
| les données lourdes de pinceau hors du texte | un geste de pinceau de terrain ou de végétation écrit des **tuiles** dans un fichier binaire à part, désigné par `AssetRef` depuis le document ; le texte du document ne porte que la référence et l'empreinte (T-DOC-7, §3.17) ; l'annulation par différences par tuile est à `commandes.md` §3.18 | rien | `heavy_inline_refused_at_save` (L6 : un tableau inline au-delà de `scene.inline_array.max_values` refusé, nommé ; la même donnée par `AssetRef` enregistrée) |
| « Jouer » part d'un instantané (DEC-207) | `scene.snapshot.write {document, target}` (`persist`, dans `.t3dd/local/play/`, jamais à côté du document) écrit la forme canonique de l'état **en mémoire**, éditions non enregistrées comprises ; le processus de jeu enfant l'ouvre en lecture ; **l'état du jeu n'entre jamais dans la scène** : rien ne revient du processus enfant vers le document | une commande | `play_snapshot_is_current_state` (L6) |

Les structures persistantes que l'étude cite (`rpds`, `imbl`) sont sous MPL-2.0, donc refusées
(DEC-061) ; P1 n'en a pas besoin : l'historique garde des pas, l'arbre de source se copie ; si un
chantier en a besoin, il l'écrit lui-même.

#### 3.22.8 Lire et écrire par l'interface de stockage (DEC-215, T-WEB-5, les deux chemins de l'export web)

La scène **ne touche jamais un fichier elle-même**. Au chemin 1 de l'export web (Trillion3D, logique
de jeu en WebAssembly), ce que le module de jeu lit ou sauve passe par le stockage de Trillion3D,
derrière `StorageBackend` ; au chemin 2 (notre moteur dans le navigateur, P8b), par `WebStorage` ;
en natif, par `NativeFiles`. Partout, l'ouverture (§3.12 : lire les tranches), l'enregistrement (§3.13 :
temporaires, remplacement, réserve de copies), les écarts de cellule, les sauvegardes de partie et
l'instantané de « Jouer » passent par `StorageBackend` (`commandes.md` §3.18.7), par des chemins
logiques (`project`, `local`, `backup`) ; la lecture de §3.12, déjà en tâches de fond, attend la fin de
la lecture du backend au lieu d'appeler `std::fs`. La promesse de l'enregistrement (ancienne ou
nouvelle version, jamais un fichier coupé) et `persist.sync` ne changent pas : c'est le backend qui les
tient, plateforme par plateforme (§3.21). Ce qui reste hors de l'interface : l'outil `t3dd` et son
pilote de fusion, qui ne partent jamais dans un navigateur. **Coût pour un jeu natif : rien**
(`NativeFiles` fait ce que fait P1 aujourd'hui). Test `scene_round_trip_on_memory_storage` (L6 : ouvrir,
éditer, enregistrer, rouvrir sur `MemoryStorage`, même empreinte que sur disque).

## 4. API publique

Esquisses. Aucune API publique générique : les valeurs passent par `&dyn Reflect` et par les
colonnes effacées de `ecs.md` ; les éditions sont une énumération de données.

```rust
// ---- t3dd_scene: the "scene" module ----
pub static MODULE: ModuleDefinition;               // core.md §3.6 (amendment 4): name "scene", hosts editor, tool, game, server

t3dd_base::define_handle! { pub struct DocumentId; }   // session handle of an open document
pub struct DocumentKey(pub StableId);                    // persistent identity, written in the header
t3dd_base::define_handle! { pub struct ObjectSlot; }    // document-local row of an object
pub struct Revision(pub u64);
pub struct StepNumber(pub u64);

pub enum OpenMode { Edit, Play }
pub enum DocumentSource { Path(ProjectPath), Key(DocumentKey) }
pub enum ProjectionTarget { NewTrack { name: NameId }, Track(TrackId), None }
pub struct OpenRequest { pub source: DocumentSource, pub mode: OpenMode, pub target: ProjectionTarget,
                         pub read_only: bool, pub types: Option<TypeFilter> }   // types: selective decode (§3.10)

/// Global state of the module, outside any world: catalog of open documents (document -> edit
/// track), document index, running jobs. Lent like a module to node S2 of the main track's
/// service batch only (frame.md §3.8): one writer, no other reader.
pub struct SceneCatalog { /* catalog, index, jobs; capacity reserved when the module is enabled */ }
impl SceneCatalog {
    pub fn open(&mut self, request: OpenRequest, jobs: &dyn BackgroundRunner) -> Result<LoadTicket, SceneError>; // global
}

/// Private resource of a world (type not exported: no system can declare access to it).
/// In the edit track's world: the documents edited there, their histories, outboxes.
/// In any target world: its projection maps, loaded-scene records, and the receiving end of the
/// track's scene inbox (bounded queue: ready loads and projection packets, many producers).
pub(crate) struct EditedDocuments { /* documents, histories (t3dd_command generic store), maps, outboxes, inbox, projection buffer */ }

/// Node S4 "scene projection" of a track's service batch (frame.md §3.8): exclusive, world in &mut.
/// No lent session: everything per track lives in the world, so two tracks' batches never share state.
/// Reserves entity handles for a ready load, installs documents, applies whole groups under budget.
pub fn apply_pending(track: TrackId, world: &mut World, budget: StepBudget) -> ApplyProgress;
/// Read by the conductor before scheduling S4: one atomic load, set by the inbox's producers.
pub fn has_pending(track: TrackId, flags: &PendingFlags) -> bool;

/// Command handlers reach EditedDocuments through WorldAccess::with_resource_mut (ecs.md §3.16):
/// closure 1 edits the document and fills the projection buffer, taken out with its capacity;
/// the buffer is applied to the world outside the closure; closure 2 puts the buffer back.
pub(crate) fn plan(documents: &EditedDocuments, document: DocumentId, edit: &Edit) -> Result<ChangeSet, SceneError>; // pure
pub fn apply(world: &mut dyn WorldAccess, document: DocumentId, edit: &Edit, ctx: &mut EditCtx<'_>)
    -> Result<EditOutcome, SceneError>;                       // one step; projects into this world; queues packets
pub struct ProjectionPacket { pub document: DocumentKey, pub revision: Revision, pub changes: EncodedChangeSet }
pub fn save(world: &mut dyn WorldAccess, document: DocumentId, options: SaveOptions, ctx: &mut PersistCtx<'_>)
    -> Result<SaveTicket, SceneError>;                        // snapshot under budget, then background work
/// Public reads go through the world, never through the private type (no `private_interfaces`).
pub fn resolve_ref(world: &dyn WorldAccess, reference: &ObjectRef) -> Result<ResolvedObject, SceneError>;
pub fn resolved_form(world: &dyn WorldAccess, document: DocumentId, out: &mut dyn ResolvedSink)
    -> Result<ResolveReport, SceneError>;                     // §3.17
pub fn scan_types(file: &[u8]) -> Result<TypesUsed, SceneError>;   // block headers only, for project.module.suggest

pub enum Edit {
    CreateObjects { parent: Option<ObjectRef>, after: Option<ObjectRef>, objects: EditValues, copy_of: Option<ObjectRefs> },
    DestroyObjects { objects: ObjectRefs },
    SetObject { object: ObjectRef, name: Option<Text>, parent: Option<Option<ObjectRef>>, after: Option<ObjectRef> },
    AddComponent { object: ObjectRef, type_name: TypeName, value: Option<EditValue> },
    RemoveComponent { object: ObjectRef, type_name: TypeName },
    SetField { object: ObjectRef, type_name: TypeName, field: FieldPath, value: EditValue },
    CreateInstance { parent: Option<ObjectRef>, source: DocumentSource, variant: Option<NameId> },
    SetInstance { object: ObjectRef, variant: Option<Option<NameId>>, detach: bool },
    SetOverride { instance: ObjectRef, target: OverrideTarget, change: OverrideChange },
    RemoveOverride { instance: ObjectRef, selector: OverrideSelector },
    SetInclude { document: DocumentSource, present: bool },
    SetSetting { name: SettingName, value: Option<EditValue> },
    SetIdentity { scope: IdentityScope },
    ImportFromWorld { world: TrackId, objects: ObjectRefs, types: TypeFilter },
}
pub struct ChangeSet { /* ordered changes with their keys (object, type, field); counts per kind */ }

/// Where decoded records go: the document (edit mode) or the ECS spawn batches (play mode).
/// Component values are built by t3dd_reflect's ReflectReader, fed with value events that the
/// scene's syntax layer translates from toml_parser events (one component table at a time, §3.4).
/// Unknown fields come back through UnknownSink with the span of their whole value.
pub trait RecordSink {
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError>;
    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError>;
    fn kept_block(&mut self, block: &KeptBlock<'_>);         // unknown, too new, invalid: verbatim text and reason
    fn end_object(&mut self);
}

/// Migration steps, declared by the module that owns the type (static data).
pub struct MigrationStep { pub type_name: &'static str, pub from: u32, pub to: u32, pub summary: &'static str,
                           pub action: StepAction, pub fixture: (&'static str, &'static str) }
pub enum StepAction { Ops(&'static [ValueOp]), Run(fn(&mut BlockValue) -> Result<(), MigrationError>),
                      Object(fn(&mut ObjectValue) -> Result<(), MigrationError>) }
pub enum ValueOp { RenameField { from: &'static str, to: &'static str }, RemoveField { name: &'static str, keep: bool },
                   AddField { name: &'static str, value: &'static str }, ScaleNumber { field: &'static str, factor: f64 },
                   RenameVariant { field: &'static str, from: &'static str, to: &'static str } }

// ---- taken from commandes.md §3.8.2 (b561a7d): the generic history lives in t3dd_command ----
/// One undo step of one document kind. Object-safe: the history store is generic.
/// The scene implements it; `Continue` lets a long step go on at the next boundary.
pub enum UndoProgress { Done, Continue }   // defined in t3dd_command
pub trait UndoEntry: Send {
    fn label(&self) -> CommandName;
    fn bytes(&self) -> usize;
    fn keys(&self) -> &[ChangeKey];                                  // for selective undo conflicts
    fn revert(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>;
    fn reapply(&self, target: &mut dyn DocumentAccess, ctx: &mut UndoCtx<'_>) -> Result<UndoProgress, CommandError>;
    fn absorb(&mut self, next: &dyn UndoEntry) -> bool;              // gesture coalescing, in place
}
pub struct ChangeKey { pub object: StableId, pub component: u32, pub field: u32 }   // stable-name and path hashes
pub enum ObjectRef { Stable(StableId), Path { document: Option<DocumentKey>, path: Text }, Handle(EntityHandle) }
impl ObjectRef { pub fn parse(text: &str) -> Result<Self, SceneError>; pub fn write_text(&self, out: &mut String); }

pub enum SceneError { FormatTooNew, ParseFailed(SourceSpot), TypeVersionTooNew(SourceSpot), MigrationMissing(SourceSpot),
                      CompositionCycle, DocumentNotFound, ObjectIdDuplicate, DocumentIdDuplicate, AmbiguousPath,
                      ReadOnly, UnsavedChanges, FileChangedOnDisk, Conflict(ConflictReport), DepthExceeded, WrongTrack(TrackId),
                      Reflect(ReflectError), Ecs(EcsError) }
pub struct SourceSpot { pub file: ProjectPath, pub line: u32, pub column: u32, pub object: Option<StableId> }
```

Ajouts de la seconde passe (§3.19, §3.20), esquisses :

```rust
// format::syntax and merge compile without the `engine` option (no world, no reflection)
pub struct SourceTree { /* header, settings by key, includes, variants, objects by StableId:
                           keys, blocks by stable type name (+ read version), fields by key,
                           overrides and tracks by (target, component, field), meta by key, comments */ }
pub fn read_source_tree(text: &str, out: &mut SourceTree) -> Result<(), SceneError>;   // syntax only
pub enum ConflictKind { Field, Key, Override, Track, Meta, Comment, RemovedAndChanged, DuplicateId,
                        VersionSplit, LayoutChanged }
pub struct MergeConflict { pub kind: ConflictKind, pub object: Option<StableId>, pub component: Option<Text>,
                           pub field: Option<Text>, pub base: Option<Text>, pub ours: Option<Text>, pub theirs: Option<Text> }
pub struct MergeReport { pub conflicts: Vec<MergeConflict> /* tool side, out of any frame */ }
/// Three-way merge by identity, component and field; the output is canonical, never with markers.
pub fn merge3(base: &SourceTree, ours: &SourceTree, theirs: &SourceTree,
              out: &mut String, report: &mut MergeReport) -> Result<(), SceneError>;
pub enum DiffEntryKind { ObjectAdded, ObjectRemoved, ObjectMoved, ObjectRenamed, ComponentAdded, ComponentRemoved,
                         ComponentMigrated, FieldChanged, OverrideChanged, TrackChanged, MetaChanged, SettingsChanged }
pub fn diff_trees(a: &SourceTree, b: &SourceTree, sink: &mut dyn FnMut(&DiffEntry));   // readable paths in each entry
// SceneError gains: AssetPathRefused(SourceSpot), PathTooLong, ReservedKeyKept (a warning), ConflictsPresent
```

Ajouts de la troisième passe (§3.22), esquisses :

```rust
// cells (§3.22.1): fingerprint of the cooked authority content and its generation version
pub struct CellFingerprint(pub ContentHash);
/// Pure: the same canonical source and the same delta give the same batch, byte for byte; runs off the step.
pub fn project_cell(source: &SourceTree, delta: Option<&SourceTree>, out: &mut CreationBatch) -> Result<CellProjection, SceneError>;
pub struct CellProjection { pub version: ContentHash /* fingerprint and delta, for BatchOrigin::Cell */, pub objects: u32 }
// in-memory serialisation, the second input of the migration step (§3.22.5)
impl SourceTree { pub fn from_world_saved(world: &World, types: &TypeFilter, out: &mut SourceTree) -> Result<(), SceneError>; }
// game save (§3.22.6): photo at the boundary of the authority track, written in the background through persist
pub struct SavePhoto { /* block copies of the columns that carry saved fields; capacity kept */ }
pub fn take_save_photo(world: &World, out: &mut SavePhoto) -> Result<SavePhotoReport, SceneError>;  // one step, never cut
pub fn write_save(photo: &SavePhoto, ctx: &mut PersistCtx<'_>, target: &SaveTarget) -> Result<(), SceneError>;  // background task
// SceneError gains: CellDeltaBaseChanged, LiteralTextRefused(SourceSpot), SaveNewerThanGame { file: u32, game: u32 }
```

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| commande `scene.*` de lecture sur un document | nœud de lecture partagé de la frontière de sa **piste d'édition** (`frame.md` §3.7, nœud 2) | début du pas de cette piste | lecture du monde de cette piste, donc de sa ressource privée |
| commande `scene.*` d'édition : plan, application au document, pas, projection dans ce monde | nœud exclusif de frontière de la piste d'édition (nœud 1), l'une après l'autre | début du pas | `&mut World` de cette piste, par `WorldAccess` (R1) |
| essai à blanc | idem, nœud de lecture | — | lecture seule ; le plan est pur |
| suite d'une édition longue (§3.14) | nœud 1 des frontières suivantes de la piste d'édition, comme suite interne | sous le budget des commandes, l'échéance vérifiée entre deux objets | `&mut World` ; les autres commandes sur le document attendent |
| relecture d'un document (`scene.reload`, `scene.changes.clear`) | travail de fond (lecture, décodage, différence ; pour `scene.changes.clear`, la copie du document abandonné aussi), puis nœud S4 de la piste d'édition (remplacement, `scene.reload`) ou frontière de la piste d'édition en tranches sous le budget (un pas, `scene.changes.clear`, amendement 20) | après la commande | comme un chargement ; comme une édition longue |
| enregistrement : toutes les tranches sales par un seul `replace_files` (temporaires, synchronisation, fiche de reprise, copies gardées, renommages : `commandes.md` §3.4.1) | tâche déclarée bloquante, famille de service | après l'instantané | un enregistrement à la fois par document |
| paquets de projection vers un autre monde | produits par la frontière de la piste d'édition, appliqués par la frontière de la piste cible | premier pas que la cible n'a pas commencé | file datée de la piste cible, un consommateur (§3.15) |
| commandes globales (`scene.open`, `scene.list`, `scene.document.*`…) ; création et retrait d'une piste pour un document | lot de service de la piste principale, nœud S2 (commandes globales) | après le lot où elles sont acceptées | le catalogue, prêté au seul S2 : un écrivain |
| lecture et écriture d'un fichier | tâche déclarée bloquante, famille de service seulement | après `scene.open`, pendant `scene.save` | tampons possédés ; fin rendue par la fin du travail |
| découpage, décodage, migration, validation, résolution, préparation des lots, sérialisation | **travaux de fond en pas** (`ordonnanceur.md` §3.13) : famille de service, et workers de frame quand aucune étape ne tourne | pendant un chargement ou un enregistrement | chaque travail possède ses entrées et ses sorties (`'static`) ; `should_yield()` entre deux blocs ; aucun verrou |
| réservation des handles d'un chargement, installation d'un document, application d'une projection volumineuse ou d'un paquet en retard, retrait d'une scène, suite d'un instantané | nœud S4 « projection de scène » du **lot de service** de la piste (`frame.md` §3.8), demandé seulement si la boîte de la piste n'est pas vide (une lecture atomique) | entre deux lots de pas, sous `ecs.apply.batch_budget_fraction` du pas nominal, borné par ce qui reste de `frame.service.budget_fraction` | `&mut World`, entrée possédée du lot ; tout l'état par piste est dans ce monde |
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
| index identité → objet | `FastMap<StableId, ObjectSlot>` (`core.md`) | ≈ 32 octets par objet `[à mesurer : bench/scene-document, B4]` |
| valeurs des composants | **une colonne typée par type de composant** (`DetachedColumn` de `ecs.md` §3.8 : `Vec<T>` derrière une colonne effacée, qui copie ses lignes vers celles d'un `CreationBatch`), avec l'objet propriétaire de chaque ligne | la taille du type, plus 4 octets |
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
`reglages.md`, `0ccf7b2`). Ce que deviennent les bornes de ce design quand le processus a peu de
mémoire :

| Borne | Règle | 512 Mio permis | 4 Gio permis |
|-------|-------|---------------:|-------------:|
| pointe d'un chargement (environ deux fois les valeurs, plus le texte d'une tranche par travail) | estimée avant de décoder, depuis la taille des fichiers (amendement 27 point 3) : `scene.load.read_peak_ratio` fois le texte (le facteur relevé par Q-SC3, lecture : 1,04 fois le fichier, texte compris), plus deux copies des valeurs (les lots, puis le monde), chacune au plus la taille du texte ; B2 la vérifie ; le chargement n'est lancé que si elle tient dans `scene.load.memory_margin_fraction` de ce qui reste permis, sinon `scene.memory_insufficient` (estimation, place restante), avant toute allocation | une scène de l'ordre de 10⁵ objets `[à mesurer : B2]` | de l'ordre de 10⁶ |
| boîte sortante par cible | `scene.projection.outbox_max_bytes`, dérivée de `memory.allowed_bytes` | 8 Mio | 64 Mio |
| catalogue des documents | 64 Kio réservés, puis doublement | idem | idem |
| historique | `history.max_bytes` par document, `machine = none` (`commandes.md`) : et, pour tous les historiques du processus, `history.max_total_bytes`, un huitième de `memory.allowed_bytes`, tenu par le nœud S5 de chaque piste (`commandes.md` §3.8.2, §9.4) | 64 Mio | 512 Mio |
| sous pression (`memory.pressure` haute) | un chargement nouveau attend que la pression retombe (`scene.status` le dit) ; `trim` rend les tampons de décodage gardés et les réserves de paquets | — | — |

**Budget d'allocation.**

| Chemin | Allocations |
|--------|-------------|
| frame sans commande `scene.*`, documents ouverts ou non | **0** (aucun système, aucune lecture) ; test `idle_scene_allocates_nothing` sous l'allocateur de comptage de `core.md` |
| un geste en cours (un glisser : chaque image écrit le même champ, `absorb` remplace en place) | **0**, y compris avec une seconde cible : le paquet est écrit dans un tampon pris d'une réserve par cible, rendu vide par la piste cible par une file de retour (un producteur, un consommateur), capacité gardée ; il voyage comme suite interne, valeur possédée de taille fixe déplacée dans l'entrée de la file, sans copie ni allocation (`commandes.md` §3.7.1) ; test `gesture_edit_allocates_nothing` (une et deux cibles) |
| un pas nouveau (une commande d'édition hors geste) | **une** allocation : la boîte du pas (`Box<dyn UndoEntry>`, forme de `commandes.md` §3.8.2, qui écrit qu'une commande `edit` n'est pas sans allocation) ; ses données vont dans l'arène de pas du document, réservée par blocs de `scene.edit.step_arena_block_bytes` ; les tables du document gardent leur capacité ; test `field_edit_allocates_one_step_box` (une et deux cibles) |
| une création d'objets | les tables du document grandissent par doublement, compté et visible (`scene.status`) |
| tranche d'application dans un lot de service | celles de l'ECS (`CreationBatch` : 0 tant qu'un bloc a de la place, `ecs.md` §3.11) |
| tâches de service | permises (hors frame), réutilisées d'un travail à l'autre |

**Quand rien ne change** : rien. Pas de sondage du disque, pas de comparaison périodique entre
document et monde, pas de minuterie ; l'index des documents ne se relit que sur commande en P1
(la surveillance des fichiers est à P4, `assets-registre-et-cook`, limites).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Le document est un ensemble de tableaux indexés par handles générationnels (`ObjectSlot`) et par identités (`StableId`), sans `Rc`, `Arc` ni pointeur ; aucune collecte : un objet retiré l'est par la commande qui le retire, ses entités par la projection ; décharger une scène ne parcourt pas le monde | relecture du code (aucun `Rc`, `Arc`) ; test `unload_touches_only_its_entities` (compte des entités visitées) |
| D2 | oui | Lecture, décodage, migration, résolution et sérialisation en tâches de service parallèles, découpées en octets ; aucun thread à soi ; aucun verrou partagé | test `load_same_document_1_and_n_workers` (même document, même empreinte du monde) ; `bench/scene-document` B1 à 1, 2, 4, 8 workers |
| D3 | oui | Aucun système de scène dans le graphe de simulation ; seuls des nœuds de lot de service bornés en fraction du pas, entre deux lots de pas ; aucune attente entre étages | `bench/scene-document` B2 (part de la frame) ; C-5 (`frame.md`) |
| D4 | oui | Aucune allocation quand aucune commande ne touche une scène ni pendant un geste ; une seule par pas nouveau (la boîte du pas) ; paquets dans des tampons recyclés ; colonnes typées, pas d'allocation par valeur ni par objet | tests `idle_scene_allocates_nothing`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box` (allocateur de comptage de `core.md`) |
| D5 | oui | Lecture et écriture conduites par la réflexion statique de `ecs.md` : **aucune ligne de code par composant** ; migrations déclarées en données | test `new_component_round_trips_without_scene_code` (un type de test dérivé, jamais nommé dans `t3dd_scene`, s'écrit et se relit) |
| D6 | non | sans objet : aucun shader, aucun pipeline | — |
| D7 | non | sans objet : aucun rendu | — |
| D8 | non | sans objet : aucune ressource GPU | — |
| D9 | oui | Migrations, surcharges et variantes sont des données ou des fonctions Rust compilées ; aucun langage interprété ; un lot de commandes n'est pas un langage (`commandes.md` §3.7.2) | relecture ; aucun interpréteur dans les dépendances |
| D10 | oui | Itération rapide : une scène s'ouvre sans être réécrite ; un enregistrement ne réécrit que les tranches modifiées ; renommer un type ne demande pas de réécrire les documents (alias) ; une édition se projette en O(changement) | `bench/scene-document` B5, B7 ; test `rename_type_reads_old_documents` |
| D11 | non | relève de P8 (mode Play en processus enfant) ; ce design le prépare : le document est séparé de tout monde qui simule, et une partie tourne sur son propre monde (§3.11) | test `simulation_changes_not_saved` |
| D12 | oui | Positions `f64` écrites sans perte ; identités stables d'où dérive l'identité réseau, les mêmes sur toutes les machines ; tranches par identifiant et lecture sélective pour le monde partitionné | test d'aller-retour à 2⁴² unités de l'origine ; test `derived_ids_same_on_all_machines` (valeurs figées dans le test) ; depuis DEC-136 : `same_identities_any_composition`, `server_skips_client_only_modules_silently`, `document_fingerprint_is_stable` (§3.18) |
| D13 | oui | Chargement en tâches de service, lu en flux sans arbre, application par tranches ; le format cuit sans désérialisation vient en P4 depuis la forme résolue (§3.17) | `bench/scene-document` B1, B2 ; banc préparatoire `prep-scene-formats` Q-SC1 à Q-SC3, mesuré (§12) : lecture en flux bloc par bloc à 1,04 fois la taille du fichier en mémoire |
| D14 | oui | Une crate, sans macro procédurale, sans script de build ; cinq dépendances directes : `toml_parser`, `toml_writer`, déjà dans la chaîne de `toml_edit` que lie `t3dd_settings`, et, retenues par la mesure (§12), `zmij` et `memchr`, déjà dans `Cargo.lock`, et `ryu` (DEC-221, une petite crate sans dépendance) ; `rustix` n'entre pas (règle 6) ; aucune API publique générique | C-1 ; `cargo xtask crate-graph` |
| D15 | oui | Tranches d'application bornées en **durée**, un groupe entier ou rien ; le mode `at_once` ne fait sa frame longue que quand on le demande ; aucune collecte globale au retrait | `bench/scene-document` B2 : p99 de la tranche ≤ budget + un groupe ; test `at_once_stops_only_its_track` (le mode `at_once` n'arrête que sa piste ; amendement 21) |
| D16 | oui | Module sans commande : aucun travail ; une édition ne projette que ce qu'elle change ; un enregistrement sans changement n'écrit rien ; rien n'est sondé | tests `idle_scene_costs_nothing` (compteurs du module à zéro sur 10⁴ frames), `save_unchanged_writes_nothing` ; `bench/scene-document` B8 |

Défauts locaux relevés par les specs (ceux du modèle objet en mémoire, `OBJ-F1` à `OBJ-F24`, sont
à `ecs.md`) :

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
| `STR-F3` post-initialisation sur le thread de jeu | aucune étape de scène ne demande le thread principal ; ce qu'un module fait à l'apparition d'un composant est une réaction de l'ECS (`ecs.md` §3.6), ordonnancée comme les autres systèmes | relecture |
| `STR-F4` le chargement bloquant est courant | il n'existe pas : `scene.open` est un travail de fond ; même `at_once` décode hors de la frame | test `open_never_blocks_boundary` |
| `AST-F6` identité liée au chemin, redirections matérialisées | §3.10 | test `rename_keeps_links` |
| `AUT-F7` pas de transaction ni d'essai à blanc par défaut | chaque édition est un pas ; chaque commande d'édition a son plan (§3.14) | test de parité de `commandes.md` (`plan` exigé) |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement | MUST | oui | valeurs du document en colonnes par type ; enregistrements d'objets denses | mesurable |
| `T-CPU-2` SIMD | MUST | **oui, aux deux endroits, retenus par la mesure avant la porte** (règle 7, §12) | l'analyse du texte (option `simd` de `toml_parser`, qui active la recherche vectorisée de `winnow` par `memchr` : 3,70 s au lieu de 3,94 s pour 10⁶ objets dans la forme du moteur, au-delà du bruit de peu), et le découpage en blocs (recherche de `[[object]]` par `memchr::memmem` : 34,6 ms au lieu de 283 ms ; sans elle, le découpage pèserait 29 % de la lecture parallèle à 8 threads). Le reste n'est pas une boucle de calcul : la copie des colonnes vers les lots de création est un `memcpy` par colonne, déjà vectorisé par la bibliothèque standard | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui | arène d'octets par historique et pour les blocs gardés ; tampons de décodage réutilisés ; arène de tâche (`core.md`) pour le travail d'une tâche de service | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | oui, par l'ordonnanceur | tout le travail lourd sur la famille de service ; la frame garde ses cœurs | adaptée (classes de qualité de service) |
| `T-CPU-5` files sans verrou | MUST | oui | résultats des tâches par les files de fin ; aucun verrou entre la frame et les tâches | mesurable |
| `T-CPU-6` pas fixe | MUST | sans objet | le module n'a pas de système à pas fixe | — |
| `T-CPU-7` grandes pages | SHOULD | non | aucune grande table chaude parcourue à chaque frame | spécifiée seulement |
| `T-CPU-8` changements différés en lot | SHOULD | oui | la projection passe par `CreationBatch` et par les changements de l'ECS dans le lot de service | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | lecture, écriture, décodage, sérialisation hors frame ; tranches bornées | mesurable |
| `T-PIL-1` registre unique | MUST | oui | toutes les commandes de §9 déclarées par le mécanisme de `commandes.md` | mesurable |
| `T-PIL-2` sans fenêtre | MUST | oui | tout le module tourne dans un hôte sans fenêtre, et dans l'outil `t3dd` | mesurable |
| `T-PIL-3` parité des surfaces | MUST | oui | test de parité de `commandes.md` | mesurable |
| `T-REG-1` registre de réglages | MUST | oui | réglages de §9 déclarés par `reglages.md` | mesurable |
| `T-REG-3` couverture des réglages | MUST | oui | test de couverture de `reglages.md` | mesurable |
| `T-NET-1` réseau : mêmes identités sur le serveur et le client | SHOULD (P9) | préparé (DEC-136) | §3.18 : identités du document, modules sautés sur un hôte serveur, empreinte de la forme résolue | mesurable (le test d'identités) |
| `T-IO-1` E/S du système (P4) | MUST en P4 | plus tard (P4) | en P1, une tâche de service bloquante ; l'interface de lecture (`DocumentResolver`, tampons possédés) est celle que P4 branchera sur Metal IO | spécifiée en P1 |
| `T-IO-2` formats lisibles sans désérialisation, adressés par contenu (P4) | MUST en P4 | préparée | forme résolue canonique et empreintes par objet (§3.17) | spécifiée en P1 |
| `T-DOC-5` fusion à trois voies champ par champ et pilote de git | MUST | **oui** (seconde passe) | `merge3` sur l'arbre de source, conflits listés dans le document, `t3dd merge-driver`, diff sémantique (§3.19) | `prep-scene-fusion` mesurable ; tests `merge3_*` |
| `T-DOC-6` fichiers d'or ; écrire du TOML 1.0, lire le 1.1 | MUST | **oui** | `tests/golden/<version du format>/` ; écrivain 1.0, lecteur 1.1 (§3.4) ; le test d'un lecteur indépendant dans `cargo test` est remplacé par `golden_files_are_writer_output` (scene-L1, Rust seul : chaque fichier d'or réécrit à l'identique), et la lecture par `tomllib` est l'étape `toml-1-0` de `core-LT7` (DEC-189 ; règle 03 amendée dans ce sens) | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output` (L1) ; étape `toml-1-0` |
| `T-DOC-7` format cuit choisi en P4 sur mesures | SHOULD | **oui** | seules la forme résolue et son empreinte sont garanties (§3.17) | `prep-cuisson-formats` en P4 |
| `T-DOC-8` écriture sans perte par plateforme | SHOULD | **oui** | mécanisme commun de `commandes.md` §3.4.1 ; table de §3.21 | macOS mesuré ; Linux, Windows conçus (`prep-durable-plateforme`) |
| `T-REG-4` schéma des composants dans le projet, directive `#:schema` | SHOULD | **oui** | `scene.schema.generate`, directive en tête de fichier (§3.4, §3.19) | test `scene_schema_validates_golden_files` |
| `T-PIL-5` texte du document « non fiable » | MUST | **oui** | noms, textes des champs, commentaires, clés de source, métadonnées, blocs gardés : marqués `untrusted` dans les résultats de §9 | tests de schéma de `commandes.md` |
| `T-IO-3` identité d'asset indépendante du chemin | MUST | **oui** (sa part) | un lien vers un asset est un `AssetRef` de 128 bits, jamais un chemin (§3.10) ; le fichier d'accompagnement est à P4 | test `asset_path_refused` |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | temps des pistes en ticks entiers à une `Rate`, instants en `RationalTime` (§3.20) ; un code temporel s'écrit avec son format | `prep-pistes` ; fichiers d'or |
| `T-FILM-3` séquenceur à pistes : le format | MUST | **oui** (format) | `[[object.track]]` (cible par identité stable, propriété, courbe), `kind` de courbe ouvert, `time_offset`, `time_scale`, `sublayers` réservés (§3.20) ; le séquenceur est à P6e | `prep-pistes` ; `unknown_curve_kind_kept`, `track_merged_by_target` |
| `T-FILM-10` espace colorimétrique sur chaque couleur | MUST | **oui** (sa part) | une couleur du document s'écrit avec l'espace que sa réflexion déclare (`ecs.md` §3.14) ; jamais devinée à la lecture | tests du lecteur (L1) |
| `T-CAO-4` grandes maquettes, projection partielle | MUST | **oui** (sa part) | `load = "deferred"` et `scene.projection.add {objects}` (§3.20) ; instances pour les pièces répétées (§3.6) | `deferred_subtree_not_projected_until_added` (L4) ; `prep-grande-maquette` |
| `T-CAO-5` métadonnées de BIM et clé de la source | SHOULD | **oui** (sa part) | `[object.meta]` (le `meta.properties` de la technique), jamais projeté sauf à la demande ; `source_key` dans l'enregistrement d'objet (§3.20) | `meta_never_projected` (L4), `source_key_found` (L2) ; réimport : P4, P11 |
| `T-CAO-9` unités photométriques | SHOULD | **oui** (sa part) | une valeur s'écrit dans l'unité que la réflexion déclare, dont `PhotometricUnit` ; clés `meters_per_unit`, `source_units`, `up_axis` réservées (§3.20) | `reserved_keys_round_trip_bytes` (L1) |
| `T-MON-5` contenu d'autorité d'une cellule, chargement daté | MUST | **oui** (sa part) | empreinte de cellule, projection pure `project_cell`, entrée par l'origine `Cell` et non par S4 (§3.22.1) ; le service est à P6 | `cell_projection_is_pure` (L4) |
| `T-MON-7` identités des objets générés | MUST | **sa part** | `StableId` = empreinte (graine, clé, règle, index) par la fonction du socle (§3.22.1) | test du générateur (`core.md`) |
| `T-MON-15` sauvegarde par écarts de cellule | MUST (P4, P6, P9) | **le format** | document `t3dd.cell_delta.v1` lu, gardé, fusionné ; base périmée gardée, jamais appliquée (§3.22.1) ; la migration et l'écriture par région sont à P4 et P6 | `cell_delta_round_trips`, `cell_delta_base_mismatch_kept` (L1) |
| `T-UI-9` interface en document à identités stables, clés de texte | MUST | **oui** (sa part) | écran `purpose = "ui_screen"`, chemin stable par élément, genre `text_key`, chaîne littérale refusée (§3.22.2) ; navigation et focus à P3b | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2) |
| `T-AUD-4` commandes sonores datées | MUST | **sa part** | piste de son : cible, propriété, courbe `event` en ticks d'une `Rate` (§3.22.3) | `sound_track_event_curve_round_trips` (L1) |
| `T-EFX-2` la sauvegarde ne porte jamais l'état des particules | MUST | **oui** (sa part) | l'effet se sauve par sa graine et son repère facultatif (§3.22.4) | `effect_instance_round_trips_seed` (L1) ; test de P6b |
| `T-JEU-5` le même pas de migration pour le fichier et le rechargement | MUST | **oui** | `SourceTree::from_world_saved`, champs `saved` seule frontière (§3.22.5) | `migration_same_from_file_and_memory` (L6) |
| `T-JEU-17` sauvegarde : photo à la frontière, écriture de fond atomique | MUST | **oui** (sa part) | document `t3dd.save.v1`, photo sous `scene.save_game.photo_budget_fraction`, écriture par `persist` (§3.22.6) ; emplacements et stockage à P7 | `save_photo_is_one_step`, `save_written_atomically` (L6) ; `prep-sauvegarde-fond` (P7) |
| `T-JEU-18` migrations de sauvegarde par version, fichiers d'or | MUST | **oui** | mêmes fonctions de migration, fichiers d'or par version, plus récente refusée, réécrite à la sauvegarde suivante (§3.22.6) | `save_golden_files_open_current`, `save_newer_than_game_refused` (L1) |
| `T-EDI-4` un historique par document, gestes fondus, entrées par tuiles, structures persistantes à nous | MUST | **sa part** | pas de scène par clés et par champ (§3.14) ; données lourdes de pinceau hors du texte, désignées par `AssetRef` (§3.22.7) ; l'historique et les tuiles sont à `commandes.md` §3.18.6 ; `rpds` et `imbl` refusés | `heavy_inline_refused_at_save` (L6) ; `tile_diff_entry_all_or_none` (`commandes-L1`) |
| `T-EDI-5` quatre états de champ, cible explicite pour « appliquer » et « rétablir », surcharges orphelines avec leur raison | MUST | **oui** (sa part) | `scene.object.field_state` (`own`, `inherited`, `overridden`, `mixed`), `scene.override.apply {level}` et `scene.override.remove {target \| all}` obligatoires, `scene.overrides_orphaned` (§3.22.7, §9) | `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` (L7) |
| `T-WEB-5` aucun accès direct aux fichiers dans le cœur ; une interface de stockage asynchrone (les deux chemins de DEC-215) | MUST | **oui** (sa part) | lecture et écriture par `StorageBackend` (§3.22.8) ; au chemin 1, la réalisation est le stockage de Trillion3D ; au chemin 2, `WebStorage` | `scene_round_trip_on_memory_storage` (L6) ; `prep-web-storage` (P8b) |

Proposition d'identifiants pour les techniques retenues ci-dessous (à ajouter à
`03-techniques-de-pointe.md` une fois le design validé, à la demande du mainteneur) : `T-DOC-1`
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
| Le conflit comme donnée, pas comme fichier cassé (`jj`) | `etude-equipe.md` §2.6, §3.3 | un fichier toujours valide après une fusion | **oui** : table `[[merge_conflict]]` (§3.19) | `merge3_same_field_conflict_listed` |
| Temps rationnel (valeur et cadence) d'OpenTimelineIO ; échantillons, splines et décalages de couche d'USD (aperçu des splines depuis 25.08) | documentation d'OTIO et forum d'AOUSD, lus par `etude-usages-hors-jeu.md` §2.1 | un séquenceur sans migration des documents | **oui, en réserve** : temps en ticks entiers et `Rate`, pistes, types de courbes ouverts (§3.20) | `prep-pistes` |
| TOML 1.1 (décembre 2025) ; `tomllib` de Python lit le 1.0.0 jusqu'à 3.14 et le 1.1.0 à partir de 3.15 | https://toml.io/en/v1.1.0 ; https://docs.python.org/ko/3.15/library/tomllib.html (lu le 2026-11-18) | des fichiers que tout outil ouvre | **oui** : écrire du 1.0, lire le 1.1, lecteur de contrôle épinglé (§3.4, DEC-189) | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output` (L1) ; étape `toml-1-0` (`core-LT7`) |
| Schéma JSON désigné par une directive `#:schema` (Tombi) | https://tombi-toml.github.io/tombi/docs/json-schema (lu par l'étude) | coloration, complétion et erreurs dans tout éditeur de TOML | **oui** (§3.4, §3.19) | `scene_schema_validates_golden_files` |
| L'identité d'un objet placé dans une scène, la même sur le serveur et le client, tirée d'un hachage de son identité dans l'éditeur (Netcode for GameObjects : `GlobalObjectIdHash` ; les rapports d'anomalie montrent des hachages qui diffèrent entre l'éditeur, la scène et un serveur dédié) ; DEC-136 | https://docs.unity3d.com/Packages/com.unity.netcode.gameobjects@2.11/manual/components/core/networkobject.html (lu le 2026-11-18) ; https://issuetracker.unity3d.com/issues/the-globalobjectidhash-on-the-networkobject-component-is-different-from-its-prefab-when-the-prefab-is-put-into-the-hierarchy | un niveau chargé de la même façon partout | **oui, et au-delà** : l'identité est celle du document (`StableIdentity`), jamais tirée de la construction ni de l'hôte ; un module absent d'un hôte serveur est sauté sans changer une seule identité, et l'empreinte de la forme résolue le prouve (§3.18) | `same_identities_any_composition`, `scene.get_fingerprint` |

**C-10 et C-11.** Le module n'ajoute aucun système au graphe de frame et ne travaille pas quand rien
ne change : sa contribution à C-10 est nulle, ce que montre C-5 (`bench/scene-immobile-cpu` de
`frame.md`, scénario avec une scène ouverte). C-11 est sans objet.

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Le niveau est la source unique de vérité ; les éditions sont des fonctions pures ; le résultat d'une action se lit dans le document (étude §3.4, §5) | **retenu** (§3.3, §3.14) | `reproject_gives_same_content` |
| La projection compare toutes ses entrées au document à chaque synchronisation (étude §5) | **dépassé** : projection par ensemble de changements, O(changement) (§3.11) | `bench/scene-document` B6 |
| Exception « l'objet mène » pendant un glisser (étude §5) | **dépassé** : un glisser est un geste de commandes ; le document mène toujours (§3.11) | test `drag_is_one_step_document_leads` |
| Format JSON simple, version de format et migration à la lecture (`LEVEL_VERSION`, étude §5) | **dépassé** : une version de format **et** une par type, pas déclarés et testés ; commentaires gardés (JSON n'en a pas) | `every_migration_step_has_a_fixture` |
| Un historique par document ; pas nommé d'après l'action ; geste comme jeton ; une commande sans effet ne pousse rien (étude §4) | **retenu** (§3.14), avec l'annulation d'un pas précis en plus | tests de §12 |
| Deux appels d'agent sur les mêmes objets fusionnés en un seul pas, par identifiant de contenu (étude §4.6) | **dépassé** : l'identité du pas est celle de l'appel (`commandes.md`) ; le regroupement n'existe que dans un geste ouvert | `two_calls_same_objects_two_steps` |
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
| objets, hiérarchie, noms, identités | gardés : `export-web.md` part de la forme résolue (§3.17) ; les identifiants deviennent les identifiants textuels du document de niveau de Trillion3D ; la table de correspondance des types de composants est à lui (DEC-060) | gardés tels quels : le document, ou sa forme cuite, est lu par la scène elle-même |
| positions `f64` | réduites à la précision du document de niveau ; avertissement si une position sort de la plage que la cible garde | gardées |
| compositions, variantes, surcharges, inclusions | aplaties par la forme résolue ; la structure d'instance est perdue côté web, signalé avant l'export (T3D-8) | gardées |
| composants sans équivalent web, blocs gardés (modules absents) | listés avant l'export, jamais perdus en silence | gardés (blocs gardés comme en natif, §3.6) |
| réglages de scène | gardés si la table de `export-web.md` a l'équivalent, sinon listés | gardés |
| historique, commentaires | perdus : sans objet côté web (le source reste le document natif) | perdus dans un jeu livré, comme en natif |
| stockage (T-WEB-5) | celui de Trillion3D, derrière `StorageBackend` (`commandes.md` §3.18.7), pour ce que le module de jeu lit ou sauve | `WebStorage` (OPFS et IndexedDB) derrière `StorageBackend` (§3.22.8) |
| mêmes identités dans toute composition, modules sautés sur un serveur (DEC-136) | gardées : la page charge la scène comme un jeu ; aucun hôte serveur à l'export | gardées |

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3. Domaine `scene` (module `scene`) ; les
commandes `history.*` sont déclarées par `t3dd_command` (socle, point 10 du tour d'accord), avec
les verbes `undo` et `redo` retenus ; elles sont listées ici parce que ce design en fixe le sens pour
un document de scène. **Portée** (`commandes.md` §3.15) : toute commande qui nomme un document
ouvert en édition est `scope = track`, sur la **piste d'édition** du document, que l'enveloppe nomme
(`track`, la piste principale par défaut ; §3.15) ;
`scene.open`, `scene.create`, `scene.list`, `scene.status`, `scene.document.*`, `scene.migration.list`
et `scene.migrate`, `scene.validate`, `scene.diff` sur des chemins sont `scope = global` ;
`scene.projection.*` et `scene.close` d'une scène chargée en jeu visent la piste du monde nommé.
Toutes rendent l'enveloppe `t3dd.result.v1`. Arguments communs à toute commande d'édition : `document` (poignée, identité ou
chemin), `expect_revision?`, `expect_objects?`, `dry_run`. **Il n'y a pas de « document actif »**,
état caché qu'aucune commande ne montrerait : sans `document`, la commande vise le seul document
ouvert en édition sur la piste de l'enveloppe ; s'il y en a plusieurs ou aucun, elle rend
`scene.document_required` avec la liste des documents ouverts sur cette piste. Ce que l'éditeur
appelle « la scène courante » est un état de son interface (P3b), qui nomme toujours `document`. Un objet
se désigne par un `ObjectRef` (§3.8). Les résultats d'édition rendent `revision`, `step`, les
identifiants créés et les avertissements.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `scene.create` | `path?`, `layout?` | document neuf, vide, non enregistré : poignée, identité | `control` | non | `scene.opened` |
| `scene.open` | `path` ou `document_key`, `mode` (`edit`, `play`), `into` (`new_track`, une piste, ou rien), `read_only?`, `types?` (lecture sélective), `wait_ms?` | refusé sur une piste d'une paire en marche (`scene.pair_running`, §3.18, avec `frame.pause` pour débloquer) ; travail de fond ; à la fin : poignée, identité, révision, nombre d'objets et d'entités, erreurs et blocs gardés | `control` | non | `job.progress`, `scene.opened` (édition) ou `scene.loaded` (jeu), `scene.load_failed`, `scene.module_missing` |
| `scene.close` | `document`, `remove_entities?` | document fermé ; entités retirées ou laissées | `control` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec la commande qui enregistre) | **oui** (amendement 20 point 6 (e) ; amendement 22 point 2) : `undone_by = result` : le résultat rend `scene.open {path}`, qui rouvre le contenu, qui est le fichier ; pour un document ouvert en édition qui a des fichiers, un travail de fond compare d'abord les données de chaque fichier (taille, date, identité) à celles gardées à l'ouverture ou au dernier enregistrement, et relit l'empreinte d'un fichier qui a bougé : un fichier réécrit par un autre outil voit sa version en mémoire gardée en copie (origine `discarded`), et le résultat rend aussi `scene.reload {backup: n}` ; l'historique d'un document propre part (exclusion écrite de PIL-9) ; avec `remove_entities`, `scene.projection.add` reprojette | `scene.closed` |
| `scene.changes.clear` | `document` | changements non enregistrés abandonnés (amendement 20) : travail de fond (relecture du fichier, comparaison enregistrement par enregistrement, copie des fichiers que les changements touchent dans la réserve commune, un groupe ; amendement 20 point 6), puis un pas appliqué comme une édition longue à la frontière de la piste d'édition ; document propre ; résultat : pas, révision, comptes, rang de la copie gardée, `file_changed_since_open` ; `unchanged` si rien n'est à abandonner ; annulation : le pas (`history.undo`) et la copie (`scene.reload {backup}`) | `destroy`, `undo = step` | **oui** | `scene.changed`, `history.changed`, `scene.projected` |
| `scene.reload` | `document`, `backup?` (rang d'une copie dans la réserve commune de `commandes.md` §3.4.1) | document relu depuis son fichier, ou depuis la copie `backup` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec `scene.changes.clear` dans `hint_command`) ; sans `backup`, `unchanged` si le fichier n'a pas changé ; sinon historique vidé ; projection mise à jour par différence (§3.13) ; l'essai à blanc et le résultat disent `file_changed_since_open` et les pas qui partent | `control` | **oui** (amendement 20 point 6 (c) ; amendement 22 point 2) : quand le fichier a changé, la version en mémoire qu'il remplace est d'abord gardée en copie (origine `discarded`), et `undone_by = result` rend `scene.reload {document, backup: n}` qui la remet ; avec `backup`, la version remplacée est gardée de même ; l'historique d'un document propre part (exclusion écrite de PIL-9) | `scene.reloaded`, `history.changed`, `scene.projected` |
| `scene.save` | `document`, `overwrite?` | fichiers écrits, octets, révision enregistrée, copies gardées (une par tranche remplacée) ; `unchanged` si propre ; termine d'abord, par le mécanisme commun, une écriture coupée de ses fichiers (`persist.write_interrupted`, §3.13) | `persist` (travail de fond si gros ; toutes les tranches par un seul `replace_files`, qui garde la version précédente) | **oui** : la version remplacée de chaque tranche est dans la réserve (`backup.restore`, `scene.reload {backup}`) | `scene.saved` |
| `scene.save_as` | `document`, `path`, `switch?` (vrai par défaut) | chemin, identité neuve ; le fichier d'origine n'est pas touché | `persist` | **oui** sur un chemin qui existe : la version remplacée est dans la réserve ; non sinon | `scene.saved` |
| `scene.list` | `mode?`, `track?` | documents ouverts et scènes chargées : poignée, identité, chemin, mode, révision, propre ou non, cibles, piste d'édition, édition longue en cours, enregistrement interrompu ou mélangé | `observe` | non | — |
| `scene.describe` | `document` ou `path` | en-tête, format, disposition, types utilisés (versions lues, version du code, pas en attente), modules absents, blocs gardés, inclusions, compositions, réglages, erreurs, tailles | `observe` | non | — |
| `scene.status` | — | chargements et enregistrements en cours (progression, budgets consommés), mémoire par document, taille des historiques ; blocs non chargés pour l'hôte (`skipped_for_host`, DEC-136) | `observe` | non | — |
| `scene.get_fingerprint` | `document` | empreinte de la forme résolue (documents inclus et instanciés, versions et formes des types) ; un travail de fond si le document est gros (DEC-136, §3.18) | `observe` | non | — |
| `scene.validate` | `path` ou `document`, `deny?` (sortes de remarques qui font échouer : `filled`, `unknown`, `orphaned`…) | erreurs et avertissements par fichier, ligne, colonne ; rien n'est projeté | `observe` | non | — |
| `scene.migrate` | `paths` ou `documents`, `grave_filled?`, `drop_retired?`, `drop_unknown_fields?` | par document : pas appliqués, blocs gardés, fichiers écrits | `persist` | **oui** : la version remplacée de chaque fichier est dans la réserve (`backup.restore`) | `scene.saved` |
| `scene.migration.list` | `type?`, `module?` | pas déclarés : type, versions, résumé, forme | `observe` | non | — |
| `scene.diff` | `a`, `b` (chemin, document, ou `document@révision`), `limit?`, `format?` (`entries`, `text` ; seconde passe) | différences par identité, **sémantiques** (§3.19) : objets ajoutés, retirés, **déplacés**, **renommés**, composants ajoutés, retirés, migrés, champs avant et après, surcharges, pistes, métadonnées, réglages, chacun avec le chemin lisible de l'objet de chaque côté ; en `text`, une ligne par entrée | `observe` | non | — |
| `scene.merge` (seconde passe, DEC-143 ; verbe `merge` ajouté à `commandes.md` §9.3) | `base`, `ours`, `theirs` (chemins ou documents), `out?` (chemin ; sinon le résultat est rendu), `migrate?` (monter les blocs à la version du code avant de fusionner, dans un hôte), `dry_run` | conflits listés (sorte, objet, composant, champ, base, nôtre, leur) ; fichier écrit ; nombre de feuilles fusionnées | `persist` avec `out` (par `replace_file`), `observe` sinon | **oui** avec un `out` qui existe : la version remplacée est dans la réserve ; non sinon | — |
| `scene.conflict.list` | `document` | conflits de fusion gardés dans le document | `observe` | non | — |
| `scene.conflict.set` | `document`, `conflict`, `pick` (`base`, `ours`, `theirs`) ou `value` | conflit réglé et retiré de la table ; valeur effective | `edit` (un pas) | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.schema.generate` (T-REG-4) | `path?` (défaut `.t3dd/schema/scene.schema.json`) | chemin écrit, types couverts, empreinte | `persist` | **oui** sur un fichier qui existe : version remplacée dans la réserve ; non sinon | — |
| `scene.layout.set` | `document`, `layout` (`single`, `sharded`), `shards?` | disposition retenue, appliquée au prochain enregistrement | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.object.create` | `parent?`, `after?`, `objects` (nom, composants et valeurs, ou défauts), `copy_of?` | identités, chemins, poignées d'entité | `edit` | non | `scene.changed` |
| `scene.object.destroy` | `objects`, `with_children?` (vrai par défaut) | objets retirés, références devenues pendantes ; le plan dit les blocs gardés qui partent avec eux (amendement 21 point 12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed`, `scene.reference_dangling` |
| `scene.object.set` | `object`, `name?`, `parent?`, `after?` | état relu | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.object.get` | `object`, `types?` | identité, chemin, poignée, nom, parent, ordre, révision, composants (valeurs par la réflexion), blocs gardés, surcharges reçues | `observe` | non | — |
| `scene.object.list` | `parent?`, `with?`, `without?`, `changed_since?` (révision), `limit`, `cursor` | page d'objets, nombre total | `observe` | non | — |
| `scene.object.search` | `name?`, `path?`, `type?`, `id?` | objets trouvés | `observe` | non | — |
| `scene.component.add` | `object`, `type`, `value?` | valeur effective | `edit` | non | `scene.changed` |
| `scene.component.remove` | `object`, `type` | valeur retirée ; refusé sur un bloc gardé en lecture seule (`scene.component_read_only`, amendement 21 point 12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.component.set` | `object`, `type`, `value` ou `field` + `value` | valeur effective ; bornes vérifiées par la réflexion (`invalid_arguments`, champ et plage) ; refusé sur un bloc gardé en lecture seule (`scene.component_read_only`, amendement 21 point 12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.component.get` | `object`, `type`, `field?` | valeur | `observe` | non | — |
| `scene.instance.create` | `parent?`, `source` (chemin ou identité), `variant?`, `placement?` | identité de l'instance, objets dérivés | `edit` | non | `scene.changed` |
| `scene.instance.set` | `object`, `variant?`, `source?`, `detach?` | état relu ; avec `detach`, identités des objets copiés | `edit` | **oui** : un pas (`history.undo`) ; les surcharges abandonnées au détachement sont dites et rendues par l'annulation | `scene.changed`, `scene.overrides_orphaned` |
| `scene.instance.get` | `object` | source, variante, surcharges (appliquées, orphelines), objets dérivés | `observe` | non | — |
| `scene.override.set` | `instance`, `target` (chaîne), `type`, `field?`, `value` ou `add`, `remove`, `parent` (chaîne d'identifiants d'origine depuis l'instance, vide pour l'instance elle-même) et `keep_world?` (défaut : le réglage `scene.override.keep_world_default`, vrai ; la transformation locale est surchargée dans le même pas pour garder la place dans le monde) ; `variant?` (pour écrire dans une variante d'une composition) | surcharge posée ; refus `scene.override_parent_cycle`, `scene.override_parent_outside`, `scene.parent_transform_singular` (amendement 21) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.override.remove` | `instance`, `target` **ou** `all: true` (troisième passe : jamais implicite, `scene.target_required`), `type?`, `field?`, `orphaned?` ; pour une surcharge `parent`, `keep_world?` (amendement 21 point 8 (b)) | surcharges retirées | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.override.apply` (troisième passe, §3.22.7) | `instance`, `target`, `level` (document source ou variante, obligatoire), `type?`, `field?` | surcharge déplacée vers ce niveau, retirée de l'instance ; plan dans l'essai à blanc | `edit` (un pas par document touché, même groupe) | **oui** : un pas par document, défaits ensemble (`history.undo {group}`) | `scene.changed` |
| `scene.object.field_state` (troisième passe, §3.22.7) | `document`, `objects` (au plus `scene.field_state.max_objects`), `types?`, `fields?` | pour chaque champ : `own`, `inherited`, `overridden` ou `mixed`, et la valeur commune s'il y en a une | `observe` | non | — |
| `scene.snapshot.write` (troisième passe, §3.22.7, DEC-207) | `document`, `target?` (dans `.t3dd/local/play/`) | chemin écrit, empreinte de l'état ; éditions non enregistrées comprises ; le document n'est pas touché | `persist` | **oui** sur un fichier qui existe : version remplacée dans la réserve ; non sinon | — |
| `scene.override.list` | `instance`, `orphaned?` | surcharges, avec leur état | `observe` | non | — |
| `scene.variant.create` / `scene.variant.remove` | `name` | variante déclarée ou retirée (dans la composition) | `edit` | non / **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.variant.list` | `document` | variantes et leurs surcharges | `observe` | non | — |
| `scene.include.add` / `scene.include.remove` | `source` | inclusion posée ou retirée | `edit` | non / **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.include.list` | `document` | inclusions, état de résolution | `observe` | non | — |
| `scene.setting.set` / `scene.setting.clear` | `name`, `value` / `name` | valeur dans la table de scène, valeur effective et sa source (`reglages.md`) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed`, `setting.changed` |
| `scene.setting.list` | `document` | table de scène, entrées gardées d'un module absent | `observe` | non | — |
| `scene.identity.set` | `scope` (`document`, ou `object` + `occurrence`) | identités neuves, références internes remappées | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.world.import` | `world` (piste), `objects`, `types?` | champs copiés du monde vers le document | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.projection.add` / `scene.projection.remove` | `document`, `into` | cible ajoutée (travail de fond) ou retirée (entités retirées) | `control` | non / **oui** : `scene.projection.add` reprojette la cible depuis le document | `scene.projected` |
| `scene.projection.list` | `document?` | cibles, révision projetée, travail en attente | `observe` | non | — |
| `scene.projection.diff` | `document`, `world`, `types?` | champs `authored` qui diffèrent entre le document et le monde | `observe` | non | — |
| `scene.projection.set` (suite interne) | un paquet (§3.15) ou la fin d'un chargement, produits par le moteur ; pose la révision projetée d'un monde | révision appliquée, reste laissé au nœud S4 | `control` | **oui** : elle remplace des valeurs du monde par celles du document, qui reste la vérité ; le document la refait | `scene.projected` |
| `scene.document.list` | `roots?`, `refresh?` | index des documents du projet : identité, chemin, doublons | `observe` | non | — |
| `scene.document.check` | — | identités de documents en double, liens qui ne se résolvent pas, cycles | `observe` | non | — |
| `history.list`, `history.get`, `history.undo`, `history.redo`, `history.clear`, `history.restore` | **déclarées par `t3dd_command`** : leurs arguments, résultats, classes, codes et événements sont ceux de la table de `commandes.md` §9.1, la seule (passe de cohérence : `history.get {document, step}` y est déclarée, `history.list` y prend `limit?`) ; elles servent les documents de scène sans rien changer à leur forme | — | — | — | en plus de `history.changed`, le module émet `scene.changed` quand un pas défait ou refait touche un document de scène ; `history.get` rend les changements d'un pas tels que ce design les décrit (§3.14) |

**Fermées pendant un arrêt** (amendement 22 point 11 ; `core.md` amendement 25 points 271 et 274) : tant que le module a fermé ses modifications (une extinction à l'acte, ou la copie de l'arrêt du moteur), ces commandes rendent `module.stop_underway` (le moteur ou le module s'arrête ; rappeler la commande si l'arrêt est refusé) : `scene.changes.clear` ; `scene.conflict.set`, `scene.layout.set`, `scene.object.create`, `scene.object.destroy`, `scene.object.set`, `scene.component.add`, `scene.component.remove`, `scene.component.set`, `scene.instance.create`, `scene.instance.set`, `scene.override.set`, `scene.override.remove`, `scene.override.apply`, `scene.variant.create`, `scene.variant.remove`, `scene.include.add`, `scene.include.remove`, `scene.setting.set`, `scene.setting.clear`, `scene.identity.set`, `scene.world.import`, `scene.reload {backup}` (elle rend le document modifié, amendement 22 point 12 (d)) ; et `history.undo`, `history.redo` sur un document de scène (refusés par le pas de scène). Restent permises : `scene.save` et `scene.migrate` (elles ne perdent rien), `scene.create` (un document neuf est propre), `scene.reload` sans `backup` et `scene.close` (elles ne touchent qu'un document propre), les lectures.

**Sujets d'événements** : `scene.opened`, `scene.loaded`, `scene.load_failed`, `scene.closed`,
`scene.reloaded`, `scene.saved`, `scene.changed {document, revision, step, counts}` (un par pas,
pas un par objet), `scene.projected {document, world, revision}`, `scene.catalog_grown`, et les
signalements ci-dessous marqués « événement » ; `history.changed`, `history.trimmed` (de `t3dd_command`). Sans abonné, aucun ne coûte rien (`commandes.md` §3.7.3).

**Signalements : chacun a son canal** (rien ne se perd en silence, PIL-12). Un signalement d'une
ouverture qui **réussit** part deux fois : comme **avertissement** dans la réponse de la commande
(liste typée, avec fichier, ligne et objet) et comme **événement** pour qui suit le document sans
l'avoir ouvert. Une **erreur** fait échouer la commande.

| Code | Canal | Quand | Ce qu'il porte |
|------|-------|-------|----------------|
| `scene.module_missing` | avertissement et événement | ouverture : un composant d'un module que le projet ne prend pas ; **pas** pour un module que l'hôte n'accueille pas (`ModulesNotHosted` ; sur un serveur, un module qui ne nomme pas l'hôte `server`) : ces blocs sont comptés (`skipped_for_host`), sans avertissement (§3.18) | document, module, types, nombre de blocs |
| `scene.type_unknown` | avertissement et événement | ouverture : un type d'un module inconnu de l'annuaire | type, fichier, lignes |
| `scene.type_retired` | avertissement et événement | ouverture : un type retiré par son module | type, raison déclarée, fichier, lignes |
| `scene.field_filled` | avertissement et événement | ouverture : un champ absent rempli par son défaut (§3.5) | type, champ, valeur prise, nombre de blocs |
| `scene.field_unknown` | avertissement et événement | ouverture : un champ que le type ne connaît plus | type, champ, fichier, lignes |
| `scene.value_invalid` | avertissement et événement | ouverture : une valeur hors bornes ou de mauvais genre | fichier, ligne, champ, plage admise |
| `scene.migration_missing` | avertissement et événement | ouverture : un bloc ancien qu'aucun pas ne monte ; le document s'ouvre, le bloc est gardé en lecture seule | type, version lue, version du code, fichier, ligne |
| `scene.type_version_too_new` | avertissement et événement | ouverture : un bloc plus récent que le code ; même traitement | type, **version lue et version du code** (les deux, toujours ; amendement 21 point 11), fichier, ligne |
| `scene.object_id_duplicate` | avertissement et événement | ouverture : un identifiant deux fois dans un document | identifiant, les deux lignes |
| `scene.document_id_duplicate` | avertissement et événement | index ou ouverture : deux fichiers de même identité | identité, les deux chemins |
| `scene.document_not_found` | avertissement et événement à l'ouverture (un lien dont la cible manque : le document s'ouvre, le lien est gardé) ; **erreur** pour `scene.open` d'un document introuvable | — | identité visée, indication de chemin, document qui la cite |
| `scene.reference_dangling` | avertissement et événement | ouverture, et après une édition qui retire un objet | objet, type, champ, identifiant visé |
| `scene.overrides_orphaned` | avertissement et événement | ouverture, et quand une source change | instance, surcharges |
| `scene.settings_ignored` | avertissement et événement | ouverture : un document inclus ou instancié porte des réglages | document, entrées |
| `setting.module_absent_kept` | avertissement et événement (code de `reglages.md`) | ouverture : un réglage de scène d'un module absent | réglage, module |
| `scene.identity_collision` | avertissement et événement | projection : une identité déjà présente dans le monde | identité, identité dérivée donnée |
| `scene.already_projected` (amendement 27) | erreur | projection entière d'un document déjà projeté dans ce monde : refusée, celle en place reste | document, piste |
| `scene.nothing_asked` (amendement 27) | erreur | projection partielle qui ne nomme aucun objet | document |
| `scene.component_not_projected` (amendement 27) | avertissement | un composant d'un type sans valeur de départ, ou d'un type de lien, laissé hors du plan et compté | document, nombre |
| `scene.order_key_unusual` (amendement 27) | avertissement | ouverture : une clé d'ordre hors de l'alphabet | fichier, ligne, clé |
| `scene.source_key_too_long` (amendement 27) | avertissement | ouverture : une clé de source trop longue | fichier, ligne, clé |
| `scene.save_interrupted` | avertissement et événement | ouverture : une écriture coupée concerne des fichiers du document (`persist::pending_write`) ; le document s'ouvre éditable, sur la version que la reprise laissera (§3.13) | document, lot, tranches, `outcome` (`completes` ou `rolls_back`) |
| `scene.save_torn` | avertissement et événement | ouverture : une écriture coupée dont un fichier a changé depuis (l'état `persist.write_torn`) ; le document s'ouvre en lecture seule (§3.13) | document, lot, tranches, et `persist.pending.resume {batch, accept: true}` et `scene.reload {backup}` dans `hint_command` |
| `persist.write_interrupted`, `persist.write_resumed` (de `commandes.md`) | avertissement de la commande qui déclenche la reprise ; événement | le prochain enregistrement termine ou défait l'écriture coupée | lot, fichiers, `outcome` |
| `scene.reveal_downgraded` | avertissement | `at_once` demandé pour une piste qui joue | piste |
| `scene.catalog_grown` | événement | le catalogue a dépassé sa place réservée | nouvelle capacité |
| `history.trimmed` | avertissement et événement (de `t3dd_command`) | une borne de l'historique a retiré des pas | document, pas retirés |
| `scene.format_too_new` | erreur | ouverture d'un format plus récent que le moteur | version lue, version du moteur |
| `scene.parse_failed` | erreur pour un document **en jeu** (`scene.load.on_error = fail`) ; avertissement et événement en édition, où le bloc fautif est gardé | un texte qui n'est pas du TOML valide, un marqueur de conflit | fichier, ligne, colonne |
| `scene.pair_running` | erreur de la porte (condition de disponibilité, DEC-136) | `scene.open` vers une piste d'un groupe de plus d'une piste qui n'est pas en pause, ou une édition d'un document projeté vers une telle piste (§3.18) | piste, groupe, commande qui débloque (`frame.pause`) |
| `scene.composition_cycle`, `scene.depth_exceeded`, `scene.too_many_documents` | erreur | une composition qui se contient, trop profonde, ou trop de documents | la chaîne en cause |
| `scene.override_parent_cycle`, `scene.override_parent_outside` (amendement 21) | erreur | un nouveau parent posé par surcharge qui serait l'objet lui-même ou un objet sous lui ; un nouveau parent qui n'est pas un objet de la composition de l'instance qui porte la surcharge (un objet d'une autre instance, du document hôte, ou ajouté par le document hôte sous l'instance : amendement 21 point 8 (a)) | la cible, le parent demandé, la chaîne du cycle |
| `scene.parent_transform_singular` (amendement 21 point 8 (b)) | erreur | `keep_world` sous un nouveau parent dont la transformation dans le monde ne s'inverse pas (une échelle nulle) | la cible, le parent, son échelle ; `keep_world: false` dans `hint_command` |
| `scene.component_read_only` (amendement 21 point 12) | erreur | une édition qui remplacerait ou retirerait un bloc gardé en lecture seule (plus récent que le code, ou plus ancien sans pas de migration) | l'objet, le type, la raison, la version lue et celle du code ; « mets à jour le moteur » ou « déclare le pas de migration » dans `hint` |
| `scene.projection_held` (seconde passe, R-a) | avertissement et événement | un paquet de projection arrivé à une piste d'un groupe apparié en marche : retenu jusqu'à la pause (§3.18) | document, piste, révision |
| `scene.conflicts_present` (seconde passe) | avertissement et événement | ouverture : le document garde des conflits de fusion (§3.19) | document, nombre par sorte |
| `scene.asset_path_refused` (seconde passe) | avertissement et événement | ouverture : un chemin à la place d'une identité d'asset (§3.10) | fichier, ligne, champ |
| `scene.reserved_key_kept`, `scene.curve_kind_unknown` (seconde passe) | avertissement | ouverture : une clé réservée, une sorte de courbe inconnue, gardées telles quelles (§3.20) | fichier, ligne, clé |
| `scene.path_too_long`, `scene.document_path_case_clash` (seconde passe) | erreur ; avertissement | enregistrement d'un chemin trop long ; deux fichiers qui ne diffèrent que par la casse (§3.21) | chemin, système |
| `scene.cell_delta_base_changed` (troisième passe) | avertissement et événement | ouverture d'un écart de cellule dont la base n'est plus l'empreinte courante : gardé, jamais appliqué (§3.22.1) | cellule, base lue, empreinte courante |
| `scene.literal_text_refused` (troisième passe) | avertissement et événement | ouverture d'un écran : une chaîne littérale dans un champ `text_key` (§3.22.2) | fichier, ligne, champ |
| `scene.save_game_photo_over_budget` (troisième passe) | avertissement | la photo d'une sauvegarde a dépassé `scene.save_game.photo_budget_fraction` (§3.22.6) | durée, budget, nombre d'entités |
| `scene.save_newer_than_game` (troisième passe) | erreur | une sauvegarde plus récente que le jeu (§3.22.6) | version du fichier, version du jeu, type en cause |
| `scene.target_required`, `scene.heavy_inline_refused` (troisième passe) | erreur | « appliquer » ou « rétablir » sans cible ; un tableau inline au-delà de `scene.inline_array.max_values` à l'enregistrement (§3.22.7) | commande ou champ en cause |
| `scene.ambiguous_path`, `scene.document_required`, `scene.read_only`, `scene.unsaved_changes`, `scene.wrong_track` (la bonne piste dans `hint_command`), `scene.memory_insufficient` | erreur | une commande qui ne peut pas s'appliquer | ce qui manque, et la commande qui le règle |
| `history.selective_undo_blocked` (troisième passe) ; `history.step_conflict` (réservé au chemin sélectif, levé en P8) | erreur (de `t3dd_command`) | défaire un pas qui n'est pas le dernier, ou les pas d'un auteur : bloqué jusqu'à la lecture des brevets (T-NON-55) | raison, commande de l'annulation linéaire |
| codes généraux : `conflict` (dont « le fichier a changé depuis l'ouverture »), `not_found`, `stale_reference`, `id_conflict`, `invalid_arguments`, `pending` | erreur ou attente (`commandes.md`) | — | — |

Le test `signals_have_a_channel` parcourt cette table : chaque code est émis par son canal dans un
cas construit.

**Verbes** : tous dans la grammaire de `commandes.md` §9.3 (`reload` y est ; `apply`, `move` et
`restore` n'y sont pas pour la scène, d'où `scene.projection.set` et `scene.reload {backup}` ;
déplacer un fichier n'est pas une commande de P1) ; aucun verbe nouveau n'est demandé : charger et décharger passent par
`open` et `close` avec un mode, dupliquer par `create {copy_of}`, renommer et changer de parent par
`set`.

Ce qui ne peut pas être exposé : rien d'une action. `scene.projection.set` n'est pas offerte
aux clients : son argument est un paquet que seul le moteur produit (`commandes.md` §3.7.1, suite
interne) ; elle est inscrite au relevé des appels et un script la rejoue. Ce qu'elle fait se
demande par `scene.projection.add` et `scene.play.live_edit`. Le pilote de fusion de git
(`t3dd merge-driver`) est un point d'entrée de processus de l'outil `t3dd`, pas une commande : son
travail est celui de `scene.merge`, par la même fonction (§3.19, `commandes.md` §3.12.1).

**Seconde passe, arguments ajoutés** : `scene.projection.add` et `scene.projection.remove` prennent
`objects?` (projeter ou retirer des sous-arbres différés, §3.20) ; `scene.object.get` prend
`meta?` (§3.20) ; `scene.object.search` prend `source_key?` ; `scene.validate` prend
`check_canonical?` et la sorte `merge_conflict` dans `deny` (§3.19). **Texte non fiable**
(DEC-152, T-PIL-5) : dans tous les résultats de §9, les noms d'objets, les textes des champs, les
commentaires, les clés de source, les métadonnées et le texte des blocs gardés sont marqués
`untrusted` par le rédacteur de schémas (`commandes.md` §3.9.4) ; aucune description de commande
n'en contient.

### Réglages

Déclarés par le mécanisme de `reglages.md` une fois validé, à la forme de son §3.3 (point 8 du
tour d'accord) : la colonne « Défaut » commence par `machine = none` (la bonne valeur ne dépend pas
de la machine, et la raison en est donnée) ou par `derived(règle, reads = [faits])` (une règle sur
les faits de la machine, jamais un nombre relevé ici). Aucun budget n'est une durée fixe : un
budget qui dépend de la cadence s'écrit en fraction du pas nominal de la piste. La portée se lit
« sources ; écrivain » ; tous ces réglages sont `writer = author` et `scope = global`, sauf
`scene.load.reveal` et `scene.load.resume` (`scope = track` : chaque monde choisit).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `scene.load.chunk_bytes` | entier | `machine = none` : 1 Mio, `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC2, règle 3) : à 8 threads, les quatre tailles mesurées (64 Kio à 4 Mio) donnent une accélération de 5,4 à 5,7 fois, sans écart lisible entre elles (tous dans le bruit) ; la règle prend alors son repli, 1 Mio. Ne dépend pas de la machine : c'est le grain auquel un fichier se partage entre travaux ; le nombre de travaux suit la taille du fichier, et une machine qui a plus de workers en prend plus à la fois, sans que la valeur change | 64 Kio à 64 Mio | octets | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.large_block_bytes` | entier | `machine = none` : 64 Kio ; Q-SC1 donne le débit (163 Mo/s dans la forme du moteur, soit environ 0,40 ms pour 64 Kio sur la machine de mesure), aucune règle ne fixait ce défaut : il reste `to_measure` (`bench/scene-document` B10, contre `task.background_step_budget_fraction`). Un bloc plus gros est décodé par la famille de service seule (§3.12) ; c'est une taille de texte, pas une grandeur du matériel : si un pas déborde quand même sur une machine lente, c'est compté et nommé (`task.step_overran`), jamais une faute | 4 Kio à 64 Mio | octets | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.reveal` | choix : `progressive`, `at_once` | `machine = none` : `progressive` : aucune frame longue sans écran de chargement (§3.12) | — | — | projet, scène, session ; auteur | prochain chargement | — |
| `scene.load.resume` | choix : `at_end`, `never` | `machine = none` : `at_end` : une piste créée pour un document de jeu ne se met à jouer qu'avec tous ses objets (§3.12) ; sans effet pour une piste d'édition | — | — | projet, scène, session ; auteur | prochain chargement | — |
| `scene.load.on_error` | choix : `fail`, `continue` | `machine = none` : `fail` : une partie ne démarre pas sur un monde à moitié lu (mode jeu ; l'édition ouvre toujours) | — | — | projet, session ; auteur | prochain chargement | — |
| `scene.load.reserve_chunk` | entier | `machine = none` : 4 096 entités : le grain entre deux contrôles d'échéance pendant la réservation au nœud S4 (§3.11) ; 4 096 × 12 octets écrits, de l'ordre de la dizaine de microsecondes `[à mesurer : bench/scene-document, B2]`, bien sous le budget ; une taille de travail, pas de machine ; `to_measure` (B2) | 64 à 1 048 576 | entités | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.memory_margin_fraction` | réel | `machine = none` : 0,5 : un chargement n'est lancé que si sa pointe estimée tient dans la moitié de ce qui reste de `memory.allowed_bytes` (§6) ; la moitié laisse la place au reste du processus ; `to_measure` (B2, pointe réelle face à l'estimée) | 0,1 à 1 | fraction | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.read_peak_ratio` (amendement 27 point 3) | réel | `machine = none` : 1,04, `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC3 : la lecture bloc par bloc pèse 1,04 fois le fichier, texte compris) ; le premier terme de la pointe estimée d'un chargement (§6) ; une constante mesurée n'est pas admise en dur (DEC-236) | 1 à 4 | rapport (pointe sur texte) | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.max_reported_errors` | entier | `machine = none` : 1 000 : assez pour réparer, borne la taille d'une réponse | 1 à 10⁶ | erreurs | moteur, session ; auteur | immédiat | — |
| `scene.load.max_concurrent` | entier | `machine = none` : 2 ; `reasoning` : chaque chargement est déjà découpé en tranches que **tous** les workers prennent (§3.12), donc un seul chargement occupe toute la machine, quelle qu'elle soit ; un second ne sert qu'à recouvrir la lecture d'un fichier (tâche bloquante) par le décodage d'un autre, et un troisième ne fait que garder des tampons de plus ; `to_measure` (`bench/scene-document` B1, à 1, 2 et 4 chargements simultanés) | 1 à 64 | chargements | moteur, projet ; auteur | immédiat | — |
| `scene.documents.capacity` | entier | `machine = none` : 1 024 : place réservée du catalogue (§3.10), une entrée de l'ordre de 64 octets `[à mesurer : bench/scene-document, B3]`, donc 64 Kio ; elle compte les sources de composition, et un niveau en instancie des centaines ; au-delà, la table double, sans échec | 16 à 1 048 576 | documents | moteur, projet ; auteur | prochain allumage du module | — |
| `scene.documents.limit` | entier | `machine = none` : 65 536 : une borne de sûreté contre une ouverture sans fin, pas une capacité ; aucune scène connue n'en approche, et la dépasser est une erreur nommée (`scene.too_many_documents`) | 1 024 à 16 777 216 | documents | moteur, projet ; auteur | immédiat | — |
| `scene.documents.compact_dead_factor` | entier | `machine = none` : 2 : un tampon se compacte quand il a de la place morte et que sa place totale dépasse ce facteur fois sa place vivante ; à 2, la mémoire d'un document reste au plus le double de son contenu, et un compactage coûte au plus ce qu'il libère (amendement 13 point 7, amendement 19 points 3 et 8) | 1 à 64 | ratio (place totale sur place vivante) | moteur, projet, session ; auteur | immédiat (la prochaine compaction) | — |
| `scene.query.ancestor_window` | entier, build | 64 (constante `Setting default`) ; `reasoning:` une hiérarchie de scène tient presque toujours dans 64 niveaux, donc une seule remontée par chemin écrit, pour 256 octets de pile (4 octets par ancêtre) ; au-delà de la fenêtre, le résultat est le même et le coût croît comme la profondeur au carré divisée par deux fois la fenêtre (amendement 19 points 4 et 9) | 16 à 4 096 | ancêtres | projet ; auteur | build (`T3DD_SCENE_QUERY_ANCESTOR_WINDOW`) | — |
| `scene.projection.outbox_max_bytes` | entier ou `auto` | `derived(outbox_bytes, reads = ["memory.allowed_bytes"])` : un soixante-quatrième de la mémoire que le processus a le droit d'utiliser, au plus 64 Mio ; au-delà, reprojeter la cible depuis un instantané coûte moins que lui envoyer les paquets en retard. 1 Gio permis : 16 Mio ; 4 Gio et plus : 64 Mio ; `to_measure` (`bench/scene-document` B6) | 1 Mio à 4 Gio | octets par cible | moteur, projet ; auteur | immédiat | — |
| `scene.edit.gesture_wait_ms` | entier | `machine = none` : 3 000 ; d'où il vient : la valeur de Trillion3D (étude §4.4), un indice à mesurer (T3D-9) ; un délai à l'échelle d'un geste humain, pas de la machine ; `to_measure` (`bench/scene-document` B6, attente des appels pendant un geste simulé ; puis P3b, gestes réels) | 0 à 60 000 | ms | moteur, session ; auteur | immédiat | — |
| `scene.save.snapshot_budget_fraction` | réel | `machine = none` : 0,03 du pas nominal de la piste d'édition (à 120 pas par seconde, le défaut d'un nouveau jeu (DEC-116), 0,25 ms ; à 60, 0,5 ms ; à 240, 0,13 ms), dans le budget de la frontière de `commandes.md` ; `to_measure` (`bench/scene-document` B7) ; le reste passe aux lots de service | 0,001 à 0,5 | fraction du pas | moteur, projet ; auteur | immédiat | — |
| `scene.save.snapshot_page_objects` | entier | `machine = none` : 4 096 objets par page d'instantané : le grain de la copie avant écriture (§3.13) ; une page copiée coûte de l'ordre de quelques centaines de Kio `[à mesurer : bench/scene-document, B7]`, assez petit pour tenir dans le budget de la frontière, assez gros pour que la table des pages reste courte ; une taille de structure, pas de machine ; `to_measure` (B7) | 64 à 1 048 576 | objets | moteur, projet ; auteur | prochain enregistrement | — |
| `scene.file.shard_warn_bytes` | entier | `machine = none` : 8 Mio : au-delà, un fichier se lit et se compare mal dans un éditeur de texte et dans git ; une affaire d'outils, pas de machine | 64 Kio à 1 Gio | octets | projet ; auteur | immédiat | — |
| `scene.file.default_shard_count` | entier (puissance de deux) | `machine = none` : 256 ; `reasoning:` des tranches de l'ordre du mégaoctet pour 10⁶ objets, que git et un éditeur de texte supportent, appuyé sur `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC7 : 602,6 Mo pour 10⁶ objets) ; environ 2,4 Mo par tranche, **calculé** (602,6 / 256), sous `scene.file.shard_warn_bytes` ; une disposition de fichiers du projet, identique pour tous ceux qui le partagent | 2 à 65 536 | tranches | projet ; auteur | à la commande `scene.layout.set` | — |
| `scene.names.auto_unique` | booléen | `machine = none` : vrai : un chemin créé par commande désigne un seul objet | — | — | projet, session ; auteur | immédiat | — |
| `scene.composition.max_depth` | entier | `machine = none` : 32 ; `reasoning` : une borne de sûreté contre une résolution fautive (une chaîne qui grandit sans être un cycle), pas une capacité : chaque niveau ne coûte qu'une entrée dans la pile de résolution ; la profondeur réelle des scènes de l'exemple et de comparaison est relevée par B3, et la borne est revue si elle en approche à moins d'un facteur 4 ; `to_measure` (`bench/scene-document` B3) | 1 à 1 024 | niveaux | projet ; auteur | prochain chargement | — |
| `scene.composition.decoded_keep_ratio` | entier | `machine = none` : 1 ; `reasoning` : la réserve des valeurs décodées se compacte quand ses textes inutilisés dépassent ce rapport des textes employés ; 1 garde la réserve sous deux fois ce qui sert, sans compacter à chaque changement (amendement 16 point 2) | 1 à 16 | rapport | projet | prochaine résolution | — |
| `scene.override.keep_world_default` | booléen | `machine = none` : vrai ; `reasoning` : changer le parent d'un objet garde sa place dans le monde, ce que font les éditeurs 3D (amendement 21 point 8 (b)) | — | — | utilisateur, projet, session | prochain appel | — |
| `scene.index.roots` | liste de chemins | `machine = none` : `["scenes"]` : le dossier des scènes d'un projet neuf | — | — | projet ; auteur | immédiat (`scene.document.list {refresh}`) | — |
| `scene.play.stable_ids` | choix : `keep`, `drop` | `machine = none` : `keep` : identité réseau, sauvegardes et liens entre scènes en ont besoin ; `drop` économise 16 octets et une entrée d'index par entité | — | — | projet ; auteur | prochain chargement | — |
| `scene.play.live_edit` | booléen | `machine = none` : faux : une partie en cours ne reçoit pas les éditions | — | — | session ; auteur | immédiat | — |
| `scene.edit.step_arena_block_bytes` | entier | `machine = none` : 64 Kio : le grain auquel l'arène des pas d'un document grandit (§6) ; un pas d'un champ y pèse quelques dizaines d'octets, donc un bloc tient des centaines de pas, et un document édité peu ne réserve qu'un bloc ; `to_measure` (`bench/scene-document` B5) | 4 Kio à 64 Mio | octets | moteur, projet ; auteur | immédiat | — |
| `scene.diff.max_entries` | entier | `machine = none` : 10 000 : une réponse lisible ; au-delà, un compte et un curseur | 10 à 10⁷ | entrées | session ; auteur | immédiat | — |
| `scene.save.migrate` (seconde passe, §3.19) | choix : `touched`, `all` | `machine = none` : `touched` ; `reasoning:` un enregistrement ne doit réécrire que ce que la session a touché, pour que le diff et la fusion restent petits (`etude-equipe.md` §4, point 6) | — | — | projet, session ; auteur | prochain enregistrement | — |
| `scene.file.schema_directive` (seconde passe, T-REG-4) | booléen | `machine = none` : vrai ; `reasoning:` une ligne de commentaire qui donne à tout éditeur de TOML le schéma des composants ; faux pour un projet qui n'en veut pas | — | — | projet ; auteur | prochain enregistrement | — |
| `scene.source_key.max_bytes` (seconde passe, §3.20) | entier | `machine = none` : 256 ; `reasoning:` un GUID d'IFC fait 22 caractères, un identifiant de produit STEP quelques dizaines ; la borne protège la taille d'un bloc, ce n'est pas une capacité | 16 à 4 096 | octets | projet ; auteur | prochain chargement | — |
| `scene.merge.max_conflicts` (seconde passe, §3.19) | entier | `machine = none` : 10 000 ; `reasoning:` au-delà, une fusion n'a plus de sens champ par champ : le pilote rend la main à la fusion de texte de git et le dit | 1 à 10⁷ | conflits | projet, session ; auteur | immédiat | — |
| `scene.save_game.photo_budget_fraction` (troisième passe, §3.22.6) | réel | `machine = none` : 0,05 du pas nominal de la piste d'autorité (à 120 pas par seconde, 0,42 ms) ; `reasoning:` une sauvegarde se déclenche rarement, la photo seule est sur le chemin de l'image et l'écriture est en fond ; au-delà, la photo est prise entière et le dépassement est dit, jamais coupée (une sauvegarde est d'un seul pas) ; `to_measure:` `prep-sauvegarde-fond` (P7), photo à 10⁴ et 10⁶ entités dans `bench/scene-document` | 0,001 à 1 | fraction du pas | projet, plateforme ; auteur | immédiat | — |
| `scene.field_state.max_objects` (troisième passe, §3.22.7) | entier | `machine = none` : 10 000 ; `reasoning:` une sélection de l'éditeur au-delà se lit par pages ; la borne protège la taille d'une réponse, ce n'est pas une capacité | 1 à 10⁶ | objets | session ; auteur | immédiat | — |
| `scene.inline_array.max_values` (troisième passe, §3.22.7) | entier | `machine = none` : 4 096 ; `reasoning:` au-delà, un tableau de valeurs est une donnée lourde (tuiles, poids de pinceau) qui va dans un fichier binaire désigné par `AssetRef`, pas dans le texte que l'on fusionne ; un document qui dépasse est refusé à l'enregistrement, avec le champ (`scene.heavy_inline_refused`) | 16 à 10⁶ | valeurs | projet ; auteur | prochain enregistrement | — |

Les bornes de l'historique (`history.max_steps`, 1 000 ; `history.max_bytes`, 64 Mio) sont des
réglages de la pile générique, déclarés par `t3dd_command` avec leurs défauts (`commandes.md` §9.4,
point 10 du tour d'accord). **`history.max_bytes` ne dépend pas de la mémoire de la machine**
(`machine = none`, comme `commandes.md` l'écrit) ; ce design retire la règle dérivée de sa
première version : la même scène, éditée par deux personnes sur deux machines, garderait des
historiques de longueurs différentes, et un pas plus gros que la borne (retirer 10⁶ objets, de
l'ordre de 150 Mio `[à mesurer : bench/scene-document, B5]`) est de toute façon gardé seul, et c'est dit (`commandes.md` §3.8.2). Le
chiffre se mesure par `bench/scene-document` (B5).

`scene.edit.inline_projection_max_changes` de la première passe est **retiré** : la projection
dans le monde de la piste d'édition est bornée par le budget de la frontière, en durée (§3.15).
La référence à `ecs.apply.batch_budget_us` aussi : l'application en volume suit
`ecs.apply.batch_budget_fraction` (0,125 du pas nominal) au nœud S4, borné par ce qui reste de
`frame.service.budget_fraction`.

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| identifiant du format | `t3dd.scene.v1` | identifiant de format |
| extension | `.scene.toml` | identifiant de format |
| forme textuelle d'un identifiant | 16 chiffres hexadécimaux, tiret, 16 chiffres | format (point 13 du tour d'accord) |
| séparateur de version d'un bloc | `@` | format |
| alphabet des clés d'ordre | `0-9A-Za-z` | format : une clé écrite doit se comparer pareil sur toutes les versions du moteur |
| fonction de répartition en tranches | mélange fixe des 128 bits de l'identifiant | format : un fichier ne doit jamais changer de tranche d'une version à l'autre |
| bit de la famille d'identité | bit de poids fort de la part de session | format (point 13 du tour d'accord) |

### Dans l'éditeur

Sans objet en P1 : le premier éditeur arrive en P3b (DEC-063), et la section n'est exigée qu'à
partir de P3c. Ce que P3b trouvera : l'arbre de scène lit `scene.object.list` et
`scene.object.get` ; l'inspecteur lit la réflexion et écrit par `scene.component.set` dans un
geste ; l'historique lit `history.list` ; les surcharges d'une instance et les orphelines se lisent
par `scene.instance.get`. Aucune action de ces panneaux n'a d'autre chemin que ces commandes.

## 10. Stack et dépendances

**Le format des fichiers de scène**, pesé sur les trois critères de DEC-102. Capable : ce dont le
moteur a besoin, chantiers à venir compris (lu dans la documentation des bibliothèques aux versions
citées, et essayé pour TOML).

| Besoin du moteur (et le chantier où il arrive) | TOML 1.1 (`toml_parser` 1.1.5) | JSON Lines (`serde_json` 1.0.154) | RON (`ron` 0.12.3) | KDL 2 (`kdl` 6.7.1) | Grammaire à nous | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------------------------|-----------------------------------|--------------------|---------------------|------------------|-----------------------------------------------|
| commentaires de l'auteur, gardés à la réécriture (P1) | offert (événement `comment` avec son empan, essayé) | absent | offert à la lecture, perdu à l'écriture | offert (garde la forme) | à écrire | un format sans commentaires ne se complète pas |
| lecture en flux, sans arbre en mémoire, pour 10⁶ objets (P1, P6) | offert (analyseur à événements, essayé) | offert (`StreamDeserializer`) | absent (arbre ou `serde` d'un bloc) | absent (arbre `KdlDocument` avec la forme) | à écrire | écrire un lecteur à soi |
| un bloc lisible seul, pour lire en parallèle (P1) | offert (essayé) | offert (une ligne) | à découper soi-même | à découper soi-même | à écrire | — |
| même famille que les fichiers de réglages (`reglages.md`), mêmes outils de l'auteur | offert | absent | absent | absent | absent | deux formats à apprendre |
| fusion ligne à ligne sans conflit artificiel (P1, P8) | offert avec la forme canonique (§3.4) ; mesuré (Q-SC5) : 5,0 % des essais en conflit, objets dans l'ordre de la hiérarchie | partiel : une ligne par objet, donc un conflit dès que deux champs d'un même objet changent | dépend de l'écrivain | dépend de l'écrivain | offert | — |
| nombres sans perte, types nommés | offert (entiers signés 64 bits ; flottants avec `inf`, `nan`) ; `u64` au-delà en texte | flottants sans `inf` ni `nan` | offert | offert | à écrire | — |
| erreurs avec ligne et colonne | offert (empans) | offert | offert | offert | à écrire | — |
| norme stable et outils tiers (coloration, validation) | offert (TOML 1.1) | offert | partiel (propre à Rust) | partiel (KDL 2, peu d'outils) | absent | — |
| Rust sûr | `forbid(unsafe_code)` sans son option `unsafe`, **non activée** ; `winnow` en contient (47 occurrences, lu) | `unsafe` éprouvé | — | aucun `unsafe` dans `kdl` (lu par `reglages.md`) | sûr | — |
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
clé : amendement 1). JSON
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
ok, sources ok` (refaite à la seconde passe avec `toml_edit`, `toml_writer` et `rustix`, ce dernier pour `commandes.md` : toujours
`ok`). `t3dd_scene` ne dépend pas de `serde` : son lecteur de valeurs est `ReflectReader`, sans
`serde` (`ecs.md` §3.14) ; `t3dd_reflect` ne prend son option `serde` que pour les commandes (JSON).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `toml_parser` | 1.1.5+spec-1.1.0 (publiée le 2026-10-09) | sans défaut ; `std`, **`simd`** (règle 7 ; active `winnow/simd`) ; option `unsafe` non activée | MIT OR Apache-2.0 | `winnow` 1.0.5 : MIT ; avec `simd`, `memchr` 2.8.3 : Unlicense OR MIT ; contrôlé par le banc avec ces options (`bans ok, licenses ok, sources ok`) | admise ; déjà dans la chaîne de `toml_edit` (`reglages.md`) |
| `toml_writer` | 1.2.0+spec-1.1.0 (publiée le 2026-11-04) | défaut | MIT OR Apache-2.0 | aucune dépendance ; `forbid(unsafe_code)` (lu dans son source) | admise ; déjà dans la chaîne de `toml_edit` |
| `zmij` (retenu, règle 4 ; les `f64`, DEC-221) | 1.0.23 (publiée le 2026-07-13) | défaut | MIT | aucune dépendance | admise ; déjà dans la chaîne de `serde_json` |
| `ryu` (retenu, DEC-221 : les `f32` de scène) | 1.0.23 (publiée le 2026-02-08, relue sur crates.io le 2026-11-19 ; la version mesurée par le banc) | sans option (la seule, `small`, n'est pas prise) | Apache-2.0 OR BSL-1.0 | aucune dépendance | admise (les deux branches sont dans la liste blanche de `deny.toml`) ; `cargo deny` au lot le confirme |
| `memchr` (retenu, règle 7 : `memmem` pour le découpage) | 2.8.3 | défaut | Unlicense OR MIT | aucune | admise (MIT) ; déjà dans `Cargo.lock`, et tirée par l'option `simd` de `toml_parser` |

Écartés par la mesure : la bibliothèque standard pour les flottants (règle 4) ; `toml` en arbre, `ron`, `kdl` et `serde_json` comme
forme de scène (règles 1 et 2, Q-SC3) ; `rustix` dans `t3dd_command` (règle 6 : `persist.sync`
reste `full`).

(Amendement 3 point 2 et DEC-234 : le manifeste ne déclare que ce que le code emploie ; le paragraphe qui suit dit la liste visée, pas l'ordre des lignes.) Dépendances du moteur reprises : `t3dd_base`, `t3dd_alloc`, `t3dd_collections` (dont BLAKE3 pour les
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
(par `t3dd_collections`, voir `core.md`). Le `unsafe` de `toml_parser` n'existe que sous son option
`unsafe`, que ce design n'active pas ; `toml_writer` n'en a aucun. `t3dd_scene` ne dépend pas de
`rustix` : la synchronisation est faite par le mécanisme commun, et la règle 6 n'y fait pas entrer
`rustix` (`persist.sync` reste `full`, 77 ms pour 16 fichiers de 1 Mio, §12). `F_BARRIERFSYNC`
n'a d'interface sûre nulle part (§3.13) : elle n'est pas retenue, plutôt que d'écrire un `unsafe`.
`memchr`, retenu par la règle 7, contient du `unsafe` (ses recherches vectorisées) : bibliothèque
éprouvée, sous `regex` et une grande part de l'écosystème, et déjà dans `Cargo.lock`.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Le monde d'édition **est** le document (on enregistre le monde) | une seule représentation, pas de projection | le monde ne sait pas garder ce qu'il ne connaît pas, ni la structure d'une instance (un objet du document, N entités), ni ce qui est « fixé » ; une simulation qui tourne écrirait le document (D11) |
| Garder le document dans le jeu en développement et dans le jeu livré | une seule façon d'ouvrir | mémoire payée pour rien : le jeu n'édite pas (§3.3) |
| `t3dd_scene` dans le socle (`core.md` §3.2) | toujours là, aucune question | un projet a monde, boucle et pilotage sans lui ; un jeu livré n'en a pas besoin (§3.2) ; DEC-101 |
| Deux crates, une qui charge, une qui édite | un jeu livré ne lierait que la première | un jeu livré lira des scènes cuites (P4), donc ni l'une ni l'autre ; les commandes `scene.*` vivraient dans deux domaines |
| N'écrire que ce qui diffère du défaut (Unreal, Godot, USD) | fichiers plus courts | un changement de défaut change le sens des documents en silence (`OBJ-F25`) |
| JSON, ou JSON Lines | rapide, universel, format de Trillion3D | aucun commentaire ; la virgule de fin d'un tableau JSON fait conflit dès que deux auteurs ajoutent en fin ; JSON Lines met un objet entier sur une ligne (deux champs du même objet = un conflit) ; la vitesse ne l'impose pas (règle 2, mesurée : 2,8 fois plus rapide que TOML sur un thread en débit, 3,1 en temps, seuil 4 ; TOML lit 10⁶ objets en 0,69 s sur 8 threads dans sa meilleure lecture, seuil 3 s) |
| RON (anciennes scènes de Bevy) | proche des types Rust | perd les commentaires à l'écriture, pas d'analyseur en flux, propre à Rust ; mesuré (Q-SC1, Q-SC7) : 130 Mo/s, fichier 21 % plus gros que TOML |
| KDL | belle syntaxe d'arbre, garde la forme | la bibliothèque bâtit un arbre de toute la forme : mesuré (Q-SC1, Q-SC3), 4,0 Mo/s et 2,89 Go pour 10⁵ objets, non lue à 10⁶ (mémoire prévue au-delà de 8 Gio) ; peu d'outils, une famille de format de plus que les réglages |
| Lire la scène en arbre (`toml`), ou lexer tout le document d'un coup par `toml_parser` | l'usage le plus simple des bibliothèques | mesuré (Q-SC3) : 35,7 et 10,0 fois la taille du fichier en mémoire, contre 1,04 bloc par bloc ; `toml` lit aussi deux fois et demie moins vite (62,6 Mo/s) |
| Un lecteur à nous de la forme canonique | plus rapide que `toml_parser` | inutile : `toml_parser` tient le seuil de la règle 1 (163 Mo/s, seuil 150) ; le design ne l'annonce plus |
| Un seul formateur pour tous les flottants (`zmij` seul, ou `ryu` seul) | une dépendance de moins, un seul chemin | chacun perd là où l'autre gagne au-delà du bruit (`ryu` sur les `f32` de scène, `zmij` sur les trois autres jeux) : DEC-221 combine les deux, par type de champ |
| YAML | répandu dans d'autres moteurs | typage implicite (« no » lu comme booléen), bibliothèques Rust déclarées obsolètes (`reglages.md`) |
| Une grammaire à nous, hors de TOML | la plus compacte, la plus rapide à lire | perd tous les outils de l'auteur ; le gain de vitesse s'obtient aussi par un lecteur à nous de la forme canonique, qui reste du TOML (règle 1) |
| Un format source binaire | lecture la plus rapide | illisible, incomparable ligne à ligne ; la lecture rapide est celle du cuit (P4) |
| Un fichier par objet | aucun conflit entre objets | un million de fichiers : système de fichiers et git écrasés ; les tranches par identifiant ont les mêmes avantages pour la fusion |
| Objets triés par identifiant (le choix des passes précédentes) | l'ordre le plus simple, qui ne bouge pas quand un objet change de parent | mesuré (Q-SC5, règle 5) : 194 essais en conflit sur 1 000 (19,4 %), et une fusion propre mais fausse ; l'ordre de la hiérarchie en a 50 (5,0 %) et aucune fusion fausse. Retenu : l'ordre de la hiérarchie (§3.4) |
| Objets dans l'ordre de création (ajout en fin) | l'enregistrement le plus simple | mesuré (Q-SC5) : 1 000 essais en conflit sur 1 000 |
| Liste des enfants dans le parent | ordre explicite | deux ajouts d'enfants touchent la même ligne ; mesuré (Q-SC5) : dans l'ordre de la hiérarchie, 51 essais en conflit (contre 50 avec une clé par enfant, à égalité au sens de la règle 5) et 73 blocs en conflit (contre 51) ; la clé d'ordre par enfant est gardée (lecture de l'architecte, §13) |
| Une table des versions des types dans l'en-tête | une ligne par type au lieu d'une par bloc | fausse après une fusion partielle ; ligne que tout le monde touche |
| Migration écrite dans la lecture de chaque type (Unreal) | simple à écrire | branches oubliées, rien de testé, rien de lisible (`OBJ-F26`) |
| Refuser tout le document si un bloc est trop récent (Unreal) | simple | une équipe aux versions mêlées ne peut plus échanger (`OBJ-F27`) |
| Graine d'identifiants rangée dans le document | identifiants plus courts, compteur continu | deux auteurs partis du même commit tirent les mêmes identifiants |
| Identifiants à base d'heure (UUID version 7) ou de hasard pur | standards | l'horloge est interdite (`core.md`) et rend le rejeu impossible ; le hasard pur aussi |
| Identifiant tiré du contenu | pas de source à tenir | change quand le contenu change |
| Identité par chemin de noms (USD, Godot avant 4.6) | lisible | casse au renommage (`OBJ-F29`) |
| Annulation par instantané du document ou de l'objet | simple | O(document) ou O(objet) par pas (`OBJ-F36`) ; le partage de structure de Trillion3D demanderait des `Arc` dans le document |
| Une seule pile d'annulation par session | simple | un agent défait le travail d'une personne ; un document fermé emporte l'historique des autres |
| Annulation linéaire seulement, pour toujours | plus simple | un agent ne peut défaire son pas qu'en défaisant ce qu'une personne a fait après ; **c'est pourtant la seule écrite en P1** (troisième passe, T-NON-55) : la sélective par clés attend la lecture des brevets et sera levée en P8 |
| Structures répliquées sans conflit (Automerge, Loro) comme modèle du document | fusion automatique, collaboration en direct | fichier illisible ligne à ligne ; inutile pour des clients d'un même hôte ; reconsidéré en P8 |
| Projection par comparaison complète du document et du monde (Trillion3D) | simple, robuste | O(document) à chaque édition (D16) |
| Chargement découpé par nombre d'objets (Unreal) | simple | un objet lourd dépasse l'échéance (CL-34) ; ici, durée |
| Application au fil du décodage (sans attendre la fin) | premier objet visible plus tôt | une erreur tardive laisserait un monde à moitié chargé ; l'application après décodage permet `on_error = fail` sans rien défaire |
| Le document partagé avec les tâches d'enregistrement par `Arc` (copie à l'écriture) | instantané gratuit | des `Arc` dans le document ; la copie avant écriture par page, bornée par budget, donne le même résultat en Rust simple |
| Le document derrière un verrou, partagé par les frontières de toutes les pistes qui le projettent | une commande s'appliquerait à la frontière de n'importe quelle piste | aucun verrou n'est permis sur le chemin d'un pas ; deux frontières qui tournent en même temps se disputeraient le document ; l'ordre des commandes dépendrait de l'instant (§3.15) |
| Le document tenu par le seul lot de service (comme le registre des réglages) | un écrivain unique, hors de toute piste | chaque édition attendrait le lot de service suivant de la piste principale : un glisser à chaque image ne suit plus la main ; le document a, lui, une piste naturelle (celle où on l'édite), et `commandes.md` §3.15 l'y range déjà |
| Projeter dans tous les mondes cibles dans la même frontière | tous les mondes à jour au même instant | une frontière ne tient que le monde de sa piste (R1) ; écrire dans un autre monde demanderait de le tenir aussi |
| Pour un champ ajouté : un pas de migration écrit par l'outil à partir de la différence de forme | aucun geste à la main pour le pas | l'outil écrirait du Rust dans le code de l'auteur et monterait une version à chaque champ : des centaines de versions et de pas par type en un projet, pour un cas que la lecture sait traiter seule (§3.5) |
| Pour un champ ajouté : un état « en mise au point » du type, où le défaut est pris, refusé à la livraison | rien à faire pendant la mise au point | ne fait que **reporter** les gestes (version, pas, exemple) au moment de livrer, où ils s'accumulent ; la règle retenue garde les mêmes garanties sans ces gestes (§3.5) |
| Un cache local de la forme décodée dès P1 | ouverture en jeu plus rapide avant P4 | c'est le format cuit et le cache du cook de P4 écrits deux fois ; les scènes de P1 restent petites (§3.12) |
| Références entre objets notées dans le lot de création (forme offerte par la première version d'`ecs.md`, retirée depuis, `15dd586`), au lieu de handles réservés d'avance | aucun aller et retour entre le lot de service et le travail de fond | une écriture réfléchie par référence, à l'application : au moins une par objet qui a un parent, payée dans les tranches budgétées de la piste ; la réservation ne coûte qu'un délai, une fois par chargement (§3.11) |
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

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-2 zéro allocation | frame sans commande `scene.*`, documents ouverts ; un geste en cours, avec une et deux cibles ; un pas nouveau | tests `idle_scene_allocates_nothing`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box` | 0 au repos et pendant un geste ; 1 par pas nouveau (la boîte du pas) |
| C-5 scène immobile | `p1-simulation` avec une scène ouverte en édition et une chargée en jeu, aucune commande | `bench/scene-immobile-cpu` (`frame.md`), scénario « scène ouverte » | écart à la scène sans document dans le bruit du banc |
| C-8 couverture de commande | parité de `commandes.md` | test de parité | 100 % |
| C-9 couverture des réglages | test de `reglages.md` | test de couverture | 100 % |
| B1 ouverture | `scene.open` d'un document de 10⁴, 10⁵, 10⁶ objets (quatre composants en moyenne), en édition et en jeu, à 1, 2, 4, 8 workers de service | `bench/scene-document` (banc annoncé) | proposés : 10⁵ objets en jeu ≤ 0,5 s, en édition ≤ 1 s ; 10⁶ en jeu ≤ 3 s, en édition ≤ 6 s, sur la machine de mesure `[à mesurer : bench/scene-document, B1]` |
| B2 la frame pendant un chargement | part de chaque frame prise par les tranches d'application, en mode `progressive` | `bench/scene-document` | p99 de la durée du nœud S4 ≤ `ecs.apply.batch_budget_fraction` du pas + coût d'un groupe ; les pas de la piste retardés (`frame.service.deferred_ticks`) publiés ; temps de la réservation des handles et délai de l'aller et retour (§3.11) publiés |
| B3 compositions | 1 000 instances d'une source de 100 objets ; profondeur 4 ; mémoire du document et temps de projection | `bench/scene-document` | mémoire du document O(source + surcharges) : ≤ 1,1 fois celle d'un document sans instance de même source |
| B4 mémoire par objet | objet placé avec une référence de maillage et un nom : document, carte, entité | `bench/scene-document` | ≤ 600 octets en édition (≥ 5 fois moins que 3 168) ; ≤ 300 en jeu |
| B5 un pas d'annulation | octets d'un pas : un champ ; une création ; un retrait de 10⁴ objets ; un glisser de 1 200 frames | `bench/scene-document` | champ : ≤ 64 octets + deux fois la taille du champ ; glisser : la même chose qu'un champ |
| B6 une édition | latence frontière : plan + application + pas + projection, pour 1, 100, 10⁴, 10⁶ objets (dont `scene.object.destroy` d'une racine de 10⁶ descendants, `scene.identity.set {scope: "document"}`, `history.undo {cascade}`) ; et, avec une seconde cible, le pas où le paquet est appliqué dans l'autre piste ; l'attente d'un appel pendant un geste simulé (`scene.edit.gesture_wait_ms`) | `bench/scene-document` | 1 champ ≤ 5 µs hors transport `[à mesurer]` ; **aucune frontière** au-delà de son budget de plus d'un objet, quelle que soit la taille de l'édition ; nombre de frontières d'une édition de 10⁶ objets publié ; le paquet appliqué au premier pas pas encore commencé de la cible |
| B7 enregistrement | scène de 10⁶ objets en 256 tranches, un objet changé ; tout changé ; part prise à la frontière | `bench/scene-document` | un objet : une tranche écrite, ≤ 50 ms de bout en bout, frontière ≤ `scene.save.snapshot_budget_fraction` du pas |
| B8 rien ne change | compteurs du module sur 10⁴ frames | `bench/scene-document`, test | 0 tâche, 0 allocation, 0 lecture du disque |
| B9 ouverture face à Unreal (règle 2) | la même scène de comparaison des deux côtés (les scènes `cmp-*` de P3, DEC-050 : un agent les prépare, le mainteneur lance Unreal) : temps de l'ordre d'ouverture à la scène complète et interactive, en édition (le niveau ouvert dans l'éditeur d'Unreal ; `scene.open {mode: "edit"}` ici) et en jeu (chargement du niveau jusqu'à la première image complète ; `scene.open {mode: "play"}`), médiane de 5 ouvertures, cache du système vidé, même machine | banc annoncé `bench/cmp-scene-files`, mesuré en P3 avec les scènes de comparaison, puis en P4 avec le format cuit | plancher : strictement plus rapide qu'Unreal, en édition et en jeu ; cible : deux fois plus rapide ; publié avec la mémoire par objet (B4) des deux côtés |
| B11 enregistrement face à Unreal (règle 2) | la même scène de comparaison des deux côtés (10⁵ objets), un objet changé : temps de la commande d'enregistrement jusqu'à ce qu'elle rende la main, octets écrits, fichiers touchés, et si chaque côté synchronise ses fichiers (relevé par l'outil de traçage des appels système de la machine) ; puis tous les objets changés | `bench/cmp-scene-files`, avec B9 | plancher : strictement plus rapide qu'Unreal ; si les deux côtés ne synchronisent pas de la même façon, l'écart est publié avec ce que chacun synchronise, pour juger à garantie égale ; cible : deux fois plus rapide |
| B12 fusion face à Unreal | **par construction**, pas par un banc : le format par défaut des documents d'Unreal est **binaire** (spec `core-modele-objet.md` 4.7, point 8) ; git ne fusionne pas un fichier binaire ligne à ligne : deux auteurs qui changent le même fichier ont un conflit entier, à trancher en prenant l'une des deux versions ; avec un fichier par objet de jeu, renommer un objet change le chemin de son fichier (spec 4.9), ce que git voit comme une suppression et un ajout. Ici, deux auteurs qui changent des objets disjoints fusionnent ligne à ligne le plus souvent ; deux champs voisins d'un même objet donnent un conflit (limite dite, §3.8) | banc préparatoire Q-SC5 (notre côté) ; la spec (le côté d'Unreal) | Q-SC5, **mesuré** : pour des objets disjoints, dans l'ordre de la hiérarchie avec clé d'ordre, 50 essais en conflit sur 1 000 (5,0 %, IC 95 % 3,8–6,5 %), soit **95,0 % sans conflit**, le moins des six dispositions (règle 5) ; deux champs voisins d'un même bloc : conflit dans 1 000 essais sur 1 000 (limite dite, fusion par champ à P8). Le côté d'Unreal, un fichier binaire, est en conflit à chaque fois que deux auteurs changent le même fichier |
| B10 travail de fond en pas | sur un écran de chargement, puis pendant un jeu qui tourne au pas par défaut d'un nouveau jeu (120 par seconde, DEC-116) et à 120 images par seconde : durée de chaque pas de décodage, retard du début d'étape, temps total de chargement à 1 travailleur et avec tous | `bench/scene-document` (avec la partie « fond » de `bench/ordonnanceur`) | aucun pas au-delà de `task.background_step_budget_fraction` de la période d'image hors des blocs déclarés gros ; aucun travail rangé à la famille de service pour trois dépassements ; temps de chargement sur écran de chargement au moins divisé par deux face à la seule famille de service (seuil de `ordonnanceur.md` §3.13) |

**Tests unitaires et d'intégration** (dans la crate) :

- format : aller-retour octet pour octet d'un fichier canonique ; lecture d'un TOML valide non
  canonique, puis réécriture canonique ; chaque erreur rend fichier, ligne, colonne ; marqueur de
  conflit reconnu ; flottants `f32` et `f64` au bit près (dont `-0.0`, sous-normaux, infinis) ;
  commentaires remis à leur place ; un bloc lu seul égale le même bloc lu dans le fichier ;
- migration : `every_migration_step_has_a_fixture` ; chaîne complète rejouée ; bloc trop récent
  gardé ; format trop récent refusé proprement ; alias de type, de champ et de variante ;
- inconnues : `unknown_blocks_round_trip_bytes` (sans le module, ouvrir, éditer un autre objet,
  enregistrer : le bloc est identique) ; retour du module ; champ inconnu gardé ;
- identités : `derived_ids_same_on_all_machines` ; `replay_gives_same_file` ; doublons et
  références pendantes signalés et gardés ; copie qui remappe les références internes ;
  `order_keys_total_and_stable` ;
- compositions : `nested_override_any_depth`, `pinned_value_survives_base_change`,
  `orphan_overrides_survive_base_change`, cycle refusé, détachement annulable,
  `base_edit_reprojects_only_touched` ;
- projection : `reproject_gives_same_content` (empreinte `content` de `ecs.md`), `simulation_changes_not_saved`,
  `drag_is_one_step_document_leads`, `unload_touches_only_its_entities`,
  `load_same_document_1_and_n_workers` ;
- annulation et clients : `two_calls_same_objects_two_steps`, `selective_undo_blocked_until_patent_reading`
  (`commandes-L1` ; `selective_undo_refuses_on_overlap` attend la levée du blocage en P8),
  `history_trim_is_announced`, `undo_to_saved_is_clean`, `stale_edit_is_refused`,
  `agent_waits_for_gesture_on_same_objects` ;
- réflexion : `new_component_round_trips_without_scene_code` ;
- seconde passe : `additive_field_filled_then_graved` (un champ ajouté sans version : rempli,
  signalé, écrit au prochain enregistrement, puis lu sans signalement) ;
  `kind_change_without_version_refused` (le contrôle resserré, côté `ecs.md`) ;
  `replay_two_tracks_same_documents_and_worlds` (§3.15) ; `wrong_track_refused` (une commande sur
  un document arrivée à une autre piste rend `scene.wrong_track`, sans rien écrire) ;
  `at_once_stops_only_its_track` (une autre piste avance pendant le lot long) ;
  `decode_steps_yield_between_blocks` ;
- multijoueur par défaut (DEC-136, §3.18) : `same_identities_any_composition` (le même document
  ouvert par une composition « serveur », sans les modules de rendu témoins, et par une
  composition « client », avec eux : mêmes `StableIdentity`, même empreinte par composant sur
  les composants communs, `ecs.md` §3.17) ; `server_skips_client_only_modules_silently` (lot L4 :
  une liste `ModulesNotHosted` fournie par le test, aucun `scene.module_missing` pour un module
  de la liste, blocs comptés ; un module hors de la liste qui manque reste signalé ; lot L7 : la
  liste tirée de l'annuaire pour l'hôte `Server`) ; `document_fingerprint_is_stable`
  (deux ouvertures, deux machines de test, mêmes octets, même empreinte ; un objet changé la
  change) ; `pair_load_refused_while_running` (lot L7 : `scene.pair_running` sur une piste d'un
  groupe de deux en marche, accepté le groupe en pause) ;
- un test de propriété : une suite aléatoire de commandes d'édition, puis toutes défaites, redonne
  le document de départ octet pour octet ; refaites, le document d'arrivée ;
- conformité : `unknown_field_round_trips` (un champ inconnu gardé, réécrit à sa place) ;
  `returning_module_reads_kept_blocks` (un document enregistré plusieurs fois sans un module se
  relit en entier quand le module revient) ; `far_position_round_trips` (une position à 2⁴² unités
  de l'origine écrite puis relue au bit près, D12) ; `long_edit_is_sliced` (une édition de 10⁶
  objets ne dépasse jamais le budget de la frontière de plus d'un objet, et reste un seul pas) ;
  `reserve_in_slices_under_budget` ; `catalog_grows_past_capacity` ;
  `document_required_when_ambiguous` (deux documents ouverts sur la piste, aucun nommé) ;
  `reload_refuses_unsaved_and_clears_history` ; `save_as_leaves_original_untouched` ;
  `signals_have_a_channel` (chaque code de §9 « Signalements » sort par son canal) ;
- enregistrement interrompu, par le point d'échec de test du mécanisme commun (§3.13) :
  `scene_open_after_cut_reads_what_resume_leaves`, `scene_open_after_unsynced_cut_reads_previous`,
  `scene_torn_opens_read_only`, `scene_save_is_one_batch` ; le mécanisme lui-même est éprouvé par
  les tests `persist_*` de `commandes.md` §3.4.1.

**Le critère de fin de P1, un test nommé** (`P1-coeur.md`, « une scène s'enregistre, se recharge et
redonne le même monde ») : `save_reload_gives_same_world` (lot L7, `crates/t3dd_scene/tests/end_to_end.rs`).
« Le même monde » est défini ici : l'**empreinte `content`** d'`ecs.md` §3.16 (les entités qui ont une
`StableIdentity`, rangées par elle ; leurs composants `authored` rangés par nom stable ; les
références d'entité remplacées par l'identité stable de leur cible). Le test, avec
`scene.play.stable_ids = keep` (le défaut ; avec `drop`, l'empreinte `content` n'a rien à couvrir,
et ce réglage est donc fixé par le test) :

1. ouvrir `scenes/demo.scene.toml` en édition dans une piste neuve, avec compositions, surcharges,
   un bloc d'un module absent et un champ inconnu ; projeter ; relever l'empreinte E₀ ;
2. éditer par `scene.*` (créer, changer, surcharger, retirer, annuler, refaire) ; relever E₁ ;
3. `scene.save` ; fermer ; vider la piste ;
4. rouvrir en **édition** dans une piste neuve : empreinte égale à E₁ ; le fichier réécrit sans
   changement est identique octet pour octet (aucun objet ne bouge de ligne) ;
5. rouvrir en **jeu** dans une autre piste neuve : empreinte égale à E₁.

L'exemple exécutable joue le même scénario par son script ; le test est ce qui fait foi.

**Exemple exécutable** : `examples/p1-simulation` part d'une scène (`scenes/demo.scene.toml`) ; son
script de démonstration l'ouvre en édition, crée et modifie des objets par `scene.*`, annule,
enregistre, ferme, la recharge en jeu, et compare l'empreinte du monde (critère de fin de P1 :
« une scène s'enregistre, se recharge et redonne le même monde, test à l'appui »).

**Module au choix (DEC-101)** : un test démarre l'exemple sans le module `scene` et vérifie que
`scene.open` rend `module_absent` et que le reste tourne ; un test l'éteint et vérifie qu'il n'a ni
tâche, ni mémoire (étiquette `scene` à zéro). Son poids dans l'exécutable se publie avec et sans lui
(`p1-simulation` en P1, `bench/build-application` en P7).

**Bancs annoncés** : `bench/scene-document` (B1 à B8, B10), lot L9 ; `bench/cmp-scene-files` (B9,
B11), avec les scènes de comparaison de P3.

### Tests et bancs de la seconde passe

| Ce qui est vérifié | Test ou banc | Lot | Seuil |
|--------------------|--------------|-----|-------|
| fichiers d'or (T-DOC-6) : une scène réelle par version publiée du format et par type versionné, dans `crates/t3dd_scene/tests/golden/<version>/`, relue à chaque version | `golden_files_open_current` ; `every_migration_step_has_a_fixture` (déjà) | L1 | toute la chaîne de migration rejouée sur chaque fichier d'or ; un fichier d'or ne se modifie jamais, il s'en ajoute |
| TOML 1.0 à l'écriture | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output` (L1, `cargo test`, sans Python) ; l'étape `toml-1-0` de `core-LT7` (lecteur indépendant `tomllib` de Python 3.11 à 3.14, DEC-189), hors de `cargo test` | L1 ; `core-LT7` | aucune construction de 1.1 ; chaque fichier d'or réécrit à l'identique ; tout fichier d'or et tout fichier TOML écrit par le moteur lus sans erreur par `tomllib` |
| fusion (DEC-143, T-DOC-5) | `merge3_random_against_oracle` (10 000 fusions), `merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`, `merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`, `merge3_version_split_migrated_in_host`, `merge3_output_is_canonical`, `merge_driver_falls_back_to_git_text` | L10 | aucune fusion fausse ; fichier toujours valide ; sorte et objet de chaque conflit justes |
| pilote, mesuré | `prep-scene-fusion` (après la validation pour `git merge-file` et Mergiraf, DEC-223 ; après L10 pour notre pilote ; TM-S1 et TM-S2, §13) | — | zéro conflit sur les champs voisins (contre 1 000 sur 1 000 avec git seul), zéro fusion fausse ; temps d'une fusion de 10⁶ objets publié `[à mesurer]` |
| diff sémantique | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` | L8 | un déplacement est une entrée `object_moved`, pas un retrait et un ajout |
| migration paresseuse, forme canonique sur le dépôt | `save_migrates_only_touched_objects` ; `scene.validate {check_canonical}` sur les scènes de l'exemple | L6, L8 | un objet non touché garde son texte d'origine |
| schéma des composants (T-REG-4) | `scene_schema_validates_golden_files` | L7 | chaque fichier d'or valide contre le schéma écrit |
| lien vers un asset (DEC-145) | `asset_path_refused`, `asset_ref_round_trips` | L2 | un chemin refusé et gardé ; une identité relue à l'identique |
| ce que le format réserve (DEC-181) | `reserved_keys_round_trip_bytes`, `unknown_curve_kind_kept`, `deferred_subtree_not_projected_until_added`, `meta_never_projected`, `source_key_found`, `track_merged_by_target` | L1, L3, L4, L7, L10 | clés réservées réécrites à l'octet près ; sous-arbre différé absent du monde jusqu'à `scene.projection.add` |
| paire en marche à l'application d'un paquet (R-a) | `pair_projection_held_until_pause` | L7 | aucun paquet appliqué pendant la marche ; les deux mondes reçoivent l'édition au même pas à la pause ; empreintes égales à la reprise |
| texte non fiable (DEC-152) | tests de schéma de `commandes.md` sur les résultats de §9 | L7 | chaque champ de texte venu du document marqué `untrusted` |
| pistes, grandes maquettes | `prep-pistes` (B4), `prep-grande-maquette` (B3, avec `ecs.md`) | — | règles de `etude-usages-hors-jeu.md` §12, lues avec DEC-130 ; aucun lot ne les attend (TM-S3 à TM-S10, §13) |
| durabilité par plateforme (T-DOC-8) | `prep-durable-plateforme` | — | « conçu sans être mesuré » tant qu'aucune machine Linux ou Windows n'existe |

### Banc préparatoire `bench/prep-scene-formats` : ce qu'il mesure, et la règle qui décide

Mesuré **avant la porte** (règle 03, « Mesurer avant la porte »). La demande complète, pour l'agent
qui écrira le banc (jeu de données, candidates et leurs versions, récepteur de référence, conditions
de mesure), est `docs/plan/P1-bancs-preparatoires/scene.md` ; ce qui fait foi pour le design est la
table et les règles ci-dessous. Un écart qui ne dépasse pas deux fois le plus grand écart
interquartile des deux mesures s'écrit « dans le bruit » et ne tranche rien.

| Question | Ce qui est mesuré | Variantes | Ce qu'elle décide |
|----------|-------------------|-----------|-------------------|
| Q-SC1 lecture en flux | Mo/s et ns par objet, un thread, à 10⁴, 10⁵, 10⁶ objets | `toml_parser` à événements, lecture directe, **avec et sans son option `simd`** ; `toml_parser` traduit en événements de valeur poussés par un appel indirect (la forme de §3.4) ; `toml` en arbre ; JSON Lines par `serde_json` ; `ron` ; `kdl` | règles 1, 2, 7 : le lecteur, le format, l'option `simd` |
| Q-SC2 lecture en parallèle | découpage en blocs puis lecture de tranches de `chunk` octets sur 1, 2, 4, 6, 8 threads, 10⁶ objets | `chunk` ∈ {64 Kio, 256 Kio, 1 Mio, 4 Mio} ; découpage par boucle simple et par `memchr::memmem` (recherche vectorisée) | règles 2, 3, 7 : `scene.load.chunk_bytes`, le découpage vectorisé |
| Q-SC3 mémoire de pointe | octets alloués au plus haut pour lire 10⁶ objets, rapportés à la taille du fichier | les candidates de Q-SC1 | règle 1 : qu'une lecture en arbre est exclue ; le facteur mémoire d'une ouverture (§3.12) |
| Q-SC4 écriture des flottants | ns par valeur `f32` et `f64`, puis Mo/s du fichier entier ; exactitude sur 10⁷ valeurs par type (aléatoires, sous-normales, `-0.0`, extrêmes, infinis) relues au bit près | bibliothèque standard, `ryu`, `zmij` | règle 4 : le formateur des nombres |
| Q-SC5 fusion par git | 1 000 essais par disposition : une base de 10⁴ objets, deux auteurs (graines différentes) qui ajoutent chacun 20 objets et changent un champ de 50 objets disjoints ; `git merge-file` ; essais en conflit et blocs en conflit ; puis deux auteurs qui changent deux champs voisins d'un même bloc | objets triés par identifiant, par hiérarchie, par création ; ordre des frères par clé ou par liste dans le parent | règle 5 : l'ordre du fichier et la forme de l'ordre des frères (§3.4, §3.8) |
| Q-SC6 enregistrement sûr | écrire N fichiers (N ∈ {1, 16, 256}) de {64 Kio, 1 Mio}, les rendre durables, les renommer : durée totale, médiane et p95 | `full` (`sync_all` par fichier) ; `once` (`rustix::fs::fsync` par fichier, puis un `sync_all`) ; `none` ; et la synchronisation du dossier ajoutée aux deux premières | règle 6 : le défaut de `persist.sync` (`commandes.md` §3.4.1), et `rustix` dans `t3dd_command` |
| Q-SC7 taille des fichiers | taille de 10⁶ objets par forme, brute et compressée | TOML, JSON Lines, RON, KDL | `scene.file.default_shard_count`, et l'ordre de grandeur qui sert aux seuils de B1 et B7 |

**Les règles, écrites d'avance :**

1. **Lecteur.** Deux **budgets absolus** (DEC-130 les garde), justifiés : **≥ 150 Mo/s** sur un
   thread à 10⁶ objets, traduction en événements de valeur comprise (Q-SC1) — lire en un fil les
   quelque 600 Mo d'une scène de 10⁶ objets en 4 s, donc sous le budget de 3 s de la règle 2 sur
   huit fils ; et une mémoire de pointe **≤ 1,5 fois** la taille du fichier (Q-SC3) — la lecture en
   flux (D13) ne garde que le texte et une demi-fois pour ses structures, jamais un arbre. Les deux
   tenus : la scène se lit par `toml_parser`, sans lecteur à nous annoncé. Entre 50 et 150 Mo/s :
   `toml_parser` reste le lecteur de tout fichier, et un lecteur de la seule forme canonique, écrit
   chez nous, est annoncé ; sous 50 Mo/s, il est dû dès le lot L1. Un tel lecteur, s'il est écrit,
   **est gardé dès qu'il lit plus vite que `toml_parser` au-delà du bruit** sur `bench/scene-document`,
   quelle que soit la taille du gain (DEC-130 ; le « au moins deux fois mieux » d'origine est retiré).
   Dans tous les cas, le fichier reste du TOML 1.1 valide.
2. **Format.** Le format se choisit d'abord sur ce qu'il sait faire (DEC-102, « capable »), justifié
   par écrit : TOML garde les commentaires et la forme d'un fichier qu'une personne écrit, se fusionne
   ligne à ligne par git (règle 5), et c'est la famille des réglages ; JSON Lines n'a pas de
   commentaire et n'est pas fait pour être écrit à la main. Une candidate qui ne couvre pas ces
   besoins ne gagne pas sur sa seule vitesse (DEC-102) : JSON Lines plus rapide au-delà du bruit ne
   change donc pas le format. Ce qui l'amenderait est le **budget absolu** : la lecture TOML de 10⁶
   objets au-delà de **3 s** sur 8 threads (Q-SC2) ; elle se mesure, et JSON Lines se publie à côté
   pour dire ce qu'on laisse. (Le seuil relatif d'origine, « plus de quatre fois plus vite », est
   retiré par DEC-130.) Sinon TOML est gardé.
3. **Grain de découpe.** `scene.load.chunk_bytes` est la taille dont l'accélération à 8 threads
   n'est battue par aucune autre au-delà du bruit (Q-SC2, lue avec DEC-130 : plus de seuil de 10 %) ;
   si plusieurs sont invaincues, le repli, 1 Mio, s'il est lui-même invaincu ; sinon la plus
   rapide des invaincues (le bruit n'est pas transitif : deux tailles invaincues peuvent battre
   le repli). Sur la mesure versée, les quatre tailles sont dans le bruit : 1 Mio.
4. **Flottants.** `zmij` si Q-SC4 le donne plus rapide que la bibliothèque standard au-delà du bruit
   et que l'exactitude est totale ; sinon la bibliothèque standard. `ryu` seulement s'il bat les
   deux. Une valeur qui ne se relit pas au bit près exclut la candidate.
5. **Ordre du fichier.** La disposition qui a le moins d'essais en conflit (Q-SC5) ; à égalité
   (intervalle de confiance à 95 % sur la proportion), le tri par identifiant. Si deux champs
   voisins d'un même bloc changés par deux auteurs donnent un conflit dans plus de la moitié des
   essais, c'est une limite dite, et l'outil de fusion par champ reste à P8.
6. **Durabilité.** `persist.sync` (`commandes.md` §3.4.1) vaut `full` par défaut si `full` tient en
   **≤ 200 ms** pour 16 fichiers de 1 Mio (Q-SC6) ; sinon `once`, s'il fait mieux que `full`
   au-delà du bruit, et `rustix` entre alors dans les dépendances de `t3dd_command` (pour les seules
   plateformes Apple) ; sinon `full`, et `rustix` n'entre pas. Le coût de la synchronisation des
   dossiers est publié ; elle est faite avec `full` et `once`, sous macOS et Linux.
7. **Vectorisation (T-CPU-2).** L'option `simd` de `toml_parser` est retenue si elle lit plus vite
   au-delà du bruit à 10⁶ objets (Q-SC1) ; le découpage par `memchr::memmem` est retenu s'il découpe
   plus vite que la boucle simple au-delà du bruit (Q-SC2), quelle que soit la part du découpage dans
   la lecture (DEC-130 ; la condition d'origine, « le découpage pèse plus de 5 % », est retirée). Les deux sont des dépendances déjà dans `Cargo.lock` (`memchr`, sous `toml_parser`
   avec l'option `simd`) ; aucune n'ajoute de licence.

### Résultats de `prep-scene-formats`, et les décisions qu'ils donnent

**La mesure.** `bench/resultats/P1/prep-scene-formats.json` (fiche :
`bench/prep-scene-formats/README.md`), le 2026-11-17 à 16 h 37 UTC, commit mesuré `6515a8d`
(publié sous ce commit par DEC-124 : des documents ont été committés pendant la mesure, rien de ce
que le banc construit ou lit ; voir son champ `publication_note`), Rust 1.100.0, machine de
mesure sur secteur, sans alerte thermique, **au repos selon le banc** : charge de 92 % au
départ, **116 % à la fin**, une machine virtuelle à 59,5 % du processeur parmi les programmes les
plus gourmands à la fin ; le refus des compilateurs était levé (`T3DD_BENCH_ALLOW_COMPILERS=1`),
mais aucun ne tournait, ni avant ni après ; 74 min de mesure. Profil `release` redit, niveau
`apple-m2`. 15 échantillons par cas (11 pour Q-SC6), médiane et écart interquartile (EIQ). **Les
échantillons sont à deux niveaux** : dans plusieurs cas, un groupe d'échantillons est nettement plus
lent que les autres (par exemple Q-SC1 à 10⁴ objets, échantillons 6 à 10 environ 1,6 fois plus lents),
signe d'une machine qui a travaillé à côté pendant un des lancements ; la médiane et l'EIQ les
comprennent, et la règle du bruit les absorbe ; le verdict de bruit de chaque
comparaison est celui que publie le banc (règle de DEC-103). Mo = 10⁶ octets. Jeu de données :
10⁶ objets, 602,6 Mo en TOML.

| Règle | Chiffres lus | Décision |
|-------|--------------|----------|
| 1. Lecteur | forme du moteur (événements de valeur), un thread, 10⁶ objets, **bloc par bloc**, avec `simd` : **163,0 Mo/s** (EIQ 1,6 Mo/s ; 3 696 ms par passe, EIQ 36 ms), à 13 Mo/s du seuil de 150, plus de deux EIQ ; sans `simd` : 152,9 Mo/s (EIQ 3,9). Document entier : 150,7 Mo/s avec `simd`, 139,3 sans. Mémoire de pointe bloc par bloc : **1,04 fois** le fichier, texte compris (0,036 fois sans lui) ; document entier : 10,0 fois | **`toml_parser` seul, sans lecteur à nous**, lu bloc par bloc, jamais le document entier d'un coup (§3.4). Lecture du design, écrite : la règle se lit sur la forme du moteur telle qu'elle est retenue, donc avec `simd` (règle 7) et bloc par bloc (la lecture du design, que la fiche du banc nomme ainsi ; le document entier dépasse le seuil de mémoire) |
| 2. Format | JSON Lines 475,2 Mo/s, un thread, contre la meilleure lecture TOML 170,6 Mo/s (`simd`, lecture directe, bloc par bloc) : **2,79 fois** en débit (475,2 / 170,6 ; 3,06 en temps, 3 533,4 / 1 154,6 ms, les deux fichiers n'ayant pas la même taille), sous le seuil de 4 ; meilleure lecture TOML sur 8 threads : **0,69 s** (tranches de 64 Kio : lecture 0,656 s et découpage `memmem` 0,035 s), sous le seuil de 3 s ; au défaut de 1 Mio, 0,73 s (693,8 + 34,6 ms) | **TOML gardé** : le budget de 3 s est tenu, et JSON Lines ne couvre pas les besoins (DEC-102) ; relu avec DEC-130 à la passe de cohérence, le seuil relatif de 4 retiré, la décision ne change pas |
| 3. Grain | à 8 threads, accélération 5,71 (64 Kio), 5,52 (256 Kio), 5,40 (1 Mio), 5,60 (4 Mio) ; les six comparaisons entre tailles sont **dans le bruit** | aucune taille n'en bat une autre au-delà du bruit (DEC-130) : la règle prend son repli, **1 Mio** (`scene.load.chunk_bytes`) ; l'ancienne lecture « la plus petite à 10 % de la meilleure » aurait donné 64 Kio |
| 4. Flottants | exactitude : 10⁷ valeurs par type relues au bit près par les quatre formateurs (NaN relus NaN, charge perdue, comme TOML le veut) ; `zmij` contre la bibliothèque standard, plus rapide au-delà du bruit partout : `f32` de scène 27,6 contre 55,9 ns, `f64` de scène 25,2 contre 68,9 ns, fichier entier 0,82 s contre 1,30 s ; `ryu` : plus rapide que `zmij` et que la bibliothèque standard **au-delà du bruit** sur les `f32` de scène (25,27 contre 27,58 ns, seuil 0,79 ns), plus lent que `zmij` sur les trois autres jeux, dans le bruit sur le fichier entier | **`ryu` pour les `f32` de scène, `zmij` ailleurs** (DEC-221 ; la première lecture, `zmij` seul, question 11, est remplacée) |
| 5. Ordre | essais en conflit sur 1 000 : hiérarchie + clé d'ordre **50** (5,0 %, IC 95 % 3,8–6,5 %), hiérarchie + liste des enfants 51 (5,1 %, 3,9–6,6 %), par identifiant + clé 194 (19,4 %), par identifiant + liste 210, ordre de création 1 000 ; fusions propres mais fausses : 1 par identifiant (pour chaque forme des frères), 0 par hiérarchie. Deux champs voisins du même bloc : conflit dans **1 000 essais sur 1 000** | **ordre de la hiérarchie** (§3.4) ; la forme des frères reste la **clé par enfant** (lecture de l'architecte, ci-dessous) ; champs voisins : **limite dite** (§3.8), fusion par champ à P8 |
| 6. Durabilité | `full`, 16 fichiers de 1 Mio : **77,2 ms** (EIQ 6,6 ; p95 82,3), sous 200 ms ; pour mémoire, `once` 12,1 ms (6,4 fois plus rapide, au-delà du bruit), `none` 4,2 ms ; synchronisation du dossier en plus de `full` : 80,0 ms (dans le bruit) ; pour un seul fichier de 1 Mio, 9,9 contre 5,1 ms (+4,9 ms : 9,947 − 5,058) ; 256 fichiers de 1 Mio : 1,29 s avec `full`, 0,13 s avec `once` | **`persist.sync = full`** par défaut ; **`rustix` n'entre pas** dans `t3dd_command` (demande à `commandes.md`, §13) |
| 7. Vectorisation | `simd` contre sans, 10⁶ objets : forme du moteur bloc par bloc 3 696 contre 3 943 ms, **au-delà du bruit** (écart 246 ms, seuil 201 ms) ; les trois autres lectures (directe, document entier) **dans le bruit**. Découpage : boucle sur les lignes 283,2 ms, soit **29 %** de la lecture parallèle à 8 threads (tranches de 1 Mio) ; `memmem` 34,6 ms (8,2 fois plus vite, au-delà du bruit), soit 4,7 % à 1 Mio (`share_of_cut_by_memmem` 0,04745, 8 fils) et 5,0 % à 64 Kio | **option `simd` retenue** (lecture de l'architecte : la règle se lit sur la forme du moteur, la seule au-delà du bruit, et de peu) ; **découpage par `memchr::memmem` retenu** (lecture : « le découpage pèse » se lit sur la boucle simple qu'il remplace) |
| Q-SC7 (sans règle) | 10⁶ objets : TOML 602,6 Mo, JSON Lines 548,6 Mo, RON 729,1 Mo, KDL 581,1 Mo ; compression non mesurée (pas de `zstd` niveau 3 en Rust sûr sans nouvelle licence) | `scene.file.default_shard_count` = 256 confirmé (environ 2,4 Mo par tranche) |

Autres chiffres publiés, qui ne tranchent rien ici : la traduction en événements de valeur coûte
4,6 % de plus que la lecture directe (`simd`, bloc par bloc, au-delà du bruit ; 8,2 % sans `simd`,
dans le bruit) ; `toml` en arbre lit à 62,6 Mo/s et prend 35,7 fois le fichier ; `ron` 129,7 Mo/s ;
`kdl` 4,0 Mo/s, non lu à 10⁶ objets (mémoire prévue au-delà de 8 Gio, 2,89 Go mesurés à 10⁵).

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites, au mainteneur
de les confirmer ; §13) :

- **Règle 5, forme de l'ordre des frères.** Le moins d'essais en conflit est « hiérarchie + clé
  d'ordre » (50), à égalité, au sens de la règle, avec « hiérarchie + liste des enfants » (51). Le
  repli de la règle (« à égalité, le tri par identifiant ») nomme un ordre des objets, pas une forme
  des frères, et le tri par identifiant n'est pas parmi les ex æquo (194 essais en conflit) : il ne
  s'applique pas. Ce design garde la clé par enfant, sa forme déjà écrite, qui donne aussi moins de
  blocs en conflit (51 contre 73). L'ordre des objets, lui, est tranché sans ambiguïté : la
  hiérarchie bat le tri par identifiant au-delà de l'intervalle de confiance.
- **Règle 7, option `simd`.** La règle dit « lit plus vite au-delà du bruit à 10⁶ objets » sans
  nommer la lecture ; une seule des quatre comparaisons est au-delà du bruit, celle de la forme du
  moteur, et de peu (246 ms pour un seuil de 201 ms). Retenue sur elle. Si l'on lisait la règle
  sur la lecture directe, l'option ne serait pas retenue ; la règle 1 serait alors lue sur 152,9
  Mo/s, à moins de deux EIQ du seuil, donc dans le bruit, et la règle 1 n'a pas de repli écrit pour
  ce cas.
- **Règle 7, découpage.** « Le découpage pèse plus de 5 % » : à 8 threads et tranches de 1 Mio, la
  boucle simple pèse 29 %, `memmem` lui-même 4,7 % (5,0 % à 64 Kio : lue sur `memmem`, la règle
  dépendrait donc de la taille de tranche). Lu sur la boucle simple, celle que `memmem` remplace.
  Relue avec DEC-130 (passe de cohérence du 2026-11-19) : la part ne compte plus, seule compte la
  vitesse au-delà du bruit, que `memmem` a ; la décision ne change pas.
- **Règle 4, `ryu`.** « `ryu` n'est retenu que s'il bat les deux » : il les bat au-delà du bruit
  sur les seuls `f32` de scène (25,3 contre 27,6 ns pour `zmij`, seuil 0,79 ns), perd sur les trois
  autres jeux, et l'écart sur le fichier entier est dans le bruit. La règle ne dit pas sur quel jeu
  se lire. Première lecture : `zmij` gardé seul (question 11, DEC-125). **Remplacée par DEC-221**
  (2026-11-19), lue avec DEC-130 : chaque option gagne un jeu, on combine ; `ryu` écrit les `f32`
  de scène, `zmij` le reste.
- **Règle 3.** Le premier critère donnerait 64 Kio, mais tous les écarts entre tailles sont dans le
  bruit : le repli « à défaut d'écart lisible, 1 Mio » est appliqué (DEC-103 : un écart dans le
  bruit ne tranche rien).
- **Règle 1, mémoire.** La règle ne dit pas si le texte du fichier compte : les deux rapports
  (1,04 et 0,036) tiennent le seuil de 1,5.

### Tests et bancs de la troisième passe

| Point | Test ou banc | Lot | Attendu |
|-------|--------------|-----|---------|
| écarts de cellule (§3.22.1) | `cell_delta_round_trips`, `cell_delta_base_mismatch_kept` | L1 | aller-retour octet pour octet ; un écart à base périmée gardé, signalé, non appliqué |
| projection d'une cellule (§3.22.1) | `cell_projection_is_pure` | L4 | même lot octet pour octet, deux fois, à 1 et N workers |
| écrans (§3.22.2) | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` | L2 | chaîne littérale refusée et gardée ; chemin inchangé après un réordonnancement des frères |
| piste de son (§3.22.3) | `sound_track_event_curve_round_trips` | L1 | courbe `event` relue et réécrite à l'identique ; un chemin à la place d'un nom d'événement refusé |
| effet (§3.22.4) | `effect_instance_round_trips_seed` | L1 | graine, type et pas de naissance relus ; aucun autre état |
| migration en mémoire (§3.22.5) | `migration_same_from_file_and_memory` | L6 | mêmes empreintes par les deux entrées |
| sauvegarde (§3.22.6) | `save_photo_is_one_step`, `save_written_atomically` ; `save_golden_files_open_current`, `save_newer_than_game_refused` | L6 ; L1 | rien du pas suivant dans la photo ; ancienne ou nouvelle sauvegarde après un échec, jamais un fichier coupé ; fichiers d'or lus ; refus nommé |
| éditeur (§3.22.7) | `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` ; `selection_never_written`, `heavy_inline_refused_at_save`, `play_snapshot_is_current_state` ; `thumbnail_key_round_trips` | L7 ; L6 ; L1 | état `mixed` quand trois objets ne s'accordent pas ; refus sans cible ; fichier identique après une sélection ; tableau trop long refusé ; l'instantané porte les éditions non enregistrées |
| stockage (§3.22.8) | `scene_round_trip_on_memory_storage` | L6 | même empreinte sur `MemoryStorage` et sur disque |
| photo de sauvegarde | `bench/scene-document`, scénario « sauvegarde » à 10⁴ et 10⁶ entités | L9 | durée publiée, comparée à `scene.save_game.photo_budget_fraction` ; `prep-sauvegarde-fond` en P7 |

### Questions ouvertes des fiches de bancs : réponses (seconde passe)

Les fiches de `docs/plan/P1-bancs-preparatoires/scene.md` (commit `5ba746a`) posent trois questions :

| Question de la fiche | Réponse | Pourquoi |
|----------------------|---------|----------|
| 1. `prep-pistes` : règle du coût des ticks face aux secondes flottantes ; `f32`, `f64` ou les deux | **la lecture de la fiche est retenue** : le format en ticks est décidé et ne se remet pas en cause ; si les ticks coûtent plus que les secondes flottantes au-delà du bruit, l'écart est publié et ce design en cherche la cause par amendement (une conversion de cadence préparée une fois par courbe, par exemple), sans changer le format. Le témoin mesure **les deux**, `f32` et `f64` | le format garde l'exactitude (0 clé déplacée à l'aller-retour, sinon défaut) ; le coût se corrige dans l'évaluation, pas dans le fichier |
| 2. `prep-durable-plateforme` : quel défaut sur une plateforme qui dépasse 200 ms | **`full` reste le défaut partout** ; le dépassement est publié avec la plateforme, le système de fichiers et le disque. Un autre défaut (`once` : une synchronisation par fichier puis une seule vidange par lot, là où le système l'offre) n'entre sur une plateforme que par amendement, et seulement s'il garde la même promesse (après un retour réussi, l'ancienne ou la nouvelle version, jamais un fichier coupé) | l'enregistrement est un travail de fond qui ne bloque aucune image (§3.13) : sa durée gêne moins qu'une scène perdue ; la vitesse ne justifie pas seule de baisser la durabilité |
| 3. `prep-scene-fusion` : le témoin S4 | **retenu** | un vrai conflit sur le même champ, où une fusion propre serait fausse : il rend la règle « zéro fusion fausse » vérifiable |

## 13. Écarts, risques, questions ouvertes

### Préparation à la validation (DEC-223, 2026-11-19) : ce qui a changé, et où

Seules ces retouches ; rien d'autre n'est réécrit.

| Retouche | Où |
|----------|----|
| les points qui attendaient une mesure ont chacun un défaut, un banc et une règle (tableau « À trancher par la mesure » ci-dessous) ; L1 n'attend plus `prep-pistes`, L10 n'attend plus `prep-scene-fusion` | §3.19, §3.20, §12, §13, §14 |
| la courbe d'une piste s'écrit en sous-table `[object.track.curve]` (une table en ligne tient sur une ligne en TOML 1.0) ; pentes `hermite` en valeur par seconde, poignées `bezier` en part de l'intervalle et écart de valeur (défaut réel relevé par le banc `prep-pistes`) | §3.20 |
| la part de `memmem` dans la lecture parallèle : **4,7 %** (`share_of_cut_by_memmem` 0,04745 à 1 Mio, 8 fils), et non 4,8 % | §12 (règle 7, deux fois), §13 (question 10) |
| « machine de référence » remplacé par « machine de mesure » (DEC-148) | §3.12, §3.13, §8, §9, §12 |
| `scene.load.max_concurrent` : relu aux cinq endroits qui le citent (§9, §13 trois fois, et `ordonnanceur.md`) ; tous disent `machine = none`, défaut 2 : déjà aligné par la passe de cohérence (`11d31d1`), rien à changer | §9, §13 |
| DEC-221 (`ryu` pour les `f32` de scène, `zmij` ailleurs) : déjà au §3.4, §10, §12, §13 (question 11) et §14 ; la fiche de `prep-pistes` le dit désormais aussi | `docs/plan/P1-bancs-preparatoires/scene.md` |
| la question 12 (un lecteur à nous) devient un point à trancher par la mesure (TM-S15) ; une seule question neuve au mainteneur, les téléchargements des outils de mesure (question B) ; tranchée le même jour par DEC-224, option (a) | §13 |

### À trancher par la mesure (DEC-223, 2026-11-19)

Le mainteneur valide ce design sans attendre ses mesures (DEC-223). Chaque point qui dépend d'une
mesure a ici **le défaut que le design prend en attendant** — l'option la plus probable d'après les
mesures et les essais déjà faits —, **le banc qui tranchera** et **la règle qui choisira** :
l'option plus rapide au-delà du bruit l'emporte, sans seuil relatif ; un écart dans le bruit garde
le défaut et se remesure ; quand chaque option gagne sur un point, on les combine (DEC-103,
DEC-130). Une mesure faite sur la machine du moment ne vaut que pour elle (DEC-148). Partout où
c'était possible, le défaut est un **réglage déclaré** (DEC-105). **Aucun lot n'attend ces
mesures** : chacun code le défaut, et la mesure le corrige plus tard par amendement.

| # | Point | Défaut pris en attendant | Banc qui tranchera | Règle qui choisira |
|---|-------|--------------------------|--------------------|--------------------|
| TM-S1 | fusion : ce que font git et Mergiraf sur les quatre cas (champs voisins, objets différents, déplacé et changé, même champ changé des deux côtés) ; `prep-scene-fusion` n'est pas écrit (il demande Mergiraf, question B, tranchée en (a) par DEC-224 : Mergiraf installé à son lancement, dans un dossier temporaire effacé après) | `merge3` champ par champ tel qu'écrit (§3.19) ; les quatre cas sont ses tests `merge3_*` (L10) | `prep-scene-fusion`, après la validation : partie `git merge-file` et Mergiraf, puis notre pilote après L10 | notre pilote : 0 conflit sur les champs voisins, 0 fusion fausse sur les quatre cas, toujours un fichier valide (seuils absolus) ; un cas que Mergiraf fusionne juste et que `merge3` laisse en conflit est un défaut de `merge3`, corrigé par amendement |
| TM-S2 | durée d'une fusion, à 10⁴ et 10⁶ objets | publiée, sans seuil | `prep-scene-fusion` ; `bench/scene-document`, B12 (L9) | une forme de `merge3` plus rapide au-delà du bruit remplace celle en place |
| TM-S3 | aller-retour des pistes dans le fichier (§3.20) | le format de §3.20 : ticks `i64` et `Rate`, courbe en sous-table, pentes en valeur par seconde, poignées en part de l'intervalle ; `ryu` pour les `f32`, `zmij` pour les `f64` (DEC-221) | `prep-pistes`, partie « aller-retour » (en cours, finit avant ou après la validation) | 0 clé différente et 0 clé sur une autre image pour les ticks, sur 60 s, 1 h et 24 h ; un seul écart est un défaut, corrigé au lecteur ou à l'écrivain de L1 (les fichiers d'or de L1 le tiennent ensuite) |
| TM-S4 | coût des ticks face aux secondes flottantes ; forme qui **prépare** la conversion (question 1 du banc) | pour l'évaluateur de P6b et P6e (aucun en P1) : l'instant de l'image converti une fois **par cadence et par image**, partagé par les courbes de cette cadence | `prep-pistes`, partie « coût » : la forme (a) qui convertit par courbe y est mesurée ; la forme préparée s'y ajoute si l'agent qui conduit l'accepte avant la mesure du banc, sinon au banc du design du séquenceur (P6e) | si les ticks coûtent plus que les secondes flottantes au-delà du bruit, l'écart est publié et la cause cherchée dans l'évaluateur, jamais dans le format ; entre la forme préparée et (a), la plus rapide au-delà du bruit ; dans le bruit, la forme préparée reste |
| TM-S5 | le genre `mixed`, ajouté par le banc (question 2) | **lu dans la règle de coût** comme les quatre autres genres : une séquence mélange ses genres, c'est le cas réel | `prep-pistes` | celle de P2, genre par genre et pour `mixed` |
| TM-S6 | clés « tombées sur une autre image » des secondes flottantes : définition exacte ou calculée en flottant (question 3) | pour les ticks, les **deux** définitions doivent donner 0 ; pour les secondes flottantes, publiées sans règle, le design lit `keys_on_another_image_in_float` (ce que ferait un évaluateur en flottants), l'exacte publiée à côté | `prep-pistes` | aucune pour les flottants (le format en ticks est décidé) ; celle de P1 pour les ticks |
| TM-S7 | les choix faits par le banc faute de texte (le design ne les fixait pas) | cadence des images 120 (DEC-116) ; séquence de 60 s ; aller-retour sur 60 s, 1 h et 24 h (la journée de `prep-temps-rationnel`) ; plages des nombres tirés en constantes nommées du banc, écrites dans le résultat : **acceptés**, ce sont des données de banc et non des valeurs du moteur, que DEC-105 vise ; dans le moteur, un `bezier` se résout par **4 pas de Newton** (réglage de l'évaluateur, déclaré par le design du séquenceur) et les pentes `hermite` sont en valeur par seconde dans le fichier, converties par tick une fois par courbe à l'évaluation | `prep-pistes` (le reste le plus grand, `bezier_largest_residual`, publié) | le nombre de pas : le plus petit dont le reste le plus grand reste sous 10⁻⁵ de l'intervalle ; moins de pas, c'est plus rapide |
| TM-S8 | évaluation sur la carte graphique (partie bloquée avant P2 ; question 5 du banc) | ticks `i64` dans le shader là où l'appareil a les entiers de 64 bits, **capacité lue sur l'appareil au démarrage**, jamais supposée d'après une API ou un nom de machine (DEC-142, DEC-148) : `shaderInt64` sous Vulkan, `Int64ShaderOps` sous Direct3D 12, la capacité correspondante sous Metal `[à vérifier : gpu.md, P2]`, WebGPU sans elle aujourd'hui `[à vérifier : P8b]` ; sinon ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la séquence, et une courbe trop longue pour ce décalage évaluée sur le processeur : jamais retirée, bloquée seulement où le matériel manque (DEC-142) | partie « carte graphique » de `prep-pistes`, à P6b, par la couche graphique de P2 | entre le décalage de 32 bits sur la carte et l'évaluation sur le processeur, sur un appareil sans entiers de 64 bits : la plus rapide au-delà du bruit |
| TM-S9 | évaluation en WebAssembly (partie bloquée : la cible `wasm32-wasip1` et le lanceur `wasmtime` ne sont pas installés ; question B, tranchée en (a) par DEC-224 : ils s'installent à l'ouverture de P8b) | le même évaluateur en ticks | partie `wasm` de `prep-pistes`, à l'ouverture de P8b, une fois les deux logiciels installés | celle de P2 : un écart se corrige dans l'évaluateur, pas dans le format |
| TM-S10 | projection partielle d'une grande maquette, 10⁶ et 10⁷ objets (`load = "deferred"`, §3.20) | la projection partielle telle qu'écrite (`scene.projection.add`, `remove`) | `prep-grande-maquette`, partagé avec `ecs.md`, après la validation | celle de sa fiche (`docs/plan/P1-bancs-preparatoires/ecs.md`), lue avec DEC-130 |
| TM-S11 | durabilité d'une écriture sous Linux et Windows (T-DOC-8) | `persist.sync = full` partout | `prep-durable-plateforme`, conçu, quand une machine Linux ou Windows existe | `full` sauf dépassement publié de 200 ms pour 16 fichiers de 1 Mio ; un autre défaut sur une plateforme seulement par amendement, s'il garde la même promesse (§12) |
| TM-S12 | les vitesses dans le moteur (§12 : B1 à B8, B10, B12) : ouverture, frame pendant un chargement, compositions, mémoire par objet, pas d'annulation, édition, enregistrement, rien ne change, travail en pas | le code tel qu'écrit, sous les seuils proposés au §12 | `bench/scene-document` (L9) | un seuil manqué est un défaut, corrigé avant de rendre le lot (DEC-080) ; une forme plus rapide au-delà du bruit remplace celle en place |
| TM-S13 | ouvrir et enregistrer plus vite qu'Unreal (B9, B11) | le code tel qu'écrit | `bench/cmp-scene-files`, en P3, avec les scènes de comparaison | plancher : strictement plus rapide qu'Unreal, en édition et en jeu ; cible : deux fois |
| TM-S14 | les réglages marqués `to_measure` au §9 : `scene.load.large_block_bytes`, `scene.load.reserve_chunk`, `scene.load.memory_margin_fraction`, `scene.load.max_concurrent`, `scene.documents.capacity`, `scene.projection.outbox_max_bytes`, `scene.edit.gesture_wait_ms`, `scene.save.snapshot_budget_fraction`, `scene.save.snapshot_page_objects`, `scene.composition.max_depth`, `scene.edit.step_arena_block_bytes`, `scene.save_game.photo_budget_fraction` | la valeur écrite au §9, avec sa raison | `bench/scene-document` (la partie que nomme chaque ligne) | la valeur que la mesure donne, par amendement de valeur ; sinon celle en place |
| TM-S15 | un lecteur à nous de la forme canonique (ancienne question 12) | **aucun en P1** : `toml_parser` tient son budget (163 Mo/s pour 150), et le chemin rapide d'un jeu est le format cuit (P4) | `bench/scene-document`, B1 (ouverture d'une grande scène source), puis l'éditeur complet (P8) | si l'ouverture d'une grande scène source manque son seuil de B1, ou si l'éditeur montre qu'elle compte, le lecteur s'écrit, mesuré contre `toml_parser`, et il est gardé dès qu'il lit plus vite au-delà du bruit (règle 1 de `prep-scene-formats`, DEC-130) |

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis, et deux décisions du mainteneur du
2026-11-19. **Le design reste `SOUMIS` et repasse devant le mainteneur** (DEC-219) : son accord de
DEC-125 portait sur le commit `5c8df84`, et le bloc « Validation » n'a jamais été rempli ; tout ce
qui a changé depuis est listé au §15.

| Écart ou décision | Où | Ce qui change |
|-------------------|----|---------------|
| DEC-219 : le design repasse devant le mainteneur | en-tête, §15 | §15 « Amendements », qui disait « Aucun » à tort, liste les passes depuis `5c8df84` |
| DEC-221 : `ryu` pour les `f32` de scène, `zmij` ailleurs (`prep-scene-formats.json`, `comparisons` : `f32/scene`, `ryu` 25,27 ns contre `zmij` 27,58 ns, au-delà du bruit ; `zmij` gagne les trois autres jeux) | §3.1, §3.4, §7 (D14), §10, §11, §12, §13 (question 11), §14 (clés, L1) | l'écrivain choisit le formateur par le type du champ ; la forme du texte est fixée par l'écrivain (test `float_text_shape_same_for_both_formatters`) ; `ryu` 1.0.23 (Apache-2.0 OR BSL-1.0) entre dans les dépendances |
| « `zmij` et `memchr` si les règles 4 et 7 les retiennent » | §3.1 | les deux sont retenus (règles 4 et 7, DEC-125) |
| `history.get` citée ici, absente de `commandes.md` ; arguments de `history.list` et `history.undo` différents | §9 | `commandes.md` §9.1 déclare `history.get {document, step}` ; ce design renvoie à sa table, la seule |
| hôte `server` du module (DEC-136) absent de `core.md` | — | `core.md` §3.2 l'ajoute |
| `scene.load.max_concurrent` dit `machine = none`, 2, au §9, et « dérivé des unités disponibles » au §13 | §13 | une seule forme, celle du §9 : `machine = none`, défaut 2 (un chargement occupe déjà tous les workers, par tranches) ; les deux lignes d'histoire du §13 le disent |
| domaine au singulier : `tasks.*` | §3.12, §9, §12, §13 | `task.*` (réglages de l'ordonnanceur, `commandes.md` §9.3) |
| règles 1, 2 et 7 du banc préparatoire relues avec DEC-130 | §12, demande `docs/plan/P1-bancs-preparatoires/scene.md` | règle 1 : budgets absolus de 150 Mo/s et de 1,5 fois justifiés, un lecteur à nous gardé dès qu'il gagne au-delà du bruit (« deux fois mieux » retiré) ; règle 2 : la forme se choisit sur sa capacité (DEC-102) et le budget absolu de 3 s, « plus de quatre fois » retiré ; règle 7 : `memmem` retenu s'il découpe plus vite au-delà du bruit, « plus de 5 % » retiré ; aucune décision ne change |

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-206 ; les familles T-AUD, T-UI, T-MON,
T-EFX et T-JEU de `docs/regles/03-techniques-de-pointe.md`. P1 prévoit le format et les fonctions
pures ; le code des chantiers suivants y reste.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-195, DEC-196, T-MON-5, T-MON-7, T-MON-15 : cellules et écarts | §3.22.1, §4, §8, §9 | empreinte de cellule ; identités générées par la fonction du socle ; document `t3dd.cell_delta.v1` ; `project_cell` pure ; entrée par l'origine `Cell`, la limite S4 tombe pour ce cas | `cell_delta_*` (L1), `cell_projection_is_pure` (L4) |
| DEC-192, T-UI-9 : écrans en documents | §3.22.2, §8, §9 | `purpose = "ui_screen"`, chemin stable, genre `text_key`, chaîne littérale refusée | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2) |
| T-AUD-4 : piste de son | §3.20, §3.22.3, §8 | courbe `event` connue de P1, événements nommés, ticks d'une `Rate` | `sound_track_event_curve_round_trips` (L1) |
| T-EFX-2 : effets | §3.22.4, §8 | graine sauvée, jamais l'état des particules ; repère facultatif | `effect_instance_round_trips_seed` (L1) |
| DEC-203, T-JEU-5 : migration en mémoire | §3.22.5, §4, §8 | `SourceTree::from_world_saved` ; champs `saved` seule frontière | `migration_same_from_file_and_memory` (L6) |
| DEC-137, T-JEU-17, T-JEU-18 : sauvegarde de partie | §3.22.6, §4, §8, §9 | document `t3dd.save.v1`, photo à la frontière sous `scene.save_game.photo_budget_fraction`, écriture atomique de fond, migrations et fichiers d'or, plus récente refusée ; commandes `save.*` à P7 | `save_*` (L1, L6) ; `prep-sauvegarde-fond` (P7) |
| DEC-207 à DEC-210, `etude-editeur.md` §5 : points d'accroche de l'éditeur | §3.22.7, §9 | `scene.object.field_state` (propre, hérité, surchargé, mixte) ; « appliquer » et « rétablir » à cible obligatoire ; vignette et empreinte dans le document ou l'index ; présence et sélection jamais écrites ; données lourdes hors du texte ; `scene.snapshot.write` pour « Jouer » ; `rpds` et `imbl` refusés (MPL-2.0) | `field_state_reports_mixed`, `override_*_requires_*` (L7) ; `selection_never_written`, `heavy_inline_refused_at_save`, `play_snapshot_is_current_state` (L6) ; `thumbnail_key_round_trips` (L1) |
| DEC-215, T-WEB-5 : les deux chemins de l'export web | §3.21, §3.22.8, §14 (L6), Export web | lecture et écriture par `StorageBackend`, jamais `std::fs` dans la crate ; promesse de l'enregistrement inchangée ; rien pour un jeu natif | `scene_round_trip_on_memory_storage` (L6) |
| remarque de la contre-relecture (`502b202`) : ligne T-DOC-6 | §8 | le remplacement par `golden_files_are_writer_output` et l'étape `toml-1-0` y est dit | — |

**Coût éteint, en un mot.** Sans monde ouvert, sans module `ui`, sans module `save`, sans rechargeur :
trois formats de plus dans `format::syntax`, lus seulement quand un fichier les nomme ; aucune réserve
allouée.


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-145, DEC-148, DEC-150, DEC-152,
DEC-154, DEC-181 ; les lignes T-DOC-5 à T-DOC-8, T-REG-4, T-PIL-5, T-IO-3 de
`docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » de `etude-p1-commandes-reglages-scene.md`,
`etude-equipe.md`, `etude-usages-hors-jeu.md`, `etude-assets-streaming.md`, `etude-pnj-navigation.md` ;
la remarque R-a de la dernière relecture. Le design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-143, T-DOC-5 : fusion à trois voies en P1 | §1, §2 (Q-20), §3.8, §3.19 (nouvelle), §4, §8, §9, §14 (L10 neuf) | `merge3` sur l'arbre de source, sans monde (option `engine` de la crate) ; conflits rangés dans le document (`[[merge_conflict]]`), réglés par `scene.conflict.set` ; `scene.merge` ; pilote `t3dd merge-driver`, installé par `project.vcs.generate` (`core.md`) ; repli sur la fusion de texte de git | `merge3_*`, `merge_driver_falls_back_to_git_text` ; `prep-scene-fusion` |
| DEC-143 : diff sémantique | §3.19, §9 | déplacé, renommé, migré, chemins lisibles ; sortie `entries` ou `text` | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` |
| `etude-equipe.md` §4 : migration paresseuse, forme canonique vérifiée, découpage par zone | §3.10, §3.19, §9 | `scene.save.migrate = touched` ; `scene.validate {check_canonical}` ; règle « une scène par zone, les tranches pour les données denses » | `save_migrates_only_touched_objects` |
| DEC-154, T-DOC-6 : écrire du TOML 1.0, lire le 1.1 ; fichiers d'or | §3.4, §12 | écrivain limité à 1.0 ; lecteur de contrôle indépendant épinglé ; `tests/golden/` | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current` ; étape `toml-1-0` (`core-LT7`) |
| relecture de conformité : qui joue la lecture par `tomllib` | §3.4, §8, §12, §14 (L1) | `cargo test` de la crate ne dépend plus de Python : scene-L1 garde deux tests Rust (`writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, ce dernier remplace `canonical_output_is_toml_1_0_valid`) ; la lecture par `tomllib` est l'étape `toml-1-0` de `core-LT7` (DEC-189) | les deux tests (L1) ; l'étape `toml-1-0` |
| DEC-154, T-DOC-7 : format cuit en P4 | §3.17 | phrase ajoutée : seuls la forme résolue et son empreinte sont garanties | `prep-cuisson-formats` (P4) |
| T-DOC-8, DEC-142, DEC-148 : chemins par plateforme | §3.21 (nouvelle) | table capacité, chemin, repli, état : durabilité, fins de ligne, longueur et casse des chemins, recherche vectorisée, lecture | `prep-durable-plateforme` |
| T-REG-4 : schéma des composants dans le projet | §3.4, §3.19, §9 | `scene.schema.generate` vers `.t3dd/schema/` (non versionné) ; directive `#:schema` en tête de fichier | `scene_schema_validates_golden_files` |
| DEC-145, T-IO-3 : lien vers un asset par identité | §3.4, §3.10, §9 | `AssetRef` de 128 bits (`ecs.md` §3.3) ; un chemin refusé et gardé | `asset_path_refused`, `asset_ref_round_trips` |
| accord avec `core.md` fini : `AssetId(u128)` dans `t3dd_base` ; `project.validate` défini par `commandes.md` (DEC-188) | §3.4, §3.19, §13 | l'identité d'asset s'écrit en 32 chiffres hexadécimaux minuscules (forme de `core.md`), plus en `<16 hex>-<16 hex>` ; le renvoi de `project.validate` va à `commandes.md` §9.2 | `asset_ref_round_trips` ; `project_validate_refuses_merge_conflict` (`commandes-L6`) |
| DEC-181 : temps et pistes, charge différée, clé de source, métadonnées, clés réservées | §3.4 (exemple), §3.20 (nouvelle), §9 | temps en ticks et `Rate` ; `[[object.track]]` ; `load = "deferred"` ; `source_key` ; `[object.meta]` ; `time_offset`, `time_scale`, `sublayers`, `up_axis`, `meters_per_unit`, `source_units` réservés | tests de §3.20 ; `prep-pistes`, `prep-grande-maquette` |
| `etude-pnj-navigation.md` §8 : index de cases commun | §3.10 | aucun index dans le document ; l'index unique vit dans le monde (`ecs.md` §3.19) | — |
| DEC-152, T-PIL-5 : texte non fiable | §9 | textes du document marqués `untrusted` dans les résultats | tests de schéma de `commandes.md` |
| **R-a** : condition « paire en marche » au moment d'appliquer | §3.18, §9 | refaite au nœud 1 de la piste cible ; paquet retenu jusqu'à la pause du groupe ; rien demandé à `frame.md` | `pair_projection_held_until_pause` |
| état de l'art, techniques | §8 | lignes T-DOC-5 à T-DOC-8, T-REG-4, T-PIL-5, T-IO-3 ; six lignes d'état de l'art | — |

**Ce qui n'est pas repris, et pourquoi.** Une seconde forme du pilote, qui séparerait chaque champ
par une ligne vide pour que git fusionne seul (`etude-equipe.md` §3.3, variante (a)), n'est pas
retenue : elle allonge le fichier, ne règle ni les déplacements ni les migrations, et la variante
(b), le pilote, sert aussi l'éditeur. Ce qui est à P3b et P4, ce sont **les verrous** (prendre et
rendre un verrou sur un fichier lourd depuis l'éditeur, les commandes `vcs.*` qui les servent) ; Git LFS
et les commandes `project.vcs.*` sont préparés **dès P1** par `core.md` §3.15 (`project.create` et
`project.vcs.generate` écrivent `.gitattributes` avec les fichiers lourds en LFS, marqués
verrouillables, et le pilote de fusion ; le texte n'est jamais verrouillé, DEC-145).

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| hôte `server` | le module nomme l'hôte `server` | §3.2 |
| identités | déjà les mêmes sur toutes les machines ; écrit aussi pour deux compositions différentes, et testé | §3.18 (nouvelle), §12 |
| empreinte d'un document | `scene.get_fingerprint`, sur la forme résolue, pour la connexion (P9) et l'accord des pistes appariées | §3.18, §9 |
| serveur sans fenêtre | l'absence d'un module que l'hôte n'accueille pas est attendue : blocs comptés, pas d'avertissement ; le chargement (L4) reçoit la liste `ModulesNotHosted`, que le descripteur du module (L7) tire de l'annuaire (`KnownModule::hosts`, `core.md`) : L4 ne dépend pas de `t3dd_module` | §3.18, §9 (`scene.module_missing`, `scene.status`), §14 |
| état de l'art, techniques, export | une ligne d'état de l'art (identités des objets placés, entre serveur et client) ; `T-NET-1` ; l'export | §8 |
| pistes appariées | on charge une paire en pause, chaque piste par `scene.open` ; la reprise vérifie l'égalité des mondes (`frame.md`) ; `scene.open` refusé sur une paire en marche (`scene.pair_running`, lot L7, test `pair_load_refused_while_running`) ; l'accord est prouvé par `bench/session-solo` | §3.18, §9 |
| hors du document | état de prédiction, identités provisoires, table des joueurs : `runtime`, jamais enregistrés | §3.18 |
| preuves | trois tests | §12 |
| question tranchée par le mainteneur | chargement dans une paire en pause en P1 ; chargement daté en P9 (DEC-169) | §3.18 |
| origine des lots | le nœud S4 applique ses lots avec l'origine `Service { owner: "scene" }` : un retour ne revient pas avant un chargement (`ecs.md` §3.17.2) | §14 (L4) |
| éditions et paires ; limite du rembobinage | éditions et projections vers une paire en marche refusées (`scene.pair_running`), acceptées en pause ; une partie éditée en direct ne se rembobine pas avant sa dernière édition (`ecs.rollback_before_load` nomme `scene`) | §3.18, §9, §12, §14 (L7) |
| lots | aucun lot nouveau : L0 (hôte `server` au manifeste), L4 (chargement selon la liste `ModulesNotHosted`), L7 (`scene.get_fingerprint`, la liste tirée de l'annuaire) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Les sept questions ci-dessous (« Questions pour le mainteneur ») sont tranchées : le conseil est
suivi partout (DEC-108). Aucune mesure n'est faite : les `[à mesurer]` restent.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| Réponses du mainteneur aux questions 8 à 11 (DEC-125) | conseil suivi partout | §13 |
| Q1 : module au choix, pris par défaut | « sous réserve de la réponse » devient « décidé » | §3.2, §13 (écarts, points qui attendaient) |
| Q2 à Q6 : valeur égale au défaut écrite ; chargement petit à petit ; chacun annule le sien ; la dernière modification l'emporte, contrôle à la demande ; un fichier sauf demande | rien dans le corps : c'était déjà le défaut écrit | §13 (points qui attendaient) |
| Q7 : un champ ajouté prend le défaut, sans version | « question au mainteneur » devient « décidé » | §13 (écarts) |
| `docs/plan/P1-lots.md` §4 (points 9, 10, 13, 18) et l'amendement de `core.md` (`core-L0b`), décisions de l'agent qui conduit le chantier | dépendances nommées par lot : `ecs-L3` (au lieu de « `t3dd_ecs` (base) » et du « lot des colonnes détachées »), `ecs-L5` (lots de création), `ordonnanceur-L4`, `frame-L3`, `commandes-L1` ; `scene-L7` dépend de `reglages-L4`, `commandes-L2`, `core-L6`, `core-L7` ; clés de `[workspace.dependencies]` écrites par `core-L0b` (l'inscription par l'agent qui conduit tombe), L0 l'attend ; dans l'exemple, L7 ne possède que `src/scene_demo/**` et `scenes/**`, coquilles créées par `core-L7`, qui tient le manifeste et `main.rs` | §14 |
| **Résultats de `prep-scene-formats`** (`bench/resultats/P1/prep-scene-formats.json`, commit `6515a8d`, DEC-124 ; règles 1 à 7 appliquées) | lecteur : `toml_parser` seul, avec `simd`, bloc par bloc, jamais le document entier (163 Mo/s, 1,04 fois le fichier) ; TOML gardé (JSON Lines 2,8 fois plus rapide seulement en débit, 3,1 en temps) ; `scene.load.chunk_bytes` = 1 Mio (repli : écarts dans le bruit) ; flottants par `zmij` ; **objets dans l'ordre de la hiérarchie** au lieu du tri par identifiant (5,0 % des fusions en conflit contre 19,4 %) ; champs voisins : limite dite ; `persist.sync = full` (77 ms), `rustix` n'entre pas ; découpage par `memmem` ; 256 tranches confirmées (2,4 Mo) ; T-CPU-2 appliquée, l'écart retiré ; tous les `[à mesurer : banc préparatoire …]` remplacés ; quatre lectures de règle au mainteneur (questions 8 à 11) ; demandes à `commandes.md` et `reglages.md` ci-dessous | en-tête, §2 (Q-20), §3.4, §3.7, §3.8, §3.12, §3.13, §6, §7, §8, §9, §10, §11, §12 (« Résultats »), §13, §14 |
| Lecture de conformité courte du report des résultats (`1118b18`) | « aucune vitesse mesurée » corrigé (en-tête et « Ce qui n'a pas pu être vérifié ») ; provenance complétée (charge de 116 % à la fin, machine virtuelle à 59,5 %, refus des compilateurs levé sans qu'aucun tourne, échantillons à deux niveaux) ; `ryu` au-delà du bruit sur les `f32` de scène : lecture de la règle 4, question 11 ; 0,69 s (tranches de 64 Kio, meilleure lecture) distingué de 0,73 s (défaut de 1 Mio) ; 0,98 s et 2,4 Mo par tranche marqués « calculé » ; parts du découpage à 1 Mio, et 5,0 % à 64 Kio ; synchronisation du dossier +4,9 ms ; origine de `scene.file.default_shard_count` ; 7 % au lieu de 6 % (question 9) | en-tête, §3.4, §3.12, §9, §10, §11, §12, §13 |
| Lecture de conformité courte, point 1 (crates neuves de P1), décision de l'agent qui conduit le chantier | L0 ne nomme pas `t3dd_module` (né à `core-L6`) ; L7 ajoute cette seule ligne au manifeste, exception écrite à « L0 seul propriétaire du manifeste » ; vérifié : les autres crates neuves nommées, `t3dd_collections` et `t3dd_journal`, sont attendues par L0, qui dépend désormais aussi de `core-L5` | §10, §14 (texte d'ouverture, L0, L7) |
| Audit des bancs préparatoires de P1 (2026-11-17), points SC-1 et SC-2 | B12 promettait « aucun conflit pour des objets disjoints dans au moins 99 % des essais (règle 5) » : la règle 5 ne fixe aucun taux, et la mesure donne 95,0 % sans conflit (`result.results.q_sc5.layouts`, `b-hierarchy+d-order-key` : `in_conflict` 50 sur `trials` 1 000, `share_in_conflict_95` 0,038–0,065) ; B12 écrit le chiffre mesuré, et ne dit plus que deux champs d'un même objet fusionnent (`neighbouring_fields.in_conflict` 1 000 sur 1 000). Règle 2 : le rapport de JSON Lines à TOML est 2,79 en débit (475,2 / 170,6 Mo/s, `q_sc1.sizes[2]`, `serde_json/jsonl` et `simd` `toml_parser/direct/blocks`) et 3,06 en temps (`reading_aid.rule_2…ratio_b_over_a`) ; « 3,06 fois » à côté des débits devient « 2,79 fois en débit, 3,06 en temps », et les « 3,1 fois » arrondis disent les deux. Aucune décision ne change : l'ordre de la hiérarchie reste le meilleur des six (règle 5), TOML reste gardé (les deux rapports sous 4, règle 2), B12 reste gagné par construction | §3.4, §10, §11, §12 (B12, « Résultats », règle 2), §13 |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | exemples de budget recalculés à 120 (instantané : 0,25 ms ; pas de fond : 0,52 ms à 120 images par seconde) ; B10 joué au pas par défaut et à 120 images par seconde ; les défauts restent des fractions du pas, inchangés | §3.12 (règle 2), §9 (`scene.save.snapshot_budget_fraction`), §12 (B10) |

### Demandes nées de `prep-scene-formats` aux autres designs

| À | Demande | Pourquoi |
|---|---------|----------|
| `commandes.md` §3.4.1, §9.4, §10, §13 | `persist.sync` : défaut **`full`**, origine `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC6, règle 6 : 16 fichiers de 1 Mio en 77,2 ms, EIQ 6,6 ms, p95 82,3 ms, sous 200 ms), plus `to_measure` ; **`rustix` n'entre pas** dans `t3dd_command` (la ligne conditionnelle de son §10 et le dossier DEC-083 qui la justifiait tombent) ; publier le coût de la synchronisation des dossiers : avec `full`, dans le bruit pour 16 et 256 fichiers, +4,9 ms pour un seul fichier de 1 Mio (9,947 contre 5,058 ms) | règle 6, appliquée telle qu'écrite ; le réglage est au mécanisme commun, pas à ce design |
| `reglages.md` §3.11, §10 | `toml_parser`, partagé avec `toml_edit` et épinglé ensemble, prend l'option **`simd`** (règle 7) : par l'unification des options de Cargo, l'analyse des fichiers de réglages passe aussi par la voie vectorisée, et `memchr` 2.8.3 (Unlicense OR MIT, déjà dans `Cargo.lock`) entre dans la chaîne de `t3dd_settings` ; à écrire dans sa table des licences ; rien d'autre ne change pour lui | un seul `toml_parser` dans le moteur (contrat de §3.11) |
| `core.md` (`core-L0b`) | les clés de §14 ci-dessous, désormais fixées | §14 |

### Troisième passe (2026-11-17) : la relecture de conformité de `35b7bf8`

| Écart relevé | Ce qui a changé | Où |
|--------------|-----------------|-----|
| B1 le « document actif » sans commande ; « la commande qui recharge » absente | la notion est **retirée** : sans `document`, le seul document ouvert en édition sur la piste, sinon `scene.document_required` avec la liste ; `scene.reload {document, backup?}` (classe `control`, refusée s'il y a des changements non enregistrés ; historique vidé ; projection mise à jour par différence, au nœud S4) | §3.8, §3.13, §9 |
| M1 le critère de fin sans test | `save_reload_gives_same_world` (lot L7) : empreinte `content` d'`ecs.md`, édition puis rechargement en édition et en jeu, `stable_ids = keep` et `sync = full` fixés par le test | §12, §14 |
| M2 l'enregistrement interrompu | promesses par valeur de `scene.save.sync` et par système (macOS, Linux, Windows, sources citées, Linux et Windows conçus sans être mesurés) ; enregistrement en cinq temps avec **fichier de reprise** : une coupure est détectée et complétée, un mélange est dit et ouvert en lecture seule ; ménage des fichiers temporaires au prochain enregistrement ; quatre tests par injection de faute ; `F_BARRIERFSYNC` pesée et écartée | §3.13, §11, §12 |
| M3 `persist` sans copie ; `save_as` ; contradiction sur `migrate` | **copies de secours** par lien avant tout remplacement (`scene.backup.copies` ≥ 1, `scene.backup.list`, `scene.reload {backup}`), comme `reglages.md` ; `save_as` écrit une copie à identité neuve sans toucher l'original ; déplacer, renommer et supprimer un fichier sont à P4 (la commande de déplacement d'abord écrite ici a été retirée à la seconde lecture de conformité) ; `drop_retired` et `drop_unknown_fields` restent `persist`, récupérables ; plus de « pas annulable » pour `migrate` | §3.5, §3.6, §3.13, §3.14, §9 |
| M4 signalements sans canal | table « Signalements » : chaque code avec son canal (avertissement de la réponse, événement, erreur) ; test `signals_have_a_channel` | §9 |
| M5 du O(n) dans la frontière | éditions longues **découpées** en suites internes sous le budget de la frontière, un seul pas ; taille estimée par le nombre de descendants ; relectures du disque en travail de fond ; **réservation par tranches** au nœud S4 ; B6 jusqu'à 10⁶ objets | §3.11, §3.12, §3.14, §6, §12 |
| M6 la demande du banc préparatoire | la table « question → mesure → règle » de Q-SC1 à Q-SC7 et les sept règles sont dans le design ; la demande complète est `docs/plan/P1-bancs-preparatoires/scene.md` | §12 |
| M7 256 documents | `scene.documents.capacity` (1 024, place réservée, puis doublement) et `scene.documents.limit` (borne de sûreté, erreur nommée) | §3.10, §9 |
| M8 enregistrement et fusion face à Unreal | B11 (enregistrement, `bench/cmp-scene-files`, à garantie égale) ; B12 (fusion, par construction, sur la spec : format binaire par défaut, fichier qui change de chemin au renommage) | §12 |
| M9 T-CPU-2 | option `simd` de `toml_parser` et découpage par `memchr::memmem`, pesés par Q-SC1 et Q-SC2, règle 7 ; écart déclaré | §8, §12, §13 |
| M10 lots non disjoints | lot **L0** squelette (manifeste, `lib.rs`, `state.rs`) ; dossiers transférés à leur lot dès L0 fusionné ; tests par lot ; module `index` dans §3.1 ; manifeste et `main.rs` de l'exemple : deux lignes demandées au lot qui possède l'exemple ; ordre réécrit | §3.1, §14 |
| M11 zéro allocation trop large | promesse restreinte et testée : 0 au repos et pendant un geste (une et deux cibles, paquets dans des tampons recyclés) ; **une** allocation par pas nouveau, la boîte du pas de `commandes.md` | §6, §7, §12 |
| M12 questions de l'étude | `Q-3`, `Q-4`, `Q-10` de `trillion3d-actions-et-mcp.md` | §2 |
| mineurs | identifiants d'exemple tirés (bit de poids fort à 0) ; `plan` en `pub(crate)`, `resolve_ref` et `resolved_form` passent par le monde ; `scene.projection.set` au lieu d'`apply` ; provenances (`max_concurrent` 2 avec sa raison, `max_depth` à mesurer, `gesture_wait_ms` à mesurer, taille de page d'instantané et de bloc d'arène déclarées) ; petite machine (`memory.allowed_bytes`, `memory.pressure`) ; chiffres marqués ; fusion « le plus souvent », marquée ; tests nommés ; chaîne de `rustix` complète, dépendance Apple seule ; suppression et déplacement d'un fichier de scène | §2, §3.4, §3.8, §3.13, §4, §6, §9, §10, §12 |
| alignements | noms d'`ecs.md` `15dd586` (`EntityHandle`, `AttachedTo`, devenu `ParentLink` à la seconde lecture de conformité d'`ecs.md`, `CreationBatch`, `BorrowedValue`) ; `reserve_entities` sur une tranche fournie ; références locales retirées ; en-tête aux commits du jour | partout |

### Seconde passe (2026-11-17) : ce qui a changé, et où

Après le tour d'accord final des sept designs (treize points tranchés par l'agent qui conduit le
chantier), sa relecture de la première passe, puis les réponses des autres designs reçues pendant
la passe, lues sur `develop` : `core.md` `1d68a3f`, `reglages.md` `41e2b07` et `13e9e7f`,
`commandes.md` `391a616`, `frame.md` `104e545`, `ecs.md` `5734fe3`, `ordonnanceur.md` `13a337d`.

| Point | Ce qui a changé | Où |
|-------|-----------------|-----|
| A1 module ; historique au socle ; `undo`, `redo` | module « sous réserve de la réponse » (question 1) ; la pile générique vit dans `t3dd_command` (`commandes.md` §3.8.2), ce design fournit les pas de scène et ne possède plus le domaine `history` ; verbes retenus ; le moyen d'un module présent en développement et absent du jeu livré est celui de `core.md` §3.2 (`only_in = development`) | §3.1, §3.2, §3.14, §4, §9, §14 |
| A2 R1 et lot de service | l'application en volume est le **nœud S4 « projection de scène »** du lot de service de chaque piste (`frame.md` §3.8) : `apply_pending(track, &mut World, budget)`, sous `ecs.apply.batch_budget_fraction` du pas, borné par ce qui reste du lot ; sans session prêtée : tout l'état par piste vit dans le monde ; le nœud 1(e) de la frontière n'est pas employé ; `at_once` n'est permis que pour une piste en pause, et ce qu'il fait aux autres pistes et à l'étage d'images est écrit ; une piste créée pour un document naît en pause au nœud S2, la scène la relance (`scene.load.resume`) | §3.11, §3.12, §3.15, §4, §5, §9 |
| A3 un seul lecteur de valeurs | **`ReflectReader`** de `t3dd_reflect`, lecteur à événements sans `serde` : la couche de syntaxe de la scène lui passe les événements de `toml_parser` ; l'écriture passe par `Reflect::visit` ; `t3dd_scene` ne dépend plus de `serde` ; même analyseur de base que les réglages (`toml_edit` est bâti sur `toml_parser`), versions épinglées ensemble ; deux couches pour la taille des fichiers | §3.1, §3.4, §4, §10, §11 |
| A4 réglages à la forme de `reglages.md` §3.3 | `machine = none` avec sa raison, ou `derived(…)` ; budgets en fraction du pas ; `scene.edit.inline_projection_max_changes` retiré ; **`history.max_bytes` ne dépend pas de la mémoire** (`machine = none`, défaut de `commandes.md`) ; `scene.load.max_concurrent` (d'abord dérivé des unités disponibles ; **sa seule forme depuis, au §9** : `machine = none`, défaut 2, avec sa raison — un chargement occupe déjà tous les workers ; passe de cohérence du 2026-11-19) ; ajoutés : `scene.load.resume`, `scene.projection.outbox_max_bytes` | §9 |
| A5 les cœurs | les travaux de décodage, de résolution et de préparation sont **écrits en pas**, reprenables, sans entrée-sortie, `should_yield()` à chaque objet, sous `task.background_step_budget_fraction` (`ordonnanceur.md` §3.13) : les workers de frame les prennent entre deux exécutions ; gros blocs à la famille de service | §3.12, §5 |
| B1 un document, plusieurs pistes | le document vit dans le **monde de sa piste d'édition** (ressource privée) ; ligne définitive de `commandes.md` §3.15 écrite ; la commande nomme sa piste dans l'enveloppe (piste principale par défaut, `scene.wrong_track` sinon) ; les autres mondes reçoivent des **paquets** comme **suites internes** dans leur file datée, ce qui les inscrit au relevé des appels et les rejoue à leur pas ; accès à la ressource par fermeture (`with_resource_mut`), en trois temps sans allocation | §3.11, §3.15, §4, §5, §9, §11 |
| B2 ajouter un champ | un champ ajouté ou retiré ne demande pas de version : défaut pris à la lecture, signalé, gravé au prochain enregistrement ; seule une conversion que la lecture ne peut pas deviner demande une version et un pas ; gestes comptés ; le contrôle de `ecs.md` est resserré (accepté) | §3.5, §3.7, §1, §11 |
| B3 relire le texte ; ouvrir mieux qu'Unreal | cache local pesé : attendu de P4 (le cook), clé définie ici ; banc annoncé `bench/cmp-scene-files` (B9) : plancher strictement plus rapide qu'Unreal, cible le double | §3.12, §12, §1 |
| B4 durabilité sous macOS | lue dans le source de la bibliothèque standard (1.99.1) : `sync_all` et `sync_data` font `F_FULLFSYNC` ; page `fcntl(2)` : vidange complète du disque et barrière ; trois valeurs de `scene.save.sync`, dont `once` par `rustix` ; la durabilité d'un renommage reste à vérifier dans la documentation d'Apple | §3.13, §10 |
| réservation des handles (`ecs.md` §13) | **réservation d'avance** (`World::reserve_entities` au nœud S4), pas les références locales : le travail réfléchi reste hors de la frame, l'aller et retour n'est qu'un délai, une fois par chargement | §3.11, §3.12, §11 |

### Écarts au brief et aux règles

| Écart | Coût | Raison |
|-------|------|--------|
| `t3dd_scene` n'est pas dans le socle mais un **module** (`scene`), contre la première version de `core.md` §3.2 ; proposé au mainteneur (question 1) et décidé par lui (DEC-108) ; `core.md` et `commandes.md` l'avaient accepté sous cette réserve | un `ObjectRef` en chemin rend `module_absent` dans un projet sans le module | DEC-101 : un projet a monde, boucle et pilotage sans lui ; un jeu livré lira des scènes cuites (§3.2) |
| Un champ ajouté ou retiré ne demande pas de version de type (§3.5) | une fenêtre où un défaut agit encore, dite et fermable par un geste | l'itération rapide de l'auteur d'un jeu (D10), sans retirer les valeurs gravées ; décidé par le mainteneur (question 7, DEC-108) |
| Dépendances directes : `toml_parser` (option `simd`), `toml_writer`, `zmij`, `ryu` (DEC-221) et `memchr`, retenus par les règles 4 et 7 (§12) | aucune crate de plus dans le graphe pour les deux premières (déjà sous `toml_edit`) ; `memchr` est déjà dans `Cargo.lock` ; `ryu`, une petite crate sans dépendance | lecture en flux d'un format standard |

### Risques

- **La vitesse de lecture de `toml_parser`** sur une grosse scène, et le coût de la traduction de
  ses événements en événements de valeur pour `ReflectReader` (un appel indirect par champ,
  `ecs.md` §3.14). **Mesuré avant la porte** (Q-SC1) : 163 Mo/s, 13 Mo/s au-dessus du seuil de la
  règle 1, traduction comprise (4,6 %) ; la marge est faible, et elle tient à l'option `simd` (sans
  elle, 152,9 Mo/s, dans le bruit du seuil). Ce qui reste : le décodage vers les vrais composants
  par la réflexion, que le banc ne fait pas ; `bench/scene-document` B1 le mesurera, et si
  l'ouverture manque ses seuils, le lecteur de la forme canonique écrit chez nous redevient la voie,
  par amendement.
- **Les conflits de fusion réels** : deux auteurs qui changent deux champs voisins du même composant
  ont un conflit textuel (lignes voisines) : **mesuré**, 1 000 essais sur 1 000 (Q-SC5). C'est une
  limite dite (§3.8) ; l'outil de fusion par champ est à P8.
- **Un objet déplacé dans la hiérarchie déplace son bloc** dans le fichier (ordre de la hiérarchie,
  règle 5) : un diff de retrait et d'ajout, et un conflit si un autre auteur a changé ce bloc en
  même temps. Le banc ne l'a pas mesuré (ses auteurs ne déplaçaient pas d'objets).
- **Enregistrer beaucoup de tranches d'un coup** avec `persist.sync = full` : 256 tranches de 1 Mio
  en 1,29 s (Q-SC6), en travail de fond ; changer le nombre de tranches ou migrer toute une grosse
  scène paie ce temps une fois.
- **Une scène d'un seul fichier très gros** (centaines de Mio) : lent à comparer pour git et pour un
  éditeur de texte. Moyen : l'avertissement de `scene.file.shard_warn_bytes` et la commande
  `scene.layout.set`.
- **La mémoire de pointe du chargement en jeu** (deux fois les valeurs). Moyen : B2 la publie ; si
  elle gêne, l'application par archétype au fil de la préparation se conçoit par amendement.
- **Le coût des identités dérivées** pour des instances très nombreuses (une empreinte par objet à
  chaque projection). Moyen : B3 ; si elle pèse, un cache des identités dérivées par instance
  (16 octets par objet dérivé).
- **Un monde cible en retard** (file pleine, piste cible lente) : la piste d'édition garde les
  paquets dans sa boîte sortante ; au-delà de `scene.projection.outbox_max_bytes`, la cible est
  **reprojetée** depuis un instantané, et c'est dit (`scene.projection.list`, `scene.projected`).
- **Le délai de la réservation** (un lot de service de la piste cible entre la première tranche
  décodée et le premier remplissage ; les tranches suivantes se recouvrent) : B2 et B9 le publient.
- **Une coupure pendant un enregistrement** : la fiche de reprise du mécanisme commun la fait
  terminer ou revenir au prochain enregistrement ; l'ouverture lit la version que la reprise
  laissera et le dit (`scene.save_interrupted`) ; seuls un fichier changé entre-temps par un autre
  outil, ou une tranche déjà renommée dont la copie gardée est absente ou abîmée, ouvrent le
  document en lecture seule (`scene.save_torn`, §3.13). Avec `persist.sync = none`,
  la promesse est celle du §3.13 : après un arrêt du processus seul, l'écriture coupée se termine
  ou revient ; après une coupure de courant ou un arrêt du système, rien n'est promis, ni le
  contenu ni la détection. Sous Windows, la durabilité d'un renommage n'est pas
  promise `[à vérifier : documentation de Microsoft]` ; sous macOS, celle d'un renommage après la
  synchronisation du dossier `[à vérifier : documentation d'Apple]`.
- **Une édition longue** occupe la file de son document plusieurs frontières : les autres commandes
  sur ce document attendent (`pending`). B6 publie le nombre de frontières d'une édition de 10⁶
  objets.
- **La fenêtre où un défaut agit encore** sur un champ ajouté (§3.5). Moyen : le signalement à
  chaque ouverture, `scene.migrate {grave_filled}`, et `scene.validate {deny: ["filled"]}` avant une
  livraison.

### Réponses aux attendus des autres designs

**`commandes.md`** (`391a616`)

| Attente | Réponse |
|---------|---------|
| §3.15 : la ligne « document de scène », écrite par `scene.md` | **écrite, définitive** (§3.15) : la frontière de la piste d'édition, ou le nœud S4 du lot de service de cette piste ; jamais la tâche des commandes globales, qui dépose une demande |
| §3.8.2 : `UndoEntry`, `ChangeKey`, `DocumentAccess`, `StepSink`, `NoDocuments` | **pris** (§3.14, §4) ; la scène implémente `DocumentAccess` (révision, `check_expectations`) |
| §3.8.1 : `EditCtx` donne la source d'identifiants, l'état du module (une ressource du monde), le geste ouvert | **pris** (§3.8, §3.15) ; l'état du module s'atteint par fermeture (`with_resource_mut`, `ecs.md` §3.16), en trois temps sans allocation |
| §3.7.1 : la suite interne d'un travail de fond | **prise** pour la fin d'un chargement et, en plus, pour les **paquets de projection** vers une autre piste (§3.15) : ils entrent au relevé des appels et le rejeu les remet à leur pas |
| §3.15 « Nommer sa piste » : `track` dans l'enveloppe | **pris** : c'est le routage de la scène (§3.15) ; le routage automatique demandé à la première passe est **retiré** (§11) |
| §9.4 : `history.max_steps` 1 000, `history.max_bytes` 64 Mio, `machine = none` | **acceptés** ; la proposition dérivée de la mémoire est retirée (§9) |
| §3.8.4 : formes textuelles d'`ObjectRef` | inchangées (§3.8) |

**`reglages.md`** (`41e2b07`, `13e9e7f`, puis `0ccf7b2`)

| Attente | Réponse |
|---------|---------|
| §3.11 : la source « scène » réservée au document racine d'une piste ; une erreur par entrée, avec sa position | **acceptée** (§3.16) |
| §3.11 : la table vaut dès le pas 0 pour un monde qui naît de son document ; sinon à l'étape 1c du premier pas pas encore commencé | **acceptée** (§3.16) |
| §3.11 : `setting.module_absent_kept` pour l'entrée d'un module absent | **pris** (§3.16, §9) |
| §3.11 : même version de TOML, mêmes versions de `toml_parser`, `toml_writer`, `winnow` (les deux premières épinglées, `winnow` tenue par `Cargo.lock`, amendement 1) ; `ReflectReader` commun | **accepté** (§3.4, §10) |
| §3.11 : `scene.*` déclarés par la macro, `history.*` dans `t3dd_command` | **accepté** (§9) |

**`frame.md`** (`104e545`, puis `425f3ad`, qui a pris ces réponses)

| Attente | Réponse |
|---------|---------|
| §3.8 : nœud S4 `apply_pending(track, &mut World, budget)`, après les modules, avant le vidage des caches ; budget `ecs.apply.batch_budget_fraction`, borné par le lot | **accepté** (§3.11, §4, §5) ; **sans session prêtée** : `frame.md` écrivait « la session de scène prêtée par la façade » ; deux lots de service de deux pistes la voudraient en même temps, donc tout l'état par piste vit dans le monde, et S4 ne reçoit que le monde. À relire par la conformité, comme `frame.md` §3.8 l'annonce |
| §3.8 : piste créée en pause au nœud S2 ; c'est la scène qui la relance | **pris** : `scene.load.resume` (`at_end` par défaut, ou `never`) ; une piste d'édition n'est jamais relancée (§3.12) |
| §3.8 : `at_once` seulement pour une piste en pause | **pris** : demandé pour une piste qui joue, le chargement passe en `progressive`, avertissement `scene.reveal_downgraded` (§3.12, §9) |
| §3.8 : retrait d'une piste à la fermeture, par S2, au retour de son monde | **pris** (§3.15) |
| §3.8 : « qui tient le document entre les lots de ces pistes est à `scene.md` » | **répondu** (§3.15) : le monde de la piste d'édition |
| `425f3ad` §13 : le lot de création reste offert par `ecs.md`, mais la scène ne l'emploierait pas | **corrigé** : la scène l'emploie. Le nœud S4 applique les lots de création (`CreationBatch`, `World::apply_creation_batch`) que les travaux de fond ont remplis ; seule la petite projection d'une édition, dans la frontière, passe par `insert_reflected` et la création directe (§3.11) |

**`ecs.md`** (`5734fe3`, puis `15dd586`)

| Attente | Réponse |
|---------|---------|
| §13 : réserver les handles, deux formes au choix | **réservation d'avance** (`reserve_entities` au nœud S4), raisons et coûts en §3.11 ; les références locales sont écartées (§11) |
| §3.14 : `ReflectReader`, événements de `toml_parser`, sans `serde` ; champs inconnus rendus avec l'empan de toute la valeur | **pris** (§3.4, §4) |
| §3.16 : accès à une ressource par fermeture | **pris** (§3.15, §4) |
| §3.15 : `DetachedColumn`, `CreationBatch` à sections et groupes, `EntityHandle::DANGLING`, `ObjectLink` (module `identity`), index qui refuse (`IdentityTaken`), `Clone` des composants `authored`, `type_by_name`, `read_reflected` par emprunt | **pris** (§3.6, §3.8, §3.10, §6) |
| §3.14 : contrôle de version resserré sur le genre d'un champ existant | **pris** (§3.5) |
| `ecs.apply.batch_budget_fraction` au lieu d'une durée | **pris** (§3.11, §9, §12) |
| `15dd586` : noms (`EntityHandle`, `AttachedTo`, devenu `ParentLink` à la seconde lecture de conformité d'`ecs.md`, `CreationBatch`, `apply_creation_batch`, `BorrowedValue`) ; `reserve_entities` remplit une tranche fournie par l'appelant ; références locales retirées ; journal de structure jamais coupé dans un pas | **pris** partout ; la réservation se fait par tranches dans un tampon que le chargement possède (§3.11) ; la scène ne lit pas le journal de structure |

**`core.md`** (`1d68a3f`) : `only_in = development` (§3.2 de `core.md`), `scan_types` lié par
`t3dd_project` (son §3.10), `ContentHasher` par morceaux (son §3.4) — **pris** (§3.2, §3.8, §4).
Une précision : `scan_types` prend les **octets** d'un fichier, pas son chemin ; `t3dd_project` lit
le fichier (une entrée-sortie reste chez celui qui l'ordonne), la scène ne lit que des en-têtes.
La demande d'une table d'emplacements publiée est **retirée** : le routage automatique qui
l'employait est écarté (§11).

**`ordonnanceur.md`** (`13a337d`) : travaux en pas reprenables, `should_yield()` à chaque objet,
`task.background_step_budget_fraction`, `is_cancelled()` entre deux pas, tâches bloquantes à la
famille de service, `worker_counts()` (que `scene.load.max_concurrent` ne lit plus : `machine = none`, défaut 2, §9), rangement à la famille de
service après trois dépassements — **pris** (§3.12, §9, §12).

### Tour de clôture (2026-11-17) : réponses reçues

**Les trois demandes à `commandes.md` sont acceptées** (`b561a7d`) ; ce design écrit la forme
acceptée :

| Demande | Réponse, et où elle est prise ici |
|---------|-----------------------------------|
| un pas d'annulation qui continue à la frontière suivante | `UndoProgress { Done, Continue }`, rendu par `revert` et `reapply` ; le même pas continue comme suite interne, et les commandes qui nomment le document attendent dans la file (`commandes.md` §3.8.2) ; pris en §3.14 et §4 |
| une borne totale de l'historique | `history.max_total_bytes`, dérivée de `memory.allowed_bytes` (un huitième), tenue par le nœud S5 de chaque piste (`commandes.md` §3.8.2, §9.4) ; prise en §6 |
| une suite interne qui porte un tampon par déplacement | une valeur possédée de taille fixe, déplacée dans l'entrée de la file, sans copie ni allocation (`commandes.md` §3.7.1) ; prise en §3.15 et §6 |

**La copie de secours est le mécanisme commun** (tour de clôture, point B ; `commandes.md` §3.4.1) :
`scene.backup.copies`, `scene.backup.dir` et `scene.backup.list` sont retirés ; le lien dur de ce
design y est repris ; la scène garde `scene.reload {backup: n}` (§3.13, §9). Noms de `core.md` :
`PresentModule`, `id.session_seed`.

**L'enregistrement en lot, traité dans le même tour** (`commandes.md` §3.4.1, `1b13345`) : le
point ouvert que ce design avait écrit est repris par le mécanisme commun
(`PersistCtx::replace_files`, `persist.sync`, fiche de reprise, reprise qui termine ou revient,
`persist::pending_write`). Un enregistrement écrit toutes ses tranches par un seul lot ; la fiche
propre à la scène et `scene.save.sync` sont retirés ; la scène garde ce qu'elle voit à l'ouverture
(`scene.save_interrupted`, `scene.save_torn`, §3.13). Aucun point ouvert ne reste.

**Seconde lecture de conformité (`cc0070f`).** `history.clear` suit `commandes.md` §3.8.2
(`control`, réserve, `history.restore`) ; `scene.changes.clear` reste `destroy`, la seule de ce
design (`commandes.md` dira qu'elle existe ; elle s'annule depuis l'amendement 20, qui a retiré la
raison écrite alors au §3.14) ; la commande qui
déplaçait les fichiers d'un document est retirée, déplacer, renommer et supprimer allant ensemble à
P4, et un fichier déplacé hors du moteur est retrouvé par son identité (§3.13) ; la promesse de
`persist.sync = none` et la synchronisation des dossiers (`full` et `once`, macOS et Linux) disent
la même chose que `commandes.md` §3.4.1 (§3.13, règle 6) ; les deux lignes de l'exemple sont une
demande au lot qui le possède (§14).

### `[à accorder]` qui restent : aucun

Il ne reste aucun point à accorder avec un autre design de P1. Ce qui attend encore attend une
**mesure** ou une **documentation** ; ce qui attendait le **mainteneur** est tranché depuis le
2026-11-17 :

| Point | Ce qu'il attend |
|-------|-----------------|
| le format de lecture (TOML ou JSON Lines), le lecteur (`toml_parser` ou le nôtre), le formateur des flottants, le grain des tranches, la fusion, la taille des tranches, la synchronisation (`full` ou `once`) | **tranchés par la mesure** du banc préparatoire `prep-scene-formats` (§12, « Résultats ») : TOML, `toml_parser` avec `simd`, `ryu` pour les `f32` et `zmij` ailleurs (DEC-221), 1 Mio, ordre de la hiérarchie, 256 tranches, `full` ; les quatre lectures de règle sont tranchées par le mainteneur (questions 8 à 11, DEC-125, DEC-221) |
| les vitesses (ouverture, édition, enregistrement, mémoire par objet, compositions, travail en pas) et le délai de la réservation | une **mesure** : `bench/scene-document`, B1 à B8 et B10 ; à trancher par la mesure, avec leur défaut (§13, TM-S12 et TM-S14) |
| ouvrir plus vite qu'Unreal | une **mesure** : `bench/cmp-scene-files`, B9, sur les scènes de comparaison de P3 (§13, TM-S13) |
| le module au choix plutôt qu'au socle | **tranché** par le mainteneur (question 1, DEC-108) |
| les autres choix par défaut (valeurs gravées, apparition progressive, annulation d'un pas précis, dernière écriture qui gagne, une seule tranche par défaut, champ ajouté sans version) | **tranchés** par le mainteneur (questions 2 à 7, DEC-108) |
| la durabilité d'un renommage sur APFS après synchronisation du dossier | la **documentation d'Apple** (aucun banc ne la prouve) |

### Attendu des designs à venir

- `assets.md` (P4) : consommer la forme résolue (§3.17) ; remplacer l'index des documents par le
  registre d'assets derrière `DocumentResolver` ; fournir le **cache local de la forme décodée** par
  le cache de son cook, sous la clé de §3.12 ; le chargeur cuit ne dépend que du monde.
- `io-et-streaming.md` (P4) : lectures asynchrones derrière la même interface de lecture.
- `monde.md` (P6) : lecture sélective, tranches, document partiel (§3.10).
- `editeur.md` (P3b) : panneaux sur les commandes de §9.
- `application-native.md` (P7) : un jeu livré sans le module `scene` (`only_in = development`).
- `assets.md` (P4), **seconde passe** : arrêter avec ce design, avant tout lot de code, la forme du
  fichier d'accompagnement qui porte l'`AssetId` d'un asset (128 bits aléatoires, forme textuelle
  de 32 chiffres hexadécimaux minuscules, `core.md` §3.3, collision testée à la création et par la CI, index reconstruit, DEC-145,
  T-IO-3) ; une scène n'écrit que cette identité (§3.10), jamais un chemin.
- `editeur-complet.md` (P8) : l'écran des conflits de fusion, sur `scene.conflict.list` et
  `scene.conflict.set` ; la fusion et le pilote de git sont en P1 depuis DEC-143 (§3.19).
- `frame.md` (P1, l'autre architecte) : la seconde passe ne lui demande rien pour la remarque R-a ;
  elle lit `TrackRole` et `TrackGroup` (`frame-L1`) au nœud 1 d'une piste cible, comme pour
  `scene.open`.
- `export-web.md` (P8b) : conversion depuis la forme résolue.
- Les scènes de comparaison de P3 (DEC-050) : une scène de comparaison sert aussi
  `bench/cmp-scene-files`.

### Questions pour le mainteneur

Recommandation en premier ; pour chacune, ce que le choix change pour l'auteur d'un jeu.

**Ce qui reste au mainteneur, depuis DEC-224** : rien. La question B, la seule qui restait depuis
DEC-223, est **tranchée le 2026-11-19 par DEC-224, option (a)** (recommandation suivie) ; son texte
reste ci-dessous pour mémoire. Les questions 1 à 11 sont **tranchées** (DEC-108, DEC-125, DEC-221) : leur réponse est écrite sous chacune, pour
mémoire. La question 12 est **devenue un point à trancher par la mesure** (TM-S15 ci-dessus), avec son
défaut : pas de lecteur à nous en P1.

B. **Autoriser trois téléchargements pour des bancs de mesure** : Mergiraf 0.20.0 (un programme de
   fusion sous GPL-3.0, l'étalon extérieur de `prep-scene-fusion`, jamais une dépendance ni une ligne
   du dépôt, DEC-061), la cible `wasm32-wasip1` du compilateur et le lanceur `wasmtime` (la partie
   WebAssembly de `prep-pistes`). Aucun ne retient un lot ; les bancs disent aujourd'hui « bloqué »
   faute d'eux. **Tranchée : (a), DEC-224** — aucun téléchargement maintenant ; Mergiraf au
   lancement de `prep-scene-fusion`, dans un dossier temporaire effacé après ; la cible
   `wasm32-wasip1` et `wasmtime` à l'ouverture de P8b.
   (a) **recommandé** — Mergiraf au lancement de `prep-scene-fusion`, après la validation, installé
   dans un dossier temporaire et effacé à la fin (DEC-131) ; la cible WebAssembly et `wasmtime` à
   l'ouverture de P8b, où l'export web se mesure ;
   (b) les trois dès maintenant ;
   (c) aucun : Mergiraf n'est pas publié (notre pilote n'est jugé que sur ses seuils absolus), et le
   web reste conçu sans être mesuré jusqu'à P8b.
   *Pour l'auteur d'un jeu :* avec (a), il saura, chiffres à l'appui, que la fusion de ses scènes
   fait au moins aussi bien que le meilleur outil existant, et le coût de ses pistes sur le web sera
   mesuré quand l'export web arrive ; avec (c), la fusion reste prouvée par nos tests seuls.

Les questions déjà tranchées, avec leur réponse :

1. **Le document de scène : une partie du moteur que chaque projet choisit, ou une partie toujours
   présente ?**
   (a) **recommandé** — une partie au choix, prise par défaut dans chaque nouveau projet : l'éditeur
   et le jeu en développement l'ont ; un jeu livré, qui lira ses scènes déjà préparées, peut s'en
   passer ; (b) toujours présente.
   *Pour l'auteur d'un jeu :* avec (a), rien ne change pendant qu'il développe, et son jeu livré est
   plus léger ; avec (b), le jeu livré emporte de quoi éditer des scènes sans jamais s'en servir.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le document de scène est un
   module au choix, pris par défaut dans chaque nouveau projet ; un jeu livré peut s'en passer.
2. **Une valeur égale à la valeur par défaut : l'écrire dans le fichier, ou la laisser suivre le
   code ?**
   (a) **recommandé** — l'écrire : le fichier dit exactement ce qu'il y a ; si le moteur change un
   défaut, ses scènes ne bougent pas ; ce qui doit être partagé passe par une scène réutilisée ;
   (b) ne pas l'écrire : fichiers plus courts, mais un changement de défaut change toutes ses scènes
   sans qu'il le voie.
   *Pour l'auteur d'un jeu :* avec (a), une scène ouverte dans un an est celle qu'il a laissée.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Une valeur égale au défaut
   est écrite dans le fichier.
3. **Quand le jeu charge une grande scène, par défaut :**
   (a) **recommandé** — les objets apparaissent petit à petit, sans à-coup ; (b) tout d'un coup : la
   partie du jeu qui charge attend le temps de l'installer, le reste continue (adapté à un écran de
   chargement, qui doit alors vivre à part pour rester animé ; possible seulement quand cette
   partie du jeu est en pause, sinon le moteur charge petit à petit et le dit).
   *Pour l'auteur d'un jeu :* il peut choisir l'autre par un réglage ; la question porte sur le
   défaut d'un nouveau projet.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Par défaut, une grande scène
   se charge petit à petit ; le chargement d'un coup reste un réglage.
4. **Annuler quand une personne et une IA travaillent sur la même scène :**
   (a) **recommandé** — chacun peut annuler une action précise ; si quelqu'un a modifié les mêmes
   choses depuis, l'annulation est refusée avec la liste de ce qui gêne ; (b) une seule pile : le
   dernier changement, quel qu'en soit l'auteur.
   *Pour l'auteur d'un jeu :* avec (a), son assistant IA ne peut pas défaire son travail en défaisant
   le sien.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Chacun annule le sien ; une
   annulation gênée par un changement plus récent est refusée avec la liste de ce qui gêne.
5. **Deux personnes ou agents qui modifient en même temps :**
   (a) **recommandé** — la dernière modification d'un même réglage d'un même objet l'emporte, et
   celui qui veut être sûr de partir du bon état le demande (la commande est alors refusée si la
   scène a changé entre-temps) ; (b) exiger ce contrôle de toute IA.
   *Pour l'auteur d'un jeu :* avec (a), les outils restent simples ; (b) protège plus mais oblige
   chaque IA à relire avant chaque modification.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). La dernière modification
   l'emporte ; le contrôle de l'état de départ se fait à la demande.
6. **Les très grandes scènes :**
   (a) **recommandé** — un seul fichier tant que l'auteur ne demande pas de les répartir en plusieurs
   fichiers ; le moteur le lui propose au-delà d'une taille ; (b) répartir automatiquement au-delà
   d'une taille.
   *Pour l'auteur d'un jeu :* avec (a), rien ne bouge dans son dépôt sans qu'il l'ait demandé ; avec
   (b), il n'a rien à faire, mais un enregistrement peut un jour réécrire toute la scène en
   centaines de fichiers.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Un seul fichier tant que
   l'auteur ne demande pas de répartir ; le moteur le lui propose au-delà d'une taille.
7. **Quand l'auteur ajoute une propriété à un de ses objets de jeu** (un nouveau champ à un
   composant), que deviennent ses scènes déjà écrites ?
   (a) **recommandé** — elles prennent la valeur par défaut de la nouvelle propriété, le moteur le dit
   à chaque ouverture, et la valeur est écrite dans la scène au prochain enregistrement ; il n'a rien
   d'autre à faire ; seul un changement que le moteur ne peut pas deviner (une propriété qui change de
   nature ou de sens) lui demande d'écrire une conversion ;
   (b) chaque ajout lui demande de déclarer une nouvelle version et d'écrire la conversion, même
   quand c'est « prendre le défaut ».
   *Pour l'auteur d'un jeu :* avec (a), ajouter une propriété est un seul geste, et ses scènes restent
   exactes ; avec (b), quatre gestes à chaque fois, pour une garantie à peine plus forte (si l'on
   change le défaut d'une propriété qu'on vient d'ajouter avant d'avoir réenregistré ses scènes,
   celles-ci prennent le nouveau défaut, en le disant).

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Les scènes déjà écrites
   prennent le défaut de la nouvelle propriété, le moteur le dit à chaque ouverture, et la valeur
   est écrite au prochain enregistrement.

**Après la mesure de `prep-scene-formats`** (§12, « Résultats »). Quatre lectures de règle, que ce
design applique en attendant ; aucune ne change un chiffre, chacune dit sur quoi une règle se lit.

8. **L'ordre des enfants d'un même parent, dans le fichier** (règle 5). Mesuré : une clé d'ordre
   par enfant et une liste des enfants dans le parent font presque aussi bien (50 et 51 fusions en
   conflit sur 1 000) ; la règle prévoyait, à égalité, le tri par identifiant, qui n'est pas parmi
   les ex æquo et fait bien pire (194).
   (a) **recommandé** — garder la clé par enfant, déjà écrite, qui donne aussi moins de blocs en
   conflit (51 contre 73) ; (b) la liste des enfants dans le parent.
   *Pour l'auteur d'un jeu :* avec (a), deux personnes qui ajoutent un enfant au même objet touchent
   deux lignes différentes.

   **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). Une clé d'ordre par enfant.
9. **L'accélération du texte par le processeur** (option `simd`, règle 7). Une seule des quatre
   lectures mesurées est plus rapide au-delà du bruit, celle que le moteur utilise (7 % de mieux : 6,7 %).
   (a) **recommandé** — la retenir, en lisant la règle sur la lecture du moteur ; (b) ne pas la
   retenir : la lecture tomberait juste au seuil de vitesse de la règle 1 (152,9 Mo/s pour 150), dans
   le bruit, et la règle 1 ne dit pas quoi faire dans ce cas.
   *Pour l'auteur d'un jeu :* avec (a), une grosse scène s'ouvre un peu plus vite, sans rien à faire.

   **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). `simd` pris.
10. **Le découpage du fichier en blocs** (règle 7). La règle dit « si le découpage pèse plus de 5 % »
    : la façon simple pèse 29 % de la lecture, la façon rapide 4,7 %.
    (a) **recommandé** — lire la règle sur la façon simple, celle qu'on remplacerait : la façon
    rapide est retenue (8 fois plus rapide) ; (b) la lire sur la façon rapide : elle ne serait pas
    retenue, et le découpage reprendrait 29 % de la lecture.
    *Pour l'auteur d'un jeu :* avec (a), une scène d'un million d'objets se lit en 0,73 s (réglage par défaut,
    tranches de 1 Mio) au lieu de 0,98 s, calculé (lecture 693,8 ms plus découpage simple 283,2 ms),
    pour cette étape.

    **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). Découpage par `memmem` pris.
11. **Le formateur des nombres à virgule** (règle 4). La règle ne prend `ryu` que s'il bat les deux
    autres ; il les bat sur un seul des quatre jeux (les nombres de rotation et d'échelle : 25,3
    contre 27,6 milliardièmes de seconde par nombre), perd sur les trois autres, et sur le fichier
    entier l'écart est dans le bruit.
    (a) **recommandé** — garder `zmij` : sur le seul critère d'ensemble, le fichier entier, rien ne
    les distingue ; (b) prendre `ryu`.
    *Pour l'auteur d'un jeu :* aucune différence visible ; les deux écrivent les mêmes nombres, exacts.

    **Réponse du mainteneur (2026-11-17, DEC-125)** : (a). `zmij` gardé.

    **Décision du mainteneur du 2026-11-19 (DEC-221), qui remplace cette réponse** : on combine,
    `ryu` pour les `f32` de scène (25,27 contre 27,58 ns, au-delà du bruit), `zmij` ailleurs
    (il gagne sur les trois autres jeux) ; §3.4, §10, §12, §14 (L1).

12. **Écrire quand même un lecteur à nous de la forme canonique ?** (passe de cohérence, DEC-130).
    **Devenue un point à trancher par la mesure** (DEC-223, TM-S15 ci-dessus) : la recommandation
    d'alors est le défaut — pas en P1, le chemin rapide d'un jeu est le format cuit (P4) ; le
    lecteur s'écrit si `bench/scene-document` ou l'éditeur (P8) montrent que l'ouverture d'une
    grande scène source compte, et il est gardé dès qu'il gagne au-delà du bruit.

### Ce qui n'a pas pu être vérifié

- **Les vitesses dans le moteur** : la lecture et l'écriture du format sont mesurées, mais hors du
  moteur (banc préparatoire, §12) ; la projection, l'ouverture face à Unreal et le décodage par la
  réflexion ne le sont pas : leurs chiffres sont des propositions ou des seuils, en attente des
  bancs annoncés (`bench/scene-document`, `bench/cmp-scene-files`).
- **La fusion par git** de la forme canonique est mesurée (Q-SC5, `git` 2.54.0) sur des ajouts et
  des changements de champ ; pas sur des déplacements dans la hiérarchie, des suppressions, ni des
  scènes en tranches.
- **Le décodage vers les vrais composants** : le banc préparatoire ne fait qu'une somme de
  contrôle ; la réflexion, la projection et la mémoire du document attendent `bench/scene-document`.
- **Linux et Windows** : aucune mesure de Q-SC6 hors d'APFS.
- **La durabilité d'un renommage** sur APFS après la synchronisation du dossier : la page de manuel
  `fcntl(2)` parle des données d'un fichier ; la documentation d'Apple n'a pas été trouvée sur ce
  point `[à vérifier : documentation d'Apple]`. Ce que font `sync_all` et `sync_data` sous macOS, lui,
  est lu dans le source (§3.13).
- **Windows** : le remplacement atomique d'un fichier par `MoveFileExW` avec
  `MOVEFILE_REPLACE_EXISTING`, et la durabilité d'un renommage sans `MOVEFILE_WRITE_THROUGH` ni
  synchronisation du dossier `[à vérifier : documentation de Microsoft]` ; ce que fait la
  bibliothèque standard est lu dans son source. Linux et Windows sont conçus sans être mesurés.
- **Le lien d'une copie de secours** (`std::fs::hard_link`) sur un volume qui ne le permet pas
  (certains volumes réseau, FAT) : le repli est une copie ; non essayé.
- **Le décodage des valeurs scalaires** par `toml_parser` et la traduction en flux de ses événements
  en événements de valeur sont désormais essayés par le banc préparatoire (Q-SC1 : chaque lecture
  redonne la somme de contrôle attendue ; la traduction coûte 4,6 %), sur une copie de la forme, pas
  sur le code du moteur.
- **La forme finale de `ReflectReader`** et de son réceptacle : lue dans `ecs.md` §3.14,
  pas essayée par ce design.
- **Unity** : la perte de surcharges quand la cible est renommée ou déplacée dans la source n'est
  rapportée que par une source tierce ; le design n'en dépend pas.
- **Les tailles d'un objet de jeu dans un jeu Unreal cuit** (spec, `[à vérifier]`) : la comparaison de
  B4 porte sur l'éditeur, comme le relevé de la spec ; B9 mesurera l'ouverture en jeu des deux côtés.

## 14. Découpage en lots

Les noms de lots des autres designs sont ceux de `docs/plan/P1-lots.md` §1. **Aucun lot de ce
design n'écrit `[workspace.dependencies]`, et l'agent qui conduit non plus** : les clés de ce
design sont écrites une seule fois par la passe `core-L0b` de `core.md`, après les sept
validations, qui recopie le §10, fixé par la mesure de `prep-scene-formats` (§12) :

| Clé | Version | Options | Règle qui la fixe |
|-----|---------|---------|-------------------|
| `toml_parser` | `=1.1.5` (épinglée avec celle que `t3dd_settings` tire par `toml_edit`, contrat de `reglages.md` §3.11) | `default-features = false`, `std`, **`simd`** ; jamais `unsafe` | règles 1 et 7 |
| `toml_writer` | `=1.2.0` (épinglée de même) | défaut | — |
| `zmij` | 1.0.23 | défaut | règle 4 ; DEC-221 (les `f64`) |
| `ryu` | 1.0.23 | sans option | DEC-221 (les `f32` de scène) |
| `memchr` | 2.8.3 | défaut | règle 7 (`memmem`) |

`rustix` n'est pas une clé de ce design (règle 6 : `persist.sync` reste `full`). L0, qui déclare le manifeste, attend
donc `core-L0b`. `Cargo.lock` se raccorde à la fusion (DEC-082).

**Lot L0, le squelette** (comme `frame.md` §14 ; amendements 3 et 4, DEC-234, l'emportent sur ce paragraphe et le suivant : `state.rs` et le manifeste grandissent avec le code, les `mod.rs` sont vides, et deux lignes d'export de `lib.rs` reviennent à L1 et L7). Il possède le manifeste, `lib.rs` (qui déclare
tous les modules de §3.1) et `src/state.rs` (`EditedDocuments`, `SceneCatalog`, avec tous leurs
champs) ; il crée, **vides**, les `mod.rs` de chaque dossier et `src/module.rs`, avec, dans chacun,
la déclaration vide des types de champ que `state.rs` nomme (`DocumentSet` dans `document`,
`ProjectionMaps`, `TrackInbox` et `Outboxes` dans `project`, `SaveState` dans `save`, `DocumentIndex`
dans `index`…). **Dès L0 fusionné, chaque dossier, `mod.rs` compris, et `module.rs`
appartiennent au seul lot que la table nomme** ; L0 ne les touche plus, et aucun autre lot ne
touche `lib.rs` ni `state.rs`. Les tests d'intégration sont un fichier par lot sous
`crates/t3dd_scene/tests/`.

**Le manifeste, et sa seule exception.** L0 y déclare d'emblée toutes les dépendances du §10,
**sauf `t3dd_module`** : cette crate neuve de P1 n'existe qu'après `core-L6`, que L0 n'attend
pas. L7, qui dépend déjà de `core-L6` et seul emploie `t3dd_module` (le descripteur de module,
`src/module.rs`), **ajoute cette seule ligne** au manifeste de `t3dd_scene` : exception écrite à
« L0 seul propriétaire du manifeste » (même design, lots successifs, jamais en même temps).
Les deux autres crates neuves que le manifeste nomme, `t3dd_collections` et `t3dd_journal`, sont
attendues par L0 (`core-L4`, `core-L5`) ; il n'en nomme aucune autre (ni `t3dd_project`, ni
`t3dd_link`, ni `t3dd_settings_macros`, que `t3dd_settings` réexporte).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L0 squelette | manifeste (dont les hôtes du module, `server` compris, DEC-136), modules déclarés, états du module et types de champ vides | `crates/t3dd_scene/Cargo.toml`, `crates/t3dd_scene/src/lib.rs`, `crates/t3dd_scene/src/state.rs` | design validé ; `core-L1`, `core-L4`, `core-L5` (`t3dd_journal`), `ecs-L1`, `ecs-L3` ; `core-L0b` (clés `toml_parser`, `toml_writer`…) | `tools/check.sh` passe |
| L1 format et migration | lecteur (événements, traduction en événements de valeur, découpage en blocs par `memchr::memmem`, lecture bloc par bloc et jamais du document entier, commentaires, erreurs situées), écrivain canonique (objets dans l'ordre de la hiérarchie), nombres par `ryu` pour les `f32` et `zmij` pour les `f64` (DEC-221 ; forme du texte fixée par l'écrivain, test `float_text_shape_same_for_both_formatters` ; `nan` écrit par l'écrivain), `RecordSink`, `BlockValue`, pas de migration et leur registre, exemples, `scan_types` | `src/format/**`, `src/migrate/**`, `tests/format.rs`, `tests/migrate.rs` | L0 ; `ecs-L1`, `ecs-L2` (réflexion, `ReflectReader`) ; banc préparatoire `prep-scene-formats` mesuré ; **plus `prep-pistes`** (DEC-223 : le format des pistes est écrit au §3.20, L1 le code ; un défaut d'aller-retour que le banc trouverait se corrige ensuite, TM-S3 du §13) | tests « format » et « migration » de §12 |
| L2 document, identités, index | `ObjectRecord` (nombre de descendants compris), colonnes typées, blocs gardés, commentaires, révisions ; identités tirées et dérivées, `ObjectRef`, noms et chemins, clés d'ordre ; index des documents | `src/document/**`, `src/identity/**`, `src/index/**`, `tests/identity.rs` | L1 ; `ecs-L3` (colonnes détachées, `insert_reflected`) | tests « identités », « inconnues », `unknown_field_round_trips`, `returning_module_reads_kept_blocks`, `far_position_round_trips` |
| L3 compositions | instances, surcharges, variantes, inclusions, cycles, résolution, forme résolue, croissance du catalogue | `src/compose/**`, `tests/compose.rs` | L2 | tests « compositions », `catalog_grows_past_capacity` |
| L4 projection et chargement | cibles, cartes, projection initiale et incrémentale, réservation par tranches, groupes, travaux de fond en pas, nœud S4 (`apply_pending`), paquets vers les autres pistes par suite interne et leurs tampons recyclés, catalogue, création et relance d'une piste, annulation d'un chargement, mode jeu, retrait, estimation de la pointe ; DEC-136 : le nœud S4 applique ses lots avec l'origine `BatchOrigin::Service { owner: "scene" }` (`ecs.md` §3.8 : un retour en arrière ne revient jamais avant un chargement) ; chargement selon l'hôte (blocs d'un module de la liste `ModulesNotHosted` comptés, sans avertissement ; la liste reçue à la création du service, remplie par L7 : L4 ne dépend pas de `t3dd_module`) | `src/project/**`, `src/load/**`, `tests/project.rs` | L2 (L3 pour les instances) ; `ecs-L5` (`CreationBatch` ; `reserve_entities` est à `ecs-L3`, fusionné avant) ; `ordonnanceur-L4` (travaux de fond) ; `frame-L3` (lot de service, nœud S4) ; `commandes-L1` (suites internes) | tests « projection », `replay_two_tracks_same_documents_and_worlds`, `reserve_in_slices_under_budget`, `same_identities_any_composition`, `server_skips_client_only_modules_silently` ; C-2 au repos |
| L5 éditions et pas d'annulation | `Edit`, `plan`, `ChangeSet`, inverses, `UndoEntry` de scène, `DocumentAccess` de scène, révisions et attentes, gestes, annulation précise d'un pas de scène, éditions longues découpées, arène des pas ; la pile générique est livrée par `commandes.md` (point 10), pas par ce lot | `src/edit/**`, `tests/edit.rs` | L2, L4 (projection) ; `commandes-L1` (historique générique : `UndoEntry`, `StepSink`, `HistoryStore`) | tests « annulation et clients », `long_edit_is_sliced`, `gesture_edit_allocates_nothing`, `field_edit_allocates_one_step_box`, test de propriété |
| L6 enregistrement | instantanés par page, sérialisation en tâches, écriture des tranches par un seul `replace_files` (`commandes.md` §3.4.1), lecture de `persist::pending_write` à l'ouverture, tranches, `save_as`, relecture (`reload`, `changes.clear`), fichier changé sur le disque | `src/save/**`, `tests/save.rs` | L1, L2, L4 (remplacement au nœud S4) ; `commandes-L1` (`replace_files`, `pending_write`, point d'échec de test) | B7 ; tests d'aller-retour ; les quatre tests `scene_*` de §3.13 ; `reload_refuses_unsaved_and_clears_history`, `save_as_leaves_original_untouched` |
| L7 commandes, réglages, module, exemple | commandes de §9 (dont `scene.get_fingerprint`, DEC-136, et son test `document_fingerprint_is_stable`), sujets, signalements et leurs canaux, réglages déclarés, descripteur de module (dont, DEC-136, la liste `ModulesNotHosted` tirée de l'annuaire), condition de disponibilité de `scene.open` et des éditions sur une paire en marche (`scene.pair_running`, DEC-136), scène de l'exemple et son script, test de fin | `src/commands/**`, `src/settings/**`, `src/module.rs`, `tests/end_to_end.rs`, `docs/manual/scene-format.md` (référence du format, en anglais) ; la seule ligne `t3dd_module` du manifeste `crates/t3dd_scene/Cargo.toml` (exception écrite ci-dessus) ; dans l'exemple, seulement `examples/p1-simulation/src/scene_demo/**` et `examples/p1-simulation/scenes/**`, dont `core-L7`, propriétaire de l'exemple, crée les coquilles (`src/scene_demo/mod.rs` vide, avec sa fonction d'entrée, et `scenes/.gitkeep`) ; le manifeste et le `main.rs` de l'exemple sont à `core-L7`, qui y déclare d'emblée la dépendance à `t3dd_scene` et l'appel de `scene_demo` : L7 n'y touche pas | L3, L4, L5, L6 ; `reglages-L4`, `commandes-L2` ; `core-L6` (descripteur de module) ; `core-L7` (l'exemple et ses coquilles) ; `scene-L10` (seconde passe : l'ensemble de commandes de la fusion) | parité (C-8), couverture (C-9), `signals_have_a_channel`, `document_required_when_ambiguous`, `pair_load_refused_while_running`, `pair_edit_refused_while_running` (DEC-136), **`save_reload_gives_same_world`** (critère de fin de P1, §12) |
| L8 comparaison | `scene.diff`, `scene.projection.diff`, `scene.validate` | `src/diff/**`, `tests/diff.rs` | L2, L3 | tests de diff |
| L9 bancs annoncés | `bench/scene-document` (fiche, commande, résultats), par un agent de mesures ; `bench/cmp-scene-files` dès que les scènes de comparaison de P3 existent (sinon au chantier P3, et le rapport de P1 le dit) | `bench/scene-document/**`, `bench/cmp-scene-files/**` | L7 | B1 à B8 et B10 publiés ; B9 et B11 publiés ou reportés, dit |

| **L10 fusion** (seconde passe, DEC-143 : le lot de plus que la décision annonce) | `merge3` sur l'arbre de source, conflits rangés dans le document, repli sur la fusion de texte de git (par le programme `git` du système), commande `scene.merge` et ses deux commandes `scene.conflict.*` dans un ensemble de commandes à lui (`merge::commands::SET`), que le descripteur du module (L7) inscrit ; la fonction que le pilote de l'outil `t3dd` appelle | `src/merge/**`, `tests/merge.rs` | L1 (`format::syntax`), L2, L8 (`diff::tree`) ; L5 (pour `scene.conflict.set`, un pas d'édition) ; `commandes-L1` (déclarations, registre, enveloppe et codes, verbe `merge`) et `commandes-L2` (les macros `#[command_set]` et `#[command]`), puisque L10 écrit `scene.merge` et `scene.conflict.*` ; **plus `prep-scene-fusion`** (DEC-223 : les quatre cas du banc et ses deux seuils sont écrits au §3.19 et sont les tests de L10 ; TM-S1 du §13) | `merge3_random_against_oracle`, `merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`, `merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`, `merge3_version_split_migrated_in_host`, `merge3_output_is_canonical`, `merge_driver_falls_back_to_git_text`, `track_merged_by_target` ; la crate construite **sans** l'option `engine` compile et passe `tests/merge.rs` |

**Ce que la seconde passe ajoute aux autres lots** (aucun fichier partagé ; les fichiers restent
ceux de la table) :

| Lot | Contenu ajouté | Tests ajoutés au critère de fin |
|-----|----------------|---------------------------------|
| L0 | l'option Cargo `engine` (active par défaut) au manifeste : sans elle, seules les dépendances de `format::syntax`, `merge` et `diff::tree` restent ; `lib.rs` déclare `merge` | `tools/check.sh` passe avec et sans l'option |
| L1 | lecteur en deux étages, `format::syntax` sans monde ni réflexion ; écrivain TOML 1.0 ; directive `#:schema` ; temps en ticks dans l'exemple ; clés réservées gardées ; pistes, `meta`, `source_key`, `load` lus et réécrits ; fichiers d'or | `writer_emits_no_toml_1_1_construct`, `golden_files_are_writer_output`, `golden_files_open_current`, `reserved_keys_round_trip_bytes`, `unknown_curve_kind_kept` ; tous en `cargo test`, sans Python ; la lecture par `tomllib` est jouée par l'étape `toml-1-0` de `core-LT7`, pas par ce lot |
| L2 | `AssetRef` dans les colonnes, chemin d'asset refusé et gardé ; clé de source dans l'enregistrement d'objet | `asset_path_refused`, `asset_ref_round_trips`, `source_key_found` |
| L3 | les sous-arbres et instances différés n'ouvrent pas leur source | `deferred_subtree_not_projected_until_added` (partie compositions) |
| L4 | projection partielle : `scene.projection.add {objects}`, `remove {objects}` ; `meta` jamais projetée | `deferred_subtree_not_projected_until_added`, `meta_never_projected` |
| L6 | `scene.save.migrate = touched` (texte d'origine des blocs anciens d'un objet non touché) ; chemin trop long refusé | `save_migrates_only_touched_objects` |
| L7 | condition « paire en marche » refaite au nœud 1 d'une piste cible, paquet retenu (R-a) ; `scene.schema.generate` ; signalements neufs ; réglages `scene.save.migrate`, `scene.file.schema_directive`, `scene.source_key.max_bytes`, `scene.merge.max_conflicts` ; inscription de l'ensemble de commandes de L10 ; marques `untrusted` ; `docs/manual/scene-format.md` (fusion, règle de découpage par zone) | `pair_projection_held_until_pause`, `scene_schema_validates_golden_files` ; parité, couverture ; dépend en plus de L10 |
| L8 | `diff::tree` (le parcours partagé avec L10), entrées sémantiques et chemins lisibles, forme `text` ; `scene.validate {check_canonical}` et la sorte `merge_conflict` | `diff_reports_moved_and_renamed`, `diff_text_form_is_stable` |
| L9 | `bench/scene-document` gagne la fusion de 10⁶ objets (B12) ; la partie « notre pilote » de `prep-scene-fusion` | publiés |

**Ce que la troisième passe ajoute à chaque lot** (aucun lot nouveau ; fichiers inchangés ; les
nouveaux formats vivent dans `src/format/**`, les sauvegardes dans `src/save/**`, créé par L6) :

| Lot | Contenu ajouté | Tests et bancs ajoutés au critère de fin |
|-----|----------------|------------------------------------------|
| L1 | formats `t3dd.cell_delta.v1` et `t3dd.save.v1` lus et écrits ; courbe `event` ; clés d'en-tête réservées `purpose` et `thumbnail` ; fichiers d'or des sauvegardes ; refus d'une sauvegarde plus récente | `cell_delta_round_trips`, `cell_delta_base_mismatch_kept`, `sound_track_event_curve_round_trips`, `effect_instance_round_trips_seed`, `thumbnail_key_round_trips`, `save_golden_files_open_current`, `save_newer_than_game_refused` ; dépend en plus de `ecs-L1` pour les genres `cell_key` et `text_key` (déjà une dépendance) |
| L2 | genre `text_key` vérifié dans un écran, chaîne littérale refusée ; chemin stable d'un élément | `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` |
| L4 | `project_cell`, projection pure d'une cellule | `cell_projection_is_pure` ; dépend en plus de `ecs-L5` pour `BatchOrigin::Cell` |
| L6 | `SourceTree::from_world_saved` ; photo et écriture d'une sauvegarde (`src/save/**`) ; instantané pour « Jouer » ; refus d'un tableau inline trop long ; lecture et écriture par `StorageBackend` (DEC-215, T-WEB-5, les deux chemins) | `scene_round_trip_on_memory_storage`, `migration_same_from_file_and_memory`, `save_photo_is_one_step`, `save_written_atomically`, `play_snapshot_is_current_state`, `selection_never_written`, `heavy_inline_refused_at_save` |
| L7 | `scene.override.apply`, `scene.override.remove` à cible obligatoire, `scene.object.field_state`, `scene.snapshot.write` ; réglages `scene.save_game.photo_budget_fraction`, `scene.field_state.max_objects`, `scene.inline_array.max_values` ; signalements neufs | `field_state_reports_mixed`, `override_apply_requires_level`, `override_remove_requires_target` ; parité, couverture |
| L9 | scénario « sauvegarde » de `bench/scene-document` (photo à 10⁴ et 10⁶ entités) | publié |

**Ce que DEC-223 ajoute** (2026-11-19 ; aucun lot nouveau, fichiers inchangés) : à L1, la courbe
d'une piste écrite en sous-table `[object.track.curve]` et lue aussi en table en ligne, les clés
`slope_in`, `slope_out` (valeur par seconde), `handle_in`, `handle_out` (`[part, valeur]`), tests
`track_curve_written_as_subtable`, `track_curve_inline_read`, `track_keys_round_trip_bits` (clés et
temps relus au bit près, ticks sur 24 h). L1 et L10 n'attendent plus aucun banc.

Bancs préparatoires neufs, **après la validation** (DEC-223 : aucun nouveau banc avant ; `prep-pistes`,
en cours, finit) et sans retenir aucun lot : `prep-scene-fusion` (partie `git merge-file` et
Mergiraf), `prep-pistes`, `prep-grande-maquette` (avec `ecs.md`) ; plus tard, quand une machine
les exécute : `prep-durable-plateforme` ; en P4 : `prep-cuisson-formats`. Leurs fiches sont dans
`docs/plan/P1-bancs-preparatoires/scene.md` (commit `5ba746a`), et les réponses de ce design à leurs
questions ouvertes sont au §12.

**Ordre.** L1 après L0. Après L1 : L2. Après L2 : L3 et L8, en parallèle. L4 après L2 et L3. Après
L4 : L5 et L6, en parallèle. L1 n'attend pas `prep-pistes` (DEC-223). L10 après L8, L5, `commandes-L1` et `commandes-L2` ; il n'attend pas `prep-scene-fusion` (DEC-223). L7 attend L3 à L6 et L10. L9 attend L7. Aucun fichier n'appartient à deux
lots. Le banc préparatoire `bench/prep-scene-formats` est écrit et mesuré **avant la porte**, hors
de ces lots.

## 15. Amendements

Le mainteneur avait donné son accord le 2026-11-17 sur le commit `5c8df84` (DEC-125) ; le design a
changé ensuite, avant sa validation du 2026-11-19 (DEC-225). Ce qui a changé après `5c8df84`, dans
l'ordre (chaque passe a sa table au §13) :

| Date | Commit | Passe | Ce qui a changé |
|------|--------|-------|-----------------|
| 2026-11-18 | `d3aea84` | audit des bancs préparatoires (SC-1, SC-2) | deux chiffres corrigés, aucune décision changée |
| 2026-11-18 | `7f7faa4` et relectures de conformité | **DEC-136** (tout est multijoueur par défaut ; avec DEC-137, DEC-147, DEC-168, DEC-169) | §3.18 nouvelle : mêmes identités sur un serveur et chez un client, empreinte d'un document pour la connexion, chargement sur un serveur sans fenêtre (hôte `server`, liste des modules que l'hôte n'accueille pas, sans dépendance à `t3dd_module`), chargement d'une paire en pause (`scene.pair_running`), éditions et projections vers une paire en marche refusées, lots du nœud S4 d'origine service |
| 2026-11-18 | `502b202` et relecture de conformité | **seconde passe** (DEC-142 à DEC-184) | **DEC-143** : fusion à trois voies `scene.merge`, diff sémantique et pilote de fusion de git dès P1 (§3.19) ; **DEC-181** : temps des courbes en entiers, pistes (cible par identité, propriété, courbe), charge différée, métadonnées libres (§3.20, §3.21) ; **DEC-188** : un conflit de fusion gardé dans le fichier, table `[[merge_conflict]]`, refusé par `project.validate` ; DEC-154 : écrire du TOML 1.0, lire le 1.1 ; fichiers d'or, schéma des composants dans le projet, lien vers un asset par son identité, migration des seuls objets touchés, clé de source, clés réservées, texte non fiable, table des chemins par plateforme |
| 2026-11-18 | `920ae5c` | **troisième passe** (DEC-185 à DEC-218) | §3.22 nouvelle : cellules et écarts, projection pure d'une cellule, écrans en documents à clés de texte, piste de son, effets sauvés par leur graine, migration en mémoire, sauvegarde de partie, points d'accroche de l'éditeur |
| 2026-11-18 | `d1f8ce1` | **DEC-130** | Q-SC2 lue sans seuil de 10 % : grain de découpe au repli, 1 Mio |
| 2026-11-19 | (cette passe) | **passe de cohérence** ; DEC-219, **DEC-221** | `ryu` pour les `f32` de scène, `zmij` ailleurs ; `history.*` renvoyées à `commandes.md` §9.1 ; `zmij` et `memchr` dits retenus ; `task.*` ; règles 1, 2 et 7 relues avec DEC-130 ; question 12 |
| 2026-11-19 | (préparation à la validation) | **DEC-223** | points à trancher par la mesure, chacun avec son défaut, son banc et sa règle (§13) ; L1 et L10 n'attendent plus de banc ; courbe d'une piste en sous-table, pentes et poignées définies (§3.20) ; part de `memmem` à 4,7 % ; « machine de mesure » ; question 12 devenue le point L1, question B neuve, tranchée le même jour en (a) par DEC-224 |

**Amendement 1 (2026-11-19, validé par DEC-227)**, après la validation du
2026-11-19 (DEC-225), relevé par le lot `core-L0b` : le §10 disait `winnow` « épinglée dans
`[workspace.dependencies]` ». Aucune crate du moteur ne nomme `winnow` ; une clé qu'aucune crate ne
prend serait refusée par le contrôle des entrées citées (`workspace.md` §15.2). `winnow` est donc
**tenue par `Cargo.lock`** (une seule version, celle que tire `toml_parser`), et `toml_parser` et
`toml_writer` restent épinglées. `toml_parser` garde son option `simd` pour toute crate qui la
reprend, la conformité comprise (`workspace.md`, amendement 2) : Cargo unit les options d'une
crate partagée, et la règle 7 de `prep-scene-formats` l'a retenue. Rien d'autre ne change.

**Amendement 2 (2026-11-23, validé par DEC-233)** : `DocumentId`, `Revision` et `StepNumber` sont définis dans `t3dd_command` (`commandes.md` amendement 4, point 9) ; `t3dd_scene` les reprend de là.

**Amendement 3 (2026-11-23, validé par DEC-233)** : ce que `scene-L0` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `state.rs` grandit avec le code (DEC-234) : `scene-L0` le crée vide ; le premier lot qui emploie un état l'y déclare (`SceneCatalog`, `EditedDocuments`), et chaque lot ajoute les champs dont il écrit le type, une ligne chacun, raccordées à la fusion par l'agent qui conduit. Les `mod.rs` ne déclarent pas d'avance les types des champs. « Aucun autre lot ne touche `state.rs` » tombe | §14 |
| 2 | §10 et §14 suivent DEC-234 : un manifeste ne déclare que les dépendances que le code emploie ; une dépendance qui ne sert qu'au moteur s'écrit `optional = true` et entre dans l'option `engine` dans le même commit ; la ligne `t3dd_module` de L7 n'est plus une exception | §10, §14 |
| 3 | module `scene` : `initial-state = { development = "on", shipped = "on" }` (un jeu livré qui garde le module, un jeu à mods, s'en sert) ; ni `default-only-in`, ni `provides`, ni `platforms` | §3.2 |
| 4 | `scene-L0` crée aussi, vides, les `mod.rs` de chaque module du §3.1, `merge`, et `module.rs` | §14 |

**Amendement 4 (2026-11-23, validé par DEC-233)** : ce que la conformité de `scene-L0` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le descripteur du module est `t3dd_scene::MODULE: ModuleDefinition` à la racine de la crate (le nom que la liste générée de `core.md` §3.6 attend), hôtes `editor`, `tool`, `game`, `server` ; il remplace `SCENE_MODULE: PresentModule` | §4 |
| 2 | `lib.rs` reçoit deux lignes d'export après L0 : `pub use module::MODULE;` par `scene-L7`, `pub use …::scan_types;` (`core.md` l'attend à la racine) par `scene-L1` ; une ligne chacun, raccordée à la fusion par l'agent qui conduit (comme `state.rs`, DEC-234) | §14 |
| 3 | `tools/check.sh` construit `t3dd_scene` sans `engine` dès qu'une étape le fait (lot d'outillage `core-LT`) ; d'ici là, l'agent qui conduit le lance à la main avant chaque fusion d'un lot de la scène | §14 |

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que le lot L1 (format et migration) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `SceneError` vit dans `format::error` ; chaque lot y ajoute ses variantes, une ligne chacune, raccordée à la fusion (DEC-234) ; `FormatTooNew { read, engine }`, `SaveNewerThanGame { file, game, spot }` | §4 |
| 2 | `SourceSpot` n'a pas de champ `file` : le format lit des octets, jamais un chemin ; l'appelant ajoute le fichier | §4 |
| 3 | `RecordSink` a des méthodes par défaut `header`, `unknown_field`, `field_filled`, `comment` ; `ObjectHead.syntax: &SourceTree` (surcharges, pistes, `meta`, commentaires des clés) ; `KeptReason::MigrationFailed` | §3.4, §4 |
| 4 | `inf` et `-inf` d'un champ flottant de composant sont gardés et relus (pas seulement au niveau de la syntaxe) : le lecteur de valeurs de la réflexion les accepte (`ecs.md` amendement 17) ; `nan` reste refusé | §3.4 |
| 5 | `ryu` est derrière `engine` (seule la partie moteur écrit des `f32`) ; `format::syntax` n'en a pas besoin | §3.19, §10 |
| 6 | codes neufs : `scene.format_unknown`, `scene.value_unwritable`, `scene.file_too_large`, `scene.migration_failed`, `scene.migration_declaration_invalid` (déclarés dans `format::codes::ALL` et `migrate::codes::ALL`, repris par `signals_have_a_channel` en L7) | §9 |
| 7 | choix d'écriture : les changements d'un delta de cellule s'écrivent en tables `[[override]]` ; les références d'entités passent par un crochet `EntityIds` (L4 fournit les poignées ; `NoEntities` les refuse) ; une table d'en-tête après les objets, ou un objet après `[[merge_conflict]]`, est une erreur de grammaire ; un commentaire dans une valeur sur plusieurs lignes passe au champ suivant ; un texte dont une ligne commence par `[` ou par `#` (espaces de tête compris) s'écrit sur une ligne ; un commentaire de fin a une espace avant `#` ; dans le chemin lent (blocs de forme rare), un bloc gardé s'écrit en texte canonique | §3.4, §3.5 |
| 8 | les fichiers d'or vivent sous `crates/t3dd_scene/tests/golden/` (L1 les crée ; chaque lot qui change le format les régénère) | §14 |

**Amendement 6 (2026-11-23, validé par DEC-233)** : ce que la relecture de L1 (tour 1) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4, publics parce que les lots suivants (chargement, enregistrement, fusion, comparaison) et les tests s'en servent : `RecordReader`, `SyntaxReader`, `TreeWriter`, `ComponentWriter`, `write_source_tree`, `cut_blocks` et `Blocks`, `shard_of`, `ReadReport`, `ReadContext`, `DocumentFormat`, `DocumentClass`, `check_cell_base`, `WriteReport`, les constantes `RESERVED_*` et `KNOWN_*` | §4 |
| 2 | une table du format écrite sous une autre forme que la sienne est refusée par une erreur de grammaire (`[include]` au lieu de `[[include]]`, de même `override`, `removed`, `variant.override` ; `[[settings]]`) ; les formes en ligne (`object = [{…}]`, `include = [{…}]`, `settings = {…}`) sont lues comme les tables | §3.4 |
| 3 | un objet dont l'en-tête est invalide (`id`, `parent`, `instance_of`) est gardé en entier, composants compris, et signalé | §3.5 |
| 4 | une faute dans `load` est signalée (pas `Eager` en silence) ; deux blocs du même type dans un objet (ancien et nouveau nom) : le second est gardé et signalé ; un bloc qu'un pas d'objet ne migre pas est gardé (`MigrationMissing`) | §3.5 |
| 5 | `ScaleNumber` garde un entier quand le champ en était un, et refuse un résultat non entier | §3.5 |
| 6 | `TreeWriter::write_objects(tree, out)` écrit tout ; `write_shards(tree, outs: &mut [String])` calcule l'ordre une fois et répartit les objets par tranche ; `SyntaxEvent::DottedTable` (une clé pointée rouvre sa table) ; `MigrationError::NotAnInteger` et `ChainMissing` (code `scene.migration_failed`) ; un second bloc du même type est gardé en `KeptReason::ParseFailed` ; `[object.override]` et `[object.track]` en table simple sont refusés comme les autres tables du format | §3.4, §3.5, §4 |
| 7 | `RecordReader::read_head(text, blocks, context, sink, report)` lit aussi les objets écrits en ligne dans l'en-tête et les passe à `sink.object` ; `write_shards` rend `Result<(), SceneError>` et refuse un nombre de tranches hors des puissances de deux de 2 à 65 536 (`Unwritable::ShardCount`), bornes de `scene.file.default_shard_count`, les mêmes à la lecture ; un champ mis de côté par une migration garde son chemin ; un double de type n'est jamais migré ; les deux chemins de lecture placent un commentaire au même endroit | §3.4, §3.5, §4 |

**Amendement 7 (2026-11-23, validé par DEC-233)** : ce que la relecture de L1 (tour 3) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un commentaire placé dans la dernière valeur d'un bloc suivi d'un bloc gardé va au dernier champ du composant précédent, sur les deux chemins de lecture ; le commentaire d'un champ d'une sous-table ou d'une clé pointée va au champ du haut | §3.4 |
| 2 | un champ mis de côté dont une étape suivante remplace, retire, copie ou renomme la table qui le contient est rattaché au bloc (jamais perdu, jamais copié comme un vrai champ) ; une étape qui crée ou renomme un champ vers le nom d'un champ mis de côté échoue (le bloc est gardé, `MigrationFailed`) | §3.5 |
| 3 | un objet écrit en ligne dans l'en-tête et gardé (invalide) l'est sous la forme d'un bloc `[[object]]` en texte canonique | §3.4 |
| 4 | `MigrationError::NameSetAside` (code `scene.migration_failed`) : le refus d'un nom mis de côté est noté dans l'arbre et fait échouer le pas qui l'a demandé (les `set_*` ne rendent rien) | §3.5, §4 |

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que la conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 (la plupart servent aux lots suivants) : `SceneError::ParseFailed(SourceSpot, ParseProblem)`, `ParseProblem`, `Remark`, `Remarks`, `CellBase`, `CommentPlace`, `FilledField`, `Entry`, `LoadMode`, `ObjectNode`, `Table`, `TableKind`, `ValueShape`, `MigrationRegistry`, `FixtureFailure`, `FixtureProblem`, `next_version`, `StepAction::form` | §4 |
| 2 | `crates/t3dd_scene/tests/common/` (aides de test partagées) est créé par L1 ; chaque lot suivant y ajoute les siennes, une ligne chacune, raccordées à la fusion (DEC-234) | §14 |
| 3 | le test qui relit `inf` et `-inf` dans un champ de composant (amendement 5 point 4) est écrit par le premier lot de la scène fusionné après `ecs-L2b` | §14 |
| 4 | un champ mis de côté rattrapé à la racine d'un bloc dont la racine porte déjà ce nom fait échouer le pas (`NameSetAside`, bloc gardé `MigrationFailed`) | §3.5 |
| 5 | les commentaires dans la valeur d'un champ inconnu, et ceux autour d'une liste de tables d'un composant, sont gardés sur les deux chemins de lecture ; un objet en ligne gardé dont les commentaires ne peuvent pas suivre le signale | §3.4 |

**Amendement 9 (2026-11-23, validé par DEC-233)** : ce que la relecture des corrections de conformité de L1 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un champ inconnu n'est rendu par le texte du fichier que si sa valeur est écrite sur place (ni table ouverte par un en-tête, ni table faite de clés pointées) ; sinon, texte canonique | §3.4 |
| 2 | « un pas a pu changer le texte » se juge par bloc : une étape de bloc ne marque que son bloc ; seule une étape d'objet marque tout l'objet | §3.4, §3.5 |
| 3 | le contrôle de nom d'un champ mis de côté rattrapé (amendement 8 point 4) ignore la table qu'on retire et le champ qui part sous un autre nom (`rename` vers un champ existant), et se refait après chaque opération qui crée ou renomme un champ de la racine (`rename`, `slot`, `set_value`, `copy`) : deux champs ne partagent jamais un nom après le pas | §3.5 |
| 4 | le signal d'un objet en ligne gardé (amendement 8 point 5) couvre ses commentaires depuis la fin de l'objet précédent (ou l'ouverture de la liste) jusqu'au début du suivant (ou la fin de la liste) ; le message dit d'écrire l'objet en bloc `[[object]]` pour les garder | §3.4 |

**Amendement 10 (2026-11-23, validé par DEC-233)** : ce que l'écriture de L2 (document, identités, index) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le nom d'un objet est rangé dans le texte du document (décalage et longueur), pas comme `NameId` du processus : un nom d'objet n'a pas à vivre plus longtemps que son document, et un nom long ne fait pas échouer l'ouverture | §6 |
| 2 | codes ajoutés au §9 : `scene.object_stale` (poignée d'un objet retiré), `scene.object_not_found`, `scene.hierarchy_cycle` (un parent qui ferait un cycle est refusé ; à la lecture, le lien est cassé et signalé `scene.value_invalid`) | §9 |
| 3 | `ObjectRef::parse` rend `base.text_invalid` (une erreur de texte du socle), pas un `SceneError` | §4 |
| 4 | tant que `StorageBackend` n'est pas à `t3dd_command`, l'index lit les fichiers par un trait `DocumentFiles` que l'hôte fournit ; il passe à `StorageBackend` au lot qui le branche | §3.2, §4 |
| 5 | la révision d'un objet est un entier `u64` jusqu'à ce que `t3dd_command` porte `Revision` et `DocumentId` (amendement 2) | §4 |
| 6 | les tables `[[merge_conflict]]` placées après le dernier objet sont données au récepteur par un crochet `RecordSink::trailer` du lecteur d'enregistrements ; L2 écrit ce crochet dans `src/format/records.rs` (exception à la propriété de L1, déjà fusionné) et ne relit pas le fichier par la syntaxe | §3.4, §14 |
| 7 | un objet sans nom apparaît dans un chemin lisible par son identité ; le chemin stable d'un élément d'écran s'écrit « identité du document/identité/… » ; quand aucune clé d'ordre ne tient entre deux frères, la nouvelle est égale à la suivante et l'identité départage | §3.3, §3.22.2 |

**Amendement 11 (2026-11-23, validé par DEC-233)** : ce que le tour 1 de la relecture complète de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | remplacer par commande la valeur d'un composant retire les blocs gardés du même nom stable (une valeur invalide corrigée ne revient pas à la réouverture) et les champs inconnus rangés à l'intérieur de l'ancienne valeur ; le pas d'annulation les rend | §3.6 |
| 2 | un champ inconnu imbriqué est remis dans sa valeur par l'arbre de valeurs de L1 (`ValueTree`), sans second lecteur de texte | §3.4 |
| 3 | les tampons du document (liens, textes, blocs gardés, champs inconnus, commentaires, références) sont compactés à chaque enregistrement et dès que leur place morte dépasse leur place vivante (règle d'amortissement, comme la croissance d'un tableau) : la mémoire suit la taille du document, pas le nombre d'éditions | §6 |
| 4 | la liste des composants d'un objet est une plage d'un tableau commun du document (pas quatre couples rangés dans l'enregistrement) | §6 |
| 5 | une copie de sous-arbres est tout ou rien (types copiables et identités libres vérifiés avant toute insertion) ; une source qui descend d'une autre source n'est copiée qu'avec elle ; une copie n'a pas de `source_key` ; un sous-arbre qui contient un objet en double (lecture seule) n'est pas copié, et un objet en lecture seule ne gagne ni ne perd d'enfant | §3.8 |
| 6 | une édition garde ses tampons de travail dans le document (capacité gardée) : le budget du §6 (une allocation par pas nouveau) vaut pour la résolution d'un chemin, la copie, le retrait d'un sous-arbre et le nom libre | §6 |
| 7 | un bloc libre (objet aux clés illisibles) est réécrit à sa place, après l'objet qui le précédait : ouvrir puis enregistrer sans changement rend les mêmes octets | §3.4 |
| 8 | entre deux fichiers de même identité, un lien suit son indication de chemin quand elle désigne l'un d'eux ; sinon le premier, signalé | §3.10 |
| 9 | quand une insertion ne trouve aucune clé d'ordre entre deux frères (`Tied`, clés absentes ou égales), l'édition donne des clés neuves à la suite de frères à égalité, dans le même pas, dans l'ordre voulu ; une clé lue hors de l'alphabet `0-9A-Za-z` est gardée et signalée `scene.value_invalid` ; les clés d'ordre suivent le schéma à tête entière de longueur variable (§8) : ajouter toujours en fin ou en tête les allonge comme un logarithme | §3.8, §8 |
| 10 | un nom vide s'écrit dans un chemin par l'identité, comme un objet sans nom | §3.8 |
| 11 | l'index lit un en-tête par une fonction interne `cut_header` de `format::syntax`, écrite par L2 (exception à la propriété de L1), qui s'arrête au premier `[[object]]` : l'index ne parcourt jamais les objets | §3.10 |

**Amendement 12 (2026-11-24, validé par DEC-233)** : ce que les corrections du tour 1 de L2 ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `find_path`, `resolve` et `write_path` restent en lecture seule (`&self`) et n'allouent rien : la hiérarchie se parcourt par ses liens, le chemin s'écrit par fenêtres d'ancêtres sur la pile ; plusieurs lecteurs consultent un document en même temps | §4, §6 |
| 2 | l'écrivain lit le document sans le changer ; la sauvegarde (L6) appelle `Document::compact()` avant d'écrire ; après une modification, le compactage se fait de lui-même dès que la place morte dépasse la place vivante ; une référence rendue par le document vaut jusqu'au changement suivant (le compactage renumérote) | §6 |
| 3 | `set_component` rend `Replaced { blocks, fields }` (ce qu'il retire, que l'annulation de L5 remet) ; `set_order` rend si la clé a changé ; `order_key_for` prend `&mut self` et peut rendre `Renewed` (les clés des frères à égalité, lues par `renewed_order_keys()`) ; `order_key_between` rend un `OrderPlacement` ; `set_order` refuse une clé hors de l'alphabet | §4 |
| 4 | une clé d'ordre comme `b0`, qui n'a pas de tête entière complète, se traite par ses octets | §8 |
| 5 | précise l'amendement 11 point 9 : quand aucune clé ne tient avant la borne haute, la suite renouvelée englobe les frères de la borne haute jusqu'à trouver de la place (sans borne haute, il y en a toujours) ; les n clés neuves se répartissent par bissection entre les bornes (longueur de l'ordre du logarithme de n) | §3.8, §8 |
| 6 | précise le point 3 : `Renewed` porte toutes les clés renouvelées, celles des frères à égalité et celles des groupes englobés (point 5) ; une clé que le moteur fabrique est toujours dans l'alphabet : une borne basse gardée hors de l'alphabet (`a_1`) se coupe à son premier caractère interdit, remplacé par le plus petit chiffre supérieur (`aa`), sinon `Tied` ; `order_key_for` ne renouvelle rien sous un parent en lecture seule (il refuse d'abord) | §4, §8 |
| 7 | précise le point 2 : une copie partage avec sa source les textes de ses blocs gardés, champs inconnus et commentaires ; ces textes partagés ne comptent pas comme place morte quand l'un des deux objets est retiré ou remplacé (la marque est levée par le compactage) : un coller suivi d'une annulation ne déclenche pas de compactage | §6 |

**Amendement 13 (2026-11-24, validé par DEC-233)** : ce que la conformité de L2 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (B6, DEC-080) les enfants d'un objet sont chaînés dans les deux sens, dans leur ordre : décrocher un objet, l'insérer après un frère et trouver le frère suivant se font sans parcourir les frères ; `order_key_for(parent, after)` lit les voisins de `after` ; une copie marque ses objets dans une table à elle, sans toucher aux autres objets du document | §3.14, §6 |
| 2 | rien de ce que le document retire ne se perd : `remove_subtree` rend un `Removed` qui porte tout (valeurs, blocs gardés, champs inconnus, commentaires, pistes, `meta`, clé de source, parent écrit, place dans l'ordre) ; `set_component` rend aussi les blocs gardés et champs inconnus qu'il retire ; L2 livre `restore_subtree(Removed)` et `restore_component(Replaced)`, que l'annulation de L5 appelle (`src/document/**` reste à L2), le retrait d'un bloc gardé par son nom (§3.6) et la liste des références laissées pendantes par un retrait (§9) ; propriété : retirer puis remettre redonne le document octet pour octet | §3.6, §4, §9, §12 |
| 3 | la condition de l'amendement 10 point 5 est remplie : sous `engine`, la révision d'un objet est `t3dd_command::Revision` ; sans `engine`, elle n'est pas publique | §4 |
| 4 | entrent au §4 tels que L2 les livre : `DocumentError`, `LookupError` et `DocumentNotFound` (au lieu de variantes de `SceneError`), chaque variante portant son code du §9 ; `DocumentWriter`, `DocumentRead`, `DocumentLimits`, `Replaced`, `Removed`, `Children`, `IndexReport`, les fonctions de chemin et les méthodes de `Document` | §4 |
| 5 | remplace l'amendement 10 point 6 : les tables `[[merge_conflict]]` après le dernier objet passent par l'arbre de l'objet ; le crochet est `Flush::trailer`, dans `src/format/syntax/read.rs` (exception à la propriété de L1, comme `format/records.rs`) ; L2 corrige aussi le commentaire périmé de `tests/format.rs` sur les infinis | §6, §14 |
| 6 | une valeur qu'une colonne refuse à la lecture est gardée telle quelle (texte d'origine), signalée, et réécrite sans changement : jamais perdue à l'enregistrement suivant | §6 |
| 7 | le compactage se déclenche par tampon (celui dont la place morte dépasse la vivante), pas pour tout le document ; le facteur est la constante nommée `COMPACT_DEAD_FACTOR` (2), au tableau des constantes gardées en dur du §9 | §6, §9 |
| 8 | précise le point 4, surface livrée. `document` : `Document`, `DocumentKey`, `ObjectSlot`, `Children`, `DocumentRead`, `DocumentLimits`, `DocumentWriter` (`new`, `write_text`, `write_tree`), `DocumentWritten`, `Replaced`, `DroppedBlock`, `DroppedField`, `Removed` (`len`, `is_empty`, `ids`, `dangling`), `DanglingReference`, `DocumentError` et ses `codes` ; méthodes de `Document` : créer et lire (`new`, `create`, `read`, `clear`), en-tête (`key`, `head_text`, `head`), révision (`revision`, `advance_revision`), objets (`len`, `is_empty`, `slots`, `find`, `id`, `name`, `order`, `parent`, `written_parent`, `children`, `descendants`, `object_revision`, `is_read_only`, `source_key`), composants (`component_keys`, `component`, `kept_blocks`, `unknown_fields`, `loose_blocks`), références (`reference_to`, `referenced`), changements (`insert_object`, `set_name`, `set_order`, `move_object`, `set_parent`, `set_component`, `remove_component`, `remove_subtree`, `restore_subtree`, `restore_component`, `remove_kept_blocks`, `copy_subtrees`), ordre (`order_key_for`, `renewed_order_keys`), chemins (`write_path`, `write_stable_path`, `find_path`, `resolve`, `free_name`, `find_source_key`), `compact`. `identity` : `derived_id`, `is_order_key`, `order_key_between`, `path_segments`, `segment_is`, `write_segment`, `OrderPlacement`, `PathSegments`, `ObjectRef`, `LookupError` et ses `codes`. `index` : `DocumentFiles`, `DocumentResolver`, `is_document_path`, `header_key`, `IndexReport`, `DocumentNotFound`, `DocumentIndex` et ses `codes`. Codes : `Stale` → `scene.object_stale`, `IdTaken` → `command.id_conflict` (un refus de changement ; `scene.object_id_duplicate` reste l'avertissement d'ouverture), `ReadOnly` → `scene.read_only`, `Cycle` → `scene.hierarchy_cycle`, `NotFound` → `scene.object_not_found`, `Ambiguous` → `scene.ambiguous_path`, `DocumentNotFound` → `scene.document_not_found` | §4, §9 |
| 9 | `t3dd_scene` dépend de `t3dd_command` sous `engine` (dépendance publique), pour `Revision` et `command.id_conflict` | §10 |
| 10 | précise le point 7 (DEC-080) : chaque entrée des tampons annexes connaît son objet, une entrée morte est vidée au retrait ; compacter un tampon parcourt ses entrées, jamais tous les objets ; la sauvegarde ne compacte que les tampons qui ont de la place morte ; la table des références a son propre compte de place morte | §6 |
| 11 | (DEC-080) un index inverse des références (identité visée → valeurs qui la tiennent), construit à la lecture et tenu à jour par chaque écriture, donne les références laissées pendantes par un retrait sans parcourir le document | §6, §9 |
| 12 | `restore_subtree` et `restore_component` sont tout ou rien : tout ce qui peut échouer (place, types, poignées) se vérifie avant la première écriture | §4 |
| 13 | précise le point 1 (DEC-080) : toute opération qui place un objet reçoit sa place explicitement — `insert_object`, `set_parent`, `copy_subtrees` et `restore_subtree` prennent le frère d'après (`after`, ou rien pour la tête), comme `order_key_for` ; aucune place n'est gardée en mémoire cachée d'un appel à l'autre ; aucune opération d'édition ne cherche sa place en parcourant les frères (seule la lecture d'un fichier trie, une fois) | §4, §6 |
| 14 | un retrait n'alloue rien en régime établi : `remove_subtree` remplit un `Removed` donné par l'appelant, dont les tampons gardent leur capacité (l'historique de L5 les recycle) ; le budget d'allocation d'un pas ne change pas | §4, §6 |
| 15 | code ajouté au §9 : `scene.order_anchor_invalid`, pour un `after` vivant qui n'est pas enfant du `parent` donné (au lieu de `scene.object_stale`, réservé à un objet retiré) | §4, §9 |
| 16 | précise le point 11 (DEC-080) : dans l'index inverse, chaque liste est liée dans les deux sens et chaque maillon connaît sa cible ; les maillons d'une même valeur sont enchaînés, et une table (objet, type) donne le premier : oublier une valeur coûte le nombre de ses références, jamais la longueur de la liste d'une cible ni un parcours par réflexion | §6 |
| 17 | précise les points 13 et 15 : `set_order` refuse une clé qui ne se range pas entre les voisins de l'objet, et une copie refuse s'il n'y a pas de place pour ses clés à l'endroit donné, toutes deux avec `scene.order_anchor_invalid` (rien n'est changé, aucune identité n'est tirée) ; déplacer un objet juste après lui-même ne fait rien | §4, §9 |
| 18 | précise le point 7 : une marque par texte partagé — nom (`SHARED_NAME`), clé d'ordre (`SHARED_ORDER`), annexes (`SHARED_TEXTS`) —, posée seulement sur ce qu'une copie partage vraiment, levée dès que l'objet écrit un texte neuf à cette place, et par le compactage ; seul un texte encore marqué ne compte pas comme place morte | §6 |
| 19 | précise le point 16 (DEC-080, mémoire) : un maillon de l'index inverse désigne sa cible par un numéro `u32` de case de tête, pas par l'identité (`u128`) ; la tête de la chaîne d'une valeur vit dans le lien de l'objet quand c'est possible, sinon dans une table : un maillon tient en 24 octets au plus | §6 |
| 20 | précise le point 2 : L2 livre aussi `restore_order_keys`, qui remet en un seul appel, sans contrôle, les anciennes clés que `renewed_order_keys()` a rendues (ou celles qu'une insertion a écrites) : l'annulation de L5 redonne les mêmes octets, même parmi des clés écrites à la main hors de l'alphabet ou des groupes englobés | §4, §12 |
| 21 | précise le point 8 : `Removed` a aussi `parent()`, `after()` et `clear()` ; `Replaced` prend la forme de `Removed` (rempli dans un tampon donné par l'appelant, sans allocation en régime établi) et porte aussi les champs inconnus et commentaires d'un composant retiré par `remove_component` | §4, §6 |
| 22 | précise le point 12 : une remise vérifie les types en posant les valeurs puis en les reprenant au premier refus (rien d'écrit ne reste) ; les identités numérotées pendant l'essai partent au compactage suivant | §4 |
| 23 | précise le point 6 : une valeur refusée par sa colonne est gardée en texte canonique (pas toujours le texte d'origine octet pour octet) | §6 |
| 24 | précise le point 8, surface livrée par la conformité finale : `Document::restore_order_keys(&[(ObjectSlot, &str)])` (tout ou rien, sans contrôle des clés ; les liens ne bougent pas, un renouvellement n'ayant pas changé leur ordre) ; `set_component(slot, types, value, &mut Replaced)`, `remove_component(slot, key, &mut Replaced) -> bool`, `remove_kept_blocks(slot, type_name, &mut Replaced)` ; `Replaced` a des champs privés et `clear`, `is_empty`, `blocks()`, `fields()`, `comment_count()` ; `DroppedBlock<'r>` et `DroppedField<'r>` sont des vues sur ses textes | §4 |


**Amendement 14 (2026-11-24, validé par DEC-233)** : ce que l'écriture de L3 (compositions) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le document lit et écrit les clés de composition d'un objet : lectures publiques de `instance_of`, `variant`, `load` et des surcharges ; `Document::set_instance`, `set_override`, `remove_override`, qui rendent ce qu'ils retirent dans un tampon de l'appelant (forme de `Replaced`) et ont leur remise ; écrits par `scene-L3` dans `src/document/**` (exception à la propriété de L2, déjà fusionné) ; le détachement s'applique et s'annule dans L3 (critère « annulable » tenu) | §3.6, §4 |
| 2 | `document::walk` est ouvert à la crate (`pub(crate)`) : les compositions s'en servent, sans copie | §14 |
| 3 | `ComposeError` est `Copy` (`HasErrorCode` l'exige) : la chaîne d'un cycle est rendue par `CompositionGraph::chain()` et `Resolver::chain()`, l'erreur porte le document et la longueur | §4 |
| 4 | forme d'une surcharge : `value` (un champ), `add` (la table du composant entier), `remove = true` (un composant ou un objet) ; `parent` s'applique (**remplacé par l'amendement 21, DEC-264** : ce point la gardait sans l'appliquer, un retrait d'agent que le mainteneur a refusé) ; un objet ajouté sous un objet d'une composition est un objet du document de l'instance dont le parent est l'identité dérivée ; le chemin d'un champ surchargé ne traverse que structures et tuples (sinon la surcharge est orpheline) | §3.6 |
| 5 | code ajouté au §9 : `scene.variant_unknown` (une variante inconnue, signalée une fois par instance) | §9 |
| 6 | sous une instance, les racines de la composition passent d'abord, puis les enfants propres de l'instance ; une référence vers un objet d'un document inclus garde son identité d'origine | §3.6 |
| 7 | un ajout ou un retrait d'objet dans une source n'a pas de mise à jour incrémentale de la résolution dans L3 : `affected()` et `chain()` donnent à L4 de quoi ne projeter que ce qui change | §6, §14 |
| 8 | `scene.documents.capacity`, `scene.documents.limit` et `scene.composition.max_depth` arrivent en paramètres ; leur déclaration revient à L7, comme la reprise des six codes neufs par `signals_have_a_channel` ; L3 ajoute à `state.rs` le champ `DocumentCatalog` de `SceneCatalog` (exception, DEC-234) | §9, §14 |
**Amendement 15 (2026-11-24, validé par DEC-233)** : ce que le tour 1 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | le refus d'un cycle de composition remonte les portées parentes de la résolution, jamais la pile des documents ouverts : une instance de C ajoutée sous un objet d'une instance de C n'est pas un cycle ; la profondeur se contrôle après le cycle | §3.9 |
| 2 | une référence posée par une surcharge se relit avec le document de la surcharge et le début de la chaîne qui lui correspond ; sous une instance aussi, une référence entre un document et ce qu'il inclut est dérivée (complète le point 6 de l'amendement 14, qui ne valait qu'à la racine) | §3.9 |
| 3 | une surcharge qui vise un objet différé, ou ce qui est sous lui, reste en attente, jamais orpheline ; un objet ajouté sous un objet retiré ou différé suit son parent (en attente ou orphelin, jamais une racine) ; un objet ajouté sous une composition imbriquée garde sa place quand son document est instancié | §3.9 |
| 4 | le détachement copie tout ce que la résolution montre sous l'instance, sans s'arrêter au premier objet qui n'est pas de la composition ; il garde l'ordre affiché (les objets ajoutés après les enfants copiés, dans leur ordre) ; il copie aussi ce que l'objet d'origine tient par syntaxe (pistes, métadonnées, `load`, commentaires), comme la copie de sous-arbres ; les références des autres objets du document vers des objets de l'instance passent sur les copies, par l'index inverse, dans la même annulation | §3.9 |
| 5 | le détachement est refusé, sans rien changer, quand il perdrait quelque chose : une source manquante sous l'instance (instance imbriquée ou inclusion absente), un objet différé dans la composition (code `scene.detach_deferred` : « charge-le d'abord »), une surcharge gardée `Unreadable` (`Unsupported` n'existe plus : amendement 21) ; un plan vide rend une erreur qui le dit ; un retour en arrière raté est signalé (code `scene.detach_revert_failed`), jamais jeté | §3.9, §9 |
| 6 | l'annulation d'un détachement remet les objets ajoutés à l'envers de l'ordre où ils ont été retirés ; un objet ajouté se déplace (sa place d'avant notée, remise de `written_parent`), jamais retiré puis remis ; les clés de l'instance s'écrivent une fois ; l'annulation n'alloue rien une fois chaude (`restore_order_keys` reçoit un tampon) ; le chemin indicatif n'est rangé qu'une fois. Pour ces points, L3 touche aussi `src/document/change.rs` et la signature de `restore_order_keys` (fichiers de L2) | §3.9, §14 |
| 7 | les états affichés sont justes : les descendants d'un objet retiré sont `Removed` (pas `TargetMissing`), une surcharge de champ remplacée n'est plus `Applied` ; une surcharge illisible ou non prise en charge est annoncée (« non prise en charge » n'existe plus : amendement 21 ; une surcharge `parent` en cycle est `Cycle`, annoncée de même) ; un `[[include]]` dont l'identité est mal écrite est refusé avec sa position ; `NotAnInstance` a son propre code (`scene.not_an_instance`) ; `ComposeError` n'écrit son code qu'une fois | §3.9, §9 |
| 8 | ce que les corrections ont précisé : états de surcharge neufs `Deferred` (cible ou parent différé) et `Superseded` (champ remplacé par l'ajout ou le retrait plus fort de son composant) ; code `scene.overrides_not_applied` (une remarque par instance pour ses surcharges illisibles ou non prises en charge, devenues `Cycle` par l'amendement 21) ; erreurs `NotPlanned`, `DetachDeferred`, `DetachRevertFailed { first, revert }` et `ComposeError::Scene` ; `MissingSource` porte `under` ; L3 touche aussi `src/format/syntax/read.rs` (refus à la lecture d'un `[[include]]` sans identité lisible, avec sa ligne) et ajoute au document `sibling_before`, `clear_composition`, `copy_keys_from`, `retarget_references`, `set_written_parent`, le tampon `OrderKeys` de `restore_order_keys` et `append_comment` en `pub(crate)` | §3.9, §9, §14 |
| 9 | une surcharge de champ écrite dans une version plus ancienne du type se lit par les étapes de migration de ce type, chemin du champ compris (un champ renommé reste trouvé, jamais `Orphaned(FieldMissing)`) ; le détachement est refusé (code `scene.detach_held`) quand un objet ajouté attend un parent retiré ou différé : il ne réapparaît jamais comme racine | §3.9, §9 |
| 10 | (DEC-080, rien n'est recalculé quand rien ne change) une résolution chaude n'alloue rien : les valeurs décodées des surcharges se gardent d'une résolution à l'autre, rangées par le texte de la surcharge (sorte, composant et version, champ, valeur : un texte changé est relu, deux instances qui portent la même surcharge partagent un décodage) ; la réserve se vide quand les types ou les étapes de migration changent, et repart de zéro quand les textes inemployés dépassent ceux qui servent (bornée) ; `Resolution::forget_decoded` la vide ; la pile des sous-arbres laissés de côté est un tampon gardé ; un détachement, qui est une édition et non un système chaud, peut allouer les textes des valeurs qu'il copie | §3.9, §6 |

**Amendement 16 (2026-11-24, validé par DEC-233)** : ce que le tour 2 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | la réserve des valeurs décodées reconnaît les types et les étapes de migration par un numéro, jamais par leur adresse ni leur nombre : `FrozenTypes::stamp()` (tiré d'un compteur à chaque gel, `ecs.md` amendement 19 point 3) et `MigrationRegistry::stamp()` (tiré du même genre de compteur à sa création et à chaque `declare` réussi) ; un rechargement du code de jeu (P7) change donc les deux et vide la réserve sans qu'on le demande | §3.9, §4 |
| 2 | la réserve ne se vide plus d'un coup : quand les textes inutilisés dépassent les textes employés multipliés par `scene.composition.decoded_keep_ratio` (réglage déclaré, défaut 1, borné à 1 ‥ 16), elle se compacte : les lignes encore employées sont recopiées par la réflexion (sans relire de texte), les entrées renumérotées ; seul un changement de numéro (point 1) relit tout | §3.9, §10 |
| 3 | sous une instance, une référence vers un objet d'une instance imbriquée (`derived([mid], clou)` écrite dans MID, MID instancié dans TOP) se retrouve : quand la recherche directe échoue et que l'identité est dérivée, on cherche dans une table « identité vue du document à la profondeur k », bâtie à la demande une fois par résolution ; la même règle sert aux surcharges ; un objet ajouté par une inclusion sous un objet d'une instance imbriquée garde sa place : une portée liste au début ce qu'attendent toutes ses inclusions (même chaîne), avant d'empiler ses racines | §3.9 |
| 4 | ce qui attend sous un objet tenu (retiré ou différé), ou sous un objet d'une inclusion d'une composition cachée, est parcouru avec lui : jamais une racine, toujours dans `held()` | §3.9 |
| 5 | le détachement suit aussi les références posées par les surcharges des autres instances : une surcharge hors de l'instance dont les références décodées nomment un objet copié est réécrite vers la copie, dans la même annulation | §3.9, §9 |
| 6 | le détachement est refusé (code `scene.detach_foreign_child`, « un document inclus ajoute <objet> sous cette instance : déplace-le d'abord ») quand un objet de la résolution dont le parent est copié n'est ni copié ni ajouté par le document ; `scene.detach_held` ne vaut que pour un objet tenu hors de la composition (un objet tenu de la composition suit son parent retiré et ne revient pas) ; un objet ajouté par le document et lui-même différé est dans `added()` et se déplace sans être chargé | §3.9, §9 |
| 7 | les surcharges orphelines de l'instance ne partent plus sans un mot : le plan les rend (`DetachPlan::dropped_orphans()`), la commande de L7 les annonce dans sa réponse (remarque `scene.detach_dropped_orphans`, une par détachement, avec leur nombre et leurs cibles), et l'annulation les remet ; elles ne bloquent pas le détachement | §3.9, §9 |
| 8 | l'annulation d'un objet ajouté le remet à sa place avec une clé faite pour elle, puis lui rend sa clé d'origine sans contrôle (`restore_order_keys`) : une clé mal écrite dans le fichier ne fait jamais échouer l'annulation | §3.9 |
| 9 | (DEC-080) `release` reprend l'identité que `visit` vient de calculer (aucun hachage refait aux profondeurs 0 et finale) ; un document retient une fois par résolution s'il a des racines en attente, et ses portées sautent le parcours sinon ; la migration du bloc vide de `migrated_field` se garde par (type, version de départ, version d'arrivée) | §3.9, §10 |
| 10 | `set_written_parent` rend ses propres erreurs (`Stale` pour un objet qui n'est plus une racine ; `scene.parent_held_by_document` pour un parent tenu par le document), jamais `scene.order_anchor_invalid` | §4, §9 |
| 11 | ce que les corrections du tour 2 ont précisé : réglage `scene.composition.decoded_keep_ratio` (entier, défaut 1, de 1 à 16 ; déclaré par L7, lu par `ResolveLimits::decoded_keep_ratio`) ; `Resolution::added()` rend des identités ; lectures neuves `Resolution::decoded_reads`, `decoded_kept` (compteurs lus par les tests) et `override_at` ; `DetachPlan::dropped_orphans` ; la clé de la réserve écrit chaque texte précédé de sa longueur, et une lecture qui échoue n'y garde rien | §4, §9 |
| 12 | ce que le tour 3 de la relecture de L3 a réglé : le détachement réécrit une surcharge des autres instances à partir de sa valeur décodée (une référence écrite en chaîne littérale suit aussi la copie), et refuse s'il ne peut pas la réécrire ; il est refusé (code `scene.detach_included_reference`, « <document> inclus vise <objet> de cette instance : retire ou change la référence d'abord ») quand une valeur ou une surcharge d'un document inclus vise un objet copié ; les surcharges `Superseded` de l'instance sont rendues et annoncées avec les orphelines (`DetachPlan::dropped_overrides()`, remarque `scene.detach_dropped_orphans` renommée `scene.detach_dropped_overrides`) ; ce qui attend sous un objet ajouté différé n'est pas refusé comme tenu (il suit son parent déplacé) ; un changement du numéro des types jette les colonnes de la réserve (jamais une colonne d'un ancien type réemployée) ; la ligne du §9 pour `scene.composition.decoded_keep_ratio`, déclarée par L7 | §3.9, §9 |
| 13 | ce que la conformité de L3 a trouvé : le détachement réécrit vers la copie, dans la même annulation, les pistes de l'instance et de ses instances imbriquées dont le `target` vise un objet copié (refus `scene.value_unwritable` si l'une ne peut pas l'être) ; il décode pour son plan les surcharges non appliquées (orphelines, en attente, sans source) du document et de ses inclusions dont le type peut tenir une référence, et les réécrit ou refuse comme les autres ; une surcharge de champ dont le chemin traverse un tuple se réécrit par la réflexion (`ValueTree`), jamais par un second lecteur de TOML ; le refus d'une surcharge non réécrivable rend `ComposeError::OverrideUnwritable`, code `scene.value_unwritable` ; le plan garde la génération de sa résolution et `apply` refuse par `Stale` si elle a changé ; `rewrite_overrides` refuse `Remove` ; `retarget_references` est tout ou rien ; `refuse_included_references` voit chaque inclusion, même sans racine parcourue, et nomme l'objet dans l'ordre du document ; la clé de la réserve écrit la longueur de chaque texte sauf le dernier (sans ambiguïté) ; L3 écrit aussi `migrate/registry.rs` (`stamp()`) et `tests/identity.rs` (exceptions) ; surface livrée par L3 au §4 : `DocumentCatalog`, `CatalogLimits`, `Opened`, `Link`, `LinkKind`, `each_link`, `GraphReport`, `DetachEntry`, `DetachSources`, `Detached`, `DetachedIds`, `ValueScratch`, `Affected`, `MissingSource`, `ResolvedObject`, `OverrideView`, `OverrideKind`, `OverrideState`, `OrphanReason`, `CompositionSources`, `ResolveContext`, `InstanceLink`, `KeysReplaced`, `OverrideTable`, `restore_keys`, `instances`, `sibling_after`, `rewrite_overrides`, `refers_to` ; les types du document `OverrideChange` et `OverrideSelector` de L3 s'appellent `OverrideEdit` et `OverrideAddress`, pour laisser les premiers noms aux arguments des commandes de L7 | §3.9, §3.20, §4, §9 |
| 14 | une surcharge de champ dont le chemin traverse un tuple de plusieurs champs (`pair.0`) se décode : le texte de décodage écrit le tuple entier (les autres rangs à leur défaut) et seul le champ du chemin est pris ; elle s'applique, et le détachement la réécrit ou refuse comme les autres ; L3 touche aussi `document/referrers.rs` (`names`) et ouvre `values` à la crate (exception de `src/document/**`) ; erreurs neuves `ComposeError::TrackUnwritable` et `DocumentError::Unwritable` (code `scene.value_unwritable`), lecture `Resolution::included`, fonctions du document `track_targets` et `retarget_tracks` | §3.9, §4 |
| 15 | ce que la seconde lecture de conformité de L3 a réglé : sur un objet qui n'est pas une instance, le `target` d'une piste nomme un objet du même document par son identité (c'est ce qu'écrit le détachement) ; le plan sait d'avance si une piste ou une surcharge ne peut pas être réécrite (`TrackUnwritable`, `OverrideUnwritable` rendus par le plan, pas seulement par `apply` : un essai à blanc dit vrai) ; une surcharge d'une autre instance restée illisible dont le texte contient la forme écrite d'une identité copiée fait refuser le plan (code `scene.detach_unreadable_reference`) ; un tuple écrit dans une version plus ancienne du type se décode par les étapes de migration comme les autres valeurs ; le fait « ce type peut tenir une référence » est gardé à un seul endroit (`TypeMarks`), vidé quand le numéro des types change ; `Resolution::included` est un champ interne à la crate, pas une lecture publique ; (DEC-080) une surcharge en attente ne cherche pas son type par son nom à chaque résolution | §3.9, §3.20, §4 |
| 16 | ce que les corrections de la seconde lecture de conformité de L3 ont précisé : le plan prend le document, les types et un tampon (`plan(&DetachSources, &Document, instance, ids, &mut ValueScratch)`) pour savoir d'avance ce qu'il ne peut pas réécrire ; `apply` garde son contrôle des pistes ; erreur `ComposeError::DetachUnreadableReference { owner, object }` ; la table des identités composées s'appelle `IdentityMarks`, `TypeMarks` ne garde que « ce type peut tenir une référence » (un type inconnu est parcouru par prudence) ; valeurs provisoires nommées `PLACEHOLDER_ID` et `PLACEHOLDER_HANDLE` | §3.9, §4 |
| 17 | ce que la troisième lecture de conformité de L3 a réglé : le refus `scene.detach_unreadable_reference` vaut pour toute surcharge d'une autre instance qui n'a pas de valeur décodée (illisible — l'état « non prise en charge » n'existe plus, amendement 21 —, ou en attente dont le décodage a échoué ou dont le type est inconnu du build) ; quand le chemin d'une surcharge de champ ne se résout pas, toute sa valeur est parcourue ; (DEC-080) le tri des surcharges en attente se fait dans `mark_decoded`, une seule clé par surcharge et par résolution, et la réponse « rien à garder » est retenue aussi | §3.9 |
| 18 | limite écrite : la réécriture d'une surcharge de champ au détachement écrit tout le composant pour en tirer le champ ; si la valeur par défaut d'un autre champ ne s'écrit pas (un optionnel vide dans une liste), le détachement est refusé par `OverrideUnwritable` même si le champ surchargé pourrait l'être ; n'écrire que le champ viendra avec le lot qui en aura besoin | §3.9 |

**Amendement 17 (2026-11-24, validé par DEC-233)** : ce que l'écriture de `scene-L8` (comparaison) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | les sortes d'entrées du diff sont vingt : celles du §3 (`override_*` et `track_*` lus comme `added`, `removed`, `changed`), plus `object_key_changed`, `header_changed`, `comment_changed`, `table_changed`, pour que deux fichiers ne diffèrent jamais sans que ce soit dit | §3, §4 |
| 2 | `diff_trees` rend un compte (`DiffReport`) ; une page se demande par `DiffWindow`, tout est compté et le curseur de la page suivante est rendu | §4 |
| 3 | deux codes déclarés dans `diff::codes::ALL` : `scene.not_canonical` (neuf, celui de `check_canonical`) et `scene.conflicts_present` (déjà au §9, déclaré nulle part) | §9 |
| 4 | `deny` prend une sorte (`filled`, `unknown`, `orphaned`, `merge_conflict`) ou un code complet ; `unknown` couvre `field_unknown`, `module_missing` et `type_retired` ; `scene.parse_failed`, et `scene.not_canonical` quand `check_canonical` est demandé, échouent toujours | §9 |
| 5 | sans `engine`, seul `diff::tree` compile (§3.19) ; le reste du diff est derrière `engine` (les chemins lisibles emploient `identity::write_segment`) | §3.19, §10 |
| 6 | tant que L4 n'est pas fusionné, la comparaison d'une projection trouve l'entité par `World::find_stable` ; les composants que la projection tire des clés de l'objet (`StableIdentity`, `Name`, puis `ParentLink`) ne comptent pas comme en trop ; elle passera par les cartes de L4 quand elles existeront | §3, §14 |
| 7 | `check_canonical` passe par l'écrivain des documents (le chemin d'un enregistrement) : jusqu'à `scene.save.migrate = touched` (L6), un fichier qui garde un bloc de version ancienne est dit non canonique | §3, §9 |
| 8 | vont à L7 : la déclaration de `scene.diff`, `scene.projection.diff`, `scene.validate` et du réglage `scene.diff.max_entries` ; pour `scene.validate`, les remarques de la résolution des compositions (`Validator::document()`, puis `Validation::add_remarks`) avant `judge` ; la marque `untrusted` des textes venus du document ; `diff::codes::ALL` dans `signals_have_a_channel` ; `check_canonical` sur les scènes de l'exemple ; `document@révision` attend l'historique de L5 | §14 |

**Amendement 18 (2026-11-25, validé par DEC-233)** : ce que la relecture complète de `scene-L8` a tranché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | toute différence du texte canonique d'une clé propre d'un objet (`name`, `order`, `parent`, y compris une valeur vide contre une clé absente, ou deux textes invalides différents) donne une entrée : `scene.diff` ne rend jamais un total nul pour deux fichiers dont le texte canonique diffère (amendement 17 point 1) | §3.19 |
| 2 | un objet dont le parent et le rang changent ensemble donne deux entrées (le déplacement et le nouveau rang) | §3.19 |
| 3 | une piste ou une variante ajoutée (ou retirée) compte pour une seule entrée, ses courbes et ses surcharges comprises, comme un objet ajouté ; un commentaire changé porte le chemin complet de sa clé (`curve.kind`) et dit où il est (en-tête, fin du fichier, table des clés, `meta` d'un objet), si bien que deux commentaires changés à deux endroits ne donnent jamais la même entrée | §3.19 |
| 4 | `scene.projection.diff` ne compare que les champs `authored` des objets du document : une entité du monde sans objet du document (créée à l'exécution) n'est pas listée. Une erreur sur un composant (autre qu'une référence non projetée) ne rend que ce composant `Unwritable`, la comparaison continue ; une référence vers une entité sans identité stable ne rend que ce champ `Unwritable`, les autres champs du composant restent comparés. Une seule marche de l'arbre par objet, jamais une par composant (DEC-080) | §3.11, §3.19 |
| 5 | `scene.validate` situe un conflit de fusion par la lecture TOML du document (sa position réelle), jamais par une recherche littérale ; une remarque ajoutée après le jugement est refusée (`passed()` ne ment jamais) ; un `[merge_conflict]` simple compte comme un conflit | §3.19 |
| 6 | une page de comparaison demande `limit` ≥ 1 (borne du réglage `scene.diff.max_entries` et de l'argument) ; `ProjectionDiffReport` est public, pour que `scene-L7` nomme le type rendu | §3.19, §9 |
| 7 | chacune des vingt sortes d'entrée a son test ; la preuve « sans allocation » couvre la comparaison des entrées, pas seulement le parcours de l'arbre | §14 (L8) |
| 8 | (précise le point 3) les lieux `head`, `keys`, `meta` et `end` valent aussi pour les entrées de valeur (`header_changed`, `object_key_changed`, `meta_changed`), pas seulement pour les commentaires ; exception de fichier : `scene-L8` réexporte `id_text` dans `crates/t3dd_scene/src/document/mod.rs` (`pub(crate)`), fichier de `scene-L2` | §3.19 |
| 9 | (DEC-080) `scene.validate` ne découpe plus tout le fichier pour situer un conflit gardé : une fonction `last_block_start(text)` de `crates/t3dd_scene/src/format/syntax/cut.rs` (exception de fichier pour `scene-L8`, fichier d'un lot déjà fusionné, avec sa réexportation `pub(crate)` dans `format/syntax/mod.rs`) ne garde que le dernier début de bloc ; `scene.projection.diff` ne résout chaque référence qu'une fois et ne refait la marche des références que si un remplaçant a servi ; l'écrivain des valeurs ne demande l'identité d'une entité que pour un champ qu'il écrit vraiment (un champ passager sauté ne coûte aucune résolution, partout où le format écrit) : exception de fichier pour `scene-L8` dans `crates/t3dd_scene/src/format/values.rs` (fichier de `scene-L1`) | §3.19 |
| 10 | (DEC-080) `scene.projection.diff` lit l'identité stable d'une entité par `World::stable_id_of` (`ecs.md` amendement 22 point 17), plus par la réflexion (`read_reflected`) : `scene-L8` est fusionné avec la lecture par la réflexion, et c'est `scene-L7` qui fait l'échange dans `WorldIds::id_of` (exception de fichier : `crates/t3dd_scene/src/diff/projection.rs`), une fois `ecs-L5` fusionné | §3.19 |

**Amendement 19 (2026-11-26, validé par DEC-233 et DEC-236)** : ce que l'audit « tout est réglable » du code fusionné (`t3dd_scene`, 2026-11-26) et `reglages.md` amendement 19 demandent à ce design. Le mainteneur : « je veux pas de valeurs en dur » ; tout est levé avant la fusion de `core-LT5` (DEC-236). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **les réglages que les lots fusionnés lisent sont déclarés tout de suite** (`reglages.md` amendement 19 points 2 et 13) : l'ensemble `SceneDocumentSettings` (`#[derive(Settings)]`, `src/settings/document.rs`) déclare `scene.documents.capacity`, `scene.documents.limit`, `scene.composition.max_depth`, `scene.composition.decoded_keep_ratio`, `scene.source_key.max_bytes`, `scene.index.roots`, `scene.diff.max_entries`, `scene.file.default_shard_count` et `scene.documents.compact_dead_factor` (point 3), avec les défauts, bornes et prises d'effet du §9 ; `CatalogLimits`, `ResolveLimits`, `DocumentLimits` et `DiffWindow` se construisent depuis l'ensemble (`from_settings`) et son `Default`. `src/settings/mod.rs` crée vides les fichiers de `scene-L4`, `L5`, `L6`, `L10` (`load.rs`, `edit.rs`, `save.rs`, `merge.rs`), où chacun déclare ce qu'il lit. `scene-L7` garde l'inscription, les commandes, le module et la référence du format. Lot : `levee-scene` | §9, §14 |
| 2 | (écart 5 de l'audit, `reglages.md` amendement 19 point 9) les bornes de `scene.file.default_shard_count` (2 à 65 536) sont les limites du format (`write.rs`, amendement 6 point 7, qui s'en sert aussi à la lecture) : constantes `Fixed (format)`, que la déclaration nomme dans son attribut, jamais une copie. Lot : `levee-scene` | §3.9, §9 |
| 3 | (`reglages.md` amendement 19 point 3) `COMPACT_DEAD_FACTOR` (§9 : un tampon se compacte quand sa place totale dépasse ce facteur fois sa place vivante ; à 2, quand la place morte dépasse la vivante, et la mémoire d'un document reste au plus le double de son contenu) est un seuil de comportement : réglage `scene.documents.compact_dead_factor`, entier, 2, `machine = none`, 1 à 64, unité `ratio` (place totale sur place vivante), moteur, projet, session ; corrigé le 2026-11-26 sur le relevé de `levee-scene` : la première rédaction disait « les places mortes dépassent deux fois les vivantes », ce que ni le §9 ni le code ne font ; immédiat (la prochaine compaction) ; sa ligne sort du tableau « Constantes gardées en dur ». Lot : `levee-scene` | §3.8, §9 |
| 4 | (`reglages.md` amendement 19 point 11) la fenêtre d'ancêtres sur la pile de `document/query.rs` (64 : le résultat ne change pas, seulement le nombre de remontées) ne change que le coût : réglage de build `scene.query.ancestor_window`, entier, 64 (constante `Setting default`), 1 à 4 096, ancêtres, projet, build (`T3DD_SCENE_QUERY_ANCESTOR_WINDOW`) ; déclaré dans `SceneDocumentSettings`. Lot : `levee-scene` | §3.8, §9 |
| 5 | (écart 8) la documentation de `DiffWindow` (`diff/entries.rs`) ne dit plus que `scene.diff.max_entries` est son défaut : `DiffWindow::ALL` est sans limite et le dit ; la fenêtre bornée se tire de l'ensemble du point 1, et `scene-L7` la passe aux commandes. Lot : `levee-scene` | §3.19 |
| 6 | les constantes de la crate reçoivent leur phrase `Fixed (<sorte>):` (sortes de l'audit : 51 ; `CATALOG_GROWTH_FACTOR` et `FIRST_FREE_NUMBER` nommées, l'une `structure`, croissance par doublement, l'autre `format`, la forme du nom écrit dans le document) ; les indices, décalages et bases restent tels quels (`reglages.md` amendement 19 point 1) | §9 |
| 7 | exceptions de fichiers : `levee-scene` possède `crates/t3dd_scene/src/**` des lots fusionnés (`scene-L1`, `L2`, `L3`, `L8`) et `src/settings/**` (repris de `scene-L7` jusqu'à sa fusion) ; aucun lot de la scène ne tourne avant `scene-L4`, qui attend `frame-L3` ; il lance `dev.hardcoded.check` sur ses fichiers avant de rendre la main | §14 |
| 8 | (conformité courte de `levee-scene`) (a) **la règle de compactage est celle du point 3 corrigé** : un tampon se compacte quand il a de la place morte et que sa place totale dépasse `scene.documents.compact_dead_factor` fois sa place vivante ; le code de `levee-scene` écrivait « place morte fois le facteur dépasse la place totale », égale à 2 seulement, inverse ailleurs ; à 1, toute place morte compacte ; à 4, un document garde au plus quatre fois son contenu. (b) Le point 1 se lit : **sept ensembles dérivés, un par domaine**, réunis dans `SceneDocumentSettings` avec `SETS`, la forme de `TaskSettingSets` (la dérivation fait un domaine par ensemble). (c) `scene.file.default_shard_count` n'a pas de lecteur dans le code fusionné (seules ses bornes de format sont lues) : sa déclaration va dans le fichier de `scene-L6` (`src/settings/save.rs`), avec son lecteur et son contrôle « puissance de deux » (`reglages.md` amendement 19 point 13) ; `levee-scene` déclare donc huit réglages. (d) Le §9 gagne les lignes de `scene.documents.compact_dead_factor` et de `scene.query.ancestor_window`, et `COMPACT_DEAD_FACTOR` sort du tableau « Constantes gardées en dur ». (e) La fenêtre d'ancêtres suit la forme unique des réglages de build (`reglages.md` amendement 19 point 34), avec un test où une autre fenêtre change le nombre de remontées. (f) À faire quand leurs sources sont dans `develop`, par `levee-scene` s'il n'est pas encore fusionné, sinon par `scene-L4` : les constructeurs publics (`DocumentCatalog::new` et les quatre structures de limites) refusent une valeur hors bornes avec la plage lue des constantes de `levee-settings` (`reglages.md` amendement 19 points 14 et 15), `WORLD_AXES` lit `t3dd_math::AXES`, et la lecture du réglage de build passe par l'aide de `t3dd_base`. Lot : `levee-scene` | §3.8, §9 |
| 9 | (premier tour de relecture de `levee-scene`) (a) les comptes du point 8 (b) et (c) se lisent : **six ensembles dérivés** (`scene.documents`, `scene.composition`, `scene.source_key`, `scene.index`, `scene.diff`, `scene.query`) et **neuf réglages** déclarés par `levee-scene` : ceux du point 1 sans `scene.file.default_shard_count`, plus la fenêtre d'ancêtres. (b) Le point 8 (d) est fait : le §9 a les lignes de `scene.documents.compact_dead_factor` et de `scene.query.ancestor_window`, et `COMPACT_DEAD_FACTOR` est sorti du tableau « Constantes gardées en dur ». (c) **La borne basse de `scene.query.ancestor_window` passe de 1 à 16** (cela remplace celle du point 4) : sous 16, la fenêtre n'épargne que quelques dizaines d'octets de pile et un chemin profond coûte la profondeur au carré ; la description du réglage dit ce coût au-delà de la fenêtre, et ce que la fenêtre prend sur la pile à sa valeur compilée, pas au seul défaut. (d) **Une seule remontée quand le chemin tient dans la fenêtre** : la remontée qui compte la profondeur range les ancêtres dans la fenêtre au passage (les derniers rangés sont les plus proches de la racine), au lieu d'une remontée pour compter puis d'une autre pour ranger ; au-delà de la fenêtre, les tranches suivantes repartent de la feuille comme aujourd'hui. Le parcours prend sa fenêtre en paramètre, et un test l'exerce à plusieurs longueurs (dont 1, 3 et la valeur compilée) : même chemin écrit, nombre de remontées attendu. (e) Les `Default` de `CatalogLimits`, `ResolveLimits`, `DocumentLimits` et `DiffWindow` lisent le seul ensemble dont ils dépendent, sans construire tout `SceneDocumentSettings` (aucune allocation pour lire un nombre). (f) Les noms de champs du format (`target`, `component`, `field`, `value`, `add`, `remove`, `parent`) s'écrivent une seule fois, dans `format/syntax/tree.rs`, et le lecteur comme l'écrivain des surcharges les lisent. (g) `scene.documents.compact_dead_factor` prend effet tout de suite : `scene-L7`, qui branche le module au registre, pousse le facteur dans chaque document ouvert et dans chaque document créé (`set_compact_dead_factor`), et un test le tient. Lots : `levee-scene`, et `scene-L7` pour (g) | §3.8, §9 |
| 10 | (conformité finale de `levee-scene`, 2026-11-27 : conforme) (a) Un test relie la constante que lit le parcours des ancêtres (`QUERY_ANCESTOR_WINDOW`) à la valeur compilée du réglage de build, pour toute valeur de build. (b) **Une origine n'a qu'un préfixe** : un défaut raisonné qu'une mesure doit encore confirmer se déclare `to_measure:`, le banc d'abord, le raisonnement ensuite, pour qu'il reste dans la liste des valeurs à mesurer du rapport de couverture : `scene.documents.capacity` et `scene.composition.max_depth` (banc `bench/scene-document`, B3). (c) Les bornes du nombre de tranches du format, que trois textes d'erreur recopiaient en clair, s'y lisent des constantes. (d) `Document::set_compact_dead_factor` refuse une valeur hors de sa plage au lieu de la prendre sans rien dire : avec le refus du point 8 (f), à `scene-L4` (`levee-scene` est fusionné avant `levee-settings`). Lot : `levee-scene` pour (a) à (c) ; `scene-L4` pour (d) | §9 |

**Amendement 20 (2026-11-30, validé par DEC-233 après sa conformité)** : ce que le contrôle des specs du 2026-11-30 (sujet « commandes ») fait accorder à la règle PIL-9 : `scene.changes.clear`, la seule commande `destroy` de ce design, s'annule ; avec `commandes.md` amendement 43, points 60 à 66. **Repris en place le 2026-11-30 après sa conformité (point 6)** : l'égalité au fichier prouvée, le document jamais enregistré, `scene.reload`, le rang d'une copie en groupes, la colonne « Destructrice ? » du §9. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**remplace** le paragraphe « Pourquoi `scene.changes.clear` reste `destroy` » du §3.14, la ligne de la table « Ce qui n'est pas annulable » et la ligne du §9, accordés en place) **Abandonner les changements non enregistrés pousse un pas, et garde une copie.** Ce que faisait la commande : relire le fichier, remplacer le document au nœud S4, vider l'historique ; rien ne revenait. Ce qu'elle fait : (a) **dès son acceptation**, le document est « en cours d'édition » (§3.14) : toute autre commande qui le nomme attend dans la file de la piste, ou rend `pending` ; (b) **un travail de fond** relit et décode le fichier (comme une ouverture ; une écriture coupée est signalée, `commandes.md` §3.4.1), calcule l'**ensemble de changements qui ramène le document à son fichier, sur tout le document** (point 6 (a) : pas seulement ce que montre `scene.diff`), sérialise par l'écrivain de `scene.save` (instantanés par page, tranches en tâches) **les seuls fichiers que les changements non enregistrés touchent** (les tranches sales, et l'en-tête s'il l'est ; le fichier entier pour la disposition `single`) et les garde en **copie dans la réserve commune**, en un seul lot, sous les chemins du document (`JobCtx::keep_copies` du travail de fond, origine `discarded`, un groupe ; la commande est un `Entry::Background { effect: Destroy }` avec sa fin appliquée à la frontière, `commandes.md` amendement 43 point 68, amendement 22 point 1 ; `commandes.md` amendement 43 point 61 (d) : la copie de rang n d'un document en tranches se reconstruit par ses groupes, les tranches non copiées étant celles du fichier) ; si la copie ne s'écrit pas, la commande échoue et rien n'est abandonné ; un **document jamais enregistré** (`scene.create`, sans fichier) revient au document vide que `scene.create` a donné, et sa copie est gardée sous son `path` s'il en a un, sinon sous `.t3dd/local/unsaved/<identité du document>.scene.toml` (dossier local du projet, comme `.t3dd/local/play/` de `scene.snapshot.write`), chemin que `scene.reload {backup}` lit par la même règle ; (c) **à la frontière de la piste d'édition**, l'ensemble de changements, validé en entier dans le travail de fond, s'applique comme une **édition longue** (la fin appliquée reçoit un `EditCtx` : `record_step`, tranches sous `command.boundary_budget_permille`, suites internes `EditCtx::again()`, un seul pas, son inverse calculé au même moment ; le document reste tenu jusqu'à la dernière tranche : aucune commande ne le voit à moitié revenu, `commandes.md` amendement 43 point 61 (c)), nommé `scene.changes.clear` ; la projection suit par ce même ensemble (O(changement)) ; (d) **le document devient propre** : le pas de l'enregistrement est ce pas, l'empreinte gardée des fichiers est celle qui vient d'être lue ; (e) **l'historique n'est plus vidé** : comme toute édition nouvelle, la pile de ce qui peut être refait se vide ; les pas d'avant restent sous ce pas. `history.undo` remet les changements abandonnés (le document redevient modifié), `history.redo` les abandonne de nouveau ; `scene.reload {backup}` remet la copie après une fermeture, un rognage ou un redémarrage | §3.14, §9 |
| 2 | **Ce que voit l'appelant.** Essai à blanc : un travail de fond qui lit le fichier et rend les comptes de la différence (objets ajoutés, retirés, changés ; composants, champs, surcharges), ses `scene.diff.max_entries` premières entrées, la taille de la copie qui sera gardée, `file_changed_since_open` (le fichier n'a plus l'empreinte lue à l'ouverture : on reviendrait à **sa** version, pas à celle de l'ouverture) ; rien n'est écrit, aucune copie. Résultat : pas, révision, comptes, rang de la copie dans la réserve, `file_changed_since_open`, avertissements. Sans changement non enregistré : `unchanged`, aucun pas, aucune copie. Événements : `scene.changed`, `history.changed`, `scene.projected`. Classe `destroy`, `undo = step` (la copie, en plus, pour après une fermeture), `destructiveHint: true` ; sous confirmation par défaut sur la prise locale hors terminal, HTTP et MCP (`commandes.md` §3.9.2, inchangé) ; codes : ceux de `scene.open` pour la relecture, ceux de `persist.*` pour la copie, `scene.document_required` | §9 |
| 3 | **Mémoire, et ce qui reste borné.** Le pas garde les valeurs des deux côtés de ce qui change (§3.14 : un champ changé coûte son ancienne et sa nouvelle valeur ; un objet retiré, tout son contenu) : sa taille est celle des changements abandonnés, pas celle du document. Un pas plus gros que `history.max_bytes` à lui seul est gardé seul et c'est dit (`history.trimmed`) ; s'il sort plus tard de l'historique sous les bornes, la copie de la réserve reste le chemin du retour (`commandes.md` amendement 43, point 64). Chaque fichier copié compte dans `persist.backups_kept` de son propre chemin. La mémoire de la copie est celle d'un enregistrement des mêmes changements (les seules tranches sales), jamais le document entier en tranches. Le temps : celui d'un enregistrement (sérialisation, en tâches) et d'une ouverture (relecture), dans un travail de fond ; dans la frame, les seules tranches de l'édition longue, sous le budget (B6) | §3.14, §3.13 |
| 4 | **Essais**, à `scene-L5` (le pas) et `scene-L7` (la commande) : `changes_clear_undo_gives_same_bytes` (enregistrer après `history.undo` donne les octets d'un enregistrement fait avant l'abandon), `changes_clear_redo_discards_again`, `changes_clear_leaves_document_clean`, `changes_clear_keeps_copy_before_applying` (une copie qui ne s'écrit pas : document inchangé, aucun pas), `changes_clear_copy_reloads_after_close` (fermer, rouvrir, `scene.reload {backup}` rend le document abandonné), `changes_clear_long_is_cut` (10⁵ objets changés : aucune frontière ne dépasse son budget de plus d'un objet), `changes_clear_nothing_unsaved_is_unchanged`, `changes_clear_dry_run_lists_loss` (comptes et `file_changed_since_open`, rien d'écrit) ; ajoutés par le point 6 : `changes_clear_matches_file`, `changes_clear_never_saved_returns_to_empty`, `changes_clear_sharded_copies_dirty_shards_only`, `changes_clear_round_trips` (l'aller-retour de `commandes.md` amendement 43 point 61 (f), sur cette commande) | §12 |
| 5 | **Lots.** `scene-L5` (éditions, annulation ; `src/edit/**`, vide aujourd'hui) code l'édition « revenir au contenu enregistré » : `Edit::RevertTo(DecodedDocument)`, dont `plan` rend l'ensemble de changements tiré de la comparaison enregistrement par enregistrement du point 6 (a) (l'appariement par identité de `scene-L8`, fusionné, pour trouver les objets ; tout ce que l'écrivain écrit, pour les comparer) ; le pas se pousse par `EditCtx::record_step`, qui existe déjà : `scene-L5` n'attend pas `commandes-destruction-annulable` (amendement 22 point 1). `scene-L7` (commandes) déclare `scene.changes.clear` en `destroy`, `undo = step`, un `Entry::Background { effect: Destroy }` avec sa fin appliquée (relecture par `scene-L6` et copie par `JobCtx::keep_copies` dans le travail ; `EditCtx::record_step` et `again()` à la frontière) et ses refus ; il attend `scene-L5`, `scene-L6` et `commandes-destruction-annulable`. `scene-L6` (enregistrement) écrit la sérialisation des seules tranches sales vers un lot de copies, et la lecture d'une copie de rang n par groupes pour `scene.reload {backup}` (point 6 (d)). Aucun fichier de plus | §14 |
| 6 | (**ce que la conformité du 2026-11-30 a trouvé** sur les amendements 20 et 21, commit `aae3663e` ; tout est confirmé par l'architecte, sur le texte et sur le code ; repris en place le même jour) (a) **M7, juste : rien ne prouvait qu'après l'abandon le document égale son fichier.** La différence de `scene.diff` (§3.19, §9) porte sur les objets, composants, champs, surcharges, pistes, métadonnées et réglages ; elle ne couvre ni les commentaires, ni les blocs gardés, ni les champs inconnus, ni la table des conflits, ni la disposition, ni les clés d'ordre. **Règle** : l'édition « revenir au contenu enregistré » (`Edit::RevertTo`) ne s'appuie pas sur la différence sémantique ; elle compare **enregistrement par enregistrement** ce que l'écrivain écrit : pour chaque objet, tout ce qui s'écrit avec lui (nom, parent, clé d'ordre, composants, blocs gardés, champs inconnus, commentaires attachés, surcharges, pistes, métadonnées, `source_key`) ; pour le document, son en-tête, sa disposition, sa table de réglages, ses inclusions, ses variantes, sa table `[[merge_conflict]]`, ses blocs libres et ses commentaires de tête. Un enregistrement qui diffère est remplacé en entier par celui du fichier (ancien et nouveau dans le pas) ; un objet absent du fichier est retiré, un objet absent du document est remis. L'égalité tient donc par construction, et le pas reste à la taille des changements. **Essai** `changes_clear_matches_file` (`scene-L7`, qui a l'édition de `scene-L5` et l'écrivain de `scene-L6` ; de même `changes_clear_never_saved_returns_to_empty`, `changes_clear_sharded_copies_dirty_shards_only` et `changes_clear_round_trips`) : une scène d'essai en tranches avec des commentaires, un bloc d'un type inconnu, un bloc plus récent que le code, une valeur invalide gardée, un champ inconnu, une table de conflits et des clés d'ordre ; une édition touche chacun ; après `scene.changes.clear`, l'écrivain de `scene.save` rend en mémoire les octets de chaque fichier, à l'identique, et l'empreinte du document est celle de l'ouverture du fichier ; un `scene.save` suivant rend `unchanged` sans rien écrire. (b) **M7, document jamais enregistré** : il revient au document vide de `scene.create` (point 1 (b)) ; essai `changes_clear_never_saved_returns_to_empty`. (c) **`scene.reload`** (`commandes.md` amendement 43 point 60 (c) ; M2 de la même conformité) : un fichier qui n'a pas changé depuis l'ouverture ou le dernier enregistrement rend `unchanged`, sans rien toucher, historique compris (DEC-080) ; un fichier changé par un autre outil remplace le document, et l'historique part : c'est l'une des deux exclusions écrites de PIL-9 (l'historique d'un document propre, dont les pas décrivent un état qui n'existe plus) ; l'essai à blanc rend `file_changed_since_open` et le nombre de pas qui partiront ; la commande est marquée destructrice (§9). (d) **M4 de la même conformité** : `scene.reload {document, backup: n}` remet la copie de **rang n du document**, rang compté en **groupes** (`commandes.md` amendement 43 point 61 (d)) : l'état de chaque fichier juste avant le n-ième groupe le plus récent qui en a touché un ; un groupe incomplet rend `backup.unknown_copy` avec le fichier qui manque (accordé en place au §3.13, où « la copie de rang n de chacun de ses fichiers » mêlait des versions de dates différentes). Essai `reload_backup_rank_is_one_moment` (`scene-L6`). (e) **M1, juste** : la colonne « Destructrice ? » du §9 est accordée en place : une édition qui retire ou remplace est marquée, avec un pas pour retour ; une écriture sur un fichier qui existe, avec sa copie ; `scene.close`, `scene.reload`, `scene.projection.remove`, avec leur retour ; et la table « Ce qui n'est pas annulable » du §3.14 devient « Ce qui n'est pas un pas d'édition, et comment on revient » (mineur 1). (f) **Mineur 1, juste** : la phrase de la « Seconde lecture de conformité (`cc0070f`) » au §13 et les mentions de surcharges « non prises en charge » des amendements 15 et 16 sont accordées en place. **Écarté** : rien | §3.13, §3.14, §9, §12, §13 |

**Amendement 21 (2026-11-30, validé par DEC-233 après sa conformité ; DEC-264)** : DEC-264 rétablit « changer le parent d'un objet dans une instance », qu'un amendement d'agent avait retiré (amendement 14 point 4 : « `parent` est gardée mais pas appliquée ») ; et le contrôle des specs du 2026-11-30 a trouvé des essais cités comme preuves que personne ne porte. **Repris en place le 2026-11-30 après sa conformité (point 8) ; points 9 à 12 neufs**, nés de la conformité finale du lot `scene-preuves` (un renommage pendant la session, les indications de chemin périmées, les deux versions d'un bloc trop récent, un bloc en lecture seule qu'une édition remplaçait en silence). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**remplace** l'amendement 14 point 4 pour `parent`, accordé en place ; DEC-264) **Une surcharge `parent` déplace un objet de la composition sous un autre objet de la même instance.** (a) **Forme** : `[[object.override]]` avec `target` (la chaîne des identifiants d'origine de l'objet déplacé, §3.9) et `parent` (la chaîne du nouveau parent, depuis la même instance ; vide : l'instance elle-même, l'objet devient une racine de l'instance). L'identité dérivée de l'objet ne change pas : les références et les surcharges qui le visent le suivent. Sa place parmi ses nouveaux frères suit sa clé `order`, comme partout (§3.4). (b) **Application** : à la résolution, après les ajouts et les retraits d'objets du même niveau, dans l'ordre de force du §3.9 (composition, variante, instance) ; pour une même cible, la surcharge la plus forte l'emporte, et dans un même niveau il n'y en a qu'une (`scene.override.set` remplace). La projection change la relation de parent de l'entité, en O(1) par objet déplacé, plus la mise à jour de la transformation de son sous-arbre. (c) **La place dans le monde** : la surcharge ne porte que le parent ; la transformation locale reste celle de l'objet. `scene.override.set {parent, keep_world: true}` (défaut) pose dans le même pas une surcharge de la transformation locale calculée pour garder la place dans le monde, ce que font les éditeurs 3D quand on change un parent ; `keep_world: false` garde la transformation locale. (d) **Le détachement** applique la surcharge dans la copie, comme les autres. (e) **L'état `Unsupported` disparaît** (code mort, DEC-131) : il ne servait qu'à ce cas ; `OrphanReason` gagne `ParentMissing`, `ParentRemoved` et `ParentOutside`, et `OverrideState` gagne `Cycle` | §3.9, §4, §9 |
| 2 | **Les cas limites, un par un.** (a) **Le nouveau parent n'existe pas** (retiré de la source, ou jamais présent) : la surcharge est **orpheline** (`Orphaned(ParentMissing)`), gardée, listée, annoncée (`scene.overrides_orphaned`) ; l'objet reste sous son parent de la source ; elle se réapplique si le parent revient. (b) **Le nouveau parent est retiré par une surcharge plus forte** : `Orphaned(ParentRemoved)`, même traitement. (c) **Le nouveau parent est différé** : `Deferred`, comme une cible différée ; l'objet attend avec lui, jamais posé en racine. (d) **La cible n'existe plus** ou est retirée : orpheline comme toute surcharge (`TargetMissing`, `TargetRemoved`). (e) **Un cycle** (le nouveau parent est l'objet lui-même ou un objet sous lui, en comptant les autres surcharges `parent` déjà appliquées) : la commande le refuse (`scene.override_parent_cycle`, avec la chaîne) ; un cycle venu d'un changement de la source ou d'un fichier écrit à la main n'applique pas la surcharge qui le fermerait (la dernière dans l'ordre d'application), gardée en état `Cycle`, listée et annoncée par `scene.overrides_not_applied` ; les autres s'appliquent. (f) **Le nouveau parent n'est pas un objet de la composition de l'instance** (dans une autre instance, un objet du document hôte, ou un objet que le document hôte a ajouté sous l'instance, qui n'a pas de chaîne d'origine : point 8 (a)) : la commande le refuse (`scene.override_parent_outside`, avec en `hint_command` le détachement ou l'ajout d'un objet) ; lu dans un fichier : `Orphaned(ParentOutside)`, gardée, listée. Sortir un objet d'une instance n'est pas une surcharge : c'est détacher, ou déplacer un objet ajouté par l'instance (un objet du document, édition ordinaire). (g) **Une instance imbriquée** : la cible et le parent s'écrivent en chaîne depuis l'instance qui porte la surcharge ; un objet d'une instance imbriquée peut passer sous un objet de la composition extérieure, et inversement, tant que les deux sont des objets de composition dans la résolution de cette instance, chacun nommé par sa chaîne d'origine (jamais un objet ajouté par le document hôte, point (f)) | §3.9, §9 |
| 3 | **Essais** (`tests/compose.rs`) : `override_parent_moves_object_in_instance` (l'objet est sous le nouveau parent dans la résolution et dans le monde, identité inchangée), `override_parent_missing_is_orphaned_then_returns`, `override_parent_deferred_waits`, `override_parent_cycle_refused_and_kept_unapplied`, `override_parent_outside_refused_and_kept_orphaned`, `override_parent_keeps_world_placement` (même transformation dans le monde à 10⁻⁶ près avec `keep_world`), `override_parent_detach_applies`, `override_parent_round_trips` (aller-retour du fichier, octet pour octet), `override_parent_undo` (un pas : surcharge de parent et de transformation défaites ensemble) ; ajoutés par le point 8 : `override_parent_removed_by_stronger_is_orphaned`, `override_parent_nested_instance`, `override_parent_to_host_added_object_refused`, `override_parent_detach_drops_unapplied`, `override_parent_singular_transform_refused`, `override_parent_remove_keeps_world`, `override_parent_cycle_order_is_deterministic` (les mêmes surcharges écrites dans deux ordres du fichier : la même est laissée en `Cycle`), `override_parent_moves_only_its_subtree` (seul le sous-arbre déplacé est reprojeté) | §12 |
| 4 | **Lot** : **`scene-L5`** (éditions, annulation ; DEC-264 le nomme), avec, par exception, les lignes de la résolution qui appliquent `parent` dans `src/compose/overrides.rs` et `src/compose/resolve.rs`, et celles du détachement dans `src/compose/detach.rs` (`scene-L3`, fusionné, tenait ces fichiers) ; la commande `scene.override.set {parent, keep_world}`, `scene.override.remove {keep_world}`, leurs refus et le réglage `scene.override.keep_world_default` sont à `scene-L7`. Les essais vont dans `tests/compose.rs`, qu'a écrit aussi le lot `scene-preuves`, fusionné (`981d28e1`, amendement 22 point 6) : aucune attente. Critère de fin de `scene-L5` complété : les dix-sept essais du point 3 | §14 |
| 5 | (contrôle des specs : **des essais cités comme preuves que personne ne porte**) Chaque essai cité au §11 (défauts évités) ou au §12 est maintenant porté par un lot, dont le critère de fin le **nomme** (une ligne de `docs/plan/P1-lots.md` à compléter par l'agent qui conduit) : (a) `save_unchanged_writes_nothing` (D16 : un enregistrement d'un document propre n'écrit aucun octet, aucune copie) : **`scene-L6`** ; (b) `idle_scene_costs_nothing` (D16 : compteurs du module à zéro sur 10⁴ frames, documents ouverts ou non) : **`scene-L7`**, le module branché, seul propriétaire de cet essai ; `scene-L4` porte un essai à lui, `idle_projection_costs_nothing` (les compteurs de la projection à zéro sur 10⁴ frames), dans son propre fichier d'essais (point 8 (e) : un essai, un propriétaire) ; à ne pas confondre avec `idle_scene_allocates_nothing` (C-2, aucune allocation), qui reste où il est ; (c) `open_never_blocks_boundary` (`STR-F4` : aucune frontière ne dépasse son budget pendant une ouverture, même `at_once`) : **`scene-L4`** ; (d) `every_object_has_identity_in_world` (`OBJ-F31` : chaque objet projeté porte sa `StableIdentity`) : **`scene-L4`** ; la forme cuite le reprend en **P4**, dans le design des assets ; (e) `at_once_stops_only_its_track` (déjà à la liste du §12) : **`scene-L4`** ; la table des défauts citait « `at_once` », qui est un mode de chargement et pas un essai : la ligne D15 nomme maintenant l'essai (accordé en place) ; (f) `history_trim_is_announced` est à **`scene-L5`** (groupe « annulation et clients ») et `unload_touches_only_its_entities` à **`scene-L4`** (groupe « projection ») : leurs critères de fin ne nommaient que le groupe ; ils nomment désormais l'essai | §11, §12, §14 |
| 6 | (les essais écrits par le lot `scene-preuves`) **Les noms du design et du code sont les mêmes** : `rename_keeps_links` (`tests/compose.rs`), `default_change_does_not_change_documents` (`tests/identity.rs`), `move_keeps_file` (`tests/format.rs`), `newer_block_opens_rest` et `format_too_new_is_refused_cleanly` (`tests/migrate.rs`), ces deux derniers par renommage de `a_block_too_new_is_kept_and_the_rest_is_read` et `a_format_too_new_is_refused_properly`. Aucun nom du design ne change. Lot : `scene-preuves` | §11, §12 |
| 7 | (contrôle des specs, faible) Deux phrases de récit qui disaient le design `SOUMIS` ou « pas validé », écrites avant sa validation du 2026-11-19 (DEC-225), sont retirées en place : celle du début de la « Préparation de la validation » au §13, et celle qui ouvre le §15. Ni une ligne `Statut` ni le bloc « Validation » ne sont touchés. Les autres mentions de `SOUMIS` restent : elles sont datées dans le titre de leur passe et disent l'état d'alors (en-tête « Date », « Passe de cohérence », deux passes de la seconde et de la troisième lecture) | §13, §15 |
| 8 | (**ce que la conformité du 2026-11-30 a trouvé** sur cet amendement, commit `aae3663e` : M8 et les mineurs 2 et 3 ; tout est confirmé par l'architecte ; repris en place le même jour) (a) **M8, l'objet que le document hôte a ajouté sous l'instance** (les cas (f) et (g) se contredisaient) : **tranché, refusé**. Un tel objet est un objet du document hôte (amendement 14 point 4) : il n'a pas de chaîne d'origine, et une surcharge nomme ses objets par leur chaîne d'origine depuis l'instance. La commande rend `scene.override_parent_outside`, avec en `hint_command` le déplacement de l'objet ajouté (une édition ordinaire) ou le détachement ; lu dans un fichier : `Orphaned(ParentOutside)`, gardée, listée. C'est aussi la pratique des éditeurs 3D, où les enfants d'une instance ne passent pas sous un objet ajouté sans détacher. Points 2 (f) et (g) accordés en place. Essai `override_parent_to_host_added_object_refused`. (b) **Mineur 2, la place dans le monde** : `keep_world` sous un nouveau parent dont la transformation dans le monde ne s'inverse pas (une échelle nulle) est refusé (`scene.parent_transform_singular`, avec `keep_world: false` en `hint_command`), jamais une transformation fausse. `scene.override.remove` d'une surcharge `parent` prend aussi `keep_world` : vrai, il recalcule dans le même pas la surcharge de transformation qui garde la place dans le monde sous le parent de la source, et la retire si elle redevient la transformation propre de l'objet (aucune surcharge laissée pour rien) ; faux, il laisse la surcharge de transformation telle quelle. Le défaut de `keep_world` (pose et retrait) est le réglage `scene.override.keep_world_default` (booléen, vrai, `reasoning` : ce que font les éditeurs 3D ; portées utilisateur, projet, session ; prochain appel ; accordé en place au §9), pas une valeur en dur (DEC-236). Essais `override_parent_singular_transform_refused`, `override_parent_remove_keeps_world`. (c) **Mineur 2, l'ordre d'application** : pour les surcharges `parent`, l'ordre est celui de la force (composition, variante, instance), puis, dans un même niveau, l'identité dérivée de la cible, croissante (son `StableId` de 128 bits) ; jamais l'ordre du fichier. La surcharge qui fermerait un cycle est la dernière dans cet ordre ; essai `override_parent_cycle_order_is_deterministic`. (d) **Mineur 2, ce qui est recalculé** : un changement d'une surcharge `parent` résout de nouveau l'instance qui la porte, comme toute surcharge, et ne reprojette que l'objet déplacé et son sous-arbre (la relation de parent en O(1), les transformations du sous-arbre par la propagation du monde) ; rien d'autre n'est touché. Essai `override_parent_moves_only_its_subtree`. (e) **M8, le détachement** : une surcharge `parent` en `Cycle` ou orpheline (`ParentMissing`, `ParentRemoved`, `ParentOutside`) n'est pas appliquée dans la résolution, donc la copie montre l'objet sous le parent de la source ; elle est abandonnée et annoncée avec les autres (`DetachPlan::dropped_overrides()`, remarque `scene.detach_dropped_overrides`), et l'annulation la remet : la règle des amendements 16 points 7 et 12. Un parent `Deferred` fait refuser le détachement (`scene.detach_deferred`, inchangé). Essai `override_parent_detach_drops_unapplied`. (f) **M8, les essais manquants** : `override_parent_removed_by_stronger_is_orphaned` (cas (b)) et `override_parent_nested_instance` (cas (g)) ajoutés au point 3. (g) **Mineur 3** : `scene-L5` attend la fusion de `scene-preuves`, qui écrit aussi `tests/compose.rs` (point 4) ; `idle_scene_costs_nothing` a un seul propriétaire, `scene-L7`, et `scene-L4` porte `idle_projection_costs_nothing` (point 5 (b)). **Écarté** : rien | §3.9, §9, §12, §14 |
| 9 | (conformité finale du lot `scene-preuves`, 2026-11-30 ; **précise** le §3.10 et EX-29 ; vérifié sur le code) **Un renommage pendant la session ne casse aucun lien.** Le défaut : l'index des documents est bâti une fois ; `DocumentIndex::resolve` (`crates/t3dd_scene/src/index/resolve.rs`) rend le chemin indexé d'une identité sans vérifier que le fichier existe encore ni qu'il porte cette identité : un fichier renommé ou déplacé après la construction de l'index donne l'ancien chemin. **Règle** : le chargeur lit l'en-tête de chaque fichier qu'il ouvre (il le fait déjà) et vérifie qu'il porte l'identité attendue ; un fichier absent ou d'une autre identité marque l'entrée de l'index périmée, et la tâche de service relit les en-têtes sous `scene.index.roots` (un travail de fond, jamais dans la frame, sans lire les objets) avant un seul nouvel essai ; toujours introuvable : `scene.document_not_found`, comme aujourd'hui. Rien ne coûte quand rien n'a bougé. **Essai** `rename_during_session_keeps_links` (ouvrir A, renommer puis déplacer dans un autre dossier le document B que A instancie et inclut, ouvrir un document C lié à B : chaque lien se résout vers le nouveau chemin, jamais vers l'ancien, jamais vers un autre fichier). **Lot** : **`scene-L4`** (le chargeur), avec, par exception, les seules lignes de `src/index/resolve.rs` qui marquent une entrée périmée et la relisent (`scene-L2`, fusionné, tenait ce fichier) | §3.10, §12, §14 |
| 10 | (même conformité ; **précise** le §3.10, le §3.13 et EX-29) **Les indications de chemin périmées sont rafraîchies, et un essai le prouve.** Un lien dont l'indication de chemin ne désigne plus le fichier trouvé par l'index marque la tranche qui le porte : le prochain enregistrement qui écrit le document écrit cette tranche avec le chemin à jour ; un enregistrement d'un document propre n'écrit toujours rien (D16, `save_unchanged_writes_nothing`). **Essai** `stale_path_hints_refreshed_on_save` (B déplacé ; A ouvert, lié à B ; une édition de A puis `scene.save` : le fichier de A porte le nouveau chemin ; sans édition, `scene.save` rend `unchanged`). **Lot** : **`scene-L6`** | §3.10, §3.13, §12, §14 |
| 11 | (même conformité ; **précise** le §9) **`scene.type_version_too_new` porte les deux versions** : le type, la version lue dans le fichier, la version du code, le fichier et la ligne (accordé en place au §9, où la ligne disait « idem »). **Essai** `newer_block_reports_both_versions`. **Lot** : **`scene-L7`** (les signalements) | §9, §12, §14 |
| 12 | (même conformité ; **tranche** la contradiction entre l'amendement 11 point 1 et le §3.5) **Un bloc gardé en lecture seule n'est jamais remplacé en silence : l'édition est refusée.** L'amendement 11 point 1 (remplacer par commande la valeur d'un composant retire les blocs gardés du même nom) vaut pour un bloc gardé à cause d'une valeur invalide (`scene.value_invalid`) et pour les champs inconnus rangés dans l'ancienne valeur. Un bloc gardé **en lecture seule** (§3.5 : plus récent que le code, ou plus ancien sans pas de migration) fait refuser `scene.component.set`, `scene.component.add` et `scene.component.remove` sur ce type de cet objet : `scene.component_read_only`, avec la raison, la version lue et celle du code. Refuser plutôt que dire et garder : écrire notre valeur laisserait deux versions d'un même composant sur l'objet, et l'enregistrement suivant perdrait sans un mot la donnée d'un coéquipier qui a un moteur plus récent ; le §3.5 promet ce bloc « en lecture seule ». Retirer l'objet entier (`scene.object.destroy`) reste permis, explicite et annulable : son plan nomme les blocs en lecture seule qui partent avec lui. **Essais** `edit_refused_on_newer_block`, `edit_refused_on_block_without_migration`, `destroy_lists_read_only_blocks`. **Lot** : **`scene-L5`** (le plan des éditions) ; le code d'erreur, déclaré par `scene-L7` | §3.5, §3.14, §9, §12, §14 |

**Amendement 22 (2026-11-30, validé par DEC-233 et DEC-270 après sa conformité)** : ce que la seconde conformité des amendements 20 et 21 (avec `commandes.md` amendement 43 points 60 à 66, `frame.md` 23, `gpu.md` 12 et `workspace.md` 30 et 32 ; au commit `dbe66d76` : 0 bloquant, 10 majeurs, 15 mineurs) fait corriger dans ce design, et ce que la réponse du mainteneur à la question 11 de `commandes.md` (DEC-270 : une action qui ne peut pas s'annuler est permise, avec un avertissement et un accord ; quand garder de quoi revenir coûte peu, le moteur le garde) demande à la scène. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**N1, juste**, vérifié au code de `t3dd_command` : une `Entry::Destroy` ne tourne qu'à la frontière ou seule dans un travail, `jobs.rs:1559` ; le chemin « travail de fond, puis fin à la frontière » est `Entry::Background { effect: Destroy }` avec `applied_at_boundary`, dont la fin reçoit un `EditCtx`, `decl.rs:311` ; **corrige en place** l'amendement 20 points 1 (b), (c) et 5) **`scene.changes.clear` passe par le chemin que le registre a déjà.** Son travail de fond relit le fichier, compare et garde la copie par `JobCtx::keep_copies` (`commandes.md` amendement 43 point 68 (c)) ; sa fin, à la frontière de la piste d'édition, pousse le pas par `EditCtx::record_step` et continue en tranches par `EditCtx::again()`. Le document est tenu par l'état « en cours d'édition » du module, de l'acceptation à la dernière tranche (§3.14 ; `commandes.md` amendement 43 point 68 (d) (1)). `scene-L5` n'attend plus `commandes-destruction-annulable` : `EditCtx::record_step` existe déjà | §3.14, §14 ; amendement 20 points 1 et 5 |
| 2 | (**N5, juste** : sans `backup`, `scene.reload` ne remplace le document que si un autre outil a réécrit le fichier ; la version en mémoire, celle d'avant ce changement, n'est alors ni le fichier ni dans la réserve, qui ne garde que ce que nos écritures remplacent ; `scene.close` de même ; **accordé en place** au §3.13, au §3.14 et aux deux lignes du §9 ; DEC-270 : le retour coûte peu, il est donné) **`scene.reload` et `scene.close` gardent la version qu'ils lâchent.** (a) **`scene.reload`** : son travail de fond relit déjà chaque fichier et compare son empreinte à celle gardée ; pour chaque fichier dont l'empreinte a changé, il sérialise par l'écrivain de `scene.save` la tranche correspondante du document en mémoire et la garde, en un seul lot (`JobCtx::keep_copies`, origine `discarded`, un groupe), **avant** que le nœud S4 remplace le document ; si la copie ne s'écrit pas, rien n'est remplacé (codes `persist.*`). Résultat : `way_back`, l'appel `scene.reload {document, backup: n}` qui remet la version lâchée. (b) **`scene.close`** d'un document ouvert en édition qui a des fichiers : un travail de fond lit d'abord les **données** de chaque fichier (taille et date de modification, par `StorageReads::facts` du stockage commun, `commandes.md` amendement 43 point 71 (a) ; point 9), sans en lire les octets, et les compare à celles que le module garde depuis l'ouverture ou le dernier enregistrement (16 octets par fichier, à côté de l'empreinte) ; un fichier dont les données ont bougé, **ou dont la date n'est pas plus ancienne que le moment où elles ont été gardées** (la règle de git pour les entrées « racily clean » : deux écritures dans le même grain de date ne se distinguent pas par la date, https://git-scm.com/docs/racy-git, lu le 2026-11-30), est relu et son empreinte comparée ; pour un fichier réécrit, sa tranche en mémoire est gardée comme en (a) ; puis la fin, à la frontière, ferme le document. Si la copie ne s'écrit pas, le document reste ouvert et la commande échoue. Résultat : `way_back`, `scene.open {path}` et, quand une copie a été gardée, `scene.reload {backup: n}`. Une scène chargée en jeu ne garde pas de document (§3.12) : rien à copier, la fermeture reste ce qu'elle est. (c) **La forme** : les deux sont des `control` de piste avec un travail de fond et une fin appliquée à la frontière (`commandes.md` amendement 43 point 68 (e)), marquées destructrices, `undone_by = result`. (d) **Coût** : `scene.reload` : la sérialisation des seules tranches réécrites par un autre outil (rien quand le fichier n'a pas changé, puisqu'elle rend alors `unchanged`) ; `scene.close` : une lecture de données par fichier du document, dans un travail de fond (de l'ordre de la microseconde par fichier ; `[à mesurer : bench/scene-document]`), un aller-retour de travail de plus avant la réponse (une ou deux frontières), rien dans la frame ; les octets ne sont lus que pour un fichier qui a bougé. (e) **Essais** (`scene-L7`) : `reload_keeps_the_version_another_tool_replaced` (un autre outil réécrit une tranche ; `scene.reload` ; `scene.reload {backup: 1}` rend la version d'avant, octet pour octet), `close_keeps_the_version_another_tool_replaced`, `close_of_untouched_files_reads_no_bytes` (aucun octet lu quand aucune donnée n'a bougé), `close_racy_file_is_hashed` (une réécriture dans le même grain de date, même taille : vue par l'empreinte), `close_copy_failure_keeps_the_document_open` | §3.13, §3.14, §9, §12 |
| 3 | (**le point `engine.stop` de la seconde conformité** ; `commandes.md` amendement 43 point 72 (d) ; DEC-270) **L'arrêt du moteur ne perd pas les changements non enregistrés.** `module.disable scene` est refusé tant qu'un document a des changements non enregistrés (« Pris mais éteint ») ; l'arrêt du moteur, lui, ne peut pas être refusé par un module, et les perdait. **Ce que fait la scène** : avant son arrêt, à la demande de la façade, un travail de fond du module garde, pour chaque document modifié, ses tranches sales (le document entier pour un document jamais enregistré, sous le chemin de l'amendement 20 point 1 (b)) en copie d'origine `discarded`, un groupe par document, par le même écrivain que `scene.changes.clear` ; il rend la liste des documents et le rang de chaque copie, que le résultat de `engine.stop` porte et que le journal écrit au niveau `warn` ; après la réouverture, `scene.reload {document, backup: 1}` remet le travail. Une copie qui ne s'écrit pas est rendue à la façade, qui refuse l'arrêt (`engine.unsaved_not_kept`) ; `engine.stop {discard_unsaved: true}`, seule voie qui perd ce travail, est marquée `no_way_back(loses_work)` : l'accord d'une personne d'abord (`commandes.md` §3.9.2). **Ce que la scène offre à la façade** : `RunningModule::keep_unsaved` du module `scene`, qui rend son état possédé comme `Box<dyn UnsavedKeeper>` (`core.md` amendement 25 point 270 ; point 9 ; `None` quand rien n'est modifié : aucun coût). **Demande à `core.md`** (à verser par l'agent qui conduit) : l'étape de l'arrêt qui appelle ce travail chez chaque module qui en offre un, avant d'arrêter les modules, dans la borne `engine.stop.user_files_budget_ms` (`core.md` amendement 25 point 21), l'argument `discard_unsaved`, le code `engine.unsaved_not_kept`. **Coût** : rien quand aucun document n'est modifié ; sinon un enregistrement des tranches sales, à l'arrêt seulement. **Essais** (`scene-L7`, côté module) : `unsaved_changes_kept_at_stop_reload_after` (deux documents modifiés, dont un jamais enregistré ; le travail d'arrêt ; un hôte neuf rouvre et `scene.reload {backup: 1}` rend chaque document modifié, octet pour octet), `nothing_unsaved_offers_no_stop_job` ; côté façade, ceux que `core.md` nommera | §3.13, §9 |
| 4 | (**mineur 1, juste**) « C'est la seule commande `destroy` de P1 » (§3.14) et « la seule commande `destroy` de P1 » (en-tête de l'amendement 20) : `frame.md` (P1) a `frame.pairing.destroy` et `frame.rollback.restore` ; « de ce design », accordé en place | §3.14, §15 |
| 5 | (**N3, juste**, `commandes.md` amendement 43 point 70) **Le rang d'une copie de document se compte par groupes rangés par leur ordre**, qui survit au redémarrage (l'identité du lot et une horloge hybride) : le §3.13 et l'amendement 20 point 6 (d) renvoient au point 61 (d) de `commandes.md`, qui renvoie maintenant au point 70 ; aucun texte de ce design ne change. `scene-L6` lit les copies d'un document par l'ordre de leur groupe. Essai de plus à `scene-L6` : `reload_backup_rank_survives_a_restart` (trois enregistrements dans deux sessions, les deux premiers d'une tranche différente : le rang 2 est l'état d'un seul moment) | §3.13 |
| 6 | (**mineur 2, juste**) `scene-preuves` est fusionné (`981d28e1`, avant `dbe66d76`) : l'amendement 21 point 4 ne dit plus « ouvert » ni « attend la fusion », accordé en place | §14 ; amendement 21 point 4 |
| 7 | **Les lots, dans leur forme finale** (lignes de `docs/plan/P1-lots.md` à compléter par l'agent qui conduit). **`scene-L4`** : inchangé par cet amendement. **`scene-L5`** (`src/edit/**`, `tests/edit.rs` ; par exception les lignes de `src/compose/overrides.rs`, `resolve.rs`, `detach.rs` et `tests/compose.rs` de l'amendement 21 point 4) : l'édition `Edit::RevertTo` ; **dépendances** : `scene-L2`, `scene-L4`, `commandes-L1`, inchangées : il n'attend pas `commandes-destruction-annulable` (point 1). **`scene-L6`** (`src/save/**`, `tests/save.rs`) : la sérialisation des seules tranches sales, des seules tranches réécrites par un autre outil (point 2) et des tranches sales à l'arrêt (point 3), toutes vers un lot de copies ; la lecture d'une copie de rang n par groupes et par leur ordre ; **dépendances** : ses dépendances d'aujourd'hui, plus `commandes-destruction-annulable` (le nom et l'ordre des groupes, `keep_copies`) ; **critère de fin complété** : `reload_backup_rank_is_one_moment`, `reload_backup_rank_survives_a_restart`, `stale_path_hints_refreshed_on_save`, `save_unchanged_writes_nothing`. **`scene-L7`** (ses fichiers d'aujourd'hui, dont `src/commands/**`, `src/module.rs`, `tests/end_to_end.rs`) : `scene.changes.clear` (point 1), `scene.reload` et `scene.close` (point 2 : les données gardées par fichier, le travail de fond, la copie, `undone_by = result`), le travail d'arrêt `keep_unsaved` (point 3), la colonne « Destructrice ? » déclarée (`way_back` de chaque commande du §9) ; **dépendances** : `scene-L5`, `scene-L6`, `commandes-destruction-annulable`, plus celles d'aujourd'hui ; **critère de fin complété** : les essais du point 2 (e), ceux du point 3, ceux de l'amendement 20 point 4, et `changes_clear_round_trips`. L'étape de la façade qui appelle `keep_unsaved` est au lot que `core.md` nommera en versant la demande du point 3 | §14 |
| 8 | (**ce que la seconde conformité a trouvé** pour ce design : N1, N3, N5, mineurs 1 et 2, et le point `engine.stop` ; **chaque constat vérifié** par l'architecte sur le texte et, pour N1 et N3, sur le code de `t3dd_command`) N1 juste : point 1. N3 juste : point 5 (la correction est dans `commandes.md`). N5 juste : point 2 ; des deux voies proposées (garder la version, ou nommer les deux cas parmi les commandes sans retour), la première est prise : DEC-270 demande de garder quand cela coûte peu. Mineurs 1 et 2 justes : points 4 et 6. `engine.stop` : point 3. **Écarté** : rien. **Aucune promesse validée n'est retirée** : `scene.close` et `scene.reload` font ce qu'ils faisaient, et gardent en plus la seule version qui restait | §3.13, §3.14, §9, §14 |
| 9 | (**troisième conformité du 2026-11-30**, mineurs 5 et 6, justes) (a) **m5** : `scene.close` lit la taille et la date d'un fichier par le stockage commun, `StorageReads::facts(path) -> FileFacts { len, modified: Option<u64> }` (`commandes.md` amendement 43 point 71 (a), au lot `commandes-destruction-annulable`), jamais par le système de fichiers en direct : la même règle sur toute plateforme et sous le stockage de l'export web. **Là où le stockage ne donne pas de date fiable** (`modified: None`, DEC-148), le travail relit l'empreinte de chaque fichier : correct, plus cher (les octets lus), et dit par le résultat (`compared_by: "hash"`) ; essai `close_without_reliable_dates_compares_hashes`. (b) **m6** : `JobStep` est une énumération du registre (`decl.rs`), pas un trait ; **le gardien de l'arrêt est un trait du contrat des modules** de `core.md` (amendement 25 point 270), pas un type de la scène, puisque la façade ne connaît aucun type d'un module : `pub trait UnsavedKeeper: Send { fn step(&mut self, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError>; fn kept(&self) -> &[KeptCopy]; }`, `pub struct KeptCopy { pub document: String, pub backup_rank: u32 }`, offert par la méthode fournie `RunningModule::keep_unsaved(&self) -> Option<Box<dyn UnsavedKeeper>>` (défaut `None`). La scène y implémente son état possédé (les tranches sales à écrire, prises par copie des pages comme l'instantané de `scene.save`, §3.13), que la façade fait avancer dans un travail de fond jusqu'à `JobStep::Done`, et rend `None` quand rien n'est modifié. Le `Box` et les noms des documents ne sont faits qu'à l'arrêt, hors de toute image : aucune allocation sur un chemin chaud. **La borne** : si la copie n'a pas fini à `engine.stop.user_files_budget_ms`, l'arrêt est **refusé** comme pour une copie qui échoue (`engine.unsaved_not_kept`, avec les documents) : le moteur continue, rien n'est perdu ; le lot de copies, coupé, se termine ou revient par le mécanisme commun (`commandes.md` §3.4.1) ; la personne rappelle `engine.stop`, enregistre, ou choisit `discard_unsaved` sous son accord. Essai `stop_refused_when_the_copy_overruns_its_budget` (côté façade, au lot que `core.md` nommera) | §3.13, §4 |
| 10 | (**ce que `core.md` amendement 25 point 270 renvoie à ce design**, vérifié sur `core.md` à `f03df2c5` : le trait `UnsavedKeeper`, `KeptCopy` et `RunningModule::keep_unsaved` y sont écrits tels que cités) Les points 3 et 9 (b) sont accordés en place : le gardien de l'arrêt est le trait du contrat des modules, que la scène implémente ; l'esquisse `SceneModule::keep_unsaved` d'abord écrite ici disparaît. Aucun défaut vu : le `Box<dyn UnsavedKeeper>` et les `String` de `KeptCopy` ne sont faits qu'à l'arrêt du moteur, une fois, hors de l'image. L'essai côté façade est celui du lot que `core.md` nomme (`arret-garde-travail`) | §3.13, §4 |
| 11 | (**ce que `core.md` amendement 25 points 271, 273 et 274 demandent** ; le point 274 né de la relecture de ce design : un document ouvert dans une autre piste d'édition se modifie pendant le nœud S3 de la piste principale, et `keep_unsaved(&self)` ne peut pas lire les pages d'un document d'une autre piste) **La scène dit son travail non enregistré, et ferme ses modifications sans course.** (a) **Le compte** : le module tient, hors de tout monde, un compte atomique des documents modifiés (`unsaved`) et un drapeau (`closed`). `RunningModule::unsaved_work(&self)` rend `Some("scene.save")` si le compte n'est pas nul, `None` sinon : une lecture, sans allocation. Le compte avance quand un document **propre devient modifié** et recule quand il redevient propre (un enregistrement, une annulation jusqu'au pas enregistré, `scene.changes.clear`, une fermeture). (b) **Fermer** : `RunningModule::close_edits(&self)` lève `closed`, passe une barrière `SeqCst`, puis lit le compte (`core.md` point 274 (c)) ; `stop_refused(&mut self)` baisse `closed`. **Côté commande**, au passage d'image de la piste d'édition du document (ou au nœud S4 de son lot) : une modification qui ferait passer un document de propre à modifié avance d'abord le compte, passe une barrière `SeqCst`, puis lit `closed` ; levé, elle recule le compte et rend `module.stop_underway` sans rien modifier. Une modification d'un document déjà modifié lit seulement `closed`. Au moins l'un des deux voit l'autre (la preuve est au point 274 (c)) : aucune modification, dans aucune piste, ne passe après une fermeture que l'hôte a crue propre. Les commandes refusées par leur nom, et celles qui restent permises, sont au §9 (« Fermées pendant un arrêt »). (c) **Le gardien de l'arrêt** : `keep_unsaved(&self)` ferme (b), puis dépose, pour **chaque piste d'édition qui tient un document ouvert, modifié ou non** (point 12, M-A), une demande d'instantané dans la boîte du module du monde de cette piste, portant le numéro de l'arrêt, et lève la demande de service de cette piste par `TrackServiceHandle::request(track, ServiceDemand::MODULE_WORK)` (`frame.md` amendement 25 ; la scène garde la poignée depuis le premier nœud S4 qui installe un document) ; il rend un gardien (`Box<dyn UnsavedKeeper>`, `core.md` point 270) dont `step` dort jusqu'à ce que chaque instantané soit livré (une piste retirée avant d'avoir servi, dont les documents ont donc tous été fermés propres, compte comme servie pour le gardien), puis écrit les copies (`JobCtx::keep_copies`, origine `discarded`, un groupe par document). **L'instantané** est pris par le nœud S4 du lot de service de cette piste, qui tient son monde en exclusif : la copie des pages sales, comme l'étape 2 de `scene.save` (§3.13) ; une piste en pause ou endormie fait jouer un lot de service pour cela ; une piste qui ne sert pas dans la borne fait refuser l'arrêt (`engine.unsaved_not_kept`, avec ses documents), comme une copie qui échoue. Rien ne remplace ce qui était écrit aux points 3 et 9 (b), qui se lisent avec ce point. (d) **Coût** : deux atomiques pour le module ; une barrière au seul passage propre → modifié d'un document ; une lecture `Relaxed` par commande qui modifie ; rien dans une image qui ne modifie rien, rien au repos ; à l'arrêt, un instantané par piste qui tient du travail. (e) **Essais** (`scene-L7`) : `scene_says_its_unsaved_work` (compte suivi par les passages propre ↔ modifié, dont un document jamais enregistré), `scene_edits_refused_while_its_keeper_is_taken` (chaque commande du §9 « Fermées pendant un arrêt » rend `module.stop_underway` ; `scene.save` passe ; après `stop_refused`, la même modification passe), `edit_on_another_track_never_slips_past_the_stop` (un document ouvert dans une seconde piste dont les lots tournent : une extinction de `scene` pendant des éditions répétées, dans chaque ordre forcé : soit l'extinction est refusée, soit l'édition rend `module.stop_underway`, jamais une édition faite puis le module arrêté), `keeper_snapshots_every_edit_track` (deux documents modifiés dans deux pistes, dont une en pause : les deux copies écrites, octet pour octet). **Lot `scene-L7`, complété** : le compte, le drapeau, `unsaved_work`, `close_edits`, `stop_refused`, `keep_unsaved` et ses demandes d'instantané servies au nœud S4, le refus `module.stop_underway` sur les commandes listées ; **dépendance en plus** : `arret-garde-travail` (le contrat `close_edits`, `core.md` point 274) ; critère de fin complété par les quatre essais | §3.15, §9, §14 ; « Pris mais éteint » |
| 12 | (**ce que la relecture du point 11 a trouvé**, avec `core.md` amendement 25 point 274 : 0 bloquant, 2 majeurs, 4 mineurs, et deux réserves ; `core.md` point 275 et `frame.md` amendement 25 en tiennent la part commune ; corrigé en place au point 11 (c)) (a) **M-A, juste** : le gardien envoie une demande d'instantané à chaque piste d'édition qui tient un document ouvert, modifié ou non ; une modification qui a passé sa lecture du drapeau avant la fermeture est prise par l'instantané de sa piste, toute modification après le nœud S4 qui sert la demande voit le drapeau levé et refuse (la preuve, `core.md` point 275) ; l'instantané d'un document propre ne copie rien ; un document fermé entre le dépôt et le nœud S4 était propre (`scene.close` est refusée pour un document modifié) : sa demande est servie comme faite, sans copie. Essai `edit_racing_the_close_is_in_its_track_snapshot` (faute posée : la demande aux seules pistes vues modifiées). (b) **M-B, juste** : la poignée qui fait servir une piste en pause ou endormie est `TrackServiceHandle::request` (`frame.md` amendement 25) ; `scene-L7` dépend en plus de `frame-service-par-piste`. (c) **Réserve : quand un document devient propre.** Ce design le dit au §3.13, étape 5 : « révision enregistrée, document propre si aucune édition n'a eu lieu entre-temps », **après** l'étape 4 (« un seul `PersistCtx::replace_files` … ; la commande ne répond qu'après ») : le document n'est propre, et le compte ne recule, **qu'après l'écriture réussie** des fichiers, jamais à l'instantané. Un enregistrement en cours au moment de l'arrêt laisse le document modifié : le gardien le copie quand même ; un enregistrement qui échoue le laisse modifié. Rien n'est perdu. (d) **Réserve : `scene.reload` et `scene.close` pendant la copie.** Elles restent permises parce qu'elles ne touchent qu'un document propre (§3.13 : refusées avec `scene.unsaved_changes` s'il a des changements non enregistrés) : elles ne peuvent faire perdre aucun travail non enregistré ; la version qu'elles lâchent quand un autre outil a réécrit le fichier est gardée (point 2). **Une exception** : `scene.reload {backup: n}` remet une copie dans le document ouvert, qui devient alors modifié (« un `scene.save` l'écrit ensuite », §3.13) : c'est un passage de propre à modifié ; elle passe donc la barrière du point 11 (b), et rend `module.stop_underway` pendant la fermeture ; elle est ajoutée à la liste du §9 « Fermées pendant un arrêt », accordée en place. (e) **n1** : un document créé par `scene.create` est propre jusqu'à sa première modification (le document vide que `scene.create` donne, amendement 20 point 1 (b)) ; `scene.create` reste permise pendant la fermeture ; sa première modification est un passage de propre à modifié, refusé pendant la fermeture. (f) **n2** : une commande qui ferait passer plusieurs documents de propre à modifié (`history.undo` d'un groupe, `scene.override.apply` sur plusieurs documents) avance le compte pour chacun, passe une seule barrière, lit le drapeau une fois, et, levé, recule tous ses ajouts sans rien modifier. (g) **n3** : un arrêt refusé rend caduques les demandes d'instantané encore déposées : chacune porte le numéro de l'arrêt, que `stop_refused` avance ; un nœud S4 qui lit une demande d'un numéro passé l'ignore. **Essais en plus** (`scene-L7`) : `edit_racing_the_close_is_in_its_track_snapshot`, `reload_backup_refused_while_closed`, `a_failed_save_leaves_the_document_modified`, `a_stale_snapshot_request_is_ignored` | §3.13, §9, §14 |

**Amendement 23 (2026-12-06 ; écrit par l'architecte d'après l'audit OpenCode du 2026-12-05 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243) ; repris le 2026-12-05 après sa première conformité, `.claude/worktrees/comptes-rendus/conformite/audit-amendements-ecs-scene-frame-reglages-conformite-2026-12-05.md`, m2 et m3 versés ; relu le 2026-12-06 dans `develop` à `940b963e6` : `crates/t3dd_scene` n'a pas changé depuis l'audit, aucun point n'est réglé ; se valide avec `ecs.md` amendement 35)** : **défaut et précisions**, ce que l'audit du code du 2026-12-05 (`.claude/worktrees/comptes-rendus/audit-code-2026-12-05/moteur-scene.md`, constats C1, C2, C3, C8, C13 et, par suite, C14) demande à ce design ; le mainteneur a demandé de tout corriger. Chaque constat relu dans le code de `develop` à `996af51d2`. Choix de l'architecte en l'absence du mainteneur (DEC-090). **Aucune promesse retirée (DEC-264)** : le lecteur « gardé d'un bloc, et d'un fichier, au suivant » le reste, et devient sûr d'un gel à l'autre (point 1) ; le fait « ce type peut tenir une référence » garde son sens (jamais un « non » faux) et n'a plus qu'une source (point 2). Aucun réglage, aucun code d'erreur, aucune commande neuve. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (C1, **défaut de résultat, latent** ; **précise** l'amendement 16 points 1 et 12) **Le lecteur des fichiers de scène connaît le gel de ses valeurs.** Lu : `RecordReader` garde une valeur de départ et une valeur de travail par rang de type (`TypeValues`, `crates/t3dd_scene/src/format/records.rs` l. 490 à 518) et ne compare la description reçue à rien quand la place est déjà remplie ; or le rang d'un type change d'un gel à l'autre (ordre des modules, puis du nom stable). La résolution s'en garde à la main (`src/compose/resolve.rs` l. 336 à 338 : un lecteur neuf quand le gel change) ; `Validator` (`src/diff/validate.rs` l. 252) et `Document::read` (`src/document/read.rs` l. 85, lecteur fourni par l'appelant) n'ont aucune garde. Un lecteur gardé puis employé avec d'autres types lirait un bloc dans la valeur de l'ancien type du même rang : un bloc valide refusé et gardé comme invalide, ou la valeur d'un autre type donnée au puits. Inatteignable aujourd'hui hors des essais (tous les appels de `Document::read` passent un lecteur neuf ; `validate_text` n'a que des appelants d'essai) ; L4 et L7 garderont un lecteur. **La règle** : `TypeValues` retient la marque du gel de ses valeurs (`FrozenTypes::stamp`) ; `RecordReader::read` la compare à celle de `context.types` en tête de lecture et, si elle diffère, vide ses valeurs (leurs places gardées, aucune allocation de plus que la première lecture sous ce gel) et retient la neuve ; les autres tampons du lecteur ne dépendent pas des types et restent. La remise à neuf de `resolve.rs` l. 338 part (le lecteur garde alors ses tampons d'un gel à l'autre ; les colonnes décodées partent toujours, amendement 16 point 12). **Coût** : une comparaison d'entiers par lecture. **Essai** : `a_kept_reader_reads_the_same_records_under_two_freezes` (`tests/format.rs` : un même `RecordReader` lit le même texte sous deux gels dont les rangs de deux types sont échangés, puis de nouveau sous le premier ; les trois lectures rendent les mêmes enregistrements, aucun bloc refusé ; faute posée : la comparaison retirée, vue rouge) ; `a_warm_reader_reads_again_without_allocating` reste vert sous un même gel. Lot : **`lot/P1-audit-scene`** : `src/format/records.rs`, `src/compose/resolve.rs` (ces lignes), `tests/format.rs` | §3.12, §6 |
| 2 | (C2 et C14, **un fait, une source** ; **précise** l'amendement 16 point 15) **« Une valeur de ce type peut tenir une référence à un objet » se lit du gel des types**, `FrozenTypes::may_hold_references(key)` (`ecs.md` amendement 35 point 3), au lieu des trois parcours et des quatre caches de la crate (lus : `holds_entities` deux fois mot pour mot, `src/document/walk.rs` l. 14 et `src/format/translate.rs` l. 232 ; `Work::holds` de `src/document/store.rs` l. 196 et 235, à trois états, qui ne connaît pas le gel et dépend d'un vidage pour être juste ; `TypeValue::follow` de `records.rs` ; `TypeMarks` de `src/compose/resolution.rs` l. 222 ; et le parcours refait à chaque lecture qui trouve une référence pendante, `src/document/read.rs` l. 523 à 527, C14). **La règle** : un site qui a le gel en main le lit (le lecteur, la résolution) ; **une colonne du document garde le fait à sa naissance** (`column_mut(types, key)` la fait, avec le gel), et les sites qui ne voient que les colonnes (le rangement, les référents, la copie de sous-arbres, la suppression, les références pendantes de la lecture) le lisent dans la colonne : **le fait est celui du type propre de la colonne**, lu du gel par `column_mut(types, key)` (`src/document/store.rs` l. 720, le seul constructeur d'une colonne) au moment où elle naît pour ce type ; il ne dépend d'aucun autre type, et un document ne garde aucune marque de gel (il ne vide ses colonnes qu'à la lecture, `store.rs` l. 434) : la colonne n'a donc rien à relire tant qu'elle vit. `holds_entities` (les deux), `Work::holds`, `TypeMarks` et le parcours de `TypeValue::follow` partent ; aucune marche des types ne reste dans la crate, hors de `may_refuse` (`read.rs` l. 702 : un autre prédicat, les refus d'une valeur). Le sens ne change pas : « peut en tenir une » en trop coûte un parcours de plus, jamais un « non » faux, donc aucune référence manquée. **Coût** : aucune marche des types dans la crate ; une lecture par question ; un booléen par colonne. **Essais** : `a_column_knows_from_the_freeze_whether_it_holds_references` (une colonne d'un type qui tient un handle, une d'un type de nombres ; faute posée : la colonne qui garde « non » pour tout type, la référence d'une copie de sous-arbre non renumérotée, vu rouge) ; les essais existants des références pendantes, du rangement et de la copie restent verts. Lot : **`lot/P1-audit-scene`**, après la fusion de `lot/P1-audit-ecs-suite` : `src/document/walk.rs`, `src/format/translate.rs`, `src/format/records.rs`, `src/document/store.rs`, `src/document/read.rs`, `src/document/compact.rs`, `src/document/referrers.rs`, `src/document/change.rs`, `src/document/removed.rs`, `src/compose/resolution.rs`, `src/compose/resolve.rs` | §3.8, §3.12, §6 |
| 3 | (C3 et C8, **coût** ; **précise** le §3.9 et le §3.14 pour les renumérotations) **Les références d'une valeur se renumérotent par le parcours jugé de l'ECS**, `t3dd_ecs::map_entity_references` (`ecs.md` amendement 35 point 4), au lieu de `map_handles` (`src/document/walk.rs` l. 56 à 87, lu : un appel dynamique par champ et par élément de liste, une liste de 10⁴ flottants à côté d'une seule référence parcourue en entier). Une seule aide de la crate, `renumber(value, holds, map)` dans `walk.rs`, lit d'abord le fait du point 2 et ne parcourt pas une valeur d'un type qui n'en tient aucune ; tous les sites l'appellent : la résolution (`resolution.rs` l. 486, 564, 1431), le magasin (`store.rs` l. 322), la copie de sous-arbres (`change.rs` l. 1349), la composition (`composition.rs` l. 754). **C8 fermé par là** : la réécriture d'une surcharge (`write_override`, `resolution.rs` l. 555 à 570) renumérotait sans regarder le fait ; elle passe par la même aide. Le passage de `RawHandle` (la scène) à `EntityHandle` (l'ECS) se fait dans l'aide, sans coût (le même mot) ; une valeur de sorte référence est remplacée qu'elle soit l'un ou l'autre des deux types (`ecs.md` amendement 35 point 4 (b)), comme `map_handles` le faisait par `set_from`. Le parcours ne rend pas d'erreur : le refus d'écriture de `set_from` n'a plus de chemin ; quand l'ECS rendra le refus d'une valeur trop profonde (`ecs.md` amendement 34 point 13), le lot `ecs-verdicts-par-type` reprend ces appelants (`ecs.md` amendement 35 point 4 (c)). **Coût** : un regard par description qui ne mène à aucune référence, au lieu d'un appel par élément ; aucune allocation. **Essais** : `an_override_of_a_type_without_references_is_not_walked` (le compte d'essai des parcours de `renumber`, `cfg(test)` : zéro pour la réécriture d'une surcharge d'un type de nombres ; faute posée : `renumber` sans la lecture du fait, compte 1) ; `a_subtree_copy_renumbers_a_handle_beside_a_list_of_numbers` (un composant qui tient un handle et 10³ `f32` : le handle renuméroté, les nombres intacts). **Gain non mesuré.** **Les essais à compteur suffisent à rendre le lot** (ce point et `ecs.md` amendement 35 point 4 comptent les parcours et les éléments visités) ; aucun chiffre n'est publié. Le gain en temps se mesure au banc `bench/scene-document`, annoncé au §12 et pas encore écrit : son lot de banc (l'agent des mesures, après le chantier, comme les autres bancs annoncés du §12) y ajoute le scénario « copie de 10⁴ objets dont le composant tient une référence et une liste de 10³ `f32` », avant et après, en ns par objet copié ; `lot/P1-audit-scene` n'écrit ni ne lance ce banc. Lot : **`lot/P1-audit-scene`**, après la fusion de `lot/P1-audit-ecs-suite` : `src/document/walk.rs`, `src/compose/resolution.rs`, `src/document/store.rs`, `src/document/change.rs`, `src/document/composition.rs` | §3.9, §3.14, §6 |
| 4 | (C13 ; rien ne change) **`PathHandles` garde ses méthodes vides** : `ValueVisitor` reste sans corps par défaut, pour qu'une sorte de valeur ajoutée ne soit jamais jetée en silence par un écrivain (`ecs.md` amendement 35 point 5, qui écarte la proposition). Après le point 3, `PathHandles` ne sert plus qu'à `each_handle_at` (les chemins des références). Aucun lot | — |
| 5 | **Ordre** (aucun lot n'est lancé par cet amendement ; `lot/P1-audit-scene` est un lot court neuf, hors de `P1-lots.md`) : celui du tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, ligne 9, le seul texte de l'ordre : le lot, points 1 à 3 ensemble, attend `lot/P1-audit-ecs-suite` (un lot ne se coupe pas : le point 1 n'a pas de lot à lui) ; `ecs-verdicts-par-type` l'attend, parce qu'il reprend ses appelants de `t3dd_scene` (`ecs.md` amendement 35 point 4 (c)) ; pour mémoire, ce que la première écriture disait : les points 2 et 3 lisent deux fonctions publiques neuves de `t3dd_ecs` et attendent la fusion de `lot/P1-audit-ecs-suite` (le lot les code dans cet ordre, ou attend pour les commencer). Aucun fichier de `t3dd_scene` n'est tenu par `lot/P1-core-L7b` (relu le 2026-12-06 à `2b2674304`). **Coût pendant le jeu** : aucun pour les points 1 et 2 (une comparaison par lecture de fichier, une lecture par question) ; le point 3 touche l'édition et la composition, hors image, et se mesure à `bench/scene-document` comme il le dit | §14 |

**Amendement 24, « L'option `test-support` de `t3dd_scene` » (2026-12-07 ; écrit par l'agent qui conduit d'après la relecture complète de la seconde partie de la chasse aux doublons ordonnée par le mainteneur le 2026-12-07, branche `lot/doublons-2` ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, en l'absence du mainteneur (DEC-090) ; amendement de précision : il écrit les aides d'essai que la réunion des copies a rendues communes ; aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe`, rien qui entre dans un build livré (les deux barrières de `docs/regles/07-conventions-rust.md`) ; précise le §4)** : `t3dd_scene` a l'option `test-support`, sur le modèle de `t3dd_settings` ; ses aides, dans `src/test_support.rs` sous les deux barrières : `tree_of`, `Shelf`, `MemoryFiles` ; la crate la demande seulement en dépendance d'essai d'elle-même, sans rallumer ses options par défaut (`engine`) ; `tests/common/files.rs` est retiré. Le statut et le bloc « Validation » ne changent pas.

**Amendement 25, « Ce que le code de l'amendement 23 a précisé » (2026-12-07 ; écrit par l'implémenteur de `lot/P1-audit-scene` ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois tours de relecture complète (les dernières retouches lues par lui, DEC-243) et la conformité du lot (`.claude/worktrees/comptes-rendus/conformite/p1-audit-scene-conformite-2026-12-08.md`, tout versé à `0b914482c`) ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun code d'erreur, aucune commande, aucun `unsafe` ; précise l'amendement 23 points 1 à 3 et le §4)** : (1) **La résolution reçoit le gel là où elle écrit une valeur.** L'amendement 23 point 2 dit que « la résolution » a le gel en main et le lit ; sa lecture du décodage (`decode`, `mark_decoded`) l'a, mais l'écriture d'une valeur résolue, `Resolution::write_component`, ne l'avait pas (elle lisait `TypeMarks`, qui part). Elle le reçoit : `write_component((index, key): (u32, ComponentKey), types: &FrozenTypes, sources, scratch, out, ids)` (l'objet et le type en un couple, pour rester sous le nombre d'arguments que les contrôles admettent) ; ses appelants l'ont déjà en main (`compose/detach.rs` : `from.types` ; `diff/projection.rs` : `world.types()` ; `content_hash`, qui le recevait) ; ses essais (`tests/compose.rs`) passent le gel de leur projet ouvert. `compact_decoded` reçoit aussi le gel (`resolve.rs`, `decode` le lui passe) : les colonnes décodées sont celles de ce gel (`forget_decoded_types` les jette sous un autre), lues au rang de leur clé (s'il y en a plus que de types du gel, des colonnes d'un autre gel, `compact_decoded` rend `false` avant tout changement, le chemin déjà prévu où l'appelant oublie toutes les valeurs décodées : jamais une réponse du gel lue pour la colonne d'un autre type). **La promesse de prudence est tenue** (amendement 16 point 16, « un type que la résolution ne connaît pas est parcouru : rien n'est manqué ») : `FrozenTypes::may_hold_references` rend « non » pour une clé hors de sa table, et la résolution ne la lit donc que par `resolution::may_hold_references(types, key)`, qui rend « oui » pour une clé hors de la table du gel (la valeur est parcourue) et la réponse du gel sinon ; `write_component`, `content_hash` et `override_text` la lisent ; essai `a_type_the_freeze_does_not_know_is_walked` (`src/compose/resolve.rs` : une clé hors de la table d'un gel lit « oui », un type de nombres connu « non » ; faute posée : la réponse du gel seule, vu rouge). (2) **Où le lecteur compare la marque du gel** (point 1) : en tête de ses deux lectures publiques, `RecordReader::read_head` et `RecordReader::read_objects` (que `read` appelle l'une après l'autre : deux comparaisons d'entiers par fichier, au lieu d'une) ; un appelant qui lit un fichier en deux temps (l'en-tête, puis les blocs) est gardé aussi. Les valeurs d'un autre gel partent, leurs places gardées (`TypeValues::under_freeze`). (3) **Ce qui n'a plus de chemin de refus part** (point 3, « le refus d'écriture de `set_from` n'a plus de chemin ») : `References::renumber` et l'aide `renumber` ne rendent plus de `Result` ; dans `Document::retarget_references` (`document/composition.rs`), le retour en arrière des valeurs déjà changées sur un refus (`DocumentError::Unwritable`, amendement 16 point 13) n'a plus de cas qui l'atteigne et part (code mort sinon) : avant tout changement, le refus d'un objet en lecture seule reste ; ensuite chaque valeur prend la cible. Quand l'ECS rendra le refus d'une valeur trop profonde (`ecs.md` amendement 34 point 13), le lot `ecs-verdicts-par-type`, qui reprend ces appelants (amendement 23 point 3), rétablit le tout ou rien de ce point 13 avec le refus. **Ce retrait ne retire aucune promesse** : aujourd'hui aucune valeur ne peut refuser sa cible (une référence s'écrit depuis une référence, et le parcours ne rend pas d'erreur), si bien que le tout ou rien du point 13 est tenu sans retour en arrière ; il ne redevient du code qu'avec le refus de profondeur. (4) **Les essais** : `a_kept_reader_reads_the_same_records_under_two_freezes` (`tests/format.rs`, deux gels où le module `test` (`test.crate`) et le module `effects` (`effects.instance`) échangent leurs rangs) ; `a_column_knows_from_the_freeze_whether_it_holds_references` et `a_subtree_copy_renumbers_a_handle_beside_a_list_of_numbers` sont des essais de la crate (`src/document/change.rs`, à côté des types d'essai `Thing` et `Pointer` ; un type `test.strand` qui tient un handle et 10³ `f32`) ; `an_override_of_a_type_without_references_is_not_walked` aussi (`src/compose/resolve.rs`), parce que le compte des parcours (`walk::RENUMBERED`, par fil, sous `cfg(test)`) n'existe que dans les essais de la crate ; il lit les types d'essai par `crate::document::things`, réexportée sous `cfg(test)` par `src/document/mod.rs`, sans en écrire une seconde copie. (5) **Fichiers touchés hors de la liste de l'amendement 23** : `src/compose/detach.rs` et `src/diff/projection.rs` (un appel de `write_component` chacun), `src/document/mod.rs` (le réexport d'essai), `tests/compose.rs` (les appels de `write_component`). `src/format/translate.rs`, de la liste, n'a pas changé : sa copie de `holds_entities` était déjà partie (`93d6af244`, chasse aux doublons). (6) **`each_handle_at` lit les références par la marche jugée des composants : une simplification et un gain, non une correction** (relevé par les relectures de ce lot). L'ancien visiteur des chemins (`PathHandles`) voyait déjà un `EntityHandle` comme un `RawHandle` (leur visite appelle `ValueVisitor::entity`) ; mais il entrait dans chaque champ et chaque élément de la valeur, sans demander si leur type peut tenir une référence : une liste de 10⁵ composites de deux nombres à côté d'un `RawHandle` coûtait 3 × 10⁵ appels par valeur dans l'index des référents, les références pendantes, la suppression et les noms d'une surcharge. `each_handle_at` appelle désormais `t3dd_ecs::each_entity_reference` (`ecs.md` amendement 40, brouillon), la marche de `map_entity_references` pour lire, avec les mêmes jugements par type et la même reconnaissance d'une référence : **une seule marche** pour renuméroter et pour lire, un seul tampon (le chemin) au lieu de deux, une partie qui ne peut tenir aucune référence non entrée, et des verdicts gardés pour une colonne entière (`t3dd_ecs::ReferenceJudgments`, sur la pile, sans allocation) : `each_handle_at((judgments, path))` ; l'index des référents (`refer_all`) en garde un par colonne, les références pendantes de la lecture (`read.rs`) aussi, la suppression (`removed.rs`) un pour ses valeurs ; un appel isolé (`refer`, la copie, les noms d'une surcharge, la projection) en prend un neuf. Les chemins rendus sont ceux d'avant (les noms des champs joints par des points ; les éléments d'une liste au chemin de la liste ; un champ d'une variante par son nom, `0` pour une variante en tuple). Le visiteur `PathHandles` n'a plus d'usage et part (l'amendement 23 point 4, qui garde les méthodes de `ValueVisitor` sans corps par défaut, ne change pas : il ne nommait `PathHandles` que comme le seul usager de ce visiteur) ; le tampon des profondeurs (`depths`, `Work::walk_depths`) part avec lui, et `override_names` ne reçoit plus que le tampon du chemin. **Essais** : le compte des visites est dans `t3dd_ecs` (`each_entity_reference_walks_no_item_of_a_list_of_composites_of_numbers`, moins de deux valeurs rencontrées pour 10⁵ composites ; faute posée : une marche qui ne juge rien, 300 002, vu rouge) ; `an_entity_handle_field_is_seen_by_the_referrers` (`src/document/change.rs`, un type `test.holder` dont un champ tient l'`EntityHandle` d'un objet : `retarget_references` le trouve et le change) garde la nouvelle forme. **Fichiers de plus** : `crates/t3dd_ecs/src/deferred/values.rs` et `crates/t3dd_ecs/src/lib.rs` (la marche pour lire et son réexport, `ecs.md` amendement 40) ; `src/format/mod.rs` (le réexport de `WORLD_AXES`, qui ne servait qu'au visiteur, part). (7) **Les deux refus de `compact_decoded` se distinguent** (`resolve.rs`, `decode`) : il rend `Compaction` (`Kept`, `RowAstray`, `OtherFreeze`) ; une ligne hors de sa colonne oublie les valeurs (`forget_decoded`, comme avant) ; des colonnes d'un autre gel, refusées avant tout changement, oublient aussi les colonnes (`forget_decoded_types`) ; dans les deux cas tout est décodé de nouveau. Et `compact_decoded` lit le fait par l'aide de la résolution, `may_hold_references(types, key)`, comme le point 1 le dit. (8) **Le chemin d'une référence sans identité dans la projection** (`diff/projection.rs`, relevé par la relecture complète comme un défaut pour un composant énumération) : il n'y a pas de défaut. Le premier morceau du chemin est cherché dans les champs de la description ; or ce site ne s'atteint qu'après l'écriture du composant par `ComponentWriter::write_component`, qui refuse tout ce qui n'est pas une structure (`Unwritable::NotAStructure`, `src/format/values.rs`) : un composant énumération est dit `Unwritable` en entier avant, et une structure n'a pas de variante. Rien n'est changé ; un commentaire le dit au site. Le statut et le bloc « Validation » ne changent pas.

**Amendement 26, « Le refus d'une valeur trop profonde » (2026-12-08 ; écrit par l'implémenteur de `lot/ecs-verdicts-par-type` d'après la conformité de ce lot ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après deux tours de relecture complète (les dernières retouches lues par lui, DEC-243), la conformité du lot et `tools/check.sh` ; amendement de précision : aucune promesse retirée (DEC-264), aucun réglage, aucun code d'erreur neuf (le refus est `reflect.path_too_long`, que l'ECS rend), aucune commande, aucun `unsafe` ; une ligne de journal neuve, `scene.internal_fault` ; va avec `ecs.md` amendement 34 point 13 et amendement 42 ; corrige l'amendement 25 point 3)** : ce que le lot `ecs-verdicts-par-type` change dans `t3dd_scene`, maintenant que la marche des références de l'ECS refuse une valeur dont une référence est plus profonde qu'un chemin ne peut le dire (plus de 31 octets de rangs, ou plus de `FIELD_PATH_BYTES` × (1 + `ecs.deferred.reference_depth`) valeurs imbriquées). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les marches de la scène rendent le refus** : `walk::each_handle_at` et `walk::renumber` rendent `Result<(), EcsError>`, comme `t3dd_ecs::each_entity_reference` et `t3dd_ecs::map_entity_references` qu'elles appellent ; `Resolution::override_names` rend `Result<(), EcsError>`, et ses deux appelants du détachement (`compose/detach.rs`) le propagent ; `References::renumber` reste sans `Result` (point 3). Avec des verdicts neufs (`ReferenceJudgments::new`), la marche qui lit refuse exactement les valeurs que refuse celle qui écrit | §3.11, §4 |
| 2 | **`Document::set_component` refuse une valeur trop profonde**, avant tout changement (`reflect.path_too_long`, `DocumentError::Ecs`) : elle lit une fois les références de la valeur reçue (`read_named`), puis verse dans l'index des référents les identités que cette lecture a rencontrées (`put_component`), sans second parcours. Toute valeur d'un document y est ainsi entrée par une marche qui l'a prise : lue d'un texte par chemins, ou contrôlée ici ; et le gel refuse un type dont une référence est hors d'atteinte d'un chemin par la seule forme de ses types (`ecs.md` amendement 42 (g)). Essai : `set_component_refuses_a_value_deeper_than_a_path` | §3.4, §4 |
| 3 | (**corrige** l'amendement 25 point 3, « `References::renumber` et l'aide `renumber` ne rendent plus de `Result` ») **l'aide `renumber` rend de nouveau un `Result`**, le refus de profondeur de l'ECS ; `References::renumber` n'en rend pas : elle passe par `renumber_held`. **Les marches internes sur les valeurs que tient un document** (l'index des référents, les références pendantes, la suppression et sa restauration, la compaction des identités, la copie d'un composant, la compaction des valeurs décodées) passent par `walk::each_held_handle` et `walk::renumber_held` : leur refus ne peut venir (point 2) ; s'il venait, `walk::unexpected_refusal` l'écrit au journal comme un défaut interne, ligne d'erreur `scene.internal_fault` sur le canal `scene`, dans tout build, et `debug_assert!` l'arrête dans les builds avec assertions. Le canal `scene` n'est pas encore déclaré par le module : il prend le niveau des canaux inconnus (noté pour `scene-L7`) | §3.4, §3.11 |
| 4 | **`Document::retarget_references` est de nouveau « tout ou rien » avec le refus** (ce que l'amendement 25 point 3 annonçait) : avant d'écrire, elle lit, avec des verdicts neufs, chaque valeur qu'elle changerait (`read_references_of`) ; le premier refus rend l'erreur, rien n'est écrit, son tampon rendu sur toute sortie ; ensuite, chaque écriture passe par `unexpected_refusal`, son refus ne pouvant venir. Essai : `a_retargeting_reads_every_value_before_it_writes_one` (une valeur trop profonde posée entre deux valeurs qui nomment la même cible : refusée, les deux autres inchangées) | §3.4 |
| 5 | **Un détachement peut échouer en `reflect.path_too_long`** : la réécriture d'une valeur d'une composition (`rewrite`, `write_override`) rend le refus de la marche, après le premier refus de sa table d'identités, qui passe d'abord ; la compaction des valeurs décodées, qui ne lit que des valeurs décodées d'un texte, par chemins, ne peut le rencontrer (`renumber_held`) | §3.12 |
| 6 | **La comparaison d'une projection dit `Unwritable` le composant d'une valeur trop profonde du monde** : avant d'écrire l'un ou l'autre arbre, elle lit une fois les références de la valeur du monde (sans la question des identités) ; un refus laisse les deux arbres tels qu'ils étaient, le composant dit `Unwritable` seul, aucun de ses champs comparé. Les champs qui tiennent une référence à une entité sans identité ne sont relus que si une doublure a servi à l'écriture (`WithStandIn::used`), cette seconde lecture ne pouvant être refusée (`unexpected_refusal`). Essai : `a_world_value_deeper_than_a_path_is_said_unwritable_alone` (`tests/diff.rs`) | §3.11 |
| 7 | **La dépendance `t3dd_journal`**, optionnelle, entre par l'option `engine` (`Cargo.toml`, DEC-234) : pour la ligne `scene.internal_fault` | §10 |

**Amendement 27, « Ce que l'écriture de `scene-L4` a précisé » (2026-12-08 ; écrit par l'implémenteur de `lot/scene-L4`, repris après les tours 1 à 7 de sa relecture complète et la relecture de conformité, avec les décisions de l'agent qui conduit ; points 11 à 16 réunis par sujet ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après huit tours de relecture complète, la conformité finale et ses corrections relues** ; aucune promesse retirée (DEC-264) : ce que le lot ne fait pas encore est au point 10, à faire, avec son lot)** : la projection et le chargement tels que `scene-L4` les livre. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **La lecture d'un document en morceaux** : `Document::read` lisait tout le texte d'un appel, ce qui interdisait au travail de fond de céder la main entre deux blocs (§3.12, règle 1). `src/document/read.rs` (exception de fichier, `scene-L2` fusionné) gagne `DocumentReading`, `Document::begin_reading` (refuse un texte de 4 Gio ou plus, `FileTooLarge`, comme `read`), `Document::read_blocks` et `Document::finish_reading` ; `Document::read` est écrit sur elles. Le travail de chargement (`LoadJob`) cède la main entre deux blocs, entre deux documents sources, et entre la fin de la lecture, la résolution et le plan, chacun une étape. Essai `reading_in_pieces_gives_the_same_document` | §3.12, §4 |
| 2 | **La frontière avec le module (`scene-L7`) et la façade, sans `t3dd_module` ni commande** : le nœud S4 demande à son hôte `SceneService` : `fill` (le remplissage d'un lot hors de la frame, `FillJob`), `prepare` (la préparation d'une projection partielle, `LoadJob`), et un mot pour **chaque fin** : `finished` (projection faite ; `scene.loaded`/`scene.projected`, et relance de la piste quand `ProjectionFinished::resume` le dit), `cancelled`, `failed` (refus ou faute, ce qui était réservé rendu et ce qui était fait retiré), `removed` (déchargement ou retrait). Chaque chemin a son essai, les fautes du monde pendant la réservation et pendant l'application comprises (`every_end_is_said`, `a_fault_of_the_world_while_reserving_is_said_and_leaves_nothing`, `a_fault_of_the_world_while_applying_is_said_and_leaves_nothing`). Un travail de fond rend sa fin par `WorkReturn` (`give`, `failed`) ; `FillJob` et `LoadJob` le disent aussi quand ils sont lâchés avant leur fin (`Drop`). La frontière de la piste dépose le travail (`project::deposit`) et lève le drapeau de la piste (`PendingFlags::raise`, une table de 8 Kio, un bit par numéro de piste) que le conducteur lira (`has_pending`, `ServiceDemand::SCENE`) ; le nœud le baisse quand il n'a plus rien à faire maintenant (un travail qui attend le fond n'en est pas) et quand le module est éteint. L'état par monde est la ressource privée `SceneWorld` (le nom esquissé `EditedDocuments` du §4), déclarée par `SCENE_RESOURCES`. Le nœud S4 est `SceneNode` (`scene.projection`), posé par `with_scene_node` au rang 1 de `BeforeTrim` (`core.md` amendement 25 point 125). **La façade ne pose pas encore le nœud** : son gabarit, la lecture de `ServiceDemand::SCENE` et l'appel de `has_pending` sont au point 10 (j), lot `scene-L4b`. Son budget est celui que le monde donne à un lot de service, `World::batch_budget` (`ecs.apply.batch_budget_fraction` du pas), ouvert par ce lot dans `t3dd_ecs` (une fonction de lecture publique, `crates/t3dd_ecs/src/entity/world.rs`, exception de fichier, dite par l'amendement de `ecs.md` qui la nomme). **Fichiers touchés hors de la ligne du lot** (`src/project/**`, `src/load/**`, `tests/project.rs`) : `crates/t3dd_scene/Cargo.toml` (les dépendances `t3dd_tasks` et `t3dd_frame`) et `Cargo.lock`, `src/diff/mod.rs`, `src/settings/mod.rs`, `docs/help/en/world/scene-loading.md`, `docs/help/en/README.md`, et ceux que nomment les points 1, 7, 8 et 9 | §3.11, §3.15, §4 |
| 3 | **Réglage neuf `scene.load.read_peak_ratio`** (réel, 1,04, `measure:` Q-SC3, 1 à 4, rapport, projet ; auteur ; prochain chargement ; ligne ajoutée au §9) : le facteur de la lecture que le §6 nomme pour estimer la pointe d'un chargement ; une constante mesurée est refusée en dur (DEC-236). La pointe estimée est `read_peak_ratio` fois le texte, plus deux copies des valeurs (les lots, puis le monde), chacune au plus la taille du texte (`load::estimate_peak`, `admit_loading`) ; le §6 est accordé | §6, §9 |
| 4 | **Les réglages que `scene-L4` déclare, chacun avec son lecteur** (`src/settings/load.rs`, `SceneLoadSettings` et `ScenePlaySettings` réunis dans `SceneLoadSettingSets`) : `scene.load.reveal`, `resume`, `on_error`, `reserve_chunk`, `memory_margin_fraction`, `max_reported_errors`, `read_peak_ratio`, `scene.play.stable_ids` ; `ProjectionOptions::from_settings` lit ceux d'une projection. Ceux dont le lecteur viendra avec un lot qui suit ne sont pas encore déclarés : `scene.load.chunk_bytes`, `large_block_bytes`, `max_concurrent`, `scene.projection.outbox_max_bytes`, `scene.play.live_edit` (point 10) | §9 |
| 5 | **Rien au nœud ne parcourt le document.** La carte d'une projection (`ProjectionMap`) est faite hors de la frame par le remplissage (`ProjectionPlan::map_of`, les handles étant réservés d'avance) ; elle garde la hiérarchie des objets projetés (parent, premier enfant, frères dans les deux sens), si bien qu'un retrait (`scene.projection.remove`) ne marche que sur les objets retirés (point 13). La projection partielle tient le §3.20 et le §3.15 sans copie : **le monde garde des versions figées partagées** — les documents édités (`Arc<ProjectionSources>`), la carte (`Arc<ProjectionMap>`), les objets projetés à la demande (`Arc<Vec<StableId>>`) et le gel des types du monde (`Arc<FrozenTypes>`, pris quand la scène est installée dans le monde, hors d'une image, et repris une fois après chaque changement de clés du monde, `World::rekey`, au premier ajout qui suit) ; la demande partage de même ses objets (`Arc<[StableId]>`) et la liste des modules que l'hôte ne prend pas (`Arc<ModulesNotHosted>`), faites par la frontière. Pour lancer une projection partielle, le nœud ne prend qu'une référence comptée de chacune, en O(1), et note la révision du document : aucune copie au nœud, un travail qui ne grandit ni avec le document ni avec la demande (essai `asking_a_part_costs_the_node_the_same_whatever_the_document` : mêmes allocations, en nombre et en octets, pour 2 000 et 20 000 objets). Un travail de fond (`LoadJob`) résout et planifie les objets demandés sur ces versions, et trie leurs racines, hors de la frame ; à son retour, si la révision du document a changé, le nœud refuse le résultat et relance le travail sur la version du jour (le travail garde sa demande) ; réservation, remplissage hors de la frame et application suivent ensuite le chemin d'un chargement. Un seul travail à la fois au nœud, et un travail lâche ses versions avant de rendre sa fin (`LoadJob`, `FillJob`) : quand la carte et la liste changent (installation, retrait), le nœud les tient seul et elles changent en place, sans copie ; les builds avec assertions le vérifient avant chaque changement (`Arc::strong_count` égal à 1). Une édition (`scene-L5`) remplacera la version d'un document hors de l'image ; tant qu'un travail en tient une, elle en fera une nouvelle, jamais une copie au nœud. **Pourquoi `Arc` est admis ici** (décision de l'agent qui conduit, 2026-12-08) : la règle (`07-conventions-rust.md`, DEC-115) interdit `Rc` et `Arc` dans les données de jeu, et n'admet une possession partagée de l'infrastructure d'un monde qu'à trois conditions (une par monde, prise hors d'une image, visible par commande). Les versions d'un document, sa carte, la liste à la demande, le gel des types et la liste des modules ne sont ni des données de jeu ni une infrastructure du monde : c'est l'état du module, partagé avec un travail de fond, dans une ressource privée que l'ECS n'expose pas, où les références d'entités restent des handles générationnels. La règle ne s'y applique donc pas, et ce n'est pas un élargissement de DEC-115. Les objets demandés ne sont gardés avec le document qu'à l'installation de leur projection : un échec ou une annulation ne laisse rien. Le relancement sur une révision changée n'a pas encore d'essai : aucune édition ne change un document en P1 avant `scene-L5`, qui l'ajoutera | §3.11, §3.15, §3.20 |
| 6 | **Les refus et les comptes** : une projection entière d'un document déjà projeté dans ce monde est refusée (`scene.already_projected`) ; une projection partielle ou un retrait d'un document qui n'est pas édité dans ce monde aussi (`scene.wrong_track`) ; une référence ou un lien de parent vers un objet que le monde ne tient pas est écrit vers le handle pendant et compté (`ProjectionFinished::dangling`) ; une identité que le monde tient déjà n'est pas faite (`identities_refused`, `scene.identity_collision`) ; un composant d'un type sans valeur de départ ou d'un type de lien est laissé hors du plan, compté (`ProjectionFinished::excluded`, `scene.component_not_projected`), jamais une faute de toute la projection ; la relance d'une piste créée pour le document se décide par une seule règle, plan vide compris. Codes dans `project::codes::ALL` : `scene.memory_insufficient`, `scene.load_failed`, `scene.reveal_downgraded`, `scene.identity_collision`, `scene.already_projected`, `scene.wrong_track`, `scene.component_not_projected`, `scene.nothing_asked` (à reprendre par `signals_have_a_channel`, `scene-L7`) | §3.11, §9 |
| 7 | **Deux remarques de la lecture deviennent des avertissements à code propre** (`document::codes`) : une clé d'ordre hors de l'alphabet (`scene.order_key_unusual`) et une clé de source trop longue (`scene.source_key_too_long`) ; elles ne comptent plus comme erreurs pour `scene.load.on_error = fail`. Exception de fichier : `document/error.rs`, `document/read.rs`, `tests/identity.rs` | §3.12, §9 |
| 8 | **Amendement 19 points 8 (f) et 10 (d), faits** : `SettingOutOfRange` (`setting.out_of_range`, la plage lue des constantes `<CHAMP>_RANGE`) ; `CatalogLimits::new`, `ResolveLimits::new`, `DocumentLimits::new`, `DiffWindow::new` (une page d'au moins une entrée et au plus le maximum du réglage, amendement 18 point 6) refusent une valeur hors bornes, et leurs champs sont privés derrière des lectures ; `DocumentCatalog::new`, `set_limit`, `Document::set_compact_dead_factor` et `SceneCatalog::new` rendent `Result`. Essai `limits_out_of_range_are_refused`, un refus par constructeur et par réglage. Exceptions de fichiers : `compose/catalog.rs`, `compose/resolve.rs`, `document/read.rs`, `document/compact.rs`, `document/change.rs`, `diff/entries.rs`, `settings/document.rs`, `state.rs`, `tests/compose.rs`, `tests/diff.rs`, `tests/identity.rs` | §9 |
| 9 | **Les compteurs d'essai du document et de la résolution deviennent atomiques** (`document::StepCount`, sous `cfg(test)`) : un document gardé dans l'état d'un monde doit être `Sync` dans les essais aussi. Exceptions : `document/store.rs`, `document/mod.rs`, `compose/resolution.rs`, `compose/resolve.rs` | §6 |
| 10 | **Ce que `scene-L4` ne fait pas encore** (aucune promesse retirée ; chaque reste a son lot) : (a) la projection incrémentale et les paquets vers les autres pistes, leur boîte sortante, `scene.projection.outbox_max_bytes`, `scene.play.live_edit` : ils prennent l'ensemble de changements de `scene-L5` ; lot `scene-L4b`, après `scene-L5` ; (b) le décodage d'un fichier par plusieurs travaux en tranches de `scene.load.chunk_bytes`, et `scene.load.large_block_bytes` ; lot `scene-L4b` ; (c) les commandes : `scene.projection.add` et `scene.projection.remove` au-dessus de `TrackWork::Add` et `TrackWork::Remove`, l'ouverture d'un document et de ses compositions par le chargement lui-même (la lecture des fichiers par une tâche ; le travail reçoit aujourd'hui les textes), le relevé de la mémoire restante que reçoit l'admission d'un chargement (`LoadAdmission`) — `scene-L7` compte les pointes déjà admises et non finies, ou relit la mémoire restante au premier pas du travail, si bien que deux chargements admis ensemble ne dépassent pas la marge —, le tri hors de l'image, à la frontière, des objets nommés d'un retrait, comme les racines d'un ajout le sont par leur travail de fond (le nœud les trie aujourd'hui une fois, autant que le retrait en a pris), le catalogue au nœud S2, la création d'une piste, `scene.load.max_concurrent` ; lot `scene-L7` ; (d) le recouvrement « une tranche d'écart » du §3.11, étape 3 : le remplissage part aujourd'hui quand toutes les poignées sont réservées ; lot `scene-L4b` ; (e) les liens d'un type de lien écrits comme liens du lot : le format ne dit pas encore comment un document écrit un lien et sa cible ; ce n'est pas un retrait de promesse, la promesse reste et se tient au lot `scene-L4b`, après un amendement du format (décision de l'agent qui conduit, 2026-12-08) ; d'ici là, un tel composant est compté et laissé hors du plan (point 6) ; (f) `project_cell` et `cell_projection_is_pure` (§3.22.1) ; lot `scene-L4b` ; (g) l'essai `drag_is_one_step_document_leads` (les gestes), lot `scene-L5` ; l'essai `decode_steps_yield_between_blocks`, lot `scene-L4b` ; (h) le relevé du pas d'application pour le rejeu (§3.15) : `replay_two_tracks_same_documents_and_worlds` vérifie ici le déterminisme de la projection, pas le rejeu des commandes ; lot `scene-L4b` ; (i) l'amendement 21 point 9 (le renommage, l'essai `rename_during_session_keeps_links`, l'exception sur `src/index/resolve.rs`) ; lot `scene-L4b` ; (j) la pose du nœud S4 dans la façade (`t3dd_engine` : le gabarit, la lecture de `ServiceDemand::SCENE` dans `source.rs`, l'appel de `has_pending`) ; lot `scene-L4b`, après `facade-fil-principal` ; (k) `World::cancel_creation_batch` rendu par tranches : il rend aujourd'hui en bloc les poignées d'un lot de création annulé ; lot `scene-L4b`, avec une exception dans `t3dd_ecs` ; (l) l'essai `wrong_track_refused`, au niveau des commandes ; lot `scene-L7` | §3.11, §3.12, §3.15, §3.20, §3.22.1, §14 |
| 11 | **Le chargement** (ce que les tours 2 à 7 de la relecture complète ont précisé, réuni ici par sujet ; il remplace les points 11 à 13 de ses états précédents). (a) **Admis avant tout décodage** : le chargement d'un document lu de ses fichiers porte ce contre quoi il est admis (`LoadRequest::admission`, `LoadAdmission` : la mémoire permise au processus qui reste, et les réglages du chargement) ; sa première étape refuse un texte de 4 Gio ou plus avant de le découper, puis estime sa pointe sur le texte et ceux de ses sources et la refuse si elle ne tient pas dans `scene.load.memory_margin_fraction` de ce qui reste (`admit_loading`, `scene.memory_insufficient`, l'estimation et la place dans l'erreur) ; un chargement d'objets d'un document ouvert ne lit aucun texte et n'en porte pas (`None`). Celui qui demande le chargement relève la mémoire restante : les commandes de `scene-L7` (point 10 (c)). Essai `a_loading_whose_peak_does_not_hold_is_refused_before_anything_is_read`. (b) **Juger, puis lire, puis rendre** : `scene.load.on_error` est jugé sur le document principal avant que ses sources soient lues, puis sur l'ensemble ; les sources sont lues dans le rapport, si bien que leurs erreurs sont dites et comptent ; la mémoire de la lecture (texte, textes des sources, blocs, lecteur, lectures versées au rapport) est rendue avant la résolution et le plan. (c) **Le rapport d'un chargement refusé dit tout ce qui a été lu** : le document principal et chaque source lue, une source illisible comprise, avec ce qu'elle a rencontré avant sa faute ; un refus de `judge` rend ce rapport tel quel (`tallied`, posé aussi quand `Stage::Finish` a versé les lectures). Une remarque dit son document par `IssueDocument` : `Loaded`, ou `Source { rank, key }`, le rang de la source parmi celles du chargement, et son identité quand elle en a une. (d) **Le chargement partiel** garde dès sa création le document qu'il prépare : son refus, son annulation ou sa perte le disent toujours à la piste (`TrackWork::PrepareFailed`), une faute (`scene.load_failed`) ou une annulation, et il lâche ses versions avant de parler ; ses racines sont triées par lui, hors de la frame. (e) **Un travail annulé s'arrête à l'étape suivante**, sans attendre la fin de son pas. (f) Un composant laissé hors du plan est dit dans le journal (`scene.component_not_projected`) ; la limite d'une page de comparaison refusée se nomme d'elle-même (`DiffWindow::new`, `diff::PAGE_LIMIT`, de 1 au maximum du réglage) ; `ComposeError::OutOfRange` est retiré, un essai convertissant lui-même le refus d'une borne | §3.12, §6, §9 |
| 12 | **Le nœud et ses travaux**. (a) **Le drapeau d'une piste** : le nœud a du travail quand un travail en cours n'attend pas le fond, quand la réponse à celui qui attend est arrivée, ou quand rien n'est en cours et que la boîte n'est pas vide ; module éteint, le drapeau ne baisse que si rien n'attend, et le travail déposé avant reprend à l'allumage. (b) **Une annulation nomme son travail** : `project::deposit` rend le numéro du travail déposé (`WorkNumber`, tiré par monde dans l'ordre des dépôts) ; `TrackWork::Cancel` porte ce numéro seul, qui suffit, étant unique par monde ; la frontière garde, pour chaque travail qu'elle dépose, le `WorkNumber` que `deposit` lui rend. La boîte du nœud (`Inbox`) compte les annulations qui attendent : au début d'une projection préparée ou d'un ajout, elle n'est parcourue que si ce compte n'est pas nul, et un travail dont l'annulation attend déjà n'est pas lancé (ni réservation ni travail de fond, l'annulation dite) ; le budget est relu après. (c) **Aucune attente sans fin, aucune réponse d'un autre** : seule une projection partielle répond à un ajout qui attend (`answered_by` exige des racines) ; une projection entière du même document attend son tour, puis est refusée (`scene.already_projected`) ; l'attente d'un ajout porte le mode de sa demande ; une projection partielle qui ne nomme aucun objet est refusée avant tout instantané (`scene.nothing_asked`) ; le déchargement d'un document absent est dit (`scene.wrong_track`). (d) **Rien n'est rendu par une tranche par défaut** : `TrackWork::FillFailed` porte la tranche de sa projection (`scene.load.reserve_chunk`), et une poignée n'est rendue par tranches que par la projection qui l'a réservée | §3.11, §3.15, §3.20 |
| 13 | **La carte**. (a) Elle garde le parent que le plan donne, présent ou non : un objet installé avant son parent attend dans la table des orphelins, rangé par son parent, et il est adopté quand celui-ci arrive ; une racine projetée à la demande part avec son parent. (b) **Une étape de retrait coûte un travail constant, quel que soit le nombre d'enfants** : un objet pris ne pousse que son premier enfant, et chaque objet sous une racine pousse son frère suivant ; les liens des objets qui partent ensemble ne sont pas raccommodés ; un objet retiré seul laisse ses enfants parmi les orphelins, sans parcours. (c) **Une ligne que le monde refuse reste dans la carte comme une marque** : sans entité, à sa place dans la hiérarchie, si bien que ce qui est sous elle reste atteint depuis son parent et part avec lui ; la carte ne la compte pas (`len`), n'en rend pas l'entité, un retrait ou un déchargement la passe, et elle n'est pas un objet projeté (`contains` répond non) : le plan d'un ajout ne la saute pas, elle peut être redemandée. Le cas se produit : l'ECS ne fait pas une ligne dont la poignée n'est plus réservée, ni celle d'une valeur trop profonde, mais fait les lignes qui sont sous elle ; une ligne dont l'identité est déjà tenue naît en revanche sans identité, vivante, et reste une entrée ordinaire. Tout refus compte (`ProjectionFinished::refused`). (d) **Une marque redemandée reprend ce qui est sous elle** : `ProjectionMap::insert` rend le premier enfant qu'avait la marque quand elle revit ; l'installation relie ses anciens enfants, qui vivent et nomment encore l'entité refusée, à la nouvelle (`World::set_parent_now`, le nœud S4 tenant le monde seul), dans l'ordre des frères d'une projection sans refus ; les enfants que la même projection fait naissent déjà sous la nouvelle entité et ne sont pas touchés | §3.11, §3.20 |
| 14 | **L'installation et le retrait, par tranches sous le budget du nœud**. (a) **L'installation** (`UnderWay::Installing`) décide une fois, à son entrée, si elle est entière ou partielle (`Installation::partial`) ; elle marque d'abord les lignes refusées, s'il y en a, sans changer l'ordre ; puis, pour une projection partielle, ajoute ses entrées à la carte de son document (trouvé une fois par passage), une à une, parents d'abord ; fusionne ses racines que le monde tient dans les objets projetés à la demande, en place, par pas (`project::expanded::Merge` : les racines qui entrent comptées, la liste agrandie une fois, puis, depuis la fin, la plage de la liste au-dessus de chaque racine déplacée d'un bloc et la racine posée dessous ; les racines viennent triées du travail de fond, ce que les builds avec assertions vérifient) ; relie enfin les anciens enfants des marques ravivées (`InstallStage::Relinking`). Une faute de reliaison s'écrit une fois par installation ; quand le monde est tenu ailleurs (`ecs.busy`), elle s'arrête où elle est et reprend au passage suivant. Une installation n'est mise en boîte que si elle continue au passage suivant. (b) **Le retrait** trouve son document une fois par passage ; rend les poignées réservées et jamais appliquées par tranches de la projection qui les a réservées ; quand le monde ne peut reprendre en bloc les poignées d'un lot (`cancel_creation_batch`), elles passent au retrait, qui les rend par tranches (le monde ne rend que celles encore réservées, et ne détruit que celles qui vivent) ; suit la hiérarchie de la carte objet par objet ; diffère de nouveau les objets qu'il nomme, que la carte les tienne ou non, et ceux qu'il prend dessous qui étaient projetés à la demande : ils sont triés une fois — autant qu'il en a pris —, puis retirés de la liste par pas (`project::expanded::Compaction` : à partir de la première place où l'un d'eux peut être, chaque plage entre deux objets retirés déplacée d'un bloc) ; détruit les entités une à une. Un pas de la liste à la demande est une plage, non un élément : l'horloge du passage n'est lue qu'une fois par plage, et aucun compte de pas n'est écrit en dur. Une faute du monde s'écrit une fois par retrait et par sorte (poignées non rendues, entités non détruites) ; quand le monde est tenu ailleurs, la tranche ou l'entité est gardée et reprise au passage suivant ; une autre faute fait rendre le reste de la tranche poignée par poignée. (c) La réservation ne fait que la place de son tampon au départ (`reserve_exact`) et écrit chaque tranche. Rendre en bloc les poignées d'un lot de création reste entier : point 10 (k) | §3.11, §3.15, §3.20 |
| 15 | **Les essais de ces points** (`tests/project.rs`, sauf mention) : `a_failed_preparation_frees_the_track`, `a_part_added_goes_with_its_parent`, `an_addition_of_nothing_is_refused`, `unloading_an_absent_document_is_said`, `a_broken_source_in_play_is_refused_when_told_to_fail`, `the_node_at_rest_costs_nothing_and_lowers_its_flag` (`src/project/node.rs`), `an_identity_the_world_holds_is_not_made_twice`, `a_whole_projection_never_answers_an_addition`, `a_step_of_a_removal_costs_the_same_whatever_the_children`, `an_object_installed_before_its_parent_is_adopted` et `a_mark_keeps_what_lies_under_it_reachable` (`src/project/map.rs`), `the_report_of_a_refusal_says_the_errors_of_the_sources`, `a_source_without_identity_is_named_by_its_rank`, `a_loading_cancelled_between_two_stages_says_it_ended` (une migration tient la lecture d'un bloc le temps que l'essai annule), `a_loading_whose_peak_does_not_hold_is_refused_before_anything_is_read`, `an_object_removed_is_deferred_again`, `a_row_the_world_refuses_keeps_what_lies_under_it`, `a_row_the_world_refused_can_be_asked_again`, `a_mark_asked_again_links_its_children_across_passages` (sans budget : plusieurs passages, un seul document, l'ordre des frères), `a_cancellation_names_its_work`, `a_work_cancelled_before_it_begins_launches_nothing`, `an_object_projected_before_its_parent_goes_with_it`, `a_merge_by_steps_keeps_the_order_and_each_identity_once`, `a_merge_moves_long_ranges_in_one_step_each`, `a_compaction_by_steps_takes_out_only_what_is_taken` et `a_compaction_moves_long_ranges_in_one_step_each` (`src/project/expanded.rs`), `an_addition_after_a_rekeying_takes_the_new_types` (le gel des types partagé est repris quand le monde change de clés, `World::rekey`). Le monde des essais de projection garde sa hiérarchie (`World::keep_hierarchy`), comme celui du moteur | §12 |
| 16 | **La surface, accordée** : au §4, la signature du code est `apply_pending(track: TrackId, world: &mut World, budget: NanoDuration, service: &dyn SceneService) -> Result<ApplyProgress, ProjectionError>` (le budget en durée, l'hôte en paramètre, un refus de l'état de la scène en erreur) ; au tableau des signaux du §9, cinq codes neufs : `scene.already_projected`, `scene.nothing_asked`, `scene.component_not_projected`, `scene.order_key_unusual`, `scene.source_key_too_long`. `HandleReservation`, `ReservedSlices` et `SCENE_NODE_RANK` ne sont pas publics | §4, §9 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
