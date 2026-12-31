# Reprise de P1 — consigne pour l'agent qui prend la suite

> Écrite le 2026-11-17 au soir par l'agent qui conduisait P1, arrêté par la limite
> hebdomadaire de ses sous-agents. Elle se donne telle quelle, comme consigne de départ, à
> l'agent (ou à l'IA) qui reprend la conduite du chantier. Tout ce qui est dit ici est
> vérifiable dans le dépôt ; en cas d'écart, le dépôt fait foi.

---

## 0. Qui tu es, et ce que tu fais

Tu reprends la **conduite du chantier P1** de Trillion3D Desktop, un moteur de jeu en Rust
(crates `t3dd_*`), sur la machine de référence (macOS, MacBook Pro M2 Max). Tous les chemins
de cette page sont relatifs à la racine du dépôt ; les chemins locaux de la machine (Trillion3D)
ne sont pas versionnés.

**Avant toute action, lis dans cet ordre :** `CLAUDE.md`, `AGENTS.md`, `docs/specs/A-FAIRE-DANS-L-ORDRE.md`,
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md`, `docs/regles/12-lancer-les-agents.md`, « Choix du mainteneur » des specs (jusqu'à
DEC-106). Ces règles l'emportent sur cette page. Les plus importantes, à ne jamais enfreindre :

- **Les portes sont au mainteneur.** Tu n'écris jamais `Statut : VALIDÉ` ni rien dans un
  bloc « Validation ». **Aucun code dans une crate `crates/t3dd_*` tant que son design n'est
  pas `VALIDÉ`.**
- **Autonomie (DEC-079)** : tu committes sur `develop` ce qui s'y écrit (règles, plan,
  état, designs, rapports) ; tu fusionnes un lot dans `develop` dès qu'il a passé sa
  relecture complète, sa conformité et `tools/check.sh` ; tu ne demandes pas la permission
  pour cela.
- **Push** : `develop` seulement après un lot relu et fusionné, contrôles repassés
  (DEC-085, DEC-089). `main` seulement à la fin du chantier. Jamais de push forcé, jamais
  de branche de lot poussée, jamais d'historique réécrit.
- **Sous-agents** : jamais plus de **huit en même temps** (DEC-238, qui remplace les cinq de
  DEC-106 : huit à la fois, pas huit au total ; un agent qui en lance d'autres compte pour autant). Chaque
  lancement nomme son modèle (DEC-084) : `opus` pour le code et ses relectures, `sonnet`
  pour la recherche, le mécanique et les textes que lit une personne, `haiku` pour une
  petite tâche sans jugement. Jamais le modèle de la session principale, jamais de fork.
  Les implémenteurs travaillent dans un **arbre de travail git** (isolation `worktree`) et
  ne committent que sur la branche de leur lot.
- **Relecture complète** (`/full-review`, DEC-078) de toute livraison de code, lancée par
  toi, jamais par l'auteur ; les performances y sont prioritaires (DEC-080).
- **Un seul banc à la fois** sur la machine ; aucun agent ne compile pendant une mesure.
- **Rien d'un autre produit** n'entre dans le dépôt (code, commentaire, nom). Trillion3D (le moteur
  web, `Trillion3D-Motor` et `Trillion3D-Editor`, chemins non versionnés) se lit,
  ne se modifie jamais.
- **`unsafe`** : interdit hors d'une crate-frontière de `tools/frontieres-autorisees.txt`,
  et seulement en dernier recours, après une recherche web écrite (DEC-083, DEC-086).
- **Parler au mainteneur** : en français, mots de tous les jours, phrases courtes, sans
  jargon ; dire d'abord ce que ça change pour lui. **Toute question se pose par un
  questionnaire à options, ta recommandation en premier** (DEC-088). Ne lui repose pas les
  questions déjà tranchées ci-dessous.
- Le mainteneur a demandé de **s'arrêter à la fin de P1** : ne démarre pas P2.

---

## 1. Où en est le projet

### P0 — terminé
P0 est accepté par le mainteneur (DEC-091), fusionné dans `develop` et dans `main`
(`main` = `origin/main` = `c544f6e`). Il ne reste que deux gestes **du mainteneur**, pas
de toi : remplir le bloc « Validation » de l'ancien rapport de P0 (archive), et (quand il le
veut) vérifier l'affichage de Tracy (`docs/help/en/tools/profiling.md`). Les 27 « choix faits en
son absence » de P0 lui ont été reposés un par un : 25 gardés, 2 changés (voir §3.3).

### P1 — étape 4 du « Déroulé » atteinte : STOP-design
- Les sept designs de l'ancien dossier des designs (archive) (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`,
  `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) portent **`Statut : SOUMIS`** (commit
  `3c3cd7e`). Chacun a été relu par la conformité, corrigé, relu une seconde fois ; les
  passages qui bougeaient encore (copie de secours commune `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 ;
  mécanisme des graphes « compilé, lié, installé » entre `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et
  `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) l'ont été jusqu'à quatre fois. Ce qui n'a pas été relu après sa dernière
  retouche est listé dans l'ancien suivi des lots (archive), « En attente du mainteneur ».
