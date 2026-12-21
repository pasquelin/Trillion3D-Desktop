# Étude : le multijoueur par défaut, du réseau de jeu aux serveurs à grande échelle — partie 1/3
Index : [etude-multijoueur.md](002-etudes-etude-multijoueur.md)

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

**DEC-137.** Deux projets. **Trillion3D Desktop** (ce dépôt) garde le **serveur de simulation** (le moteur sans fenêtre, même logique de jeu que le solo, extractible et déployable à part) et le **protocole commun** avec ses interfaces. **Trillion3D Server** (dépôt séparé) porte les **services en ligne** : annuaire et service des canaux, appariement, présence, comptes, sauvegarde côté serveur, déploiement et orchestration ; un module y génère une base de services en Rust que le projet possède et modifie, chaque service ayant une interface écrite et remplaçable par un service du marché. Échelle visée : de l'ordre de 1 000 000 de joueurs simultanés, en canaux sur de nombreuses machines, jamais dans un seul processus ; PC et consoles en jeu croisé. **P9** conçoit côté Desktop le serveur de simulation, son extraction et le protocole, avec `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` de P9.

**Trois tailles d'un même serveur** (brief P9) : même programme, même logique, seule la configuration change, jamais le code.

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
- **L'app de référence, en comparaison.** Son système historique compare chaque objet à une copie d'ombre à chaque passage (coûteux à grande échelle) ; son système optionnel Iris garde une copie quantifiée et attend que le jeu signale ses changements [source : documentation de l'app de référence « Introduction to Iris », « Components of Iris », « Migrate to Iris »]. Le solo n'y a pas de prédiction : deux mondes [non vérifié : de mémoire ; à confirmer par `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md`]. Nos marques de changement par ligne (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13) jouent déjà le rôle du signalement, et le solo passe par le même chemin que le multijoueur.

**Notre choix** [inférence, cohérente avec DEC-136] : serveur qui fait foi + prédiction du joueur local + interpolation des autres. Le solo en est le cas à latence nulle : la prédiction se confirme à chaque pas et ne revient jamais en arrière. Le déterminisme optionnel ouvre en plus lockstep et rollback aux projets qui le choisissent, sans que le défaut en dépende.

---

## 3. Prédiction, correction, retour en arrière

### 3.1 Ce qu'on prédit

Les meilleurs prédisent **le joueur local** (mouvement, tir avec effets immédiats, capacités) et interpolent le reste. Les conséquences irréversibles (mort, dégâts, gain d'objet) sont **confirmées par le serveur** : un effet provisoire, jamais l'annonce de la mort. Unity permet de choisir par fantôme s'il est prédit [source : doc Netcode for Entities]. Piège : prédire trop explose le coût de rejeu, trop peu rend le jeu mou ; l'effet d'une chose prédite sur une chose non prédite (pousser une caisse) est la grande source de bugs.

[inférence] Chaque composant déclare un **mode** dans la réflexion de l'ECS, qui étend le drapeau `replicated` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13, §3.14) : *local seulement*, *autoritaire répliqué*, *prédit* (copie resimulable). Un composant prédit est plat et copiable (ni `Rc` ni `Arc`).

### 3.2 Photographier à bas coût

| Méthode | Principe | Verdict [inférence] |
|---|---|---|
| copie complète | cloner toutes les colonnes à chaque pas | inacceptable à 120 Hz sur un grand monde |
| **marques de changement** | ne garder, par pas, que les lignes marquées changées, avec leur ancienne valeur | **la bonne voie** : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6 a déjà des marques de ligne ; un seul mécanisme (D12) |
| journal d'annulation | écrire chaque modification dans un journal inverse | à éviter sur le chemin chaud |

**Contradiction entre les deux recherches, résolue.** La première proposait une photo « par copie de colonnes » des composants prédits, la seconde une liste (colonne, ligne, ancienne valeur) de ce qui a changé pendant le pas. Elles s'accordent sur l'essentiel : ne photographier que les composants marqués prédits, dans un anneau préalloué, sans allocation au régime établi. La seconde est retenue, parce qu'elle réutilise les marques déjà prévues et coûte comme ce qui change ; la copie de colonnes reste le repli pour une colonne qui change presque entièrement à chaque pas. Un banc de P1 tranche (cible : capture et restauration d'un joueur et de son voisinage bien sous un pas, quelques dizaines de µs ; ce n'est pas une mesure).

Forme proposée [inférence] : un **anneau borné** (profondeur maximale de retour, réglage) de tampons préalloués ; restaurer au pas N défait les pas du plus récent au plus ancien. Créations et destructions passent par le **journal de structure** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13, `ecs.log.retained_ticks`) : sa fenêtre couvre aussi celle du retour, et les identifiants d'entités détruites ne sont pas réutilisés pendant cette fenêtre.

### 3.3 Combien de pas à rejouer

Pas rejoués = latence / 8,33 ms : environ **12 pas** pour 100 ms d'aller-retour, **24** pour 200 ms [calcul] ; 15 à 20 avec marge pour 100 ms [inférence]. Si un pas complet du monde coûte 2 ms, 20 pas coûtent 40 ms : inacceptable. Trois leviers [inférence] : **ne rejouer que le prédit** ; **plafonner la profondeur** (réglage), au-delà saut direct à l'état du serveur ; **ne corriger qu'en cas d'écart** au-delà d'une tolérance. Un anneau de 64 pas pour 2 000 entités prédites à 64 octets changés par pas pèse environ 8 Mo [calcul]. Ne pas rejouer à une cadence plus basse chez le client : cela change les résultats. Le banc de P9 mesure tout cela.

### 3.4 Compensation de latence (tirs)

Sur l'écran du tireur, la cible est là où elle était il y a environ 100 ms. Le serveur **rembobine** les positions des cibles à l'instant que le tireur voyait, teste le tir, puis revient au présent ; il garde un historique de positions et de boîtes de collision sur quelques centaines de ms [non vérifié : Yahn Bernier, Valve, GDC 2001, « Latency Compensating Methods… »]. Limite assumée, « favoriser le tireur » : une cible mise à couvert peut être touchée. La fenêtre maximale de rembobinage est un réglage (Valve : de l'ordre de 200 ms, de mémoire [non vérifié]). P1 livre [inférence] un historique de positions par pas (anneau borné) lisible par le serveur, et un moyen de poser le monde « à l'instant T » en lecture seule, sans toucher à l'état courant.

Le **sub-tick** de CS2 (l'entrée porte une heure plus fine que le pas) [non vérifié : presse seulement] suggère un champ optionnel de décalage fractionnaire dans la commande.

### 3.5 Lisser les corrections, entités provisoires

Une correction brute **téléporte**. Les meilleurs séparent l'**état simulé** (corrigé tout de suite) de l'**état affiché**, qui le rejoint en quelques images ; au-delà d'un seuil, saut direct [non vérifié : pratique courante, aucun chiffre]. [inférence] L'affichage lit une copie de rendu distincte ; seuils et durée sont des réglages. Une entité créée par la prédiction (un projectile) porte une identité **provisoire** que le serveur remplace sans clignotement, par une règle de correspondance (pas de création, numéro d'entrée).

### 3.6 Ce qui reste hors du retour en arrière

[inférence] Tout ce qui n'influence pas la logique vue des autres machines reste hors de la photo : **son** (déclenché par un événement confirmé ; un son prédit s'estompe s'il était faux), particules, interface, caméra, animation de pose, entrées matérielles brutes (on rejoue les **commandes**), ressources GPU. Un drapeau de composant `rollback` : rien n'est photographié sans lui (un sixième consommateur de la description statique de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14).

### 3.7 Physique

La difficulté majeure [inférence] : le brief de P9 dit que le retour en arrière dépend du déterminisme de la physique (Jolt, P5). Rejouer la physique veut dire sauver et restaurer son état interne (corps, contacts). Si Jolt, par sa liaison Rust, en expose assez : **personne ne l'a vérifié** [non vérifié]. À établir dans `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` avant de promettre.

---

## 4. Temps et entrées

Le client doit envoyer ses entrées assez tôt pour qu'elles **arrivent avant** que le serveur simule le pas concerné. Pratique commune (mécanique Source et Quake ; « command frames » d'Overwatch évoqués dans les résumés) [non vérifié] :

- **Pas numérotés, client en avance** : il simule le pas N alors que le serveur en est à N moins (latence / pas) ; ses entrées portent « pour le pas N ».
- **Retour du serveur** (« trop tard, trop tôt de x pas ») ; le client accélère ou ralentit son horloge de quelques pour cent.
- **Tampon de gigue** : une à trois entrées d'avance par client, taille adaptative.
- **Entrée manquante** : le serveur répète la dernière connue et corrige à l'arrivée. **Entrées redondantes** : chaque paquet répète les N dernières.
- **Horloge de vérité** : celle du serveur, suivie par mesures d'aller-retour filtrées.

**Sécurité** : accepter n'importe quelle vitesse d'horloge permet le « speed hack » ; le serveur **plafonne les entrées consommées par seconde** par client.

[inférence] À prévoir dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : numéro de pas absolu et monotone ; temps simulé séparé du temps affiché ; accumulateur de pas fixes avec plafond de rattrapage (éviter la « spirale de la mort », où le retard crée plus de pas à rejouer) ; durée de pas légèrement ajustable pour un client ; tampon d'entrées par joueur ; réglages (tampon mini et maxi, plafond d'entrées par seconde, avance cible).

---

## 5. Réplication, pertinence, compression

### 5.1 Pertinence et priorité

Un client n'a pas besoin de tout le monde : on lui envoie ce qui est **pertinent** et on dose les envois selon la **priorité**. C'est aussi une défense contre le « wall hack » : un ennemi non envoyé ne peut pas être lu ; plus la pertinence est étroite, plus c'est sûr, mais l'apparition tardive se voit, d'où une marge [inférence].

- **Grille spatiale** : le coût suit le voisinage, pas le monde [non vérifié : pratique].
- **Accumulateur de priorité** : par client, la priorité d'une entité augmente à chaque pas où elle n'est pas envoyée ; à chaque paquet on envoie les plus hautes jusqu'au **budget d'octets** du client, puis on les remet à zéro [source : Halo, priorité par objet et par client ; Tribes 1998 de mémoire ; Unity, `NetworkStreamSnapshotTargetSize`, docs Unity 1.0]. Fréquence variable : l'entité immobile est renvoyée rarement [source : docs Unity 1.6]. Si le réseau se dégrade, on réduit le budget sans affamer les hautes priorités [source : Wolfire sur Halo].
- Chiffres publiés, Halo Reach, partie à 16 : environ 250 kbit/s de montée au minimum pour l'hôte, 675 au maximum, 45 au plus vers un client (sens incertain) [non vérifié : page UCL]. Baisse de plus de 80 % de bande passante de Halo 3 à Reach grâce à un profileur [non vérifié : Edgegap].

[inférence] Le coût suit le nombre d'entités **pertinentes pour un client** (quelques centaines) : 100 clients × 500 entités font 50 000 évaluations par pas, tenables en colonnes avec pertinence par cellule. À prévoir : index spatial maintenu par les marques de changement ; priorité par (client, entité) en table creuse ; budget d'octets par client ; pertinence extensible par un module.

### 5.2 Compression

Quatre leviers [source : Gaffer on Games, « Snapshot Compression » ; Unity, « Data compression »] : (1) **quantification** (une position en entier de 16 à 20 bits dans un intervalle connu ; une rotation en 30 à 40 bits par « les trois plus petites composantes ») ; (2) **écart contre une référence acquittée** (accusés de réception ; état complet si la référence est trop vieille) ; (3) **compactage en bits** et codage entropique ; (4) **valeurs de base** : l'état par défaut d'un modèle est connu des deux côtés, et l'identité d'une entité de niveau dérive de son `StableId`, sans échange [source : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`]. L'exemple de Gaffer (900 cubes) tombe de 25 à 36 Ko à beaucoup moins ; ses deux articles donnent des chiffres de départ discordants et le résultat final n'a pas été relu [non vérifié].

Pour descendre très bas [inférence] : sous-ensemble déclaré, bornes réglables par champ, n'envoyer que ce qui change, prédire côté client ce que le serveur ne doit pas renvoyer (une balle en ligne droite = origine + direction), événements plutôt qu'états pour le cosmétique.

**Piège** : **la quantification doit être la même pour la prédiction**, sinon les désaccords sont permanents ; le serveur simule avec la valeur quantifiée [source : doc Unity 1.3 ; règle : inférence]. Positions canoniques en `f64`, format de fil en entier relatif à une cellule, **table de formats de fil dérivée de la réflexion et générée**, jamais écrite à la main [inférence].

### 5.3 Reconnexion, spectateurs, persistance, bots

[inférence] **Reconnexion** : le serveur garde l'entité un délai de grâce réglable ; au retour, **état complet** (prévu par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13), par morceaux et **par priorité**, pendant que les écarts s'accumulent ; identité de session par jeton. **Spectateur** : client sans droit d'écriture. **Rejeu** : l'état initial plus les commandes datées (journal existant, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.8.3), mais cela ne redonne le même monde que si la simulation est déterministe ; par défaut, enregistrer **le flux des écarts envoyés à un spectateur**, qui rejoue à l'identique sans déterminisme. **Persistance** : le serveur seul écrit la sauvegarde, à une frontière de pas, sans bloquer la frame (tâche de fond à partir d'une photo). **Bots** : DEC-132 fait de toute action une commande ; un bot est un client sans écran, sans rien de plus à construire si l'enveloppe porte joueur et pas visé ; utile aux tests de charge. **Voix** : option, hors du chemin de jeu (Opus, BSD-3-Clause, liaisons Rust contenant du C : à étudier [non vérifié]) ; priorité basse, module `voice` (DEC-101).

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
  mathématiques en Rust pur, identiques partout ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` la retient déjà comme option [source].

**Quand cela vaut la peine** [inférence] : jeux de stratégie à milliers d'unités, jeux de combat,
rejeu exact pour prouver un bug, validation de l'état sans le renvoyer, pair à pair sans arbitre
(§10). **Pas nécessaire** pour serveur + prédiction : si le client dévie un peu, la correction le
ramène. En revanche, un **déterminisme « même machine, même binaire »** est bon marché et très
utile : il rend les tests de non-régression et la détection de désynchronisation interprétables.
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` vise un « rejeu exact » : il faut préciser son périmètre (même binaire, même plateforme)
pour ne pas promettre trop.

**Stratégie en trois niveaux** [inférence].

1. **Défaut (DEC-136)** : flottants ordinaires, serveur qui fait foi, aucun besoin d'égalité de bits.
2. **Option `math.deterministic`** : `libm` pour les transcendantes, pas de FMA implicite, ordre de
   réduction indépendant du nombre de workers (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13 parle déjà d'ordre de parcours
   déterministe), pas de lecture des bits de NaN, NaN canonisés avant tout hachage.
3. **Physique** : traitée à part (§3.7).

L'option doit être **autorisée sans être payée** dès P1 : ordre d'itération défini ; aucune
dépendance au nombre de threads (le design de l'ECS a un test d'invariance, DEC-105 ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
dit « le même monde quel que soit le nombre de workers », à **tester** sur x86, ARM et wasm, avec une
CI qui compare les empreintes) ; pas de `HashMap` à graine aléatoire dans la simulation ;
générateur aléatoire **dans le monde** (graine par monde, sérialisée), jamais global ; aucune
horloge système dans la simulation. Chaque système déclare s'il est « déterministe ».

**Empreintes d'état et désynchronisation.** Chaque machine calcule une **empreinte** (hachage) d'un
sous-ensemble de composants à un pas donné (tous les N pas, réglable) et la compare. Avec un serveur
qui fait foi, la désynchronisation se corrige d'office par les instantanés, mais l'empreinte reste
précieuse en test et pour les bugs de prédiction [non vérifié : pratique en lockstep, Quantum].
Notre ECS a déjà une empreinte identique avec deux tailles de bloc (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §1) : on la réutilise.
[inférence] Empreinte **par composant déclaré prédit ou répliqué**, pas du monde entier, calculée
en tâche de fond, avec un hachage stable entre machines (octets canoniques) ; une divergence produit
un événement `net.desync` avec les composants et entités en cause et, en développement, une photo
avant et après.

---

