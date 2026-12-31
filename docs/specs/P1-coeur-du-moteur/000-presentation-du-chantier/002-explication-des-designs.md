# P1 : les huit plans, en mots simples

> Pour le mainteneur, à la porte STOP-design de P1 (2026-11-19). Cette page présente les huit
> designs de l'ancien dossier des designs (archive) ; elle ne les remplace pas et ne décide rien. En cas d'écart, le
> design fait foi.

## L'essentiel, en cinq lignes

- Valider un plan, c'est dire que le code de cette partie du moteur peut démarrer.
- Un point qui attend une mesure a déjà un choix par défaut, écrit dans le plan, avec le test qui le
  confirmera (DEC-223).
- Si une mesure donne tort au défaut, on le change plus tard, souvent par un simple réglage, sans
  refaire le plan.
- Aucune question ne reste ouverte : DEC-224 les a toutes tranchées, selon le conseil.
- Les huit se valident ensemble : les premiers lots du socle les attendent tous (voir en bas de page).

## 1. Le socle : mémoire, temps, maths, modules (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`)

**À quoi ça sert.** C'est ce sur quoi tout le reste s'appuie : la mémoire, les identifiants, le temps
exact, les maths, le journal, et le choix des modules qu'un jeu embarque.

**Ce que ça apporte.** Aucune demande de mémoire au système pendant une image, dans tout le moteur
et pas seulement dans le rendu. Un module que le jeu n'a pas choisi n'est ni compilé ni livré.

**Par défaut en attendant les mesures.**
- Le temps est calculé en entier sur 128 bits quand c'est nécessaire, et en 64 bits sinon.
- L'allocateur de mémoire est la version 3 de `mimalloc` ; les gros tampons passent par un bloc direct.
- Les maths viennent de `glam` et `wide` ; le journal a un anneau par fil d'exécution.

**Le code commence par** `core-L0` (les crates neuves), puis `core-L1` (types de base), `core-L2`
(maths), `core-L3` (mémoire) et `core-L4` (collections).

## 2. Les réglages (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`)

**À quoi ça sert.** Chaque valeur du moteur est un réglage déclaré une fois, avec son défaut, ses
bornes et son unité, lisible et modifiable par commande.

**Ce que ça apporte.** Six sources dans un ordre fixe : on
sait toujours qui a posé une valeur. Lire un réglage dans un calcul coûte ce que coûte
la lecture d'un champ ordinaire.

**Par défaut en attendant les mesures.**
- Un système lit une copie publiée du réglage, prise une seule fois par exécution.
- Les fichiers du joueur passent par notre propre lecteur et écrivain JSON.
- Les petits travaux de fond des réglages tournent en classe « économie ».

**Le code commence par** `reglages-L1` (déclarations, sources, profils), qui attend les autres
validations, puis `reglages-L2` (la macro).

## 3. L'espace de travail et ses outils (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, §15, §15)

**À quoi ça sert.** C'est la chaîne d'outils du développeur : les contrôles de `tools/check.sh`, la
mesure des temps de build, la vérification des crates, le contrôle des valeurs en dur.

**Ce que ça apporte.** Les règles du build sont des données lues sans rien exécuter ; aucun cycle
entre crates n'est toléré. Le critère est la vitesse de la boucle d'essai du développeur.

**Par défaut en attendant les mesures.**
- Aucun cache de build partagé entre arbres de travail.
- L'éditeur de liens du système sous macOS, `lld` sous Linux et Windows ; compilateur stable.
- Les outils, dont la conformité, sont écrits en Rust ; `tools/check.sh` reste un simple lanceur.

**Le code commence par** le lot `core-LT`, livré en sept passes, jamais deux à la fois : d'abord
`core-LT1` (graphe des crates et features), puis `core-LT2` (série de mesure du build).

## 4. L'ordonnanceur (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`)

**À quoi ça sert.** Il répartit tout le travail du processeur entre les cœurs de la machine.

**Ce que ça apporte.** Le nombre de travailleurs est une règle sur ce que la machine permet, et non
un nombre figé ; il suit les changements en marche. Une tâche ne demande aucune mémoire, et un
travailleur sans travail dort.

