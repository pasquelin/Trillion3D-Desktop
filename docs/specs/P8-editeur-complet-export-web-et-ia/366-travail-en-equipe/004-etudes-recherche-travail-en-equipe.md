# Étude de recherche : le travail en équipe, état de l'art au 2026-12-19

Étude de recherche et développement (DEC-140, DEC-313), écrite le 2026-12-19 pour la spec
`travail-en-equipe`. Elle complète l'étude du 2026-11-18 (`001-…` à `003-…`) sans la répéter.
Elle ne contient ni design ni code.

**Marques.** **source** : lu sur la page citée ou dans le dépôt. **inférence** : mon raisonnement.
**non vérifié** : cru, pas confirmé. Aucune requête web ne contenait un nom du mainteneur ou du projet.

**Unreal.** Ce dossier n'a pas d'étude de lecture du source (`etude-reference`). Cette étude liste
donc les fonctions d'Unreal sur le sujet d'après sa documentation publique, et d'après la seule liste
des dossiers et des en-têtes publics de ses greffons (UE 5.8, `.ue-ref/chemins.md`). Aucune ligne de
code n'est lue ni reprise. Unreal est le concurrent à battre, jamais un modèle (DEC-323).

---

## 1. Ce qui a changé depuis l'étude du 2026-11-18

