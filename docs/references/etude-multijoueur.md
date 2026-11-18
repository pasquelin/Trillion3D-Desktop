# Étude : le multijoueur par défaut, du réseau de jeu aux serveurs à grande échelle

Lecture seule, sans code. Rien n'a été compilé, mesuré ni lancé : tout chiffre de performance
ci-dessous est une hypothèse de calcul ou une valeur publiée par un tiers, jamais une mesure de
notre moteur. Cette étude sert d'entrée à `reseau.md` (P9), à `serveurs.md` (P9b), au projet
Trillion3D Server, et aux amendements des sept designs de P1 que demande DEC-136.

Elle fusionne deux recherches faites le 2026-11-18 : l'une sur les techniques de réseau de jeu
et leur état de l'art, l'autre sur l'implémentation en Rust, le transport, la sécurité, la
création d'un serveur et le pair à pair. Les recoupements sont fusionnés ; les contradictions
sont dites à l'endroit où elles apparaissent.

**Marques.** Chaque affirmation qui compte porte l'une de trois marques.

- **[source]** : un fait lu dans une source citée (lien, nom de la présentation ou de la
  documentation).
- **[inférence]** : un raisonnement de l'auteur de l'étude pour notre moteur. Ce n'est pas un
  fait.
- **[non vérifié]** : un fait connu d'une source publique mais non rouvert pendant la recherche,
  un chiffre de presse ou de résumé tiers, ou un point que personne n'a pu confirmer. À contrôler
  avant de s'en servir dans un design. Quand l'origine est « de mémoire », elle est dite.

Les mots techniques sont expliqués la première fois qu'ils apparaissent. Unreal et les autres
moteurs ne sont cités que pour comparer (règles du dépôt) ; rien de ce qui est proposé ne porte
un nom d'Unreal.

Les noms de crates, de commandes, de réglages et de rôles proposés ici (`t3dd_wire`,
`t3dd_server`, `frame.role`, `net.*`, `server.*`) sont des propositions pour les designs : ils
ne s'imposent pas.

---

## En dix lignes

1. Le modèle qui gagne pour un jeu d'action : **serveur qui fait foi, client qui prédit, correction par retour en arrière puis rejeu**. C'est DEC-136.
2. Le « rollback » des jeux de combat et la prédiction des jeux d'action sont la même idée ; ce qui change est qui détient la vérité.
3. Condition n° 1 pour P1 : **photographier et restaurer très vite** l'état prédit, et ne rejouer que lui.
4. Le calcul identique au bit près n'est exigé que pour le « lockstep » (n'envoyer que les entrées) et le pair à pair sans arbitre ; le garder en option est juste.
5. Toute action en jeu est une commande **datée du pas visé, attribuée à un joueur, numérotée**, même en solo.
6. La bande passante se gagne par l'écart contre la dernière version acquittée, la quantification par champ, la pertinence et la priorité.
7. Un million de joueurs, ce sont **de nombreux petits mondes (canaux)** sur de nombreuses machines ; à cette échelle, ce sont les services autour qui cassent, pas la simulation.
8. Aucune bibliothèque Rust ne convient telle quelle (les meilleures sont liées à Bevy) : on s'en inspire et on réutilise des briques de bas niveau.
9. **Un petit service d'annuaire et de relais est inévitable** pour jouer sur Internet ; le pair à pair le réduit, il ne le supprime pas.
10. Ce qui demande un kit de console (accord de confidentialité) s'écrit « conçu sans être mesuré ».

---

## 1. Ce que le mainteneur a décidé

**DEC-136.** Tout est multijoueur par défaut. Une partie solo est une partie en réseau dont le réseau est éteint : un serveur qui fait foi et un client dans le même processus, sans transport entre eux. Le **serveur qui fait foi** (« autoritaire ») est la machine dont l'état du monde est la vérité ; un client en désaccord se corrige. La logique de jeu est la même en solo, sur un serveur et chez un client : le code de jeu ne teste jamais « suis-je en réseau ? ». Le client prédit et se corrige en revenant en arrière puis en rejouant. Le calcul identique sur toutes les machines (`math.deterministic`) reste une option. Un jeu qui ne choisit pas le module réseau ne l'embarque pas (DEC-101).

P1 porte, avant la validation de ses designs : le solo comme serveur et client locaux ; chaque commande de jeu datée du pas visé et attribuée à un joueur (DEC-132 fait déjà de toute action une commande) ; une photo du monde par pas et un retour en arrière bon marché ; l'application d'un pas tout entière ou pas du tout ; le refus de toute écriture hors de l'autorité ; le déterminisme dit là où il est exigé. **P9** garde le transport, la pertinence, la priorité, la compression et la mesure, sans second mécanisme (D12).

**DEC-137.** Deux projets. **Trillion3D Desktop** (ce dépôt) garde le **serveur de simulation** (le moteur sans fenêtre, même logique de jeu que le solo, extractible et déployable à part) et le **protocole commun** avec ses interfaces. **Trillion3D Server** (dépôt séparé) porte les **services en ligne** : annuaire et service des canaux, appariement, présence, comptes, sauvegarde côté serveur, déploiement et orchestration ; un module y génère une base de services en Rust que le projet possède et modifie, chaque service ayant une interface écrite et remplaçable par un service du marché. Échelle visée : de l'ordre de 1 000 000 de joueurs simultanés, en canaux sur de nombreuses machines, jamais dans un seul processus ; PC et consoles en jeu croisé. **P9b** (après P9) conçoit côté Desktop le serveur de simulation, son extraction et le protocole, avec `reseau.md` de P9.

**Trois tailles d'un même serveur** (brief P9b) : même programme, même logique, seule la configuration change, jamais le code.

| Taille | Ce qui tourne |
|---|---|
| dans le jeu (jouer seul, héberger des amis) | le serveur de simulation dans le processus du jeu ; un ami s'y connecte, par un relais si besoin |
| test local (développement) | le programme serveur et N clients sur la machine ; les services de Trillion3D Server en version « en mémoire », sans base ni nuage |
| production | serveurs de simulation déployés, services de Server répartis |

Tout se pilote par commande (règle 3), tout est réglable (règle 4), aucune machine n'est supposée (DEC-105), les chiffres viennent de bancs (DEC-047). Le brief de P9 classe le réseau en SHOULD (T-NET-1) : le design dit ce qui entre dans la première version.

---

## 2. Les modèles de réseau et notre choix

**Vocabulaire.** Un **pas** (tick) est un pas de simulation (notre défaut : 120 par seconde, 8,33 ms). Un **instantané** (snapshot) est la photo de l'état du monde à un pas.

