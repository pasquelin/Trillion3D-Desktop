# scene — 3.18 Le multijoueur par défaut : mêmes identités partout, un serveur sans fenêtre (DEC-136) … 3.22 Troisième passe : cellules générées, écrans, pistes de son, effets, sauvegardes et rechargement (DEC-185 à DEC-206)
Index : [scene.md](001-scene-sommaire-et-validation.md)

### 3.18 Le multijoueur par défaut : mêmes identités partout, un serveur sans fenêtre (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Ce que la scène porte
pour cela est déjà presque tout là ; cette section le dit, et ajoute trois choses.

**Les mêmes identités, sans échange, quelle que soit la composition** (déjà là, §3.8 : l'identité
tirée est écrite dans le fichier, l'identité dérivée se calcule de la chaîne des instances).
Ce qui le rend vrai aussi entre un serveur et un client, qui n'ont pas les mêmes modules : ni
l'une ni l'autre ne dépend des composants présents, de l'ordre de chargement, des handles ni
de la machine. Un serveur sans module de rendu et un client avec donnent donc aux mêmes objets
les mêmes `StableIdentity`, d'où `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` dérive la même `NetIdentity` (§3.8, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.13).
Ce que ce design ajoute : le test qui le prouve (`same_identities_any_composition`, §12).

**L'empreinte d'un document, pour la connexion.** La forme résolue est déterministe (§3.17 :
même document et mêmes types, mêmes octets). `scene.get_fingerprint {document}` rend son
empreinte (`ContentHash` de la forme résolue, documents inclus et instanciés compris, versions
et empreintes de forme des types utilisés) : un client et un serveur qui ont la même chargent le
même niveau. P9 la compare à l'ouverture d'une connexion et refuse un client qui ne l'a pas,
avec un message clair ; en P1, l'accord des pistes appariées la vérifie. Calculée en travail de
fond, à la demande, jamais dans un pas.

**Charger sur un serveur sans fenêtre.** Un serveur (hôte `HostKind::Server`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.12) n'a
ni rendu ni son : les composants de ces modules sont, pour lui, ceux d'un module absent, gardés
dans le document et jamais dans le monde (§3.6, déjà). Ce qui change : leur absence y est
**attendue**. Le chargement (lot L4) reçoit, à la création du service de scène, la **liste des
modules que cet hôte n'accueille pas** (`ModulesNotHosted`, une liste de noms, vide par défaut) ;
le descripteur du module (lot L7, qui seul dépend de `t3dd_module`) la remplit à son démarrage
d'après l'annuaire (`KnownModule::hosts`, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.6). Ainsi L4 ne nomme pas `t3dd_module`.
Quand le module manquant est dans cette liste, la scène ne lève pas `scene.module_missing` : elle
compte ces blocs (`skipped_for_host` dans le résultat de `scene.open` et dans `scene.status`),
sans avertissement. Un module qui devrait être là (il nomme
`server`) et qui manque reste signalé comme avant. Le chargement lui-même ne change pas : mêmes
travaux de fond, même nœud S4, aucune entrée-sortie dans un pas.

**Ouvrir un niveau dans deux pistes appariées** (option `paired-tracks` de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). La règle
d'une paire est que tout ce qui change ses mondes y entre **au même pas** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15). Un
chargement est un travail de fond qui finit quand il finit : il ne peut donc pas entrer au même
pas dans deux pistes qui jouent. D'où deux règles :

- **on charge une paire en pause** : `scene.open {into: <piste>}` dans chacune ; même document,
  même suite de changements : mêmes identités, mêmes handles, mêmes mondes. L'ordre dans lequel
  les deux chargements finissent n'importe pas, parce qu'aucun pas ne joue : `frame.resume` ne
  reprend la paire que si les empreintes par composant des deux mondes sont égales
  (`frame.pairing_out_of_step` sinon, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9), si bien que le niveau entre au pas 0 des
  deux mondes ;
- **sur une paire en marche, les éditions et les projections vers elle sont refusées aussi** :
  chaque piste applique un paquet de projection à son propre pas, et le miroir est en avance ;
  une édition projetée dans une paire en marche entrerait à des pas différents dans les deux
  mondes. Une commande d'édition (`scene.*` qui change un document) dont le document est projeté
  vers une piste d'un groupe en marche est refusée par la même condition, avec le même code
  (`scene.pair_running`, et `frame.pause` pour débloquer) ; en pause, l'édition entre dans les
  deux mondes, et la reprise l'accepte (empreintes égales). L'édition datée viendra avec le
  chargement daté de P9 (DEC-169). Test `pair_edit_refused_while_running` (lot L7) ;
- **la condition est refaite au moment d'appliquer chaque paquet** (seconde passe, remarque R-a de
  la dernière relecture). Le contrôle de la commande d'édition a lieu à la frontière de la piste
  d'édition ; le paquet, lui, est appliqué plus tard, à la frontière de chaque piste cible. Entre
  les deux, la paire peut avoir repris : si **aucune** des deux pistes n'avait encore appliqué son
  paquet, les empreintes étaient égales, la reprise passait, et les deux paquets entraient ensuite
  à des pas différents. Ce trou se ferme ainsi : au nœud 1 de la piste cible, avant d'appliquer un
  paquet (suite interne `scene.projection.set`), la scène relit le rôle et le groupe de la piste
  (`TrackRole`, `TrackGroup`, `frame-L1`) ; si la piste appartient à un groupe de plus d'une piste
  qui n'est pas en pause, le paquet **n'est pas appliqué** : il reste dans la ressource de travail en
  attente de la piste, la projection vers elle est dite « retenue par une paire en marche »
  (`scene.projection.list`, champ `held_by_running_pair`, et l'avertissement-événement
  `scene.projection_held {document, track, revision}`), et il s'applique à la première frontière
  où le groupe est en pause — toutes ses pistes arrêtées au même pas, donc au même pas dans les deux
  mondes, et la reprise suivante compare des empreintes qui le contiennent des deux côtés. Les deux
  mondes ne divergent donc jamais par la scène : au pire ils restent tous deux sans l'édition
  pendant que la paire joue. Au-delà de `scene.projection.outbox_max_bytes`, la cible est reprojetée
  depuis un instantané à la pause suivante, comme pour toute cible en retard. Ce qui n'est pas
  demandé à `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` : faire attendre la reprise ; la condition refaite suffit à elle seule, et
  la reprise reste une affaire de la seule frame. Test `pair_projection_held_until_pause` (lot L7 :
  une édition acceptée en pause, la paire reprise avant que l'une ou l'autre piste n'applique son
  paquet ; aucune n'applique tant que la paire joue ; à la pause, les deux appliquent au même pas ;
  empreintes par composant égales à la reprise suivante) ;
