# etude-code-de-jeu — 4. L'état de l'art, partie 2 : les mécaniques que le moteur offre en systèmes … 4.9 L'IA de jeu
Index : [etude-code-de-jeu.md](002-etudes-etude-code-de-jeu.md)

## 4. L'état de l'art, partie 2 : les mécaniques que le moteur offre en systèmes

**Principe repris de DEC-190.** Pour chaque mécanique : le moteur fournit le *système* (les
données, l'exécution à budget, le réseau et le rembobinage, le débogage, la sauvegarde, les
commandes) ; le jeu écrit les *comportements* en Rust ou en données ; des comportements de
base sont livrés en module éteint et en exemples à copier. Aucun comportement de jeu n'est
imposé. Chaque mécanique est un module au sens de DEC-101.

### 4.1 Caméra

**Ce qui est publié.**

- **Le talk de référence** : « 50 Camera Mistakes » de John Nesky, concepteur de la caméra
  dynamique de *Journey*, GDC 2014 (source : GDC Vault, page de la présentation ; Game
  Developer, article de 2015). Idées retenues par les comptes rendus : une caméra ne se
  remarque que quand elle échoue ; une caméra à la troisième personne est la plus difficile ;
  il faut respecter l'intention du joueur qui oriente la caméra ; sujets du talk :
  anticipation, saut, amortissement, cadrage. **Je n'ai pas lu le détail des 50 points**
  (non vérifié).
- **Un compte rendu d'article de GDC Magazine (sept. 2011)** propose un faisceau de collision
  « collant » pour contourner les problèmes des caméras pilotées par l'IA (source : sommaire
  du numéro).
- **Caméra de suivi avec collision** : lancer de forme depuis l'origine du bras jusqu'à sa
  longueur, à chaque pas de physique (source : documentation Godot, « bras à ressort »).
- **Unity Cinemachine** : en 2026, un billet décrit un rig de suivi à la troisième personne
  plus une extension « anti-occlusion » (source : billet de blog, de seconde main). Je n'ai
  pas trouvé de présentation de leur architecture de mélange : **non vérifié**.
