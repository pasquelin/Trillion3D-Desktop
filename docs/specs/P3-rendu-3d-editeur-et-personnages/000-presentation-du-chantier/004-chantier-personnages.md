# P3d — Personnages : peau, cheveux, yeux, tissu

| | |
|---|---|
| **But** | Les matières qui font croire à un visage et à un vêtement : peau, cheveux et fourrure, yeux, tissu. Chacune a son chemin borné, son repli par palier de matériel et son banc. |
| **Spec d'entrée** | aucune spec de l'app de référence nouvelle : l'étude suffit, pas de lecture supplémentaire (DEC-162). À connaître : `renderer-shading-et-eclairage.md` |
| **Études d'entrée** | `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` (matières difficiles, nombreuses lumières, tables « capacité, chemin, repli » ; DEC-159, DEC-162), `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` (brevets de la peau, des cheveux et des LTC ; DEC-166), `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` (ombres des cheveux : visibilité cuite, volume, proxy ; DEC-162) |
| **Designs à produire** | `peau-et-yeux.md`, `cheveux-et-tissu.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P3c validé ; s'appuie sur P3 (visibility buffer, éclairage, niveaux de rendu) et sur P3c (ombres, transparence, image finale) |

P4 dépend de P3d : l'ordre est P3c, P3d, P4.

## Études d'entrée obligatoires (DEC-150)

Ces études sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md`, et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/005-etudes-etude-matieres-eclairage.md` | peau, cheveux et fourrure, yeux, tissu : un chemin borné et un repli par palier ; OpenPBR comme contrat d'import ; l'enveloppe de 8,33 ms est une cible de design à valider par bancs (T-RND-21 à T-RND-25, T-RND-28) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | la peau suit une méthode à nous, hors des brevets Disney US 9,659,404 (jusqu'en 2035) et NVIDIA US 8,064,726 (jusqu'en 2030) ; module éteint par défaut jusqu'à l'avis d'un conseil ; brevets des cheveux, du sheen et des LTC « non tranchés », à lire avant d'écrire (T-NON-3, DEC-166) |
| `docs/specs/P10-rendu-avance/025-ombres-detaillees/002-etudes-etude-ombres.md` | cheveux : visibilité cuite, volume de densité et proxy ; opacité profonde en cinématique seulement ; chaque matériau déclare son ombre (T-RND-38) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | interface de l'animation de l'œil et du visage arrêtée avec P6b ; déformation par os correctifs (T-ANI-8, T-ANI-10) |

## Pourquoi ce chantier

Décision du mainteneur (DEC-159), sur la première question de l'étude des matières : ces
matières font croire à un visage, et elles demandent leurs propres bancs (B5 et B6 de
l'étude). Elles sortent de P3c, où elles auraient noyé l'image complète, et elles s'insèrent
entre P3c et P4. Les cheveux, la peau et le tissu suivent DEC-162 ; la peau suit DEC-166.

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `peau-et-yeux.md` | Peau : module à part, **éteint par défaut** jusqu'à l'avis d'un conseil (DEC-166) ; noyau séparable à nous, tabulé, ajusté directement sur des profils mesurés, chargé comme table de poids ; ni profil normalisé au sens de la revendication 1 de Disney, ni somme de gaussiennes, ni échantillonnage par inverse de répartition ; peau préintégrée par la courbure et translucidité d'épaisseur simple comme voie par défaut ; yeux : modèle analytique à réfraction de la calotte transparente | `t3dd_skin` (provisoire, DEC-015) |
| `cheveux-et-tissu.md` | Cheveux et fourrure : brins rastérisés en calcul pour les personnages principaux, bornes dures réglables, troncature de brins, auto-ombrage cuit, cartes en repli de palier ; ombres des cheveux ; tissu : duvet par sheen LTC à multi-diffusion compensée ; tables de LTC refaites par nous | `t3dd_hair` (provisoire, DEC-015) |

Les deux designs sont largement indépendants et peuvent être rédigés en parallèle. Chacun est
un module que le projet choisit (DEC-101) : éteint, il ne coûte rien. Chacun déclare, pour
chaque technique, la table « capacité, chemin, repli » et un palier par matériel lu au
démarrage (DEC-142), jamais un nom de machine (DEC-148).

## Règles de conception contre les brevets

- Aucune peau construite comme une somme de gaussiennes ni comme la forme à deux exponentielles de Burley.
- Le noyau est une **table** (règle n°4), pas une formule en dur.
- Un conseil en propriété industrielle relit la peau avant toute vente ; jusqu'à son avis, le
  module de peau reste éteint par défaut et le reste (peau préintégrée, translucidité simple)
  se publie.
- Les brevets des cheveux, du sheen et des LTC sont **à lire** avant d'écrire le chemin
  concerné ; la recherche de brevets reste à finir sur ces points.

## Multijoueur par défaut (DEC-136)

Les matières ne portent aucun état de jeu : l'apparence d'un personnage se calcule depuis
l'état répliqué (réglages d'apparence, état de mouillé, blessures), jamais depuis l'horloge.
La simulation des cheveux est de P6b ; ici ne vit que leur rendu.

## Défauts visés

| Défaut | Ce que P3d doit montrer |
|--------|-------------------------|
| D16 | Personnage, caméra et lumières immobiles : peau, cheveux et tissu ne sont pas recalculés plus que la scène ne l'exige. |
| D7 | Cheveux et peau sont pilotés par le GPU : aucun appel de dessin par personnage ni par mèche. |
| D4 | Aucune allocation par frame dans les passes ajoutées ; bornes de brins et d'échantillons réglables. |
| D6 | Pas d'explosion de permutations : une variante de shader par famille de GPU. |
| D8 | Aucune barrière écrite à la main : les passes se déclarent au render graph. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-RND-21 (contrat de matière), T-RND-28 (banc de calibration), T-LAT-6 | T-RND-22 (peau), T-RND-23 (cheveux et fourrure), T-RND-24 (yeux), T-RND-25 (tissu), T-RND-38 (ombre déclarée par matériau) |

Chaque design propose en plus ses techniques et dit par quelle mesure il fait mieux
(règle n°2).

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Peau et tissu | B5 de l'étude des matières | séparable à nous, échantillons 7, 11 et 21, sheen LTC : ms, erreur FLIP, stabilité |
| Peau, noyau tabulé | B-peau-1 de l'étude des brevets | erreur contre un profil de référence hors temps réel, ms à 1440p, nombre d'échantillons |
| Cheveux | B6 de l'étude des matières | rastériseur logiciel borné, niveaux de brins, cartes : ms par passe et par palier, mémoire |
| Ombres des cheveux | B-om-8 de l'étude des ombres | volume, cuit et proxy contre opacité profonde |
| Calibration | B4 de l'étude des matières | sphères par famille, FLIP en HDR, four blanc |
| Part du personnage dans la frame | `bench/personnages` | cible de design d'environ 0,8 ms à 120 images par seconde (inférence de l'étude, à valider par banc, pas un engagement) ; une étape qui la dépasse descend d'un palier |
| C-5, C-10, C-11 | `cmp-*` | C-11 mesuré sur un visage et sur une chevelure, face à la référence hors temps réel (DEC-075) |
| C-1, C-2, C-3, C-6, C-8, C-9 | — | toujours mesurés |

Aucun chiffre de l'étude n'est une mesure faite chez nous. Exemple :
`examples/p3d-personnage`, un personnage avec peau, cheveux, yeux et vêtement, piloté par commandes.

## Surface de commande minimale

- matières de personnage : lister les modules actifs et leur palier, lire le coût par passe ;
- peau : activer ou éteindre le module, charger une table de noyau, lire le nombre d'échantillons ;
- cheveux : lire le nombre de brins affichés et la troncature, forcer un palier (brins ou cartes) ;
- tissu et yeux : lire et écrire les paramètres de la matière ;
- calibration : lancer le banc de calibration d'une matière et lire l'erreur.

## Dans l'éditeur (DEC-063)

Chaque design dit ce que son système y montre : aperçu de matière avec le personnage,
curseurs des paramètres de peau, de cheveux et de tissu, vue de diagnostic (échantillons,
brins, paliers). Chaque action du panneau est une commande (règle n°3).

## Machine de référence

La machine de mesure du moment n'est pas une référence (DEC-148). Chaque design lit au
démarrage les capacités (matrices coopératives, atomiques, mémoire de tuile) et choisit le
chemin ; ce qui ne s'exécute pas ici est « conçu sans être mesuré » (DEC-142).

## Déroulé

1. Relire les trois études d'entrée ; lire les brevets « non tranchés » concernés.
2. Rédiger les deux designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P3d.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les deux designs portent `Statut : VALIDÉ`.
- [ ] Peau, cheveux, yeux et tissu tournent avec leur repli par palier ; le module de peau est éteint par défaut.
- [ ] Le banc de calibration est en place et publié.
- [ ] Le coût par passe est publié par palier.
- [ ] C-11 est mesuré sur un visage et une chevelure.
- [ ] L'exemple se pilote par commandes ; le rapport est déposé.
