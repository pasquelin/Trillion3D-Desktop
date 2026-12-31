# Conventions de code Rust

> S'applique à tout le code du dépôt : moteur, éditeur, outils, bancs, exemples, et aux
> jeux créés avec le moteur. Chaque règle renvoie à l'exigence ou au but qu'elle sert.

## Langue

- Documentation de développement (`docs/`, hors `docs/help/`) : français. Elle est
  provisoire : elle sera supprimée quand le travail sera fait (DEC-059).
- Documentation d'utilisation (`docs/help/`) : anglais. Elle sera traduite plus tard,
  en une session dédiée. Elle ne cite aucun autre moteur.
- Code, identifiants, commentaires, rustdoc, messages de commit : anglais.
- **Nos noms, partout.** Crates, fichiers, modules, types, fonctions, variables,
  commandes, formats, messages : rien ne porte un nom venu d'un autre moteur, même adapté ou
  traduit, et aucun texte n'en cite un, pas même un commentaire (règle n°1, DEC-018). Un nom dit
  ce que la chose fait. L'outil de conformité compare des empreintes : il n'écrit aucun nom
  (`tools/conformity/src/vocabulary_patterns.rs`,
  `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`, §15.7).
- Les termes génériques du métier sont permis : ils n'appartiennent à personne.
- **Rien en dur.** Aucun nombre littéral nu sur une valeur de comportement, de qualité, de
  coût ou de limite : c'est un réglage déclaré, avec un défaut (règle n°4). Les rares
  constantes admises sont nommées, écrites une fois, et commentées.

## Crates

| Règle | Sert |
|-------|------|
| Petites crates, une responsabilité chacune. Préfixe `t3dd_`. | D14 |
| Chaque fonctionnalité du moteur est un module que le projet choisit (DEC-101). Non choisi : il n'est ni compilé dans le jeu livré, ni chargé. Choisi mais éteint pendant le jeu : il ne coûte rien — aucun système ordonnancé, aucune mémoire, aucune ressource GPU. Le socle (ce dont tout dépend) est la seule partie toujours présente ; la spec `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/` dit ce qui en fait partie. Un nouveau projet part d'un jeu de modules actifs par défaut : son auteur retire, il n'a pas tout à activer. | D14, D16 |
| Dépendances acycliques, en couches (`docs/regles/16-decoupage-en-crates.md`). Une crate ne dépend que de crates de sa couche ou d'une couche inférieure, sans cycle. | D14 |
| Pas de génériques dans les API publiques entre crates, sauf justification dans le design. Préférer types concrets, traits objets aux frontières froides, fonctions non génériques qui délèguent. | D14 |
| Les macros procédurales vivent dans des crates `*_macros` séparées et légères. | D14, D5 |
| Code propre à une plateforme isolé par `cfg(target_os)` dans des modules dédiés, jamais dispersé. | — |
| Versions de dépendances uniquement dans `[workspace.dependencies]`. | stack |
| Les maths viennent de `t3dd_math`, et de là seulement : aucune autre crate ne dépend d'une bibliothèque de maths ni de SIMD portable (`glam`, `wide`) (DEC-072). De même, chaque besoin commun a une seule crate du socle qui le porte ; on ne le réécrit pas ailleurs. | D14 |
| Chaque crate déclare son chantier et son design dans `[package.metadata.t3dd]`. | règle n°1 |
| Aucune de nos crates n'a de script de build, sauf justification écrite dans son design (DEC-094). Le contrôle automatique entre dans `dev.crate_graph.check` en P1. | D5, D14 |
| Toute feature Cargo compile sur macOS, Linux et Windows, sauf celle marquée explicitement « propre à une plateforme » dans son manifeste et dans son design ; la CI et `tools/check.sh` ne l'activent que sur sa plateforme (DEC-117). Un SDK propre à une plateforme s'isole par un `cfg` de plateforme (DEC-099). | D14 |

## Données et mémoire

| Règle | Sert |
|-------|------|
| Pas de `Rc` ni d'`Arc` dans les données de jeu. Les références entre entités sont des handles générationnels. Seule exception, pour l'infrastructure d'un monde et non pour ses données (DEC-115) : une possession partagée est admise si elle est unique par monde, prise hors d'une image, et visible par commande. | D1 |
| Composants en SoA, `Copy` quand c'est possible, sans pointeur vers d'autres composants. | D1, T-CPU-1 |
| Aucune allocation dans un système chaud. Mémoire temporaire : aréna de frame. Mémoire durable : pool ou capacité réservée au chargement. | D4, C-2 |
| Tout système chaud a un test d'allocation qui échoue à la première allocation. | C-2 |
| Données partagées entre threads alignées pour éviter le faux partage (taille jamais supposée, `10-tout-reglable.md` ; 128 octets sur la machine de mesure du moment). | T-CPU-1 |
| Changements structurels de l'ECS différés et appliqués en lot aux points de synchronisation. | T-CPU-8 |