- Une caméra de moteur peut empiler des modificateurs de longueur de bras (source : billet
  technique du fabricant de l'app de référence, « Six ingredients for a dynamic third person camera »,
  qui s'appuie sur le talk de Nesky).

**Ce que le moteur doit offrir (inférence).**

1. **Une pile de comportements de caméra** : chaque comportement (suivi, orbite, rail, visée,
   plan cinématique du séquenceur, vue libre) est une donnée avec une priorité, un poids et
   une courbe de mélange ; la caméra finale est le mélange pondéré ; le séquenceur (P6)
   y est un comportement comme les autres, pas un mécanisme à part.
2. **La collision par lancers de formes en lots** passant par les requêtes en lots de la
   physique (T-PHY-10) sur la photo publiée du pas précédent, pas sur l'état en train de
   changer ; un seul lancer par caméra et par pas, interpolé à l'image.
3. **La caméra est de la présentation**, mais son *orientation de visée* alimente la
   commande du joueur (autorité). La règle de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` Q4 (« caméra et objets marqués
   affichés depuis le dernier geste ») s'y applique : l'orientation est relue au dernier
   instant avant l'affichage.
4. **Cadrage sans zone double** : voir le brevet CA 3056269. Une alternative qui n'emploie pas
   « limite douce et limite dure avec temps de suivi dépendant de l'écart » est un ressort
   amorti critique continu vers la position cible, sans bande (**inférence, non tranché** :
   je ne sais pas si l'équivalent américain existe, ni si cette variante est hors des
   revendications). Question Q1.
5. **Les « erreurs de caméra » comme tests** : suite de scénarios nommés d'après les cas du
   talk de Nesky (virage serré, mur, plafond bas, saut, respawn), joués en rejeu avec une
   mesure de saccade de l'image (pas d'inversion brusque de l'angle).

**Comportements de base livrés en exemples** (module éteint) : suivi, orbite libre, visée
d'épaule, rail, plan fixe.

### 4.2 Contrôleur de personnage côté jeu

La physique du déplacement (capsule, marches, pentes, plateformes mobiles) est dans
`docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` (T-PHY). Ici, la couche *du jeu* au-dessus.

- **Source (de mémoire)** : les talks de GDC sur la « sensation » du saut (temps de grâce
  après avoir quitté un bord, mise en mémoire de la touche de saut, hauteur variable)
  sont connus ; je n'ai pas relu le talk et ne cite donc pas de chiffre. **Non vérifié.**
- **Inférence.** Le contrôleur côté jeu est une **machine à états de déplacement dont l'état
  tient dans un composant compact** (mode : au sol, en l'air, en nage, en escalade…, minuteries
  de grâce) et dont la transition est une **fonction pure** de (état, intention, pas). C'est
  ce qui le rend prédictible, rembobinable (DEC-136) et rejouable (§3.6). L'intention vient du
  système d'entrées (§4.3) ; la physique, du contrôleur cinématique de P5. Le jeu écrit les
  modes et leurs règles ; le moteur écrit le tampon d'intentions, la grâce, la mise en
  mémoire des touches, et le test « même entrée, même monde ».
- **Capacités.** Un mode peut être « donné » par une capacité (§4.7) ; les deux systèmes ne
  se mélangent pas : la capacité décide *si* l'on peut, le contrôleur décide *comment* on
  bouge.

### 4.3 Entrées : actions, remappage, manettes, accessibilité

**Ce qui est publié.**

- **`bevy_enhanced_input`** (source : docs.rs, versions 0.4 à 0.26) : des *contextes*
  (états d'entrée : « à pied », « en voiture »), des *actions*, des *liaisons* vers des
  touches, boutons et axes, des *modificateurs* (zone morte, inversion, mise à l'échelle) et
  des *conditions* (maintenu, tap, combinaison) ; contextes empilables par priorité,
  consommation globale ; versions suivant celles de Bevy. **La crate se dit elle-même
  « inspirée de l'Enhanced Input de l'app de référence »** (source : sa description) : la structure en
  contextes, actions, modificateurs et conditions vient donc de l'app de référence ; elle est à
  signaler et, selon `AGENTS.md`, **nous n'en prenons ni les noms ni le découpage tel quel**.
  Le besoin est général (états d'entrée, valeurs filtrées, déclenchement selon la durée) et
  nous le couvrons avec nos propres noms. Licence : **non vérifié**.
- **Lignes directrices Xbox, XAG 107** (source : learn.microsoft.com) : remappage *en jeu*
  de toutes les commandes même si la plateforme en offre déjà, inversion d'axe par stick,
  remappage d'*actions* plutôt que de boutons, bascules et maintien automatique pour les
  appuis longs (saut auto, tir auto, course auto), sensibilité réglable d'au moins ±50 % du
  défaut. Le site « Game Accessibility Guidelines » classe le remappage en niveau « de base »
  (source : leur page). Un billet affirme que Xbox et PlayStation *exigent* le remappage :
  **non confirmé** par une documentation officielle.
- **Une demande de brevet de Sony** sur une IA qui complète les entrées incomplètes d'un
  joueur : à ne pas faire (voir §2).
- **Des manettes adaptatives** (Xbox Adaptive Controller : trois profils sur la manette,
  source : article de presse) : l'entrée vient aussi de matériel qui n'est pas une manette
  standard.

**Ce que le moteur doit offrir (inférence).**

1. **Une couche d'intentions** (le mot « action » de DEC-132 désigne déjà une commande ; je
   propose « intention » pour ne pas confondre) : le matériel produit des valeurs ; la
   carte d'entrées (donnée, rechargeable à chaud, §3.9) les convertit en intentions
   nommées ; les intentions deviennent des **commandes datées par pas** attribuées au joueur
   (DEC-132, DEC-136). Ainsi le code de jeu ne lit jamais une touche, et le multijoueur, le
   rejeu et le solo suivent le même chemin.
2. **Le remappage est un réglage du joueur** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` : portée « joueur », « tout choix
   du joueur est gardé », fichier texte lisible), par menu, fichier et ligne de commande ;
   la carte livrée par le jeu est un défaut.