- **Serveur qui fait foi + prédiction + réconciliation.** Le client applique ses entrées **tout de suite** (prédiction) ; quand le serveur répond « état vrai au pas N », il compare, et en cas d'écart repart de l'état vrai et **rejoue** ses entrées plus récentes (réconciliation). Utilisé par Overwatch (pas d'environ 16 ms, 7 ms en tournoi ; tout le comportement en ECS, trois systèmes touchant au réseau) [source : Edgegap, résumé de la présentation GDC 2017 de Timothy Ford, non lue ; les chiffres de 46 systèmes et 103 composants ne sont recoupés nulle part, non vérifié], par Halo, héritier du réseau de Tribes de 1998 [source : résumés de la présentation GDC 2011 de David Aldridge, via Wolfire et Edgegap], et par Rocket League (physique à 120 Hz, le client rejoue balle et voitures) [non vérifié : de mémoire, GDC 2018].
- **Interpolation d'instantanés.** Pour ce qui n'est pas à lui, le client affiche les autres **légèrement dans le passé** (environ 100 ms) en mélangeant deux instantanés, pour un mouvement fluide [source : Gaffer on Games, « Snapshot Interpolation »]. Ce retard s'ajoute à ce que voit celui qui vise : d'où la compensation de latence (§3.4).
- **Lockstep déterministe.** On n'envoie que les **entrées** ; chaque machine simule le même jeu et, si tout est identique au bit près, obtient le même résultat. Gagne pour des milliers d'unités (stratégie), coûte : déterminisme parfait, la machine la plus lente ralentit tous, chacun détient tout l'état (lecture de carte), une désynchronisation est fatale sans reprise.
- **Rollback à la GGPO** (jeux de combat) : on devine l'entrée de l'adversaire, on avance, et quand la vraie arrive on revient quelques images en arrière et on rejoue ; il faut un déterminisme exact et un état très petit. Ordre de grandeur : 7 à 8 images de retour au plus [non vérifié : documentation GGPO, discours de la communauté]. Photon Quantum fait de même pour l'action, en ECS déterministe [source : doc.photonengine.com/quantum].
- **Hybrides.** Quantum : un serveur relaie les entrées et tient l'horloge, mais le calcul est chez les clients, en virgule fixe 64 bits dont 16 de décimale ; tout l'état mutable vit dans une structure copiable, donc restaurable, ce qui fait la qualité de son rollback [source : documentation Quantum]. Unity Netcode for Entities : serveur qui fait foi, objets répliqués (« fantômes ») en instantanés compressés par écart, prédiction avec resimulation, possibilité de **cesser de prédire** les lointains, déclaration par composant avec génération de code [source : docs.unity3d.com, package com.unity.netcode 1.x, « ghost snapshots », « optimizations »].
- **Unreal, en comparaison.** Son système historique compare chaque objet à une copie d'ombre à chaque passage (coûteux à grande échelle) ; son système optionnel Iris garde une copie quantifiée et attend que le jeu signale ses changements [source : documentation Epic « Introduction to Iris », « Components of Iris », « Migrate to Iris »]. Le solo n'y a pas de prédiction : deux mondes [non vérifié : de mémoire ; à confirmer par `docs/specs/reseau.md`]. Nos marques de changement par ligne (`ecs.md` §3.13) jouent déjà le rôle du signalement, et le solo passe par le même chemin que le multijoueur.

**Notre choix** [inférence, cohérente avec DEC-136] : serveur qui fait foi + prédiction du joueur local + interpolation des autres. Le solo en est le cas à latence nulle : la prédiction se confirme à chaque pas et ne revient jamais en arrière. Le déterminisme optionnel ouvre en plus lockstep et rollback aux projets qui le choisissent, sans que le défaut en dépende.

---

## 3. Prédiction, correction, retour en arrière

### 3.1 Ce qu'on prédit

Les meilleurs prédisent **le joueur local** (mouvement, tir avec effets immédiats, capacités) et interpolent le reste. Les conséquences irréversibles (mort, dégâts, gain d'objet) sont **confirmées par le serveur** : un effet provisoire, jamais l'annonce de la mort. Unity permet de choisir par fantôme s'il est prédit [source : doc Netcode for Entities]. Piège : prédire trop explose le coût de rejeu, trop peu rend le jeu mou ; l'effet d'une chose prédite sur une chose non prédite (pousser une caisse) est la grande source de bugs.

[inférence] Chaque composant déclare un **mode** dans la réflexion de l'ECS, qui étend le drapeau `replicated` (`ecs.md` §3.13, §3.14) : *local seulement*, *autoritaire répliqué*, *prédit* (copie resimulable). Un composant prédit est plat et copiable (ni `Rc` ni `Arc`).

### 3.2 Photographier à bas coût

| Méthode | Principe | Verdict [inférence] |
|---|---|---|
| copie complète | cloner toutes les colonnes à chaque pas | inacceptable à 120 Hz sur un grand monde |
| **marques de changement** | ne garder, par pas, que les lignes marquées changées, avec leur ancienne valeur | **la bonne voie** : `ecs.md` §3.6 a déjà des marques de ligne ; un seul mécanisme (D12) |
| journal d'annulation | écrire chaque modification dans un journal inverse | à éviter sur le chemin chaud |

**Contradiction entre les deux recherches, résolue.** La première proposait une photo « par copie de colonnes » des composants prédits, la seconde une liste (colonne, ligne, ancienne valeur) de ce qui a changé pendant le pas. Elles s'accordent sur l'essentiel : ne photographier que les composants marqués prédits, dans un anneau préalloué, sans allocation au régime établi. La seconde est retenue, parce qu'elle réutilise les marques déjà prévues et coûte comme ce qui change ; la copie de colonnes reste le repli pour une colonne qui change presque entièrement à chaque pas. Un banc de P1 tranche (cible : capture et restauration d'un joueur et de son voisinage bien sous un pas, quelques dizaines de µs ; ce n'est pas une mesure).

Forme proposée [inférence] : un **anneau borné** (profondeur maximale de retour, réglage) de tampons préalloués ; restaurer au pas N défait les pas du plus récent au plus ancien. Créations et destructions passent par le **journal de structure** (`ecs.md` §3.13, `ecs.log.retained_ticks`) : sa fenêtre couvre aussi celle du retour, et les identifiants d'entités détruites ne sont pas réutilisés pendant cette fenêtre.

### 3.3 Combien de pas à rejouer

Pas rejoués = latence / 8,33 ms : environ **12 pas** pour 100 ms d'aller-retour, **24** pour 200 ms [calcul] ; 15 à 20 avec marge pour 100 ms [inférence]. Si un pas complet du monde coûte 2 ms, 20 pas coûtent 40 ms : inacceptable. Trois leviers [inférence] : **ne rejouer que le prédit** ; **plafonner la profondeur** (réglage), au-delà saut direct à l'état du serveur ; **ne corriger qu'en cas d'écart** au-delà d'une tolérance. Un anneau de 64 pas pour 2 000 entités prédites à 64 octets changés par pas pèse environ 8 Mo [calcul]. Ne pas rejouer à une cadence plus basse chez le client : cela change les résultats. Le banc de P9 mesure tout cela.

### 3.4 Compensation de latence (tirs)

Sur l'écran du tireur, la cible est là où elle était il y a environ 100 ms. Le serveur **rembobine** les positions des cibles à l'instant que le tireur voyait, teste le tir, puis revient au présent ; il garde un historique de positions et de boîtes de collision sur quelques centaines de ms [non vérifié : Yahn Bernier, Valve, GDC 2001, « Latency Compensating Methods… »]. Limite assumée, « favoriser le tireur » : une cible mise à couvert peut être touchée. La fenêtre maximale de rembobinage est un réglage (Valve : de l'ordre de 200 ms, de mémoire [non vérifié]). P1 livre [inférence] un historique de positions par pas (anneau borné) lisible par le serveur, et un moyen de poser le monde « à l'instant T » en lecture seule, sans toucher à l'état courant.

Le **sub-tick** de CS2 (l'entrée porte une heure plus fine que le pas) [non vérifié : presse seulement] suggère un champ optionnel de décalage fractionnaire dans la commande.

### 3.5 Lisser les corrections, entités provisoires

Une correction brute **téléporte**. Les meilleurs séparent l'**état simulé** (corrigé tout de suite) de l'**état affiché**, qui le rejoint en quelques images ; au-delà d'un seuil, saut direct [non vérifié : pratique courante, aucun chiffre]. [inférence] L'affichage lit une copie de rendu distincte ; seuils et durée sont des réglages. Une entité créée par la prédiction (un projectile) porte une identité **provisoire** que le serveur remplace sans clignotement, par une règle de correspondance (pas de création, numéro d'entrée).

### 3.6 Ce qui reste hors du retour en arrière

[inférence] Tout ce qui n'influence pas la logique vue des autres machines reste hors de la photo : **son** (déclenché par un événement confirmé ; un son prédit s'estompe s'il était faux), particules, interface, caméra, animation de pose, entrées matérielles brutes (on rejoue les **commandes**), ressources GPU. Un drapeau de composant `rollback` : rien n'est photographié sans lui (un sixième consommateur de la description statique de `ecs.md` §3.14).

### 3.7 Physique

La difficulté majeure [inférence] : le brief de P9 dit que le retour en arrière dépend du déterminisme de la physique (Jolt, P5). Rejouer la physique veut dire sauver et restaurer son état interne (corps, contacts). Si Jolt, par sa liaison Rust, en expose assez : **personne ne l'a vérifié** [non vérifié]. À établir dans `physique.md` avant de promettre.

---

## 4. Temps et entrées

Le client doit envoyer ses entrées assez tôt pour qu'elles **arrivent avant** que le serveur simule le pas concerné. Pratique commune (mécanique Source et Quake ; « command frames » d'Overwatch évoqués dans les résumés) [non vérifié] :

- **Pas numérotés, client en avance** : il simule le pas N alors que le serveur en est à N moins (latence / pas) ; ses entrées portent « pour le pas N ».
- **Retour du serveur** (« trop tard, trop tôt de x pas ») ; le client accélère ou ralentit son horloge de quelques pour cent.
- **Tampon de gigue** : une à trois entrées d'avance par client, taille adaptative.
- **Entrée manquante** : le serveur répète la dernière connue et corrige à l'arrivée. **Entrées redondantes** : chaque paquet répète les N dernières.
- **Horloge de vérité** : celle du serveur, suivie par mesures d'aller-retour filtrées.

**Sécurité** : accepter n'importe quelle vitesse d'horloge permet le « speed hack » ; le serveur **plafonne les entrées consommées par seconde** par client.

[inférence] À prévoir dans `frame.md` : numéro de pas absolu et monotone ; temps simulé séparé du temps affiché ; accumulateur de pas fixes avec plafond de rattrapage (éviter la « spirale de la mort », où le retard crée plus de pas à rejouer) ; durée de pas légèrement ajustable pour un client ; tampon d'entrées par joueur ; réglages (tampon mini et maxi, plafond d'entrées par seconde, avance cible).

---

## 5. Réplication, pertinence, compression

### 5.1 Pertinence et priorité

Un client n'a pas besoin de tout le monde : on lui envoie ce qui est **pertinent** et on dose les envois selon la **priorité**. C'est aussi une défense contre le « wall hack » : un ennemi non envoyé ne peut pas être lu ; plus la pertinence est étroite, plus c'est sûr, mais l'apparition tardive se voit, d'où une marge [inférence].

- **Grille spatiale** : le coût suit le voisinage, pas le monde [non vérifié : pratique].
- **Accumulateur de priorité** : par client, la priorité d'une entité augmente à chaque pas où elle n'est pas envoyée ; à chaque paquet on envoie les plus hautes jusqu'au **budget d'octets** du client, puis on les remet à zéro [source : Halo, priorité par objet et par client ; Tribes 1998 de mémoire ; Unity, `NetworkStreamSnapshotTargetSize`, docs Unity 1.0]. Fréquence variable : l'entité immobile est renvoyée rarement [source : docs Unity 1.6]. Si le réseau se dégrade, on réduit le budget sans affamer les hautes priorités [source : Wolfire sur Halo].
- Chiffres publiés, Halo Reach, partie à 16 : environ 250 kbit/s de montée au minimum pour l'hôte, 675 au maximum, 45 au plus vers un client (sens incertain) [non vérifié : page UCL]. Baisse de plus de 80 % de bande passante de Halo 3 à Reach grâce à un profileur [non vérifié : Edgegap].

[inférence] Le coût suit le nombre d'entités **pertinentes pour un client** (quelques centaines) : 100 clients × 500 entités font 50 000 évaluations par pas, tenables en colonnes avec pertinence par cellule. À prévoir : index spatial maintenu par les marques de changement ; priorité par (client, entité) en table creuse ; budget d'octets par client ; pertinence extensible par un module.

### 5.2 Compression

Quatre leviers [source : Gaffer on Games, « Snapshot Compression » ; Unity, « Data compression »] : (1) **quantification** (une position en entier de 16 à 20 bits dans un intervalle connu ; une rotation en 30 à 40 bits par « les trois plus petites composantes ») ; (2) **écart contre une référence acquittée** (accusés de réception ; état complet si la référence est trop vieille) ; (3) **compactage en bits** et codage entropique ; (4) **valeurs de base** : l'état par défaut d'un modèle est connu des deux côtés, et l'identité d'une entité de niveau dérive de son `StableId`, sans échange [source : `ecs.md`]. L'exemple de Gaffer (900 cubes) tombe de 25 à 36 Ko à beaucoup moins ; ses deux articles donnent des chiffres de départ discordants et le résultat final n'a pas été relu [non vérifié].

Pour descendre très bas [inférence] : sous-ensemble déclaré, bornes réglables par champ, n'envoyer que ce qui change, prédire côté client ce que le serveur ne doit pas renvoyer (une balle en ligne droite = origine + direction), événements plutôt qu'états pour le cosmétique.

**Piège** : **la quantification doit être la même pour la prédiction**, sinon les désaccords sont permanents ; le serveur simule avec la valeur quantifiée [source : doc Unity 1.3 ; règle : inférence]. Positions canoniques en `f64`, format de fil en entier relatif à une cellule, **table de formats de fil dérivée de la réflexion et générée**, jamais écrite à la main [inférence].

### 5.3 Reconnexion, spectateurs, persistance, bots

[inférence] **Reconnexion** : le serveur garde l'entité un délai de grâce réglable ; au retour, **état complet** (prévu par `ecs.md` §3.13), par morceaux et **par priorité**, pendant que les écarts s'accumulent ; identité de session par jeton. **Spectateur** : client sans droit d'écriture. **Rejeu** : l'état initial plus les commandes datées (journal existant, `commandes.md` §3.8.3), mais cela ne redonne le même monde que si la simulation est déterministe ; par défaut, enregistrer **le flux des écarts envoyés à un spectateur**, qui rejoue à l'identique sans déterminisme. **Persistance** : le serveur seul écrit la sauvegarde, à une frontière de pas, sans bloquer la frame (tâche de fond à partir d'une photo). **Bots** : DEC-132 fait de toute action une commande ; un bot est un client sans écran, sans rien de plus à construire si l'enveloppe porte joueur et pas visé ; utile aux tests de charge. **Voix** : option, hors du chemin de jeu (Opus, BSD-3-Clause, liaisons Rust contenant du C : à étudier [non vérifié]) ; priorité basse, module `voice` (DEC-101).

---

## 6. Déterminisme

**Définition.** Un programme est déterministe si, aux mêmes entrées, il donne **exactement les
mêmes sorties, au bit près, sur toutes les machines**.

**Pourquoi c'est difficile avec les nombres à virgule flottante.**

- Les opérations de base (+, −, ×, ÷, racine carrée) suivent IEEE 754 et donnent les mêmes bits sur
  x86 (SSE2), ARM (aarch64) et wasm32 [source secondaire : documentation de la caisse tierce
  `alice-det-math`].
- Les fonctions transcendantes (sin, cos, exp, pow) viennent de la bibliothèque mathématique du
  système et **diffèrent au dernier bit** selon la plateforme [source].
- La multiplication-addition fusionnée (FMA) arrondit une fois sur le matériel qui la possède et
  deux ailleurs ; `mul_add` de Rust est défini comme fusionné [source : RFC 3514,
  `https://www.rustmax.net/library/rfcs/3514-float-semantics`]. Si LLVM peut fusionner de lui-même
  `a*b+c` : **aucune source officielle trouvée** ; en pratique Rust ne le fait pas par défaut
  [non vérifié].
- Les bits d'un NaN (« pas un nombre ») ne sont pas garantis identiques entre plateformes [source :
  `https://discourse.llvm.org/t/llvm-ir-semantics-around-floating-point-nans/1959`].
- L'addition flottante n'est pas associative : l'ordre des opérations change le résultat. La
  vectorisation et le nombre de threads changent l'ordre des sommes, et les tables de hachage à
  graine aléatoire changent l'ordre d'itération [source/inférence].

**Deux voies.**

- **Virgule fixe** : tout est entier, déterministe par construction. Quantum utilise 64 bits dont
  16 de décimale [source : doc Photon]. Coût : plage et précision limitées (conflit avec nos
  positions `f64` sur de grands mondes), trigonométrie à tables, physique à réécrire. La caisse
  `fixed` (version stable 1.31, une 2.0.0-alpha.28 existe ; MIT OR Apache-2.0) en fournit [source :
  crates.io].
- **Virgule flottante contrôlée** : même binaire, mêmes instructions, FMA et réordonnancements
  interdits, fonctions mathématiques de notre propre bibliothèque. Faisable sur une famille de
  machines identiques ; entre architectures (x86 et ARM), il faut de la discipline. La présentation
  GDC 2024 de Bradley Pollard, « Cross-Platform Determinism », traite le sujet [source : titre et
  référence trouvés ; contenu non relu]. La caisse `libm` 0.2.16 (MIT) donne les fonctions
  mathématiques en Rust pur, identiques partout ; `core.md` la retient déjà comme option [source].

**Quand cela vaut la peine** [inférence] : jeux de stratégie à milliers d'unités, jeux de combat,
rejeu exact pour prouver un bug, validation de l'état sans le renvoyer, pair à pair sans arbitre
(§10). **Pas nécessaire** pour serveur + prédiction : si le client dévie un peu, la correction le
ramène. En revanche, un **déterminisme « même machine, même binaire »** est bon marché et très
utile : il rend les tests de non-régression et la détection de désynchronisation interprétables.
`frame.md` vise un « rejeu exact » : il faut préciser son périmètre (même binaire, même plateforme)
pour ne pas promettre trop.

**Stratégie en trois niveaux** [inférence].

1. **Défaut (DEC-136)** : flottants ordinaires, serveur qui fait foi, aucun besoin d'égalité de bits.
2. **Option `math.deterministic`** : `libm` pour les transcendantes, pas de FMA implicite, ordre de
   réduction indépendant du nombre de workers (`ecs.md` §3.13 parle déjà d'ordre de parcours
   déterministe), pas de lecture des bits de NaN, NaN canonisés avant tout hachage.
3. **Physique** : traitée à part (§3.7).

L'option doit être **autorisée sans être payée** dès P1 : ordre d'itération défini ; aucune
dépendance au nombre de threads (le design de l'ECS a un test d'invariance, DEC-105 ; `frame.md`
dit « le même monde quel que soit le nombre de workers », à **tester** sur x86, ARM et wasm, avec une
CI qui compare les empreintes) ; pas de `HashMap` à graine aléatoire dans la simulation ;
générateur aléatoire **dans le monde** (graine par monde, sérialisée), jamais global ; aucune
horloge système dans la simulation. Chaque système déclare s'il est « déterministe ».

**Empreintes d'état et désynchronisation.** Chaque machine calcule une **empreinte** (hachage) d'un
sous-ensemble de composants à un pas donné (tous les N pas, réglable) et la compare. Avec un serveur
qui fait foi, la désynchronisation se corrige d'office par les instantanés, mais l'empreinte reste
précieuse en test et pour les bugs de prédiction [non vérifié : pratique en lockstep, Quantum].
Notre ECS a déjà une empreinte identique avec deux tailles de bloc (`ecs.md` §1) : on la réutilise.
[inférence] Empreinte **par composant déclaré prédit ou répliqué**, pas du monde entier, calculée
en tâche de fond, avec un hachage stable entre machines (octets canoniques) ; une divergence produit
un événement `net.desync` avec les composants et entités en cause et, en développement, une photo
avant et après.

---

## 7. Transport, sécurité, web

### 7.1 Les bibliothèques Rust, version et licence

La règle du dépôt : toute dépendance, y compris celles que tire une option, doit avoir une licence
de la liste blanche de `deny.toml` (MIT, Apache-2.0, BSD-2/3, ISC, Zlib, BSL-1.0, CC0-1.0,
Unicode-3.0) ; aucune GPL, LGPL, MPL ni CDLA (DEC-061) [source : `deny.toml`]. Les licences ci-dessous
sont celles de la caisse elle-même ; **la chaîne complète de dépendances n'a pas été contrôlée**
par `cargo deny` (aucun cargo n'était permis) [non vérifié]. Versions et dates : API de crates.io
(`https://crates.io/api/v1/crates/<nom>`), lue le 2026-11-18.

| Bibliothèque | Version | Licence de la caisse | Dernière publication | Admise par `deny.toml` ? | À prendre ou à apprendre |
|---|---|---|---|---|---|
| lightyear | 0.31.0 | MIT OR Apache-2.0 | 2026-10-21 | caisse oui ; chaîne à contrôler ; dépend de Bevy | prédiction, retour en arrière, délai d'entrée, mode hôte-client |
| bevy_replicon | 0.45.5 | MIT OR Apache-2.0 | 2026-10-31 | caisse oui ; dépend de Bevy | réplication par changement, séparation transport et réplication |
| renet | 2.0.1 | MIT OR Apache-2.0 | 2026-10-30 | caisse oui | canaux fiables ou non, jetons de connexion (`renetcode`) |
| renet2 | 1.0.1 | MIT OR Apache-2.0 | 2026-11-15 | caisse oui | suite de renet : WebTransport, WebSocket, plusieurs transports |
| naia | 0.25.0 | MIT OR Apache-2.0 | 2026-05-12 | caisse oui | réplication par « salles » (rooms), navigateur |
| GGRS | 0.13.0 | MIT OR Apache-2.0 | 2026-06-26 | caisse oui | rollback pair à pair, détection de désynchronisation |
| matchbox_socket | 0.15.0 | MIT OR Apache-2.0 | 2026-10-29 | caisse oui | WebRTC pair à pair, serveur de signalisation |
| quinn | 0.11.12 | MIT OR Apache-2.0 | 2026-09-14 | oui, **options par défaut coupées** | QUIC complet en Rust |
| s2n-quic | 1.92.0 | Apache-2.0 | 2026-11-10 | caisse oui ; chaîne à contrôler | QUIC d'Amazon ; repli si quinn pose problème |
| quiche | 0.30.1 | BSD-2-Clause | 2026-11-10 | caisse oui ; chaîne à contrôler (BoringSSL, en C) | QUIC de Cloudflare ; contient du C : à écarter pour le cœur |
| wtransport | 0.7.2 | MIT OR Apache-2.0 | 2026-08-11 | caisse oui | WebTransport serveur et client, sur quinn |
| laminar | 0.5.0 | MIT / Apache-2.0 | **2021-05-06** | licence oui, **abandonnée** | seulement l'idée des canaux fiables sur UDP |
| aeronet | 0.22.0 | MIT OR Apache-2.0 | 2026-10-29 | caisse oui | couche de transport pour Bevy |
| iroh | 1.0.3 | MIT OR Apache-2.0 | (docs.rs 1.0.3) | caisse oui ; chaîne à contrôler | QUIC avec perçage de NAT et relais auto-hébergeable |
| str0m | 0.21 ou plus (docs.rs) | MIT OR Apache-2.0 (manifeste 0.8.0) | n.d. | probable [non vérifié] | WebRTC sans entrées-sorties internes, adapté à un serveur |
| libm | 0.2.16 | MIT | n.d. | oui | fonctions mathématiques déterministes |
| fixed | 1.31 (2.0.0-alpha.28 existe) | MIT OR Apache-2.0 | n.d. | oui | virgule fixe |
| rustls-platform-verifier | 0.7.1 | MIT OR Apache-2.0 | n.d. | caisse oui ; voir §7.2 | vérificateur de certificats du système |

Sources : crates.io pour toutes les lignes ; quiche et s2n-quic via la même API ; str0m
`https://docs.rs/str0m` ; iroh `https://docs.rs/crate/iroh/1.0.3` et son README
`https://raw.githubusercontent.com/n0-computer/iroh/main/README.md` ; lightyear
`https://raw.githubusercontent.com/cBournhonesque/lightyear/main/README.md` ; GGRS
`https://raw.githubusercontent.com/gschup/ggrs/main/README.md` ; quinn
`https://raw.githubusercontent.com/quinn-rs/quinn/main/quinn/Cargo.toml`. Le serveur de démonstration
public cité par GGRS pour matchbox est hors ligne [source : README GGRS].

**Lecture.** lightyear, bevy_replicon, renet, naia et aeronet lisent l'ECS de Bevy, pas `t3dd_ecs` : les reprendre voudrait dire reprendre Bevy, contre « petites crates à nous, ECS à nous » [inférence]. On en retient : le mode hôte-client (notre solo et notre serveur d'écoute) ; l'historique par composant prédit, comparé à la valeur du serveur à l'arrivée ; le délai d'entrée comme réglage ; la séparation **réplication / transport** de bevy_replicon, celle de P9 (`t3dd_replication`, `t3dd_net`) ; les « salles » de naia, proches de notre intérêt par zones ; de GGRS, le patron *sauver / charger / avancer* (le jeu possède la manière de sauver) et la détection par somme de contrôle. Les entrées de lightyear sont mises en tampon par pas, chaque paquet répétant celles des derniers pas, et le serveur traite l'entrée d'un pas à ce pas [source : docs.rs lightyear, README] ; ses structures internes actuelles et l'API exacte de GGRS n'ont pas été relues [non vérifié]. GGRS impose un jeu entièrement déterministe où seules les entrées circulent, ce que DEC-136 refuse comme défaut. Les briques réutilisables sont plus bas : `quinn`, `wtransport`, `str0m`, `iroh-relay`.

**À contrôler avec `cargo deny`** (sur toute la chaîne, avant de figer un transport, P9) : quinn
avec options par défaut coupées et le runtime choisi ; rustls et `ring` (licence mixte ISC et du
type OpenSSL, à confirmer) ; wtransport ; iroh et son relais ; s2n-quic si un repli est envisagé ;
str0m ; `fixed` et `libm`. Rien de tout cela n'est admis ou refusé avant ce contrôle.

### 7.2 quinn et la licence refusée

quinn 0.11.12 a pour options par défaut `tracing-log`, `platform-verifier`, `runtime-tokio`,
`rustls-ring`, `bloom` [source : Cargo.toml de quinn, lien ci-dessus]. `docs/plan/P9-reseau.md` et
`docs/regles/04-stack-imposee.md` disent déjà que `platform-verifier` tire une dépendance sous
CDLA-Permissive-2.0, refusée. Le vérificateur de plateforme demande au système (macOS, Windows,
Android) si un certificat est de confiance ; `rustls-platform-verifier` est MIT OR Apache-2.0
[source : crates.io], donc la dépendance sous CDLA est ailleurs dans la chaîne ; le dépôt ne la
nomme pas et personne ne l'a identifiée avec certitude [non vérifié].

Remède [inférence] : `default-features = false`, puis `runtime-tokio` (ou `runtime-smol`) et
`rustls-ring`. De plus, notre usage n'a pas besoin de certificats d'autorité publique : le client et
le serveur du même jeu peuvent s'authentifier par un certificat que le serveur publie dans le jeton
de connexion (§7.5) ; on évite ainsi le vérificateur de plateforme. Exception à prévoir : un client
web, qui accepte soit un certificat valide, soit une empreinte déclarée (§7.7).

**Exécuteur asynchrone.** quinn en exige un (tokio par défaut). Le moteur interdit de bloquer une
frame et veut zéro allocation sur le chemin chaud : un **thread réseau séparé** (tokio ou smol),
relié à la boucle de jeu par des **files bornées sans verrou**, évite de mettre de l'asynchrone dans
le cœur [inférence].

### 7.3 UDP, QUIC, canaux

- **UDP** envoie des paquets sans promesse (perdus, dans le désordre, dupliqués). Tous les jeux
  d'action s'y appuient, mais il faut tout bâtir au-dessus : fiabilité, ordre, congestion,
  chiffrement.
- **QUIC** (RFC 9000, avec RFC 9001 pour TLS et RFC 9002 pour la perte et la congestion) est un
  protocole **au-dessus d'UDP** : chiffrement obligatoire, plusieurs flux indépendants (une perte
  sur l'un ne bloque pas les autres), migration de connexion (changer de Wi-Fi sans couper), et
  **datagrammes non fiables** (RFC 9221) [source : RFC, connaissance du standard ; numéros non
  rouverts, non vérifié].
- [inférence] **QUIC par quinn comme transport principal** (natif et WebTransport) : mises à jour
  d'état en datagrammes, messages critiques (connexion, commandes critiques) en flux fiables. Un UDP
  « maison » du type netcode reste une option si les mesures de P9 montrent que quinn coûte trop
  (barre du dépôt : coût par connexion, zéro allocation par paquet). Le brief de P9 laisse le choix
  au design.

Un **canal** est une file de messages avec une garantie. Les jeux en utilisent typiquement quatre
[source : renet propose cette famille ; correspondance avec QUIC : inférence].

| Canal | Garantie | Usage |
|---|---|---|
| non fiable, non ordonné | rien | états souvent remplacés, entrées répétées |
| non fiable, ordonné (« le plus récent gagne ») | on jette l'ancien | état d'une entité qui change vite |
| fiable, ordonné | tout arrive, dans l'ordre | créations et destructions, chat, commandes critiques |
| fiable, non ordonné | tout arrive, ordre libre | gros transferts (niveau, sauvegarde) |

Dans QUIC, le fiable ordonné est un flux ; le non fiable est un datagramme. Piège classique : tout
mettre en fiable ordonné, ce qui bloque tout ce qui suit sur une perte (« blocage en tête de
file »). Règle : les entrées du client sont envoyées en **répétant les N derniers pas dans un
datagramme**, jamais en fiable. Halo avait abandonné la livraison garantie pour pouvoir prioriser
[source : Edgegap].

**Congestion** : envoyer plus vite que le réseau ne porte fait perdre des paquets pour tous ; QUIC impose un contrôleur (New Reno ou Cubic, BBR en option) [source : RFC 9002]. Le danger pour un jeu est un contrôleur qui met en tampon et ajoute de la latence : il faut un **budget de bande passante par client**, réglable, et quand le réseau se dégrade on **envoie moins** plutôt que de tout mettre en file [inférence]. **MTU** (taille maximale d'un paquet sur le chemin ; on vise environ 1200 octets d'utile) : QUIC impose au client au moins 1200 octets dans le premier paquet et mesure ensuite la MTU [source : RFC 9000 §14, RFC 8899]. Jamais de fragmentation IP, souvent filtrée : un message d'état tient dans environ 1200 octets ou est découpé par nous ; **le paquet est une unité de budget** [inférence].

### 7.4 Perte et simulation de mauvais réseau

Pratique commune : écart contre état acquitté, entrées redondantes, canal « le dernier gagne » pour l'état [source : Gaffer]. **Simulation des conditions pour les tests** [inférence] : un décorateur **dans le transport lui-même** qui ajoute latence, gigue (variation de latence), perte, duplication, réordonnancement et limite de débit, avec une **graine fixe**, et des profils nommés (« 4G », « Wi-Fi saturé ») en réglages ; déjà dans la surface minimale de P9. Branché dès P1 sur le bouclage local, il permet de tester la prédiction avant le vrai transport ; sans lui elle ne se teste pas en CI. Piloté par commande (règle 3).

### 7.5 Authentification et jetons de connexion

Le standard **netcode** (Glenn Fiedler) [source :
`https://github.com/mas-bandwidth/netcode/blob/207fb1cbc17a296cbab2cbab96b7399b2f21361e/STANDARD.md`]
: un serveur web (le « backend ») authentifie le joueur et lui remet un **jeton de connexion** ; le
joueur le présente au serveur de jeu. La partie privée du jeton est chiffrée et authentifiée par une
clé partagée entre le backend et les serveurs de jeu (XChaCha20-Poly1305, nonce de 24 octets) ; la
partie publique porte une date d'expiration ; les paquets portent un numéro de séquence et ceux qui
échouent à la vérification de rejeu sont jetés. Les détails de la fenêtre de rejeu n'ont pas été lus
[non vérifié]. La caisse `renetcode` implémente ce standard en Rust ; lightyear en a une version
[source].

[inférence] Ce que le jeton apporte : le serveur de jeu n'a pas à tenir de comptes ; un jeton volé
expire vite ; il peut porter l'identité du joueur, ses droits (joueur ou spectateur) et le
**certificat à épingler** pour QUIC. QUIC chiffre déjà ; le jeton sert à **savoir qui se connecte**.
Les clés de signature du backend ne s'écrivent jamais en clair sur le disque du serveur ni dans un
réglage versionné ni dans les journaux : coffre du système (trousseau macOS) ou variable
d'environnement ; les jetons de courte durée n'ont pas à être stockés.

**Répartition entre nos deux projets** (§9) : Desktop **vérifie** un jeton, Trillion3D Server
l'**émet** ; la clé de signature n'est jamais dans Desktop.

### 7.6 Attaques par saturation

Une **attaque par amplification** envoie un petit paquet avec une fausse adresse d'origine pour que le serveur réponde par un gros paquet vers la victime. QUIC limite à trois fois ce qui a été reçu d'une adresse non validée (RFC 9000 §8.1) et offre un **jeton Retry** ; quinn l'implémente, avec un journal de jetons (option `bloom`) [source]. netcode : la partie publique du jeton est petite et vérifiée avant toute réponse [source]. Exigences [inférence] : rien de plus que le nécessaire renvoyé à une adresse non validée ; limites de connexions (en cours et totales, par adresse et au total) en réglages ; **coût de vérification faible avant coût élevé** ; plafond de débit entrant par connexion.

### 7.7 Le client web

Le jeu exporté tourne dans un navigateur et ne peut pas ouvrir de socket UDP : **toute partie
multijoueur d'un jeu exporté passe par WebTransport ou WebSocket**. Le moteur web de Trillion3D est
la cible d'export (`docs/references/trillion3d-export-web.md`, non relu en détail pour cette étude
[non vérifié]) ; c'est une contrainte forte sur `t3dd_net`.

