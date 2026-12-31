# travail-en-equipe — 4. API ; 5. Exécution ; 6. Mémoire ; 9. Commandes et réglages ; 10. Stack ; 12. Tests et bancs ; 13. Écarts et questions ; 14. Lots

Index : [005-travail-en-equipe-sommaire-et-validation.md](005-travail-en-equipe-sommaire-et-validation.md)

## 4. API publique

Les deux crates n'exposent que leurs commandes et leurs événements. Le fournisseur est le trait
`VersionProvider` de P1 (`t3dd_project`), étendu par ce design (§3.2) ; aucun second trait.
Aucun générique public ; aucun type d'une bibliothèque tierce dans une signature publique.

| Crate | Public | Pour qui |
|-------|--------|----------|
| `t3dd_project` (P1, étendu) | méthodes ajoutées à `VersionProvider` ; `ProviderKind`, `ProviderCapabilities`, `PathScope`, `LockQuery`, `MaintenancePlan` ; réalisations `GitProgram` (P1), `PerforceProgram`, `LoreProgram` | `t3dd_team`, l'outil `t3dd` |
| `t3dd_team` | `FileState`, `FileStates`, `ObjectChange`, `IncomingReport`, `LockInfo`, `VersionInfo`, `TeamError` ; la fonction d'inscription du module | `t3dd_team_session`, `t3dd_editor_tools`, `t3dd_cli` |
| `t3dd_team_session` | `SessionId`, `MemberId`, `MemberRole`, `SessionStep`, `PresenceState`, `SessionError` ; la fonction d'inscription du module | `t3dd_editor_tools`, `t3dd_cli` |

Les erreurs ont un code stable (`team.*`), une raison lisible, et la commande de suite quand il y en a
une (règle de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).

## 5. Modèle d'exécution

| Travail | Fil | Budget | Ce qui n'arrive jamais |
|---------|-----|--------|------------------------|
| appels du programme de versions | tâches de fond, famille `team_io` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16), au plus `team.io.max_parallel` à la fois | `team.git.timeout_ms` par appel | un appel sur le fil d'une image |
| diff par objet, aperçu de réception, index d'historique, rapport de revue | tâches de fond, un document par tâche | perd sa place devant une image ; reprend ensuite | un diff dans une image |
| réception et envoi réseau de la session | fil réseau de `t3dd_net` (028) | — | un appel bloquant sur le fil du monde |
| ordre des pas (hôte) | fil réseau ; numéro donné à l'arrivée | O(1) par pas | un verrou partagé avec le fil du monde |
| application des pas | fil du monde de l'éditeur, par lots | `team.session.apply_budget_us` par image ; le reste attend l'image suivante | une image qui attend le réseau |
| journal | tâche de fond ; durabilité par lots | `team.session.journal_flush_ms` | une écriture de disque dans une image |
| présence | fil réseau ; lue par l'éditeur à chaque image | aucun | un envoi sans changement |

## 6. Mémoire

| Donnée | Taille | Bornée par |
|--------|--------|------------|
| états des fichiers | une entrée par fichier changé, verrouillé ou en conflit ; rien pour un fichier propre | nombre de fichiers changés |
| changements par objet | une entrée par objet changé d'un document ouvert | `team.diff.max_document_bytes` par document |
| arène des pas reçus | réservée au départ de la session | `team.session.step_arena_bytes` ; un pas plus gros passe en morceaux |
| anneau de présence | une case par membre | `team.session.max_members` |
| suite du journal en mémoire | anneau | `team.session.journal_keep_steps` (le reste sur disque) |
| index d'historique | sur disque, `.t3dd/local/team/history/` ; une page en mémoire par requête | `team.history.page` |
| morceaux de fichiers lourds en vol | anneau | `team.session.chunks_in_flight` |

Test **C-2** : `session_apply_allocates_nothing` (10 000 pas appliqués, zéro allocation),
`presence_ring_allocates_nothing`.

## 9. Surface de commande

