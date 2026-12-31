# reglages — 3. Architecture … 3.8 Écrire : validation, droits, réponses (partie 1/2)
Index : [reglages.md](163-reglages-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 déclarations (code)      fichiers (tâches de fond)      faits de la machine      commandes setting.*
 #[derive(Settings)]      projet · plateformes ·         (topologie, énergie,     (`scope = global`)
        │                 profils · utilisateur ·        P2 : GPU, écran)              │
        │                 scènes de chaque monde               │                       │
        ▼                         ▼                            ▼                       ▼
 ┌──────────── t3dd_settings : le registre — UN propriétaire, tenu par le conducteur ────────────┐
 │ déclarations figées · six sources · profils et sélecteurs · faits, limites, défauts dérivés   │
 │ quand quelque chose l'attend : il entre dans le nœud S1 d'UN lot de service, qui résout ce    │
 │ qui a changé et rend une VERSION v : les champs changés, globaux et par monde                 │
 └───────┬───────────────────────────────┬───────────────────────────────┬───────────────────────┘
         │ S1 dépose v dans la file      │ nœud S3 du même lot :         │ setting.changed
         ▼ datée de chaque piste          ▼ settings_changed des modules  ▼ (abonnés externes)
 piste A : frontière du pas suivant, étape 1c : applique v à SES ressources publiées
 piste B : idem, à son propre pas — les systèmes de chaque monde lisent un champ ordinaire
```

Le registre est **une donnée à un seul propriétaire**. Il n'appartient à aucun monde :
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fait avancer plusieurs mondes en parallèle, chacun sur sa piste, et deux
frontières de pas peuvent tomber au même instant sur deux workers. Le registre vit donc
avec la façade, **tenu par le conducteur** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5) ; quand une écriture, une
source relue ou un fait nouveau l'attend, il part, possédé, dans le nœud S1 « registre des
réglages » d'**un**
lot de service (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8),
comme un monde part dans un lot : à tout instant, un seul code peut l'écrire, et le
compilateur le garantit par la propriété, sans verrou. La tâche rend au conducteur une
**version** numérotée des valeurs changées ; chaque monde l'applique à la frontière de
son pas suivant. Ce qui est lent (lire, analyser, écrire un fichier) se fait dans d'autres
tâches de fond et arrive au registre comme une valeur prête à échanger.

### 3.2 Module au choix ou socle (DEC-101)

`t3dd_settings` et `t3dd_settings_macros` sont du **socle**, toujours présents : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.2 les y range, et la règle n°4 ne peut pas dépendre d'un choix de projet. Rien n'est
« éteint » : sans écriture, sans fichier qui change et sans fait qui change, le registre ne
fait **aucun travail** par frame (il n'a pas de tâche à lui ; c'est la file de commandes
qui reste vide). Ce qu'il pèse dans un jeu livré est tenu au plus bas : la lecture des
fichiers de l'auteur (`toml_edit`, 161,8 Kio mesurés par `prep-reglages-formats`, §12) est
derrière l'option `author-files`, que la préparation d'un jeu livré éteint ; le jeu livré ne
garde que le lecteur JSON du fichier du joueur (§3.11).

Les réglages d'un **module** suivent l'état du module (`007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.2, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.7) :

| État du module | Ses réglages | Ce que reçoit l'appelant |
|----------------|--------------|--------------------------|
| absent du projet | **n'existent pas** : ni dans le registre, ni dans le schéma, ni dans les trois surfaces | `command.module_absent`, avec le module et la commande qui l'ajoute (`project.module.add`). Une ligne d'un fichier qui les nomme est **gardée** dans le fichier, non appliquée, et signalée (§3.11) |
| pris, éteint | existent, se lisent, s'écrivent ; `setting.describe` et `setting.get` disent `module_state: off` | l'écriture est faite et rend l'avertissement `setting.module_off` : la valeur prendra effet quand le module s'allumera |
| pris, allumé | existent | le résultat |

Un module éteint ne prend aucune mémoire **à lui** pour ses réglages : sa structure
résolue est tenue par le registre (sa taille, plus un en-tête de version et de bits
changés : `[à mesurer : bench/reglages, scénario « gel », mémoire par ensemble]`), et n'est
publiée dans le monde que quand le module démarre (§3.9).

### 3.3 La déclaration

Un réglage se déclare **une fois**, comme un champ d'une structure Rust, dans la crate qui
s'en sert. La structure **est** ce que lisent les systèmes (§3.9) : il n'y a pas de
seconde définition à tenir à jour.

