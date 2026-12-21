# Spec — Monde ouvert : partition, streaming de cellules, lointain, couches, grande précision

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-19 |
| **Modules de l'app de référence parcourus** | Engine (World Partition, Level Streaming, HLOD, Data Layers, Level Instance, Actor Partition), Core (coordonnées de grand monde), Chaos Core (type réel), Net Core (vecteurs quantifiés), UnrealEd et WorldPartitionEditor (constructeurs, régions chargées, carte réduite), greffons PCG, FastGeoStreaming, LevelStreamingPersistence, InstancedActors |
| **Design associé** | `003-monde-ouvert-sommaire-et-validation.md` de ce dossier |

Cette étude décrit ce que voit et obtient la personne qui fait un grand monde avec Unreal. Elle ne
contient ni code, ni nom de fichier, de classe, de fonction ou de variable d'Unreal. Les noms de
fonctionnalités publiques (World Partition, Data Layers, HLOD, One File Per Actor, Level Instance,
Large World Coordinates, PCG) servent seulement à dire de quoi on parle. La trace de lecture est dans
`.ue-ref/lecture/monde-ouvert.md` (non versionnée), avec la trace plus ancienne `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`.
« Unreal » nomme l'app de référence : le concurrent à battre, jamais un modèle (DEC-069).

## 1. Périmètre

Cette étude couvre :

- la partition d'un monde en cellules sur des grilles, et le rangement des objets dans ces cellules ;
- les sources de streaming, le choix des cellules voulues, la file de chargement, l'activation et la
  désactivation des cellules ;
- le lointain (HLOD) : construction, bascule, échauffement, destruction ;
- les couches de contenu (Data Layers), y compris celles qu'un contenu additionnel injecte ;
- les sous-mondes réutilisables (Level Instances) ;
- un fichier par objet (One File Per Actor) et l'édition d'un monde plus grand que la mémoire ;
- les grandes coordonnées (Large World Coordinates) et l'ancien recentrage d'origine ;
- le streaming côté serveur ;
- les objets posés par règles à l'exécution (génération PCG autour des sources) et leur sauvegarde.
  C'est la demande `R-TV-20` de la spec du terrain (030).

Elle laisse à d'autres specs :

| Sujet | Spec |
|---|---|
| lecture des blocs, paquets, résidence des assets, contenu téléchargé | 017 chargement des assets |
| format de scène, tranches par identifiant, projection partielle, écarts de cellule (format) | 006 scènes et sauvegarde |
| relief, végétation, graphe de placement, fiche d'objet posé | 030 terrain et végétation |
| pertinence réseau par cellule, chargement daté chez le client | 028 réseau |
| niveaux de rendu (qualité par machine) | 369 niveaux de rendu |
| géométrie à détail infini (hiérarchie de grappes) | 021 géométrie à détail infini |
| édition à plusieurs | 366 travail en équipe |
| navigation et foules | spec `pnj-navigation-et-foules` (à écrire) |
| corps physiques et régions de simulation | 027 physique |

## 2. Rôle du système

Dans Unreal, la partition du monde permet un monde que la mémoire ne tient pas en entier. Elle sert
le joueur (le monde apparaît autour de lui), le serveur (il garde ce que voient ses clients) et
l'auteur (il édite une partie du monde à la fois). Responsabilités :

1. **Ranger** chaque objet du monde dans une cellule d'une grille, au moment de la cuisson.
2. **Choisir** les cellules voulues à partir de sources (joueurs, caméras, objets marqués).
3. **Charger** les cellules voulues sans bloquer, dans un ordre de priorité.
4. **Activer** les cellules chargées : leurs objets entrent dans le monde simulé et visible.
5. **Remplacer** au loin les cellules absentes par des représentations simples (HLOD).
6. **Commuter** des couches de contenu pendant le jeu (par exemple une version « en ruine »).
7. **Réutiliser** des morceaux de monde (sous-mondes) placés plusieurs fois.
8. **Situer** les objets en double précision dans un monde de très grande taille.
9. **Laisser éditer** un monde plus grand que la mémoire, à plusieurs, sans conflit de fichier.
10. **Faire naître** à l'exécution les objets posés par règles autour des sources.

