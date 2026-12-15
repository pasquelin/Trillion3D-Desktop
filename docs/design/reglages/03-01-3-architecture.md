# reglages — 3. Architecture … 3.8 Écrire : validation, droits, réponses
Index : [reglages.md](../reglages.md)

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
`frame.md` fait avancer plusieurs mondes en parallèle, chacun sur sa piste, et deux
frontières de pas peuvent tomber au même instant sur deux workers. Le registre vit donc
avec la façade, **tenu par le conducteur** (`frame.md` §3.5) ; quand une écriture, une
source relue ou un fait nouveau l'attend, il part, possédé, dans le nœud S1 « registre des
réglages » d'**un**
lot de service (`frame.md` §3.8),
comme un monde part dans un lot : à tout instant, un seul code peut l'écrire, et le
compilateur le garantit par la propriété, sans verrou. La tâche rend au conducteur une
**version** numérotée des valeurs changées ; chaque monde l'applique à la frontière de
son pas suivant. Ce qui est lent (lire, analyser, écrire un fichier) se fait dans d'autres
tâches de fond et arrive au registre comme une valeur prête à échanger.

### 3.2 Module au choix ou socle (DEC-101)

`t3dd_settings` et `t3dd_settings_macros` sont du **socle**, toujours présents : `core.md`
§3.2 les y range, et la règle n°4 ne peut pas dépendre d'un choix de projet. Rien n'est
« éteint » : sans écriture, sans fichier qui change et sans fait qui change, le registre ne
fait **aucun travail** par frame (il n'a pas de tâche à lui ; c'est la file de commandes
qui reste vide). Ce qu'il pèse dans un jeu livré est tenu au plus bas : la lecture des
fichiers de l'auteur (`toml_edit`, 161,8 Kio mesurés par `prep-reglages-formats`, §12) est
derrière l'option `author-files`, que la préparation d'un jeu livré éteint ; le jeu livré ne
garde que le lecteur JSON du fichier du joueur (§3.11).