```rust
/// Shadow map settings of the `shadow` module.
#[derive(Settings, Reflect)]
#[reflect(name = "shadow.settings", version = 1, default)]   // `default`: the Default that `Settings` generates
#[settings(domain = "shadow", group = "shadow_budget", check = shadow_settings_valid)]
pub struct ShadowSettings {
    /// Edge length of the shadow atlas: a rule on the memory the GPU may use, never a number.
    #[reflect(range(256..=16384), unit = "px")]
    #[setting(default = derived(atlas_edge_rule, reads = ["gpu.memory_bytes", "memory.allowed_bytes"]),
              origin = "fact: gpu.memory_bytes (P2), memory.allowed_bytes",
              sources = "project, platform, user, session", writer = player,
              takes_effect = reload(module, reason = "the atlas is allocated when the module starts"))]
    pub atlas_size: u32,

    /// Cascades of the directional light, per world. A quality choice the player tunes; what
    /// a weak device can afford is bounded by a device limit, not by this default.
    #[reflect(range(1..=8), unit = "cascades")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a visual choice, not a capacity; device limits bound it",
              scope = track, sources = "project, platform, scene, user, session", writer = player)]
    pub cascades: u8,
}

/// Workers of the frame family (005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md): a rule on the machine, never a number.
#[derive(Settings, Reflect)]
#[reflect(name = "task.settings", version = 1, default)]
#[settings(domain = "task", group = none)]
pub struct TaskSettings {
    /// Workers that run the frame graph.
    #[reflect(range(0..=4095), unit = "workers")]
    #[setting(default = derived(frame_workers_rule, reads = ["cpu.levels"]),
              origin = "fact: 005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md §3.3", sources = "project, platform, user, session",
              writer = author)]
    pub frame_workers: u32,
}
```