- Une présentation en mots simples des sept plans et de leurs 41 questions :
  `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/002-explication-des-designs.md`.
- **Le mainteneur a répondu à toutes les questions** (§3), **et a décidé de ne valider
  chaque plan qu'après ses mesures préparatoires** (§3.1). Donc : aucune crate de P1 ne
  reçoit de code avant que les bancs préparatoires soient mesurés, chaque plan représenté
  avec ses résultats, puis validé par lui.

### Branches
| Branche | État |
|---|---|
| `main` | P0. Ne pas toucher avant la fin de P1. |
| `develop` (local `3c3cd7e`) | **57 commits de plus que `origin/develop` (`d09dc89`), tous de documents** (designs, demandes de bancs, état, présentation). Ils partiront en ligne avec le prochain lot fusionné. |
| `lot/P1-conformity-script-fixes` (`f3a0d08`, base `d09dc89`) | Lot presque fini, **une modification non committée** dans son arbre (§2.1). |
| `lot/P1-prep-maths` (`68b0358`, base `f65704a`) | Lot relu et conforme, **pas encore fusionné, pas encore mesuré** (§2.2). |

Arbres de travail : `.claude/worktrees/agent-a337662a081a9d8c8` (script-fixes),
`.claude/worktrees/agent-a6edc5b58c6a4d852` (prep-maths). Les autres dossiers de
`.claude/worktrees/` sont d'anciens lots de P0 : n'y touche pas.

Fichier des cas rares de relecture (ne pas les faire remonter, ne pas les corriger) :
`.claude/full-review-notes.md` (ignoré par git, à la racine du dépôt principal).

---

## 2. À finir d'abord : les deux lots en cours

### 2.1 Lot `lot/P1-conformity-script-fixes` — PRIORITÉ 1 (le mainteneur attend sa mise en ligne pour relancer un audit)

Ce que fait le lot : `tools/check.sh conformity` environ trois fois plus rapide, ses brèches
fermées, les défauts d'un audit de P0 corrigés, et `bench/temps-de-build/measure.sh`
corrigé (masquage des chemins, locale de `sed`, fichier de conditions partiel).

Fait : commits `4a52916`, `bd384c7`, `78346a5`, `796bbd6`, `bfe5b0a`, `7852ae4`, `f3a0d08` ;
**trois tours de relecture complète** (le plafond) ; le troisième n'a trouvé aucun bloquant.

