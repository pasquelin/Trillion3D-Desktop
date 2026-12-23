# L'étape `web-target` : une crate compilée deux fois

Spec : [`001-workspace-sommaire-et-validation.md`](../001-workspace-sommaire-et-validation.md) · amendement 16 de cette spec.

Trouvé en rejouant l'étape `web-target` sur `develop` : elle échoue depuis qu'une crate de macros
(`t3dd_reflect_macros`, pour lire une règle des noms à un seul endroit) dépend de `t3dd_base`.
`t3dd_base` est alors compilée deux fois dans cette étape : pour le navigateur, et pour la machine qui
construit, où son horloge prend à bon droit celle du système ; l'analyse du web jugeait cette seconde
compilation avec ses listes et refusait trois appels qui ne tournent jamais dans un navigateur.

1. **Les listes du web ne jugent que ce qui tourne sur le web**, sans aucune permission dans le code
   (la règle « aucun `#[allow]` » reste entière, et une attente `#[expect]` posée à demeure ne serait
   jamais remplie hors de cette étape) : l'analyse du web dit à la compilation qu'elle est l'analyse du
   web, par une condition de compilation à elle (`t3dd_web_analysis`, déclarée une fois pour l'espace de
   travail, que rien d'autre ne pose) ; le code d'une crate de la sélection que la condition de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
   exclut de la cible web porte, sous ces deux conditions réunies, une attente écrite avec sa raison
   (`#[expect(…, reason = "…")]` : ce chemin n'est jamais compilé pour le navigateur), là où il appelle
   ce que les listes refusent. Dans `t3dd_base` : l'horloge monotone, la date et les fichiers de verrou
   (`lock_file`, issue #116), du côté de l'hôte. Un module qui n'a pas de sens sur le web y est absent : dans
   `t3dd_alloc`, `own_groups` et `system_reads` (groupes de contrôle et clés du noyau).
   Hors de l'analyse du web, l'attribut n'existe pas ; sur la cible web non plus, et ces appels y restent
   refusés ; une attente qui ne serait plus remplie (l'appel retiré) arrête l'étape : l'analyse du web
   refuse aussi les attentes non remplies, que le format de messages qu'elle lit laisserait passer en
   simple avertissement. Le manuel de l'étape dit comment écrire ce code d'hôte.
2. **L'étape `web-target` ne tourne que nommée** (§15.9) : une fusion ne la voyait pas. L'agent qui
   conduit le chantier la rejoue sur `develop` après chaque fusion, avec le contrôle complet.

3. **Trouvé par ce lot, pour l'outillage** : sous le format de messages que lit `dev.target.check`, aucun
   avertissement n'arrête ses deux étapes (la compilation et l'analyse, pour iOS, Android et le web),
   alors que le contrôle ordinaire les refuse : à fermer par `levee-tooling`.

4. **Relevé par la conformité courte du lot, pour l'outillage** : (a) rien n'oblige encore une attente
   posée sur les listes du web à porter aussi la condition « pas sur la cible web » : écrite sous la
   seule condition de l'analyse, elle ferait taire le refus sur le web lui-même, et seule une relecture
   le verrait. Le contrôle de conformité refuse une telle attente : `levee-tooling`. (b) Le refus d'une
   attente non remplie vaut pour toute attente d'une crate analysée, pas seulement celles posées sous
   la condition : le manuel de l'étape le dit. (c) `levee-tooling` possède `xtask/**` : il part de
   `develop` après la fusion de `base-horloge-hote`.

Lot : `base-horloge-hote` (`crates/t3dd_base/src/time.rs`, `src/wall.rs` ; `xtask/src/features.rs`
pour la condition que l'analyse pose, avec son test ; le `Cargo.toml` de l'espace de travail pour la
déclarer) ; il passe quand `tools/check.sh web-target` et `tools/check.sh` passent.