- **sur une paire en marche, `scene.open` est refusé** : une condition de disponibilité de la
  commande (étape 3 de la porte, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md` §3.5.1), posée par le lot L7, lit le rôle et le
  groupe de la piste visée (`TrackRole`, `TrackGroup`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, lot `frame-L1`, sans l'option)
  et rend `scene.pair_running` si la piste appartient à un groupe de plus d'une piste qui n'est
  pas en pause, avec la commande qui débloque (`frame.pause`). Un chargement daté, qui entrerait
  au même pas dans les deux mondes, est à P9 (l'arrivée d'un client en cours de partie en a
  besoin) : DEC-169, choix du mainteneur du 2026-11-18 sur la question posée par ce design —
  en P1, un niveau se charge dans une paire en pause ; le chargement daté vient ensuite.

**Une partie éditée en direct ne se rembobine pas avant sa dernière édition** (limite de P1) :
chaque paquet de projection ou édition appliqué au nœud 1 (e) est un lot d'origine
`Service { owner: scene }`, qui fait monter le plancher du retour (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2) ; un retour
plus ancien rend `ecs.rollback_before_load`, qui nomme `scene`.

Tests : `pair_load_refused_while_running` (lot L7 : une piste de rôle `mirror` dans un groupe de
deux, créée sans l'option par le test, en marche puis en pause) ; `pair_edit_refused_while_running`
(lot L7 : une édition d'un document projeté vers ce groupe, en marche, rend `scene.pair_running` ;
en pause, elle entre dans les deux mondes, dont les empreintes par composant sont égales) ; l'accord d'un niveau chargé dans
une paire est prouvé par `pair_resumes_only_when_worlds_match` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `frame-L9`) et par
`bench/session-solo`, partie « accord » (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §12), qui charge la scène de l'exemple dans les
deux pistes.

**Ce qui n'entre jamais dans un document** : l'état de prédiction (commutateur `Predicted`,
colonnes d'ombre, segments), les identités provisoires de P9, la table des joueurs : tous de rôle
`runtime` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.2), donc jamais enregistrés.

**Ce qui reste à P9 et P9b**, et pourquoi : l'état complet d'un monde envoyé à un client qui
arrive en cours de partie, et la sauvegarde d'un serveur (P9b) — le même écrivain servira les
deux, à partir d'une copie figée du monde, sans bloquer un pas ; c'est un format d'état de partie,
qui dépend de ce que P9 réplique, pas du document de l'auteur.

**Précision A28.20.** **`scene.save.migrate = touched`** (§3.18 ; exceptions de fichier **accordées par l'agent qui conduit** le 2026-12-16 : `src/format/records.rs`, `src/document/read.rs`, `src/document/store.rs`, `src/document/write.rs`, puis, pour les corrections de la relecture complète, `src/document/snapshot.rs` et `src/diff/validate.rs`). **Lecture** (`records.rs`) : avant que les pas d'un bloc ne modifient l'arbre, et seulement si aucun pas d'objet n'a déjà touché l'objet, son texte tel que le fichier l'a est pris (`table_text`), **seulement si le lecteur le garde** (`RecordReader::keep_origins`, posé par la lecture du document depuis ses bornes) : les octets du fichier pour un bloc d'une table (ses commentaires d'avant compris) ; pour un bloc de plusieurs tables, que d'autres blocs peuvent couper, ses tables réécrites l'une après l'autre, chacune avec ses commentaires d'avant et de sa ligne d'en-tête, chaque entrée avec les siens et **sa valeur telle que le fichier l'écrit** (un commentaire seul dans une liste sur plusieurs lignes reste à sa place, jamais répété devant le nœud suivant) : aucun commentaire perdu ni déplacé, comme les éditeurs de TOML qui gardent la forme (`toml_edit`, https://docs.rs/toml_edit/latest/toml_edit/). Sinon, le bloc en échec garde le texte d'un bloc gardé, comme avant. Il est rendu au récepteur par une méthode neuve de `RecordSink`, `migrated_from(component, version, text)`, à vide par défaut ; si les pas échouent, ce même texte devient le bloc gardé. **Document** (`read.rs`, `store.rs`, `snapshot.rs`) : `Document::origins` (`MigratedOrigins`) garde ces textes dans **une arène à elle** (un tampon de texte et une liste triée par enregistrement, cherchée par dichotomie), à côté des textes du document : le compactage du document n'en déplace aucune plage ; `Document::purge_origins` oublie les objets retirés ou touchés, appelée par `SavedState::record` à la fin de chaque enregistrement ; l'arène n'est rebâtie que quand sa place morte passe le facteur `scene.documents.compact_dead_factor`, comme les textes du document. Copiée avec l'enregistrement par l'instantané. Un document à la version de son code n'y garde rien ; avec `all`, la lecture n'en garde rien non plus, et ne bâtit le texte que là où un pas pourrait le lui ôter : un bloc d'une table est une plage du fichier, jamais bâtie ; un bloc de plusieurs tables est réécrit avant ses pas, qui changent son arbre, pour rester le texte gardé s'ils échouent (`005-projection-chargement-et-enregistrement.md` A28.25 (5)). **La marque « touché »** : la révision 0 (`AS_READ`) est réservée à un enregistrement tel que lu ; les révisions du document commencent après elle, si bien que toute modification, faite avant ou après `advance_revision`, marque l'objet touché (la révision publique ne change pas). **Écriture** (`write.rs`) : pour un objet encore à `AS_READ`, un bloc migré s'écrit tel que le fichier l'avait, comme une table gardée, rangé parmi les blocs de l'objet par son nom stable ; un objet touché passe à la version du code. `DocumentWriter::migrate_all(true)` écrit tout à la version du code ; `Validator::follow_save` passe le même réglage au contrôle de forme canonique (`--canonical` : un vieux bloc non touché est canonique sous `touched`, pas sous `all`). **Réglage** `scene.save.migrate` (choix `SaveMigrate` : `touched` par défaut, `all` ; sources projet et session), dans `SceneSaveSettings`, **lu en un seul endroit**, `SaveLimits::from_settings` (`migrate_all`), qui commande l'écrivain (`DocumentWriter::migrate_all`), la lecture (`SaveLimits::reading(bornes)` donne `DocumentLimits::keeping_origins`, que l'hôte passe à l'ouverture et au rechargement) et le contrôle canonique (`Validator::follow_save`, dont la lecture suit) ; montré dans l'éditeur (`declared-names.txt` gagne `setting scene.save.migrate`). Essais `save_migrates_only_touched_objects`, `a_change_before_its_revision_is_still_touched`, `an_untouched_block_of_several_tables_keeps_its_comments`, `the_canonical_check_follows_the_migration_of_the_save`, `a_reading_under_migrate_all_keeps_no_block_as_its_file_had_it`, `origins_go_with_the_objects_touched_or_removed`

### 3.19 La fusion à trois voies, le diff sémantique et le pilote de git (DEC-143, T-DOC-5)

**Pourquoi en P1.** Git fusionne seul 95 % des cas (Q-SC5, §12) ; mais deux auteurs qui touchent
deux champs **voisins** d'un même objet (la position et la rotation) ont un conflit 1 000 fois sur
1 000, et un artiste qui voit `<<<<<<<` dans un fichier arrête de travailler.
Le mainteneur a placé l'algorithme et le pilote en P1, l'écran de résolution en P8
(DEC-143). Chaque objet a une identité stable, chaque bloc un type et une version, chaque champ une
clé : fusionner **par identité, composant et champ** est plus simple et plus sûr qu'une fusion de
syntaxe, sans arbre à deviner.

**Où vit l'algorithme : sur l'arbre de source, sans monde.** Le lecteur de L1 a deux étages (§3.4) :
la **syntaxe** (blocs, clés, valeurs décodées par `toml_parser`, commentaires, empans) et le
**sens** (`ReflectReader`). La fusion et le diff ne lisent que la syntaxe, rangée en un **arbre de
source** par fichier : l'en-tête, la table des réglages par clé, les inclusions, les variantes, et
les objets **par identité**, chacun avec ses clés propres (`name`, `parent`, `order`,
`instance_of`, `variant`, `load`, `source_key`), ses blocs de composant **par nom stable de type**
(avec la version lue), leurs champs **par clé** (un scalaire décodé, ou le texte d'une valeur
composée), ses surcharges et ses pistes par `(cible, composant, champ)`, sa table `meta` par clé,
ses commentaires rattachés, et les blocs inconnus en texte. Ni monde, ni réflexion, ni module : la
fusion marche **sans hôte**, sur une machine où le jeu n'est pas construit. `t3dd_scene` gagne
pour cela l'option Cargo `engine` (active par défaut) : sans elle, seuls `format::syntax`, `merge`
et `diff::tree` se compilent, avec `t3dd_base`, `t3dd_collections`, `toml_parser`, `toml_writer`,
`memchr`, `ryu` et `zmij` ; l'outil `t3dd` lie `t3dd_scene` ainsi, pour son pilote (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.12.1).

**La règle, feuille par feuille** (une feuille : un champ, une clé d'objet, une surcharge, une
entrée de piste, une entrée de `meta`, un commentaire, un bloc inconnu) :

| Base → nôtre, leur | Résultat | Conflit |
|--------------------|----------|---------|
| inchangée des deux côtés | la base | — |
| changée d'un seul côté | ce côté | — |
| changée des deux côtés vers la **même** valeur | cette valeur | — |
| changée des deux côtés vers deux valeurs **différentes** | **la nôtre**, dans un fichier valide | `field` (ou `key`, `override`, `track`, `meta`) listé |
| ajoutée d'un seul côté | ajoutée | — |
| un objet retiré d'un côté, inchangé de l'autre | retiré | — |
| un objet retiré d'un côté, changé de l'autre | l'objet changé est gardé | `removed_and_changed` listé |
| deux objets neufs de même identité, différents | le nôtre | `duplicate_id` listé |
| un objet déplacé d'un côté (`parent`, `order`), changé de l'autre | les deux : ce ne sont que des clés différentes | — |
| un bloc à deux versions : un côté inchangé depuis la base | le côté changé, migré ou non | — |
| un bloc à deux versions, changé des deux côtés | le nôtre ; dans un hôte, `scene.merge {migrate: true}` monte d'abord les deux côtés à la version du code (les pas de §3.5), puis fusionne champ par champ | `version_split` listé (sans hôte) |
| un commentaire changé des deux côtés | le nôtre | `comment` listé, **non bloquant** |
| un document en tranches dont le nombre de tranches change d'un côté | le nôtre, fichier par fichier | `layout_changed` : à refaire par `scene.merge` sur les documents entiers, dans un hôte |

**Le résultat est toujours un fichier valide, et les conflits sont une donnée.** L'écrivain
canonique écrit l'arbre fusionné (mêmes octets pour les mêmes entrées), sans aucune marque de
conflit ; chaque conflit est rangé dans une table `[[merge_conflict]]` du document, en fin de
fichier : `{ kind, object, component, field, base, ours, theirs }`, les valeurs en texte TOML tel
qu'écrit (l'idée de `jj` : le conflit est une donnée, pas un fichier cassé).
Le document s'ouvre normalement, dit `scene.conflicts_present` à l'ouverture, se lit par
`scene.conflict.list` et se règle par `scene.conflict.set {conflict, pick: base | ours | theirs |
value}` (classe `edit`, un pas d'annulation, qui retire l'entrée et applique le choix) ; c'est ce
qu'appellera l'écran de P8. `scene.validate {deny: ["merge_conflict"]}` (et la vérification du
projet, `project.validate` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.2, DEC-188) refuse un document qui en
garde un. La table se fusionne elle-même comme les autres (par `(kind, object, component, field)`).

**Le pilote que git appelle.** `t3dd merge-driver %O %A %B %P` est un **point d'entrée de
processus** de l'outil `t3dd` (git l'appelle comme un programme, avec trois chemins et un statut de
sortie, sans hôte : `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1) ; il lit les trois fichiers, choisit d'après leur clé
`format` (`t3dd.scene.v1` ici ; `t3dd.settings.v1` pour un fichier de réglages, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`
§3.11), écrit le résultat dans `%A` et sort à 0 sans conflit, à 1 avec (git garde alors le fichier
en conflit, mais valide). Un fichier qu'il ne sait pas lire (format inconnu ou plus récent, texte
qui n'est pas du TOML) est laissé à la fusion de texte de git, par le programme `git` du système
(`git merge-file` : git appelé par son programme, jamais par une
bibliothèque), avec un avertissement : jamais un résultat inventé. **L'installation** est à
`project.vcs.generate` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, DEC-145) : la ligne du pilote dans `.git/config` et, dans
`.gitattributes` (versionné), `*.scene.toml merge=t3dd`, `*.scene/**/*.toml merge=t3dd`,
`settings/**/*.toml merge=t3dd`. Une machine sans le moteur retombe sur la fusion de texte de git :
rien n'est cassé, il y a seulement plus de conflits.

**Juste, prouvé.** Une fusion propre mais fausse est pire qu'un conflit : test
`merge3_random_against_oracle` (10 000 fusions tirées au hasard, comparées à un modèle naïf écrit à
part : la base et les deux ensembles de changements appliqués comme des tables) ; tests
`merge3_disjoint_fields_clean`, `merge3_same_field_conflict_listed`,
`merge3_moved_and_changed_clean`, `merge3_removed_and_changed_listed`,
`merge3_version_split_migrated_in_host`, `merge3_output_is_canonical` (L10). Banc
`prep-scene-fusion` (T-DOC-5) : il rejoue Q-SC5 « deux champs voisins » (1 000 essais), les objets
différents, le déplacement d'un côté et la modification de l'autre, avec `git merge-file`, avec
Mergiraf 0.20.0 en pilote **extérieur** (GPL-3.0 : un étalon installé hors du dépôt, jamais une
dépendance, DEC-061), et avec notre pilote ; règle : **zéro conflit** sur les champs voisins et
**zéro fusion fausse** pour le nôtre ; Mergiraf publié comme étalon, qu'il gagne ou non. Le banc
n'est pas écrit : sa partie `git` et Mergiraf se mesure **après la validation** (DEC-223 : aucun
nouveau banc avant), la partie « notre pilote » après L10, comme un banc annoncé. **À trancher par
la mesure** (TM-S1 et TM-S2, §13) : **défaut**, la fusion `merge3` champ par champ telle
qu'écrite ici ; L10 ne l'attend plus, les quatre cas du banc (champs voisins, objets différents,
déplacé et changé, même champ changé des deux côtés) sont déjà ses tests `merge3_*`. Règle : notre
pilote doit tenir les deux seuils absolus ci-dessus ; un cas que Mergiraf fusionne juste et que
`merge3` laisse en conflit est un défaut de `merge3`, corrigé par amendement ; la durée d'une fusion
est publiée, et une forme plus rapide au-delà du bruit remplace celle en place (DEC-130). Les
brevets « semantic diff and automerge » se relisent avant une sortie
commerciale (DEC-154).

**Précision A30.1.** **La fusion, telle qu'écrite** (`scene-L10`). Un doute donne un conflit listé, jamais un choix silencieux.

- **Place d'un conflit** : la table gagne la clé `target` (la cible d'une surcharge ou d'une piste, le document d'une inclusion, la variante). Deux pistes d'un même champ sur deux cibles sont deux places. Ce qui n'est pas un composant a un nom fixe dans `component` : `meta`, `include`, `variant`, `removed`, `settings.<table>`, `file` (champ `schema` ou `end`).
- **Composant neuf des deux côtés, ou dont la version n'est plus celle de la base** : chaque champ différent est un conflit. La base ne dit plus qui a changé quoi.
- **Objet retiré que l'autre côté nomme** : si l'autre côté a mis un enfant sous lui, ou a écrit une référence neuve vers lui, l'objet revient, avec les parents qu'il faut. Chaque retour est listé `removed_and_changed`. Une référence que la base avait déjà au même endroit ne compte pas : ce côté ne l'a pas écrite. Une même référence écrite par les deux côtés compte : l'objet que l'un a retiré revient.
- **Boucle de parents** : deux déplacements, justes chacun seul, peuvent former une boucle. Le parent de notre côté est alors gardé pour l'objet que l'autre côté a déplacé, et la clé `parent` est listée. Une boucle peut aussi venir d'une version déjà cassée : un objet sous un objet qu'elle a retiré. Le premier objet de la boucle va alors à la racine, et sa clé `parent` est listée.
- **Surcharge ou piste à deux versions d'un type** : le même champ de la même cible est une seule place, quelle que soit la version écrite. `component` porte donc le nom du type, sans sa version.
- **Surcharge qui retire** : un côté retire un composant ou un objet par une surcharge, ou un objet par `[[removed]]` dans un écart de cellule ; l'autre change une surcharge placée dessous. Les deux restent dans le fichier, mais la seconde n'a plus d'effet : un conflit `override` nomme ce qui retire.
- **Deux variantes de même nom** : chacune garde ses surcharges. Elles se fusionnent comme une seule feuille.
- **Version coupée** : notre version ou la leur ne contient rien, et la base contient quelque chose. Ce n'est pas une scène vidée : la fusion refuse, et le pilote rend la main à la fusion de texte de git.
- **Ordre des inclusions et des variantes** : il a un sens. Un seul côté l'a changé : son ordre. Les deux, autrement : le nôtre, et un conflit `key` sur `include` ou `variant`.
- **Conflits déjà gardés** : ils se fusionnent comme une feuille. Un conflit neuf à la même place remplace l'ancien.
- **Commentaires** : un conflit `comment` est listé, mais le pilote sort à 0 quand il n'y en a pas d'autre.
- **Limite d'une fusion par fichier** : git donne les tranches une par une. Un objet retiré dans une tranche et nommé dans une autre, ou une boucle entre deux tranches, ne se voit pas là. L'ouverture du document les signale ; `scene.merge`, qui lit les documents entiers, les voit.

**Précision A30.2.** **`scene.merge`** lit trois documents par leurs chemins, tranches comprises, les fusionne comme un seul, puis les range selon l'en-tête du résultat. Une tranche inchangée n'est pas réécrite ; une tranche qui n'existe plus est retirée, sa copie gardée. Un fichier de `out` changé pendant la fusion donne `command.conflict`, et rien n'est écrit. `migrate` demande à l'hôte de publier `merge::MergeHost` (les types, les pas de migration, les bornes de lecture) ; sinon `command.unavailable`. L'inscription de `merge::commands::SET` et cette publication sont à `scene-L7`. **Un document ouvert n'est pas encore pris comme version** : une commande globale n'atteint pas le monde d'une piste ; `scene-L7`, qui tient le catalogue des documents, l'ajoute.

**Précision A30.3.** **`scene.conflict.list`** rend une page (`offset`, `limit`) et le total ; chaque conflit y a un identifiant, tiré de sa place, stable tant que le document le garde. **`scene.conflict.set`** pose le choix dans le texte du document, le relit, puis applique une seule édition « revenir à » : un pas d'annulation rend la valeur et le conflit. Sa durée suit la taille du document. Un choix qui ne peut pas se poser (un objet à retirer qui a des enfants, une boucle de parents, une valeur qui n'en est pas une, un changement de tranches) donne `scene.conflict_not_applicable`, et rien ne change. Quand le document ne contient plus l'objet ou la table que le conflit nomme, le conflit part et rien n'est posé.

**Le diff sémantique** (`scene.diff`, L8). Le même parcours, à deux
entrées : chaque différence est une entrée typée — `object_added`, `object_removed`,
`object_moved` (parent ou rang changés), `object_renamed`, `component_added`,
`component_removed`, `component_migrated` (version), `field_changed` (avant, après),
`override_*`, `track_*`, `meta_changed`, `settings_changed` — avec le **chemin lisible** de
l'objet de chaque côté (`/Level/Props/Crate`, calculé des noms et des parents de l'arbre). Deux
formes de sortie : `entries` (structurée, pour l'éditeur et un agent) et `text` (une ligne par
entrée, pour un terminal ou le commentaire d'une demande de fusion en CI). Un déplacement n'est
donc plus « un retrait et un ajout » (§3.4).

**Migrer sans réécrire tout le fichier**. Un enregistrement ne
réécrit que les tranches sales (§3.13), mais il réécrivait, dans une tranche sale, tous les blocs
anciens à la version du code : un gros diff que personne n'a voulu. Désormais
`scene.save.migrate = touched` (défaut) : le bloc ancien d'un objet **que la session n'a pas
touché** est réécrit **à partir de son texte d'origine**, gardé comme celui d'un bloc inconnu ; seul
un objet touché passe à la version du code. `all` migre tout ; `scene.migrate` aussi. Test
`save_migrates_only_touched_objects` (L6). Et l'écriture canonique se vérifie sur tout le dépôt :
`scene.validate {check_canonical: true}` signale tout fichier que la relecture puis la réécriture
changeraient (une étape de contrôle, demandée au lot d'outillage de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).

**Le schéma des composants dans le projet** (T-REG-4, DEC-154). `scene.schema.generate {path?}`
écrit `.t3dd/schema/scene.schema.json` : un JSON Schema 2020-12 de l'en-tête, des objets et des
tables `"<type>@<version>"` des types présents (motifs de clés, tirés de la réflexion par le
rédacteur de schémas de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.3.1). Il se recalcule, donc il n'est **pas versionné** :
`.t3dd/` est dans le `.gitignore` que `project.create` écrit (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), et l'éditeur le
regénère à l'ouverture d'un projet. Chaque fichier écrit le désigne par sa directive `#:schema`
(§3.4). Test `scene_schema_validates_golden_files` (L7 : les fichiers d'or, lus par notre lecteur
puis présentés à un validateur JSON Schema indépendant, `jsonschema`, de test seulement, comme dans
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.3.1).

**Précision A5.5.** `ryu` est derrière `engine` (seule la partie moteur écrit des `f32`) ; `format::syntax` n'en a pas besoin

**Précision A17.5.** sans `engine`, seul `diff::tree` compile (§3.19) ; le reste du diff est derrière `engine` (les chemins lisibles emploient `identity::write_segment`)

**Précision A18.1.** toute différence du texte canonique d'une clé propre d'un objet (`name`, `order`, `parent`, y compris une valeur vide contre une clé absente, ou deux textes invalides différents) donne une entrée : `scene.diff` ne rend jamais un total nul pour deux fichiers dont le texte canonique diffère (`003-architecture-format-et-migration.md` A17.1)

**Précision A18.2.** un objet dont le parent et le rang changent ensemble donne deux entrées (le déplacement et le nouveau rang)

**Précision A18.3.** une piste ou une variante ajoutée (ou retirée) compte pour une seule entrée, ses courbes et ses surcharges comprises, comme un objet ajouté ; un commentaire changé porte le chemin complet de sa clé (`curve.kind`) et dit où il est (en-tête, fin du fichier, table des clés, `meta` d'un objet), si bien que deux commentaires changés à deux endroits ne donnent jamais la même entrée

**Précision A18.5.** `scene.validate` situe un conflit de fusion par la lecture TOML du document (sa position réelle), jamais par une recherche littérale ; une remarque ajoutée après le jugement est refusée (`passed()` ne ment jamais) ; un `[merge_conflict]` simple compte comme un conflit

**Précision A18.6.** une page de comparaison demande `limit` ≥ 1 (borne du réglage `scene.diff.max_entries` et de l'argument) ; `ProjectionDiffReport` est public, pour que `scene-L7` nomme le type rendu

**Précision A18.8.** (précise A18.3) les lieux `head`, `keys`, `meta` et `end` valent aussi pour les entrées de valeur (`header_changed`, `object_key_changed`, `meta_changed`), pas seulement pour les commentaires ; exception de fichier : `scene-L8` réexporte `id_text` dans `crates/t3dd_scene/src/document/mod.rs` (`pub(crate)`), fichier de `scene-L2`

**Précision A18.9.** (DEC-080) `scene.validate` ne découpe plus tout le fichier pour situer un conflit gardé : une fonction `last_block_start(text)` de `crates/t3dd_scene/src/format/syntax/cut.rs` (exception de fichier pour `scene-L8`, fichier d'un lot déjà fusionné, avec sa réexportation `pub(crate)` dans `format/syntax/mod.rs`) ne garde que le dernier début de bloc ; `scene.projection.diff` ne résout chaque référence qu'une fois et ne refait la marche des références que si un remplaçant a servi ; l'écrivain des valeurs ne demande l'identité d'une entité que pour un champ qu'il écrit vraiment (un champ passager sauté ne coûte aucune résolution, partout où le format écrit) : exception de fichier pour `scene-L8` dans `crates/t3dd_scene/src/format/values.rs` (fichier de `scene-L1`)

**Précision A18.10.** (DEC-080) `scene.projection.diff` lit l'identité stable d'une entité par `World::stable_id_of` (`004-monde-entites-et-composants` 22.17), plus par la réflexion (`read_reflected`) : `scene-L8` est fusionné avec la lecture par la réflexion, et c'est `scene-L7` qui fait l'échange dans `WorldIds::id_of` (exception de fichier : `crates/t3dd_scene/src/diff/projection.rs`), une fois `ecs-L5` fusionné

**Précision A19.5.** (écart 8) la documentation de `DiffWindow` (`diff/entries.rs`) ne dit plus que `scene.diff.max_entries` est son défaut : `DiffWindow::ALL` est sans limite et le dit ; la fenêtre bornée se tire de l'ensemble `010-reglages-et-editeur.md` A19.1, et `scene-L7` la passe aux commandes. Lot : `levee-scene`

### 3.20 Ce que le format réserve pour les usages à venir (DEC-181)

Les usages hors du jeu demandent des choix de **format** : les
faire après coup coûterait une migration de chaque document. Rien de ce qui suit n'a de code de
jeu en P1 ; chaque ligne est lue, gardée, réécrite, fusionnée et comparée dès P1.

| Ce qui est réservé | Dans le fichier | Ce que fait P1 | Qui s'en servira |
|--------------------|-----------------|----------------|------------------|
| **le temps en entiers** | tout temps sur une ligne de temps s'écrit en ticks entiers (`i64`) d'une cadence rationnelle écrite à côté (`rate = "24000/1001"`, forme textuelle de `Rate`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : le couple est un **`RationalTime`** de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`{ value: i64, rate: Rate }`), l'instant de séquence que commandes et pistes partagent, comparé d'une cadence à l'autre sans arrondi ; un code temporel s'écrit avec son format (`TimecodeFormat`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) ; jamais de secondes flottantes, qui dérivent (le moteur web le savait déjà, `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/002-trillion3d-sequenceur-et-navigation-ce-que-c-est-dans-trillion3d.md` §2.1) | la réflexion porte les genres `rate` et `timecode` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) ; l'exemple de §3.4 est écrit ainsi | P6b, P6e |
| **la piste** : une cible par identité, une propriété, une courbe | `[[object.track]]` : `target` (chaîne d'identifiants d'origine, comme une surcharge, §3.9 ; absente : l'objet lui-même), `component` (`<type>@<version>`), `field` (chemin), et la courbe en sous-table **`[object.track.curve]`** : `kind`, `rate`, `before`, `after`, `keys` (une liste sur plusieurs lignes, une table en ligne par clé), chaque clé `{ t = <ticks>, v = <valeur du champ>, … }` ; une clé `hermite` porte `slope_in` et `slope_out`, en **valeur par seconde** (la pente ne change pas quand la cadence de la courbe change) ; une clé `bezier` porte `handle_in` et `handle_out`, chacune `[part, valeur]` : le temps de la poignée en **part de l'intervalle** entre deux clés (de 0 à 1, ce qui garde la courbe croissante en temps), sa valeur en écart à la valeur de la clé. L'écrivain écrit la sous-table, parce qu'une table en ligne doit tenir sur une seule ligne en TOML 1.0, que l'écrivain produit (DEC-154) ; le lecteur accepte aussi `curve = { … }` sur une ligne (correction de la préparation à la validation, relevée par le banc `prep-pistes`) | lue, gardée, fusionnée par `(cible, composant, champ)`, comparée ; **pas projetée** (aucun évaluateur en P1) ; `scene.object.get` la rend | le séquenceur, P6e |
| **les types de courbes extensibles** | `kind` est un texte ouvert : P1 connaît `step`, `linear`, `hermite`, `bezier`, et depuis la troisième passe `event` (clés discrètes, une par déclenchement, §3.22.3) ; `before` et `after` (bords : `hold`, `repeat`, `extend`) de même | un `kind` inconnu est gardé, jamais évalué, signalé (`scene.curve_kind_unknown`) | P6b, P6e ; les splines d'USD (aperçu depuis 25.08) |
| **la charge différée** | clé d'objet `load = "deferred"` (absente : `eager`) | la projection saute l'objet et son sous-arbre, et n'ouvre pas la source d'une instance différée ; `scene.projection.add {document, into, objects}` les projette à la demande, `scene.projection.remove {objects}` les retire ; en mode jeu, seuls l'empan de leurs blocs et leur fichier sont gardés, décodés à la demande | très grandes maquettes (P4, P6, P11) ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20 |
| **la clé de source** | clé d'objet facultative `source_key = "…"` (texte, au plus `scene.source_key.max_bytes`) : l'identifiant de l'objet dans son fichier d'origine (GUID d'IFC, identifiant de produit STEP) | gardée, fusionnée, comparée, **non fiable** dans les résultats ; `scene.object.search {source_key}` | la réimportation par différence, P4 |
| **les métadonnées libres** | table `[object.meta]` : clés et valeurs TOML quelconques, non typées par le moteur | gardée à l'identique, fusionnée par clé, lue par `scene.object.get {meta: true}` (non fiable) ; **jamais projetée** en P1 | BIM et configurateurs (P4, P11), par un composant `keyed` projeté à la demande (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20) |
| **le décalage et l'échelle de temps d'une instance** | clés `time_offset`, `time_scale` dans `instance_of` | **réservées** : un lecteur v1 les garde telles quelles et le dit (`scene.reserved_key_kept`), l'écrivain les remet | sous-séquences et plans, P6e |
| **les sous-couches** (empiler des opinions sans instance, comme des départements) | clé d'en-tête `sublayers` | réservée, de même | l'import USD, P4 |
| **unités et axes de la CAO** | clés d'en-tête `up_axis`, `meters_per_unit`, `source_units` | réservées, de même ; le document reste dans la convention du moteur (`Q-3`, §2) : l'import convertit et **note** les unités d'origine | les imports CAO et BIM, P4 |
| **la surcharge d'un élément de liste** (USD l'a) | `field` d'une surcharge pourra porter un chemin d'élément (`keys[3]`) | rien n'est figé qui l'empêche : une surcharge dont le chemin ne se résout pas est orpheline, gardée et listée (§3.9) | P3 ou P3b, au premier besoin |

Bancs `prep-pistes` (B4 : évaluer 10⁵ courbes de 10 clés par image, temps en ticks
entiers contre flottants ; erreur d'aller-retour de l'écriture du document ; un évaluateur écrit
dans le banc, sans code du moteur) et `prep-grande-maquette` (B3, avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.20 : 10⁶ et
10⁷ objets en projection partielle). Tests `reserved_keys_round_trip_bytes`,
`unknown_curve_kind_kept`, `deferred_subtree_not_projected_until_added`, `meta_never_projected`,
`source_key_found` (L1, L3, L4, L7).

**À trancher par la mesure** (DEC-223 ; TM-S3 à TM-S9, §13). Le format est décidé et L1 le code
sans attendre `prep-pistes` : rien de ce que le banc mesure ne change le fichier, sauf un défaut
d'aller-retour, qui se corrige. Ce qu'il chiffre concerne l'**évaluateur** des courbes, qui n'existe
pas en P1 (P6b, P6e) ; ce design lui laisse ces défauts : l'instant de l'image converti en ticks
**une fois par cadence et par image**, partagé par toutes les courbes de cette cadence, au lieu
d'une conversion de 128 bits par courbe ; un `bezier` résolu par **4 pas de Newton** (réglage de
l'évaluateur, à déclarer par son design) ; sur une carte graphique sans entiers de 64 bits dans ses
shaders, les ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la
séquence, et une courbe trop longue pour ce décalage évaluée sur le processeur, jamais retirée
(DEC-142) ; sur le web, le même évaluateur en ticks.

### 3.21 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| écrire un fichier sans le perdre (T-DOC-8), par le mécanisme commun de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 | `FlushFileBuffers`, puis `MoveFileExW` avec remplacement, sans `MOVEFILE_WRITE_THROUGH` (bibliothèque standard, §3.13) | l'interface de sauvegarde du constructeur (P7, sous sa licence) | `fsync` du fichier puis du dossier (`fsync(2)`) | dans le dossier de l'application, `fsync` du fichier puis du dossier | `sync_all` (`F_FULLFSYNC`) du fichier puis des dossiers | dans le dossier de l'application, `F_FULLFSYNC` | l'interface de sauvegarde du constructeur (P7) | chemin 1 : le stockage de Trillion3D ; chemin 2 : `WebStorage` (OPFS et IndexedDB, persistance demandée ; P8b, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7) | `persist.sync = none` (essais et bancs seulement) | macOS mesuré (77 ms pour 16 fichiers de 1 Mio) ; Linux et Windows **conçus sans être mesurés**, `prep-durable-plateforme` dès qu'une machine les exécute (`persist.sync = full` partout sauf dépassement publié de 200 ms pour 16 fichiers de 1 Mio) ; téléphones, consoles et web conçus |
| fins de ligne : l'écrivain écrit `\n` partout | le lecteur accepte `\r\n` (TOML le permet) ; `.gitattributes` force `eol=lf` (`project.create`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) : sans lui, `core.autocrlf` réécrirait chaque ligne et chaque fusion serait un conflit | sans objet : un jeu livré lit la forme cuite | `\n` | sans objet | `\n` | sans objet | sans objet | sans objet | — | macOS mesuré ; Windows conçu |
| longueur des chemins : les chemins de tranches restent courts (`<nom>.scene/objects/<xx>.toml`) | 260 caractères sans les chemins longs | sans objet | 4 096 octets, 255 par nom | sans objet | 1 024 octets, 255 par nom | sans objet | sans objet | sans objet | un chemin trop long pour le système est refusé à l'enregistrement, avec le chemin (`scene.path_too_long`) | conçu sans être mesuré hors macOS |
| casse des noms de fichiers : l'identité d'un document est dans son en-tête, jamais dans son chemin (§3.10) | NTFS l'ignore par défaut | sans objet | ext4 la respecte | selon le stockage | APFS l'ignore par défaut | sans objet | sans objet | sans objet | deux fichiers qui ne diffèrent que par la casse ou par la forme des accents sont signalés par l'index (`scene.document_path_case_clash`) | conçu |
| recherche vectorisée des blocs : `memchr::memmem`, qui choisit à l'exécution | SSE2 ou AVX2 (x86-64), NEON (ARM) | SSE2 ou AVX2 | SSE2 ou AVX2, NEON | NEON | NEON | NEON | SSE2 ou AVX2 | SIMD de 128 bits de WebAssembly s'il est là | le chemin scalaire de `memchr` | NEON mesuré (34,6 ms pour 10⁶ objets) ; x86-64 conçu |
| lecture de fichiers : une tâche de service déclarée bloquante en P1 | DirectStorage en P4 | l'interface du kit (P4) | io_uring en P4 | `pread` | Metal IO en P4 | Metal IO en P4 | l'interface du kit (P4) | la lecture du navigateur (P8b) | `pread` | P4 la remplace par l'interface de lecture unique (T-IO-8) |
| lecteur TOML 1.0 de contrôle : `tomllib` de Python 3.11 à 3.14, dans l'étape `toml-1-0` (`core-LT7`, DEC-189) | sur la CI | sans objet | sur la CI | sans objet | sur la CI | sans objet | sans objet | sans objet | l'étape échoue en le disant si la version manque | sur la CI ; pas un composant du moteur |

### 3.22 Troisième passe : cellules générées, écrans, pistes de son, effets, sauvegardes et rechargement (DEC-185 à DEC-206)

P1 prévoit le **format** et les fonctions pures dont P6, P6b, P3b et P7 auront besoin, pour qu'aucun
document ne se migre plus tard ; le code de ces chantiers y reste. Chaque ligne dit ce qu'elle coûte
éteinte (DEC-101).

#### 3.22.1 Les cellules d'un monde, générées ou cuites, et leurs écarts (T-MON-5, T-MON-7, T-MON-15, DEC-195, DEC-196)

- **L'empreinte de cellule.** Le contenu d'autorité d'une cellule (objets de jeu, physique statique,
  navigation) a une empreinte : le `ContentHash` de sa forme canonique cuite et de la version de sa
  génération. C'est le **niveau de départ** d'un écart, et la `version` de l'origine de lot
  `BatchOrigin::Cell` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.2), avec l'empreinte de l'écart.
- **Les identités stables des objets générés** : l'empreinte `(graine du monde, clé de cellule,
  règle, index)` par la fonction du socle (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, le seul générateur, à compteur), écrite dans un
  `StableId` ; un objet cuit garde l'identité de son document. Ni l'un ni l'autre ne dépend d'un
  ordre de chargement.
- **Le document d'écart** (`format = "t3dd.cell_delta.v1"`) : un en-tête `cell = "L3:12,-4,0"` (forme
  textuelle de `CellKey`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.1) et `base = "<empreinte de cellule>"` ; puis, comme les
  surcharges (§3.9), des changements de champ par `(cible StableId, composant, champ)` comme une surcharge, des retraits
  (`[[removed]] target = …`) et des objets ajoutés (avec leur propre identité). Il se lit, se garde,
  se réécrit, se compare et se fusionne comme une scène dès P1 (§3.19) ; un écart dont la `base`
  n'est plus l'empreinte courante de la cellule est **gardé, jamais appliqué**, et dit
  (`scene.cell_delta_base_changed`) : sa migration déclarée est à P4 et P6 (T-MON-15).
- **La projection d'une cellule, une fonction pure** : `project_cell(source, delta) -> CreationBatch`
  rend, pour une même source canonique et un même écart, **le même lot octet pour octet** (mêmes
  groupes, même ordre, références internes en rangs du lot, aucun handle choisi hors de
  l'application) : c'est ce que demande l'origine `Cell`, rejouée par le retour en arrière. Elle
  tourne hors du pas (une tâche de fond du service de cellules de P6).
- **Le nœud S4 n'est pas le chemin des cellules.** Une cellule entre par l'événement daté de
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et l'origine `Cell`, au nœud 1, coupée par des comptes ; la limite « un chargement par
  S4 fait monter le plancher » (§3.11, §3.12, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17.2) **tombe pour ce cas** et reste pour les
  chargements de scène et l'édition en direct.
- **Coût éteint** : sans monde ouvert, aucune cellule ; le format `cell_delta` est un lecteur de plus
  dans `format::syntax`, appelé seulement pour ce format.

Tests : `cell_delta_round_trips`, `cell_delta_base_mismatch_kept` (L1) ; `cell_projection_is_pure`
(L4 : la même cellule projetée deux fois, à 1 et à N workers, donne les mêmes octets et la même
empreinte du lot).

#### 3.22.2 Un écran d'interface est un document (T-UI-9, DEC-192)

- Un écran est un document de scène (clé d'en-tête réservée `purpose = "ui_screen"`, gardée par un
  lecteur qui ne la connaît pas), dont chaque élément a une
  **identité stable** : le **chemin stable** d'un élément, celui des commandes `ui.*`
  (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.18), est la suite des identités de la racine de l'écran à lui
  (`<écran>/<id>/<id>`), qui ne change ni quand on réordonne les frères ni quand on renomme.
- **Jamais de chaîne en dur** : un texte montré au joueur est un champ du genre de réflexion
  `text_key` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14, troisième passe), dont la valeur est une **clé de texte**
  (`"menu.start"`) que la localisation résout (P3b, P4, Fluent) ; une chaîne littérale dans un champ
  `text_key` est refusée à l'ouverture (`scene.literal_text_refused`, avec la ligne), gardée telle
  quelle et non projetée.
- Projeter un écran donne un `CreationBatch` (l'arbre par le lien ordonné de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.3) ; le
  fermer, une destruction de sa racine.
- **Coût éteint** : sans module `ui`, aucun écran ; le genre `text_key` n'est vérifié que sur les
  champs qui le portent.

Tests : `ui_screen_literal_text_refused`, `ui_element_path_stable_after_reorder` (L2).

#### 3.22.3 La piste « son » (T-AUD-4, T-FILM-3)

Une piste de son est une piste de §3.20 comme les autres : **cible** (l'objet qui porte l'émetteur),
**propriété** (`component = "audio.emitter@1"`, `field = "event"` ou un champ continu comme
`gain_db`), **courbe**. Pour un déclenchement, la courbe est de genre `event` : des clés discrètes
`{ t = <ticks>, v = { event = "weapon.rifle.fire" } }`, chacune jouée à son tick ; le nom est un
**événement sonore nommé** (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16), jamais un chemin (`scene.asset_path_refused`
s'applique). Le temps est en ticks d'une `Rate`, un `RationalTime` (§3.20), pour que l'audio le
place à l'échantillon. P1 lit, garde, fusionne et compare ; l'évaluation est à P6b et P6e. Test
`sound_track_event_curve_round_trips` (L1).

#### 3.22.4 Un effet visuel se sauve par sa graine (T-EFX-2)

Un effet est une entité (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.5) : son composant `effects.instance` (type par `AssetRef`,
graine, pas de naissance) est `saved` ; **l'état des particules ne l'est jamais** (il n'existe pas
dans le monde). Un effet à état (une grille de fumée) se sauve par un **repère facultatif** : un champ
`saved` que P6b définit, qui désigne un état réduit, jamais les particules. Test
`effect_instance_round_trips_seed` (L1, avec un type d'effet de test).

#### 3.22.5 Le même pas de migration pour le fichier et le rechargement (T-JEU-5, DEC-203)

- Le pas de migration de §3.5 a **deux entrées et une seule logique** : un fichier lu, ou l'état d'un
  monde **sérialisé en mémoire** (`SourceTree::from_world_saved(world, types)`, le mode « sérialiser
  en mémoire »), par le même écrivain canonique, sans fichier. Le rechargeur de P7 s'en sert quand la
  disposition d'un type change (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.22.6) : c'est **ce pas de migration** que relit le crochet
  `ServiceHook::CodeSwap` du lot de service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.17, point 5) ; il appartient à ce design,
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ne fait que l'appeler entre deux pas.
- **Les champs `saved` sont la seule frontière de l'état rechargé** : ce qui n'est pas `saved` se
  recalcule (rôle `derived`) ou repart de son défaut (rôle `runtime`).
- Test `migration_same_from_file_and_memory` (L6 : un monde de 10⁴ entités sauvé en fichier puis
  relu, et sérialisé en mémoire puis relu, à travers une migration de test : mêmes empreintes).
- **Coût éteint** : une fonction ; un jeu livré sans rechargeur ne l'appelle que pour ses
  sauvegardes.

#### 3.22.6 La sauvegarde de partie, seconde classe de document (T-JEU-17, T-JEU-18, DEC-137)

- **Format** : `format = "t3dd.save.v1"`, la même forme canonique que les scènes (TOML 1.0 à
  l'écriture, §3.4), restreinte aux **champs `saved`** de l'autorité ; un monde ouvert y range ses
  écarts de cellule (§3.22.1). Le serveur écrit le même format (DEC-137).
- **La photo, seule sur le chemin de l'image** : à la frontière de la piste d'autorité (nœud 1,
  `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), la copie des champs `saved` (copies de blocs des colonnes qui en portent) dans une
  réserve à capacité gardée, sous `scene.save_game.photo_budget_fraction` du pas nominal ; au-delà,
  la photo est prise entière quand même (une sauvegarde doit être d'un seul pas) et le dépassement est
  dit (`scene.save_game_photo_over_budget`). **L'écriture** se fait par une **tâche bloquante de la
  famille de service** (`005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` §3.24, point 3 : la bande de fond, sans risque pour l'image),
  par l'écriture atomique de `persist` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1, `PersistCtx::replace_files`) : c'est la
  seconde classe de document de `persist`, à côté des scènes.
- **Migrations de sauvegarde** : les mêmes fonctions Rust déclarées par type et par version que pour
  les scènes (§3.5) ; chacune testée sur un **fichier d'or par version publiée**
  (`tests/golden/save/<version>/`) ; une sauvegarde plus récente que le jeu est refusée avec un
  message clair (`scene.save_newer_than_game`, versions nommées) ; une sauvegarde migrée n'est
  réécrite qu'à la sauvegarde suivante.
- **Ce qui reste à P7** : les emplacements, les commandes `save.*` (domaine du module `save`, pris par
  défaut, `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2), l'interface de stockage par plateforme (T-JEU-19) ; à P6 : la sauvegarde par
  écarts de région.
- **Coût éteint** : sans module `save`, aucune photo n'est prise ; la réserve n'est allouée qu'à la
  première sauvegarde.

Tests : `save_photo_is_one_step` (L6 : des écritures au pas suivant n'entrent pas dans la
sauvegarde), `save_written_atomically` (L6, point d'échec de test de `persist`),
`save_golden_files_open_current`, `save_newer_than_game_refused` (L1) ; banc `prep-sauvegarde-fond`
(P7 ; dès P1, `bench/scene-document` mesure la photo à 10⁴ et 10⁶ entités).

#### 3.22.7 Ce que l'éditeur demande au document (DEC-207 à DEC-210)

Ces demandes sont des inférences ; ne sont gardées ici que celles qui servent de point
d'accroche dès P1 (P3b et P8 écrivent l'éditeur) :

| Point d'accroche | Ce que P1 offre | Coût éteint | Test (lot) |
|------------------|-----------------|-------------|------------|
| l'état d'un champ pour l'inspecteur, pour N objets en un appel | `scene.object.field_state {document, objects, fields?}` (`observe`) : pour chaque champ, `own` (valeur posée sur l'objet), `inherited` (venue de l'instance ou de la variante, §3.9), `overridden` (une surcharge la remplace) ou `mixed` (les N objets ne s'accordent pas, sur la valeur ou sur l'état) ; lu dans le document et son index, sans relire la source entière ; au plus `scene.field_state.max_objects` objets par appel | une commande | `field_state_reports_mixed` (L7) |
| « appliquer » et « rétablir » ont toujours une cible | `scene.override.apply {instance, target, level, type?, field?}` pousse une surcharge vers un **niveau nommé** de la composition (`level` : le document source de l'instance, ou une variante nommée), obligatoire ; `scene.override.remove` (rétablir) demande `target` (la chaîne d'identités, §3.9) **ou** `all: true` dit en toutes lettres ; sans l'un ni l'autre, refus (`scene.target_required`), jamais un niveau ni un ensemble deviné | rien | `override_apply_requires_level`, `override_remove_requires_target` (L7) |
| l'empreinte et la vignette d'un document | l'empreinte de contenu (§3.18) et une **vignette** facultative par `AssetRef` (clé d'en-tête réservée `thumbnail`, gardée par un lecteur qui ne la connaît pas) vivent dans le document ou dans l'index des documents (§3.10), jamais dans un fichier à part ; la vignette elle-même est un asset (P4) | une clé | `thumbnail_key_round_trips` (L1) |
| présence et sélection jamais dans un document | la sélection, les caméras des autres et la présence sont un état de l'éditeur (P3b, P8), classe `control` ; aucun champ ni aucune clé de document ne les porte ; les identités stables servent de clés à la sélection | rien | `selection_never_written` (L6 : une sélection posée, un enregistrement, le fichier identique) |
| les données lourdes de pinceau hors du texte | un geste de pinceau de terrain ou de végétation écrit des **tuiles** dans un fichier binaire à part, désigné par `AssetRef` depuis le document ; le texte du document ne porte que la référence et l'empreinte (T-DOC-7, §3.17) ; l'annulation par différences par tuile est à `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.18 | rien | `heavy_inline_refused_at_save` (L6 : un tableau inline au-delà de `scene.inline_array.max_values` refusé, nommé ; la même donnée par `AssetRef` enregistrée) |
| « Jouer » part d'un instantané (DEC-207) | `scene.snapshot.write {document, target}` (`persist`, dans `.t3dd/local/play/`, jamais à côté du document) écrit la forme canonique de l'état **en mémoire**, éditions non enregistrées comprises ; le processus de jeu enfant l'ouvre en lecture ; **l'état du jeu n'entre jamais dans la scène** : rien ne revient du processus enfant vers le document | une commande | `play_snapshot_is_current_state` (L6) |

Les structures persistantes `rpds` et `imbl` sont sous MPL-2.0, donc refusées
(DEC-061) ; P1 n'en a pas besoin : l'historique garde des pas, l'arbre de source se copie ; si un
chantier en a besoin, il l'écrit lui-même.

**Précision A28.6.** **La sérialisation** (§3.13 étape 3) : `SaveSerializer::serialize(copie, SaveLimits)` vérifie d'abord chaque composant de chaque objet par une marche de la réflexion (`ValueVisitor`) et refuse le premier tableau plus long que `scene.inline_array.max_values`, avec le type et le champ du haut du composant (`SaveError::HeavyInline`, code `scene.heavy_inline_refused`, déclaré dans `save::codes::ALL`) ; puis l'écrivain des documents écrit le texte canonique dans un tampon gardé. Essai `heavy_inline_refused_at_save` (à la borne : écrit ; au-delà : refusé, nommé)

#### 3.22.8 Lire et écrire par l'interface de stockage (DEC-215, T-WEB-5, les deux chemins de l'export web)

La scène **ne touche jamais un fichier elle-même**. Au chemin 1 de l'export web (Trillion3D, logique
de jeu en WebAssembly), ce que le module de jeu lit ou sauve passe par le stockage de Trillion3D,
derrière `StorageBackend` ; au chemin 2 (notre moteur dans le navigateur, P8b), par `WebStorage` ;
en natif, par `NativeFiles`. Partout, l'ouverture (§3.12 : lire les tranches), l'enregistrement (§3.13 :
temporaires, remplacement, réserve de copies), les écarts de cellule, les sauvegardes de partie et
l'instantané de « Jouer » passent par `StorageBackend` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7), par des chemins
logiques (`project`, `local`, `backup`) ; la lecture de §3.12, déjà en tâches de fond, attend la fin de
la lecture du backend au lieu d'appeler `std::fs`. La promesse de l'enregistrement (ancienne ou
nouvelle version, jamais un fichier coupé) et `persist.sync` ne changent pas : c'est le backend qui les
tient, plateforme par plateforme (§3.21). Ce qui reste hors de l'interface : l'outil `t3dd` et son
pilote de fusion, qui ne partent jamais dans un navigateur. **Coût pour un jeu natif : rien**
(`NativeFiles` fait ce que fait P1 aujourd'hui). Test `scene_round_trip_on_memory_storage` (L6 : ouvrir,
éditer, enregistrer, rouvrir sur `MemoryStorage`, même empreinte que sur disque).

