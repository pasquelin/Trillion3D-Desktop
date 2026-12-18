# État de l'art : la carte du tour de recherche (DEC-150) — partie 4/4
Index : [etat-de-l-art.md](001-etat-de-l-art.md)

## 3. Ce qu'on fait mieux que l'app de référence

Ici seulement, l'app de référence se cite, pour comparer. Chaque ligne vient d'une étude ; ce sont les
constats des études, pas des mesures de notre moteur. Le gain se prouve par le banc de la
section 1.

| Sujet | L'app de référence d'après l'étude | Ce que nous retenons à la place | Source |
|-------|------------------------|---------------------------------|--------|
| Graphe de rendu | reconstruit à chaque image | graphe compilé, gardé et réordonnant : une scène immobile ne coûte presque rien | GPU R4 (T-GPU-10) |
| Latence d'affichage | trois images de retard dans un régime où la carte est la limite | présentation pilotée par l'heure d'affichage réelle, 1 ou 2 images en vol choisies à chaud | AFF R1, R2 (T-LAT-8, T-LAT-9) |
| Variables de réglage | pas de bornes ni d'unités déclarées, pas de provenance | registre de réglages avec défaut, bornes, unité et portée, lu sans coût | PIL (T-REG-1, T-REG-5) |
| Fusion de scènes | un fichier par acteur ; conflits possibles | fusion champ par champ, pilote branché dans git | PIL 7, EQP (T-DOC-5) |
| Ombres | cartes virtuelles à pages fondées sur des atomiques 64 bits | pages sans atomiques 64 bits ; « rien ne bouge, rien ne coûte » ; toutes les lumières portent une ombre à coût plafonné | OMB 1, 2 (T-RND-29, T-RND-32, T-RND-30) |
| Lumière indirecte et nombreuses lumières | tirage guidé par l'historique (MegaLights) qui exige rayons, champs de distance ou ombres virtuelles | grille de lumières unique, arbre de lumières, un tirage par pixel sans réservoir, caches de lumière en espace monde | MAT 2.4, BRL (T-RND-4, T-RND-9) |
| Végétation | feuillage de la géométrie virtualisée avec les défauts relevés par l'étude | feuillage proche en pièces instanciées, moyen en enveloppe à couverture conservée, lointain en impostor | RND recommandation 6 |
| Textures virtuelles | un échantillon virtuel coûte au moins deux lectures plus du calcul | rétroaction à coût nul au repos, deux chemins (éparse matérielle, table logicielle) | AST (T-IO-9, T-IO-10) |
| Interface en jeu | aucun cache par défaut, tout l'écran repeint à chaque image | arbre dans l'ECS, mise en page coupée au repos, texte à deux chemins | IHM (T-UI-1, T-UI-2, T-UI-4) |
| Particules | transparence sans ordre éteinte par défaut, limitée au bureau ; collision de pluie seulement avec la vue | transparence sans ordre dans le chemin principal avec WBOIT en repli ; contrat de collision unique à quatre sources | EFX (T-EFX-6, T-EFX-4) |
| Animation | budget d'animation désactivé par défaut | budget en millisecondes lu par la boucle, dégradation par niveaux avant tout ralentissement ; un seul format du héros à la foule | ANI 5 (T-ANI-15, T-ANI-3) |
| Réseau | compare chaque objet à une copie d'ombre à chaque passage | écart contre la dernière version acquittée, pertinence par clé de cellule, retour en arrière sur l'état prédit seul | MJ § 3, § 5 (T-NET-1) |
| Code de jeu | liaisons par nom de chaîne | descripteurs à nom stable, signature et accès déclarés ; refus d'un module d'empreinte différente | JEU (T-JEU-3, T-JEU-4) |

---

## 4. Ce qui attend le conseil en brevets

La règle du dépôt : ce qui est « non tranché » ne s'écrit pas, ou ne s'allume pas, tant qu'un
conseil en propriété industrielle n'a pas lu les revendications. Les études ont lu des pages
publiques, souvent seulement des résumés ; ce n'est pas un avis juridique. Les échéances sont
des estimations des études (vingt ans après le dépôt, ajustements éventuels) ; « — » dit que
l'étude n'en donne pas. Les brevets que les études ont tranchés sans réserve (par exemple
reprojection de rotation seule, libre selon BRE) ne figurent pas ici.

