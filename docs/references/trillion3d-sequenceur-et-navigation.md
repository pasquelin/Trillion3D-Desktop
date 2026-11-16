# Séquenceur, navigation et IA de déplacement dans Trillion3D

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` sont des propositions de l'agent lecteur, à peser dans les designs (`docs/regles/11-trillion3d.md`).

> **État lu le 2026-11-16.** Le mainteneur corrige en ce moment ce que Trillion3D tenait d'un
> moteur tiers pris pour référence : des noms, des valeurs par défaut, des architectures
> (DEC-037). Ce que le code ou les audits disent venir d'Unreal ne se reprend pas ; ce dont
> l'origine n'est pas établie est un indice, à mesurer (T3D-9). Relire Trillion3D et remettre cette étude à jour
> avant de s'en servir (`docs/regles/11-trillion3d.md`, T3D-11).

Étude de référence pour les designs du séquenceur de cinématiques, de la navigation et de l'IA de
déplacement de Trillion3D Desktop. Sources : le moteur (`Trillion3D-Motor`, dernier commit lu `4fa3b9d2d8`) et
son éditeur (`Trillion3D-Editor`, dernier commit lu `c44c2e38`, du 2026-11-16). L'étude décrit ce
qui existe, avec ses valeurs, sans proposer d'architecture. Elle a deux parties. La partie A, le
séquenceur, existe et est riche. La partie B, la navigation et l'IA de déplacement, **n'existe pas
dans Trillion3D** : elle dit où on l'a cherchée, ce que les documents du projet en pensent, et ce
que les personnages et la physique offrent déjà.

Quand la documentation contredit le code, le code est retenu et l'écart est signalé.

Une remarque de vocabulaire : Trillion3D parle de « séquence de niveau », de « Sequencer »,
d'acteur « possédé » ou « généré » (spawnable), de « biais hiérarchique ». Ces mots viennent d'un
éditeur du marché. Ils sont employés ici pour décrire, et ne se reprennent pas dans Trillion3D Desktop (T3D-10).

---

# Partie A — Le séquenceur

## 1. Ce que c'est dans Trillion3D

Un séquenceur est un film : des acteurs liés à des pistes de clés, des plans de caméra qui disent
quelle caméra est à l'antenne, des événements que le jeu entend, des sons, des sous-séquences,
le tout sur une seule horloge.

### 1.1 Où il tourne, qui fait quoi

Le moteur (`sdk-core`, dossier du séquenceur) est un lecteur bas niveau, en secondes flottantes. Il se charge à la demande avec la famille « cinématiques » : une page qui ne joue aucune séquence n'en télécharge rien, et le noyau ne garde qu'un crochet appelé par l'image du monde. L'éditeur tient le document en microsecondes entières (`model/sequence.ts`, `sequenceEdits.ts`, `sequenceFile.ts`), le traduit en séquence du moteur (`runtime/sequenceSpec.ts`), et possède le lecteur de jeu, le gestionnaire des séquences d'une partie, les caméras de plan, les voix, la composition des sous-séquences, le panneau Sequencer et l'aperçu. Le jeu exporté embarque le même code d'exécution (« il ne connaît ni React ni l'éditeur »).

| Le moteur fait | L'éditeur fait |
|----------------|----------------|
| Jouer une séquence compilée : tête, tours, pistes de nombres, booléens, choix, couleurs, transformations, événements, sons, animation de squelette, caméra, particules ; évaluer les courbes ; une caméra de cinéma | Le fichier, le schéma, la mise à niveau ; tout ce que le moteur ne sait pas : sous-séquences, biais, acteurs générés, visée et suivi d'une caméra, fondu entre plans, liaison « Joueur », partage de la vue ; rails et grues ; démarrage, boucle, vitesse, dernière image, effets sur le jeu |

Ce partage explique la plupart des difficultés du journal (section 7). Le fichier d'écarts de l'éditeur (`docs/fr/ecarts-moteur.md`) tient la liste des demandes faites au moteur, toutes au statut « ouvert ».

## 2. Modèle de données

### 2.1 Le fichier

Une séquence est un fichier `<nom>.seq.json`, du rôle `sequences`. Il contient le schéma de
l'éditeur en JSON, et l'éditeur relit ce qu'il écrit avec le même schéma. Le format s'appelle
`trillion3d.levelSequence`, version 2. Les temps sont en microsecondes entières : « jamais de
secondes flottantes, la dérive s'accumule pendant une longue édition ». Changer la cadence ne
déplace donc jamais une clé.

La version 2 a retiré du fichier tout ce qui dit comment la séquence joue : boucle, vitesse, arrêt
sur la dernière image, démarrage automatique. Ces réglages sont désormais ceux de l'acteur « lecteur
de séquence » de la scène qui la joue (section 3.4). Un fichier de version 1 est lu sans eux, et
l'ouverture du projet les pose sur un lecteur de sa scène.

### 2.2 Les éléments

| Élément | Contenu |
|---------|---------|
| Séquence | modèle de départ (cinéma, dialogue, intro, jeu, libre), lien vers une scène de travail (ou aucune), cadence, plage de lecture, et les listes ci-dessous |
| Liaison | un acteur par son identifiant (« possédé »), ou un acteur que la séquence apporte (« généré ») ; une piste d'animation de squelette ; des pistes ; pour une caméra, trois visées facultatives. Une liaison « Joueur » pilote le pion du joueur, quel que soit l'acteur nommé |
| Piste | une propriété propre, ou un champ du moteur ; un ou plusieurs canaux ; une règle de fin (garder, ou rendre ce qui a été trouvé) |
| Canal | des clés triées, une par instant, deux extrapolations |
| Clé | temps, valeur, interpolation, mode de tangente, tangentes d'arrivée et de départ (unités par seconde), mode de poids, poids par côté |
| Plan de caméra | une caméra (de la scène ou apportée), début, durée, entrée et sortie douces, courbe de mélange |
| Événement | instant, nom, charge utile libre, fin facultative (répétiteur, dit à chaque image), directions où il part, « alors » facultatif |
| Son | fichier du projet, début, durée, décalage, volume, classe, boucle, entrée et sortie douces, courbes de volume et de hauteur |
| Sous-séquence | fichier d'une autre séquence, début, durée, décalage, biais |

**Propriétés propres** (huit) : la transformation (neuf canaux), la visibilité, l'activité d'un effet de particules, la présence d'un acteur généré (ces trois tenues de clé en clé), la position sur un rail de caméra (0 à 1), la longueur, le tangage et le lacet du bras d'une grue de caméra.

**Champs du moteur.** Une piste vise un champ nommé : du maillage, de son matériau, d'une lumière, de la caméra, ou du post-traitement de la caméra. Six types : nombre, entier (arrondi), booléen (tenu), choix (tenu ; la clé porte le rang dans la liste d'options gardée dans la piste), couleur sRGB, couleur linéaire. Pas de vecteur. « + Piste » liste chaque champ animable d'après le schéma du moteur.

**Courbes.** Interpolations : cubique, linéaire, constante (par défaut cubique ; constante pour booléen, choix, visibilité, présences). Tangentes : auto (sans dépassement, aplatie aux extremums), auto intelligent, utilisateur, cassée. Poids de poignée facultatifs par côté. Extrapolations : constante, linéaire, cycle, cycle avec décalage, oscillation, aucune. Une clé linéaire avant une cubique joue un segment cubique.

**Animation de squelette.** Une piste par modèle, en couloirs : les sections d'un couloir se suivent, les couloirs jouent ensemble et se moyennent. Une section : clip (du modèle ou fichier de mouvement), début, durée, décalage, vitesse (0,1 à 4), boucle, entrée et sortie douces, recadrages, sens inversé, poids animable. Le moteur la joue sur la couche 100, au-dessus de l'animation propre du modèle.

**Caméras.** Les visées d'une liaison de caméra : regarder une autre liaison (décalage dans le repère de la cible, vitesse de rotation), se tenir où va une autre liaison (décalage dans les axes du monde), faire le point sur une autre liaison. Elles sont appliquées à chaque image après l'écriture des pistes, par l'éditeur et non par le moteur. Un rail et une grue de caméra sont des acteurs dont la monture porte la caméra.

**Acteurs générés.** La liaison porte l'acteur entier. Il est construit au premier jeu ou saut, présent selon sa piste de présence (dans une sous-séquence, pendant sa section), retiré à l'arrêt. Il peut pendre à un autre acteur que la séquence apporte, jamais à un acteur de la scène ni en boucle : le schéma refuse. Les acteurs que seule une scène tient (départ du joueur, déclencheur, groupe, contrainte, volume sonore, lecteur de séquence) ne deviennent pas des acteurs générés.

**Sous-séquences.** Chacune joue sur son horloge, de son début plus son décalage, sur 8 niveaux au plus. Quand deux niveaux animent le même canal, ou que deux plans de caméra sont à l'antenne, le biais le plus haut l'emporte (le biais d'une section imbriquée s'ajoute à celui de sa mère) ; à égalité l'englobante l'emporte, puis la section qui commence le plus tard. La composition est une fonction pure : aperçu, mode jeu et jeu exporté composent pareil.

**Événements « alors ».** Un événement peut mener le joueur dans une autre scène ou lancer une autre séquence, sans code. Le jeu le fait à chaque passage de la tête ; l'aperçu de l'éditeur jamais.

### 2.3 Ce qui est stocké dans le projet

Le fichier de séquence (le film seul) ; l'acteur « lecteur de séquence » de chaque scène (comment elle joue, section 3.4) ; une « séquence de départ » du mode de jeu et les boutons d'interface qui jouent une séquence, avec les mêmes réglages. L'état de vue de l'éditeur (tête, zoom, sélection) n'est **jamais** dans le document, ni dans l'annulation. Les anciens noms de pistes sont convertis en pistes de champs à l'ouverture.

## 3. Lecture

### 3.1 Évaluation dans le temps (moteur)

Le monde fait avancer chaque séquence en lecture par les secondes de son image, avant les clips d'animation, pour qu'une pose soit dessinée dans la même image ; une image sans séquence parcourt un ensemble vide. À chaque mise à jour :

1. le pas est la durée d'image fois la vitesse ; un pas négatif ou nul tient la tête ;
2. vers l'avant, tant que la tête dépasse la fin : balayer les événements jusqu'à la fin, puis terminer, ou revenir au début avec le reste du pas (un tour de plus), ou s'arrêter ;
3. les événements sont dits **au balayage** : intervalle ouvert au début et fermé à la fin vers l'avant, l'inverse vers l'arrière ; l'instant de départ est inclus quand la tête est « neuve » (début de lecture, saut, arrêt, tour), jamais après une reprise de pause ;
4. chaque piste écrit sa valeur à l'instant de la tête ;
5. les répétiteurs sont dits à chaque image où la tête est dans leur fenêtre.

Chaque canal garde la dernière clé où il s'est tenu et cherche par dichotomie après un saut. Un écouteur qui déplace la tête arrête la mise à jour en cours.

**Fin.** Tenue (dernière image gardée, pistes non achevées, plan de caméra à l'antenne) ou achevée (pistes terminées, la dernière d'abord, valeurs trouvées rendues). Par défaut, le jeu garde et l'aperçu rend.

### 3.2 Courbes

Tout est en secondes et en unités par seconde. L'évaluation lit l'extrapolation hors des clés, les
tours de cycle, puis le segment : tenu, droit, cubique de Bézier à partir des tangentes, ou cubique
pondéré (résolu par la formule de Cardan). La pente minimale d'un segment est maintenue au-dessus de
zéro (un cent-millième de seconde divisé par 24 000). Les tangentes automatiques intelligentes font
au plus 10 passes, avec une tolérance de 1e-3 autour de zéro. Une clé linéaire, et une clé dont les
tangentes sont calculées, voient leurs poids remis à zéro ; une clé constante garde le poids d'arrivée.

L'éditeur **relit les courbes une seconde fois**, de façon synchrone, avec des règles identiques,
« règle pour règle » : le moteur répond par une promesse, et le panneau de courbes, « Ajouter une
clé » et l'action `levelSequence.evaluate` ne peuvent pas attendre. Un fichier de test du même nom
que la lecture synchrone (`sequenceCurve.engine.test.ts`) existe ; je ne l'ai pas lu `[à vérifier]`.

### 3.3 Synchronisation

| Avec | Comment |
|------|---------|
| Le jeu | la séquence avance par la durée d'image du monde, sur son pas fixe quand il en a un. L'éditeur réécrit l'image de chaque séquence en cours **après** les scripts et le rig du personnage (mise à jour de zéro seconde, événements du second passage ignorés), parce que le moteur la joue avant eux |
| L'horloge du monde | pause et dilatation du temps du monde s'appliquent. Le son suit : sa vitesse est la dilatation de l'horloge multipliée par la vitesse de l'auditeur, nulle si l'un des deux est en pause |
| L'audio | une voix par son, sur l'horloge de la séquence. Elle démarre où la tête se tient dans le son (décalage compris), repart d'un saut, se resynchronise au-delà de **0,5 s** d'écart (moteur ; 0,15 s côté éditeur pour décider de recaler un son gardé plutôt que le relancer), se tait quand la tête sort de la section, en pause ou vers l'arrière. La dérive se mesure en secondes de la tête depuis la dernière lecture contre l'horloge de la voix : une courbe de hauteur ne se lit donc jamais comme une dérive. Les sons en boucle ne sont jamais resynchronisés. L'auditeur du web n'émet pas d'événement de changement : son volume et sa vitesse sont relus à chaque image |

### 3.4 Boucle, saut, vitesse, précision

| Fonction | Comportement |
|----------|--------------|
| Boucle (moteur) | un nombre de tours, −1 pour sans fin, 0 pour un seul passage. Un tour tient les événements « neufs » et saute les sons |
| Vitesse (moteur) | strictement positive ; l'éditeur la borne à 16 sur le lecteur de jeu |
| Lecture arrière | existe côté moteur ; les événements portent un drapeau par direction |
| Saut (chercher) | place la tête dans la plage, écrit l'image, ne dit aucun événement ; la tête est « neuve » |
| Jouer jusqu'à | dit chaque événement rencontré, écrit la dernière image |
| Sauter la fin (côté éditeur) | le moteur n'a pas de fin à la demande : l'éditeur fait `jouer jusqu'à` la fin, met en pause, puis arrête (pistes achevées, caméra rendue) ou laisse la dernière image si le lecteur la tient |
| Précision | document : microsecondes entières ; moteur : secondes en double flottant ; aperçu : tête calée sur l'image. **Constat de lecture** : la durée d'image est arrondie à la microseconde ; à 30 images par seconde, trente images font 999 990 µs, 10 µs de moins qu'une seconde ; 25 par défaut évite le cas (40 000 µs exactes). Dérive possible sur un long plan à 24, 30, 48, 60 `[à vérifier]` |

