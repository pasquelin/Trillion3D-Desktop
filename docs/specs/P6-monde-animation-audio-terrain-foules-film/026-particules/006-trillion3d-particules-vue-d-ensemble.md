# Particules et effets visuels de Trillion3D — partie 1/2
Index : [trillion3d-particules.md](005-trillion3d-particules.md)

## 1. Vue d'ensemble

### 1.1 Ce que Trillion3D sait faire

Un seul système de particules, **simulé et dessiné sur le GPU**. Un émetteur est un « pool » : un anneau
d'emplacements de particules sur le GPU. Le processeur ne touche jamais une particule : il compte des
naissances et du temps, et le GPU tire chaque nouvelle particule d'un hachage de son numéro de naissance et
de la graine du pool (`modules/particles/gpu/spawnWgsl.ts`).

| Capacité | État au 2026-11-16 |
|---|---|
| Disques face caméra, souples devant la profondeur opaque | oui |
| Sprite aligné sur la vitesse, avec étirement (pluie, étincelles) | oui |
| Planche d'images animée (flipbook) | moteur oui ; **éditeur non** |
| Ruban (bande à travers les particules vivantes) | oui |
| Maillage par particule | oui |
| Formes de naissance : point, boîte, sphère, cylindre, disque ou anneau, maillage | moteur oui ; éditeur : boîte et sphère seulement |
| Courbes sur la vie : couleur, taille, rotation propre, vitesse | moteur oui ; éditeur : taille, et un fondu de couleur à deux arrêts |
| Forces : accélération, traînée, vent, bruit tourbillonnaire, attracteur, vortex, volume qui tue | oui |
| Collision avec la profondeur de l'image (rebond, arrêt, mort) | oui |
| Tri entre pools et dans un pool | oui |
| Espace monde ou local, changeable à chaud | oui |
| Horloge d'effet : pause, échelle de temps, avance, redémarrage, préchauffage | oui |
| Culling par distance et par vue ; part de débit par niveau de qualité | oui |
| Compte des vivantes lu sans attente ; module activable par monde | oui |
| Éclairage par les lumières de la scène, ombres reçues ou projetées | **non** |
| Émetteurs enfants, événements de particules, lumière émise par un effet | **non** (écarts notés) |
| Version WebGL2 | existait, **retirée** le 2026-10-07 |

### 1.2 Où ça tourne

| Étage | Où |
|---|---|
| Comptage des naissances, du temps, découpage en pas | processeur, fil principal (`sdk-core/src/modules/particles/` pour l'émetteur ; `sdk-browser/src/modules/particles/gpu/poolStep.ts` pour le pas) |
| Naissance, mouvement, forces, collision, mort | GPU, une passe de calcul chronométrée sous une étiquette à elle |
| Tri des particules d'un pool | GPU, passes de calcul (`poolSort.ts`) |
| Dessin | GPU, un dessin instancié par pool (`webgpuParticleDraw.ts`) |
| Boucles, rafales, paramètres, chargement des fichiers | éditeur, fil principal (`runtime/particles/effectInstance.ts`) |
| Compilation des programmes | arrière-plan, asynchrone ; le pool attend ses programmes |

**Aucun worker pour les particules** : aucune occurrence dans le dossier du module. Le worker du moteur
sert à la géométrie.

### 1.3 Historique

1. 2026-09-26 : premier pool (positions depuis l'émetteur, anneau, tampon d'envoi fixe), avec une version
   WebGL2.
2. 2026-10-07 : moteur WebGPU seul ; le chemin WebGL2 disparaît.
3. 2026-11-09 et -10 : refonte, naissances tirées sur le GPU sans tampon d'envoi ni travail processeur
   par particule ; formes, courbes, forces, collision, horloge, culling, tri, ruban, maillages, part de
   débit par qualité en deux jours.
4. 2026-11-12 : regroupement des pools en arènes (3.2). 2026-11-15 : les particules deviennent un module du
   monde (2.4).

## 2. Modèle de données

Deux modèles : celui du moteur (une spécification à plat par émetteur) et celui de l'éditeur (un fichier de
système avec une pile de modules par émetteur), traduit au moment du jeu.

### 2.1 Le modèle du moteur

