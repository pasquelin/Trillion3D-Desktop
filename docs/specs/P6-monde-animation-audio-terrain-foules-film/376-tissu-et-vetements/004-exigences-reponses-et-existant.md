# Tissu et vêtements — 2. Exigences, réponses, existant, face à Unreal, brevets, défauts locaux

Partie de la spec `003-tissu-et-vetements-sommaire-et-validation.md`.

## 2. Exigences reprises des specs

### 2.1 Exigences de l'étude `001` (§14)

| # | Exigence | Réponse de la spec | Où |
|---|---|---|---|
| EX-1 | un seul asset de tissu, patron plat, coutures ; un seul chemin d'import | une sorte `garment` ; patrons et maillages importés passent par la même recette ; aucun « ancien format » | §3.3, §3.25 |
| EX-2 | simulation sur la carte, sans copie vers le processeur, toute la scène en un passage | un lancement par étape et par couleur pour tous les vêtements ; aucune lecture vers le processeur | §3.10, §3.12 |
| EX-3 | raideurs physiques, indépendantes de la cadence ; pas fixe, sous-pas bornés | énergies en unités (N/m, N·m) ; pas fixe `cloth.sim.step_hz` ; image rendue par interpolation entre deux pas | §3.11, §3.13 |
| EX-4 | simulation reproductible ; graine réglable | ordre fixe des couleurs et des paires ; graine du vent par entité | §3.12, §3.18 |
| EX-5 | vêtement immobile ou hors de la vue : coût nul | sommeil et coupure ; aucune étape, aucune écriture | §3.23 |
| EX-6 | un seul jeu de défauts, réglable par projet et par vêtement | réglages déclarés une fois (`163`) ; préréglages de matière dans l'asset | §3.4, §9.6 |
| EX-7 | masques peints dans l'éditeur, cuits ; liaison recuite à la cuisson | un outil de peinture, des canaux nommés ; recuisson incrémentale | §3.5, §3.7 |
| EX-8 | niveaux sans saut, choisis par taille à l'écran | trois états, niveaux de simulation cuits, transfert d'état par liaison | §3.20 à §3.22 |
| EX-9 | corps par formes simples, maillage du corps en option, monde réglable | capsules de `027` partout ; contact avec la surface du corps aux niveaux hauts ; décor proche réglable | §3.14, §3.15 |
| EX-10 | couches ordonnées, collision de couches bornée | rang par vêtement, épaisseur cumulée, paires voisines en sens unique | §3.17 |
| EX-11 | vent lu dans un champ de la scène, avec turbulence | fenêtre météo de `024`, lue par sommet ; traînée et portance par triangle | §3.18 |
| EX-12 | tenue à tailles multiples ; taille continue à peser | tailles nommées **et** continues par formes cuites | §3.25 |
| EX-13 | cache de tissu joué par le séquenceur | sorte `cloth_cache` par le codec de `019` ; piste `cloth_cache` de `367` | §3.26 |
| EX-14 | déformeur appris pour le loin, à peser | non retenu ici : la foule passe par les os cuits ; le déformeur appris reste à `019` (T-ANI-10) ; question (§13.5, A) | §3.24 |
| EX-15 | tout pilotable par nom, réponse structurée | commandes `cloth.*`, réponses en données | §9 |
| EX-16 | une voie de foule, jamais un solveur par personnage | os cuits par la décomposition de `019` ; même peau que les figurants | §3.24 |
| EX-17 | une vue de diagnostic par famille de contrainte | `cloth.debug.view` : quatorze vues | §9.3 |
| EX-18 | tissu du décor (rideaux, drapeaux) | même système : un vêtement s'attache à toute entité, os ou repère | §3.8 |

### 2.2 Questions de l'étude `001` (§14), et la réponse prise

