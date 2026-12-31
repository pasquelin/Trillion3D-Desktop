# reglages — 3.9 Lire sans coût … 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse (partie 2/2)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

### 3.11 Les fichiers

**Format des fichiers de l'auteur : TOML 1.1** (spécification publiée en décembre 2025,
https://toml.io/en/v1.1.0), identifiant `format = "t3dd.settings.v1"` en tête de chaque
fichier. Choix fait sur les trois critères de DEC-102 (§10), **confirmé par la règle 1 du
banc préparatoire `prep-reglages-formats`** (§12, « Résultats ») : `toml_edit` lit 1 000 clés
en 0,34 ms et 10 000 en 3,5 ms (budgets 2 et 20 ms), change une clé en ne touchant qu'une
ligne pour chaque genre de valeur, et rend la position de chaque valeur et de chaque erreur
de syntaxe. Une clé par ligne, des noms
pointés entre guillemets (`"shadow.atlas_size" = 2048`), triés par le registre quand il
écrit : un changement de valeur est un diff d'une ligne, et deux auteurs qui changent deux
réglages ne se gênent pas à la fusion. **Le fichier du joueur est en JSON** (règle 2 du même
banc, ci-dessous et §12), sous le même identifiant de format, une clé par ligne lui aussi.

| Fichier | Sections | Source |
|---------|----------|--------|
| `settings/project.toml` (projet) | `[values]`, `[select]`, `[platforms] order`, `[profiles.<sélecteur>.<nom>]` | projet |
| `settings/platforms/<nom>.toml` (projet) | `[match]`, `[values]`, `[select]`, `[limits]` | plateforme |
| `settings/profiles/*.toml` (moteur, projet) | `[profiles.<sélecteur>.<nom>]` | profils : n'entrent que par un choix |
| fichier utilisateur, **en JSON** (`settings.json`) | objets `values`, `select`, `meta` (version du jeu, version du format), après la clé `format` | utilisateur |
| un fichier passé à la ligne de commande (`--settings-file`) | `[values]`, `[select]` en TOML (`.toml`), ou `values`, `select` en JSON (`.json`), d'après l'extension ; un jeu livré n'accepte que JSON | session |

**Un seul lecteur de valeurs, dans `t3dd_reflect` (accord final, point 6).** Aucun type de
réglage ne dérive `serde`. Un fichier de l'auteur se lit en deux temps (le fichier du joueur,
en JSON, suit le même schéma avec sa propre syntaxe : ci-dessous) :

1. **la syntaxe** : `toml_edit` analyse le fichier en un arbre où chaque valeur garde son
   **genre** (entier, flottant, booléen, texte, tableau, table) et sa **position** ; c'est
   le même arbre qui sert ensuite à réécrire le fichier sans perdre sa forme ;
2. **le sens** : `t3dd_settings` **parcourt l'arbre** de `toml_edit` et passe chaque valeur,
   avec sa position (`span()`), à **`ReflectReader`** de `t3dd_reflect` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14 et
   §4, `5734fe3`) : un lecteur à événements, **sans `serde`**, qui vérifie les genres
   strictement (un texte n'est jamais un nombre, un flottant jamais un entier, `"On"` jamais
   un booléen), contrôle les bornes en une passe, résout les alias (variantes d'énumération
   comprises), et rend des erreurs qui donnent le chemin du champ, la plage admise et la
   position. **Exigence** : une erreur par entrée fautive, avec le fichier (ou le document),
   la ligne et la colonne, **sans s'arrêter à la première**. L'écriture d'un fichier de
   l'auteur passe par `Reflect::visit`, puis par l'édition de l'arbre de `toml_edit` ; celle du
   fichier du joueur par notre écrivain JSON (ci-dessous), jamais par `toml_edit`.

Les trois garanties (lecture stricte, position de chaque erreur, réécriture sans perte de
forme, cette dernière pour les seuls fichiers de l'auteur) viennent ainsi d'un seul lecteur de
valeurs, partagé avec les commandes et la scène, et d'un seul analyseur de syntaxe TOML.

**Le fichier du joueur, en JSON (règle 2 de `prep-reglages-formats`).** La règle prenait TOML
par `toml_edit` pour ce fichier si `toml_edit` ajoutait au plus 150 Kio au jeu livré par rapport
à `serde_json` seul ; il en ajoute **161,8 Kio** (165 680 octets ; 168,1 Kio en taille des
sections, §12), lus à la lettre de la demande, comme le mainteneur l'a décidé (2026-11-17,
DEC-126). La règle donne alors JSON, « lu par un analyseur qui garde les
positions (à choisir alors), avec le même lecteur de valeurs et les mêmes contrôles ». Ce
design prend, par la décision du mainteneur du 2026-11-18 (§13, questions 7 et 8, DEC-127) :

