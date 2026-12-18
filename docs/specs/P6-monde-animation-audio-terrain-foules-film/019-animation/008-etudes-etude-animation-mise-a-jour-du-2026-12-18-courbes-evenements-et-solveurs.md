# Étude R&D : animation (évaluation, mélange, motion matching, cinématique inverse, visages, déformation, foules) — partie 6/6
Index : [etude-animation.md](002-etudes-etude-animation.md)

## 16. Courbes et événements d'animation : Q-7 et Q-8 (2026-12-18, DEC-335)

> Le mainteneur demande **le meilleur choix prouvé** et : « fait-on mieux qu'Unreal ? ». Pour
> chaque question : au moins trois options, preuves publiées (lien, date, chiffre, matériel), ce que
> fait Unreal, puis une recommandation. **[source]**, **[inférence]**, **[non vérifié]** comme avant.
> Ce que fait Unreal vient de la lecture de son source (spec `001-etude-reference.md`, §6, §10, §11,
> §18) : rien n'en est repris.

### 16.1 Ce que fait Unreal

| Sujet | Ce qu'il fait | Défaut relevé |
|---|---|---|
| **Courbes** | Clés **par nom** ; à chaque mélange, **fusion de tableaux triés** ; le visage lit ses contrôles par nom, et un cache d'index (éteint par défaut) « n'est sûr que si l'ordre et le nombre des courbes ne changent jamais » ; les poids de morphs sont un tableau dense de **tous** les morphs, remis à zéro à chaque évaluation | ANI-F6, ANI-F10, ANI-F20, CL-22 : coût proportionnel au nombre de courbes à chaque mélange |
| **Événements (notifies)** | **Objets à rappels virtuels** qui « peuvent tout faire, même détruire le composant », distribués sur le thread de jeu après la finalisation ; états de notification avec début et fin ; points de branchement pour garantir le tir | ANI-F13, CL-7 : réentrance, pas d'ordre garanti entre graphe et montages, pas de parallélisme |
| **Perte d'événements** | Un notify est tiré si la position précédente est avant son temps et la courante après ; **un maillage non rendu peut ne pas ticker** et ne tire rien ; à vitesse très élevée ou très basse, double tir ou tir manqué ; sur un serveur, une file de notifies peut être vidée par un second mouvement avant la distribution | forum de l'app de référence, 2018-03-19 (file vidée) ; billet Bugnet, 2026-04-18 (taux de lecture, maillage non rendu, point de branchement) **[source secondaire pour 2026]** |
| **Direction prise** | L'équipe du réseau prédictif écrit (2025-05-21) qu'elle « regarde un système de **file de messages** pour diffuser les événements de simulation sur le thread de jeu après les pas de simulation » | forum de l'app de référence, réponse du 2025-05-21 |

### 16.2 Q-7 : la représentation des courbes

**Options comparées.**

| Option | Qui | Preuve publiée | Coût et limites |
|---|---|---|---|
| **A. Nom de texte, fusion à chaque mélange** | Unreal ; Godot (pistes par chemin de nœud, valeur par nom) | Godot : le hachage des pistes se calcule par concaténation de textes ; une optimisation fusionnée le 2025-10-27 (dépôt Godot, PR 110400) montre que ce coût compte | Simple pour les outils ; coût par courbe et par mélange ; erreurs de nom au runtime |
| **B. Identifiant entier calculé du nom** | Unity (CRC32, « valide entre sessions, utilisable en réseau », doc 6.4) ; Rukhanka (hachage de 32 bits pour le nom des événements) | Unity : « n'adressez jamais par nom ; les méthodes par texte hachent puis appellent la version entière » (manuel 2022.1, 2022-11-18) | Un entier de 32 bits : **collision possible** : pour 10 000 noms, probabilité d'au moins une collision d'environ **1,2 %** (calcul : 1 − e^(−N²/2³³)) **[inférence]** ; le mélange cherche encore l'identifiant |
| **C. Position dense par squelette, cuite** | ozz-animation (pistes « canaux utilisateur » à indice) ; ACL (pistes scalaires à indice, 2.x) | ozz : pistes en tampons séparés pour l'accès au cache ; l'échantillonneur et le déclencheur lisent les rapports d'abord (documentation d'ozz) | **Aucune recherche** au runtime : le mélange additionne des tableaux de même longueur ; il faut un **cuiseur** et une table nom-identifiant pour les outils |
| **D. Tout en texte, avec cache d'indices** | cache de visage d'Unreal (CL-22) | fragile si l'ordre change | rejeté |

