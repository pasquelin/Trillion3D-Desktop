# Monde ouvert — 2. Exigences, réponses, existant, face à Unreal, défauts locaux (partie 1)

Index : [003-monde-ouvert-sommaire-et-validation.md](003-monde-ouvert-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Exigences de l'étude `001` (§14)

| Exigence | Réponse | Section |
|---|---|---|
| `EX-1` une cellule ne bloque jamais une image | préparation en fond (017) ; entrée au point de service sous budget ; en retard, le lointain reste | §3.6, §3.7 |
| `EX-2` ni ramasse-miettes ni parcours du monde | retrait par lot de lignes de l'archétype ; instances retirées par bloc | §3.6 |
| `EX-3` activation parallèle, étalée, sous budget | lots de colonnes ; budget en part de l'image (`world.activate.budget_fraction`) ; débit exigé §3.6.1 | §3.6 |
| `EX-4` chargements en vol suivant la mesure | octets en vol bornés par le débit et la latence lus dans `IoStatus` de 017 | §3.5 |
| `EX-5` hystérésis | portée de sortie = portée × (1 + `world.stream.hysteresis`) ; temps de présence minimal | §3.4 |
| `EX-6` serveur en streaming par défaut | sources du serveur = union des sources des clients ; `world.server.stream = true` | §3.8 |
| `EX-7` bascule du lointain quand la cellule est prête | « prête » = pages résidentes au niveau voulu (017) et pipelines prêts (013) | §3.11 |
| `EX-8` lointain masqué par morceau | chaque grappe garde l'index de sa cellule fille ; masque lu par la passe de tri de 014 | §3.11 |
| `EX-9` objets posés : identité stable, écart | empreinte (graine, cellule, règle, rang) ; écart `t3dd.cell_delta.v1` | §3.9, §3.10 |
| `EX-10` décor sans objet de jeu, promu à la demande | instances de 014 ; `world.instance.promote` | §3.9 |
| `EX-11` un seul système d'origine ; option d'origine mobile | `WorldPosition` absolue ; `world.origin.mode` | §3.14 |
| `EX-12` joueur immobile : aucun travail | quantum de source ; aucun nœud sans travail | §3.4, §5 |
| `EX-13` couches à trois états, répliquées, injectées | §3.12 ; réplication par 028 | §3.12 |
| `EX-14` sous-mondes placés | fondus à la cuisson ou chargés entiers ; édition en place | §3.13 |
| `EX-15` édition d'un monde plus grand que la mémoire | index des descripteurs, régions, épingles, carte réduite, lointain au-dessus | §3.15 |
| `EX-16` lointain incrémental et réparti | clés de contenu ; tâches de cuisson de 018 | §3.11 |
| `EX-17` tout par commandes | §9 | §9 |
| `EX-18` une seule file pour monde et génération | la règle légère de 030 tourne dans la préparation de la cellule | §3.9 |

### 2.2 Questions de l'étude `001` (§14)

| Question | Réponse | Section |
|---|---|---|
| `Q-1` taille et portée par défaut | 64 m au niveau 0, portée 256 m, niveaux qui doublent ; réglables ; le banc `prep-monde-cle` confirme | §3.2 |
| `Q-2` autorité en retard sous le joueur | jamais de gel ; lointain et collision grossière ; politique réglable (`degrade` par défaut, `slow`, `block` pour un écran de chargement) | §3.7 |
| `Q-3` critère de bascule | erreur projetée à l'écran | §3.11 |
| `Q-4` source du lointain | niveau 0 depuis les objets d'origine ; niveau n+1 depuis les grappes du niveau n | §3.11 |
| `Q-5` où vit la construction | `t3dd_world_build`, outil | §3.1 |
| `Q-6` décor vers objet de jeu | promotion dans la même image ; notée dans l'écart | §3.9 |

### 2.3 La demande `R-TV-20` de 030

030 (§3.39) produit les fiches `ObjectPlacement` (asset, placement relatif à la cellule, rang, graine,
emprise, drapeau `interactive`). La règle lourde les range dans la sorte cuite `vegetation_cell` ; la
règle légère les rend à l'arrivée de la cellule. 030 demande au monde ouvert : la naissance (entité si
`interactive`, sinon instance de 014 sans entité) et la sauvegarde dans l'écart de cellule.
**Réponse : §3.9 et §3.10.** Le repli de 030 (pose par l'éditeur seulement) devient inutile une fois
le lot `monde-ouvert-objets-poses` livré.

### 2.4 Exigences du brief du chantier

| Exigence | Réponse |
|---|---|
| T-IO-9 : texture virtuelle du terrain et lointain par le même producteur | le constructeur de lointain et la carte réduite rendent par le rendu hors ligne de 014 ; 030 garde sa texture virtuelle |
| T-RND-39 : ombre lointaine relative à la caméra | table des décalages de cellule (§3.14), lue par 024 |
| T-IA-4 : événements d'activation, cellules = unités de tuiles de navigation | `world.cell_activated`, `world.cell_deactivating` ; la navigation range ses tuiles par `CellKey` |
| T-RND-26 : océan, rivières | hors de cette spec : 030 et la spec de l'eau ; la cellule porte leurs données de présentation |
| T-PHY-3 : origine locale de la physique et arbre fixe | corps cuits de 027 ; régions de 027 placées en `f64` |
| T-CAO-4, T-CAO-6 : maquettes de très grande taille | une maquette est un monde à une grille 3D ; projection partielle de 006 |
| T-JEU-19 : sauvegarde par écarts, partie chargée cellule par cellule | §3.10 ; la sauvegarde de partie de 029 range les écarts |

### 2.5 Décisions du mainteneur reprises

| Décision | Effet ici |
|---|---|
| DEC-069 | Unreal est le minimum ; chaque gain a son banc (§1) |
| DEC-101 | module `world` au choix du projet ; éteint : rien ; un nouveau projet ne l'a pas actif par défaut (petits mondes) |
| DEC-169 | une cellule d'autorité entre à un pas daté, le même sur toutes les machines |
| DEC-195 | deux sortes de contenu par cellule |
| DEC-196 | lourd à la cuisson, léger en jeu ; même graine, mêmes octets |
| DEC-198 | origine mobile en option ; serveurs par zones en P9 |
| DEC-208 | aucune région verrouillée dans l'éditeur ; la présence vient de 366 |
| DEC-217 | `CellKey` 64 bits par défaut ; option `cell-key-128` |
| DEC-264 | aucune promesse de 030 ni de 006 n'est retirée |
| DEC-313 | état de l'art vérifié : étude `002` |
| DEC-322 | aucun amendement : les précisions vont dans le texte |
| DEC-360 | cette spec, crate `t3dd_world` |

### 2.6 Ce qui existe déjà et que ce design réutilise

| Existant | Où | Usage ici |
|---|---|---|
| `CellKey64`, `CellKey128`, `CellCoords`, forme texte `L3:12,-4,0` | `crates/t3dd_ecs/src/identity/cell_key.rs` ; ECS §3.22 | clé de toutes les cellules |
| `BatchOrigin::Cell { cell, version }`, lots de création réemployés | ECS §3.22, lots 052 et 053 | entrée de l'autorité |
| `WorldPosition`, `WorldAffine`, `relative_to` | `t3dd_math`, socle | positions, origine de rendu |
| chargeur d'assets, classes de lecture, `IoStatus`, résidence, étape `prepare` | 017 | lecture des paquets de cellule ; latence mesurée |
| format `t3dd.cell_delta.v1`, base par empreinte, base périmée gardée | 006 §3.22.1 | écarts de cellule |
| tranches par identifiant, projection partielle `scene.projection.add` | 006 §3.20 | édition d'un monde plus grand que la mémoire |
| compositions et instances de scène | 006 §3.6 | sous-mondes placés |
| `PlacementRule`, `run_rule`, `ObjectPlacement`, `project_vegetation_cell` | 030 §3.39 | objets posés |
| `CellFilter`, cellules accordées et confirmées | 028 §3.12, §3.13 | serveur |
| blocs d'instances immobiles, liste des mobiles | 014 §3.10 | décor sans entité, masquage |
| hiérarchie de grappes hors ligne | `t3dd_geometry` (014) | lointain par fusion |
| formes cuites, régions de simulation | 027 §3.8.2 | corps fixes d'une cellule |
| niveaux de rendu | 369 | valeurs par niveau des portées et du lointain |
| travaux de fond reprenables | commandes P1 (`job.*`) | construction du lointain |

### 2.7 Qui possède quoi

| Donnée ou action | Propriétaire | Les autres |
|---|---|---|
| grilles, rangement, index des cellules | **ce design** | 028 lit la taille de cellule (`net.interest.cell_size = auto`) |
| sources de streaming, cellules voulues, file | **ce design** | 017 reçoit les demandes de paquets ; 367 ajoute des sources anticipées |
| lecture des paquets, résidence des pages | 017 | ce design demande et lit l'état |
| état des cellules (absente → active) | **ce design** | navigation, physique, son, jeu lisent les événements |
| entrée et sortie des entités | ECS (mécanisme) ; **ce design** (quand) | — |
| instances immobiles | 014 (stockage et dessin) ; **ce design** (quand, lesquelles) | — |
| corps fixes | 027 (restauration) ; **ce design** (quand) | — |
| objets posés : fiches | 030 | — |
| objets posés : naissance, identité, promotion | **ce design** | — |
| format des écarts | 006 | — |
| contenu des écarts d'un monde ouvert, migration de version de génération | **ce design** | 029 range les écarts dans la sauvegarde de partie |
| lointain : couches, construction, bascule, masque | **ce design** | 014 dessine ; 021 fournit les voxels |
| couches de contenu | **ce design** | 028 réplique leur état |
| pertinence réseau | 028 | lit les cellules accordées |
| valeurs par niveau de rendu | 369 | ce design déclare les réglages |
| présence et édition à plusieurs | 366 | — |

### 2.8 Face à Unreal, choix par choix

| Fonction d'Unreal | Notre réponse | Mieux ? |
|---|---|---|
| partition en un monde, grilles nommées, grille hiérarchique | grilles nommées, niveaux qui doublent, `CellKey` à niveau | égal en fonction ; clé entière commune au réseau et à la sauvegarde |
| sources à forme, priorité, état visé, grilles ciblées | idem + vitesse, prédiction `r + v × L`, hystérésis | oui (`MO-F6`) |
| file triée, 4 cellules en vol | file triée par priorité, niveau, erreur projetée, échéance ; en vol réglé par mesure | oui (`MO-F5`) |
| ajout au monde un niveau à la fois, sur le thread de jeu | lots de colonnes en parallèle, étalés dans une part de l'image | oui si `bench/cmp-traversee` montre zéro gel et pas plus de saccades qu'en traversée sans streaming (`MO-F3`) |
| édition d'un Level Instance dans son contexte | édition en place, placements chargés seulement (§3.13) | égal ; tout pilotable |
| ramasse-miettes après déchargement | aucun | oui (`MO-F2`) |
| gel en retard | lointain et collision grossière | oui (`MO-F1`) |
| serveur sans streaming par défaut | streaming par défaut | oui (`MO-F7`) |
| HLOD : six types de couche | instances, fusion par grappes, coque, briques, image ré-éclairable, à soi | égal ou mieux (grappes) |
| échauffement de 5 images | « prête » lue (pages, pipelines) | oui (`MO-F8`) |
| HLOD par cellule entière | masque par cellule fille | oui (`MO-F9`) |
| destruction dans le HLOD | masque par objet d'origine dans la grappe | égal, sans reconstruction |
| constructeur réparti, reprise | tâches de cuisson réparties de 018, clés de contenu | égal ; incrémental par cellule |
| couches de contenu, couches injectées | idem, commandes | égal ; tout pilotable |
| sous-mondes placés, figés | compositions de 006, fondues à la cuisson ou entières | égal |
| un fichier par objet | tranches par identifiant (006) | oui (fichiers lisibles, peu nombreux) |
| descripteurs, régions, épingles, carte réduite | index des descripteurs, régions par commande, carte réduite cuite | oui (tout pilotable) |
| grandes coordonnées hybrides, ancien recentrage | un seul système ; origine mobile en option des régions | oui (`MO-F11`) |
| géométrie sans objet (greffon) | cas de base | oui (`MO-F12`) |
| génération autour des sources, planificateur à part, sans sauvegarde | même file ; identité ; écarts | oui (`MO-F10`, EX-18) |
| persistance des niveaux (greffon) | écarts de cellule (006) | oui |
| sources enregistrées pour le rejeu | les sources sont des composants : le rejeu les rejoue | égal |

### 2.9 Défauts locaux de l'étude

| Défaut | Réponse | Vérification |
|---|---|---|
| `MO-F1` gel en retard | §3.7 | `late_cell_never_blocks_a_frame` ; `bench/cmp-traversee --disque lent` |
| `MO-F2` ramasse-miettes | §3.6 | `cell_unload_touches_only_its_rows` |
| `MO-F3` activation séquentielle | §3.6 | `prep-monde-activation` |
| `MO-F4` code par objet à l'entrée | §3.6 : réactions par le journal des entrées | revue ; `activation_runs_no_per_object_code` |
| `MO-F5` chargements fixes | §3.5 | `prep-monde-prediction` |
| `MO-F6` pas d'hystérésis | §3.4 | `edge_oscillation_loads_once` |
| `MO-F7` serveur actif en entier | §3.8 | `server_streams_by_default` |
| `MO-F8` échauffement fixe | §3.11 | `hlod_switch_waits_pages_and_pipelines` |
| `MO-F9` bascule par cellule entière | §3.11 | `prep-monde-lointain` |
| `MO-F10` objets générés perdus | §3.10 | `placed_object_change_survives_reload` |
| `MO-F11` deux systèmes d'origine | §3.14 | `prep-monde-precision` |
| `MO-F12` décor alourdi d'objets | §3.9 | `prep-monde-activation` (cellule de rochers) |
| `MO-F13` travail à l'arrêt | §3.4 | C-5 `idle_world_costs_nothing` |
