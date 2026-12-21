# Particules et effets visuels de Trillion3D — partie 2/2
Index : [trillion3d-particules.md](005-trillion3d-particules.md)

## 8. Journal des difficultés

Sources : messages de commits du moteur et de l'éditeur, tests, commentaires, deux documents d'écart. Les
identifiants D-# sont ceux de cette étude ; chaque difficulté qui concerne aussi le natif devient un cas de test ou un banc de Trillion3D Desktop (T3D-4). Celles que la section 10 range comme propres au navigateur (D-18 à D-21) sont sans objet en natif : aucun test du natif ne les couvre, et l'export n'a rien à y faire.

### 8.1 Justesse numérique

**D-1. La traînée disparaissait ou divergeait en 32 bits** (2026-11-12). Symptôme : à k·dt = 2^25 la traînée
ne prenait **rien** (« 1 moins un nombre proche de 1 » valait 0) ; à 7·2^20 la vitesse était fausse d'unités
de 2^-24 à chaque pas. Correction : au-delà de x = 0,1, la part prise par le pas est lue comme
(1 − e^(−x))/x ; au-delà de x = 16, la vitesse suit la loi exacte dont le repos vaut f/k quelle que soit
l'exponentielle ; en deçà de 0,1, « chaque bit comme avant ».

**D-2. Une petite traînée sous gravité s'annulait.** À traînée 0,2 et 144 pas par seconde, la vitesse
terminale d'une chute était fausse de 1,6e-4, et autrement sur chaque GPU : l'exponentielle WGSL peut être
fausse de trois unités de dernière place, et le repos se calait « 1/(k·dt) fois plus loin » que cette
erreur. Correction : la vitesse avance de son attraction **moins ce que prend la traînée** et se pose à f/k
même si l'exponentielle arrondit ; sous k·dt = 0,1, plus d'exponentielle, une série `1/2 − x/6 + x²/24`.
Test : lignes à k·dt 0,5, 4, 12, 100, 10^4, 20, 64 contre le float64, dans les arrondis 32 bits.

**D-3. Position sans le demi-terme.** Sans a·dt²/2 dans la position, 0,33 m de chute en moins sur 2 s à
60 Hz. Le test GPU rejoue le programme en 32 bits à 10 km de l'origine, une minute de chute sous traînée.

**D-4. Précision monde.** Les flottants 32 bits arrondissent le mouvement à dix kilomètres : ancrage double
précision (3.7), testé à 10 km.

### 8.2 Temps et rejeu

**D-5. Une avance rapide laissait vivantes des particules d'avant le saut** (2026-11-12). Les emplacements
gardaient chaque particule que le saut dépassait, vivante par son âge ; les naissances qui rebouclaient
l'anneau les repassaient et les redessinaient. Correction : emplacements effacés avant la passe, fenêtre
vidée ; le pool finit « bit pour bit » comme s'il avait traversé ces secondes.

**D-6. Les naissances sautées étaient mal comptées** (2026-11-10). Le temps sauté comptait toutes les
naissances de sa durée alors que les pas les plafonnent à la place d'une image. Correction : sauter des pas
entiers, naissances numérotées comme les pas l'auraient fait.

**D-7. Un émetteur déplacé projetait ses rafales très loin** (2026-11-10). La place d'où partent les
naissances n'était mise à jour que quand le pool avançait : un pool inactif, pausé ou endormi la gardait
périmée, et une rafale après un déplacement s'étalait sur des dizaines de mètres en héritant de **milliers de
mètres par seconde**. Correction : le pool garde où se trouvait l'émetteur à **chaque** image ; la vitesse
héritée divise par les secondes de l'image (× échelle de temps), plafonnée après un arrêt ; un déplacement
entre deux images est un **saut** (rien étalé, aucune vitesse prêtée), un déplacement dans un rappel d'image
est un mouvement.