**Le lecteur de jeu.** Un acteur « lecteur de séquence » dans la scène (ou un appel `game.playSequence`,
une séquence de départ du mode de jeu, un bouton) pilote la lecture. La fenêtre de contrôle du
script, `SequenceHandle`, offre : nom, `playing`, `time`, `duration` (en secondes depuis le début de la plage),
`loop`, `play`, `pause`, `stop`, `seek`, `skip`, `onFinished`.

| Réglage du lecteur | Plage | Défaut |
|--------------------|-------|--------|
| Quand il joue | début de scène, entrée dans un déclencheur, événement du bus, script | début de scène |
| Boucle | oui ou non | non |
| Vitesse | de plus que 0 à 16 | 1 |
| Garder la dernière image | oui ou non | non |
| Verrouiller les commandes | oui ou non | non |
| Cacher le joueur | oui ou non | non |
| Cacher le HUD (textes et messages) | oui ou non | non |
| Continuer à travers un changement de scène | oui ou non | non |
| Touche pour passer | un code de touche | aucune |
| À la fin | rien, ouvrir une scène, jouer une autre séquence | rien |
| Remplacement des liaisons | identifiant de liaison vers acteur de la scène | aucun |

Une boucle ne finit jamais d'elle-même : seule la touche pour passer la finit, et la suite
(« à la fin ») s'exécute alors. Un second appel de lecture de la même séquence arrête la première
et commence la sienne. Les lectures qui démarrent avec la scène démarrent avec la partie, pas avec
le chargement.