Une spécification donnée à l'ajout, modifiable à chaud. Familles de champs : forme du pool (capacité,
naissances par image, espace) ; naissance (forme, taille, aspect, rotation, couleur, cône, vitesses,
vitesse héritée) ; vie (durée, courbes) ; forces et fin ; rendu (mélange, douceur, passe, alignement,
planche d'images, tri, ruban, maillage) ; horloge et économies ; identité (graine, position, orientation).
Unités : mètre, seconde, radian ; couleurs RVB linéaire et opacité. Le schéma complet, avec défaut et bornes
de chaque champ, est publié sous un nom unique (`PARTICLE_EMITTER_SCHEMA`) ; un test vérifie que les défauts
des commentaires sont ceux du schéma.

Règles de prise d'effet d'une mise à jour : ce dont une particule naît change **à partir de la prochaine
particule** ; le reste **tout de suite** ; un objet imbriqué (culling, vent, bruit, planche, parts de
qualité) est lu à l'ajout et à chaque mise à jour, **jamais** relu quand la page écrit dedans ensuite : les
tableaux sont copiés (D-21). Toute valeur invalide est refusée **par un nom d'erreur** là où la page
l'écrit (taux, naissance, direction, cône, mélange, taille, couleur, place, forme, planche, maillage,
courbe, force, culling, collision, temps, rafale, capacité, naissances par image, espace ; la part de
qualité, à l'image suivante, signalée une fois).

Le programme de pas et celui de dessin sont compilés **une fois par ensemble de modules** utilisés
(`moduleSet.ts`) et partagés par les émetteurs de l'ensemble : un module absent ne coûte aucun travail de
shader.

### 2.2 Les courbes

Clés (part de vie vécue de 0 à 1, valeur), interpolées linéairement, tenues avant la première et après la
dernière, multipliant la valeur de naissance ; la couleur a ses clés RGBA. Sans courbe de couleur, un fondu
linéaire « à la mort » multiplie couleur et opacité. Les courbes sont **cuites à 128 échantillons**
(`curveTable.ts`), réécrites à chaque changement. Les clés doivent être en ordre croissant : le moteur ne les
trie pas, l'éditeur le fait avant.

### 2.3 Le modèle de l'éditeur

Fichier `.particles.json`, étiqueté `trillion3d.particles`, version 1. Aucun format ouvert ne décrit un
émetteur ; l'éditeur le range avec les fichiers de configuration. Il contient :

| Élément | Contenu |
|---|---|
| Paramètres utilisateur | valeurs nommées : décimal, vecteur ou couleur ; noms uniques, `[A-Za-z_][A-Za-z0-9_]*` |
| Émetteur | identifiant, nom, activé, déterminisme, graine (entier ≥ 0), capacité facultative (1 à 1 000 000 ; absente : automatique), modules |
| Module | type, activé, liens (entrée vers nom de paramètre), champs propres |

**Dix-huit types de module**, en quatre étapes : émetteur (`emitterState`, `spawnRate`, `spawnBurst`),
naissance (`initializeParticle`, `shapeLocation`, `addVelocityInCone`), particule (`gravityForce`,
`accelerationForce`, `drag`, `windForce`, `curlNoiseForce`, `pointAttractionForce`, `vortexVelocity`,
`killParticlesInVolume`, `collision`, `colorOverLife`, `scaleSpriteSize`), rendu (`spriteRenderer`). Sont
obligatoires et uniques : `emitterState`, `initializeParticle`, `spriteRenderer`. Gravité, accélération et
rafale peuvent se répéter ; les autres sont uniques par émetteur. Un module que le moteur ne joue pas
**n'a pas de type** dans le format : aucun formulaire n'affiche un contrôle sans effet.

**Dans le document de niveau**, le système n'est pas stocké : un acteur « Effet de particules »
(`particleEffect`) porte le chemin du fichier, `autoActivate` (vrai par défaut) et des valeurs de paramètres
par nom. Un script lance un effet par `game.spawnEffect` (position, rotation en degrés, paramètres,
activation et destruction automatiques, vrais par défaut). Une séquence peut porter une piste « Actif »
(1 active, 0 désactive).

### 2.4 Le module « particles » du monde

Depuis le 2026-11-15, les particules sont un module du monde, **activé par défaut**. Éteint : un émetteur
ajouté est vérifié et gardé « déclaré » (aucun pool, aucun code demandé, aucune image demandée ; le compte
de vivantes lit 0) ; l'arrêt détache les pools et rend ce que le GPU tenait ; le redémarrage rattache les
émetteurs dans l'ordre d'ajout, chacun **depuis son début**. Côté éditeur, un projet peut l'éteindre : acteur
non offert, actions refusées.

## 3. Simulation

### 3.1 Cadence

| Valeur | Chiffre | Remarque |
|---|---|---|
| Pas maximal | **1/15 s** | une image ou une avance est découpée en pas d'au plus 1/15 s |
| Pas par pool et par image | **64** | le temps demandé en avance au-delà est repris aux images suivantes |
| Naissances par pas | au plus `emitPerFrame` (défaut : capacité) | le reste est abandonné et compté |
| Reste fractionnaire du débit | porté au pas suivant, plafonné à 1 | |

Un pool sans temps en avance, sans naissance en attente, sans particule vivante et sans débit actif **ne
lance rien et n'empêche pas la tenue de l'image** : un monde au repos ne redessine pas. Le temps demandé en
avance est **sauté** quand il ne laisse personne en vie : les secondes qui tuent toutes les particules sont
franchies sans pas, leurs naissances numérotées comme si elles avaient eu lieu, la fenêtre vidée ; un long
saut coûte au plus la dernière durée de vie. Un redémarrage remet la numérotation à zéro : **une graine et
une horloge donnent un effet identique**, quelle que soit la manière dont les pas tombent sur les images.

### 3.2 Pools et arènes

Un pool est un anneau de `capacité` emplacements de 16 flottants, soit **64 octets par particule**
(position et âge, vitesse et durée de vie, demi-largeur et demi-hauteur, rotation, rotation propre, couleur
et opacité de naissance). Rien n'est compacté : une particule dont l'âge passe la durée de vie est morte et
le GPU la saute ; chaque naissance prend le plus vieil emplacement.

Les pools vivent en **arènes** : un tampon d'état par arène, une fenêtre de 32 octets par membre (jusqu'à
**1 024 membres**), puis les emplacements de tous les membres, ceux d'un pool arrondis à un multiple de
**64** (un groupe de travail). L'arène grandit jusqu'à ce qu'une liaison de stockage tienne, et se rend
quand son dernier pool part. Par arène et par ensemble de modules, une manche coûte **quatre expéditions
de calcul** quel que soit le nombre de pools : plan des fenêtres vivantes, pas des fenêtres vivantes, pas
des naissances, repli ; les nombres de groupes sont lus par le GPU (expédition indirecte). Une image qui
ne change rien n'alloue rien sur le processeur.