Les réglages d'un **module** suivent l'état du module (`commandes.md` §3.2, `core.md`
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

/// Workers of the frame family (ordonnanceur.md): a rule on the machine, never a number.
#[derive(Settings, Reflect)]
#[reflect(name = "task.settings", version = 1, default)]
#[settings(domain = "task", group = none)]
pub struct TaskSettings {
    /// Workers that run the frame graph.
    #[reflect(range(0..=4095), unit = "workers")]
    #[setting(default = derived(frame_workers_rule, reads = ["cpu.levels"]),
              origin = "fact: ordonnanceur.md §3.3", sources = "project, platform, user, session",
              writer = author)]
    pub frame_workers: u32,
}
```

| Élément | Sens | Vérifié par |
|---------|------|-------------|
| nom | `domaine.chemin`, d'après `domain` et le nom du champ ; une structure imbriquée ajoute un segment (`shadow.cascade.split`) ; grammaire de `commandes.md` §9.3 (minuscules, chiffres, `_`, segments par `.`, 64 caractères au plus) | la macro ; le registre au gel (unicité, domaine possédé par le module ou le socle) |
| type | une liste fermée : `bool`, entiers de 8 à 64 bits, `f32`, `f64` (finis), un choix (énumération qui dérive `SettingChoice`), `SettingText` (texte borné), `SettingList<T>` (liste bornée d'éléments d'un type admis), petits vecteurs de `t3dd_math`, réglage à clé (`KeyedSetting<T>`, ci-dessous) ; **depuis la seconde passe** (DEC-181) : **`Rate`**, la cadence rationnelle de `core.md` (`core-L1`), écrite `"24000/1001"` ou `120` (qui vaut 120/1), bornée par deux cadences (`range("1/1"..="1000/1")`), comparée exactement (jamais en flottant), et **`ColorSpace`**, le choix d'espace colorimétrique de `core.md`, dont la liste des valeurs est celle du type ; et la **forme facultative `Option<T>`** (seconde passe, demandée par `frame.md` pour `frame.output.rate_hz`, « vide, ou une `Rate` ») sur tout type de la liste sauf `SettingList<T>` (une liste vide le dit déjà), `KeyedSetting<T>` et une autre forme facultative (pas d'`Option<Option<T>>`) : la valeur **vide** (`None`) est une vraie valeur, qu'une source peut poser et qui bat les sources plus faibles, à ne pas confondre avec une entrée **absente** (la source ne dit rien, la suivante décide ; `setting.reset` retire l'entrée). Texte : la valeur vide s'écrit `{}` (table en ligne vide) dans un fichier TOML, `null` en JSON (fichier du joueur, commandes, MCP, UTCP) ; une valeur présente s'écrit comme son type. Schéma : `anyOf` du schéma du type et de la forme vide (`{"type": "null"}` pour JSON, une table sans clé pour TOML) ; les bornes, les choix et l'unité ne portent que sur la valeur présente. Un défaut, fixe ou dérivé, peut être vide ; une règle dérivée rend alors `None` | la macro refuse tout autre type, et en particulier tout type à mutabilité intérieure (cellule, atomique) : la lecture d'un champ est une lecture ordinaire (§3.9) ; tests `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values`, `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` (L1) |
| `default` | une valeur en Rust dans l'attribut ; ou `by_host(development = …, shipped = …)` (selon le profil de lancement de `core.md`, `HostProfile`) ; ou **`derived(fonction, reads = [faits ou réglages])`** : une fonction pure des faits de la machine (§3.6) **et d'autres réglages** (par exemple `frame.sim.max_ticks_per_job = auto` = `catchup_span_ms` × `rate_hz`, `frame.md` §9), qui déclare ce qu'elle lit ; un défaut qui ne lit que des réglages, aucun fait, se déclare `machine = none` ; les dépendances entre réglages ne forment jamais de cycle (refusé au gel, avec le cycle nommé) ; son suivi et sa prise d'effet sont au §3.10. Le défaut s'écrit **une seule fois**, ici : la macro en tire le `Default` de la structure, et la réflexion le reprend par `#[reflect(default)]` au lieu d'en recevoir un second (accordé : `ecs.md` remplit `TypeDesc::default_value` à partir du `Default` du type) | la macro ; C-9 : le défaut tient dans les bornes pour chaque profil d'hôte et **pour chaque machine synthétique** de §3.6 |
| `machine` | **DEC-105.** Un défaut fixe (`default = 2048`) n'est admis qu'avec `machine = none` : l'auteur déclare que la bonne valeur ne dépend pas de la machine (une taille de format, un délai d'interface, un choix de qualité que le joueur règle). Un réglage qui dépend du matériel (nombre de threads, taille d'une réserve proportionnelle à la mémoire ou aux cœurs, alignement, taille d'un bloc liée au cache) a un défaut `derived(…)`, jamais un nombre. Un réglage à défaut dérivé accepte, dans toute source, la valeur réservée `auto`, qui veut dire « la règle » à cette position (`task.frame_workers = "auto"` dans un fichier de plateforme qui voudrait revenir à la règle au-dessus du projet) | la macro : un défaut fixe sans `machine = none` ne compile pas ; C-9 liste à part, pour la relecture de conformité, chaque `machine = none` dont l'origine est une mesure sur la machine de mesure (la preuve que la valeur ne dépend pas d'elle est alors à écrire) |
| `scope` | `global` (défaut) : une valeur pour tout l'hôte ; `track` : une valeur **par monde** (piste de `frame.md`), qui peut différer d'un monde à l'autre et qui seule admet la source « scène » (§3.4) ; `output` (seconde passe) : une valeur par étage de sortie ; `user` (troisième passe) : une valeur **par profil d'utilisateur**, sans source scène (§3.4) | la macro : la source `scene` sans `scope = track` ne compile pas ; `scope = user` avec la source `scene` non plus |
| `simulation` | drapeau facultatif : la valeur change le résultat de la simulation (cadence des pas, constantes de physique, quotas des actions de jeu). Au rejeu, sa valeur vient du relevé, jamais de la machine qui rejoue (§3.10) ; un tel réglage ne peut avoir un défaut dérivé que si son relevé l'impose ; **depuis DEC-136**, il est forcément `scope = track` (deux canaux d'un même serveur peuvent avoir leurs règles) et, dans un monde client, sa valeur est **imposée** par le monde qui fait foi (§3.17) | la macro (`simulation` sans `scope = track` ne compile pas) ; le test de rejeu de `frame.md` ; `mirror_track_simulation_settings_imposed` ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un drapeau voisin, `admin`, marque un réglage qui accorde des portées, lève une confirmation, décide d'où viennent ces valeurs, choisit un programme que le moteur lance ou choisit un fichier que le moteur écrit sans que la porte en voie le chemin (amendement 24 point 1) |
| `origin` | d'où vient le défaut : `measure: <banc et fichier de résultat>`, `trillion3d: <étude, section>` (indice permis, T3D-9, jamais une valeur établie venir d'Unreal), `standard: <norme ou API>`, `fact: <fait>`, `reasoning: <phrase>`, ou `to_measure: <banc>` | la macro (forme) ; C-9 (présence) ; le rapport de chaque chantier liste les `to_measure` restants |
| bornes | `#[reflect(range(..))]` pour un nombre (bornes incluses, toujours deux), les variantes pour un choix, `#[reflect(length(..))]` pour un texte ou une liste, `#[reflect(pattern = "…")]` pour un texte : ce sont les **attributs de la réflexion** (`ecs.md` §3.14), les mêmes que pour les arguments des commandes : une seule syntaxe, une seule source pour la validation et le schéma ; `t3dd_settings` n'en a pas de second. **Une borne qui est un fait de la machine** (la mémoire permise) n'est pas une borne de la réflexion, fixée à la compilation : elle s'écrit dans l'attribut du réglage, `fact_limit(max = "memory.allowed_bytes")` (ou `min`), et c'est une **limite de l'appareil** (§3.6), qui resserre la plage déclarée sur cette machine sans la remplacer (amendement 20 point 13) | la dérivation `Settings` refuse un nombre sans `range` dans la réflexion, et `fact_limit` sans côté, avec un côté deux fois, un nom hors de la grammaire, sur un réglage à clé ou fixé par le build ; le gel refuse un fait inconnu ou un réglage qui n'est pas un nombre |
| `unit` | `#[reflect(unit = "…")]`, dans la liste fermée d'unités de la réflexion ; `"none"` explicite pour une grandeur sans unité | idem, pour un nombre sans unité |
| description | le commentaire de documentation du champ, en anglais, écrit pour un auteur et pour un agent ; il entre au niveau « textes » de la réflexion (`ecs.md` §3.14) | la macro : absent ou vide, ne compile pas. Un jeu livré sans le niveau « textes » garde ses réglages, sans leurs descriptions (`setting.describe` le dit) |
| `sources` | les sources où une valeur peut être posée (§3.4), au moins une autre que le défaut ; sinon c'est une constante, pas un réglage | la macro |
| `writer` | `player` : le joueur d'un jeu livré peut le changer (sources utilisateur et session) ; `author` : seulement l'auteur (projet, plateforme, scène, et session dans un hôte de développement). Aucun défaut : chaque réglage le déclare | la macro ; §3.8 |
| `takes_effect` | `next_boundary` (défaut), `reload(<cible>)` ou `build` ; la cible d'un rechargement est `resource("<nom>")`, `scene`, `module` ou `host` (§3.10) ; un rechargement ou un build porte sa raison (`reason = "…"`) | la macro : `reload` et `build` sans raison ne compilent pas |
| `group` | le groupe de niveau de rendu auquel le réglage appartient (§3.5), au niveau de la structure ou du champ ; `group = none` explicite pour un réglage qu'aucun niveau ne touche | C-9 ; `setting.profile.check` |
| `rebuilds` | facultatif : ce qu'un changement fait refaire (`pipelines`, `gpu_memory`, `scene_projection`…) ; publié au schéma et dans le plan d'un essai à blanc | relecture |
| `check` (structure) | une fonction pure qui valide une combinaison de champs et rend une erreur qui nomme les champs en cause (REG-6) | §3.8 |
| `since`, `renamed_from`, `deprecated` | version d'apparition ; ancien nom (migration des fichiers, §3.11) ; remplaçant et échéance | la macro ; le registre (un ancien nom ne peut pas être aussi un nom courant) |
| `only_in` (seconde passe, DEC-144) | `development`, `test` ou `all` (défaut), comme la marque d'un module (`core.md` §3.2) : un réglage de débogage déclaré par une crate du socle n'existe que dans les sorties qui le nomment | la macro ; C-9 les liste par sortie ; `project.module.check_presence` vérifie qu'un réglage `development` n'est pas dans une sortie « production » |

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
démarrage : le niveau de journal par canal (`journal.level.<canal>`, `core.md` §9), l'état
initial par module (`module.<nom>.initial_state`). Ils se déclarent une fois, avec le nom
de l'ensemble (`keys = "journal_channels"`), et le registre crée au gel un réglage par clé
présente. Le champ de la structure est un `KeyedSetting<T>` : un tableau de taille fixée au
gel, indexé par l'identifiant de la clé, lu comme un tableau.

**Le défaut est dans le code, et nulle part ailleurs.** La macro produit le constructeur
par défaut de la structure à partir des attributs `default` ; aucune autre copie du défaut
n'existe (pas de « valeur du fichier par défaut » qui pourrait diverger, `AUT-F23`).
Démarré sans aucun fichier, le moteur tourne sur ces défauts (REG-3), et ce sont eux que
les consommateurs reçoivent à leur démarrage (§3.10).

**Qui peut déclarer.** Toute crate de couche 1 ou plus, et tout jeu (REG-12), y compris
`t3dd_tasks` et `t3dd_ecs` : elles dépendent de `t3dd_settings`, qui ne dépend ni de l'une
ni de l'autre (graphe de `ecs.md` §3.1 : `t3dd_settings` ← `t3dd_reflect`, `t3dd_command`).
Les crates de couche 0 (`t3dd_alloc`, `t3dd_journal`, `t3dd_collections`, `t3dd_topology`)
ne peuvent pas dépendre du registre : leurs réglages sont déclarés par la façade
(`t3dd_engine`) dans un ensemble à elle, qui leur passe des valeurs ordinaires à leur
démarrage et à chaque changement (accordé : `core.md`, `EngineCoreSettings`, §13). Le nom reste celui du
domaine de la crate (`journal.thread_ring_records`).

