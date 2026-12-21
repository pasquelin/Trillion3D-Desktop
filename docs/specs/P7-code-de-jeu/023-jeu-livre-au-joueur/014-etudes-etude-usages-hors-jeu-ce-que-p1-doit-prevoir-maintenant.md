# Étude — Le moteur au-delà du jeu : cinéma, industrie, production virtuelle, réalité virtuelle — partie 2/2
Index : [etude-usages-hors-jeu.md](012-etudes-etude-usages-hors-jeu.md)

## 9. Ce que P1 doit prévoir maintenant, design par design

Légende : **P1** = à poser dans l'amendement des sept designs soumis ; **plus tard** = peut attendre
son chantier sans coût de migration.

### 9.1 `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| Un type **cadence rationnelle** `FrameRate { num, den }` (par exemple 24000/1001) et un type **durée/instant rationnel** (valeur entière + cadence), dans `t3dd_base` | `Nanos` reste le temps réel ; le temps de séquence, la vidéo et le code temporel sont rationnels ; OpenTimelineIO fait ainsi (2.1) | **P1** |
| Un type **`Timecode`** (h:m:s:i, drop-frame ou non) et ses conversions exactes avec l'instant rationnel | ST 12-1 ; OpenTrackIO le transporte (4.2, 4.4) | **P1** (type seul) |
| Une lecture d'**horloge murale** (temps civil/TAI synchronisé) à côté de l'horloge monotone `Nanos` | recalage PTP et code temporel de diffusion (4.3) | **P1** (lecture seule, sans abonnement) |
| Les **unités photométriques** (lumen, candela, lux, nit) et un **marqueur d'espace colorimétrique** dans les unités déclarables par la réflexion | une lumière en unités réelles, une couleur sans ambiguïté (3.5, 2.4) | **P1** |
| Les **modules d'usage** réservés dans le catalogue (`film`, `cad`, `bim`, `usd`, `broadcast`, `xr`, `ar`) avec « bloqué faute de matériel » visible | DEC-101, DEC-142 | plus tard (catalogue) ; **le mécanisme du « bloqué visible » doit exister** (**à vérifier** dans `core.md` §3.2) |
| `HostProfile::Headless` existe : la **ferme de rendu** est un hôte sans fenêtre avec GPU | 2.5 | déjà posé ; **vérifier** que Headless n'implique pas « sans GPU » |
| **Threads « périphérique »** : rôle déclaré pour un fil qui attend une carte de capture, un paquet UDP, une horloge externe | éviter qu'un attente de périphérique occupe un worker | **P1** (une phrase et un rôle) ; le code en P2/P9 |

### 9.2 `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| Positions `f64` sans origine mobile : **garder** | maquettes, géoréférencement (3.2) | déjà posé |
| **Un monde qui ne contient pas tout le document** : projection partielle, entités par cellules ou par charge à la demande | 10⁷ pièces = 1,2 Go de positions (3.2) | **P1** (la règle), P6 (les cellules) |
| **Plusieurs vues à la fois** : l'extraction (§3.12) produit des positions relatives à la caméra **par vue** (stéréo, mur de tuiles) sans copie par vue de tout le monde | VR, murs LED (4.1, 5.1) | **P1** (le contrat), P3 (le travail) |
| Composant **libre de métadonnées**, hors colonnes chaudes | BIM (3.3) | plus tard (P4), mais **ne pas l'interdire** |