| Limite | Valeur |
|---|---|
| Capacité, contrat du pool | 1 à 2^31 |
| Capacité, en pratique | ce qu'une liaison de stockage tient moins 32 Kio de tête, divisé par 64 octets : environ 2,09 millions avec la limite par défaut de la spécification WebGPU (128 Mio), calcul du relevé, `[à vérifier]` sur appareil réel ; au-delà, le pool est refusé par son nom (`PARTICLE_CAPACITY`), ses particules gardées |
| Capacité dans l'éditeur | 1 à 1 000 000 ; automatique : taux de crête × plus longue vie + rafales par boucle croisée, ×1,15, plancher 16 |
| Membres par arène | 1 024 |

### 3.3 Naissance

Chaque naissance tire ses valeurs d'un hachage entier du moteur (`mixWord`) de son numéro et de la graine.
Formes : point (normale uniforme sur la sphère) ; boîte (intérieur, ou six faces pondérées par l'aire) ;
sphère (intérieur uniforme, ou surface) ; cylindre (intérieur ou côté) ; disque (entre rayons, pondéré par
l'aire : un anneau) ; maillage (triangle tiré **par l'aire** avec une table d'alias, puis point uniforme).
La vitesse est un cône (cosinus uniforme entre celui du demi-angle et 1) fois une vitesse tirée, plus la
vitesse le long de la normale de la forme. Un émetteur qui bouge fait naître ses particules **le long du
chemin parcouru** depuis l'image précédente.

### 3.4 Mouvement et forces

Le mouvement est **exact** sous accélération constante : la position avance de (v + a·dt/2)·dt puis la
vitesse de a·dt (une version naïve perdrait 0,33 m de chute sur 2 s à 60 Hz, dit le code).

| Force | Défaut du moteur | Remarque |
|---|---|---|
| Accélération | [0, −9,8, 0] (gravité du moteur) | en monde ; l'éditeur sépare gravité et accélération et les additionne |
| Traînée | 0 | part de vitesse perdue par seconde, intégrée exactement (D-1, D-2) |
| Vent | vitesse [1,0,0], résistance 1 | air vers lequel la vitesse est tirée |
| Bruit tourbillonnaire | force 1, fréquence 1, dérive 0, graine 0 | rotationnel de trois bruits de gradient, dérivée exacte, réseau de période 256 cellules (dérive repliée sur le processeur : pas de perte de précision), champ sans divergence |
| Attracteur | force 1, rayon 0 (toute distance), décroissance 0, rayon de mort 0 | tombée en (1 − d/rayon) à la puissance de décroissance ; force négative : repousse |
| Vortex | axe [0,1,0], centre 0, vitesse 1 rad/s, attraction 0 | tourne la position **et la vitesse**, après le mouvement, avant la collision |
| Volume qui tue | boîte, taille 1, rayon 1, inversion faux | |
| Courbe de vitesse | aucune | multiplie le mouvement |

### 3.5 Collision

Elle **lit la profondeur opaque de l'image** : aucune collision avec la physique ni avec le monde, seulement
avec ce que la vue voit (`collisionWgsl.ts`). Pour une particule qui bouge :

1. prendre le point de la profondeur **un rayon devant**, le long du déplacement ;
2. lire ce point et ses voisins de droite et du bas : le plan passe par les trois, tourné vers la vue ;
3. refuser le plan si la profondeur de la particule et celle des voisins diffèrent de plus de `depthBounds`
   (5 m) : un bord de silhouette n'est pas un plan, le ciel est au-delà de toute borne ;
4. si le côté lointain de la sphère était devant le plan et que le côté proche le touche après, en s'en
   approchant : refléter la vitesse (part tangente × (1 − friction), part normale inversée × restitution),
   poser la particule au contact et la faire continuer ; avec la réponse « mort », la tuer ;
5. une particule entièrement **derrière** le plan avant et après le déplacement meurt.

Défauts : réponse rebond, restitution 0,5, friction 0 (0 à 1), échelle du rayon 1 (rayon = demi-largeur ×
échelle + biais), biais 0 m, bornes 5 m. La collision se fait après le dessin opaque, avant les
transparents, une fois par image, dans la vue principale ; un pool qui collisionne **attend une image qui
a une profondeur**.

### 3.6 Tri

- **Entre pools** (`drawOrder.ts`) : priorité (le plus bas derrière), puis de loin à près par l'origine, puis
  indice d'ordre, puis rang d'émetteur, puis ordre de création ; fusion sur listes gardées d'image en image.
- **Dans un pool** (`poolSort.ts`) : profondeur de vue ou distance à l'œil, du plus loin au plus près. Une
  passe calcule les bornes de clés de la fenêtre vivante, puis chaque emplacement vivant est classé par sa
  part de l'intervalle en **1 024 rangs** (à rang égal, ordre d'emplacement ; les morts jamais). **Sept
  expéditions** par image triée, refaites à chaque image dessinée.
- **Ruban** : trié par naissance, six expéditions, sans intervalle de clés.

Le tri est donc **approximatif** (1 024 rangs) et **par pool** : deux pools qui se recouvrent ne se trient
pas entre eux autrement que par origine, priorité, indice et rang.

### 3.7 Espace et précision

Un pool monde garde ses positions **depuis un ancrage** (la place de l'émetteur à sa création ou à son
dernier passage en monde), en double précision sur le processeur : à dix kilomètres de l'origine une
particule bouge encore d'une fraction de millimètre. Le pas ne lit jamais l'origine ; le dessin l'ajoute. Un
pool local vit dans le repère de l'émetteur. Un changement d'espace en vie re-exprime les particules en une
expédition sur la fenêtre.

## 4. Rendu

### 4.1 Types de rendu

| Type | Dessin |
|---|---|
| Disque (défaut) | bande de quatre sommets, un dessin instancié par pool ; axes droite et haut de la caméra ; tourné par rotation et rotation propre ; taille et couleur de naissance × leurs courbes |
| Sprite aligné sur la vitesse | axe haut = vitesse **vue de la caméra** ; longueur allongée de la moitié du chemin parcouru en travers de la vue pendant `stretch` secondes |
| Planche d'images | grille (1×1 par défaut) lue ligne à ligne depuis le haut gauche ; modes : une fois sur la vie, N images/s en boucle (30), image tirée à la naissance ; décalage de départ ; mélange avec l'image suivante ; la couleur de l'image multiplie celle de la particule, son opacité remplace celle du disque ; une texture par image source, mips faits la première fois, partagée entre pools |
| Ruban | deux sommets par particule ; bande perpendiculaire à la ligne précédente-suivante et à l'axe de vue ; demi-largeur = taille ; U par segment depuis la plus récente ou par âge |
| Maillage | un dessin instancié par pool, coins lus par indice dans une table de l'arène ; taille × taille, hauteur × aspect ; bascule autour d'un axe tiré à la naissance, ou axe x sur la vitesse ; faces arrière écartées ; **pas de texture** |

### 4.2 Éclairage, transparence, ombres

**Les particules ne sont pas éclairées.** Le fragment multiplie la couleur de la particule par la planche
éventuelle, applique l'exposition préalable : aucune lecture de lumière, d'ombre, de brouillard ni de
sonde. Preuves : le programme de dessin (`particlesWgsl.ts`) ne déclare aucune liaison de lumière ;
l'écart « particules éclairées » est listé dans `ecarts-moteur.md` ; la capture de la lumière du ciel
exclut les particules. La seule voie est la **lumière simple** que la page donne à l'image (point sans
ombre, qui éclaire opaques, translucides et brouillard) : **manuelle**, l'éditeur la fait poser par une
séquence ; rien ne relie une lumière à un émetteur. Ni ombre projetée ni reçue `[à vérifier : toutes les
passes d'ombre n'ont pas été relues]`.

