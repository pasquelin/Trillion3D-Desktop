# Spec — Présentation et latence

| | |
|---|---|
| **Chantier** | P2 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; § 17 ajoutée le 2026-12-05 (DEC-290) |
| **Modules UE parcourus** | ApplicationCore, Slate, Engine, Launch, RenderCore, RHI, MetalRHI, D3D12RHI, VulkanRHI, SlateRHIRenderer, plugin Reflex (NVIDIA) |
| **Design associé** | `docs/specs/P2/011-presentation-et-latence/spec-technique/presentation.md` |

## 1. Périmètre

Cette spec décrit le chemin complet d'une entrée jusqu'au pixel affiché : acheminement
des événements d'entrée, moment où ils sont échantillonnés dans la frame, décalage
accumulé entre les threads (jeu, rendu, RHI, GPU, compositeur), mode de présentation par
backend, limiteur de cadence, marqueurs de latence, intégration d'une technologie basse
latence tierce, résolution dynamique et lissage du temps de frame, sources de saccades à
la présentation.

Cibles : macOS/Metal d'abord, puis Windows/D3D12, puis Linux/Vulkan. Les consoles, les
mobiles, Direct3D 11, OpenGL et la réalité virtuelle sont ignorés.

Renvois : la boucle de frame en général relève de `core-boucle-de-frame`, la RHI en
général de `rhi`, l'upscaling temporel de `upscaling-temporel`. Les actions pilotables
au sens général sont aussi inventoriées dans `pilotage-et-automatisation`.

## 2. Rôle du système

Ce « système » n'est pas un module unique : c'est la coopération de plusieurs modules qui,
ensemble, décident à quel instant une entrée est lue, quand elle influence la simulation,
quand l'image correspondante part vers l'écran et à quelle cadence. Responsabilités :

1. Capter les événements du système d'exploitation et les convertir en événements
   d'application indépendants de la plateforme.
2. Les router par la couche d'interface (Slate) vers la fenêtre de jeu, puis vers le
   contrôleur du joueur.
3. Fixer le moment de la frame où les entrées sont pompées et échantillonnées.
4. Borner l'avance du thread de jeu sur le rendu, le thread RHI et la présentation.
5. Présenter l'image : acquérir la cible, choisir le mode de synchronisation, soumettre
   la présentation.
6. Limiter la cadence (plafond, lissage) et mesurer le temps de frame.
7. Émettre des marqueurs de latence et déléguer l'attente à une technologie tierce.
8. Adapter la résolution de rendu au budget de temps GPU.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Application plateforme | Couche qui reçoit les messages de l'OS et les convertit | Une variante par OS |
| Slate | Application d'interface, premier consommateur des événements | Les entrées du jeu passent par elle |
| Client de viewport de jeu | Pont entre l'interface et le joueur local | Reçoit touches, axes, toucher |
| Contrôleur et entrée du joueur | Pile de composants d'entrée traitée une fois par frame | Les événements sont accumulés puis consommés |
| Thread de rendu / thread RHI | Étages suivants du pipeline CPU | Voir `rhi` |
| Barrière de fin de frame | Point où le thread de jeu attend les étages suivants | Détermine la profondeur du retard |
| Intervalle de synchronisation | Nombre de rafraîchissements d'écran entre deux présentations | 0 = non verrouillé |
| Flip model (DXGI) | Modèle de swap chain où le compositeur échange des buffers sans copie | Windows |
| Marqueurs de latence | Jalons horodatés par frame (échantillon d'entrée, simulation, soumission, présentation) | Interface modulaire, un seul fournisseur réel lu |
| NVIDIA Reflex | Technologie tierce basse latence : sommeil piloté par le pilote et marqueurs | Windows et GPU NVIDIA seulement |
| Résolution dynamique | Ajustement de la résolution de rendu au budget de temps GPU | Boucle de rétroaction |
| Lissage de la cadence | Plafond calculé à partir d'une moyenne glissante du temps de frame | Désactivé par défaut (plage configurée de 22 à 62 images par seconde) |

## 4. Flux de bout en bout

### 4.1 Une touche ou un mouvement de souris, de l'OS au pixel

Flux suivi sur macOS (machine de référence), avec les différences Windows et Linux.
Le point à retenir : **tous les événements ne suivent pas le même chemin**, et leur âge à
l'usage varie de zéro à deux frames selon le type d'entrée et la plateforme.

1. **Capture OS.**
   - *macOS.* Le thread de jeu est distinct du thread principal Cocoa. Un moniteur
     d'événements local (et un moniteur global pour les mouvements de souris hors
     fenêtre) s'exécute sur le thread principal et copie chaque événement dans une file
     protégée par un verrou : type, fenêtre cible, position, modificateurs, horodatage de
     l'OS, deltas. Les événements clavier ne sont pas redistribués au reste de l'OS. La
     file se remplit donc **en continu**, à la cadence de l'OS, indépendamment de la frame.
   - *Windows.* Il n'y a pas de thread séparé : les messages de fenêtre sont pompés sur le
     thread de jeu au début de la frame et, dans la boucle principale, **traités
     immédiatement** (sans file différée). Les mouvements bruts de souris arrivent par ces
     mêmes messages ; un thread dédié à haute priorité pour les entrées brutes existe mais
     est **désactivé par défaut** (sa raison d'être : les souris à fréquence élevée peuvent
     coûter plusieurs millisecondes par frame sur le thread de jeu).
   - *Linux.* La bibliothèque de fenêtrage (SDL) est interrogée au pompage ; les
     événements sont mis en attente puis traités au tick plateforme de Slate, comme sur
     macOS.
2. **Pompage.** Chaque frame, le thread de jeu pompe les messages de l'OS, après
   l'attente du limiteur et le calcul du delta de temps, avant le tick du monde. Un
   marqueur « échantillon d'entrée » précède ce pompage. Sur macOS, le pompage n'est qu'un
   passage non bloquant de la boucle d'exécution du thread de jeu, qui sert aux blocs
   échangés entre threads ; il ne lit pas la file d'événements Cocoa.
3. **Échantillonnage par interrogation, avant le tick.** Un signal « échantillonnage
   d'entrée » est diffusé, puis Slate interroge les périphériques de jeu (manettes, souris
   haute précision, périphériques tiers) et appelle la fin d'entrée de frame. Sur macOS,
   la souris en mode haute précision est lue par l'interface GameController : un
   gestionnaire du système additionne atomiquement les deltas matériels **bruts** (sans
   accélération, sans effet de recentrage du curseur) ; l'interrogation de la frame les
   vide d'un coup et les envoie comme mouvement brut. Pour cette entrée, l'âge à l'usage
   est de zéro frame : tout ce qui est arrivé avant l'interrogation est dans le tick.