## Concurrence

| Règle | Sert |
|-------|------|
| Un système déclare ses accès en lecture et en écriture ; l'ordonnanceur en déduit le parallélisme. Parallèle par défaut. | D2 |
| Pas de mutex sur le chemin d'une frame. Échanges entre threads par files sans verrou. Seule exception (DEC-093) : dans un build instrumenté, les verrous que prend le client du profileur. | T-CPU-5 |
| Aucune attente bloquante dans une frame : ni I/O, ni compilation, ni lecture GPU. | D13, T-LAT-6 |
| Pas de thread créé hors de l'ordonnanceur du moteur, sauf threads dédiés listés dans un design validé. Les bibliothèques tierces utilisent l'ordonnanceur du moteur. Exception (DEC-093) : dans un build instrumenté, le client du profileur et ses threads ; et les threads de travail de l'exemple de P0, écrit avant l'ordonnanceur. | D2 |
| Les exceptions de l'instrumentation ne valent que pour un build instrumenté : jamais pour un build publié, ni pour un build qui produit un chiffre publié (DEC-093). | D2, T-CPU-5 |

## Travail inutile

| Règle | Sert |
|-------|------|
| Un système ne fait rien si ses entrées n'ont pas changé. La détection de changement est fournie par l'ECS. | D16, C-5 |
| Aucun rendu si rien ne change dans l'éditeur. | D16 |

## Commandes

| Règle | Sert |
|-------|------|
| Toute action et toute lecture d'état est une commande enregistrée. Aucune fonction d'action appelable seulement depuis l'interface. | règle n°3 |
| Les arguments et le résultat d'une commande sont des types décrits par schéma. | PIL-1, PIL-6 |
| Une commande destructrice est marquée comme telle et passe par les transactions. | PIL-9 |

## Code propre

Décision du mainteneur (DEC-042) : **aucun `unsafe`, rien qui contourne le compilateur.**
L'`unsafe` vit seulement dans une crate-frontière, dossier fait (DEC-083, DEC-086).
Quand le compilateur refuse un code, on revoit la structure du code. On ne fait pas
taire le compilateur.

`unsafe` n'est admis qu'à une condition (DEC-083) : **on ne peut pas faire autrement, et
c'est justifié par écrit.** Avant d'en écrire ou d'en demander un, on cherche toujours sur
le web si une solution existe sans lui. Le détail est plus bas, « Avant tout `unsafe` ».

| Interdit | À la place |
|----------|------------|
| `unsafe` : bloc, fonction, trait ou implémentation | du Rust sûr ; une bibliothèque éprouvée qui offre une interface sûre |
| `transmute`, pointeurs bruts, `static mut`, `UnsafeCell` écrit à la main, variantes `_unchecked` | types et conversions vérifiés, itérateurs, tranches |
| `#[allow(...)]` pour faire taire un avertissement | corriger la cause ; à défaut `#[expect(..., reason = "…")]`, rare et relu |
| `unwrap`, `expect` pour ne pas traiter une erreur | `Result` avec un type d'erreur précis |
| `clone()` ou comptage de références pour apaiser le vérificateur d'emprunts | revoir à qui appartient la donnée ; handles générationnels |
| `mem::forget`, fuite volontaire pour échapper à une durée de vie | une durée de vie correcte |
| Conversion `as` qui tronque en silence | `try_from`, ou une conversion nommée et bornée |
| `todo!`, `unimplemented!`, `dbg!`, code mort | finir, ou retirer |

Un gain de vitesse justifie un `unsafe` quand une mesure rejouable montre qu'aucun code
sûr ni aucune bibliothèque éprouvée ne fait aussi bien. D'abord on mesure, on restructure,
on cherche une bibliothèque éprouvée. L'`unsafe` vient avec les trois écrits de DEC-083.
Alors la voie la plus rapide prime, dans une crate-frontière (DEC-086, DEC-311). Le
`unsafe` interne d'une bibliothèque tierce n'est pas le nôtre : on la choisit éprouvée,
et le design la cite.

### Les crates-frontière