| Voie | Pour | Contre |
|---|---|---|
| **WebTransport** (QUIC ; `wtransport` ou quinn + HTTP/3) | datagrammes fiables ou non, même modèle que le natif, un seul protocole côté serveur | « Baseline 2026, nouvellement disponible » depuis mars 2026 ; certificats : seulement valides ou empreinte déclarée, durée limitée (à vérifier) |
| **WebSocket** | partout, simple | tout sur TCP : blocage en tête de file, pas de datagrammes : repli seulement |
| **WebRTC** (canaux de données) | pair à pair, perçage intégré, très répandu | pile lourde (ICE, DTLS, SCTP) ; côté serveur natif : `str0m` ou `webrtc` 0.20 |

WebTransport est « Baseline 2026 » : Safari 26.4 l'a activé en mars 2026, Chrome et Edge depuis la 97,
Firefox depuis la 114 [source : MDN `https://developer.mozilla.org/docs/Web/API/WebTransport_API` ;
billet secondaire `https://webrtc.ventures/2026/04/webtransport-is-now-baseline-what-it-means-for-real-time-media/`].
Les moteurs de navigateur divergent encore sur les certificats acceptés [non vérifié].

[inférence] **WebTransport d'abord, WebSocket en repli, WebRTC seulement pour le pair à pair.** Le
serveur natif écoute en QUIC ; le même port sert QUIC natif et HTTP/3 du navigateur. Le **transport
est une interface** (trait) avec **quatre réalisations** : bouclage mémoire, UDP/QUIC natif,
WebTransport, WebSocket de repli. (La première recherche en comptait trois, sans le WebSocket ;
la seconde en compte quatre et est retenue.) Un client web joue contre un serveur natif **si** le
protocole sur le fil est fixé par nous et réimplémentable des deux côtés ; les flottants du natif et
du wasm peuvent différer, donc on ne compte pas sur un déterminisme croisé sans l'option `libm`
(§6). À traiter à P9 et à l'export (P8b).