Le **mélange** (`drawWords.ts`) : `additive` (lumière additionnée, transmittance laissée : feu, étincelles ;
l'ordre ne compte pas) ou `premultiplied` (composition alpha : fumée, poussière ; l'ordre compte). Le dessin
va dans les **cibles de translucidité**, après les transparents. Trois **passes** par pool :
`afterDepthOfField` (défaut : pas de flou de mise au point), `beforeDepthOfField` (floutée avec la scène),
`afterMotionBlur` (second jeu de cibles, composée après le lissage temporel et le flou de mouvement).

**Douceur** : chaque disque s'efface devant la profondeur opaque par (écart de profondeur le long de la
vue) / `softness` ; défaut = la plus grande taille du pool. **Résolution** : comme tous les calques de
translucidité, **100 %** de l'image par défaut, réglable de 0 à 100 % (`translucencyScreenPercentage`),
suréchantillonnage vers la profondeur la plus proche ; une image à calques d'affichage ou à canal alpha
dessine à pleine taille. **Lissage temporel** : les pools ne dessinent **aucun vecteur de mouvement** ; là
où une particule couvre le pixel l'historique suit la scène (D-11). Le calque de masque alpha redessine un
pool prémultiplié une seconde fois (D-12).

### 4.3 Coût

Le temps GPU de la passe de calcul est chronométré sous une étiquette ; le dessin n'a pas d'étiquette
séparée `[à vérifier]`. Seules mesures trouvées : celles de la revue de l'éditeur du 2026-11-10, **avant les
arènes** (viewport de l'éditeur, WebGPU, 1 600 × 1 000, Mac Apple, temps GPU d'une image) :

