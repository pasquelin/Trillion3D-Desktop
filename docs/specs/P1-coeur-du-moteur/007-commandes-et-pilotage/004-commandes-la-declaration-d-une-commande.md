# commandes — 3. Architecture … 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher (partie 2/2)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### 3.3 La déclaration d'une commande

Une commande est une fonction Rust annotée, dans le module de commandes d'une crate. La
macro en tire, **à la compilation**, une déclaration statique ; rien n'est construit par
réflexion à l'exécution, appel par appel.

| Champ de la déclaration | Rôle | Vérifié par |
|-------------------------|------|-------------|
| `name` | `domaine.verbe` ou `domaine.verbe_objet`, minuscules, chiffres et `_`, segments séparés par `.` ; 64 caractères au plus ; verbe d'une liste fermée (§9.3) | la macro (grammaire), le test `names_follow_grammar` (verbe), le registre (unicité) |
| `title` | libellé court pour l'interface (clé de texte traduisible, P3b) | test de parité |
| `summary` | une ligne, 100 caractères au plus (constante, §9.4), en anglais, écrite pour un agent | macro |
| `details` | ce que fait la commande, unités, ce qu'elle rend, effets de bord, quoi appeler ensuite | test (non vide, sans répéter `summary`) |
| `effect` | classe d'effet (§3.4) | le type du contexte que reçoit la fonction (§3.4) |
| `phase` | `immediate`, `frame_boundary` (défaut), `background` | macro |
| `scope` | `track` (défaut : agit sur le monde d'une piste) ou `global` (modules, réglages, moteur, point d'entrée : accepté à la frontière de la piste principale, exécuté dans le lot de service, §3.15) ; seules les commandes `track` peuvent être envoyées par un système (§4) | macro ; test de parité |
| `args`, `result` | types Rust, décrits par la réflexion du moteur ; schémas JSON 2020-12 dérivés | §3.3.1 |
| `examples` | au moins un appel d'exemple, avec son résultat attendu quand il est déterministe | test : chaque exemple se valide contre le schéma et s'exécute dans l'hôte de test |
| `errors` | liste fermée des codes que la commande peut rendre, en plus des codes généraux | test `every_outcome_has_declared_code` ; assertion dans les builds de test |
| `undo` | `none`, `step` (un pas par appel), `recoverable` (corbeille, copie) | cohérence avec `effect` (test) |
| `destructive` | vrai si la commande peut retirer ou remplacer quelque chose qui existe : admis sur toute classe sauf `observe`, toujours vrai pour `destroy` ; donne `destructiveHint` | `check_decl` ; essai `unmarked_commands_replace_nothing` |
| `way_back` | **le retour d'une commande destructrice**, exigé dès qu'elle l'est (DEC-270) : `step` (un pas, `history.undo`) ; `undone_by = "<commande>"` (la commande qui remet ce qui a été retiré ou remplacé, ses arguments rendus par le résultat, champ `way_back` de l'enveloppe) ; `undone_by(command = "…", while = "…")` (le même, avec la condition du retour en mots) ; `undone_by = result` (le résultat nomme la commande, par exemple un travail coupé que relance la commande qui l'a lancé) ; ou `no_way_back(reason = "…", loses_work?)`, **la marque « ne se défait pas »** de DEC-270, que l'essai à blanc, le résultat, `command.describe` et la description MCP affichent ; `loses_work` : elle fait perdre le travail d'une personne, et attend d'abord l'accord d'une personne (§3.9.2) | `check_decl` (une commande destructrice sans retour ni marque est refusée au gel ; `undone_by` doit nommer une commande du catalogue) ; l'aller-retour `destroy_with_way_back_round_trips` ; `no_way_back_is_shown_before_and_after` ; **une commande qui écrit sans rien déclarer est refusée** par l'essai `every_command_says_what_it_takes_away` (`xtask/src/ways_back.rs`), sauf si `tools/commandes-sans-retrait.tsv` dit pourquoi elle ne retire rien |
| `requires` | capacités de l'hôte (`gpu`, `window`, `editor`, `document_open`…) | §3.13 |
| `when_module_off` | `refuse` (défaut), `allow` ou `answers_blocked` : refusée éteint ou en démarrage, admise bloquée (elle rend sa propre réponse « bloqué ») | §3.2 |
| `admin` | vrai si la commande touche le pilotage lui-même (allumer ou éteindre un transport, changer les portées d'une connexion en cours) : la portée `admin` est exigée en plus de la classe | §3.9.2 ; test de parité |
| `idempotent` | vrai si rappeler avec les mêmes arguments ne change rien de plus | test : appel double dans l'hôte de test |
| `connection_state` | vrai pour une commande `observe` qui ouvre ou ferme un état de sa propre connexion (un abonnement), rien du jeu ni du projet : sa classe reste `observe`, mais elle n'est pas en lecture seule (`readOnlyHint: false`) et n'est idempotente que déclarée `idempotent` ; admis sur `observe` seule, jamais avec `destructive` (la macro et le registre refusent les deux) ; publié dans le catalogue. La classe dit qui confirme, l'indication dit ce que fait l'outil : `event.subscribe` donne `readOnlyHint`, `destructiveHint`, `idempotentHint` et `openWorldHint` tous faux ; `event.unsubscribe` (aussi `idempotent`) donne seulement `idempotentHint` vrai. Les indications sortent dans le catalogue et dans les annotations des outils MCP, pas dans OpenAPI ni dans le manuel UTCP | la macro et `check_decl` ; tests `the_marks_of_what_a_command_does_stand_in_their_class`, `the_hints_of_a_subscription_say_what_it_does`, `parity_mcp_schemas` |
| `alloc_free` | vrai si le gestionnaire et son résultat n'allouent rien sur la frame | test `boundary_allocates_nothing` (§6) |
| `play` | `none` (défaut : une commande d'outil, d'éditeur ou du moteur) ou `input` : une **action de jeu** (DEC-132, DEC-136), estampillée par la porte, rejouable, et la seule sorte qu'une origine distante pourra envoyer (§3.16). Une commande `input` est `scope = track`, `control`, `frame_boundary`, `alloc_free`, `undo = none`, ses arguments sont `Copy` et tiennent dans `PLAY_ARGS_MAX_BYTES` (§9.4, constantes) ; elle peut déclarer son quota (`rate = <n> per second`), sinon le quota par joueur de §9.4 vaut | la macro (chaque contrainte, avec un message qui nomme la règle) ; test `play_inputs_follow_their_rules` |
| `since`, `deprecated` | niveau d'API d'apparition ; remplaçant et échéance | §3.5.3 |

Esquisse d'usage (signatures seulement) :

```rust
#[command_set(module = "frame")]
mod commands {
    /// Advance the simulation by `steps` fixed steps, then stay paused.
    #[command(name = "frame.step", effect = control, errors(frame.not_paused),
              example(args = r#"{"steps": 1}"#))]
    fn step(args: StepArgs, ctx: &mut ControlCtx<'_>) -> Result<StepDone, CommandError>;

    #[plan] // required for every effect except `observe`
    fn step_plan(args: &StepArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError>;
}

#[command_args]
pub struct StepArgs {
    /// Number of fixed steps to run.
    #[range(1..=100_000)]
    pub steps: u32,
}
```

`#[command_set]` rassemble les commandes d'un module Rust en une liste statique
(`commands::SET`) ; la crate l'expose, la façade de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'inscrit **si le module de
moteur est présent**. Aucune collecte par sections de l'éditeur de liens ni par
constructeur avant `main` (§11) : l'inscription est un appel explicite, dans l'ordre de
démarrage tiré du graphe des modules présents.

#### 3.3.1 Une seule description, un seul lecteur : la réflexion pilote `serde_json`

`#[command_args]` et `#[command_result]` n'ajoutent au type **qu'une** dérivation : celle de
la réflexion de `t3dd_reflect` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14). Aucune dérivation `serde` sur nos types.
Les attributs de la réflexion (`range`, `length`, `pattern`, `unit`, `default`, `rename`,
documentation des champs) sont la seule source des noms et des bornes, pour :

- le **schéma JSON 2020-12**, écrit par un seul rédacteur dans `t3dd_command`, qui lit les
  descripteurs statiques (`TypeDesc`, `FieldDesc`) ; construit une fois au gel, mis en
  cache avec le catalogue ; il accepte les mots-clés d'annotation `x-t3dd-*` que
  `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` déclare pour ses réglages ;
- la **lecture** des arguments : `serde_json` reste le lecteur (éprouvé, rapide), piloté
  par la réflexion. Le lecteur de valeurs est **`ReflectReader`** de `t3dd_reflect`, un lecteur
  à événements **sans `serde`**, le seul du moteur (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14) : `t3dd_settings` (TOML par
  `toml_edit`, JSON du joueur par notre lecteur) et `t3dd_scene` (TOML par `toml_parser`) lui
  passent leurs événements directement, sans `serde` (`001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.11, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.4).
  La graine de lecture et l'écrivain `serde` (`ReflectSeed`, `ValueToSerde`) sont **les
  adaptateurs `serde` des seules commandes** : écrits une fois dans `t3dd_reflect`, derrière son
  option `serde` (sans aucune dérivation), ils traduisent le visiteur de `serde_json` en
  événements pour `ReflectReader` et le parcours de la réflexion en `Serialize` ; seul
  `t3dd_command` active cette option et les branche sur `serde_json`. Pour
  « une valeur réfléchie d'un type donné », le lecteur parcourt les champs du
  descripteur, refuse un champ inconnu (avec les noms proches), écrit chaque champ par
  `field_mut` (rang, conversion vérifiée), **vérifie les bornes au moment où il lit la
  valeur**, et tient un ensemble de bits des champs vus pour refuser un champ requis
  absent. Une valeur non convertible est refusée, jamais convertie en zéro (`AUT-R21`) ;
- l'**écriture** des résultats : le même `Serialize` réfléchi, sur le thread du point
  d'entrée.

Ce que cela change, par rapport au premier brouillon (dérivation `serde` à côté) :

| | Effet |
|--|-------|
| schémas | aucun changement : ils venaient déjà de la réflexion |
| validation | elle n'est plus générée par une macro à part : elle a lieu pendant la lecture, une seule passe, avec le chemin exact du champ (`/spawn/count`) et la plage admise ; le test `validator_agrees_with_schema` (validateur JSON Schema indépendant, `jsonschema`, test seulement) reste et compare son verdict à celui du lecteur |
| messages d'erreur | même enveloppe ; les erreurs de syntaxe JSON gardent la ligne et la colonne de `serde_json`, les erreurs de forme et de bornes donnent le chemin du champ |
| un type d'argument | doit offrir une valeur de départ, `TypeDesc::default_value` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14), dans laquelle le lecteur écrit ; un type d'argument qui n'en a pas est **refusé à l'enregistrement de la commande**, avec le champ fautif, avant tout démarrage, et `#[command_args]` le vérifie déjà à la compilation |
| latence | une lecture par la réflexion fait, par champ, un appel par rang et une conversion vérifiée au lieu du code en ligne d'une dérivation : plus lente, sur le thread du point d'entrée seulement, jamais dans la frame. Budget proposé : ≤ 20 µs pour 1 Kio d'arguments et ≤ 2 µs de plus que le témoin `serde` dérivé pour un argument de 5 champs `[à mesurer : banc annoncé bench/commandes-latence, partie « lecture »]` — c'est du code du moteur (la réflexion), donc un banc annoncé, pas préparatoire |
| compilation | une dérivation de moins par type (`bench/macros-expansion` d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` le lit) |

C'est la forme tranchée au tour d'accord final (point 6) et accordée avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.14 :
la valeur de départ (`TypeDesc::default_value`) et `field_mut` par rang sont donnés par la
réflexion pour tout type d'argument.

**Les nombres de 64 bits** (seconde passe, T-PIL-8, `001-commandes-sommaire-et-validation.md` R5). JSON
ne garde un entier exact que jusqu'à 2⁵³ dans la plupart des clients ; une graine de partie, une
identité réseau, un nombre d'octets passent au-delà et changeraient en silence. Règle du rédacteur
de schémas, la même pour les trois surfaces et sans attribut à écrire : un champ entier de 64 bits
**dont la plage déclarée tient dans ±2⁵³** (`range` de la réflexion) est un nombre JSON ; tout autre
champ entier de 64 bits (sans plage, ou d'une plage plus large) est **toujours** un texte décimal
(`{"type": "string", "pattern": "^-?[0-9]{1,20}$", "x-t3dd-int": "u64"}`), en entrée comme en
sortie : son type ne change pas selon sa valeur. En entrée, un tel champ accepte aussi un nombre
JSON s'il est exact (au plus 2⁵³), pour la commodité d'un appel à la main. Le terminal suit la même
règle ; le manuel UTCP et le catalogue OpenAPI aussi (ils sortent du même rédacteur). Test
`u64_roundtrip_on_all_surfaces` (L1 pour le rédacteur et la lecture ; L8 sur les trois surfaces de
`p1-simulation`) : 2⁶⁴ − 1, 2⁵³ + 1 et une graine tirée font l'aller-retour à l'identique.

**Le niveau « textes » d'un jeu livré.** Les explications suivent la sortie de la
préparation (DEC-113, §3.2.3) : **incluses** en sortie « test », **retirées** en sortie
« production », avec `link`. Sans la feature `descriptions` de `t3dd_reflect` (option
`t3dd-test` du jeu absente), les schémas gardent noms, types, bornes, unités et valeurs
par défaut — la validation en a besoin — mais **pas** les phrases de documentation des
champs ; `summary` et `details` des commandes suivent le même niveau. Le catalogue le dit
(`texts: "absent"`). Un jeu qui garde `link` sans textes n'arrive que si l'auteur l'a
voulu : `link` gardé en « production » par la marque `only_in = all`. Ce que voit alors un agent : des commandes et des champs bien typés et bornés,
sans explication. L'outil `t3dd` comble le manque s'il a le catalogue **avec textes** de la
même version du moteur (fichier `t3dd.catalog.v1` produit au build, reconnu par
l'empreinte du catalogue sans textes) ; sinon l'agent voit le catalogue nu.

Pourquoi pas `schemars` dans les crates du moteur : une seule réflexion sert la scène,
l'éditeur, les réglages et les commandes (D5) ; un type d'argument porte une seule
dérivation de description ; les bornes et les unités des réglages et des commandes ont la
même source. `schemars` reste dans l'arbre par `rmcp`, dans l'outil `t3dd` seulement. C'est
un écart à la stack (§10, §13). Règle, lue avec DEC-130 : **tout surcoût de compilation au-delà
du bruit** (DEC-103), au build à froid ou à l'incrémental d'une crate de 50 types, justifie aussi
l'écart par la compilation ; dans le bruit, l'écart n'est justifié que par l'unicité de la
réflexion. (La première écriture demandait au moins 1,0 s à froid ou 10 % à l'incrémental ;
DEC-130 retire ces seuils.) **Mesuré** (`prep-commandes-compilation`, règle (a),
`bench/resultats/P1/prep-commandes-compilation.json`, commit `4979a19`, 2026-11-18, profil `dev`,
médianes de 5 essais, machine de mesure pas au repos) : sur la crate de 50 types, `schemars` ajoute
**3,33 s au build à froid** (10,30 s contre 6,97 s) et **35 % au build incrémental** (0,410 s
contre 0,303 s), au-delà du bruit dans les deux cas ; sur les feuilles vides, l'écart est dans le
bruit. **L'écart est donc justifié aussi par la compilation** (`justified_by_the_build_too`).

La confiance d'un texte (`untrusted`, `trusted`) et le genre « chemin » d'un argument se lisent dans la réflexion : drapeaux `FieldFlags::UNTRUSTED`, `TRUSTED` et `PATH`, posés par la dérivation ou par un descripteur écrit à la main. Le rédacteur de schémas et la porte les lisent ; la déclaration n'a pas de liste à part.

**Ce que les macros acceptent et refusent.**
- Le type qui nomme une commande est `<Fonction>Command` (`SessionInfoCommand`) et a la visibilité de sa fonction. Deux fonctions qui donneraient le même nom sont refusées avec un message ; une fonction dont `<Fonction>Command` serait l'alias d'un sujet l'est aussi.
- Un gestionnaire prend ses arguments par `&` (par valeur s'ils sont `Copy`). Il rend son résultat (« fait »), ou l'écrit sur place et rend « rien à faire » ou « en attente » ; un travail de fond prend toujours cette dernière forme. `errors(...)` prend les chemins des codes `error_code!`. Le résumé est le premier paragraphe du `///`. Le plan d'une commande `x` est `x_plan` ; il est permis sur une commande `observe`. Une commande `observe` peut prendre `&mut ObserveCtx<'_>`.
- Un sujet s'écrit `#[event_topic(name = "…")] type X;` : sans type, sa charge est `EventWords { words: Vec<u64> }` (`event.words`, `decl.rs`), la charge de tous les sujets du moteur. `name` prend un texte ou le chemin de la constante qui porte le nom (`grammar::check_topic_name` est une fonction constante ; deux noms dont l'un est un chemin sont comparés à la compilation par `grammar::same_text`). Un alias qui nomme son type (`type X = Charge;`) donne une autre charge : seuls les sujets `dev.*` de l'outillage en ont une. Un sujet écrit à la main se fait par `TopicDecl::of_words(name, summary)` (`const fn`). Les mots bruts d'un événement ont le type `EventPayload = [u64; EVENT_PAYLOAD_WORDS]` (`events.rs`), écrit une fois. La documentation `///` d'un sujet dit ses mots ; celle du module `#[command_set]` dit ce qui vaut pour tous les sujets du domaine. Le nom du sujet porte le sens des mots (schéma commun déclaré une fois, comme `$defs` de JSON Schema). Le static d'un sujet porte le nom de l'alias en majuscules. Deux sujets du même nom sont refusés, dans un ensemble par la macro, entre ensembles par le registre. Le résumé d'un sujet suit `SUMMARY_MAX_CHARS` comme celui d'une commande.
- `applied_at_boundary` n'est permis qu'aux classes `edit`, `persist` et `destroy` ; la macro et `check_decl` le refusent ailleurs.
- `SystemSendable` n'est écrit que pour ce que `run_sent` joue : une commande `control` de portée `track` et une action de jeu. Une commande `control` qui tourne en fond ne l'est pas.
- Une action de jeu écrit `alloc_free`. Un chemin dans ses arguments est refusé à la compilation sur les champs et variantes du premier niveau, plus profond par le registre à l'inscription.
- `untrusted` et `trusted` sont refusés sur des arguments.
- `#[cfg(…)]` est refusé sur une commande, un plan ou un sujet. `#[cfg_attr(…)]` n'est refusé que s'il pose un `cfg` sur un élément marqué ou une marque de l'ensemble. Sur un type, `command(…)` ou `plan(…)` écrit sans chemin n'est pas une marque quand un `derive(…)` du type est présent sous les mêmes conditions : c'est l'attribut de cette dérivation.
- Une durée de vie nommée dans la signature d'une commande ou d'un plan est refusée ; le message dit d'écrire `'_`.
- `#[command_set]` sans `module` est réservé au socle et à l'outil.
- L'argument `phase` d'une commande « geste » est un choix dont les variantes sont exactement `begin`, `update`, `end`, dans cet ordre. Une `const fn` de `grammar` le vérifie ; `check_decl` la refait à l'inscription. Le nom du champ est écrit une fois, dans `grammar`.
- La déclaration est un static sans nom global, écrit dans la valeur de `TypedCommand::DECL` : son adresse l'identifie. Les noms propres à l'expansion commencent par `__t3dd` ou `__T3dd` et ne rencontrent jamais ceux de l'auteur.
- La grammaire d'un verbe, la recherche d'un champ et d'un chemin au premier niveau et le nombre minimum de segments d'un nom vivent dans `t3dd_command::grammar` en `const fn`. La macro les appelle par `__macro_support`.
- Le code produit ne nomme que `::t3dd_command` : ce dont il a besoin dans `t3dd_reflect` et `t3dd_base` passe par `#[doc(hidden)] pub mod __macro_support`, qui ré-exporte toute la réflexion (`pub use t3dd_reflect::*`).

**Les valeurs dont le type n'est connu qu'à l'appel** (dans le code depuis le lot `commandes-pour-le-monde`).
- **Deux types de texte JSON gardé tel quel**, dans `crates/t3dd_command/src/value.rs`. `ValueText` (nom de réflexion `command.value_json`) garde la valeur d'un type que seul l'appel nomme ; un `ValueText` vide veut dire « absent » (valeur de départ du type). `ArgsText` (`command.args_json`) fait de même pour les `args` imbriqués de `command.batch` et `command.call` : `args` nul ou absent devient `{}`, `args` qui n'est pas un objet rend `invalid_arguments` (« `args` is a JSON object of the arguments of the command it names »).
- **Lecture et écriture, une fois.** `read_value_json(target: &mut dyn Reflect, value: &ValueText) -> Result<(), CommandError>` est le lecteur des arguments (`ReflectSeed` sur `serde_json`, `UnknownFields::Refuse`, `NameRule::LookupOnly`, bornes vérifiées en lisant) ; `read_reflected_args` de `gate.rs` appelle le même lecteur et rend le chemin du champ fautif, que l'appelant place sous le chemin de l'argument (`components[2].value.speed`). `write_value_json(value: &dyn Reflect, out: &mut ValueText)` passe par `ValueToSerde` avec la règle des entiers de 64 bits (§3.3.1). Rejeté : lire une `Box<RawValue>` par `ReflectSeed`, car `ReflectSeed` sert aussi le TOML des réglages et l'arbre de la scène.
- **Les places, calculées une fois.** À l'inscription d'un ensemble (`RegistryBuilder::add_set`), le registre garde par commande les chemins des types `command.value_json` et `command.args_json` (`ValueSlots`) : champs, éléments de liste, valeur facultative. Une commande sans place paie le test d'une liste vide. À l'entrée (`read_args`), pour une commande à places seulement, le texte des arguments est lu en `serde_json::Value`, et chaque place (tout JSON ; `null` ou absente : vide) devient son texte, borné par `command.value_max_bytes` (au-delà : `invalid_arguments` au chemin de la place). À la sortie, l'unique sérialiseur de l'enveloppe écrit la place comme le JSON qu'elle tient (`serde_json::value::RawValue`, option `raw_value` de `serde_json` au `Cargo.toml` racine, sans autre dépendance) et une place vide comme `null` ; le journal des arguments garde de même des objets. Un client écrit et lit toujours des objets, jamais des textes. `carries_nested_args`, `nested_args_as_text`, `nested_args_as_objects`, `nested_args_in_schema` et `for_each_nested` sont retirés au profit des places ; `command.batch` et `command.call` gardent leur conduite, `call_by_name_wait_ms` comprise.
- **Schéma.** Une place de type `ValueText` est `{}` (tout JSON) avec `x-t3dd-kind: "value"`. Une place de résultat porte `x-t3dd-untrusted` d'office (§3.9.4). La description de la commande dit quel argument nomme le type ; `component.describe` en rend le schéma.
- **Réglage `command.value_max_bytes`** : entier, défaut 1 Mio (une valeur de composant, de ressource ou d'événement fait quelques centaines d'octets ; une donnée plus lourde est un asset), bornes 1 Kio à 64 Mio, octets, `machine = none`, `global`, projet, `author`, `next_boundary`. Champ de `CommandSettings` déclaré par la façade (`crates/t3dd_engine/src/settings/command.rs`), défaut et bornes écrits dans `crates/t3dd_command/src/settings.rs`, porté par un mot atomique de `LiveSettings`, lu par la porte pour une commande à places seulement.
- **Rejeté** : un genre `ValueKind::Any` dans la réflexion (chaque visiteur, lecteur, rédacteur et schéma de `t3dd_reflect` devrait l'apprendre, pour une valeur invérifiable avant que l'argument frère nomme son type) ; faire écrire par le client le JSON de la valeur en texte échappé.
- **Essais promis** (`crates/t3dd_command/src/tests/values.rs`, neuf) : `a_value_slot_takes_any_json_and_gives_it_back`, `a_value_past_its_bound_is_refused_at_its_field`, `a_value_refused_names_its_path_inside_the_argument`, `a_wide_integer_in_a_value_is_text`, `a_command_without_value_slot_reads_as_before` (mêmes allocations qu'avant), `the_schema_of_a_value_slot_is_any_json`, `nested_args_are_objects_never_texts`, `a_null_args_is_an_empty_object_and_a_list_is_refused`.
- **Précisions écrites au lot `commandes-pour-le-monde`** (le texte ci-dessus était muet) :
  - **Où vit une place.** Le registre suit une place par les champs d'une structure, le champ d'une enveloppe (`struct X(T)`), les éléments d'une liste et une valeur facultative. Une place dans une énumération, dans un tuple de plusieurs champs ou dans un type qui se contient (un arbre : ses places n'auraient pas de fin) est refusée à l'inscription (`command.declaration_invalid`, avec le type qui la tient). Les places du résultat se calculent de même, au gel.
  - **Une place vide.** Une valeur absente et des `args` absents s'écrivent `null` à la sortie et dans le journal des arguments ; des `args` nuls se lisent `{}`. Le schéma d'arguments n'écrit aucun `default` pour une place.
  - **Le schéma d'une place.** Une place `ValueText` porte `x-t3dd-kind: "value"` et `x-t3dd-untrusted: true` partout, arguments compris : le rédacteur unique ne sait pas s'il écrit un résultat, et une valeur vient toujours d'une donnée. Une place `ArgsText` est `{"type": "object"}`.
  - **Le chemin d'une valeur refusée.** `read_value_json` rend `invalid_arguments` avec le chemin du champ dans la valeur, en noms, dans son texte et dans le détail `inside` (`VALUE_PATH_DETAIL`). L'appelant pose le chemin de la place par `CommandError::at_field`. L'enveloppe écrit alors `field` = chemin de la place, puis chemin intérieur (`/entries/1/value/speed`).
  - **La borne `command.value_max_bytes` est celle de la porte**, et de `command.call` qui y passe. Les autres lecteurs d'arguments (scripts, rejeu, travaux) lisent les places sans borne. Des arguments typés donnés en Rust ne sont pas relus en texte : leurs places ne sont pas bornées.
  - **L'écriture brute.** Le sérialiseur de l'enveloppe bâtit le résultat d'une commande à places en valeur JSON (chaque `f32` comme son texte), puis l'écrit avec ses places en `RawValue`. La valeur JSON de l'enveloppe (`Envelope::json_value`) confie la structure de `RawValue` au sérialiseur de valeurs de `serde_json`, qui la lit comme la valeur qu'elle tient.
  - **Pour le Rust.** `ArgsText::of_object` bâtit des `args` depuis un texte d'objet ; `ArgsText` se lit comme un `str` (`{}` quand il est vide). `ValueText::json` rend `None` pour une valeur absente.

### 3.4 Classes d'effet : le risque se déduit de ce que la commande peut toucher

Trillion3D déclare un risque par jugement, sans contrôle, avec des
incohérences. Ici, la classe d'effet **détermine le type du contexte**
que reçoit la fonction : une commande ne peut pas faire plus que sa classe, le compilateur
le refuse.

| Classe | Sens | Contexte reçu | Annulation | Indices MCP posés |
|--------|------|---------------|------------|-------------------|
| `observe` | ne change rien | `&ObserveCtx` : lecture seule | sans objet | `readOnlyHint: true`, `idempotentHint: true`, `destructiveHint: false`, `openWorldHint: false` ; une commande `observe` marquée `connection_state` : `readOnlyHint: false`, `idempotentHint` seulement déclarée `idempotent` |
| `control` | change un état de session qui ne s'enregistre pas : pause, pas, sélection, vue, niveau de journal, monde vivant en jeu | `&mut ControlCtx` | aucune : une autre commande le défait ou le refait à l'identique, nommée dans la colonne « Destructrice ? » du design | `readOnlyHint: false`, `destructiveHint` selon la déclaration `destructive` (§3.4.1), `idempotentHint` selon la déclaration, `openWorldHint: false` |
| `edit` | change un document ouvert | `&mut EditCtx` : porte la portée du pas (§3.8) | un pas par appel | idem `control` : `destructiveHint: true` pour une édition déclarée `destructive`, qui peut retirer ou remplacer ce qui existe |
| `persist` | écrit hors du processus (fichiers du projet), récupérable | `&mut PersistCtx` : seul contexte qui porte le jeton d'écriture de fichiers ; `replace_files`, `remove_files`, `keep_copies` (une copie d'origine `discarded` de ce qu'elle abandonne) ; ses lectures, jamais un effacement brut | `recoverable` : corbeille ou copie | idem `control` : `destructiveHint: true` pour une écriture déclarée `destructive`, qui peut remplacer ou retirer un fichier qui existe |
| `destroy` | retire ou remplace en bloc ce qu'une personne a fait ou gardé (changements non enregistrés abandonnés, contenu remplacé, rapports retirés), **en gardant de quoi revenir**, ou ce qui ne se défait pas par nature, sous la marque de DEC-270 | sans travail de fond, `&mut DestroyCtx` : le monde vivant de la piste, les lectures de fichiers, un fichier retiré par `remove_files` (copie gardée) ; aucun pas, aucun effacement brut. **Avec un travail de fond** (relire, copier, appliquer en tranches) : `Entry::Background { effect: Destroy }`, son travail reçoit `&mut JobCtx` (`keep_copies`, `remove_files`), sa fin à la frontière `&mut EditCtx` (`record_step`, `again`) | `step` (`history.undo`, `history.redo`), ou `recoverable` avec `undone_by` (la copie, et la commande qui la remet), ou la marque `no_way_back` | `destructiveHint: true` |
| `external` | sort de la machine ou coûte (réseau, compte) ; aucune en P1 | `&mut ExternalCtx` | aucune ; une commande `external` déclarée `destructive` porte la marque `no_way_back` | `openWorldHint: true`, `destructiveHint` selon la déclaration |

Tous les indices MCP sont posés explicitement (la spécification MCP prend `destructiveHint`
et `openWorldHint` vrais par défaut). Le jeton d'écriture de fichiers est un type que seuls
`PersistCtx`, `DestroyCtx` et le `JobCtx` d'une commande marquée destructrice fournissent, et
aucun contexte n'efface sans copie : `files()` ne rend plus que des lectures (et 71) ; dès P1,
une commande n'écrit un fichier que par `PersistCtx::replace_files` (§3.4.1), que la façade
d'entrées-sorties de P4 reprendra. Le test `effect_matches_reach` exécute chaque
commande `observe` dans l'hôte de test et vérifie que les empreintes du monde, des
documents et des réglages n'ont pas bougé.

**Le dossier de build n'est pas un fichier du projet.** Une commande qui lance `cargo`
(`dev.check.run`, `dev.crate_graph.check`, `dev.build_time.measure`, `project.module.check`,
`project.module.check_presence`, `project.module.suggest`) peut écrire le fichier de verrou
et des produits régénérables dans le dossier de build : elle est `control`, jamais
`observe` (elle change quelque chose) ni `persist` (rien du projet n'est perdu). Une
commande qui écrit un fichier qu'on garde (les résultats d'un banc, un manuel, un script)
est `persist`.

#### 3.4.1 Ce que garantissent `persist` et `destroy`, dès P1

**`persist` : une écriture en lot, durable selon une politique, une copie gardée, toujours.**
Une commande n'écrit des fichiers que par `PersistCtx::replace_files(files)` de
`t3dd_command` ; `PersistCtx::replace_file(path, bytes)` en est le cas à un fichier. Six
temps, sur une tâche déclarée bloquante, jamais dans la frame. « Synchroniser » veut dire,
ici et plus bas, avec `full` ; avec `none`, rien ne l'est.

1. **temporaires** : chaque fichier s'écrit sous `.<nom>.<n>.t3dd-writing` dans son propre
   dossier (`n` : un numéro tiré pour le lot), son empreinte (`ContentHash`) calculée en
   l'écrivant ; l'écrivain tient un **verrou exclusif** sur chaque temporaire jusqu'à la fin
   du lot (`File::try_lock` de la bibliothèque standard, stable dans la toolchain du dépôt
   1.99.1 : essayé le 2026-11-17, un second `try_lock` sur le même fichier échoue) ; puis
   les temporaires sont synchronisés selon `persist.sync` (ci-dessous) ;
2. **copies gardées** : pour chaque fichier qui existe, sa version actuelle entre dans la
   **réserve de copies** — par un **lien dur** quand la réserve est sur le même système de
   fichiers et que celui-ci les admet (aucun octet copié, même pour un gros fichier : l'ancien
   contenu reste sous le lien quand le renommage remplacera le nom), par une copie sinon, la
   copie étant synchronisée ; jamais zéro copie gardée. Un fichier qui est un lien symbolique est
   toujours copié : le lien dur garderait le lien, pas le texte ;
3. **fiche de reprise** : dans le sous-dossier `pending/` de la réserve, un fichier par lot :
   pour chaque fichier, son chemin, son temporaire, sa copie gardée, l'empreinte de
   l'ancienne version (ou « absent ») et celle de la nouvelle, et si les temporaires ont été
   synchronisés ; la fiche est synchronisée à son tour ;
4. **dossiers, avant le premier renommage** (macOS, Linux) : les dossiers des temporaires, la
   réserve et `pending/` sont synchronisés. La page `fsync(2)` de Linux le demande : l'entrée
   de dossier d'un fichier neuf n'est durable qu'après un `fsync` du dossier. Sans cela, une
   coupure pourrait laisser des renommages faits et la fiche ou une copie gardée disparues ;
5. **renommages**, fichier par fichier : le temporaire est renommé sur le nom ; puis les
   dossiers d'arrivée sont synchronisés (macOS, Linux) ;
6. **fin** : la fiche de reprise est retirée ; seulement alors l'écriture est réussie et la
   commande répond.

Règles d'un lot :

- Un chemin écrit nomme un fichier une fois : le même chemin deux fois dans un lot est refusé. Un retrait qui nomme deux fois un chemin le retire une fois.
- Chaque appel d'une même commande ouvre son propre lot : une commande écrit ou retire deux fois le même fichier, en deux appels.
- Une fiche qui attend sur un des fichiers se règle d'abord, aussi pour une écriture ou un retrait sans copie gardée. Un stockage sans dossier pour la réserve (`StorageBackend::holds_root`) n'a aucune fiche à régler.
- Le nom du lot écrit dans une fiche est celui de son fichier ; sinon la fiche est abîmée.
- Un renommage sur un lien symbolique garde le lien : il remplace le fichier que le lien nomme, puis synchronise le dossier de ce fichier selon `persist.sync`. Sur un autre disque, aucun renommage ne passe : les octets sont écrits à côté de la cible, synchronisés selon `persist.sync`, puis renommés. Le temporaire est lu par le descripteur qui tient son verrou : sous Windows, un verrou interdit la lecture par tout autre descripteur, même du même processus. Un lien dont la cible n'existe pas est remplacé par le fichier écrit.
- **Une écriture ne sort jamais du dossier du projet par un lien** (choix du mainteneur, 2026-12-20, spec des réglages 168). Avant tout effet, `replace_files` demande au stockage, pour chaque fichier de la racine `project`, où il mène une fois ses liens suivis, ceux de ses dossiers compris (`StorageBackend::link_out_of_project`). Hors du dossier du projet, l'écriture est refusée (`command.link_outside_project`, code général) : le message nomme le fichier et la cible ; aucun temporaire, aucune copie, aucune fiche. `remove_files` refuse de même un retrait, avant toute copie gardée. L'essai à blanc d'une écriture ou d'un retrait refuse de même. Le stockage natif refuse aussi l'écriture, le renommage et le retrait d'un fichier du projet qui mène hors du projet : une copie remise, une écriture reprise ou défaite, un lien posé entre-temps. Les autres racines gardent leur règle : le fichier commun à tous les projets vit dans le dossier de la personne. La même fonction (`persist::landing_out_of`) sert l'éditeur pour une scène. **Un lien n'atteint pas non plus un fichier gardé** (`006-commandes-securite.md` §3.9.2) : depuis toute racine, une écriture ou un retrait qui mène par un lien à un fichier de réglages, à un fichier de la personne ou à une copie est refusé de même.
- **Un volume qui ne dit pas ses chemins résolus** (précision du lot `windows-essais-et-fichiers`, demande 54). Sous Windows, le système ouvre les fichiers de certains volumes (disque en mémoire, disque virtuel, certains partages) sans donner leur chemin résolu (défauts ouverts 48249, 129237 et 168008 de la bibliothèque standard de Rust, lus le 2026-12-22). Quand le fichier est là et que le système refuse son chemin, le stockage suit les liens lui-même, nom après nom. Il donne à chaque nom la casse du disque, et au début du chemin la forme du système. Le contrôle « jamais hors du projet » reste donc entier sur ces volumes. Sur un volume sans lettre, le système répond « chemin absent » : sans cette règle, une écriture sortait du projet par un lien. Un fichier absent garde le refus du système. Quand un lien est là et que rien ne dit où il mène, l'écriture est refusée. Un nom court de Windows (`PROGRA~1`) reste tel quel : un lien écrit avec un nom court peut être refusé, jamais accepté à tort.
- Quand un lot crée un dossier, le dossier qui le contient est synchronisé aussi, jusqu'au premier qui existait.
- Un retrait qui échoue en route remet les fichiers déjà retirés, chacun depuis sa copie gardée. L'échec de la synchronisation d'un dossier compte aussi. L'erreur nomme chaque fichier qui n'a pas pu être remis, avec sa copie. Un retrait sans copie gardée ne remet rien : l'erreur nomme les fichiers partis.

La réserve de copies et les fiches de reprise vivent dans un dossier de données de l'utilisateur, jamais dans un cache : `$XDG_DATA_HOME` sous Linux, `~/Library/Application Support` sous macOS, `%LOCALAPPDATA%` sous Windows, puis `t3dd/backup` (réglage `persist.backup_dir`). Le choix d'un dossier de données, et non d'un cache, est
voulu : ce qui rend `persist` récupérable ne doit pas disparaître sous un nettoyeur. La
spécification « XDG Base Directory » 0.8 réserve `$XDG_CACHE_HOME` aux « données non
essentielles » et `$XDG_DATA_HOME` (défaut `$HOME/.local/share`) aux « fichiers de données »
de l'utilisateur ; le guide d'Apple (« File System Programming Guide », table A-1,
https://developer.apple.com/library/archive/documentation/FileManagement/Conceptual/FileSystemProgrammingGuide/MacOSXDirectories/MacOSXDirectories.html)
dit de `Caches` que les applications ne doivent « jamais compter sur l'existence » de ses
fichiers, et d'`Application Support` qu'il contient les fichiers que l'application crée et
gère pour l'utilisateur ; sous Windows, `%LOCALAPPDATA%` est `FOLDERID_LocalAppData`
(défaut `%USERPROFILE%\AppData\Local`, page « KNOWNFOLDERID » de Microsoft Learn), et
qu'aucun nettoyage du système ne le vide est `[à vérifier]`. La réserve garde
`persist.backups_kept` versions par chemin, au moins une. Le résultat nomme les copies
gardées ; `backup.list {path?}` les liste, `backup.restore {path, copy?}` remet une copie
(elle-même `persist` : la version qu'elle remplace est gardée à son tour).

**Ce qui est promis après une coupure** — de courant, ou un arrêt du système ; un arrêt du
seul processus laisse toujours l'ancienne ou la nouvelle version complète, le cache du
système survivant. Ce que fait chaque appel de synchronisation sur chaque système est établi
et sourcé dans `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`67355ac`, §3.13 : `File::sync_all` fait `F_FULLFSYNC` sur une
plateforme Apple, page `fcntl(2)` ; `fsync` et l'entrée de dossier sous Linux, page `fsync(2)` ;
`FlushFileBuffers` et `MoveFileExW` sans `MOVEFILE_WRITE_THROUGH` sous Windows) ; ce design
ne fait que s'en servir :

| `persist.sync` | Ce qui est fait | macOS (APFS) | Linux | Windows |
|----------------|-----------------|--------------|-------|---------|
| `full` | `sync_all` sur chaque temporaire, chaque copie faite par copie, la fiche ; puis, avant le premier renommage, `sync_all` des dossiers des temporaires, de la réserve et de `pending/` ; après les renommages, des dossiers d'arrivée | chaque fichier est l'ancienne ou la nouvelle version, complète ; une écriture coupée se **termine** ou **revient** (reprise, ci-dessous) ; que `sync_all` d'un dossier rende ses entrées durables sous APFS, et donc la fiche, les copies et les renommages après une coupure : `[à vérifier : documentation d'Apple]` | les mêmes : la fiche, les copies gardées et les temporaires sont durables, entrées de dossier comprises, avant le premier renommage, et les renommages le sont quand la commande répond (`fsync` du fichier puis du dossier, `fsync(2)`) | chaque fichier est l'ancienne ou la nouvelle version `[à vérifier : remplacement atomique de MoveFileExW, documentation de Microsoft]` ; aucune synchronisation de dossier n'existe : les entrées de la fiche et des copies ne sont pas promises durables, donc ni la reprise après une coupure ni la durabilité des renommages ne sont promises ; après un arrêt du processus seul, la reprise vaut |
| `none` | aucune synchronisation, ni de fichier ni de dossier | Avec `none`, après un arrêt du processus seul, une écriture coupée se termine ou revient ; après une coupure de courant ou un arrêt du système, rien n'est promis, ni le contenu ni la détection : si la fiche de reprise a survécu, l'écriture coupée est signalée, et ramenée à la version gardée si celle-ci est intacte. Réservé aux essais et aux bancs | idem | idem |

**Le défaut est `full`, mesuré** (banc préparatoire `prep-scene-formats`, question **Q-SC6**,
règle 6 de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md` ; `bench/resultats/P1/prep-scene-formats.json`,
commit `6515a8d`, DEC-124, machine de mesure au repos) : 16 fichiers de 1 Mio s'écrivent
avec `full` en **77,2 ms** (médiane de 11 ; écart interquartile 6,6 ms ; p95 82,3 ms), sous le
seuil de 200 ms. La règle retient donc `full`, et **`rustix` n'entre pas** dans les
dépendances (§10). La mesure publiait aussi, pour mémoire, un `fsync` simple par fichier puis
une seule vidange (12,1 ms, six fois plus rapide) : sans `rustix`, aucune interface sûre ne
l'offre sur une plateforme Apple, où `sync_all` et `sync_data` font tous deux `F_FULLFSYNC` ;
cette valeur (`once`) quitte donc le réglage (§11). Pour une grosse scène, 256 fichiers de
1 Mio prennent 1,29 s avec `full`, en tâche de fond, jamais dans la frame.

**Ce que coûte la synchronisation des dossiers**, mesurée par le même banc (`full` avec et
sans `sync_all` du dossier, médianes) : **dans le bruit** pour 16 fichiers (1 Mio : 80,0 contre
77,2 ms ; 64 Kio : 74,0 contre 72,3 ms) et pour 256 fichiers (1 292,8 contre 1 291,7 ms ;
1 233,1 contre 1 233,3 ms) ; **+4,9 ms pour un seul fichier** (1 Mio : 9,9 contre 5,1 ms ;
64 Kio : 9,9 contre 5,1 ms). Elle est faite avec `full`, sous macOS et Linux. Linux et Windows
sont **conçus sans être mesurés**.

**La reprise d'une écriture coupée.** Au premier usage du mécanisme dans un processus, le
dossier `pending/` est listé une fois. Une fiche qui y reste est une écriture coupée ; elle
est traitée **à la prochaine écriture** d'un de ses fichiers par le mécanisme, ou par
`persist.pending.resume`, jamais en lisant. Pour chaque fichier de la fiche, la reprise
regarde d'abord **le fichier d'arrivée** : s'il porte l'empreinte nouvelle, il est **déjà
renommé** ; s'il porte encore l'empreinte ancienne (ou s'il est absent alors que la fiche dit
« absent »), il **n'est pas renommé** et n'a jamais quitté sa version précédente. Seul un
fichier déjà renommé a besoin de sa copie gardée pour revenir ; seul un fichier pas encore
renommé a besoin de son temporaire pour se terminer :

| Ce que la fiche et le disque disent | Ce qui est fait | Comment c'est dit |
|-------------------------------------|-----------------|-------------------|
| temporaires synchronisés (`full`), et chaque fichier pas encore renommé a son temporaire, présent avec l'empreinte nouvelle | l'écriture est **terminée** : pour chaque fichier pas encore renommé, sa copie gardée est faite d'abord si elle manque (elle est prise sur le fichier d'arrivée, intact), puis le renommage ; synchronisation des dossiers ; fiche retirée. Les copies des fichiers déjà renommés ne sont pas lues | sujet `persist.write_resumed {batch, files, outcome: "completed"}` ; avertissement `persist.write_interrupted` dans l'enveloppe de la commande qui l'a déclenchée |
| un fichier pas encore renommé dont le temporaire est absent ou abîmé, ou temporaires non synchronisés (`none`) ; et chaque fichier **déjà renommé** a sa copie gardée, présente avec l'empreinte ancienne | l'écriture **revient** : chaque fichier déjà renommé reprend sa version précédente depuis sa copie (un fichier que la fiche dit « absent » avant le lot est retiré) ; un fichier pas encore renommé est déjà revenu, et sa copie, présente ou non, ne sert pas ; les temporaires restants et la fiche sont retirés. C'est le cas d'une coupure entre les temps 3 et 4 : fiche présente, un temporaire et une copie disparus, aucun renommage ; tout revient, rien n'est abîmé | `persist.write_resumed {…, outcome: "rolled_back"}` ; même avertissement |
| un fichier qui n'a ni l'empreinte ancienne ni la nouvelle (changé par un autre outil depuis, ou abîmé par une coupure avec `none`) ; ou un fichier **déjà renommé** dont la copie gardée est **absente** ou **abîmée**, quand l'écriture ne peut pas se terminer | rien n'est touché ; la fiche reste | code `persist.write_torn` : la commande échoue, avec `backup.restore` et `persist.pending.resume {batch, accept: true}` (garder le disque tel qu'il est, explicitement) dans `hint_command` |

**Lire n'écrit rien.** Un lecteur qui passe par le mécanisme (`persist::pending_write(path)`,
une lecture du dossier `pending/`) apprend qu'une écriture coupée concerne son fichier, et
quoi lire ; il le **signale** et ne réécrit rien. Ainsi l'ouverture d'un document reste une
lecture (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` dit ce que la scène en montre).

`persist::TEMPORARY_NAME_EXTRA_BYTES` (69 : `.<fichier>.b<jeton>-<numéro>.t3dd-writing`) et
`persist::COPY_PATH_EXTRA_BYTES` (`copies/<racine>/<chemin>/<numéro>`) disent la place qu'une
écriture ajoute à un chemin, calculée des constantes du format. `temporary_name(fichier, lot)` et
`batch_name_of(jeton, numéro)` sont les seules écritures de ces noms. Un appelant qui borne ses
chemins (`scene.path_too_long`) laisse cette place.

**Promis, pas encore dans le code : ce que la reprise ferait, lu sans rien écrire**
(`commandes-reprise-lue`, après `commandes-L1`, puis `scene-L6`).
- `persist::pending_outcome(storage, path) -> Result<Option<PendingOutcome>, CommandError>` lit
  la fiche et les empreintes des fichiers du lot, de leurs temporaires et de leurs copies
  gardées. Il rend ce que `resume` ferait, sans écrire, renommer ni effacer.
- `PendingOutcome { batch, kind, files }`. `PendingKind` : `Completes` (temporaires
  synchronisés et intacts), `RollsBack` (un temporaire absent ou abîmé, ou `persist.sync = none`
  avec une fiche survécue, et chaque copie gardée intacte), `Torn` (ni l'un ni l'autre :
  `persist.write_torn`). `PendingFile { path, read }` : `read` est le chemin de la version que la
  reprise laissera (le temporaire d'un fichier pas encore renommé quand elle termine, la copie
  gardée d'un fichier déjà renommé quand elle revient, sinon le fichier ; pour `Torn`, le fichier
  tel qu'il est).
- Le jugement s'écrit une fois : `resume_record` se coupe en un jugement qui lit seulement,
  employé par `pending_outcome` et `resume`, puis l'application, propre à `resume`. La scène en
  tire `scene.save_interrupted` et `scene.save_torn` (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13).
- `MemoryStorage` gagne le levier `cut_at(CutPoint)` sous `test-support` : avant le premier
  renommage, après le premier, après le dernier, avant l'effacement de la fiche.
- Essais : `persist_outcome_reads_without_writing`, `persist_outcome_is_what_resume_does`,
  `persist_outcome_unsynced_rolls_back`. Méthode : la phase d'analyse d'ARIES (Mohan et al.,
  1992) et le jugement de journal « chaud » de SQLite, en lecture seule.

**Temporaires orphelins.** Un temporaire qu'aucune fiche ne cite (coupure avant la fin du
temps 3 : les anciennes versions sont intactes) est retiré par la prochaine écriture du même
fichier, **seulement si son verrou se prend** : un temporaire verrouillé appartient à une
écriture en cours, peut-être d'un autre processus, et reste. Le système rend le verrou à la
mort du processus, sans rien laisser. `persist.pending.list` les liste, avec les fiches.

**Plusieurs fichiers.** Un lot n'est pas atomique sur le disque : une coupure pendant le temps
5 laisse des fichiers nouveaux et des anciens, et c'est la fiche qui permet de terminer ou de
revenir. Deux processus qui écrivent le même fichier en même temps ne sont pas protégés l'un
de l'autre (la dernière écriture gagne, l'autre version est dans la réserve).

C'est **le seul mécanisme d'écriture de fichier et de copie de secours du moteur** (DEC-072) :
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` passent par lui, avec ces réglages et ces commandes communs, et ne
gardent que ce qui leur est propre (ce que déclenche la remise d'un fichier de réglages ; pour
la scène, qui enregistre un document en tranches comme un seul lot de `replace_files` et n'a
plus de fiche à elle (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `cc0070f`), ce que l'ouverture montre d'une écriture coupée et
la remise d'une copie dans un document ouvert, `scene.reload {backup}`). L'outil `t3dd` lie `t3dd_command` : ses écritures
(`utcp.export_manual`, `project.module.generate`, `session.export_script` avec `path`)
suivent la même règle.

Tests, par injection de faute (un point d'échec dans l'écrivain, compilé pour les seuls tests
de la crate) : `persist_keeps_backup` ; `persist_cut_before_first_rename_keeps_old` (anciennes
versions intactes, reprise : retour, temporaires retirés) ;
`persist_cut_between_renames_completes` (`full` : l'écriture est terminée à la reprise) ;
`persist_cut_between_renames_unsynced_rolls_back` (`none`, arrêt du processus seul : retour aux versions gardées) ;
`persist_cut_after_last_rename_closes_record` (fiche retirée, rien d'autre) ;
`persist_cut_between_record_and_folders_rolls_back` (coupure entre les temps 3 et 4 : fiche
présente, un temporaire et une copie gardée absents, aucun renommage ; la reprise retire la
fiche et les temporaires restants, aucun `persist.write_torn`) ;
`persist_renamed_without_copy_is_torn` (un fichier déjà renommé sans copie intacte et un
temporaire manquant : `persist.write_torn`, rien n'est touché) ;
`persist_orphan_temp_removed` (retiré seulement si son verrou se prend ; un temporaire verrouillé reste) ;
`persist_read_reports_without_writing` (une lecture signale et n'écrit rien) ;
`persist_torn_file_untouched`.

**`destroy` : une transaction qui dit comment on revient** (PIL-9 fait foi). Une commande `destroy` suit le chemin de toutes : essai à blanc (son plan dit
ce qui sera retiré, avec les tailles), confirmation d'une personne par défaut sur toute
surface d'agent (§3.9.2), clé de requête contre un double effet, entrée au relevé. **Tout ou
rien** : ce qu'elle change est validé en entier avant la première tranche, ce qu'elle touche
est tenu de son acceptation à sa fin par le module qui le possède (aucune autre commande ne voit
un état partiel), et l'application va au bout. **Deux formes, celles
que le registre a déjà** : sans travail de fond, une `Entry::Destroy` s'applique en une
fois (à la frontière de sa piste avec le monde vivant, ou seule dans un travail pour retirer des
fichiers) ; avec un travail de fond (relire un fichier, garder une copie, appliquer en tranches),
c'est un `Entry::Background { effect: Destroy }` avec `applied_at_boundary` (§3.7.1) : son travail
reçoit un `JobCtx` (`keep_copies`, `remove_files`), sa fin à la frontière un `EditCtx`
(`record_step`, et `again()` pour les tranches, comme une édition longue). **Elle dit son
retour** (`way_back`, §3.3) : un pas dans l'historique de chaque document qu'elle change
(`history.undo` la défait, `history.redo` la refait) ou `undone_by` (la commande qui remet ce
qu'elle a retiré, ses arguments rendus par le résultat) ; ce qu'elle retire qui n'est écrit nulle
part ailleurs part d'abord, en copie, dans la réserve commune ci-dessus (origine `discarded`, un
groupe pour un lot de fichiers, groupe qui porte l'identité du lot et un ordre qui survit au
redémarrage), et survit à la fermeture du document, au rognage de l'historique et au
redémarrage, dans la borne de `persist.backups_kept`. L'aller-retour est vérifié par un essai
(`destroy_with_way_back_round_trips`). **Ce qui ne se défait pas par nature** est permis
(DEC-270, réponse du mainteneur à la question 11) sous trois conditions : la marque
`no_way_back`, que l'essai à blanc et le résultat affichent (« ne peut pas être annulée ») et que
`check_decl` exige ; l'accord d'une personne d'abord, qu'une IA ne donne jamais, pour ce qui fait
perdre le travail d'une personne (`loses_work`) ; un retour donné quand il coûte peu (le
rembobinage d'une partie de test garde ce qu'il abandonne et le rejoue, `002-boucle-d-image/001-frame-sommaire-et-validation.md` A24). **Le recensement** des commandes sans retour par nature est le tableau ci-dessous ; chaque design écrit le retour des autres dans sa colonne « Destructrice ? ». `history.clear` garde ce qu'il
retire (§3.8.2, sujet `history.changed`), `journal.clear` ne fait que poser une marque de
lecture (§9.2, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`). Le chemin de confirmation est éprouvé par une commande `destroy`
qui n'existe que dans l'hôte de test (`destroy_from_mcp_needs_confirmation`, §12).

**Commandes sans retour par nature, et leur retour quand il coûte peu.** « Marque » : `no_way_back`, « ne peut pas être annulée », dite avant et après. « Accord » : `loses_work`, l'accord d'une personne d'abord (§3.9.2). Le design qui possède la commande écrit sa ligne dans sa colonne « Destructrice ? ».

| Commande | Design | Ce qui est perdu | Retour ou marque | Accord |
|----------|--------|------------------|------------------|:------:|
| `gpu.crash.simulate` | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | l'image en cours, ce qui ne vivait que sur la carte | marque `test`, absente d'une sortie « production » | non (outil d'essai) |
| `frame.rollback.restore` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | ce que la piste a joué après `tick` | **retour donné** : la branche abandonnée est gardée, `frame.rollback.replay` la rejoue à l'identique, tant que le pas du rembobinage reste dans la fenêtre de retour (environ 30 pas, 250 ms de jeu au défaut de `command.play.max_lead_ms`) ; au-delà, ou si `frame.rollback.keep_abandoned` est faux, la marque ; pour revenir plus loin, `world.rollback.photo.create` avant d'essayer, puis `world.rollback.photo.restore` | non (partie de test) |
| `frame.rollback.replay` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | la branche jouée depuis le rembobinage, gardée à son tour | retour : `frame.rollback.replay` de nouveau (les deux branches s'échangent) ; au-delà de la fenêtre, la marque | non |
| `frame.pairing.destroy` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | le monde du miroir quand la paire a divergé ; rien si elle est restée égale | marque | non (outil d'essai) |
| `frame.resim.run` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | l'état prédit, remplacé par l'état rejoué | marque | non |
| `frame.resim.disable` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | la fenêtre de retour et son journal d'actions | marque ; `frame.resim.enable` ouvre une fenêtre neuve | non |
| `frame.output.activity.reset` | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | les prises tenues d'une place | marque ; le module reprend une prise s'il bouge encore | non (diagnostic) |
| `play.player.remove` | §9.1 | le joueur, ses liaisons | marque | non (partie en cours) |
| `world.rollback.photo.restore`, `world.rollback.photo.remove` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | le monde après la photo ; la photo gardée | marque | non |
| `entity.destroy`, `component.add`, `component.remove` en forme par filtre, `entity.move {mode: move}` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | des entités et des composants du monde vivant d'une piste | marque ; ce qu'une personne a fait vit dans le document de scène, qui a ses pas (`scene.*`) | non (monde vivant) |
| `xr.session.destroy` | `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | la session du casque | marque ; `xr.session.create` en ouvre une neuve | non |
| `engine.stop` (forme ordinaire) | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | le monde de chaque piste en jeu ; les changements non enregistrés sont gardés en copie d'abord | marque | non (partie en cours) |
| `engine.stop {discard_unsaved: true}` | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | les changements non enregistrés | marque | **oui** |
| `archive.destroy` (`t3dd_mcp`, `t3dd_utcp`), `probe.text.remove` (`t3dd_link`) | hôtes d'essai des transports | rien | marque (« test host ») | non |
| vider la corbeille (P4), effacer sur un service hors de la machine | à concevoir | le travail d'une personne | marque | **oui** |

**Règles de l'écriture en lot, précisées.**
- Un lot se nomme par un jeton du processus (128 bits, tiré au démarrage) et un compteur. Deux processus, ou un processus relancé après une coupure, n'écrasent jamais la fiche ni les temporaires d'un autre. `pending/` est listé une fois par processus.
- Le temporaire est créé, verrouillé et écrit par le même handle : un verrou ne bloque jamais sa propre écriture (Windows compris). Le verrou est rendu après le renommage et ne bloque jamais la lecture du fichier final. Méthode obligatoire de l'interface de stockage : `StorageBackend::write_locked`.
- Une copie ancienne qu'on ne peut pas effacer après une écriture réussie donne un avertissement `io_failed` (`WrittenFiles.copies_left`), jamais un échec.
- Les commandes `persist` s'exécutent toujours en travail de fond, quelle que soit leur phase déclarée : une écriture de fichier ne bloque jamais une frame.
- Une commande qui touche un fichier rend `pending`, puis son enveloppe finale (`job.resume` d'un point de reprise, `backup.list`). Codes internes : `command.storage_waiting`, `command.files_in_job`.
- Le numéro du lot et le jeton du processus se rendent en deux mots (`ResumeOutcome::batch_token`).

- **Écriture sans copie gardée** (un point de reprise : l'état d'un travail en cours, pas un fichier du projet) : un seul fichier, ni fiche dans `pending/` ni empreinte ancienne. Le temporaire est écrit (et synchronisé selon `persist.sync`), renommé, puis le dossier est synchronisé selon `persist.sync`. `PersistOptions` dit si une écriture garde des copies ; `keeps_copies: false` avec plus d'un fichier est refusé. Coupée, elle laisse le point neuf, ou l'ancien et un temporaire orphelin, retiré par l'écriture suivante du même point ou par la récolte (jamais le temporaire d'un autre point). « Jamais zéro copie gardée » vaut pour les fichiers du projet et de l'utilisateur.
- **Disque sans verrou** (un partage réseau sans service de verrou) :
  - Le verrou du temporaire est refusé. `StorageError::keeps_no_lock` le dit, d'après la réponse du système (`t3dd_base::keeps_no_lock`).
  - Le système le dit par « non pris en charge » (dont `ENOTSUP` d'un partage), par `ENOLCK` ou par les erreurs de Windows d'un partage (`t3dd_base::NO_LOCK_ERRORS`).
  - Une écriture refuse alors, sans rien remplacer. `replace_files` et `put_by_temporary` refusent toujours (`NoLockKept::Refused`).
  - Seule exception, déclarée par l'appelant : une écriture sans copie gardée d'un fichier qu'aucun autre écrivain ne partage. Exemple : les préférences d'une personne dans l'éditeur (demande 63).
  - Cette écriture appelle `replace_file_without_copy` avec `NoLockKept::WrittenUnlocked`. Le temporaire s'écrit sans verrou, synchronisé selon `persist.sync`.
  - Le temporaire est ensuite renommé, puis le dossier est synchronisé selon `persist.sync`.
  - Un temporaire laissé à côté du fichier par une écriture coupée est pris pour un orphelin et retiré : son verrou est inconnu.
  - Deux éditeurs d'une même personne peuvent écrire le même fichier au même instant. Chacun peut alors retirer le temporaire de l'autre.
  - Dans ce cas, celui qui perd dit son échec. Le fichier reste entier.
  - Essais `a_write_declared_for_a_disk_without_locks_puts_its_file_in_place` et `a_share_without_locks_is_told_on_every_unix`.
- Une écriture relit `pending/` au plus une fois, quand elle trouve une fiche qu'aucune lecture n'a nommée. Le verrou de chaque fichier est rendu juste après son renommage. Le journal de rejeu garde la prise du verrou : un rejeu ne recrée jamais le temporaire.
- Une fiche de `pending/` dont un temporaire est encore verrouillé (écriture d'un autre processus en cours) n'est pas reprise : l'écriture répond `busy`, à réessayer.

- **Racine de stockage** : `StorageOp::RootExists(StorageRoot)` dit si le dossier d'une racine existe (`StorageCalls::root_exists(root)`). Un dossier de projet absent est refusé, il ne se lit pas comme un projet vide. Fichiers du système : oui si la racine est posée et que son dossier existe et est un dossier ; une erreur du système donne l'erreur de stockage. Stockage en mémoire ou sans dossier (le web) : oui pour toute racine posée.
- **Même fichier** : `StorageOp::SameFile` dit si deux chemins nomment un seul fichier qui existe (`StorageCalls::same_file(one, other)`). Le stockage répond selon ses propres noms : une autre casse là où il l'ignore, un lien symbolique. L'appelant ne suppose jamais la règle d'un système. Fichiers du système : oui si les deux chemins, une fois résolus, sont égaux. Sous Unix, oui aussi si les deux ont le même appareil et le même numéro, et que le fichier a un seul nom. Deux liens physiques restent deux fichiers : remplacer l'un laisse l'autre. Un fichier absent : non.

**Promis, pas encore dans le code : les copies et les fiches rangées par dossier réel.** Aujourd'hui les copies d'un fichier vont sous `backup:copies/<racine>/<chemin relatif>/`, commun à tous les projets de la réserve : deux projets ouverts tour à tour mêlent leurs copies, `persist.backups_kept` les compte ensemble, `backup.restore` peut remettre la version d'un autre projet, et une fiche de `pending/` coupée dans un projet est reprise dans l'autre. La règle promise :
- **Un fichier est le couple (dossier réel de sa racine, chemin relatif).** Ses copies vont sous `backup:places/<racine>/<marque>/<chemin relatif>/`. `persist.backups_kept` les compte par fichier ainsi compris ; défaut et bornes ne changent pas. La racine `user` a une marque pour tous les projets d'une personne : ses copies restent communes. Le nom d'une copie dans son dossier ne change pas.
- **`FolderMark(pub u64)`**, seize chiffres hexadécimaux minuscules (`MARK_DIGITS = 16`, `Fixed (format)`) : la tête (huit octets, petit-boutiste) du `ContentHash` des octets du chemin canonique du dossier (`std::fs::canonicalize`, octets lus par `OsStr::as_encoded_bytes`). `FolderMark::of_folder(dossier) -> Result<FolderMark, io::Error>` (natif) : un dossier qui n'existe pas encore prend le plus long préfixe existant, rendu canonique, plus le reste. `FolderMark::of_text(texte)` sert un stockage sans dossiers. Sous Windows, que `GetFinalPathNameByHandleW` rende la casse du disque reste `[à vérifier]` (l'essai le dira sur la première machine Windows). `HostFacts::project_fingerprint` doit valoir cette marque (demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
- **Le stockage donne la place de chaque racine.** `StorageBackend::root_place(&self, root) -> Result<&RootPlace, StorageError>` (sans corps par défaut), `RootPlace { mark, folder, exact }`. `NativeFiles::new(roots)` la calcule une fois, à sa construction. Une racine dont la marque n'a pas pu se calculer rend l'erreur gardée (`command.io_failed`) : toute écriture qui garderait une copie d'un de ses fichiers est refusée avant son premier temps. `MemoryStorage` donne `of_text("memory/<racine>")` ; `MemoryStorage::with_places` règle les places d'un essai (même barrière que ses autres leviers).
- **La fiche de place** `backup:places/<racine>/<marque>.place` est écrite une fois par processus et par place, à la première copie gardée (temps 2, avant la fiche de reprise) : `t3dd.kept-place.v1`, puis `root\t<racine>`, `exact\t<true|false>`, `folder\t<dossier échappé>`. Échappement (`Fixed (format)`) : chaque octet de contrôle (`0x00` à `0x1F`, `0x7F`) et `%` s'écrit `%XX` (majuscules) ; une fiche illisible donne le dossier `?`. `StorageBackend::place_notes() -> Option<&PlaceNotes>` retient les marques connues. `StorageOp::FolderFound(&str)` (réponse `Flag`) demande si un dossier existe ; sans réponse (dossier non `exact`, stockage du web) : `found: None`. Elle ne sert qu'à `backup.place.list` et à la reprise d'une fiche d'ailleurs.
- **Les fiches de reprise `t3dd.persist-record.v2`** portent, après `batch` et `synced`, une ligne `place\t<racine>\t<marque>\t<exact>\t<dossier>` par place touchée, et chaque ligne `file` commence par la marque de son fichier. Une fiche `v1` (sans marque) est lue. Une ligne se résout ici quand sa marque est celle du stockage pour sa racine ; une fiche se résout ici quand toutes ses lignes s'y résolvent. `PendingNames` retient les clés (marque, chemin) de chaque fiche : une écriture ne relit que la fiche qui nomme son fichier.
- **Un fichier qu'une fiche nomme n'est jamais réécrit sous elle.** Fiche qui se résout ici : reprise d'abord, comme aujourd'hui. Sinon (fiche `v1` ou d'ailleurs, comparée par chemin logique pour une `v1`) l'écriture est refusée par `persist.write_held` (`hint_command: persist.pending.list`, `details.reason`), rien n'est écrit. Une fiche d'ailleurs qui nomme le même chemin sous une autre marque ne bloque pas.
- **Les copies déjà écrites** restent sous `backup:copies/…` et forment la place `legacy` (`LEGACY_PLACE`) : aucune écriture n'y va, la borne n'y retire rien, `backup.list` les montre à part, `backup.restore` les atteint quand la place d'ici n'a aucune copie du fichier, ou avec `place: "legacy"`.
- **Commandes** (§9.1). `backup.list` et `backup.restore` gagnent `place` (vide, une marque ou `legacy`, au plus `MARK_ARG_MAX_BYTES` octets ; autre forme ou marque sans dossier dans la réserve : `backup.unknown_place`, `hint_command: backup.place.list`). `backup.list` rend en plus `place`, `folder` (non fiable), `legacy` (copies de `legacy`, non fiables) et `elsewhere` (combien d'autres places gardent des copies du même chemin). `backup.restore` avec une `place` d'ailleurs remet la copie de cette place dans le fichier de ce projet et garde la version remplacée sous la marque d'ici ; sans `place`, jamais sauf `legacy`. Son plan ne lit aucun fichier. `backup.place.list {root?}` (`observe`, `immediate`) rend `places: Vec<KeptPlace { root, place, folder (non fiable), found: Option<bool>, here }>`. `persist.pending.list` rend en plus `elsewhere: Vec<String>` (non fiable) : une ligne par fiche qui ne se résout pas ici. `persist.pending.resume` sans `batch` laisse une fiche d'ailleurs (issue `elsewhere`, valeur neuve de `ResumeKind`) et reprend une fiche `v1` comme aujourd'hui. `persist.pending.resume {batch, elsewhere: true}` (sans `batch` : `invalid_arguments`) attend toujours l'accord d'une personne, jamais d'une IA, par une fonction de contrôle de la porte ; avec `accept: true` il retire la fiche, sans `accept` et si son dossier n'existe plus il la reprend ici ; sinon `command.unavailable`. Codes : `backup.unknown_place`, `persist.write_held`.
- **Fonctions publiques** (§4) : `list_kept_copies(&mut StorageCalls, &BackupArgs) -> Result<BackupList, CommandError>`, `restore_kept_copy(&mut PersistCtx, &BackupArgs) -> Result<BackupList, CommandError>`, `plan_persist`, `StorageError::into_command`, `copies_at(storage, path, KeptPlaceName)` avec `KeptPlaceName { Here, Mark(FolderMark), Legacy }` ; l'outillage (`dev.setting.backup.list` et `.restore`) les appelle. Pour la façade et `t3dd_settings` : `write_place_file`, `read_place_file`, `PlaceFile`, `folder_found`, `PLACE_FILE_SUFFIX`, `NativeFiles::with_places` (reprend des places données, un échec tel quel), `RootPlace::born` (création du dossier de la racine `project`), `StorageOp::LastWritten` et `StorageCalls::last_written`, `MemoryPlace`.
- **La réserve de l'outillage** (`t3dd/tooling-backup`) reste à part ; son stockage suit la même règle (`places/project/<marque du dépôt>`).
- **Dette** : retirer une place entière sera `backup.place.remove {root, place}` (`destroy`, `no_way_back(…, loses_work)`, accord d'une personne), après `commandes-destruction-annulable` ; elle refusera la place d'ici et une place qu'une fiche cite. Lot `commandes-retrait-de-place`.
- **Demandes** : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`fingerprint(project)` devient `FolderMark::of_folder(project)`) et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (le fichier du joueur d'un hôte de développement se range sous la marque du projet). Lots : `commandes-copies-par-projet` (tout ce qui précède) puis `commandes-places-du-demarrage` (`with_places`, `born`, `LastWritten`, `MemoryPlace`).
