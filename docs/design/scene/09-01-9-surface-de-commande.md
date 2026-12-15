# scene — 9. Surface de commande … Dans l'éditeur
Index : [scene.md](../scene.md)

## 9. Surface de commande

Noms selon la grammaire de `commandes.md` §9.3. Domaine `scene` (module `scene`) ; les
commandes `history.*` sont déclarées par `t3dd_command` (socle, point 10 du tour d'accord), avec
les verbes `undo` et `redo` retenus ; elles sont listées ici parce que ce design en fixe le sens pour
un document de scène. **Portée** (`commandes.md` §3.15) : toute commande qui nomme un document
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
| `scene.close` | `document`, `remove_entities?` | document fermé ; entités retirées ou laissées | `control` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec la commande qui enregistre) | **oui** (amendement 20 point 6 (e) ; amendement 22 point 2) : `undone_by = result` : le résultat rend `scene.open {path}`, qui rouvre le contenu, qui est le fichier ; pour un document ouvert en édition qui a des fichiers, un travail de fond compare d'abord les données de chaque fichier (taille, date, identité) à celles gardées à l'ouverture ou au dernier enregistrement, et relit l'empreinte d'un fichier qui a bougé : un fichier réécrit par un autre outil voit sa version en mémoire gardée en copie (origine `discarded`), et le résultat rend aussi `scene.reload {backup: n}` ; l'historique d'un document propre part (exclusion écrite de PIL-9) ; avec `remove_entities`, `scene.projection.add` reprojette | `scene.closed` |
| `scene.changes.clear` | `document` | changements non enregistrés abandonnés (amendement 20) : travail de fond (relecture du fichier, comparaison enregistrement par enregistrement, copie des fichiers que les changements touchent dans la réserve commune, un groupe ; amendement 20 point 6), puis un pas appliqué comme une édition longue à la frontière de la piste d'édition ; document propre ; résultat : pas, révision, comptes, rang de la copie gardée, `file_changed_since_open` ; `unchanged` si rien n'est à abandonner ; annulation : le pas (`history.undo`) et la copie (`scene.reload {backup}`) | `destroy`, `undo = step` | **oui** | `scene.changed`, `history.changed`, `scene.projected` |
| `scene.reload` | `document`, `backup?` (rang d'une copie dans la réserve commune de `commandes.md` §3.4.1) | document relu depuis son fichier, ou depuis la copie `backup` ; refusé si des changements ne sont pas enregistrés (`scene.unsaved_changes`, avec `scene.changes.clear` dans `hint_command`) ; sans `backup`, `unchanged` si le fichier n'a pas changé ; sinon historique vidé ; projection mise à jour par différence (§3.13) ; l'essai à blanc et le résultat disent `file_changed_since_open` et les pas qui partent | `control` | **oui** (amendement 20 point 6 (c) ; amendement 22 point 2) : quand le fichier a changé, la version en mémoire qu'il remplace est d'abord gardée en copie (origine `discarded`), et `undone_by = result` rend `scene.reload {document, backup: n}` qui la remet ; avec `backup`, la version remplacée est gardée de même ; l'historique d'un document propre part (exclusion écrite de PIL-9) | `scene.reloaded`, `history.changed`, `scene.projected` |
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
| `scene.merge` (seconde passe, DEC-143 ; verbe `merge` ajouté à `commandes.md` §9.3) | `base`, `ours`, `theirs` (chemins ou documents), `out?` (chemin ; sinon le résultat est rendu), `migrate?` (monter les blocs à la version du code avant de fusionner, dans un hôte), `dry_run` | conflits listés (sorte, objet, composant, champ, base, nôtre, leur) ; fichier écrit ; nombre de feuilles fusionnées | `persist` avec `out` (par `replace_file`), `observe` sinon | **oui** avec un `out` qui existe : la version remplacée est dans la réserve ; non sinon | — |
| `scene.conflict.list` | `document` | conflits de fusion gardés dans le document | `observe` | non | — |
| `scene.conflict.set` | `document`, `conflict`, `pick` (`base`, `ours`, `theirs`) ou `value` | conflit réglé et retiré de la table ; valeur effective | `edit` (un pas) | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.schema.generate` (T-REG-4) | `path?` (défaut `.t3dd/schema/scene.schema.json`) | chemin écrit, types couverts, empreinte | `persist` | **oui** sur un fichier qui existe : version remplacée dans la réserve ; non sinon | — |
| `scene.layout.set` | `document`, `layout` (`single`, `sharded`), `shards?` | disposition retenue, appliquée au prochain enregistrement | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.object.create` | `parent?`, `after?`, `objects` (nom, composants et valeurs, ou défauts), `copy_of?` | identités, chemins, poignées d'entité | `edit` | non | `scene.changed` |
| `scene.object.destroy` | `objects`, `with_children?` (vrai par défaut) | objets retirés, références devenues pendantes ; le plan dit les blocs gardés qui partent avec eux (amendement 21 point 12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed`, `scene.reference_dangling` |
| `scene.object.set` | `object`, `name?`, `parent?`, `after?` | état relu | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.object.get` | `object`, `types?` | identité, chemin, poignée, nom, parent, ordre, révision, composants (valeurs par la réflexion), blocs gardés, surcharges reçues | `observe` | non | — |
| `scene.object.list` | `parent?`, `with?`, `without?`, `changed_since?` (révision), `limit`, `cursor` | page d'objets, nombre total | `observe` | non | — |
| `scene.object.search` | `name?`, `path?`, `type?`, `id?` | objets trouvés | `observe` | non | — |
| `scene.component.add` | `object`, `type`, `value?` | valeur effective | `edit` | non | `scene.changed` |
| `scene.component.remove` | `object`, `type` | valeur retirée ; refusé sur un bloc gardé en lecture seule (`scene.component_read_only`, amendement 21 point 12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.component.set` | `object`, `type`, `value` ou `field` + `value` | valeur effective ; bornes vérifiées par la réflexion (`invalid_arguments`, champ et plage) ; refusé sur un bloc gardé en lecture seule (`scene.component_read_only`, amendement 21 point 12) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.component.get` | `object`, `type`, `field?` | valeur | `observe` | non | — |
| `scene.instance.create` | `parent?`, `source` (chemin ou identité), `variant?`, `placement?` | identité de l'instance, objets dérivés | `edit` | non | `scene.changed` |
| `scene.instance.set` | `object`, `variant?`, `source?`, `detach?` | état relu ; avec `detach`, identités des objets copiés | `edit` | **oui** : un pas (`history.undo`) ; les surcharges abandonnées au détachement sont dites et rendues par l'annulation | `scene.changed`, `scene.overrides_orphaned` |
| `scene.instance.get` | `object` | source, variante, surcharges (appliquées, orphelines), objets dérivés | `observe` | non | — |
| `scene.override.set` | `instance`, `target` (chaîne), `type`, `field?`, `value` ou `add`, `remove`, `parent` (chaîne d'identifiants d'origine depuis l'instance, vide pour l'instance elle-même) et `keep_world?` (défaut : le réglage `scene.override.keep_world_default`, vrai ; la transformation locale est surchargée dans le même pas pour garder la place dans le monde) ; `variant?` (pour écrire dans une variante d'une composition) | surcharge posée ; refus `scene.override_parent_cycle`, `scene.override_parent_outside`, `scene.parent_transform_singular` (amendement 21) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.override.remove` | `instance`, `target` **ou** `all: true` (troisième passe : jamais implicite, `scene.target_required`), `type?`, `field?`, `orphaned?` ; pour une surcharge `parent`, `keep_world?` (amendement 21 point 8 (b)) | surcharges retirées | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.override.apply` (troisième passe, §3.22.7) | `instance`, `target`, `level` (document source ou variante, obligatoire), `type?`, `field?` | surcharge déplacée vers ce niveau, retirée de l'instance ; plan dans l'essai à blanc | `edit` (un pas par document touché, même groupe) | **oui** : un pas par document, défaits ensemble (`history.undo {group}`) | `scene.changed` |
| `scene.object.field_state` (troisième passe, §3.22.7) | `document`, `objects` (au plus `scene.field_state.max_objects`), `types?`, `fields?` | pour chaque champ : `own`, `inherited`, `overridden` ou `mixed`, et la valeur commune s'il y en a une | `observe` | non | — |
| `scene.snapshot.write` (troisième passe, §3.22.7, DEC-207) | `document`, `target?` (dans `.t3dd/local/play/`) | chemin écrit, empreinte de l'état ; éditions non enregistrées comprises ; le document n'est pas touché | `persist` | **oui** sur un fichier qui existe : version remplacée dans la réserve ; non sinon | — |
| `scene.override.list` | `instance`, `orphaned?` | surcharges, avec leur état | `observe` | non | — |
| `scene.variant.create` / `scene.variant.remove` | `name` | variante déclarée ou retirée (dans la composition) | `edit` | non / **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.variant.list` | `document` | variantes et leurs surcharges | `observe` | non | — |
| `scene.include.add` / `scene.include.remove` | `source` | inclusion posée ou retirée | `edit` | non / **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.include.list` | `document` | inclusions, état de résolution | `observe` | non | — |
| `scene.setting.set` / `scene.setting.clear` | `name`, `value` / `name` | valeur dans la table de scène, valeur effective et sa source (`reglages.md`) | `edit` | **oui** : un pas (`history.undo`) | `scene.changed`, `setting.changed` |
| `scene.setting.list` | `document` | table de scène, entrées gardées d'un module absent | `observe` | non | — |
| `scene.identity.set` | `scope` (`document`, ou `object` + `occurrence`) | identités neuves, références internes remappées | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.world.import` | `world` (piste), `objects`, `types?` | champs copiés du monde vers le document | `edit` | **oui** : un pas (`history.undo`) | `scene.changed` |
| `scene.projection.add` / `scene.projection.remove` | `document`, `into` | cible ajoutée (travail de fond) ou retirée (entités retirées) | `control` | non / **oui** : `scene.projection.add` reprojette la cible depuis le document | `scene.projected` |
| `scene.projection.list` | `document?` | cibles, révision projetée, travail en attente | `observe` | non | — |
| `scene.projection.diff` | `document`, `world`, `types?` | champs `authored` qui diffèrent entre le document et le monde | `observe` | non | — |
| `scene.projection.set` (suite interne) | un paquet (§3.15) ou la fin d'un chargement, produits par le moteur ; pose la révision projetée d'un monde | révision appliquée, reste laissé au nœud S4 | `control` | **oui** : elle remplace des valeurs du monde par celles du document, qui reste la vérité ; le document la refait | `scene.projected` |
| `scene.document.list` | `roots?`, `refresh?` | index des documents du projet : identité, chemin, doublons | `observe` | non | — |
| `scene.document.check` | — | identités de documents en double, liens qui ne se résolvent pas, cycles | `observe` | non | — |
| `history.list`, `history.get`, `history.undo`, `history.redo`, `history.clear`, `history.restore` | **déclarées par `t3dd_command`** : leurs arguments, résultats, classes, codes et événements sont ceux de la table de `commandes.md` §9.1, la seule (passe de cohérence : `history.get {document, step}` y est déclarée, `history.list` y prend `limit?`) ; elles servent les documents de scène sans rien changer à leur forme | — | — | — | en plus de `history.changed`, le module émet `scene.changed` quand un pas défait ou refait touche un document de scène ; `history.get` rend les changements d'un pas tels que ce design les décrit (§3.14) |

**Fermées pendant un arrêt** (amendement 22 point 11 ; `core.md` amendement 25 points 271 et 274) : tant que le module a fermé ses modifications (une extinction à l'acte, ou la copie de l'arrêt du moteur), ces commandes rendent `module.stop_underway` (le moteur ou le module s'arrête ; rappeler la commande si l'arrêt est refusé) : `scene.changes.clear` ; `scene.conflict.set`, `scene.layout.set`, `scene.object.create`, `scene.object.destroy`, `scene.object.set`, `scene.component.add`, `scene.component.remove`, `scene.component.set`, `scene.instance.create`, `scene.instance.set`, `scene.override.set`, `scene.override.remove`, `scene.override.apply`, `scene.variant.create`, `scene.variant.remove`, `scene.include.add`, `scene.include.remove`, `scene.setting.set`, `scene.setting.clear`, `scene.identity.set`, `scene.world.import`, `scene.reload {backup}` (elle rend le document modifié, amendement 22 point 12 (d)) ; et `history.undo`, `history.redo` sur un document de scène (refusés par le pas de scène). Restent permises : `scene.save` et `scene.migrate` (elles ne perdent rien), `scene.create` (un document neuf est propre), `scene.reload` sans `backup` et `scene.close` (elles ne touchent qu'un document propre), les lectures.

**Sujets d'événements** : `scene.opened`, `scene.loaded`, `scene.load_failed`, `scene.closed`,
`scene.reloaded`, `scene.saved`, `scene.changed {document, revision, step, counts}` (un par pas,
pas un par objet), `scene.projected {document, world, revision}`, `scene.catalog_grown`, et les
signalements ci-dessous marqués « événement » ; `history.changed`, `history.trimmed` (de `t3dd_command`). Sans abonné, aucun ne coûte rien (`commandes.md` §3.7.3).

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
| `scene.type_version_too_new` | avertissement et événement | ouverture : un bloc plus récent que le code ; même traitement | type, **version lue et version du code** (les deux, toujours ; amendement 21 point 11), fichier, ligne |
| `scene.object_id_duplicate` | avertissement et événement | ouverture : un identifiant deux fois dans un document | identifiant, les deux lignes |
| `scene.document_id_duplicate` | avertissement et événement | index ou ouverture : deux fichiers de même identité | identité, les deux chemins |
| `scene.document_not_found` | avertissement et événement à l'ouverture (un lien dont la cible manque : le document s'ouvre, le lien est gardé) ; **erreur** pour `scene.open` d'un document introuvable | — | identité visée, indication de chemin, document qui la cite |
| `scene.reference_dangling` | avertissement et événement | ouverture, et après une édition qui retire un objet | objet, type, champ, identifiant visé |
| `scene.overrides_orphaned` | avertissement et événement | ouverture, et quand une source change | instance, surcharges |
| `scene.settings_ignored` | avertissement et événement | ouverture : un document inclus ou instancié porte des réglages | document, entrées |
| `setting.module_absent_kept` | avertissement et événement (code de `reglages.md`) | ouverture : un réglage de scène d'un module absent | réglage, module |
| `scene.identity_collision` | avertissement et événement | projection : une identité déjà présente dans le monde | identité, identité dérivée donnée |
| `scene.already_projected` (amendement 27) | erreur | projection entière d'un document déjà projeté dans ce monde : refusée, celle en place reste | document, piste |
| `scene.nothing_asked` (amendement 27) | erreur | projection partielle qui ne nomme aucun objet | document |
| `scene.component_not_projected` (amendement 27) | avertissement | un composant d'un type sans valeur de départ, ou d'un type de lien, laissé hors du plan et compté | document, nombre |
| `scene.order_key_unusual` (amendement 27) | avertissement | ouverture : une clé d'ordre hors de l'alphabet | fichier, ligne, clé |
| `scene.source_key_too_long` (amendement 27) | avertissement | ouverture : une clé de source trop longue | fichier, ligne, clé |
| `scene.save_interrupted` | avertissement et événement | ouverture : une écriture coupée concerne des fichiers du document (`persist::pending_write`) ; le document s'ouvre éditable, sur la version que la reprise laissera (§3.13) | document, lot, tranches, `outcome` (`completes` ou `rolls_back`) |
| `scene.save_torn` | avertissement et événement | ouverture : une écriture coupée dont un fichier a changé depuis (l'état `persist.write_torn`) ; le document s'ouvre en lecture seule (§3.13) | document, lot, tranches, et `persist.pending.resume {batch, accept: true}` et `scene.reload {backup}` dans `hint_command` |
| `persist.write_interrupted`, `persist.write_resumed` (de `commandes.md`) | avertissement de la commande qui déclenche la reprise ; événement | le prochain enregistrement termine ou défait l'écriture coupée | lot, fichiers, `outcome` |
| `scene.reveal_downgraded` | avertissement | `at_once` demandé pour une piste qui joue | piste |
| `scene.catalog_grown` | événement | le catalogue a dépassé sa place réservée | nouvelle capacité |
| `history.trimmed` | avertissement et événement (de `t3dd_command`) | une borne de l'historique a retiré des pas | document, pas retirés |
| `scene.format_too_new` | erreur | ouverture d'un format plus récent que le moteur | version lue, version du moteur |
| `scene.parse_failed` | erreur pour un document **en jeu** (`scene.load.on_error = fail`) ; avertissement et événement en édition, où le bloc fautif est gardé | un texte qui n'est pas du TOML valide, un marqueur de conflit | fichier, ligne, colonne |
| `scene.pair_running` | erreur de la porte (condition de disponibilité, DEC-136) | `scene.open` vers une piste d'un groupe de plus d'une piste qui n'est pas en pause, ou une édition d'un document projeté vers une telle piste (§3.18) | piste, groupe, commande qui débloque (`frame.pause`) |
| `scene.composition_cycle`, `scene.depth_exceeded`, `scene.too_many_documents` | erreur | une composition qui se contient, trop profonde, ou trop de documents | la chaîne en cause |
| `scene.override_parent_cycle`, `scene.override_parent_outside` (amendement 21) | erreur | un nouveau parent posé par surcharge qui serait l'objet lui-même ou un objet sous lui ; un nouveau parent qui n'est pas un objet de la composition de l'instance qui porte la surcharge (un objet d'une autre instance, du document hôte, ou ajouté par le document hôte sous l'instance : amendement 21 point 8 (a)) | la cible, le parent demandé, la chaîne du cycle |
| `scene.parent_transform_singular` (amendement 21 point 8 (b)) | erreur | `keep_world` sous un nouveau parent dont la transformation dans le monde ne s'inverse pas (une échelle nulle) | la cible, le parent, son échelle ; `keep_world: false` dans `hint_command` |
| `scene.component_read_only` (amendement 21 point 12) | erreur | une édition qui remplacerait ou retirerait un bloc gardé en lecture seule (plus récent que le code, ou plus ancien sans pas de migration) | l'objet, le type, la raison, la version lue et celle du code ; « mets à jour le moteur » ou « déclare le pas de migration » dans `hint` |
| `scene.projection_held` (seconde passe, R-a) | avertissement et événement | un paquet de projection arrivé à une piste d'un groupe apparié en marche : retenu jusqu'à la pause (§3.18) | document, piste, révision |
| `scene.conflicts_present` (seconde passe) | avertissement et événement | ouverture : le document garde des conflits de fusion (§3.19) | document, nombre par sorte |
| `scene.asset_path_refused` (seconde passe) | avertissement et événement | ouverture : un chemin à la place d'une identité d'asset (§3.10) | fichier, ligne, champ |
| `scene.reserved_key_kept`, `scene.curve_kind_unknown` (seconde passe) | avertissement | ouverture : une clé réservée, une sorte de courbe inconnue, gardées telles quelles (§3.20) | fichier, ligne, clé |
| `scene.path_too_long`, `scene.document_path_case_clash` (seconde passe) | erreur ; avertissement | enregistrement d'un chemin trop long ; deux fichiers qui ne diffèrent que par la casse (§3.21) | chemin, système |
| `scene.cell_delta_base_changed` (troisième passe) | avertissement et événement | ouverture d'un écart de cellule dont la base n'est plus l'empreinte courante : gardé, jamais appliqué (§3.22.1) | cellule, base lue, empreinte courante |
| `scene.literal_text_refused` (troisième passe) | avertissement et événement | ouverture d'un écran : une chaîne littérale dans un champ `text_key` (§3.22.2) | fichier, ligne, champ |
| `scene.save_game_photo_over_budget` (troisième passe) | avertissement | la photo d'une sauvegarde a dépassé `scene.save_game.photo_budget_fraction` (§3.22.6) | durée, budget, nombre d'entités |
| `scene.save_newer_than_game` (troisième passe) | erreur | une sauvegarde plus récente que le jeu (§3.22.6) | version du fichier, version du jeu, type en cause |
| `scene.target_required`, `scene.heavy_inline_refused` (troisième passe) | erreur | « appliquer » ou « rétablir » sans cible ; un tableau inline au-delà de `scene.inline_array.max_values` à l'enregistrement (§3.22.7) | commande ou champ en cause |
| `scene.ambiguous_path`, `scene.document_required`, `scene.read_only`, `scene.unsaved_changes`, `scene.wrong_track` (la bonne piste dans `hint_command`), `scene.memory_insufficient` | erreur | une commande qui ne peut pas s'appliquer | ce qui manque, et la commande qui le règle |
| `history.selective_undo_blocked` (troisième passe) ; `history.step_conflict` (réservé au chemin sélectif, levé en P8) | erreur (de `t3dd_command`) | défaire un pas qui n'est pas le dernier, ou les pas d'un auteur : bloqué jusqu'à la lecture des brevets (T-NON-55) | raison, commande de l'annulation linéaire |
| codes généraux : `conflict` (dont « le fichier a changé depuis l'ouverture »), `not_found`, `stale_reference`, `id_conflict`, `invalid_arguments`, `pending` | erreur ou attente (`commandes.md`) | — | — |

Le test `signals_have_a_channel` parcourt cette table : chaque code est émis par son canal dans un
cas construit.

**Verbes** : tous dans la grammaire de `commandes.md` §9.3 (`reload` y est ; `apply`, `move` et
`restore` n'y sont pas pour la scène, d'où `scene.projection.set` et `scene.reload {backup}` ;
déplacer un fichier n'est pas une commande de P1) ; aucun verbe nouveau n'est demandé : charger et décharger passent par
`open` et `close` avec un mode, dupliquer par `create {copy_of}`, renommer et changer de parent par
`set`.

Ce qui ne peut pas être exposé : rien d'une action. `scene.projection.set` n'est pas offerte
aux clients : son argument est un paquet que seul le moteur produit (`commandes.md` §3.7.1, suite
interne) ; elle est inscrite au relevé des appels et un script la rejoue. Ce qu'elle fait se
demande par `scene.projection.add` et `scene.play.live_edit`. Le pilote de fusion de git
(`t3dd merge-driver`) est un point d'entrée de processus de l'outil `t3dd`, pas une commande : son
travail est celui de `scene.merge`, par la même fonction (§3.19, `commandes.md` §3.12.1).

**Seconde passe, arguments ajoutés** : `scene.projection.add` et `scene.projection.remove` prennent
`objects?` (projeter ou retirer des sous-arbres différés, §3.20) ; `scene.object.get` prend
`meta?` (§3.20) ; `scene.object.search` prend `source_key?` ; `scene.validate` prend
`check_canonical?` et la sorte `merge_conflict` dans `deny` (§3.19). **Texte non fiable**
(DEC-152, T-PIL-5) : dans tous les résultats de §9, les noms d'objets, les textes des champs, les
commentaires, les clés de source, les métadonnées et le texte des blocs gardés sont marqués
`untrusted` par le rédacteur de schémas (`commandes.md` §3.9.4) ; aucune description de commande
n'en contient.

### Réglages

Déclarés par le mécanisme de `reglages.md` une fois validé, à la forme de son §3.3 (point 8 du
tour d'accord) : la colonne « Défaut » commence par `machine = none` (la bonne valeur ne dépend pas
de la machine, et la raison en est donnée) ou par `derived(règle, reads = [faits])` (une règle sur
les faits de la machine, jamais un nombre relevé ici). Aucun budget n'est une durée fixe : un
budget qui dépend de la cadence s'écrit en fraction du pas nominal de la piste. La portée se lit
« sources ; écrivain » ; tous ces réglages sont `writer = author` et `scope = global`, sauf
`scene.load.reveal` et `scene.load.resume` (`scope = track` : chaque monde choisit).

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `scene.load.chunk_bytes` | entier | `machine = none` : 1 Mio, `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC2, règle 3) : à 8 threads, les quatre tailles mesurées (64 Kio à 4 Mio) donnent une accélération de 5,4 à 5,7 fois, sans écart lisible entre elles (tous dans le bruit) ; la règle prend alors son repli, 1 Mio. Ne dépend pas de la machine : c'est le grain auquel un fichier se partage entre travaux ; le nombre de travaux suit la taille du fichier, et une machine qui a plus de workers en prend plus à la fois, sans que la valeur change | 64 Kio à 64 Mio | octets | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.large_block_bytes` | entier | `machine = none` : 64 Kio ; Q-SC1 donne le débit (163 Mo/s dans la forme du moteur, soit environ 0,40 ms pour 64 Kio sur la machine de mesure), aucune règle ne fixait ce défaut : il reste `to_measure` (`bench/scene-document` B10, contre `task.background_step_budget_fraction`). Un bloc plus gros est décodé par la famille de service seule (§3.12) ; c'est une taille de texte, pas une grandeur du matériel : si un pas déborde quand même sur une machine lente, c'est compté et nommé (`task.step_overran`), jamais une faute | 4 Kio à 64 Mio | octets | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.reveal` | choix : `progressive`, `at_once` | `machine = none` : `progressive` : aucune frame longue sans écran de chargement (§3.12) | — | — | projet, scène, session ; auteur | prochain chargement | — |
| `scene.load.resume` | choix : `at_end`, `never` | `machine = none` : `at_end` : une piste créée pour un document de jeu ne se met à jouer qu'avec tous ses objets (§3.12) ; sans effet pour une piste d'édition | — | — | projet, scène, session ; auteur | prochain chargement | — |
| `scene.load.on_error` | choix : `fail`, `continue` | `machine = none` : `fail` : une partie ne démarre pas sur un monde à moitié lu (mode jeu ; l'édition ouvre toujours) | — | — | projet, session ; auteur | prochain chargement | — |
| `scene.load.reserve_chunk` | entier | `machine = none` : 4 096 entités : le grain entre deux contrôles d'échéance pendant la réservation au nœud S4 (§3.11) ; 4 096 × 12 octets écrits, de l'ordre de la dizaine de microsecondes `[à mesurer : bench/scene-document, B2]`, bien sous le budget ; une taille de travail, pas de machine ; `to_measure` (B2) | 64 à 1 048 576 | entités | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.memory_margin_fraction` | réel | `machine = none` : 0,5 : un chargement n'est lancé que si sa pointe estimée tient dans la moitié de ce qui reste de `memory.allowed_bytes` (§6) ; la moitié laisse la place au reste du processus ; `to_measure` (B2, pointe réelle face à l'estimée) | 0,1 à 1 | fraction | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.read_peak_ratio` (amendement 27 point 3) | réel | `machine = none` : 1,04, `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC3 : la lecture bloc par bloc pèse 1,04 fois le fichier, texte compris) ; le premier terme de la pointe estimée d'un chargement (§6) ; une constante mesurée n'est pas admise en dur (DEC-236) | 1 à 4 | rapport (pointe sur texte) | moteur, projet ; auteur | prochain chargement | — |
| `scene.load.max_reported_errors` | entier | `machine = none` : 1 000 : assez pour réparer, borne la taille d'une réponse | 1 à 10⁶ | erreurs | moteur, session ; auteur | immédiat | — |
| `scene.load.max_concurrent` | entier | `machine = none` : 2 ; `reasoning` : chaque chargement est déjà découpé en tranches que **tous** les workers prennent (§3.12), donc un seul chargement occupe toute la machine, quelle qu'elle soit ; un second ne sert qu'à recouvrir la lecture d'un fichier (tâche bloquante) par le décodage d'un autre, et un troisième ne fait que garder des tampons de plus ; `to_measure` (`bench/scene-document` B1, à 1, 2 et 4 chargements simultanés) | 1 à 64 | chargements | moteur, projet ; auteur | immédiat | — |
| `scene.documents.capacity` | entier | `machine = none` : 1 024 : place réservée du catalogue (§3.10), une entrée de l'ordre de 64 octets `[à mesurer : bench/scene-document, B3]`, donc 64 Kio ; elle compte les sources de composition, et un niveau en instancie des centaines ; au-delà, la table double, sans échec | 16 à 1 048 576 | documents | moteur, projet ; auteur | prochain allumage du module | — |
| `scene.documents.limit` | entier | `machine = none` : 65 536 : une borne de sûreté contre une ouverture sans fin, pas une capacité ; aucune scène connue n'en approche, et la dépasser est une erreur nommée (`scene.too_many_documents`) | 1 024 à 16 777 216 | documents | moteur, projet ; auteur | immédiat | — |
| `scene.documents.compact_dead_factor` | entier | `machine = none` : 2 : un tampon se compacte quand il a de la place morte et que sa place totale dépasse ce facteur fois sa place vivante ; à 2, la mémoire d'un document reste au plus le double de son contenu, et un compactage coûte au plus ce qu'il libère (amendement 13 point 7, amendement 19 points 3 et 8) | 1 à 64 | ratio (place totale sur place vivante) | moteur, projet, session ; auteur | immédiat (la prochaine compaction) | — |
| `scene.query.ancestor_window` | entier, build | 64 (constante `Setting default`) ; `reasoning:` une hiérarchie de scène tient presque toujours dans 64 niveaux, donc une seule remontée par chemin écrit, pour 256 octets de pile (4 octets par ancêtre) ; au-delà de la fenêtre, le résultat est le même et le coût croît comme la profondeur au carré divisée par deux fois la fenêtre (amendement 19 points 4 et 9) | 16 à 4 096 | ancêtres | projet ; auteur | build (`T3DD_SCENE_QUERY_ANCESTOR_WINDOW`) | — |
| `scene.projection.outbox_max_bytes` | entier ou `auto` | `derived(outbox_bytes, reads = ["memory.allowed_bytes"])` : un soixante-quatrième de la mémoire que le processus a le droit d'utiliser, au plus 64 Mio ; au-delà, reprojeter la cible depuis un instantané coûte moins que lui envoyer les paquets en retard. 1 Gio permis : 16 Mio ; 4 Gio et plus : 64 Mio ; `to_measure` (`bench/scene-document` B6) | 1 Mio à 4 Gio | octets par cible | moteur, projet ; auteur | immédiat | — |
| `scene.edit.gesture_wait_ms` | entier | `machine = none` : 3 000 ; d'où il vient : la valeur de Trillion3D (étude §4.4), un indice à mesurer (T3D-9) ; un délai à l'échelle d'un geste humain, pas de la machine ; `to_measure` (`bench/scene-document` B6, attente des appels pendant un geste simulé ; puis P3b, gestes réels) | 0 à 60 000 | ms | moteur, session ; auteur | immédiat | — |
| `scene.save.snapshot_budget_fraction` | réel | `machine = none` : 0,03 du pas nominal de la piste d'édition (à 120 pas par seconde, le défaut d'un nouveau jeu (DEC-116), 0,25 ms ; à 60, 0,5 ms ; à 240, 0,13 ms), dans le budget de la frontière de `commandes.md` ; `to_measure` (`bench/scene-document` B7) ; le reste passe aux lots de service | 0,001 à 0,5 | fraction du pas | moteur, projet ; auteur | immédiat | — |
| `scene.save.snapshot_page_objects` | entier | `machine = none` : 4 096 objets par page d'instantané : le grain de la copie avant écriture (§3.13) ; une page copiée coûte de l'ordre de quelques centaines de Kio `[à mesurer : bench/scene-document, B7]`, assez petit pour tenir dans le budget de la frontière, assez gros pour que la table des pages reste courte ; une taille de structure, pas de machine ; `to_measure` (B7) | 64 à 1 048 576 | objets | moteur, projet ; auteur | prochain enregistrement | — |
| `scene.file.shard_warn_bytes` | entier | `machine = none` : 8 Mio : au-delà, un fichier se lit et se compare mal dans un éditeur de texte et dans git ; une affaire d'outils, pas de machine | 64 Kio à 1 Gio | octets | projet ; auteur | immédiat | — |
| `scene.file.default_shard_count` | entier (puissance de deux) | `machine = none` : 256 ; `reasoning:` des tranches de l'ordre du mégaoctet pour 10⁶ objets, que git et un éditeur de texte supportent, appuyé sur `measure: bench/resultats/P1/prep-scene-formats.json` (Q-SC7 : 602,6 Mo pour 10⁶ objets) ; environ 2,4 Mo par tranche, **calculé** (602,6 / 256), sous `scene.file.shard_warn_bytes` ; une disposition de fichiers du projet, identique pour tous ceux qui le partagent | 2 à 65 536 | tranches | projet ; auteur | à la commande `scene.layout.set` | — |
| `scene.names.auto_unique` | booléen | `machine = none` : vrai : un chemin créé par commande désigne un seul objet | — | — | projet, session ; auteur | immédiat | — |
| `scene.composition.max_depth` | entier | `machine = none` : 32 ; `reasoning` : une borne de sûreté contre une résolution fautive (une chaîne qui grandit sans être un cycle), pas une capacité : chaque niveau ne coûte qu'une entrée dans la pile de résolution ; la profondeur réelle des scènes de l'exemple et de comparaison est relevée par B3, et la borne est revue si elle en approche à moins d'un facteur 4 ; `to_measure` (`bench/scene-document` B3) | 1 à 1 024 | niveaux | projet ; auteur | prochain chargement | — |
| `scene.composition.decoded_keep_ratio` | entier | `machine = none` : 1 ; `reasoning` : la réserve des valeurs décodées se compacte quand ses textes inutilisés dépassent ce rapport des textes employés ; 1 garde la réserve sous deux fois ce qui sert, sans compacter à chaque changement (amendement 16 point 2) | 1 à 16 | rapport | projet | prochaine résolution | — |
| `scene.override.keep_world_default` | booléen | `machine = none` : vrai ; `reasoning` : changer le parent d'un objet garde sa place dans le monde, ce que font les éditeurs 3D (amendement 21 point 8 (b)) | — | — | utilisateur, projet, session | prochain appel | — |
| `scene.index.roots` | liste de chemins | `machine = none` : `["scenes"]` : le dossier des scènes d'un projet neuf | — | — | projet ; auteur | immédiat (`scene.document.list {refresh}`) | — |
| `scene.play.stable_ids` | choix : `keep`, `drop` | `machine = none` : `keep` : identité réseau, sauvegardes et liens entre scènes en ont besoin ; `drop` économise 16 octets et une entrée d'index par entité | — | — | projet ; auteur | prochain chargement | — |
| `scene.play.live_edit` | booléen | `machine = none` : faux : une partie en cours ne reçoit pas les éditions | — | — | session ; auteur | immédiat | — |
| `scene.edit.step_arena_block_bytes` | entier | `machine = none` : 64 Kio : le grain auquel l'arène des pas d'un document grandit (§6) ; un pas d'un champ y pèse quelques dizaines d'octets, donc un bloc tient des centaines de pas, et un document édité peu ne réserve qu'un bloc ; `to_measure` (`bench/scene-document` B5) | 4 Kio à 64 Mio | octets | moteur, projet ; auteur | immédiat | — |
| `scene.diff.max_entries` | entier | `machine = none` : 10 000 : une réponse lisible ; au-delà, un compte et un curseur | 10 à 10⁷ | entrées | session ; auteur | immédiat | — |
| `scene.save.migrate` (seconde passe, §3.19) | choix : `touched`, `all` | `machine = none` : `touched` ; `reasoning:` un enregistrement ne doit réécrire que ce que la session a touché, pour que le diff et la fusion restent petits (`etude-equipe.md` §4, point 6) | — | — | projet, session ; auteur | prochain enregistrement | — |
| `scene.file.schema_directive` (seconde passe, T-REG-4) | booléen | `machine = none` : vrai ; `reasoning:` une ligne de commentaire qui donne à tout éditeur de TOML le schéma des composants ; faux pour un projet qui n'en veut pas | — | — | projet ; auteur | prochain enregistrement | — |
| `scene.source_key.max_bytes` (seconde passe, §3.20) | entier | `machine = none` : 256 ; `reasoning:` un GUID d'IFC fait 22 caractères, un identifiant de produit STEP quelques dizaines ; la borne protège la taille d'un bloc, ce n'est pas une capacité | 16 à 4 096 | octets | projet ; auteur | prochain chargement | — |
| `scene.merge.max_conflicts` (seconde passe, §3.19) | entier | `machine = none` : 10 000 ; `reasoning:` au-delà, une fusion n'a plus de sens champ par champ : le pilote rend la main à la fusion de texte de git et le dit | 1 à 10⁷ | conflits | projet, session ; auteur | immédiat | — |
| `scene.save_game.photo_budget_fraction` (troisième passe, §3.22.6) | réel | `machine = none` : 0,05 du pas nominal de la piste d'autorité (à 120 pas par seconde, 0,42 ms) ; `reasoning:` une sauvegarde se déclenche rarement, la photo seule est sur le chemin de l'image et l'écriture est en fond ; au-delà, la photo est prise entière et le dépassement est dit, jamais coupée (une sauvegarde est d'un seul pas) ; `to_measure:` `prep-sauvegarde-fond` (P7), photo à 10⁴ et 10⁶ entités dans `bench/scene-document` | 0,001 à 1 | fraction du pas | projet, plateforme ; auteur | immédiat | — |
| `scene.field_state.max_objects` (troisième passe, §3.22.7) | entier | `machine = none` : 10 000 ; `reasoning:` une sélection de l'éditeur au-delà se lit par pages ; la borne protège la taille d'une réponse, ce n'est pas une capacité | 1 à 10⁶ | objets | session ; auteur | immédiat | — |
| `scene.inline_array.max_values` (troisième passe, §3.22.7) | entier | `machine = none` : 4 096 ; `reasoning:` au-delà, un tableau de valeurs est une donnée lourde (tuiles, poids de pinceau) qui va dans un fichier binaire désigné par `AssetRef`, pas dans le texte que l'on fusionne ; un document qui dépasse est refusé à l'enregistrement, avec le champ (`scene.heavy_inline_refused`) | 16 à 10⁶ | valeurs | projet ; auteur | prochain enregistrement | — |

Les bornes de l'historique (`history.max_steps`, 1 000 ; `history.max_bytes`, 64 Mio) sont des
réglages de la pile générique, déclarés par `t3dd_command` avec leurs défauts (`commandes.md` §9.4,
point 10 du tour d'accord). **`history.max_bytes` ne dépend pas de la mémoire de la machine**
(`machine = none`, comme `commandes.md` l'écrit) ; ce design retire la règle dérivée de sa
première version : la même scène, éditée par deux personnes sur deux machines, garderait des
historiques de longueurs différentes, et un pas plus gros que la borne (retirer 10⁶ objets, de
l'ordre de 150 Mio `[à mesurer : bench/scene-document, B5]`) est de toute façon gardé seul, et c'est dit (`commandes.md` §3.8.2). Le
chiffre se mesure par `bench/scene-document` (B5).

`scene.edit.inline_projection_max_changes` de la première passe est **retiré** : la projection
dans le monde de la piste d'édition est bornée par le budget de la frontière, en durée (§3.15).
La référence à `ecs.apply.batch_budget_us` aussi : l'application en volume suit
`ecs.apply.batch_budget_fraction` (0,125 du pas nominal) au nœud S4, borné par ce qui reste de
`frame.service.budget_fraction`.

Constantes gardées en dur :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| identifiant du format | `t3dd.scene.v1` | identifiant de format |
| extension | `.scene.toml` | identifiant de format |
| forme textuelle d'un identifiant | 16 chiffres hexadécimaux, tiret, 16 chiffres | format (point 13 du tour d'accord) |
| séparateur de version d'un bloc | `@` | format |
| alphabet des clés d'ordre | `0-9A-Za-z` | format : une clé écrite doit se comparer pareil sur toutes les versions du moteur |
| fonction de répartition en tranches | mélange fixe des 128 bits de l'identifiant | format : un fichier ne doit jamais changer de tranche d'une version à l'autre |
| bit de la famille d'identité | bit de poids fort de la part de session | format (point 13 du tour d'accord) |

### Dans l'éditeur

Sans objet en P1 : le premier éditeur arrive en P3b (DEC-063), et la section n'est exigée qu'à
partir de P3c. Ce que P3b trouvera : l'arbre de scène lit `scene.object.list` et
`scene.object.get` ; l'inspecteur lit la réflexion et écrit par `scene.component.set` dans un
geste ; l'historique lit `history.list` ; les surcharges d'une instance et les orphelines se lisent
par `scene.instance.get`. Aucune action de ces panneaux n'a d'autre chemin que ces commandes.