| Cas | Coût GPU |
|---|---|
| Scène sans particule | 7 à 9 ms |
| Un pool de 10 000 / 100 000 / 200 000 | + 0,03 / + 1 / + 1,8 ms (51 i/s au dernier) |
| 16 / 32 / 64 / 128 pools de 64 particules | + 0,5 / + 3 / + 5 / + 10 ms |
| Six modèles ensemble (≈ 1 400 particules, 46 pools) | + 0,1 à 0,2 ms |

La revue concluait : le coût suit le **nombre de pools** bien plus que le nombre de particules. Le 2026-11-12
le moteur a regroupé les pools en arènes : **ces chiffres par pool ne sont plus ceux du moteur**, et l'écart
« 0,08 ms par pool au-delà d'une douzaine » est de la même époque. Tous les chiffres de ce tableau précèdent les arènes. Aucune mesure d'après les arènes n'a été
trouvée, et le dossier de bancs du moteur (`bench/`) ne contient **aucun banc de particules** : les preuves
sont des tests GPU (8.8).

## 5. Économies

### 5.1 Culling

Testé à chaque image dessinée contre la **vue principale** (`poolCull.ts`) : au-delà de `distance` mètres de
l'œil, immédiat ; avec un `radius` (sphère où restent les particules), quand cette sphère est restée hors du
frustum `outsideView` secondes du monde (**1 s**) ; un effet créé hors vue est culled tout de suite. Sans
`cull`, jamais culled. Trois réactions :

