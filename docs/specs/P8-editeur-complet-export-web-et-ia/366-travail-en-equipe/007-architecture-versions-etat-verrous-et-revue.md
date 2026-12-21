# travail-en-equipe — 3.1 à 3.12 : versions, état, verrous, conflits, historique, revue

Index : [005-travail-en-equipe-sommaire-et-validation.md](005-travail-en-equipe-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Modules et crates (DEC-101)

Quatre couches, chacune utile sans les suivantes (étude `002` §3.1) : les fichiers (P1), le pilote de
fusion (P1), les fichiers lourds (LFS, ici §3.8), l'éditeur (ici).

| Module | Crate | Marque | Pris par défaut ? | Contenu |
|--------|-------|--------|:---:|---------|
| `team` | `t3dd_team` | `development` | **oui**, dans un projet qui a un dépôt (`project.vcs.prepare` vrai) | fournisseurs, état, versions, échanges, branches, réserves, groupes, espace partiel, verrous, conflits, historique, revue |
| `team_session` | `t3dd_team_session` | `development` | non : un projet le prend quand il veut éditer à plusieurs en direct | hôte, membres, flux ordonné, présence, journal, fin, reprise ; exige `team` et `net` |
| — | `t3dd_editor_tools` (`src/team/`) | `development` | avec l'éditeur | panneaux et outils de la vue ; n'appellent que des commandes |

Marque `development` : jamais dans un jeu livré, en sortie `test` comme en sortie `production`
(`core.md` §3.2, DEC-207). Un module éteint ne lance aucun processus, n'ouvre aucun port et n'abonne
rien.

**Couches.** `t3dd_team` dépend de `t3dd_command`, `t3dd_settings`, `t3dd_tasks`, `t3dd_journal`,
`t3dd_scene` (sans l'option `engine` pour le diff et la fusion sur l'arbre de source, avec elle dans un
hôte), `t3dd_asset` (identité), `t3dd_project`. `t3dd_team_session` dépend de `t3dd_team`, `t3dd_net`
(trait `NetTransport`), `t3dd_scene`, `t3dd_reflect`. Aucun cycle ; aucun générique public ; le
fournisseur est un trait objet.

### 3.2 Le fournisseur de versions : celui de P1, étendu

**Un seul trait, un seul code qui lance git.** P1 a déjà le trait `VersionProvider` et sa réalisation
`GitProgram` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, partie `011-core-api-publique.md` ; code `crates/t3dd_project/src/vcs.rs`,
dont le commentaire annonce « other tools later (P3b, P8) »). Ce design **n'écrit pas de second
trait**. Il étend `VersionProvider` par des méthodes neuves, avec un défaut qui rend
`capability_missing` ; `GitProgram` reste le seul code qui lance le programme `git` et lit sa
version. `t3dd_team` appelle ce trait ; il ne lance jamais `git` lui-même.