4. **Événements différés (clavier, boutons, souris hors haute précision, molette).**
   Sur macOS et Linux, la file n'est vidée qu'au tick « plateforme et entrée » de Slate,
   situé **après** le tick du monde. Ce qui est arrivé avant ce point est vu par le
   gameplay à la frame suivante ; ce qui arrive après attend le vidage de la frame
   suivante, donc est vu une frame plus tard encore : **âge maximal de deux frames**, et
   gigue d'une frame selon l'instant d'arrivée. Sur Windows, ce chemin est traité au
   pompage, donc avant le tick de la même frame.
5. **Routage.** Slate cherche la fenêtre et le widget ciblé (capture de pointeur, focus,
   chemin sous le curseur). Si le widget de viewport de jeu est ciblé, le viewport reçoit
   touche, axe ou toucher. Pour la souris, le viewport **accumule** les deltas et le nombre
   d'échantillons ; l'accumulation est transmise au joueur à la fin d'entrée de frame
   (étape 3 de la frame suivante pour les événements différés). Une bascule plein écran
   est interceptée au passage ; le clic gauche pose un marqueur « flash » de mesure.
6. **Entrée du joueur.** Le client de viewport transmet au joueur local. Chaque touche
   possède un **accumulateur d'événements** (appuyé, relâché, répété, double-clic, chacun
   avec un compteur d'ordre global) et, pour les axes, une somme de valeurs et un nombre
   d'échantillons. Rien n'agit encore sur le gameplay.
7. **Consommation.** Pendant le tick du contrôleur dans le tick du monde, la pile de
   composants d'entrée est construite et l'entrée est évaluée : les accumulateurs sont
   **échangés** avec les valeurs courantes (état figé pour la frame), puis les liaisons
   sont évaluées. La couche Enhanced Input se branche sur cette évaluation : elle convertit
   l'état des touches en actions typées avec modificateurs et déclencheurs, mesurés avec
   le delta de temps non dilaté, et détecte aussi les **appuis plus courts qu'une frame**
   (appuyé puis relâché entre deux évaluations). Les entrées peuvent aussi être injectées
   par le code pour une action. Un lissage de la souris, **activé par défaut**, estime la
   fréquence d'échantillonnage de la souris et étale le mouvement sur plusieurs frames
   (voir LAT-F15).
8. **Simulation, caméra, rendu.** La caméra du joueur est mise à jour en dernier dans le
   tick du monde, après tous les acteurs. La vue de rendu est construite plus tard, au
   dessin du viewport pendant la peinture de Slate sur le thread de jeu. Des commandes sont
   postées au thread de rendu ; le jeu passe à la barrière de fin de frame (voir 6). Le
   thread de rendu construit les passes, le thread RHI traduit et soumet, le GPU exécute.
9. **Présentation.** Le viewport est présenté avec un drapeau de verrouillage vertical ;
   le compositeur affiche au prochain rafraîchissement possible.

**Entrées brutes ou non.** Tous les événements clavier/bouton passent par la file de
l'OS et la couche d'interface. La souris est brute (matérielle) seulement en mode haute
précision sur macOS (GameController) ; sinon ce sont des deltas d'événements de l'OS, avec
la correction des recentrages. Dans tous les cas, les deltas sont **accumulés puis
consommés une fois par frame** : la fréquence d'échantillonnage effective côté jeu est la
cadence de frame.

**Conséquence.** Une entrée arrivée pendant la frame N est, au mieux (souris haute
précision, manette), lue à l'interrogation de N+1 et agit sur la simulation de N+1 ; au pire
(touche sur macOS, arrivée juste après le vidage de N) elle agit en N+2. Puis s'ajoutent le
décalage de rendu (section 6) et le délai de présentation.

### 4.2 Flux « rien ne change »

Une fenêtre sans focus peut passer en mode inactif (option de jeu) : sommeil de 100 ms, ni
tick ni rendu. Slate sait aussi **s'endormir** (ne plus ticker ni dessiner) quand
l'utilisateur est inactif et qu'aucun minuteur actif n'est demandé ; cette option est
activée par défaut pour l'éditeur et les programmes, **désactivée pour les jeux**, et un
viewport de jeu enregistre de toute façon un minuteur actif. Pour un jeu, la boucle ne
détecte donc pas qu'aucune entrée n'a eu lieu : la frame complète s'exécute (voir LAT-F11).
Une frame non présentable (fenêtre masquée) est ignorée par D3D12 sans erreur ; Metal
rend alors dans une texture de remplacement.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Événements OS (clavier, souris, molette, gestes, fenêtre) | application plateforme | continue, drainés 1×/frame | file verrouillée sur macOS |
| entrée | État des manettes et souris haute précision | application plateforme | polling 1×/frame | après le pompage |
| sortie | Événements d'application typés | Slate | 1×/frame (tick plateforme) | consommés après le tick du monde |
| sortie | Touches/axes/toucher | joueur local | à la volée, accumulés | traités au tick du contrôleur |
| entrée | Rafraîchissement/flip de l'écran | RHI | par présentation | indisponible sur desktop (voir LAT-F4) |
| sortie | Image à présenter + intention de verrouillage vertical | compositeur | 1×/frame | décidée par l'interface selon réglages |
| entrée | Réglages : verrouillage vertical, plafond FPS, profondeur de synchro, budget de résolution dynamique | utilisateur / config | au besoin | voir section 16 |
| sortie | Jalons de latence par frame | fournisseur tiers | 8 jalons par frame | un seul fournisseur lu |
| sortie | Durée d'attente utile (`temps inactif`) et dépassement | profilage | 1×/frame | exposés comme statistiques |

Contrat attendu par le reste du moteur : un delta de temps cohérent par frame, un état
d'entrée stable pendant la frame, un point unique et connu où l'entrée est figée, un état
de présentation fiable (frame effectivement affichée ou perdue), et la durée de chaque
attente.

## 6. Modèle d'exécution

### 6.1 Ordre d'une frame (extrait utile à la latence)

1. Calcul du temps et **attente du limiteur** (le thread de jeu dort ou patiente).
2. Marqueur « début de simulation ».
3. Début de frame côté rendu (commande postée) ; scènes marquées « début de frame ».
4. Événement de début de résolution dynamique (hors éditeur).
5. Marqueur « échantillon d'entrée » ; pompage des messages ; signal d'échantillonnage ;
   interrogation des périphériques ; fin d'entrée de frame (vidage des accumulations de
   souris du viewport vers le joueur).
6. Tick du moteur : monde, contrôleur, gameplay.
7. Tick plateforme/entrée de Slate (événements différés), éventuellement des tâches
   concurrentes de fin de frame, puis tick du temps et dessin des widgets.
8. Mise à jour du RHI ; marqueur « fin de simulation ».
9. **Barrière de fin de frame** (6.2).
10. Tick des tâches différées, nettoyage.

Constat : l'attente du limiteur est placée **avant** l'échantillonnage de l'entrée. C'est
le bon placement pour la latence : l'attente ne vieillit pas une entrée déjà lue.
Mais l'événement de début de résolution dynamique et le début de frame rendu sont postés
avant le pompage, donc avant que l'entrée de la frame soit connue.

