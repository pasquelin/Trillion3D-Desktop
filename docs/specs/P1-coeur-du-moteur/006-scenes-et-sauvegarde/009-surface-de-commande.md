# scene — 9. Surface de commande … Dans l'éditeur (partie 1/2)
Index : [scene.md](001-scene-sommaire-et-validation.md)

## 9. Surface de commande

Noms selon la grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3. Domaine `scene` (module `scene`) ; les
commandes `history.*` sont déclarées par `t3dd_command` (socle, point 10 du tour d'accord), avec
les verbes `undo` et `redo` retenus ; elles sont listées ici parce que ce design en fixe le sens pour
un document de scène. **Portée** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.15) : toute commande qui nomme un document
ouvert en édition est `scope = track`, sur la **piste d'édition** du document, que l'enveloppe nomme
(`track`, la piste principale par défaut ; §3.15) ;
`scene.open`, `scene.create`, `scene.list`, `scene.status`, `scene.document.*`, `scene.migration.list`
et `scene.migrate`, `scene.validate`, `scene.diff` sur des chemins sont `scope = global` ;
`scene.projection.*` et `scene.close` d'une scène chargée en jeu visent la piste du monde nommé.
Toutes rendent l'enveloppe `t3dd.result.v1`. Arguments communs à toute commande d'édition : `document` (poignée, identité ou
chemin), `expect_revision?`, `expect_objects?`, `dry_run`. **Il n'y a pas de « document actif »**,
état caché qu'aucune commande ne montrerait : sans `document`, la commande vise le seul document
ouvert en édition sur la piste de l'enveloppe ; s'il y en a plusieurs ou aucun, elle rend
`scene.document_required` avec la liste des documents ouverts sur cette piste. Ce que l'éditeur
appelle « la scène courante » est un état de son interface (P3b), qui nomme toujours `document`. Un objet
se désigne par un `ObjectRef` (§3.8). Les résultats d'édition rendent `revision`, `step`, les
identifiants créés et les avertissements.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `scene.create` | `path?`, `layout?` | document neuf, vide, non enregistré : poignée, identité | `control` | non | `scene.opened` |
| `scene.open` | `path` ou `document_key`, `mode` (`edit`, `play`), `into` (`new_track`, une piste, ou rien), `read_only?`, `types?` (lecture sélective), `wait_ms?` | refusé sur une piste d'une paire en marche (`scene.pair_running`, §3.18, avec `frame.pause` pour débloquer) ; travail de fond ; à la fin : poignée, identité, révision, nombre d'objets et d'entités, erreurs et blocs gardés | `control` | non | `job.progress`, `scene.opened` (édition) ou `scene.loaded` (jeu), `scene.load_failed`, `scene.module_missing` |
| `scene.close` | `document`, `remove_entities?` | document fermé ; entités retirées ou laissées | `control` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec la commande qui enregistre) | **oui** (`005-projection-chargement-et-enregistrement.md` A20.6 (e) ; `005-projection-chargement-et-enregistrement.md` A22.2) : `undone_by = result` : le résultat rend `scene.open {path}`, qui rouvre le contenu, qui est le fichier ; pour un document ouvert en édition qui a des fichiers, un travail de fond compare d'abord les données de chaque fichier (taille, date, identité) à celles gardées à l'ouverture ou au dernier enregistrement, et relit l'empreinte d'un fichier qui a bougé : un fichier réécrit par un autre outil voit sa version en mémoire gardée en copie (origine `discarded`), et le résultat rend aussi `scene.reload {backup: n}` ; l'historique d'un document propre part (exclusion écrite de PIL-9) ; avec `remove_entities`, `scene.projection.add` reprojette | `scene.closed` |
| `scene.changes.clear` | `document` | changements non enregistrés abandonnés (`001-scene-sommaire-et-validation.md` A20) : travail de fond (relecture du fichier, comparaison enregistrement par enregistrement, copie des fichiers que les changements touchent dans la réserve commune, un groupe ; `005-projection-chargement-et-enregistrement.md` A20.6), puis un pas appliqué comme une édition longue à la frontière de la piste d'édition ; document propre ; résultat : pas, révision, comptes, rang de la copie gardée, `file_changed_since_open` ; `unchanged` si rien n'est à abandonner ; annulation : le pas (`history.undo`) et la copie (`scene.reload {backup}`) | `destroy`, `undo = step` | **oui** | `scene.changed`, `history.changed`, `scene.projected` |
| `scene.reload` | `document`, `backup?` (rang d'une copie dans la réserve commune de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) | document relu depuis son fichier, ou depuis la copie `backup` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec `scene.changes.clear` dans `hint_command`) ; sans `backup`, `unchanged` si le fichier n'a pas changé ; sinon historique vidé ; projection mise à jour par différence (§3.13) ; l'essai à blanc et le résultat disent `file_changed_since_open` et les pas qui partent | `control` | **oui** (A20.6 (c) ; `005-projection-chargement-et-enregistrement.md` A22.2) : quand le fichier a changé, la version en mémoire qu'il remplace est d'abord gardée en copie (origine `discarded`), et `undone_by = result` rend `scene.reload {document, backup: n}` qui la remet ; avec `backup`, la version remplacée est gardée de même ; l'historique d'un document propre part (exclusion écrite de PIL-9) | `scene.reloaded`, `history.changed`, `scene.projected` |
| `scene.save` | `document`, `overwrite?` | fichiers écrits, octets, révision enregistrée, copies gardées (une par tranche remplacée) ; `unchanged` si propre ; termine d'abord, par le mécanisme commun, une écriture coupée de ses fichiers (`persist.write_interrupted`, §3.13) | `persist` (travail de fond si gros ; toutes les tranches par un seul `replace_files`, qui garde la version précédente) | **oui** : la version remplacée de chaque tranche est dans la réserve (`backup.restore`, `scene.reload {backup}`) | `scene.saved` |
| `scene.save_as` | `document`, `path`, `switch?` (vrai par défaut) | chemin, identité neuve ; le fichier d'origine n'est pas touché | `persist` | **oui** sur un chemin qui existe : la version remplacée est dans la réserve ; non sinon | `scene.saved` |
| `scene.list` | `mode?`, `track?` | documents ouverts et scènes chargées : poignée, identité, chemin, mode, révision, propre ou non, cibles, piste d'édition, édition longue en cours, enregistrement interrompu ou mélangé | `observe` | non | — |
| `scene.describe` | `document` ou `path` | en-tête, format, disposition, types utilisés (versions lues, version du code, pas en attente), modules absents, blocs gardés, inclusions, compositions, réglages, erreurs, tailles | `observe` | non | — |
| `scene.status` | — | chargements et enregistrements en cours (progression, budgets consommés), mémoire par document, taille des historiques ; blocs non chargés pour l'hôte (`skipped_for_host`, DEC-136) | `observe` | non | — |
| `scene.get_fingerprint` | `document` | empreinte de la forme résolue (documents inclus et instanciés, versions et formes des types) ; un travail de fond si le document est gros (DEC-136, §3.18) | `observe` | non | — |
| `scene.validate` | `path` ou `document`, `deny?` (sortes de remarques qui font échouer : `filled`, `unknown`, `orphaned`…) | erreurs et avertissements par fichier, ligne, colonne ; rien n'est projeté | `observe` | non | — |
| `scene.migrate` | `paths` ou `documents`, `grave_filled?`, `drop_retired?`, `drop_unknown_fields?` | par document : pas appliqués, blocs gardés, fichiers écrits | `persist` | **oui** : la version remplacée de chaque fichier est dans la réserve (`backup.restore`) | `scene.saved` |
| `scene.migration.list` | `type?`, `module?` | pas déclarés : type, versions, résumé, forme | `observe` | non | — |
| `scene.diff` | `a`, `b` (chemin, document, ou `document@révision`), `limit?`, `format?` (`entries`, `text` ; seconde passe) | différences par identité, **sémantiques** (§3.19) : objets ajoutés, retirés, **déplacés**, **renommés**, composants ajoutés, retirés, migrés, champs avant et après, surcharges, pistes, métadonnées, réglages, chacun avec le chemin lisible de l'objet de chaque côté ; en `text`, une ligne par entrée | `observe` | non | — |
| `scene.merge` (seconde passe, DEC-143 ; verbe `merge` ajouté à `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3) | `base`, `ours`, `theirs` (chemins ou documents), `out?` (chemin ; sinon le résultat est rendu), `migrate?` (monter les blocs à la version du code avant de fusionner, dans un hôte), `dry_run` | conflits listés (sorte, objet, composant, champ, base, nôtre, leur) ; fichier écrit ; nombre de feuilles fusionnées | `persist` avec `out` (par `replace_file`), `observe` sinon | **oui** avec un `out` qui existe : la version remplacée est dans la réserve ; non sinon | — |
| `scene.conflict.list` | `document` | conflits de fusion gardés dans le document | `observe` | non | — |
| `scene.conflict.set` | `document`, `conflict`, `pick` (`base`, `ours`, `theirs`) ou `value` | conflit réglé et retiré de la table ; valeur effective | `edit` (un pas) | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.schema.generate` (T-REG-4) | `path?` (défaut `.t3dd/schema/scene.schema.json`) | chemin écrit, types couverts, empreinte | `persist` | **oui** sur un fichier qui existe : version remplacée dans la réserve ; non sinon | — |
| `scene.layout.set` | `document`, `layout` (`single`, `sharded`), `shards?` | disposition retenue, appliquée au prochain enregistrement | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.object.create` | `parent?`, `after?`, `objects` (nom, composants et valeurs, ou défauts), `copy_of?` | identités, chemins, poignées d'entité | `edit` | non | `scene.changed` |
| `scene.object.destroy` | `objects`, `with_children?` (vrai par défaut) | objets retirés, références devenues pendantes ; le plan dit les blocs gardés qui partent avec eux (`003-architecture-format-et-migration.md` A21.12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed`, `scene.reference_dangling` |
| `scene.object.set` | `object`, `name?`, `parent?`, `after?` | état relu | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.object.get` | `object`, `types?` | identité, chemin, poignée, nom, parent, ordre, révision, composants (valeurs par la réflexion), blocs gardés, surcharges reçues | `observe` | non | — |
| `scene.object.list` | `parent?`, `with?`, `without?`, `changed_since?` (révision), `limit`, `cursor` | page d'objets, nombre total | `observe` | non | — |
| `scene.object.search` | `name?`, `path?`, `type?`, `id?` | objets trouvés | `observe` | non | — |
| `scene.component.add` | `object`, `type`, `value?` | valeur effective | `edit` | non | `scene.changed` |
| `scene.component.remove` | `object`, `type` | valeur retirée ; refusé sur un bloc gardé en lecture seule (`scene.component_read_only`, A21.12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.component.set` | `object`, `type`, `value` ou `field` + `value` | valeur effective ; bornes vérifiées par la réflexion (`invalid_arguments`, champ et plage) ; refusé sur un bloc gardé en lecture seule (`scene.component_read_only`, A21.12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.component.get` | `object`, `type`, `field?` | valeur | `observe` | non | — |
| `scene.instance.create` | `parent?`, `source` (chemin ou identité), `variant?`, `placement?` | identité de l'instance, objets dérivés | `edit` | non | `scene.changed` |
| `scene.instance.set` | `object`, `variant?`, `source?`, `detach?` | état relu ; avec `detach`, identités des objets copiés | `edit` | **oui** : un pas (`history.undo`) ; les surcharges abandonnées au détachement sont dites et rendues par l'annulation | `scene.changed`, `scene.overrides_orphaned` |
| `scene.instance.get` | `object` | source, variante, surcharges (appliquées, orphelines), objets dérivés | `observe` | non | — |
| `scene.override.set` | `instance`, `target` (chaîne), `type`, `field?`, `value` ou `add`, `remove`, `parent` (chaîne d'identifiants d'origine depuis l'instance, vide pour l'instance elle-même) et `keep_world?` (défaut : le réglage `scene.override.keep_world_default`, vrai ; la transformation locale est surchargée dans le même pas pour garder la place dans le monde) ; `variant?` (pour écrire dans une variante d'une composition) | surcharge posée ; refus `scene.override_parent_cycle`, `scene.override_parent_outside`, `scene.parent_transform_singular` (A21) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.override.remove` | `instance`, `target` **ou** `all: true` (troisième passe : jamais implicite, `scene.target_required`), `type?`, `field?`, `orphaned?` ; pour une surcharge `parent`, `keep_world?` (A21.8 (b)) | surcharges retirées | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.override.apply` (troisième passe, §3.22.7) | `instance`, `target`, `level` (document source ou variante, obligatoire), `type?`, `field?` | surcharge déplacée vers ce niveau, retirée de l'instance ; plan dans l'essai à blanc | `edit` (un pas par document touché, même groupe) | **oui** : un pas par document, défaits ensemble (`history.undo {group}`) | `scene.changed` |
| `scene.object.field_state` (troisième passe, §3.22.7) | `document`, `objects` (au plus `scene.field_state.max_objects`), `types?`, `fields?` | pour chaque champ : `own`, `inherited`, `overridden` ou `mixed`, et la valeur commune s'il y en a une | `observe` | non | — |
| `scene.snapshot.write` (troisième passe, §3.22.7, DEC-207) | `document`, `target?` (dans `.t3dd/local/play/`) | chemin écrit, empreinte de l'état ; éditions non enregistrées comprises ; le document n'est pas touché | `persist` | **oui** sur un fichier qui existe : version remplacée dans la réserve ; non sinon | — |
| `scene.override.list` | `instance`, `orphaned?` | surcharges, avec leur état | `observe` | non | — |
| `scene.variant.create` / `scene.variant.remove` | `name` | variante déclarée ou retirée (dans la composition) | `edit` | non / **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.variant.list` | `document` | variantes et leurs surcharges | `observe` | non | — |
| `scene.include.add` / `scene.include.remove` | `source` | inclusion posée ou retirée | `edit` | non / **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.include.list` | `document` | inclusions, état de résolution | `observe` | non | — |
| `scene.setting.set` / `scene.setting.clear` | `name`, `value` / `name` | valeur dans la table de scène, valeur effective et sa source (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed`, `setting.changed` |
| `scene.setting.list` | `document` | table de scène, entrées gardées d'un module absent | `observe` | non | — |
| `scene.identity.set` | `scope` (`document`, ou `object` + `occurrence`) | identités neuves, références internes remappées | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.world.import` | `world` (piste), `objects`, `types?` | champs copiés du monde vers le document | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.projection.add` / `scene.projection.remove` | `document`, `into` | cible ajoutée (travail de fond) ou retirée (entités retirées) | `control` | non / **oui** : `scene.projection.add` reprojette la cible depuis le document | `scene.projected` |
| `scene.projection.list` | `document?` | cibles, révision projetée, travail en attente | `observe` | non | — |
| `scene.projection.diff` | `document`, `world`, `types?` | champs `authored` qui diffèrent entre le document et le monde | `observe` | non | — |
| `scene.projection.set` (suite interne) | un paquet (§3.15) ou la fin d'un chargement, produits par le moteur ; pose la révision projetée d'un monde | révision appliquée, reste laissé au nœud S4 | `control` | **oui** : elle remplace des valeurs du monde par celles du document, qui reste la vérité ; le document la refait | `scene.projected` |
| `scene.document.list` | `roots?`, `refresh?` | index des documents du projet : identité, chemin, doublons | `observe` | non | — |
| `scene.document.check` | — | identités de documents en double, liens qui ne se résolvent pas, cycles | `observe` | non | — |
| `history.list`, `history.get`, `history.undo`, `history.redo`, `history.clear`, `history.restore` | **déclarées par `t3dd_command`** : leurs arguments, résultats, classes, codes et événements sont ceux de la table de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.1, la seule (passe de cohérence : `history.get {document, step}` y est déclarée, `history.list` y prend `limit?`) ; elles servent les documents de scène sans rien changer à leur forme | — | — | — | en plus de `history.changed`, le module émet `scene.changed` quand un pas défait ou refait touche un document de scène ; `history.get` rend les changements d'un pas tels que ce design les décrit (§3.14) |

**Fermées pendant un arrêt** (`006-editions-annulation-et-reglages-de-scene.md` A22.11 ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) points 271 et 274) : tant que le module a fermé ses modifications (une extinction à l'acte, ou la copie de l'arrêt du moteur), ces commandes rendent `module.stop_underway` (le moteur ou le module s'arrête ; rappeler la commande si l'arrêt est refusé) : `scene.changes.clear` ; `scene.conflict.set`, `scene.layout.set`, `scene.object.create`, `scene.object.destroy`, `scene.object.set`, `scene.component.add`, `scene.component.remove`, `scene.component.set`, `scene.instance.create`, `scene.instance.set`, `scene.override.set`, `scene.override.remove`, `scene.override.apply`, `scene.variant.create`, `scene.variant.remove`, `scene.include.add`, `scene.include.remove`, `scene.setting.set`, `scene.setting.clear`, `scene.identity.set`, `scene.world.import`, `scene.reload {backup}` (elle rend le document modifié, `005-projection-chargement-et-enregistrement.md` A22.12 (d)) ; et `history.undo`, `history.redo` sur un document de scène (refusés par le pas de scène). Restent permises : `scene.save` et `scene.migrate` (elles ne perdent rien), `scene.create` (un document neuf est propre), `scene.reload` sans `backup` et `scene.close` (elles ne touchent qu'un document propre), les lectures.

**Sujets d'événements** : `scene.opened`, `scene.loaded`, `scene.load_failed`, `scene.closed`,
`scene.reloaded`, `scene.saved`, `scene.changed {document, revision, step, counts}` (un par pas,
pas un par objet), `scene.projected {document, world, revision}`, `scene.catalog_grown`, et les
signalements ci-dessous marqués « événement » ; `history.changed`, `history.trimmed` (de `t3dd_command`). Sans abonné, aucun ne coûte rien (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.3).

**Signalements : chacun a son canal** (rien ne se perd en silence, PIL-12). Un signalement d'une
ouverture qui **réussit** part deux fois : comme **avertissement** dans la réponse de la commande
(liste typée, avec fichier, ligne et objet) et comme **événement** pour qui suit le document sans
l'avoir ouvert. Une **erreur** fait échouer la commande.

| Code | Canal | Quand | Ce qu'il porte |
|------|-------|-------|----------------|
| `scene.module_missing` | avertissement et événement | ouverture : un composant d'un module que le projet ne prend pas ; **pas** pour un module que l'hôte n'accueille pas (`ModulesNotHosted` ; sur un serveur, un module qui ne nomme pas l'hôte `server`) : ces blocs sont comptés (`skipped_for_host`), sans avertissement (§3.18) | document, module, types, nombre de blocs |
| `scene.type_unknown` | avertissement et événement | ouverture : un type d'un module inconnu de l'annuaire | type, fichier, lignes |
| `scene.type_retired` | avertissement et événement | ouverture : un type retiré par son module | type, raison déclarée, fichier, lignes |
| `scene.field_filled` | avertissement et événement | ouverture : un champ absent rempli par son défaut (§3.5) | type, champ, valeur prise, nombre de blocs |
| `scene.field_unknown` | avertissement et événement | ouverture : un champ que le type ne connaît plus | type, champ, fichier, lignes |
| `scene.value_invalid` | avertissement et événement | ouverture : une valeur hors bornes ou de mauvais genre | fichier, ligne, champ, plage admise |
| `scene.migration_missing` | avertissement et événement | ouverture : un bloc ancien qu'aucun pas ne monte ; le document s'ouvre, le bloc est gardé en lecture seule | type, version lue, version du code, fichier, ligne |
| `scene.type_version_too_new` | avertissement et événement | ouverture : un bloc plus récent que le code ; même traitement | type, **version lue et version du code** (les deux, toujours ; A21.11), fichier, ligne |
| `scene.object_id_duplicate` | avertissement et événement | ouverture : un identifiant deux fois dans un document | identifiant, les deux lignes |
| `scene.document_id_duplicate` | avertissement et événement | index ou ouverture : deux fichiers de même identité | identité, les deux chemins |
| `scene.document_not_found` | avertissement et événement à l'ouverture (un lien dont la cible manque : le document s'ouvre, le lien est gardé) ; **erreur** pour `scene.open` d'un document introuvable | — | identité visée, indication de chemin, document qui la cite |
| `scene.reference_dangling` | avertissement et événement | ouverture, et après une édition qui retire un objet | objet, type, champ, identifiant visé |
| `scene.overrides_orphaned` | avertissement et événement | ouverture, et quand une source change | instance, surcharges |
| `scene.settings_ignored` | avertissement et événement | ouverture : un document inclus ou instancié porte des réglages | document, entrées |
| `setting.module_absent_kept` | avertissement et événement (code de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | ouverture : un réglage de scène d'un module absent | réglage, module |
| `scene.identity_collision` | avertissement et événement | projection : une identité déjà présente dans le monde | identité, identité dérivée donnée |
| `scene.already_projected` (A27) | erreur | projection entière d'un document déjà projeté dans ce monde : refusée, celle en place reste | document, piste |
| `scene.nothing_asked` (A27) | erreur | projection partielle qui ne nomme aucun objet | document |
| `scene.component_not_projected` (A27) | avertissement | un composant d'un type sans valeur de départ, ou d'un type de lien, laissé hors du plan et compté | document, nombre |
| `scene.order_key_unusual` (A27) | avertissement | ouverture : une clé d'ordre hors de l'alphabet | fichier, ligne, clé |
| `scene.source_key_too_long` (A27) | avertissement | ouverture : une clé de source trop longue | fichier, ligne, clé |
| `scene.save_interrupted` | avertissement et événement | ouverture : une écriture coupée concerne des fichiers du document (`persist::pending_write`) ; le document s'ouvre éditable, sur la version que la reprise laissera (§3.13) | document, lot, tranches, `outcome` (`completes` ou `rolls_back`) |
| `scene.save_torn` | avertissement et événement | ouverture : une écriture coupée dont un fichier a changé depuis (l'état `persist.write_torn`) ; le document s'ouvre en lecture seule (§3.13) | document, lot, tranches, et `persist.pending.resume {batch, accept: true}` et `scene.reload {backup}` dans `hint_command` |
| `persist.write_interrupted`, `persist.write_resumed` (de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | avertissement de la commande qui déclenche la reprise ; événement | le prochain enregistrement termine ou défait l'écriture coupée | lot, fichiers, `outcome` |
| `scene.reveal_downgraded` | avertissement | `at_once` demandé pour une piste qui joue | piste |
| `scene.catalog_grown` | événement | le catalogue a dépassé sa place réservée | nouvelle capacité |
| `history.trimmed` | avertissement et événement (de `t3dd_command`) | une borne de l'historique a retiré des pas | document, pas retirés |
| `scene.format_too_new` | erreur | ouverture d'un format plus récent que le moteur | version lue, version du moteur |
| `scene.parse_failed` | erreur pour un document **en jeu** (`scene.load.on_error = fail`) ; avertissement et événement en édition, où le bloc fautif est gardé | un texte qui n'est pas du TOML valide, un marqueur de conflit | fichier, ligne, colonne |
| `scene.pair_running` | erreur de la porte (condition de disponibilité, DEC-136) | `scene.open` vers une piste d'un groupe de plus d'une piste qui n'est pas en pause, ou une édition d'un document projeté vers une telle piste (§3.18) | piste, groupe, commande qui débloque (`frame.pause`) |
| `scene.composition_cycle`, `scene.depth_exceeded`, `scene.too_many_documents` | erreur | une composition qui se contient, trop profonde, ou trop de documents | la chaîne en cause |
| `scene.override_parent_cycle`, `scene.override_parent_outside` (A21) | erreur | un nouveau parent posé par surcharge qui serait l'objet lui-même ou un objet sous lui ; un nouveau parent qui n'est pas un objet de la composition de l'instance qui porte la surcharge (un objet d'une autre instance, du document hôte, ou ajouté par le document hôte sous l'instance : `004-identites-compositions-et-documents.md` A21.8 (a)) | la cible, le parent demandé, la chaîne du cycle |
| `scene.parent_transform_singular` (A21.8 (b)) | erreur | `keep_world` sous un nouveau parent dont la transformation dans le monde ne s'inverse pas (une échelle nulle) | la cible, le parent, son échelle ; `keep_world: false` dans `hint_command` |
| `scene.component_read_only` (A21.12) | erreur | une édition qui remplacerait ou retirerait un bloc gardé en lecture seule (plus récent que le code, ou plus ancien sans pas de migration) | l'objet, le type, la raison, la version lue et celle du code ; « mets à jour le moteur » ou « déclare le pas de migration » dans `hint` |
| `scene.projection_held` (seconde passe, R-a) | avertissement et événement | un paquet de projection arrivé à une piste d'un groupe apparié en marche : retenu jusqu'à la pause (§3.18) | document, piste, révision |
| `scene.conflicts_present` (seconde passe) | avertissement et événement | ouverture : le document garde des conflits de fusion (§3.19) | document, nombre par sorte |
| `scene.asset_path_refused` (seconde passe) | avertissement et événement | ouverture : un chemin à la place d'une identité d'asset (§3.10) | fichier, ligne, champ |
| `scene.reserved_key_kept`, `scene.curve_kind_unknown` (seconde passe) | avertissement | ouverture : une clé réservée, une sorte de courbe inconnue, gardées telles quelles (§3.20) | fichier, ligne, clé |
| `scene.path_too_long`, `scene.document_path_case_clash` (seconde passe) | erreur ; avertissement | enregistrement d'un chemin trop long ; deux fichiers qui ne diffèrent que par la casse ou par la forme des accents (§3.21) | chemin, système |
| `scene.cell_delta_base_changed` (troisième passe) | avertissement et événement | ouverture d'un écart de cellule dont la base n'est plus l'empreinte courante : gardé, jamais appliqué (§3.22.1) | cellule, base lue, empreinte courante |
| `scene.literal_text_refused` (troisième passe) | avertissement et événement | ouverture d'un écran : une chaîne littérale dans un champ `text_key` (§3.22.2) | fichier, ligne, champ |
| `scene.save_game_photo_over_budget` (troisième passe) | avertissement | la photo d'une sauvegarde a dépassé `scene.save_game.photo_budget_fraction` (§3.22.6) | durée, budget, nombre d'entités |
| `scene.save_newer_than_game` (troisième passe) | erreur | une sauvegarde plus récente que le jeu (§3.22.6) | version du fichier, version du jeu, type en cause |
| `scene.target_required`, `scene.heavy_inline_refused` (troisième passe) | erreur | « appliquer » ou « rétablir » sans cible ; un tableau inline au-delà de `scene.inline_array.max_values` à l'enregistrement (§3.22.7) | commande ou champ en cause |
| `scene.ambiguous_path`, `scene.document_required`, `scene.read_only`, `scene.unsaved_changes`, `scene.wrong_track` (la bonne piste dans `hint_command`), `scene.memory_insufficient` | erreur | une commande qui ne peut pas s'appliquer | ce qui manque, et la commande qui le règle |
| `history.selective_undo_blocked` (troisième passe) ; `history.step_conflict` (réservé au chemin sélectif, levé en P8) | erreur (de `t3dd_command`) | défaire un pas qui n'est pas le dernier, ou les pas d'un auteur : bloqué jusqu'à la lecture des brevets (T-NON-55) | raison, commande de l'annulation linéaire |
| codes généraux : `conflict` (dont « le fichier a changé depuis l'ouverture »), `not_found`, `stale_reference`, `id_conflict`, `invalid_arguments`, `pending` | erreur ou attente (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | — | — |

Le test `signals_have_a_channel` parcourt cette table : chaque code est émis par son canal dans un
cas construit.

**Verbes** : tous dans la grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 (`reload` y est ; `apply`, `move` et
`restore` n'y sont pas pour la scène, d'où `scene.projection.set` et `scene.reload {backup}` ;
déplacer un fichier n'est pas une commande de P1) ; aucun verbe nouveau n'est demandé : charger et décharger passent par
`open` et `close` avec un mode, dupliquer par `create {copy_of}`, renommer et changer de parent par
`set`.

Ce qui ne peut pas être exposé : rien d'une action. `scene.projection.set` n'est pas offerte
aux clients : son argument est un paquet que seul le moteur produit (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1, suite
interne) ; elle est inscrite au relevé des appels et un script la rejoue. Ce qu'elle fait se
demande par `scene.projection.add` et `scene.play.live_edit`. Le pilote de fusion de git
(`t3dd merge-driver`) est un point d'entrée de processus de l'outil `t3dd`, pas une commande : son
travail est celui de `scene.merge`, par la même fonction (§3.19, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1).

**Seconde passe, arguments ajoutés** : `scene.projection.add` et `scene.projection.remove` prennent
`objects?` (projeter ou retirer des sous-arbres différés, §3.20) ; `scene.object.get` prend
`meta?` (§3.20) ; `scene.object.search` prend `source_key?` ; `scene.validate` prend
`check_canonical?` et la sorte `merge_conflict` dans `deny` (§3.19). **Texte non fiable**
(DEC-152, T-PIL-5) : dans tous les résultats de §9, les noms d'objets, les textes des champs, les
commentaires, les clés de source, les métadonnées et le texte des blocs gardés sont marqués
`untrusted` par le rédacteur de schémas (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.4) ; aucune description de commande
n'en contient.

**Précision A5.6.** codes neufs : `scene.format_unknown`, `scene.value_unwritable`, `scene.file_too_large`, `scene.migration_failed`, `scene.migration_declaration_invalid` (déclarés dans `format::codes::ALL` et `migrate::codes::ALL`, repris par `signals_have_a_channel` en L7)

**Précision A10.2.** codes ajoutés au §9 : `scene.object_stale` (poignée d'un objet retiré), `scene.object_not_found`, `scene.hierarchy_cycle` (un parent qui ferait un cycle est refusé ; à la lecture, le lien est cassé et signalé `scene.value_invalid`)

**Précision A14.5.** code ajouté au §9 : `scene.variant_unknown` (une variante inconnue, signalée une fois par instance)

**Précision A14.8.** `scene.documents.capacity`, `scene.documents.limit` et `scene.composition.max_depth` arrivent en paramètres ; leur déclaration revient à L7, comme la reprise des six codes neufs par `signals_have_a_channel` ; L3 ajoute à `state.rs` le champ `DocumentCatalog` de `SceneCatalog` (exception, DEC-234)

**Précision A17.3.** deux codes déclarés dans `diff::codes::ALL` : `scene.not_canonical` (neuf, celui de `check_canonical`) et `scene.conflicts_present` (déjà au §9, déclaré nulle part)

**Précision A17.4.** `deny` prend une sorte (`filled`, `unknown`, `orphaned`, `merge_conflict`) ou un code complet ; `unknown` couvre `field_unknown`, `module_missing` et `type_retired` ; `scene.parse_failed`, et `scene.not_canonical` quand `check_canonical` est demandé, échouent toujours

**Précision A19.6.** les constantes de la crate reçoivent leur phrase `Fixed (<sorte>):` (sortes de l'audit : 51 ; `CATALOG_GROWTH_FACTOR` et `FIRST_FREE_NUMBER` nommées, l'une `structure`, croissance par doublement, l'autre `format`, la forme du nom écrit dans le document) ; les indices, décalages et bases restent tels quels (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 1)

**Précision A20.2.** **Ce que voit l'appelant.** Essai à blanc : un travail de fond qui lit le fichier et rend les comptes de la différence (objets ajoutés, retirés, changés ; composants, champs, surcharges), ses `scene.diff.max_entries` premières entrées, la taille de la copie qui sera gardée, `file_changed_since_open` (le fichier n'a plus l'empreinte lue à l'ouverture : on reviendrait à **sa** version, pas à celle de l'ouverture) ; rien n'est écrit, aucune copie. Résultat : pas, révision, comptes, rang de la copie dans la réserve, `file_changed_since_open`, avertissements. Sans changement non enregistré : `unchanged`, aucun pas, aucune copie. Événements : `scene.changed`, `history.changed`, `scene.projected`. Classe `destroy`, `undo = step` (la copie, en plus, pour après une fermeture), `destructiveHint: true` ; sous confirmation par défaut sur la prise locale hors terminal, HTTP et MCP (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2, inchangé) ; codes : ceux de `scene.open` pour la relecture, ceux de `persist.*` pour la copie, `scene.document_required`

**Précision A21.11.** (même conformité ; **précise** le §9) **`scene.type_version_too_new` porte les deux versions** : le type, la version lue dans le fichier, la version du code, le fichier et la ligne (accordé en place au §9, où la ligne disait « idem »). **Essai** `newer_block_reports_both_versions`. **Lot** : **`scene-L7`** (les signalements)

**Précision A29.6.** **Les codes neufs**, déclarés dans `edit::codes::ALL` (à inscrire par `scene-L7` avec les autres signalements) : `scene.object_not_found`, `scene.component_not_found`, `scene.component_read_only` (A21.12), `scene.value_refused` (la réflexion refuse la valeur), `scene.step_lost` (faute interne : un pas que le document ne connaît plus). `EditError::to_command` rend l'erreur de commande, son code gardé