**D-8. Une séquence qui pilote l'âge d'un effet se désynchronisait** (2026-11-15). Après un redémarrage non
demandé (réveil d'un culling, redémarrage du module) la piste croyait l'ancien âge et l'effet jouait depuis
0 jusqu'à ce que la tête recule. Correction : la poignée **compte les fois où son pool a été vidé**.

**D-9. Un pool à l'arrêt ne prenait pas les changements** (2026-11-10). Une apparence éditée pendant qu'un
pool était pausé, culled en pause ou sous une tête de séquence immobile attendait son prochain pas ; un
compte en vol écrasait le 0 d'un saut ; un pool dont les dernières images n'étaient pas comptées gardait un
compte périmé pour toujours. Correction : tout état tenu est amené au dernier changement de la page à chaque
image ; une « époque » d'état bouge chaque fois que le processeur sait la fenêtre vide.

**D-10. Un effet seul n'ouvrait pas le monde** (2026-11-10). Un monde à scène vide n'ouvrait sa session que
sur une image demandée par la page ; les particules demandaient la leur comme une caméra, qui n'ouvre rien.
Tout geste de la page sur un effet demande maintenant une image. Un canevas sans taille levait
`INVALID_VIEWPORT` et n'était jamais redemandé : il attend sa taille.

### 8.3 Dessin et lissage temporel

**D-11. Fumée et feu changeaient d'aspect quand la caméra démarrait ou s'arrêtait** (2026-11-13). Les pools ne
dessinent aucun vecteur de mouvement. Une première correction lisait la lumière de la couche nette et ne
tenait la fourchette par sa part que pendant le mouvement : l'historique s'affaiblissait caméra en marche.
Correction retenue : là où le mouvement d'une couche est inconnu, l'historique **suit la scène et rien de
plus**, comme sur image fixe ; la lumière ajoutée y est « tenue pour égarée ».

**D-12. Un pool dessiné deux fois lisait les mots du premier dessin** (2026-11-10). Le calque de masque alpha
redessine un pool prémultiplié dans le même tampon de commandes ; ses mots, écrits par la file avant l'image,
servaient aux deux. Correction : une fente de mots **par dessin**, à décalage dynamique ; test « dessiné deux
fois ».

**D-13. Mélange par multiplication ou soustraction** (2026-09-29). Ce que couvre un tel mélange se mélange en
valeur d'affichage, pour surfaces, particules et eau ; un disque d'une image sans lumière montre sa couleur
brute ; un jumeau filtré qui échoue laisse les calques bruts.

**D-14. L'ordre entre pools dépendait de l'ordre de création** (2026-11-10). Un pool refait passait en
dernier. Correction : indice d'ordre puis rang d'émetteur.

### 8.4 Collision

**D-15. La collision lisait la mauvaise texture** (2026-11-10). Elle projetait la vue sur les texels
**alloués** de la profondeur alors que l'image est dessinée en haut à gauche, à une échelle de rendu
inférieure au maximum. Correction : la taille réellement dessinée voyage dans les mots du pas (dans le
remplissage des vecteurs, sans mot de plus), texel et voisins bridés à l'intérieur ; un pool qui
collisionne attend une image qui la lui donne.

**D-16. Le premier test suivait la branche désactivée du moteur tiers.** Le correctif retient le test
« amélioré » (sphère dont le côté lointain était devant le plan et le proche l'atteint ; une particule
derrière le plan avant et après meurt). **Un choix de placement du moteur tiers est volontairement non
suivi** : il repoussait la particule le long de la normale « dans le mauvais sens » (note du code).

**D-17. Le vortex tournait la position seule, après la collision.** Il tourne aussi la vitesse, avant.

### 8.5 Mémoire, allocations (D-18 à D-21 propres au navigateur ; D-22 à D-26 concernent aussi le natif)

**D-18. Un dessin allouait** (2026-11-12) : « 48 octets par dessin avant ». Causes : distance à l'œil
recalculée, matrice lue comme nombres de types différents, `set` d'un tableau typé qui alloue, mot de ton
fusionné avec une valeur absente, échelle unitaire en tableau ordinaire. Toutes les branches du dessin ont
ensuite été mesurées (tri, listes, ruban, axes d'un pool local, maillage, planche, calques d'affichage,
masque alpha, deux mondes à tour de rôle).

**D-19. Nombres fractionnaires « boxés » par V8** (2026-11-12). « Un nombre fractionnaire ne traverse **aucun
appel** par pas : V8 en boxe un à chaque appel qu'il n'inline pas, une allocation de tas à chaque fois. » Le
plus long pas et le temps pris entier sont lus comme doubles d'un tableau ; les champs numériques du pool
sont des nombres dès la construction (`ahead` valait `undefined` d'abord) : 16 octets par pool et par image.

**D-20. La forme d'une spécification variait avec l'ordre d'écriture de la page** (2026-11-12). Les lectures
à chaque image, pour chaque pool, rencontraient autant de formes d'objet que de pages et V8 boxait : 16
octets par pool et par image. Correction : un littéral unique nomme chaque clé dans un ordre, une clé absente
vaut `undefined`, le type vérifie que le littéral est complet.

**D-21. Une spécification lue chaque image mais réécrite par la page.** Les tableaux lus chaque image (vent,
dérive, grille, accélération, fondu) sont copiés : ce que la page écrit ensuite ne change rien avant une mise
à jour.

**D-22. Intervalles et nombres mal formés.** Un nombre dans un tableau d'un élément, ou un intervalle d'un ou
trois nombres, passait la vérification et donnait au programme un mot qui n'était pas un nombre. Correction :
refus par nom là où la page écrit.

**D-23. Listes d'ordre.** Une image à quelques pools après une image à 5 000 écrivait 5 000 emplacements ;
la liste garde sa longueur et lâche ce qui dépasse.

**D-24. Tampons détruits sous une image ouverte** (2026-11-15). Tous les tampons que les particules rendent
sont **retirés**, jamais détruits sous une image encore ouverte (mots de dessin, de tri, de compte, de pas,
mot vide). L'arrêt du module ne demande l'image suivante que si la session tenait un moteur de particules ;
des essais précédents demandaient une image pour rien, ou la demandaient puis l'annulaient.

**D-25. Liaisons survivant à leur session** (2026-11-13). Deux liaisons gardaient les derniers mots du
dessin et le tampon dessous **après la fermeture de leur session** ; remplacées par une vue unique tenue
pendant que les mots vivent.

**D-26. Le coût suivait le nombre de pools** (audit du 2026-11-10, avant les arènes : 128 pools de 64 particules = + 10 ms
contre + 1 ms pour un pool de 100 000). Réponse : les arènes (2026-11-12), preuve bit pour bit. L'écart
« plusieurs émetteurs dans un pool » reste noté « en partie fait » côté éditeur.

### 8.6 Éditeur

**D-27. Les « points » d'émission multipliaient les pools** (2026-11-10). L'éditeur répartissait un émetteur
sur jusqu'à 64 pools à des endroits semés : **abandonné** au profit des formes du moteur ; la bibliothèque a
perdu sa « machinerie de places » en gardant taux et angles.

**D-28. Faire glisser un débit créait un pool tous les dixièmes de seconde** (2026-11-10), l'ancien se
retirant à côté. Correction : un pool pour la vie de l'émetteur, capacité changée sur place ; re-création,
pools retirés et saut de préchauffage supprimés.

**D-29. Pas de lumière propre à un effet.** Un flash est accompagné d'une lumière posée par une séquence ;
manquent au moteur : émetteurs enfants (traînée par fusée, explosion en fin de vol), particules éclairées,
lumière émise par un effet (`ecarts-moteur.md`). Statut « en partie fait ».

**D-30. Un maillage de particule ne se prend pas d'un modèle chargé.** Les quatre maillages offerts (cube,
éclat, gemme, feuille) sont faits par l'éditeur, enroulés vers l'extérieur pour la règle de faces arrière.

**D-31. À haut rythme, les rafales d'un émetteur qui bouge partent toutes de sa place d'alors** (écart noté,
« en partie fait »).

**D-32. Horloges divergentes sous ralenti accéléré.** Au-delà d'environ 4 pas à 60 i/s, la physique n'avance
plus aussi vite que l'horloge du monde, alors que les particules suivent le pas dilaté ; l'éditeur plafonne
le pas à une image réelle de 0,1 s (écart ouvert, côté physique).

### 8.7 Tentatives abandonnées

| Tentative | Sort |
|---|---|
| Disque en six sommets | remplacé par une bande de **quatre** ; preuve « moitiés égales, octet pour octet » sur des centaines de disques, deux mélanges |
| Un pool par émetteur d'éditeur réparti en « points » | abandonné (D-27) |
| Tampon d'envoi de particules préparées sur le processeur | abandonné le 2026-11-09 pour le tirage GPU |
| WebGL2 (demi-flottants, extension de couleur flottante, copie de profondeur sondée) | retiré le 2026-10-07 |
| Cinq tampons et trois expéditions par pool et par pas | remplacés par les arènes |
| Plusieurs émetteurs par pool | non fait ; réclamé dans les écarts |

### 8.8 Ce que les tests prouvent

Tests GPU sur un vrai appareil : `particle-step` (programme de pas en 32 bits, 10 km, une minute de chute ;
mutant « plan » vu rouge) ; `batched-step` (pools de plusieurs ensembles de modules dans une arène finissent
**comme chacun seul, bit pour bit**, et dessinés de leur place **octet pour octet** ; mutants vus rouges) ;
`disc-strip` ; `particle-lit` (couverture, douceur sur la profondeur opaque, alpha comme transmittance). Tests
d'allocation : une image qui ne change rien n'alloue rien, prouvé en octets. L'éditeur a ses tests de plan,
d'instance, de format, de champs et d'actions.

## 9. Origine des choix

### 9.1 Réglé, mesuré ou corrigé par le mainteneur (notions à peser, T3D-2)

| Choix | Preuve |
|---|---|
| Simulation et naissance 100 % GPU, hachage du numéro et de la graine ; « une graine et une horloge donnent un effet » | commit du 2026-11-09 |
| Arènes : plusieurs pools par expédition, quatre expéditions par manche, preuve bit pour bit | commit du 2026-11-12 |
| Intégration exacte de la traînée sous 32 bits (D-1, D-2) | tests contre le float64 |
| Ancrage en double précision ; saut de temps quand rien ne survit | en-têtes de code, commits des 10 et 12 |
| Naissances étalées sur le chemin ; vitesse héritée sur les secondes de l'image (D-7) | commit `8e3230b131` |
| Compte de vivantes sans attente ; pool « déclaré » module éteint ; tampons retirés (D-24) | commits du 2026-11-15 |
| Aucune allocation dans une image, prouvée en octets (D-18 à D-25) | tests d'allocation |
| Un module que le moteur ne joue pas n'existe pas dans le format ; champ grisé avec sa raison | éditeur |
| Boucle d'émetteur côté éditeur ; un pool par émetteur pour toute sa vie (D-28) | éditeur |
| Vecteur de mouvement absent assumé : l'historique suit la scène (D-11) | commits du 2026-11-13 |

### 9.2 Ce qui vient de l'app de référence : ne se reprend pas

Ce qui suit est repris de l'app de référence, le « moteur tiers » que les documents de Trillion3D citent. DEC-071 : rien de
ce que Trillion3D tient de l'app de référence n'entre dans Trillion3D Desktop, ni par ses noms, ni par ses valeurs, ni par son
architecture, ni par son code ; « on ne copie pas : on s'inspire et on fait mieux » (DEC-069 : l'app de référence est le
minimum à dépasser). Cette section ne range que ce dont un commentaire, un commit ou un audit établit l'origine : une origine
« à établir » (9.3) n'est pas traitée comme venue de l'app de référence, c'est un indice permis, à mesurer avant tout usage (T3D-9).