**Reste, dans l'arbre `.claude/worktrees/agent-a337662a081a9d8c8` :**
1. Une modification **non committée** de `tools/check.sh conformity` (+15 −7) : l'auteur
   s'est arrêté au milieu des retouches finales. Elles doivent faire exactement ceci :
   - `:594` et `:615` (`manifest_lints_fault`) : un manifeste est pris pour « sans
     paquet » dès qu'il n'a pas d'en-tête `[package]` écrit exactement ainsi. Compter aussi
     comme paquet `[project]`, `["package"]` (nom entre guillemets), `package = { … }` et
     `package.name = …` à la racine : dans le `case`, `package|package.*|project|project.*`
     après avoir retiré les guillemets du nom de table ; et `package=yes` sur une clé racine
     qui répond à `^[[:space:]]*"?(package|project)"?[[:space:]]*[.=]`.
   - `:492-493`, `:512` : commentaire de `lines_matching` — « its exit status is the awk's:
     a failure of grep is not seen ».
   - `:93` : le commentaire de la liste des étapes de shader dit que `mesh` et `task` ne
     sont pas couvertes (ces extensions servent aussi à des données).
   - `:5` : en-tête « no source file in a language of the list below; `.rs` and `.slang`
     in lower case ».
   Lis le diff non committé (`git -C <arbre> diff`), termine-le, ajoute à la batterie
   de cas de l'auteur
   (dossier `conformity-en/` du scratchpad de la session précédente, s'il existe encore ;
   sinon de petits arbres d'essai) les quatre formes refusées sans
   héritage et le manifeste vraiment sans paquet qui passe, rejoue, committe sur la
   branche du lot. Ces retouches ne sont pas relues par un nouveau tour : dis-le au rapport.
   Fais-le faire par un sous-agent `implementeur` (opus) dans cet arbre, ou reprends
   l'agent `a337662a081a9d8c8` par message s'il existe encore.
2. **Conformité** : sous-agent `conformite` (opus) sur `git diff d09dc89 <dernier commit>`.
3. **Contrôles** : `tools/check.sh` en entier sur le commit final, dans un arbre propre.
4. **Fusion** : `git merge --no-ff` dans `develop` (vérifie d'abord dans un arbre
   temporaire propre que `tools/check.sh` passe sur le commit de fusion), mets à jour
   l'ancien suivi des lots (archive) (ligne « À part » et journal), **pousse `develop`**.
5. **Préviens le mainteneur**, en mots simples, qu'il peut relancer son audit sur `develop`.

Laissé au lot d'outillage LT (à inscrire dans l'ancien suivi des lots (archive), ne pas corriger ici) : un
`Cargo.toml` ou `.cargo/config` dont le nom ne diffère que par la casse ; un nom
refusé collé à un autre mot ; `include!` et `#[path]` vers un fichier non `.rs` ; les liens symboliques non lus ;
le nom d'une crate (`name = "…"`, `tools/crates.tsv`) jamais passé au contrôle des noms ;
`mesh`/`task` ; la liste des langages généraux (`py`, `js`…) ; le contrôle « chemins
locaux » ; la liste des noms refusés du script, à tenir à jour.

### 2.2 Lot `lot/P1-prep-maths` — banc préparatoire des maths

Ce que fait le lot : `bench/prep-maths/` (lanceur + programme de boucles `kernels/`),
qui compare les bibliothèques de maths candidates de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (glam, ultraviolet, wide,
la bibliothèque de Trillion3D, nos formes) sur les boucles M1 à M11 ; la partie commune
`bench/shared/` (`bench-runner` : état de la machine, verrou, attente du calme, conditions,
masquage) ; une étape `bench` de `tools/check.sh` (écrite en avance sur le lot LT, déclarée
comme telle).

Fait : trois tours de relecture complète ; conformité « conforme » à la seconde lecture
(commit `68b0358`). Aucune mesure réelle lancée. B1(b) du tour 3 (générer les données une
fois) refusé par l'auteur, mesure à l'appui (~1 s par lancement) : accepté.

**Reste :**
1. Supprime les fichiers de relecture du scratchpad s'ils existent
   (`…/scratchpad/full-review-prep-maths/` et `…/full-review-script-fixes/`).
