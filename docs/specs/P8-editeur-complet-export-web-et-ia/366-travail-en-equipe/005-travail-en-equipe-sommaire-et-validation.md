# Design — Le travail en équipe : versions dans l'éditeur, verrous des fichiers lourds, conflits, historique d'un objet, revue, session d'édition en direct qui finit en version ordinaire

| | |
|---|---|
| **Chantier** | P8 (avant P10, DEC-355) |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | étude du 2026-11-18 (`001-…` à `003-…`, décisions du mainteneur) ; étude de recherche `004-etudes-recherche-travail-en-equipe.md` (2026-12-19, fonctions d'Unreal comprises) ; brief `docs/specs/P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/001-chantier-editeur.md` |
| **Crates concernées** | touchée : `t3dd_project` (trait `VersionProvider` et `GitProgram` de P1, étendus, aucun second trait) ; neuves : `t3dd_team` (module `team` : état, versions, verrous, historique, revue), `t3dd_team_session` (module `team_session` : hôte, membres, présence, journal) ; touchées : `t3dd_editor_tools` (panneaux, `src/team/`), `t3dd_cli` (sous-commandes) |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/` (§3.8 identités, §3.13 enregistrement, §3.18 empreinte, §3.19 fusion, diff, conflits, pilote) ; `001-socle-du-moteur-et-reglages/` (`project.vcs.*`, modules, `file::merge3` de `168-…`) ; `007-commandes-et-pilotage/` (porte unique, `Author`, origine `peer`, `command.refused_by_host`, `history.*`, liste des verbes §9.3) ; `P3-…/009-editeur/` (panneaux, composants, rechargement) ; `P4-…/018-registre-et-preparation-des-assets/` (identité d'asset, `asset.move`, surveillance, cache d'équipe) ; `P9-…/028-reseau/` (`NetTransport`, QUIC, empreintes de certificat, admission, simulateur de conditions) |

Sources de ce design, lues le 2026-12-19 : les études `001` à `004` en entier ; le brief de P8 ; les
décisions DEC-088, DEC-101, DEC-132, DEC-136, DEC-143, DEC-145, DEC-147, DEC-188, DEC-207 à DEC-210,
DEC-264, DEC-313, DEC-322, DEC-323, DEC-355 ; les règles `02` à `05` et `07` à `11` ; les techniques
T-EDI-1 à T-EDI-25, T-DOC-5, T-NON-52 à T-NON-55 ; les designs ci-dessus, aux sections citées. Rien
ne vient du source de l'app de référence : seuls les noms de ses dossiers et de ses en-têtes publics
ont été listés (étude `004` §2). « Unreal » nomme l'app de référence, le concurrent à battre, jamais un
modèle (DEC-323).

## Parties du document

Le texte de ce design est rangé en parties ; cet index garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-30 et réponses, décisions du mainteneur, défauts `EQP-F1` à `EQP-F16`, ce qui existe et que ce design réutilise, qui possède quoi, fonctions d'Unreal une par une |
| [007-architecture-versions-etat-verrous-et-revue.md](007-architecture-versions-etat-verrous-et-revue.md) | 3.1 à 3.12 : modules et crates, fournisseur de versions, git par son programme, état et changements, versions, réception et envoi, branches, réserves et groupes, espace partiel, verrous, conflits, historique d'un objet, revue, table des chemins |
| [008-architecture-session-en-direct.md](008-architecture-session-en-direct.md) | 3.13 à 3.24 : session en direct, hôte, flux ordonné, dernier écrit gagne par champ, entrée tardive, fichiers lourds, présence, annulation de chacun, fin en version, reprise, sécurité, rôles et agents |
| [009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) | 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Commandes, événements, réglages, constantes ; 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que ce design fait.** Il rend le travail à plusieurs simple et sans contrainte (demande du
mainteneur, étude `002` §1.1). Le programmeur garde un dépôt git ordinaire et son terminal. L'artiste
travaille avec trois boutons et ne voit jamais git. Toute action est une commande.

| Ce que ce design ajoute | Section |
|-------------------------|---------|
| le fournisseur de versions de P1 (`VersionProvider`), étendu ; git d'abord, par son programme ; moniteur de fichiers sur chaque système ; entretien du dépôt | §3.2, §3.3 |
| l'état de chaque fichier **et de chaque objet** ; le panneau « Changements » avec le diff sémantique ; le diff dans la vue 3D | §3.4 |
| « Enregistrer la version », « Recevoir », « Envoyer » ; l'aperçu de réception sans toucher un fichier | §3.5 |
| branches, réserves partageables, groupes de changements | §3.6 |
| le diff et la fusion des graphes (matière, logique, animation, son), nœuds changés surlignés | §3.4.1 |
| l'espace de travail partiel pour les très gros projets ; le relais des fichiers lourds d'un site éloigné | §3.7, §3.7.1 |
| les verrous des fichiers lourds, et eux seuls | §3.8 |
| l'écran des conflits (trois voies, aperçu dans la vue) | §3.9 |
| l'historique d'un objet et d'un champ | §3.10 |
| la revue : rapport de diff, images des scènes changées, contrôles avant l'envoi ; la relecture dans l'éditeur (vue 3D, inspecteur, graphes, notes) | §3.11, §3.11.1 |
| la session d'édition en direct, sa présence, sa fin en version ordinaire, sa reprise | §3.13 à §3.24 |

**Non-objectifs, et où ils sont traités.** Fusion par champ, pilote de git, diff sémantique, conflits
gardés dans le fichier : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19 (P1, DEC-143, DEC-188). Fusion des réglages : `file::merge3`
(P1). Préparation git d'un projet (`.gitignore`, `.gitattributes`, LFS, pilote) : `project.vcs.generate`
(P1, DEC-145). Identité d'asset, `asset.move`, cache de cuisson d'équipe : P4 (`018`). Transport,
chiffrement, admission : 028. Jeu à plusieurs joueurs : 028 ; une session d'édition n'est pas une partie.
Hébergement d'un serveur de versions : hors moteur (GitHub, GitLab, Perforce, Lore).

**En quoi ce système fait mieux qu'Unreal.** Unreal est le minimum (DEC-069).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **une seule histoire** : la session finit en version ordinaire avec ses co-auteurs ; rien à « persister » à la main ; Unreal sépare la session et l'outil de versions | `EQP-F1`, étude `004` §2.3 | `session_end_creates_one_version_with_coauthors` |
| **aucune perte au plantage** : le journal de la session est écrit au fil de l'eau ; un hôte ou un membre qui tombe reprend au pas près | `EQP-F2` | `host_crash_resumes_without_loss`, `member_reconnect_replays_tail` |
| **tout passe en direct**, matières, réglages et documents d'asset compris ; Unreal attend l'enregistrement pour la plupart des assets | `EQP-F3` | `bench/equipe-session` : latence visible de bout en bout, p50 et p99, à 2, 8 et 32 membres |
| **aucun verrou sur du texte** ; deux personnes écrivent deux champs d'un même objet en même temps ; Unreal verrouille l'asset enregistré et la sélection glissée | `EQP-F4` | `two_members_same_object_disjoint_fields_both_kept` |
| **zéro conflit sur deux champs voisins** à la réception (fusion de P1), et l'aperçu le dit **avant** de toucher un fichier | `EQP-F5` | `bench/equipe-reception` : conflits = 0, fusions fausses = 0, durée de l'aperçu |
| **git complet, pas en beta** : groupes de changements, réserves partageables, verrous, espace partiel ; Unreal n'a ses listes de changements qu'avec Perforce | `EQP-F6` | tests de parité des commandes `team.*` sur git |
| **le diff dans la vue 3D** et l'historique d'un champ (« qui a mis cette lampe à 800 lux, quand, pourquoi ») | `EQP-F7` | `bench/equipe-historique` : durée d'une requête sur 1 000 versions |
| **graphes comparés et fusionnés nœud par nœud** dans l'éditeur même ; Unreal compare ses graphes de script dans un outil à part et ne fusionne pas un paquet | `EQP-F7` | `graph_merge_disjoint_nodes_clean` ; `graph_diff_highlights_match_entries` |
| **un très gros projet sur git aussi vite que sur Perforce** : moniteur partout (Linux compris), entretien, espace partiel, relais de site, verrous lus par chemin | `EQP-F6` | `bench/equipe-tres-gros-projet` (10⁶ fichiers, ~500 Go en LFS), chiffre par chiffre contre `p4` |
| **au repos, rien** : ni octet réseau, ni appel de git, ni image quand rien ne change | D16 | `session_idle_sends_nothing`, `team_idle_spawns_no_process` |

## 2. Exigences reprises des specs
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
### 2.1 Exigences et réponses
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
### 2.2 Décisions du mainteneur
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
### 2.3 Défauts locaux `EQP-F1` à `EQP-F16`
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
### 2.4 Ce qui existe déjà et que ce design réutilise
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
### 2.5 Qui possède quoi
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
### 2.6 Les fonctions d'Unreal, une par une
[006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md)
## 3. Architecture
### 3.1 à 3.12 Versions, état, verrous, conflits, historique, revue
[007-architecture-versions-etat-verrous-et-revue.md](007-architecture-versions-etat-verrous-et-revue.md)
### 3.13 à 3.24 Session d'édition en direct
[008-architecture-session-en-direct.md](008-architecture-session-en-direct.md)
## 4. API publique
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md)
## 5. Modèle d'exécution
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md)
## 6. Mémoire
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | État des fichiers, journal de session, présence : des tables de valeurs ; les objets sont désignés par leur identité stable de 128 bits ; aucun objet à rappels ; aucun `Rc` ni `Arc` dans les données de jeu | revue ; `team_state_is_plain_records` |
| D2 | oui | Les appels du programme de versions, l'aperçu de réception, l'index d'historique et les rapports de revue tournent en tâches de fond, en parallèle par fichier ; l'hôte d'une session ordonne sur le fil réseau, applique sur le fil du monde par lots | `bench/equipe-etat` à 1 et 8 workers ; `history_index_scales_with_workers` |
| D3 | oui | Rien n'attend un processus ou le réseau sur le chemin d'une image de l'éditeur ; les résultats arrivent comme événements, appliqués au pas suivant | `team_never_blocks_a_frame` |
| D4 | oui | Anneaux du journal et de la présence réservés au départ, bornés par réglages ; tampons de sortie des programmes réutilisés ; aucune allocation par image dans l'application des changements reçus | **C-2** : `session_apply_allocates_nothing`, `presence_ring_allocates_nothing` |
| D5 | oui | Les changements de champs voyagent par la réflexion de P1 (chemin de champ, valeur canonique) ; aucun codage écrit à la main par type | `field_change_roundtrip_by_reflection` |
| D6 | sans objet | Aucun pipeline de la carte : la vue montre l'état par les surlignages existants de l'éditeur (P3) | — |
| D7 | oui | Surlignage des objets changés et repères des membres : des données d'instance pour la passe d'objets de l'éditeur, montées par écart | `overlay_uploads_only_changes` |
| D8 | sans objet | Aucune passe neuve dans le graphe de rendu ; les images de revue passent par le rendu sans fenêtre déjà prévu | — |
| D9 | oui | Aucun script visuel : règles de verrous, de revue et de session en réglages déclarés ; les contrôles de revue sont des commandes | revue |
| D10 | oui | Recevoir recharge les documents changés sans relancer l'éditeur ; une session reçoit les changements de code par la version, puis le rechargement de 029 | `receive_reloads_open_documents` |
| D11 | oui | Le jeu d'un membre tourne dans son processus enfant (T-EDI-1) ; une panne du jeu ne touche ni la session ni l'hôte ; une panne de l'hôte laisse chaque membre éditer et attendre la reprise | `game_crash_keeps_session`, `host_crash_resumes_without_loss` |
| D12 | oui | Positions en `f64` absolues, comme la scène ; la session réutilise l'ordre unique de l'hôte (DEC-136) et le transport de 028, pas un second réseau | `session_uses_net_transport_only` |
| D13 | oui | Les fichiers lourds d'une session voyagent en fond, par empreinte, par morceaux ; rien ne se charge dans un pas | `heavy_file_transfer_never_blocks_a_step` |
| D14 | oui | Deux petites crates ; aucun générique public ; le fournisseur est un trait objet ; la session est un module à part, absent quand il n'est pas choisi | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Présence et caméras des autres : envoyées en datagrammes « dernier état », jamais en file ; une valeur vieille est jetée | `presence_drops_stale_values` |
| D16 | oui | Aucun appel de git sans changement vu par la surveillance ; aucune image, aucun octet réseau quand personne ne bouge ; la présence n'envoie que ce qui change | **C-5** : `team_idle_spawns_no_process`, `session_idle_sends_nothing` |

Défauts locaux relevés par la spec : `EQP-F1` à `EQP-F16`, chacun avec sa réponse et sa vérification,
en [006-exigences-reponses-et-existant.md](006-exigences-reponses-et-existant.md) (§2.3).

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (§3.12).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-EDI-3` toute action est une commande, l'auteur au journal | MUST | oui | chaque bouton appelle une commande `team.*` ; l'auteur de chaque pas reçu est l'`Author` d'origine (§3.15) | mesurable |
| `T-EDI-12` hôte qui ordonne, peut refuser, dernier arrivé gagne par champ, présence jamais écrite, reprise par le journal | MUST | oui | §3.13 à §3.21 | mesurable |
| `T-EDI-13` CRDT pour le texte long, seulement si un banc le justifie | NICE | plus tard (banc `bench/equipe-session`, cas « texte long ») | le journal ordonné d'abord ; Loro en étalon hors dépôt | à mesurer |
| `T-EDI-14` annulation de chacun en session, ses propres pas seulement | MUST | oui, après lecture du conseil (DEC-208) | commande de retour par champ, sans transformation (§3.20) ; lot dernier | à mesurer |
| `T-EDI-20` agent d'IA : lecture seule par défaut | MUST | oui (usage) | un agent est un membre de rôle `agent`, soumis à ses niveaux d'accès (§3.24) | mesurable |
| `T-DOC-5` fusion par champ et pilote de git | MUST | oui (usage) | réception, branches, réserves et fin de session passent par le pilote de P1 | mesuré en P1 (`prep-scene-fusion`) |
| `T-NON-54` aucun verrou de région, aucun CRDT de scène | — | respecté | §3.17 | — |
| `T-NON-55` aucun procédé des brevets d'édition collaborative avant le conseil | — | respecté | §3.20, étude `004` §4 | — |

Aucune technique MUST du chantier n'est en écart du fait de ce design.

### État de l'art

Recherche de l'étude `004` (2026-12-19), faite pour ce design (DEC-313).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| serveur qui ordonne, registre « dernier écrit gagne » par propriété, valeur locale gardée jusqu'à l'accord | Figma, 2019 | aucune image perdue : le flux s'applique par lots hors du chemin de l'image ; aucun clignotement | oui | `bench/equipe-session` ; `pending_local_value_not_flickered` |
| aperçu de fusion sans arbre de travail (`git merge-tree --write-tree`) | git, 2.38 et suivantes | savoir les conflits avant de toucher un fichier | oui | `bench/equipe-reception` |
| moniteur de fichiers intégré et cache des fichiers non suivis | GitHub, 2022 ; doc git | état d'un gros projet sans balayage | oui, réglage | `bench/equipe-etat` |
| clone partiel sans blobs, extraction partielle en cône, index partiel | GitHub, GitLab | un poste ne tire que ses dossiers | oui | `bench/equipe-etat` (cas « espace partiel ») |
| diff visuel dans la vue 3D, branches privées | Ink & Switch, Backstitch, FOSDEM 2026 | — | oui, sur nos données | `overlay_matches_scene_diff` |
| couche « en direct » fusionnée ensuite dans la base | NVIDIA Omniverse | — | non comme forme ; l'idée « la session finit dans la base » est gardée | — |
| outil de versions adressé par contenu, espaces hydratés ; déjà fournisseur dans l'éditeur d'Unreal | Lore 0.8, juin 2026 ; doc d'Epic | — | oui, derrière le même trait, dès qu'il est stable (Q-3) | `bench/equipe-tres-gros-projet` |
| graphe des commits avec filtres de Bloom des chemins changés ; `git maintenance`, Scalar (préchargement, index multi-paquets) | git ; Microsoft, 2020 | historique d'un fichier sans parcours complet | oui | `bench/equipe-historique` |
| crochet de moniteur de fichiers (protocole v2) sous Linux | doc git | plus de balayage complet sous Linux | oui, `t3dd fsmonitor-hook` | `bench/equipe-etat` sous Linux (conçu sans être mesuré ici) |
| serveur d'objets lourds (« large object promisor »), clone partiel par taille | git 2.49, mars 2025 | voie après LFS, sans pointeurs | plus tard : suivie, mesurée à côté de LFS | `bench/equipe-tres-gros-projet` |
| relais de site (comme le relais de Perforce) | pratique des studios | un objet lourd traverse le réseau lointain une fois par site | oui, relais LFS à nous | `relay_serves_cached_object_once` ; banc du très gros projet |
| Eg-walker, Fugue (texte collaboratif) | EuroSys 2025 ; Loro | mémoire au repos ÷ 10 pour le texte | plus tard, au banc (T-EDI-13) | `bench/equipe-session`, cas « texte long » |
| co-auteurs par lignes de fin de message | GitHub ; git | — | oui | `session_end_creates_one_version_with_coauthors` |

### Notions tirées de Trillion3D

Sans objet : le dossier de cette spec n'a pas d'étude de Trillion3D, et le moteur web n'a pas d'outil de
versions ni d'édition à plusieurs à lire pour ce sujet.

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| versions, verrous, conflits, historique, revue | perdue | outil d'auteur : le module `team` est marqué `development` et n'entre jamais dans un jeu livré, web compris |
| session d'édition en direct | perdue | idem ; l'éditeur ne tourne pas dans un navigateur (DEC-210) |

## 9. Surface de commande
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) : état et changements (§9.1), versions et échanges (§9.2), branches, réserves, groupes, espace (§9.3), verrous (§9.4), conflits et historique (§9.5), revue (§9.6), session (§9.7), présence (§9.8), événements (§9.9). Domaine neuf : `team`, réservé aux modules `team` et `team_session` (§9.10).
### Réglages
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) : table complète (`team.*`, `team.session.*`), constantes gardées en dur et leur raison.
### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9. Les libellés suivent ceux de l'éditeur web quand il en a
(DEC-081) ; sinon ils sont signalés à la porte.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| pastille d'état sur chaque document, asset et objet (propre, changé, neuf, en conflit, verrouillé par X, changé ailleurs) | lignes d'inspecteur, arbre de scène, navigateur d'assets | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.status`, `team.change.list`, `team.lock.list` |
| « Changements » : fichiers et objets changés, diff sémantique, groupes | panneau | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.change.list`, `team.change.diff`, `team.group.*`, `team.change.restore` |
| objets changés surlignés dans la vue, avant et après | outil de la vue 3D | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.change.diff` |
| trois boutons : « Enregistrer la version », « Recevoir », « Envoyer », et l'aperçu de réception | barre d'outils, fenêtre du système pour le message | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.version.create`, `team.remote.diff`, `team.remote.import`, `team.remote.export` |
| branches et réserves | panneau | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.branch.*`, `team.shelf.*` |
| verrous : qui tient quoi ; « prendre », « rendre » | panneau, lignes d'inspecteur | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.lock.add`, `team.lock.remove`, `team.lock.list` |
| graphes : vue de comparaison (base et courant, côte à côte ou superposés), nœuds et liens changés surlignés, conflits sur le nœud | outil de l'éditeur de graphe | `t3dd_editor_tools` | `travail-en-equipe-graphes` | `team.change.diff`, `team.conflict.list`, `scene.conflict.set` |
| relecture d'une réserve, d'une version ou d'une branche : liste des changements, pas à pas dans la vue, l'inspecteur et les graphes, notes | panneau, outil de la vue 3D, lignes d'inspecteur | `t3dd_editor_tools` | `travail-en-equipe-relecture` | `team.review.open`, `team.review.step`, `team.review.close`, `team.review.note.*` |
| relais du site : adresse, succès, octets | panneau | `t3dd_editor_tools` | `travail-en-equipe-relais` | `team.relay.status`, `team.relay.set` |
| entretien du dépôt : état, lancer, inscrire | panneau | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.maintenance.*` |
| conflits : base, la mienne, la leur ; aperçu dans la vue ; un clic pour choisir | panneau, outil de la vue 3D | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.conflict.list`, `team.conflict.set`, `scene.conflict.set` |
| historique d'un objet ou d'un champ | lignes d'inspecteur, panneau | `t3dd_editor_tools` | `travail-en-equipe-editeur` | `team.history.read` |
| session : créer, inviter, entrer, quitter, finir ; membres et rôles | panneau | `t3dd_editor_tools` | `travail-en-equipe-session-editeur` | `team.session.*`, `team.member.*`, `team.invite.create` |
| présence : caméras, sélections, repères « en train d'éditer », suivre un membre ; repères des membres sur la carte réduite du monde ouvert (dessin : 372) | outil de la vue 3D, arbre de scène | `t3dd_editor_tools` | `travail-en-equipe-session-editeur` | `team.presence.read`, `team.presence.set`, `team.follow.enable`, `team.follow.disable` |
| activité de la session : qui a fait quoi, refus de l'hôte | panneau | `t3dd_editor_tools` | `travail-en-equipe-session-editeur` | `team.activity.list` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) : aucune dépendance tierce neuve ; git, Git LFS et Perforce sont des programmes du système ; `quinn` (par 028), `blake3`, `serde_json` déjà admis.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Session séparée de l'outil de versions, persistée à la main**, comme Unreal | simple à écrire | deux histoires, pertes signalées (`EQP-F1`, `EQP-F2`) |
| **Envoyer les assets à l'enregistrement seulement**, comme Unreal | moins d'octets | les autres voient tard ; les gestes se perdent entre deux enregistrements (`EQP-F3`) |
| **Verrou sur l'objet édité ou la sélection glissée** | évite deux gestes sur le même champ | bloque l'équipe ; brevet de verrou de région (T-NON-54) ; dernier écrit gagne suffit (DEC-208) |
| **Un CRDT pour toute la scène** (Automerge, comme Backstitch) | hors ligne, sans hôte ; Automerge 3 (2025) divise sa mémoire par plus de 10 (étude `004` §3.2) | même ainsi : un historique gardé par champ et un document plus gros que notre texte canonique ; brevet Apple ; l'hôte ordonne déjà (DEC-208, T-NON-54) |
| **Rejouer les commandes chez chaque membre** | peu d'octets | une commande non déterministe (tirage d'identité, horloge) diverge ; on diffuse les changements de champs que l'hôte a appliqués |
| **Un second trait de fournisseur dans `t3dd_team`** | écrit pour l'éditeur seul | doublon du `VersionProvider` de P1 ; deux codes qui lancent git ; une seule interface, étendue (§3.2) |
| **Une bibliothèque git** (`gix`, `libgit2`) | pas de processus | `libgit2` hors liste blanche ; `gix` incomplet pour push et status ; le programme du système garde LFS et les identifiants (DEC-145) |
| **`git stash` pour les réserves** | intégré | local seulement, pas partageable ; une référence à nous s'envoie et se relit |
| **Bloquer « Recevoir » quand l'éditeur a des changements non enregistrés** | sûr | contraint l'artiste ; on enregistre ou on met en réserve d'abord, en un geste confirmé |
| **Un serveur de session hébergé par nous** | entrée sans réseau local | coût, données d'un tiers ; un membre héberge, ou `t3dd` sans fenêtre (§3.14) |
| **Abonnement de chaque membre à une partie de la scène** | moins d'octets pour un très grand monde | brevet NVIDIA US 12,211,005 ; le flux entier suffit au banc ; un filtre n'entre qu'après le conseil |
| **Un fichier par objet** (comme OFPA) | moins de collisions de fichiers | des milliers de fichiers ; la fusion par champ de P1 rend la collision sans gravité ; écarté par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4 |

## 12. Plan de tests et de mesures
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) (§12.1 à §12.3)
## 13. Écarts, risques, questions ouvertes
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) (§13.1 à §13.5)
### Questions pour le mainteneur
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) (§13.4)
### Ce qui n'a pas pu être vérifié
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) (§13.3)
## 14. Découpage en lots
[009-api-commandes-reglages-tests-et-lots.md](009-api-commandes-reglages-tests-et-lots.md) (§14)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques comblés après relecture : un seul fournisseur de versions (celui du socle), comparaison et fusion dans les éditeurs de graphes, relecture dans l'éditeur, banc d'un très gros projet face à Perforce, relais pour sites éloignés, entretien de git.
