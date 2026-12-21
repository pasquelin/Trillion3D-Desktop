# P9c — Production virtuelle et grappes synchronisées

| | |
|---|---|
| **But** | Faire tourner le moteur sur un plateau de tournage et à l'antenne : des grappes de machines synchronisées pour les murs d'écrans LED, le suivi d'une caméra réelle, le code temporel, la synchronisation des images (genlock), les entrées et sorties vidéo professionnelles et l'incrustation en direct. |
| **Spec d'entrée** | aucune spec de l'app de référence nouvelle ; la référence est l'étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` |
| **Études d'entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` (DEC-177, DEC-181 à DEC-184) ; à connaître : `etude-affichage-latence.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` |
| **Designs à produire** | `grappes.md`, `suivi-et-temps.md`, `video-professionnelle.md` |
| **Porte** | **STOP-design** après chaque design, et un **conseil en brevets de la production virtuelle avant le premier design** (DEC-184). |
| **Dépend de** | P9b validé ; s'appuie sur P1 (temps rationnel, code temporel, source d'horloge extérieure, plusieurs étages de sortie), P2 (présentation, synchronisation, entrées), P3 (plusieurs vues, projection hors axe), P3c (couleurs, incrustation), P6e (séquences, couleurs), P9 (transport), P9b (serveurs sans fenêtre) |

P10 dépend de P9c : l'ordre est P9, P9b, P9c, P10 (DEC-182).

## Études d'entrée obligatoires (DEC-150)

Ces études sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (T-PV-1 à T-PV-10, T-NON-20, T-NON-21), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | projection hors axe et frustum intérieur ; OpenTrackIO et code temporel écrits en Rust sûr ; synchronisation en trois couches (horloge commune, pas daté, barrière de présentation) ; kits NDI et SDI chargés à l'exécution, jamais liés, éteints par défaut ; ST 2110 ; incrustation ; chaque module bloqué et visible sans le matériel (DEC-142, DEC-148, DEC-184) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | LTC, horloge de studio, audio sur IP en module éteint (T-AUD-4, T-AUD-15) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | graphismes de diffusion par l'interface en jeu, sortis avec alpha (T-UI-5) |
| `etude-editeur.md` | commandes de l'éditeur pour piloter des grappes ; la session partagée peut servir de modèle à la distribution de scène, à examiner (T-EDI-12 ; DEC-208) |

## Pourquoi ce chantier

Un plateau de tournage virtuel et une régie de télévision ont les mêmes besoins que les
autres usages : du temps exact, plusieurs machines, des flux vidéo. Ils dépendent du réseau
(P9), des serveurs sans fenêtre (P9b) et de la présentation (P2) ; un seul chantier avec le
séquenceur les mêlerait (étude, section 10). Tout est un module (DEC-101) : un jeu qui ne le
choisit pas ne le paie pas ; choisi mais éteint, il ne coûte rien.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `grappes.md` | Grappes de machines : une machine par portion de mur ou par vue ; projection hors axe, frustum intérieur à pleine qualité et frustum extérieur à qualité réglable ; synchronisation en trois couches (horloge commune PTP, pas daté, barrière de présentation) ; framelock et genlock par le matériel là où il existe, repli visible ailleurs ; calibrage couleur du mur ; un programme sans fenêtre pour les nœuds | `t3dd_cluster` (provisoire, DEC-015) |
| `suivi-et-temps.md` | Suivi de la caméra réelle : lecteur OpenTrackIO (UDP, JSON et CBOR, multicast) et FreeD, pose datée avec focale, mise au point, zoom et distorsion ; code temporel SMPTE ST 12-1 avec images sautées, lecture et écriture de LTC ; sources d'horloge extérieures (genlock, code temporel, PTP) branchées sur le conducteur de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; tout en Rust sûr | `t3dd_tracking` (provisoire) |
| `video-professionnelle.md` | Entrées et sorties vidéo : NDI et SDI par des kits chargés à l'exécution, un module par fabricant, éteints par défaut ; ST 2110 par Intel Media Transport Library (BSD-3-Clause) avec repli par les sockets du noyau ; incrustation en direct (fond uni ou clé externe, sortie avec alpha) ; graphismes de diffusion par l'interface en jeu de P6b | `t3dd_video_io` (provisoire) |

Aucun kit fermé n'est lié au moteur (T-NON-20, même logique que DEC-156) : chargé à
l'exécution, jamais redistribué par nous, mention de marque dans le manuel. `libltc` (LGPL)
est exclue : le code temporel s'écrit chez nous. Toute bibliothèque C passe par une
crate-frontière, après la recherche d'une solution sans `unsafe` (DEC-083).

