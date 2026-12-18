# trillion3d-export-web — 9. Propositions pour l'export … 9.2 Questions pour le design
Index : [trillion3d-export-web.md](015-etudes-trillion3d-export-web.md)

## 9. Propositions pour l'export

Pas de solution d'architecture. Depuis la décision du 2026-11-16 (DEC-060), Trillion3D est une cible d'export parmi d'autres : il faut prévoir cet export, rien de plus. Chaque `EX-#` est une **proposition de l'agent lecteur**, que le design pèse. Sauf EX-17 et EX-24, qui portent sur le projet natif et se lisent comme des propositions pour le design, elles se lisent comme des **règles de l'export web** : ce que l'export convertit, réduit, signale ou refuse pour que la cible accepte le contenu. Le projet natif n'y est tenu par rien (T3D-3) : ses maillages, ses repères, ses corps et ses hiérarchies peuvent être plus riches, et c'est l'export qui s'adapte, avec un rapport de ce qu'il a changé. Les EX-1 à EX-12 portent sur les données, les EX-13 à EX-18 sur la logique et les budgets, les EX-19 à EX-24 sur l'export lui-même. Les noms de Trillion3D n'engagent pas Trillion3D Desktop : la correspondance de noms se fait à l'export. **Décision du mainteneur du 2026-11-16** : l'export lance le compilateur d'assets de Trillion3D comme un **programme séparé** ; aucun code de Trillion3D n'est lié ni copié dans le dépôt du moteur natif. Les questions sont pour le design, pas pour moi.

### 9.1 Exigences

**Scène et données**

- **EX-1** À l'export web : la cible attend une liste plate « parents avant enfants », avec un identifiant
  unique par niveau (texte), un nom, un parent, une transformation locale (position en mètres, rotation,
  échelle), une visibilité et des étiquettes. Proposition : l'export aplatit la hiérarchie du projet dans
  cet ordre, fabrique les identifiants manquants ou en collision et le dit au rapport (EX-19). Le projet
  n'a aucune obligation de tenir ses mondes en liste plate.
- **EX-2** À l'export web : la cible lit des mètres, un repère Y vers le haut et, d'après l'hypothèse non
  testée de § 10.1, une main droite `[à vérifier contre glTF]`, et des rotations en Euler (degrés XYZ) ou en
  quaternions. Proposition : l'export convertit les unités, le repère et les rotations du projet et dit
  ce qu'il a converti ; le projet natif garde les siens.
- **EX-3** À l'export web : la cible lit des fichiers sources, dans un format qu'elle accepte (§ 3.1), par
  chemin. Proposition : l'export retrouve pour chaque asset un fichier source résoluble et refuse, avec
  une ligne de rapport, l'asset qu'il ne peut pas retrouver.
- **EX-4** À l'export web : la cible ne lit pas le format interne de géométrie virtualisée du moteur natif :
  elle exige du glTF/GLB (ou FBX, OBJ, USD) et refuse points, lignes et positions quantifiées.
  Proposition : l'export repart de la source triangulée du maillage, ou la régénère depuis le format
  interne ; le natif garde sa géométrie telle quelle.