2. `tools/check.sh` et `tools/check.sh bench` sur `68b0358`, dans un arbre propre.
3. Fusion `--no-ff` dans `develop`, avec, **dans le même commit de fusion ou juste après sur
   `develop`**, ces phrases de documentation (données par la conformité) :
   - `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §3.6 (vers l.601-603), après « `build-time-tool` (trois
     builds, occupe la machine) » : « et `bench` : les projets de `bench/`, hors du
     workspace (format, lints, tests, licences avec le `deny.toml` de la racine, la
     bibliothèque de maths de Trillion3D exclue) ; la CI ne la lance pas, puisque les
     boucles de `prep-maths` lisent cette bibliothèque par un lien qui n'existe que sur la
     machine de référence ; un projet sans ce lien est dit « NOT VERIFIED » » ; vers l.611
     « Quatre différences restent » → « Cinq », en ajoutant « `bench`, que seule la machine
     de référence lance » ; une ligne datée dans la table des décisions du §13 (vers
     l.1134) : étape `bench` ajoutée par le lot `P1-prep-maths`, en avance sur le lot LT.
   - `docs/help/en/tools/workspace-tools.md` (en anglais) : l.459 « Two steps are left out of a
     plain run: » → « Three steps… » ; une ligne au tableau :
     `| bench | the projects under bench/, outside the workspace: format, lints, tests, and licences with the root deny.toml, the maths library of Trillion3D left out | they are not in the workspace, and the loops of prep-maths need a link to that library that only the bench command makes: a project without it is reported NOT VERIFIED and does not fail the step |` ;
     dans « Choose steps » ajouter `tools/check.sh bench` ; dans « In the CI » : « `bench`
     does not run in the CI: it needs the reference machine. »
   - l'ancien suivi des lots (archive) : demandes au lot LT — l'étape `bench` de `tools/check.sh` lui revient ;
     `bench-runner` recouvre le portage de `measure.sh` en Rust (DEC-100) : LT s'appuie sur
     lui ou l'absorbe ; `bench_projects` entre dans ce portage.
   Puis `tools/check.sh` sur le commit de fusion, et push de `develop`.
4. **La mesure réelle**, seule sur la machine (aucun autre agent ne compile) :
   `T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 cargo run --manifest-path bench/prep-maths/Cargo.toml --target-dir target/bench/prep-maths --`
   depuis la racine de `develop` (DEC-103 : on mesure même machine occupée, les conditions
   sont écrites). Durée : 16 à 21 min de mesure + environ 2,6 min de génération (estimé).
   La commande crée elle-même le lien vers la bibliothèque de Trillion3D
   (`T3DD_TRILLION3D_MOTOR`, ou le dépôt voisin). Sortie : `bench/resultats/P1/prep-maths.json`.
   Committe le résultat sur `develop`, pousse.
5. Donne les résultats à un architecte (`architecte`, opus) qui amende `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§3.11, ses
   `[à mesurer]`) en appliquant les règles de décision de
   `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`. Rappel de la réponse du mainteneur : si la
   bibliothèque de Trillion3D gagne, elle est **versée dans ce dépôt** (§3.2, core Q1).

---

## 3. Les réponses du mainteneur (2026-11-17), à écrire dans le dépôt

Rien de ceci n'est encore dans le dépôt. **Ajoute à « Choix du mainteneur » des specs une décision
par sujet, à partir de DEC-107**, au format des précédentes (décision en gras, citation du
mainteneur, portée, fichiers touchés). Puis fais amender les designs concernés par leur
architecte (`architecte`, opus) — un design `SOUMIS` qui change repasse sous ta relecture et
une lecture de conformité courte avant d'être représenté.

### 3.1 Le cadre
- Il a voulu **toutes les 41 questions** une par une (fait).
- **Il valide chaque plan après ses mesures préparatoires** : il répond aux questions
  maintenant ; on lui représente chaque plan avec ses résultats ; le code démarre plan par
  plan dès sa validation. → Règle à écrire (DEC) : pour P1, bancs préparatoires d'abord,
  porte ensuite.

### 3.2 Les 41 questions des designs
Conseil de l'architecte suivi partout, **sauf les lignes en gras**.

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`**
- Q1 maths de Trillion3D (licence non commerciale) : **la verser dans ce dépôt**, comme
  partie du moteur, sous nos noms et nos règles (pas « la publier sous licence libre »).
  Vaut si le banc des maths la garde. Attention : seul ce qui est à nous entre.
- Q2 conseils sur les modules : les deux (retirer pour alléger, ajouter le manquant).
- Q3 choix des modules : **une fenêtre de l'éditeur liste les modules avec un interrupteur
  par module** (« une modale de la liste des modules/plugins ») ; derrière,
  la liste générée par l'outil, sans recompiler le moteur ; chaque clic est une commande.
  → exigence pour `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b) et pour les commandes `module.*` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.
- Q4 quatre crates de plus : acceptées.
- Q5 temps de compilation : **aucun chiffre promis maintenant** ; objectif « le plus rapide
  possible » ; les seuils se fixent au rapport de P1 après la première mesure et lui sont
  soumis.
