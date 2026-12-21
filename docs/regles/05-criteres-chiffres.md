# Critères chiffrés

> Autorité : `docs/regles/00-brief.md`. Chaque rapport de chantier mesure ces critères.
> Un chiffre sans machine, sans commande et sans commit n'est pas une mesure.

## Critères MUST

| Id | Critère | Seuil | Mesuré à partir de | Méthode |
|----|---------|-------|:---:|---------|
| **C-1** | Build incrémental en dev après modification d'une crate feuille | < 5 s | P0 | Modifier une ligne dans une crate dont aucune autre ne dépend, puis chronométrer `cargo build` en profil dev. Médiane de 5 essais. Publié à chaque rapport, avec le build à froid et le build sans changement. |
| **C-2** | Allocations par frame dans les systèmes chauds | 0 | P1 | Allocateur de test qui compte les allocations entre le début et la fin d'une frame, après échauffement. Un test échoue dès la première allocation. |
| **C-3** | Compilations de pipeline après le chargement | 0 | P2 | Compteur exposé par la couche GPU, lu par commande. Le banc échoue si le compteur bouge après la fin du chargement. |
| **C-4** | Scaling de l'ordonnanceur de 1 aux cœurs de la machine de mesure, sur le banc ECS | ≥ 80 % d'efficacité | P1 | Efficacité = accélération à N workers ÷ N, N allant de 1 au nombre de cœurs rapides que l'ordonnanceur donne à l'image sur la machine de mesure ; le résultat est publié avec sa machine, et le nombre de cœurs ne vaut pas pour une autre (DEC-148, DEC-154). Ici, N va jusqu'aux cœurs rapides que l'ordonnanceur donne à l'image (8 sur cette machine, DEC-108). |
| **C-5** | Coût CPU et GPU d'une frame en scène immobile | quasi nul | P1 (CPU), P2 (GPU) | Scène chargée, aucune entrée, aucun mouvement. Le seuil chiffré est proposé dans les designs P1 et P2 et validé par le mainteneur. |
| **C-6** | Régularité des frames sur les bancs | écart-type du temps de frame < 0,5 ms ; 1 % les plus lents ≥ 90 % du FPS moyen | P2 | Temps de frame relevés sur toute la durée du banc, hors échauffement. |
| **C-7** | Latence entrée → affichage | **médiane ≤ 1,5 T et p99 ≤ 2,5 T**, T la période de l'écran ; mesurée et publiée à chaque rapport (DEC-251) | P2 | Le brief demande des marqueurs Reflex ou un capteur ; DEC-157 les écarte : la mesure passe par les marqueurs du moteur seuls (entrée datée par le système, heure d'affichage donnée par la présentation), sans capteur sur l'écran. Elle se publie comme latence mesurée par le moteur, jamais comme latence de bout en bout ; le banc `latence-materielle` est conçu, non lancé. Protocole défini dans le design P2. Le seuil vaut sur la machine de mesure, pour la caméra, une image en vol, à la cadence de l'écran ; la borne calculée du moteur étudié est publiée à côté, dite calculée (`presentation.md` §12 et §13.4, question 3). Les autres cas du protocole se publient sans seuil. |
| **C-8** | Couverture de commande (règle n°3) | 100 % | P1 | Test de parité : chaque action existe dans le terminal, MCP et UTCP ; aucune action de l'interface sans commande. Ajouté par le mainteneur le 2026-11-16. |
| **C-9** | Couverture des réglages (règle n°4) | 100 % | P1 | Test : chaque réglage déclaré a un défaut, des bornes et une description, et se lit et s'écrit par le terminal, MCP et UTCP. Le rapport liste toute valeur restée en dur comme un écart. Ajouté par le mainteneur le 2026-11-16. |
| **C-10** | Avance sur l'app de référence (DEC-069) | **plancher** : strictement plus d'images par seconde que l'app de référence sur chaque scène de comparaison, en moyenne et sur le 1 % le plus lent ; **cible** : le double, lu sur la moyenne | P3 | Rapport entre les images par seconde du moteur et celles de l'app de référence, scène par scène, sur les bancs `cmp-*`, lu avec le dernier C-11 mesuré. Le rapport publie le chiffre en moyenne et sur le 1 % le plus lent, dit si le plancher est tenu et si la cible est atteinte, et pour une cible manquée ce qui manque pour l'atteindre. Ajouté par le mainteneur le 2026-11-16 ; le double confirmé comme cible, non comme seuil, le même jour. |
| **C-11** | Qualité d'image (DEC-069) | l'image du moteur est plus proche de l'image de référence que celle de l'app de référence, sur chaque scène de comparaison ; elle est aussi stable ou plus stable d'une image à l'autre | P3c | Les deux moteurs rendent la même scène ; chaque image est comparée à la même image de référence : le rendu hors temps réel de l'app de référence lui-même (DEC-075). L'écart du moteur doit être plus faible que celui de l'app de référence. La mesure d'écart et la mesure de stabilité sont arrêtées dans `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (question O-18). Se mesure là où l'image complète change : P3c, P6 et P10 (DEC-074), et P3d et P6c, dont les briefs le demandent ; en P3, le rapport publie les captures côte à côte et écrit C-11 « non mesuré ». Ajouté par le mainteneur le 2026-11-16. |

## Critères SHOULD

| Id | Critère | Seuil | Mesuré à partir de | Méthode |
|----|---------|-------|:---:|---------|
| **C-S1** | Banc de rendu : 1 M d'instances, 10 k meshes uniques | ≥ 60 fps sur la machine de mesure | P3 | Banc `bench/rendu-1m-instances`. Résolution et réglages figés dans la fiche du banc. |
| **C-S2** | Chargement d'un niveau de référence | < 2 s depuis un SSD NVMe | P4 | Du lancement de la commande de chargement à la première frame complète. Cache système vidé entre les essais. |

## Comparaison avec l'app de référence

À partir de P3. Scènes reproduites à l'identique dans l'app de référence et dans le moteur, sur la
machine de mesure.

| Id | Scène | Ce qu'elle éprouve |
|----|-------|--------------------|
| **CMP-1** | Scène dense en objets dynamiques | CPU : simulation, ordonnanceur, mise à jour de la scène |
| **CMP-2** | Scène de géométrie massive | GPU : culling, rastérisation, shading |
| **CMP-3** | Traversée de monde ouvert | streaming, saccades |

Mesures comparées : FPS moyen, 1 % les plus lents, temps de frame CPU et GPU, mémoire,
latence, écart à l'image de référence, captures visuelles côte à côte. L'app de référence sert
uniquement de point de comparaison chiffré.

### L'app de référence est le minimum (DEC-069)

Ce que l'app de référence atteint sur une scène est le niveau le plus bas admis, pas l'objectif. Le
moteur doit rendre **plus d'images par seconde** (C-10) **et une image plus belle** (C-11),
sur la même scène et la même machine.

| Règle | Détail |
|-------|--------|
| Les deux ensemble | C-10 ne se lit qu'avec C-11. Un gain d'images par seconde obtenu en rendant moins bien n'est pas un gain : quand C-11 est manqué, C-10 est écrit « manqué » lui aussi, et le rapport dit pourquoi. Là où C-11 n'est pas mesuré (DEC-074), C-10 se lit face au dernier C-11 mesuré : en P3, avant l'image complète, le rapport publie les captures côte à côte ; en P4 et P5, qui ne changent pas l'image, il renvoie au C-11 de P3c. |
| Réglages équitables | L'app de référence est mesuré dans son meilleur réglage raisonnable pour la scène, écrit dans la fiche du banc, et jamais bridé pour faire gagner le moteur. Les deux rendent à la même résolution de sortie ; si l'un passe par un upscaler, l'autre aussi, à réglage comparable. |
| Des images réellement rendues | C-10 compte les images calculées par le renderer. Une image interpolée ou générée entre deux images rendues ne compte d'aucun côté. |
| Une référence commune | L'image de référence est le rendu hors temps réel de l'app de référence lui-même, sur la même scène, décrit dans la fiche du banc (DEC-075). Le biais joue contre le moteur : un gain n'en est que plus sûr. Sa disponibilité sur la machine de mesure se vérifie en P2 ; si elle manque, le mainteneur choisit une autre référence. Le rendu de référence du moteur (T-RND-18) vérifie nos rendus temps réel : il ne juge pas la comparaison. |
| Plancher et cible | Le plancher de C-10 est « strictement plus que l'app de référence ». La cible est le double : c'est l'exemple donné par le mainteneur, 120 images par seconde quand l'app de référence en rend 60. Un plancher manqué s'écrit « manqué », avec le chiffre et la cause, et le mainteneur arbitre à la porte du chantier ; une cible manquée est publiée avec ce qui manque pour l'atteindre : elle ne fait pas échouer un chantier (confirmé par le mainteneur le 2026-11-16). La cible se lit sur la moyenne ; le rapport sur le 1 % le plus lent est publié à côté. |
| Ce que la mesure vaut | La comparaison se fait sur Mac, où le backend de l'app de référence est moins complet qu'ailleurs (`08-machine-de-reference.md`). Un rapport ne transpose pas ce chiffre à une autre plateforme. |

Prérequis : un build de l'app de référence exécutable sur la machine de mesure, avec les mêmes
réglages d'affichage (DEC-050).

Jusqu'à P3c, le moteur n'a ni ombres, ni ciel, ni post-traitement (DEC-065) : en P3, les
scènes de comparaison sont rendues sans eux **des deux côtés**, l'app de référence étant réglé de
même, et la fiche du banc le dit. La comparaison sur image complète commence en P3c.
C-11 commence en P3c, avec l'image complète (DEC-074) : en P3, aucun rendu hors temps
réel ne correspond à une image sans ombres ni ciel, et le rapport publie les captures
côte à côte en écrivant C-11 « non mesuré ». C-11 se refait en P6, où les niveaux de
détail lointains changent l'image, et en P10.

## Règles de mesure

1. **Banc reproductible.** Chaque chiffre vient d'un banc de `bench/`, lancé par une
   commande, qui écrit un résultat JSON. Fiche de banc : `docs/regles/gabarits/banc.md`.
2. **Trois repères obligatoires.** La machine, la commande exacte, le commit.
3. **Profil.** Les mesures de performance se font en profil release, au niveau de CPU de
   la machine. Seul C-1 se mesure en profil dev.
4. **Conditions.** Secteur branché, mode d'énergie le plus performant, applications
   fermées, état thermique relevé. Un portable ralentit quand il chauffe : un banc long
   note la dérive. Exception décidée par le mainteneur pour les bancs préparatoires de P1
   (DEC-103) : ils se mesurent même si d'autres travaux tournent sur la machine ; le
   résultat porte alors la charge relevée avant et après, sa fiche dit que la machine
   n'était pas au repos, et un écart dans le bruit ne tranche rien (règle 9).
5. **Statistique.** Médiane de plusieurs exécutions, dispersion publiée. Jamais le
   meilleur essai.
6. **Honnêteté.** Un critère non mesuré est écrit « non mesuré ». Un critère manqué est
   écrit « manqué », avec le chiffre et la cause. Un critère sans objet pour le chantier
   est écrit « sans objet ».
7. **Régression.** Un critère tenu à un chantier reste mesuré aux suivants. Une
   régression est un écart à déclarer dans le rapport.
8. **Sans instrumentation.** Un chiffre d'exécution publié — critère, comparaison,
   banc — se mesure sur un build compilé sans l'instrumentation (DEC-094) : le client du
   profileur crée des threads et prend des verrous que le moteur n'a pas autrement
   (DEC-093). Le temps de build d'une cible instrumentée reste une mesure de build, et
   sa fiche le dit.
9. **Comparer deux options.** Quand une règle de banc compare deux options (une
   bibliothèque contre la nôtre, deux versions, deux formes) :
   - **Le bruit (DEC-103).** Un écart ne se lit que s'il dépasse deux fois le plus grand
     des deux écarts interquartiles ; sinon il s'écrit « dans le bruit », l'option en
     place reste et la mesure se refait. La règle est écrite une fois, dans
     `bench/shared/src/noise.rs`, et chaque banc la lit. Pour des médianes lues en pas
     entiers de l'horloge, elle a un cas « sous la résolution de l'horloge » : les deux
     écarts interquartiles sont nuls et les médianes diffèrent de moins de 1,5 pas ; cet
     écart ne dit rien. Ce cas n'est pas une décision : c'est la façon dont la règle commune
     applique DEC-103 quand l'horloge ne sépare plus deux médianes (`ordonnanceur.md` §3.25) ;
     l'ancienne question 7 de ce design est devenue le point TM-1, « à trancher par la
     mesure » (DEC-223).
   - **Tout gain compte (DEC-130).** L'option plus rapide au-delà du bruit est prise,
     quelle que soit la taille du gain : il n'y a pas de seuil relatif (10 %, 25 %). Les
     budgets absolus (une durée, un poids, une limite fixée par un critère) ne changent
     pas. Quand chaque option gagne sur un point différent, on cherche d'abord à combiner
     les deux, en reprenant l'idée de l'autre, avant de choisir.

## Quel chantier mesure quoi

| Critère | P0 | P1 | P2 | P3 | P3b | P3c | P3d | P4 | P5 | P6 | P6b | P6c | P6d | P6e | P7 | P8 | P8b | P8c | P9 | P9b | P9c | P10 | P11 |
|---------|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|:--:|
| C-1 build incrémental | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● |
| C-2 zéro allocation |  | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● |  | — | ● | ● | ● | ● | ● |
| C-3 zéro compilation de pipeline |  |  | ● | ● | ● | ● | ● | ● |  | ● |  | ● | — | — | ● | ● |  | — |  | — | — | ● | — |
| C-4 scaling de l'ordonnanceur |  | ● |  |  |  |  | — |  | ● |  |  | — | — | — |  |  |  | — |  | — | — |  | — |
| C-5 scène immobile |  | ● | ● | ● | ● | ● | ● |  | ● | ● | ● | ● | ● | ● |  | ● |  | — |  | — | — | ● | ● |
| C-6 régularité |  |  | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | — | ● |  |  | — | ● | — | ● | ● | ● |
| C-7 latence |  |  | ● | ● |  |  | — |  |  |  |  | — | — | — |  | ● |  | — | ● | — | ● | ● | — |
| C-8 couverture de commande |  | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● |
| C-9 couverture des réglages |  | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● | ● |
| C-10 avance sur l'app de référence |  |  |  | ● |  | ● | ● | ● | ● | ● |  | ● | — | — |  |  |  | — |  | — | — | ● | — |
| C-11 qualité d'image |  |  |  |  |  | ● | ● |  |  | ● |  | ● | — | — |  |  |  | — |  | — | — | ● | — |
| C-S1 1 M d'instances |  |  |  | ● |  | ● | — |  |  |  |  | — | — | — |  |  |  | — |  | — | — | ● | — |
| C-S2 chargement < 2 s |  |  |  |  |  |  | — | ● |  | ● |  | — | — | — |  |  |  | — |  | — | — |  | — |
| CMP-1 à CMP-3 |  |  |  | ● |  | ● | ● | ● | ● | ● |  | ● | — | — |  |  |  | — |  | — | — | ● | — |

Les chantiers P3d, P6c, P6d, P6e, P8c, P9b, P9c et P11 reprennent les critères que leur brief dans `docs/specs/P#-…/000-presentation-du-chantier/` liste sous « Critères mesurés » ; « — » : le brief n'en donne pas.

P3b mesure C-5 sur l'interface immobile et sur l'éditeur au repos, et C-6 sur la vue 3D
placée dans l'éditeur (DEC-039). P3c remesure C-S1, CMP-1 et CMP-2 avec l'image complète.
C-10 se mesure partout où une scène `cmp-*` est mesurée ; C-11 là où l'image complète
change : P3c, P6 et P10 (DEC-074), et P3d et P6c, dont les briefs le demandent. Ailleurs, C-10 se lit face au dernier C-11 mesuré.