Le reste du moteur en dépend : la navigation (tuiles par cellule), la physique (corps statiques
par cellule), le réseau (ce que voit un client), le rendu (ce qui est présent), la sauvegarde.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| World Partition | partition du monde | un seul monde, découpé en cellules à la cuisson |
| runtime grid / partition | grille de partition | taille de cellule, portée de chargement, priorité, propriétés |
| streaming cell | cellule | unité de chargement et d'activation |
| streaming source | source de streaming | position, rotation, forme, état visé, priorité, vitesse |
| loading range | portée de chargement | distance où une cellule est voulue |
| Data Layer | couche de contenu | ensemble d'objets commutable : déchargé, chargé, actif |
| External Data Layer / Content Bundle | couche injectée | couche ajoutée par un greffon ou un contenu additionnel |
| HLOD | lointain | représentation simple d'une cellule absente |
| HLOD layer | couche de lointain | règle de construction (instances, fusion, simplification, approximation, à soi) |
| One File Per Actor | un fichier par objet | chaque objet du monde dans son fichier |
| Level Instance | sous-monde placé | un niveau placé plusieurs fois, fondu dans la partition ou chargé à part |
| Packed Level Actor | sous-monde figé | sous-monde dont la géométrie est fondue en instances |
| Large World Coordinates | grandes coordonnées | positions en double, rendu par tuile et décalage |
| World Origin Rebasing | recentrage d'origine | ancien système, lié à l'ancienne composition de monde |
| PCG runtime generation | génération autour des sources | objets posés par règles, nés près des sources, nettoyés plus loin |
| FastGeo streaming | géométrie sans objet | géométrie statique extraite des objets à la cuisson (expérimental) |
| minimap | carte réduite | image de dessus du monde dans l'éditeur |

## 4. Flux de bout en bout

### 4.1 Un joueur traverse le monde (cas courant)

1. **Cuisson.** Le cuiseur range chaque objet dans une cellule. Une grille à plusieurs niveaux reçoit
   l'objet au niveau dont la cellule le contient (avec une tolérance d'un quart). Un objet sans
   position (règles du jeu, objets globaux) va dans une cellule toujours chargée. Les objets liés
   (références fortes) vont ensemble. Chaque cellule devient un paquet.
2. **Sources.** À chaque image, le thread de jeu lit les sources : le joueur, les composants marqués,
   les sources du code. La position est quantifiée (4 m environ) et la rotation aussi (10°
   environ) ; une empreinte de toutes les sources dit s'il faut recalculer.
3. **Cellules voulues.** Si l'empreinte change, le moteur cherche les cellules touchées par la forme
   de chaque source, dans un arbre spatial statique construit au début du jeu. Il en tire deux listes :
   cellules à charger, cellules à activer. Le calcul peut partir sur une tâche de fond (option éteinte
   par défaut).
4. **File.** Le moteur trie les cellules : priorité de la source, niveau de grille le plus haut d'abord,
   priorité de la grille, puis distance pondérée par l'angle de vue. Il lance au plus **4**
   chargements de cellule à la fois sur un client.
5. **Chargement.** Chaque cellule se charge comme un niveau en streaming : lecture asynchrone du
   paquet, création des objets.
6. **Ajout au monde.** Sur le thread de jeu, le moteur ajoute un seul niveau à la fois, par étapes,
   dans un budget de temps (5 ms par défaut, plus si priorité) : composants, réseau, initialisation de
   chaque objet, finalisation. Le code de chaque objet tourne à son entrée.
7. **Lointain.** Quand une cellule devient visible, son HLOD se cache. Quand elle se cache, son HLOD
   revient. Avant de décharger, le moteur attend 5 images d'échauffement pour que le HLOD ait ses
   pages de géométrie et de texture.
8. **Déchargement.** Le retrait se fait aussi par étapes (1 ms). Après un déchargement, un passage de
   ramasse-miettes global est forcé.

### 4.2 Le streaming prend du retard (chemin d'erreur)