1. **la syntaxe** : un **petit lecteur JSON à nous**, dans le module `file` de `t3dd_settings`
   (JSON de la RFC 8259, rien de plus : ni commentaire, ni virgule finale), qui produit
   directement les **événements de valeur** de `ReflectReader` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §4 : table, clé,
   liste, scalaire avec son genre et son **empan**). Un nombre sans point ni exposant est un
   entier, sinon un flottant (lu par la bibliothèque standard, `str::parse`, exacte ; un nombre non nul
   qui s'arrondirait à zéro est refusé, comme un nombre trop grand) ; une
   **clé écrite deux fois** dans un même objet est une erreur, avec sa position (`serde_json`
   lu dans une table la garde en silence : F7) ; une erreur de syntaxe rend sa ligne et sa
   colonne ; une erreur de sens ne l'arrête pas : toutes les entrées sont lues, une erreur par
   entrée fautive, comme pour TOML. **Profondeur bornée par le schéma** (invariant
   `player_file_depth_within_schema`) : le lecteur garde une pile explicite, sans appel récursif,
   et refuse (`setting.file_invalid`, avec la position) tout objet ou liste plus profond que
   l'objet du fichier plus la plus grande profondeur d'un type de réglage déclaré, calculée au gel
   du registre depuis les descripteurs de la réflexion ; la pile ne dépasse donc jamais cette
   profondeur, quel que soit le texte. Aucune bibliothèque de plus ;
2. **le sens** : `ReflectReader`, le même que pour TOML, les mêmes contrôles ;
3. **l'écriture** : notre écrivain, une clé par ligne dans l'ordre du registre, flottants par
   `zmij` (déjà lié par `serde_json`, retenu par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), un entier au-delà de ±2⁵³ en
   texte (un lecteur JSON en flottants l'arrondirait ; notre lecteur prend les deux formes). Le moteur réécrit le fichier
   entier (il n'y a ni commentaire ni mise en forme du joueur à garder : JSON n'a pas de
   commentaires), mais **rien de ce qu'il n'a pas appliqué ne se perd** : toute entrée du
   dernier fichier lu qui n'a pas été appliquée telle quelle est **recopiée à l'identique**
   (son nom et le texte d'origine de sa valeur, par l'empan que rend `ReflectReader`), après
   les entrées appliquées du même objet, dans l'ordre où elle a été lue. Cela couvre le nom
   inconnu, le domaine d'un module absent, le réglage retiré du moteur et la valeur refusée
   (hors type ou hors bornes) : chacune reste dans le fichier, non appliquée, jusqu'à
   `setting.file.migrate` (qui la renomme ou l'abandonne, avec son rapport) ou jusqu'à ce que
   le joueur choisisse une valeur pour ce réglage (la valeur refusée est alors remplacée). Une
   entrée sous un **ancien nom** (`renamed_from`) est appliquée au nouveau nom mais **garde son
   ancien nom** dans le fichier : si le joueur change cette valeur, l'écrivain remplace la valeur
   sous l'ancien nom ; seul `setting.file.migrate` renomme, avec son rapport (table ci-dessous).
   Test : `player_file_keeps_unapplied_entries`.

Ainsi **`toml_edit` n'entre pas dans le jeu livré** : la lecture et l'écriture des fichiers de
l'auteur vivent derrière l'option Cargo `author-files` de `t3dd_settings`, **déclarée comme
réglage de build** `setting.author_files` (§3.13, §9) : vrai par défaut (éditeur, outil
`t3dd`, jeu en développement), mis à faux par la préparation d'un jeu livré, aux deux sorties
« test » et « production » (DEC-113 ; la commande de préparation est à `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`,
P7), qui construit `t3dd_settings` sans l'option ; le jeu livré lit la table cuite des sources
de l'auteur (ci-dessous) et le fichier du joueur en JSON. **Sans l'option**, les commandes qui
écrivent un fichier de l'auteur (`setting.project.set`, `setting.project.clear`, et les
écritures de `setting.platform.*` et de `setting.profile.*` : `create`, `set`, `clear`,
`remove`, `match.*`, `order.set`) ainsi que `setting.file.reload`, `setting.file.migrate` et
`setting.file.check` visant un fichier `.toml` restent au catalogue et répondent toutes
`setting.author_files_absent`, avec le message « this build reads no author file
(setting.author_files = false); the player file is the only settings file » ; elles ne font
rien d'autre. Les lectures (`setting.profile.list`, `setting.platform.list`…) répondent sur la
table cuite. Sur le fichier du joueur, `setting.file.reload`, `setting.file.migrate` et
`setting.file.check` marchent dans tous les builds. Le poids et la vitesse de notre lecteur ne sont
pas mesurés : `[à mesurer : bench/reglages, scénario « fichier du joueur », octets ajoutés au jeu
livré par rapport à serde_json seul et temps de lecture et d'écriture de 200 clés]` ; seuils
§12.

**Le format commun avec la scène.** `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.4, §3.16, §10) prend **TOML 1.1** comme ce
design, sous une forme canonique, lu en flux par `toml_parser` ; ce design prend `toml_edit`.
Ce sont deux couches sur **le même analyseur de base** : `toml_edit` 0.25.19 est bâti sur
`toml_parser` 1.1.5 (vérifié par `cargo tree` : une seule `toml_parser`, une seule `winnow`
1.0.5 dans l'arbre). Pourquoi deux couches, et non une :

| | Réglages : `toml_edit` | Scène : `toml_parser` en flux |
|---|---|---|
| taille d'un fichier | quelques dizaines à quelques milliers de lignes | jusqu'à des millions d'objets |
| qui écrit | surtout l'auteur, à la main ; l'outil change une clé à la fois | surtout l'éditeur, en entier, sous une forme canonique |
| ce qu'il faut garder à la réécriture | commentaires, ordre, mise en forme de l'auteur : l'arbre de `toml_edit` le fait | rien de plus que la forme canonique, que l'écrivain de la scène produit seul |
| ce qu'il ne faut pas | perdre une ligne de l'auteur | construire un arbre en mémoire pour 10⁶ objets |

Contrat commun, écrit ici et dans `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : même version de TOML (1.1) ; mêmes versions
de `toml_parser` et de `winnow`, montées ensemble dans un seul lot : `toml_parser` (et
`toml_writer`) **épinglées** dans `[workspace.dependencies]` sur les versions que tire
`toml_edit`, `winnow` **tenue par `Cargo.lock`** (la décision 2 (`177-reglages-decision-002-epinglee-dans-workspace-dependencies.md`) : aucune crate du moteur ne nomme
`winnow`, elle n'a donc pas de clé à elle ; une clé sans crate qui la prend serait refusée par le
contrôle des entrées citées de `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.2 ; `Cargo.lock` n'en garde qu'une version,
celle que tire `toml_parser`, et `cargo tree --duplicates` le vérifie à chaque changement) ; même lecteur de valeurs (`ReflectReader`, à qui la scène passe
les événements de `toml_parser` et ce design les valeurs de l'arbre de `toml_edit`) ; même table de réglages
(`[settings.values]` et `[settings.select]` d'une scène ont le sens de `[values]` et
`[select]` d'un fichier de réglages, §3.4). Une scène lit sa table `[settings]` par son
lecteur en flux et me la remet comme une source préparée (ci-dessous) ; ce design ne lit
jamais un document de scène lui-même.

**La source « scène » (ce que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` demande, §13 de ce design-là).**

- **Seul le document racine d'une piste** porte la source « scène » : c'est la règle de
  `scope = track` de ce design (§3.4), confirmée. Une entrée de la table d'une scène qui vise
  un réglage global est refusée (`setting.source_not_allowed`), gardée dans le document et
  signalée ; les réglages des documents inclus ou instanciés ne s'appliquent pas
  (`scene.settings_ignored`, côté `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`).
- **Validation, une erreur par entrée.** La scène remet sa table `[settings.values]` et
  `[settings.select]` avec, pour chaque entrée, sa position (document, ligne, colonne) ; le
  registre valide chaque entrée par la même fonction que les autres chemins (§3.8) et rend
  une erreur **par entrée** avec cette position. Une entrée refusée n'est pas appliquée ;
  elle reste dans le document, telle quelle (la scène ne réécrit rien). L'entrée d'un
  réglage dont le module est absent est **gardée** et signalée
  (`setting.module_absent_kept`), et reprend effet si le module est ajouté.
- **Quand la table entre dans le registre, et à quel pas elle vaut.**
  - un monde qui **naît** de son document (chargement ou création de la piste) : la table,
    lue et validée par la tâche de fond du chargement, est portée par la commande qui crée la piste
    et donnée à `track_born(track, scene)` par le nœud S2 du lot de service, après qu'il a créé
    le monde (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `f7c95d5` §3.8) ; les copies
    publiées du monde en sont faites avant son premier pas : elle vaut **dès le pas 0** ;
  - une table qui **change dans un document ouvert** (`scene.setting.set`, appliquée à la
    frontière de sa piste, ou document racine relu) : la scène en remet la nouvelle version
    comme source préparée dans la file des réglages ; elle est échangée par la tâche de
    réglages au lot de service suivant, et la version qui en sort vaut à l'**étape 1c du
    premier pas de cette piste qui n'a pas encore commencé** ; le pas d'application est
    relevé (§3.10).
- **Ses réglages** (`scene.*`) se déclarent par la macro, à la forme de §3.3 ; `history.*`
  appartient désormais à `t3dd_command` (accord final, point 10) et s'y déclare.

**Ce que l'essai a vérifié** (projet d'essai hors du dépôt, toolchain 1.99.1) :

- **le parcours de l'arbre**, refait pour cette forme dans un projet d'essai qui ne dépend
  que de `toml_edit` (`parse`, `display`, **sans** `serde`) : un lecteur strict d'essai (à la
  place de `ReflectReader`, qui n'est pas encore écrit) reçoit chaque valeur avec la position
  tirée de son `span()` ; il lit `3`, puis refuse `"abc"` (« found string », ligne 3,
  colonne 23), `2.7` (« found float », ligne 4, colonne 17), `"On"` pour un booléen (ligne 5,
  colonne 20) et `99` hors de 1..=8 (ligne 6, colonne 19) : **quatre erreurs, toutes les
  entrées lues**, aucune conversion ;
- `toml_edit` change une clé dans un fichier commenté et rend un texte où seule la ligne de
  cette clé a changé, commentaires et ordre gardés ;
- `toml_parser` (sans son option `unsafe`, que rien n'active), `toml_writer` et
  `toml_datetime` se déclarent `forbid(unsafe_code)` ; `toml_edit` ne contient aucun
  `unsafe` (lu dans leur source) ; chaîne de `toml_edit` sans l'option `serde` :
  `toml_parser` 1.1.5, `toml_writer` 1.2.0, `toml_datetime` 1.1.3, `winnow` 1.0.5,
  `indexmap` 2.14.2, `hashbrown` 0.17.1, `equivalent` 1.0.3 — ni `serde_core` ni
  `serde_spanned` ; `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses
  ok, sources ok`.

**Lire sans bloquer.** Au démarrage, avant la première frame, l'ordonnanceur n'existe pas
encore quand le registre se gèle (`001-core-sommaire-et-validation.md` §3.7 : faits, `EngineCoreSettings`, `declare`,
fichiers et gel, puis ordonnanceur) : la façade lit et analyse donc les fichiers sur son
thread de démarrage, ce qui n'est pas une frame ; ce temps entre dans le seuil
d'avertissement `setting.freeze_warn_ms`. Ensuite, toute lecture (commande `setting.file.reload`, scène
chargée) se fait en tâche de fond et
arrive à la tâche de réglages comme une source prête à échanger (§3.10). Une frame ne lit
jamais un fichier (D13).

**Écrire sans bloquer, sans perdre.** Une écriture de fichier (`setting.user.set`,
`setting.project.set`, `setting.save`…) est une commande de classe `persist` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.4) : la valeur est posée dans la source par la tâche de réglages, puis le fichier est écrit par
une tâche de fond, dans un fichier temporaire renommé ensuite, la version précédente
gardée par le mécanisme commun de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 (`PersistCtx::replace_file` :
lien dur ou copie, jamais zéro ; `backup.list`, `backup.restore`). Les fichiers de l'auteur sont **édités** par
`toml_edit`, qui garde ses commentaires et son ordre ; si le fichier a changé sur le
disque depuis sa lecture (empreinte de contenu), l'écriture est refusée par
`command.conflict`, avec la commande qui le relit. L'empreinte de la version gardée, lue après
l'écriture, dit si un autre programme a écrit entre-temps : son texte est alors remis en place,
d'un bloc, pour chaque fichier de l'appel. Un texte écrit encore après reste, lui, à sa place.
Chaque fichier de l'appel est tenté, même si une copie gardée est illisible ou si un autre échoue.
La réponse nomme chaque fichier qui n'est pas remis, avec sa copie gardée.
Un fichier que l'appel retire suit la même règle, avec les fichiers écrits par le même appel.
Une fusion écrite dans une de ses trois versions (`out` égal à `base`, `ours` ou `theirs`) aussi.
La fusion lit `out` avant les trois versions, et l'écriture attend ce texte. Elle ne compare aucun
chemin : la règle tient pour un autre nom du même fichier (autre casse, lien), et pour tout `out`.
Un texte refusé n'entre jamais dans le registre, même par l'édition d'un autre fichier.
Deux moments très courts restent hors de vue. Le premier va de la copie gardée au renommage.
Le second va de la relecture du fichier à sa remise en place. Aucun système ne remplace un
fichier à condition de son contenu. Le fichier du joueur est réécrit en entier
par notre écrivain JSON (ci-dessus), avec la même copie de la version précédente et le même
contrôle d'empreinte. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : le contrôle d'empreinte manque au travail de `setting.user.save` ; le lot `reglages-ecriture-admin` le code ; une entrée marquée `admin` qu'une relecture a refusée y est écrite telle que le fichier la tient, jamais depuis la mémoire (la décision 24 (`202-reglages-decision-024-validation.md`) points 5 et 7).