- **EX-5** À l'export web : un maillage s'exporte en triangles indexés avec au plus 8 jeux d'UV, des
  normales, des tangentes optionnelles, 4 influences d'os par sommet au plus et des cibles de morphing,
  et le compilateur prend un `triangleBudget` positif en `slice`. Ce sont des limites de la cible, pas du
  moteur natif, qui peut tenir plus de jeux d'UV et plus d'influences. Proposition : l'export réduit au
  plus proche (jeux d'UV au-delà de 8 retirés, influences renormalisées aux 4 plus fortes) et le dit au
  rapport (EX-19).
- **EX-6** À l'export web : un matériau s'exporte dans le sous-ensemble métal-rugosité (couleur, métal,
  rugosité, émission, opacité et mode alpha, cartes : couleur, normale, rugosité, métal, AO, émission ;
  extensions glTF clearcoat, sheen, transmission, volume, spécularité, iridescence, anisotropie, ior,
  dispersion, bump). Un matériau fait de shaders libres ne s'exporte pas tel quel. Proposition : l'export
  le remplace par un repli déclaré au projet, ou le refuse avec une ligne de rapport ; le projet natif
  n'est pas limité à ce sous-ensemble.
- **EX-7** À l'export web : les textures sont lues dans les formats PNG, JPEG, TGA, TIFF, BMP, EXR, HDR,
  DDS, KTX2, WebP, PSD, avec un espace colorimétrique connu (couleur sRGB, données linéaires) et une
  convention de carte de normales en espace tangent. Proposition : l'export convertit ce qui est dans un
  autre format ou une autre convention et signale ce qu'il n'a pas su convertir.
- **EX-8** À l'export web : la cible n'éclaire que par lumières déclarées (pas d'ambiante implicite), chacune
  avec un type, une couleur linéaire, une intensité dans une unité physique déclarée, une portée, des
  demi-angles de cône, un drapeau d'ombre et une orientation. Proposition : l'export déclare les lumières
  implicites du projet, convertit les unités d'intensité et signale les types sans équivalent (disque,
  tube).
- **EX-9** À l'export web : la physique s'exporte par type de corps (static, dynamic, kinematic), forme
  (box, sphere, capsule, cylinder, compound, heightfield, maillage), masse ou densité, friction,
  restitution, amortissements, canaux de collision et joints (liste § 4.4) ; la cible n'admet pas un
  corps dynamique imbriqué sous un autre corps. Proposition : l'export décrit la physique de façon
  indépendante du solveur (Q-10) et, pour un corps dynamique imbriqué du projet, le remonte au rang d'enfant
  direct de la scène ou le refuse, avec une ligne de rapport. Le natif n'est pas tenu de cette contrainte.
- **EX-10** À l'export web : le streaming de monde s'exporte en cellules (taille, portée de chargement,
  priorité, grille nommée, objets `spatiallyLoaded` et `hlod`). Proposition : l'export traduit le
  streaming du projet en cellules de la cible, ou, s'il ne peut pas, charge le monde d'un bloc et le
  signale ; le natif garde son propre découpage.
- **EX-11** À l'export web : caméras (perspective ou orthographique, FOV, plans), ciel (atmosphère, soleil,
  nuages, brouillard) et post-traitement se lisent par paramètres nommés et unités connues. Proposition :
  l'export traduit ce qu'il peut, approche le reste et signale l'écart.
- **EX-12** À l'export web : sons, interfaces, séquences, graphes d'animation et effets ne passent que
  comme **des données** (fichiers décrits), jamais comme du code de dessin ; ce qui n'a pas de description
  exportable est perdu ou refusé. Proposition : l'export refuse ou approche, avec une ligne de rapport,
  ce que le projet exprime par du code ; le projet natif n'y est pas tenu.

**Logique de jeu**

- **EX-13** À l'export web : la logique de jeu est livrée comme un module compilé pour la cible
  `wasm32` (sans threads, sans système de fichiers, sans horloge système, sans dépendances
  natives), appelable depuis un hôte JavaScript. Proposition : c'est une règle de l'export, que
  l'export vérifie ; le moteur natif n'y est pas tenu et sa logique peut utiliser threads, fichiers et
  horloge.