- Q6 modules par défaut : **la liste conseillée plus la lumière indirecte active par
  défaut**.
- Q7 lecture de DEC-102 : confirmée (capable d'abord, puis rapide, toujours derrière nos
  types).
- Q8 pression mémoire : le moteur regarde lui-même, aucun `unsafe`.
- Q9 module « développement seulement » : oui, par une marque posée par commande.

**`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`**
- Q1 outils de référence MCP/UTCP : lancés hors du dépôt à chaque fin de chantier.
- Q2 module `link` dans un jeu livré, et Q6 explications des commandes : **deux sorties à
  la préparation du jeu livré** — *test* : `link` présent (éteint au lancement) et
  explications incluses ; *production* : `link` et explications retirés, le jeu reste
  léger ; l'auteur choisit à chaque préparation et peut ajuster module par module.
- Q3 premier appel d'une IA : recherche + courte liste épinglée.
- Q4 confirmation d'un effacement demandé par une IA : une personne.
- Q5 Windows sans contrôle du pair : accepté.

**`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`** : Q1 cœurs lents au fond ; Q2 garder la classe du système ; Q3 prendre
`gdt-cpus`, enfermée ; Q4 tous les cœurs rapides, au moins la moitié de la machine. Il
**accepte de basculer lui-même le mode basse consommation** pendant la partie E de
`prep-ordonnanceur` : préviens-le au bon moment (ne touche jamais toi-même aux réglages du
système).