### 9.3 `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| `frame.sim.rate_hz` **entier** (1 à 1 000, §9) → **cadence rationnelle** (num/den) ; la formule `⌊(k−k₀)·10⁹/cadence⌋` devient `⌊(k−k₀)·10⁹·den/num⌋` en 128 bits : même exactitude, même coût | 23,976 ; 29,97 ; 59,94 sont les cadences de la télévision et du film ; **sans cela, une séquence à 30 images par seconde jouée contre une vidéo à 29,97 dérive d'environ 108 images, soit 3,6 s, par heure** (**inférence** de calcul : un facteur 1001/1000 sur 108 000 images) | **P1** |
| Un **troisième mode d'horloge, « image par image »** (`lockstep`) en plus de `realtime` et `as_fast_as_possible` : le conducteur avance de **N sous-pas par image**, attend la fin du GPU, ne saute et n'interpole **rien**, et n'utilise pas le retard mesuré D (§3.9) ; la sortie est une fonction pure du numéro d'image | 2.2 ; le défaut de l'app de référence est de deviner le temps | **P1** |
| Un mode d'horloge **dirigée de l'extérieur** (`external`) : les pas sont dus quand une source donne un instant (carte genlock, code temporel, runtime XR, PTP) | 4.3, 5.2 | **P1** (l'interface de source d'horloge ; le contenu en P2/P9) |
| L'extraction/interpolation (§3.9) **prend un instant** (rationnel) en entrée, pas seulement α et « dernier état » | flou de mouvement exact, plusieurs instants par image (2.2) | **P1** |
| **Plusieurs étages de sortie** de cadences différentes (écran 120, mur 60, casque 90, flux vidéo 24) ; aujourd'hui `frame.output.rate_hz` est unique (§9) | 4, 5 | **P1** (le registre ; l'usage en P2) |
| Pas de **rattrapage** ni de « temps perdu » en `lockstep` : on attend | une image par image ne perd rien | **P1** |

