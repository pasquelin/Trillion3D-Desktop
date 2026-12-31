# presentation — 14. Découpage en lots (partie 1/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

## 14. Découpage en lots

**Quand un lot peut partir (DEC-240, DEC-242).** DEC-242 ne laisse partir avant la porte de P1 que
le code des crates-frontière **de `010-carte-graphique/001-gpu-sommaire-et-validation.md`**. **Aucun lot de ce design ne part avant la porte de
P1** : ni ses modules, ni ses exemples, ni ses bancs, ni ses quatre crates-frontière. **Décidé**
(question 7 (a) du §13.4, DEC-251) : DEC-242 n'est pas étendue, les quatre crates-frontière de ce
design attendent la porte de P1, et les deux places de DEC-242 restent aux crates de `010-carte-graphique/001-gpu-sommaire-et-validation.md`. Après la porte de P1, un lot part quand ce qu'il emploie est
fusionné dans `develop` et que la conduite du chantier le permet (`002-table-des-lots.md`).

**Ce que les lots emploient de P1** (le détail, crate par crate, se relit au lancement de chaque lot
contre `develop`, comme `010-carte-graphique/001-gpu-sommaire-et-validation.md` §14 le fait) :

| Lots | Ce qu'ils emploient de P1 |
|------|---------------------------|
| `win32-pont-L1`, `apple-pont-L1`, `android-pont-L1`, `openxr-pont-L1` | **rien** : elles ne dépendent que de `windows`, `objc2-*`, `ndk`, `openxr` |
| `entrees-L1` à `entrees-L4`, `entrees-gameinput` (`002-boucle-d-image` A12) | `t3dd_module` (déclaration, préparation, installation, arrêt, état « bloqué ») ; `t3dd_command` (commandes, `play = input`, le puits typé demandé au §13.6) ; `t3dd_settings` (réglages, réglages à clé, portée `user`) ; `t3dd_collections` (`SpscRing`, `BoundedQueue`) ; `t3dd_ecs` (la ressource d'état du module, dans le monde de la piste principale) ; `t3dd_tasks` (`spawn_dedicated`, `DedicatedRole::Peripheral`, `CoreOccupancy::Sleeping`) ; de `t3dd_frame`, le point d'accroche, `InputSinceBoundary`, `LateInputValue` et `PacingMarker::InputSample` (§13.6, demandes 1 et 2), qui **ne sont pas de P1** : le lot `frame-accroche-entrees` de P2 les code |
| `fenetre-L1`, `fenetre-L2` | les mêmes, plus `AttachedRole::Main` d'`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` et la remise du fil principal de la façade (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, §13.6) |
| `presentation-L1` à `presentation-L5`, `basse-latence-L1`, `xr-L1`, `xr-L2` | les mêmes, plus `t3dd_frame` (`OutputStage`, `PresentationClock`, `WakeHandle`) et les lots de `010-carte-graphique/001-gpu-sommaire-et-validation.md` nommés ligne par ligne ; `LatePresentation` **n'est pas de P1** : il s'écrit en P2 par `frame-presentation-tardive`, après `frame-accroche-entrees` (`002-boucle-d-image` A13.95 (f)), et chaque lot qui le lit le nomme à sa ligne |
| `exemple-L1` à `exemple-L3`, `bancs-L1` à `bancs-L3` | la façade (`t3dd_engine`) et les lots de ce design qu'ils nomment |