**Le fichier utilisateur garde des choix, pas des différences.** Chaque valeur que
l'utilisateur a **choisie** y est écrite, même égale au défaut du moment ;
`setting.user.clear` la retire (Q-16, `AUT-R27`, CL-26). Il vit hors du projet,
dans le dossier de configuration de l'utilisateur de la plateforme (`~/Library/Application
Support/<studio>/<jeu>/settings.json` sous macOS ; `%APPDATA%` sous Windows ;
`$XDG_CONFIG_HOME` sous Linux), chemin réglable (`setting.user_file`). Un fichier
utilisateur illisible ne fait jamais tomber le jeu : il est signalé, mis de côté sous son
nom suivi de `setting.unreadable_user_file_suffix` et de la date (rien n'est effacé), et le
jeu démarre sur les autres sources. Si le nom choisi pour mettre le fichier de côté est pris
entre-temps, l'opération rend un conflit et n'écrase rien. Un fichier qui est du texte mais pas du
JSON reste à sa place au démarrage. La première écriture le met de côté de la même façon.

**Dans l'éditeur** (précision du 2026-12-26), un fichier du projet refusé en entier arrête le démarrage :
`settings/project.toml`, un fichier de plateforme ou un profil. L'erreur est `engine.file_refused`, avec
le fichier, la ligne et la colonne. La spec 356 de l'éditeur dit la suite.

**Noms inconnus, modules absents, versions** (EX-18, EX-23). À la lecture d'un fichier :

| Ligne | Ce qui se passe |
|-------|-----------------|
| nom inconnu, domaine connu ou inconnu | erreur `setting.unknown` avec le fichier, la ligne, la colonne et les noms proches ; la ligne n'est pas appliquée ; le reste du fichier l'est. Avec `setting.strict_files` (CI), le démarrage échoue ; **renvoi du 2026-12-03** (la décision 26 (`205-reglages-decision-026-global.md`) point 4, validé par DEC-233) : sauf pour le fichier Global, dont une faute n'arrête jamais un démarrage (la CI ne le lit pas, et il ne doit pas empêcher d'ouvrir chacun des projets de la personne) |
| domaine d'un module que le projet ne prend pas | la ligne est **gardée** dans le fichier (jamais réécrite ni effacée), non appliquée, signalée par `setting.file.check` et au journal ; elle reprend effet si le module est ajouté |
| ancien nom (`renamed_from`) | appliquée au nouveau nom ; `setting.file.migrate` réécrit le fichier ; le rapport dit ce qui est renommé |
| réglage retiré du moteur | non appliquée ; le rapport de migration la liste comme abandonnée, avec sa valeur, et la ligne reste dans le fichier tant qu'on ne migre pas |
| valeur hors type ou hors bornes | erreur avec ligne et colonne, la ligne n'est pas appliquée |
| seconde limite de la même clé dans un fichier (un ancien nom à côté du nom courant) | erreur avec ligne et colonne ; la première tient |
| second fichier de la même couche (Global, projet ou utilisateur) | le fichier n'est pas appliqué et une note le dit ; il n'est ni renommé ni effacé ; le premier dans l'ordre des chemins tient |
| valeur au-delà d'une limite de l'appareil (fichier de plateforme ou fait, §3.6) | gardée dans la source et ramenée à la limite à la résolution, avec `setting.clamped` ; ce n'est pas une ligne refusée : `setting.strict_files` n'arrête pas le démarrage, la CI ne tournant pas sur la machine du joueur ; `setting.machine.check` montre ces valeurs machine par machine |
| `format` plus récent que le moteur | `setting.file_version_too_new` : le fichier n'est pas lu, et n'est jamais réécrit par un moteur plus ancien |

Les fichiers de l'auteur sont édités en place par `toml_edit` : ces lignes y restent d'elles-mêmes.
Le fichier du joueur est réécrit en entier, et tient la même promesse par recopie : chaque ligne
non appliquée de cette table (nom inconnu, module absent, réglage retiré, valeur refusée) est
recopiée à l'identique, et une entrée sous un ancien nom garde ce nom, jusqu'à
`setting.file.migrate` et son rapport (§3.11, « Le fichier du joueur », point 3 ;
`player_file_keeps_unapplied_entries`).

**Dans un jeu livré**, il n'y a pas de dossier de projet : les sources projet et
plateforme et les profils arrivent comme une **table déjà validée** (noms résolus en
identifiants, valeurs typées, positions d'origine gardées pour la provenance), produite au
build ; sa forme cuite est à `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (P4) et `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7). Seul le
fichier utilisateur est lu et écrit comme texte par le jeu livré, en JSON, sans `toml_edit`
(option `author-files` éteinte, ci-dessus).

**Partagé ou local** (seconde passe, DEC-145). Ce que
l'équipe partage se versionne ; ce qui appartient à une personne ne se versionne jamais, sinon il
part dans git et ne s'en retire pas proprement :

| Fichier | Partagé ou local | Où | Dans git |
|---------|------------------|----|----------|
| `settings/project.toml`, `settings/platforms/*.toml`, `settings/profiles/*.toml`, la table `[settings]` d'une scène | **partagés** : la règle du jeu, les choix de l'auteur | le projet | oui ; une clé par ligne, triée, fusionnée par clé (ci-dessous) |
| le fichier utilisateur d'un **hôte de développement** (éditeur, outil, jeu lancé par l'outil) | **local** : les essais d'une personne sur ce projet | `<dossier de configuration de l'utilisateur>/t3dd/projects/<identité du projet>/settings.json`, hors du projet : un projet par fichier, pour qu'un réglage essayé sur l'un ne fuie pas sur l'autre | non |
| le fichier utilisateur d'un **jeu livré** | **local** : les choix du joueur | `<studio>/<jeu>/settings.json` (inchangé) | — |
| l'état de l'éditeur (disposition des fenêtres, derniers fichiers, sélection) | **local**, et **pas un réglage** : un état de l'interface (P3b) | `.t3dd/local/` dans le projet | non : `.t3dd/` est dans le `.gitignore` que `project.create` écrit (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, DEC-145) |
| le schéma des réglages (ci-dessous) | **dérivé** : il se recalcule | `.t3dd/schema/settings.schema.json` | non |

Test `dev_user_file_is_per_project_and_outside` (L3) : deux projets ouverts l'un après l'autre
gardent deux fichiers utilisateur distincts, aucun sous le dossier du projet.

**Fusionner un fichier de réglages par clé** (seconde passe, DEC-143 :
les mêmes règles pour tout fichier de projet versionné). Une clé par ligne ne suffit pas : deux
auteurs qui changent deux réglages **voisins** font deux lignes voisines, que git rend en conflit,
comme deux champs voisins d'une scène. La fonction `file::merge3` (L3) fusionne trois versions d'un
fichier de l'auteur **par nom de réglage** et par section (`[values]`, `[select]`, profils,
plateformes, `[match]`, `[limits]`) : changée d'un côté, elle passe ; changée des deux côtés vers
deux valeurs, la nôtre reste et le conflit est rangé dans une table `[[merge_conflict]]` du même
fichier (`name`, `base`, `ours`, `theirs`), comme le décide DEC-188 (le conflit se garde dans le
fichier, qui reste valide et s'ouvre ; `project.validate` de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.2 refuse un projet qui
en garde un) ; le fichier reste du TOML valide, ses commentaires et
son ordre gardés par `toml_edit`. `setting.file.check` liste les conflits restants,
`setting.strict_files` (la CI) refuse un fichier qui en garde, et `setting.project.set` sur le nom
en cause règle le conflit et retire l'entrée. Le pilote de git `t3dd merge-driver` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§3.12.1) l'appelle pour un fichier de format `t3dd.settings.v1` ; `setting.file.merge` le fait par
commande. Le fichier du joueur, local, ne se fusionne pas. Tests `settings_merge3_disjoint_keys_clean`,
`settings_merge3_same_key_listed`, `settings_merge3_keeps_comments` (L3).

**Le schéma écrit dans le projet** (seconde passe, T-REG-4, DEC-154, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
R6). `setting.schema.generate {path?}` écrit le schéma JSON 2020-12 de `setting.get_schema` (§3.14)
dans `.t3dd/schema/settings.schema.json`, à la création d'un projet et à son ouverture par
l'éditeur ; chaque fichier de l'auteur que le moteur crée porte en première ligne la directive
`#:schema ../.t3dd/schema/settings.schema.json` (chemin relatif au fichier ; **renvoi du 2026-12-03**,
La décision 26 (`205-reglages-decision-026-global.md`) point 4, brouillon, à valider par l'agent qui conduit : sauf le fichier Global, hors de tout
projet, pour qui un chemin relatif au projet n'a pas de sens et qui tient des réglages de plusieurs
projets), que `toml_edit` garde aux éditions suivantes : coloration, complétion et erreurs dans tout éditeur de TOML qui la lit
(Tombi : https://tombi-toml.github.io/tombi/docs/json-schema). Les fichiers de
l'auteur s'écrivent en TOML 1.0 (comme la scène, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4) ; le lecteur accepte le 1.1. Tests
`schema_file_validates_all_shipped_files` (tout fichier livré, dont ceux de `p1-simulation`, valide
contre le schéma écrit, par un validateur JSON Schema de test, `jsonschema`) et
`author_file_written_is_toml_1_0` (L3, L4).

### 3.12 La ligne de commande

`--set nom=valeur` (répétable ; `--set nom@piste=valeur` pour un réglage `scope = track`
et une piste nommée au lancement), `--settings-file chemin` et `--fact nom=valeur` (mode
développement ; c'est ainsi qu'un test lance un hôte sur une machine synthétique, §3.6). Elles écrivent dans la source **session**, avant le gel du registre, dans
l'ordre des arguments, par la même fonction que les autres chemins (§3.8) : une valeur
fausse fait échouer le lancement avec le statut 2 de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1 et un message
qui donne la plage admise. Choisir un profil est un `--set` de son sélecteur. La provenance
dit « session, ligne de commande, argument n » (Q-17). Dans un jeu livré, seuls les
réglages `writer = player` sont acceptés (§3.8 ; décidé par le mainteneur, §13, question 4).
`--settings-file` lit le format que nomme l'extension du fichier, `.toml` ou `.json` (casse
ignorée) ; toute autre extension, ou aucune, fait échouer le lancement avec le statut 2 et le
code `setting.file_format_unknown`, dont le message nomme le fichier et les deux extensions
admises (le moteur ne devine pas un format au contenu). Un jeu livré, qui n'a que le lecteur
JSON (§3.11), refuse un fichier `.toml` de la même façon, avec `setting.author_files_absent`.

**Un fichier a un seul nom pour le registre.** `setting.file.reload`, `setting.file.migrate`,
`setting.file.check` et `setting.diff` reconnaissent un fichier lu par le registre, même écrit
autrement (autre casse, lien symbolique). Les deux dernières le lisent comme sa propre source.
La préparation dans le lot de service (S2) compare seulement les textes. Pour un chemin qu'aucun
texte ne reconnaît, la tâche de fond demande au disque si les deux chemins nomment le même fichier
(`StorageOp::SameFile`). Le moteur ne suppose jamais que le disque ignore la casse : sous
Windows et Linux, c'est un choix de chaque dossier. Le disque répond par le chemin résolu, puis,
sous Unix, par le numéro de périphérique et le numéro de fichier d'un fichier à un seul nom. Deux
liens durs restent deux fichiers : écrire l'un laisse l'autre. La commande travaille et répond
ensuite sous le chemin que le registre connaît.

`setting.profile.create` et `setting.profile.set` suivent la même règle pour leur argument `file`.
Un profil écrit dans un fichier déjà lu va dans ce fichier : un fichier n'est jamais deux sources.

Un hôte sans le fichier commun à tous les projets refuse ce fichier sous tous ses noms. La tâche de
fond le demande au disque avant toute lecture : `setting.file.reload`, `setting.file.migrate`,
`setting.file.check`, `setting.import` et `setting.diff` répondent `setting.all_projects_absent`.

**Un lien symbolique reste un lien.** Quand un fichier de réglages est un lien, une écriture ou une
migration change le fichier que le lien nomme. Le lien n'est jamais remplacé par un fichier, sauf si
sa cible n'existe pas.

**Choix du mainteneur (2026-12-20) : une écriture ne sort jamais du dossier du projet par un lien.**
Quand la cible résolue d'un lien est hors du dossier du projet, l'écriture, la migration et le
retrait sont refusés, avant tout effet, avec un message clair qui nomme le fichier demandé et sa
cible. Le fichier hors du projet reste intact. La raison : un projet reçu d'ailleurs peut porter un lien vers un fichier de
l'utilisateur. L'éditeur suit déjà cette règle pour une scène. Le fichier commun à tous les projets
n'est pas concerné : il vit dans le dossier de l'utilisateur, qui est son propre dossier.
Le refus porte le code `command.link_outside_project`. Il vaut aussi pour un fichier sous un
dossier du projet qui est un lien vers l'extérieur. La spec des commandes 004 dit où le stockage le
vérifie.

### 3.13 Les réglages de build

Un réglage de build reste un réglage : déclaré, décrit, borné, lisible par commande ; sa
valeur se change par la configuration du build, jamais en éditant le code. Deux formes :

- un **choix ou un booléen** devient une **option Cargo** de la crate qui le déclare
  (`math.deterministic` → l'option `deterministic` de `t3dd_math`), choisie par le
  manifeste du jeu ;
- une **valeur numérique** est lue à la compilation dans la configuration de Cargo du
  projet (section `[env]`, écrite par la commande `project.build_setting.set` de l'outil
  `t3dd`),
  par `option_env!` et une analyse en fonction constante, avec le défaut déclaré quand
  elle manque. L'essai l'a compilé et lancé sur 1.99.1 : `u32::from_str_radix` est
  utilisable en contexte constant, une valeur fausse arrête la compilation, et Cargo
  recompile la crate quand la variable change (constaté : 4 096 puis 8 192).

Le réglage de build de ce design est **`setting.author_files`** (§9) : l'option Cargo
`author-files` de `t3dd_settings`, vraie par défaut, posée à faux par la préparation d'un jeu
livré (DEC-113, P7), jamais par le manifeste d'un jeu à la main. Il passe au build pour **ce
qu'il retire du jeu livré** (DEC-101 : ce qui ne sert pas n'y est pas), mesuré par F6 de
`prep-reglages-formats` (161,8 Kio dans un programme d'essai minimal, §12), et non pour le coût
d'une lecture chaude : la règle ci-dessous ne s'y applique pas. Il se lit par `setting.get`
comme tout réglage ; l'écrire à l'exécution rend `setting.build_time`.

**Une seule écriture dit les deux valeurs.** La déclaration porte le défaut
(`default = …`) et la valeur que ce build a compilée :
`takes_effect = build(value = …, reason = "…")`. La crate qui lit la constante donne cette même
constante à `value`. La dérivation refuse un réglage de build sans `value`, ou dont le défaut
vient d'une règle ou du système. Le registre tient la valeur compilée : `setting.get`,
`setting.list` et l'éditeur la montrent. `setting.describe` et le schéma gardent le défaut
déclaré. La provenance est `default` quand les deux valeurs sont égales, et
`default, by the build` sinon. L'éditeur montre le réglage en lecture seule et dit que le build
le fixe.

**La crate qui montre la valeur la prouve aux deux bornes** (issue 55). La constante vit
parfois dans une autre crate que le réglage qui la montre : `task.throttle.probe_pieces` est lu
par `t3dd_topology`, et montré par les réglages de `t3dd_tasks`. L'étape `build-settings`
(`dev.build_settings.check`) joue donc aussi les essais d'une crate qui déclare un réglage fixé
par le build (`takes_effect = build(…)`) dont la clé est celle d'un réglage de build d'une autre
crate, avec la variable de ce réglage. La clé se lit comme la dérivation l'écrit : le domaine
de l'ensemble (`#[settings(domain = "…")]`) et le nom du champ, ou celui que donne
`#[reflect(rename = "…")]`, joints par un point. L'outil la cherche dans les fichiers où Cargo
lit le code de la crate, et dans ceux où ses cibles commencent. Choix de la voie : l'essai
`the_settings_of_the_build_say_the_constants_compiled` reste dans `t3dd_tasks`, seule crate qui
voit à la fois la constante et le réglage ; aucune liste n'est écrite dans l'outil. La même règle
fait jouer `t3dd_engine`, qui montre des réglages de build de `t3dd_command`, `t3dd_reflect` et
`t3dd_profiling`.

**`memory.allocator` montre l'allocateur que le programme installe.** Aucune crate ne voit la ligne
`install_engine_allocator!` du programme. Cette ligne écrit aussi la constante `ENGINE_ALLOCATOR`.
Le programme la donne à `EngineBuilder::allocator`, avant le départ de l'hôte. Le compilateur
signale un programme qui oublie de la lire. Un programme sans cette ligne montre `system` :
c'est l'allocateur sur lequel il tourne. `memory.info` lit la même valeur.

**La frontière entre chaud et build se mesure** (lue avec DEC-130 : tout gain lisible compte).
Un réglage lu dans une boucle chaude passe au build dès que le banc `bench/reglages`, scénario
« build contre exécution », montre que le lire comme constante est plus rapide que le lire comme
champ **au-delà du bruit du banc** (règle de DEC-103), quelle que soit la taille du gain (par
exemple parce qu'une constante permet de dérouler une boucle ou de retirer une branche). Chaque
forme gagnant sur un point (le champ garde le changement à chaud, la constante la vitesse), on
cherche d'abord à **combiner** les deux, comme DEC-130 le demande : lire le champ une fois avant
la boucle, ou choisir avant la boucle entre deux versions de la boucle compilées pour les valeurs
utiles ; le réglage ne passe au build que si aucune combinaison ne rattrape l'écart au-delà du
bruit. Un écart dans le bruit garde le réglage à chaud, et se remesure. Sans cette mesure, un
réglage est à chaud. L'ancien seuil de 2 % du temps de la boucle, qui protégeait la forme à
chaud, tombe avec DEC-130.

### 3.14 Le schéma : formulaires de l'éditeur, vocabulaire des agents

`setting.get_schema` rend un document **JSON Schema 2020-12** de tous les réglages présents,
**construit une fois** au gel du registre, mis en cache avec son empreinte (comme le
catalogue des commandes) :

- par réglage : le schéma de son type, écrit par le rédacteur de schémas unique de
  `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` (§3.3.1) à partir des descripteurs de la réflexion et des attributs
  `range`, `length`, `pattern`, `unit` ; puis les métadonnées propres aux réglages, en
  mots-clés d'annotation (`x-t3dd-default` et `x-t3dd-default-origin`, `x-t3dd-sources`,
  `x-t3dd-writer`, `x-t3dd-takes-effect`, `x-t3dd-group`, `x-t3dd-module`,
  `x-t3dd-rebuilds`, `x-t3dd-since`) ;
- l'arbre des domaines et des groupes, qui donne à un formulaire ses sections ;
- les sélecteurs, leurs profils et la **table exacte de ce que chaque profil écrit** (la
  notion de la table des écritures par niveau de Trillion3D) ;
- deux formes, comme le catalogue des commandes : `index` (noms, types, bornes, une ligne
  de description) et `full` (descriptions complètes), pour que le premier chargement de
  l'éditeur ou d'un agent reste petit (leçon de Trillion3D : 738 Kio ramenés à 215 Kio en
  séparant les aides).

L'éditeur (P3b) construit tous ses formulaires de réglages depuis ce document, sans
formulaire écrit à la main, et la validation qu'il fait en direct est un `setting.set` en
essai à blanc : il ne peut pas annoncer une borne que le registre n'applique pas. La page
de manuel des réglages (`docs/help/en/settings/settings.md`, en anglais) est générée du même
document : l'aide ne peut pas dériver du code (piège vu dans Trillion3D).

**Reproductible (REG-10).** `setting.export` rend l'ensemble des valeurs effectives avec
leur provenance (format `t3dd.settings.v1`, section `[values]`, plus les faits) ;
`setting.import` le réapplique dans la session. La commande de chaque banc enregistre
`setting.export` à côté de ses résultats ; deux exports se comparent par `setting.diff`.

**Texte non fiable** (seconde passe, DEC-152, T-PIL-5). Une valeur `SettingText` ou une liste de
textes peut venir d'un fichier, d'une scène, d'une session ouverte par un agent : dans les résultats
de `setting.export`, `setting.get`, `setting.source.list` et `setting.list`, chaque valeur de texte
et chaque position de fichier citée sont marquées `untrusted` par le rédacteur de schémas
(`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.4) ; une description de réglage vient du code, jamais d'un fichier. Test
`export_marks_file_texts_untrusted` (L4).

Une borne qui est un fait (`fact_limit`, §3.3) n'entre pas dans `minimum` et `maximum`,
qui restent la plage déclarée : le schéma est figé et vaut pour toutes les machines ;
l'annotation `x-t3dd-fact-limit` nomme le fait, et `setting.describe` dit la limite de
cette machine (la décision 20 (`198-reglages-decision-020-validation.md`) point 13).

Les deux plafonds du registre (`setting.max_text_bytes`, `setting.max_list_items`) suivent la
même règle, car leur valeur change après le gel. `maxLength` et `maxItems` portent la plus haute
valeur que le plafond peut prendre, lue dans sa déclaration, ou la borne du réglage si elle est
plus étroite. L'annotation `x-t3dd-capped-by` nomme le réglage du plafond. Le registre refuse ce
qui dépasse le plafond en vigueur, et son refus nomme ce plafond et ce réglage.

### 3.15 Aucune valeur de comportement en dur

Deux contrôles, l'un automatique, l'autre humain.

**Automatique : `dev.hardcoded.check`** (commande de l'outillage du dépôt, `xtask`, domaine
`dev`, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.14), lancée par `tools/check.sh` et par la CI. Elle analyse le
code Rust du moteur avec `syn` (option `full`, `visit`) et refuse tout **littéral
numérique** en position d'expression, sauf :

| Admis | Pourquoi |
|-------|----------|
| les attributs de déclaration (`#[setting(...)]`, `#[range]`, `#[length]`…) | c'est la déclaration elle-même |
| l'initialiseur d'un `const` ou d'un `static` dont la documentation commence par `Fixed (<sorte>):` avec l'une des quatre sortes de la règle n°4 (`math`, `format`, `standard`, `structure`) et une raison | une constante nommée et justifiée (règle n°4, « Ce qui reste une constante ») |
| les littéraux de la liste admise (`dev.hardcoded.allowed_literals`, défaut `0` et `1`) | un compteur qui démarre, un pas d'index ; pas une valeur de comportement |
| un littéral binaire ou hexadécimal opérande d'une opération de bits | un masque ou un décalage écrit en clair est un invariant de structure lisible |
| le code de test (`#[cfg(test)]`, `tests/`), les bancs et les exemples | hors du moteur livré |

Un tableau de taille littérale dans un type (`[u8; 32]`) doit passer par une constante
nommée et justifiée. **Le contrôle bloque** (DEC-108, question 5) : un littéral refusé fait
échouer l'étape `hardcoded` de `tools/check.sh` et la CI, donc la fusion du lot. Qu'il entre
bloquant dès le lot d'outillage LT de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, sans période où il ne ferait qu'avertir, est un
choix de l'architecte, conforme à l'option (a) que le mainteneur a retenue, et confirmé par lui
(DEC-224, question 9 (a)). Le taux
de fausses alertes sur le code de P1 se mesure au premier lot qui l'active `[à mesurer :
dev.hardcoded.check sur le code de P1]` ; il ne retarde pas le blocage : une fausse alerte se
lève par une constante nommée et justifiée, ou par la liste admise, qui est un réglage, donc
chaque ajout se discute et se trace.

**Humain : la relecture de conformité** garde ce qu'un outil ne peut pas juger : une
constante nommée « structure » qui est en fait un choix de comportement ; une valeur cachée
dans un calcul (`n / 2` où le 2 est une politique) ; un booléen littéral qui choisit un
comportement (`with_retry(true)`) ; un texte qui porte un comportement (un nom de fichier
par défaut) ; un défaut dont l'`origin` ne dit pas la vérité.

**DEC-105 dans C-9, sans exception.** Le test `every_setting_states_machine_dependence`
parcourt la table figée des déclarations (`SettingSetDecl`) de **toutes** les crates du
moteur, des trois compositions de modules, **y compris l'ensemble `EngineCoreSettings` que
la façade déclare pour les crates de couche 0, et l'ensemble `CommandCoreSettings` qu'elle
déclare pour `t3dd_command` (§3.3)** (`memory.*`, `journal.*`, `name.*`, `id.*`,
`module.*`, `engine.*`) et les réglages à clé développés au gel : il **échoue** pour tout
réglage qui n'a ni `machine = none` ni défaut `derived(…)`, en nommant le réglage, sa crate
et l'ensemble qui le déclare. La macro le refuse déjà à la compilation ; le test le vérifie
quand même sur la table, pour qu'une déclaration écrite autrement (un ensemble construit à
la main par la façade, un réglage à clé, un jeu) ne passe pas à côté. Un défaut dérivé doit
aussi tenir dans ses bornes sur chaque machine synthétique (§3.6), dans les mêmes crates.

**Couverture (C-9, REG-13).** Le test `settings_coverage` parcourt toutes les déclarations
de toutes les crates du moteur, `EngineCoreSettings` et `CommandCoreSettings` de la façade
comprises, pour les trois compositions de modules du test de parité
de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§12) : chaque réglage a un défaut dans ses bornes et son `origin`, des
bornes, une unité, une description, au moins une source autre que le défaut, un `writer`,
un moment d'effet (et sa raison s'il n'est pas immédiat), un groupe ou `group = none`,
`machine = none` ou un défaut dérivé ; son défaut tient dans ses bornes **sur chaque
machine synthétique de §3.6** et pour chaque profil d'hôte ; il se lit et s'écrit par le
terminal, par MCP et par UTCP (aller-retour `setting.set` puis `setting.get` sur chacune,
par le banc de parité de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) ; et `setting.describe` rend son schéma. Le
résultat est un rapport (`setting.coverage.check`) que le rapport de chaque chantier
recopie, avec la liste des `to_measure` et celle des `machine = none` dont l'origine est
une mesure sur la machine de mesure (à relire, DEC-105).

### 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| tous | la macro `Settings`, les six sources, les trois moments, les défauts dérivés et la table des machines synthétiques, les codes `setting.*`, le contrôle des valeurs en dur, le test C-9 | la liste de ses réglages, leurs défauts et la règle de chacun qui dépend du matériel, dans sa table « Réglages » |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | l'ensemble de réglages de la façade pour les crates de couche 0 (`EngineCoreSettings`), et `CommandCoreSettings` pour `t3dd_command` (§3.3) ; l'appel `settings_changed` (nœud S3) ; la tâche de réglages (nœud S1) et la file des réglages ; les faits du socle, dont la mémoire permise et la pression | voir §13 |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | les versions de réglages à appliquer à l'étape 1c ; l'adresse `nom@piste` ; le relevé des pas d'application | la file datée de chaque piste, l'étape 1c, le rejeu |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | les défauts dérivés de `task.*`, recalculés quand la topologie change | `Scheduler::apply`, la relecture de la topologie |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (pistes appariées, DEC-136) | les valeurs imposées d'une piste `mirror`, posées au même pas que chez son autorité ; l'empreinte des réglages `simulation` (§3.17) | l'appariement, la marche liée |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | des ensembles publiés comme ressources, mis à jour à l'étape 1c | les ressources, leur marque de version, la réflexion et son lecteur de valeurs |
| `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | les commandes `setting.*` et le sujet `setting.changed` dans la forme de son §3.11 | voir §13 |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3) | sélecteurs, profils, groupes, faits, limites, schéma des écritures par profil | le contenu des niveaux, la mesure de la machine, l'adaptation en cours de jeu |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | le sens de la source « scène » et la validation des valeurs | leur stockage dans le document, les commandes `scene.setting.*` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (P3b) | le schéma, les commandes, la provenance | les formulaires |
| `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8b) | `setting.export` et le schéma | la table de correspondance avec Trillion3D (§8, « Export web ») |