- **EX-14** Proposition : l'export établit l'**ensemble des fonctions d'API de jeu** que le projet
  utilise, afin de vérifier que chacune a un équivalent web, et de refuser ou signaler les autres
  (rapport de l'EX-19).
- **EX-15** À l'export web : la logique avance par pas de temps fourni par l'hôte ; l'export signale ce
  qui suppose une horloge ou un thread propres, et tient compte d'un pas fixe de 1/60 s et de lectures
  de physique en retard de 5 pas lorsque les hooks de pas sont utilisés. Ces contraintes sont celles
  du web, pas du natif.
- **EX-16** À l'export web : l'état de logique à persister est converti en données simples (JSON),
  car Trillion3D ne persiste que du JSON (`game.saved`) ; l'export signale ce qui ne s'y convertit pas.
- **EX-17** Proposition : les entrées du projet sont exprimées par **actions nommées** (axes 1D/2D,
  boutons) liées aux contrôles dans des données, ce qui rend la traduction vers les cartes d'entrées de
  Trillion3D possible ; à peser avec le design des entrées natives.
- **EX-18** À l'export web : l'export vérifie, réduit ou signale ce qui dépasse les budgets du web
  (mémoire WebAssembly 32 bits, budget GPU par défaut ≈ 2 Gio, pools de géométrie et de textures à 512 Mio
  chacun, physique à 16 384 corps, 8 ragdolls simultanés). Ce sont des limites de la cible, jamais
  une limite du jeu natif ni une condition du projet ; l'export dit ce qu'il a réduit.

**Export lui-même**

- **EX-19** Proposition : l'export pourrait produire un **rapport de traduction** : pour chaque élément non traduit
  ou approximé, une ligne (code, élément, cause) ; aucune perte silencieuse (Trillion3D compte déjà
  ses pertes par code : `unsupported`, `*-dropped`, `*-not-imported`).
- **EX-20** Proposition : l'export pourrait être **reproductible et versionné** : il enregistre la version de Trillion3D Desktop,
  celle du pivot, `FORMAT_VERSION`/`LEVEL_VERSION` visés et le commit de Trillion3D utilisé ; même
  entrée + mêmes options = mêmes octets (à l'image de la clé du compilateur).
- **EX-21** Proposition : l'export pourrait être une action du moteur au sens de la règle 3 (terminal, MCP, UTCP), avec
  progression, annulation et codes d'erreur ; l'export de l'éditeur Trillion3D l'est déjà
  (`export.game`).
- **EX-22** Proposition : l'export pourrait documenter pour le jeu exporté les contraintes d'hébergement : serveur statique avec
  requêtes Range, en-têtes COOP/COEP pour la physique threadée, `application/wasm`, WebGPU
  obligatoire, navigateurs supportés.
- **EX-23** Proposition : l'export pourrait porter la licence des assets et du code livrés (Trillion3D copie `THIRD_PARTY_NOTICES`
  et les licences de polices dans l'export) et savoir ce que la licence de Trillion3D impose à un
  jeu commercial (Q-13).
- **EX-24** Proposition : le projet pourrait posséder des **jeux d'essai** exportables de bout en bout (un niveau, un modèle
  animé, une physique, une logique WASM) pour mesurer l'écart visuel et de comportement natif ↔ web ;
  Trillion3D fournit captures et comparaisons d'images (`sdk/captures-and-image-checks.md`).

- **EX-25** À l'export web : le niveau écrit doit passer le lecteur de l'éditeur de Trillion3D : champs obligatoires par espèce d'acteur (§2.6), identifiants uniques, `parentId` nul ou antérieur, un canal par valeur de piste de séquence, une seule couche par graphe d'animation, au plus quatre matériaux de sol par terrain. Proposition : l'export vérifie ces règles avant d'écrire et nomme chaque refus au rapport, au lieu de laisser la cible refuser le fichier à l'ouverture.
- **EX-26** À peser : les blocs `world`, `foliage` et `landscape` stockent des deltas en base64 de flottants 32 bits par morceau (relief : morceaux de `grain` échantillons ; feuillage : cellules de 32 m, 11 flottants par instance) et laissent la dispersion et l'herbe à regénérer. Si le moteur natif a un autre découpage, une conversion à l'export (rééchantillonnage, regroupement en cellules) est à prévoir et à signaler.
- **EX-27** À peser : le renommage du vocabulaire de Trillion3D est fini en code et se lit à la volée (§2.6) ; la table de correspondance de l'export pourrait suivre ses tables de renommage plutôt que ses premiers noms, et écrire toujours les noms courants.

### 9.2 Questions pour le design

**Formats pivots**

Rappel : les noms d'actions et de champs de Trillion3D n'engagent pas Trillion3D Desktop (DEC-018, DEC-060). Toute voie qui passe par les actions de l'éditeur Trillion3D suppose une table de correspondance tenue par l'export.

- **Q-1** Le pivot de géométrie est-il glTF 2.0/GLB (que le compilateur lit, avec ses extensions et
  `extras`) ? Qui écrit les `extras` (`compression`, `events`, paramètres d'objet) et dans quel
  fichier ?
- **Q-2** Le pivot de **scène** : Trillion3D Desktop écrit-il directement un `t3d-level` (version 6) et un
  `.project.json`, ou pilote-t-il l'éditeur Trillion3D par ses actions MCP (`level.addActor`…), ou
  écrit-il un `.t3dworld` (placements seuls, sans lumières ni logique), ou s'appuie-t-il sur le SDK
  seul (`createWorld`, `scene.load`) avec son propre lecteur ? Chaque voie n'exporte pas les mêmes
  fonctions (voir §2, §6).
- **Q-3** Quel est le point d'entrée de l'export : le lecteur de l'éditeur (`player.js`, qui ne
  comprend que le niveau de l'éditeur et son API `@game`) ou un lecteur de Trillion3D Desktop construit sur le
  SDK ? Qui possède ce lecteur, et qui l'héberge ?
- **Q-4** Qui possède le convertisseur : un outil Rust de Trillion3D Desktop qui lance le compilateur de Trillion3D comme programme séparé (décision du 2026-11-16 : aucun code de Trillion3D n'est lié ni copié dans le dépôt natif ; la bibliothèque Rust du compilateur n'est donc pas une voie), ou un hôte tiers ? Qui lance le programme, avec quels arguments, comment lit-il ses événements et son code de sortie ?

**Logique de jeu en Rust → WebAssembly**

- **Q-5** Comment le module WASM est-il chargé et appelé dans la page : par un script TypeScript
  mince attaché à un acteur, par le lecteur lui-même, par un point d'extension à créer dans
  Trillion3D ? Quel ABI entre le Rust et l'API de jeu (handles d'acteurs, événements, requêtes
  physiques) ?
- **Q-6** Le même artefact `.wasm` doit-il tourner dans wasmtime côté natif (DEC-016, P7) **et** dans
  le navigateur ? Si oui, quelles fonctions de l'hôte (WASI, horloge, mémoire) sont communes aux
  deux hôtes ?
- **Q-7** Où tourne la logique : fil principal (comme tous les scripts de Trillion3D aujourd'hui,
  budget d'image partagé avec le rendu) ou worker (alors comment lire et écrire la scène, la physique
  étant déjà dans un worker avec 5 pas de retard de lecture) ?
- **Q-8** Hot reload, débogage et traces de pile dans le navigateur : à garder ou à abandonner pour le
  web ? Trillion3D ne désarme un script qu'après trois échecs ; la même politique pour du Rust
  (une panique WASM) ?
- **Q-9** L'état de la logique (sauvegardes, reprise de scène) est-il toujours sérialisable en JSON ?

**Ce qui n'existe pas côté Trillion3D**

- **Q-10** Quelle politique quand une fonction de Trillion3D Desktop n'a pas d'équivalent : refuser l'export,
  dégrader avec rapport, retirer ? Par classe (rendu, physique, audio, interface, logique) ? Faut-il
  une **déclaration de capacités** par projet pour décider avant l'export ?
- **Q-11** Qui comble un écart : on demande l'ajout à Trillion3D (le processus existe côté éditeur :
  `ecarts-moteur.md`, « Constat / En attendant / À ajouter au moteur »), on l'implémente côté
  Trillion3D Desktop (par exemple en convertissant en données), ou on l'exclut du sous-ensemble ?