## Brevets (DEC-184)

L'étude n'a trouvé aucun brevet de procédé de rendu en frustum intérieur ; la seule famille
vue vise du matériel (panneaux à réflecteurs infrarouges). Mais la recherche n'a pas pu se
faire par titulaire, et les brevets du suivi de caméra couplé au rendu, du calibrage de mur
LED et de la diffusion IP ne sont pas lus. Un conseil les relit **avant le premier design** ;
aucun n'interdit en soi d'écrire un chemin éteint par défaut.

## Multijoueur par défaut (DEC-136)

Une grappe de plateau est un cas de simulation répartie : un nœud maître fait foi, les autres
reçoivent l'état daté et rendent chacun leur vue au même pas, sur l'horloge commune. La
logique de jeu est la même qu'en solo (DEC-136) ; le suivi de caméra est une entrée datée,
attribuée et rejouable comme les autres.

## Dans l'éditeur (DEC-063)

Panneau de la grappe (nœuds, retard à l'horloge commune, état de la synchronisation),
suivi de caméra (pose reçue, perte), sources de code temporel, flux d'entrée et de sortie.
Chaque action est une commande (règle n°3).

## Chemins bloqués sans le matériel (DEC-142, DEC-148)

Genlock, framelock, cartes SDI, casques de suivi, NDI et ST 2110 demandent un matériel que
la machine de mesure du moment n'a pas. Chaque chemin est écrit et compilé partout, bloqué
et **visible** là où le matériel manque (la commande dit ce qui manque), et « conçu sans être
mesuré » jusqu'à une machine qui le porte. Sans matériel de synchronisation, la grappe
tourne avec un retard annoncé, mesuré, jamais caché. Un chiffre d'une plateforme ne vaut pas
pour une autre.

## Défauts visés

| Défaut | Ce que P9c doit montrer |
|--------|-------------------------|
| D2 | Réception du suivi, décodage vidéo et envoi tournent sur leurs propres fils, sans bloquer la frame. |
| D4 | Zéro allocation par paquet de suivi et par image vidéo, prouvée par test. |
| D15 | Le retard de synchronisation est mesuré et visible ; rien ne ralentit la frame pour attendre un flux absent. |
| D16 | Un module éteint, un flux sans client ou un nœud au repos ne coûte rien. |

## Techniques

| MUST dans la première version | SHOULD / NICE |
|-------------------------------|---------------|
| T-PV-1, T-PV-2, T-PV-3, T-PV-4 | T-PV-5, T-PV-6, T-PV-7, T-PV-8, T-PV-9 ; T-PV-10 (NICE) |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Synchro de nœuds | `prep-synchro-noeuds` | écart de départ des pas contre l'horloge commune, sans matériel de synchro ; le framelock matériel est « conçu sans être mesuré » |
| Frustum intérieur | `bench/pv-frustum` | ms par vue, qualité intérieure et extérieure |
| Suivi de caméra | `prep-opentrackio` | paquets par seconde, perte, retard de la pose à l'image |
| Vidéo sur IP | `bench/pv-video-ip` | latence et débit d'une image 4K |
| Incrustation | `bench/pv-incrustation` | ms GPU, qualité des bords |
| C-1, C-2, C-6, C-7, C-8, C-9 | — | toujours mesurés |

Aucun chiffre de l'étude n'est une mesure faite chez nous. Exemple : `examples/p9c-plateau`,
deux processus sur un réseau local qui rendent deux portions d'un mur, suivent une caméra
simulée envoyée en OpenTrackIO et lisent un code temporel enregistré, pilotés par commandes.

## Surface de commande minimale

- grappe : lister les nœuds, lire le retard à l'horloge commune, choisir la politique de synchronisation ;
- suivi : lister les sources, lire la pose et l'état de la liaison, simuler une pose ;
- temps : lire et fixer la source du code temporel, lire l'état du genlock ;
- vidéo : lister les entrées et les sorties, ouvrir et fermer un flux, lire l'état d'un module bloqué ;
- incrustation : choisir la clé, lire la sortie avec alpha.

## Déroulé

1. Faire relire les brevets de la production virtuelle par un conseil ; relire l'étude ; lancer les bancs `prep-*`.
2. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P9c.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ`.
- [ ] Deux nœuds rendent leur portion au même pas daté sur l'horloge commune ; l'écart est publié.
- [ ] La pose d'une caméra reçue en OpenTrackIO pilote la vue ; le code temporel s'écrit et se lit.
- [ ] Les modules à kit fermé se chargent à l'exécution et se bloquent visiblement sans le matériel.
- [ ] Tout se pilote par commandes ; l'exemple tourne.
- [ ] Le rapport est déposé.