**Plusieurs séquences à la fois.** La partie partage sa vue : la lecture commencée en dernier a
la vue ; quand elle rend la sienne, la précédente revient à l'antenne, ou la caméra du jeu s'il n'y
en a plus. Une écriture de caméra par changement.

**Une séquence refaite en cours de lecture** (un modèle qui finit de se charger, une modification)
est replacée à sa tête, les événements posés sur cette tête ne sont pas redits, les sons gardés par
clé continuent.

## 4. Édition

### 4.1 La ligne de temps

L'onglet d'une séquence est un document à part, une séquence à la fois ; ses pistes sont dans le panneau Sequencer, montré tant que l'onglet se voit (caché, la séquence s'arrête). Le fil des sous-séquences parcourues est un fil d'Ariane. Une seule séquence joue à la fois dans l'éditeur (un jeton de lecture).

| Élément | Valeur |
|---------|--------|
| Zoom de la bande | 1 à 2 000 pixels par seconde, défaut 100 ; l'ajustement prend 96 % de la largeur |
| Cadre de lecture | barres noires à 2,39 ; 2 ; 1,85 ; 16/9 ; 4/3 ; 1 ; cadres de sécurité 93 % (action) et 90 % (titre) ; éteints par défaut |
| Aperçu | verrou sur les plans de caméra, avec le même fondu que le jeu, sans aides d'éditeur ; boucle d'aperçu distincte de celle du jeu |
| Courbes | un panneau remplace la bande : clés glissées en valeur et en temps, poignées de tangentes, vues absolue, empilée, normalisée |
| Monde de l'aperçu | la scène de travail si elle est ouverte (on emprunte son monde : une modification se voit dans les deux vues) ; sinon une scène vide propre à la séquence |

Le document est compilé en séquence du moteur (à chaque changement, **une fois par image** pendant un glissement) et le moteur l'écrit sur les objets de la scène, jamais sur le document.

### 4.2 Enregistrement de clés

- « Ajouter une clé » (S) prend l'état courant de l'acteur sélectionné : ce qu'il montre, lu avec
  une précision de quatre décimales.
- **Clé automatique** (désactivée par défaut) : une modification d'un acteur lié (poignée, Détails,
  action) pose une clé à la tête sur ce qu'elle change, au lieu de changer la scène, qui garde
  l'acteur au repos ; la piste est créée si elle n'existe pas. Un champ est « animé » ou non, et
  chaque ligne de Détails a son bouton de clé. Seuil de mouvement : un dix-millième. Un glissement
  vaut une annulation.
- Les champs saisis au glisser comptent pour une seule annulation dans tout l'éditeur.

### 4.3 Annulation

Chaque séquence est un document avec son historique : une commande est un pas, **100 pas** au plus
par document (au-delà, les plus anciens tombent, et la marque « document propre » se compare par
identité et non par compteur). Deux commandes consécutives de même identifiant fusionnent (un
glissement fait un pas). Un geste d'édition d'un acteur lié en clé automatique fait un seul pas de
la séquence. Quand la scène de travail est ouverte, la séquence partage son annulation avec elle.
La tête et le zoom restent hors de l'historique. Un fichier lu est refusé avec la raison du schéma ;
un fichier de version 1 ne s'enregistre pas tant que sa lecture n'a pas été posée sur un lecteur de
scène.

### 4.4 Actions exposées aux agents

Une cinquantaine d'actions `levelSequence.*`, par MCP, dans le registre des actions de l'éditeur.
Toute l'édition passe par des fonctions pures qui refusent « avec des mots qu'un agent peut
suivre ». Le module d'animation du projet les ouvre ou les ferme : désactivé, elles sont refusées.

Familles : lecture de l'état (list, get, evaluate, fields) ; fichier (create, set, link, settings, rangeToPlayhead) ; liaisons (bind, unbind, spawn, updateSpawn, spawnable, playerBinding, aim) ; pistes et clés (addTrack, removeTrack, addKey, removeKeys, moveKeys, editKeys, trackSettings) ; plans, événements, sons, sous-séquences (add, edit, remove de chacun, enterSub) ; animation de squelette (add, edit, remove, lanes) ; vue et transport (play, seek, selectKeys, selectSpawn, deletePicked, lockCameraCuts, letterbox, safeFrames, showCurves, autoKey, loopPreview).

Les actions de vue sont marquées sans modification du document. Du côté du jeu, un script a
`game.sequence(nom)` et `game.playSequence(nom, réglages)`, et l'API du moteur publie un schéma
(`SEQUENCE_SCHEMA`) de tous les champs avec type, défaut, bornes et sens, que l'éditeur lit.

## 5. Coût

### 5.1 Quand rien ne joue

- Le noyau du moteur ne contient que le crochet. Sans séquence en lecture, l'image parcourt un
  ensemble vide.
- La famille entière du séquenceur n'est pas téléchargée tant qu'aucune séquence n'est faite.
- Dans l'éditeur, une séquence jamais jouée ni cherchée n'est **pas faite** : elle n'a ni objet du
  moteur, ni caméra de plan, ni voix (« les nombreuses séquences qu'un jeu ne joue jamais ne coûtent
  rien »). Mais le gestionnaire appelle, à chaque image, `rewrite` pour chaque lecteur de la
  partie, ce qui parcourt ses caméras de plan : un coût linéaire dans le nombre de lecteurs, très
  petit mais non nul `[à vérifier : non mesuré]`.
- Les modèles que le moteur doit charger pour une séquence ne le sont qu'à la demande.

### 5.2 Pendant la lecture

