# Export web — 2. Exigences, réponses, existant, propriété, défauts locaux

Index : [003-export-web-sommaire-et-validation.md](003-export-web-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Exigences de l'étude de Trillion3D (`023`, partie `020-…`)

Les `EX-#` sont des propositions (T3D-1) ; ce design les pèse. « Chemin 1 » sauf mention.

| Id | Proposition | Réponse | Où |
|---|---|---|---|
| EX-1 | liste plate, parents avant enfants, identifiants uniques | retenue : l'export aplatit depuis la forme résolue de la scène ; un identifiant manquant ou en collision est fabriqué de façon stable et dit | §3.6 |
| EX-2 | mètres, Y vers le haut, main droite, Euler ou quaternions | retenue : conversions de la scène (`scene` §3.17) ; l'hypothèse « main droite » est vérifiée par l'essai d'aller-retour glTF | §3.6 ; `axes_round_trip_through_gltf` |
| EX-3 | une source résoluble par asset | retenue : `cook.output.get` (018) rend la source ; sinon une ligne de rapport | §3.7 |
| EX-4 | pas de géométrie virtualisée importée ; source triangulée | retenue : l'export part de la source triangulée ; Trillion3D recompile sa propre géométrie | §3.7 |
| EX-5 | 8 jeux d'UV, 4 influences, morphing, budget de triangles | retenue : réduction au plus proche, dite | §3.7 |
| EX-6 | matières dans le sous-ensemble métal-rugosité ; shaders libres non | retenue ; repli déclaré par le projet, ou refus dit | §3.8 |
| EX-7 | formats d'image et conventions | retenue : conversion par la cuisson du profil `web` | §3.7 |
| EX-8 | lumières déclarées, unités physiques | retenue ; disque et tube approchés par rectangle, dit | §3.9 |
| EX-9 | physique par type, forme, joints ; pas de corps dynamique imbriqué | **dépassée** : la simulation, physique comprise, tourne dans notre module avec la bibliothèque partagée (DEC-296, DEC-362) ; Trillion3D affiche seulement ; aucune contrainte d'imbrication | §3.1, §3.10 |
| EX-10 | flux du monde en cellules | retenue : correspondance des cellules de 017 ; sinon monde chargé d'un bloc, dit | §3.12 |
| EX-11 | caméras, ciel, image finale par paramètres nommés | retenue : tables de 024, 032, 369, 370 | §3.9 |
| EX-12 | son, interface, séquences, effets en données seulement | retenue : tout ce qui est code se refuse ou s'approche, dit | §3.10, §3.11 |
| EX-13 | logique en module `wasm32` sans fils, fichiers, horloge | retenue, et vérifiée par l'étape `web-target` | §3.13 |
| EX-14 | ensemble des appels de jeu employés | retenue : la liste des appels du pont se calcule à l'export | §3.13 |
| EX-15 | pas fourni par l'hôte ; physique à 1/60 ; lecture de la physique en retard | retenue pour le pas fourni ; la physique est la nôtre, donc ni 1/60 imposé ni retard de lecture ; la cadence suit DEC-116 | §3.13, §3.15 |
| EX-16 | état à garder en JSON | **écartée** : la sauvegarde garde notre format binaire versionné, encodé en base64 si le stockage de Trillion3D n'accepte que du texte | §3.17 |
| EX-17 | entrées en actions nommées | déjà tenue par le module d'entrées (029, DEC-352) | §3.13 |
| EX-18 | budgets du web vérifiés, réduits ou dits | retenue : règles de l'export, jamais du natif (T3D-3) | §3.4 |
| EX-19 | rapport de traduction, aucune perte silencieuse | retenue | §3.5 |
| EX-20 | export reproductible et versionné | retenue | §3.20 |
| EX-21 | l'export est une commande, avec progression et annulation | retenue | §9 |
| EX-22 | contraintes d'hébergement documentées | retenue, et vérifiées par `project.web.host.check` | §3.19 |
| EX-23 | licences des assets et du code livrés | retenue ; la licence de Trillion3D reste au mainteneur (question A) | §3.19 ; §13.6 |
| EX-24 | jeux d'essai exportables de bout en bout | retenue : `examples/p7-jeu` et trois scènes d'essai | §12.2 |
| EX-25 | le niveau écrit passe le lecteur de Trillion3D | retenue : essai avec son lecteur, lancé comme programme | §3.6 |
| EX-26 | relief, feuillage, routes en blocs de deltas | retenue : conversion depuis 030 (terrain) quand ce module est pris ; sinon sans objet | §3.12 |
| EX-27 | suivre les tables de renommage de Trillion3D | retenue : la table de correspondance écrit toujours les noms courants de la version épinglée | §3.14 |

### 2.2 Recommandations de l'étude d'export (`023`, partie `004-…`, §10)

| R | Réponse | Où |
|---|---|---|
| R1 WebGPU par variantes | chemin 2 | §3.30 |
| R2 compiler tôt pour `wasm32-unknown-unknown` | fait en P1 (étape `web-target`) ; étendue ici | §3.21 |
| R3 fil fourni | chemin 2 §3.26 ; chemin 1 §3.13 | — |
| R4 boucle appelée par l'hôte | §3.37 ; §3.13 | — |
| R5 deux binaires, budget, pas de mémoire 64 bits | §3.26, §3.28 | — |
| R6 Slang vers WGSL, deux validateurs | §3.31 | — |
| R7 peu de commandes d'API | §3.30 | — |
| R8 textures, cache, stockage | §3.32, §3.33 | — |
| R9 réseau, son, manette | §3.35, §3.36 ; chemin 1 : demandes (§3.18) | — |
| R10 brevets | §2.9 | — |

### 2.3 Questions de l'étude de Trillion3D et réponses

| Q | Réponse |
|---|---|
| Q-1 pivot de géométrie | glTF 2.0 binaire (GLB). L'export écrit les `extras` que le compilateur lit, dans le GLB de chaque asset (§3.7). |
| Q-2 pivot de scène | l'export **écrit directement** le document de niveau (version lue : 6) et le manifeste du projet, depuis la forme résolue de notre scène. Ni pilotage de l'éditeur, ni format de placements seuls. |
| Q-3 point d'entrée | le **lecteur de jeu de Trillion3D** (son « player »), plus notre module de jeu chargé par le chargeur demandé (§3.18, demande T3D-D1). Le mainteneur possède le lecteur ; le jeu exporté l'emporte dans son dossier. |
| Q-4 qui possède le convertisseur | `t3dd_export_web`, outil Rust de ce dépôt. Il lance le compilateur de Trillion3D comme programme séparé, lit ses événements JSON sur la sortie d'erreur, lui envoie l'annulation sur l'entrée (§3.7). |
| Q-5 chargement et interface du module | un point d'extension neuf du lecteur (demande T3D-D1). Interface : deux files circulaires en mémoire, poignées et tableaux plats, aucun appel par objet (§3.13). |
| Q-6 même `.wasm` en natif et au web | **non**. Le jeu natif est compilé en natif (DEC-203). Le module web vise `wasm32-unknown-unknown` ; les mods gardent leur interface commune (029). |
| Q-7 où tourne la logique | dans un **Worker** dédié, avec toute la simulation, physique comprise ; repli sur le fil principal en tranches bornées tant que la demande T3D-D1 manque (§3.13). |
| Q-8 rechargement, débogage, panique | rechargement d'un `.wasm` entier en développement seulement (029) ; noms de fonctions gardés dans une section à part, jamais livrés (DEC-067) ; une panique arrête le module, la page le dit, aucune reprise silencieuse (§3.38). |
| Q-9 état sérialisable en JSON | non requis (EX-16 écartée) : format binaire versionné de la sauvegarde. |
| Q-10 fonction sans équivalent | politique par **déclaration** de chaque module : gardée, réduite, perdue, avec cause ; l'auteur choisit par projet ce qui bloque (`project.web.block_on`) ; défaut : rien ne bloque sauf ce qui casse le jeu (logique, entrées) (§3.3, §3.4). |
| Q-11 qui comble un écart | une demande à Trillion3D si la fonction est commune à beaucoup de jeux ; sinon conversion en données chez nous ; sinon perdue et dite (§3.18). |
| Q-12 fidélité | le **comportement** est la cible (mêmes règles du jeu) ; l'image est approchée et mesurée (FLIP, `bench/web-fidelite`) ; aucun seuil visuel ne bloque l'export. |
| Q-13 licence de Trillion3D | question au mainteneur (A, §13.6). Le lecteur de Trillion3D part dans le dossier du jeu ; sa licence entre dans les avis de licences. |
| Q-14 physique | la même bibliothèque partagée (DEC-296, DEC-362), compilée **dans notre module** : aucune table de réglages de physique, aucune cuisson de formes par Trillion3D. Le résultat suit notre identité d'architecture étendue à `wasm32` (§3.16) ; entre deux cadences, deux mondes (§3.15). |
| Q-15 matières | sous-ensemble métal-rugosité et extensions glTF ; un graphe de matière se traduit vers le graphe de Trillion3D quand chaque nœud a son équivalent, sinon repli déclaré (§3.8). |
| Q-16 son | le module son du moteur de Trillion3D, pas le mixeur de son éditeur (§3.11). |
| Q-17 interface | décrite par données (016) ; convertie en éléments de page avec ARIA (§3.10). |
| Q-18 où se compile un modèle | **à l'export**, par le compilateur de Trillion3D lancé comme programme ; son cache adressé par contenu vit dans le dossier de sortie de l'export, réutilisé au réexport (§3.7). |
| Q-19 version de Trillion3D | un **commit épinglé** par projet (`project.web.trillion3d.commit`) ; les constantes de format se lisent du lecteur épinglé, jamais en dur ; le moteur web part copié dans le dossier du jeu (fonctionne hors ligne) ; une adresse de réseau de diffusion reste une option (§3.19). |
| Q-20 aller-retour | **sens unique**. Le niveau exporté n'est pas une source du projet. |
| Q-21 réseau et coordonnées | le réseau passe : notre module ouvre son transport depuis son Worker (`t3dd_net_browser`, 028) ; le lecteur doit seulement l'autoriser (demande T3D-D6) ; les coordonnées `f64` restent dans le module et partent en origines locales (§3.12). |
| Q-22 forme du terrain | notre forme reste (030) ; l'export la convertit vers les blocs de Trillion3D (§3.12). |
| Q-23 commit de Jolt | sans objet de comparaison : la bibliothèque compilée dans le module est celle que le moteur natif épingle ; le rapport écrit son commit (§3.10). |

### 2.4 Décisions reprises

| Décision | Ce qu'elle impose | Où |
|---|---|---|
| DEC-020, DEC-032, DEC-060 | deux exports ; web en P8 ; Trillion3D est une cible, nos noms partout | §3.1, §3.14 |
| DEC-025, DEC-057, T3D-3 | on bride seulement à l'export | §3.3, §3.4 |
| DEC-041 | logique compilée en WebAssembly | §3.13 |
| DEC-055, T3D-12 | demandes à Trillion3D réalisées par le mainteneur | §3.18 |
| DEC-063 | panneau dans l'éditeur | sommaire, « Dans l'éditeur » |
| DEC-067 | code livré illisible : symboles retirés | §3.21 |
| DEC-077 | compilateur de Trillion3D lancé comme programme | §3.7 |
| DEC-116 | cadence adaptée au moteur web et au navigateur | §3.15 |
| DEC-122 | égalité des maths traitée à l'export | §3.16 |
| DEC-142, DEC-148 | bloqué et visible ; aucune machine de référence | §3.4, §3.40 |
| DEC-203, DEC-353, DEC-361 | mods en WebAssembly, interface WIT, ABI réduite | §3.39 |
| DEC-210 | pas d'éditeur dans le navigateur | §1 |
| DEC-211 à DEC-215 | deux binaires, nuit isolée, navigateurs garantis, Basis, deux chemins | §3.26, §3.21, §3.19, §3.32 |
| DEC-233 | date du monde donnée par l'hôte | §3.16 |
| DEC-256 | XR reportée | §3.40 |
| DEC-296, DEC-362 | physique partagée avec le web | §3.10 |
| DEC-355 | WebTransport au web, WebSocket en repli | §3.36 |
| DEC-363 | aucun banc chez le joueur ; départ « moyen » | §3.15, §3.30 |
| DEC-366 | couche Swift et Kotlin seulement pour les boutiques ; tout le reste en Rust | §3.21 |

### 2.5 Ce que les autres specs attendent de l'export web (engagements reçus)

| Spec | Engagement | Réponse | Où |
|---|---|---|---|
| socle (`core`, décisions 021 et 022 point 2) | date du monde donnée par l'hôte ; « à trancher en P8b » : avant toute source, `WallClock::sample` rend l'époque comme une vraie date | **tranché** : avant toute source, `utc()` rend `None` et l'échantillon porte l'état `pending` ; l'hôte pose la source avant le premier pas | §3.16 ; règle à écrire dans la partie « temps » de `core` par le lot `export-web-raccord-socle` |
| socle (décision 040), commandes (décision 052) | entropie du navigateur avant toute graine, jeton du processus compris | tenu par l'hôte de la page | §3.16 ; essai `two_runs_draw_two_seeds` |
| socle (DEC-122) | dire, calcul par calcul, si l'export convertit, recalcule ou vérifie | tenu | §3.16 |
| socle §3.3, point 8 | la variante à fils ajoute `performance.timeOrigin` | tenu | §3.27 |
| boucle d'image (DEC-116) | cadence choisie, une fois par partie, écrite au relevé, dite au rapport | tenu | §3.15 |
| boucle d'image | pause, ralenti, pas-à-pas : correspondance au chemin 1 | tenu | §3.14 |
| ECS | correspondance objets ↔ document de niveau ; `rollback` au chemin 2 | tenu ; `rollback` gardé aux deux chemins, la simulation étant à nous ; profondeur bornée sans fils | §3.6, §3.36 |
| ordonnanceur §3.24 | réserve de Workers | tenu | §3.26 |
| commandes | table commande ↔ action de Trillion3D ; `WebStorage` ; pont `t3dd.link.v1` de l'hôte | tenu | §3.14, §3.33, §3.37 |
| réglages (`168`) | `setting.export` et schéma vers la table de correspondance | tenu | §3.14 |
| scènes | conversions de conventions depuis la forme résolue | tenu | §3.6 |
| espace de travail (DEC-212) | fichier d'outil de nuit de l'outil d'export | tenu | §3.21 |
| carte graphique `010` §3.24 | réalisation WebGPU, temps GPU au web | tenu (lot `export-web-webgpu-carte`) | §3.30 |
| présentation `011` | voie WebXR « se décide en P8b » | **tranché** : non, bloquée et dite (DEC-256) | §3.40 |
| shaders `013` | cible WGSL, deux validateurs | tenu (lot `export-web-shaders`) | §3.31 |
| chargement `017` | `BrowserFetch` avec plages | tenu | §3.34 |
| registre et cuisson `018` | cuiseur Basis du profil `web` ; sources triangulées | tenu | §3.7, §3.32 |
| interface en jeu `016` | éléments de page et ARIA ; accessibilité du chemin 2 « à décider en P8b » | **tranché** : arbre d'accessibilité caché en éléments de page | §3.10, §3.39 |
| son `020` | fil de l'`AudioWorklet` | tenu | §3.35 |
| particules `026` (R-PTC-12) | accueillir la correspondance des effets écrite par leur lot | tenu : un fichier par module (§3.14) | §3.14 |
| physique `027` | rejeu par îlot, prédiction « à décider (P8) » | **tranché** : gardés aux deux chemins (simulation à nous) ; profondeur bornée sans fils ; la table de 027 qui disait « perdue » au chemin 1 se précise (R-EW-5) | §3.36 |
| réseau `028` | prédiction « à décider (P8) » ; Trillion3D parle notre fil | **tranché** comme pour 027 ; au chemin 1, notre module parle notre fil lui-même (`t3dd_net_browser`) ; Trillion3D l'autorise seulement (T3D-D6) | §3.36, §3.18 |
| code de jeu `029` | carburant des mods « décision de P8 » ; rechargement du `.wasm` en développement | **tranché** : réécriture du module à l'export | §3.39 |
| image temporelle `032` | coupures | table chargée | §3.14 |
| niveaux de rendu `369` | départ web plafonné | appliqué | §3.30 |
| lumière indirecte `370` | table d'export | chargée | §3.9 |
| jeu livré `023` | `project.bundle.run` cible `web` | `project.web.plan` et `project.web.run` | §3.2 |
| brief P8b | graines tirées de l'entropie du navigateur, essai à deux exécutions | tenu | §3.16 |

### 2.6 Ce qui existe déjà et que ce design réutilise

| Existant | Où | Usage ici |
|---|---|---|
| crate vide `t3dd_export_web` | `crates/` | chemin 1 et partie commune |
| `t3dd_wasm_host` (029) | `crates/` | hôte des mods en natif ; même interface au web (§3.39) |
| étape `web-target` de la CI | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | étendue au module de jeu et à l'hôte |
| `StorageBackend`, `MemoryStorage` | commandes §3.17 | `WebStorage` s'y ajoute |
| horloge de la page par `quanta` | socle §3.3 | inchangée ; ajout de l'origine des fils |
| profil simulé WebGPU de la CI | `010` §3.24 | essais du chemin 2 sans navigateur |
| `project.bundle.run` | `023` | appelle l'export pour la cible `web` |
| `cook.release` profil `web`, `cook.output.get` | `018` | assets |
| tables « Export web » des specs validées | chaque spec | deviennent les déclarations (§3.3) |
| lecteur, moteur et compilateur de Trillion3D | dépôt de Trillion3D | lancés ou copiés, jamais liés (DEC-077) |

### 2.7 Qui possède quoi

| Sujet | Possesseur |
|---|---|
| plan, vérification, rapport, déclarations, table de correspondance, conversion, demandes à Trillion3D, serveur de développement, essai d'un hôte | cette spec, `t3dd_export_web` |
| moteur dans le navigateur : programme hôte, binaires, réalisation WebGPU, `WebStorage`, chargement par HTTP, son, entrées | cette spec, `t3dd_export_webgpu` et `t3dd_web_host` |
| commande de production, cibles, signature | `023` |
| profil `web` de chaque cuiseur | `018` (forme) ; chaque domaine (cuiseur) |
| déclaration de sortie web d'un module, sa ligne de correspondance | le module, dans un fichier neuf de `t3dd_export_web/src/map/` écrit par son lot |
| client réseau du navigateur | `028` (`t3dd_net_browser`) |
| interface des mods | `029` |
| ce qui manque à Trillion3D | le mainteneur, sur la liste de §3.18 |

### 2.8 Face à Unreal, choix par choix

| Choix | Unreal | Ici | Gain |
|---|---|---|---|
| Cible web | aucune depuis 4.24 | deux chemins | un jeu jouable dans un navigateur |
| Voie vers le navigateur | diffusion de l'image, une instance et un encodeur par joueur | fichiers statiques | aucun serveur de jeu |
| Latence | aller-retour réseau à chaque geste | entrée lue sur place, avant la simulation | `bench/web-latence` |
| Image | vidéo compressée | rendu sur place | `bench/web-fidelite` |
| Ce qui manque | rien n'est dit | vérification avant l'export, par navigateur | `no_silent_loss` |

### 2.9 Brevets

| Sujet | État | Ce que fait la spec |
|---|---|---|
| Chargement d'assets selon l'état de jeu venu d'un serveur (demande US 2024/0335746) | publiée, aucun brevet accordé vu (`002` §3) | notre flux suit la caméra et la zone (017) ; lecture du conseil avant le lot `export-web-chargement` (DEC-214) |
| Rendu 2,5D en flux (US 10,987,579) | non relu | même lecture du conseil |
| Ordonnancement de la cadence par la moyenne (US 9,811,874, vu par 369) | — | la cadence web se choisit une fois par partie, sans boucle sur la moyenne (§3.15) |
| Transcodage Basis, KTX 2.0 | Apache-2.0, contribué à Khronos | aucun brevet de tiers vu ; lecture du conseil |
| Réécriture d'un module pour compter son carburant | technique ancienne et publique (comptage d'instructions) | aucun brevet vu ; lecture du conseil avant le lot `export-web-mods` |

