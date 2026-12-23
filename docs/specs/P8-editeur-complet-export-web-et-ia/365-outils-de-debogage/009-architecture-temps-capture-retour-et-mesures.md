# Outils de débogage — architecture (2) : temps, capture, retour, mesures, sorties, plateformes

Index : [006-outils-de-debogage-sommaire-et-validation.md](006-outils-de-debogage-sommaire-et-validation.md)

### 3.9 L'axe de temps commun

**Décision (DEC-364).** L'axe de temps de tous les outils est le **numéro de pas** d'une piste.
L'heure murale est un second champ.

- Formes, messages, valeurs, événements, mesures, photos, actions : tous rangés par (piste, pas).
- Une mesure prise hors d'un pas (fil de rendu, carte graphique, chargement) porte le pas de l'état
  qu'elle traite : le rendu porte le pas de la publication qu'il dessine ; la carte porte le pas de
  l'image soumise ; un chargement porte le pas de sa demande et le pas de son arrivée.
- Le bloc de chaque pas porte l'heure murale de son début et de sa fin (horloge monotone de P1), pour
  aligner deux processus et pour lire « combien de temps réel ».
- Deux pistes (serveur et client, DEC-136) s'alignent par le pas de simulation commun de `frame.pairing`.
  Deux machines s'alignent par le pas réseau de 028.

Unreal range en secondes de monde ou en horloge murale selon le lieu (`DBG-F12`, CL-1, CL-2) : deux
événements de pas différents peuvent porter la même date quand le monde est en pause. Ici, jamais.

### 3.10 L'enregistrement : un seul format

**`t3dd.debug.rec.v1`** est le seul format des outils de débogage. Il sert à la capture après coup, au
journal visuel exporté, au profil exporté et à la partie enregistrée.

- Une **en-tête** : version du moteur, empreinte du binaire, cadence de simulation, graine, réglages
  `simulation` de départ, modules du projet, pistes, plateforme.
- Une suite de **blocs par pas**, chacun avec des colonnes facultatives :