- **Q-12** Fidélité attendue : un jeu exporté doit-il ressembler au natif (alors, quels écarts
  sont tolérés : GI, ombres, matériaux, anti-aliasing) ou seulement se comporter pareil ? Un
  mesureur d'écart visuel est-il une exigence de P7/P10 ?
- **Q-13** Licence : Trillion3D est PolyForm Noncommercial ; un jeu Trillion3D Desktop exporté vers le web est-il
  concerné ? Comment le mainteneur accorde-t-il et consigne-t-il la licence commerciale ? Le moteur
  Trillion3D est-il redistribué avec le jeu (c'est le cas de l'export de l'éditeur : dossier `engine/`) ?

**Physique, matériaux, audio, interface**

- **Q-14** La physique de Trillion3D Desktop est-elle Jolt (R-8 parle de bindings Jolt 0.3) ? Dans ce cas,
  quelle table de correspondance l'export tient-il entre les réglages du projet, qui portent nos noms
  (DEC-060), et ceux de la cible, sans reprendre les siens ? Faut-il **cuire** les colliders à l'export
  (le format `physics.json` n'est lisible que par le commit Jolt qui l'a écrit : `JOLT_COMMIT`) ou
  livrer des descriptions de formes et laisser Trillion3D cuire ? Le déterminisme natif ↔ web est-il
  exigé ?
- **Q-15** Les matériaux : se limiter à un sous-ensemble PBR exportable, ou traduire des graphes de
  matériaux Trillion3D Desktop vers le graphe de Trillion3D (qui accepte une traduction fournie par l'hôte :
  `materials.<nom>.graph` dans le job du compilateur) ? Quel est le format de matériau pivot
  (champs glTF, `.mtlx`) ?
- **Q-16** L'audio : l'export cible-t-il le module `audio` du moteur ou le mixeur de l'éditeur (deux
  chemins aujourd'hui, `ecarts-moteur.md` « Le son ») ?
- **Q-17** L'interface de jeu de Trillion3D Desktop est-elle décrite par données (le format `.ui.json` d'ADS
  rendu en DOM) ou dessinée par code ? Le moteur n'a pas d'interface propre.