Rust impose le mot `unsafe` pour tout appel à du code qui n'est pas du Rust : l'API
graphique du système, une bibliothèque C ou C++, le chargement d'une bibliothèque à
chaud. C'est là que vit tout `unsafe` admis, et c'est encadré.

| Règle |
|-------|
| Chercher d'abord une bibliothèque tierce qui offre déjà une interface sûre : la meilleure frontière est celle qu'on n'écrit pas. |
| Une crate-frontière ne fait qu'une chose : envelopper une bibliothèque non Rust ou un appel au système, et offrir une interface sûre. Aucune logique du moteur n'y vit. |
| Un seul autre cas est admis (DEC-076) : un point que Rust lui-même marque `unsafe` sans appel à du code étranger, comme l'allocateur de test qui compte les allocations. Le design cherche d'abord une bibliothèque éprouvée qui le fait ; s'il n'en trouve pas de convenable, il demande une crate-frontière dédiée à ce seul point. |
| Un `unsafe` admis pour la vitesse (DEC-086) vit lui aussi dans une crate-frontière dédiée à ce seul point, derrière une interface sûre. |
| Elle est inscrite dans `tools/frontieres-autorisees.txt` par **l'agent qui conduit le chantier**, une fois les trois écrits faits (DEC-086). Ni un implémenteur ni un architecte n'écrit dans ce fichier. Le rapport de chantier cite chaque inscription : le mainteneur la relit à la porte. Le contrôle automatique refuse `unsafe` dans toute autre crate. |
| Le design la demande, section « Frontières non Rust » : quelle bibliothèque, la recherche faite sur le web (DEC-083), pourquoi aucune interface sûre existante ne convient, quels appels. |
| Chaque bloc `unsafe` porte un commentaire `// SAFETY:` qui énonce l'invariant, et ne contient qu'une opération. |
| La crate a ses tests sous Miri ou sous sanitizers quand l'outil le permet. |
| Son manifeste n'hérite pas de l'interdiction du workspace : il porte sa propre table de lints, identique à celle du workspace, sauf pour `unsafe_code`. |

### Avant tout `unsafe`

Décision du mainteneur (DEC-083) : `unsafe` peut être utilisé à la seule condition qu'on
ne puisse pas faire autrement, et qu'on le justifie. On vérifie toujours sur le web si une
solution est possible sans lui. Trois écrits précèdent donc tout `unsafe` :

| # | Écrit | Contenu |
|---|-------|---------|
| 1 | La recherche sur le web | Ce qui a été cherché : une bibliothèque qui offre déjà une interface sûre, une version plus récente de la dépendance, le problème connu et son contournement, une autre approche. Les sources lues, avec leur adresse, et la date. |
| 2 | Pourquoi rien ne convient | Pour chaque piste trouvée, ce qui l'écarte : ce qu'elle ne fait pas, ce qu'elle coûte, sa licence, son état. « Rien trouvé » se dit aussi, avec ce qui a été cherché. |
| 3 | Ce que l'`unsafe` enveloppe | Les appels ou le point exact, et l'invariant qui les rend sûrs. |

Ils s'écrivent dans le design, section « Frontières non Rust ». En P0, qui n'a pas de
design à valider, ils s'écrivent dans `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`. Sans eux, pas
d'`unsafe` : la relecture de conformité le relève comme un écart.

Une solution sans `unsafe` qui existe mais fait moins bien se dit aussi : ce qu'elle
fait, ce qu'elle ne garantit pas, et ce que l'`unsafe` apporterait de plus. C'est
l'agent qui conduit le chantier qui tranche, en inscrivant ou non la crate-frontière
(DEC-086) ; il l'écrit, et le mainteneur relit ce choix à la porte du chantier.

### Erreurs

| Règle | Sert |
|-------|------|
| Pas de `unwrap` ni d'`expect` sur un chemin d'exécution du moteur, sauf invariant démontré et commenté. Les erreurs remontent par `Result` avec des types d'erreur précis. | PIL-6 |
| En release, `panic = "abort"` pour les outils, les bancs et le profil web ; le code de jeu livré est compilé avec la récupération de panique active et la panique est attrapée à la frontière de chaque système, qui est suspendu et signalé (DEC-204). Hors de cette frontière, un panic est un bug, pas un mécanisme de contrôle : les erreurs restent des valeurs. | T-BUILD-1 (amendée), T-JEU-8, T-WEB-2 |

## Instrumentation