**`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`** : Q1 l'écrire nous-mêmes en Rust sûr, si le banc confirme ; Q2 positions en
double précision partout ; Q3 suivi des changements objet par objet si < 10 % à l'écriture ;
**Q4 (si le Rust sûr est plus lent de plus de 10 % sur une opération chaude) : prendre une
bibliothèque éprouvée pour le seul rangement des données** (pas « accepter sous 25 % ») ;
Q5 possession partagée d'infrastructure admise et écrite dans la règle, aux trois
conditions (une par monde, prise hors d'une image, visible par commande) → amender
`docs/regles/07-conventions-rust.md` (« pas de `Rc` ni d'`Arc` »).

**`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`** : **Q1 le monde d'un nouveau jeu avance 120 fois par seconde** (pas 60). Et
pour l'export web : **la cadence s'adapte à la puissance du moteur web et du navigateur**
(ni 120 ni 60 imposés) → exigence pour `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b) et `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §13. Revoir dans
les sept designs les défauts exprimés « à 60 Hz » ou en pas. Q2 le jeu s'endort quand rien
ne bouge ; Q3 le ralenti ne change pas le résultat ; Q4 caméra et objets marqués affichés
depuis le dernier geste.

**`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`** : Q1 le joueur l'emporte sauf réservé à l'auteur ; Q2 tout choix est
gardé ; Q3 fichier texte lisible ; Q4 seulement les réglages marqués « au joueur », par
menu, fichier et ligne de commande ; Q5 le contrôle des valeurs en dur **bloque** ; Q6 le
code du jeu ne change pas un réglage en pleine partie.

**`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`** : Q1 module au choix, pris par défaut ; Q2 valeur égale au défaut écrite ;
Q3 chargement petit à petit ; Q4 chacun annule le sien ; Q5 la dernière modification
l'emporte, contrôle à la demande ; Q6 un fichier sauf demande ; Q7 les anciennes scènes
prennent le défaut.

### 3.3 Autres réponses
- DEC-105 (le moteur ne suppose jamais la machine) : les quatre points de la lecture sont
  **confirmés**. DEC-106 : cinq agents à la fois, **confirmé**. Mets à jour ces deux
  lignes de l'ancien registre des décisions (archive) (« confirmé par le mainteneur le 2026-11-17 »).
- Règle `07-conventions-rust.md`, « Nos noms, partout » : **l'outil de conformité est le
  seul code qui porte les noms refusés, dans ses listes de recherche** — à écrire.
- L'audit de P0 d'une autre session (`docs/audits/`, ligne dans `docs/README.md`) : **supprimé
  à sa demande**, c'est fait. Retire la ligne de l'ancien suivi des lots (archive) qui en parle.
- Les 27 choix faits en son absence (l'ancien suivi des lots (archive)) : 25 gardés ; deux changés :
  - **Choix 12 → écrire la règle** : toute option de compilation (feature Cargo) compile
    sur macOS, Linux et Windows, sauf celles marquées explicitement « propre à une
    plateforme ». Dans `docs/regles/07-conventions-rust.md` (et `04-stack-imposee.md` si
    besoin), avec sa DEC ; le contrôle viendra au lot LT.
  - **Choix 22 → passer à Rust 1.100 maintenant** (au lieu de rester sur 1.99.1), quitte à
    réparer l'outil de mesure du temps de build (`xtask build-time` : Cargo 1.100 change la
    disposition de son dossier de build) et à refaire les chiffres. → un lot
    `lot/P1-toolchain-1-100` (implémenteur opus, arbre de travail) : `rust-toolchain.toml`,
    tests de `xtask` adaptés, `tools/check.sh` vert, relecture complète, conformité,
    fusion. Les chiffres de C-1 se refont en P1. Fais-le **après** la fusion des deux lots
    du §2, et **pas pendant une mesure**.

### 3.4 Points ouverts déjà écrits (sans tour de plus, à régler dans les lots)
- Lot L0 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` : le `Cargo.toml` racine déclare déjà `serde` (derive), `clap`
  (derive, défauts), `schemars`, `rmcp` depuis la préparation, avec des options contraires
  au §10 de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` → L0 **remplace** ces clés au lieu de les redéclarer, et retire
  `schemars` si aucune crate ne s'en sert.
- `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` doit déclarer le fait de machine `os.user_data_dir` (demande de
  `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §13 ; repli écrit).
- `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` n'offre pas encore de quoi réserver la table d'attente d'une piste (repli
  écrit dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §13).
- Le propriétaire de `examples/p1-simulation` est à fixer dans l'ordre des lots.
- Le vidage des modules au nœud S5 se fait dans un nœud exclusif (forme retenue, écrite dans
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`).

---

## 4. Les mesures préparatoires (avant la validation des plans)

Demandes versionnées dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` (une par design ; lis le
`README.md`). Règle : `docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte ».
Chaque banc est écrit par un sous-agent `mesures` (**opus** pour écrire un banc), dans un
arbre de travail, sur une branche `lot/P1-prep-<nom>`, **en s'appuyant sur `bench/shared`**
(donc après la fusion de `prep-maths`) ; il passe la relecture complète (`/full-review`,
trois tours au plus) et la conformité, puis se fusionne, puis se mesure **seul sur la
machine**, puis son résultat va à l'architecte du design, qui amende ses `[à mesurer]`.

| Banc | Design | État |
|---|---|---|
| `bench/prep-maths/` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | écrit, relu, conforme ; à fusionner et mesurer (§2.2) |
| `bench/prep-memoire/` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | à écrire |
| `bench/prep-commandes-reveil/`, `-socket/`, `-mcp-liste/`, `-compilation/` | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | à écrire (quatre) |
| `bench/prep-ecs/` | `004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | à écrire — **le design dit qu'il se mesure avant la porte** (vitesse du Rust sûr, Q-ECS1) |
| `bench/prep-frame-attente/` | `002-boucle-d-image/001-frame-sommaire-et-validation.md` | à écrire |
| `bench/prep-ordonnanceur/` (parties A à F) | `005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | à écrire ; partie E : le mainteneur bascule lui-même le mode basse consommation |
| `bench/prep-reglages-formats/` | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | à écrire |
| `bench/prep-scene-formats/` | `006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | à écrire — **le design dit qu'il se mesure avant la porte** ; sa règle 6 décide le défaut de `persist.sync` |

Tu peux faire écrire plusieurs bancs en parallèle (dans la limite de cinq agents, relecteurs
compris), mais **un seul se mesure à la fois**, et rien ne compile pendant une mesure.

Quand les bancs d'un design sont mesurés et son architecte l'a amendé : représente le
design au mainteneur, en mots simples, avec ses résultats (mets à jour
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/002-explication-des-designs.md`), et demande sa validation par questionnaire. Lui
seul écrit `Statut : VALIDÉ`.

---

## 5. Après la validation de chaque design (étapes 5 à 7 de `001-chantier-coeur.md`)

1. **Lot d'outillage LT** de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (seul propriétaire de `xtask/**` et `tools/check.sh`),
   avec toutes les demandes qu'on lui a inscrites (§2.1, §2.2, §3.3, contrôle des valeurs en
   dur bloquant, règle des features, portage de `measure.sh` en Rust, liste du script).
