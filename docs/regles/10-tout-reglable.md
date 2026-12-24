# Règle n°4 — Tout est réglable

> Autorité : décision du mainteneur du 2026-11-16 (DEC-029). Cette règle s'ajoute au
> brief et s'applique à tous les chantiers.

## Énoncé

**Rien n'est en dur.** Toute valeur qui influe sur le comportement, la qualité, le coût
ou les limites du moteur est un **réglage** : elle a une valeur par défaut, et elle peut
être modifiée.

Une valeur par défaut n'est pas une valeur figée. Le moteur démarre avec des défauts
sensés ; l'utilisateur, le projet, la scène ou un agent peuvent changer chacun d'eux.

Cette règle prolonge la règle n°3 : tout réglage se lit et s'écrit par commande, donc
depuis le terminal, par MCP et par UTCP.

## Ce qui est un réglage

| Est un réglage | Exemples |
|----------------|----------|
| Un seuil | erreur de LOD en pixels, distance de streaming, seuil de sommeil d'un corps |
| Un budget | mémoire GPU des textures, temps accordé au streaming par frame |
| Une taille ou un nombre | taille d'un bloc audio, nombre de frames en vol, nombre de cascades |
| Une cadence ou un délai | pas de simulation, fréquence d'une mise à jour, délai d'une bulle d'aide |
| Un choix de technique | type d'anticrénelage, mode de présentation, langage de shader du projet |
| Une limite | nombre maximal de voix, de lumières par cluster, d'entités par cellule |
| Une valeur d'aspect | couleur d'accent de l'interface, rayon d'un panneau, taille de police |

## Ce qui reste une constante

Quelques valeurs ne peuvent pas être des réglages. Elles sont peu nombreuses, et chacune
est une **constante nommée**, écrite une seule fois, avec un commentaire qui dit pourquoi
elle n'est pas réglable.

| Constante admise | Exemple |
|------------------|---------|
| Constante mathématique ou physique | π, conversion d'unités |
| Identifiant ou version d'un format, d'un protocole | signature d'un fichier d'asset |
| Valeur imposée par une norme, une API ou le matériel | taille d'une ligne de cache : détectée quand c'est possible, jamais supposée |
| Invariant de structure | largeur d'un champ de bits dont dépend la correction du code |

Un nombre littéral nu dans le code est donc soit un réglage qu'on a oublié de déclarer,
soit une constante qu'on a oublié de nommer. Dans les deux cas, c'est un défaut.

Deux essais de l'outillage (`xtask/src/settings_reach.rs`) complètent `dev.hardcoded.check`.

- Une durée n'est jamais `Fixed (structure)` sans « Not a setting: … » et sa raison.
- Un réglage que rien ne lit dit « Not read yet: … » dans sa documentation, que l'éditeur affiche.

## Exigences

| Id | Exigence |
|----|----------|
| **REG-1** | **Rien en dur.** Toute valeur qui influe sur le comportement, la qualité, le coût ou les limites est un réglage déclaré. |
| **REG-2** | **Une déclaration, une fois.** Un réglage est déclaré à un seul endroit : nom stable, type, valeur par défaut, bornes, unité, description, portée, moment de prise d'effet. |
| **REG-3** | **Toujours un défaut, et un défaut justifié.** Le moteur démarre sans aucun fichier de réglages. Chaque défaut vient d'une mesure, ou d'une règle lue sur le matériel quand il en dépend (DEC-105) ; la machine de mesure du moment n'en donne qu'un exemple (DEC-148) ; une valeur de Trillion3D peut servir de point de départ (`11-trillion3d.md`, T3D-9). |
| **REG-4** | **Modifiable par tous les chemins.** Fichier de réglages du projet, ligne de commande, commande (terminal, MCP, UTCP), éditeur. Les quatre passent par le même registre. |
| **REG-5** | **Priorité explicite.** Plusieurs sources peuvent fixer un réglage ; leur ordre est écrit, unique, et l'origine de la valeur effective s'obtient par commande. Le design peut s'inspirer de l'ordre de Trillion3D : défaut, scène, niveau de rendu, application, éditeur. |
| **REG-6** | **Validé.** Une valeur hors bornes est refusée, avec un message qui donne la plage admise. Les combinaisons invalides entre réglages sont détectées et expliquées. |
| **REG-7** | **À chaud par défaut.** Un réglage prend effet sans redémarrage. Celui qui exige un rechargement ou un nouveau build le déclare, avec la raison. |
| **REG-8** | **Sans coût.** Lire un réglage dans une boucle chaude ne coûte rien : les valeurs sont résolues une fois, aux frontières de frame, sans recherche par nom ni verrou. Un changement n'invalide que ce qui en dépend. |
| **REG-9** | **Découvrable.** La liste des réglages, leur schéma, leur documentation, leur valeur courante et leur défaut s'obtiennent par commande. L'éditeur tire ses formulaires de ce schéma, sans formulaire écrit à la main. |
| **REG-10** | **Reproductible.** L'ensemble des réglages effectifs s'exporte et se réapplique. Chaque banc enregistre ses réglages avec ses résultats. |
| **REG-11** | **Regroupable.** Un jeu nommé de valeurs forme un niveau ou un profil. Les niveaux de rendu en sont le premier usage. |
| **REG-12** | **Ouvert aux jeux.** Un jeu déclare ses propres réglages avec le même mécanisme que le moteur. |
| **REG-14** | **Jamais sans effet en silence.** Écrire un réglage qu'une source plus prioritaire masque rend une réponse qui le dit, et qui nomme cette source. |
| **REG-13** | **Vérifié.** Un test de CI échoue si un réglage n'a ni défaut, ni bornes, ni description, ou s'il manque dans l'une des trois surfaces de commande. |