| Élément | Sens | Vérifié par |
|---------|------|-------------|
| nom | `domaine.chemin`, d'après `domain` et le nom du champ ; une structure imbriquée ajoute un segment (`shadow.cascade.split`) ; grammaire de `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.3 (minuscules, chiffres, `_`, segments par `.`, 64 caractères au plus) | la macro ; le registre au gel (unicité, domaine possédé par le module ou le socle) |
| type | une liste fermée : `bool`, entiers de 8 à 64 bits, `f32`, `f64` (finis), un choix (énumération qui dérive `SettingChoice`), `SettingText` (texte borné), `SettingList<T>` (liste bornée d'éléments d'un type admis), petits vecteurs de `t3dd_math`, réglage à clé (`KeyedSetting<T>`, ci-dessous) ; **depuis la seconde passe** (DEC-181) : **`Rate`**, la cadence rationnelle de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`core-L1`), écrite `"24000/1001"` ou `120` (qui vaut 120/1), bornée par deux cadences (`range("1/1"..="1000/1")`), comparée exactement (jamais en flottant), et **`ColorSpace`**, le choix d'espace colorimétrique de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, dont la liste des valeurs est celle du type ; et la **forme facultative `Option<T>`** (seconde passe, demandée par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` pour `frame.output.rate_hz`, « vide, ou une `Rate` ») sur tout type de la liste sauf `SettingList<T>` (une liste vide le dit déjà), `KeyedSetting<T>` et une autre forme facultative (pas d'`Option<Option<T>>`) : la valeur **vide** (`None`) est une vraie valeur, qu'une source peut poser et qui bat les sources plus faibles, à ne pas confondre avec une entrée **absente** (la source ne dit rien, la suivante décide ; `setting.reset` retire l'entrée). Texte : la valeur vide s'écrit `{}` (table en ligne vide) dans un fichier TOML, `null` en JSON (fichier du joueur, commandes, MCP, UTCP) ; une valeur présente s'écrit comme son type. Schéma : `anyOf` du schéma du type et de la forme vide (`{"type": "null"}` pour JSON, une table sans clé pour TOML) ; les bornes, les choix et l'unité ne portent que sur la valeur présente. Un défaut, fixe ou dérivé, peut être vide ; une règle dérivée rend alors `None` | la macro refuse tout autre type, et en particulier tout type à mutabilité intérieure (cellule, atomique) : la lecture d'un champ est une lecture ordinaire (§3.9) ; tests `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values`, `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` (L1) |
| `default` | une valeur en Rust dans l'attribut ; ou `by_host(development = …, shipped = …)` (selon le profil de lancement de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `HostProfile`) ; ou **`derived(fonction, reads = [faits ou réglages])`** : une fonction pure des faits de la machine (§3.6) **et d'autres réglages** (par exemple `frame.sim.max_ticks_per_job = auto` = `catchup_span_ms` × `rate_hz`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9), qui déclare ce qu'elle lit ; un défaut qui ne lit que des réglages, aucun fait, se déclare `machine = none` ; les dépendances entre réglages ne forment jamais de cycle (refusé au gel, avec le cycle nommé) ; son suivi et sa prise d'effet sont au §3.10. Le défaut s'écrit **une seule fois**, ici : la macro en tire le `Default` de la structure, et la réflexion le reprend par `#[reflect(default)]` au lieu d'en recevoir un second (accordé : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` remplit `TypeDesc::default_value` à partir du `Default` du type) | la macro ; C-9 : le défaut tient dans les bornes pour chaque profil d'hôte et **pour chaque machine synthétique** de §3.6 |
| `machine` | **DEC-105.** Un défaut fixe (`default = 2048`) n'est admis qu'avec `machine = none` : l'auteur déclare que la bonne valeur ne dépend pas de la machine (une taille de format, un délai d'interface, un choix de qualité que le joueur règle). Un réglage qui dépend du matériel (nombre de threads, taille d'une réserve proportionnelle à la mémoire ou aux cœurs, alignement, taille d'un bloc liée au cache) a un défaut `derived(…)`, jamais un nombre. Un réglage à défaut dérivé accepte, dans toute source, la valeur réservée `auto`, qui veut dire « la règle » à cette position (`task.frame_workers = "auto"` dans un fichier de plateforme qui voudrait revenir à la règle au-dessus du projet) | la macro : un défaut fixe sans `machine = none` ne compile pas ; C-9 liste à part, pour la relecture de conformité, chaque `machine = none` dont l'origine est une mesure sur la machine de mesure (la preuve que la valeur ne dépend pas d'elle est alors à écrire) |
| `scope` | `global` (défaut) : une valeur pour tout l'hôte ; `track` : une valeur **par monde** (piste de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), qui peut différer d'un monde à l'autre et qui seule admet la source « scène » (§3.4) ; `output` (seconde passe) : une valeur par étage de sortie ; `user` (troisième passe) : une valeur **par profil d'utilisateur**, sans source scène (§3.4) | la macro : la source `scene` sans `scope = track` ne compile pas ; `scope = user` avec la source `scene` non plus |
| `simulation` | drapeau facultatif : la valeur change le résultat de la simulation (cadence des pas, constantes de physique, quotas des actions de jeu). Au rejeu, sa valeur vient du relevé, jamais de la machine qui rejoue (§3.10) ; un tel réglage ne peut avoir un défaut dérivé que si son relevé l'impose ; **depuis DEC-136**, il est forcément `scope = track` (deux canaux d'un même serveur peuvent avoir leurs règles) et, dans un monde client, sa valeur est **imposée** par le monde qui fait foi (§3.17) | la macro (`simulation` sans `scope = track` ne compile pas) ; le test de rejeu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; `mirror_track_simulation_settings_imposed` ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un drapeau voisin, `admin`, marque un réglage qui accorde des portées, lève une confirmation, décide d'où viennent ces valeurs, choisit un programme que le moteur lance ou choisit un fichier que le moteur écrit sans que la porte en voie le chemin (la décision 24 (`202-reglages-decision-024-validation.md`) point 1) |
| `origin` | d'où vient le défaut : `measure: <banc et fichier de résultat>`, `trillion3d: <document, section>` (indice de Trillion3D, à mesurer en natif, T3D-9), `standard: <norme ou API>`, `fact: <fait>`, `reasoning: <phrase>`, ou `to_measure: <banc>` | la macro (forme) ; C-9 (présence) ; le rapport de chaque chantier liste les `to_measure` restants |
| bornes | `#[reflect(range(..))]` pour un nombre (bornes incluses, toujours deux), les variantes pour un choix, `#[reflect(length(..))]` pour un texte ou une liste, `#[reflect(pattern = "…")]` pour un texte : ce sont les **attributs de la réflexion** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14), les mêmes que pour les arguments des commandes : une seule syntaxe, une seule source pour la validation et le schéma ; `t3dd_settings` n'en a pas de second. **Une borne qui est un fait de la machine** (la mémoire permise) n'est pas une borne de la réflexion, fixée à la compilation : elle s'écrit dans l'attribut du réglage, `fact_limit(max = "memory.allowed_bytes")` (ou `min`), et c'est une **limite de l'appareil** (§3.6), qui resserre la plage déclarée sur cette machine sans la remplacer (la décision 20 (`198-reglages-decision-020-validation.md`) point 13) | la dérivation `Settings` refuse un nombre sans `range` dans la réflexion, et `fact_limit` sans côté, avec un côté deux fois, un nom hors de la grammaire, sur un réglage à clé ou fixé par le build ; la macro et le gel refusent une longueur sur un réglage par clé ; le gel refuse des bornes qui ne tiennent aucune valeur (minimum au-dessus du maximum, ou borne qui n'est pas un nombre) ; le gel refuse un fait inconnu ou un réglage qui n'est pas un nombre |
| `unit` | `#[reflect(unit = "…")]`, dans la liste fermée d'unités de la réflexion ; `"none"` explicite pour une grandeur sans unité | idem, pour un nombre sans unité |
| description | le commentaire de documentation du champ, en anglais, écrit pour un auteur et pour un agent ; il entre au niveau « textes » de la réflexion (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) | la macro : absent ou vide, ne compile pas. Un jeu livré sans le niveau « textes » garde ses réglages, sans leurs descriptions (`setting.describe` le dit) |
| `sources` | les sources où une valeur peut être posée (§3.4), au moins une autre que le défaut ; sinon c'est une constante, pas un réglage | la macro |
| `writer` | `player` : le joueur d'un jeu livré peut le changer (sources utilisateur et session) ; `author` : seulement l'auteur (projet, plateforme, scène, et session dans un hôte de développement). Aucun défaut : chaque réglage le déclare | la macro ; §3.8 |
| `takes_effect` | `next_boundary` (défaut), `reload(<cible>)` ou `build` ; la cible d'un rechargement est `resource("<nom>")`, `scene`, `module` ou `host` (§3.10) ; un rechargement ou un build porte sa raison (`reason = "…"`) | la macro : `reload` et `build` sans raison ne compilent pas |
| `group` | le groupe de niveau de rendu auquel le réglage appartient (§3.5), au niveau de la structure ou du champ ; `group = none` explicite pour un réglage qu'aucun niveau ne touche | C-9 ; `setting.profile.check` |
| `rebuilds` | facultatif : ce qu'un changement fait refaire (`pipelines`, `gpu_memory`, `scene_projection`…) ; publié au schéma et dans le plan d'un essai à blanc | relecture |
| `check` (structure) | une fonction pure qui valide une combinaison de champs et rend une erreur qui nomme les champs en cause (REG-6) ; un contrôle qui s'arrête sur une faute de son module refuse la combinaison, et aucune valeur essayée ne reste en place (dans un programme construit avec `panic = "unwind"` ; avec `abort`, le programme s'arrête) | §3.8 |
| `since`, `renamed_from`, `deprecated` | version d'apparition ; ancien nom (migration des fichiers, §3.11) ; remplaçant et échéance | la macro ; le registre (un ancien nom ne peut pas être aussi un nom courant) |
| `only_in` (seconde passe, DEC-144) | `development`, `test` ou `all` (défaut), comme la marque d'un module (`001-core-sommaire-et-validation.md` §3.2) : un réglage de débogage déclaré par une crate du socle n'existe que dans les sorties qui le nomment | la macro ; C-9 les liste par sortie ; `project.module.check_presence` vérifie qu'un réglage `development` n'est pas dans une sortie « production » |

