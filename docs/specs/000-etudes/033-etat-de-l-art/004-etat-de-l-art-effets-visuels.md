# État de l'art : la carte du tour de recherche (DEC-150) — partie 3/4
Index : [etat-de-l-art.md](001-etat-de-l-art.md)

### 2.17 Effets visuels

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Particules | un seul moteur sur GPU, listes des mortes et des vivantes, dessin indirect | T-EFX-1 | P6b, P2 | `prep-particules-gpu` | conçue, à mesurer |
| Particules et ECS | une particule n'est ni dans l'ECS ni dans la photo ; un effet est une entité | T-EFX-2, T-NON-37 | P1, P6b | test de sauvegarde | conçue, à mesurer |
| Particules qui touchent le jeu | simulées deux fois : version de jeu sur processeur, version visuelle sur GPU | T-EFX-3 | P6b, P5 | test d'identité | conçue, à mesurer |
| Collision d'effets | contrat unique « distance et normale », quatre sources | T-EFX-4, T-EFX-19 | P3c, P6b, P5 | `prep-collision-effets` | conçue, à mesurer |
| Rendu des particules | trois chemins choisis par effet d'après le recouvrement | T-EFX-5 | P3, P6b | `prep-particules-rendu` | conçue, à mesurer |
| Transparence et temps | sans ordre avec WBOIT prêt ; vecteurs de mouvement et masque de réactivité | T-EFX-6, T-EFX-7 | P3, P3c, P6b | `prep-particules-transparence` | en attente de lecture de brevets (AVBOIT) |
| Chaleur et distorsion | passe à part avant la translucidité sans ordre | T-EFX-8 | P3c | image de référence | conçue, à mesurer |
| Lumières des effets | grille de lumières partagée, plafond par cellule | T-EFX-9, T-EFX-10 | P3, P3c, P6b | `prep-lumieres-effets` | en attente de lecture de brevets (tirage de lumières) |
| Fumée et feu | trois paliers : flipbooks, grille 3D creuse, explosions précalculées | T-EFX-11 à 13 | P4, P6b, P10 | `prep-flipbook-mouvement`, `prep-fumee-grille` | en attente de lecture de brevets (grille creuse NVIDIA) |
| Fluides d'effet | MLS-MPM et rendu de fluide en espace écran | T-EFX-14 | P6b | `prep-fluide-mpm` | en attente de lecture de brevets |
| Éclairage neuronal de la fumée | piste de recherche, hors chemin principal | T-EFX-15 | après P10 | comparé à `prep-flipbook-mouvement` | conçue, à mesurer |
| Décalques | cuits dans la texture virtuelle, à grappes, sur personnages animés en espace UV | T-EFX-16, T-EFX-17 | P3, P4, P6b | `prep-decalques` | en attente de lecture de brevets (subdivision hiérarchique écartée) |
| Rubans, météo, éclairs | rubans en calcul, météo en trois étages, éclairs par graine, effets d'écran | T-EFX-18, T-EFX-20 à 22 | P6b, P6c | `prep-meteo` | conçue, à mesurer ; pluie à échantillons réels écartée |
| Outil d'auteur | modules ordonnés plus graphe de valeurs, aucune compilation sur une frame | T-EFX-23 | P6b, P3b, P8 | test de rechargement | conçue, à mesurer |
| Budget d'effets | en ms GPU mesurées, quatre niveaux | T-EFX-24 | P2, P6b | `prep-budget-effets` | conçue, à mesurer |
| Déterminisme et réseau | générateur par instance, tirage par hachage ; seul l'événement d'effet voyage | T-EFX-25 à 27 | P1, P6b, P6e, P9, P9b | `prep-effets-determinisme` | conçue, à mesurer |
| Chemins et repli | table « capacité, chemin, repli, état » ; effets de fond à basse priorité ; lancer de rayons au cinéma | T-EFX-28 à 30 | P2, P6b, P10 | `prep-effets-cpu-gpu` | conçue, à mesurer |