### 6.2 Barrière de fin de frame : combien de frames de retard

Par défaut, le thread de jeu ne démarre pas la frame N+1 avant que le thread de rendu ait
fini la frame N−1 : le rendu peut accuser **une frame de retard** sur le jeu. En
plus, le thread de jeu attend un point d'avancement du thread RHI, avec par défaut **deux
frames de recouvrement** (valeur réglable à la hausse : plus de recouvrement, plus de
débit, plus de latence). Modes :

- **Mode 0 (défaut, et négatifs)** : synchro avec le rendu N−1, puis avec le RHI à N−m
  où m vaut 2 moins la valeur du réglage.
- **Mode 1** : synchro avec le RHI à N−1.
- **Mode 2** : synchro avec le flip effectif du swap chain (le jeu n'avance que si la
  frame précédente est affichée) ; réservé aux plateformes qui fournissent la notion de
  flip ; retombe sur le RHI si le verrouillage vertical est coupé.
- Une option supprime tout retard : synchronisation complète, le jeu attend que tout le
  rendu de la frame précédente soit terminé.

Constat essentiel : **le mode 2 s'appuie sur un suivi de flip qui n'est démarré nulle part
dans l'arbre lu (runtime, plugins, dossier des plateformes), et les trois backends ciblés
ne fournissent pas d'attente de flip** (l'implémentation par défaut renvoie un état vide).
Sur macOS, Windows et Linux, ce mode est donc inopérant, mais il ne bloque pas : faute de
suivi de flip, l'événement attendu par la barrière du jeu est déclenché tout de suite, dès
que la commande posée après la présentation a été exécutée côté RHI. Le mode se dégrade en
non-attente du flip : le jeu n'attend jamais l'affichage effectif, et la promesse de latence
plus faible n'est pas tenue.

Décalage cumulé par défaut, de l'entrée à l'écran, en frames : (a) attente avant la
lecture de l'entrée (jusqu'à une frame de jeu) ; (b) une frame de recouvrement rendu ;
(c) jusqu'à deux frames de recouvrement RHI ; (d) la profondeur de la file de
présentation (3 buffers) ; (e) le délai du compositeur et de l'affichage. Ces étages ne
s'additionnent pas toujours : le plus lent domine ; mais en régime GPU-bound la file de
présentation se remplit et la latence monte vers le maximum.

### 6.3 Threads concernés

Thread principal OS (macOS : événements), thread de jeu, thread de rendu, thread RHI /
soumission, thread d'entrée brute optionnel (Windows, coupé par défaut), callbacks du système
d'exploitation pour l'achèvement des tampons de commande et les deltas de la souris
haute précision (macOS).

Deux threads sont prévus par le code mais ne sont jamais créés : le thread de suivi de flip et le thread de décalage de frame, parce que l'initialisation du suivi de flip n'est appelée nulle part dans l'arbre lu. Aucun thread de ce type n'existe donc sur les cibles.

### 6.4 Plafond de cadence et attente

Le temps de frame est mesuré en temps réel. Le plafond provient, par ordre de priorité,
de : un réglage utilisateur de FPS max, un mode « instable » de test, un lissage
éventuel, une cadence fixe. L'attente vaut l'intervalle cible moins le temps déjà écoulé.
Méthode (hors serveur) : si l'attente dépasse **5 ms**, sommeil de (attente − 2 ms) ;
puis **boucle de cession du timeslice** jusqu'à l'échéance. C'est un sommeil suivi d'une
attente semi-active : la précision dépend du pas du planificateur de l'OS ; sur PC le
moteur règle la granularité à 1 ms au démarrage. Le moteur mesure l'attente réelle et son
dépassement, et le compte comme temps inactif du thread de jeu. Une technologie tierce
peut prendre le contrôle de l'attente : si elle indique avoir attendu, le moteur
n'attend pas lui-même.

Le plafond et le verrouillage vertical sont **indépendants** : avec verrouillage vertical,
le blocage de la présentation s'ajoute à l'attente du limiteur ; un plafond égal à la
cadence d'écran produit un conflit de phase (voir LAT-F6).

### 6.5 Présentation par backend

**macOS / Metal.** Chaque vue possède une couche Metal créée par le moteur : non opaque
sauf pour la vue de contenu, buffers non « framebuffer only » (lisibles), présentation
sans transaction de couche, filtres de magnification et de minification au plus proche.
**Le nombre d'images de la couche n'est pas réglé** : il vaut la valeur par défaut du
système [constat : aucune écriture de ce réglage]. Le HDR passe par la demande de contenu à
plage dynamique étendue et le choix du format de pixel de la couche, au redimensionnement.
Aucune gestion explicite de ProMotion ni de taux variable n'existe : le comportement
d'adaptation de l'écran est laissé au système. Cadence d'affichage supposée : **60 Hz**,
car la requête de cadence maximale n'est pas implémentée pour macOS (valeur générique).

*Acquisition de l'image.* La cible de présentation est obtenue **paresseusement, sur le
thread qui traduit** (thread RHI, ou tâche de traduction parallèle, active par défaut sur Mac), à la première utilisation de la texture du back buffer pendant la traduction
des commandes (donc tard dans la frame : l'interface est dessinée en dernier). C'est un
appel au système **bloquant** tant qu'aucune image n'est libre ; le temps passé est compté
dans les statistiques d'inactivité sous le nom d'attente de présentation, mais c'est le thread
qui traduit qui est bloqué, non le thread de rendu. Une option expérimentale, coupée par
défaut, teste la disponibilité et saute la frame. Si aucune image n'est disponible
(fenêtre masquée ou de taille nulle, image sans texture), le moteur **rend dans une
texture de remplacement** et avertit : la frame est perdue sans blocage.

*Présentation.* Elle est déclenchée à l'**ordonnancement** du tampon de commande (méthode
conservée sur Mac, car la méthode récente produisait des dépassements de délai GPU).
Le compteur d'images en vol est un sémaphore valant **3** (1 avec l'option « sans
recouvrement GPU »), **attendu sans délai maximal** à la fin de chaque présentation par le
thread de présentation, libéré à l'achèvement du tampon ; l'achèvement relance aussi le
rendu de la fenêtre sur le thread principal. À chaque présentation, la synchronisation
d'affichage de la couche est réglée : **active si l'interface demande le verrouillage
vertical, ou si l'on n'est pas en jeu plein écran ; coupée sinon** (tearing possible
seulement en plein écran de jeu). Le moteur n'écarte lui-même aucune frame : la file de 3 images
en vol absorbe le retard et c'est le blocage du système qui cadence. Une horloge d'affichage par écran (display link) existe pour un pacer activable
par un réglage de configuration, **désactivé par défaut** ; le chemin de présentation lu
sur Mac ne l'utilise pas, et les écrans ajoutés ou retirés en cours de session ne sont pas
gérés.