**Pourquoi un mot de plus sur chaque réglage (DEC-105).** Coût : `machine = none` à écrire
sur chaque réglage à défaut fixe, c'est-à-dire la plupart. Gain : un nombre relevé sur la
machine de mesure ne peut plus devenir, sans que personne l'ait décidé, le défaut de
toutes les machines ; l'oubli ne compile pas, et le mensonge (`machine = none` sur un
réglage qui dépend du matériel) se voit dans la liste que C-9 donne à la relecture. Sans
l'attribut, la règle de DEC-105 ne tiendrait que par la relecture, réglage par réglage :
c'est retenu. Premiers concernés, à reprendre dans leurs tables (§13) : `task.*` (nombre de
workers, plafond de service, participants), `memory.*` (tailles de blocs liées à la page et
au cache), `ecs.chunk.*` (taille d'un bloc liée aux caches), `journal.thread_ring_records`
et tout ce qui est « par cœur » ou « par Gio ».

**Réglage à clé.** Quelques réglages existent une fois par élément d'un ensemble connu au
démarrage : le niveau de journal par canal (`journal.level.<canal>`, `001-core-sommaire-et-validation.md` §9), l'état
initial par module (`module.<nom>.initial_state`). Ils se déclarent une fois, avec le nom
de l'ensemble (`keys = "journal_channels"`), et le registre crée au gel un réglage par clé
présente. Le champ de la structure est un `KeyedSetting<T>` : un tableau de taille fixée au
gel, indexé par l'identifiant de la clé, lu comme un tableau.

**Le défaut est dans le code, et nulle part ailleurs.** La macro produit le constructeur
par défaut de la structure à partir des attributs `default` ; aucune autre copie du défaut
n'existe (pas de « valeur du fichier par défaut » qui pourrait diverger, `AUT-R23`).
Démarré sans aucun fichier, le moteur tourne sur ces défauts (REG-3), et ce sont eux que
les consommateurs reçoivent à leur démarrage (§3.10).

**Qui peut déclarer.** Toute crate de couche 1 ou plus, et tout jeu (REG-12), y compris
`t3dd_tasks` et `t3dd_ecs` : elles dépendent de `t3dd_settings`, qui ne dépend ni de l'une
ni de l'autre (graphe de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.1 : `t3dd_settings` ← `t3dd_reflect`, `t3dd_command`).
Les crates de couche 0 (`t3dd_alloc`, `t3dd_journal`, `t3dd_collections`, `t3dd_topology`)
ne peuvent pas dépendre du registre : leurs réglages sont déclarés par la façade
(`t3dd_engine`) dans un ensemble à elle, qui leur passe des valeurs ordinaires à leur
démarrage et à chaque changement (accordé : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `EngineCoreSettings`, §13). Le nom reste celui du
domaine de la crate (`journal.thread_ring_records`).

**Le même chemin sert à `t3dd_command`** (`005-table-des-lots.md` §4 point 20 ; accordé avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
§3.7 et §9). `t3dd_settings` dépend de `t3dd_command` : la crate des commandes ne peut donc
pas dépendre du registre, bien qu'elle soit en couche 1. Ses réglages (`command.*`, `job.*`,
`event.*`, `persist.*` et les autres domaines que `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §9.4 range dans
`t3dd_command`) sont déclarés par la façade (`t3dd_engine`, lot `core-L7`), avec la même macro,
dans un ensemble à elle, **`CommandCoreSettings`**, à côté d'`EngineCoreSettings` ; la façade
les passe en valeurs ordinaires à `t3dd_command` : **`CommandSettingsValues` à sa
construction**, puis **en marche par `Registry::apply_settings`**, appelé depuis
`settings_changed` (nœud S3 du lot de service, §3.10), comme pour les crates de couche 0
(accordé avec `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`). Rien dans ce design ne s'y oppose : la règle est « qui ne peut pas dépendre du
registre passe par la façade », pas « la couche 0 seulement » ; le nom reste celui du domaine ;
C-9 les voit comme les autres (§3.15). Les crates qui peuvent dépendre de `t3dd_settings` sans
cycle déclarent les leurs elles-mêmes : les réglages `link.*` par `t3dd_link` ; ceux de l'outil
(`http.*`, `mcp.*`, `utcp.*`, `cli.*`) par l'outil (accordé avec `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`).

**Ce que la macro produit** (rien n'est construit par réflexion à l'exécution, appel par
appel) : une table statique de déclarations (`SettingSetDecl`) qui nomme le
`&'static TypeDesc` de la réflexion pour chaque champ, le `Default` de la structure, une
fonction qui écrit un champ par son index et une qui le lit, toutes deux par un `match` sur
l'index, sans recherche par nom ; une constante par champ
(`ShadowSettings::ATLAS_SIZE : SettingRef`) pour qu'un code de jeu ou un test désigne un
réglage sans écrire son nom en texte. **Aucune dérivation `serde`** : un fichier de
réglages se lit et s'écrit par les descripteurs (§3.11).

### 3.4 Les six sources

Une valeur peut venir de six sources, du plus faible au plus fort. **L'ordre est une
constante** : le changer serait changer le sens de tous les fichiers existants, et aucune
source ne s'ajoute ni ne s'insère en cours d'exécution (EX-22).

**Renvoi du 2026-12-03** (la décision 26 (`205-reglages-decision-026-global.md`) ; validé par le mainteneur le 2026-12-03 au questionnaire, « Oui,
ajoute-le », pour son principe ; son texte écrit par l'architecte en brouillon, sa validation revient à
l'agent qui conduit, DEC-233) : une septième source, **Global** (`all_projects` dans le code), entre le défaut
déclaré et le projet ; l'ordre relatif des six ne change pas ; une résolution parcourt quatorze positions.

| Rang | Source | Qui l'écrit | Où elle vit | Persistance |
|:---:|--------|-------------|-------------|-------------|
| 1 | **défaut déclaré** | le code (moteur ou jeu) | la déclaration (§3.3) | livrée avec le binaire |
| 2 | **projet** | l'auteur du jeu | `settings/project.toml` du projet | versionnée avec le projet |
| 3 | **plateforme** | l'auteur, par famille d'appareils | `settings/platforms/<nom>.toml` du projet ; appliqués quand leurs conditions sur les faits de l'appareil tiennent, dans l'ordre écrit par le projet (§3.6) | versionnée avec le projet |
| 4 | **scène** | l'auteur de la scène | dans le document de scène racine **de chaque monde** (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`) ; seulement pour les réglages `scope = track` | dans la scène |
| 5 | **utilisateur** | le joueur, ou l'utilisateur de l'éditeur | un fichier local, hors du projet (§3.11) | sur sa machine |
| 6 | **session** | la ligne de commande, les commandes, l'interface | en mémoire ; une entrée peut viser un monde (`nom@piste`, réglages `scope = track`) | perdue à la fermeture, sauf `setting.save` |

**Plusieurs mondes.** `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fait avancer plusieurs mondes, chacun sur sa piste (le
jeu, un aperçu, en P3b le monde de l'éditeur et celui du mode Play, une piste d'essai).
Deux sortes de réglages :

| Portée | Une valeur pour | Sources | Exemples |
|--------|-----------------|---------|----------|
| `global` | tout l'hôte | défaut, projet, plateforme, utilisateur, session | `task.*`, `memory.*`, `link.*`, `journal.*` |
| `track` | chaque monde | les six ; la scène est celle du document racine **de ce monde** ; en session, une entrée `nom@piste` bat l'entrée commune `nom` pour ce monde seulement | `frame.sim.rate_hz`, `frame.time_scale` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), les réglages de rendu d'un monde (P3) |

**Par sortie** (seconde passe, DEC-181). Un écran à 120 Hz, un
mur d'écrans à 60, un casque à 90, un flux vidéo à 24000/1001 : plusieurs **étages de sortie** de
`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (l'autre architecte), chacun à sa cadence. Une troisième portée, `scope = output`, donne
une valeur **par étage de sortie**, comme `track` en donne une par monde : mêmes sources que
`global` (pas la scène), une entrée de session peut viser une sortie (`nom@output:<sortie>` ;
`nom@track:<piste>` est l'adresse longue d'une piste, `nom@<piste>` reste sa forme courte), une
sortie qui naît reçoit la résolution de tous les réglages `output`, une sortie qui disparaît rend
ses entrées. La version qui en sort est appliquée par le propriétaire de l'étage, à sa propre
frontière, par le même `SettingsPublisher` (§3.10). Ce que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` y range (la cadence d'une
sortie en `Rate`, `frame.sim.rate_hz` devenu une `Rate` par piste) est à lui ; ce design en donne
le mécanisme. Tests `output_scope_resolves_per_output`, `output_born_gets_resolution` (L1).

Accord avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` fini (§3.16, point 5), vérifié mot à mot :

| Ce que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` emploie | Ce que ce design en dit |
|---------------------------|-------------------------|
| adresse `nom@output:<étage>` (`frame.output.rate_hz@output:wall`) | une entrée de session pour cet étage seulement ; elle bat l'entrée commune `nom` pour lui, comme `nom@piste` pour un monde ; `<étage>` est le nom donné à `add_output_stage` |
| l'étage principal `main` « se lit sans adresse » | l'entrée commune `nom`, sans adresse, vaut pour **tout** étage qui n'a pas d'entrée à lui, donc pour `main` quand il est seul ; `nom@output:main` est admis et le vise seul ; une **lecture** sans adresse (`setting.get`) rend une ligne par étage vivant, comme pour `track` (§9) |
| « un étage applique la version de réglages de sa portée au début de chaque image » | la frontière d'un étage est le début de son image : il y prend la dernière version publiée pour lui, sans attente ni verrou (§3.10) ; une valeur posée pendant une image vaut à l'image suivante de cet étage |
| le **maître de phase**, `frame.output.phase_master` (`main` par défaut) | un réglage de portée **`global`**, pas `output` : il n'a qu'une valeur pour l'hôte, de type nom d'étage ; le registre le type comme un nom et ne sait pas quels étages vivent : un nom qui ne désigne aucun étage vivant est accepté (l'étage peut naître ensuite) ; c'est `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` qui le dit dans `frame.status` et prend `main` en attendant |
| la portée des réglages `frame.output.*` | `scope = output` pour ceux qui ont une valeur par étage (cadence, D, cas `auto`) , comme le porte la table des réglages de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§9, `frame.output.rate_hz` en portée `output`) |

Tests de plus (L1) : `output_common_entry_applies_to_every_stage` (l'entrée sans adresse vaut pour
`main` et pour un second étage sans entrée ; `nom@output:wall` ne change que `wall` ; une lecture
sans adresse rend deux lignes) et `unknown_output_address_refused` (`nom@output:absent` rend
`setting.unknown_output` ; une adresse `@output:` sur un réglage `global` rend
`setting.not_per_output`).

**Par utilisateur** (troisième passe ; T-UI-7, T-JEU-12, DEC-192, DEC-206). L'accessibilité (taille de
texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) et les cartes d'entrées
appartiennent à **une personne**, pas à la machine ni au monde : deux joueurs sur un même écran ont
chacun les leurs. Une quatrième portée, **`scope = user`**, donne une valeur **par profil
d'utilisateur**. C'est **la seule** portée « de la personne » du moteur : la portée « joueur » de
la partie code de jeu (cartes d'entrées, accessibilité des entrées) et la portée « utilisateur » de
la partie interface (T-UI-7) sont celle-ci, sous un seul nom.

- **Un profil** est une identité locale de personne (`UserProfileId`, un nom stable écrit par le jeu ou
  par la plateforme : le compte de la console, l'utilisateur du système, un profil créé dans le
  menu) ; un hôte en tient plusieurs à la fois (écran partagé), chacun lié à un ou plusieurs joueurs
  (`PlayerId`, `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §3.16) par le module qui les crée (P2, P7).
- **Sources** : défaut déclaré, projet (le défaut du jeu), plateforme, **utilisateur** (un fichier par
  profil, dans le dossier de l'utilisateur, §3.11 : `users/<profil>.json`) et session ; ni la scène ni
  un monde. Adresse d'une entrée de session : `nom@user:<profil>` ; sans adresse, une entrée vaut pour
  tout profil qui n'a pas la sienne ; une lecture sans adresse rend une ligne par profil vivant, comme
  pour `track` et `output`.
- **Lue de la plateforme au premier lancement.** Un réglage `user` peut avoir un défaut dérivé de
  **faits d'accessibilité de la plateforme** (`platform.a11y.text_scale`,
  `platform.a11y.high_contrast`, `platform.a11y.reduce_motion`, `platform.a11y.captions`, lus au
  démarrage et à leur changement, §3.6 ; table par plateforme, §3.19). À la **création d'un profil**,
  ces valeurs dérivées sont **écrites** dans son fichier comme valeurs de départ : le jeu les garde
  ensuite stables, et le joueur les change dans le jeu. `setting.user.follow_platform` (booléen,
  défaut `false`, `machine = none` ; raison : un réglage qui change seul pendant une partie surprend ;
  à `true`, le profil suit la plateforme tant que la personne n'a rien posé) le change.
- **Les défauts** des réglages d'accessibilité sont les minimums de la ligne directrice Xbox XAG 101
  (taille de texte) et 102 (contraste) et des Game Accessibility Guidelines, cités par T-UI-7 et
  DEC-192 : ils se déclarent à P3b et P6b, avec `origin = "standard: …"`, valeurs relues sur les textes
  publiés ; P1 ne pose aucun nombre.
- **Dans un jeu livré**, ces réglages sont `writer = player` : les seuls que le joueur change (§3.8).
- **Coût éteint** : sans profil créé, la portée n'a aucune entrée ; une lecture d'un réglage `user`
  est un champ de la copie publiée du profil, comme toute lecture (§3.9).

Tests (L1) : `user_scope_resolves_per_profile` (deux profils, une entrée commune et une entrée
`@user:p2` ; chaque profil lit sa valeur), `user_profile_starts_from_platform_facts` (des faits
d'accessibilité synthétiques ; un profil créé les écrit dans son fichier ; un changement de fait
ensuite ne change rien tant que `setting.user.follow_platform` est faux), `unknown_user_address_refused`
(`setting.unknown_user`, `setting.not_per_user`).

Un réglage global ne peut pas venir d'une scène : deux mondes ouverts en même temps
pourraient en donner deux valeurs, et aucune règle ne départagerait sans dépendre de
l'ordre d'ouverture. La clé suffixée que proposait `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`frame.sim.rate_hz@apercu`)
est retenue, comme **adresse** d'une entrée de session et d'un résultat de lecture, pas
comme nom d'un réglage : le registre ne crée pas un réglage par piste, il garde, pour un
réglage `track`, une entrée de session par piste qui en a une. Une piste qui naît reçoit la
résolution de tous les réglages `track` pour elle (sa scène, ses entrées) ; une piste qui
meurt rend ses entrées.

**Une règle de composition, la même partout.** Dans chaque source autre que le défaut, il y
a deux sortes d'entrées : des **valeurs directes** (`shadow.atlas_size = 1024`) et des
**choix** de profil (un sélecteur posé à une valeur, §3.5). Les valeurs d'un profil choisi
dans une source prennent place **juste sous les valeurs directes de cette même source**, et
au-dessus de tout ce que les sources plus faibles apportent. Les profils choisis par
défaut (la valeur déclarée d'un sélecteur) se posent sur les défauts déclarés. D'où les
douze positions qu'une résolution parcourt, de la plus forte à la plus faible :

```text
 session : directes (d'abord nom@piste, puis nom) ▸ session : profils choisis
 utilisateur : directes ▸ utilisateur : profils choisis
 scène : directes ▸ scène : profils choisis
 plateforme : directes ▸ plateforme : profils choisis
 projet : directes ▸ projet : profils choisis
 défaut : profils choisis par défaut ▸ défaut déclaré
```

Conséquences, écrites pour qu'un auteur les devine :

- **Une valeur posée à la main bat toujours un profil choisi au même endroit.** Choisir un
  niveau ne réécrit jamais ce qu'on a posé à la main (contraire du piège « réglage sans
  effet » de Trillion3D) ; retirer la valeur directe laisse reparaître celle du
  niveau.
- **Le choix du joueur bat ceux de l'auteur** pour ce que l'auteur lui laisse (`writer =
  player`) : un joueur qui baisse les ombres voit l'effet. Ce qui doit protéger la machine
  est une **limite** (§3.6), pas une valeur ; ce qui fait l'ambiance d'une scène est
  déclaré `writer = author` et le joueur ne peut pas le toucher. Ce rang de l'utilisateur
  au-dessus de la scène est décidé par le mainteneur (§13, question 1, DEC-108).
- **La plateforme bat le projet** : un fichier de plateforme précise le projet pour une
  famille d'appareils. **La scène bat la plateforme** : ce qu'une scène pose lui est
  propre.
- **La ligne de commande et les commandes battent tout** (session), y compris un fichier
  relu plus tard (Q-17).
- **Pas de source qui va et vient.** Un module ne pose aucune valeur dans la source d'un
  autre : il ne déclare que ses propres réglages. S'il veut qu'un réglage d'un autre
  module change quand on le prend, il livre un **profil**, que le projet choisit
  explicitement (`setting.project.set`), visible dans le fichier et dans la provenance.
  Deux modules ne peuvent donc jamais se disputer un réglage selon leur ordre de
  chargement (`AUT-R28`, CL-27).

**Pourquoi six, et pas une source par mécanisme.** Une source par mécanisme (INV-11) mélange trois
choses : qui décide (code, projet, appareil, joueur, session), comment un jeu de valeurs
s'applique (niveaux de qualité, profils, fragments, aperçu, valeurs temporaires) et ce qui
protège la machine. Ici, « qui décide » donne six sources ; « comment un jeu de valeurs
s'applique » est la règle des profils, la même dans chaque source ; « ce qui protège la
machine » devient des limites (§3.6). Un aperçu d'une autre plateforme n'est pas une
source : c'est une résolution faite avec d'autres faits (§3.6). Une valeur temporaire est
une valeur de session qu'on retire (`setting.clear`).

### 3.5 Profils et sélecteurs

Un **profil** est un jeu nommé de valeurs, écrit dans un fichier de données (§3.11) :

```toml
format = "t3dd.settings.v1"

[profiles.shadow_budget.small]
extends = "mid"                     # optional: one parent, its values below ours
"shadow.atlas_size" = 1024
"shadow.cascades" = 2
```

Un **sélecteur** est un réglage de choix dont chaque valeur nomme un profil. Choisir un
profil, c'est **écrire un réglage** (`setting.set {name: "shadow_budget", value: "small"}`) :
le choix a donc des sources, une provenance, des bornes (les profils qui existent) et une
notification, comme tout réglage. Il n'y a pas de commande à part pour « appliquer un
profil », ni de mécanisme de restauration.

| Règle | Ce qu'elle garantit |
|-------|---------------------|
| Un sélecteur actif choisit **un** profil ; le profil entre dans la source d'où vient la valeur effective du sélecteur (§3.4) | un seul niveau actif par groupe, et le choix le plus fort gagne comme une valeur |
| Un réglage déclare son **groupe** (§3.3) ; les profils d'un sélecteur de groupe ne peuvent poser que des réglages de ce groupe | deux groupes ne se chevauchent jamais : pas de conflit à résoudre (Q-14) ; un réglage « rangé ailleurs que son sujet » (piège vu dans Trillion3D) est refusé au chargement ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un réglage marqué `admin` ne prend aucune valeur d'un profil, libre ou de groupe (la décision 24 (`202-reglages-decision-024-validation.md`) point 6) |
| Un sélecteur **global** a des profils qui posent les sélecteurs de groupe (eux-mêmes déclarés dans le groupe du sélecteur global) ; les sélecteurs forment un graphe sans cycle, vérifié au chargement | un niveau global, des groupes réglables un par un par-dessus (EX-2) ; le joueur choisit « bas » puis remonte un groupe : le groupe le garde (valeur directe du même rang, au-dessus du profil global) |
| `extends` : un parent au plus, ses valeurs sous celles de l'enfant ; profondeur bornée par réglage ; parent inconnu ou cycle : erreur au chargement, avec la chaîne | `AUT-R31`, INV-13 tenu sans ses cas silencieux |
| **Profils libres** (non rattachés à un groupe : un mode de démonstration, un réglage de banc) : un sélecteur booléen par profil (`profile.demo_mode`) ; deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare `after = ["autre"]` | Q-14 : la préséance est écrite, jamais tirée de l'ordre d'arrivée |
| Un profil se **décrit** (`setting.profile.describe` : valeurs, parent, groupe, fichier), se **compare** à un autre (`setting.profile.diff`), et l'état d'un sélecteur dit quels groupes s'écartent du profil global (`setting.selector.list`) | EX-20 : l'effet de chaque niveau est lisible pour tous les groupes ; plus d'état « personnalisé » opaque (`AUT-R30`) |

Les **niveaux de rendu** de P3 sont exactement cela : un sélecteur global, un sélecteur par
groupe, des profils livrés avec le moteur, modifiables par le projet (un profil du projet
de même nom remplace celui du moteur, avec un avertissement au chargement qui le dit).
Leur nombre, leurs noms, leurs groupes et leurs valeurs sont à `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`. Les
**profils d'appareil** sont les fichiers de plateforme (§3.6).

Un profil se crée, se modifie (valeurs, `extends`, `after`), se vide et se retire par
commande (`setting.profile.create`, `set`, `clear`, `remove`, §9), dans le fichier qui le
porte, avec la même validation qu'une écriture (§3.8) ; un profil livré par le moteur ou par
un module n'est jamais modifié en place : la commande écrit dans le projet un profil de
même nom, qui le remplace.

**Renvoi de la décision 48 (`226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).** Un même profil écrit plusieurs fois (deux formes du nom de son
sélecteur dans un fichier, ou deux fichiers du projet) se départage par une seule règle, que le
lecteur et l'édition lisent (`written_rank`) : un profil du projet avant celui du moteur, qu'il
remplace ; `settings/project.toml` avant les fichiers de `settings/profiles/`, ceux-ci dans
l'ordre de leur chemin ; puis la place de la clé du profil dans son fichier. Le premier est gardé
et c'est là qu'une commande écrit ; chaque autre est signalé `setting.profile_exists`. Une table
neuve s'écrit sous le nom du groupe (ou du profil libre) que choisit le sélecteur.

