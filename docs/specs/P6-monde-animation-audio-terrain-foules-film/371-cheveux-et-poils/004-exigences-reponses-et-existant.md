# Cheveux et poils — 2. Exigences, réponses, existant, nos choix, brevets, nos risques

Partie du design `003-cheveux-et-poils-sommaire-et-validation.md`.

## 2. Exigences reprises des specs

### 2.1 Exigences de la spec (§14)

| # | Exigence | Réponse du design | Où |
|---|---|---|---|
| EX-1 | brins, cartes et maillages dans un seul asset, par groupe et par niveau | l'asset `hair` porte les trois, cuits ensemble ; un groupe choisit sa forme par niveau | §3.3, §3.8 |
| EX-2 | brins rastérisés en calcul par défaut, bornés, repli ailleurs | rastériseur différé à atomique 64 bits ; replis 32 bits, puis lignes matérielles, puis cartes | §3.12, §3.13 |
| EX-3 | niveau de détail continu par défaut | préfixe de l'ordre aléatoire, épaisseur compensée, transition par faisceau | §3.5, §3.14 |
| EX-4 | rien ne se recalcule quand rien ne bouge | drapeaux de changement par instance ; passes sautées ; visibilité réutilisée | §3.10, §5 |
| EX-5 | ombre propre indépendante du nombre de lumières | visibilité cuite par point plus volume de densité | §3.16 |
| EX-6 | attache cuite, sans asset à part | l'attache est un produit de cuisson du couple (chevelure, maillage) ; changer de maillage relance la cuisson incrémentale | §3.7 |
| EX-7 | simulation sur la carte, un passage pour toutes les chevelures, bornée | un lancement par étape du solveur pour tous les guides actifs ; borne `hair.sim.points_max` | §3.20, §3.21 |
| EX-8 | flux par pages actif par défaut, mémoire bornée par `017` | pages par préfixe, demandées au budget unique de `017` | §3.5, §6 |
| EX-9 | cartes générées en Rust, reproductibles | générateur dans `t3dd_hair_cook`, graine tirée du contenu | §3.8 |
| EX-10 | une voie propre pour la fourrure | poils courts générés à la cuisson, même rastériseur, coques au très loin | §3.25 |
| EX-11 | chevelure animée importée jouée par le séquenceur | sorte `hair_cache` cuite, piste de `367` | §3.26 |
| EX-12 | tout réglable, tout pilotable | réglages `hair.*`, commandes `hair.*` | §9 |
| EX-13 | rayons sur brins là où le matériel le porte | sphères balayées, courbes de Metal, boîtes ailleurs | §3.19 |
| EX-14 | rendu de référence hors temps réel des brins | le film de `367` à son niveau sans plafond, avec les rayons du §3.19 | §3.19 |

### 2.2 Questions de la spec (§14), et la réponse prise

| # | Question | Réponse |
|---|---|---|
| Q-1 | un échantillon et un filtre, ou trois couches ? | **les deux, par niveau** : un échantillon et le filtre jusqu'à `moyen` ; trois couches à `haut` et `sans plafond` ; le banc tranche le seuil (`hair.raster.layers`) |
| Q-2 | visibilité cuite, volume de densité, ou les deux ? | **les deux** : la visibilité cuite donne l'ombre propre ; le volume donne l'ombre sur la peau et l'occlusion du ciel ; l'opacité profonde n'existe qu'au niveau sans plafond |
| Q-3 | quel solveur, et où le couper ? | **tiges de Cosserat stables** pour les guides ; coupé sous une couverture à l'écran (`hair.sim.min_screen_fraction`) ; au-delà, peau seule |
| Q-4 | fourrure : coques ou brins ? | **brins courts générés** jusqu'au loin, **coques** au très loin ; question au mainteneur sur le défaut pour les foules d'animaux (§13.5, A) |
| Q-5 | cartes générées par défaut ? | **oui**, à la cuisson, pour tout asset qui n'apporte pas les siennes ; une recette peut les couper (`cards = none`) |
| Q-6 | brevets | voie différée sans grappe de profondeur ni couleur accumulée (§2.9) ; le conseil relit avant le lot |

### 2.3 Recommandations de la recherche

R1 à R9 sont toutes reprises. R3 garde les brins épais elliptiques comme option éteinte, à mesurer.
R8 laisse au mainteneur le choix du défaut pour les foules d'animaux (§13.5, A).

### 2.5 Décisions du mainteneur reprises

