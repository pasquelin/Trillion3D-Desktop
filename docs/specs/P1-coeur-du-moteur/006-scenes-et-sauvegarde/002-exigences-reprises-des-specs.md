# scene — 2. Exigences reprises des specs … Ce que les autres designs attendent de celui-ci
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### `004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`

Les exigences EX-1 à EX-20 sont celles du monde : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` y répond (§2 de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`). Ce design
répond à celles du document.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-21` un document ancien se relit ; ce que le code ne sait pas lire n'est jamais lu de travers en silence ; le refus nomme le domaine et la version | §3.5 : version de format et version par bloc de composant ; un bloc qu'aucune migration ne sait monter, ou plus récent que le code, est gardé tel quel, en lecture seule, et nommé (type, version lue, version du code, fichier, ligne) ; le reste du document s'ouvre |
| `EX-22` chaque conversion couverte par un test sur un document de chaque version ; l'état de conversion se lit sans lire le code | §3.5 : un pas de migration est déclaré avec son exemple avant et après ; un test exige un exemple par pas ; `scene.describe` et `scene.migration.list` |
| `EX-23` ce que le code ne connaît pas est conservé ou signalé, jamais perdu sans message | §3.6 |
| `EX-24` changer un défaut ne change pas en silence le sens des documents | §3.7 : valeurs gravées ; un champ nouveau est rempli par un pas de migration qui déclare sa valeur |
| `EX-25` un renommage n'empêche pas de relire un ancien document et ne coûte rien à qui n'ouvre que des documents à jour | §3.5 : alias de type, de champ et de variante (`004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14), consultés seulement quand un nom lu est inconnu |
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
| `Q-22` le nom lisible est-il une donnée comme une autre | oui : un champ de l'objet, séparé de l'identité et du fichier ; projeté dans le composant `Name` de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` |

### `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`

Les autres exigences (déclaration, surfaces, sécurité, réglages) sont à `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` et
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`.

| Exigence ou question | Prise en compte |
|----------------------|-----------------|
| `EX-8` commandes destructrices marquées, essai à blanc, transaction annulable ; appels de modification d'un client externe transactionnels par défaut | toute modification du document est une commande `edit` : un pas par appel et par document, sans rien à demander (§3.14) ; l'essai à blanc rend le changement calculé par l'édition pure, sans l'appliquer (§3.14) ; les commandes `destroy` sont rares et nommées (§9) |
| `EX-10` événements abonnables, dont le changement de scène | `scene.changed`, `scene.opened`, `scene.loaded`, `scene.saved`… (§9) |
| `EX-11` une suite de commandes se rejoue avec le même résultat | identités tirées de la source du contexte de commande, mêmes identifiants au rejeu ; refaire ne tire rien de neuf (§3.8, §3.14) |
| `Q-3` commandes, tampons différés et transactions | une commande `scene.*` change le document à la frontière, pousse un pas, puis projette dans le monde par les mêmes changements que tout le monde (`insert_reflected`, `CreationBatch`) ; le tampon différé de l'ECS n'est pas un pas (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.1) |
| `Q-5` garanties sur plusieurs commandes | `command.batch {atomic}` de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` : un pas par document touché ; ce design fournit l'inverse de chaque pas pour le retour arrière (`StepSink::rollback_scope`) |
| `Q-10` référence stable à une entité pour une IA | `ObjectRef` : identifiant stable, chemin dans un document, ou poignée de session ; formes textuelles en §3.8 |
| `Q-12` essai à blanc d'un effet qui dépend de la simulation | le plan d'une commande `scene.*` décrit le document après l'édition et les entités que la projection créerait, retirerait ou toucherait ; il ne simule aucune frame (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.6) |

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

### Notions de Trillion3D (propositions pesées)

| Proposition | Prise en compte |
|-------------|-----------------|
| `EX-6` une action d'édition = un pas, identité du pas par l'appel | §3.14, avec `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.1 |
| `EX-7` historique lisible et pilotable par document | `history.*` (§9) |
| `EX-8` le document est la vérité, le moteur la projection, résultat lu dans le document | §3.3, §3.11 ; l'exception « l'objet mène pendant un glisser » n'existe pas ici (§3.11) |
| `EX-17` source d'identifiants et de temps injectable, session exportable | §3.8 : aucune horloge ni hasard dans le module ; la graine vient du contexte |
| `EX-18` essai à blanc général | §3.14 |
| `EX-20` migration de format à la lecture, version explicite | §3.5, avec des versions par type en plus |
| `Q-3` conventions de données (unités, axes, angles, couleurs, chemins, identifiants) | le format n'a **pas de convention à lui** : chaque valeur s'écrit dans l'unité que la réflexion déclare pour son champ (`#[reflect(unit)]`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14), dans le repère des maths du moteur (`t3dd_math`) ; les rotations s'écrivent en quaternion (aucun ordre d'angles à deviner), les positions en `f64` sans perte, les chemins relatifs au projet, les identifiants en `<16 hex>-<16 hex>` (§3.4, §3.8). Les conversions vers les conventions de Trillion3D (mètres, degrés en angles d'Euler XYZ, y vers le haut, `#rrggbb`) se font à l'export (P8b, `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`) |
| `Q-4` format de projet et de scène | le moteur n'ouvre pas le format de scène de Trillion3D ; il a le sien (§3.4) ; produire le format de Trillion3D relève de l'export (P8b), depuis la forme résolue (§3.17) |
| `Q-10` ce qui est annulable, et le sens de l'historique | est annulable toute commande `edit` sur un document, un pas par appel et par document (§3.14) ; ne le sont pas les commandes `control` sur le monde vivant (`entity.*`, `component.*`, de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`), ni les changements différés de l'ECS, ni les transactions de l'éditeur autres que des lots de commandes (`command.batch`, un pas par document touché). `history.list` et `history.undo {step, cascade}` ont **le même sens pour tous les documents** (scènes, puis matières et interfaces), parce que la pile est générique (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.2) ; ce que Trillion3D appelle « revenir à un pas » est `history.undo {step, cascade: true}` |

### Ce que les autres designs attendent de celui-ci

La réponse point par point est en §13 (« Réponses aux attendus
des autres designs »).

| Attendu | Réponse |
|---------|---------|
| `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.8.1, §3.15, §13 : `StepSink` et `UndoEntry`, l'édition pure qui sert le plan d'un essai à blanc, la forme textuelle d'`ObjectRef`, la source d'identifiants d'un document, l'historique propre à la piste qui tient le document ; la ligne « document de scène » de son §3.15 | §3.14, §3.8, §3.15, §4, §9 |
| `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.9 : état restaurable de la source d'identifiants ; ce qui est gardé d'un composant d'un module absent | §3.8, §3.6 |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.15 : format, versions, migration, inconnues, défauts, compositions, identités, liens, annulation, projection, calendrier de chargement, chemin lisible, fusion ; le lecteur à événements `ReflectReader` et son réceptacle des champs inconnus ; la forme de réservation des handles ; quelle commande crée un monde et sa piste | §3.3 à §3.15 |
| `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §13 : source « scène » par monde, `scope = track` seulement ; `scene.setting.*` ; rien de perdu ; un lecteur de valeurs commun | §3.16, §3.4 |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.4, §3.8, §13 : une piste naît avec son monde, en pause ; quand la relancer ; le nœud S4 du lot de service ; le mode `at_once` ; un écrivain par document | §3.11, §3.12, §3.15 |