**Recommandation (R-C).** Trois niveaux d'identité **[inférence appuyée sur A à C]** :
1. **Nom** (texte) : seulement dans les outils et le débogage.
2. **`CurveId` de 32 bits**, hachage stable du nom, **unique par projet, vérifié au cuisson** (la
   collision est une erreur de cuisson, pas un bogue en jeu) ; calculé **à la compilation** par une
   fonction constante, pour le code de jeu et le réseau.
3. **Position dense de 16 bits par squelette** (« slot »), attribuée au cuiseur pour les seules
   courbes que ce squelette utilise ; les clips sont remappés vers les slots au chargement ; le
   mélange additionne des tableaux de slots en SIMD avec un masque « présent » ; une courbe absente
   vaut sa valeur par défaut. Les courbes se compressent comme des **pistes scalaires** dans le même
   codec que les os (T-ANI-1).
Les contrôles de visage et les poids de morphs sont des slots, avec un ensemble creux des valeurs non
nulles (EX-14). Une courbe lue par nom depuis un script passe par la table nom-identifiant des
outils, jamais sur le chemin chaud.

**Fait-on mieux qu'Unreal ?** **Oui sur le papier, non prouvé :** pas de fusion par nom, pas de
tableau dense de tous les morphs. **Aucun chiffre publié** ne mesure la fusion d'Unreal ; le banc
`prep-anim-courbes` (16.4) la mesure contre un mélange à nom que nous écrivons (pas son code). **Parité**
sur l'ergonomie : les outils parlent en noms.

### 16.3 Q-8 : les événements (pas, sons, déclencheurs)

**Options comparées.**