| # | Question | Réponse |
|---|---|---|
| Q-1 | quel solveur sur la carte ? | **VBD** (descente par bloc de sommet) : Euler implicite, un bloc de trois inconnues par sommet, coloration ; ni PBD ni XPBD (brevets et convergence, `002` §2, §11) |
| Q-2 | couches par numéro de face ou par distance à la peau ? | **par vêtement** : un rang et une épaisseur ; la distance à la peau du dessous en découle ; un panneau peut changer de rang (doublure) |
| Q-3 | un solveur par personnage, ou un passage pour la scène ? | **un passage pour la scène** ; chaque vêtement est une plage dans des tampons communs |
| Q-4 | quelle borne, et le dépassement ? | `cloth.sim.vertices_max`, par niveau ; au-delà, les vêtements les moins visibles passent à l'état mélangé puis à la peau, en fondu ; compté et dit |
| Q-5 | collision du monde ? | les collisionneurs d'effets de `027` dans un rayon réglable, terrain compris ; aucune requête au jeu |
| Q-6 | garder le déformeur appris ? où couper la simulation ? | pas ici (`019`) ; coupure par couverture à l'écran et par budget ; la foule prend les os cuits |
| Q-7 | tailles nommées ou continues ? | **les deux** : tailles nommées cuites, et formes du vêtement pilotées par les poids de morphologie du corps |
| Q-8 | champ 3D ou vecteur ? | **champ 3D** de la fenêtre météo, lu par sommet |
| Q-9 | cache des particules ou du maillage de rendu ? | **sommets de simulation** par défaut, avec la liaison à la lecture ; sommets de rendu pour un cache importé |
| Q-10 | graphe de construction seulement ? | **aucun graphe** : recette à étapes fixes, peinture, patrons ; tous pilotables |

### 2.3 Recommandations de l'étude `002` (§12)

| # | Reprise ? | Où |
|---|---|---|
| R1 VBD par défaut | oui | §3.12 |
| R2 AVBD pour les contraintes dures | à mesurer ; avis du conseil demandé avant le lot `-solveur` (R-TIS-14) ; la pénalité raide dérive sur un tissu quasi inextensible | §3.13, §13.5 D |
| R3 OGC | oui, aux niveaux `haut` et au-dessus | §3.15 |
| R4 capsules analytiques, volume de distance en option | oui ; le volume cuit est une option de l'asset | §3.14 |
| R5 paires prédites contre soi, éteint par défaut | oui | §3.16 |
| R6 couches | oui | §3.17 |
| R7 trois états, sommeil, budget, liaison barycentrique | oui | §3.7, §3.20 à §3.23 |
| R8 vent de Disney | oui | §3.18 |
| R9 patrons à nous, drapé à la cuisson | oui | §3.25 |
| R10 un groupe de travail par petit vêtement | à mesurer, chemin écrit | §3.12 |
| R11 ordonnancement partagé | à mesurer, éteint | §3.9 |
| R12 déformeur appris rejeté comme défaut | oui ; reste à `019` | §3.24 |
| R13 techniques rejetées | oui | §11 du sommaire |
| R14 brevets ajoutés aux listes | demande à `027` (R-TIS-6) et liste propre (§2.9) | §13.3 |

### 2.5 Décisions du mainteneur reprises

| Décision | Ce qu'elle impose ici |
|---|---|
| DEC-069 | Unreal est le minimum : chaque banc publie le chiffre d'Unreal sur la même machine |
| DEC-071 | aucune formule ni structure tirée d'Unreal ; ses défauts chiffrés ne deviennent pas nos défauts |
| DEC-101 | modules au choix : `cloth` (déjà déclaré par `027`), `material_fuzz` (§3.2) |
| DEC-136 | multijoueur par défaut : apparence tirée de l'état répliqué ; tissu cosmétique |
| DEC-142, DEC-148 | tous les chemins écrits, choisis par capacités lues ; jamais un nom de machine |
| DEC-159 | le tissu relevait du chantier des personnages ; pris ici (DEC-323) |
| DEC-166 | brevets lus avant d'écrire (§2.9) |
| DEC-173 | deux versions par effet ; le répartiteur choisit |
| DEC-174 | physique de jeu sur le processeur ; tissu sur la carte sans retour |
| DEC-180 | classes A et B : le tissu est de classe B |
| DEC-264 | aucune promesse retirée sans le mainteneur |
| DEC-313 | état de l'art vérifié sur internet (`002`) |
| DEC-332 | cuiseur dans le programme de cuisson ; le conseil relit avant un lot à brevet |
| DEC-334 | le vent vient du champ météo du ciel |
| DEC-348, DEC-363 | cinq niveaux ; valeurs par niveau dans la déclaration du réglage |

### 2.6 Ce qui existe déjà et que cette spec réutilise