| Réaction | Culled | Réveil |
|---|---|---|
| `asleepAndClear` (défaut) | vide le pool, **rend sa mémoire sur l'appareil**, n'émet rien (une rafale demandée alors ne fait rien) | repart du début, préchauffage compris |
| `asleep` | n'émet rien, les particules finissent leur vie | reprise de l'émission |
| `pause` | tenu tel quel, dessiné | reprise |

Un pool culled dès sa première image ne reçoit **jamais** d'état sur l'appareil.

### 5.2 Niveaux et budgets

Les particules n'ont **pas de groupe de qualité** propre : le groupe `effects` (ciel, volume de translucidité,
diffusion sous la surface) ne leur écrit aucun réglage. Le seul lien est la **part de débit par niveau**
(`qualityShare`) : une valeur finie ≥ 0 pour chacun des cinq niveaux, **1 partout par défaut**. Le monde
écrit le niveau sur chaque pool à chaque image ; le débit est multiplié par la part ; une **rafale** émet sa
part **arrondie vers le bas, une particule au moins** ; un niveau inconnu ou une part invalide **refuse le
pool** à l'image suivante (`PARTICLE_QUALITY`, signalé une fois). Aucun budget global : la somme n'est pas
bornée.

### 5.3 Hors champ, arrêt, pause

| Situation | Comportement |
|---|---|
| Pool inactif | ne lance rien, n'empêche pas la tenue de l'image |
| Pause de l'effet, échelle de temps 0, horloge du monde en pause | rien ne naît ni ne bouge, les particules sont dessinées telles quelles ; une avance demandée **avance quand même** |
| Compte des vivantes | lu sans attente : chaque groupe de travail ajoute ses emplacements vivants dans un mot, copié dans l'anneau de relecture, lu quand l'image est soumise ; **0 tant que le premier compte n'est pas arrivé** ; compte d'avant un redémarrage jeté ; un pool que personne ne lit ne coûte rien |
| Chargement d'une partie | rien ne naît ni ne tombe tant que l'horloge du monde est en pause (éditeur, 2026-11-14) |

## 6. Réglages

Noms de Trillion3D. « Défaut » : celui du moteur sauf mention.

### 6.1 Moteur