**Le même chemin sert à `t3dd_command`** (`P1-lots.md` §4 point 20 ; accordé avec `core.md`
§3.7 et §9). `t3dd_settings` dépend de `t3dd_command` : la crate des commandes ne peut donc
pas dépendre du registre, bien qu'elle soit en couche 1. Ses réglages (`command.*`, `job.*`,
`event.*`, `persist.*` et les autres domaines que `commandes.md` §9.4 range dans
`t3dd_command`) sont déclarés par la façade (`t3dd_engine`, lot `core-L7`), avec la même macro,
dans un ensemble à elle, **`CommandCoreSettings`**, à côté d'`EngineCoreSettings` ; la façade
les passe en valeurs ordinaires à `t3dd_command` : **`CommandSettingsValues` à sa
construction**, puis **en marche par `Registry::apply_settings`**, appelé depuis
`settings_changed` (nœud S3 du lot de service, §3.10), comme pour les crates de couche 0
(accordé avec `commandes.md`). Rien dans ce design ne s'y oppose : la règle est « qui ne peut pas dépendre du
registre passe par la façade », pas « la couche 0 seulement » ; le nom reste celui du domaine ;
C-9 les voit comme les autres (§3.15). Les crates qui peuvent dépendre de `t3dd_settings` sans
cycle déclarent les leurs elles-mêmes : les réglages `link.*` par `t3dd_link` ; ceux de l'outil
(`http.*`, `mcp.*`, `utcp.*`, `cli.*`) par l'outil (accordé avec `commandes.md`).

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

**Renvoi du 2026-12-03** (amendement 26 ; validé par le mainteneur le 2026-12-03 au questionnaire, « Oui,
ajoute-le », pour son principe ; son texte écrit par l'architecte en brouillon, sa validation revient à
l'agent qui conduit, DEC-233) : une septième source, **Global** (`all_projects` dans le code), entre le défaut
déclaré et le projet ; l'ordre relatif des six ne change pas ; une résolution parcourt quatorze positions.

| Rang | Source | Qui l'écrit | Où elle vit | Persistance |
|:---:|--------|-------------|-------------|-------------|
| 1 | **défaut déclaré** | le code (moteur ou jeu) | la déclaration (§3.3) | livrée avec le binaire |
| 2 | **projet** | l'auteur du jeu | `settings/project.toml` du projet | versionnée avec le projet |
| 3 | **plateforme** | l'auteur, par famille d'appareils | `settings/platforms/<nom>.toml` du projet ; appliqués quand leurs conditions sur les faits de l'appareil tiennent, dans l'ordre écrit par le projet (§3.6) | versionnée avec le projet |
| 4 | **scène** | l'auteur de la scène | dans le document de scène racine **de chaque monde** (`scene.md`) ; seulement pour les réglages `scope = track` | dans la scène |
| 5 | **utilisateur** | le joueur, ou l'utilisateur de l'éditeur | un fichier local, hors du projet (§3.11) | sur sa machine |
| 6 | **session** | la ligne de commande, les commandes, l'interface | en mémoire ; une entrée peut viser un monde (`nom@piste`, réglages `scope = track`) | perdue à la fermeture, sauf `setting.save` |

**Plusieurs mondes.** `frame.md` fait avancer plusieurs mondes, chacun sur sa piste (le
jeu, un aperçu, en P3b le monde de l'éditeur et celui du mode Play, une piste d'essai).
Deux sortes de réglages :

| Portée | Une valeur pour | Sources | Exemples |
|--------|-----------------|---------|----------|
| `global` | tout l'hôte | défaut, projet, plateforme, utilisateur, session | `task.*`, `memory.*`, `link.*`, `journal.*` |
| `track` | chaque monde | les six ; la scène est celle du document racine **de ce monde** ; en session, une entrée `nom@piste` bat l'entrée commune `nom` pour ce monde seulement | `frame.sim.rate_hz`, `frame.time_scale` (`frame.md`), les réglages de rendu d'un monde (P3) |

**Par sortie** (seconde passe, DEC-181, `etude-usages-hors-jeu.md` §9.6). Un écran à 120 Hz, un
mur d'écrans à 60, un casque à 90, un flux vidéo à 24000/1001 : plusieurs **étages de sortie** de
`frame.md` (l'autre architecte), chacun à sa cadence. Une troisième portée, `scope = output`, donne
une valeur **par étage de sortie**, comme `track` en donne une par monde : mêmes sources que
`global` (pas la scène), une entrée de session peut viser une sortie (`nom@output:<sortie>` ;
`nom@track:<piste>` est l'adresse longue d'une piste, `nom@<piste>` reste sa forme courte), une
sortie qui naît reçoit la résolution de tous les réglages `output`, une sortie qui disparaît rend
ses entrées. La version qui en sort est appliquée par le propriétaire de l'étage, à sa propre
frontière, par le même `SettingsPublisher` (§3.10). Ce que `frame.md` y range (la cadence d'une
sortie en `Rate`, `frame.sim.rate_hz` devenu une `Rate` par piste) est à lui ; ce design en donne
le mécanisme. Tests `output_scope_resolves_per_output`, `output_born_gets_resolution` (L1).

Accord avec `frame.md` fini (§3.16, point 5), vérifié mot à mot :

| Ce que `frame.md` emploie | Ce que ce design en dit |
|---------------------------|-------------------------|
| adresse `nom@output:<étage>` (`frame.output.rate_hz@output:wall`) | une entrée de session pour cet étage seulement ; elle bat l'entrée commune `nom` pour lui, comme `nom@piste` pour un monde ; `<étage>` est le nom donné à `add_output_stage` |
| l'étage principal `main` « se lit sans adresse » | l'entrée commune `nom`, sans adresse, vaut pour **tout** étage qui n'a pas d'entrée à lui, donc pour `main` quand il est seul ; `nom@output:main` est admis et le vise seul ; une **lecture** sans adresse (`setting.get`) rend une ligne par étage vivant, comme pour `track` (§9) |
| « un étage applique la version de réglages de sa portée au début de chaque image » | la frontière d'un étage est le début de son image : il y prend la dernière version publiée pour lui, sans attente ni verrou (§3.10) ; une valeur posée pendant une image vaut à l'image suivante de cet étage |
| le **maître de phase**, `frame.output.phase_master` (`main` par défaut) | un réglage de portée **`global`**, pas `output` : il n'a qu'une valeur pour l'hôte, de type nom d'étage ; le registre le type comme un nom et ne sait pas quels étages vivent : un nom qui ne désigne aucun étage vivant est accepté (l'étage peut naître ensuite) ; c'est `frame.md` qui le dit dans `frame.status` et prend `main` en attendant |
| la portée des réglages `frame.output.*` | `scope = output` pour ceux qui ont une valeur par étage (cadence, D, cas `auto`) , comme le porte la table des réglages de `frame.md` (§9, `frame.output.rate_hz` en portée `output`) |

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
l'étude du code de jeu (cartes d'entrées, accessibilité des entrées) et la portée « utilisateur » de
l'étude de l'interface (T-UI-7) sont celle-ci, sous un seul nom.

- **Un profil** est une identité locale de personne (`UserProfileId`, un nom stable écrit par le jeu ou
  par la plateforme : le compte de la console, l'utilisateur du système, un profil créé dans le
  menu) ; un hôte en tient plusieurs à la fois (écran partagé), chacun lié à un ou plusieurs joueurs
  (`PlayerId`, `commandes.md` §3.16) par le module qui les crée (P2, P7).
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
l'ordre d'ouverture. La clé suffixée que proposait `frame.md` (`frame.sim.rate_hz@apercu`)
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
  effet » de Trillion3D, étude §4.4) ; retirer la valeur directe laisse reparaître celle du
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
  chargement (`AUT-F28`, CL-27).

**Pourquoi six, et pas seize.** Les seize rangs que la spec relève (INV-11) mélangent trois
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
| Un réglage déclare son **groupe** (§3.3) ; les profils d'un sélecteur de groupe ne peuvent poser que des réglages de ce groupe | deux groupes ne se chevauchent jamais : pas de conflit à résoudre (Q-14) ; un réglage « rangé ailleurs que son sujet » (Trillion3D, étude §8, piège 7) est refusé au chargement ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un réglage marqué `admin` ne prend aucune valeur d'un profil, libre ou de groupe (amendement 24 point 6) |
| Un sélecteur **global** a des profils qui posent les sélecteurs de groupe (eux-mêmes déclarés dans le groupe du sélecteur global) ; les sélecteurs forment un graphe sans cycle, vérifié au chargement | un niveau global, des groupes réglables un par un par-dessus (EX-2 de l'étude) ; le joueur choisit « bas » puis remonte un groupe : le groupe le garde (valeur directe du même rang, au-dessus du profil global) |
| `extends` : un parent au plus, ses valeurs sous celles de l'enfant ; profondeur bornée par réglage ; parent inconnu ou cycle : erreur au chargement, avec la chaîne | `AUT-F31`, INV-13 tenu sans ses cas silencieux |
| **Profils libres** (non rattachés à un groupe : un mode de démonstration, un réglage de banc) : un sélecteur booléen par profil (`profile.demo_mode`) ; deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare `after = ["autre"]` | Q-14 : la préséance est écrite, jamais tirée de l'ordre d'arrivée |
| Un profil se **décrit** (`setting.profile.describe` : valeurs, parent, groupe, fichier), se **compare** à un autre (`setting.profile.diff`), et l'état d'un sélecteur dit quels groupes s'écartent du profil global (`setting.selector.list`) | EX-20 : l'effet de chaque niveau est lisible pour tous les groupes ; plus d'état « personnalisé » opaque (`AUT-F30`) |

Les **niveaux de rendu** de P3 sont exactement cela : un sélecteur global, un sélecteur par
groupe, des profils livrés avec le moteur, modifiables par le projet (un profil du projet
de même nom remplace celui du moteur, avec un avertissement au chargement qui le dit).
Leur nombre, leurs noms, leurs groupes et leurs valeurs sont à `niveaux-de-rendu.md`. Les
**profils d'appareil** sont les fichiers de plateforme (§3.6).

Un profil se crée, se modifie (valeurs, `extends`, `after`), se vide et se retire par
commande (`setting.profile.create`, `set`, `clear`, `remove`, §9), dans le fichier qui le
porte, avec la même validation qu'une écriture (§3.8) ; un profil livré par le moteur ou par
un module n'est jamais modifié en place : la commande écrit dans le projet un profil de
même nom, qui le remplace.

**Renvoi de l'amendement 48.** Un même profil écrit plusieurs fois (deux formes du nom de son
sélecteur dans un fichier, ou deux fichiers du projet) se départage par une seule règle, que le
lecteur et l'édition lisent (`written_rank`) : un profil du projet avant celui du moteur, qu'il
remplace ; `settings/project.toml` avant les fichiers de `settings/profiles/`, ceux-ci dans
l'ordre de leur chemin ; puis la place de la clé du profil dans son fichier. Le premier est gardé
et c'est là qu'une commande écrit ; chaque autre est signalé `setting.profile_exists`. Une table
neuve s'écrit sous le nom du groupe (ou du profil libre) que choisit le sélecteur.

### 3.6 Faits, machines inconnues et limites (DEC-105)

**Le moteur ne suppose jamais la machine.** Tout ce qui dépend du matériel se tire de
**faits** lus sur la machine au démarrage et relus quand ils changent ; un nombre relevé
sur la machine de mesure n'est qu'un exemple de ce qu'une règle donne.

**Les faits** sont des valeurs lues, jamais écrites par un auteur. Chacun a un nom, un
type, un fournisseur, et dit s'il peut changer en marche. La liste suit la topologie de
`ordonnanceur.md` §3.3, **par niveaux de cœurs, quel qu'en soit le nombre** (un, deux,
trois ou plus), jamais « performance » et « efficacité » comme deux cases fixes :

