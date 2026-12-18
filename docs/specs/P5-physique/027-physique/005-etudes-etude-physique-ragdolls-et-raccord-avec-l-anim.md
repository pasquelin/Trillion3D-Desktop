# Étude R&D : la physique d'un jeu à 120 images par seconde — partie 3/6
Index : [etude-physique.md](002-etudes-etude-physique.md)

### 2.14 Ragdolls et raccord avec l'animation

**Ce qui se fait.** Jolt propose des ragdolls animés avec « clés dures » (corps cinématiques),
« clés molles » (vitesses sur des corps dynamiques), des moteurs qui tirent la pose, une
correspondance entre squelettes de détail différent, et un filtre de groupes de collision **[source :
dépôt et documentation de Jolt]**. Le banc d'échelle de Jolt est justement fait de ragdolls (3 680
corps avec moteurs actifs). En recherche, le contrôle physique de personnage par apprentissage :
DeepMimic (2018), DReCon (Bergamin et Clavet, 2019 : contrôleur cinématique plus politique
apprise de retour), SuperTrack (Ubisoft La Forge, 2021 : modèle du monde appris), MaskedMimic
(2024), « HIL » (Peng et autres, 2026) **[source : résultats de recherche ; je n'ai pas lu ces
papiers : non vérifié pour leurs chiffres]**.

**Pour nous.** **[inférence]** Le ragdoll actif de DEC-133 se bâtit sur ce que le solveur doit
déjà offrir : des **moteurs à ressort amorti** (réglage fréquence et amortissement, comme les
contraintes molles de 2.2), des sous-pas par îlot, des limites d'articulation stables et un sommeil
par îlot. Chose à prévoir dans P5 pour que P6b réussisse : (a) une interface « pose cible par
articulation » qui ne passe pas par une copie par os et par image ; (b) des **niveaux de détail**
de ragdoll (squelette réduit loin du joueur, comme la correspondance de squelettes de Jolt) ; (c)
une limite de budget de ragdolls actifs (les autres se figent ou s'endorment). Les approches
apprises (DReCon, SuperTrack) sont un pari : elles demandent un chantier d'inférence que le plan
n'a pas ; on ne les met pas au chemin critique.

### 2.15 Les requêtes de scène en lots

**Ce qui se fait.** Jolt : lancers de rayon, formes contre formes, lancers de forme, requêtes de
phase large seule ; ces requêtes de collision et le chargement par lots peuvent tourner **en
parallèle de la simulation** ; pendant `Update` tous les verrous de corps sont pris ; les rappels de
contact et d'activation s'exécutent sur plusieurs fils et doivent être en lecture seule **[source :
dépôt et documentation de Jolt]**. Pour le multifil, l'interface avec verrous est faite d'un tableau
de verrous par hachage ; deux corps verrouillés en ordre inverse peuvent bloquer, d'où
`BodyLockMultiRead` **[source : documentation de Jolt]**. Le banc du plugin Rapier mesure une
« rafale de requêtes » : Rapier 5,9 ms, Box3D 6,7 ms, Jolt 26,4 ms (2026-08-08, matériel et
nombres non donnés, voir 2.7).

**L'écart.** La spec pose Q-4 (verrou ou instantané), Q-5 (politique pour les composants de
mouvement), Q-6 (qui possède l'accélérateur). P5 liste « requêtes depuis plusieurs threads et leurs
verrous » comme point d'attention. T-IA-7 de P6d ajoute « perception en lots à budget (rayons
groupés) ».

**Recommandation.** **[inférence]** Une interface **en lots** faite pour les données : une entrée en
colonnes (origines, directions, distances, filtres), une sortie en colonnes (distance, normale,
identifiant), exécutée comme des tâches de l'ordonnanceur sur un **instantané versionné** des
arbres (publié à la fin du pas, lisible sans verrou par tous), avec un budget en rayons par image
et un indicateur « résultat de l'image précédente » quand le budget est dépassé. Pas de verrou sur
le chemin d'une image (règle `07-conventions-rust`). Les composants de mouvement, le contrôleur
léger, les roues et la perception des PNJ empruntent tous cette seule porte. Mesure : banc
« requêtes en lots » (rayons par ms et par cœur, avec 1 à N cœurs).

### 2.16 Le débogage et la visualisation

**Ce qui se fait.** Jolt a un moteur de dessin de débogage et un enregistreur d'état ;
l'application de test sort **un hash des positions et rotations finales** de la scène, qui sert de
test de déterminisme **[source : page PerformanceTest de Jolt]**. Box3D annonce enregistrement et
rejeu **[source : dépôt]**. La spec du dépôt (le contrat vu à travers le moteur physique de l'app de référence) parle de visualisation par canaux
activables et d'enregistrement relisible hors du jeu (spec, section 13).

**Recommandation.** **[inférence]** Un format d'enregistrement du monde physique (état + entrées par
pas) relisible dans l'éditeur, pas à pas, en arrière ; un hash d'état par pas, publié par la
commande de diagnostic et comparé entre machines en CI (T-ECS-6) ; l'affichage de débogage
(formes, contacts, îlots, axes, vitesses, couleur « endormi ») comme un module de dessin de
débogage commun avec P3b. Tout cela se pilote par commande (règle n°3).