| Existant | Spec | Usage ici |
|---|---|---|
| import des maillages (glTF, FBX, USD, OBJ), attributs de sommet nommés | `018` §3.39 | entrée du cuiseur ; masques importés depuis les attributs |
| recettes et valeur `as` | `018` §3.51 | recette `garment` |
| cuisson incrémentale par contenu, programme à part | `018`, DEC-332 | cuiseur `t3dd_cloth_cook` |
| budget unique de la mémoire diffusée | `017` §3.26 | données de vêtement par niveau |
| peau sur la carte, sommets déformés, positions précédentes | `019` §3.31 | cibles animées du maillage de simulation ; écriture du rendu |
| un squelette, plusieurs maillages | `019` §3.8 et §3.18 | un vêtement est un maillage du personnage |
| morphs creux et poids de formes | `019` §3.32 | tailles continues (§3.25) |
| décomposition d'un cache en os au cuiseur | `019` §3.30 | foule (§3.24) |
| codec de l'animation, pistes de position | `019` §3.10 ; demande R-CHV-11 de `371` | cache de tissu (§3.26) |
| foule sur la carte, variété par graine | `019` §3.33, §3.34 | figurants habillés |
| collisionneurs d'effets, champs | `027` §3.16, §3.17 | collisions, souffles |
| fenêtre météo, fait de calme | `024` | vent ; sommeil |
| classes déclarées | `015` §3.20 | classe `fuzz` |
| graphe de rendu ; préparation des pipelines | `012`, `013` | toutes les passes |
| réglages, profils, niveaux, enveloppe de mémoire | `163`, `369` | `cloth.*`, catégorie `cloth` |
| pistes, régimes du film, points de contrôle | `367` | piste `cloth_cache`, régime `checkpointed` |

### 2.7 Qui possède quoi

| Chose | Propriétaire | Cette spec |
|---|---|---|
| lecture des fichiers de maillage | `018` | lit les maillages et leurs attributs |
| cuiseur du vêtement (maillages de simulation, niveaux, couleurs, liaison, masques, patrons, drapé, tailles, données de départ) | **cette spec** | l'écrit |
| peau du corps et du maillage de simulation | `019` | lit (demande R-TIS-1) |
| solveur du tissu, contact, couches, vent appliqué | **cette spec** | l'écrit |
| collisionneurs d'effets, champs | `027` | lit |
| corps mous de jeu | `027` (bibliothèque) | n'y touche pas |
| vent | `024` | lit |
| écriture des sommets rendus simulés | **cette spec**, second écrivain déclaré de la table de `019` | l'écrit |
| classe de matière du duvet | **cette spec** la déclare | `015` la range |
| ombres, lumières | `024`, `015` | rien à écrire : le vêtement est un maillage déformé |
| décomposition en os de la foule | `019` | lui donne le cache cuit |
| codec du cache | `019` (demande commune avec `027` et `371`) | aucun codec propre |
| piste et film | `367` | déclare la piste et le régime |
| niveaux | `369` | donne ses valeurs |
| choix de la tenue d'un figurant | `019` §3.34 (tirage par graine) | offre des tenues |

### 2.8 Face à Unreal, choix par choix

| Sujet | Unreal (étude `001`) | Ici | Gain |
|---|---|---|---|
| systèmes | trois : ancien vêtement, nouvel asset, tenue | un asset, une tenue qui est une liste d'assets | une seule voie à apprendre |
| solveur | positions, processeur, un par composant | VBD, carte, un passage pour la scène | ms par personnage ajouté |
| parallélisme | entre vêtements, lot de 1 000 particules | par sommet, dans chaque vêtement | un vêtement dense ne bloque pas un cœur |
| raideur | sans unité par défaut, liée à la cadence | unités physiques, pas fixe | même drapé partout |
| contact | épaisseur et numéro de couche | sans interpénétration aux niveaux hauts | aucun croisement visible |
| repos | pas de sommeil vu | sommeil, coupure | coût nul |
| niveaux | un vêtement par niveau du maillage, saut de pose | niveaux de simulation cuits, transfert d'état, fondu | aucun saut |
| liaison | ~60 octets par sommet de rendu | 12 octets | mémoire |
| foule | aucune voie | os cuits | coût d'une peau |
| vent | un vecteur par composant | champ 3D par sommet | rafales locales |
| tailles | tailles figées | nommées et continues | une tenue pour toute morphologie |
| film | parcourt tout le monde à chaque image | régime déclaré, sous-pas du film par réglage | aucun parcours |
| défauts | dispersés, contradictoires | déclarés une fois, avec origine | lisible et pilotable |
| pilotage | console, script visuel | commandes `cloth.*` structurées | agent extérieur servi |

### 2.9 Brevets lus, et la voie prise

Résumés de la revendication 1 tirés de `002` §11. L'avis juridique est celui du conseil (DEC-332) ;
il relit avant les lots `-solveur`, `-contact` et `-couches`.