| Colonne | Contenu | Toujours ? |
|---------|---------|:---:|
| actions | commandes de jeu appliquées au pas, avec leur joueur (DEC-132, DEC-136) ; commandes de débogage qui changent le monde | oui |
| environnement | valeurs non déterministes lues par la simulation (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | oui |
| empreinte | empreinte du monde, tous les `M` pas (`replay.fingerprint_every_steps`) | selon `M` |
| photo | photo du monde (P1), complète ou par écart | selon l'intervalle |
| formes, messages, valeurs, événements | journal visuel | si allumé |
| mesures | zones, compteurs, tracés du flux de mesures | si allumé |
| heure | début et fin du pas | oui |

- Un **index** à la fin : pas → position du bloc ; (entité, catégorie) → pas où elle apparaît ; photos.
- Les blocs se compressent (`lz4_flex` en mémoire ; la couche `zstd` de 017 sur disque).
- Un enregistrement rejoué à une autre cadence ou par un autre binaire est refusé avec une raison
  (`replay.incompatible`), comme le relevé de P1.

**Ce que l'enregistrement ne garde pas.** Ni image rendue, ni formes recréables, ni journal recréable :
le rejeu exact les refait. On garde les formes seulement quand on exporte un journal visuel pour le lire
sans le jeu, ou quand elles viennent du rendu ou de la carte (non rejouables).

**La partie enregistrée et rejouée** (brief de P8, DEC-132) est un enregistrement avec les colonnes
« actions », « environnement » et « empreinte ». `replay.record.run`, `replay.record.stop`,
`replay.playback.run` la jouent ; une IA s'en sert pour tester (PIL-13). L'enregistrement du flux réseau pour
spectateurs (`server.record.*`, 028) est un autre objet : un flux d'écarts pour regarder, pas pour
reprendre. Les deux ne se remplacent pas.

### 3.11 La capture après coup

**Décision (DEC-364).** Elle est **active par défaut en développement**, avec une **mémoire bornée
déclarée**. En sortie « test », elle existe, éteinte par défaut. En production, elle est absente.

**Ce qu'elle garde, en continu, pour la piste principale et chaque piste liée :**

1. les colonnes « actions », « environnement », « heure » de chaque pas ;
2. une **photo** tous les `P` pas (`replay.capture.photo_every_steps`) : complète toutes les `K` photos,
   par écart entre les deux ;
3. une **empreinte** tous les `M` pas ;
4. les mesures du flux de mesures si le profil est allumé ;
5. les formes et messages du rendu et de la carte (non rejouables) si leurs catégories sont allumées.

**La borne.** `replay.capture.memory_fraction` (part de la mémoire lue au démarrage), entre
`replay.capture.min_bytes` et `replay.capture.max_bytes`. Quand la borne est atteinte, le plus ancien
groupe (une photo complète et ses écarts) part en entier. L'horizon réel se lit par `replay.capture.status`
(« 74 s gardées »). Défaut visé : 60 s de partie sur une machine de bureau ; le banc fixe les défauts
(§12.2).

**Le coût.** Les actions et l'environnement sont déjà écrits par P1 (journal des actions). La photo est
celle de P1. La compression tourne dans la famille `debug_capture`, à budget. Si la compression prend du
retard, une photo saute et le compte `lost_photos` monte : le pas n'attend jamais (D15).

**L'écriture.** `replay.capture.save` écrit l'anneau entier sur disque en fond (`persist` de
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), une fois le problème vu. Un point d'arrêt peut le faire seul (action `capture`, §3.8.1).
Le plantage du jeu déclenche l'écriture par la sentinelle (029, 023) si le réglage
`replay.capture.save_on_crash` est vrai.

**Mieux qu'Unreal.** Sa queue de 4 Mio garde la télémétrie seule. Ici on garde de quoi refaire **tout
l'état** des dernières dizaines de secondes, formes et valeurs comprises.

### 3.12 Le retour dans le temps et la reprise

**Décision (DEC-364).** On reprend le jeu depuis le passé, avec un changement.

#### 3.12.1 Aller à un pas

`replay.examine.open(track, step)` :

1. Met la piste vivante en pause (`frame.pause`) si elle ne l'est pas.
2. Prend la photo gardée la plus proche avant `step`. Dans la fenêtre de retour de P1 (option
   `rollback`), passe par `frame.rollback.restore` ; au-delà, par la photo de la capture.
3. Restaure cette photo dans le **monde d'examen** : une copie isolée de la piste, jamais la piste
   vivante (même principe que le monde isolé du film de 367).
4. Resimule jusqu'à `step` avec les actions gardées. Les catégories allumées à ce moment écrivent leurs
   formes (relecture rétroactive, §3.13).
5. Contrôle l'empreinte au pas `M` le plus proche. Un écart est une erreur dite
   (`replay.nondeterministic`, avec le pas et les composants qui diffèrent).

Le monde d'examen se lit comme la piste vivante : inspection, journal visuel, formes, points d'arrêt.
`replay.examine.step` (`by = -1` ou `+1`) bouge d'un pas dans le monde d'examen.

#### 3.12.2 Reprendre avec un changement

`replay.resume(track, step, changes?)` :

1. Fait `replay.examine.open(step)`.
2. Applique les changements donnés (`inspect.set` datés de `step`, ou commandes de jeu).
3. Remplace l'état de la piste vivante par celui du monde d'examen, au nœud S2 de la frontière, comme
   `frame.rollback.restore`.
4. Garde le futur abandonné comme une **branche** : ses actions, ses empreintes, sa capture. On la compare
   à la nouvelle (`replay.branch.diff`) ou on y revient (`replay.branch.restore`).
5. La piste repart en pause ; `frame.resume` la relance.

Sans changement, la reprise redonne exactement les mêmes empreintes que la partie d'origine : c'est le
test `resume_from_past_step_is_exact`.

La reprise est destructrice pour la piste vivante : elle porte la marque `no_way_back` de P1 quand la
branche n'est plus gardée, et l'essai à blanc le dit (`dry_run`).

#### 3.12.3 La vitesse du saut

Le saut coûte au plus `P` pas resimulés plus une restauration. Sur une grosse machine, `replay.examine.step`
(glisser le curseur) relit plusieurs pas : les tranches entre deux photos se resimulent en parallèle dans
des mondes d'examen distincts (`replay.examine_worlds_max`). Sur une petite machine, un seul monde
d'examen. Le banc `bench/debogage-retour` mesure le saut de 1 s, 10 s et 60 s.

#### 3.12.4 Multijoueur

Un saut sur une partie liée (serveur et client locaux) saute les deux pistes au même pas commun. En
réseau réel, le saut est local à la machine qui débogue : une branche ne part jamais vers les autres
joueurs (refus `replay.branch_networked`).

#### 3.12.5 Ralenti et pas à pas

Le ralenti (`frame.time_scale` de P1) agit sur la cadence d'affichage ; le pas reste fixe (`DBG-F16`).
`frame.step` avance d'un pas fixe. Les deux existent en sortie « test », sur appareil et au navigateur.
Le pas arrière est `replay.examine.step`.

#### 3.12.6 La lecture continue dans le monde d'examen

`replay.examine.run` lit le passé **en continu**, comme un lecteur :

- **Sens et vitesse** : avant ou arrière ; vitesse réglable de 1/16 à 16 fois la cadence de simulation
  (`replay.playback.speed`, argument `speed`). `replay.examine.stop` arrête.
- **Avant** : le monde d'examen resimule pas à pas, à la vitesse demandée.
- **Arrière** : le moteur resimule la tranche entre deux photos **une fois**, garde les états de cette
  tranche dans un anneau (`replay.examine.reverse_cache_steps`), puis les montre à rebours ; il prépare
  la tranche précédente en fond pendant ce temps. La lecture arrière ne saute donc jamais d'à-coup tant que
  la préparation tient le rythme ; sinon la vitesse baisse et la réponse le dit.
- **La caméra qui rejoue** : `replay.camera` choisit la caméra de la vue pendant la lecture : `recorded`
  (la caméra du joueur, rejouée avec la simulation), `free` (caméra libre de débogage), `follow` (suit
  une entité choisie). Défaut : `recorded`. La caméra libre ne change jamais la simulation.

**Ce que la vue montre pour l'état hors simulation.**

| Donnée | Dans la simulation ? | Dans la lecture |
|--------|:---:|-----------------|
| poses d'animation qui pilotent le jeu (racine, os lus par la physique) | oui | resimulées, exactes |
| poses de présentation (couches d'animation calculées à l'affichage seulement, 019) | non | **recalculées** à partir de l'état simulé au pas : elles sont des fonctions de cet état et du temps ; exactes quand 019 les tient pures, sinon marquées « approchées » |
| particules décoratives (sans effet sur le jeu, 026) | non | **recalculées** depuis leur graine et le pas (026 les tire au compteur) ; une particule à état long non déterministe est marquée « approchée » |
| son | non | **muet par défaut** ; un réglage `replay.playback.audio` rejoue les événements sonores émis par la simulation, à la vitesse 1 seulement, sans les sons d'ambiance non simulés |
| formes et messages du rendu et de la carte | non | **gardés dans la capture** (§3.11, point 5) quand leur catégorie était allumée ; sinon absents, et la frise le dit |
| interface du jeu (016) | dépend du jeu | redessinée depuis l'état simulé ; ce qui n'en dépend pas est absent |

### 3.13 La relecture rétroactive

Le cœur de « voir après coup ». On choisit **après le bogue** ce qu'on voulait voir :

1. `replay.examine.open(step - n)`.
2. On allume les catégories, les vues de champs, les points d'arrêt voulus. Ils s'appliquent au monde
   d'examen seulement.
3. On resimule jusqu'à `step`. Les formes, messages et valeurs apparaissent comme si on les avait
   allumés pendant la partie.

Le test `retroactive_shapes_equal_live_shapes` compare les formes d'une partie jouée avec une catégorie
allumée aux formes recréées après coup : elles doivent être identiques, octet pour octet. Unreal exige
d'inscrire les objets avant l'enregistrement (`DBG-F2`, CL-9) ; ici rien ne se prépare.

### 3.14 La divergence de deux mondes

- **Deux pistes locales** (`frame.pairing`, DEC-136) : leurs empreintes par composant se comparent au
  dernier pas commun (P1). Le point d'arrêt « divergence » (§3.8.1) arrête au premier pas différent.
- **Deux enregistrements** (deux machines, deux versions) : `replay.divergence.search` cherche le premier
  pas différent par les empreintes tous les `M` pas, puis par dichotomie sur les pas entre deux
  empreintes, en resimulant. Il rend le pas, puis les composants qui diffèrent (empreintes par
  composant), puis le système fautif (§3.8.3).
- La comparaison des empreintes entre machines se limite au serveur, aux robots et aux essais (DEC-358) ;
  elle ne part jamais chez un joueur.
- Les fantômes de prédiction, le journal des corrections, les conditions simulées et le coût du réseau
  sont à 028. La frise affiche leurs marques (`net.prediction.status`, `net.cost.status`).

### 3.15 Un seul flux de mesures

**Une source.** `t3dd_profiling` émet déjà zones, noms de fils, zones de la carte (P0) et compteurs à
domaine (processeur, carte, mémoire, réseau, chargement ; `001-socle` §3.15). Ce design ajoute seulement
le **pas** à chaque bloc de mesures et des **marques** (signets, régions nommées).

**Plusieurs sorties, choisies par réglage :**

| Sortie | Pour qui | Quand |
|--------|----------|-------|
| Tracy | le créateur sur son poste | développement ; « sur demande » en test (rien n'est écrit sans client) |
| anneau de la capture (§3.11) | voir après coup | quand le profil est allumé |
| `trace.read` par `link` | panneau de profil de l'éditeur (T-EDI-24), terminal, IA | à la demande |
| fichier `t3dd.debug.rec.v1` | archive, comparaison de deux captures | `trace.export` |
| fichier Perfetto (`TrackEvent`, écrit par nous) | lecteur libre, sans le moteur | `trace.export format=perfetto` |
| pistes de Chrome DevTools | jeu exporté au web | sortie « test » au web (§3.18.1) |

**Ce que le panneau de profil montre.** Chronologie par fil ; durée de chaque système et nœud d'un pas ;
retard d'un pas sur son échéance ; durées de la carte par passe (P2, 012) ; mémoire par étiquette et par
monde, avec instantanés comparables ; chargements (demande, arrivée, attente) ; réseau (lu par
`net.cost.status`). Le tout sur la frise commune, aligné sur le pas.

**Les compteurs minimaux en production** (DEC-144) : images par seconde, durée du pas, mémoire. Ils sont
dans le socle, pas dans le module `debug` ; un réglage `profiling.minimal_counters.enabled`, faux par
défaut, les publie une fois par pas. Ce design en fixe seulement la place sur la frise.

Unreal a un format par domaine (`DBG-F15`). Ici un seul flux, un seul axe, plusieurs lecteurs.

#### 3.15.1 Le suivi des allocations, avec piles d'appels

**Ce que P1 possède déjà, et que ce design ne refait pas.** Les compteurs par étiquette mémoire
(`memory.status`, `memory.tag.list`, `012-core-memoire.md`, `014-core-surface-de-commande.md`) : octets
réservés, utilisés, plus haut niveau, par étiquette et par module, présents même dans le jeu livré, sans
opération ajoutée sur une allocation. Le profil les affiche tels quels sur la frise.

**Ce que ce design ajoute** (équivalent de l'outil mémoire d'Unreal, et de sa mémoire par asset) :

| Fonction | Comment |
|----------|---------|
| allocations vivantes au pas k | chaque allocation suivie porte : adresse, taille, étiquette, asset (si une portée d'asset est ouverte), pas de naissance, pile d'appels ; `trace.memory.read step=k` rend les vivantes, groupées par pile, étiquette ou asset |
| écart entre deux pas | `trace.memory.diff a b` : nées après `a` et vivantes à `b`, libérées entre les deux, solde par groupe |
| recherche de fuites | `trace.memory.leaks` : allocations nées dans une plage de pas et encore vivantes après N passages d'un état « au repos » choisi (par exemple retour au menu), groupées par pile ; la frise marque les plages |
| mémoire par asset | une **portée d'asset** (identifiant `AssetId` de P1) s'ouvre pendant le chargement et la cuisson d'un asset ; les allocations prises dedans comptent pour lui ; `trace.memory.read group_by=asset` |

**Le coût, et quand il existe.**

- Le suivi passe par un **point d'écoute des allocations** de `t3dd_alloc`, compilé seulement avec la
  fonctionnalité de développement `alloc-trace` (demande au socle, §13.5). Sans elle, rien : la règle
  de P1 « aucune opération ajoutée sur une allocation » reste vraie en test et en production.
- Avec elle, éteint (`trace.memory.enabled` faux) : une lecture atomique par allocation.
- Allumé : la pile est **échantillonnée** (`trace.memory.callstack_sample_every`, une allocation sur N
  avec pile ; les autres comptent sans pile) et sa profondeur est réglable
  (`trace.memory.callstack_depth`). La pile se résout en noms de fonctions **à la lecture**, jamais
  pendant le pas.
- Une **arène de tâche** remise à zéro (P1) s'efface d'un seul enregistrement, jamais allocation par
  allocation : c'est la technique d'effacement de réserve de Tracy.

**Un seul flux.** Les enregistrements d'allocation entrent dans le flux de mesures (§3.15), datés par pas.
Vers Tracy, ils partent comme allocations nommées par étiquette (une réserve par étiquette), avec leur
pile ; l'effacement d'une arène part comme effacement de réserve. Vers l'anneau et `trace.read`, ils
alimentent les commandes ci-dessus et la piste « mémoire » de la frise. La borne est
`trace.memory.ring_bytes` ; ce qui ne tient pas est compté (`lost_allocations`), et l'écart le dit.

**Mieux qu'Unreal.** Même axe que les formes et les mesures ; piles échantillonnées réglables au lieu de
toutes les piles ou aucune ; lecture par commande, donc par une IA ; arènes effacées d'un coup.

### 3.16 La capture de la carte graphique

`trace.gpu_capture.run(frames = 1)` demande une capture à l'outil de la plateforme :

| Plateforme | Outil | Condition |
|------------|-------|-----------|
| macOS, iOS, iPadOS | Metal, `MTLCaptureManager`, document `.gputrace` | `METAL_CAPTURE_ENABLED=1` au lancement ; le lanceur de l'éditeur la pose pour un jeu de développement ; le fichier s'ouvre dans Xcode complet |
| Windows, Linux, Android | RenderDoc, API dans l'application | la bibliothèque est déjà chargée (lancement par RenderDoc ou chargement demandé) |
| Windows, Xbox | PIX, capture par programme | bibliothèque de capture présente (**non vérifié**, §13.3) |
| PlayStation | outil du kit de la plateforme | conçu, non vérifié |
| navigateur | aucune | refus dit `debug.gpu_capture_unavailable` |

Une capture vide ou ratée est une erreur dite, avec la raison (forum d'Apple : fichiers vides possibles).
La capture ne bloque aucune image : elle porte sur l'image suivante, et la réponse arrive après.

### 3.17 Ce qui existe dans chaque sortie

Le seul tableau des sorties (`EX-9`). `debug.output.list` le rend en JSON.

| Capacité | Développement | Test | Production |
|----------|---------------|------|------------|
| dessin de débogage | oui | oui, catégories éteintes | **absent** |
| journal visuel | oui | oui, éteint au lancement | absent |
| catalogue des vues, surimpression (`debug_overlay`) | oui | oui, éteinte au lancement | absent |
| inspection et commandes `link` | oui | présent, éteint au lancement (DEC-113) | **absent** |
| points d'arrêt | oui | oui | absent |
| capture après coup | **active par défaut** (DEC-364) | présente, éteinte | absent |
| retour dans le temps, reprise, branches, divergence | oui | oui | absent |
| partie enregistrée et rejouée | oui | oui | un relevé d'actions reste si le jeu le veut (fonction de jeu, pas de débogage) |
| profil (Tracy, anneau, export) | oui | sur demande | absent |
| compteurs minimaux | oui | oui | réglage, éteint par défaut |
| capture de la carte | oui | oui | absent |
| console à schéma (`console`, DEC-144) | oui | oui | absente par défaut ; un jeu la choisit et la protège |

Un seul interrupteur de compilation : la présence du module `debug` (Unreal en a cinq, `DBG-F7`).

### 3.18 Plateformes, manette, toucher, web, appareils

#### 3.18.1 Sans clavier et au navigateur

**Décision (DEC-364).** Les outils se pilotent à la manette, au toucher, et pour un jeu exporté au web.

- La surimpression `debug_overlay` s'ouvre par un geste réglable : par défaut, une combinaison de deux
  boutons tenue (`debug.overlay.open_gesture.gamepad`), un appui long à trois doigts
  (`debug.overlay.open_gesture.touch`), une touche (`debug.overlay.open_gesture.keyboard`).
- Elle présente un menu circulaire des vues du catalogue, la pause, le pas, le pas arrière, le ralenti,
  le choix de l'objet au centre de l'écran, les points d'arrêt posés, l'écriture de la capture.
- Elle est faite des composants de l'interface en jeu (016), avec la navigation à la manette et au
  toucher de 016. Elle n'appelle que des commandes : tout ce qu'elle fait se fait aussi par `link`.
- **Au navigateur** (sortie « test » exportée par le chemin 2, WebGPU) : `link` passe par WebSocket ou
  WebTransport (028) vers l'éditeur ; la surimpression marche comme ailleurs ; le profil part vers les
  pistes de Chrome DevTools (`console.timeStamp` étendu) ; la capture après coup a une borne propre à la
  page (`replay.capture.web_max_bytes`) et s'écrit par un téléchargement.

#### 3.18.2 Les appareils du créateur (P8) et les serveurs (P9)

**Décision (DEC-364).** Les appareils du créateur en P8, avec jeton et portées ; les serveurs en ligne en
P9.

- P1 refuse `link` hors de la machine. Ce design lève le refus **pour un appareil appairé** : téléphone,
  tablette, console de développement, autre ordinateur du créateur.
- **Appairage** : `debug.device.add` montre un code court sur l'appareil ; l'éditeur le saisit ; un jeton
  à portées naît (`inspect`, `debug`, `trace`, `replay` en lecture ou en écriture). Le jeton se retire
  par `debug.device.remove`.
- **Transport** : QUIC chiffré (028) ; WebTransport ou WebSocket pour un navigateur. Le protocole est
  `t3dd.link.v1`, le même qu'en local : seul le transport change.
- **Débit** : les envois de `link` sont bornés (`debug.device.max_bytes_per_s`) et ne passent jamais par
  le canal de jeu (`DBG-F19`).
- **Serveurs en ligne** : P9. Ce design ne fait rien de plus que garder le même fil.

#### 3.18.3 Table des chemins

| Capacité demandée | Windows et Xbox (D3D12) | Linux et Android (Vulkan) | macOS, iOS et iPadOS (Metal) | PlayStation | Autres (navigateur, WebGPU) | Chemin de repli | État |
|-------------------|-------------------------|---------------------------|------------------------------|-------------|--------|-----------------|------|
| primitives au pixel avec profondeur écrite | oui | oui | oui | oui | oui | segments (bord lissé) si l'écriture de profondeur au pixel manque | mesuré ici (Metal) ; conçu sans être mesuré ailleurs |
| tampon d'ajout et dessin indirect pour les formes des shaders | oui | oui | oui | oui | oui (WebGPU, dessin indirect) | lecture du compte une image plus tard, dessin direct | mesuré ici ; conçu ailleurs |
| capture de la carte | PIX ; RenderDoc | RenderDoc | Metal | outil du kit | aucune | refus dit | Metal : mesuré ici ; autres conçus |
| `link` local | socket locale | socket locale | socket locale | socket du kit | page : WebSocket vers l'éditeur | — | mesuré ici |
| `link` vers un appareil | QUIC | QUIC | QUIC | QUIC si le kit l'offre | WebTransport ; WebSocket en repli | WebSocket | conçu sans être mesuré |
| surimpression manette et toucher | oui | oui | oui | oui | oui | clavier | conçu sans être mesuré sur appareil |
| compression des photos | `lz4_flex` | `lz4_flex` | `lz4_flex` | `lz4_flex` | `lz4_flex` (WebAssembly) | sans compression, borne plus courte | mesuré ici |

Aucune fonction n'est absente : ce que le matériel ne porte pas est bloqué et dit.