3. **L'accessibilité dans le modèle** (T-UI-7 le fait déjà pour l'interface) : bascule et
   maintien automatique par intention, sensibilité, zones mortes, double pression comme
   alternative au geste long, tout paramétrable.
4. **Latence d'entrée** : l'échantillon d'entrée est lu au dernier moment avant le pas ou
   l'affichage (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.12) ; la couche d'intentions coûte un nombre borné
   d'évaluations par pas et ne boucle sur rien au repos (D16).
5. **Plateformes** : une interface par plateforme derrière la couche (clavier-souris,
   manettes, tactile, mouvement, périphériques adaptatifs, gâchettes à retour d'effort) ;
   la bibliothèque de manettes de départ (SDL3 ou `gilrs`) : **non vérifié**, licences à lire
   contre `deny.toml`.

**Comportements de base livrés en exemples** : cartes d'entrées pour plateforme, aventure,
voiture, menu.

### 4.4 Inventaire et objets

**Sources : aucune solide trouvée.** Mes recherches n'ont pas donné de talk, de papier ou de
documentation de moteur sur l'inventaire ; je n'invente donc pas d'état de l'art. Ce qui suit
est de l'**inférence** à partir de nos designs.

- Une **définition d'objet** est une ressource de données (nom stable, empilement, poids,
  étiquettes, modificateurs d'effet, présentation). Une **instance** est une entité ou une
  ligne compacte ; un **conteneur** est une relation entité–entité de première classe
  (T-ECS-2) avec des emplacements ; les emplacements sont l'ordre de la relation.
- Toute opération (déplacer, empiler, échanger, dépenser) est une **commande** appliquée
  **tout entière ou pas du tout** (DEC-136 point 4) : l'échange entre deux conteneurs ne
  perd ni ne duplique jamais un objet, même rejoué.
- Les effets d'un objet équipé sont des **modificateurs** du système de capacités (§4.7), non
  une logique propre à l'objet.
- Sauvegarde : un objet est sauvé par sa clé stable et ses champs `saved` ; une définition
  disparue donne un objet « inconnu » conservé (pas supprimé), comme un type retiré dans
  `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.7.
- Les objets aléatoires (affixes, butin) tirent d'une graine par entité (T-IA-8, T-MON-7) :
  même graine, même résultat sur serveur et client.

**Comportements de base** : sac à emplacements, équipement, magasin, butin.

### 4.5 Sauvegarde et chargement de partie

**Ce qui est publié** (blogs et wikis de pratique ; je n'ai trouvé aucun talk de GDC
précis) :

- **Version dans chaque sauvegarde, chaîne de migration N vers N+1** appliquée dans l'ordre à
  la lecture, test avec une sauvegarde de chaque version passée (source : Save System Pro,
  Unity ; guides de l'app de référence et Unity). Une sauvegarde écrite par une version **plus récente**
  doit être refusée avec un message clair, et une sauvegarde migrée n'est réécrite qu'à la
  prochaine sauvegarde (source : wiki d'Ultimate Save System) ; chez l'app de référence, la migration
  doit être réécrite sur disque faute de quoi elle rejoue à chaque lancement (source :
  billet de uhiyama-lab, sur le jeu de sauvegarde de l'app de référence).
- **Format** : un format texte tolère mieux le glissement de version (sections inconnues
  sautées, défauts) qu'un binaire brut (source : synthèse des notes de Tim Cain, sur un
  miroir de wiki).
- **Écriture en fond** : on sauve sur un fil de fond pour ne pas interrompre le jeu, et on
  ne sauve qu'à des moments explicites, car un plantage à mi-écriture corrompt le fichier
  (billets de pratique). **Rien de précis trouvé pour un monde ouvert** (écarts par région,
  instantané hors fil, mesure de saccade) : c'est un trou de l'état de l'art, déjà couvert
  chez nous par T-MON-15 et DEC-195.
- **Plateformes** : Xbox organise la sauvegarde en *blobs* regroupés en *conteneurs*, avec
  l'API `XGameSave` ; une page non officielle donne 16 Mo par blob et 256 Mo par joueur et par
  jeu (source : page de documentation Xbox ; les chiffres viennent d'une traduction chinoise,
  **non vérifié**) ; la sauvegarde itinérante est requise pour les jeux GDK (source :
  politique de certification XR052, titre seulement) ; l'auto-sauvegarde dans le nuage de
  Steam (sans code) n'existe pas sur console Xbox.

**Ce que le moteur doit offrir (inférence).**

1. **Une sauvegarde est une photo de l'autorité à une frontière de pas** (le mécanisme de
   photo existe, DEC-136), restreinte aux composants marqués pour la sauvegarde et à leurs
   champs `saved` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.15), écrite par une **tâche de fond** (bande de travail de
   fond de l'ordonnanceur) via le mécanisme d'écriture atomique existant
   (`PersistCtx::replace_files`, `persist.sync`, `persist.backups_kept`). L'image n'est jamais
   retardée par l'écriture ; seule la photo, bornée par fraction du pas, est sur le chemin.
2. **Les migrations sont des fonctions Rust déclarées**, versionnées par type comme
   `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, testées chacune sur un fichier d'or d'une sauvegarde par version publiée
   (T-DOC-6), et un test « sauvegarde récente refusée » est obligatoire.
3. **Par écarts de cellule** pour les mondes ouverts (T-MON-15) : la sauvegarde ne contient
   que ce qui a changé par rapport à la génération, avec la version de génération.
4. **Emplacements, sauvegardes automatiques, points de contrôle, sauvegarde rapide** sont des
   *règles du jeu* au-dessus : le moteur donne les opérations (créer, lister, charger,
   effacer, vérifier), le jeu décide quand.
5. **Une interface de stockage par plateforme** (fichiers locaux, nuage Steam, conteneurs
   Xbox, stockage des consoles Sony et Nintendo, iCloud, sauvegarde Android) ; ce qui
   demande un kit de console est « conçu sans être mesuré » (DEC-137 point 4). Le format
   d'octets est le même partout ; ce qui change, c'est le « où » et les limites de taille.
6. **Chargement** : tout charge par le chemin de « lot d'origine » (DEC-195), cellule par
   cellule, sans arrêt global ; la photo restaurée est celle d'un pas, pour que le serveur,
   le client et le rejeu repartent du même instant.

**Comportements de base** : un emplacement, trois emplacements plus automatique, point de
contrôle.

### 4.6 Dialogues et quêtes

**Ce qui est publié.**

- **Yarn Spinner pour Bevy** (source : documentation de Yarn Spinner) : langage de
  dialogue à fichiers texte, localisation par paramètres régionaux BCP 47, un fichier de
  chaînes par traduction, bascule d'une langue à l'autre à l'exécution, voix rangées par
  dossier de langue. **Licence de l'adaptation pour Bevy non confirmée** : le projet
  indique que ses outils existants restent en MIT et que seules ses nouvelles offres passent
  sous une licence maison (YSPL) ; **non vérifié** pour la crate.
- **La quête comme machine à états** : cinq états qui ne vont qu'en avant (inconnue,
  mentionnée, acceptée, accomplie, terminée) plus un drapeau « ratée » (source : wiki qui cite
  Tim Cain, talk non confirmé) ; une quête graphe à quatre états (bloquée, disponible, active,
  terminée) chez un système de quêtes pour l'app de référence (source : page de ce système).