| Brevet | Risque | Voie |
|---|---|---|
| US 11,270,041 (NVIDIA, jusqu'en 2040) | boucle XPBD : force incrémentale accumulée par contrainte | **aucun multiplicateur accumulé** ; VBD agit sur les sommets ; AVBD attend le conseil |
| US 7,616,204 (NVIDIA, jusqu'en 2027) | PBD générique, projection par contraintes | écarté |
| US 11,957,976 (Electronic Arts, jusqu'en 2041) | réseau qui sort un code de maillage et un code de texture depuis la pose | aucun déformeur appris ici |
| US 12,387,432 (Electronic Arts, jusqu'en 2044) | collisionneur enveloppant le corps, cellules de surface | capsules analytiques, sans enveloppe unique ni cellules ; contact de surface par OGC (paires par hachage, pas par cellules du corps) |
| US 8,831,919 (Disney, Adeia, jusqu'en 2032) | opérateur de suréchantillonnage linéaire appris | liaison barycentrique, sans apprentissage |
| US 12,530,858 (« auto proxy mesh ») | titre seul connu | le conseil le lit avant le lot `-donnees` ; notre réduction du maillage n'apprend rien |
| US 10,614,541, US 10,776,532, US 11,256,835 | voir `027` §3.17 | inchangé : aucun pipeline rigide partagé ; aucune masse coupée par contact |

Aucun brevet n'a été trouvé pour VBD, AVBD, OGC ou IPC (recherche sur le web, sans base filtrée) :
l'absence n'est pas prouvée.

**Codes publics et licence de brevet.** VBD et OGC sont publiés sous Apache-2.0 (Newton de NVIDIA,
Gaia des auteurs) ; AVBD sous MIT (`savant117/avbd-demo2d`, `avbd-demo3d`) ; le sheen LTC sous
Apache-2.0 (`tizian/ltc-sheen`). Licences lues par l'API GitHub le 2026-12-19. Ces codes sont des
oracles de banc, jamais liés ni copiés. La licence de brevet d'Apache-2.0 (§3) porte sur l'œuvre
publiée ; le conseil dit si elle couvre notre code réécrit (demande R-TIS-14).

### 2.10 Défauts locaux, réponses et vérifications

| # | Défaut (étude `001` §11) | Réponse | Vérification |
|---|---|---|---|
| TIS-F1 | trois systèmes en parallèle | une sorte `garment` ; la tenue est une liste | revue |
| TIS-F2 | solveur processeur, un par composant | un passage sur la carte pour la scène | `cloth_dispatch_count_is_constant` ; `bench/tissu-solveur` |
| TIS-F3 | contraintes en séquence dans un vêtement | blocs par sommet, en parallèle par couleur | `bench/tissu-solveur` (un vêtement de 100 000 sommets) |
| TIS-F4 | raideur liée à la cadence | pas fixe, unités physiques, interpolation pour l'image | `drape_is_independent_of_frame_rate` |
| TIS-F5 | travail quand rien ne change | sommeil, coupure hors de la vue | `idle_cloth_costs_nothing` |
| TIS-F6 | défauts dispersés | une déclaration par réglage, avec origine | `level_values_match_the_spec_table` |
| TIS-F7 | collision du monde limitée et éteinte | collisionneurs d'effets dans un rayon, actifs par défaut au niveau `medium` et au-dessus | `cloth_world_colliders_are_read` |
| TIS-F8 | un vent par composant | champ par sommet | `bench/tissu-vent` |
| TIS-F9 | saut au passage de niveau | transfert d'état par liaison, fondu | `bench/tissu-niveaux` |
| TIS-F10 | ~60 octets de liaison par sommet | 12 octets | `bench/tissu-memoire` |
| TIS-F11 | générateur d'apprentissage lent | sans objet ici ; la cuisson de foule tourne sur la carte du cuiseur, en parallèle | `bench/tissu-foule` (temps de cuisson) |
| TIS-F12 | le film parcourt tout le monde | régime déclaré ; réglage `cloth.film.substeps` lu par le module | `film_does_not_scan_world_for_cloth` |
| TIS-F13 | non reproductible | ordre fixe ; graine ; même machine, mêmes octets | `cloth_sim_is_seeded_per_entity`, `cloth_step_is_deterministic_on_one_device` |
| TIS-F14 | peinture à deux voies | un outil, des canaux nommés | revue |
| TIS-F15 | aucune voie de foule | os cuits | `bench/tissu-foule` |
| TIS-F16 | tailles figées | formes cuites pilotées par la morphologie | `bench/tissu-tailles` |