| Nom | Plage | Défaut | Effet |
|---|---|---|---|
| `capacity` | 1 à 2^31 | obligatoire | anneau ; au-delà, écrase les plus vieilles |
| `emitPerFrame` | 1 à `capacity` | `capacity` | naissances maximales par pas |
| `space` | `world`, `local` | `world` | repère des particules |
| `seed` | entier 32 bits | 1 | graine du hachage |
| `rate` | ≥ 0 | 0 | particules par seconde |
| `lifetime`, `speed` | nombre ou intervalle (vie > 0) | 1 ; 1 | secondes ; mètres par seconde |
| `direction`, `spread` | non nul ; 0 à π | [0,1,0] ; 0 | axe et demi-angle du cône |
| `active` | booléen | vrai | le débit émet ; une rafale émet toujours |
| `shape` + `offset`, `size`, `radius`, `height`, `innerRadius`, `surface` | voir 3.3 | point ; [0,0,0] ; [1,1,1] ; 1 ; 1 ; 0 ; faux | lieu de naissance |
| `size`, `aspect` | > 0 | 0,1 ; 1 | demi-largeur ; demi-hauteur sur demi-largeur |
| `rotation`, `spin` | intervalle | 0 | tour à la naissance ; rad/s |
| `color` | une ou deux couleurs | [1, 0,8, 0,5, 1] | couleur de naissance |
| `normalSpeed`, `inheritVelocity` | intervalle ; nombre | 0 ; 0 | vitesse sur la normale ; part de la vitesse de l'émetteur |
| `acceleration` | vecteur | [0, −9,8, 0] | en monde |
| courbes `colorOverLife`, `sizeOverLife`, `spinOverLife`, `speedOverLife` | clés | aucune | 128 échantillons |
| `fade` | RGBA | [1,1,1,1] | facteur de couleur à la mort sans courbe |
| `drag`, `wind`, `curlNoise`, `attractor`, `vortex`, `killVolume`, `collision` | voir 3.4 et 3.5 | voir 3.4 et 3.5 | forces et fin |
| `blend`, `softness`, `translucencyPass` | 2 ; > 0 ; 3 | `additive` ; plus grande taille ; `afterDepthOfField` | rendu |
| `align`, `stretch` | caméra ou vitesse ; ≥ 0 | caméra ; 0 | sprite |
| `flipbook` : `grid`, `frames`, `mode`, `rate`, `startFrame`, `blend` | | [1,1] ; toutes ; `life` ; 30 ; 0 ; faux | planche |
| `sort`, `sortPriority`, `sortOrderHint`, `emitterOrder` | 3 ; nombres finis | `none` ; 0 ; 0 ; 0 | tri |
| `ribbon.uv`, `mesh` (`positions`, `indices`, `facing`) | | `segments` ; ; `tumble` | ruban, maillage |
| `paused`, `timeScale`, `warmup` | booléen ; ≥ 0 ; ≥ 0 | faux ; 1 ; 0 | horloge |
| `cull` (`distance` > 0, `radius` > 0, `outsideView` ≥ 0, `reaction`) | | aucun ; aucun ; 1 ; `asleepAndClear` | culling |
| `qualityShare.<niveau>` | ≥ 0 | 1 | part de débit |

### 6.2 Éditeur

Valeurs d'un module neuf, en degrés et en hexadécimal sRGB, avec la plage du champ :

- **état d'émetteur** : boucle infinie, plusieurs ou une fois ; nombre de boucles 1 ; durée de boucle 2 s
  (≥ 0,01) ; délai 0 ; préchauffage 0 s ; cinq parts de qualité à 1 (0 à 1, pas 0,05, champs « experts »).
- **débit** : 20 par seconde (≥ 0), courbe facultative sur la boucle. **Rafale** : 20 particules à 0 s.
- **initialisation** : vie 1 à 2 s (> 0) ; taille 0,1 (≥ 0,001) ; couleur blanche ; opacité 1 (0 à 1) ;
  intensité 1 (≥ 0 ; au-delà de 1, la couleur « brille » sous le halo).
- **forme** : boîte [2,0,2] ou sphère de rayon 1, décalage 0. **Cône** : axe [0,1,0], demi-angle 15° (0 à 180),
  vitesses 1 à 2.
- **gravité** [0, −9,81, 0] ; **accélération** [1,0,0] ; **traînée** 1 ; **vent** [2,0,0] résistance 1 ;
  **bruit** force 2, fréquence 1 ; **attraction** [0,1,0], force 5 ; **vortex** axe [0,1,0], 90°/s ; **volume
  qui tue** boîte [4,4,4], rayon 2, « dehors » ; **collision** rebond, 0,5, 0, 1 ; **fondu** blanc, opacité 0 ;
  **taille sur la vie** (0 ; 1) puis (1 ; 2).
- **rendu du sprite** : additif ; douceur 0,1 ; passe `afterDepthOfField` (champ expert) ; alignement caméra ;
  étirement 0 ; dessiné en sprite, ruban ou maillage ; maillage cube, éclat, gemme ou feuille, basculant ou
  sur la vitesse ; tri aucun ; priorité 0 (champ expert).

L'éditeur **traduit** avant de parler au moteur : degrés en radians ; couleur en RVB linéaire × intensité ;
fondu en rapport fin/début par canal ; tailles, vitesses, rayons et positions × l'échelle moyenne de
l'acteur ; un acteur miroir garde le côté du cône ; un acteur réduit à un point (échelle moyenne < 1e-6) ne
fait rien naître ; l'axe de vortex nul retombe sur le haut ; une boîte qui tue garde 1e-4 au moins par axe ;
les clés de courbe sont triées. **Deux gravités** coexistent : 9,8 dans le moteur, 9,81 dans l'éditeur.