### 7.8 Sécurité : le client est un adversaire

Principe [inférence] : tout ce que le client envoie est une **demande**, jamais un fait.

| Sujet | Règle |
|---|---|
| confiance | le serveur recalcule ; une position envoyée par le client est une **entrée** (« j'avance »), pas un résultat ; le serveur valide **les entrées**, pas l'état prédit |
| validation | `commandes.md` valide déjà les arguments par schéma (bornes, longueurs, motifs) à la porte unique : **la même porte sert à l'arrivée d'une commande réseau** |
| limites de débit | par joueur, par commande, par seconde ; un quota déclaré avec la commande (donnée statique), réglable ; dépassement : refus, puis coupure |
| autorité | `Authority { owner }` (`ecs.md` §3.13) : le serveur **refuse à l'arrivée** une écriture non autorisée (DEC-136 point 4) |
| usurpation | l'identité du joueur est **posée par le serveur** à partir de la connexion authentifiée ; le champ « joueur » fourni par le client est ignoré |
| rejeu d'une commande | numéro de séquence par joueur, refus des numéros déjà vus |
| paquets forgés | authentification de chaque paquet (QUIC le fait, netcode aussi) |
| horloge client | plafond d'entrées par seconde (§4) |
| information | ne pas envoyer l'ennemi caché : le filtrage par intérêt (§5.1) y sert ; détecter les comportements impossibles (vitesse, cadence) ; journal de rejeu pour examen |
| autorité déléguée | un propriétaire client peut mentir sur ses objets : à limiter aux objets sans enjeu (c'est ce que fait Roblox pour la physique, de mémoire [non vérifié]) |
| secrets | clés en coffre, jetons à courte durée, jamais dans un réglage versionné ni dans les journaux |
| éditeur | en mode éditeur, un client peut avoir des droits d'édition : un rôle distinct, jamais donné par défaut |

L'anti-triche du côté du client (logiciel résident, intégrité du binaire) est **hors du périmètre du
moteur** [inférence] ; sur console, le système le fournit, sur PC c'est un produit tiers à choisir
(§11).

---

## 8. Le serveur : rôles d'un même programme, trois tailles, extraction, canaux

### 8.1 Un seul code de jeu, plusieurs rôles

Le « serveur » n'est pas un autre programme : c'est **le même code de jeu** (DEC-136), lancé dans un rôle choisi au démarrage [inférence].

| Rôle | Ce qui tourne | Fenêtre et rendu |
|---|---|---|
| **solo** | serveur et client dans le même processus, **bouclage local** sans réseau | oui |
| **serveur d'écoute** (listen) | serveur et client de l'hôte, plus un transport ouvert aux autres | oui |
| **serveur dédié** (headless) | serveur seul | non |
| **client** | client seul | oui |
| **bot ou outil** | client sans rendu | non |

- **Un binaire, un rôle réglable au lancement** (réglage `frame.role` proposé), pas une compilation différente. Rendu, audio et fenêtre sont absents du graphe d'une piste de serveur dédié (« un module éteint n'a aucun nœud », `frame.md`) ; `frame.md` a déjà une ligne sur un P1 « sans étage de sortie (serveur, sans fenêtre) » [source], amorce du serveur dédié.
- **Un profil de build « serveur »** (commande `project.build.server` proposée, qui réutilise `project.module.generate`) : même jeu sans les crates de fenêtre, de GPU et d'audio ; un contrôle de CI vérifie que son **graphe de crates n'a ni rendu, ni audio, ni fenêtre**.
- **Le bouclage local** : en solo, client et serveur sont **deux pistes de `frame.md`** dans le même processus, reliées par un transport en mémoire. Piège : si le bouclage saute le format, la sérialisation n'est testée que sur un vrai réseau ; **il passe donc par la même sérialisation** (le « zéro copie » vient plus tard, mesuré), et accepte le simulateur de conditions (§7.4) : le solo devient un banc du réseau.
- **Où il vit** : les deux recherches concordent : l'étampage des entrées, l'anneau d'historique, la photo du monde, l'autorité et le bouclage local sont du **socle** ; seul le transport réel (`t3dd_net`) est un module optionnel ; sinon la « logique identique » casse.

### 8.2 Les trois tailles

Fixées au §1. Ce que les recherches ajoutent [inférence] : « dans le jeu » est le rôle serveur d'écoute, et un ami sans port ouvert passe par un relais (§10) ; le « test local » lance un serveur et N **bots** qui jouent par commandes (DEC-132), avec mauvais réseau simulé, enregistrement et rejeu d'une partie, rechargement du code du serveur quand P7 le permet ; chaque service de Server a **deux faces**, « en mémoire » et « production », derrière une même interface. Jamais d'`if` « en test » dans le code.

### 8.3 Ce que le moteur fournit, et ce que d'autres font

Desktop garde la bibliothèque du serveur de simulation (`t3dd_server` proposé : boucle, canaux locaux, état, mesure, arrêt propre), la commande de build « serveur », le bouclage et le transport. Passerelle, annuaire, relais, appariement, persistance vont dans Trillion3D Server (§9.5).

**Bibliothèque ou gabarit ?** La recherche sur Rust conclut : **les deux, avec une ligne nette**. Une bibliothèque pour le cœur (boucle, transport, canaux, photo : mises à jour du moteur sans toucher au jeu) ; un petit projet généré pour la colle (`main`, configuration de déploiement, crochets d'appariement et de persistance) que le jeu possède et que le moteur ne régénère jamais par-dessus (une régénération écrit à côté et montre une différence, comme `project.module.generate`). Le gabarit vieillit, la bibliothèque demande un point d'extension par besoin : d'où le partage. DEC-137 place le module qui génère la base de **services** côté Server ; côté Desktop, la bibliothèque et la commande qui produit le programme du serveur de simulation.

| Système | Personnalisation | Licence | Leçon |
|---|---|---|---|
| **Nakama** | serveur fini étendu par du code de module ; un match autoritaire = 7 fonctions (init, essai d'entrée, entrée, sortie, boucle, fin, signal) appelées par le serveur seul ; il tourne même vide [source : `https://heroiclabs.com/docs/nakama/concepts/multiplayer/authoritative/llm.md`] | cœur Apache-2.0 selon des miroirs [non vérifié] | crochets étroits et nommés ; une règle de fermeture d'un canal vide, sinon les ressources fuient |
| **SpacetimeDB** | modules Rust compilés en WebAssembly, tables et « reducers » transactionnels, abonnements [source : `https://spacetimedb.com/docs/modules/typescript`, `docs.rs/crate/spacetimedb`] | **BSL 1.1**, puis AGPL-3.0 : **hors liste blanche** [source : FAQ, README] | idée de transaction par appel et d'abonnement bonne ; on n'en reprend pas le code |
| **Photon Server** | plugins serveur ; licence par machine, plafond de CCU, paliers [non vérifié] | propriétaire | enfermement et coût par joueur : à éviter |
| **Agones** (Google) | fait vivre des serveurs dédiés dans Kubernetes ; ressources `GameServer`, `Fleet`, `GameServerAllocation`, `FleetAutoscaler` ; SDK `Ready`, `Allocated`, `Shutdown` [source : `https://pkg.go.dev/agones.dev/agones`, `https://www.mintlify.com/googleforgames/agones/introduction`] | Apache-2.0 | un serveur de jeu est un conteneur qui dit son état |

Agones : 1.59 en juillet 2026, une 1.60 apparaît [non vérifié]. Quilkin, proxy UDP de Google (Apache-2.0, bêta), filtre le trafic devant des serveurs dédiés [source : `https://raw.githubusercontent.com/googleforgames/quilkin/main/README.md`] ; jamais obligatoire.

### 8.4 Ce que le programme serveur offre

[inférence] Pour qu'Agones, `systemd` ou rien puisse s'y brancher : il démarre vite ; signale « prêt » et « en partie » ; s'arrête proprement sur un signal (`core.shutdown` avec délai de grâce) ; publie des métriques (durée d'un pas, coût par connexion, octets par seconde par canal, entités répliquées par destinataire, retard de pas, files) avec le profilage du jeu ; journalise sans fenêtre. Commandes proposées : `server.create`, `server.start`, `server.stop`, `server.restart`, `server.status`, `server.save`, `server.kick`, `server.ban`, `server.ready`, `server.allocate`, `session.host`, `session.join`, `session.leave`, `session.list`, `project.server.generate`, `project.server.build`, chacune avec un droit ; celles de flotte (`server.scale.hint`, `server.version.list`) vont côté Server.

### 8.5 Le canal

Un **canal** est une « pièce » où les joueurs entrent : salle, instance (copie indépendante d'une zone ou d'une partie), fragment ou monde (**shard** : monde complet et séparé). [inférence] Un canal est **une piste de simulation** (`frame.md` §3.4 : « chaque monde est une piste, son monde, son horloge » ; plusieurs pistes en parallèle sans monde global, FRM-F9). Il manque : le **cycle de vie** (créer, remplir, vider, fermer, drainer = ne plus y envoyer de joueurs et attendre la fin) ; la **politique** (`server.channel.max_players`, `server.channel.idle_close_s`, `server.drain.grace_s`) ; le **transfert d'un joueur** (§9.3) ; **plusieurs mondes par processus**, donc rien d'unique ni de global (registre statique, générateur aléatoire, horloge), des services par monde, un état de canal déplaçable. Un canal ne partage **aucun état** avec un autre pendant la simulation ; ajouter des machines, c'est ajouter des canaux.

### 8.6 Déploiement et versions mêlées

[inférence] Un binaire statique par programme (Linux `x86_64` et `aarch64`), en image minimale, construite par un contrôle de CI. Orchestration et déploiement relèvent de Server ; `systemd` et Nomad, non étudiés [non vérifié].

**Mises à jour** [source : `https://1-46-0.agones.dev/site/docs/guides/fleet-updates/`] : Agones remplace les serveurs **par vagues** (`maxSurge`, `maxUnavailable`), **ne supprime pas** un serveur « Allocated » tant qu'il ne s'arrête pas lui-même, et offre une stratégie « Recreate ». Avec des serveurs tous alloués, les nouveaux peuvent ne pas démarrer ; la parade (doubler les réplicas) n'est pas officielle [non vérifié]. Conséquence [inférence] : **deux versions de serveur vivent en même temps** ; le protocole accepte une **plage** de versions ; un joueur ne passe de N à N+1 que si son état est **migrable** (la scène a des versions et migrations) ; l'annuaire connaît la version de chaque canal. **Négociation** [source : `ecs.md` §3.13 : table nom stable → empreinte de forme → clé locale, refus d'un type dont l'empreinte diffère] ; en plus : version de protocole dans le premier message, modules actifs, refus lisible, empreinte de scène vérifiée.

---

## 9. Grande échelle et services

### 9.1 Un million de joueurs, ce sont des milliers de canaux

[inférence appuyée sur les cas ci-dessous] Les services à très grand nombre de joueurs **simultanés** (CCU) multiplient de petits mondes indépendants (instances de 10 à 100 joueurs, fragments de quelques centaines à milliers) ; les exceptions (EVE Online, Star Citizen) coûtent des années et ne simulent pas un million de joueurs au même endroit. Un million de joueurs = **un million de connexions sur des dizaines de milliers de canaux**, plus un plan de contrôle (annuaire, présence, appariement, persistance) qui tient le million entier. Le moteur doit rendre **le canal bon marché à créer, déplacer et fermer**.

### 9.2 Ce que font les grands cas

| Cas | Principe et sources |
|---|---|
| **EVE Online** | un monde logique sur des nœuds (un système solaire par nœud) ; **dilatation du temps** quand un nœud sature, qualifiée de rustine par CCP [source : Engadget, « Time dilation and the war on lag »] ; base unique au centre [source : CCP, « A History of EVE Database Server Hardware »] ; chiffres de joueurs contradictoires (50 000, 65 303, 30 000 sur 230 nœuds), aucun retenu [source : Engadget, mein-mmo, blog CCP] |
| **Fortnite** | une partie = un serveur dédié, environ 100 joueurs ; presque tout sur AWS [source : études de cas AWS] ; pic de 3,4 millions en février 2018, pannes en cascade de la base, de l'appariement et de l'authentification [source : mp1st, Epic] ; « 44,7 millions » et « 50 000 instances » : blogs tiers [non vérifié] |
| **PUBG, Apex, Overwatch, Roblox, Albion, New World** | partie courte, un processus par partie (Roblox : « places » de quelques dizaines de joueurs, propriété réseau d'un objet physique confiable au client le plus proche ; Albion : clusters reliés par portails ; New World : mondes de ~2 000 joueurs) [non vérifié : de mémoire] ; résumés d'architecture d'Apex et d'Overwatch chez Edgegap [source : edgegap.com] |
| **Star Citizen** | maillage de serveurs et couche de réplication d'état séparée ; ~500 joueurs par fragment (une seule source secondaire) ; maillage statique en production fin 2024, « quasi-dynamique » partiel en 2026, subdivision dynamique non livrée [source : starcitizen.tools, lettre du président du 2026-08-27, MassivelyOP 2026-02] |
| **SpatialOS** | un monde, des « workers » avec autorité par entité ; plusieurs jeux fermés (Maverick, World's Adrift, Lazarus), licences Unity retirées en 2019 [source : PCGamesInsider, MassivelyOP, TrustedReviews, The Register] ; aucun bilan technique trouvé |
| **Hadean** | simulation répartie sur de nombreuses machines [non vérifié : de mémoire] |

[inférence] Le patron dominant est **« instance courte + plan de contrôle fort »** ; les mondes persistants massifs à autorité répartie ont un coût de mise au point disproportionné.

**Le « transactionnel » d'Epic (Verse, UE6) : une direction annoncée, pas un système livré.** Epic a décrit en 2024 un compilateur, AutoRTFM, qui annule les écritures mémoire d'une transaction (certains serveurs de Fortnite depuis la 28.10), donc des transactions à un seul fil ; la version parallèle est un objectif ultérieur [source : blog technique d'Epic, « Bringing Verse Transactional Memory Semantics to C++ »]. En juin 2026, Tim Sweeney a présenté Unreal Engine 6 (visé vers 2027) avec une mémoire transactionnelle logicielle par Verse et une version distribuée pour de grands mondes [source : GamesBeat, 4Gamer]. Aucune source technique sur un graphe de scène d'UE6 ni sur la distribution automatique des objets [non vérifié]. Pour nous [inférence] : l'idée utile, « une action est une transaction, tout ou rien », existe déjà : les **commandes appliquées à la frontière du pas** sont des transactions naturelles sur l'ECS, et notre « retour arrière » est la restauration de la photo du monde prédit. Nous ne promettons ni mémoire transactionnelle distribuée ni distribution automatique.

### 9.3 Passer d'un canal à l'autre

[inférence] **Déconnexion, nouvelle affectation, reconnexion** : le cas dominant (Fortnite, Roblox, de mémoire [non vérifié]), robuste, avec écran de chargement. **Transfert transparent** (zones d'un monde ; Albion, Star Citizen) : A sérialise l'entité, B la crée avec la **même identité**, en **deux temps** (B confirme avant que A détruise, pour ne perdre ni dupliquer), par un **jeton de transfert** signé portant la version cible ; l'état est extrait de A (commande de sortie), porté par la sauvegarde ou directement, inséré dans B (commande d'entrée). **Groupes** : l'appariement réserve les places de tous avant de déplacer le premier. Prérequis de P1 (§13) : entité sérialisable en entier, identité réseau indépendante de la machine, autorité changeable en cours de jeu.

### 9.4 Les services autour des serveurs

Ordre d'un joueur qui se connecte [inférence] : **authentification** (jeton signé) ; **passerelle** (termine la connexion, limite le débit, route ; sans état, multipliable) ; **annuaire des canaux** (canal → serveur, charge, région, capacité, version) ; **appariement** (Open Match avec Agones en est l'exemple libre [source : AWS, guide Agones et Open Match sur EKS ; documentation Agones]) ; **orchestrateur** (Agones, ou service géré : Hathora, Edgegap, GameLift, Multiplay, Photon [non vérifié]) ; **présence et social** (Nakama offre ces briques [non vérifié]) ; **persistance** transactionnelle hors du serveur de simulation, asynchrone ; **télémétrie**.

**Leçon sourcée** : en février 2018, Fortnite a plié sur la base, l'appariement et l'authentification, **pas sur les serveurs de jeu** [source : mp1st]. Un test de charge du moteur d'arrière-plan Pragma à un million d'utilisateurs simultanés existe comme référence [source : blog AWS for Games, « Load testing the Pragma backend… 1 million concurrent users » ; chiffres non lus].

**Règles pour tenir un million** [inférence] : canal = unité de mise à l'échelle ; passerelle sans état ; plan de contrôle partitionné par région et par joueur, qui **dégrade** (file bornée plutôt qu'écroulement) ; persistance hors du chemin du pas ; migration en deux temps ; annuaire par région, appariement par latence mesurée ; **mesure par canal** pour un coût par joueur mesuré, pas supposé ; mondes persistants massifs hors périmètre initial.

**Dimensionnement.** Aucun chiffre fiable de coût ni de joueurs par serveur n'a été sourcé, hors 100 par serveur (Fortnite, secondaire), 500 par fragment (Star Citizen, secondaire) et 16 (Halo Reach). Calcul d'hypothèse, **pas une mesure** [inférence] : si une instance de 100 joueurs coûte un cœur à 120 Hz, un million de joueurs demande environ 10 000 cœurs, soit 100 à 300 machines de 32 à 96 cœurs plus 50 à 100 % de marge ; côté réseau, 1 000 000 × 50 kbit/s ≈ 50 Gbit/s de sortie, répartis. Le coût par instance est donc un chiffre de conception, à mesurer par `bench/serveurs-simulation`.

### 9.5 Trillion3D Server et le protocole commun

Server porte [source : DEC-137] : annuaire et passerelle, jetons de connexion et de transfert, appariement, présence, comptes, persistance (interface vers une base externe, que le moteur n'embarque pas), relais et signalisation, déploiement, orchestration, mise à l'échelle et mises à jour par vagues, observabilité de la flotte. Pour un million [inférence] : **sans état et dupliquables**, passerelle et relais ; **partagés**, annuaire et comptes, dans un magasin externe répliqué (aucune base évaluée [non vérifié]). **Desktop ne dépend jamais de Server** : un solo, un serveur d'écoute et un serveur dédié lancé à la main marchent sans lui.

**Le protocole commun** (écrit dans Desktop, crate `t3dd_wire` proposée) : petite, sans dépendance lourde, sans `unsafe`, importée par Server, jamais l'inverse ; un message lu par deux programmes vit ici, jamais copié [inférence]. Elle couvre : (1) version de protocole, plage acceptée, modules actifs, table de types ; (2) **jeton de connexion** (joueur, droits, canal, expiration, nonce, certificat à épingler), chiffré du type netcode : **Desktop vérifie, Server émet** ; (3) jeton de transfert ; (4) messages serveur de simulation ↔ orchestrateur et passerelle (enregistrement avec version et capacité, état prêt/occupé/plein/drainage, charge, ordres, accusés) ; (5) messages du canal (entrée, refus à **code stable** : plein, mauvaise version, banni, drainé ; sortie ; transfert) ; (6) **format d'état d'un joueur**, opaque pour Server, versionné, migrable (`scene.md`) ; (7) traits de crochets (appariement, persistance, politique de canal), réalisation locale ici, distante dans Server ; (8) codes d'erreur, quotas, délais, corrélation, **fuzzing** de chaque décodeur ; (9) schéma commun d'événements et de métriques ; (10) **compatibilité** : on n'enlève ni ne change un champ sans monter la version, ajouts facultatifs seulement, tests contre la version précédente.

**Contradiction entre les deux recherches, résolue.** La première plaçait dans un module serveur du moteur la génération de passerelle, d'annuaire et d'appariement ; la seconde mettait d'abord ces services dans Desktop, puis les a déplacés dans Server après la décision du mainteneur. DEC-137 tranche : ils sont dans Trillion3D Server, et cette étude suit la version corrigée.

---

## 10. Pair à pair : ce qu'il permet ou non

La question du mainteneur : deux jeux doivent communiquer, « sauf techniques modernes pour s'en passer, mais j'y crois pas ». **Il a raison, avec une nuance.**

Mots. Un **NAT** est la boîte (le routeur domestique) qui partage une adresse publique entre plusieurs machines et bloque les connexions entrantes. Le **perçage de trous** fait envoyer un paquet aux deux pairs en même temps pour que chaque NAT ouvre un passage. **STUN** dit à une machine son adresse publique ; **TURN** **relaie** le trafic quand le perçage échoue ; **ICE** essaie tout dans l'ordre (RFC 8445, 8489, 8656, numéros de mémoire [non vérifié]).

| Technique | Ce qu'elle élimine | Ce qu'elle exige encore |
|---|---|---|
| **WebRTC pair à pair** | le serveur de jeu | un serveur de signalisation, STUN, TURN |
| **QUIC avec perçage** (iroh) | le serveur de jeu | un relais (découverte d'adresse, repli) |
| **Relais de plateforme** (Steam, Epic) | votre relais | la plateforme et son SDK propriétaire |
| **Réseau local** | tout serveur | être sur le même réseau |
| **Aucun serveur** | - | impossible hors réseau local |

**Pourquoi « impossible ».** Deux machines derrière deux routeurs domestiques ne peuvent ni **se trouver** ni **s'ouvrir un passage** sans un troisième point connu des deux : un **annuaire ou service de signalisation** et, si le perçage échoue, un **relais** [source : cohérent avec ICE et avec iroh, « direct d'abord, relais en repli »].

- **matchbox_socket** (WebRTC) a besoin d'un serveur de signalisation ; celui de démonstration public est hors ligne : même « sans serveur », le projet a dû héberger un service [source : README GGRS].
- **iroh** : direct avec perçage, sinon relais ; le code du relais (`iroh-relay`) est celui que l'éditeur fait tourner et que chacun peut faire tourner ; MIT OR Apache-2.0 [source : README iroh]. Meilleure base **Rust, QUIC, sans verrou propriétaire** ; reste à contrôler ses dépendances, leurs licences et l'adéquation de son relais et de ses jetons à un jeu [non vérifié].
- **Steam Datagram Relay** : réservé aux partenaires Steam avec le SDK Steamworks ; la version libre de `GameNetworkingSockets` n'accède pas au réseau de relais [source : `https://partner.steamgames.com/doc/features/multiplayer/steamdatagramrelay`] ; enfermement fort [inférence]. **Epic Online Services** : service gratuit avec relais et lobbies ; conditions et licence du SDK non vérifiées [non vérifié].
- Le **taux de réussite du perçage** (on cite « 80 à 90 % ») n'a pas de source sérieuse : à ne pas écrire avant mesure [non vérifié].

**Autorité en pair à pair** [inférence]. Sans serveur qui fait foi, **personne n'arbitre**. (a) Tout le monde simule tout et compare des empreintes (modèle GGRS, déterministe) : on détecte la désynchronisation, **pas qui a triché**. (b) Un pair est l'hôte : c'est un serveur d'écoute, où l'hôte peut tricher et **où sa fuite tue la partie**.

**Migration d'hôte** (un autre joueur reprend). Halo la faisait [source : Edgegap, « Halo: Reach netcode host migration »]. Elle demande un état complet reconstructible chez un client et une élection sûre. **Contradiction entre les deux recherches, résolue** : la première y voit un argument pour DEC-136 (possible par construction si l'état est sérialisable), la seconde la classe « probablement jamais » parce que beaucoup de jeux l'ont abandonnée (non sourcé [non vérifié]). Les deux se concilient : la sérialisabilité de l'état la **rend possible** (utile de toute façon à la reconnexion et au transfert), mais ce n'est **ni un objectif de P9 ni la base** ; option tardive.

**GTA Online** [source faible : agrégateurs et commentaires, Rockstar n'a rien publié] : sessions de 30 joueurs, un **hôte de session** élu fait autorité de fait sur les événements partagés, tandis que les serveurs de Rockstar gèrent identité, progression, persistance et appariement ; migrations d'hôte rapportées comme sources de saccades et de pertes de progression ; les articles sur GTA VI viennent de fuites : **non fiables** [non vérifié]. Leçon [inférence] : le pair à pair à hôte joueur est bon marché mais ne passe pas à l'échelle de la confiance.

**Conclusion** [inférence]. (1) Un **serveur de jeu** n'est pas obligatoire : un joueur peut héberger. (2) Un **service d'annuaire, de signalisation et de relais est inévitable** dès qu'on veut jouer sur Internet sans faire ouvrir de ports ; il ne porte aucune logique de jeu, ne voit pas le contenu (chiffré de bout en bout) et coûte peu, sauf quand il relaie. (3) Le **serveur qui fait foi** est le seul moyen fiable contre la triche ; DEC-136 est cohérent. (4) Une **plateforme tierce** peut tenir lieu de service mais reste un greffon optionnel : le moteur n'en dépend jamais.

**Ce que le moteur fournit** : le serveur d'écoute dans chaque jeu (même binaire) et un **petit service ouvert d'annuaire, de signalisation et de relais en Rust** (MIT ou Apache-2.0) : enregistrer une partie (code court), la lister, remettre des jetons signés, aider au perçage, relayer en dernier recours. Base : `iroh-relay` si sa chaîne passe `cargo deny`, sinon un service à nous sur quinn. Selon DEC-137 il va dans **Trillion3D Server** ; chaque jeu peut l'héberger (un binaire statique) ou utiliser un service que le mainteneur opère. C'est ce qui permet la taille « dans le jeu » : un ami s'y connecte, **par un relais si besoin**.

---

## 11. Plateformes et jeu croisé, consoles sous accord de confidentialité

**Cas d'école, « un GTA ou un Call of Duty ».** Warzone : serveurs **dédiés**, 150 joueurs, parfois ramenés à 140 ou 100 ; les serveurs ont plié quand des dizaines d'adversaires contrôlés par l'ordinateur s'y sont ajoutés ; cadence d'environ 20 Hz (22 selon une source), bien sous les 60 à 128 Hz des petites cartes [source : presse, PC Gamer, TechRadar, GameRanx, Pong ; qualité moyenne]. Anti-triche Ricochet annoncé actif ; détail (pilote noyau et analyse serveur) non confirmé [non vérifié]. [inférence] D'une génération à l'autre : de l'hôte-joueur aux serveurs dédiés, de 16-30 à 100-150 joueurs (donc cadence d'envoi plus basse et pertinence stricte), d'un anti-triche client à client plus serveur, de comptes séparés à des comptes unifiés. Pour nous : cadence de **simulation** (120 Hz) et cadence **d'envoi** (20 à 60 Hz par exemple) sont deux réglages par mode de jeu ; les joueurs contrôlés par l'ordinateur ont un **budget de coût serveur** propre, à mesurer.

**Jeu croisé.**

- **Identité.** Chaque plateforme (PlayStation Network, Xbox, Steam, boutique PC) a ses comptes ; le jeu crée un **compte propre** et y **lie** les comptes de plateforme ; Microsoft impose une authentification sécurisée à la liaison (XR-013) [source : Microsoft Learn].
- **Communication entre réseaux** : Microsoft impose de la restreindre selon les réglages de sécurité du compte (XR-015, XR-045) et encadre l'usage des données (XR-007) ; les jeux PC qui utilisent les services Xbox sont certifiés pour ces fonctions [source : Microsoft Learn]. Sony propose la liaison de compte PlayStation Network dans ses jeux PC sur Steam [source : TweakTown] ; ses règles de certification n'ont pas été trouvées [non vérifié].
- **Amis, invitations, présence** : chaque plateforme veut les siens ; le jeu accepte une invitation de plateforme et publie sa présence [non vérifié : exigence habituelle]. Autres exigences probables : abonnement payant en ligne sur console, contrôle parental, blocage et signalement, perte de connexion, interdiction de contourner la plateforme [non vérifié, à vérifier plateforme par plateforme].
- **Les kits de développement consoles sont sous accord de confidentialité** [non vérifié : pratique connue, aucune source ouverte]. **Aucune ligne qui en dépend n'entre dans le dépôt avant l'accord**, leur documentation ne se recopie pas ; un emplacement privé ignoré par git est prévu pour ces adaptateurs ; tout s'écrit « conçu sans être mesuré », comme Vulkan, D3D12, DLSS, Reflex, DirectStorage et io_uring.

**Ce qu'on peut préparer sans les kits** [inférence] : une **couche d'identité** (identifiant du projet, comptes de plateforme liés en type et identifiant opaque, interface de fournisseur : connexion, amis, invitations, présence, succès, achats, permissions) avec réalisations « local » et PC ; une **couche de permissions** (« peut-il parler à ce joueur d'une autre plateforme ? ») décidée par le serveur ; un protocole indépendant de la plateforme, avec **relais** plutôt que pair à pair ; le chemin **invitation → canal** ; un **anti-triche à deux étages** (côté serveur dans le moteur ; côté client dépendant de la plateforme : le système sur console, un produit tiers sur PC). **Ce qui exige les kits** : connexions, amis, invitations, présence et succès réels de chaque console ; relais des plateformes ; cycle de vie imposé (veille, suspension) ; certification ; boutiques ; abonnements.

Un million de joueurs sur PC et consoles est surtout un problème de **plan de contrôle, de comptes et de certification**, pas de simulation [inférence]. Les interfaces d'identité et de permissions et le protocole sont dans Desktop (P9b) ; les comptes et la présence réels, dans Server.

---

## 12. Tests et preuves

[inférence] sauf mention.

- **Détection de désynchronisation** par empreinte par composant déclaré (§6).
- **Transport simulé à graine fixe** et **horloge simulée** : une panne se rejoue exactement ; un bug
  réseau devient un test qu'on rejoue. Sans transport simulé, la prédiction ne se teste pas en CI.
- **Fuzzing** (génération aléatoire d'entrées hostiles) du décodage des paquets, avec `cargo-fuzz`
  (libFuzzer) ou `proptest` : chaque décodeur est une fonction **pure** `octets → Résultat`, sans panique ni
  allocation non bornée ; règle proposée : **aucun décodeur réseau sans cible de fuzz** ; entrées
  corrompues, tronquées, énormes, dans le désordre ; cibles particulières : le décodage de la table de types
  négociée et des messages d'état complet.
- **Test d'invariance** : 1, 2 et 8 workers donnent la même empreinte ; et **le solo et le serveur donnent
  la même empreinte à entrées égales**.
- **Test de longue durée** (« soak ») : un serveur et une centaine de bots pendant des heures, avec le
  simulateur de conditions ; on surveille la mémoire (aucune croissance), le temps de pas (pas de dérive),
  les désynchronisations (zéro), les fuites de connexions. Il faut le client sans rendu.
- **Zéro allocation** dans la boucle de prédiction (règle du dépôt), tampons préalloués, prouvé par test.
- **Bancs** : ceux de P9 (`bench/reseau-serveur`, `bench/latence`), complétés par le coût du retour en
  arrière (temps de resimulation par pas rejoué, mémoire de l'anneau, à 12 et 24 pas), et ceux de P9b
  (`bench/serveurs-simulation` : joueurs par canal, canaux par processus, coût par joueur, passage d'un
  canal à l'autre sans perte d'état). Tout chiffre publié vient d'un banc, avec machine, commande et
  commit ; ceux de cette étude sont des hypothèses.
- **Contrôles de CI** : graphe de crates du serveur sans rendu ; image du serveur construite ;
  compatibilité du protocole avec la version précédente ; `cargo deny` sur toute la chaîne réseau.

---

## 13. Ce que les designs de P1 doivent prévoir, design par design

Tout ce qui suit est une **inférence**. Les deux recherches n'ont relu que par extraits `ecs.md` (§2, §3.13, §3.14), `frame.md` et `commandes.md` (§3.5.2, §3.8.3), et par mots-clés les autres : chaque point est à confronter au design, certains sont peut-être déjà couverts [non vérifié].

**`core.md`.** Le bouclage local, l'autorité, la photo du monde et les commandes datées sont du **socle**, seul `t3dd_net` est un module optionnel (DEC-101) ; rôle de lancement (`solo`, `listen`, `dedicated`, `client`, `bot`) dans les profils d'hôte ; `math.deterministic` : écrire ce qu'il garantit (`libm`, pas de FMA implicite, NaN canonisés) et ce qu'il ne garantit pas (l'ordre d'une réduction parallèle) ; mode sans tête (sans rendu, fenêtre, audio ni GPU) ; journal et télémétrie sans fenêtre ; arrêt propre (`core.shutdown`) ; rien d'unique ni de global (plusieurs mondes par processus).

**`commandes.md`.** Enveloppe d'une commande de jeu (§3.5.2, où `applied_at_tick` et `track` existent) : `target_tick` (pas visé), `player` (**posé par la porte**, jamais par l'appelant), `seq` (anti-rejeu), `origin` (`local`, `network`, `bot`, `replay`), `confirmed`, option de décalage sous-pas, **même en solo**. Classer les commandes : *simulation* (rejouable), *hors simulation* (éditeur, administration), *client seul* ; seules les premières traversent le réseau, par **liste blanche**, chacune avec droit et limite de débit déclarés. Même porte à l'arrivée (schéma, bornes, droits, quota) ; réponse à **code stable**. Idempotence par (joueur, séquence). Une commande prédite puis refusée est défaite par le retour en arrière du monde, **pas** par `history.undo` (§3.7). Le journal enregistre aussi `player` et `target_tick` ; identifiant stable de commande par type ; espaces `server.*` et `session.*`.

**`ordonnanceur.md`.** Travaux réseau **hors de la frame**, file bornée sans verrou entre le thread de transport et la boucle, avec réveil (comme `OutboundWaker` de `t3dd_link`) ; tâche par destinataire pour « quoi envoyer à qui » (D2) ; ordre indépendant du nombre de workers pour tout système déterministe ; classe d'urgence pour le retour en arrière (`Frame` / `Urgent`).

**`ecs.md`.** Photo et restauration du monde prédit (du type `checkpoint_begin`, `checkpoint_end`, `restore(tick)`, `discard_before(tick)`), drapeau `rollback`, anneau préalloué réglable (`net.rollback.window_ticks`), coût proportionnel aux lignes marquées, sans allocation, **banc dédié** ; anneau d'historique de positions et lecture « à l'instant T » ; trois modes par composant ; fenêtre du journal de structure au moins égale à celle du retour, handles détruits non réutilisés dans la fenêtre, journal de structure défaisable ; **application d'un pas tout ou rien** décrite comme une transaction ; crochet de refus d'écriture hors autorité (table `Authority`, sans coût s'il n'y a qu'une machine) ; identifiants **provisoires** pour entités prédites, identité allouée par le serveur pour les entités créées en jeu ; `fingerprint(filter)` à hachage stable entre machines ; ordre d'itération défini, test 1, 2 et 8 workers, **générateur aléatoire dans le monde** ; entité sérialisable en entier ; coût de la marque de changement mesuré sous resimulation.

**`frame.md`.** Un pas de simulation **appelable en rafale** et sans effet extérieur (audio, rendu, entrées-sorties), tout effet extérieur différé et marqué par pas (un son rejoué 12 fois est un bug classique) ; pas absolu monotone, `TickIndex` existant, plus correspondance pas client / pas serveur ; jamais d'horloge murale dans la simulation ; solo = deux pistes locales, retard nul réglable ; nœud « reprise » qui restaure au pas N puis réarme n fois le graphe, avec budget de frame, profondeur maximale et saut vers l'état serveur au-delà ; horloge ajustable de quelques pour cent ; tampon d'entrées par joueur ; `frame.role` ; périmètre du « rejeu exact » (même binaire, même plateforme) ; interpolation d'affichage à la sortie ; mesures `frame.*` (durée d'un pas, retard de pas).

**`reglages.md`.** Espace `net.*` déclaré dès maintenant : `net.role`, `net.rollback.window_ticks`, `net.input.delay_ticks`, `net.send.rate_hz` (cadence d'envoi distincte de celle de simulation), `net.bandwidth.budget_bps`, `net.simulate.latency_ms / jitter_ms / loss_pct / seed`, `net.rate_limit.*`, `net.interest.*`, `net.quantize.*`, `net.sync.check_every_ticks`, plus profondeur de retour, budget de resimulation, seuil et durée du lissage, tampon d'entrées, plafond d'entrées par seconde, fenêtre de rembobinage, entrées redondantes, taille de paquet, délai de grâce, graine déterministe. Trois classes : **`server_authoritative`** (imposé par le serveur, recopié à la connexion), **`must_match`** (identique partout, comparé à la connexion, sinon refus), **`secret`** (ni journal ni export).

**`scene.md`.** Identités du niveau dérivées du `StableId`, identiques sans échange ; modèles (prefabs) dont l'écart sert de **baseline réseau** ; chargement identique chez client et serveur, version ou empreinte de scène vérifiée à la connexion ; cellules et zones comme données ; **une seule écriture d'état complet** pour la sauvegarde, le client qui arrive et le transfert, en flux sans bloquer la frame ; hors scène : état de prédiction et identifiants provisoires.

---

## 14. Ce qui revient à P9, à P9b et à Trillion3D Server

**P9** (`reseau.md`, `t3dd_net`, `t3dd_replication`) [inférence] : l'interface de transport et ses **quatre réalisations** (bouclage, QUIC natif par quinn options coupées, WebTransport, WebSocket) ; canaux, paquets d'environ 1200 octets, budget, priorité, écart, quantification ; **vérification** des jetons, limite d'amplification, plafonds de connexions ; négociation de version ; prédiction, réconciliation et retour en arrière sur la photo de P1 ; synchronisation du temps ; simulateur de conditions et empreintes (`net.desync`) ; bancs (coût par connexion et par entité, bande passante avec et sans écart, retour en arrière) ; **`cargo deny` sur toute la chaîne avant de figer le transport** ; `examples/p9-reseau` (un serveur, deux clients sans fenêtre, un client web si l'export le permet).

**P9b** (`serveurs.md` avec `reseau.md`) [source : brief ; détail : inférence] : le programme serveur de simulation (profil sans rendu, rôle `dedicated`, démarrage, arrêt, mise à jour, surveillance) ; le canal (capacité, canaux par processus et par machine, coût par joueur, cycle de vie, drainage) ; passage d'un canal à l'autre, reconnexion, spectateurs, rejeux ; le **protocole commun** (§9.5) ; la sécurité (§7.8) ; l'identité et le lien aux comptes de plateforme par interfaces (§11) ; client sans rendu, tests de charge et d'endurance, test local avec mauvais réseau ; ce qu'il faut au moins comme infrastructure et ce que le pair à pair permet (§10) ; `bench/serveurs-simulation`, `examples/p9b-serveurs`.

**Autres chantiers de Desktop** : **P5** (état de la physique sauvable, Jolt, déterminisme) ; **P6** (intérêt par zones, transferts entre serveurs de zones) ; **P7** (interface de jeu : autorité, droits, prédiction invisible, jamais de test « en réseau ou non ») ; **P8 et P8b** (serveur local et « jouer à deux » depuis l'éditeur, panneau réseau, client web vers serveur natif).

**Trillion3D Server** [source : DEC-137 ; détail : inférence] : annuaire et passerelle, jetons de connexion et de transfert, appariement, présence, comptes, persistance, relais et signalisation, déploiement, orchestration, mises à jour par vagues, observabilité de la flotte, module qui **génère** la base de services, réalisations des interfaces de plateforme, commandes de flotte ; deux faces par service. Il importe `t3dd_wire`.

---

## 15. Ce qui n'est pas vérifié

- **Licences de toute la chaîne** de dépendances (ni `cargo deny` ni cargo n'étaient permis). **À contrôler avec `cargo deny`** : quinn sans options par défaut, rustls, `ring`, wtransport, iroh et `iroh-relay`, s2n-quic, str0m, `fixed`, `libm`, le runtime asynchrone (tokio ou smol). La dépendance de quinn sous CDLA n'a pas été identifiée.
- **Présentations GDC** (Overwatch 2017, Halo Reach 2011, Rocket League 2018, déterminisme inter-plateformes 2024) : payantes ou fermées ; résumés tiers ou mémoire. Tous les chiffres d'Overwatch et de Halo viennent de ces résumés. Mémoire aussi : 120 Hz et resimulation de Rocket League, fenêtre de 200 ms de Valve, « 7 à 8 images » du rollback ; sub-tick de CS2 : presse seulement ; chiffres finaux de compression de Gaffer : non relus.
- **Autres moteurs et services** : SpacetimeDB, Hadean, Roblox, Albion, New World, Nakama, Hathora, Photon : mémoire, aucun chiffre sourcé ; SpatialOS : presse seulement ; Star Citizen : 500 joueurs par fragment d'une seule source secondaire ; **UE6** : aucune source technique ; Unreal 5.8 (« Network Prediction », « Mover », physique réseau) : à confirmer par `docs/specs/reseau.md`.
- **Grande échelle** : aucun chiffre fiable de coût ni de joueurs par serveur ; chiffres EVE contradictoires ; Fortnite hors pic de 3,4 millions : non vérifié ; test Pragma non lu.
- **GTA Online et Warzone** : aucune source officielle ; cadence de 20 Hz et tailles de lobby de presse ; Ricochet, règles de certification de Sony, exigences console et accord de confidentialité : non vérifiés.
- **Réseau** : taux de réussite du perçage de NAT ; numéros de RFC (8445, 8489, 8656, 8899, 9221) et paragraphes de la RFC 9000 cités de mémoire ; fenêtre de rejeu de netcode, API de GGRS, structures de lightyear ; conditions d'Epic Online Services, licence du SDK Steamworks ; état de la migration d'hôte dans l'industrie ; si Jolt expose assez d'état pour un retour en arrière.
- **Chiffres de calcul** (coût par pas à 120 Hz, anneau, dimensionnement à un million) : des hypothèses, pas des mesures.
- **Designs de P1, `docs/references/trillion3d-export-web.md` et `docs/specs/reseau.md`** : relus par extraits ou mots-clés ; certaines exigences du §13 sont peut-être déjà couvertes.