| Option | Qui | Preuve publiée | Forces | Faiblesses |
|---|---|---|---|---|
| **A. Objet à rappel (notify)** | Unreal ; Unity (« appelle une fonction comme `SendMessage` », doc 6.5) ; Godot (piste d'appel de méthode par nom, **différée par défaut pour éviter** les suppressions en cours, doc 4.5) | `SendMessage` : « **de l'ordre de 1 000 fois plus lent** qu'un appel direct » (Microsoft Learn, 2025-11-24, sur Unity) ; Unreal : tirs manqués ou doubles (14.1) | Facile à poser | Réentrance ; texte ; hors parallèle ; **tir manqué** quand le pas saute |
| **B. Message typé dans une file** | Bevy 0.15 (2024-11-29) : événement de type quelconque tiré à une date du clip, ou à un os ; Rukhanka : tampon d'événements `nameHash` de 32 bits + un flottant + un entier + un hachage de texte, rafraîchi à chaque mise à jour | Bevy : l'événement n'est plus lié à une fonction ; Rukhanka : « les événements de clip sont des données, pas des appels » | Pas de rappel ; ordre contrôlable ; parallélisable | Bevy : un événement **n'est pas tiré** pour des animations pilotées image par image (issue #21122, 2025-09-18) ; la file ne dit pas *entre* deux pas |
| **C. Détection de front sur une piste** | ozz-animation : `TrackTriggeringJob` | « considère ce qui se passe **entre deux échantillons**, pas seulement le point échantillonné » ; **ne manque jamais** d'événement, quel que soit le taux d'images ; gère les boucles et le sens inverse ; l'instant exact du front est connu | **Indépendant du taux** ; exact | Piste flottante à seuil : mal adapté aux événements à charge utile |
| **D. Fenêtres cuites par pas fixe, lues comme fonction pure** | plugin tiers de retour en arrière pour Unreal (« Rollback Core Pro ») : table par image au pas fixe du projet (fenêtres de coup, annulation) ; Syncplay (RUN.game) : événements `{image, id}` ; Photon Quantum 3 : animateur déterministe « seulement pour le combat et le sport » car il coûte | Quantum (2025-04-16) : événements hors de l'état, à dédoublonner au retour en arrière ; Syncplay : « un retour en arrière **réémet** les événements : dédoublonner côté présentation » avec une clé (module, source, événement, image, ordinal) | Exact sur toutes les machines ; sûr au retour en arrière | Réservé à la **classe A** ; coût de l'état |
| **E. Notify d'évaluation dans le nouveau cadre** | Unreal (UAF, « Evaluation Notifies ») | plugin cité dans les dépendances de la page UAF Pose Search 5.8 ; **contenu non lu** | — | **[non vérifié]** |

**Recommandation (R-E).** Une seule voie, **B alimentée par C, doublée par D pour la classe A**
**[inférence appuyée sur les preuves ci-dessus]** :
1. **Cuisson** : chaque événement a un `EventId` de 32 bits (même règle que `CurveId`), un type
   (instant, fenêtre début-fin, seuil de poids), un masque de niveaux de détail et un seuil de poids de
   mélange minimal.
2. **Émission** : pour chaque lecteur de clip, on émet tous les événements de l'intervalle
   **(t précédent, t courant]** en **pas entiers** (cadence rationnelle, DEC-181) ; un pas sauté ne
   perd rien ; boucles et sens inverse (miroir) sont traités ; la phase exacte est jointe.
3. **Forme** : enregistrement de taille fixe, de l'ordre de 24 octets : pas, identifiant, personnage,
   lecteur, phase sur 16 bits, charge de 8 octets ; **triés** par (pas, personnage, identifiant) donc
   **déterministes** ; produits en parallèle par morceau, fusionnés **à un seul point de synchronisation**
   après la finalisation (EX-10). **Aucun rappel ne modifie l'animation en cours de tick** ; supprimer
   un personnage est une commande appliquée au point suivant (CL-7).
4. **Classe A** (DEC-180, DEC-136) : les fenêtres de coup, d'annulation et d'invulnérabilité sont une
   **table par pas** consultée comme fonction pure de (clip, pas) ; aucun message à rejouer.
5. **Classe B** (pas sonores, effets) : messages avec clé de dédoublonnage (source, identifiant, pas,
   ordinal) pour qu'un retour en arrière ne rejoue pas l'effet.

**Fait-on mieux qu'Unreal ?** **Oui sur quatre points mesurables :** (a) **zéro événement perdu** quel
que soit le taux, le niveau de détail ou la visibilité (le banc balaie 0,1 à 8 fois la vitesse de
lecture) ; (b) **ordre total déterministe** ; (c) **parallèle** et sans appel virtuel ; (d) **sans texte**
sur le chemin chaud. **Parité :** la pose des événements dans l'éditeur (ligne de temps) ; **coût
nouveau :** une table cuite par pas pour la classe A.

### 16.4 Bancs de la section 16

| Banc | Mesure |
|---|---|
| `prep-anim-courbes` | ns par mélange à 8, 64, 800 courbes et 2, 4, 8 entrées : tableaux denses contre fusion par nom écrite par nous |
| `prep-anim-evenements` | ns par événement émis à 1 000 et 10 000 personnages ; **événements perdus = 0** sur un balayage de 0,1 à 8 fois la vitesse et de 30 à 120 Hz ; identité de l'ordre entre x86-64 et ARM64 |

## 17. Solveurs : Q-14, Q-16, Q-17 et Q-29 (2026-12-18, DEC-335)

### 17.1 Ce que fait Unreal

| Sujet | Ce qu'il fait | Défaut relevé |
|---|---|---|
| **Rig procédural** | Machine virtuelle à registres, **environ 390 structures d'unités natives** ; verrou **par instance** ; la pose est **copiée** vers la hiérarchie du rig puis **recopiée** ; avec un poids partiel, le rig **s'exécute en entier** puis son résultat est mélangé (coût du poids plein) ; des unités de tir lisent le monde **depuis le worker** | ANI-F30, ANI-F31 |
| **Modèle d'objectifs** | Un ensemble d'objectifs nommés + chaînes + solveurs ordonnés, partagé par le graphe, le reciblage et le rig ; solveurs : deux os analytique, FABRIK, CCD avec limites, corps entier (20 itérations), jambe à charnière | bien (§13 de la spec) ; **changement du jeu d'objectifs = réinitialisation au milieu de la résolution** (ANI-F17) |
| **Visage** | **Bibliothèque séparée** (évaluation sans état partagé + tampons par instance), ordre fixe : réseaux appris, fonctions radiales, correctifs, joints, formes de mélange, cartes ; vectorisée SSE, AVX, NEON ; **seul parallélisme interne à un personnage** (ANI-F31) | bien, mais lit ses contrôles par nom (16.2) |
| **Précision** | Distance **absolue en unités du monde** (une unité et dix itérations pour deux solveurs ; un centième d'unité et douze pour la jambe) ; économie seulement par seuil de niveau de détail par nœud | ANI-F19 : un personnage lointain paie autant qu'un proche |
| **Sol** | Balayage de sphère **par pied et par évaluation, depuis le worker**, lecture du composant de mouvement | ANI-F30 : verrou de lecture de la scène physique, coût par pied non plafonné |
| **5.7 et 5.8** | Nœud de placement des pieds dans Control Rig (5.7) ; contact pied-sol du reciblage amélioré (5.7) ; solveur de particules « Dynamics » 5 fois plus rapide (5.8) | page 5.7 (2025-11-12), billet GASP 5.7 (2025-12-03), page 5.8 (2026-06-23) |

### 17.2 Q-16 et Q-14 : une bibliothèque ou des modules ; rig procédural ; visage

**Options comparées.**

| Option | Qui | Preuve publiée | Forces | Faiblesses |
|---|---|---|---|---|
| **A. Machine virtuelle + plusieurs bibliothèques** | Unreal | ~390 unités, verrou et copies (17.1) | Très flexible pour des artistes | Coût imprévisible ; copies ; verrous ; hors lots |
| **B. Un travail par contrainte, ordonné par l'arbre de la scène** | Unity Animation Rigging (documentation 7.x) : chaque contrainte est un **job Burst** ; l'ordre = ordre de parcours des composants | Un employé d'Unity (2020-05-13) : « chaque contrainte ajoute un **nœud** au graphe, **même à poids zéro** » ; « les contraintes ne s'évaluent pas en parallèle les unes des autres, mais en parallèle d'autres personnages » ; « **limitez** le nombre de contraintes par personnage » | Simple ; natif | Coût par contrainte ; ordre fixé par la scène |
| **C. Modificateurs d'os par nœud, noyau minimal** | Godot 4.6 (2026-01-26) : `IKModifier3D` et sept classes (deux os, spline, FABRIK, CCD, Jacobienne) ; **19 modificateurs** ajoutés de 4.4 à 4.6 ; le noyau du solveur est séparé des « traitements pour que le résultat paraisse mieux » (twist, vitesse angulaire limitée) | billet de l'auteur, 2025-12-16 : « garder au **minimum** de fonctions » pour que le reste se réutilise ; **option déterministe** (sans état de l'image précédente) | Modulaire ; sain à étendre | Un nœud par solveur : même coût de scène que B |
| **D. Tâches sans état sur tableaux** | ozz-animation : IK à deux os et IK de visée en tâches séparées, sur tableaux SoA (liste de fonctions du portage Rust, 2025-10) ; aucune opinion d'ordonnancement | documentation d'ozz | **Simple, parallèle, SIMD** ; la bibliothèque n'impose rien | Le modèle d'objectifs est à écrire |

**Recommandation (R-S).** **Un modèle de données unique, des solveurs en modules séparés, le visage
dans un module à part** **[inférence appuyée sur A à D]** :
1. **Un seul modèle d'objectifs** (réponse à Q-16) pour le graphe, le reciblage et le rig procédural :
   objectifs nommés (identifiants denses, 16.2), chaînes, liste ordonnée de solveurs, **cuite**.
2. **Chaque solveur est une fonction sans état sur des lots de personnages** en SoA (deux os, jambe
   à charnière, FABRIK, CCD à limites, spline, regard, corps entier) : un module par solveur, comme
   ozz ; **enveloppe commune** : alpha, seuil de niveau de détail, **tolérance en pixels** (17.3), coût
   déclaré, état de sol (17.4). Aucun changement de structure en cours de résolution (ANI-F17,
   EX-25).
3. **Pas de machine virtuelle** (réponse à Q-14 pour le rig procédural) : un rig procédural est une
   **suite d'opérations cuite** (liste plate d'étapes de solveurs et de contraintes : copie, aim,
   ressort, harmonique, répartition de rotation) exécutée par lots, ou du code Rust à nous ; un
   poids partiel mélange la **sortie** sans doubler le coût ; aucun verrou par instance.
4. **Le visage est une bibliothèque d'algèbre linéaire à part** (réponse à Q-14 pour le visage) : des
   données de définition partagées, un tampon par instance, **évaluation creuse** (seuls les
   contrôles non nuls coûtent), CPU SIMD par lots de personnages, **GPU** pour la foule et pour les
   formes (QMF-Blend, 15.2). Il partage avec les solveurs **les identifiants denses de contrôle** et
   l'enveloppe de budget, **pas** le code. **Preuve du découpage :** la bibliothèque de visage d'Unreal
   est elle-même séparée et sans état partagé (OpenRigLogic, documentation 2026) ; les autres
   moteurs ne mettent pas le visage dans leurs solveurs de chaîne.
5. **Le placement** (réponse à Q-14) : **CPU en lots SIMD** pour les solveurs (ils lisent le sol et
   dépendent de la scène : classe B, T-ANI-6) ; **GPU** seulement pour le visage de foule et les
   formes ; **aucun solveur sur GPU pour un héros** (DEC-173 : pas de relecture).

**Techniques modernes (2024-2026) prises ou écartées.**
- **Prise : séparer le noyau du solveur du « mieux paraître »** (Godot 4.6, 2025-12-16) et l'option
  **déterministe** (pas d'état de l'image précédente : adapté aux machines qui doivent s'accorder ;
  sinon on garde l'état et peu d'itérations par image : **départ à chaud**).
- **Prise : jambe en deux os analytique après calcul d'une cible de talon, orteil verrouillé par
  inertialisation, contacts détectés au cuiseur** (Holden, 2026-07-30, partie 2 §3.5).
- **Écartée pour le chemin chaud : IK différentiable.** Voß et Kopp (IVA 2025, 2025-10-08, TensorFlow
  ou JAX, CPU) : **43,55 ms** pour un haut du corps contraint (SMPL-X : clavicule à poignet, deux bras),
  contre **plus de 400 ms** pour CCD et FABRIK **qui échouent à plus de 99 %** avec des limites
  d'articulation réalistes en 500 itérations ; mais « des méthodes analytiques ou des réseaux entraînés
  donnent une solution en microsecondes ». Utile **au cuiseur**, pas à 120 Hz.
- **À lire : IK physique par XPBD pour reciblage avec accessoires** (Zhang, page 2026-12-01) : solveur
  de contraintes de position avec collisions ; **aucun chiffre lu** **[non vérifié]**.
- **À lire : ressorts découplés de la peau** (« Spring Decomposed Skinning », CGF 2025-08-01) pour les
  mouvements secondaires au niveau des poignées de peau ; **aucun chiffre lu**.
- **Ancien mais utile :** CCD avec contraintes en moyenne 1,4 ms et FABRIK contraint 22,0 ms (pointes
  60 ms) pour un corps entier, sur un processeur de 2010 (thèse de Chalmers, 2015) : **FABRIK devient le
  plus lent quand on ajoute des limites** ; le CCD à limites est le plus sûr des itératifs.

**Fait-on mieux qu'Unreal ?** **Oui :** (a) pas de machine virtuelle, de verrou ni de copie de pose ;
(b) un modèle d'objectifs cuit, sans réinitialisation ; (c) visage creux séparé ; (d) lots SIMD ;
**parité :** même jeu de solveurs. *Pari :* le coût d'un lot de 64 personnages (`prep-ik-solveurs`).

### 17.3 Q-17 : la précision selon la taille à l'écran

**Options comparées.**

| Option | Qui | Preuve | Limite |
|---|---|---|---|
| **A. Distance absolue + plafond d'itérations** | Unreal (1 unité, 10 itérations ; jambe 0,01 unité, 12) | ANI-F19 | Même coût près et loin |
| **B. Nombre d'itérations réglé par niveau de détail** | Godot 4.6 (itérations par image, **état reporté** de l'image précédente ou non) | billet de l'auteur, 2025-12-16 | Pas lié à ce qu'on voit |
| **C. Tolérance en pixels de l'image** | erreur d'ACL (« distance d'une coque virtuelle ») ; géométrie virtualisée (erreur en pixels) : même principe | blog ACL, 2016-11-01 et 2026-12-12 : l'erreur se mesure **à une distance de coque** et non en clé | À écrire pour l'IK |
| **D. Solveur « à tout moment » sous budget** | budget en ms (DEC-171) ; départ à chaud | Godot (état reporté) ; Voß et Kopp (« départ à chaud de chaque image ») | Il faut un test d'arrêt |

**Seuils perçus (preuve).** Pražák, Hoyet, O'Sullivan, SCA 2011 (écran de 24 pouces, 60 Hz, observateur à
60 cm, 9 à 14 personnes par condition) : glissement de pied perçu à **moins de 21 mm** dans la plupart des
conditions ; sol **quadrillé** : « tout glissement, si petit soit-il, est perçu » (PSE : avant 21 mm,
arrière 11 mm, côté 5 à 6 mm) ; sol **uni** : 84 mm (avant), 21 mm (arrière), 14 à 18 mm (côté).
Une étude de l'Oregon State (stationnaire, 21 observateurs) : **17,1 %** d'écart de vitesse de racine ;
**43,9 %** avec une caméra en mouvement.

**Calcul [inférence].** Pour une image de 1 080 pixels de haut et un champ vertical de 60°, un pixel
vaut environ **3,2 mm à 3 m, 10,7 mm à 10 m, 32 mm à 30 m**. Le seuil de 21 mm tombe donc **sous un
pixel au-delà d'environ 20 m**. Au-delà, un écart de cette taille n'est plus visible.

**Recommandation (R-P).** **C + D** :
1. **Tolérance = `k` pixels × distance / focale**, avec **`k` = 1 par défaut** et **un plancher
   en millimètres** pour les pieds posés (à mesurer ; l'étude de 2011 dit que près d'un sol à repères
   tout écart se voit) ; plafond d'itérations par niveau de détail ; **arrêt dès que l'erreur est
   sous la tolérance**.
2. **Départ à chaud** de l'état précédent pour les personnages de classe B ; **mode déterministe**
   (sans état) pour ce qui doit s'accorder entre machines (jamais l'IK de pied, qui est de classe B).
3. **Un résidu non résolu est signalé** (commande, compteur), jamais silencieux.
4. **Le seuil de niveau de détail** du solveur se déduit de la même tolérance : un solveur dont l'erreur
   admise dépasse **sa propre portée** n'est pas exécuté.

**Fait-on mieux qu'Unreal ?** **Oui sur le principe :** il paie la précision d'un personnage proche
pour un lointain (ANI-F19). *Pari :* le facteur de gain réel à 10, 30 et 100 m (`prep-ik-solveurs`).

### 17.4 Q-29 : le sol, lu avant le calcul ou pendant

**Options comparées.**

| Option | Qui | Preuve | Forces | Faiblesses |
|---|---|---|---|---|
| **A. Requête pendant l'évaluation** | Unreal | ANI-F30 : un balayage de sphère par pied et par évaluation depuis le worker, sous verrou de lecture | Pas de retard | Verrou ; coût non plafonné ; dépend de l'état physique du moment |
| **B. Sondes groupées avant l'évaluation, résultats de l'image précédente** | Guerrilla, *Horizon Zero Dawn*, GDC 2017 : « sondes de collision **planifiées**, résultats **asynchrones de l'image précédente**, **un retard d'une image** » ; mise à jour à **30 Hz** ; rayon lancé **depuis la hauteur du genou** ; l'animation décide **quand**, le code décide **où** | diapositives de la GDC 2017 | Pas de verrou ; coût borné | Retard d'un pas |
| **C. Sonde prédictive une seule fois par pas** | Ubisoft, *Assassin's Creed*, GDC (« solution prédictive modelée sur le comportement biomécanique, contre une réaction à l'environnement ») ; Valve, *Half-Life: Alyx*, SIGGRAPH 2021 (prédiction de pas) ; article de 2017 (MGV) : « **tracer le chemin une seule fois** réduit fortement le calcul : le coût d'une trace précise dépasse celui de l'IK lui-même » ; à grande vitesse, **fondre vers la pose animée** car l'œil ne voit plus si le pied touche | résumé GDC Vault (non lu en entier) ; article MGV 2017 | **Le moins de requêtes** ; pas de réaction brusque | Prédiction fausse si la direction change |
| **D. Surface locale connue sans rayon** | grille de hauteurs autour du personnage : *Soft Walks*, 2021 (sol en champ de hauteurs, rayons verticaux depuis le pied) | arXiv 2104.10898 | **Coût constant** ; pas de requête | Seulement pour le terrain, pas les objets |
| **E. Valeurs cuites** | — | **aucune source publiée** | Gratuit pour des escaliers fixes | Ne s'adapte pas |