- **Quêtes en données interprétées par un système générique**, avec un identifiant unique
  par quête et une table état par identifiant dans la sauvegarde ; chaque système exporte
  son état en dictionnaire et le restaure depuis un dictionnaire ; les ressources sont
  référencées par chemin, non sérialisées par valeur (sources : billets de pratique).
- **Le dialogue ramifié domine toujours** les jeux commerciaux, coûteux à écrire et limitant
  (source : article DiGRA) ; la génération dynamique par planificateur est de la recherche
  (Strong et Mateas, AIIDE 2008) et par modèle de langage (KNUDGE, EMNLP 2024, un jeu de
  données tiré de *The Outer Worlds*).

**Ce que le moteur doit offrir (inférence).**

1. **Dialogue et quête sont deux graphes de données** (états, arêtes, conditions, actions),
   dans le format de scène (versions, migration, composition) ; aucun langage de script ; les
   conditions sont des **expressions typées en données** (comparer un attribut, un état de
   quête, une étiquette, un nombre de passes) plus des **fonctions Rust enregistrées par nom
   stable** pour le cas qui ne se dit pas en données. C'est la seule réponse tout-Rust au
   manque que les scripts visuels comblent (spec §2, « colle de gameplay »).
2. **Conduit par événements, jamais par sondage** (D16) : une quête s'abonne aux événements
   de jeu qui l'intéressent (§4.8) ; coût nul quand rien ne se passe.