Le moteur écrit « comme le fait » ce moteur tiers pour presque chaque mécanisme. Ces reprises sont en cours
de correction (DEC-037).

| Élément | Ce que les documents en disent | Remarque |
|---|---|---|
| **Pile de dix-huit modules** (état d'émetteur, débit, rafale, initialisation, forme, cône, gravité, accélération, traînée, vent, bruit, attraction, vortex, volume qui tue, collision, couleur et taille sur la vie, rendu de sprite) | l'audit de l'éditeur la compare **fonction par fonction** au moteur tiers ; l'éditeur écrit que ces noms sont « ceux des éditeurs de particules professionnels » | **le découpage est celui du tiers, pas un choix mesuré** |
| Trois rendus : sprite, ruban, maillage | rapportés aux rendus du tiers | |
| Planche d'images : trois modes, mélange, décalage | rapportés à ceux du tiers | |
| Tri : mode (aucun, profondeur, distance), priorité, indice, rang d'émetteur | rapportés au mode de tri, à la priorité des translucides et à l'ordre des rendus du tiers | |
| Culling : distance, durée hors vue, trois réactions | rapportés à la scalabilité du tiers ; les réactions portent ses noms dans les commentaires | défaut `asleepAndClear` copié |
| Part de débit par niveau ; rafale arrondie bas, une au moins | rapportée au facteur de débit par niveau du tiers | défaut 1 |
| Horloge d'effet : pause, échelle, avance, redémarrage, préchauffage | rapportée aux fonctions équivalentes du tiers | |
| **Pas de 1/15 s, 64 pas par image** | le code dit que c'est le pas de préchauffage du tiers et sa recherche étalée ; le pas maximal d'un visionneur de l'éditeur est dit « le pas des pools du moteur » | **valeur d'origine tierce**, dans le moteur comme dans l'éditeur |
| **Table de courbes à 128 échantillons** | « cuite comme le fait » le tiers | **valeur d'origine tierce** |
| **Collision par profondeur : test amélioré, bornes 5 m (500 cm), restitution 0,5, échelle et biais de rayon, réponses** | rapportés aux particules GPU du tiers ; D-16 écarte volontairement une branche | **valeurs par défaut d'origine tierce** |
| Réallocation sur place d'un pool | rapportée à celle du tiers | mécanisme |
| Lot de pools par ensemble de modules (arènes) | rapporté à la répartition d'un lot d'instances du tiers | la construction (fenêtres, plan, repli, 1 024 membres) est du mainteneur ; **étendue de l'emprunt à vérifier** |
| Ordre entre pools : priorité puis loin-près par l'origine | rapporté à l'ordre des primitives translucides du tiers | |
| Piste de séquence d'effet ; compte d'instances GPU | rapportés au tiers | |

Fait de lecture : le test de l'éditeur interdit toute citation de l'app de référence dans ses sources (« référence de
conception, jamais quelque chose qu'il cite ») ; **le moteur, lui, cite son origine presque partout**.

### 9.3 Origine à établir : des indices permis (T3D-9)

Rien, ni commentaire ni commit ni audit, ne dit d'où viennent ces valeurs : elles ne sont ni établies du tiers (9.2) ni établies du mainteneur (9.1). Ce sont des **indices**, points
de départ possibles, à mesurer sur la machine de référence avant tout usage ; elles ne se traitent pas comme venues de l'app de référence.

Demi-largeur 0,1 m, vie 1 s, vitesse 1 m/s, couleur [1, 0,8, 0,5, 1] ; 1 024 rangs de tri ; 1 024 membres d'arène, fenêtre de 32 octets ; marge ×1,15 et plancher 16 de la capacité
automatique ; marge de retrait 0,1 s.

## 10. Web ou natif

| Constat | Tient au navigateur ? | Ce qu'un moteur natif fait de mieux |
|---|---|---|
| Aucun worker, comptage sur le fil principal | oui | comptage et chargement sur un thread dédié |
| Nombres boxés, formes d'objet, `set` qui alloue (D-18 à D-21) | **entièrement** | sans objet en natif : ces difficultés n'existent pas en Rust, et aucun test du natif ne les couvre ; la règle générale « zéro allocation dans un système chaud, prouvée par un test » du projet reste, mais elle ne vient pas d'elles |
| Une file, une passe de calcul | WebGPU | plusieurs files : la simulation en parallèle de l'image précédente |
| Liaison de stockage bornée (128 Mio par défaut) bornant l'arène | oui | adressage par pointeur GPU, grands tampons : capacités non bornées à ~2 millions |
| Expédition indirecte, quatre expéditions par manche | WebGPU le permet | enchaînement GPU natif, sans plan en passes |
| Pas de vecteur de mouvement par particule | choix | vecteur de vitesse écrit au dessin (Q-7) |
| Aucun éclairage ni ombre des particules | choix | éclairage par amas de lumières, brouillard et fumée volumétriques |
| Collision avec la profondeur de la vue seule | en partie (pas d'accès à la physique depuis le GPU) | champ de distance signé ou structure d'accélération partagée avec la physique |
| Compte de vivantes « quelques images plus tard » | anneau de relecture sans attente | mémoire unifiée : lecture immédiate possible |
| Compilation asynchrone, « le pool attend ses programmes » | oui | cache de pipelines sur disque |
| Pas maximal 1/15 s, onglet en arrière-plan | partiellement | pas fixe sous-multiple de l'image |

La séparation limite/choix n'est pas dite dans les documents pour l'éclairage et le vecteur de mouvement
`[à vérifier]`. Ces jugements sont ceux de l'étude, pas des mesures.

## 11. Propositions et questions pour Trillion3D Desktop

Les valeurs de Trillion3D dont l'origine n'est pas établie (9.3) sont des indices pour les défauts de Trillion3D Desktop, à mesurer (T3D-9) ; ce que le mainteneur a réglé (9.1) est une notion à peser (T3D-2) ; les valeurs de la section 9.2 ne se reprennent pas.

### 11.1 Exigences

Les exigences sont des propositions de l'agent lecteur, que le design pèse. Les valeurs de Trillion3D d'origine à établir sont des
indices, à mesurer en natif (T3D-9). Trillion3D Desktop nomme ses propres notions : la correspondance avec les
noms de Trillion3D relève de l'export. Rien de la section 9.2 n'est demandé ici.

- **EX-1.** Proposition : aucun travail processeur par particule ; le processeur compte des naissances et du
  temps ; une graine et une horloge donnent un effet identique (rejeu), vérifié par un test de redémarrage et
  d'avance.
- **EX-2.** Proposition : un effet peut être avancé, sauté, redémarré, mis en pause et ralenti sans que des
  particules d'avant le saut survivent ; à peser : qu'un saut coûte au plus la plus longue durée de vie
  (D-5, D-6).
- **EX-3.** Proposition : une traînée se pose à sa vitesse terminale théorique quelles que soient la précision
  et la cadence (D-1 à D-3), avec un banc de précision contre le calcul exact.
- **EX-4.** Proposition : un émetteur qui bouge répartit ses naissances sur le chemin parcouru et prête une
  vitesse mesurée sur les secondes de l'image ; un déplacement « téléporté » ne répartit rien et ne prête rien ;
  un pool inactif suit son émetteur (D-7).
- **EX-5.** Proposition : les positions d'un pool monde restent justes très loin de l'origine (D-4) ; la
  distance et la tolérance sont à mesurer (Trillion3D l'éprouve à 10 km : une notion du mainteneur à peser).
- **EX-6.** À peser : simuler les pools **par lots**, pour que le coût par image ne suive pas le nombre de pools
  (D-26) ; une image qui ne change rien n'alloue rien, prouvé par test. Les arènes de Trillion3D sont une
  réponse parmi d'autres, du mainteneur : une notion à peser ; les 1 024 membres sont un indice à mesurer (9.3).
- **EX-7.** À peser : le besoin de dessin que couvre Trillion3D (disque face caméra, sprite aligné sur la
  vitesse avec étirement, planche d'images, ruban, maillage, douceur devant la profondeur, mélanges additif et
  prémultiplié, passes de composition). Les trois rendus, les modes de planche et les trois passes sont rapportés
  au moteur tiers (9.2) : leur découpage ne se reprend pas. Proposition : un pool dessiné deux fois lit ses
  propres mots (D-12).
- **EX-8.** À peser : un tri entre pools et dans un pool, et un ruban trié par naissance. Le jeu de critères
  de Trillion3D (priorité, distance, indice, rang) est rapporté au tiers (9.2) ; les 1 024 rangs sont d'origine
  non établie (9.3).
- **EX-9.** À peser : l'éventail de formes de naissance que couvre Trillion3D (point, boîte, sphère, cylindre,
  disque et anneau, maillage pondéré par l'aire, surface, décalage) ; la liste et les noms sont à décider.
- **EX-10.** À peser : l'éventail de forces que couvre Trillion3D (accélération, traînée, vent, bruit sans
  divergence, attracteur, vortex, volume qui tue, courbe de vitesse). Proposition : le vortex tourne la
  vitesse avant la collision (D-17).
- **EX-11.** Proposition : la collision lit ce qui est réellement dessiné (la taille dessinée, pas l'allouée,
  D-15), refuse un plan aux voisins trop éloignés en profondeur et ne traite jamais le ciel comme une surface.
  Dans Trillion3D : bornes 5 m, restitution 0,5, échelle et biais de rayon, valeurs d'origine tierce (9.2) : elles
  ne se reprennent pas ; la valeur de Desktop se mesure.
- **EX-12.** À peser : qu'un effet hors vue puisse (a) ne rien émettre et rendre sa mémoire, (b) ne rien émettre
  et laisser vivre ses particules, (c) se figer, puis repartir proprement ; un effet culled dès sa création
  n'obtient jamais d'état. Les trois réactions et leur défaut sont d'origine tierce (9.2) : leurs noms et leur
  défaut ne se reprennent pas.
- **EX-13.** À peser : une part de débit par niveau de qualité et par émetteur, avec refus par nom d'une part
  invalide (T3D-5 ; EX-18 de l'étude des niveaux de rendu). Le mécanisme est rapporté au tiers (9.2) ; le défaut
  1 est d'origine tierce (9.2) : il ne se reprend pas (Q-16).
- **EX-14.** Proposition : le module de particules s'éteint par monde, rien ne se simule, se dessine ou se
  compile ; les émetteurs restent déclarés et repartent de leur début au rallumage.
- **EX-15.** Proposition : un compte des vivantes se lit sans bloquer une image.
- **EX-16.** Proposition : le lissage temporel ne change pas l'aspect d'un effet quand la caméra démarre ou
  s'arrête (D-11).
- **EX-17.** Proposition : tout champ s'édite à chaud ; les champs lus une fois à l'ajout sont dits ; toute valeur
  invalide est refusée par un nom d'erreur (D-22). La copie des objets imbriqués (D-21) est sans objet en natif.
- **EX-18.** Proposition : le format de système de particules (émetteurs, modules, paramètres, liens) est
  exportable vers Trillion3D, cible d'export ; le sous-ensemble exportable est défini et une commande dit ce
  qu'un export perdrait (T3D-8).
- **EX-19.** Proposition : tout est pilotable (règle n°3, `docs/regles/09-tout-pilotable.md`) : les actions de la section 7 trouvent leur équivalent
  dans Trillion3D Desktop, chaque édition est un pas d'historique, l'aperçu est pilotable. Desktop nomme ses
  modules, actions et arguments lui-même ; la correspondance avec les noms de Trillion3D (dix-huit modules,
  actions de système de particules) relève de l'export, pas d'un calque des noms.
- **EX-20.** Proposition : chaque difficulté qui concerne le natif (T3D-4) devient un cas de test ou un banc : D-1 à D-17 et D-22 à D-32. D-18 à D-21 (nombres boxés, formes d'objet, `set` qui alloue, spécification relue) sont propres au navigateur (section 10) : sans objet en natif, aucun test du natif. D-24 et D-25 (tampons détruits sous une image ouverte, liaisons survivant à leur session) touchent une durée de vie GPU qui peut exister en natif : à confirmer par le design `[à vérifier]`. La méthode
  des preuves GPU de Trillion3D (32 bits à 10 km, lots bit pour bit, octet pour octet, mutants vus rouges) peut
  servir de modèle.
- **EX-21.** Proposition : un tampon rendu n'est jamais détruit sous une image encore ouverte (D-24) ; à peser
  si la difficulté tient au navigateur seul (section 10).
- **EX-22.** Proposition : un banc de temps GPU des particules existe, avec machine, commande et commit ;
  Trillion3D n'en a aucun et ses chiffres d'avant les arènes sont périmés.

### 11.2 Questions

- **Q-1.** Un émetteur par pool, ou plusieurs émetteurs par pool ? Quelle forme d'effet, émetteurs enfants
  (traînée par fusée, explosion en fin de vol) compris ?
- **Q-2.** Un budget global de particules ou de temps GPU, en plus de la part de débit par émetteur (Q-9 de
  l'étude des niveaux de rendu) ?
- **Q-3.** Les particules sont-elles éclairées, reçoivent-elles des ombres, émettent-elles de la lumière ?
- **Q-4.** La collision lit-elle la profondeur de la vue seule, ou aussi un champ de distance, la physique ou
  une structure d'accélération ? Que fait une particule hors champ ?
- **Q-5.** Quelle limite de pool (appareil, éditeur à 1 million, mesurée) et quelle mémoire par particule
  (64 octets aujourd'hui) ?
- **Q-6.** Pas de temps fixe ou variable plafonné ; quelle valeur mesurée pour le natif (1/15 s est tierce) ?
- **Q-7.** Les particules écrivent-elles un vecteur de mouvement pour le lissage temporel et le flou de
  mouvement ?
- **Q-8.** Un tri total plutôt que 1 024 rangs par pool et l'origine entre pools ? Quelle transparence
  indépendante de l'ordre ?
- **Q-9.** Quelles valeurs par défaut : gravité 9,8 ou 9,81 (deux dans Trillion3D), taille, vie, vitesse,
  douceur, restitution, bornes de profondeur ? Celles d'origine tierce ne se reprennent pas ; Desktop mesure les siennes.
- **Q-10.** Courbes cuites à 128 échantillons (tiers) ou lues par clés ? Combien de clés, quelle
  interpolation ?
- **Q-11.** Close. Le découpage en dix-huit modules de l'éditeur vient du tiers (9.2) : il ne se reprend pas
  (DEC-037, DEC-071). T3D-6 ne demande que l'aspect et le comportement de l'éditeur, et T3D-7 ne demande plus aucun
  alignement de noms : Desktop découpe et nomme ses modules lui-même, et la correspondance avec les dix-huit
  modules de Trillion3D relève de l'export (EX-19).
- **Q-12.** Quel sous-ensemble exportable vers le web, si le natif offre plus (cylindre, disque, maillage,
  planche, courbes à plusieurs clés) ?
- **Q-13.** Offrir dans l'éditeur ce que le moteur de Trillion3D a déjà et que son éditeur n'offre pas :
  dégradé à plus de deux arrêts, planche d'images, formes cylindre, disque, maillage ?
- **Q-14.** Comment relier effets et physique (une explosion pousse des corps, un corps déclenche une
  rafale) ? Pas d'événements de particules aujourd'hui.
- **Q-15.** Comportement d'un effet pendant la pause du jeu, le chargement d'une partie et un ralenti
  (l'horloge du monde est la seule source de temps ; D-32) ?
- **Q-16.** Les parts de débit par niveau doivent-elles avoir un défaut différent de 1 ?

## 12. Limites de l'étude et sources lues

### 12.1 Limites

- **Aucun chiffre de temps après les arènes** ; aucun banc de particules dans `bench/` `[à vérifier]`.
- Éclairage et ombres déduits de ce que le dessin ne lit pas, des écarts et de l'exclusion de la capture du
  ciel `[à vérifier]` : toutes les passes d'ombre n'ont pas été relues.
- Couverture douce non relue pour le ruban et le maillage `[à vérifier]`.
- Mémoire réelle d'un grand pool et limite de liaison de l'appareil : calculées d'après la valeur par défaut
  de la spécification, non mesurées `[à vérifier]`.
- Non lus : tri générique du moteur (`gpu/sort/`), passes de calque au-delà de ce qui touche les particules,
  composants d'interface de l'éditeur (liste, dégradé, chronologie, aperçu : décrits par leurs champs et
  actions), les 758 modèles un à un, pistes de séquence et export au-delà du contrat « Actif », traductions.
- Le journal git a été lu par message (environ 177 commits moteur portant « particle », du 2026-09-24 au
  2026-11-15, une trentaine en entier ; vingt-six côté éditeur, cinq en entier) ; des fusions peuvent masquer
  l'ordre exact de quelques corrections.
- Le jugement natif (section 10) est celui de l'étude.
- **Aucune spec de lecture de l'app de référence n'existe** pour les particules (ni pour la navigation, le séquenceur, le terrain, la végétation) : la barre à dépasser n'y est pas encore établie. Le mainteneur tranche la place de ces systèmes avec la question O-3 (DEC-051).
- Non lus : `graphify-out`, la copie du moteur compilée dans l'éditeur, `node_modules`.

### 12.2 Sources lues

Moteur : `docs/engine/particles.md` ; `docs/sdk/canvas-camera-and-teardown/particles-emitters-spawning-with-the-worlds-frames.md` ;
passages particules de `docs/engine/modules.md`, `transparent-surfaces.md`, `temporal-antialiasing.md`,
`docs/sdk/resolution-of-the-translucent-layers.md`, `docs/sdk/lights/simple-lights.md`, `docs/sdk/sequencer.md`,
`docs/engine/rules-across-files.md` ; `sdk-core/src/modules/particles/` (émetteur, pool, modules, bornes,
forme, enregistrement de spécification, vérifications) ; `sdk-core/src/llm/particleEmitterSchema.ts` ;
`sdk-browser/src/modules/particles/` (pas, culling, part de qualité, forces, collision, naissance, programme
de pas, état, programme de dessin, arènes, cadre, ordre, mots de dessin, cibles, courbes) ;
`tests/gpu/particles/` (en-têtes) ; journal git du moteur.

Éditeur : `docs/fr/audit-particules.md`, `ecarts-moteur.md` (particules, bibliothèque, ralenti),
`bibliotheque.md`, `guide.md` (effets) ; `src/model/particleSystem.ts`, `particleTemplates.ts`,
`particleLibrary/recipes.ts` ; `src/runtime/particles/plan.ts`, `effectInstance.ts`, `effects.ts` ;
`src/runtime/game.d.ts` ; `src/features/particles/actions.ts`, `moduleFields.ts`, `previewWorld.ts` ;
`src/model/level.ts` (acteur) ; un essai d'absence du nom de l'app de référence ; journal git de l'éditeur.

Études de Trillion3D Desktop consultées pour les renvois : `trillion3d-niveaux-de-rendu.md` (2.9, EX-18, Q-9),
`docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md`.