Le moteur compare le temps restant au temps de chargement attendu. Au-delà d'un rapport (un quart par
défaut), l'état passe à « lent », puis « critique ». Par défaut, une cellule marquée « bloquante »
en retard **gèle le jeu** : le moteur vide les chargements en attente de façon synchrone. Le client
voit le jeu en pause pendant ce temps. C'est voulu pour ne pas laisser tomber le joueur sous le sol.

### 4.3 Des objets posés par règles naissent autour du joueur (`R-TV-20`)

Un composant de génération déclare un rayon par taille de grille. Le planificateur réveille au plus
**16** générations à la fois. Le rayon de génération vaut **2 fois** la taille de la grille ; le
rayon de nettoyage vaut **1,1 fois** le rayon de génération (seule hystérésis vue dans ce domaine).
Les résultats sont des acteurs de partition pris dans une réserve, ou des instances. Rien n'est
sauvegardé : un objet généré qui a changé (cassé, pris) est perdu au nettoyage, sauf si le jeu
le note lui-même. Un greffon expérimental de persistance des niveaux peut garder l'état des objets
d'un niveau chargé : propriétés, destruction, renaissance.

### 4.4 Rien ne change (joueur immobile)

L'empreinte des sources ne change pas : le calcul des cellules voulues est sauté. Une mise à jour
forcée peut être réglée toutes les N images (désactivée par défaut). La boucle de streaming reste
appelée chaque image pour lire l'état des niveaux.

### 4.5 L'auteur ouvre un grand monde dans l'éditeur

L'éditeur charge d'abord les descripteurs légers de tous les objets (identité, boîte, grille,
couches, couche de lointain, transformation). La carte réduite montre le monde de dessus. L'auteur
dessine une région à charger ou épingle des objets ; seuls ces objets entrent en mémoire. Les HLOD
peuvent couvrir les régions non chargées. Chaque objet est un fichier : deux auteurs qui touchent
deux objets ne se gênent pas.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | sources de streaming | contrôleur du joueur, composants, code | chaque image | quantifiées |
| entrée | état des couches de contenu | code de jeu, console | sur demande | répliqué aux clients |
| entrée | paquets de cellules | chargement des paquets | en fond | un paquet par cellule |
| sortie | objets ajoutés et retirés | monde, rendu, physique, navigation | par étapes | budget sur le thread de jeu |
| sortie | visibilité des HLOD | rendu | à chaque changement de cellule | échauffement avant retrait |
| sortie | niveaux visibles d'un client | serveur | sur changement | le serveur sait ce que voit un client |
| sortie | état « lent » du streaming | jeu | chaque image | peut geler le jeu |
| sortie | événements cellule montrée ou cachée | lointain, jeu | sur changement | |
| interface | constructeurs en ligne de commande | intégration continue | hors jeu | HLOD, carte réduite, navigation, éclairage |

## 6. Modèle d'exécution

- Le choix des cellules voulues tourne sur le thread de jeu ; une option le passe sur une tâche, avec
  deux images de retard. L'état effectif d'une cellule se lit sous un verrou de lecture et d'écriture.
- Le chargement des paquets est asynchrone.
- L'ajout au monde est **séquentiel sur le thread de jeu** : un seul niveau à la fois, étape par
  étape, dans un budget. L'enregistrement des composants de rendu passe par lots (120 primitives) avec
  un peu de parallélisme. La création des corps physiques en différé existe mais reste éteinte par
  défaut. Le greffon de géométrie sans objet ajoute des tâches de rendu en parallèle, dans un budget.
- Le retrait est séquentiel aussi, puis un ramasse-miettes global est forcé.
- Le serveur ne fait pas de streaming par défaut : il garde **toutes** les cellules actives. Une
  option le permet ; elle se résout une fois au démarrage.

## 7. Mémoire

- Un objet par acteur, avec ses composants : graphe d'objets à ramasse-miettes (D1).
- Un niveau en streaming par cellule, avec son paquet et ses objets.
- Descripteurs légers de tous les objets en mémoire dans l'éditeur ; à l'exécution, une table des
  cellules et un arbre spatial statique.