## Portées

Un réglage déclare à quel niveau il peut être fixé. La liste ci-dessous est un point de
départ : la spec `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/` l'arrête, avec l'ordre de priorité (REG-5).

| Portée | Qui la fixe | Persistance |
|--------|-------------|-------------|
| Moteur | le défaut déclaré dans le code | livrée avec le moteur |
| Niveau de rendu | le niveau actif | livrée avec le moteur, modifiable par projet |
| Projet | l'auteur du jeu | fichier de réglages du projet, versionné avec lui |
| Plateforme | l'auteur du jeu, par famille d'appareils | fichier de réglages du projet |
| Scène | l'auteur de la scène | dans la scène |
| Utilisateur | le joueur ou l'utilisateur de l'éditeur | fichier local, hors du projet |
| Session | une commande, la ligne de commande | perdue à la fermeture |

## Moment de prise d'effet

| Moment | Sens | Attendu |
|--------|------|---------|
| Immédiat | à la prochaine frontière de frame | le cas normal |
| Au rechargement | au prochain chargement de la ressource ou de la scène concernée | à justifier |
| Au build | fixé à la compilation, parce qu'une valeur variable coûterait sur un chemin chaud | à justifier par une mesure |

Un réglage « au build » reste un réglage : il est déclaré, documenté, borné, et il se
change par la configuration du build, pas en éditant le code.

## Réglable ne veut pas dire lent

La règle ne doit rien coûter à l'exécution. Trois garde-fous :

- les réglages sont figés pour la durée d'une frame : un système lit une valeur déjà
  résolue, comme n'importe quelle donnée ;
- un changement de réglage est un changement comme un autre : il passe par la détection
  de changement, et rien n'est recalculé si aucun réglage n'a bougé (D16) ;
- un réglage qui ne peut pas varier sans coût mesurable devient un réglage de build.

## Ce que cela impose à chaque livrable

| Livrable | Obligation |
|----------|------------|
| Spec | La section 16 relève aussi les réglages que l'app de référence expose, et les valeurs qu'il fige dans son code : une valeur figée qui gêne est un défaut à signaler. |
| Design | La section « Surface de commande » contient la table « Réglages » : nom, type, défaut et sa justification, bornes, unité, portée, moment de prise d'effet, niveau de rendu lié. |
| Code | Aucun nombre littéral nu sur une valeur de comportement. Les réglages sont déclarés par le mécanisme de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`. Les constantes admises sont nommées et commentées. |
| Banc | La fiche du banc liste les réglages qui diffèrent des défauts ; le résultat enregistre l'ensemble des réglages effectifs. |
| Rapport | Le critère C-9 est mesuré. Toute valeur restée en dur est listée comme écart. |

## Où cela vit dans le plan

| Chantier | Ce qui est livré |
|----------|------------------|
| P1 | Le registre de réglages : design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, crate `t3dd_settings`. Conçu avec le registre de commandes, puisque chaque réglage se lit et s'écrit par commande. |
| P3 | Les niveaux de rendu : design de la spec `niveaux-de-rendu` (dossier sous `docs/specs/P3-…/`), crate `t3dd_render_levels`. Un niveau est un jeu nommé de valeurs de réglages. |
| chaque chantier | Chaque design déclare ses réglages ; chaque rapport mesure C-9. |

## Points à trancher dans le design de la spec `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/`

- Le format du fichier de réglages d'un projet, et sa lecture sans blocage.
- La forme d'une déclaration de réglage dans le code, et ce que la compilation vérifie.
- Comment un système reçoit ses valeurs résolues sans recherche par nom.
- Comment une dépendance entre un réglage et ce qu'il invalide est exprimée.
- Le contrôle automatique des valeurs en dur : ce qu'un outil peut détecter, ce qui
  reste à la relecture de conformité.
- La frontière entre réglage à chaud et réglage de build, et la mesure qui la justifie.
- Les droits : quels réglages un joueur peut changer dans un jeu livré, lesquels sont
  réservés à l'auteur.

## Critère

**C-9 — Couverture des réglages : 100 %.** Voir `05-criteres-chiffres.md`.