### 6.3 Lien avec les niveaux de rendu

Les niveaux de rendu (`smooth`, `balanced`, `fine`, `max`, `cinematic`) **ne changent aucune valeur de
particule**. Le seul pont est la part de débit par niveau, **1 partout par défaut** : sans part écrite par
l'auteur, `smooth` émet autant que `cinematic`. Pas de rôle propre du préréglage automatique sur les
particules. L'éditeur range les parts parmi les champs « experts » : « fixées une fois pour les plateformes
visées, rarement retouchées ».

## 7. Édition

**Créer** : « Fichier › Nouveau fichier › Système de particules » ou `particleSystem.create` depuis un modèle
(défaut : feu), dans le dossier du rôle « effets » (`Effects`). **Bibliothèque** : **758 effets** en **16
familles** (essentiels, feu, explosions, armes, impacts, fumées, météo, liquides, magie, éléments,
science-fiction, industrie, ambiance, gameplay, butin, fête), tous bâtis avec les seuls modules que le
moteur joue ; six « essentiels » : feu, fumée, étincelles, pluie, poussière, magie. **Document** : onglet
par système, liste d'émetteurs, pile de modules par étape, éditeur de courbes et de dégradé, paramètres,
détails, aperçu et chronologie. L'aperçu a son monde propre (grille, fond sombre, soleil sans ombre,
exposition fixe à 1, cadrage selon la portée des particules) ; commandes : relancer, activer, désactiver,
rafale (≤ 100 000, 50 par défaut) ; le nombre de particules affiché est le compte du moteur. Un champ qui ne
peut pas changer l'image dans l'état de la pile est **grisé avec sa raison**, jamais caché ni inerte.
**Placer** : « Placer des acteurs › Effets visuels » ou « Acteur › Effet de particules ».

**Exécution** (`createEffectInstance`) : **un émetteur = un pool pour toute sa vie** ; la capacité change sur
place, la place seule se met à jour sans rien refaire. L'instance (1) lit un plan pur (`plan.ts`) en
résolvant les liens ; (2) tient l'**horloge de boucle sur le processeur** : durée, délai, mode, rafales
croisées pendant le pas ; un pas qui dépasse un tour entier tire les rafales du tour laissé et du tour
d'arrivée, pas des tours intermédiaires ; (3) met à jour débit et activité à chaque image, courbe de débit
sur la boucle ; (4) retire les pools quand plus rien ne naît et que la plus longue vie + **0,1 s** est
passée ; (5) borne le pas d'un visionneur à **1/15 s**. Graine : déterminisme actif = graine du fichier +
nombre dérivé de l'identifiant de l'émetteur (sinon deux émetteurs de même graine volent pareil) ; inactif =
aléatoire par instance. Ordre de dessin : matière (`premultiplied`, indice 0) avant lumière (`additive`,
indice 1), puis ordre du fichier.

**Actions exposées aux agents** (registre d'actions, donc MCP ; refusées module éteint) :

| Action | Effet |
|---|---|
| `particleSystem.list`, `particleSystem.get` | lecture : systèmes, émetteurs, paramètres, modèles ; un système tel que tenu (non enregistré compris) et le problème qu'un enregistrement signalerait |
| `particleSystem.create`, `particleSystem.set` | créer depuis un modèle ; remplacer un système entier, validé par le schéma |
| `particleSystem.addEmitter`, `setEmitter`, `removeEmitter` | copie ou émetteur simple ; nom, activé, déterminisme, graine, capacité |
| `particleSystem.addModule`, `setModule`, `removeModule` | à l'index de la pile ; refus des obligatoires retirés et des uniques doublés |
| `particleSystem.setParameter`, `removeParameter`, `linkInput` | paramètres et liens |
| `particleSystem.preview` | pilote l'aperçu (restart, activate, deactivate, burst) ou lit l'état |
| enregistrer, défaire, refaire | historique **propre au fichier**, à part de celui de la scène |

Chaque édition est un pas d'historique validé par le schéma ; la description de format donnée aux agents liste
chaque module et chaque champ avec ses unités. Côté jeu : `game.effect(nom)` et `game.spawnEffect`
rendent une poignée (actif, terminé, activer avec réinitialisation, désactiver, régler et lire un paramètre,
rafale sur tous les émetteurs ou un seul, position, destruction).