- Les acteurs de partition de la génération à l'exécution viennent d'une réserve (taille de base
  réglable) pour éviter de les créer et détruire.

## 8. Invariants

- `INV-1` Un objet appartient à une seule cellule d'une seule grille.
- `INV-2` Les objets liés par référence forte sont dans la même cellule.
- `INV-3` Une cellule toujours chargée n'a ni position ni couche.
- `INV-4` Un HLOD n'est visible que si la cellule qu'il remplace ne l'est pas.
- `INV-5` Une cellule n'est active que si ses couches de contenu le permettent.
- `INV-6` L'ordre des états d'une cellule est : déchargée, chargée, active.

## 9. Cas limites et pièges

- `CL-1` **Gel en cas de retard.** Unreal bloque le jeu quand une cellule bloquante est en retard.
  Piège : une saccade de plusieurs secondes sur un disque lent, alors que le jeu « marche ».
- `CL-2` **Ramasse-miettes après chaque déchargement.** Il coûte en proportion de tous les objets du
  jeu, pas de la cellule. Piège : une saccade qui grandit avec le monde.
- `CL-3` **Un seul niveau ajouté à la fois.** Une cellule dense (des centaines d'objets) attend sa
  file. Piège : le monde apparaît en retard quand le joueur va vite.
- `CL-4` **4 chargements de cellule au plus.** La valeur ne dépend pas du disque. Piège : un disque
  rapide reste sous-employé ; un disque lent est déjà saturé.
- `CL-5` **Aucune hystérésis sur les cellules du monde.** Seule la quantification de la position
  amortit les allers-retours. Piège : un joueur qui oscille au bord d'une portée charge et décharge.
- `CL-6` **Serveur sans streaming par défaut.** Piège : la mémoire du serveur grandit avec le monde
  entier.
- `CL-7` **Échauffement fixe de 5 images.** Il ne dépend pas de ce qui reste à charger. Piège : un
  trou si les pages ne sont pas prêtes à temps, une attente inutile si elles le sont.
- `CL-8` **Bascule du lointain par cellule entière.** Un HLOD d'un niveau haut couvre plusieurs
  cellules. Piège : il reste visible tant que sa cellule ne l'est pas, alors qu'une partie est déjà
  là ; ou il disparaît et laisse des trous [à vérifier sur un monde réel].
- `CL-9` **Objets générés perdus.** Les objets posés par la génération à l'exécution n'ont pas de
  sauvegarde de base. Piège : un rocher cassé revient après un aller-retour.
- `CL-10` **Noms de fichier illisibles.** Un fichier par objet porte un nom tiré d'une empreinte. Piège :
  l'historique du dépôt ne dit pas quel objet a changé sans un outil de l'éditeur.
- `CL-11` **Grandes coordonnées hybrides.** Double précision en jeu, simple précision par tuile sur
  la carte graphique ; l'image précédente est « bornée ». Piège : erreurs de vecteurs de mouvement
  et de reprojection loin de l'origine [à vérifier].
- `CL-12` **Ancien recentrage sans lien avec la partition.** Le recentrage d'origine est désactivé par
  défaut et lié à l'ancienne composition. Piège : deux systèmes qui ne se parlent pas.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| initialisation de chaque objet à l'entrée | travail inutile, thread | activation | nombre d'objets de la cellule |
| ramasse-miettes forcé | travail inutile, thread | après déchargement | nombre d'objets du jeu entier |
| ajout au monde, un niveau à la fois | thread | activation | nombre de cellules en attente |
| vidange synchrone en retard | I/O, thread | streaming lent | taille des cellules en retard |
| état effectif sous verrou | verrou | lecture de l'état | nombre de lectures |
| serveur entièrement actif | mémoire, travail inutile | toujours | taille du monde |
| un fichier par objet | I/O | édition, contrôle de version | nombre d'objets |
| reconstruction du HLOD | travail | après une modification | taille des cellules touchées ; répartie sur plusieurs machines possible |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `MO-F1` | gel quand le streaming est en retard | vidange synchrone des chargements | saccade de plusieurs secondes | D13, D15 | haute |
| `MO-F2` | ramasse-miettes après déchargement | graphe d'objets | saccade qui grandit avec le monde | D1 | haute |
| `MO-F3` | activation séquentielle | un niveau à la fois sur le thread de jeu | monde en retard à grande vitesse | D2 | haute |
| `MO-F4` | code de chaque objet à son entrée | initialisation par objet | coût par objet | D1, D9 | moyenne |
| `MO-F5` | nombre fixe de chargements | valeur figée sans mesure du disque | disque mal employé | hors liste | moyenne |
| `MO-F6` | pas d'hystérésis de portée | quantification seule | charges et décharges répétées | D16 | moyenne |
| `MO-F7` | serveur sans streaming par défaut | option éteinte | mémoire du serveur = monde entier | D12 | haute |
| `MO-F8` | échauffement fixe du lointain | 5 images, sans lire l'état des pages | trous ou attente | D15 | moyenne |
| `MO-F9` | bascule du lointain par cellule entière | HLOD couvre plusieurs cellules | recouvrement ou trous | hors liste | moyenne |
| `MO-F10` | objets générés sans sauvegarde | nettoyage sans écart | état perdu | D12 | moyenne |
| `MO-F11` | grandes coordonnées hybrides et recentrage à part | deux systèmes | erreurs loin de l'origine | D12 | moyenne |
| `MO-F12` | géométrie statique alourdie par des objets | un acteur par rocher | coût d'entrée ; correctif expérimental | D1, D13 | haute |
| `MO-F13` | travail de streaming à chaque image | boucle lue même immobile | coût à vide | D16 | basse |

## 12. Comportements discutables à ne pas reproduire

- Un fichier par objet. Il évite les conflits, mais il crée des centaines de milliers de fichiers
  aux noms illisibles. Notre scène range déjà les objets en tranches par identifiant (006).
- Deux systèmes d'origine : grandes coordonnées et ancien recentrage.
- La géométrie statique sans objet arrive comme un greffon à part, expérimental, après coup.
- Les objets en instances et la persistance des niveaux arrivent aussi en greffons expérimentaux.
- Le serveur ne fait pas de streaming par défaut.
- La génération à l'exécution a son propre planificateur et ses propres rayons, à côté du streaming
  du monde : deux files pour la même question « qu'est-ce qui est près du joueur ? ».

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Un seul monde**, découpé automatiquement : l'auteur ne gère pas des niveaux à la main.
- **Grilles multiples** avec portée, priorité et propriétés par grille ; grille hiérarchique.
- **Sources multiples** avec forme (sphère, secteur), priorité, état visé et grilles ciblées.
- **Lointain masqué** quand la cellule source est visible ; échauffement des pages avant la bascule.
- **Couches de contenu** à trois états, répliquées, commutables pendant le jeu ; couches injectées
  par un contenu additionnel sans toucher au monde de base.
- **Sous-mondes** placés plusieurs fois, avec des surcharges par instance.
- **Descripteurs légers** dans l'éditeur ; régions chargées, objets épinglés ; HLOD au-dessus des
  régions non chargées ; carte réduite.
- **Constructeurs en ligne de commande**, dont un constructeur de HLOD réparti sur plusieurs
  machines, avec reprise.
- **Physique déjà en double** ; vecteurs réseau quantifiés avec repli en pleine précision.
- **Géométrie sans objet** (expérimental) : la bonne direction pour le décor immobile.
- **Rejeu** : les sources de streaming s'enregistrent et se rejouent.

## 14. Exigences et questions pour le design

### Exigences

- `EX-1` Une cellule ne bloque jamais une image, même en retard.
- `EX-2` Aucune activation ni désactivation ne déclenche un ramasse-miettes ou un parcours du monde.
- `EX-3` L'activation d'une cellule est parallèle et étalée sur plusieurs images, dans un budget.
- `EX-4` Le nombre de chargements en vol suit le disque et le réseau mesurés, pas une valeur fixe.
- `EX-5` Une portée de déchargement plus grande que la portée de chargement (hystérésis) existe.
- `EX-6` Le serveur fait du streaming par défaut, à partir des sources de ses clients.
- `EX-7` La bascule du lointain attend que la cellule soit prête à être dessinée (pages, pipelines),
  pas un nombre fixe d'images.
- `EX-8` Le lointain d'un niveau haut se masque par morceau, sans recouvrement ni trou.
- `EX-9` Les objets posés par règles naissent avec une identité stable ; leurs changements se
  sauvegardent dans l'écart de leur cellule (`R-TV-20`).
- `EX-10` Le décor immobile entre sans objet de jeu ; il peut devenir un objet de jeu à la demande.
- `EX-11` Un seul système d'origine : positions absolues en double, rendu relatif à la caméra ; une
  option d'origine mobile pour les petites machines.
- `EX-12` Joueur immobile : aucun travail de streaming.
- `EX-13` Couches de contenu à trois états, répliquées, commutables par commande ; couches injectées.
- `EX-14` Sous-mondes placés plusieurs fois, fondus dans la partition ou chargés entiers.
- `EX-15` Édition d'un monde plus grand que la mémoire : descripteurs de tout le monde, régions
  chargées, objets épinglés, carte réduite, lointain au-dessus des régions non chargées.
- `EX-16` Construction du lointain incrémentale par clé de contenu, et répartie.
- `EX-17` Toute action et tout état du monde passent par des commandes.
- `EX-18` Une seule file pour le streaming du monde et pour la génération autour des sources.

### Questions

- `Q-1` Quelle taille de cellule et quelle portée par défaut ?
- `Q-2` Que faire quand une cellule d'autorité est en retard sous le joueur ?
- `Q-3` La bascule du lointain suit-elle la distance ou l'erreur à l'écran ?
- `Q-4` Le lointain d'un niveau se construit-il depuis les objets d'origine ou depuis le niveau
  inférieur ?
- `Q-5` Où vit la construction du lointain : dans le moteur livré, ou dans un outil ?
- `Q-6` Comment un objet de décor devient-il un objet de jeu sans saut visible ?

## 15. Limites de cette spec

- Le corps des constructeurs de HLOD n'est pas lu (greffon d'utilitaires).
- La persistance expérimentale et les objets en instances sont lus en survol.
- La réplication des couches de contenu n'est pas lue en détail.
- Aucun chiffre de temps n'est mesuré : ce sont des constats de lecture.
- Unreal n'a pas été lancé pour cette étude ; les bancs de comparaison sont au design.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| activer, désactiver le streaming du monde | réglage | console | oui | |
| état d'une couche de contenu | action | code, console | oui | répliqué |
| forcer le chargement d'une région | action | éditeur | non | région dessinée à la main |
| épingler un objet | action | éditeur | non | |
| ajouter une source | action | code, composant | partiel | pas de commande de console |
| lire les cellules et leur état | lecture | console (dump, dessin de débogage) | partiel | texte de débogage, pas une donnée |
| lire la file et les budgets | lecture | console (statistiques) | partiel | |
| construire les HLOD | action | ligne de commande | oui | lourd |
| construire la carte réduite | action | ligne de commande | oui | |
| afficher, cacher le lointain | réglage | console | oui | global seulement |
| générer autour des sources | réglage | console | oui | rayon global multiplié |
| position d'un objet en double | lecture, action | code, éditeur | partiel | |
| recentrer l'origine | action | code | partiel | ancien système |
| événement cellule montrée ou cachée | événement | code seulement | non | |

**Trous à ne pas reproduire.** Régions chargées et objets épinglés : éditeur seulement. Sources :
code seulement. États des cellules : texte de débogage, pas une donnée lisible par un outil.
Événements de cellule : code seulement.

**Valeurs figées qui gênent.** Échauffement du lointain en images (réglable mais sans lien avec
l'état des pages). Nombre de chargements de cellule (réglable, mais sans mesure du disque). Rapport
« lent » d'un quart. Tolérance d'un quart au rangement dans la grille hiérarchique. Rayons de la
génération (×2, ×1,1) codés comme constantes.