**Recommandation (R-G).** **B + C + D, pas A** **[inférence appuyée sur les preuves]** :
1. **Le sol est une colonne de données** par pied : hauteur, normale, matériau, âge, validité. Elle est
   **remplie avant l'évaluation** par une étape de requêtes **groupées** (porte de requêtes en lots
   de la physique, `027-physique` §2.15, instantané versionné) ; **aucune requête pendant le calcul**
   (EX-46).
2. **Où sonder** : le terrain se lit **directement dans le champ de hauteurs** (D, sans rayon) ; les
   objets par rayons groupés ; les **origines des sondes sont prédites** de l'état du pas précédent et
   de la trajectoire ; **les contacts annotés au cuiseur** disent **quand** sonder (fin de la phase
   aérienne et pose), donc **moins de requêtes** (C).
3. **Retard** : **un pas d'animation** (8,33 ms à 120 Hz, 16,7 à 33 ms à 60 ou 30 Hz) ; c'est le
   retard livré par *Horizon Zero Dawn* à 30 Hz ; au-dessus d'une vitesse, fondu vers la pose animée
   (article MGV 2017).
4. **Budget** : nombre de sondes par image réglable, par niveau de détail ; au-delà, la **dernière valeur
   et son âge** servent, jamais un blocage.

**Fait-on mieux qu'Unreal ?** **Oui :** plus de verrou ni de lecture du monde depuis un worker, coût
plafonné par réglage. **Coût :** un pas de retard et une étape de plus. *Pari :* l'erreur de hauteur de
pied sur escaliers et pentes à vitesse de course, retard d'un pas contre requête immédiate
(`prep-ik-sol`).