### 4.1 Brevets relevés

| Numéro | Titulaire | Sujet | Échéance estimée | Étude | Chantier qui attend |
|--------|-----------|-------|------------------|-------|---------------------|
| US 10,129,523 | Microsoft | décalage de position avec profondeur et remplissage (reprojection à 6 degrés de liberté) | — | BRE | P2 |
| US 12,568,184 | NVIDIA | interpolation entre images (génération d'images), à contourner | 2040-07 | BRE | P2, P3 |
| US 11,783,533 | Meta | extrapolation d'image avec profondeur, à contourner | 2042-02 | BRE | P2, P3 |
| US 10,733,783 | Valve | vecteurs pris à l'encodeur vidéo, à écarter | 2038-10 | BRE | P2, P3 |
| US 9,659,404 | Disney | peau : profil de Burley à deux exponentielles, à écarter | 2035-03 | BRE | P3d |
| US 8,064,726 | NVIDIA | peau : somme de gaussiennes, à écarter | 2030-09 | BRE | P3d |
| US 8,633,948 | Sunfish | transparence en trame par pointillés | 2030-11 | BRE | P3c |
| US 12,039,633 | NVIDIA | tirage de lumières par tuile à réservoirs, à contourner | 2041-06 | BRE | P3, P3c |
| US 11,663,773 ; US 12,299,801 | NVIDIA | famille du tirage de lumières (étude précédente) | 2041-02 ; 2040-09 | BRE, BRL | P3, P3c |
| US 2022/0262060 (demande) | Warner Bros | cache d'ombres statiques et dynamiques, à lire | — | BRE, OMB | P3c, P10 |
| US 11,315,310 ; US 12,423,906 ; US 11,935,177 | NVIDIA | cache de lumière en espace monde ; leurs suites | 2041-01 ; 2041-06 ; 2042-01 | BRL | P3c, P10 |
| US 11,948,246 ; US 12,646,247 | NVIDIA | famille ReSTIR (chemins) et suite | 2042-03 ; 2042-05 | BRL | P3c, P10 |
| US 12,361,635 ; US 11,922,556 ; US 12,437,371 | NVIDIA | famille de la lumière indirecte à réservoirs | 2043-11 ; 2041-04 ; 2043-07 | BRL | P3c, P10 |
| US 11,816,781 | AMD | rééchantillonnage de rayons, éventuellement dans une table de hachage | 2041-06 | BRL | P3c |
| US 11,610,360 ; US 11,631,210 | NVIDIA ; non lu | cache de radiance neuronal ; réseau « tout fusionné » | — | BRL | P10 |
| US 2021/0012562 (demande) | NVIDIA | sondes de lumière (DDGI), état non vérifié | — | BRL | P3c |
| US 10,116,916 | NVIDIA | rejet d'historique par moyenne et écart-type (anti-crénelage temporel) | environ 2037-04 | IMG | P3, P3c |
| US 11,783,455 | non précisé | écrêtage d'historique pour le débruitage | — | IMG | P3c, P10 |
| US 12,039,694 | NVIDIA | agrandissement vidéo par réseaux de neurones | — | IMG | P3c |
| US 12,657,655 | NVIDIA | mélange temporel d'images par réseaux de neurones | — | IMG | P3c |
| Texturage éparse, retour d'échantillonnage, compression neuronale | NVIDIA, Intel, AMD, Qualcomm (numéros non lus) | titres vus seulement | — | AST | P4 |
| US 9,940,689 | NVIDIA | simulation de fluide sur grille creuse, mémoire prédite par le CPU | — | EFX | P6b |
| US 10,580,198 ; US 12,651,098 | NVIDIA | rendu de fluide creux par seaux de profondeur ; simulations de particules sur volumes creux | — | EFX | P6b, P10 |
| US 12,064,688 | Activision | décalques : subdivision hiérarchique de la vue | — | EFX | P3 |
| US 7,692,647 | Microsoft | pluie à partir d'échantillons d'images réelles | accordé 2010 | EFX | P6b, P6c |
| US 6,989,840 | NVIDIA | transparence sans ordre, probablement expiré, non vérifié | — | EFX | P3c |
| Transparence sans ordre à voxels adaptatifs | Activision (brevets éventuels non trouvés) | AVBOIT | — | BRE, EFX | P3c |
| US 10,776,532 ; US 11,256,835 | NVIDIA | solveur de corps rigides à masses efficaces ; solveur linéaire parallèle | 2033-09 ; 2033-03 | PHY | P5 |
| US 10,614,541 | NVIDIA | pipeline rigide réparti CPU et GPU | 2037-06 | PHY | P5 |
| US 12,412,328 | Roblox | solveur primal (AVBD) | 2044-03 | PHY | P5 |
| US 12,403,400 | Electronic Arts | motion matching à variété de phases | — | ANI | P6b |
| US 12,154,204 ; US 12,518,455 ; US 11,887,238 | non précisé | synchronisation des lèvres apprise | — | ANI | P6b |
| US 9,510,125 | Microsoft | codage paramétrique de champs d'ondes sonores | 2034-08 | AUD | P6b |
| US 10,679,407 | Univ. de Caroline du Nord | regroupement de rayons sonores par morceaux de surface | 2035-06 | AUD | P6b |
| US 12,099,784 ; US 12,328,569 ; US 12,243,510 | à lire | son par patchs ; réponse impulsionnelle neuronale ; synthèse de son de moteur | — | AUD | P6b |
| US 11,778,403 ; US 12,096,200 ; US 10,659,908 | Dolby | personnalisation de la HRTF | — | AUD | P6b |
| Texte de Sony sur le mixage | Sony | mixage interactif, à relire | — | AUD | P6b, P8 |
| US 7,564,459 | Microsoft | Loop-Blinn, courbes de Bézier cubiques en texte (famille Slug : brevet public depuis 2026-03-17) | à confirmer | IHM | P3b |
| US 10,702,778 | Disney | mise à jour de la carte de navigation en cours de jeu | — | PNJ | P6d |
| US 8,810,590 | AMD | chemin global sur GPU avec tri en cases | 2032-09 | PNJ | P6d |
| US 12,403,402 | Bitpart AI | transcription vers réseau de tâches et « directeur » | — | PNJ | P6d |
| US 8,232,999 | DreamWorks | océan en couches de fréquence | 2031-05 | MON | P6c |
| US 9,489,762 | Primal Space Systems | flux d'événements de visibilité par région de vue | 2033 | MON | P6, P9 |
| US 2010/0113159 (demande) | non précisé | partition de mondes virtuels par serveur | — | MON | P9b |
| US 11847433 ; US 11249879 | Microsoft ; non lu | rechargement à chaud (édition et reprise ; débogage à voyage dans le temps) | 2041-12 ; — | JEU | P7 |
| US 6154878 ; US 6199203 ; US 7886287 ; US 2004/0107416 | divers | remplacement en ligne de code | — | JEU | P7 |
| US 6811490 ; US 5971856 ; US 8517839 ; US 2021/0038983 | divers ; Sony | sauvegarde de partie, partagée et en nuage | — | JEU | P6, P7 |
| CA 3056269 (famille WO 2018/167319) | Unity | collision et composition de caméra | 2038-03 | JEU | P7 |
| US 7,470,195 ; US 8,523,677 ; US 9,327,191 ; EP 2030661 | Microsoft ; Nintendo ; non lu | changements de vue de caméra liés à l'état du jeu | — | JEU | P7 |
| WO 2025/006277 ; demandes Sony sur les entrées (dont US 2022/0241688) | Microsoft ; Sony | narration générative ; entrées adaptées par IA, gestes libres | — | JEU | P7, P6b |
| US 12,211,005 (famille US 11,227,448, US 12,100,112) | NVIDIA | édition collaborative en temps réel | — | EDI | P8, P1 |
| US 10,902,684 | Microsoft | verrou de région | — | EDI | P8 |
| US 10,063,603 ; US 10,171,581 | LiveLoop | annulation collaborative | — | EDI | P8, P1 |
| US 12,468,682 ; US 10,325,014 ; US 12,038,897 | Apple ; non lu | édition collaborative | — | EDI | P8 |
| US 7,805,678 | Apple | ligne de temps et montage | — | EDI | P3b, P6e |
| US 8,134,558 ; US 6,686,918 | non lu ; Avid | édition d'animation par paires de clés ; montage non linéaire d'animations 3D | vers 2027 si accordé (inférence de l'étude) ; voir l'étude | HJ, EDI | P6e |
| US 2015/0165323 ; US 9,776,087 | Microsoft ; non lu | annulation analogique d'un monde virtuel ; conservation d'état de jeu | — | EDI | P8 |
| US 10,649,524 ; US 11,269,409 ; US 11,262,839 | Intel | rendu fovéal piloté par le regard ; prédiction du regard | — | HJ | P2, P3 |
| US 11,176,637 ; US 2022/0076373 ; US 12,141,935 | Meta | rendu fovéal selon le mouvement de l'œil | — | HJ | P2, P3 |
| US 2024/0335746 (demande) | Six Impossible Things Before Breakfast | chargement incrémental d'assets de jeu en flux | — | WEB | P4, P8b |
| US 10,987,579 | Electronic Arts | rendu 2,5D, streaming de textures et maillages depuis un serveur | — | WEB | P4, P8b |

### 4.2 Les lignes `T-NON` qui dépendent d'une lecture

Chacune interdit d'écrire un morceau avant la lecture, ou fixe la voie de contournement.

| Ligne | Ce qui attend | Chantier |
|-------|---------------|----------|
| T-NON-1, T-NON-2 | ReSTIR et tout réservoir de lumière gardé ; tirage à deux étages par cellule | P3, P3c, P10 |
| T-NON-3 | peau : profil de Burley et somme de gaussiennes ; échantillonnage par inverse de répartition | P3d |
| T-NON-4 | génération d'images : vecteurs vers l'avant, deux masques à poids imposés, décalage de position | P2, P3 |
| T-NON-5 | rejet d'historique par moyenne ± écart-type ; vecteurs basse résolution recalés par jitter | P3, P3c |
| T-NON-6 | transparence en trame par pointillés | P3c |
| T-NON-7 | ombres : hybrides, cartes à pages, cache, cascades, débruiteurs écrits avant lecture | P3c, P10 |
| T-NON-8 | chemin maison en logiciel pour réordonnancement d'appels de rayons, micro-cartes d'opacité, graphes de travail | P2, P3, P10 |
| T-NON-9 | compression neuronale « à l'échantillon » | P4, P6b |
| T-NON-13 | PNJ : transcription vers réseau de tâches ; déclenchement du chemin GPU de foule | P6d |
| T-NON-14 | physique : AVBD, solveur GPU par contrainte, pipeline rigide réparti CPU et GPU | P5 |
| T-NON-16 | animation : motion matching à variété de phases ; synchronisation des lèvres apprise | P6b |
| T-NON-21 | fovéation par le regard ; séquenceur à paires de clés ; reprojection 6 degrés de liberté | P2, P3, P6e |
| T-NON-23 | audio : champs d'ondes précalculés, regroupement de rayons, HRTF personnalisée, son de moteur | P6b |
| T-NON-26 | interface : Loop-Blinn avant confirmation de son échéance | P3b, P6b |
| T-NON-27, T-NON-28 | monde : deltas de visibilité par région ; océan en couches de fréquence | P6, P6c, P9 |
| T-NON-31, T-NON-32 | effets : mémoire de grille creuse prédite par le CPU ; volume creux en seaux de profondeur | P6b, P10 |
| T-NON-33 | décalques : subdivision hiérarchique de la vue | P3 |
| T-NON-34 | transparence à voxels adaptatifs avant relecture | P3c |
| T-NON-35 | pluie à partir d'échantillons d'images réelles | P6b, P6c |
| T-NON-46 | entrées adaptées par IA ; gestes mains libres | P6b, P7 |
| T-NON-49 | code de jeu : rechargement à chaud, sauvegarde partagée, caméra liée à la visée | P7 |
| T-NON-55, T-NON-56 | édition collaborative ; annulation sélective par clés ; séquenceur et manipulateurs | P8, P1, P3b, P6e |
| T-NON-71 | chargement d'assets en flux | P4, P8b |

---

## 5. Ce qui n'est pas vérifié

Les grands manques des études, réunis par thème, une ligne chacun.

**Plateformes non mesurées**
- Aucune mesure sur Windows, Linux, Android, iOS, consoles ni PC à GPU séparé : tout ce qui ne s'exécute pas sur Metal est « conçu sans être mesuré » (DEC-142, DEC-148).
- Aucun coût en ms sur Apple Silicon pour les sondes, cascades, surfels, GTAO, SSR, mesh shaders, rastérisation logicielle, nuages, tables du ciel (RND § 7).
- Absence d'aide matérielle aux rayons sur M2 Max déduite des tables de capacités, pas lue (RND § 7) ; limites des mesh shaders sur Apple8 : témoignages seulement.
- Ce qui exige du matériel absent : deux GPU (B-GPU-10), un casque, du genlock, un capteur de latence (AFF B8), des écrans à 240-480 Hz, un PC hybride (ORDO).
- Capture GPU déclenchée par programme sous Metal ; disponibilité et coût de MetalFX débruitant sur M2 Max (DBG, RND).
- x86-64 : maths, journal, SIMD, déterminisme inter-architectures : conçus, jamais mesurés ici (SOCLE, ECS).
- Kits de consoles sous accord de confidentialité : exigences non lues (MJ, HJ).

**Chiffres de seconde main**
- Présentations de studios (GDC 2011, 2017, 2018, 2024), billets d'Epic sur Nanite, diapositives de Karis 2021, Hillaire 2020 (accès refusé) : résumés ou liens non lus (RND, MJ).
- Chiffres de Tracy (miroirs de son dépôt), de bibliothèques de physique, d'agrandisseurs : de miroirs ou de documentations, matériel souvent non précisé (DBG, PHY, IMG).
- Comparaisons de vendeurs (Perforce, Diversion, Anchorpoint) sans mesure indépendante (EQP).
- Chiffres de grande échelle (joueurs par serveur, EVE, Fortnite, GTA Online, Warzone) : presse ou sources contradictoires (MJ).
- Coûts de calcul du réseau à 120 Hz et dimensionnement à un million de joueurs : des hypothèses, pas des mesures (MJ).

**Licences à relire**
- Toute la chaîne réseau (quinn, rustls, wtransport, iroh…) : `cargo deny` n'a pas été lancé pendant l'étude (MJ).
- Licences de `gix`, `libgit2`, `yrs`, GPUI, Feathers, `csgrs`, `transform-gizmo`, Draco, METIS, SHaRC et NRC, Stellarium, catalogues d'étoiles : de mémoire ou non lues (EQP, EDI, RND).
- Licences des poids de modèles d'IA et des données d'entraînement (LAFAN1, AMASS, RNNoise) : à relever au design (IA, ANI, AUD).
- Compatibilité de la licence de Gaia (CC BY-SA 3.0 IGO) avec la distribution du moteur : non tranchée (RND).

**Brevets**
- Aucune revendication lue en entier pour code de jeu, éditeur, export web, audio, usages hors jeu ; statuts « actif » non confirmés (JEU, EDI, WEB, AUD, HJ).
- Étude des brevets de rendu : environ 25 recherches faites sur 150 prévues ; ombres (hors cartes virtuelles), cheveux, LTC non cherchés (BRE).
- Pays où le jeu sera vendu, état réel des taxes, brevets non encore publiés : non vérifiés (BRL).

**Comportement des autres produits**
- Documentation de l'app de référence (Nanite, verrous Perforce, Multi-User Editing, Network Profiler) : 403, résumés ou forums (RND, EQP, DBG).
- Existence d'un décodeur GPU des codecs de meshoptimizer, de `meshopt` conforme à `deny.toml`, présence d'outils de Godot et d'Unity dans un jeu exporté : inconnus (RND, DBG).
- Tout le code de l'export web de Trillion3D et le code des nuages et de l'atmosphère du moteur web : non relus (RND, WEB).

**Données et usages**
- Besoins réels des artistes et des designers : synthèse des produits, aucune étude indépendante (EQP).
- Valeurs de la grille de niveaux du ciel : points de départ proposés, aucun mesuré (RND).
- Plusieurs GPU : non étudié dans l'étude de rendu ; foudre, arc-en-ciel, halos, neige, flaques : pratique décrite, aucune présentation de studio lue (RND).

---

## 6. Bancs à écrire

Liste dédoublonnée des bancs de préparation proposés par les études, par chantier. Aucun n'est
une mesure faite ; chacun se lance seul sur la machine de mesure du moment, avec la machine, la
commande et le commit publiés. Un banc qui exige un autre matériel est écrit et bloqué
(DEC-142). Les bancs de P1 déjà mesurés (`prep-maths`, `prep-memoire`, `prep-ecs`,
`prep-scene-formats`, `prep-reglages-formats`, `prep-commandes-compilation`,
`prep-commandes-mcp-liste`) ne sont pas repris ; leur remesure est citée dans les tableaux.

### P1 (cœur, ordonnanceur, frame, ECS, commandes, réglages, scènes)

- Socle : `prep-maths` (lots, `fearless_simd`), `prep-memoire` (défauts de page B2, gros blocs B3, journal par centiles B4, `bench/pool` B6, temps de build B7), test d'identité des maths T1.
- Ordonnanceur et frame : `prep-frame-attente`, `prep-ordonnanceur`, `bench/ordonnanceur` (domaines, queue), `bench/frame-pipeline` (allure), `bench/frame-pipeline` (après repos B6, énergie par image B8), session de conseil Android B10.
- ECS : `prep-ecs-contention`, `prep-ecs-masse`, `prep-ecs-photo-grain`, `prep-ecs-groupes`, `prep-ecs-xarch`, `prep-ecs-simd`, `prep-ecs-relations`, `prep-ecs-positions`, `prep-ecs-classique`.
- Commandes, réglages, scènes : `prep-commandes-recherche`, `prep-commandes-socket-windows`, `prep-reglages-lecture`, `prep-scene-fusion`, `prep-cuisson-formats`, `prep-durable-plateforme`.
- Temps et couleur : `prep-temps-rationnel`.
- Débogage : `debug-off` et `debug-draw`, banc « photo du monde », banc « observation », banc « allumer ne change rien », capture GPU par programme sous Metal.
- Équipe : fusion par pilote contre git seul, variante (a) de git, 10 000 fusions au hasard, diff sémantique, migration paresseuse, cache de cuisson partagé (six bancs de l'étude, EQP § 6).
- Multijoueur : coût du retour en arrière (resimulation par pas, 12 et 24 pas), `bench/reseau-serveur`, `bench/latence`.
- Export web (socle) : `prep-web-wasm-compile`, `prep-web-threads`, `prep-web-memory`, `prep-web-storage`.

### P2 (couche GPU, présentation, latence)

- GPU : B-GPU-1 liaison, B-GPU-2 barrières, B-GPU-3 asynchrone, B-GPU-4 tuiles, B-GPU-5 alias, B-GPU-6 pilotage GPU, B-GPU-7 pipelines, B-GPU-8 shaders, B-GPU-9 graphe immobile, B-GPU-10 second GPU (bloqué), B-GPU-11 plantage, B-GPU-12 rayons.
- Présentation : `bench/pilote-de-rythme`, `bench/modes-de-presentation`, `bench/reprojection-tardive`, `bench/regularite`, `bench/precision-limiteur`, `bench/entree-haute-frequence`, `bench/hdr-sortie`, `bench/latence-materielle` (conçu, non lancé), `bench/generation-images`.
- Brevets de rendu : B-repro-1 « rotation + marge », B-gen-1 « interpolation sans masques ».
- Casque : `prep-stereo-multivue`.
- Export web : `prep-web-shaders`, `prep-web-dispatch`.
- Éditeur : `prep-editeur-image-partagee`, `prep-editeur-fenetres`, `prep-editeur-latence-entree`.
- Hors jeu : `prep-synchro-noeuds`, `prep-opentrackio`.

### P3, P3b, P3c, P3d (rendu, interface de l'éditeur, matières)

- Matières et éclairage : B1 à B9 de l'étude des matières, B-lum, B-lum-1 « nombreuses lumières », B-lum-2 « hachage ».
- Peau : B-peau-1 « noyau tabulé » (avec les bancs de peau, cheveux, yeux et tissu des matières).
- Géométrie et lumière indirecte (étude de rendu) : B1 mesh shaders ou calcul, B2 rastérisation 64 bits, B3 taille de paquet, B4 visibility buffer 64 bits, B5 traversée par niveaux, B9 transition de niveau, B11 candidats de lumière indirecte, B12 structure de scène pour les rayons, B13 AO et reflets, B14 MetalFX débruitant, B15 scène immobile avec GI et ciel, B16 ciel, B17 nuages et réutilisation, B18 HDR sur écran, B19 sélection des chemins.
- Ombres : B-om-1 « gel », B-om-5 « loin », B-om-6 « foule », B-om-7 « pénombre », B-om-8 « cheveux », B-om-10 « soleil mobile », B-om-11 « référence », B-om-12 « étalons ».
- Image dans le temps : B1 qualité, B2 coût, B3 produit scalaire contre matrices, B4 rejet, B5 scène immobile, B6 chaîne finale, B7 place de la profondeur de champ, B8 bloom, B9 histogramme, B10 génération d'images, B11 résolution dynamique, B12 entraînement.
- Interface : `prep-ui-reactivite`, `prep-ui-mise-en-page`, `prep-ui-ecritures`, `prep-ui-texte`, `prep-ui-couche`, `prep-ui-vecteurs`, `prep-ui-a11y`, `prep-ui-monde`.
- Éditeur (rendu) : `bench/editeur-vue-3d`, `prep-editeur-graphe`, `prep-editeur-shaders-rechargement`.
- Cinéma et vidéo : `prep-image-par-image`, `bench/film-accumulation`, `bench/film-passes`, `bench/film-couleur`.

### P4 (assets, cuisson, streaming)

- `prep-cuisson-cache`, `prep-codecs-blocs`, `prep-conteneur-structures`, `prep-textures-qualite`, `prep-es-lecture`, `prep-eparse-contre-table`, `prep-streaming-coupure`, `prep-retroaction`, `prep-rechargement`, `prep-neuronal-charge`.
- Autres études : `prep-tessellation-cao`, `prep-grande-maquette`, `prep-anim-codec`, `prep-audio-decodeurs`, B6 décodage des codecs de meshoptimizer, B7 ordre des triangles contre recouvrement, B10 qualité du simplificateur, `prep-editeur-index-assets`, `prep-editeur-vignettes`.
- Export web : `prep-web-textures`, `prep-web-streaming`.

### P5 (physique)

- `prep-physique-moteurs`, `prep-physique-solveur`, `prep-physique-continu`, `prep-physique-statique`, `prep-physique-cellules`, `prep-physique-sommeil`, `prep-physique-scaling`, `prep-physique-retour`, `prep-physique-determinisme`, `prep-physique-effets-gpu`, `prep-physique-requetes`, `prep-physique-personnages`, `prep-physique-vehicules`, `prep-physique-destruction`.

### P6, P6b, P6c, P6d, P6e (monde, animation, audio, effets, PNJ, film)

- Animation : `prep-anim-eval-lots`, `prep-anim-melange`, `prep-anim-ik`, `prep-anim-identite`, `prep-anim-budget`, `prep-anim-appris`, `prep-mm-recherche`, `prep-face-morphs`, `prep-skin-qualite`, `prep-skin-gpu`, `prep-foule-anim`, `bench/animation-foule`.
- Audio : B-AUD-1 `bench/audio-latence`, B-AUD-2 `prep-audio-rappel`, B-AUD-3 `prep-audio-voix`, B-AUD-4 `prep-audio-virtuel`, B-AUD-6 `prep-audio-propagation`, B-AUD-7 `prep-audio-gpu`, B-AUD-9 `prep-audio-hors-temps-reel`, B-AUD-10 `prep-audio-horloge`, B-AUD-12 `prep-audio-repos`, `prep-audio-ordre-ambisonique`, `prep-audio-appareils`.
- Effets : `prep-particules-gpu`, `prep-particules-rendu`, `prep-particules-transparence`, `prep-collision-effets`, `prep-lumieres-effets`, `prep-flipbook-mouvement`, `prep-fumee-grille`, `prep-fluide-mpm`, `prep-decalques`, `prep-meteo`, `prep-budget-effets`, `prep-effets-determinisme`, `prep-effets-cpu-gpu`.
- Monde : `prep-monde-cle`, `prep-monde-precision`, `prep-monde-prediction`, `prep-monde-cook`, `prep-monde-activation`, `prep-monde-genese`, `prep-monde-terrain`, `prep-monde-eau`, `prep-monde-ecarts`, `prep-monde-3dtiles`, B8 HLOD fusion ou simplification.
- PNJ : `bench/nav-generation`, `bench/nav-chemins`, `bench/nav-mise-a-jour`, `bench/evitement`, `bench/foule-120`, `bench/perception`, `bench/pnj-photo`, `bench/pnj-decision`, `bench/pnj-langage`.
- Film : `prep-pistes`, `prep-sequenceur-evaluation`, `bench/film-export`, `bench/film-ferme`.

### P7 (code de jeu)

- `prep-recharge-code`, `prep-liaison-rechargement`, `prep-etat-recharge`, `prep-panne-systeme`, `prep-entrees-intentions`, `prep-camera-collision`, `prep-sauvegarde-fond`, `prep-effets-jeu`, `prep-evenements-jeu`, `prep-rejeu-jeu`, `bench/build-application`.

### P8, P8b, P8c (éditeur, export web, modèles d'IA)

- Éditeur : `prep-editeur-historique`, `prep-editeur-inspecteur-multi`, `prep-editeur-jouer-demarrage`, `prep-editeur-session-commune`, `prep-editeur-booleens`, `prep-extension-wasm`.
- Export web : `prep-web-audio`, `prep-web-transport`.
- Modèles d'IA : banc du moteur d'inférence (candle, llama-cpp en process enfant, mistral.rs, ort, tract, burn), banc du téléchargeur et du stockage adressé par contenu (à écrire au design).

### P9, P9b, P9c, P10, P11

- P9b : `bench/serveurs-simulation`, `bench/cmp-traversee`.
- P9c : `bench/pv-frustum`, `bench/pv-video-ip`, `bench/pv-incrustation`.
- P10 : B-om-2 « 32 bits », B-om-3 « éparse », B-om-4 « pages », B-om-9 « loin de l'origine ».
- P11 : `bench/jumeau-liaisons`.

---

## 7. Incohérences relevées

Sans trancher : ce sont des écarts à régler par le mainteneur ou par l'agent de conduite.

1. **Études sans section propre dans la règle 03.** Le suivi (`recherche-suivi.md`) marque les études multijoueur, débogage, équipe, rendu, brevets de la lumière et modèles d'IA « écrite » (décisions DEC-136, DEC-137, DEC-143 à DEC-149), non « verrouillée ». La règle 03 n'a pour elles aucun identifiant propre (hors `T-NET-1`, `T-DOC-5`, et des lignes T-RND amendées par DEC-149). Les tableaux 2.21, 2.22, 2.23 et 2.25 écrivent donc « hors règle 03 ». Ciel, niveaux de détail (LOD), HLOD et végétation de l'étude de rendu n'ont pas non plus d'identifiant.
2. **Textures du web.** Corrigé le 2026-11-18 : `T-WEB-15` ne vise plus que le chemin 2 pour Basis et renvoie le chemin 1 aux formats de l'outil d'assets de Trillion3D, comme `T-IO-7`.
3. **Date d'expiration du brevet de peau de Disney.** Corrigé le 2026-11-18 : l'étude des matières (§ 2.6) renvoie à la date 2035-03-24 de l'étude des brevets de rendu, et cite US 8,064,726.
4. **Clé de cellule.** Corrigé le 2026-11-18 : `T-MON-1` dit 64 bits par défaut (DEC-217), option `cell-key-128` ; le banc `prep-monde-cle` confirme ou rouvre ce défaut par amendement.
5. **Brevets de l'étude de l'image dans le temps.** Corrigé le 2026-11-18 : le suivi ajoute « brevets à faire relire » (US 10,116,916, US 12,039,694 et US 12,657,655, cités par `T-NON-5`).
6. **Étude des brevets de la lumière.** Pas un écart : écarter ReSTIR en attendant la lecture est le parti prudent ; la lecture reste due avant toute réouverture. Elle recommande « un conseil relise » avant sortie commerciale ; DEC-149 écarte la famille ReSTIR sans attendre ; `T-RND-4` et `T-RND-9` écrivent en conséquence. La lecture complète des revendications de US 11,315,310, US 11,935,177, US 12,423,906 et US 11,948,246 reste demandée par l'étude (BRL § 6).
7. **Bancs sans nom `prep-…`.** Les études de rendu, d'ombres, d'image dans le temps, des matières, de la couche GPU, de l'affichage, du débogage et de l'équipe numérotent leurs bancs (`B1`, `B-om-1`…) au lieu de leur donner un nom `prep-…` ; la section 5 les garde tels quels. Un même numéro (B1, B2…) désigne des bancs différents d'une étude à l'autre.