### 2.10 Défauts locaux

| Id | Défaut | D# | Réponse | Vérification |
|---|---|---|---|---|
| `EW-F1` | Unreal n'a aucune cible web | hors liste | deux chemins | `example_game_starts_in_a_browser` |
| `EW-F2` | coût d'un serveur par joueur | hors liste | fichiers statiques | `exported_folder_is_static` |
| `EW-F3` | latence du réseau dans chaque geste | D15 | rendu et entrées sur place | `bench/web-latence` |
| `EW-F4` | image dégradée par la vidéo | hors liste (C-11) | rendu sur place | `bench/web-fidelite` |
| `EW-F5` | infrastructure obligatoire | hors liste | hôte statique ; serveur de développement fourni | `host_check_tests_range_requests` |
| `EW-F6` | hors ligne impossible | hors liste | moteur web copié dans le dossier ; cache OPFS au chemin 2 | `exported_game_runs_offline_after_first_visit` |
| `EW-F7` | aucun moteur web lu ne dit ce qu'il perd (`002` §2) | hors liste | déclarations, vérification, rapport | `no_silent_loss` |
| `EW-F8` | scripts de Trillion3D sur le fil principal (`015` §1.2) | D2 | module de jeu dans un Worker | `game_module_runs_off_main_thread` |
| `EW-F9` | un appel du jeu au moteur par objet coûte cher entre WebAssembly et JavaScript | D4, D7 | pont en files circulaires, un passage par pas | `bridge_crossings_per_step_are_bounded` |
| `EW-F10` | rattrapage de la physique de Trillion3D borné à 4 pas (`015` §7) | D15 | dit au rapport ; cadence choisie en conséquence | `catchup_limit_is_reported` |
| `EW-F11` | compilateur de Trillion3D construit sur macOS arm64 seulement | hors liste | bloqué et visible ailleurs ; demande T3D-D8 | `export_on_unsupported_host_is_blocked` |
| `EW-F12` | un hébergeur sans en-têtes d'isolation retire les fils (Godot, Trillion3D) | D2 | deux binaires ; Document-Isolation-Policy en plus | `isolation_by_either_header` |
