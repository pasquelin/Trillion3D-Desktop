# Séquenceur, navigation et IA de déplacement dans Trillion3D — partie 2/2
Index : [trillion3d-sequenceur-et-navigation.md](001-trillion3d-sequenceur-et-navigation.md)

## 10. Ce qui vient de l'app de référence : ne se reprend pas

Les études précédentes distinguent ce que le mainteneur a réglé lui-même de ce que Trillion3D tient
d'un moteur du marché, qui est l'app de référence. DEC-071 : rien de ce que Trillion3D tient de l'app de référence n'entre dans
Trillion3D Desktop, ni par ses noms, ni par ses valeurs, ni par son architecture, ni par son code ; « on ne copie pas : on s'inspire et on fait mieux »
(DEC-069 : l'app de référence est le minimum à dépasser). Une origine « à établir » n'est pas traitée comme venue
de l'app de référence : c'est un indice permis, à mesurer avant tout usage (T3D-9). Voici ce que cette lecture établit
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
- **Aucune spec de lecture de l'app de référence n'existe** pour le séquenceur ni pour la navigation (ni pour les particules, le terrain, la végétation) : la barre à dépasser n'y est pas encore établie. Le mainteneur tranche la place de ces systèmes avec la question O-3 (DEC-051).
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