### 17.5 Bancs de la section 17

| Banc | Mesure |
|---|---|
| `prep-ik-solveurs` | µs par solveur et par lot de 1, 16, 64 personnages ; itérations et résidu à 3, 10, 30, 100 m ; coût d'un rig procédural cuit contre une machine virtuelle écrite par nous |
| `prep-ik-sol` | erreur de hauteur du pied (mm) sur escalier, pente, terrain bruité à 3 vitesses : sonde avant, un pas de retard, prédictive, directe dans le champ de hauteurs ; nombre de requêtes par seconde |

### 17.6 Réponses recommandées aux six questions de la spec (une ligne chacune)

| Question | Réponse recommandée |
|---|---|
| **Q-7** | Nom pour les outils ; `CurveId` de 32 bits cuit et vérifié ; **slot dense de 16 bits par squelette** pour le mélange |
| **Q-8** | **Messages triés** de taille fixe ; émission **par intervalle de pas** (aucun événement perdu) ; fenêtres de la **classe A** en table par pas |
| **Q-14** | Solveurs **CPU en lots SIMD** ; visage en **module de calcul creux** (CPU lots, GPU foule) ; **pas de machine virtuelle** |
| **Q-16** | **Un modèle d'objectifs cuit**, **des solveurs séparés** sans état ; rig procédural = suite d'opérations cuite |
| **Q-17** | **Tolérance en pixels** (1 par défaut), plancher en mm pour les pieds posés, arrêt anticipé, départ à chaud |
| **Q-29** | **Sol avant l'évaluation**, par requêtes groupées et champ de hauteurs ; sondes prédites ; **un pas de retard**, jamais de requête pendant le calcul |
