# commandes — 9. Surface de commande … Dans l'éditeur (partie 2/5)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 9.4 Réglages

Déclarés par le mécanisme de `reglages.md` §3.3, dans sa forme finale (tour d'accord, point
8), **mais pas tous par leur crate**. `t3dd_settings` dépend de `t3dd_command` : le registre
de commandes ne peut donc pas déclarer ses réglages lui-même. Qui déclare quoi :

| Réglages | Déclarés par | Comment la valeur arrive |
|----------|--------------|--------------------------|
| ceux de `t3dd_command` : domaines `command`, `job`, `event`, `session`, `script`, `gesture`, `confirmation`, `history`, `persist` | **la façade** (`t3dd_engine`, lot `core-L7`), dans un ensemble à elle, `CommandCoreSettings`, à côté d'`EngineCoreSettings` qu'elle déclare pour les crates de couche 0 (`reglages.md` §3.3, « Qui peut déclarer » ; `core.md` §3.7). Les noms restent ceux de leur domaine | une structure de valeurs ordinaires, `CommandSettingsValues` (§4), définie dans `t3dd_command`, **sans dépendance vers `t3dd_settings`** : passée à la construction du registre (`RegistryBuilder::new`), puis à chaque version, par le même chemin que les valeurs des crates de couche 0 (`reglages.md` §13, « Attendu de `core.md` », point 2 : « valeurs passées … au démarrage et à chaque version ») : la façade appelle `Registry::apply_settings` depuis son `settings_changed`, au point de service (nœud S3 du lot de service), avec les seuls champs changés (`core.md` §3.7, étape 2, et §9, « Les réglages de `t3dd_command` »). Les deux réglages de portée `track` (`command.boundary_budget_permille`, `command.busy_retry_permille`) arrivent à chaque frontière dans `BoundaryInput::budget`, lus par le nœud 1 dans la dernière version appliquée au monde de la piste ; au nœud 1, l'application d'une nouvelle version (`frame.md` §3.7, étape 1c) vient après `apply_surface_writes` : une version appliquée au pas k règle le budget à la frontière du pas k+1 (même règle que le test `settings_applied_next_boundary`) |
| ceux du module `link` (domaine `link`) | `t3dd_link` lui-même : couche 5, il peut dépendre de `t3dd_settings` | `settings_changed` de son module (`reglages.md`, nœud S3) ; les réglages à chaud passent à la boucle du lien par des mots atomiques, sans verrou ni allocation, et rien ne sonne quand aucun ne change ; ceux du rallumage attendent la préparation suivante (amendement [`042-les-arrets-de-l-auteur-de-commandes-l3`](amendements/042-les-arrets-de-l-auteur-de-commandes-l3.md) point 78) |
| ceux de l'outil `t3dd` (domaines `http`, `mcp`, `utcp`, `cli`) | l'outil, qui lie `t3dd_settings` avec ses propres sources | dans l'outil, hors de tout hôte |

La prise d'effet de chaque réglage reste celle de la table : `next_boundary` veut dire que la
valeur passée par `apply_settings` vaut à la frontière suivante ; `reload(resource(…))`, que
la ressource reprend la valeur à sa prochaine création. C-9 voit ces réglages comme les
autres : `settings_coverage` et `every_setting_states_machine_dependence` parcourent les
ensembles de la façade (`reglages.md` §12).

« Défaut » donne la valeur, puis `machine = none` (la bonne valeur ne dépend pas de la
machine, DEC-105) ou un défaut `derived(fonction, reads = [faits])` ; puis l'origine.
« Portée » donne la portée du réglage (`global`, ou `track` : une valeur par monde), les
**sources** où une valeur peut être posée (défaut, projet, plateforme, scène, utilisateur,
session) et l'**écrivain** (`author` ou `player`). « Prise d'effet » emploie ses mots
(`next_boundary`, `reload(<cible>)` avec sa raison). Les sources de l'outil `t3dd` sont
les siennes (défaut, utilisateur, session). **Aucun réglage de ce design ne
dépend du matériel** ni de la cadence des pas : le budget de la frontière et le délai
conseillé de `busy` sont des fractions du pas, qui suivent `frame.sim.rate_hz` (120 pas par
seconde par défaut dans un nouveau jeu, DEC-116), les trois dossiers par défaut sont des faits du système d'exploitation,
pas du matériel ; les durées en millisecondes sont des durées de personne ou de client
(une confirmation, un geste, un client qui ne lit plus), pas des budgets de calcul ; seuls
les quatre réglages `command.play.*` (DEC-136, §3.16) sont `simulation` : refuser ou retarder
une action de jeu change la partie, donc au rejeu leur valeur vient du relevé, et chez un
client elle vient du monde qui fait foi (`reglages.md` §3.17).