```rust
// t3dd_project — the P1 trait, extended by this design (precision written into core.md by the first lot)
pub trait VersionProvider {
    // P1, unchanged
    fn status(&self, root: &Path) -> Result<VcsStatus, EngineError>;
    fn prepare(&self, root: &Path, plan: &VcsPlan, dry_run: bool) -> Result<VcsReport, EngineError>;
    // added by travail-en-equipe; each has a default that returns capability_missing
    fn kind(&self) -> ProviderKind;                       // Git, Perforce, Lore
    fn capabilities(&self) -> ProviderCapabilities;       // locks, shelves_shared, partial_workspace, merge_preview, native_groups, relay
    fn file_states(&self, root: &Path, scope: &PathScope, out: &mut FileStates) -> Result<(), EngineError>;
    fn base_text(&self, root: &Path, path: &ProjectPath, at: &VersionRef, out: &mut Vec<u8>) -> Result<(), EngineError>;
    fn create_version(&self, root: &Path, request: &VersionRequest) -> Result<VersionId, EngineError>;
    fn remote_preview(&self, root: &Path, remote: &RemoteRef, out: &mut IncomingReport) -> Result<(), EngineError>;
    fn remote_import(&self, root: &Path, remote: &RemoteRef, mode: ImportMode) -> Result<ImportReport, EngineError>;
    fn remote_export(&self, root: &Path, remote: &RemoteRef) -> Result<ExportReport, EngineError>;
    fn branches(&self, root: &Path, out: &mut Vec<BranchInfo>) -> Result<(), EngineError>;
    fn shelves(&self, root: &Path, out: &mut Vec<ShelfInfo>) -> Result<(), EngineError>;
    fn locks(&self, root: &Path, query: &LockQuery, out: &mut Vec<LockInfo>) -> Result<(), EngineError>;
    fn lock(&self, root: &Path, paths: &[ProjectPath], on: bool) -> Result<LockReport, EngineError>;
    fn file_log(&self, root: &Path, path: &ProjectPath, after: Option<&VersionId>, out: &mut Vec<VersionInfo>) -> Result<(), EngineError>;
    fn set_workspace(&self, root: &Path, folders: &[ProjectPath]) -> Result<(), EngineError>;
    fn maintenance(&self, root: &Path, plan: &MaintenancePlan) -> Result<MaintenanceReport, EngineError>;
}
```

