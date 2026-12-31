# travail-en-equipe — 2. Exigences, décisions, défauts, existant, propriétaires, fonctions attendues

Index : [005-travail-en-equipe-sommaire-et-validation.md](005-travail-en-equipe-sommaire-et-validation.md)

## 2.1 Exigences et réponses

Les exigences viennent de la demande du mainteneur, des
décisions de §2.2 et des fonctions attendues (§2.6). Chaque exigence a une réponse et une section.

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` le programmeur garde un dépôt git ordinaire, son terminal, ses branches | exigence du sujet | le projet reste un dossier git ; `team` n'écrit rien que git ne comprenne (§3.3) |
| `EX-2` l'artiste ne voit jamais git : trois boutons, des mots de tous les jours | exigence du sujet | §3.5 ; libellés sans « commit », « rebase », « merge » |
| `EX-3` toute action est une commande ; une IA s'en sert comme une personne | DEC-132, T-EDI-3 | §9 |
| `EX-4` fournisseur de versions interchangeable ; git d'abord, par son programme | DEC-145 | §3.2, §3.3 |
| `EX-5` état de chaque fichier ; état de chaque **objet** d'une scène | exigence du sujet | §3.4 |
| `EX-6` diff lisible : objets ajoutés, retirés, déplacés, renommés, champs avant et après | exigence du sujet | usage de `scene.diff` (P1) ; §3.4 |
| `EX-7` diff dans la vue 3D | — | §3.4 |
| `EX-8` « Enregistrer la version » distinct de « Enregistrer » | exigence du sujet | §3.5 |
| `EX-9` « Recevoir » sans perdre un geste non enregistré ; documents rechargés | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13 | §3.5 |
| `EX-10` savoir les conflits **avant** de recevoir | — | §3.5 (aperçu) |
| `EX-11` « Envoyer » refuse un projet invalide (conflit gardé, identité en double, référence pendante) | DEC-188 | §3.5, usage de `project.validate` |
| `EX-12` branches ; réserves ; groupes de changements (listes) | exigence du sujet | §3.6 |
| `EX-13` travail hors ligne ; rien ne se perd quand le serveur manque | exigence du sujet | §3.5, §3.6 |
| `EX-14` très gros projets : ne tirer que ses dossiers | grands studios | §3.7 |
| `EX-15` verrous sur les seuls fichiers lourds ; jamais sur du texte ; « verrou non pris en charge » dit clairement | DEC-145 | §3.8 |
| `EX-16` écran des conflits : base, la mienne, la leur, aperçu dans la vue, un clic | DEC-143, DEC-188 | §3.9 |
| `EX-17` historique d'un objet : qui, quand, pourquoi, quel champ | exigence du sujet | §3.10 |
| `EX-18` revue : diff en commentaire, images des scènes changées, mêmes contrôles qu'à l'envoi | exigence du sujet | §3.11 |
| `EX-19` session en direct : un hôte ordonne, peut refuser avec raison | DEC-208, T-EDI-12 | §3.13, §3.15 |
| `EX-20` dernier arrivé gagne champ par champ ; aucun verrou de région | DEC-208, T-NON-54 | §3.16, §3.17 |
| `EX-21` présence (caméra, sélection) visible, jamais bloquante, jamais écrite dans un document | DEC-208, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.7 | §3.19 |
| `EX-22` reprise après coupure par le journal | T-EDI-12 | §3.22 |
| `EX-23` chacun défait ses propres pas, jamais ceux d'un autre | T-EDI-14 | §3.20 |
| `EX-24` la session finit dans git : une version ordinaire, co-auteurs nommés | DEC-145 | §3.21 |
| `EX-25` une session hébergée par l'éditeur d'un membre, ou sans fenêtre | exigence du sujet | §3.14 |
| `EX-26` sécurité : un hôte exposé est une surface d'attaque ; authentification et chiffrement | exigence du sujet | §3.23 |
| `EX-27` un agent d'IA est un membre comme un autre, soumis à ses droits | T-EDI-20 | §3.24 |
| `EX-28` brevets d'édition collaborative lus avant le code concerné | DEC-208, T-NON-55 | §3.20 ; Q-1 |
| `EX-29` chaque fonction est un module au choix ; non choisi, absent ; éteint, rien | DEC-101 | §3.1 |
| `EX-30` documentation d'usage en anglais : « Working in a team » | exigence du sujet | lot `travail-en-equipe-documentation` |
| `EX-31` un seul fournisseur de versions et un seul code qui lance git : celui de P1 | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`VersionProvider`, `GitProgram`) | §3.2 |
| `EX-32` diff et fusion des graphes de l'éditeur, nœuds changés surlignés | exigence du sujet | §3.4.1 |
| `EX-33` relire le travail d'un autre dans l'éditeur | exigence du sujet | §3.11.1 |
| `EX-34` très gros projet : clonage, mise à jour, état et verrous dans leur budget (à fixer par la mesure) ; relais de site | grands studios | §3.3, §3.7, §3.7.1, §3.8 ; `bench/equipe-tres-gros-projet` |
| `EX-35` présence des membres sur la carte réduite du monde ouvert | `R-MO-12` de 372 | §3.19 |

## 2.2 Décisions du mainteneur

| Décision | Ce qu'elle impose ici |
|----------|-----------------------|
| DEC-088 | le travail à plusieurs sur un projet versionné est dans P8 |
| DEC-143 | fusion par champ en P1 ; **l'écran des vrais conflits en P8** : ici (§3.9) |
| DEC-145 | git par son programme, derrière une interface de fournisseur ; LFS verrouillable ; texte jamais verrouillé ; session en P8 |
| DEC-188 | un conflit reste dans le fichier, valide ; `project.validate` le refuse |
| DEC-208 | hôte qui ordonne ; dernier arrivé gagne par champ ; présence non bloquante ; aucun verrou de région ; CRDT pour le texte long seulement si un banc le justifie ; le conseil lit les brevets d'édition collaborative |
| DEC-210 | pas d'éditeur dans le navigateur ; assistant d'IA en lecture seule par défaut |
| DEC-355 | cette spec passe avant les sujets de P10 |

## 2.3 Nos risques `EQP-R1` à `EQP-R16`

Nos risques, chacun avec sa réponse.

| Risque | Ce qui le cause | Notre réponse | Vérification |
|--------|---------|---------|--------------|
| `EQP-R1` deux histoires | une session à part de l'outil de versions, à persister à la main | la session part d'une version de base et finit en version (§3.21) | `session_end_creates_one_version_with_coauthors` |
| `EQP-R2` perte au plantage | quitter sans persister perd le travail | journal écrit au fil de l'eau chez l'hôte et chez chaque membre (§3.22) | `host_crash_resumes_without_loss` |
| `EQP-R3` assets à l'enregistrement | les autres voient une matière après l'enregistrement | tout pas d'annulation de tout document passe dès qu'il est appliqué (§3.15) | `material_edit_visible_before_save` |
| `EQP-R4` verrous de session | asset enregistré et sélection glissée verrouillés | aucun verrou ; valeur locale en attente protégée (§3.16) | `two_members_same_object_disjoint_fields_both_kept` |
| `EQP-R5` conflit découvert trop tard | on reçoit, puis on voit les conflits | aperçu de réception sans toucher un fichier (§3.5) | `receive_preview_touches_no_file` |
| `EQP-R6` fournisseur git incomplet | fonctions partielles selon le fournisseur | groupes, réserves, verrous, espace partiel sur git (§3.6 à §3.8) | parité `team.*` sur git |
| `EQP-R7` binaire sans diff | un paquet ne se compare pas | documents texte du moteur, diff sémantique, diff dans la vue (§3.4) | `overlay_matches_scene_diff` |
| `EQP-R8` même contenu exigé pour entrer | chaque poste doit avoir le même projet | l'entrée vérifie la version de base ; sinon elle propose de la recevoir ou de mettre ses changements en réserve (§3.18) | `join_with_divergent_tree_offers_shelf` |
| `EQP-R9` listes non suivies fragiles | une liste est un mode qui peut tomber | un groupe est une donnée locale de l'état, pas un mode (§3.6) | `groups_survive_restart` |
| `EQP-R10` noms de fichiers codés | des noms de fichiers codés sont illisibles ; l'éditeur doit traduire | nos fichiers ont des noms lisibles ; le diff donne des chemins lisibles (P1) | revue |
| `EQP-R11` envoi partiel qui laisse des références pendantes | un fichier par objet envoyé seul | `project.validate` sur l'ensemble envoyé, références comprises (§3.5) | `partial_send_with_dangling_ref_refused` |
| `EQP-R12` contrôles d'envoi dans un outil à part, configuration difficile | un outil de plus à installer et à régler | les contrôles sont des commandes ; la même commande tourne dans l'éditeur, au terminal et en CI (§3.11) | `review_checks_same_in_editor_and_ci` |
| `EQP-R13` lecture du séquenceur non exacte entre postes | lecture différente d'un poste à l'autre | suivre un membre partage un instant en ticks entiers ; même évaluation (T-EDI-15) (§3.19) | `follow_member_same_tick` |
| `EQP-R14` filtres de classes à régler | liste d'exclusion à tenir à la main | tout passe ; les données lourdes par empreinte, en fond (§3.18) | `terrain_brush_reaches_members` |
| `EQP-R15` sécurité d'un hôte | réseau local ou VPN supposé | QUIC, empreinte de certificat, jeton par membre, rôles (§3.23) | `join_without_token_refused` |
| `EQP-R16` coût au repos | veille active quand rien ne change | rien au repos : ni processus, ni octet (D16) | `team_idle_spawns_no_process`, `session_idle_sends_nothing` |

## 2.4 Ce qui existe déjà et que ce design réutilise

| Ce qui existe | Où | Usage ici |
|---------------|----|-----------|
| fusion à trois voies par champ, `[[merge_conflict]]`, `scene.conflict.list`, `scene.conflict.set`, pilote `t3dd merge-driver`, repli sur `git merge-file` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19 (P1, `scene-L10`) | réception, branches, réserves, fin de session, écran des conflits |
| `scene.diff` (entrées typées, chemins lisibles, formes `entries` et `text`) | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19, §9 | panneau « Changements », vue 3D, historique, revue |
| `scene.validate`, `project.validate` | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §9 ; `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.2 | avant l'envoi, en revue |
| `file::merge3` des réglages | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` L3 | fusion des réglages partagés |
| `project.vcs.generate`, `project.vcs.status` ; `project.vcs.program`, `project.vcs.lfs_patterns`, `project.vcs.ignore_patterns` | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §9, réglages | programme lancé, motifs des fichiers lourds verrouillables |
| empreinte de contenu d'un document | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18 | contrôle de convergence d'une session |
| identités de 128 bits tirées avec une graine de session | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8 | aucun conflit d'identité entre membres |
| `Author` posé par la porte ; origine `peer` réservée ; `command.refused_by_host` | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (T-EDI-3, T-EDI-12) | auteur de chaque pas reçu ; refus de l'hôte |
| `history.*`, un historique par document ; `history.undo {author}` bloqué | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9 | annulation en session (§3.20) |
| écriture sûre `persist`, réserve de copies | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 | journal de session, réserves, `team.change.restore` |
| `asset.move`, fichier d'identité, surveillance des fichiers | P4 `018` §3.9, `011` | identité des assets ; fichiers changés vus sans balayage |
| `NetTransport` (QUIC, WebTransport, WebSocket), empreinte de certificat, admission, code de partie du réseau local, simulateur de conditions | 028 §3.4 à §3.8.1 | transport de la session ; banc |
| instantané de « Jouer » | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.22.7 (DEC-207) | chaque membre joue chez lui, la session continue |
| rendu sans fenêtre de l'outil `t3dd` | P2, P3 (rendu hors écran) ; P9 (serveur sans fenêtre) | images de revue ; hôte sans fenêtre |

## 2.5 Qui possède quoi

| Sujet | Propriétaire | Ici |
|-------|--------------|-----|
| algorithme de fusion, pilote de git, diff, conflits gardés dans le fichier | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (P1) | usage seulement |
| fusion des réglages | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (P1) | usage seulement |
| préparation git du projet (`.gitignore`, `.gitattributes`, LFS, pilote) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `t3dd_project` (P1) | usage seulement |
| identité d'asset, déplacement, cache de cuisson d'équipe | P4 `018` | usage seulement |
| transport, chiffrement, admission | 028 | usage seulement |
| panneau des conflits des **fichiers de réglages** | `editeur-reglages` L6 (P3) | lien depuis l'écran des conflits ; aucun doublon |
| trait `VersionProvider`, `GitProgram` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `t3dd_project` (P1) | **étendu** ici (§3.2) ; précision écrite dans `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` par le premier lot |
| carte réduite du monde ouvert | 372 | ce design fournit les données de présence (`R-MO-12`) |
| état, versions, échanges, branches, réserves, groupes, espace partiel, verrous, écran des conflits, historique d'un objet, revue | **ce design** | §3.1 à §3.12 |
| session d'édition en direct, présence, journal, fin, reprise | **ce design** | §3.13 à §3.24 |
| documentation d'usage « Working in a team » | **ce design** | lot `travail-en-equipe-documentation` |

## 2.6 Les fonctions attendues, une par une

| Fonction attendue | Ici |
|-------------------|-----|
| fournisseurs de versions : git, Perforce, Subversion, Lore | git complet d'abord ; Perforce et Lore par le même trait de P1 (§3.2, Q-3) ; Subversion non prévu |
| diff et fusion des graphes de script | diff et fusion nœud par nœud dans l'éditeur de graphe même (§3.4.1) |
| relecture dans l'éditeur | relecture d'une réserve, d'une version ou d'une branche, sans changer de branche ; notes partagées (§3.11.1) |
| relais d'un site éloigné | relais LFS à nous ; verrous transmis à l'origine (§3.7.1) |
| icône d'état par asset | pastille par fichier **et par objet** (§3.4) |
| sortir un fichier (check-out) | inutile pour le texte ; verrou pour les fichiers lourds, demandé au premier geste selon réglage (§3.8) |
| ajouter, rendre, récupérer la dernière version | `team.version.create`, `team.change.restore`, `team.remote.import` |
| historique d'un asset | historique d'un **objet** et d'un **champ** (§3.10) |
| comparer à la version du dépôt | diff sémantique et diff dans la vue (§3.4) |
| listes de changements, listes non suivies | groupes de changements, hors ligne compris (§3.6) |
| réserves | réserves envoyables et partageables (§3.6) |
| validation des données avant l'envoi | `project.validate` dans « Envoyer » ; mêmes contrôles en CI (§3.5, §3.11) |
| essais préalables en CI | `team.review.export` pour la CI ; la CI reste celle du projet (§3.11) |
| état dans la vue 3D | surlignage des changés, des verrouillés, des membres (§3.4, §3.19) |
| un fichier par acteur | non : fusion par champ (P1) ; zones par `include` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) |
| Serveur, sessions | hôte dans un éditeur ou `t3dd` sans fenêtre (§3.14) |
| Niveau en direct, assets à l'enregistrement | **tout** en direct (§3.15) |
| Verrous automatiques | aucun ; valeur locale en attente protégée (§3.16) |
| Présence, avatars, aller au point de vue | présence, suivre un membre, aller à sa caméra (§3.19) ; casque : chemin écrit, bloqué sans casque (T-EDI-25, DEC-256) |
| Archive et restauration | `team.session.export`, `team.session.open {archive}` (§3.22) |
| Persister | fin en version ordinaire avec co-auteurs (§3.21) |
| Réplication de propriétés en temps réel | tout champ passe ; le rythme suit les gestes, borné par réglage (§3.15) |
| Lecture du séquenceur partagée | suivre l'instant d'un membre en ticks entiers (§3.19) |
| Filtres de classes | aucun filtre nécessaire ; données lourdes en fond (§3.18) |
| Mise en sourdine, historique éditable | rôle `viewer` ; retrait d'un membre ; défaire ses propres pas ; retirer l'activité d'un autre : non (brevets, Q-1) |
| reprise après plantage de l'éditeur | journal de session ; hors session, les copies de `persist` (P1) |
| distribution des binaires | hors sujet : le code du projet se compile ou se télécharge par la CI du projet ; cache de cuisson d'équipe (P4) |