**Cuisine, versions, environnement**

- **Q-18** Où et quand se compile un modèle : au cook natif de Trillion3D Desktop (lancement du programme du compilateur, jamais un lien à sa crate), à l'export, ou dans le navigateur de l'éditeur (WASM) ? Comment partager le cache
  adressé par contenu entre les deux projets ?
- **Q-19** Quelle version de Trillion3D l'export vise-t-il (commit épinglé à la manière de l'éditeur ?),
  et qui met à jour les constantes (`FORMAT_VERSION` 11, `LEVEL_VERSION` 6, `SCENE_TABLES_VERSION` 12…)
  quand elles changent ? Un export garde-t-il l'engine copié ou l'adresse d'un CDN (`trillion3d/module`) ?
- **Q-20** L'export est-il à sens unique, ou faut-il pouvoir rouvrir le niveau exporté dans l'éditeur
  Trillion3D et rapatrier les modifications ?
- **Q-21** Le réseau (P9) et les parties du monde propres à Trillion3D Desktop (coordonnées, partition) sont-ils
  explicitement hors périmètre exportable ?

- **Q-22** Les trois blocs de terrain (`world`, `foliage`, `landscape`) sont une forme d'AI Desktop Studio plus des ajouts de l'éditeur ; le moteur natif doit-il produire exactement cette forme (relief par morceaux, plus quatre matériaux de sol) ou une forme à lui convertie à l'export ?
- **Q-23** Le jeu exporté charge le module de physique du dépôt partagé : l'export fixe-t-il le commit de Jolt de la cuisson sur celui que ce dépôt épingle, et qui avertit quand ils divergent ?

---