**Où le trait peut servir.** P1 le dit « outil seulement, jamais dans un hôte ». L'éditeur est un hôte
de marque `development`. Le premier lot écrit donc dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` la précision suivante : le trait sert
l'outil `t3dd` **et** l'hôte `editor` (module `team`, marque `development`) ; il n'entre jamais dans
un hôte de jeu. C'est une demande à `core.md` (§13.5), pas un second code.

| Réalisation | Où | État |
|-------------|----|------|
| `GitProgram` (P1, étendu) | `t3dd_project` | premier ; mesuré ici |
| `PerforceProgram` (programme `p4`) | `t3dd_project` | conçu ; lot `travail-en-equipe-perforce` (Q-3) ; essais sur un serveur local de test |
| `LoreProgram` (programme `lore`) | `t3dd_project` | lot `travail-en-equipe-lore`, dès que Lore se dit stable (Q-3) ; Unreal l'a déjà dans son éditeur (étude `004` §2.2) |
| aucun fournisseur | — | projet sans dépôt : chaque commande `team.*` rend `team.no_provider`, avec `project.vcs.generate` en suite |

Une capacité absente n'est jamais simulée : la commande rend `team.capability_missing {capability}`
et le panneau cache le bouton. Exemple : un serveur sans verrous LFS.

### 3.3 Git par son programme (DEC-145)

**Pourquoi le programme.** Même comportement que le terminal du programmeur ; LFS, filtres, crochets,
identifiants et moniteur de fichiers marchent tels quels ; aucune licence n'entre (étude `004` §5).

**Comment on l'appelle.** Tout passe par `GitProgram` de P1. Ce design lui demande seulement :

- Le programme est `project.vcs.program` (P1, marqué `admin`). `GitProgram` lit sa version une fois
  (`git version`) et la garde ; ce design n'a pas de second lecteur. Une version sous
  `team.git.min_version` rend `team.git_too_old {found, needed}` ; le défaut est la première version
  qui a `merge-tree --write-tree` (étude `004` §6).
- Chaque appel venu de `team` tourne dans une tâche de fond de la famille `team_io` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16),
  jamais sur le fil d'une image (D3). Une durée au-delà de `team.git.timeout_ms` coupe le processus et
  rend `team.provider_timeout`.
- Environnement posé à chaque appel : `GIT_TERMINAL_PROMPT=0` (aucune question bloquante),
  `LC_ALL=C` (sorties stables), `GIT_OPTIONAL_LOCKS=0` pour les lectures (aucun verrou d'index pris
  par un simple état). Les identifiants restent à l'assistant d'identifiants du système : `team` ne
  garde aucun mot de passe.
- Sorties lues seulement sous leur forme stable : `status --porcelain=v2 -z --branch`,
  `log -z --format=…`, `merge-tree --write-tree -z`, `lfs locks --json`. Un tampon de sortie par tâche,
  réutilisé (D4).
- Une erreur de git est rendue avec sa sortie d'erreur marquée `untrusted` (T-EDI-21), jamais
  interprétée comme une consigne.

**Moniteur de fichiers, sur chaque système.** Le but : `git status` ne balaie jamais tout le projet.

| Système | Moniteur | Réglage |
|---------|----------|---------|
| macOS, Windows | moniteur intégré de git (`core.fsmonitor=true`) et cache des fichiers non suivis (`core.untrackedCache=true`), dans la configuration **locale** du dépôt | `team.git.fsmonitor = auto` |
| Linux | git n'a pas de moniteur intégré. `core.fsmonitor` pointe vers le crochet `t3dd fsmonitor-hook`, un point d'entrée de processus de l'outil `t3dd` (comme `t3dd merge-driver`) qui répond au protocole de crochet de git (version 2) à partir de la surveillance des fichiers de P4 (`018`, partie `011`) ; sans éditeur ouvert, il répond « tout a pu changer », ce que le protocole permet. Watchman, s'il est installé, peut le remplacer (`team.git.fsmonitor = watchman`) | `team.git.fsmonitor = auto` |

La surveillance de P4 dit déjà quels fichiers ont changé : `team` ne relance l'état que sur ces chemins
(`PathScope::Paths`). Le balayage complet n'a lieu qu'au démarrage et après une réception ;
`team.status.full_every_s` vaut 0 (jamais) dès qu'un moniteur répond, et ne sert plus que de filet
quand aucun moniteur n'existe.

**Entretien du dépôt.** Un gros projet garde un historique rapide par l'entretien de git (étude `004`
§3.4) :

- `team.maintenance.run` lance `git maintenance run` avec les tâches `commit-graph` (écrit **avec les
  filtres de Bloom des chemins changés**, `--changed-paths`), `prefetch` (préchargement des objets
  distants en fond, sans toucher les branches), `loose-objects` et `incremental-repack` (index
  multi-paquets). Les filtres de Bloom rendent rapide `git log -- <chemin>`, donc l'index d'historique
  de §3.10.
- `team.maintenance.enable` inscrit ces tâches auprès du planificateur du système (`git maintenance
  register`, `git maintenance start`), sur accord de la personne : c'est une tâche du système, pas du
  moteur. Sur un très gros dépôt, `scalar register` fait la même chose avec les réglages de Scalar ;
  `team.maintenance.mode` choisit `git` (défaut) ou `scalar`.
- `team.maintenance.status` lit ce qui est inscrit et la date du dernier passage.

### 3.4 État et changements

**L'état d'un fichier.** `FileState` : `clean`, `changed`, `added`, `removed`, `renamed {from}`,
`untracked`, `ignored`, `conflicted`, `locked_by_me`, `locked_by {who}`, `behind` (changé sur la
branche distante, connu par le dernier `fetch`). Les états se combinent (changé et verrouillé par moi).

**L'état d'un objet.** Pour une scène ou un document du moteur changé, `team` lit la version de base
(`base_text`, par `git show HEAD:<chemin>` sur l'entrée standard) et lance `scene.diff` **sur l'arbre de
source** (sans hôte, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19) contre le fichier sur le disque et contre l'état en mémoire de
l'éditeur. Le résultat donne, par identité d'objet : `added`, `removed`, `moved`, `renamed`,
`changed {fields}`. Le calcul est incrémental : seul un document dont l'empreinte a changé est relu
(empreinte de contenu, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.18). Un document plus gros que `team.diff.max_document_bytes`
passe en état « changé » sans détail par objet, et le panneau le dit.

**Le panneau « Changements ».** Une ligne par fichier, dépliable en objets puis en champs (« `Crate 12`
position : (1, 2, 3) → (1, 2, 5) »). Les mêmes entrées viennent de `team.change.list` et
`team.change.diff`, pour un terminal ou un agent.

**Le diff dans la vue 3D.** Un outil de la vue surligne les objets ajoutés, changés, déplacés ; un
objet retiré se montre en fantôme à sa place de base. Un curseur bascule entre « avant » et « après ».
Les surlignages sont des données d'instance de la passe d'objets de l'éditeur (P3), montées par écart
(D7). Test `overlay_matches_scene_diff` : chaque entrée du diff a un surlignage, et rien d'autre.

**Rendre un changement.** `team.change.restore {paths | objects}` remet la version de base. Pour un
objet, la commande écrit les champs de base par les commandes de scène : c'est un pas d'annulation. Pour
un fichier, `persist` garde la version remplacée dans la réserve (`keep_copies`) : rien ne se perd.

### 3.4.1 Diff et fusion des graphes

Unreal compare et fusionne ses graphes de script dans un outil à part (étude `004` §2.2). Ici, chaque
document de graphe du moteur (matière, logique, animation, son : un seul composant de graphe et un seul
modèle de données, T-EDI-9) se compare et se fusionne **comme une scène** : un nœud est un objet à
identité stable, un lien est un champ de son nœud d'arrivée, un paramètre est un champ.

- **Diff.** `team.change.diff` sur un graphe rend les entrées de `scene.diff` : nœuds ajoutés, retirés,
  déplacés (position dans le graphe), changés (paramètres avant et après), liens ajoutés ou retirés.
  L'éditeur de graphe ouvre une **vue de comparaison** : la version de base et la version courante côte
  à côte, ou superposées ; les nœuds changés surlignés de la couleur de leur sorte de changement ; les
  liens retirés en pointillé. Le cadre suit les nœuds changés un par un (`team.review.step`, §3.11.1).
- **Fusion.** Le pilote de P1 (`t3dd merge-driver`) fusionne le graphe champ par champ, puisque c'est un
  document du moteur. Deux personnes qui changent deux nœuds, ou deux paramètres d'un même nœud,
  n'ont aucun conflit. Un même paramètre changé des deux côtés reste un conflit gardé dans le fichier
  (DEC-188) ; l'écran des conflits (§3.9) l'ouvre **dans l'éditeur de graphe**, sur le nœud.
- **Lien qui ne tient plus.** Une fusion peut laisser un lien vers un nœud retiré de l'autre côté, ou un
  lien entre deux types de broches qui ne s'accordent plus. `team` lance la validation du graphe (celle
  de sa spec propriétaire, par `project.validate`) après la fusion ; une erreur se rattache au nœud
  (T-EDI-9) et l'envoi est refusé tant qu'elle reste.

**Ce que cela demande aux autres specs** (§13.5) : chaque spec qui écrit un document de graphe le range
dans le format des documents du moteur (texte canonique, nœuds à identité stable de 128 bits, liens en
champs), ou bien déclare au pilote de P1 sa propre règle de fusion par format. Ce design ne l'écrit pas
à leur place.

### 3.5 Enregistrer la version, recevoir, envoyer

**« Enregistrer la version »** (`team.version.create`). Arguments : `message` (obligatoire, au moins
`team.version.message_min_chars` caractères), `paths` ou `group` (sinon tout le groupe par défaut),
`coauthors?`. Étapes :

1. Les documents ouverts et changés sont enregistrés (`scene.save`), après accord ; un refus arrête.
2. `project.validate` sur les fichiers choisis (DEC-188) ; une erreur arrête et nomme le fichier.
3. `git add` sur les chemins choisis seulement, puis `git commit -F -` avec une ligne
   `Co-authored-by:` par co-auteur (étude `004` §3.4).

« Enregistrer » (`scene.save`) n'est jamais une version : sauver n'est pas versionner (étude `002`
§3.7).

**L'aperçu de réception** (`team.remote.diff`). `git fetch`, puis `git merge-tree --write-tree HEAD
<distante>` : aucun fichier touché (étude `004` §3.4). Pour chaque document du moteur que git annonce en
conflit, `team` lance `scene.merge {dry_run: true}` sur les trois textes (base, nôtre, leur) : un conflit
de texte que le pilote règle n'est pas un conflit. Le résultat dit : versions entrantes, auteurs,
documents et objets changés par d'autres, **vrais** conflits (objet, champ, deux valeurs), fichiers
lourds verrouillés. Coût : borné par les seuls fichiers changés des deux côtés.

**« Recevoir »** (`team.remote.import`).

1. Des gestes non enregistrés : la commande propose « enregistrer » ou « mettre en réserve » (§3.6), en
   un geste confirmé. Rien ne se perd, rien n'est écrasé (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13).
2. `git merge` (défaut, `team.receive.mode = merge`) ou `git rebase` ; le pilote de P1 fusionne les
   documents. Une session en direct ouverte refuse la réception (`team.session_open`, §3.21).
3. Chaque document ouvert qui a changé sur le disque est rechargé (`scene.reload`), sans relancer
   l'éditeur (D10). Les conflits gardés (`[[merge_conflict]]`) ouvrent l'écran des conflits (§3.9).

**« Envoyer »** (`team.remote.export`).

1. `project.validate` sur les versions à envoyer : conflit gardé, identité en double, référence
   pendante (y compris vers un fichier non envoyé, `EQP-F11`), fichier d'identité d'asset manquant
   (P4). Une erreur arrête.
2. Les verrous LFS sont vérifiés par git au push (`lfs.locksverify`) ; un fichier verrouillé par un
   autre et changé ici est nommé avec son détenteur.
3. Un envoi refusé parce que la distante a avancé propose « Recevoir puis Envoyer ».

**Hors ligne.** Toutes les commandes locales marchent sans réseau. `team.remote.*` rend
`team.remote_unreachable` sans rien perdre ; la pastille du projet le dit.

### 3.6 Branches, réserves, groupes de changements

**Branches.** `team.branch.list`, `create`, `open` (changer de branche), `destroy`, `merge`. Changer de
branche demande les mêmes précautions que « Recevoir » (étape 1). La fusion d'une branche passe par le
pilote de P1.

**Réserves partageables.** Une réserve est un commit rangé sous `refs/t3dd/shelves/<auteur>/<nom>`, pas
une entrée de `git stash` (§11). Elle s'envoie (`team.shelf.export`), se liste chez les autres
(`team.shelf.list {remote: true}`) et se relit avant revue. `team.shelf.restore` la remet par le pilote
de fusion : ses conflits restent des données. `team.shelf.destroy` garde le commit dans le journal des
références de git pendant `gc.reflogExpire`.

**Groupes de changements.** Un groupe nomme un ensemble de fichiers changés, pour enregistrer une
version d'un seul sujet. Il vit dans l'état local de la personne (`.t3dd/local/team/groups.toml`,
ignoré par git, `project.vcs.ignore_patterns`). Un fichier est dans un seul groupe ; un fichier changé
sans groupe va dans le groupe par défaut. Un fournisseur qui a ses listes (Perforce) les reflète
(`capabilities.native_groups`). Hors ligne, rien ne change : un groupe n'est pas un mode (`EQP-F9`).

### 3.7 Espace de travail partiel

Pour un projet qui dépasse un poste : `team.workspace.set {folders}` pose une extraction partielle en
cône avec index partiel ; `team.workspace.get` la lit. Le clonage d'un tel projet se fait sans blobs
(`--filter=blob:none`) quand `team.git.partial_clone` est vrai (étude `004` §3.4). Un document qui
inclut (`include`) un document hors de l'espace donne, à l'ouverture, l'erreur d'inclusion introuvable
de la scène (P1) ; `team` y ajoute `team.workspace_excludes {folder}`, avec la commande qui ajoute ce
dossier à l'espace.

**Après LFS.** Git 2.49 ajoute un **serveur d'objets lourds** (« large object promisor ») : un serveur
annexe qui ne garde que les gros blobs, tirés à la demande ; un clone partiel par taille
(`--filter=blob:limit=<n>`) laisse les gros fichiers sur ce serveur (étude `004` §3.4). C'est une voie
possible pour remplacer LFS plus tard, sans pointeurs dans l'arbre. Ce design la **suit** sans la
prendre : `team.info` dit si le serveur la propose ; le banc `bench/equipe-tres-gros-projet` la mesure
à côté de LFS dès qu'une forge la sert. LFS reste le chemin (DEC-145).

### 3.7.1 Relais des fichiers lourds pour un site éloigné

Un studio sur deux sites ne veut pas tirer 500 Go à travers un océan pour chaque poste. Perforce a son
relais ; ici, **un relais LFS** à nous :

- `t3dd team relay run` lance, sur une machine du site, un service HTTP qui parle l'API de transfert
  de Git LFS. Il garde un cache par empreinte (SHA-256 des objets LFS) sur son disque, borné par
  `team.relay.cache_bytes`, vidé par ancienneté. Un objet absent est tiré une fois du serveur d'origine,
  puis servi à tous les postes du site.
- Les postes pointent vers lui par `lfs.url` dans leur configuration locale (`team.relay.url`, réglage
  utilisateur, écrit par `team.relay.set`). L'envoi passe à travers le relais vers l'origine, qui reste
  la seule vérité.
- **Les verrous ne passent pas par le cache** : le relais transmet chaque appel de l'API des verrous à
  l'origine, sans rien garder. Un relais en panne n'arrête personne : le poste revient sur l'origine
  après `team.relay.fallback_ms`, et le dit.
- Il réutilise le même service que le cache de cuisson d'équipe de P4 (`t3dd-cook-cache`) **seulement
  pour son code d'HTTP et de stockage par empreinte** ; les données restent séparées. C'est une demande
  à P4 (§13.5) ; sans accord, le relais a son propre petit service dans `t3dd_team`.
- `team.relay.status` donne le taux de succès, les octets servis, le 90e centile de durée.

 Défaut : tout le projet (rien de partiel).

### 3.8 Verrous des fichiers lourds (DEC-145)

**Ce qui se verrouille.** Les seuls fichiers qui correspondent à `project.vcs.lfs_patterns` (P1) et que
`.gitattributes` marque `lockable`. Le texte (scènes, réglages, matières, documents d'asset) ne se
verrouille **jamais** : `team.lock.add` sur un tel fichier rend `team.lock_text_refused`.

**Commandes.** `team.lock.add {paths}`, `team.lock.remove {paths, force?}`, `team.lock.list
{paths?, owner?}`, par `git lfs lock`, `git lfs unlock`, `git lfs locks --json`. `force` (rendre le
verrou d'un autre) exige la portée `admin`.

**Lire les verrous par chemin, jamais la liste entière à chaque fois.** Un studio peut avoir des
milliers de verrous. `team` garde un cache par chemin :

| Quand | Ce qui est lu |
|-------|---------------|
| un fichier lourd s'ouvre, s'affiche dans un panneau, ou va être changé | ce chemin seul (`git lfs locks --path=<chemin> --json`), si son entrée a plus de `team.lock.path_ttl_s` secondes |
| après un `team.lock.add` ou `remove` | la réponse de la commande met le cache à jour ; aucune relecture |
| après une réception | les seuls chemins lourds que la réception a touchés |
| en fond | la liste entière, page par page (`--limit`, curseur de l'API), toutes les `team.lock.full_refresh_s` secondes ; elle est comparée au cache, et seuls les **écarts** produisent `team.lock_changed` |

L'API de verrous de Git LFS n'a pas de requête « changements depuis » (étude `004` §3.4) ; la relecture
complète en fond reste donc nécessaire, mais rare et sans coût pour l'image. Un fournisseur qui a une
telle requête (Perforce, Lore) l'utilise (`capabilities.lock_delta`).

**Au premier geste.** `team.lock.on_edit` vaut `ask` (défaut) : un geste qui va changer un fichier lourd
non verrouillé demande « Prendre le verrou ? ». `auto` le prend seul ; `never` ne demande rien. Un
fichier verrouillé par un autre est en lecture seule dans l'éditeur ; la ligne dit qui le tient et
depuis quand.

**Serveur sans verrous.** L'API rend 404 (étude `004` §3.4). `team` rend `team.lock_unsupported` une
fois, le panneau le dit, et rien n'échoue en silence.

### 3.9 L'écran des conflits (DEC-143, DEC-188)

`team.conflict.list` réunit tous les conflits du projet : ceux gardés dans les documents
(`scene.conflict.list`, par document), ceux des réglages (renvoi vers le volet de `editeur-reglages`
L6, sans doublon), et les fichiers lourds en conflit (git les laisse sans fusion).

| Sorte | Ce que montre l'écran | Choix | Commande |
|-------|-----------------------|-------|----------|
| champ d'un document | objet, champ, base, la mienne, la leur ; aperçu dans la vue | base, mienne, leur, valeur tapée | `scene.conflict.set` (P1) |
| objet retiré d'un côté, changé de l'autre | l'objet en fantôme | garder, retirer | `scene.conflict.set` |
| fichier lourd | les deux vignettes (P4) | la mienne, la leur | `team.conflict.set {path, pick}` (`git checkout --ours | --theirs`, puis `git add`) |

**Aperçu dans la vue.** Survoler un choix pose la valeur dans la vue **sans** pas d'annulation ni
écriture ; quitter le survol la retire. Un clic appelle la commande, qui est un pas d'annulation.

### 3.10 L'historique d'un objet

`team.history.read {document, object, field?, limit?, after?}` rend, de la plus récente à la plus
ancienne, les versions qui ont touché l'objet : identifiant, auteur, co-auteurs, date, message, et les
entrées du diff de cet objet (champ, avant, après).

**Index.** Une tâche de fond parcourt `git log -z --format=%H -- <document>` et lance `scene.diff` sur
l'arbre de source pour chaque paire de versions successives. Elle range, par identité d'objet, la liste
des versions qui le touchent, dans `.t3dd/local/team/history/` (ignoré par git), clé : empreinte du
commit. L'index est incrémental : une version neuve coûte un diff. La
liste des versions d'un document vient vite grâce aux filtres de Bloom du graphe des commits (§3.3,
entretien du dépôt) ; sans eux, `team.history.read` le dit (`slow_path: true`) et propose
`team.maintenance.run`. Une requête avant la fin de l'index
rend ce qui est prêt et `partial: true`. Le renommage d'un document est suivi (`--follow`), et l'identité
stable suit l'objet à travers les déplacements et renommages (`scene.md` §3.8).

### 3.11 La revue

**Le rapport.** `team.review.export {base, head, format, images?, out}` écrit, pour une plage de
versions : le diff sémantique de chaque document (forme `text` de `scene.diff`), les assets ajoutés,
déplacés, retirés (P4), le résultat de `project.validate`, la liste des verrous touchés. Formats :
`markdown` (pour le commentaire d'une demande de fusion) et `json` (pour un agent). La commande ne
publie rien : la CI du projet poste le fichier (GitHub, GitLab ou autre). Aucun jeton de forge n'entre
dans le moteur.

**Les images.** Avec `images: true`, l'outil `t3dd` sans fenêtre ouvre la scène de base et la scène de
tête, cadre chaque objet changé (boîte englobante, caméra réglée par `team.review.camera_*`) et rend
deux images côte à côte par objet, jusqu'à `team.review.max_images`. Le rendu passe par le rendu hors
écran déjà prévu (P2, P3) ; une machine de CI sans carte rend `team.review.no_renderer` et le rapport
reste valide sans images.

**Les mêmes contrôles partout.** « Envoyer », la commande au terminal et la CI appellent les mêmes
commandes (`project.validate`, `team.review.export`) : un projet accepté par l'éditeur est accepté par la
CI (`EQP-F12`). La documentation d'usage donne un exemple de tâche de CI, en anglais (`docs/help/en/`).

**Les zones et les relecteurs.** La découpe par zone (`include`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.9, §3.10) suit les
dossiers ; les règles de relecture par dossier (`CODEOWNERS`) restent des fichiers de la forge, décrits
dans la documentation d'usage. `team` ne les génère pas.

### 3.11.1 Relire dans l'éditeur

Unreal a un mode de relecture dans son éditeur. Ici, relire le travail d'un autre se fait dans
l'éditeur, sans changer sa propre branche ni ses fichiers.

- `team.review.open {shelf | version | branch, base?}` ouvre une **relecture** : `team` lit les
  documents de la tête et de la base par `base_text` (aucun fichier de l'arbre touché, aucun changement
  de branche), et les ouvre dans un monde de relecture à côté du monde d'édition, en lecture seule. Les
  fichiers lourds absents sont tirés en fond (LFS, relais).
- **Ce qu'on parcourt.** Une liste des changements (documents, objets, nœuds de graphe, champs),
  `team.review.step {next | previous | entry}` pour aller de l'un à l'autre. À chaque pas : la vue 3D
  cadre l'objet et bascule avant et après (§3.4) ; l'inspecteur montre les champs avant et après ;
  un graphe s'ouvre dans sa vue de comparaison (§3.4.1).
- **Commenter.** `team.review.note.add {entry, text}` attache une note à une entrée (objet, nœud,
  champ). Les notes vivent dans l'état local (`.t3dd/local/team/review/`, ignoré par git). Pour
  les partager, `team.review.note.export` les range en un commit sous `refs/t3dd/reviews/<auteur>/<id>`,
  envoyé comme une réserve ; l'auteur du travail les voit dans sa relecture. `team.review.export` les
  ajoute aussi au rapport de la demande de fusion. `team.review.note.list` les relit. Le texte d'une note est `untrusted` (T-EDI-21).
- **Prendre.** Depuis une relecture, `team.shelf.restore` ou `team.branch.merge` prennent le travail ;
  `team.review.close` ferme le monde de relecture et rend sa mémoire.
- **Coût.** Le monde de relecture n'existe que pendant la relecture ; fermé, il ne coûte rien (D16). Sa
  mémoire est bornée par `team.review.max_bytes` ; au-delà, les documents non visités se déchargent.

### 3.12 Table des chemins (DEC-142, DEC-148)

| Capacité demandée | Windows et Xbox | Linux et Android | macOS, iOS et iPadOS | PlayStation | Autres | Chemin de repli | État |
|-------------------|-----------------|------------------|----------------------|-------------|--------|-----------------|------|
| programme git | Windows : `git.exe` du système ; Xbox : sans objet (éditeur absent) | Linux : `git` ; Android : sans objet | macOS : `git` ; iOS, iPadOS : sans objet | sans objet | — | `team.no_backend` si le programme manque | macOS mesuré ici ; Windows et Linux conçus sans être mesurés |
| moniteur de fichiers de git | intégré | crochet `t3dd fsmonitor-hook` (ou watchman) | intégré | — | — | surveillance de P4 et balayage de filet | macOS mesuré ici ; Linux conçu sans être mesuré |
| relais LFS d'un site | service de l'outil `t3dd` | idem | idem | — | — | l'origine | macOS mesuré ici |
| verrous LFS | programme `git lfs` | idem | idem | — | — | `team.lock_unsupported` | mesuré ici avec un serveur de test |
| session en direct (transport de 028) | QUIC | QUIC | QUIC | — | — | WebSocket (028) | macOS mesuré ici, en bouclage et sur réseau local |
| images de revue sans fenêtre | rendu hors écran D3D12 | Vulkan | Metal | — | — | rapport sans images | Metal mesuré ici |
| fins de ligne et chemins | `.gitattributes` force `eol=lf` (P1) ; chemins en `/` dans les commandes | — | — | — | — | — | conçu sans être mesuré hors macOS |