**Par défaut en attendant les mesures.**
- Notre propre boucle de tâches, et non une bibliothèque.
- Les travailleurs de fond : classe « repos » sous macOS, « économie » ailleurs.
- Une erreur grave dans un système le suspend, sans arrêter le jeu.

**Le code commence par** `ordonnanceur-L0`, qui attend les autres validations.

## 5. Le rythme de l'image (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`)

**À quoi ça sert.** Il fait avancer le temps : le monde avance par pas fixes (120 par seconde par
défaut), puis l'image et le son sont produits sans que les étages s'attendent.

**Ce que ça apporte.** Un mouvement plus régulier et une latence plus courte : aucun étage n'en
attend un autre. Une scène immobile ne coûte presque rien, et un rejeu redonne exactement le même monde.

**Par défaut en attendant les mesures.**
- Le rattrapage d'un retard dure au plus 67 ms ; les fondus durent 67 et 33 ms, à toute cadence.
- Pas de double tampon : seules les entités qui ont bougé sont copiées vers l'image.
- Le conducteur attend avec la veille standard du système.

**Le code commence par** `frame-L0` (une coquille), puis `frame-L1`, qui attend `reglages-L1`.

## 6. Le monde du jeu, les entités et leurs données (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`)

**À quoi ça sert.** C'est ce qui contient les données d'un jeu pendant qu'il tourne : les entités, leurs
composants, les requêtes, le suivi de ce qui change.

**Ce que ça apporte.** Créer des milliers d'entités par image sans verrou. Ce qui n'a pas changé ne
coûte rien à ceux qui le lisent, et aucune pause ne grandit avec la taille du monde.

**Par défaut en attendant les mesures.**
- Notre propre rangement des données, et non la bibliothèque `hecs`.
- Une position est une seule colonne de trois nombres de 64 bits.
- L'adresse d'une cellule du monde tient sur 64 bits.

**Le code commence par** `ecs-L1` (le premier lot, qui attend `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), puis
`ecs-L2` et `ecs-L3`.

## 7. Les commandes (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`)

**À quoi ça sert.** Toute action du moteur est une commande, jouable depuis un terminal, par MCP et par
UTCP, avec une seule déclaration.

**Ce que ça apporte.** Une déclaration donne trois surfaces identiques, avec un code d'erreur stable
et un message qui dit quoi corriger. Sans client connecté, aucun fil ni aucune mémoire ne sont employés.

**Par défaut en attendant les mesures.**
- Le réveil du moteur par une commande peut prendre 12 microsecondes au plus (cible : 5).
- Les échanges locaux passent par une socket de domaine Unix à tampons de 256 Kio.
- Le fil de liaison tourne en classe « économie » ; la recherche est d'abord un classement par mots,
  puis une table de synonymes (`commandes-L10`).

**Le code commence par** `commandes-L1` (le registre et la porte d'exécution), puis `commandes-L2`.

## 8. Le document de scène (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`)

**À quoi ça sert.** C'est ce que l'éditeur ouvre et enregistre, et ce que le jeu charge ; les commandes
et l'annulation le modifient.

**Ce que ça apporte.** Une scène s'ouvre et s'enregistre dans un budget de temps fixé et mesuré, avec un fichier
lisible que git peut fusionner objet par objet et champ par champ.

**Par défaut en attendant les mesures.**
- Le format est du TOML 1.0, lu par une bibliothèque ordinaire ; pas de lecteur à nous.
- La fusion se fait champ par champ avec notre propre code.
- Chaque enregistrement attend que le disque ait vraiment écrit (`persist.sync = full`).

**Le code commence par** `scene-L0` (une coquille, après les autres validations), puis `scene-L1`.

## Les huit fichiers à valider

1. `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
2. `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
3. `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (son ancien texte (archive), §15)
4. `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
5. `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
6. `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
7. `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
8. `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`

## Pourquoi les huit ensemble

`core-L0` attend `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` ; `core-L0b`, et tout ce qui s'appuie dessus, attend
les huit. Valider les huit d'un coup permet au code de partir sans attente.