| Règle | Sert |
|-------|------|
| Chaque système, chaque passe de rendu, chaque tâche longue ouvre une zone Tracy. | brief |
| Les compteurs exigés par les critères (allocations par frame, compilations de pipeline) sont exposés par commande. | C-2, C-3 |
| L'instrumentation coûte zéro quand elle est désactivée à la compilation. | — |
| Un chiffre d'exécution publié se mesure sur un build sans instrumentation (DEC-094). | `05-criteres-chiffres.md` |

## Tests, exemples, bancs

- Tests unitaires dans la crate, à côté du code.
- Un exemple exécutable par chantier dans `examples/`, lançable et pilotable depuis le
  terminal.
- Les bancs vivent dans `bench/`, chacun avec sa fiche (`docs/regles/gabarits/banc.md`).
- Un correctif de bug arrive avec le test qui l'aurait attrapé.
- **Choix du mainteneur (2026-12-20) : la qualité des essais, pas leur nombre.** Un essai mort, en
  double ou qui ne prouve rien est retiré ; un essai lent est rendu plus rapide à preuve égale.
  - Une crate a un seul programme d'essais d'intégration (`tests/main.rs` et ses modules). Seul
    reste à part un essai qui a besoin de son propre processus : compteur d'allocations global,
    horloge posée une fois, signaux. Son commentaire dit pourquoi.
  - Les essais de concurrence `loom` se compilent optimisés, par un réglage de profil de la crate.
  - Une mesure de durée n'est pas un essai : elle vit dans `bench/`, avec sa fiche.
  - Un essai qui joue du temps l'avance par une horloge simulée, jamais par une attente réelle,
    sauf quand le temps réel est ce qu'il prouve.