| Décision | Ce qu'elle impose ici |
|---|---|
| DEC-069 | chaque banc publie son chiffre, face à son budget, avec la machine |
| DEC-071 | aucune formule ni structure copiée d'un autre code ; le modèle de fibre est à nous (§3.15) |
| DEC-101 | modules au choix du projet : `hair`, `hair_simulation`, `hair_fur` (§3.2) |
| DEC-136 | multijoueur par défaut : apparence tirée de l'état répliqué ; simulation cosmétique |
| DEC-142, DEC-148 | tous les chemins écrits ; choisis par capacités lues ; jamais un nom de machine |
| DEC-159, DEC-162 | cheveux et fourrure en brins pour les personnages ; cartes en repli de palier |
| DEC-166 | les brevets des cheveux sont lus avant d'écrire (§2.9) |
| DEC-264 | aucune promesse retirée sans le mainteneur |
| DEC-313 | état de l'art vérifié sur internet |
| DEC-332 | cuiseur dans le programme de cuisson ; livraison incrémentale si la recuisson complète donne les mêmes octets ; le conseil relit avant un lot à brevet |
| DEC-334 | le vent vient du champ météo du ciel |
| DEC-348, DEC-363 | cinq niveaux ; valeurs par niveau dans la déclaration du réglage |

### 2.6 Ce qui existe déjà et que ce design réutilise

| Existant | Spec | Usage ici |
|---|---|---|
| import Alembic, sorte `hair_curves` (points, largeurs, guides, attributs) | `018` §3.39.1 | entrée unique du cuiseur |
| recettes et valeur `as` | `018` §3.51 | recette `hair` : `cards`, `fur`, `guides_ratio`, `bind_to` |
| cuisson incrémentale par contenu, programme à part | `018`, DEC-332 | cuiseur `t3dd_hair_cook` |
| budget unique de la mémoire diffusée | `017` §3.26 | pages de brins par préfixe |
| sommets déformés (position courante et précédente) | `019` §3.31 | racines des brins, vitesse |
| ordre dans l'image | `019` §3.35.2 ; `014` §3.21 | passes contribuées après la peau, avant la section `Geometry` |
| collisionneurs d'effets, champs | `027` §3.16, §3.17 | collisions et souffles des guides |
| fenêtre météo, fait `weather_wind_calm` | `024` (partie 013) | vent ; sommeil de la simulation par calme |
| arbre des lumières, échantillon de lumière | `015` | éclairage des échantillons de brins |
| classes déclarées | `015` §3.20 | classe des cartes |
| masques de pixel (un seul écrivain), objets fins | `032` (partie 008), §3.25 | demande au §13.3 |
| graphe de rendu | `012` | toutes les passes |
| préparation des pipelines | `013` | variantes au chargement |
| réglages, profils, niveaux | `163`, `369` | `hair.*` |
| pistes, film, monde isolé | `367` | cache de chevelure ; rendu de référence |

### 2.7 Qui possède quoi

