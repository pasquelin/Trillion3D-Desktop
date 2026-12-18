# P1-lots — 1. Table des lots … 1.11 Lots nés d'un blocage (partie 22/29)
Index : [P1-lots.md](../P1-lots.md)

### 1.9 Levée des valeurs en dur (DEC-236, 2026-11-26)

Le contrôle de `core-LT5` (`dev.hardcoded.check`) trouve 1 673 nombres dans 504 fichiers fusionnés.
Ils sont levés crate par crate, avant la fusion de `core-LT5`, par les lots ci-dessous : `reglages.md`
amendement 19 (points 1 à 30), `core.md` amendement 24, `commandes.md` amendement 32, `ordonnanceur.md`
amendement 26, `ecs.md` amendement 25, `frame.md` amendement 11 (points 38 à 47), `scene.md`
amendement 19, `workspace.md` amendement 16. Base : les six audits du 2026-11-26 et la liste des
refus de `core-LT5` (proposition de l'architecte, recopiée ici). Tailles : lignes modifiées (ajoutées
et retirées), estimées par l'architecte, sans mesure.

Règles communes à tous les lots `levee-*` et à `levee-tooling` :

- Un lot possède les fichiers de sa crate qu'aucun lot en cours ne tient, et rien d'autre sans
  exception écrite au design (`reglages.md` amendement 19 point 30) ; jamais en même temps qu'un lot
  en cours sur les mêmes fichiers.
- Avant de rendre la main : `dev.hardcoded.check`, lancé depuis l'arbre de `core-LT5` repris, avec
  `paths` sur les fichiers du lot : zéro refus ; puis `tools/check.sh` sans l'étape `hardcoded` (qui
  n'est pas encore dans `develop`).
- Chaque refus est levé selon sa classe : **structure** admise par la règle (indice, décalage, base :
  rien à faire) ; **constante** : la phrase `Fixed (<sorte>): <raison>` ; **limite de structure, de
  format ou de norme qui est aussi une borne ou un défaut** : la déclaration lit la constante `Fixed`
  (amendement 19 point 9, cas `MOST_GRAPHS`) ; **réglage** : défaut et bornes dans la déclaration
  (crate au-dessus de `t3dd_settings`) ou constante `Setting default` ou `Setting bound` (crate en
  dessous, et réglage de build numérique) ; aucun `clamp` qui recopie une borne.
- Une déclaration naît avec son lecteur (point 13) : un lot ne déclare que ce que le code fusionné
  lit ; le lot qui crée le module des réglages d'une crate y crée vide le fichier de chaque lot
  suivant qui en déclare.
- Relecture complète, conformité, fusion comme pour tout lot ; nettoyage (DEC-131).
- **Après la fusion de `core-LT5`**, l'étape `hardcoded` est bloquante pour tout lot : chaque lot qui
  part ensuite lance `dev.hardcoded.check` sur ses fichiers avant de rendre la main.

