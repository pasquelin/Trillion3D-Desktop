# Étude — les données du monde (ECS) : l'état de l'art face au design `ecs.md`

| | |
|---|---|
| **Date** | 2026-11-18 |
| **Auteur** | agent de recherche et développement (DEC-140) ; aucune ligne de design, de spec ni de code n'est écrite ici |
| **Sujet** | le design `docs/specs/P1/004-core-modele-objet/spec-technique/ecs.md` (archétypes, blocs, requêtes, détection de changement, changements différés, réflexion, réplication et prédiction, photo et retour en arrière, positions `f64`), ses lots `ecs-L1` à `ecs-L11` (`docs/specs/P1/000-chantier/P1-lots.md`, §1.4) et le banc `docs/specs/P1/000-chantier/P1-bancs-preparatoires/ecs.md` |
| **Lecture du design** | lu le 2026-11-18 dans l'état « SOUMIS », pendant que l'architecte le corrige : les numéros de section cités sont ceux lus ce jour-là (§3.5, §3.6, §3.8, §3.12, §3.17, §10, §12) et peuvent bouger |
| **Règle d'or** | DEC-148 : la machine du mainteneur n'est pas une référence ; chaque plateforme et chaque matériel est une cible à égalité. Les chiffres de l'étude viennent de sources externes, avec leur matériel quand il est donné ; **aucun n'est une mesure de notre moteur** |

Marques : **[source]** = lu sur la page citée ; **[inférence]** = mon raisonnement pour notre
moteur ; **[non vérifié]** = résumé de recherche, page inaccessible, ou de mémoire. Les pages
« lues » l'ont été le 2026-11-18, sauf mention.

Mots simples. Un **archétype** est l'ensemble exact des types de composants d'une entité ; les
entités du même archétype sont rangées ensemble, en colonnes. Un **bloc** (« chunk » chez les
autres) est un morceau de taille fixe d'une colonne. Un **ensemble creux** (« sparse set ») range
chaque type de composant dans sa propre table, indexée par l'entité. Une **version** est un numéro
qui dit « quand » une donnée a changé. Un **tampon de commandes différées** garde les créations et
destructions demandées pendant un système, pour les appliquer plus tard, d'un coup.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](etude-p1-ecs/01-1-ce-que-le-mainteneur-a-decide-et-l.md) | 380 | 1. Ce que le mainteneur a décidé, et la question … Les dix recommandations |
| [02-4-ce-que-le-design-doit-prevoir-des.md](etude-p1-ecs/02-4-ce-que-le-design-doit-prevoir-des.md) | 277 | 4. Ce que le design doit prévoir dès maintenant, lot par lot … Sources principales (liste, avec ce qui a été lu) |