**Windows / D3D12.** Swap chain en modèle **flip avec abandon**, **3 buffers** par défaut
(lecture seule au démarrage), drapeau de tearing autorisé si la plateforme le supporte.
Présentation : intervalle de synchronisation du réglage de plateforme (1 par défaut)
si verrouillage vertical demandé, sinon 0 ; avec intervalle 0, en fenêtré et tearing
supporté, présentation avec autorisation de tearing, ce qui permet le taux variable.
La présentation est appelée depuis le thread de soumission RHI ; avant d'en soumettre une
nouvelle, le thread attend la fin de la précédente. La présentation bloque selon la
progression GPU et la place libre dans la file ; aucun objet d'attente de latence de
frame n'est utilisé, donc la limite de frames en file est celle par défaut de DXGI
(valeur du système, hors source). Le moteur a aussi un seuil de tearing partiel (haut/bas d'écran), sans
effet sur desktop lu.

**Linux / Vulkan.** Trois images demandées (clampées aux bornes du pilote). Mode de
présentation : choisi dans cet ordre — argument de ligne de commande ; **immédiat** si
verrouillage vertical coupé ; **boîte aux lettres** si disponible ; sinon FIFO. **Un
verrouillage vertical demandé donne donc la boîte aux lettres, pas la FIFO**, quand le
pilote la propose : l'image la plus récente remplace la précédente, sans tearing, sans
limite de cadence par le compositeur. Pour éviter de produire des images inutiles, un
pacer CPU « très naïf » dort avant la présentation selon une cadence dérivée de
l'intervalle de synchronisation. L'acquisition de l'image est bloquante sans délai maximal
et suivie d'une attente de fence côté CPU ; une sortie « périmée » ou « surface perdue »
déclenche la recréation. D'après la lecture, l'intervalle de synchronisation n'est pas
respecté par la présentation sur ce backend.

### 6.6 Décalage de frame et marge de synchronisation

Un thread dédié, prévu mais jamais créé, attendrait le flip, puis dormirait jusqu'à « flip prévu − marge » (10 ms par
défaut), puis signalerait le thread de jeu : le jeu est censé démarrer sa frame **un peu avant
le vsync** pour réduire la latence tout en laissant de la marge. Comme l'attente de flip
n'existe pas sur les backends ciblés et que le suivi n'est jamais démarré, ce mécanisme est
inactif sur desktop. La cadence de référence qu'il utiliserait vaut **60 Hz** par défaut
(macOS et Linux n'implémentent pas la requête) ; Windows lit la fréquence du mode
d'affichage courant, avec 60 comme plancher.

### 6.7 Marqueurs de latence et technologie tierce

Une interface modulaire de marqueurs définit huit jalons par numéro de frame : échantillon
d'entrée, début/fin de simulation, début/fin de soumission au rendu, début/fin de
présentation, flash (indicateur de mesure matérielle), plus des jalons personnalisés, et
des lectures de latence (totale, jeu, rendu, soumission, présentation, pilote, file de
l'OS, GPU et leurs décalages depuis le début de frame). Points d'accroche réels lus :
l'échantillon d'entrée juste avant le pompage ; début de simulation juste après l'attente
du limiteur ; fin de simulation juste après la mise à jour du RHI ; début/fin de
soumission posés comme commandes dans la file du rendu (donc exécutés au bon moment de
cette file) ; flash au clic gauche. Les jalons de présentation sont **posés par le
viewport lui-même** : le moteur dépose deux rappels sur le viewport, que les backends **D3D12
et Vulkan** appellent autour de la présentation native ; **le backend Metal ne les appelle
pas** : il n'a aucun jalon de présentation. L'unique fournisseur lu est l'intégration
NVIDIA Reflex, limité à Windows, D3D11/D3D12 et GPU NVIDIA : il active un mode de sommeil
basse latence (avec option d'« impulsion » de fréquence), remplace l'attente du limiteur
par une attente pilotée par le pilote, transmet les marqueurs, et relit un rapport de
latence moyenné. Il n'existe aucun fournisseur de ce type pour Metal ni Vulkan.

### 6.8 Mise à jour tardive de la caméra et des contrôleurs

Le seul mécanisme lu de « mise à jour tardive » juste avant le rendu appartient au module
de réalité virtuelle (hors périmètre). Pour un jeu à écran plat, **aucune réévaluation
de la caméra ou de la visée après la simulation** n'existe dans le code lu : la caméra est
mise à jour en dernier dans le tick du monde, puis la vue est construite au dessin du
viewport, et c'est tout. La caméra de la frame N reflète l'entrée consommée au tick de N,
rendue avec le décalage de 6.2.

### 6.9 Résolution dynamique et lissage

**Lissage** : moyenne glissante exponentielle du temps de frame sur environ 300 frames
(delta borné à 0,2 s), inversée en cadence, bornée par une plage configurable ; ne sert
que si le lissage est autorisé (option de jeu, non serveur). Par défaut le lissage est
**désactivé**, avec une plage de 22 à 62 images par seconde ; l'éditeur le désactive aussi,
avec une plage de 5 à 120. Le plafond utilisateur est par défaut **nul (illimité)** et le
verrouillage vertical **coupé** (désactivé aussi dans l'éditeur, pour ne pas fausser le
profilage GPU). Un delta maximal de simulation est nul (aucun bridage) par défaut. D'après la
lecture, d'autres approches, comme réserver un pourcentage du temps, ont été abandonnées
pour leur **instabilité avec la charge GPU**.

**Résolution dynamique** : heuristique de budget (33,3 ms par défaut) avec : modèle
quadratique, marge de tête GPU ciblée (10 %), historique de 16 frames, poids récursif
(0,9) de la frame précédente, **période minimale de 8 frames entre deux changements**
(pour ne pas faire interférer le déplacement d'échantillons du TAA), seuil de variation,
amortissement des remontées, tolérance de 2 frames consécutives hors budget, quantification
optionnelle des cibles. Les bornes min/max sont réglables ; la borne max détermine la
mémoire vidéo préallouée. Commentaire du moteur : sur desktop le swap chain ne permet pas
de régler le tearing, donc une frame hors budget peut être perdue avec verrouillage
vertical ; d'où une marge « hors budget » configurable. Par défaut, la logique est pilotée
par le temps GPU seulement ; l'ancienne logique tenant compte du CPU est optionnelle.
Boucle : mesure GPU des frames passées → fraction de résolution de la frame suivante ;
le retard de mesure (frames en vol) est une source d'oscillation.

## 7. Mémoire

- File d'événements différés de l'application plateforme : tableau recopié à chaque frame
  sous verrou, chaque événement conserve une référence retenue sur l'événement natif.
- Tableau des fournisseurs de marqueurs de latence et des gestionnaires d'attente :
  **construit par copie à chaque appel** (8+ appels de marqueur par frame, plus un par
  frame pour le limiteur) : allocations sur le thread de jeu et le thread de rendu.
- Barrière de fin de frame : une structure par frame avec des objets de fence et des
  événements de tâche ; allocation d'événements à chaque frame et par fence.
- Présentation Metal : tableau des images à présenter alloué à chaque présentation,
  fermetures copiées pour les gestionnaires, retenue/libération des images ; le tout dans
  un pool d'autorelease par présentation.
- Vulkan : sémaphores d'acquisition par image, tableau de données de back buffer
  (inline de 6 éléments).
- Les cibles de présentation : 3 buffers de swap chain (D3D12, Vulkan), jeu de deux
  back buffers logiques côté Metal.

## 8. Invariants

- INV-1 : l'attente du limiteur précède toujours le pompage des entrées de la frame.
- INV-2 : le jeu ne démarre pas la frame N+1 avant que la barrière de fin de frame N soit
  satisfaite selon le mode choisi.
- INV-3 : une seule présentation est en cours par viewport à la fois (D3D12 : attente de la
  précédente ; Metal : sémaphore d'images en vol).
- INV-4 : les événements d'entrée reçus entre deux pompages sont tous délivrés dans l'ordre
  de réception à la frame suivante.
- INV-5 : le delta de temps est positif ; un delta négatif est corrigé ou ignoré (valeur de
  repli de 10 ms).
- INV-6 : le recouvrement RHI en mode par défaut est d'au moins 2 frames ; la
  synchronisation complète est la seule façon d'avoir zéro frame de recouvrement.
- INV-7 : un changement de résolution dynamique est espacé de 8 frames au minimum.

## 9. Cas limites et pièges

- **CL-1 — Âge de l'entrée variable selon le type et la plateforme.** Souris haute
  précision et manettes sont lues avant le tick ; clavier, boutons et souris ordinaire sur
  macOS et Linux ne sont vidés qu'après le tick, donc vus une à deux frames plus tard,
  tandis que sous Windows ils sont traités au pompage. Piège : un même geste a deux
  latences différentes (souris contre clavier) et la latence change d'une plateforme à
  l'autre.
- **CL-2 — Plafond égal à la cadence d'écran.** L'attente du limiteur et le blocage de la
  présentation s'enchaînent ; un plafond légèrement au-dessus de la cadence du vsync crée
  des battements de phase, un plafond légèrement en dessous saute des rafraîchissements.
- **CL-3 — Mode de synchro par flip.** Réglage qui promet une latence plus faible mais qui,
  d'après la lecture, ne peut pas fonctionner sur macOS, Windows ni Linux : sans suivi de
  flip, l'événement est déclenché immédiatement et le mode se dégrade en non-attente. Il ne
  bloque pas la barrière ; il ne fait simplement pas ce qu'il promet.
- **CL-4 — Vulkan, « vsync » ≠ vsync.** La boîte aux lettres remplace la FIFO. La GPU produit
  des images que le compositeur écarte ; la consommation augmente et le rythme dépend du
  pacer CPU naïf, non du rafraîchissement.
- **CL-5 — Blocage sans délai.** Acquisition d'image (Metal, Vulkan) et sémaphore de frame
  (Metal) n'ont aucun délai maximal ; un écran déconnecté, une fenêtre masquée ou un GPU
  bloqué peut figer le thread qui présente.
- **CL-6 — Plein écran Mac sans demande de vsync.** La synchronisation d'affichage est
  coupée ; le tearing est possible, sans mode « taux variable » explicite ; en fenêtré elle
  reste active quoi qu'il arrive, donc le réglage « vsync coupé » est sans effet en fenêtré.
- **CL-7 — Écran changeant de cadence.** La cadence d'écran sert à calculer les marges et
  la cadence du pacer ; sur macOS et Linux elle est figée à 60 Hz quel que soit l'écran,
  sous Windows elle est lue sur le mode d'affichage courant. Le code Mac note que
  l'ajout ou le retrait d'écran n'est pas géré pour l'horloge d'affichage.
- **CL-8 — Souris haute précision.** Pendant le mode haute précision, les deltas d'événements
  OS doivent être corrigés des recentrages du curseur, sinon des sauts apparaissent ;
  le chemin GameController évite ce piège, le chemin de repli non.
- **CL-9 — Rien ne change, tout se refait.** Un jeu exécute la frame complète même sans
  entrée ni changement (hors mode inactif et fenêtre masquée) ; le sommeil de Slate est
  coupé pour les jeux.
- **CL-10 — Redimensionnement.** Le redimensionnement d'un viewport Metal force
  d'abord le GPU à devenir inactif (blocage complet) ; stutter garanti pendant un
  redimensionnement interactif.
- **CL-11 — Delta borné et temps fixe.** Un delta maximum optionnel bride le temps de
  simulation quand la frame est trop longue : la simulation ralentit (temps perdu) au lieu
  de rattraper. En mode cadence fixe, le temps logique retarde sur le temps réel sans rattrapage.
- **CL-13 — Lissage de souris par défaut.** Le lissage estime la fréquence
  d'échantillonnage de la souris à partir des frames passées, étale le mouvement sur
  plusieurs frames et se réinitialise quand la dilatation du temps change. Piège : latence
  ajoutée et réponse non linéaire, activées sans que le développeur ne les ait choisies.
- **CL-14 — Appuis plus courts qu'une frame.** Les accumulateurs d'événements (appuyé,
  relâché) conservent l'ordre, et la couche Enhanced Input détecte les appuis sub-frame ;
  sans cela un appui bref entre deux évaluations serait perdu pour les actions à base
  d'état. Un redémarrage de la table de liaisons pendant un appui peut ignorer la touche
  maintenue et produire le symptôme « appuyer deux fois ».
- **CL-15 — Texture de remplacement Metal.** Quand aucune image n'est disponible, la
  frame est rendue dans une texture de remplacement et jamais affichée : perte silencieuse
  (seul un avertissement est émis).
- **CL-12 — Mode cinématique.** Le verrouillage vertical est forcé quand le joueur est en
  mode cinématique : l'utilisateur perd son réglage sans le savoir.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Attente du limiteur (sommeil + attente semi-active) | thread, CPU brûlé | chaque frame sous plafond | cadence cible haute |
| Barrière de fin de frame | attente bloquante | chaque frame | retard des étages aval |
| Copie des fournisseurs de marqueurs | allocation | ≥ 9 fois/frame | nombre de jalons |
| Attente de présentation Metal / Vulkan / D3D12 | attente bloquante | chaque présentation | GPU-bound |
| Verrou de file d'événements + copie | verrou, allocation | chaque frame | volume d'événements |
| Pool d'autorelease + fermetures à la présentation Metal | allocation | chaque présentation | nombre de couches |
| Blocage complet au redimensionnement Metal | attente GPU | redimensionnement | taille d'image |
| Traitement des événements d'entrée haute fréquence sur le thread de jeu (Windows) | thread | chaque frame | fréquence d'interrogation de la souris |
| File d'événements macOS : verrou entre thread principal et thread de jeu | verrou | chaque événement | débit d'événements |
| Résolution dynamique : mesures GPU + historique | travail par frame | chaque frame | taille d'historique |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `LAT-F1` | Jeu et rendu verrouillés par barrière à chaque frame, avec un retard par défaut d'une frame de rendu et de deux frames RHI | Barrière de fin de frame avec recouvrement fixe réglé par un réglage global | Latence d'entrée de 3+ frames en régime GPU-bound ; pas de limite adaptative | D3, D15 | haute |
| `LAT-F2` | Entrée lue une fois par frame, après l'attente et avant la simulation, jamais ré-échantillonnée | Pompage + polling groupés ; accumulation de deltas | Latence plancher = une frame de jeu ; pas d'entrée traitée à fréquence du matériel | D15 | haute |
| `LAT-F3` | Événements différés (clavier, boutons, souris ordinaire) vidés après le tick du monde sur macOS et Linux | Ordre de tick : tick moteur puis tick plateforme de Slate ; file remplie en continu par le thread principal | Âge de l'entrée de une à deux frames, gigue d'une frame, latence différente de celle de la souris haute précision et de Windows | D15 | haute |
| `LAT-F4` | Mécanisme de synchro par flip et de décalage de frame non opérant sur les backends ciblés | Suivi de flip non initialisé dans le runtime lu ; attente de flip non fournie par Metal, D3D12 ni Vulkan | Promesse de latence réduite non tenue ; le mode se dégrade en non-attente, sans blocage ; les deux threads prévus (suivi de flip, décalage de frame) ne sont jamais créés, car l'initialisation du suivi n'est appelée nulle part | D15 | moyenne |
| `LAT-F5` | Présentation Vulkan avec boîte aux lettres quand le verrouillage est demandé, plus un pacer CPU naïf | Ordre de préférence des modes ; intervalle de synchro non honoré | GPU/CPU gaspillés, rythme imprécis, risque de saccades | D15 | moyenne |
| `LAT-F6` | Plafond de cadence par sommeil + attente semi-active sans connaissance de la phase du rafraîchissement | Limiteur basé sur le temps CPU seul ; indépendant de la présentation | Battements de phase, saccades régulières près de la cadence d'écran, CPU brûlé 2 ms par frame | D15 | moyenne |
| `LAT-F7` | Attentes de présentation et d'acquisition sans délai maximal | Blocage infini sur sémaphore (Metal) et acquisition (Vulkan, Metal) | Gel complet possible du thread de présentation | hors liste | moyenne |
| `LAT-F8` | Latence mesurable seulement avec un fournisseur NVIDIA ; jalons de présentation absents sous Metal | Interface de marqueurs sans fournisseur neutre ; rappels de présentation appelés par D3D12 et Vulkan seulement | Aucune mesure de latence de bout en bout sur macOS, aucune décomposition de la présentation sur Metal | D15 | moyenne |
| `LAT-F9` | Aucune mise à jour tardive de la caméra pour un jeu à écran plat | Caméra figée à la simulation | Latence de visée de la frame entière + retard de rendu | D15 | moyenne |
| `LAT-F10` | Allocations par frame sur le chemin de marqueurs, barrière, file d'événements et présentation Metal | Copies de tableaux de fournisseurs, fences et événements créés à chaque frame, fermetures | Gigue d'allocation sur les threads de jeu et de rendu | D4 | basse |
| `LAT-F11` | Frame complète exécutée sans changement | Aucune détection de scène immobile avant la simulation et le rendu ; sommeil de Slate coupé pour les jeux | Coût plein pour une image identique | D16 | moyenne |
| `LAT-F12` | Blocage total du GPU au redimensionnement Metal | Vidage complet de la file avant redimensionnement | Saccade pendant redimensionnement | hors liste | basse |
| `LAT-F14` | Cadence d'écran supposée à 60 Hz sur macOS et Linux | Requête de cadence maximale non implémentée hors Windows (valeur générique) | Marges de synchronisation, cadence du pacer Vulkan et calcul du plafond erronés sur écran 120 Hz ou plus ; lecture de l'écran courant seulement sous Windows | D15 | moyenne |
| `LAT-F15` | Lissage de la souris activé par défaut | Réglage d'entrée par défaut ; estimation de la fréquence d'échantillonnage et étalement sur plusieurs frames | Latence et sensation de « flottement » ajoutées sur la visée sans choix explicite du développeur | D15 | moyenne |
| `LAT-F16` | Aucune frame de rendu perdue signalée à l'application sous Metal | Texture de remplacement quand l'image du système est indisponible ; avertissement seulement | Frame invisible et non comptée, impossible à diagnostiquer par les outils de latence | hors liste | basse |
| `LAT-F17` | Entrées brutes de souris traitées sur le thread de jeu par défaut sous Windows | Thread de travail pour la souris brute désactivé par défaut | Souris à fréquence élevée : plusieurs millisecondes par frame consommées sur le thread de jeu, donc retard de la simulation | D2, D15 | basse |
| `LAT-F13` | Mode de latence sur frame verrouillée silencieusement modifié (cinématique) | Drapeau de verrouillage combiné avec l'état du joueur | Comportement inattendu pour l'utilisateur | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Un réglage global entier pour la profondeur de synchronisation, dont les valeurs
  négatives augmentent le recouvrement : interface obscure, mélange de deux notions.
- Une option de synchronisation « flip » exposée comme générique mais dont l'existence
  dépend du backend.
- Le verrouillage vertical forcé par un état de gameplay (mode cinématique).
- La boîte aux lettres Vulkan présentée comme verrouillage vertical.
- Un pacer CPU « naïf » comme substitut à la vraie cadence d'affichage.
- Marqueurs dont plusieurs jalons n'ont aucun point d'appel ; interface remplie à moitié.
- Lire l'entrée avant l'étape de gameplay mais la consommer par un chemin d'interface qui
  vieillit certains événements.
- La logique d'attente du limiteur dupliquée entre la boucle principale, l'éditeur
  (mode ralenti avec pompage de messages) et le serveur.
- Valeurs « magiques » du limiteur (5 ms, 2 ms) sans lien avec la granularité mesurée de
  l'OS.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- L'attente du limiteur **avant** l'échantillonnage de l'entrée.
- Des jalons de latence par frame avec une interface de fournisseur modulaire et des
  lectures de latence décomposées (jeu, rendu, soumission, présentation, GPU).
- La possibilité de déléguer l'attente à un tiers (le contrat « a-t-on attendu ? »).
- Le HDR et le tearing autorisé en flip sur D3D12 ; le taux variable quand supporté.
- La distinction entre souris haute précision (deltas matériels) et événements OS.
- La mesure de l'attente réelle et de son dépassement, exposée comme statistique.
- La résolution dynamique à budget, historique et période minimale de changement ; la
  prudence documentée contre la boucle de rétroaction négative du lissage.
- Le thread dédié aux entrées brutes sur Windows.
- La découpe entre application plateforme et interface.
- Un seul point de pompage par frame, simple à raisonner.

## 14. Exigences et questions pour le design

Exigences :

- EX-1 : le chemin entrée → pixel doit avoir un nombre de frames en vol borné, lisible et
  réglable ; le retard par défaut doit être documenté en frames.
- EX-2 : l'échantillonnage de l'entrée doit être situé après l'attente du limiteur et le
  plus près possible de l'usage ; l'âge de l'entrée à l'usage doit être mesurable.
- EX-3 : tous les événements d'entrée doivent conserver l'horodatage de l'OS et leur ordre.
- EX-4 : la présentation doit offrir au moins : verrouillage vertical (vrai), non verrouillé
  avec tearing, taux variable quand l'écran et l'OS le permettent ; le mode effectif doit
  être connu et lisible à l'exécution.
- EX-5 : aucune attente de présentation ou d'acquisition ne doit pouvoir geler le moteur
  sans délai maximal et sans diagnostic.
- EX-6 : le limiteur de cadence doit être précis au rafraîchissement d'écran près et ne
  doit pas brûler de CPU inutilement.
- EX-7 : une interface de jalons de latence doit exister, avec un fournisseur disponible
  sur chaque plateforme cible (au minimum un fournisseur interne basé sur horodatages).
- EX-8 : les décisions de résolution dynamique et de lissage doivent éviter les
  oscillations liées au retard de mesure.
- EX-9 : chaque source de saccade de la section 15.2 doit être observable (compteur ou
  jalon).
- EX-10 : chaque action décrite en section 16 doit avoir une commande.
- EX-11 : l'âge de l'entrée à l'usage doit être indépendant de son type (touche, bouton,
  souris, manette) et de la plateforme, et borné à une valeur documentée.
- EX-12 : le mouvement brut de la souris doit être disponible sans accélération ni
  lissage ; tout lissage doit être explicitement choisi, jamais actif par défaut.
- EX-13 : la cadence d'écran de chaque écran doit être lue à l'exécution sur chaque
  plateforme et suivre les changements d'écran.
- EX-14 : un appui plus bref qu'une frame ne doit jamais être perdu, et l'ordre des
  événements d'une frame doit être conservé.
- EX-15 : une frame de rendu perdue (image indisponible, fenêtre masquée) doit être
  comptée et observable.

Questions :

- Q-1 : où doit se situer la limite entre simulation et rendu en nombre de frames, et
  comment le design la rend-il adaptative ?
- Q-2 : l'entrée peut-elle être échantillonnée à une fréquence indépendante de la frame
  (thread dédié) ? Quelle est la cohérence demandée avec la simulation ?
- Q-3 : une mise à jour tardive de la caméra/visée est-elle demandée ? Pour quels cas ?
- Q-4 : quelle horloge d'affichage fait référence sur chaque plateforme (macOS, Windows,
  Linux) et comment le limiteur s'y synchronise-t-il ?
- Q-5 : faut-il un mode dans lequel la frame est démarrée tard (près du vsync) ? Quel
  est le coût pour la stabilité ?
- Q-6 : quelle stratégie face à un GPU-bound : réduire la résolution, baisser la cadence,
  ou limiter la file ?
- Q-7 : quel délai maximal et quelle politique de repli pour les attentes bloquantes ?
- Q-8 : comment mesurer la latence de bout en bout sans matériel dédié ?
- Q-9 : faut-il traiter l'absence de changement (scène immobile) à la présentation ?
- Q-10 : l'intégration de technologies basse latence tierces est-elle un objectif ou une
  option non bloquante ? (Aucun greffon de génération d'images n'existe dans l'arbre lu :
  la question de la latence ajoutée par une telle technique reste entière.)
- Q-11 : un échantillonnage de la souris à fréquence supérieure à la frame, avec fusion en
  fin de frame, est-il attendu ? Quelle cohérence entre deux consommateurs lisant la
  même frame ?
- Q-12 : le moteur doit-il gérer lui-même le taux variable et ProMotion sur macOS, ou s'en
  remettre au système ?

## 15. Limites de cette spec

### 15.1 Non lu ou hors d'atteinte

Les lacunes de la première version ont été levées par lecture complémentaire : couche
Metal, acquisition de l'image, réception des événements sur macOS, Windows et Linux, souris
brute, entrée du joueur et Enhanced Input, lissage de cadence, greffon d'entrée de jeu,
marqueurs de présentation. Ce qui reste hors d'atteinte :

- Le comportement réel du système sur macOS : nombre d'images effectif de la couche (valeur
  par défaut du système, non lue ici), adaptation automatique à ProMotion et au taux variable,
  délai du compositeur. Ces points dépendent de l'OS, pas du source du moteur.
- Les limites de latence de frames en file sous DXGI en l'absence d'objet d'attente
  (valeur par défaut de l'OS, non lue ici).
- La rédaction du greffon d'entrée de jeu côté Windows (traitement fin des appareils) : lu
  en survol (lecture par interrogation, plusieurs lectures horodatées par frame, indice de
  synchronisation du périphérique), jamais activé par défaut.
- Les pavés tactiles sous Linux. (La saisie de texte, les méthodes de saisie et Wayland sont lues depuis le 5 décembre 2026 : section 17.)
- Les consoles et mobiles (hors périmètre), ainsi que d'éventuelles implémentations
  de suivi de flip propres à ces plateformes ; le dossier des plateformes de l'arbre lu n'en
  contient aucune pour les cibles.
- L'effet exact du pilote sur la boîte aux lettres Vulkan, qui dépend du compositeur.
- Génération d'images : aucun greffon ni point d'accroche trouvé dans l'arbre lu ; la
  seule technologie tierce de latence est Reflex.

Les autres points de cette liste (comportement du système, valeurs par défaut de l'OS, effet du pilote) dépendent du système d'exploitation et non du source du moteur : ils ne se comblent pas par lecture, seulement par banc ou par documentation de la plateforme.

### 15.2 Sources de saccades à la présentation (synthèse)

1. Phase entre plafond et rafraîchissement (CL-2, LAT-F6).
2. Frames perdues sous verrouillage vertical quand le GPU dépasse le budget
   (résolution dynamique).
3. Blocage de présentation / d'acquisition (CL-5).
4. File de présentation pleine (GPU-bound) : latence maximale puis variation.
5. Redimensionnement et changement d'écran (CL-7, CL-10).
6. Changement de résolution dynamique et interférence avec le TAA.
7. Précision du sommeil de l'OS (granularité du planificateur).
8. Boîte aux lettres Vulkan et pacer CPU naïf (LAT-F5).
9. Mode de synchronisation silencieusement modifié (CL-12).

### 15.3 Dépendances

`core-boucle-de-frame` (ordre général), `rhi` (soumission, fences), `upscaling-temporel`
(interaction avec la résolution dynamique), `pilotage-et-automatisation`.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les noms de commandes et de variables UE sont
dans la trace locale.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Fixer le plafond de FPS | réglage | console, configuration, code, menu de paramètres du jeu | oui | Aussi modifiable par script de jeu |
| Activer/couper le verrouillage vertical | réglage | console, configuration, paramètres utilisateur | oui | Forcé par le mode cinématique |
| Régler l'intervalle de synchronisation | réglage | console, configuration | oui | Valeur 0 = non verrouillé |
| Régler la profondeur de synchro jeu/rendu/RHI | réglage | console, configuration | oui | Option de retard d'une frame aussi réglable |
| Choisir le mode de présentation Vulkan | réglage | ligne de commande seulement | partiel | Non modifiable à chaud |
| Régler le nombre de buffers D3D12 | réglage | configuration (lecture seule au démarrage) | partiel | Redémarrage nécessaire |
| Autoriser le taux variable | réglage | console | oui | Effet dépendant du backend |
| Marge de synchro (décalage de frame) | réglage | console | oui | Inopérant sur desktop |
| Lissage de cadence (activer, plage) | réglage | configuration, éditeur de réglages de projet | partiel | Pas de commande d'exécution lue |
| Cadence fixe | réglage | configuration, éditeur | partiel | |
| Cadence de test irrégulière / hitch forcé | action | console | oui | Outils de test |
| Activer/couper le mode basse latence tiers | action | menu de paramètres, Blueprint, console | oui | NVIDIA Windows seulement ; **Blueprint** accessible aussi |
| Activer l'indicateur de flash de latence | action | console, Blueprint | oui | Clic gauche dans le viewport |
| Lire la latence mesurée (totale, jeu, rendu...) | lecture | Blueprint, code, affichage statistique | partiel | Lue : getters appelables par script visuel et par code ; aucune commande textuelle, aucune sortie structurée |
| Lire le temps de frame, le temps inactif, l'attente | lecture | commandes statistiques (console), affichage à l'écran | partiel | Sortie à l'écran, pas de JSON |
| Lire le compteur de présentation, le temps RHI | lecture | code seulement | non | |
| Poser un jalon personnalisé de latence | action | code seulement | non | |
| Réglages de la résolution dynamique (budget, bornes, historique, etc.) | réglage | console, configuration | oui | 14 réglages exposés |
| Activer la résolution dynamique | réglage | console, code, option de jeu | oui | |
| Lire la fraction de résolution courante | lecture | code, statistiques | partiel | |
| Capture de trace de la frame (visualisation de latence) | action | console, outil de profilage externe | partiel | Dépend de l'outil de trace |
| Choisir la cadence cible de la plateforme (frame pace) | réglage | console, code | oui | |
| Activer le plafonnement de présentation iOS | réglage | console | oui | Hors cibles |
| Injecter des événements d'entrée | action | code, console (touches), automatisation de test | partiel | Lue : injection par code pour une action (couche Enhanced Input) et événements simulés par code ; aucune commande console de clavier/souris synthétiques |
| Événement de début/fin de frame, d'échantillonnage d'entrée | événement | délégués de code seulement | non | Aucun abonnement externe |
| Activer/couper le lissage de la souris | réglage | configuration d'entrée du projet, éditeur de réglages, code | partiel | Actif par défaut ; pas de commande d'exécution lue |
| Mode de souris haute précision (deltas bruts) | action | code, par le jeu (capture de la souris) | non | Aucune commande ; déclenché par le jeu |
| Choix du chemin d'entrée macOS (manettes : deux implémentations) et du thread de souris brute Windows | réglage | console | oui | Le thread brut est coupé par défaut |
| Mode inactif hors premier plan | réglage | console | oui | Désactive tick et rendu |
| Sommeil de Slate et seuil d'inactivité | réglage | console | oui | Désactivé pour les jeux |
| Ajouter/retirer un contexte de liaisons d'entrée, lire la valeur d'une action | action / lecture | code, script visuel | non | Rien en console ni en API distante lue |
| Lire l'état d'entrée courant (touches enfoncées, échantillons, taux d'échantillonnage de la souris) | lecture | affichage de débogage à l'écran, console de débogage | partiel | Lecture visuelle uniquement |
| Lire l'état de la présentation (mode, nombre d'images, image perdue) | lecture | journaux, affichage de débogage | partiel | Aucune lecture structurée |
| Basculer plein écran/fenêtré | action | console, paramètres utilisateur, touche de raccourci | oui | Touche interceptée par le client de viewport |

À retenir : la plupart des **réglages** passent par une console de variables, mais les
**lectures** de latence et de présentation sont accessibles surtout par affichage à
l'écran ou par code (aucune sortie structurée) ; les **événements** de frame et
d'échantillonnage ne sont disponibles que par code ; le mode de présentation Vulkan et le
nombre de buffers D3D12 ne se changent pas à chaud. Le moteur Rust ne doit pas reproduire
ces trous : toute lecture de latence, de présentation et d'entrée doit être une commande
à sortie structurée, et chaque événement doit être abonnable.

## 17. Lectures complémentaires du 5 décembre 2026 (DEC-290) : clavier, méthodes de saisie et Wayland sous Linux

- **Couche d'application.** Linux passe par une bibliothèque de fenêtrage multiplateforme (troisième génération) ; elle sert X11 et Wayland, choisis à l'exécution : le moteur interroge le pilote vidéo choisi pour savoir s'il est sous Wayland, avec un avertissement si la question est posée avant l'initialisation.
- **Saisie de texte.** Elle est activée fenêtre par fenêtre, seulement pour celles qui acceptent l'entrée. Le texte arrive par l'événement de saisie de texte, transmis à l'interface un caractère à la fois ; les touches physiques arrivent à part. L'événement d'édition (composition en cours d'une méthode de saisie) n'est lu que pour retrouver la fenêtre cible : **aucun texte de pré-édition n'est transmis**, donc pas d'aperçu de composition par la couche d'application sous Linux (lecture ; le traitement côté Slate reste dans `interface-en-jeu`, § 17).
- **Wayland.** Le compositeur possède le placement des fenêtres de haut niveau : le moteur ne peut pas les positionner et force son origine mémorisée sur celle que le système donne. Seuls les menus et infobulles, déclarés comme « popups » rattachés à une fenêtre parente, se positionnent, en coordonnées relatives au parent. Un événement du système signale la mort de la connexion d'affichage (erreur de protocole) ; la suite donnée par le moteur n'a pas été lue `[à vérifier]`.
- **Conséquence pour la présentation.** Sous Wayland, la fenêtre ne choisit ni sa position ni parfois son rafraîchissement : le design de `presentation` ne doit pas supposer ces deux choses.