- **Les aides d'essai partagées entre crates** (décision du conducteur du 2026-12-06, versée par
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` [`010-commandes-api-publique.md` §4](../specs/P1-coeur-du-moteur/007-commandes-et-pilotage/010-commandes-api-publique.md), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology` (archive), `001-socle-du-moteur-et-reglages/208-reglages-decision-029-validation.md` et
  `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`032-audit-des-macros-et-des-aides-d-outillage`](../specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/032-audit-des-macros-et-des-aides-d-outillage.md)). Une aide d'essai qu'emploient les essais d'autres crates (ce qui
  fabrique, règle ou compte pour un essai : un constructeur, une doublure, une machine d'essai, un
  levier, un crochet, un compteur) vit une seule fois, dans la crate qui possède
  les types qu'elle fabrique : dans un module `src/test_support.rs`, ou à côté du type qu'elle
  fabrique quand elle en lit l'intérieur, toujours sous les deux mêmes barrières. Ce code est ouvert par
  une option de crate `test-support`, déclarée `test-support = []` (elle n'allume aucune
  dépendance ni aucune option), et il porte deux barrières :
  `#[cfg(any(test, all(feature = "test-support", debug_assertions)))]`. L'option n'est demandée
  que par une déclaration de `[dev-dependencies]`, jamais par `[dependencies]`, ni par une
  option, ni par `default` ; la dépendance d'essai d'une crate sur elle-même, pour ses propres
  essais d'intégration, n'est jamais renommée. Ainsi un build livré ne contient aucune aide, même
  si l'option est allumée par erreur, puisqu'il n'a pas les assertions de débogage. Le contrôle du
  graphe des crates refuse toute autre forme, et le contrôle des valeurs en dur lit ce code comme
  du code d'essai. **Exceptions, les seules admises**, chacune nommée avec sa raison dans son
  design et dans un commentaire au-dessus de l'aide : (1) `SchedulerConfig::for_tests`,
  `CpuTopology::given_levels`, `CpuTopology::given_one_level` et
  `t3dd_topology::test_support::one_level_machine`, avec `t3dd_topology::test_support::levels_machine`
  qu'elle appelle (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` l'ancien texte `041-la-machine-d-une-rangee-donnee-aux-essais-qui-ne-portent` (archive), validé, et l'ancien texte `045-les-aides-d-essai-de-l-ordonnanceur-telles-que-le-lot-11` (archive) point 6), sous
  `cfg(any(test, feature = "test-support"))`, parce que les essais de `t3dd_gpu_metal` les
  appellent sous le profil `bridge-alloc`, qui éteint les assertions de débogage pour compter les
  allocations ; (2) l'option `table-measure` de `t3dd_metal_bridge`, qui doit tourner dans une
  mesure sans assertions (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `033-les-tables-plates-de-metal-mesurees-et-le-retrait-de-gpu` (archive) ligne 6 (b)) ; (3) l'option `conformance` de
  `t3dd_gpu` (la suite de conformité et ses aides), que les essais des réalisations jouent aussi
  sous le profil `bridge-alloc`, sans assertions ; (4) `t3dd_gpu::test_images::TestImages`, sous
  `cfg(any(test, feature = "test-support"))`, que les essais de `t3dd_gpu_metal` construisent sous
  le même profil (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `039-le-graphe-des-images-des-essais-ecrit-une-fois` (archive), validé), et avec lui `GpuDevice::watcher_looping` et
  son champ, qu'attend `TestImages::new` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` l'ancien texte `050-les-cases-de-lots-de-la-reference-reprises-dans-l-ordre` (archive) (f), validé) ; (5) une aide de
  `t3dd_base::test_support`, sous `cfg(any(test, feature = "test-support"))` : la borne d'une
  attente des essais (`TEST_WAIT_LIMIT`, une constante), parce que le profil `bridge-alloc`, qui
  éteint les assertions de débogage pour compter les allocations, construit les essais de
  `t3dd_gpu_metal`, qui y prennent la borne d'une attente (`TEST_WAIT_LIMIT`) ; les essais en
  version optimisée se jouent par le profil `test-optimized`, qui garde les assertions ; jamais
  dans le livré, l'option n'étant demandée que par une déclaration de `[dev-dependencies]`
  (décision du mainteneur du 2026-12-12, par questionnaire : « Oui » ; l'ancien texte `067-les-aides-d-essai-du-socle-de-la-facade-et-de-l-hote` (archive) point 7 ; décision du mainteneur du 2026-12-12, par questionnaire : « Resserrer à
  la seule durée » et « Corriger la phrase ») ; (6) l'option `self-test` de `t3dd_editor` et celle de
  `t3dd_controls` qu'elle allume (l'auto-essai de l'éditeur, ses modules `selftest` et
  `self_test_loop`, et les aides des composants qu'il lit), sous `cfg(feature = "self-test")` sans
  `debug_assertions`, parce que l'auto-essai se joue sur une construction `--release` en plein écran,
  comme la personne voit l'éditeur ; jamais dans le livré, l'option n'étant allumée que par la ligne de
  commande de qui le lance, et la liste `tools/hors-livre.tsv` les nommant (`009-editeur`, validé par l'agent qui conduit le 2026-12-14). Toute autre exception se demande au mainteneur, par une précision de la spec qui dit pourquoi les
  deux barrières ne peuvent pas tenir.

## Lints et format

- `cargo fmt` et `cargo clippy` passent sans avertissement sur GitHub : à chaque
  push d'une branche de lot, et à chaque push de `develop` (DEC-089). Les avertissements sont refusés
  par le réglage `build.warnings` de Cargo, jamais par `RUSTFLAGS`. La configuration est au
  niveau du workspace.
- Aucun `#[allow]`. Si un avertissement ne peut pas être corrigé, `#[expect(..., reason = "…")]`,
  relu par la conformité.

## Commits et branches

- Un lot de design = un arbre de travail git = une branche = une suite de commits
  cohérente (DEC-062). L'implémenteur committe sur la branche de son lot, dans son arbre.
  Il ne committe jamais sur `develop` ni sur `main`, et ne pousse rien.
- Message : `P#(crate): résumé à l'impératif`, en anglais. Exemple :
  `P1(ecs): add archetype storage`.
- Deux lots ne modifient jamais le même fichier (section « Découpage en lots » du design).
- Une livraison de code passe par une relecture complète avant d'être rendue (DEC-078,
  `docs/regles/12-lancer-les-agents.md`). Ses corrections reviennent à l'implémenteur, qui les committe
  sur la branche du lot.
- Rien n'est fusionné sans relecture complète, sans relecture de conformité, ni sans
  le contrôle du lot sur GitHub (`tools/check.sh --lot`), qui comprend le contrôle de conformité (étape `conformity`). Un lot relu est
  fusionné par l'agent qui conduit le chantier, sans attendre de demande (DEC-079), dans
  `develop` ; il pousse ensuite `develop` (DEC-085, DEC-089), jamais en force. L'auteur
  pousse la branche de son lot pour son contrôle sur GitHub. `main` est la branche de la CI : elle n'avance qu'à la fin de chaque
  chantier, avant la porte, quand l'agent y fusionne `develop` et pousse `main`. La CI
  tourne alors une fois ; l'agent regarde son résultat, corrige si elle échoue, et l'écrit
  dans le rapport (DEC-089).