3. **Localisation** par Fluent et ICU4X, déjà retenus (T-UI-10) : la voix et le texte
   suivent la langue du joueur ; les clés de texte sont stables ; un test de
   pseudo-localisation couvre chaque dialogue.
4. **État de quête dans l'autorité** (compact, dans la photo) pour le multijoueur et la
   sauvegarde ; le texte affiché est de la présentation.
5. **Éditeur** : l'outil de graphe est de P8 ; aucun format imposé par un éditeur (le graphe
   est le fichier de données). L'éditeur doit rendre au graphe les mêmes erreurs de
   référence que le moteur (clé d'objet inconnue, quête sans fin).
6. **Dialogue à modèle de langage** : hors de cette étude ; DEC-172 le pose en module
   facultatif éteint, interface conçue en P6.

**Comportements de base** : conversation à choix, échange de commerçant, quête « apporte
N objets », quête de suite d'étapes.

### 4.7 Capacités et effets de jeu (attributs, modificateurs, effets dans le temps, réseau)

**Ce qui est publié** (source : documentation publique de l'app de référence sur son système de capacités,
une présentation de 2016 et un portage Unity open source trouvés ; ce sont des documents
de l'app de référence, pour **comparer**, pas pour imiter) :

- Des *attributs* numériques groupés en ensembles, avec une valeur de **base** et une valeur
  **courante** ; des *modificateurs* additifs, multiplicatifs ou de remplacement.
- Des *effets* instantanés, durables ou infinis ; ceux qui durent sont tenus dans un
  conteneur d'effets actifs du composant de capacités ; des *exécutions* pour les calculs que
  les modificateurs n'expriment pas.
- Des *étiquettes* hiérarchiques qui marquent objets et états et laissent les concepteurs
  construire des comportements sans code.
- De la **prédiction côté client** avec « clés de prédiction » et fenêtres de prédiction ;
  les effets appliqués par une capacité sont prédits (source : doc de l'app de référence ; présentation
  de 2016). Je n'ai trouvé aucun talk qui compare ce système à une résimulation complète.
- Pour comparer, un grand jeu d'action commercial l'a pris comme cœur (source : billet du
  fabricant sur *Atomic Heart*). Le coût d'adoption est connu des praticiens (guide « Deciding
  whether to adopt it »), mais **je n'ai pas de chiffre**.

**Ce qui fera mieux, sans refaire pareil (inférence).**

1. **Pas de clés de prédiction.** Notre architecture prédit en revenant en arrière et en
   resimulant (DEC-136) : tout l'état d'autorité est dans la photo, donc **attributs,
   modificateurs et effets actifs sont de simples composants compacts**, et la correction par
   resimulation est automatique. Le système de capacités n'a pas de mécanisme réseau propre
   (D12) : c'est son avantage de conception.
2. **Attribut = valeur de base + pile de modificateurs triée dans un ordre déterministe
   déclaré** (additifs, puis multiplicatifs, puis remplacement, puis bornes), la valeur
   courante étant **recalculée seulement quand la pile change** (drapeau sale par attribut,
   T-ECS suivi de changement, D16). L'ordre déterministe est indispensable au « même binaire,
   même machine » de DEC-172 et à T-ECS-6 pour ce qui est prédit.
3. **Effets dans le temps par échéancier**, pas par sondage de chaque effet à chaque image : les
   fins d'effet et les ticks périodiques sont dans une roue de temps indexée par pas
   (comme les minuteries de la spec, mais à poignées à génération et annulation par
   objet) ; une centaine d'effets longs ne coûte rien quand aucun n'expire (le défaut CL-9 de
   la spec).
4. **Étiquettes** : identifiants internés à partir de noms hiérarchiques fixés à la
   compilation du jeu, ensembles en petites listes triées ou en bits quand la liste est
   fermée ; jamais de comparaison de texte au chemin chaud (SCR-F7).
5. **Les effets visuels et sonores d'un effet de jeu sont des événements de présentation**
   datés au pas, à clé stable (T-AUD-14, T-EFX), hors de l'autorité ; un effet qui blesse ou
   bloque ne vit jamais dans le graphe d'effets visuels (T-NON-36, T-NON-40).
6. **Capacité = donnée + fonction Rust** : la donnée dit le coût, le délai de reprise, les
   étiquettes requises, bloquantes et accordées ; la fonction (facultative) écrit la logique
   qu'on ne dit pas en données. Une capacité simple est de la donnée pure.
7. **Parallélisme** : les calculs d'attributs sont des requêtes sur colonnes (T-ECS) ; aucun
   verrou global (EX-20).

**Comportements de base** : dégâts instantanés, dégâts dans le temps, ralentissement avec
empilement borné, bouclier, soin périodique, rechargement.

### 4.8 Événements et messages de jeu

- Bevy distingue messages tamponnés (lus en différé par plusieurs systèmes) et événements
  d'observateur (poussés, ciblés, propagés) ; la refonte de 2025 vise à ne plus les mélanger
  (source : tutoriel et PR de conception). Aucun banc trouvé.
- La spec de l'app de référence (§6, §9) relève les liaisons « par nom de chaîne » comme un défaut (SCR-F7,
  CL-7).