| Chose | Propriétaire | Ce design |
|---|---|---|
| lecture du fichier Alembic | `018` | lit la sorte `hair_curves` |
| cuiseur des cheveux (guides, grappes, ordre, compression, attache, cartes, maillage, fourrure, tables) | **ce design** | l'écrit |
| déformation de la peau | `019` | lit |
| rendu des brins : élimination, niveau, visibilité, éclairage, composition | **ce design** | l'écrit |
| modèle de fibre et sa table de diffusion multiple | **ce design** | l'écrit ; branche sur l'échantillon de lumière de `015` |
| classe de matière des cartes | **ce design** la déclare | `015` la range dans sa table |
| ombre des cheveux sur eux-mêmes et sur la peau | **ce design** | l'écrit |
| cartes d'ombre du décor | `024` | y dessine un proxy (§3.17) |
| simulation des guides | **ce design** | l'écrit |
| collisionneurs et champs | `027` | lit |
| vent | `024` | lit |
| masques de pixel | `015` (écrivain unique) | publie une image de couverture que `015` lit |
| agrandisseur et historique | `032` | publie profondeur, vitesse et couverture |
| niveaux | `369` | donne ses valeurs |
| piste et film | `367` | déclare la piste du cache de chevelure |
| codec des positions du cache de chevelure | `019` (codec de l'animation, demande commune avec `027`) | demande R-CHV-11 ; aucun codec propre |
| cache de géométrie (cuisson et lecture) | `019`, à prendre (R-CHV-10) | s'y attache quand il existe |
| guides tirés d'os, rig | pose de `019` | lit les matrices d'os (R-CHV-9) |

### 2.8 Nos choix, un par un

| Sujet | Ici | Gain |
|---|---|---|
| visibilité | calcul différé, 1 échantillon et filtre, 3 couches aux niveaux hauts | ms et mémoire (`bench/cheveux-rasterisation`) |
| niveau de détail | préfixe continu | aucun saut |
| mémoire | préfixes utiles seulement | mémoire bornée pour 50 personnages (`bench/cheveux-foule`) |
| ombre propre | cuite plus volume | coût fixe face aux lumières |
| simulation | un lancement, Cosserat stable | ms par chevelure ajoutée |
| attache | cuite avec le couple | aucun asset, aucune pointe à l'apparition |
| cartes | Rust, cuisson, reproductible | aucun outil externe, octets identiques |
| fourrure | voie propre | animal entier |
| réglages | réglages déclarés, groupés, avec défaut et origine | lisible et pilotable |
| transparents | ordre par pixel avec la couche transparente de `024` | aucune erreur d'ordre |

### 2.9 Brevets lus, et la voie prise

| Brevet | Risque | Voie |
|---|---|---|
| US 11,551,387 B2 (actif jusqu'au 2041-09-10) | la revendication 1 combine : tuiles, **grappes par profondeur dans chaque tuile**, rastérisation de **la grappe la plus proche** avec **couleur et opacité accumulées**, **couche posée** sur l'image | nous classons par tuile pour répartir le travail, **sans grappe par profondeur** ; la rastérisation n'écrit que profondeur et identité (atomique min) ; l'ombrage est différé, par pixel ; la composition se fait dans l'image des surfaces, pas par une couche posée. Le conseil relit le lot `cheveux-et-poils-rasteriseur` avant son départ (DEC-332) |
| « hair meshes » | représentation par cage | non employée |
| modèle de fibre de Chiang et coll. (2016) | non cherché | modèle à nous depuis Marschner 2003 et d'Eon 2011 ; le conseil relit le lot `cheveux-et-poils-lumiere` |

### 2.10 Nos risques

| # | Risque | Réponse | Vérification |
|---|---|---|---|
| CHV-R1 | tout refait à chaque image | drapeaux de changement ; passes sautées | `idle_hair_costs_nothing` |
| CHV-R2 | rastérisation matérielle par défaut | rastériseur en calcul | `bench/cheveux-rasterisation` |
| CHV-R3 | mémoire à échantillons multiples | 64 bits par pixel, ou trois couches | `hair_visibility_memory_matches_plan` |
| CHV-R4 | opacité profonde par lumière | ombre cuite plus volume | `bench/cheveux-ombres` |
| CHV-R5 | tout résident | préfixes diffusés | `bench/cheveux-foule` |
| CHV-R6 | cartes choisies au démarrage seulement | commutation à chaud | `hair_geometry_mode_switches_without_restart` |
| CHV-R7 | un système par chevelure | un lancement pour toutes | `hair_dispatch_count_is_constant` |
| CHV-R8 | asset d'attache séparé | attache cuite | `binding_is_rebuilt_when_mesh_changes` |
| CHV-R9 | générateur en Python | Rust, reproductible | `cards_cook_is_byte_identical` |
| CHV-R10 | trop de variables sans défaut ni groupe | réglages déclarés, moins de 60, groupés | `setting.coverage.check` |
| CHV-R11 | ordre fixe avec les transparents | ordre par pixel par la couche de `024` | `hair_behind_glass_is_ordered` |
| CHV-R12 | aucune voie de fourrure | §3.25 | `bench/cheveux-fourrure` |
| CHV-R13 | continu expérimental | préfixe continu par défaut | `bench/cheveux-niveaux` |
| CHV-R14 | rayons d'un seul fabricant | trois chemins (§3.19) | `hair_ray_paths_are_declared` |
| CHV-R15 | pas de graine | graine par entité | `hair_sim_is_seeded_per_entity` |

### 2.12 Les exigences tenues

Un asset porte brins, cartes et maillages ; l'import garde attributs et groupes ; l'interpolation reste
bornée (deux guides au plus par brin, ici aussi) ; un rendu de référence voit les brins ; un cache de
chevelure se joue dans une piste ; les outils (cartes, textures cuites, masque de follicules, guides
générés) existent tous ici, en commandes.