### 2.18 Code de jeu

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Itération | trois couches : données partout, code natif sur poste par correctif binaire (`subsecond`), mods en WebAssembly | T-JEU-1, T-JEU-2 | P7, P4 | `prep-recharge-code`, `prep-liaison-rechargement` | en attente de lecture de brevets (rechargement à chaud) |
| Frontière moteur-jeu | descripteurs de données à nom stable, refus d'un module d'empreinte différente | T-JEU-3, T-JEU-4 | P7, P1 | test d'empreinte | conçue, à mesurer |
| État à travers un rechargement | sérialisation des seuls champs `saved`, échange entre deux pas | T-JEU-5, T-JEU-6 | P1, P7 | `prep-etat-recharge` | conçue, à mesurer |
| Une réponse par plateforme | table « plateforme, voie, état » | T-JEU-7, T-JEU-9 | P7 | `prep-liaison-rechargement` | conçue, à mesurer |
| Panique dans un système | attrapée à la frontière du système, le système fautif est coupé | T-JEU-8 | P1, P7 | `prep-panne-systeme` | conçue, à mesurer |
| Mods | WebAssembly seulement, hôte Wasmtime derrière une interface à nous | T-JEU-10 | P7, P8b | test de limites | conçue, à mesurer |
| Entrées | couche d'intentions, carte d'entrées rechargeable, remappage et accessibilité (plancher Xbox XAG 107), échantillon relu au dernier instant | T-JEU-11 à 13 | P2, P6b, P7 | `prep-entrees-intentions` | en attente de lecture de brevets (IA d'entrées, gestes libres) |
| Caméra | pile de comportements en données, collision par requêtes en lots, scénarios nommés | T-JEU-14, T-JEU-15 | P7, P5, P6e | `prep-camera-collision`, `prep-rejeu-jeu` | en attente de lecture de brevets (caméra liée à la visée) |
| Contrôleur de jeu | machine à états compacte, transition en fonction pure | T-JEU-16 | P7, P5 | test « même entrée, même monde » | conçue, à mesurer |
| Sauvegarde | photo de l'autorité écrite par tâche de fond ; migrations déclarées ; interface de stockage par plateforme | T-JEU-17 à 19 | P1, P6, P7, P9 | `prep-sauvegarde-fond` | en attente de lecture de brevets (sauvegarde en nuage) |
| Inventaire | définition en ressource, instance compacte, conteneur en relation | T-JEU-20 | P7 | test d'échange rejoué | conçue, à mesurer |
| Capacités et effets de jeu | attribut = base + pile de modificateurs ordonnée ; échéancier en roue de temps | T-JEU-21, T-JEU-22, T-NON-50 | P7, P9 | `prep-effets-jeu` | conçue, à mesurer |
| Événements | trois sortes jamais mêlées : commandes, événements de jeu, événements de présentation | T-JEU-23 | P7, P6b | `prep-evenements-jeu` | conçue, à mesurer |
| Dialogues et quêtes | deux graphes de données dans le format de scène, conditions en expressions | T-JEU-24 | P7, P8 | tests de pseudo-localisation | conçue, à mesurer |
| Tests de jeu | un seul format : commandes datées plus empreintes d'état | T-JEU-25 | P1, P7 | `prep-rejeu-jeu` | conçue, à mesurer |
| Mécaniques en modules | une crate par mécanique, outils dans l'éditeur | T-JEU-26, T-JEU-27 | P7, P8 | `bench/build-application` | conçue, à mesurer |

### 2.19 Éditeur

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| « Jouer » | processus enfant lancé d'un instantané de la scène, image par surface partagée | T-EDI-1 | P2, P3b, P8 | `prep-editeur-image-partagee`, `prep-editeur-jouer-demarrage` | conçue, à mesurer |
| Éditeur et jeu livré | l'éditeur complet n'entre jamais dans un jeu livré ; vue de débogage en lecture seule en module | T-EDI-2 | P3b, P8 | `bench/build-application` | conçue, à mesurer |
| Actions | toute action de l'éditeur est une commande enregistrée | T-EDI-3 | P1, P3b | test de parité | conçue, à mesurer |
| Annulation | un historique par document, fusion des gestes, lot atomique | T-EDI-4 | P1, P3b, P6c | `prep-editeur-historique` | conçue, à mesurer |
| Inspecteur | par réflexion, édition multiple en un lot atomique | T-EDI-5 | P1, P3b | `prep-editeur-inspecteur-multi` | conçue, à mesurer |
| Fenêtres | natives détachables, une surface et un rythme par fenêtre, rien au repos | T-EDI-6 | P2, P3b | `prep-editeur-fenetres`, `prep-editeur-latence-entree` | conçue, à mesurer |
| Manipulateurs | déplacer, tourner, mettre à l'échelle, écrits par nous | T-EDI-7 | P3b, P2 | `bench/editeur-vue-3d` | en attente de lecture de brevets (accrochage) |
| Recherche | par la même surface que `command.search` | T-EDI-8 | P3b, P8 | durée sur 10⁶ assets | conçue, à mesurer |
| Graphes | un seul composant et un seul modèle pour matière, effets, dialogues, quêtes, animation | T-EDI-9 | P3b, P6b, P8 | `prep-editeur-graphe` | conçue, à mesurer |
| Index d'assets | persistant, incrémental, lu sur un instantané immuable | T-EDI-10 | P4, P8 | `prep-editeur-index-assets`, `prep-editeur-vignettes` | conçue, à mesurer |
| Shaders | recompilation en fond, le dernier pipeline correct reste actif | T-EDI-11 | P2, P3b | `prep-editeur-shaders-rechargement` | conçue, à mesurer |
| Édition à plusieurs | hôte qui ordonne les commandes, annulation de chacun ; CRDT seulement pour le texte long | T-EDI-12 à 14 | P8, P1 | `prep-editeur-session-commune` | en attente de lecture de brevets (édition collaborative) |
| Séquenceur | évaluation sans état ; pré-roulement et cache aux repères ; échange OpenTimelineIO | T-EDI-15 à 17 | P6e, P3b | `prep-sequenceur-evaluation`, `prep-pistes` | en attente de lecture de brevets (paires de clés, ligne de temps) |
| Extensions | deux étages (Rust de confiance, WebAssembly isolé) ; panneau d'extension en données | T-EDI-18, T-EDI-19 | P3b, P8, P7 | `prep-extension-wasm` | conçue, à mesurer |
| Assistant d'IA | niveaux d'accès par classe d'effet, lecture seule par défaut, texte `untrusted` | T-EDI-20, T-EDI-21 | P8, P8c, P1 | test sans accord | conçue, à mesurer |
| Modélisation | blockout et booléens à nous ; pinceaux de terrain sur GPU | T-EDI-22, T-EDI-23 | P8, P6c | `prep-editeur-booleens` | conçue, à mesurer |
| Profileur et réalité virtuelle | panneau de coûts lisant les compteurs par commande ; éditeur en VR bloqué sans casque | T-EDI-24, T-EDI-25 | P8 | test | conçue, à mesurer |

### 2.20 Usages hors jeu (cinéma, industrie, production virtuelle, réalité virtuelle et augmentée)

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Temps du cinéma | cadence rationnelle (24000/1001), code temporel avec images sautées, horloge image par image | T-FILM-1, T-FILM-2 | P1, P3c, P6e | `prep-temps-rationnel`, `prep-image-par-image` | conçue, à mesurer |
| Séquenceur à pistes | temps en ticks entiers, courbes, sous-séquences, plans avec caméra | T-FILM-3 | P1, P6e | `prep-pistes` | en attente de lecture de brevets (montage non linéaire) |
| Montage | OpenTimelineIO en lecture et écriture ; USD pour l'animation | T-FILM-4 | P6e, P4 | aller-retour sur montages publics | conçue, à mesurer |
| Rendu par accumulation | échantillons temporels et spatiaux, flou et profondeur de champ exacts | T-FILM-5, T-FILM-6 | P3c, P6e, P10 | `bench/film-accumulation` | conçue, à mesurer |
| Sorties image et vidéo | EXR multicouche, AV1 et codecs du système ; passes de composition (AOV) | T-FILM-7 à 9 | P3, P6e | `bench/film-export`, `bench/film-passes` | conçue, à mesurer |
| Couleur | espace déclarable dès P1, opérateurs en Rust, lecture d'OpenColorIO, ACES 2.0 | T-FILM-10 | P1, P2, P3c, P6e | `bench/film-couleur` | conçue, à mesurer |
| File de rendu | travaux reprenables, ferme de calcul sur les serveurs de P9b | T-FILM-11 | P6e, P9b | `bench/film-ferme` | conçue, à mesurer |
| Caméra de cinéma | physique, alignée sur OpenTrackIO | T-FILM-12 | P3, P6e | test d'aller-retour | conçue, à mesurer |
| Import de CAO et BIM | glTF et OpenUSD (TOSL 1.0 admise), STEP et IFC 4.3, retessellation selon la distance | T-CAO-1 à 3 | P4 | `prep-tessellation-cao` | conçue, à mesurer |
| Grandes maquettes | sous-arbre chargé à la demande, instances, `f64` puis `f32` relatif | T-CAO-4 à 6 | P1, P3, P6, P11 | `prep-grande-maquette` | conçue, à mesurer |
| Configurateurs et jumeaux | variante = commande ; liaisons OPC UA et MQTT | T-CAO-7, T-CAO-8 | P11 | `bench/jumeau-liaisons` | conçue, à mesurer |
| Rendu physiquement exact | unités photométriques dès P1, profils IES, ciel physique | T-CAO-9 | P1, P3c, P10 | test de conformité | conçue, à mesurer |
| Mur LED et suivi | projection hors axe, lecteur OpenTrackIO (FreeD en second), code temporel LTC | T-PV-1 à 3 | P3, P9c, P1 | `bench/pv-frustum`, `prep-opentrackio` | conçue, à mesurer |
| Grappe de machines | horloge commune, pas daté, barrière de présentation ; genlock en module bloqué | T-PV-4, T-PV-5 | P9c, P2 | `prep-synchro-noeuds` | conçue, à mesurer ; genlock conçu sans être mesuré |
| Vidéo professionnelle | NDI, SDI chargés à l'exécution ; ST 2110 par la bibliothèque Intel ; incrustation et habillage | T-PV-6 à 10 | P9c, P3c | `bench/pv-video-ip`, `bench/pv-incrustation` | conçue, à mesurer ; SDI et ST 2110 conçus sans être mesurés |
| Réalité virtuelle | module `xr` : OpenXR 1.1 et visionOS en même temps ; « vues » au pluriel dans P2 | T-XR-1, T-XR-2 | P2 | essai sur simulateur du runtime | conçue, à mesurer ; conçue sans être mesurée sur casque |
| Stéréo et fovéation | multivue en un seul tour pour deux yeux ; fovéation par le matériel et suivi du regard | T-XR-3, T-XR-4 | P3, P2 | `prep-stereo-multivue` | fovéation en attente de lecture de brevets (Intel, Meta) |
| Reprojection et données sensibles | rotation seule libre ; regard et mains jamais journalisés sans accord ; latence publiée de la pose à la soumission | T-XR-5 à 7 | P2, P9 | marqueurs du moteur | conçue, à mesurer |
| Réalité augmentée, passthrough | module `ar` par plateforme ; passthrough avec le premier casque | T-XR-8, T-XR-9 | P7, P8b, P2, P11 | à écrire avec le premier appareil | conçue, à mesurer |

### 2.21 Multijoueur

Les lignes ci-dessous n'ont pas d'identifiant propre dans la règle 03 (sauf `T-NET-1`) ; elles
viennent de l'étude `etude-multijoueur.md` et de DEC-136, DEC-137, DEC-147.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Modèle de réseau | serveur qui fait foi, client qui prédit, correction par retour en arrière puis rejeu ; une partie solo est une partie dont le réseau est éteint | T-NET-1 ; DEC-136 | P9 | coût du retour en arrière (12 et 24 pas) | conçue, à mesurer |
| Photo et restauration rapides | l'état prédit seul est photographié et rejoué | T-ECS-5, T-PHY-6 ; MJ § 3 | P1, P9 | `prep-ecs-photo-grain`, `prep-physique-retour` | conçue, à mesurer |
| Commandes | toute action datée du pas visé, attribuée, numérotée, même en solo | hors règle 03 (MJ § 4) | P1, P9 | test d'invariance 1, 2 et 8 workers | conçue, à mesurer |
| Bande passante | écart contre la dernière version acquittée, quantification par champ, pertinence et priorité | T-NET-1 ; MJ § 5 | P9 | `bench/reseau-serveur` | conçue, à mesurer |
| Déterminisme | « même binaire, même machine » par défaut ; identité entre architectures sur demande | T-ECS-6, T-CPU-13, T-PHY-7, T-IA-8 | P1, P5, P9 | `prep-ecs-xarch` | conçue, à mesurer |
| Transport | interface à quatre réalisations : bouclage, QUIC natif (quinn), WebTransport, WebSocket | T-NET-1, T-WEB-18 ; MJ § 7 | P9 | `bench/latence` ; `prep-web-transport` | conçue, à mesurer |
| Sécurité | le client est un adversaire ; jetons de connexion, limite d'amplification, fuzzing de chaque décodeur | hors règle 03 (MJ § 7.8) | P9 | cible de fuzz par décodeur | conçue, à mesurer |
| Serveur extractible | un seul programme, plusieurs rôles, trois tailles ; canaux ; services autour | hors règle 03 ; DEC-137 | P9b | `bench/serveurs-simulation` | conçue, à mesurer |
| Zones | une zone est un ensemble de cellules, la migration est l'extraction d'entités | T-MON-17, T-ECS-8 | P9b | à concevoir en P9b | conçue, à mesurer |
| Effets en réseau | seul l'événement d'effet voyage, jamais une particule | T-EFX-27 | P9, P9b | test de taille du message | conçue, à mesurer |
| Pair à pair et plateformes | un annuaire et un relais restent inévitables ; consoles sous accord de confidentialité | hors règle 03 (MJ § 10, 11) | P9, P9b | conçu sans être mesuré (consoles) | conçue, à mesurer |
| Module réseau d'un nouveau projet | `net` par défaut, `server` seulement pour le serveur dédié | DEC-147, DEC-101 | P1, P9 | test de build | conçue, à mesurer |

### 2.22 Débogage

Les lignes ci-dessous viennent de `etude-debug.md` et de DEC-144 ; la règle 03 ne porte pas
d'identifiant propre à cette étude. Les lignes voisines sont citées dans la colonne « Id ».

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Dessin de débogage | un seul dessin (capsules, boîtes, flèches, texte) en données dans des tampons par pas, catégories allumables, compilé à vide en production | hors règle 03 (DBG 3.2) | P1, P3, P8 | `debug-off` et `debug-draw` | conçue, à mesurer |
| Inspecteur vivant | sur la réflexion, par commande, abonnement aux changements (au plus un message par pas) | hors règle 03 (DBG 3.3) | P1, P8 | banc « observation » | conçue, à mesurer |
| Protocole de fil | un seul protocole (`link`) pour l'éditeur, le terminal, l'IA, l'appareil et le serveur | hors règle 03 (DBG 3.3) | P1, P8 | banc « observation » | conçue, à mesurer |
| Enregistrement et retour dans le temps | cadence, graine, commandes datées, photos, empreintes ; bâti sur le rejeu exact | T-PHY-16, T-IA-10, T-ANI-16, T-JEU-25 | P1, P8 | banc « photo du monde » | conçue, à mesurer |
| Profileurs | un seul flux de mesures, Tracy sur demande, petit bloc de compteurs en production | T-CPU-15, T-CPU-14, T-EDI-24 | P1, P8 | test de branchement | conçue, à mesurer |
| Débogage GPU | marqueurs, validation, crochets des fabricants | T-GPU-16 | P2 | B-GPU-11 | conçue, à mesurer |
| Vues par système | chaque module déclare ses vues avec un coût annoncé ; menu construit du catalogue | hors règle 03 (DBG 3.6) | P8 | banc « allumer ne change rien » | conçue, à mesurer |
| Console de commandes | module `console` : présente en test, absente par défaut du jeu livré | DEC-144 | P1, P8 | test de build | conçue, à mesurer |
| Principe | allumer un outil ne change jamais la simulation ; trois sorties (développement, test, production) | hors règle 03 (DBG 3.10) | P1 | banc « allumer ne change rien » | conçue, à mesurer |

### 2.23 Équipe (travail à plusieurs, versions)

Étude `etude-equipe.md`, décisions DEC-143 et DEC-145. Les bancs de l'étude sont numérotés,
sans nom `prep-…`.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Fusion de scènes | pilote de fusion champ par champ, branché dans git, installé par commande | T-DOC-5 ; DEC-143 | P1, P8 | EQP banc 1, 2, 3 | conçue, à mesurer |
| Diff lisible | `scene.diff` sémantique (déplacé, renommé, chemins lisibles) | hors règle 03 (EQP 3.4) | P1, P8 | EQP banc 4 | conçue, à mesurer |
| Découpage des scènes | par zone de travail avec `include` ; tranches par hachage pour les données denses | hors règle 03 (EQP 3.5) | P1 | EQP banc 5 (migration paresseuse) | conçue, à mesurer |
| Projet prêt pour l'équipe | `project.create` écrit les fichiers ignorés, Git LFS, verrous et pilote de fusion | DEC-145 | P1, P4 | test | conçue, à mesurer |
| Identité d'asset | indépendante du chemin | T-IO-3 | P1, P4 | test de collision | conçue, à mesurer |
| Cache de cuisson partagé | rempli par la CI | T-IO-5 | P4 | EQP banc 6 ; `prep-cuisson-cache` | conçue, à mesurer |
| Fichiers lourds | LFS, verrouillables (`asset.lock*`), jamais de verrou sur du texte | DEC-145 ; T-NON-54 | P4 | — | conçue, à mesurer |
| Édition en direct | un hôte ordonne les commandes, terminée par un commit ordinaire avec co-auteurs | T-EDI-12, T-EDI-14 | P8, P1 | `prep-editeur-session-commune` | en attente de lecture de brevets |
| Commandes de versions | écrites contre une interface (git d'abord, puis Perforce, Diversion ou Lore) ; programme `git` du système | hors règle 03 (EQP 3.13) | P1, P8 | — | conçue, à mesurer |

### 2.24 Export web (deux chemins, DEC-215)

Chemin 1 : l'export par Trillion3D (le projet est converti vers lui). Chemin 2 : notre moteur
dans le navigateur avec WebGPU. « Les deux » vaut pour les deux chemins.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Compilation WebAssembly | contrôle statique des crates de l'ensemble d'export ; profil Cargo web à part (`panic = "abort"`) | T-WEB-1, T-WEB-2 | P1, P7, P8b | `prep-web-wasm-compile` | conçue, à mesurer |
| Fils d'exécution | fournisseur de fils ; zéro fil de travail possible ; deux binaires (avec fils et SIMD si la page est isolée) | T-WEB-3, T-WEB-8, T-WEB-9 | P1, P8b | `prep-web-threads` | conçue, à mesurer |
| Boucle de frame | appelée par l'hôte ; point d'entrée « avance d'une image avec cette heure » | T-WEB-4 | P1, P7, P8b | test avec un hôte de test | conçue, à mesurer |
| Stockage | interface asynchrone (fichiers natifs, OPFS, mémoire) ; cache d'assets dans OPFS et IndexedDB | T-WEB-5, T-WEB-16, T-NON-64 | P1, P4, P8b | `prep-web-storage`, `prep-web-streaming` | conçue, à mesurer |
| Mémoire | budget par classe d'appareil, arènes réutilisées ; pas de Memory64 | T-WEB-6, T-NON-62 | P1, P8b | `prep-web-memory` | conçue, à mesurer |
| Fil principal | jamais bloqué ; commandes par canal asynchrone | T-WEB-7, T-NON-63 | P1, P8b | analyse statique | conçue, à mesurer |
| Outillage | cargo, `wasm-bindgen`, `wasm-opt` ; compilateur de nuit à date épinglée isolé dans l'outil | T-WEB-10, T-NON-67, T-NON-68 | P8b | test d'isolement | conçue, à mesurer |
| Démarrage | petit module de départ, modules chargés à la demande | T-WEB-11 | P7, P8b | `prep-web-wasm-compile` | conçue, à mesurer |
| GPU (chemin 2) | WebGPU seul, variantes de capacités, limites demandées à l'ouverture | T-WEB-12 | P2, P8b | `prep-web-shaders` | conçue, à mesurer |
| Shaders (chemin 2) | Slang vers WGSL hors ligne, validé par Naga et Tint | T-WEB-13 | P2, P8b | `prep-web-shaders` | conçue, à mesurer |
| Commandes GPU (chemin 2) | peu de commandes, fusion de passes, dessin indirect niveau 1 | T-WEB-14 | P2, P3, P8b | `prep-web-dispatch` | conçue, à mesurer |
| Textures | chemin 2 : format universel Basis par défaut ; chemin 1 : formats de l'outil d'assets de Trillion3D | T-WEB-15, T-IO-7 | P4, P8b | `prep-web-textures` | conçue, à mesurer |
| Audio (chemin 2) | AudioWorklet, tampon circulaire sans attente | T-WEB-17 | P6b, P8b | `prep-web-audio` | conçue, à mesurer |
| Réseau | WebTransport d'abord, WebSocket en repli ; un navigateur est toujours client | T-WEB-18, T-NON-66 | P9, P8b | `prep-web-transport` | conçue, à mesurer |
| Rapport d'export | honnête : ce qui est gardé, réduit ou retiré ; navigateurs garantis (Chrome, Edge, Safari 26, Firefox) | T-WEB-19, T-WEB-20 | P8b | test par navigateur | conçue, à mesurer |
| Chemin 1 | liste de ce qui manque à Trillion3D (chargeur de module, appels au moteur) ; arbre d'interface en éléments de page | T-WEB-21, T-UI-12 | P7, P8b | test de la liste | conçue, à mesurer |
| Chargement d'assets en flux | à ne pas écrire avant la lecture du conseil | T-NON-71 | P4, P8b | — | en attente de lecture de brevets |

### 2.25 Modèles d'IA (éditeur)

Étude `etude-modeles-ia.md` (non verrouillée), DEC-135, DEC-216, DEC-132. Aucun identifiant
propre dans la règle 03.

| Sujet | Meilleure technique retenue | Id | Chantier | Banc | État |
|-------|-----------------------------|----|----------|------|------|
| Catalogue, téléchargeur, stockage | catalogue en données, reprise après coupure, empreinte SHA-256, stockage adressé par contenu | hors règle 03 (IA 10) ; DEC-135 | P8c | à écrire au design | conçue, à mesurer |
| Exécution | process enfant sans réseau (prouvé par le graphe des crates), mémoire plafonnée, un modèle à la fois | hors règle 03 (IA 4, 10) | P8c | banc du moteur d'inférence (IA 9) | conçue, à mesurer |
| Moteur d'inférence | à trancher par banc : candle, llama-cpp en process enfant, mistral.rs, ort, tract, burn | hors règle 03 (IA 9) | P8c | banc d'inférence (IA 9) | conçue, à mesurer |
| Squelette et poids de peau | un algorithme classique d'abord ; le modèle seulement s'il le bat à la mesure | T-ANI-5, T-ANI-9 | P8c, P6b | à écrire au design | conçue, à mesurer |
| Pilotage | toutes les actions sont des commandes (`ai.models.*`) ; destructrices confirmées | T-EDI-20, T-EDI-21, DEC-132 | P8c, P1 | test | conçue, à mesurer |
| Connexion d'un agent d'IA | lecture seule par défaut (`mcp.grants = observe`) | DEC-216 ; T-NON-60 | P1, P8c | test sans accord | conçue, à mesurer |
| Licences des poids | vérifiées contre une liste de poids admis ; le catalogue les montre | hors règle 03 (IA 13) ; DEC-135 | P8c | — | conçue, à mesurer |
| PNJ à langage | module éteint par défaut, interface en P6d, mise en œuvre après P8c | T-IA-9 | P6d, P8c | `bench/pnj-langage` | conçue, à mesurer |

---