**Ce que le moteur doit offrir (inférence).** Trois sortes, jamais mêlées :

1. **Commandes** (autorité, datées, attribuées) : DEC-132 ; c'est la seule entrée de
   changement du monde venue de l'extérieur.
2. **Événements d'autorité** (dégâts appliqués, objet ramassé, quête avancée) : émis *dans* le
   pas par un système, **tamponnés par pas**, lus par les systèmes en aval du graphe à des nœuds
   déclarés ; typés à la compilation ; sans allocation (anneaux préalloués) ; vidés à la fin
   du pas ; non sauvés (ils se redéduisent du rejeu).
3. **Événements de présentation** (son, particule, vibration, texte flottant) : à clé stable,
   hors autorité (T-AUD-14), dédoublés après correction (déjà joué : rien ; disparu : fondu).

Pas de recherche par nom au chemin chaud ; les noms n'existent que pour l'outillage et les
messages d'erreur. Le coût est **nul quand personne n'écoute** (DEC-101).

### 4.9 L'IA de jeu

Déjà couverte par `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` et DEC-190 ; je ne la refais pas. Seul rappel :
les points d'accroche de l'IA (ordres, source de répliques, objets intelligents) sont des
entrées obligatoires de P7 (brief de P7), et les dialogues de §4.6 sont la source des
répliques.

---