| Fait | Type | Fournisseur | Change en marche ? |
|------|------|-------------|:---:|
| `os`, `os.version`, `arch` | texte, version, texte | façade (`core.md`) | non |
| `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir` | chemin, ou absent : les dossiers de l'utilisateur que le système définit — configuration (macOS : `~/Library/Application Support` ; Windows : `%APPDATA%` ; Linux : `$XDG_CONFIG_HOME`, sinon `$HOME/.config`), données (`~/Library/Application Support` ; `%LOCALAPPDATA%` ; `$XDG_DATA_HOME`, sinon `$HOME/.local/share`), cache (`~/Library/Caches` ; `%LOCALAPPDATA%` ; `$XDG_CACHE_HOME`, sinon `$HOME/.cache`), exécution (`$TMPDIR` ; `%LOCALAPPDATA%` ; `$XDG_RUNTIME_DIR`). Lus une fois au démarrage, par la bibliothèque standard (variables d'environnement et dossier personnel), sans `unsafe`. **Absent** quand le système n'en donne aucun : une règle qui le lit rend alors un chemin vide, et chaque consommateur refuse d'écrire avec son propre code (`persist.no_data_dir` de `commandes.md`) ; pour `setting.user_file`, le fichier utilisateur n'est ni lu ni écrit, et `setting.file.list` le montre sans chemin | façade (`core.md`) | non |
| `cpu.model` | texte | `t3dd_topology` | non |
| `cpu.levels` | liste, du niveau le plus rapide au plus lent : pour chacun, `name`, `available` (unités que le processus a le droit d'utiliser : mode d'énergie, masque d'affinité, quota), `max`, `l1d_bytes`, `l2_bytes`, `cores_per_l2` | `t3dd_topology` (`CpuTopology`) | oui (`available`) |
| `cpu.allowed_units`, `cpu.quota` | entier ; fraction de temps processeur accordée au processus (conteneur, système) | idem | oui |
| `cpu.occupied_units` | entier : unités que des threads du moteur attachés ou dédiés occupent pendant une frame (`DuringFrame`, `ordonnanceur.md` §3.19) ; **0 en P1** (aucun thread ne le déclare), à partir de P2 selon les threads de la présentation | `t3dd_tasks` (accepté, demande d'`ordonnanceur.md` `13a337d`) | oui (un thread attaché qui arrive ou part) |
| `cpu.available_total` | entier : somme des `available` | idem | oui |
| `cpu.throttled` (troisième passe ; **fait dérivé**, ci-dessous) | booléen : vrai quand la boucle témoin de la sonde de vitesse est plus lente que sa **référence** d'un facteur au moins égal à `task.throttle.slowdown_factor`, pendant `task.throttle.confirmations` sondes de suite, ou, quand `task.throttle.confined_probes` vaut N > 0 (coupé par défaut, §3.20), quand les N dernières sondes sont toutes plus lentes que `task.throttle.release_factor` fois la référence ; il redevient faux après autant de sondes sous le seuil de retour distinct `task.throttle.release_factor` ; la référence est **la meilleure durée vue**, qui ne remonte jamais ; la sonde (`task.throttle.probe_iterations` tours) tourne sur **un worker de frame au repos, juste avant qu'il ne s'endorme**, jamais chez le conducteur, et **jamais quand une exécution est ouverte** (un pas, une image ou un lot de service lancé et pas fini) ; le fait devient **absent dès que la dernière sonde est plus vieille que `task.throttle.max_probe_age_ms`** ; **bloquée et dite** là où l'horloge est trop grossière (`clock.resolution_ns`) et dans le navigateur ; avec `task.throttle.probe = off`, le fait est absent et la sonde ne coûte rien ; événements `task.throttled` et `task.unthrottled` (`ordonnanceur.md` §3.25, point 3) | la **façade** (`core-L7`), lue depuis `t3dd_tasks` (`ordonnanceur-L2`) : `t3dd_tasks` garde l'état de la sonde (hystérésis, confirmations, âge) dans une **valeur atomique** ; la façade la lit à son point de service et n'écrit le fait dérivé au registre **que lorsqu'il change** (§3.10) ; le registre ne recalcule que les défauts `derived(…)` qui le lisent | oui |
| `cpu.level_ratio` (passe de cohérence du 2026-11-19, demande d'`ordonnanceur.md` §3.25 point 3) | réel, ou **absent** : le rapport de vitesse entre le niveau de cœurs le plus rapide et le plus lent, **mesuré au démarrage** là où le système ne donne pas la capacité des niveaux (macOS, iOS, iPadOS), par la **méthode saturée avec la boucle de la sonde**, **la même que celle du banc** `prep-ordonnanceur` (partie Aprobe, `threshold.level_ratio_measure` de sa fiche ; préparation de la validation, DEC-223) : hors de toute frame, **un participant par cœur physique permis** quand la topologie distingue cœurs et fils matériels (`cpu.levels`, `ordonnanceur.md` §3.3 : deux fils d'un même cœur se ralentiraient l'un l'autre et formeraient un groupe qui n'est pas un niveau), sinon un par processeur logique permis, et `task.topology.get` le dit (`level_ratio_hardware_threads_not_told`) ; partis ensemble, ils rejouent la boucle témoin entière jusqu'à une **échéance commune**, `task.throttle.level_calibration_ms` après que tous sont prêts (la place de leurs durées est réservée avant le départ : rien n'est alloué pendant que tous les cœurs tournent, `ordonnanceur.md` §3.25 point 3). Puis, **dans cet ordre** : (1) **les boucles interrompues sont retirées d'abord** : la durée attendue d'une boucle est **la plus grande des médianes des participants qui ont gardé au moins `task.throttle.level_least_durations` durées** ; une durée au-delà de `task.throttle.level_interrupt_factor` fois cette durée attendue est une interruption (le fil a perdu son cœur des millisecondes, quand la boucle dure quelques microsecondes), retirée et comptée ; prendre la plus grande de ces médianes laisse à un niveau lent toutes ses durées, si lent soit-il, même visité par un fil que le système déplace d'un cœur rapide vers un cœur lent, et un participant qui n'a rendu qu'une ou deux longues durées ne fixe pas la limite de tous ; sans ce retrait, une traîne de boucles interrompues (une machine chargée) capterait la coupure ; (2) les durées restantes se coupent en **autant de groupes que de niveaux lus** (`cpu.levels`), deux quand les niveaux ne sont pas lus, par la coupure qui laisse le moins de dispersion dans chacun, sur le logarithme (un partage optimal sur une dimension, `ordonnanceur.md` §3.25 point 3) ; (3) le rapport est celui de la médiane du groupe le plus lent à celle du groupe le plus rapide. **Absent**, chaque raison dite et gardée : si **aucun participant n'a gardé `level_least_durations` durées** (pas de durée attendue, donc pas de rapport : raison `no_participant_at_least_durations`) ; si le groupe le plus lent et le plus rapide ne se séparent pas au-delà du bruit (la règle commune de DEC-103 sur leurs médianes et leurs écarts interquartiles, et le cas de l'horloge ; deux niveaux voisins presque égaux n'empêchent pas la mesure) ; si un participant n'a gardé aucune durée (les participants ne couvrent plus tous les cœurs permis, ou tous les processeurs logiques quand cœurs et fils ne se distinguent pas) ; si **la mesure a été coupée** (un lot posé pendant qu'elle tournait) ; ou si la sonde est éteinte ; **son absence se voit** : `setting.fact.list` le montre absent avec sa raison, et, tant que `task.throttle.level_ratio` n'est pas posé par l'auteur, la sonde de bridage est bloquée (`cpu.throttled` absent, raison `level_ratio_unmeasured` dans `task.topology.get`), sans repli chiffré ; jamais lu là où la capacité est donnée ; mesuré au démarrage, hors de toute frame, après l'étalonnage de la rotation et jamais avec lui ; après une relecture de la topologie qui change un fait, **remesuré seulement quand rien n'est en vol**, et **coupé dès qu'un lot est posé** (le fait n'est alors pas changé, la mesure se retente à l'intervalle de relecture suivant) : en jeu, la remesure n'aboutit donc pas, elle aboutit **en pratique au chargement suivant** (`ordonnanceur.md` §3.25 point 3, §9) ; d'ici là, l'ancien fait reste | `t3dd_tasks` le mesure et en tient la valeur ; la **façade** (`core-L7`) l'écrit au registre, comme `cpu.throttled` ; ce n'est **pas** un fait dérivé : il n'est pas recalculé quand un réglage change ; `level_calibration_ms`, `level_interrupt_factor` et `level_least_durations` disent comment la mesure se fait, et un changement de l'un d'eux vaut à la **prochaine mesure** | oui (remesuré quand rien n'est en vol, après une relecture de la topologie qui change un fait) |
| `clock.resolution_ns` (troisième passe) | entier : la résolution de l'horloge monotone (`core.md`), lue au démarrage ; la sonde de bridage est bloquée là où elle est trop grossière pour mesurer sa boucle témoin (le navigateur, où l'horloge est volontairement arrondie) | façade (`core.md`) | non |
| `cpu.cache_line_bytes`, `memory.page_bytes` | entiers | `t3dd_alloc` (une seule lecture, `core.md` §6.3) | non |
| `memory.total_bytes` | entier : mémoire physique de la machine | `t3dd_alloc` (`read_machine_memory_facts`, `core.md` §3.7) | non |
| `memory.allowed_bytes` | entier : mémoire que **le processus** a le droit d'utiliser : la plus petite de la mémoire physique et d'une limite posée au processus (limite de mémoire du groupe de contrôle sous Linux, limite d'un objet de tâche sous Windows, non lue en P1 faute d'interface sûre : la mémoire physique, et `memory.status` le dit ; sous macOS, aucune limite par processus n'est exposée : la mémoire physique) ; **c'est ce fait, jamais `memory.total_bytes`, que lit une règle « par Gio »** | `t3dd_alloc` (accordé, `core.md` `ee9006c` §6.3), relu à l'intervalle de la pression | oui (une limite de conteneur peut changer) |
| `memory.pressure` | choix (`normal`, `warning`, `critical`) : la pression mémoire que le système annonce | `t3dd_alloc` (la lecture de `core.md` §6.4 : `pressure()`, événement `memory.pressure.changed`), relu à son intervalle `memory.pressure.poll_interval_ms` | oui |
| `power.low_power_mode`, `power.thermal_state` | booléen, choix (`cool`, `warm`, `hot`, `overheat`) : l'échelle thermique à nous (`ordonnanceur.md` §3.23), sur laquelle chaque plateforme range ses propres niveaux | `t3dd_topology` | oui |
| `host.kind`, `host.profile` | choix | façade | non |
| `host.caller_may_wait` (troisième passe, DEC-215) | booléen : le fil qui appelle le moteur peut-il attendre ? Faux sur le fil principal d'un navigateur (les deux chemins de l'export web) ; vrai partout ailleurs (`commandes.md` §3.18.8) | façade | non |
| `memory.returns_to_system` (troisième passe, DEC-215) | booléen : la mémoire rendue revient-elle au système ? Faux pour la mémoire de WebAssembly, qui ne rétrécit jamais ; `World::trim` le lit (`ecs.md` §3.22.8) | `t3dd_alloc` (`core.md`) | non |
| `device.class` (troisième passe, DEC-215) | choix : `desktop`, `laptop`, `console`, `handheld`, `tablet`, `phone`, `browser` ; il fixe le plafond du budget mémoire (`memory.budget_bytes`, `core.md`) ; la ligne par plateforme est au §3.19 | façade, ou donné par l'hôte (un kit de console, la page d'un navigateur) | non |
| `memory.copy_saturation_threads` (troisième passe) | entier, ou **absent** avant sa mesure : le nombre de fils au-delà duquel une copie en mémoire n'accélère plus (la bande passante sature) ; la règle du défaut de `frame.publish.threads` le lit avec `task.frame_workers` et `cpu.levels`, et prend tant qu'il manque les unités disponibles du niveau le plus rapide, bornées par les workers de frame | mesuré par une **tâche de fond** de la boucle au **premier démarrage** sur une machine, publié par la façade ; c'est une mesure, pas un réglage : rangé **par machine** dans le dossier de cache de l'utilisateur (`os.user_cache_dir`), **jamais** dans le cache du projet ni dans un fichier versionné ; sans ce dossier, la valeur ne vit que le temps du processus et se remesure au lancement suivant ; un changement de topologie (`task.topology.changed`) rend le fait absent et relance la mesure | oui (il apparaît quand la mesure finit, disparaît quand la topologie change) |
| `gpu.*`, `display.*` (P2), `machine.index` (mesure de la machine, P3) | — | leurs designs | oui |

La façade réunit les faits du socle avant le gel ; un fournisseur qui relit un fait qui a
changé (relecture de la topologie en tâche de service, toutes les 2 s par défaut,
`task.topology.changed`, `ordonnanceur.md` §3.3 et §3.15 ; la mémoire permise et la
pression mémoire relues par `t3dd_alloc` à l'intervalle de `core.md` §6.4 ; en P2
un écran débranché ; en P3 une mesure qui arrive) le pousse au registre comme un
changement (§3.10) ; accordé avec `core.md` et `ordonnanceur.md` (la relecture est une tâche
de service, jamais faite par le conducteur, `frame.md` §3.8).

**Un fait dérivé** (troisième passe, forme choisie pour `cpu.throttled`). Un fait reste une valeur
**lue, jamais écrite par un auteur** : aucun fichier, aucune commande `setting.*` ne le pose. Mais un
fournisseur peut **classer** sa mesure par des seuils qui sont des réglages à lui : c'est un **fait
dérivé**, déclaré comme tel, avec la liste des réglages qu'il lit (`cpu.throttled`, tenu par
`t3dd_tasks` et écrit au registre par la façade, lit les réglages `task.throttle.*`), comme `memory.pressure` est un classement que le système fait de sa propre
mesure. Deux règles le tiennent : (1) le fournisseur seul l'écrit, d'après sa mesure et ces
réglages, et `setting.fact.list` dit lesquels ; (2) au gel, le registre **refuse un cycle** : un
réglage dont la règle dérivée lit un fait dérivé ne peut pas être l'un des réglages que ce fait lit
(`setting.fact_cycle`, avec le chemin). Publier le rapport de vitesse brut comme fait et faire de
`cpu.throttled` une règle a été écarté : le passage au vrai demande `k` sondes de suite et un seuil de
retour distinct, donc un état gardé entre deux relectures, qu'une règle dérivée, fonction pure des
faits, ne porte pas. Test `derived_fact_cycle_refused` (L1).

**Une machine forcée : un seul mécanisme.** Pour jouer sur la machine de mesure ce que
les règles donneraient sur une autre (un cœur, trois niveaux, 256 participants), il y a
**un** moyen : des **faits donnés**. Au lancement, `setting.facts_override` (un fichier de
description de faits, au format des machines synthétiques ; `writer = author`, sources
projet et session, `reload(host)`) ou `--fact` ; en marche, `setting.fact.simulate`. La
façade construit alors la topologie de l'ordonnanceur à partir des faits donnés
(`CpuTopology::from_description`, `ordonnanceur.md` §3.21) au lieu de la lire. Le réglage
`task.topology.override` que proposait `ordonnanceur.md` devient ce réglage-là : il ne
faut pas deux façons de mentir au moteur sur la machine, dont l'une échapperait aux
réglages dérivés (tranché par l'accord final, point 7). `setting.fact.list` et
`task.topology.get` disent si les faits sont lus ou donnés.

**Les défauts dérivés suivent les faits.** Un défaut `derived(f, reads = [...])` est
calculé au gel, puis **recalculé chaque fois qu'un des faits qu'il lit change** : seuls les
réglages qui lisent ce fait sont recalculés, et les consommateurs sont prévenus comme pour
une écriture. C'est ainsi que le nombre de workers suit un mode basse consommation sans
redémarrer : le fait `cpu.levels[i].available` baisse, `task.frame_workers = auto` donne
moins, la façade le passe à `Scheduler::apply` (`ordonnanceur.md` §3.15), qui retire des
workers sans immobiliser les autres. Une fonction dérivée est pure, totale (elle rend une
valeur pour tout jeu de faits, y compris un niveau vide ou un fait absent) et ne lit que les
faits qu'elle déclare (vérifié dans les builds de test). Si elle rend une valeur hors des
bornes, la valeur est ramenée dans les bornes, l'erreur `setting.derived_out_of_bounds` part
au journal, et le test des machines synthétiques échoue.

**Un fichier de plateforme** porte ses conditions sur les faits, des valeurs, des choix de
profil et des **limites**. Les conditions portent **de préférence sur des capacités**
(cœurs disponibles, mémoire, niveaux, indice mesuré, en P2 la carte graphique et ses
fonctions), qui reconnaissent une machine sortie après le jeu, plutôt que sur des noms :

```toml
format = "t3dd.settings.v1"

[match]                                     # every condition must hold
os = "macos"
"memory.allowed_bytes" = { max = 17179869184 }
"cpu.available_total" = { max = 8 }

[values]
"shadow.cascades" = 3

[select]
"example_level" = "light"                   # names of the real selectors belong to niveaux-de-rendu.md

[limits]
"shadow.atlas_size" = { max = 4096 }        # bounds every source on this device
```

**Une machine qu'aucun fichier ne reconnaît** (une puce sortie après le jeu, un système
inconnu) ne reçoit pas un profil vide, contrairement au profil créé pour un nom inconnu
(CL-32) : elle reçoit le **projet** et les **défauts**, dont les défauts dérivés calculés
sur **ses** faits. Pour qu'un jeu choisisse seul un niveau de rendu sur une machine jamais
vue, un **sélecteur peut avoir un défaut dérivé** : `example_level` de `default =
derived(level_from_capabilities, reads = ["cpu.levels", "memory.allowed_bytes", "gpu.*",
"machine.index"])` ; la règle est à `niveaux-de-rendu.md` (P3), le mécanisme est ici.
`setting.profile.check` dit d'un projet :

- quels fichiers de plateforme ne portent des conditions que sur des noms (`cpu.model`,
  `os.version` exacte) : avertissement « un appareil sorti après le jeu ne sera pas
  reconnu ; préférez une condition sur ses capacités » ;
- quels sélecteurs ont un défaut fixe sans fichier de plateforme qui le complète pour
  toutes les machines synthétiques : avertissement ;
- pour chaque machine synthétique ci-dessous, quels fichiers de plateforme s'appliquent et
  quels réglages en sortent (`setting.machine.check`, la même table pour un projet).

**Les machines synthétiques (la preuve).** Le test `resolves_on_synthetic_machines` résout
**tous** les réglages de toutes les crates du moteur, pour les trois compositions de modules
du test de parité, sur chacun de ces jeux de faits, et aux deux profils d'hôte :

| Machine synthétique | Faits posés |
|---------------------|-------------|
| un cœur | un niveau, 1 cœur disponible, 1 Gio |
| deux cœurs | un niveau, 2 cœurs, 2 Gio |
| quatre cœurs, un niveau | un niveau, 4 cœurs, 4 Gio |
| la machine de mesure | deux niveaux (8 et 4), 96 Go (`docs/regles/08-machine-de-reference.md`) : un exemple, pas une cible |
| trois niveaux | 2 + 4 + 4 cœurs, caches différents par niveau |
| 64 cœurs | un niveau, 64 cœurs, 256 Gio |
| 192 cœurs, deux niveaux | 128 + 64 cœurs, 1 Tio |
| peu de mémoire | quatre cœurs, 512 Mio |
| conteneur étroit | hôte de 64 cœurs et 256 Gio ; le processus n'a droit qu'à 2 unités (`cpu.allowed_units`), un quota de 0,5, et 512 Mio (`memory.allowed_bytes`) : toute règle « par cœur » ou « par Gio » doit donner la petite machine, pas l'hôte |
| pression critique | la référence, `memory.pressure = critical` ; puis retour à `normal` en marche |
| basse consommation | deux niveaux dont le plus rapide n'a que 2 cœurs disponibles sur 8 |
| surchauffe | la référence, `power.thermal_state = overheat` |
| puce inconnue | `cpu.model` jamais vu, capacités ordinaires |
| système inconnu | `os` jamais vu, aucun fait facultatif (ni GPU, ni écran, ni indice) |
| niveau vide | un niveau dont `available` vaut 0 |

Pour chacun : toute résolution réussit ; chaque valeur tient dans ses bornes et dans les
limites qui s'appliquent ; aucun défaut dérivé ne sort de ses bornes ; aucun contrôle de
combinaison n'échoue sur les seuls défauts ; le passage d'une machine à une autre en marche
(fait qui change) donne le même résultat qu'un démarrage direct sur la seconde. La table
est une donnée du test, que chaque design complète quand il ajoute un fait (P2 : GPU sans
mémoire dédiée, écran à 360 Hz…).

- **Ordre** : le projet écrit la liste ordonnée de ses plateformes (`[platforms] order =
  […]`) ; un fichier de plateforme absent de la liste est une erreur. Tous les fichiers
  dont les conditions tiennent s'appliquent, dans cet ordre : sur un même réglage, le
  dernier de la liste l'emporte, et la provenance montre les deux. Jamais l'ordre de
  découverte sur le disque. Créer, retirer, ordonner un fichier de plateforme et écrire ses
  conditions passent par `setting.platform.create`, `remove`, `order.set`, `match.set` et
  `match.clear` (§9).
- **Limites** : une limite resserre les bornes déclarées d'un réglage sur cet appareil.
  Elle vient d'une ligne `[limits]` d'un fichier de plateforme qui s'applique, ou **d'un
  fait** que la déclaration nomme (`fact_limit`, §3.3 : la mémoire permise), lu sur cette
  machine ; plusieurs limites se fondent côté par côté, la plus étroite gagne, et chaque
  côté garde son origine. Elle s'applique à **toutes** les sources. Une écriture directe
  au-delà est refusée (`setting.beyond_device_limit`, avec la valeur, et le fichier et la
  ligne de la limite ou le fait et sa valeur ici) ; une valeur lue au-delà (un fichier,
  une scène, un import de session) est gardée dans sa source et ramenée à la limite, avec
  l'avertissement `setting.clamped` ; la valeur d'un profil au-delà suit
  `setting.profile_limit_policy` (§9). Quand une limite se resserre en marche (un fait qui
  baisse, une plateforme qui commence à s'appliquer), la valeur rangée reste, la valeur
  effective est ramenée, et la série le dit par une note `setting.clamped` ; quand elle se
  relâche, la valeur rangée revient d'elle-même. Un fait absent ne borne rien. Ce qui
  protège la machine ne masque donc plus le choix du joueur : il le borne, et le dit
  (amendement 20 point 13).
- **Faits qui changent** (cœurs disponibles, mode d'énergie, état thermique, mémoire permise,
  pression mémoire ; en P2 un écran
  débranché ; en P3 une mesure qui arrive) : les conditions des fichiers de plateforme et
  les défauts dérivés qui lisent ces faits sont réévalués ; seuls les réglages touchés sont
  recalculés, et les consommateurs sont prévenus comme pour une écriture
  (`setting.fact.changed`, puis `setting.changed` par réglage). Le manque relevé dans
  Trillion3D (un monde ouvert ne relit pas une nouvelle mesure, étude §3.3) n'existe pas.
  **Une baisse s'applique tout de suite, une hausse attend.** Un fait qui retire des moyens
  (cœurs disponibles en baisse, état thermique qui s'aggrave, mémoire permise en baisse,
  pression qui monte) est appliqué dès sa relecture : la machine ne doit pas porter plus de
  workers ou de mémoire qu'elle n'en a. Un fait qui en rend (cœurs qui reviennent, état
  thermique qui s'améliore, pression qui retombe) doit rester stable `setting.fact_settle_ms`
  avant d'être appliqué : un état qui va et vient ne fait pas osciller les réglages, et
  l'oscillation ne coûte que des moyens rendus un peu plus tard.
- **Aperçu d'un autre appareil** : `setting.get {facts: {...}}` résout sans rien appliquer
  (lecture seule) ; `setting.fact.simulate` remplace des faits pour la session, en mode
  développement, et `setting.fact.clear` les rend. Aucune source de plus.

### 3.7 Résolution et provenance

La **valeur effective** d'un réglage est la première trouvée en parcourant les douze
positions (§3.4) de la plus forte à la plus faible, puis bornée par les limites de
l'appareil (§3.6). Un réglage en attente de rechargement a en plus une **valeur qui tourne**
(§3.10).

La **provenance** se calcule à la demande, jamais à l'écriture (rien n'est fait pour la
préparer) :

| Champ rendu par `setting.source.list` | Sens |
|--------------------------------------|------|
| `effective` | la valeur effective, sa position (source, directe ou profil, et lequel par quel sélecteur), son fichier et sa ligne, ou l'invocation de commande qui l'a posée |
| `running`, `pending` | la valeur qui tourne et la cible du rechargement attendu, si elles diffèrent (§3.10) |
| `candidates` | chaque position qui a une valeur, de la plus forte à la plus faible, avec son origine et `masked: true` pour celles qui ne gagnent pas |
| `would_return` | la valeur qui reviendrait si l'on retirait la valeur gagnante (EX-21) |
| `limits` | les limites qui s'appliquent, côté par côté, chacune avec son origine (son fichier et sa ligne, ou le fait et sa valeur sur cette machine), et si la valeur effective a été ramenée |
| `module_state` | absent, éteint, allumé |
| `derived` | pour un défaut dérivé : la règle, les faits lus et leurs valeurs |
| `track` | pour un réglage `scope = track` : la piste demandée (`nom@piste`) ; sans piste, la réponse donne une ligne par piste vivante |

**Déterminisme.** Mêmes déclarations, mêmes fichiers, mêmes faits, même suite de commandes
→ même résultat, quel que soit l'ordre de découverte des fichiers, de démarrage des
modules ou de fin des tâches de fond. Le test `same_inputs_same_result` mélange ces
ordres. **Retirer** une valeur ne restaure rien : comme chaque source garde ses entrées à
part, la valeur suivante reparaît d'elle-même, et rien de ce qu'une source plus forte a
posé entre-temps n'est touché (Q-15).

### 3.8 Écrire : validation, droits, réponses

Tous les chemins d'écriture passent par **une seule fonction** : une commande, une ligne
d'un fichier, la ligne de commande, la valeur d'un profil. Dans l'ordre :

1. **Nom** : connu ? sinon `setting.unknown` (avec au plus `setting.suggestions` noms
   proches, à `setting.suggestion_max_distance` modifications au plus, jamais une variable
   fantôme, `AUT-F20`) ou `command.module_absent` (domaine d'un module que le projet ne
   prend pas, même annuaire que `commandes.md` §3.2.1).
2. **Source** : le réglage admet-il cette source (`sources`) ? sinon
   `setting.source_not_allowed`, avec les sources admises.
3. **Droits** : dans un jeu livré, seules les sources utilisateur et session existent en
   écriture, et seulement pour les réglages `writer = player` ; sinon
   `setting.not_writable_by_player`. Dans un hôte de développement, tout est inscriptible
   dans les sources admises (**accord en place du 2026-12-01**, écrit par l'architecte, validé par DEC-233 après sa conformité : sauf, par une commande, un réglage marqué `admin` pour qui n'a pas cette portée, dont l'écriture attend une personne ; amendement 24 point 3). Une adresse `nom@piste` n'est admise que pour un réglage
   `scope = track` et une piste vivante (`setting.not_per_track`, `setting.unknown_track`) ; de
   même, une adresse `nom@output:<étage>` pour un réglage `scope = output` et un étage vivant
   (`setting.not_per_output`, `setting.unknown_output`, seconde passe), et une adresse
   `nom@user:<profil>` pour un réglage `scope = user` et un profil vivant (`setting.not_per_user`,
   `setting.unknown_user`, troisième passe).
4. **Type** : la valeur est lue dans le type déclaré, **sans conversion** : `"abc"`, `2.7`
   pour un entier, `"On"` pour un booléen sont refusés (`setting.wrong_type`) ; jamais
   remplacés par zéro (`AUT-F21`, CL-29 ; essai en §3.11).
5. **Bornes** : hors des bornes déclarées → `setting.out_of_range`, avec la plage ;
   au-delà d'une limite d'appareil, d'un fichier de plateforme ou d'un fait →
   `setting.beyond_device_limit` (§3.6), avec la valeur, la limite et son origine. Un
   choix hors de ses variantes → `setting.not_in_choices`, avec la liste.
6. **Réglage de build** : `setting.build_time`, avec la commande qui change la
   configuration du build (§3.13).
7. **Combinaison** : la fonction `check` de l'ensemble, appliquée à la structure résolue
   telle qu'elle serait après l'écriture ; échec → `setting.invalid_combination`, qui
   nomme les autres réglages en cause et leurs sources (REG-6).
8. **Pose** dans la source, puis résolution du seul réglage écrit (§3.7). Selon le
   résultat, l'enveloppe de `commandes.md` §3.5.2 rend :

| Cas | `status` | `result` | `warnings` |
|-----|----------|----------|------------|
| la valeur effective change | `done` | l'état effectif relu : valeur effective et qui tourne, source gagnante | `setting.pending_reload` (avec la cible) si le moment est un rechargement ; `setting.module_off` si le module est éteint ; `setting.lost_at_close` si c'est une valeur de session d'un réglage qui ne prend effet qu'au redémarrage de l'hôte (elle disparaîtra avant d'agir : la réponse dit d'utiliser `setting.save` ou la ligne de commande) |
| la valeur effective était déjà celle-là | `unchanged` | l'état effectif relu | — ; personne n'est prévenu, aucun événement, aucun pas d'annulation |
| la valeur est posée mais **masquée** par une source plus forte | `done` (la source a bien reçu la valeur) | l'état effectif relu, inchangé | **`setting.masked`**, qui nomme la source et la position qui l'emportent, et sa valeur (REG-14) |
| refus (étapes 1 à 7) | `failed` | — | — ; le code d'erreur dit ce qui a bloqué, avec la plage, la limite ou les réglages en cause |

**Renvoi de l'amendement 45** (deux lignes de plus à cette table) : la valeur posée est
**emportée par un autre réglage** de son ensemble (un plancher, un plafond) : `done` ou
`unchanged`, l'état relu avec `outweighed_by`, avertissement `setting.masked` ; la valeur posée
**emporte celle d'un autre réglage** : `done`, l'état relu avec `outweighs`, avertissement
`setting.outweighs`.

Une source plus forte ne provoque jamais de refus : l'écriture plus faible est posée dans
sa source, masquée, et la réponse le dit (ligne « masquée »). Elle reprendra effet d'elle-même
quand la source plus forte sera retirée. Rien n'est jeté en silence, contrairement à la
spec (INV-2, CL-28), où le refus par priorité ne va qu'au journal.

L'**essai à blanc** (`dry_run`, exigé par `commandes.md` §3.6) rend le plan : valeur
effective avant et après, consommateurs prévenus (ensembles et champs), ce qu'ils
refont (`rebuilds`), rechargement attendu.