| Mesure (non reproduite par un banc de Trillion3D Desktop ; indice) | Valeur | Source |
|--------|--------|--------|
| 200 pistes (120 courbes, 30 transformations de neuf courbes, 20 booléens, 10 choix, 10 couleurs, 10 pistes d'événements), une image, sur les nœuds du moteur | 33 µs | banc `sequence.perf.ts` du moteur |
| Les mêmes, sur des nœuds que personne n'écoute (le coût propre de la séquence) | 22 µs | idem |
| Un saut avec les mêmes 200 pistes | 43 µs | idem |

Ces trois valeurs et le test d'allocation qui suit sont des mesures rapportées : aucun banc de Trillion3D Desktop ne les reproduit et l'étude ne les a pas relancées ; ce sont des indices, à mesurer en natif (T3D-9). Le banc est publié sans oracle de valeur : les valeurs sont épinglées contre les références d'un
moteur tiers par les tests du dossier. La machine et la commande du banc ne sont pas dans la
documentation lue `[à vérifier]`.

**Zéro allocation, prouvée dans Trillion3D (mesure rapportée, non reproduite ici ; indice).** Un test fait jouer 190 pistes sur 20 000 images après chauffe : aucune
collecte du ramasse-miettes pendant la mesure, croissance du tas sous 16 octets par image pour toute
la séquence. Le moteur lit les nombres d'une action dans des champs simples et non par des
accesseurs, que la machine virtuelle appelait et empaquetait (commit du 2026-11-12).

**Autres coûts relevés dans le code de l'éditeur** :

- la séquence du moteur est recompilée à chaque modification du document, et **une fois par image
  dans l'aperçu** pendant un glissement ;
- la liaison « Joueur » recompose la piste de transformation à la première lecture avec **une clé à
  chaque image de la plage jouée** (section 7) : proportionnel à la durée, par liaison ;
- un cycle ou une oscillation dans une section de sous-séquence est posé tour par tour, plafonné à
  500 tours ;
- pendant un fondu entre deux plans, la caméra à l'antenne change deux fois par image, et le
  contrôleur de personnage est repointé à chaque fois.

## 6. Réglages

Inventaire des valeurs relevées dans le code. La colonne « Origine » dit ce que l'étude a pu établir ;
elle est reprise en section 10.

| Réglage | Plage | Défaut | Origine |
|---------|-------|--------|---------|
| Cadence d'une séquence | 1 à 240 images/s | 25 | éditeur d'origine ADS (même valeur) |
| Plage de lecture | début ≥ 0, fin > début | 0 à 5 s | ADS |
| Règle de fin d'une piste | garder, rendre | jeu : garder ; aperçu : rendre | choix de l'éditeur, valeur « rendre » donnée comme défaut du tiers |
| Plans de caméra : fondu d'entrée et de sortie | microsecondes | 0 (coupe franche) | éditeur |
| Courbe de fondu | cubique, linéaire, entrée douce, sortie douce, entrée-sortie | cubique | « celle du tiers » |
| Vitesse d'une section d'animation | 0,1 à 4 | 1 | éditeur (même borne que les clips de modèle) |
| Couche d'une piste d'animation | — | 100 | moteur |
| Volume d'un son | 0 à 4 (gain linéaire) | 1 | éditeur |
| Dérive tolérée avant resynchronisation (moteur) | secondes | 0,5 | **tiers** : la valeur est une variable de console du tiers, nommée comme telle dans le commentaire |
| Rattrapage d'un son gardé (éditeur) | secondes | 0,15 | éditeur |
| Délai avant l'arrêt d'un son gardé | millisecondes | 60 | éditeur |
| Profondeur de sous-séquences | niveaux | 8 | éditeur |
| Biais d'une sous-séquence | entier | 0 | tiers (nom et sémantique : « biais hiérarchique ») |
| Tours de cycle posés dans une section | tours | 500 au plus | éditeur |
| Passes de l'auto intelligent | passes | 10 | tiers `[à vérifier]` |
| Tolérance de l'auto intelligent | — | 1e-3 | idem |
| Vitesse du lecteur de jeu | > 0 à 16 | 1 | éditeur |
| Pas d'annulation par document | pas | 100 | éditeur |
| Objectif de caméra de cinéma : focale, ouverture, distance de mise au point, capteur | 35 mm, f/2,8, 1000 m, 23,76 × 13,365 mm | idem | **tiers** : ces valeurs sont celles d'une caméra de cinéma d'un éditeur du marché (le moteur le dit) |

## 7. Journal des difficultés

Ce qui a mal marché, pourquoi, et la correction retenue. Les sources sont le fichier d'écarts de
l'éditeur (`docs/fr/ecarts-moteur.md`), les commentaires du code et les messages de commit, avec
leurs dates.

| # | Difficulté | Cause | Correction retenue | Statut |
|---|-----------|-------|--------------------|--------|
| S1 | Chaque modification recompile toute la séquence et remet la tête à la main | le lecteur du moteur ne remplace pas les pistes en gardant sa tête | l'éditeur recompile et replace la tête ; demande `setSpec` | ouvert |
| S2 | Une piste ne joue pas dans une fenêtre | pas de fenêtre par piste, pas de piste de sous-séquence | recoupage à la main de la courbe aux bords de la section (valeur, pente, poignées exactes d'un segment pondéré), cycles posés tour par tour, 500 au plus | ouvert |
| S3 | Une couleur clé en sRGB se joue en linéaire | le moteur écrit en linéaire | conversion à l'écriture par une cible passée à la piste ; bornes tenues par ces cibles | ouvert |
| S4 | Un dépassement de cubique ou un entier entre deux clés est écrit tel quel ; une clé refusée fait échouer toute la séquence | les clés ne sont vérifiées qu'à la liaison | écriture par l'accesseur vérifié : entier arrondi, valeur refusée = la dernière acceptée, les autres pistes jouent ; champ « non défini » : piste sautée | ouvert |
| S5 | Pas de piste de vecteur ; pas de bornes sur l'angle de vue ni l'intensité d'une lumière ; pas de pas de saisie | limites de la table des champs | un nombre à la fois ; bornes dans la clé ; pas tiré de l'étendue du champ | ouvert |
| S6 | Scripts et rig écrasent caméra et acteurs après la séquence | le moteur joue les séquences avant eux | réécriture de l'image après eux (mise à jour de 0 s, événements du second passage ignorés) | ouvert (demande : point d'écriture au choix de la page) |
| S7 | Une séquence jouée remet le personnage à la caméra du plan | prêter la vue = donner au contrôleur une autre caméra | le contrôleur n'avance plus pendant un plan, retrouve la pose d'avant au retour ; l'animation lit le personnage au repos | ouvert (demande : caméra de vue distincte de celle des contrôles) |
| S8 | Pas de fondu entre deux caméras | la piste de plans pose la caméra brute | entrée, sortie, courbe par plan ; une caméra de fondu par partie, lue à la tête et non à l'horloge ; le rig avance le contrôleur sur la caméra du jeu pendant le fondu | ouvert (2026-11-14) |
| S9 | L'orbite ne suit pas une caméra hors antenne | le contrôleur d'orbite est refait à chaque changement de caméra, le glissement en cours est perdu | l'orbite n'avance pas sous un fondu | ouvert |
| S10 | Deux séquences se battent pour la vue ; le personnage est repointé deux fois par image | chaque lecture lit la caméra à rendre puis écrit son plan à chaque image | arbitre de vue : la lecture commencée en dernier l'a, la précédente revient à la fin ; une écriture par changement ; une séquence refaite passe son plan sans rendre la caméra du jeu | corrigé en trois tours de revue (2026-11-14) |
| S11 | Les clés d'une liaison « Joueur » ne jouent pas sur le pion | la piste écrit dans le repère du parent ; les clés sont posées sur une doublure qui pend ailleurs | recomposition à la première lecture : une clé à chaque image de la plage, position et échelle cubiques avec pente exacte, rotation en ligne droite | ouvert (demande : un repère par piste) |
| S12 | Un corps dynamique est téléporté à chaque image et garde sa vitesse | passer cinématique recrée le corps et perd le véhicule | le pion véhicule perd sa vitesse à chaque image, pédales lâchées ; en pause rien ne le tient (il descend lentement) | ouvert |
| S13 | Pas de fin à la demande : en pause les pistes ne s'achèvent pas | seule la mise à jour d'une tête qui joue termine | jouer jusqu'à la fin, pause, arrêt, « fin » dite une fois | ouvert (demande : `finish`) |
| S14 | Pas d'interrupteur des seules commandes du joueur | couper les contrôles met tout en pause, lâche le verrou du pointeur, fige le corps en l'air | le contrôleur tourne, le rig lit la carte au repos, vitesse du regard à 0 | ouvert |
| S15 | Une séquence refaite en cours de lecture redit ses événements et relance les dialogues | le premier balayage de la nouvelle séquence inclut l'instant de la tête | drapeau de silence sur la tête ; sons gardés par clé, repris avec 60 ms de grâce, recalés sous 0,15 s | corrigé (2026-11-12, 2026-11-14) |
| S16 | Le son dérive ou se resynchronise à tort | contexte audio de la page hors pause et dilatation ; une courbe de hauteur lue comme dérive | rythme du monde lu en un endroit ; dérive = secondes de la tête contre horloge de la voix ; auditeur relu à chaque image | corrigé (2026-11-10 et 2026-11-12) ; demande : événement de changement |
| S17 | Une piste de matériau change tous les maillages du même fichier | matériau partagé par fichier | copie propre au maillage animé ; champs propres au type joués après la première construction ; copies passées à la lecture suivante | corrigé (2026-11-14) |
| S18 | Début d'intro mangé, événement parti avant que le joueur voie quoi que ce soit | démarrage pendant le chargement | démarrage avec la partie | corrigé |
| S19 | Second changement de scène pendant un changement | un « alors », une fin, un bouton ou une porte ouvrent encore | après le lancement du changement, plus rien n'ouvre | corrigé |
| S22 | Un fichier de version 1 enregistré perd son réglage de lecture | la version 1 portait boucle, vitesse, dernière image, démarrage | lu comme version 2, réglage posé sur un lecteur de scène ; enregistrement refusé tant que non réglé | corrigé |
| S23 | Les courbes sont lues deux fois (moteur, éditeur) | réponse du moteur par promesse | copie synchrone « règle pour règle » | ouvert (demande : lecture synchrone) |
| S24 | Allocations par image dans l'animation | accesseurs appelés et empaquetés par la machine virtuelle | champs simples ; test sur 20 000 images | corrigé (moteur, 2026-11-12) |

**Tentatives abandonnées.** Le dépôt n'en tient pas de liste dédiée au séquenceur. Deux
remplacements sont notés : l'ancien format de « timeline » de l'application dont l'éditeur est
parti (« toute notion de l'ancien format de timeline est partie », 2026-11-13), et la sortie de la
boucle, de la vitesse et de la dernière image du fichier vers le lecteur (version 2). Aucun journal
d'essais rejetés n'a été trouvé `[à vérifier]`.

---

# Partie B — Navigation et IA de déplacement

## 8. Ce qui existe réellement dans Trillion3D

**Rien. Il n'existe, dans Trillion3D, ni maillage de navigation, ni recherche de chemin, ni
évitement, ni foule, ni comportement.**

### 8.1 Où on a cherché

Mots cherchés, dans le moteur, l'éditeur, le site et les documents (hors `node_modules`, `dist`,
`target`, copies de travail, sorties générées) : navmesh, nav mesh, pathfinding, crowd, steering,
behavior tree, A-star, Recast, Detour, waypoint, `nav`, `path`, `agent`, `steer`, patrol,
`moveTo`, et le nom de la classe de contrôleur d'IA du moteur tiers de référence. Dossiers lus : le code de l'éditeur (`src`), ses documents
(`docs/fr/`), les paquets `sdk-core`, `sdk-browser`, `physics-jolt-wasm`, le compilateur, les
documents `docs/PHYSICS.md`, `docs/engine/`, `docs/sdk/`.

Ce que les occurrences sont, une à une :

| Occurrence | Ce que c'est réellement |
|------------|-------------------------|
| `steer` dans les cartes d'entrées et dans la physique | la direction d'un véhicule (volant) ; dans les réglages, le budget d'image « pilote » la résolution |
| `crowd` dans la physique | une action de poupée articulée contre une foule de corps (réflexe physique) et un exemple du site |
| `a-crowd-of-characters` (exemple du site) | dix ou cent personnages qui jouent un clip en boucle : de l'animation seulement, et partielle, car chaque animation part de l'instant 0 et la foule marche au pas |
| `patrol` dans la bibliothèque de séquences | un « modèle de séquence » qui pose des clés de transformation (une patrouille jouée comme un film), sans décision |
| `path` dans le moteur | un joint qui conduit un corps le long d'un chemin lissé de points ; un chemin de fichier |

La bibliothèque de physique du moteur est Jolt, compilée en WebAssembly dans un fil de travail.
Aucune fonction de navigation de cette bibliothèque n'est exposée par le moteur.

### 8.2 Ce que les documents du projet en disent

Les documents ne parlent de la navigation que dans l'audit de parité de l'éditeur, daté du
**2026-11-05**, plus ancien que cette lecture. L'application d'origine (ADS) est l'autre côté de
la comparaison.

| Constat de l'audit | Détail |
|--------------------|--------|
| Dans le moteur | « Navmesh, pathfinding, foules : **A** » (absent) |
| Dans l'éditeur | absent aussi |
| Dans ADS | la ligne de l'audit marque **A** (absent), avec la seule note de points de passage simples : `Path`, `Patrol`, `Follow`. Ce ne sont ni un maillage de navigation, ni une recherche de chemin : le tableau ne dit pas que la navigation y est présente |
| Intention | « runtime partagé pour la requête (Recast/Detour en WebAssembly) ; **cuisson** dans l'éditeur ou le compilateur, à partir des colliders cuits (`physics.json`), à trancher » |
| Étape D8 du plan de l'audit | « Navmesh : cuisson depuis les colliders, requêtes et agents », critère d'acceptation : « un PNJ `Follow` contourne un mur » |
| Synthèse | « Seuls les volumes post-process locaux et le navmesh n'existent pas du tout » |
| Ce qui manque pour porter les personnages non joueurs | « plusieurs personnages hors caméra pour les PNJ ; le contrôleur de personnage est lié à `world.controls` » |

Aucun document ne dit quand D8 sera fait, ni si elle l'a été depuis. Le plan de l'audit classe la
navmesh dans les travaux « moteur, ou runtime partagé », et laisse la cuisson « à trancher » entre
l'éditeur et le compilateur d'assets.

### 8.3 Constat sur l'origine

La navigation n'a **pas** été reprise d'un moteur tiers : elle n'a pas été écrite. L'intention documentée est d'emprunter une bibliothèque tierce (Recast et Detour sont des noms publics). Il n'y a donc **rien à reprendre en réglages** et le journal des difficultés est vide.

## 9. Ce que les personnages et la physique offrent déjà

### 9.1 Le personnage

Le contrôleur « personnage » est le « personnage virtuel » de la physique, une capsule verticale.
**Il n'y en a qu'un par monde** : `world.controls` en tient un, et on ne prend qu'un pion à la
fois (« prendre un autre lâche le premier »). Il faut que la physique soit allumée.

| Réglage | Valeur | Origine |
|---------|--------|---------|
| Rayon, hauteur de la capsule | 0,34 m, 1,76 m | corps humain de référence |
| Vitesse de marche | 6 m/s | tiers `[à vérifier]` |
| Vitesse de saut | 4,2 m/s | tiers `[à vérifier]` |
| Pente praticable | 44,765° | **tiers** (valeur par défaut d'un moteur du marché) |
| Hauteur de marche franchie | 0,45 m | **tiers** |
| Accélération maximale, frottement au sol (8 /s), freinage, contrôle en l'air (0,05), vitesse terminale (40 m/s), un seul saut, accroupi (0,8 m), nage (3 m/s), vol (6 m/s) | 20,48 m/s² (soit 2 048 cm/s²) pour l'accélération | **tiers** : défauts en centimètres du contrôleur du marché |

La documentation du moteur nomme elle-même les noms du marché pour la plupart de ces réglages.
Ces valeurs viennent donc d'un moteur tiers pris pour référence et **ne se reprennent pas** ; les
plus parlantes pour une navigation sont la pente, la marche et la capsule, parce qu'elles
bornent ce qu'un chemin peut franchir.

**Entrée programmable.** `world.controls.input` remplace les touches : `forward`, `right` (selon
le lacet de la tête), `wishX`, `wishZ` (selon les axes du monde), `jump`, `crouch`, `up`. Une
longueur inférieure à 1 donne une marche analogique. C'est la porte par laquelle un programme
conduirait **le** personnage ; rien n'existe pour en conduire d'autres.

**Pions.** Un pion est un corps que la caméra suit, avec soit un véhicule, soit une fonction
`drive(entrée, delta)` écrite par la page. Un seul à la fois.

### 9.2 Les requêtes de collision

| Requête | Ce qu'elle fait | Précisions |
|---------|-----------------|------------|
| Lancer de rayon « exact » | atteint les triangles cuits d'un modèle compilé, ou la forme d'un corps | distance maximale par défaut = plan lointain de la caméra ; passer un corps à travers ; canal ou liste de types d'objets |
| Balayage de forme | sphère, boîte, capsule le long du rayon | utilisé par le bras de caméra, 0,12 m de rayon de sonde |
| Recouvrement | sphère, boîte ou capsule en un point | modes : tout, n'importe lequel (premier), bloquant (premier) ; renvoie les corps, s'ils bloquent, la matière |

**Filtrage.** 64 canaux : 8 du moteur (monde statique, monde dynamique, pion, visibilité,
caméra, corps physique, véhicule, destructible), 6 réservés, 50 pour le jeu. Un corps répond à
chaque canal par ignorer, recouvrir ou bloquer ; deux corps se rencontrent par la plus faible des
deux réponses. Dix-huit profils nommés.

**Asynchrone.** Les requêtes sont des promesses. La physique tourne dans un fil de travail ; une
requête lit les corps là où le dernier pas les a laissés, sans retenir de pas. Tant qu'un crochet de
pas est tenu, ce que la page lit de la simulation est l'état de **cinq pas** plus tôt
(83 ms à 60 Hz).

### 9.3 Ce que le monde cuit

- Un modèle compilé porte ses colliders cuits (`physics.json`), faits des triangles du modèle, en
  tuiles. Les tuiles se diffusent autour de chaque corps en mouvement et de l'œil, la plus proche
  d'abord, dans une limite de la moitié du budget mémoire de la physique. Une tuile sortie ne
  réveille rien.
- Un modèle partitionné crée ses corps quand la cellule qui dessine le nœud est posée et les rend
  quand elle part.
- Un modèle à peau n'a pas de collider statique : il collisionne par sa poupée. Un champ de
  hauteur a des trous que ni contact, ni rayon, ni personnage ne rencontrent (les balayages et
  recouvrements, si).
- Un décor peut renoncer à ses collisions (par modèle ou par nœud).

Pour une navigation, cela veut dire : la géométrie qui servirait à cuire existe déjà, par tuile, au
format du compilateur, mais elle n'est **pas entièrement résidente** à l'exécution, et le sol d'un
modèle à peau n'y figure pas.

### 9.4 Poupées articulées

Le moteur offre une poupée articulée avec un catalogue de comportements (96 lignes) et d'actes
(48). Parmi eux : marcher vers un point sans clip (« chancelant », « fatigué », « boiteux »), tenir
et transporter un objet, regarder un point. Ce sont des **réflexes physiques** (équilibre, pas,
réaction à un coup), pas des décisions : rien ne choisit où aller ni ne contourne un obstacle. La
section de physique les décrit longuement ; l'origine de leurs valeurs n'est pas établie `[à vérifier]`.

### 9.5 Animation

Le mélangeur du moteur offre mélange 1D et 2D, mouvement de la racine et événements de clip (graphe d'animation du 2026-11-10) ; l'éditeur n'en tire pas encore de piste de déplacement `[à vérifier]`.

---

# Pour les deux parties

## 10. Ce qui vient d'Unreal : ne se reprend pas

Les études précédentes distinguent ce que le mainteneur a réglé lui-même de ce que Trillion3D tient
d'un moteur du marché, qui est Unreal. DEC-071 : rien de ce que Trillion3D tient d'Unreal n'entre dans
Trillion3D Desktop, ni par ses noms, ni par ses valeurs, ni par son architecture, ni par son code ; « on ne copie pas : on s'inspire et on fait mieux »
(DEC-069 : Unreal est le minimum à dépasser). Une origine « à établir » n'est pas traitée comme venue
d'Unreal : c'est un indice permis, à mesurer avant tout usage (T3D-9). Voici ce que cette lecture établit
pour les deux sujets, avec, pour chaque ligne, sa classe : ce qui ne se reprend pas (le tiers), ce que le
mainteneur a fait lui-même (notions à peser, T3D-2), et ce dont l'origine reste à établir (indices).

### 10.1 Séquenceur

| Élément | Origine | Traitement |
|---------|---------|------------|
| Le lecteur du moteur (tête, tours, fin, balayage des événements, répétiteurs), les courbes (tangentes, poids, extrapolations, résolution des poids, pente minimale), la tolérance audio de 0,5 s | **tiers** : les commentaires disent que le code « est » celui du marché et en citent les fonctions et les variables de console ; les valeurs sont épinglées contre ses références par les tests | ne se reprend pas ; le séquenceur de Trillion3D Desktop se conçoit à neuf |
| Piste d'animation, couche 100, biais hiérarchique, acteurs possédés et générés, plan de caméra, caméra de cinéma et ses valeurs, rail et grue, visée | **tiers** : `audit-sequencer.md` aligne chaque fonction sur son homologue du marché | ne se reprennent pas ; les fonctions utiles se reformulent avec nos noms |
| Cadence 25, plage de 5 s, zoom, modèles de départ, bande, transport, microsecondes | l'application d'origine (ADS, autre application du mainteneur), puis choix de l'éditeur ; aucun commentaire ne les attribue à un tiers, mais rien n'établit non plus qu'il les ait mesurées | **origine à établir** : des indices permis, à mesurer en natif (T3D-9) `[à vérifier]` |
| Fichier de film et lecteur de jeu séparés (version 2), arbitre de vue, fondu de caméra, liaison « Joueur », clé automatique en un pas d'annulation, schéma publié, actions MCP, garde « zéro allocation » | **mainteneur** | notions à peser dans le design (T3D-2) |
| Valeurs de l'éditeur sans commentaire d'origine (rattrapage de 0,15 s, délai de 60 ms, plafond de 500 tours, profondeur 8, volume, vitesse du lecteur, historique de 100) | **origine à établir** : supposées « éditeur » faute de commentaire contraire | des indices permis, à mesurer en natif (T3D-9) |
| Le **journal des difficultés** (section 7) et les demandes au moteur | **mainteneur** | notions à peser ; chaque difficulté qui concerne le natif devient un cas de test ou un banc (T3D-4) |

L'éditeur a une garde de tests, nommée d'après le tiers, qui interdit de citer le marché ; le moteur le cite encore partout dans sa documentation et ses commentaires du séquenceur : la correction en cours n'y est pas encore passée.

### 10.2 Navigation et personnage

| Élément | Origine | Traitement |
|---------|---------|------------|
| Navigation, chemins, foules | **rien**, ni du mainteneur ni du tiers | à concevoir ; on peut s'appuyer sur ce que le mainteneur a écrit dans l'audit (les besoins, pas des valeurs) |
| Les réglages du contrôleur de personnage (accélération, freinage, pente, marche, contrôle en l'air…) | **tiers** : la documentation nomme les variables et les unités du marché ; 20,48 m/s² est 2 048 cm/s² converti | ne se reprennent pas |
| Prendre un pion (« possession »), le bras de caméra, ses retards | **tiers**, nommés comme tels | ne se reprennent pas |
| Les canaux, réponses et profils de collision (18 profils nommés, 64 canaux, 8 + 6 + 50) | **tiers** `[à vérifier]` | ne se reprend pas si l'origine tierce se confirme `[à vérifier]` ; à reconcevoir : ce sont les besoins qui comptent |
| Le fait que la requête soit asynchrone et décalée de cinq pas | contrainte du **web** | sans objet en natif ; limite du navigateur, qui reste à l'export (T3D-3) |

## 11. Web ou natif

| Sujet | Ce qui tient au navigateur | Ce qu'un moteur natif fait de mieux |
|-------|----------------------------|-------------------------------------|
| Horloge et ordre de l'image | l'ordre est celui de la boucle de la page : le moteur joue les séquences avant les scripts et le rig, d'où la réécriture après eux (S6) | un ordre d'étapes explicite et propriétaire, où une séquence écrit à un point choisi |
| Lecture de courbes | une réponse par promesse oblige à deux lectures (S23) | une seule lecture, synchrone, partagée entre l'édition et la lecture |
| Audio | un contexte audio de la page, sans événement de changement de l'auditeur ; dérive mesurée en secondes à la main (S16) | une horloge audio unique dont la séquence est esclave ou maîtresse, mesurable à l'échantillon |
| Fils | un fil de travail pour la physique, requêtes en promesses, état décalé de 5 pas | la physique et les requêtes dans le même processus, lues sur le même pas, en parallèle des séquences |
| Allocations | le ramasse-miettes : tout le soin porté à ne rien allouer par image (S24) | zéro allocation par construction, et prouvée par un test |
| Mémoire | tuiles de colliders partielles, budget de moitié | résidence plus large, donc données de navigation complètes |
| Navigation | une bibliothèque tierce en WebAssembly, des requêtes asynchrones | une structure de navigation partagée en lecture entre fils, requêtes en parallèle, de nombreux agents par pas |

## 12. Propositions et questions pour Trillion3D Desktop

Exigences (`EX-#`) et questions (`Q-#`), sans solution d'architecture. Les exigences sont des propositions de l'agent lecteur, que le design pèse ; les valeurs de Trillion3D sont des indices, à mesurer en natif (T3D-9) ; Desktop nomme ses notions lui-même, la correspondance avec les noms de Trillion3D relève de l'export ; rien de ce que la section 10 range du côté du tiers n'est demandé.

### Exigences du séquenceur

| Id | Exigence |
|----|----------|
| EX-1 | Proposition : un séquenceur lie des acteurs à des pistes de clés, joue des plans de caméra, des événements, des sons et des sous-séquences sur **une seule horloge**, avec les propriétés propres, les champs animables d'un objet et l'animation de squelette. À peser : la piste d'animation en couloirs, les acteurs possédés et le plan de caméra sont rapportés au tiers (10.1) ; le besoin est à reformuler avec nos noms. |
| EX-2 | Proposition : le film est un fichier à lui ; la façon de le jouer (démarrage, boucle, vitesse, dernière image, effets sur le jeu) est à part, par scène. Cette séparation de la version 2 est un choix du mainteneur (10.1). |
| EX-3 | Proposition : le temps du document est **entier** et exact ; la cadence ne déplace jamais une clé. À peser : la grille d'images ne dérive pas aux cadences usuelles (24, 30, 48, 60) ; le constat de la section 3.4 est un cas de test. |
| EX-4 | Proposition : un saut ne dit aucun événement ; un balayage dit chaque événement une seule fois, dans les deux sens, avec une règle sur l'instant de départ (début de lecture, saut, arrêt, tour). À peser : les répétiteurs dits à chaque image. Le lecteur du moteur et son balayage sont du tiers (10.1) : seul le besoin est retenu. |
| EX-5 | Proposition : une fin à la demande existe : la tête va à la fin, dit les événements du chemin, achève ou tient. Une séquence en pause peut s'achever. |
| EX-6 | Proposition : remplacer les pistes d'une séquence en cours **en gardant sa tête**, sans redire ni relancer (S1, S15). |
| EX-7 | Proposition : une piste peut ne jouer que dans une fenêtre (sous-séquences, plans) sans recoupage à la main (S2). |
| EX-8 | Proposition : l'espace des couleurs d'une piste est explicite ; les bornes d'un champ valent pour l'écriture de chaque image, pas seulement pour les clés (S3, S4). Une clé refusée ne détruit pas la séquence. |
| EX-10 | Proposition : les plans de caméra ont un fondu intégré ; **la vue appartient à un propriétaire**, que chaque séquence interroge et à qui elle rend son plan (S8, S10). Plusieurs séquences jouent à la fois sans se battre. |
| EX-11 | Proposition : le plan d'une caméra ne déplace pas le contrôleur du joueur : la caméra de vue et celle des contrôles sont distinctes (S7, S9). |
| EX-12 | Proposition : une liaison « Joueur » joue sur le pion quel que soit son repère, sans clé par image (S11). |
| EX-13 | Proposition : un corps physique peut devenir cinématique le temps d'une séquence, puis redevenir dynamique, sans être refait, ses contraintes et son véhicule gardés (S12). |
| EX-14 | Proposition : un interrupteur des seules commandes du joueur existe, le contrôleur gardé (S14). |
| EX-15 | Proposition : l'audio se synchronise par une horloge commune, la tolérance de dérive est un réglage, la dérive n'est jamais confondue avec une hauteur ou une vitesse ; le changement de pause, de rythme et de volume est un événement (S16). La tolérance de 0,5 s de Trillion3D est du tiers (10.1) : à mesurer. |
| EX-16 | Proposition : un matériau animé est propre à l'objet animé, sans image de repli (S17). |
| EX-17 | Proposition : un démarrage avec la scène attend que le monde soit montré (S18) ; aucun second changement de scène n'est lancé pendant un changement (S19). |
| EX-18 | À peser : les sous-séquences, le biais entre séquences, les acteurs générés, la visée, le suivi et la mise au point sur une autre liaison existent, ou leur absence est justifiée. Ces notions sont rapportées au tiers (10.1) : la forme est à concevoir, nos noms l'emportent. |
| EX-19 | Proposition : le séquenceur ne coûte **rien** quand aucune séquence ne joue (pas de parcours, pas de caméra, pas de voix, aucun objet fait), et **zéro allocation par image** pendant la lecture, prouvé par un test. Un banc de référence d'un cas de 200 pistes est à créer : dans Trillion3D, 33 µs, 22 µs et 43 µs, mesures non reproduites par un banc de Trillion3D Desktop, dont la machine et la commande ne sont pas établies ; indices, à mesurer en natif (T3D-9). |
| EX-20 | Proposition : chaque difficulté du journal qui concerne le natif (T3D-4) a une scène de non-régression ou un test : S1 à S19 et S22. S23 (lecture de courbes par promesse) et S24 (allocations dues au ramasse-miettes) sont propres au navigateur : sans objet en natif, aucun test du natif (section 11). S6 et S16 tiennent en partie au navigateur (section 11) : le design en juge `[à vérifier]`. |
| EX-21 | Proposition : toute action d'édition est une commande : un pas d'annulation par geste, fusion des glissements, historique borné, tête et zoom hors historique. Elle est pilotable depuis un terminal, par MCP et par UTCP, avec refus motivé. Dans Trillion3D : historique de 100 par document ; indice, à rendre réglable. |
| EX-22 | Proposition : un schéma publié dit pour chaque champ : type, défaut, bornes, sens. Les listes d'actions et de champs animables sont lisibles par un agent. |

### Exigences de la navigation et de l'IA de déplacement

| Id | Exigence |
|----|----------|
| EX-24 | Proposition : **la navigation est à concevoir, non à reprendre** : Trillion3D n'a ni valeurs ni difficultés vécues. Le design peut partir des besoins de l'audit (cuisson depuis les colliders, requêtes, agents, un personnage non joueur qui contourne un mur) et les mesurer sur la machine de référence. |
| EX-25 | Proposition : plus d'un personnage physique à la fois, hors du contrôle du joueur : le « un seul par monde » de Trillion3D n'est pas une limite du navigateur mais un état du moteur : une notion à peser, que le design n'est pas tenu de suivre (T3D-2). |
| EX-26 | À peser : un agent piloté par la même entrée que le joueur (direction, saut, accroupi), de sorte que la marche d'un personnage non joueur et d'un joueur soit un seul mécanisme. |
| EX-27 | À peser : la navigation utilise les requêtes de collision existantes (rayon, balayage, recouvrement) avec le filtrage par canal, sans second moteur de physique. |
| EX-28 | Proposition : les bornes qu'un chemin peut franchir (pente, marche, rayon et hauteur de capsule) sont des réglages déclarés, **mesurés** sur la machine de référence, non copiés des valeurs du contrôleur actuel (qui viennent d'un tiers). |
| EX-29 | À peser : la structure de navigation tient compte de la diffusion des colliders par tuile, des cellules qui entrent et sortent, des corps qui bougent et d'un sol de modèle à peau. |
| EX-30 | Proposition : les requêtes de navigation et la mise à jour des agents ne coûtent rien quand rien ne bouge, n'allouent rien dans un système chaud, et ne bloquent pas une image. |
| EX-31 | Proposition : toute action de navigation est une commande pilotable (cuire, interroger, placer un agent, lire son état). |

### Questions pour les designs

| Id | Question |
|----|----------|
| Q-1 | La séquence est-elle compilée à chaque modification (comme dans Trillion3D) ou modifiée en place ? Quelle part du coût d'édition du journal (S1, S2, S6) disparaît avec la réponse ? |
| Q-2 | Quelle unité de temps : entiers à une fréquence fixe, ou rationnels ? Qu'exige le nombre d'images par seconde non divisible (30, 60, 24) ? |
| Q-3 | Où se place l'écriture d'une séquence dans l'ordre d'une image, par rapport aux scripts, à l'animation, à la physique et au rig ? Quels événements sont dits avant et après ? |
| Q-4 | Qui possède la vue ? Comment un fondu entre deux caméras et la caméra du jeu s'exprime-t-il, et quel rôle y a le contrôleur du joueur ? |
| Q-5 | Comment une séquence agit-elle sur un corps simulé (cinématique, téléporté, contraint) et sur un véhicule ? |
| Q-6 | Les sous-séquences et le biais : garder la règle « le plus haut l'emporte canal par canal » ou en reformuler une plus simple ? Quelle profondeur ? |
| Q-8 | Quelle horloge audio et quelle tolérance de dérive ? Qui est maître ? |
| Q-9 | Reprendre la liaison « Joueur » (clés posées sur une doublure) : quelle forme prend la liaison à un acteur qui n'existe pas encore ? |
| Q-10 | Comment le format de film passe-t-il à l'export web de Trillion3D (T3D-8) ? Que perd-il, que doit déclarer la commande qui le dit ? |
| Q-12 | La navigation est-elle cuite hors ligne (compilateur d'assets, outil), au chargement, ou à la volée ? Sur quelle géométrie, entière ou tuilée ? |
| Q-13 | Une bibliothèque tierce de navigation en natif, ou un système à nous ? À trancher avec la règle de licence et la règle « nos noms ». |
| Q-14 | Un agent a-t-il un corps physique complet, un corps simplifié ou aucun corps (position intégrée seule) ? Combien d'agents le budget d'une image supporte-t-il ? |

## 13. Limites de l'étude et sources lues

### 13.1 Limites (`[à vérifier]`)

- **Numéros absents.** La numérotation a des trous : EX-9, EX-23, Q-7, Q-11, S20 et S21 sont absents. Ils ont disparu lors de la relecture du 2026-11-16 ; la raison n'a pas été consignée, et elle n'a pas pu être établie ici : le seul commit du dépôt ne porte pas ces entrées, et le texte d'avant n'est plus lisible `[à vérifier auprès du mainteneur]`. Ils ne sont pas renumérotés ; une exigence ou une difficulté de ces numéros ne doit pas être supposée.
- **Aucune spec de lecture d'Unreal n'existe** pour le séquenceur ni pour la navigation (ni pour les particules, le terrain, la végétation) : la barre à dépasser n'y est pas encore établie. Le mainteneur tranche la place de ces systèmes avec la question O-3 (DEC-051).
- Aucun banc relancé : les chiffres viennent de la documentation et des commentaires ; la machine et la commande du banc du séquenceur n'y figurent pas.
- L'audit de parité sur la navigation date du 2026-11-05 ; la recherche dans le code, faite le 2026-11-16, ne trouve rien non plus. Copies de travail et branches non fusionnées non lues : quelque chose peut y être en cours.
- Non lus en entier : les pistes de propriétés, d'animation, de particules et de transformation du moteur, les composants graphiques du panneau Sequencer, le calcul de la visée de caméra, la recomposition de la liaison « Joueur », la bibliothèque de séquences hors la patrouille.
- L'origine de plusieurs valeurs (rattrapage de 0,15 s, plafond de 500 tours, profondeur 8) est supposée « éditeur » faute de commentaire contraire ; celle des passes de l'auto intelligent est dite tierce sans preuve `[à vérifier]` ; celle des valeurs d'ADS (autre application du mainteneur) est à établir : aucun commentaire ne les attribue à un tiers, mais rien n'établit non plus que le mainteneur les ait mesurées ; ce sont des indices (T3D-9).
- Le coût d'une image sans séquence en lecture dans l'éditeur n'est pas mesuré ; je n'ai pas établi si le monde peut porter plusieurs personnages depuis l'audit.

### 13.2 Sources lues

Éditeur : les audits du séquenceur, des personnages et de la parité, le fichier d'écarts (sections du séquenceur, de la séquence sur le joueur, du fondu, de l'orbite, de la visée), la section « Les séquences » de l'architecture ; le modèle (`sequence.ts`, `sequenceFile.ts`, `sequencePlayer.ts`, `level.ts`, `curve.ts`) ; l'exécution (`runtime/sequencePlayer.ts`, `sequences.ts`, `sequenceEval.ts`, `sequencePace.ts`, `sequenceCurve.ts`, `sequenceCompose.ts`, `sequenceVoice.ts`, `sequenceCameras.ts`, `game.d.ts`) ; l'édition (`features/sequencer/actions.ts`, `autoKey.ts`, `sequencePlayback.ts`, `sequencePreview.ts`, `stores/sequencer.ts`, `core/history.ts`, `engines/timeline/viewport.ts`) ; l'historique git du séquenceur. Moteur : la documentation du séquenceur, de la physique, des contrôleurs de caméra, du format et du compilateur ; le dossier du séquenceur du moteur (lecteur, pistes d'événements, d'audio et de plans, courbes, réglages par défaut, test d'allocation), le banc du séquenceur, les modules de cinématiques ; son historique git. Recherche des mots de la navigation (8.1) dans le moteur, l'éditeur et le site.

Les listes de lecture du moteur et du site ont été limitées aux fichiers de code et de
documentation ; les fichiers générés, les paquets installés et les copies de travail ont été
ignorés.