| Fait neuf | Source | Conséquence pour la spec |
|-----------|--------|--------------------------|
| P1 possède déjà la fusion par champ (`scene.merge`), le pilote `t3dd merge-driver`, le diff sémantique (`scene.diff`), les conflits gardés dans le fichier (`[[merge_conflict]]`, `scene.conflict.list`, `scene.conflict.set`) | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-…` §3.19 ; DEC-143, DEC-188 | **source** ; la spec renvoie, ne refait rien |
| P1 possède `file::merge3` pour les réglages | `001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` | **source** |
| P1 possède `project.vcs.generate`, `project.vcs.status` et les réglages `project.vcs.prepare`, `project.vcs.program`, `project.vcs.lfs_patterns`, `project.vcs.ignore_patterns` | `001-…/014-core-surface-de-commande.md`, `015-core-reglages.md` ; DEC-145 | **source** |
| P4 possède l'identité d'asset indépendante du chemin, `asset.move`, le cache de cuisson d'équipe | `P4-…/018-registre-et-preparation-des-assets/011-…`, `012-…`, `015-…` | **source** |
| 028 possède le transport (`NetTransport`, QUIC, WebTransport, WebSocket), les certificats par empreinte, l'admission | `P9-…/028-reseau/012-…` §3.4 à §3.6 ; DEC-355 | **source** |
| P1 réserve l'origine `peer`, le code `command.refused_by_host` ; `history.undo {author}` est bloqué jusqu'à la lecture des brevets | `007-commandes-et-pilotage/001-…` (T-EDI-12) ; `006-scenes-et-sauvegarde/009-…` | **source** |
| Le premier éditeur (P3, `009-editeur`) ne prend **ni** pastilles de versions, **ni** panneau « Changements », **ni** boutons de versions | recherche de `git`, `vcs`, `versions` dans `P3-…/009-editeur/` | **source** ; ces trois choses reviennent à cette spec |
| Lore, l'outil de versions d'Epic, est ouvert sous MIT en juin 2026 ; il est déjà un fournisseur dans l'éditeur d'Unreal | §2.5 ; [doc d'Epic](https://dev.epicgames.com/documentation/unreal-engine/lore-version-control-in-unreal-engine) | **source** |
| P1 a déjà le trait `VersionProvider` et `GitProgram` (« other tools later (P3b, P8) ») | `001-socle-du-moteur-et-reglages/011-core-api-publique.md` ; `crates/t3dd_project/src/vcs.rs` | **source** ; la spec l'étend, sans second trait |

---

## 2. Unreal : les fonctions à égaler

### 2.1 Édition à plusieurs (Multi-User Editing, « Concert »)

| Fonction | Ce qu'en dit Unreal | Source |
|----------|---------------------|--------|
| Serveur et sessions | un serveur héberge plusieurs sessions ; chaque poste a la même version du moteur et une copie identique du projet ; réseau local ou VPN | [aperçu](https://dev.epicgames.com/documentation/en-us/unreal-engine/multi-user-editing-overview-for-unreal-engine), [prise en main](https://dev.epicgames.com/documentation/en-us/unreal-engine/getting-started-with-multi-user-editing-in-unreal-engine) **source** |
| Synchronisation | les changements du niveau (déplacer, tourner) passent tout de suite ; la plupart des autres assets (matières, maillages, classes de script) passent **à l'enregistrement** seulement | idem **source** |
| Verrous | un asset enregistré prend un verrou automatique ; une sélection qu'on glisse est verrouillée | idem **source** (détail non lu) |
| Présence | nom et couleur par personne ; avatars en bureau et en réalité virtuelle ; aller au point de vue d'un autre | idem ; deux sortes de présence (bureau, casque) vues dans la liste des en-têtes du greffon (UE 5.8) **source** |
| Archive | le serveur range toutes les transactions d'une session ; une archive rouvre une session neuve | [archives](https://dev.epicgames.com/documentation/unreal-engine/saving-and-restoring-session-archives-in-unreal-engine) **source** |
| Fin de session | les changements ne sont pas dans les fichiers du projet tant qu'on ne les « persiste » pas, par l'outil de versions | idem **source** |
| Pertes | un témoignage dit qu'il est facile de perdre du travail et de faire planter l'éditeur, par exemple en quittant sans persister | [forum](https://forums.unrealengine.com/t/multi-user-editing-workflow-seems-brittle/2034375) **source**, témoignage |
| Réplication de propriétés | des propriétés choisies passent en temps réel ou à un rythme donné ; plusieurs auteurs sur un même objet s'ils écrivent des propriétés différentes ; pas pour le jeu | [réplication](https://dev.epicgames.com/documentation/unreal-engine/multi-user-replication-in-unreal-engine) **source** |
| Séquenceur | la lecture est partagée, sans exactitude à l'image près | [aperçu] **source** |
| Filtres | une liste de classes exclues ; le paysage n'est pas envoyé avant l'enregistrement du niveau | [référence](https://dev.epicgames.com/documentation/en-us/unreal-engine/multi-user-editing-reference-for-unreal-engine) **source** |
| Options d'une session | drapeaux d'une session, vus par leurs seuls noms dans un en-tête public (UE 5.8) : synchronisation en direct, historique des connexions, verrous, transactions, paquets, séquenceur, présence, partage de fichiers, réplication, sauvegardes automatiques, bac à sable des paquets, mise en sourdine globale, édition distante | liste des drapeaux (noms seulement) **source** |
| Historique éditable | un graphe de dépendances des activités permet de retirer une activité et ce qui en dépend | noms de fichiers du greffon seulement **source** ; comportement **non vérifié** |
| Reprise après plantage | un greffon séparé suit les changements de l'éditeur pour les reprendre après un plantage | [greffon](https://dev.epicgames.com/documentation/unreal-engine/API/PluginIndex/DisasterRecoveryClient) **source** |

### 2.2 Outil de versions dans l'éditeur

| Fonction | Ce qu'en dit Unreal | Source |
|----------|---------------------|--------|
| Fournisseurs | Perforce, Git (marqué beta), Unity Version Control (ex-Plastic), Subversion ; Lore dans son éditeur (et dans celui de Fortnite) ; un témoignage dit que la connexion à Lore se perd sans reprise | liste des greffons de développement (UE 5.8) ; [doc Lore](https://dev.epicgames.com/documentation/unreal-engine/lore-version-control-in-unreal-engine) ; [forum](https://forums.unrealengine.com/t/lore-revision-control-loses-connection-and-cannot-reconnect-without-restart/2855489) **source** |
| Diff et fusion des graphes de script | un outil compare deux versions d'un graphe ; la fusion d'un paquet binaire n'existe pas | pratique connue ; **non vérifié** en détail |
| Relecture | un mode de relecture dans l'éditeur | **non vérifié** en détail |
| États | icône d'état par asset ; « sortir » un fichier, l'ajouter, le rendre, récupérer la dernière version, historique, comparer à la version du dépôt | [OFPA](https://dev.epicgames.com/documentation/en-us/unreal-engine/one-file-per-actor-in-unreal-engine) ; pratique courante **non vérifié** pour chaque bouton |
| Listes de changements | plusieurs listes ; les « listes non suivies » gardent les fichiers changés hors ligne ; une option du projet les éteint | [forum](https://forums.unrealengine.com/t/help-me-understand-ue-revision-control-and-the-uncontrolled-changelist-in-view-changes/2295014) **source** ; plantage signalé à leur sujet ([forum](https://forums.unrealengine.com/t/modifying-an-asset-in-any-uncontrolled-changelist-other-than-the-default-one-causes-unreal-engine-to-crash/2401393)) |
| Réserves (« shelves ») | avec Perforce ; ajoutées au greffon Unity VCS en 5.2 et 5.3 | [forum](https://forums.unrealengine.com/t/plastic-scm-plugin-1-8-0-released-with-shelves-merged-in-unreal-engine-5-2-and-5-3/771090.md) **source** |
| Un fichier par acteur (OFPA) | chaque acteur dans un fichier ; noms de fichiers codés, l'éditeur montre le nom de l'acteur ; listes de changements seulement avec Perforce ; un envoi partiel peut laisser des références pendantes | [OFPA] **source** |
| Validation avant l'envoi | contrôle des données sur la liste de changements ; outil d'envoi séparé (Submit Tool) avec des contrôles, et des essais préalables sur la ferme de CI (Horde) | [forum Submit Tool](https://forums.unrealengine.com/t/unreal-submittool-and-horde-preflight-tests/2591485), [API](https://dev.epicgames.com/documentation/unreal-engine/API/Developer/SubmitToolCore/FPreflightValidatorDefinition) **source** |
| État dans la vue 3D | un module dessine dans la vue ce qui est sorti ou changé | un module de surimpression d'état dans la vue, vu par son seul nom (UE 5.8) **source** |
| Fusion | un outil de fusion d'assets existe ; pas de fusion de deux versions d'un paquet binaire : l'unité de conflit est le fichier | étude du 2026-11-18 §1.2 **source** |
| Binaires de l'éditeur | des programmes à part distribuent les binaires et font la CI | liste des programmes (UE 5.8) **source** |

### 2.3 Les défauts qu'on en tire

| Défaut | Constat | Marque |
|--------|---------|--------|
| deux mondes | la session en direct et l'outil de versions sont séparés ; il faut « persister » à la main | **source** |
| perte de travail | quitter sans persister perd ; plantages signalés | **source**, témoignage |
| changements à l'enregistrement | les autres ne voient une matière qu'après l'enregistrement | **source** |
| verrous partout | un asset enregistré se verrouille ; une sélection glissée se verrouille | **source** |
| binaires | aucune fusion d'un paquet ; OFPA évite la collision, pas le conflit | **source** |
| listes de changements | complètes avec Perforce seulement | **source** |
| Git en beta | le greffon Git n'est pas complet | **source** |
| même contenu exigé | chaque poste doit avoir une copie identique du projet avant d'entrer | **source** |

---

## 3. L'état de l'art, technique par technique

### 3.1 Édition en direct : un hôte qui ordonne

- **Figma (2019)** : un serveur par document ; chaque propriété est un registre « dernier écrit gagne » ;
  pas d'horloge, puisque le serveur ordonne. Deux propriétés différentes du même objet ne se gênent pas.
  La création d'un objet est un ensemble ; un changement de parent qui ferait un cycle est refusé par le
  serveur. **source** : [article de l'auteur](https://madebyevan.com/figma/how-figmas-multiplayer-technology-works/),
  [blog Figma](https://www.figma.com/blog/multiplayer-editing-in-figma/).
- **Le client ignore les mises à jour d'une propriété qu'il a changée et dont il attend l'accord.** Ce point
  évite le clignotement d'une valeur. **source** : résumés de l'article ; l'original le décrit, lu par
  résumés seulement. **non vérifié** mot pour mot.
- **Conséquence pour nous.** DEC-208 a déjà choisi ce modèle. Notre document a des identités stables de
  128 bits, des champs par clé et une hiérarchie par clé d'ordre : le modèle s'y pose sans perte.
  **inférence**.

### 3.2 Structures qui fusionnent seules (CRDT)

- **Eg-walker** (Gentle et Kleppmann, EuroSys 2025) : pour le texte, une mémoire au repos d'un ordre de
  grandeur plus petite que les CRDT, un chargement bien plus rapide ; une fusion qui prend une heure en
  transformation d'opérations prend 24 ms. **source** : [blog de l'auteur](https://martin.kleppmann.com/2025/04/02/eg-walker-collaborative-text.html),
  [article](https://arxiv.org/abs/2409.14252).
- **Loro** met en œuvre Fugue avec des idées d'Eg-walker ; licence MIT. **source** :
  [Loro](https://loro.dev/docs/advanced/event_graph_walker). Aucun chiffre neutre de Loro 1.x lu. **non vérifié**.
- **Automerge 3.0** (2025) : mémoire divisée par plus de 10, même format de fichier qu'Automerge 2. **source** :
  [Automerge 3](https://automerge.org/blog/automerge-3/).
- **Conséquence.** T-EDI-13 garde un CRDT pour le texte long, au banc seulement. Notre scène n'en a pas
  besoin : l'hôte ordonne. **inférence**.

### 3.3 Versions pour la création : Ink & Switch

- **Patchwork** : branches légères, diff visuel, historique en conversation, pour l'écrit puis le dessin.
  **source** : [Patchwork](https://www.inkandswitch.com/project/patchwork/).
- **Backstitch** (FOSDEM 2026, GodotCon 2026) : greffon de Godot sur Automerge ; travail en ligne et hors
  ligne ; branches privées ; diff visuel dans la vue 3D, objets changés surlignés ; fusion. Il dit que les
  données spatiales demandent des règles de conflit propres au domaine. **source** :
  [projet](https://www.inkandswitch.com/project/backstitch/), [FOSDEM 2026](https://fosdem.org/2026/schedule/event/beyond_git_collaborative_version_control_for_godot).
- **Conséquence.** Le diff **dans la vue 3D** (objets changés surlignés) est l'état de l'art du jeu libre ;
  Unreal n'a qu'une surimpression d'état. Nous le prenons, sur nos données (`scene.diff`). **inférence**.

### 3.4 Git récent

| Technique | Ce qu'elle donne | Source | Retenue ? |
|-----------|------------------|--------|-----------|
| `git merge-tree --write-tree` | fusionne sans toucher l'arbre de travail ni l'index ; sort 0 sans conflit, 1 avec ; liste les fichiers en conflit | [doc](https://git-scm.com/docs/git-merge-tree) **source** | oui : aperçu de ce qu'apporterait « Recevoir » |
| moniteur de fichiers intégré (`core.fsmonitor=true`) avec `core.untrackedCache` | `git status` rapide sur un gros arbre ; intégré sous macOS et Windows seulement | [GitHub](https://github.blog/engineering/infrastructure/improve-git-monorepo-performance-with-a-file-system-monitor/), [doc](https://web.mit.edu/git/git-doc/git-fsmonitor--daemon.html) **source** | oui, en réglage |
| clone partiel sans blobs (`--filter=blob:none`) et extraction partielle en cône (`sparse-checkout`, index partiel) | un dépôt de deux millions de fichiers travaillé sur cent mille | [GitHub](https://github.blog/open-source/git/make-your-monorepo-feel-small-with-gits-sparse-index/), [GitLab](https://docs.gitlab.com/ee/topics/git/partial_clone.html) **source** | oui : « espace de travail partiel » |
| lignes de fin de message (`--trailer`, `Co-authored-by:`) | co-auteurs reconnus par GitHub, une ligne par co-auteur | [GitHub](https://docs.github.com/en/pull-requests/committing-changes-to-your-project/creating-and-editing-commits/creating-a-commit-with-multiple-authors), [doc](https://git-scm.com/docs/git-interpret-trailers) **source** | oui |
| verrous de Git LFS | API : créer, lister, retirer, vérifier au push ; un verrou par branche unique ; un serveur sans verrous rend 404 | [spec](https://github.com/git-lfs/git-lfs/blob/main/docs/api/locking.md) **source** | oui, par le programme `git lfs` |
| graphe des commits avec filtres de Bloom des chemins changés (`commit-graph write --changed-paths`) | un « non » sûr évite le diff d'un commit pour `git log -- <chemin>` | [Microsoft](https://devblogs.microsoft.com/devops/super-charging-the-git-commit-graph-iv-bloom-filters/), [liste git](https://lore.kernel.org/git/ZMv14grkM7x7Sf8m@nand.local/) **source** | oui (historique) |
| `git maintenance`, Scalar | tâches en fond : graphe des commits, préchargement, index multi-paquets | doc git **source** (détail des défauts **non vérifié**) | oui |
| crochet de moniteur (`core.fsmonitor` = programme, protocole v2) | moniteur hors macOS et Windows (Linux) | doc git (`githooks`) **source** | oui, crochet à nous |
| serveur d'objets lourds (« large object promisor », git 2.49) ; `--filter=blob:limit` | gros blobs sur un serveur annexe, tirés à la demande | [notes 2.49](https://www.kernel.org/pub/software/scm/git/docs/RelNotes/2.49.0.adoc), [doc](https://git-scm.com/docs/large-object-promisors/2.49.0) **source** ; décrit comme une proposition en partie faite | suivie, pas prise |
| références à nous (`refs/…`) | une réserve est un commit sous une référence, envoyable et partageable | pratique de git **inférence** | oui : réserves partagées |

### 3.5 Outils de versions concurrents

- **Lore** (Epic, juin 2026) : MIT, Rust, centralisé, adressé par contenu (arbres de Merkle), stockage
  par morceaux pour les gros fichiers, espaces de travail partiels « hydratés » à la demande, branches
  légères ; version 0.8.x, « pre-1.0 » : interfaces et formats peuvent changer. **source** :
  [README](https://github.com/EpicGames/lore), [Phoronix](https://phoronix.com/news/epic-games-lore-vcs).
  Pas de verrou décrit dans le README. **non vérifié**.
- **Perforce** reste le choix des grands studios pour les gros binaires ; sources surtout de vendeurs.
  **source, biaisé** (étude du 2026-11-18 §2.1).
- **Mergiraf** : pilote de fusion de git qui lit la syntaxe ; GPL-3.0. Étalon seulement, déjà au banc de P1.
  **source** : [docs.rs](https://docs.rs/crate/mergiraf/0.19.0).
- **NVIDIA Omniverse** : une session en direct écrit dans une couche `.live` à côté de la couche de base,
  puis on la fusionne dans la base. **source** : [doc](https://docs.omniverse.nvidia.com/kit/docs/usd_resolver/latest/docs/omni-client-live.html).
  Le lanceur et le Nucleus de poste sont abandonnés au 2025-10-01. **source** :
  [NVIDIA](https://developer.nvidia.com/omniverse/legacy-tools).

### 3.6 Conséquences retenues

1. Une seule histoire : celle de l'outil de versions. Une session finit en version ordinaire. **inférence**
2. Tout passe en direct, matières et réglages compris ; pas d'attente de l'enregistrement. **inférence**
3. Aucun verrou sur du texte ; verrous seulement sur les sources lourdes (DEC-145, DEC-208). **source**
4. Aperçu de réception par `git merge-tree` et `scene.merge` à blanc, avant de toucher un fichier. **inférence**
5. Diff dans la vue 3D, à la Backstitch. **inférence**
6. Journal de session écrit au fil de l'eau : aucune perte au plantage. **inférence**
7. Fournisseur interchangeable : git d'abord, puis Perforce et Lore. **source** (DEC-145)

---

## 4. Brevets lus (revendication 1, 2026-12-19, Google Patents)

Lecture d'agent, pas un avis de conseil. DEC-208 et T-NON-55 demandent une lecture par le conseil avant le
code de l'annulation en session.

| Brevet, titulaire, statut, échéance | Revendication 1, résumée | Notre voie, hors revendication |
|-------------------------------------|--------------------------|--------------------------------|
| US 10,902,684 B2, Microsoft, actif, 2038-07-26 | dans une scène immersive vue par des casques, une demande d'édition d'un objet **verrouille une région** autour de lui, et affiche l'éditeur de la région | aucun verrou de région (DEC-208, T-NON-54) ; un repère « en train d'éditer » ne bloque rien |
| US 12,211,005 B2, NVIDIA, actif, 2041-09-11 | une base de données des assets d'une scène ; des applications **de types différents** s'abonnent à des **sous-ensembles** d'assets et reçoivent leurs changements | une seule sorte d'application (l'éditeur) ; l'hôte envoie tout le flux ordonné à chaque membre, sans abonnement par sous-ensemble ; un filtrage par zone n'entre qu'après le conseil |
| US 10,063,603 B2, LiveLoop puis Microsoft, actif, 2036-07-28 | annuler son dernier pas en **condensant** les opérations des autres faites entre-temps en une opération de serveur, puis en appliquant l'inverse **avant** cette opération (transformation d'opérations) | aucune transformation ni condensation : l'annulation d'un pas est une commande neuve, ordonnée par l'hôte, qui remet la valeur d'avant **seulement** sur les champs que personne n'a réécrits ; le reste est dit, pas transformé |
| US 12,468,682 B2, Apple, actif, 2042-05-22 | des modèles de données en graphe où **chaque nœud est un CRDT** ; fusion de deux mises à jour | aucun CRDT dans la scène ; le texte long seulement si un banc le justifie (T-EDI-13), et alors après le conseil |

US 10,171,581, US 10,325,014 et US 12,038,897 (cités par T-NON-55) ne sont pas relus ici. **non vérifié**.

---

## 5. Licences

Aucune dépendance neuve : git, Git LFS et Perforce sont des **programmes** du système, appelés par leur
ligne de commande ; aucune de leurs bibliothèques n'entre dans le dépôt. `quinn`, `blake3`, `serde_json`
sont déjà admis (`Cargo.toml`, `deny.toml`). Lore (MIT) passerait la liste blanche ; il n'est pas pris
avant sa 1.0. Mergiraf (GPL-3.0) et Loro restent des étalons hors du dépôt. **source** pour les licences lues.

---

## 6. Ce qui n'est pas vérifié

- Le détail des verrous de Multi-User Editing (sélection glissée, verrou à l'enregistrement).
- Le comportement de l'historique éditable de Concert (noms de fichiers seulement).
- La version exacte de git qui apporte `merge-tree --write-tree` (lue dans la page de 2.38) : la spec
  exige donc une version lue au démarrage, pas une version supposée.
- Les verrous de Lore.
- Les chiffres de Figma et de Loro : aucune mesure neutre.
- Les brevets US 10,171,581, US 10,325,014, US 12,038,897.
