# P9c — Production virtuelle et grappes synchronisées

| | |
|---|---|
| **But** | Faire tourner le moteur sur un plateau de tournage et à l'antenne : des grappes de machines synchronisées pour les murs d'écrans LED, le suivi d'une caméra réelle, le code temporel, la synchronisation des images (genlock), les entrées et sorties vidéo professionnelles et l'incrustation en direct. |
| **Entrées** | DEC-177, DEC-181 à DEC-184 ; à connaître : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` |
| **Designs à produire** | `grappes.md`, `suivi-et-temps.md`, `video-professionnelle.md` |
| **Porte** | **STOP-design** après chaque design, et un **conseil en brevets de la production virtuelle avant le premier design** (DEC-184). |
| **Dépend de** | P9b validé ; s'appuie sur P1 (temps rationnel, code temporel, source d'horloge extérieure, plusieurs étages de sortie), P2 (présentation, synchronisation, entrées), P3 (plusieurs vues, projection hors axe), P3c (couleurs, incrustation), P6e (séquences, couleurs), P9 (transport), P9b (serveurs sans fenêtre) |

P10 dépend de P9c : l'ordre est P9, P9b, P9c, P10 (DEC-182).

## Techniques obligatoires (DEC-150)

Les techniques retenues pour ce chantier sont **verrouillées**. Elles sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (T-PV-1 à T-PV-10, T-NON-20, T-NON-21). Un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Sujet ou design | Ce qu'il impose à ce chantier |
|-------|--------------------------------|
| Film, industrie et réalité mixte | projection hors axe et frustum intérieur ; OpenTrackIO et code temporel écrits en Rust sûr ; synchronisation en trois couches (horloge commune, pas daté, barrière de présentation) ; kits NDI et SDI chargés à l'exécution, jamais liés, éteints par défaut ; ST 2110 ; incrustation ; chaque module bloqué et visible sans le matériel (DEC-142, DEC-148, DEC-184) |
| Audio | LTC, horloge de studio, audio sur IP en module éteint (T-AUD-4, T-AUD-15) |
| Interface en jeu | graphismes de diffusion par l'interface en jeu, sortis avec alpha (T-UI-5) |
| `009-editeur/009-editeur-sommaire-et-validation.md` | commandes de l'éditeur pour piloter des grappes ; la session partagée peut servir de modèle à la distribution de scène, à examiner (T-EDI-12 ; DEC-208) |

## Pourquoi ce chantier

Un plateau de tournage virtuel et une régie de télévision ont les mêmes besoins que les
autres usages : du temps exact, plusieurs machines, des flux vidéo. Ils dépendent du réseau
(P9), des serveurs sans fenêtre (P9b) et de la présentation (P2) ; un seul chantier avec le
séquenceur les mêlerait. Tout est un module (DEC-101) : un jeu qui ne le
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

La recherche n'a trouvé aucun brevet de procédé de rendu en frustum intérieur ; la seule famille
vue vise du matériel (panneaux à réflecteurs infrarouges). Mais elle n'a pas pu se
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

Aucun chiffre de ce brief n'est une mesure faite chez nous. Exemple : `examples/p9c-plateau`,
deux processus sur un réseau local qui rendent deux portions d'un mur, suivent une caméra
simulée envoyée en OpenTrackIO et lisent un code temporel enregistré, pilotés par commandes.

## Surface de commande minimale

- grappe : lister les nœuds, lire le retard à l'horloge commune, choisir la politique de synchronisation ;
- suivi : lister les sources, lire la pose et l'état de la liaison, simuler une pose ;
- temps : lire et fixer la source du code temporel, lire l'état du genlock ;
- vidéo : lister les entrées et les sorties, ouvrir et fermer un flux, lire l'état d'un module bloqué ;
- incrustation : choisir la clé, lire la sortie avec alpha.

## Déroulé

1. Faire relire les brevets de la production virtuelle par un conseil ; lancer les bancs `prep-*`.
2. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. Le rapport du chantier P9c (à écrire), puis **STOP-chantier**.

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Diffusion d'image au lancement** | choisir adresse, taille et entrées permises | éteinte | personne | non : lu au lancement | tout | (issue 340) |
| **Groupe d'écrans au lancement** | choisir le fichier du groupe et la machine | aucun | personne | non : lu au lancement | tout | (issue 340) |

### Clavier, souris, manettes et écran tactile

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Sources vidéo ouvertes** | rouvrir les sources et choisir le délai | oui | personne | oui | tout | (issue 345) |
| **Entrées de la caméra virtuelle** | garder un jeu de commandes | livré | personne | oui | tout | (issue 345) |

### Services en ligne et vie privée

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Commandes reçues d'une page web** | choisir touches permises, joueur maître et commandes de console | joueur seul | projet | oui | tout | (issue 354) |
| **Casque relié à une page web** | choisir champ, écart des yeux et rotation | celui du casque | projet | oui | tout | (issue 354) |
| **Adresse et connexions d'une diffusion** | choisir adresse, reprise, nombre de personnes et origine permise | aucune | projet | oui | tout | (issue 354) |
| **Jeu diffusé dans une page web** | choisir départ, source et suivi | éteint | projet, personne | oui | tout | (issue 354) |
| **Débit et cadence de l'image diffusée** | choisir débit minimal, de départ, maximal et cadence | auto | projet | oui | tout | (issue 354) |
| **Ports et essais de la diffusion** | choisir ports, mesures et options d'essai | auto | projet | oui | tout | (issue 354) |
| **Son et image échangés** | permettre envoi et réception, et leur accord | envoi seul | projet | oui | tout | (issue 354) |
| **Codage de l'image diffusée** | choisir codage, qualité, retard et plusieurs tailles | auto | projet | oui | tout | (issue 354) |
| **Image partagée avec un téléphone** | choisir port, qualité, cadence et canaux | éteinte | personne | oui | tout | (issue 354) |
| **Codage par un outil extérieur** | choisir l'outil de codage vidéo | aucun | personne | oui | tout | (issue 354) |
| **Codage d'image, valeurs avancées** | choisir qualité, débit et images clés | auto | projet, plateforme | oui | tout | (issue 354) |

### Vidéo et média

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Profils vidéo** | choisir le profil du projet et de la personne | aucun | projet, personne | oui | tout | (issue 357) |
| **Sortie d'une vue vers un écran** | choisir vue, taille et reprise | aucune | scène, projet | oui | tout | (issue 357) |
| **Vidéo par le réseau** | choisir la bibliothèque de transport | livrée | projet | oui | tout | (issue 357) |
| **Cartes vidéo et image par le réseau, valeurs avancées** | choisir tampons, horloge et contrôle | auto | projet | oui | tout | (issue 357) |

### Import et export

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scènes de lumière venues d'un pupitre** | choisir projecteurs et ports importés | tous | personne | oui | tout | (issue 360) |

### Plateau virtuel, diffusion et pilotage

**But (issue 363), à prouver par un essai** : Un studio pilote écrans, lumières et caméras depuis l'éditeur. Ces outils sont des modules éteints au départ.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Mur d'écrans** | décrire machines, écrans et vues | aucun | projet | oui | tout | (issue 363) |
| **Vue de travail du mur** | montrer grille, sol, origine, noms et repères | grille | personne | oui | tout | (issue 363) |
| **Lumières plates du mur** | choisir modèle, dessin, projection et noms | livrés | personne, projet | oui | tout | (issue 363) |
| **Lancement du mur** | choisir options, journal, mesures et fermeture de l'éditeur | livrés | projet | oui | tout | (issue 363) |
| **Contrôle du mur** | choisir rythme, délai d'alerte et images perdues | 0,5 s | projet | oui | tout | (issue 363) |
| **Pages à l'antenne** | choisir actions des touches, aperçu et fermeture | livrées | personne | oui | tout | (issue 363) |
| **Voies de diffusion** | choisir nombre, taille, format, couleur vide et serveur | une voie | projet | oui | tout | (issue 363) |
| **Film d'une page** | choisir l'ensemble de réglages de sortie | aucun | projet | oui | tout | (issue 363) |
| **Projets copiés entre machines** | choisir adresses, port, délais et exclusions | éteints | projet | oui | tout | (issue 363) |
| **Lumières de scène reçues et envoyées** | allumer chaque sens, choisir rythme et ports | éteintes | projet, personne | oui | tout | (issue 363) |
| **Valeurs à l'arrêt de l'éditeur** | garder, remettre au défaut ou mettre à zéro | garder | personne | oui | tout | (issue 363) |
| **Pupitre et suivi des lumières** | choisir univers, sources et conflits | tous | personne | oui | tout | (issue 363) |
| **Image vers lumières** | montrer noms, cases et numéros | noms | personne | oui | tout | (issue 363) |
| **Mélangeur de lumières** | choisir colonnes, choix lié et rangement | choix lié | personne | oui | tout | (issue 363) |
| **Caméra tenue en main** | choisir dossier des photos, adresse et avis | livrés | personne | oui | tout | (issue 363) |
| **Repérage dans le casque** | choisir vitesse, unité, rotation et viseur | mètre | personne | oui | tout | (issue 363) |
| **Valeurs de tournage proposées** | choisir ouvertures, longueurs, sensibilités et vitesses | livrées | projet | oui | tout | (issue 363) |
| **Rôles et nom du tournage** | choisir rôles de la machine, titre et réalisateur | aucun | projet, personne | oui | tout | (issue 363) |
| **Mire et essai d'étalonnage** | choisir mire, objectif supposé, bruit et valeurs bloquées | livrés | personne | oui | tout | (issue 363) |
| **Fenêtre d'étalonnage** | choisir unité, pas de lecture, règle de temps et bouton | livrés | personne | oui | tout | (issue 363) |
| **Étalonnage d'objectif** | choisir fichier, matières, délai et précision | livré | projet | oui | tout | (issue 363) |
| **Image réelle mêlée à l'image** | choisir caméra, profondeur, cache et retard | éteinte | projet | oui | tout | (issue 363) |
| **Composition de l'image** | choisir couches, canaux, matière et priorité | livrées | projet | oui | tout | (issue 363) |
| **Texture partagée avec un autre programme** | choisir le nom et la création | aucun | projet | oui | tout | (issue 363) |
| **Session de capture** | choisir personnage, tableau et modèle | livrés | projet | oui | tout | (issue 363) |
| **Prises reçues des appareils** | choisir dossiers, noms, codage et nombre ensemble | livrés | projet, personne | oui | tout | (issue 363) |
| **Code temporel** | choisir source, cadence et décalage | horloge du système | projet, personne | oui | tout | (issue 363) |
| **Contrôle des données datées** | choisir seuils, réserve et correction | 0,5 image | personne | oui | tout | (issue 363) |
| **Mouvement envoyé au mur** | envoyer le mouvement à chaque machine | oui | projet | oui | tout | (issue 363) |
| **Suivi du plateau** | choisir colonnes, rythme, délai et numéro de session | 0,2 s | projet, personne | oui | tout | (issue 363) |
| **Lancement des machines du plateau** | choisir options et dossier | livrés | personne | oui | tout | (issue 363) |
| **Outils ajoutés au plateau** | charger outils et modèles au départ | livrés | projet | oui | tout | (issue 363) |
| **Mur d'écrans, valeurs avancées** | choisir accord des machines, partage, déformation et aperçu | auto | projet | oui | tout | (issue 363) |
| **Plateau et étalonnage, valeurs avancées** | choisir détection, cadence et contrôle | auto | projet, personne | oui | tout | (issue 363) |
| **Lumières de scène, valeurs avancées** | choisir cadence, envoi et contrôle | auto | projet | oui | tout | (issue 363) |

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ`.
- [ ] Deux nœuds rendent leur portion au même pas daté sur l'horloge commune ; l'écart est publié.
- [ ] La pose d'une caméra reçue en OpenTrackIO pilote la vue ; le code temporel s'écrit et se lit.
- [ ] Les modules à kit fermé se chargent à l'exécution et se bloquent visiblement sans le matériel.
- [ ] Tout se pilote par commandes ; l'exemple tourne.
- [ ] Le rapport est déposé.