### 9.4 `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| Le **temps d'une courbe** en **entiers (ticks)** avec une cadence rationnelle de séquence ; l'exemple `anim.curve@2` écrit `t = 0.0` (flottant) | OTIO, USD, et la leçon du moteur web (2.1) | **P1** |
| **Pistes** : « cible par identité + chemin de propriété + courbe » ; la cible est une identité d'origine (le mécanisme de surcharge de §3.9 existe déjà, il s'agit de lui adosser des courbes) | séquenceur sans migration | **P1** (le schéma de piste), P6 (le séquenceur) |
| **Types de courbes** : pas, linéaire, Hermite/Bézier, spline ; bords ; clés avec tangentes | 2.1 ; USD a des splines depuis 25.08 | **P1** (champ de type, valeurs extensibles) |
| **Décalage et échelle de temps** dans `instance_of` | sous-séquences et plans (2.1) ; équivalent des décalages de couche d'USD | plus tard **si** le schéma d'instance accepte des champs facultatifs (c'est le cas, §3.5 migration) ; sinon **P1** |
| **Charge différée** d'un sous-arbre ou d'une instance | maquettes (3.2) | **P1** (drapeau et règle de projection) |
| **`source_key`** facultatif par objet | réimport par différence (3.3) | **P1** (champ facultatif) |
| **Métadonnées libres** par objet, projection à la demande | BIM (3.3) | **P1** (ne pas l'interdire) ; usage en P4 |
| **Unités et axes** : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` Q-3 dit « pas de convention à lui » ; le document n'a ni `up_axis` ni `meters_per_unit` | CAO en Z-haut et en millimètres ; USD porte `upAxis` et `metersPerUnit` | **plus tard** : l'import convertit, et **note** les unités de source dans un champ du document |
| **Composition à la USD** : les trois notions du design (instance, surcharge, variante) couvrent les arcs « références », « spécialisations » et « variantes » d'USD ; il manque les **sous-couches** (empiler des opinions sans passer par une instance, comme des départements) | rendu fidèle de l'import USD (3.1) | plus tard (P4) ; **à vérifier** qu'aucune clé n'empêche d'ajouter `sublayers` |
| Caméra physique (composant) | 3.5 | P3 ; **P1 n'a rien à faire** que réserver les unités |

### 9.5 `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| Une commande **longue, annulable, reprenable, avec progression** (`render.job.*`) | ferme et film (2.5) | **P1** (la forme générale) ; le catalogue en P6 |
| Commandes **datées sur le temps de la séquence** (pas seulement par numéro de pas, DEC-136) | pistes d'événements, déclenchements par code temporel (2.1, 4.4) | **P1** (le champ de date accepte deux bases) |
| **Cibler un ensemble de machines** : une commande, N nœuds, même pas | murs et grappes (4.3) | plus tard (P9, P9) : DEC-136 le prévoit déjà |

### 9.6 `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| Un **type de réglage rationnel** (num/den) et un type **espace colorimétrique** (choix) | `frame.sim.rate_hz` rationnel ; sorties couleur | **P1** |
| **Profil de rendu hors ligne** : un profil nommé (§3.5 existe) qui change d'un coup échantillons, obturateur, résolution, passes, débruiteur | on bascule d'un aperçu à un rendu de film sans écrire 40 réglages | plus tard (P6) : le mécanisme de profils suffit déjà |
| Les réglages `frame.sim.rate_hz` et `frame.output.rate_hz` : **par piste et par sortie** | plusieurs sorties de cadences différentes | **P1** (avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |

### 9.7 `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`

| Point | Pourquoi | Quand |
|-------|----------|:-----:|
| Les **voies** (§3.14) ordonnent les écritures de fichiers d'images dans l'ordre des numéros d'image, avec contre-pression | export séquentiel (2.3) | **déjà posé** ; juste **le dire** dans le design |
| **Tâches de service reprenables** pour un rendu par accumulation (`JobRunner`, pas reprenables) | un rendu de film se découpe et se reprend | **déjà posé** |
| Une **priorité haute** et un rôle dédié pour l'horloge externe et la lecture du code temporel | 4.4 | **P1** (le rôle « périphérique » du §9.1) |

---

## 10. Où placer chaque usage dans le plan

Le plan a vingt chantiers (`plan-action.md`). Je ne propose que **trois chantiers neufs** et
**l'insertion de modules** dans les existants.

| Usage | Où | Pourquoi |
|-------|-----|----------|
| **Séquenceur** (pistes, courbes, plans, caméras de cinéma, événements) | **chantier neuf P6 « Séquenceur et film »**, juste après P6 (animation, audio, particules, interface) | il a besoin d'animation, de son, de particules et de la caméra ; ce sont les dépendances de P6 ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/001-trillion3d-sequenceur-et-navigation.md` partie A donne les notions ; DEC-051 laissait O-3 ouvert pour lui ; P6 (PNJ) ne le bloque pas |
| **Rendu image par image, accumulation, passes** | accumulation (jitter, obturateur, ouverture) dans **P3** (image complète, où l'on traite la profondeur de champ et le flou) ; passes d'ID et AOV dans **P3** (visibility buffer) ; **file de rendu** dans P6 | l'accumulation est une propriété du pipeline d'image, pas du séquenceur ; DEC-075 prévoit déjà un « rendu hors temps réel » comme image de référence |
| **Qualité maximale en rayons** | **P10** | le niveau à rayons y est |
| **Export d'images et de vidéo** (EXR, AV1, codecs du système) | **P6**, module `film`, avec le format de conteneur de **P4** | l'export est une sortie du film, pas du cook |
| **Gestion des couleurs** (OCIO-like, ACES, HDR) | **P3** (post-traitement), **P2** (HDR, DEC-155 à 158) | l'image finale |
| **Ferme de calcul** | **P9** (commandes et services de serveurs) | même infrastructure : file de travaux, nœuds, reprise |
| **Import glTF et USD** | **P4**, modules `gltf` et `usd` | ce sont des importeurs |
| **Import STEP et IFC, tessellation NURBS** | **P4** (modules `cao`, `bim`) ; le cook garde la source exacte | même pipeline que les autres importeurs ; dépend du simplificateur (DEC-146) |
| **Maquettes très grandes** | **P3** et **P6** (géométrie virtualisée, partition en cellules, positions `f64`) ; **P10** | déjà prévus pour les grands mondes |
| **Configurateurs, jumeaux numériques, revue** | **chantier neuf P11 « Usages professionnels »**, après P10 | applications des modules précédents : panneaux, liaisons de données, export d'un état |
| **Rendu physique** (unités réelles, IES, ciel) | **P3** | l'éclairage et le ciel y sont |
| **Production virtuelle** (frustum intérieur, suivi de caméra, synchronisation, code temporel, entrées/sorties vidéo, incrustation) | **chantier neuf P9 « Grappes et production virtuelle »**, après P9 ; le suivi de caméra (entrée) en **P2** (entrées), l'incrustation en **P3** | dépend du réseau (P9), des serveurs (P9) et de P2 (présentation et synchro) |
| **Réalité virtuelle et augmentée** | **module `xr` dans P2** (chaîne d'échange fournie par le runtime, boucle de pose, entrées) ; **stéréo multivue et fovéation dans P3** ; reprojection dans P2 (déjà prévue) ; **AR téléphone dans P7/P8** (application native) | le casque est une présentation et une entrée ; rien ne justifie un chantier à part, **mais** le design de P2 doit réserver « vues » au pluriel |

**Pourquoi trois chantiers et non un seul** (**inférence**) : le séquenceur sert tous les jeux, la
production virtuelle dépend du réseau, l'industrie de l'import ; un seul les mêlerait.

---

## 11. Les dix recommandations

1. **Poser la cadence rationnelle et le code temporel dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** (P1).
   Une cadence entière ne sait pas faire 23,976 ; tout le reste de la télévision en dépend.
2. **Ajouter à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` le mode d'horloge « image par image »** (`lockstep`) : N sous-pas par
   image, aucun saut, aucune interpolation devinée, sortie fonction du numéro d'image (P1).
3. **Faire prendre un instant arbitraire à l'extraction** : le flou de mouvement et la
   profondeur de champ exacts en dépendent (P1).
4. **Donner au conducteur une interface de source d'horloge extérieure** (genlock, code
   temporel, PTP, runtime XR) : une seule porte pour quatre usages (P1).
5. **Mettre le temps des courbes en entiers dans `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** et ajouter la **piste** (cible par
   identité + propriété + courbe) comme élément du format (P1). Le séquenceur lui-même vient en P6.
6. **Reconnaître qu'un monde ne contient pas tout un document** (charge à la demande, projection
   partielle) : c'est ce qui rend possibles les maquettes de 10⁷ pièces (P1, règle ; P6, cellules).
7. **Ne pas écrire de codec propriétaire** : EXR + suites d'images + AV1 + codecs du système ;
   ProRes seulement par le système d'un fabricant qui l'autorise (P6).
8. **Écrire les protocoles ouverts en Rust sûr** : OpenTrackIO (UDP, JSON/CBOR), code temporel
   LTC, lecteur/écrivain OpenTimelineIO ; **charger à l'exécution** les kits fermés (NDI, SDI) comme
   DEC-156 le fait pour les outils de latence (P2/P9).
9. **Tout usage est un module qui peut être bloqué visiblement faute de matériel** (DEC-142) :
   `xr`, `st2110`, `ndi`, `sdi`, `genlock`. Les chemins sont écrits et compilés partout ; aucun
   n'est mesuré hors macOS tant qu'il n'y a pas de machine (P2, P9).
10. **Faire lire les brevets avant chaque module** (fovéation Intel et Meta, séquenceur à paires
    de clés US 8,134,558, production virtuelle non recherchée) : un conseil, comme DEC-161 et
    DEC-172, avant le design de P2 (XR) et de P6.

---

## 12. Bancs de préparation proposés

Aucun n'a été lancé ; aucun chiffre ci-dessous n'est une mesure. Les quatre premiers se lancent
sur la machine de référence et **peuvent s'écrire avant la validation des amendements de P1**.

| Banc | Question | Mesure | Plateforme |
|------|----------|--------|------------|
| B1 `prep-temps-rationnel` | la cadence rationnelle coûte-t-elle plus qu'un entier ? aucune dérive sur 24 h ? | coût par pas ; images perdues sur 24 h à 24000/1001, 30000/1001, 60000/1001, 120 ; aller-retour code temporel drop-frame sur 10⁶ valeurs | toutes (CPU) |
| B2 `prep-image-par-image` | `lockstep` donne-t-il la même image au bit près à chaque lancement, sans saut sur 10⁵ images ? | empreinte de l'étage de sortie d'essai (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.13), nombre d'images ; rend un instant donné, avec N instants dans l'obturateur | toutes (CPU, sortie d'essai) |
| B3 `prep-grande-maquette` | l'ECS tient-il 10⁶ et 10⁷ entités en projection partielle ? l'erreur de position relative à la caméra à 10 km, 100 km, 6 400 km ? | mémoire, temps de propagation, erreur en `f32` relatif contre `f64` | toutes (CPU) |
| B4 `prep-pistes` | coût d'évaluation de 10⁵ courbes à 10 clés par image ; temps en ticks entiers contre flottants | ns par courbe ; erreur d'aller-retour de l'écriture du document | toutes (CPU) |
| B5 `prep-tessellation-cao` | quelle crate Rust tessele le mieux des modèles STEP publics de test ? | durée, nombre de triangles à tolérance donnée, erreur de Hausdorff ; échecs de lecture ; la **licence de chaque dépendance transitive contre `deny.toml`** | CPU ; **écrit après le choix des modèles** |
| B7 `prep-synchro-noeuds` | deux processus sur une même machine, ou sur un réseau local, alignent-ils leurs pas ? | écart de départ des pas contre l'horloge commune, sans matériel de synchro | toutes ; **le framelock matériel est conçu sans être mesuré** |
| B8 `prep-stereo-multivue` | deux vues en un tour contre deux tours ; fovéation par cadence de rastérisation variable | ms par image, nombre de sommets traités | Metal (amplification de sommets, cadence variable) sur la machine ; Vulkan et D3D12 conçus sans être mesurés |

---

## 13. Questions pour le mainteneur

Chaque question porte ma recommandation en premier.

1. **Placer le séquenceur et le film.** *Recommandé* : chantier neuf **P6** après P6 ;
   autres options : l'inclure dans P8 (éditeur) ; ou après P10.
2. **Cadence rationnelle et code temporel dans P1.** *Recommandé* : amender `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`,
   `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` maintenant (le coût en code est faible, la migration plus tard est
   forte) ; autre option : attendre P6.
3. **Mode d'horloge image par image dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.** *Recommandé* : l'ajouter maintenant, avec
   B2 avant la validation ; autre option : le garder pour P6.
4. **Licence TOSL 1.0** (Apache-2.0 sauf la section sur les marques) pour OpenUSD et la crate
   `openusd`. *Recommandé* : l'admettre, car la seule différence est la clause de marques
   (source : fichier de licence) ; autre option : écrire notre propre lecteur d'un sous-ensemble
   d'USD, sans cette dépendance.
5. **Kits fermés des fabricants** (NDI, cartes SDI) chargés à l'exécution, jamais liés, comme
   DEC-156. *Recommandé* : oui, dans des modules éteints par défaut ; autre option : seulement les
   protocoles ouverts.
6. **ProRes.** *Recommandé* : ne pas écrire d'encodeur ; EXR et AV1 d'abord, ProRes seulement par
   le système sur macOS ; autre option : demander une licence à Apple.
7. **Deux chantiers neufs de plus : P9 (grappes et production virtuelle) et P11 (usages
   professionnels).** *Recommandé* : les inscrire maintenant avec leur étude comme entrée
   obligatoire ; autre option : les décider à l'arrivée de P9.
8. **Brevets.** *Recommandé* : un conseil lit d'abord fovéation (Intel, Meta) et séquenceur
   (US 8,134,558) avant les designs de P2 et P6 ; autre option : lire seulement au moment du code.
9. **Casque d'Apple.** *Recommandé* : écrire le chemin visionOS (Compositor Services) en même
   temps que celui d'OpenXR, bloqué sans appareil (DEC-142) ; autre option : OpenXR seulement.
10. **Données sensibles.** *Recommandé* : le regard et les mains ne sont jamais écrits dans un
    journal ni envoyés sur le réseau sans droit explicite ; autre option : réglage libre.

---

## 14. Ce qui n'est pas vérifié

- **Recherche épuisée avant la fin** : Disguise RenderStream, Notch, Unity, Omniverse, Houdini,
  Maya, Godot, Twinmotion, Enscape (hors comparatif de synchronisation), ARKit, ARCore, FreeD, le
  détail de OpenXR (extensions du regard, des mains, du passthrough), la génération de shaders
  d'OpenColorIO, Open Job Description, OpenCue, la licence de l'API de Blackmagic : **non vérifiés**.
- **Brevets** : seulement des résumés ; aucune revendication relue ; aucune recherche par titulaire
  pour la production virtuelle ; statut de US 8,134,558 et de US 10,438,400 non confirmé ;
  l'expiration de US 6,686,918 est une inférence.
- **Licences non lues sur pages** : `gltf`, `rav1e`, `libltc`, Open Job Description, Cycles, CamDKit
  et la spécification d'OpenTrackIO.
- **Chiffres de gain de la fovéation** : aucun trouvé, aucune mesure.
- **Chiffres de tessellation de CAO** : aucun banc publié trouvé.
- **IFC 5** : rien d'officiel lu ; aucun format à figer.
- **Dates** : sortie d'OCIO 2.5, versions d'OIDN, maintenance de `truck` et d'`openxr`.
- **Aucune mesure** : ni compilé ni lancé. Les ordres de grandeur (1,2 Go pour 10⁷ entités,
  1 mm à 10 km, 108 images de dérive par heure) sont des **calculs**. Tout est à mesurer par B1 à B8.