Toutes les commandes vivent dans le domaine `team`. Classes : `observe` (lit), `control` (agit sans
écrire de fichier du projet), `persist` (écrit des fichiers par `PersistCtx`), `edit` (pas
d'annulation), `external` (agit hors du projet : réseau, serveur distant). Les verbes sont ceux de la
liste fermée de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, sans ajout.

### 9.1 État et changements

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.info` | — | fournisseur, version du programme, branche, distante, capacités, espace partiel | `observe` | non | — |
| `team.status` | `paths?` | états des fichiers (§3.4) | `observe` | non | — |
| `team.change.list` | `group?`, `objects?` (bool), `limit?`, `after?` | fichiers changés, et objets changés si demandé | `observe` | non | — |
| `team.change.diff` | `path`, `against?` (`base` ou version), `format?` (`entries`, `text`) | entrées de `scene.diff` ; pour un fichier lourd : tailles, empreintes, vignettes | `observe` | non | — |
| `team.maintenance.run` | `tasks?` | tâches lancées, durée | `control` | non | — |
| `team.maintenance.enable` | `mode?` (`git`, `scalar`) | inscription auprès du planificateur du système | `external` | non | — |
| `team.maintenance.status` | — | tâches inscrites, dernier passage, filtres de Bloom présents | `observe` | non | — |
| `team.change.restore` | `paths` ou `objects`, `dry_run` | ce qui revient à la base | `persist` (fichiers) ou `edit` (objets) | **oui** : copies gardées (`keep_copies`) ; `undone_by = backup.restore` ou `history.undo` | `team.status_changed` |

### 9.2 Versions et échanges

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.version.create` | `message`, `paths?` ou `group?`, `coauthors?`, `dry_run` | identifiant de la version | `persist` | non | `team.version_created` |
| `team.version.list` | `path?`, `limit?`, `after?` | versions : identifiant, auteur, co-auteurs, date, message | `observe` | non | — |
| `team.version.get` | `version` | détail, fichiers touchés, diff sémantique en résumé | `observe` | non | — |
| `team.remote.diff` | `remote?` | aperçu de réception (§3.5) | `external` (lecture distante) | non | `team.incoming_changed` |
| `team.remote.import` | `remote?`, `mode?` (`merge`, `rebase`), `dry_run` | versions reçues, documents rechargés, conflits gardés | `external` | non (une réception se défait par une version de retour ; l'état d'avant reste dans le journal des références de git) | `team.remote_imported`, `team.conflicts_found` |
| `team.remote.export` | `remote?`, `dry_run` | versions envoyées, ou raison du refus | `external` | non | `team.remote_exported` |

### 9.3 Branches, réserves, groupes, espace

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.branch.list` | `remote?` | branches | `observe` | non | — |
| `team.branch.create` | `name`, `from?` | — | `persist` | non | `team.branch_changed` |
| `team.branch.open` | `name` | documents rechargés | `persist` | non | `team.branch_changed` |
| `team.branch.destroy` | `name`, `dry_run` | — | `persist` | **oui** : la tête reste dans le journal des références de git ; `undone_by = team.branch.create {from}` | `team.branch_changed` |
| `team.branch.merge` | `name`, `dry_run` | versions fusionnées, conflits gardés | `persist` | non | `team.conflicts_found` |
| `team.shelf.create` | `name`, `paths?` ou `group?`, `keep_changes?` | réserve | `persist` | non | `team.shelf_changed` |
| `team.shelf.list` | `remote?` (bool) | réserves, à soi et aux autres | `observe` | non | — |
| `team.shelf.restore` | `shelf` | fichiers remis, conflits gardés | `persist` | non | `team.status_changed` |
| `team.shelf.export` | `shelf`, `remote?` | — | `external` | non | — |
| `team.shelf.destroy` | `shelf`, `dry_run` | — | `persist` | **oui** : commit gardé dans le journal des références ; `undone_by = team.shelf.restore` tant qu'il y est | `team.shelf_changed` |
| `team.group.create`, `team.group.destroy` | `name` | — | `persist` (état local) | non | `team.status_changed` |
| `team.group.add`, `team.group.remove` | `group`, `paths` | — | `persist` (état local) | non | `team.status_changed` |
| `team.group.list` | — | groupes et fichiers | `observe` | non | — |
| `team.workspace.set` | `folders` (vide : tout) | — | `persist` | non | `team.status_changed` |
| `team.workspace.get` | — | dossiers de l'espace | `observe` | non | — |

### 9.4 Verrous

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.lock.add` | `paths` | verrous pris, ou détenteur | `external` | non | `team.lock_changed` |
| `team.lock.remove` | `paths`, `force?` (portée `admin`) | — | `external` | non | `team.lock_changed` |
| `team.lock.list` | `paths?`, `owner?` | verrous : chemin, détenteur, depuis | `observe` | non | — |

| `team.relay.run` | `bind?`, `origin` | relais en marche (outil `t3dd`, sans fenêtre) | `external` | non | — |
| `team.relay.stop` | — | — | `external` | non | — |
| `team.relay.status` | — | succès, octets servis, 90e centile, taille du cache | `observe` | non | — |
| `team.relay.set` | `url` (vide : aucun) | relais choisi par ce poste | `persist` (configuration locale de git) | non | — |

### 9.5 Conflits et historique

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.conflict.list` | `limit?`, `after?` | conflits du projet (§3.9) | `observe` | non | — |
| `team.conflict.set` | `path`, `pick` (`ours`, `theirs`) | fichier lourd choisi | `persist` | non (la version écartée reste dans git) | `team.status_changed` |
| `team.history.read` | `document`, `object`, `field?`, `limit?`, `after?` | versions qui ont touché l'objet, avec ses entrées de diff ; `partial` | `observe` | non | — |

### 9.6 Revue

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.review.export` | `base`, `head`, `format` (`markdown`, `json`), `images?`, `notes?`, `out` | chemin écrit ; comptes ; validation | `persist` (hors projet : le dossier `out`) | non | — |
| `team.review.open` | `shelf` ou `version` ou `branch`, `base?` | relecture ouverte ; liste des changements | `control` | non | `team.review_opened` |
| `team.review.step` | `next`, `previous` ou `entry` | entrée courante ; vue, inspecteur ou graphe cadrés | `control` | non | — |
| `team.review.close` | — | mémoire rendue | `control` | non | — |
| `team.review.note.add` | `entry`, `text` | note | `persist` (état local) | non | — |
| `team.review.note.list` | `review?` | notes, à soi et reçues | `observe` | non | — |
| `team.review.note.export` | `review`, `remote?` | référence envoyée | `external` | non | — |

### 9.7 Session

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.session.create` | `documents`, `headless?`, `bind?` | session, invitation du créateur | `external` | non | `team.session_started` |
| `team.invite.create` | `role`, `uses?`, `lifetime_s?` | code et lien (secret, jamais au journal en clair) | `control` | non | — |
| `team.session.open` | `invite` ou `archive` ou `journal` | session rejointe ou rouverte | `external` | non | `team.member_joined` |
| `team.session.close` | — | quitter (membre) ; l'hôte qui quitte sans finir garde son journal | `external` | non | `team.member_left` |
| `team.session.save` | `message`, `end_mode?` | version créée, ou branche | `persist` | non | `team.session_ended` |
| `team.session.info` | — | base, branche, hôte, membres, numéro courant, retard de chacun | `observe` | non | — |
| `team.session.list` | — | sessions annoncées sur le réseau local (028 §3.8.1) et sessions locales à reprendre | `observe` | non | — |
| `team.session.export` | `out` | archive écrite | `persist` (hors projet) | non | — |
| `team.member.list` | — | membres, rôles, couleurs, retard | `observe` | non | — |
| `team.member.set` | `member`, `role` (owner) | — | `control` | non | `team.member_changed` |
| `team.member.remove` | `member` (owner) | — | `control` | non | `team.member_left` |
| `team.activity.list` | `member?`, `document?`, `limit?`, `after?` | pas de la session : numéro, auteur, commande, objets, refus | `observe` | non | — |

### 9.8 Présence

| Commande | Arguments | Résultat | Classe | Destructrice ? | Événements |
|----------|-----------|----------|--------|:---:|------------|
| `team.presence.read` | `member?` | présence | `observe` | non | — |
| `team.presence.set` | `name?`, `color?` | — | `control` | non | `team.presence_changed` (borné) |
| `team.follow.enable` | `member` | — | `control` | non | — |
| `team.follow.disable` | — | — | `control` | non | — |

L'abonnement à `team.presence_changed` passe par `event.subscribe` (P1) : un agent suit la présence sans
appeler `read` en boucle.

### 9.9 Événements

| Sujet | Contenu | Quand |
|-------|---------|-------|
| `team.status_changed` | chemins dont l'état a changé | après un état relu qui diffère |
| `team.incoming_changed` | versions entrantes, vrais conflits | après un aperçu qui diffère |
| `team.version_created`, `team.remote_imported`, `team.remote_exported` | identifiants | à la fin de la commande |
| `team.conflicts_found` | documents, nombre | après une fusion qui garde des conflits |
| `team.lock_changed` | chemins, détenteurs | à chaque verrou vu pris ou rendu |
| `team.branch_changed`, `team.shelf_changed` | nom | à la fin de la commande |
| `team.session_started`, `team.session_ending`, `team.session_ended` | session, version | aux étapes de §3.21 |
| `team.member_joined`, `team.member_left`, `team.member_changed` | membre, rôle | à l'admission, au départ, au changement |
| `team.presence_changed` | membre, champs changés | au plus `team.presence.rate_hz` par membre |
| `team.session.diverged` | document, numéro | à une empreinte qui diffère (défaut) |
| `team.review_opened` | relecture, nombre d'entrées | à l'ouverture d'une relecture |

### 9.10 Domaine `team`

Le domaine `team` n'est pas réservé aujourd'hui. Le lot `travail-en-equipe-fournisseur` l'inscrit, en
précision du texte de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 sur sa branche (DEC-322) : domaine `team`, propriétaire le
module `team` ; `team.session`, `team.member`, `team.invite`, `team.presence`, `team.follow`,
`team.activity` cédés au module `team_session`. Il inscrit aussi les deux modules dans la table des
modules de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2, et le point d'entrée de processus `t3dd fsmonitor-hook` (§3.3) à côté de
`t3dd merge-driver` dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1. La conformité relit ces précisions.

### Réglages

Toutes les valeurs de comportement sont des réglages déclarés, avec défaut et raison (règle 4). Portée
`projet` : partagée par l'équipe, dans le dépôt. Portée `utilisateur` : propre à la personne.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `team.provider` | `git`, `perforce`, `lore`, `none` | `git` : DEC-145 | — | — | projet | rechargement | — |
| `team.git.min_version` | version | première version qui a `merge-tree --write-tree` ; lue à l'exécution, jamais supposée | — | — | moteur | immédiat | — |
| `team.git.timeout_ms` | entier | 30 000 : un `fetch` lent sur un réseau d'équipe ; à mesurer (`bench/equipe-reception`) | 1 000 à 600 000 | ms | utilisateur | immédiat | — |
| `team.git.fsmonitor` | `auto`, `builtin`, `hook`, `watchman`, `off` | `auto` : intégré sous macOS et Windows, crochet `t3dd fsmonitor-hook` sous Linux (§3.3) | — | — | utilisateur | immédiat | — |
| `team.git.partial_clone` | booléen | faux : un petit projet n'en a pas besoin | — | — | projet | au prochain clonage | — |
| `team.io.max_parallel` | entier | 4 : à mesurer (`bench/equipe-etat`) | 1 à cœurs lus | processus | utilisateur | immédiat | — |
| `team.status.full_every_s` | entier | 300 : filet **seulement quand aucun moniteur ne répond** ; 0 sinon ; à mesurer | 0 (jamais) à 86 400 | s | utilisateur | immédiat | — |
| `team.diff.max_document_bytes` | entier | 64 Mio : au-delà, l'état par objet coûte plus qu'il ne sert ; à mesurer | 1 Mio à 4 Gio | octets | utilisateur | immédiat | — |
| `team.version.message_min_chars` | entier | 3 : un message vide n'aide personne | 0 à 200 | caractères | projet | immédiat | — |
| `team.receive.mode` | `merge`, `rebase` | `merge` : aucune réécriture des versions d'un artiste | — | — | projet | immédiat | — |
| `team.lock.on_edit` | `ask`, `auto`, `never` | `ask` : la personne choisit ; non contraignant | — | — | utilisateur | immédiat | — |
| `team.lock.path_ttl_s` | entier | 30 : un verrou vu il y a peu reste vrai ; à mesurer (`bench/equipe-tres-gros-projet`) | 1 à 3 600 | s | utilisateur | immédiat | — |
| `team.lock.full_refresh_s` | entier | 900 : la liste entière, en fond, par pages ; à mesurer | 60 à 86 400 | s | utilisateur | immédiat | — |
| `team.maintenance.mode` | `git`, `scalar` | `git` : présent partout ; `scalar` pour un très gros dépôt | — | — | utilisateur | immédiat | — |
| `team.relay.url` | adresse | vide : aucun relais | — | — | utilisateur | immédiat | — |
| `team.relay.cache_bytes` | entier | 200 Gio : un site de studio ; à mesurer | 1 Gio à disque lu | octets | machine du relais | immédiat | — |
| `team.relay.fallback_ms` | entier | 5 000 : retour à l'origine sans attendre longtemps | 100 à 120 000 | ms | utilisateur | immédiat | — |
| `team.review.max_bytes` | entier | 2 Gio : à mesurer | 64 Mio à mémoire lue | octets | utilisateur | immédiat | — |
| `team.history.page` | entier | 100 : une page de panneau | 1 à 10 000 | versions | utilisateur | immédiat | — |
| `team.review.max_images` | entier | 32 : un commentaire lisible | 0 à 1 000 | images | projet | immédiat | — |
| `team.review.image_size` | paire d'entiers | 640 × 360 : lisible dans un commentaire | 64 à 4 096 | pixels | projet | immédiat | — |
| `team.review.camera_margin` | nombre | 1,2 : l'objet et un peu d'air | 1 à 10 | facteur | projet | immédiat | — |
| `team.session.bind` | `local`, `public` | `local` : aucune exposition sans choix dit (§3.23) | — | — | utilisateur | à la création | — |
| `team.session.max_members` | entier | 32 : le plus grand cas du banc ; monte avec la machine (DEC-141) | 2 à 256 | membres | projet | à la création | — |
| `team.session.apply_budget_us` | entier | 1 000 : un dixième d'une image à 120 Hz ; à mesurer | 100 à 8 000 | µs | utilisateur | immédiat | — |
| `team.session.gesture_rate_hz` | entier | 60 : un geste fluide chez les autres ; à mesurer | 1 à 240 | Hz | projet | immédiat | — |
| `team.session.step_arena_bytes` | entier | 4 Mio : à mesurer | 64 Kio à 256 Mio | octets | utilisateur | à la création | — |
| `team.session.chunk_bytes` | entier | 1 Mio : à mesurer | 16 Kio à 64 Mio | octets | projet | à la création | — |
| `team.session.chunks_in_flight` | entier | 16 : à mesurer | 1 à 1 024 | morceaux | utilisateur | immédiat | — |
| `team.session.journal_flush_ms` | entier | 100 : au plus un dixième de seconde de gestes à rejouer après une panne ; à mesurer | 0 (chaque pas) à 10 000 | ms | projet | immédiat | — |
| `team.session.journal_keep_steps` | entier | 100 000 : à mesurer | 1 000 à 10⁸ | pas | utilisateur | immédiat | — |
| `team.session.check_interval_s` | entier | 30 : à mesurer | 0 (jamais) à 3 600 | s | projet | immédiat | — |
| `team.session.host_wait_s` | entier | 300 : un hôte relancé à la main | 10 à 86 400 | s | utilisateur | immédiat | — |
| `team.session.invite_lifetime_s` | entier | 86 400 : une journée de travail | 60 à 2 592 000 | s | projet | à la création | — |
| `team.session.end_mode` | `version`, `branch`, `save_only` | `version` : question Q-2 | — | — | projet | immédiat | — |
| `team.presence.rate_hz` | entier | 30 : à mesurer (`bench/equipe-session`) | 1 à 240 | Hz | projet | immédiat | — |

**Constantes gardées en dur.**

| Constante | Valeur | Raison |
|-----------|--------|--------|
| préfixe des réserves | `refs/t3dd/shelves/` | format : les autres postes doivent les retrouver |
| dossier de l'état local | `.t3dd/local/team/` | format : `project.vcs.ignore_patterns` l'exclut déjà (`.t3dd/`) |
| ligne de co-auteur | `Co-authored-by:` | convention de git et des forges |
| empreinte des fichiers lourds | `blake3` | même empreinte que le reste du moteur |

## 10. Stack et dépendances

| Besoin | Choix | Licence | État |
|--------|-------|---------|------|
| versions | programme `git` du système, programme `git lfs` | sans objet : programmes, pas des bibliothèques | DEC-145 |
| Perforce | programme `p4` du système | sans objet | plus tard (Q-3) |
| Lore | programme `lore` | sans objet (MIT s'il était lié) | après sa 1.0 |
| transport | `NetTransport` de 028 (`quinn`, `ring` dans le module `net`) | Apache-2.0, MIT, ISC | admis (DEC-360) |
| empreintes | `blake3` | Apache-2.0 ou CC0 | admis |
| sorties JSON de `git lfs` | `serde_json` | MIT ou Apache-2.0 | admis |

Aucune dépendance neuve. `gix` et `libgit2` sont écartés (§11 du sommaire).

## 12. Plan de tests et de mesures

### 12.1 Tests

| Test | Ce qu'il prouve | Lot |
|------|-----------------|-----|
| `team_state_is_plain_records` | D1 | fournisseur |
| `team_never_blocks_a_frame` | D3 : un `git` endormi 10 s, l'image continue | fournisseur |
| `team_idle_spawns_no_process` | D16 : 10 min sans changement, aucun processus | fournisseur |
| `status_matches_git_porcelain` | l'état rendu égale celui de git sur 200 cas tirés | fournisseur |
| `object_state_matches_scene_diff`, `overlay_matches_scene_diff` | l'état par objet et la vue suivent `scene.diff` | fournisseur, éditeur |
| `receive_preview_touches_no_file` | l'aperçu ne change ni arbre ni index (empreintes avant et après) | fournisseur |
| `receive_keeps_unsaved_edits` | un geste non enregistré survit à « Recevoir » | fournisseur |
| `receive_reloads_open_documents` | D10 | fournisseur |
| `partial_send_with_dangling_ref_refused` | `EQP-R11` | fournisseur |
| `version_message_has_coauthor_trailers` | lignes de co-auteurs | fournisseur |
| `shelf_roundtrip_between_two_clones` | une réserve envoyée se restaure chez un autre | branches-et-reserves |
| `groups_survive_restart` | `EQP-R9` | branches-et-reserves |
| `lock_text_refused`, `lock_unsupported_said_once`, `locked_file_read_only_in_editor` | §3.8 | verrous |
| `history_follows_object_through_rename`, `history_index_scales_with_workers` | §3.10 | historique |
| `review_checks_same_in_editor_and_ci`, `review_without_renderer_still_valid` | §3.11 | revue |
| `provider_is_the_p1_trait`, `git_version_read_once` | un seul trait, un seul code qui lance git (§3.2) | fournisseur |
| `fsmonitor_hook_answers_protocol_v2`, `no_full_scan_when_monitor_answers` | §3.3, Linux compris | fournisseur |
| `maintenance_writes_bloom_filters`, `history_uses_bloom_when_present` | §3.3, §3.10 | fournisseur, historique |
| `graph_diff_highlights_match_entries`, `graph_merge_disjoint_nodes_clean`, `graph_merge_dangling_link_refused_at_send` | §3.4.1 | graphes |
| `review_open_touches_no_file`, `review_step_frames_each_entry`, `review_notes_roundtrip_between_two_clones`, `review_closed_costs_nothing` | §3.11.1 | relecture |
| `lock_read_by_path_not_full_list`, `lock_full_refresh_emits_only_deltas` | §3.8 | verrous |
| `relay_serves_cached_object_once`, `relay_forwards_locks_untouched`, `relay_down_falls_back_to_origin` | §3.7.1 | relais |
| `minimap_presence_matches_presence_read` | `R-MO-12` de 372 | session-presence |
| `two_members_same_object_disjoint_fields_both_kept` | `EQP-R4` | session-hote |
| `pending_local_value_not_flickered` | §3.16 | session-hote |
| `refused_command_leaves_scene_intact` | T-EDI-12 | session-hote |
| `peers_converge_after_random_steps` | 32 membres, 10⁵ pas tirés, conditions de 028 : mêmes empreintes | session-hote |
| `session_apply_allocates_nothing`, `presence_ring_allocates_nothing` | C-2 | session-hote, session-presence |
| `session_idle_sends_nothing` | D16 : 0 octet en 60 s sans geste ni caméra qui bouge | session-presence |
| `presence_drops_stale_values`, `selection_never_written`, `follow_member_same_tick` | §3.19 | session-presence |
| `join_with_divergent_tree_offers_shelf`, `join_without_token_refused` | §3.18, §3.23 | session-hote |
| `material_edit_visible_before_save`, `terrain_brush_reaches_members`, `heavy_file_transfer_never_blocks_a_step` | `EQP-R3`, `EQP-R14`, D13 | session-hote |
| `session_end_creates_one_version_with_coauthors` | `EQP-R1` | session-fin-et-reprise |
| `member_reconnect_replays_tail`, `reconnect_after_trim_gets_snapshot`, `host_crash_resumes_without_loss`, `member_reopens_from_its_journal` | `EQP-R2` | session-fin-et-reprise |
| `game_crash_keeps_session` | D11 | session-fin-et-reprise |
| `undo_in_session_only_own_steps`, `undo_overtaken_fields_untouched` | T-EDI-14 | annulation-en-session |
| parité des commandes `team.*` (terminal, MCP, éditeur) | C-8 | chaque lot |
| couverture des réglages `team.*` | C-9 | chaque lot |

### 12.2 Bancs

Un banc à la fois, sur la machine de mesure ; chiffres publiés avec machine, commande et commit.

| Banc | Ce qu'il mesure | Cible ou règle |
|------|-----------------|----------------|
| `bench/equipe-etat` | durée de `team.status` sur un projet de 10⁵ fichiers, 1 fichier changé, à froid et à chaud, avec et sans moniteur ; espace partiel à 10 % | publiée ; la cible « à chaud sous une image à 120 Hz » est **à mesurer** ; elle fixe `team.io.max_parallel` ; avec Linux et son crochet |
| `bench/equipe-reception` | aperçu et réception de 1 000 versions distantes sur des scènes : durée, conflits, fusions fausses | conflits sur champs voisins = 0 ; fusions fausses = 0 (règle de P1) ; durée publiée |
| `bench/equipe-historique` | historique d'un objet sur 1 000 versions : index à froid, requête à chaud | publiée ; à chaud sous 100 ms **à mesurer** |
| `bench/equipe-tres-gros-projet` | un projet de synthèse de 10⁶ fichiers et ~500 Go de sources lourdes en LFS, 200 personnes simulées (processus de script sur une ou deux machines) : clonage complet, clonage partiel et espace partiel, mise à jour quotidienne (réception de 1 000 versions), état à froid et à chaud, lecture des verrous (par chemin et liste entière), avec et sans relais ; même projet par le fournisseur Perforce (`p4`, serveur de test), quand il existe (Q-3) ; variante « serveur d'objets lourds » de git 2.49 si une forge la sert | publiée ; état et verrous : budget à fixer par la mesure ; la taille des données peut dépasser la machine de mesure : le banc dit la taille qu'il a tenue (DEC-141) |
| `bench/equipe-session` (porte aussi le nom `prep-editeur-session-commune` de T-EDI-12) | 2, 8, 32 membres en processus séparés, en bouclage avec les profils de conditions de 028 (0, 20, 80 ms) et sur réseau local : latence visible d'un geste (du geste local à l'affichage chez tous, p50 et p99), CPU de l'hôte par pas, octets par changement de champ, entrée d'un membre sur une scène de 10⁴ et 10⁶ objets, octets au repos ; cas « texte long » contre une bibliothèque tierce hors dépôt (T-EDI-13) | p99 ≤ aller-retour + 1 image de l'éditeur, **à mesurer** ; 0 octet au repos ; publiée (§12.3) |

### 12.3 Mesure de la latence visible

Sur la machine de mesure, l'agent `mesures` lance deux de nos éditeurs sur la
scène de comparaison. Il mesure, par capture d'écran datée,
la latence visible d'un déplacement d'objet et d'un changement de matière. Règle : elle tient un
budget à fixer par la mesure ; la matière n'attend pas l'enregistrement (`EQP-R3`). Un chiffre non
reproductible ne se publie pas.

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

Aucun écart à un design validé. Deux précisions sont écrites par les lots, dans le texte des designs
concernés (DEC-322) : la réservation du domaine `team` dans `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 et l'inscription des
modules `team` et `team_session` dans `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 (§9.10).

### 13.2 Risques

| Risque | Réponse |
|--------|---------|
| une sortie de git change de forme | seules les formes stables sont lues (§3.3) ; version minimale lue au démarrage ; test `status_matches_git_porcelain` sur la version de la CI |
| une fusion propre mais fausse | elle est à P1 (`merge3_random_against_oracle`) ; `bench/equipe-reception` la recompte |
| un serveur sans verrous LFS | `team.lock_unsupported`, dit une fois (§3.8) |
| un hôte exposé sur internet | `bind = local` par défaut, QUIC, empreinte, jeton (§3.23) |
| une session longue fait un journal énorme | instantanés et suite bornée ; archive à la demande (§3.22) |
| brevets d'édition collaborative | voies hors revendication ; lecture du conseil avant l'annulation en session (Q-1) |
| Windows et Linux non mesurés | « conçus sans être mesurés » (§3.12) ; essais de CI sur ces systèmes |

### 13.3 Ce qui n'a pas pu être vérifié

- La version exacte de git qui apporte `merge-tree --write-tree` : lue à l'exécution.
- Les verrous de Lore.
- Les brevets US 10,171,581, US 10,325,014, US 12,038,897 (non relus).
- Les chiffres : aucun n'est encore mesuré ; chaque défaut marqué « à mesurer » se fixe au banc.

### 13.4 Questions pour le mainteneur

À poser par questionnaire (DEC-088). La recommandation est en premier.

| # | Question | Recommandation | Autres options | Tranché le 2026-12-19 (DEC-367) |
|---|----------|----------------|----------------|---|
| Q-1 | Le conseil en brevets lit-il US 10,063,603, US 10,171,581, US 10,325,014, US 12,038,897 avant le lot de l'annulation en session (DEC-208) ? | **Oui, et ce lot passe en dernier.** En attendant, `history.undo` en session ne défait que le dernier pas du document (§3.20). | coder tout de suite sur la voie « commande neuve sans transformation » ; renoncer à l'annulation de chacun | oui, le conseil lit les brevets ; ce lot passe en dernier |
| Q-2 | Fin de session par défaut : une version sur la branche de base ? | **Oui (`version`)**, comme décidé le 2026-11-18 ; `branch` reste un réglage pour les équipes qui relisent tout. | `branch` par défaut ; `save_only` par défaut | oui, `version` |
| Q-3 | Quels fournisseurs après git ? | **Perforce et Lore, derrière le même trait.** Perforce tout de suite (grands studios) ; Lore dès que Lore se dit stable. Subversion jamais. | Lore d'abord ; Perforce seul ; aucun autre pour l'instant | Perforce et Lore derrière le même trait ; Subversion jamais |
| Q-4 | Le module `team` est-il pris par défaut dans un projet qui a un dépôt ? | **Oui** : DEC-145 prépare déjà le dépôt d'office ; `team_session` reste au choix. | au choix comme `team_session` | oui |
| Q-5 | Les images de revue en CI demandent une carte graphique sur la machine de CI. Les garder ? | **Oui, en option** : sans carte, le rapport part sans images (§3.11). | les retirer ; les rendre sur le processeur seulement | oui, en option |

### 13.5 Ce que ce design demande aux autres specs

| Spec | Demande | Comment |
|------|---------|---------|
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`011-core-api-publique.md`) | `VersionProvider` étendu des méthodes de §3.2 (défauts `capability_missing`) ; le trait sert aussi l'hôte `editor` (marque `development`), jamais un hôte de jeu ; `GitProgram` reste le seul code qui lance git | précision écrite par le lot `travail-en-equipe-fournisseur` (DEC-322) |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | domaine `team` réservé, sous-domaines cédés à `team_session` ; point d'entrée `t3dd fsmonitor-hook` à côté de `t3dd merge-driver` (§3.12.1) | idem |
| specs qui écrivent un document de graphe (matière, logique, animation, son) | nœuds à identité stable, liens en champs, texte canonique des documents du moteur ; ou une règle de fusion déclarée au pilote de P1 | demande ; à écrire par chacune, pas ici (§3.4.1) |
| P4 `018` | partager le code HTTP et le stockage par empreinte du service `t3dd-cook-cache` avec le relais LFS (§3.7.1) | demande ; sans accord, le relais a son propre service |
| 372 (monde ouvert) | rien : la demande `R-MO-12` est prise ici (§3.19) ; la carte reste à 372 | — |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | modules `team` et `team_session` dans la table §3.2 | idem |
| P3 `009-editeur` | rien de neuf : panneaux faits des composants existants (DEC-265) | — |
| 028 | rien de neuf : `NetTransport`, admission, empreinte, code de partie | — |

## 14. Découpage en lots

Chaque lot commence par le nom court de la spec. Chaque lot écrit ses tests, sa documentation en anglais
dans `docs/help/en/`, et passe la relecture complète, la conformité et les contrôles. L'ordre suit les
dépendances ; le premier ne part qu'après la validation de ce design.

| Lot | Contenu | Fichiers | Dépend de |
|-----|---------|----------|-----------|
| `travail-en-equipe-fournisseur` | crate `t3dd_team`, module `team` ; `VersionProvider` et `GitProgram` de P1 étendus (pas de second trait) ; moniteur de fichiers et crochet `t3dd fsmonitor-hook` ; entretien du dépôt ; état, état par objet, changements, restauration, versions, aperçu, réception, envoi ; réglages `team.*` de ces sujets ; précisions de §9.10 | `crates/t3dd_team/**`, `crates/t3dd_project/src/vcs.rs` ; texte de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3, §3.12.1 et de `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2 et partie `011` | P1 `scene-L10`, `scene-L8`, `project.vcs.*` ; P4 `018` (identité) |
| `travail-en-equipe-branches-et-reserves` | branches, réserves partageables, groupes, espace partiel | `crates/t3dd_team/src/branch/**`, `src/shelf/**`, `src/group/**`, `src/workspace/**` | fournisseur |
| `travail-en-equipe-verrous` | verrous LFS, lecture seule, demande au premier geste | `crates/t3dd_team/src/lock/**` | fournisseur |
| `travail-en-equipe-historique` | index d'historique, `team.history.read` | `crates/t3dd_team/src/history/**` | fournisseur |
| `travail-en-equipe-revue` | `team.review.export`, images sans fenêtre, exemple de CI dans la doc | `crates/t3dd_team/src/review/**`, `docs/help/en/` | fournisseur ; rendu hors écran (P2, P3) |
| `travail-en-equipe-graphes` | diff et fusion des graphes, vue de comparaison dans le composant de graphe (§3.4.1) | `crates/t3dd_editor_tools/src/team/graph/**` | fournisseur ; specs des graphes (demande §13.5) |
| `travail-en-equipe-relecture` | relecture dans l'éditeur, notes partagées (§3.11.1) | `crates/t3dd_team/src/review/open/**`, `crates/t3dd_editor_tools/src/team/review/**` | fournisseur, graphes |
| `travail-en-equipe-relais` | relais LFS d'un site, verrous transmis (§3.7.1) | `crates/t3dd_team/src/relay/**` | verrous ; P4 `018` (demande §13.5) |
| `travail-en-equipe-editeur` | pastilles, « Changements », vue 3D, trois boutons, branches, réserves, verrous, conflits, historique | `crates/t3dd_editor_tools/src/team/**` | les cinq lots ci-dessus ; P3 `009-editeur` |
| `travail-en-equipe-session-hote` | crate `t3dd_team_session`, module `team_session`, hôte, flux ordonné, valeur en attente, refus, entrée, instantanés, fichiers lourds, sécurité | `crates/t3dd_team_session/**` | fournisseur ; 028 (`reseau-transport` et suivants) |
| `travail-en-equipe-session-presence` | présence, suivre, repères | `crates/t3dd_team_session/src/presence/**` | session-hote |
| `travail-en-equipe-session-fin-et-reprise` | fin en version, journal, reprise, archive, convergence | `crates/t3dd_team_session/src/journal/**`, `src/end/**` | session-hote |
| `travail-en-equipe-session-editeur` | panneaux de la session, de la présence, de l'activité | `crates/t3dd_editor_tools/src/team/session/**` | session-presence, session-fin-et-reprise |
| `travail-en-equipe-bancs` | `bench/equipe-tres-gros-projet`, `bench/equipe-etat`, `bench/equipe-reception`, `bench/equipe-historique`, `bench/equipe-session`, mesure de la latence visible (§12.3) | `bench/equipe-*/**` | les lots qu'ils mesurent ; serveur Perforce de test pour le très gros projet |
| `travail-en-equipe-documentation` | page « Working in a team » (solo, petite équipe, studio), en anglais | `docs/help/en/**` | éditeur, session-editeur |
| `travail-en-equipe-annulation-en-session` | annulation de chacun (§3.20) | `crates/t3dd_team_session/src/undo/**` | session-hote ; **Q-1** (lecture du conseil) |
| `travail-en-equipe-perforce` | `PerforceProgram` | `crates/t3dd_project/src/vcs/perforce/**` | fournisseur ; **Q-3** |
| `travail-en-equipe-lore` | `LoreProgram` | `crates/t3dd_project/src/vcs/lore/**` | fournisseur ; Lore dit stable ; **Q-3** |

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Avertir avant d'ajouter à une scène verrouillée** | demander avant de modifier un fichier protégé | oui | personne | oui | tout | spec 366 (issue 331) |

### Éditeur, préférences

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Avis d'état du chargement** | dire quand un contenu attend son téléchargement | oui | personne | oui | tout | spec 366 (issue 333) |

### Éditeur, contenus du projet

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Contrôle d'un envoi** | charger et contrôler les contenus d'un envoi | oui | projet | oui | tout | spec 366 (issue 334) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Autres personnes visibles pendant l'essai** | montrer les autres personnes de l'équipe | non | personne | oui | tout | spec 366 (issue 335) |

### Travail en équipe

**But (issue 337), à prouver par un essai** : Plusieurs personnes changent le même projet sans se gêner. Chacune choisit ce qu'elle voit et ce qu'elle bloque.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Outil de suivi** `project.vcs.prepare` | choisir l'outil, ou aucun | détecté | projet, personne | oui | montré dans l'éditeur ; le choix de l'outil manque (Git seulement) | spec 366 (issue 337) |
| **Compte et serveur** | choisir compte, adresse, port et espace de travail, sans mot de passe dans le projet | ceux du système | personne | oui | tout | spec 366 (issue 337) |
| **Fichier réservé à la modification** | réserver tout seul, demander ou ne rien faire | demander | personne | oui | tout | spec 366 (issue 337) |
| **Ajout automatique** | ajouter tout seul un fichier neuf | oui | personne | oui | tout | spec 366 (issue 337) |
| **Contenus réservés chargés au départ** | ouvrir au départ ce que la personne avait réservé | non | personne | oui | tout | (issue 337) |
| **Travail sans connexion** | garder une liste locale des changements hors connexion | non | projet | oui | tout | spec 366 (issue 337) |
| **Fichier neuf rendu** | supprimer un fichier neuf quand on le rend | non | projet | oui | tout | spec 366 (issue 337) |
| **Marque de contrôle dans l'envoi** | ajouter au texte la preuve du contrôle | oui | projet | oui | tout | (issue 337) |
| **Suivi exigé pour renommer un contenu traduit** | bloquer ce renommage sans suivi | non | projet | oui | tout | (issue 337) |
| **Collections envoyées d'office** | envoyer une collection partagée à son enregistrement | oui | personne | oui | tout | (issue 337) |
| **État au départ** | lire l'état des fichiers et des autres branches au départ | oui | personne | oui | tout | spec 366 (issue 337) |
| **Détail du journal de l'outil** | écrire tout ce que répond l'outil | non | personne | oui | tout | (issue 337) |
| **Marques dans la vue 3D** | colorer un objet réservé, ajouté ou en retard, et choisir l'opacité | éteintes | personne | oui | tout | spec 366 (issue 337) |
| **Colonnes du suivi** | choisir les colonnes des fichiers, branches, envois et verrous | livrées | personne | oui | tout | spec 366 (issue 337) |
| **Longueur de l'historique d'un fichier** | borner le nombre de versions lues | 50 | personne | oui | tout | spec 366 (issue 337) |
| **Champs de relecture récents** | garder les derniers numéros, auteurs et textes | gardés | personne | oui | tout | (issue 337) |
| **Travail à plusieurs en direct** | allumer la session partagée | éteint | projet | oui | tout | spec 366 (issue 337) |
| **Serveur et session** | choisir l'adresse, la session et le nom d'enregistrement | aucun | projet, personne | oui | tout | spec 366 (issue 337) |
| **Connexion toute seule** | rejoindre la session au départ et réessayer | non | personne | oui | tout | spec 366 (issue 337) |
| **Nom, couleur et étiquettes de la personne** | choisir comment les autres la voient | compte du système | personne | oui | tout | spec 366 (issue 337) |
| **Autres personnes visibles** | montrer les autres personnes dans la scène, et pendant le jeu | oui | personne | oui | tout | spec 366 (issue 337) |
| **Contenu partagé en lecture ou en envoi** | limiter une machine à recevoir, ou à envoyer | les deux | projet | oui | tout | (issue 337) |
| **Ce qui n'est pas partagé** | exclure des sortes, propriétés ou fichiers | rien | projet | oui | tout | (issue 337) |
| **Contrôle des fichiers pendant la session** | accepter, refuser ou ignorer un projet qui diffère | refuser | projet | oui | tout | spec 366 (issue 337) |
| **Fréquence des changements envoyés** | choisir le nombre d'envois par seconde et l'objet | 15 | projet | oui | tout | (issue 337) |
| **Rechargement demandé** | demander avant de recharger la scène changée ailleurs | oui | personne | oui | tout | (issue 337) |
| **Réglages partagés** | partager aussi les valeurs de débogage changées | non | projet | oui | tout | (issue 337) |
| **Accord avant de couper une personne** | demander avant de couper ou rétablir | oui | personne | oui | tout | (issue 337) |
| **Dossiers du serveur** | choisir dossiers de travail, d'archive et de partage | dossier de la personne | application | oui | tout | spec 366 (issue 337) |
| **Sessions gardées** | choisir le nombre de sessions et l'archivage à l'arrêt | 10 | application | oui | tout | spec 366 (issue 337) |
| **Personnes permises** | donner une clé aux personnes permises | toutes | application | oui | tout | spec 366 (issue 337) |
| **Délais du réseau de session** | choisir délais de réponse, d'abandon et d'attente | auto | projet | oui | tout | spec 366 (issue 337) |
| **Vue des sessions** | montrer sessions actives, archivées et format de l'heure | actives | personne | oui | tout | (issue 337) |
| **Sessions de reprise gardées** | choisir leur nombre et leur dossier | 5 | personne | oui | code présent selon l'issue ; tout le réglage : une seule copie de reprise | (issue 337) |
| **Essai dans un bac à sable** | changer le projet sans toucher aux vrais fichiers | éteint | personne | oui | tout | (issue 337) |
| **Dossiers du bac à sable** | choisir dossier, nom, import et export | dossier du projet | personne | oui | tout | (issue 337) |
| **Rythme de la session** | choisir la fréquence des échanges et la compensation du retard | auto | projet | oui | tout | (issue 337) |
| **Ménage à la déconnexion** | retirer les fichiers de session en partant | oui | personne | oui | tout | (issue 337) |
| **Versions différentes permises** | accepter une machine dont la version diffère | non | projet | oui | tout | (issue 337) |
| **Session sans fenêtre** | prendre part à la session depuis un programme sans fenêtre | non | projet | oui | tout | (issue 337) |
| **Suivi des versions, valeurs avancées** | choisir cadence, marques et contrôle | livrées | personne | oui | tout | spec 366 (issue 337) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Messages entre machines** | choisir adresses, secrets et partage de la liste | éteints | personne | non : lu au lancement | tout | spec 366 (issue 340) |
| **Session d'équipe au lancement** | choisir serveur, session, étiquettes et reprise | aucune | personne | non : lu au lancement | tout | spec 366 (issue 340) |
| **Suivi des versions au lancement** | donner compte et serveur, sans demander | ceux du projet | personne | non : lu au lancement | tout | spec 366 (issue 340) |

### Réseau et sécurité

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Messages entre machines d'une équipe** | allumer et choisir adresse, port et groupe | éteints | projet, personne | oui | tout | spec 366 (issue 353) |
| **Liaison chiffrée entre outils** | choisir clé, certificat et règles de connexion | chiffrée | projet, personne | oui | tout | spec 366 (issue 353) |

### Contenus préparés et jeu livré

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Gros contenus gardés à part** | laisser les gros fichiers sur un serveur | non | projet | oui | tout | spec 366 (issue 358) |
| **Ce qui est gardé à part** | choisir taille minimale, dossiers et contenus exclus | rien | projet | oui | tout | spec 366 (issue 358) |
| **Copie locale des gros contenus** | garder une copie à la lecture et à l'envoi | oui | personne | oui | tout | spec 366 (issue 358) |
| **Serveur absent** | choisir attente, essais, et envoi permis malgré un échec | réessayer | projet | oui | tout | spec 366 (issue 358) |

### Plateau virtuel, diffusion et pilotage

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Édition à plusieurs, valeurs avancées** | choisir délais, copie et contrôle | auto | projet, personne | oui | tout | spec 366 (issue 363) |