2. **Les lots de code**, dans l'ordre du §14 de chaque design (lots disjoints, aucun fichier
   partagé ; L0 de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` d'abord ; une crate naît entière dans son lot). Pour chacun :
   implémenteur (`implementeur`, opus, arbre de travail, branche `lot/P1-<nom>`) → relecture
   complète `/full-review` lancée par toi, `--base` au commit de `develop` d'où le lot part,
   corrections par l'implémenteur → conformité (opus) → `tools/check.sh` → fusion `--no-ff`
   → l'ancien suivi des lots (archive) → push de `develop`. Tu peux lancer le lot suivant pendant la relecture du
   précédent (DEC-082), dans la limite de cinq agents.
3. **Mesures** (sous-agent `mesures`) : bancs annoncés des designs, tests d'allocation, test
   de parité des commandes ; C-2 et C-8 par tests bloquants, C-4 et C-5 mesurés ; seuils du
   temps de compilation fixés (core Q5) ; les chiffres de C-1 refaits avec Rust 1.100.
4. **Rapport** du chantier P1 (à écrire) (gabarit `docs/regles/gabarits/rapport.md`), puis
   fusion de `develop` dans `main`, push de `main`, lecture du résultat de la CI (corriger
   si elle échoue, l'écrire au rapport), l'ancien suivi des lots (archive), et **arrêt à STOP-chantier**. Ne
   démarre pas P2.

« P1 terminé » (`001-chantier-coeur.md`) : sept designs `VALIDÉ` ; une scène s'enregistre, se recharge
et redonne le même monde, test à l'appui ; C-2 et C-8 tenus par des tests bloquants, C-4 et
C-5 mesurés ; l'exemple tourne sans fenêtre et se pilote par commandes ; `tools/check.sh` et
la CI passent ; le rapport est déposé.

---

## 6. La relecture complète, en pratique

Le skill `/full-review` vit sur le poste du mainteneur (`~/.claude/skills/full-review/`) ; s'il
manque, dis-le et arrête-toi. Sa forme dans ce dépôt :
1. `python3 ~/.claude/skills/full-review/scripts/session-diff.py --out <scratchpad>/tour-1.diff --base <commit de départ>`
   lancé **depuis l'arbre du lot** (au-delà d'environ 1 500 lignes, un diff par zone).
2. Relecteur 1 : `general-purpose`, **opus**, qui appelle le skill `simplify` sur le `.diff`,
   applique ses corrections sans rien compiler, sans lancer d'agent.
3. Réécrire le diff.
4. Relecteur 2 : `general-purpose`, **opus**, qui appelle le skill `code-review` avec
   `high --max-findings all <diff>` (compte pour **deux** agents), vérifie chaque constat,
   ne modifie rien ; lui donner le chemin de `.claude/full-review-notes.md`.
5. Tri par toi : défaut réel → corrigé par l'implémenteur du lot, sur sa branche ;
   cas théorique → une ligne dans `.claude/full-review-notes.md` ; test manquant → ajouté ;
   style → ignoré. Avant de corriger : `session-diff.py --mark <…>/tour-1.mark` ; tour
   suivant sur `--since` cette marque. **Trois tours au plus** ; si le dernier trouve encore
   des défauts réels, ils sont corrigés et le rapport dit qu'ils n'ont pas été relus.
6. Supprime les `.diff` et `.mark` à la fin.

---

## 7. Comment rendre compte au mainteneur

À chaque étape notable (lot fusionné et en ligne, banc mesuré, design représenté), une ou
deux phrases en mots simples : ce qui est fait, ce que ça change pour lui, ce qui vient
ensuite. Tiens `docs/specs/A-FAIRE-DANS-L-ORDRE.md` à jour (toi seul l'écris), journal compris. Si une
décision nouvelle lui revient, un questionnaire à options, recommandation en premier ; le
travail qui n'en dépend pas continue.
