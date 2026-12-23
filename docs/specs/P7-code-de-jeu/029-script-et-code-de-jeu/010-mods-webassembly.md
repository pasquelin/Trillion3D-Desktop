# code de jeu — 3.28 à 3.38 : les mods en WebAssembly (fichier, interface, un appel par pas, carburant et plafonds, arrêt du mod seul, droits, moteurs d'exécution, mémoire, chargement, sécurité)
Index : [code de jeu](006-code-de-jeu-sommaire-et-validation.md)

Décisions qui fixent cette partie : DEC-203 (WebAssembly seulement, interface à nous), DEC-343 (mods
interprétés sur Mac), DEC-350 (compilation à la volée en réglage éteint), DEC-352 (trois plafonds,
arrêt du mod seul), DEC-353 (carburant, époque en filet sur Wasmtime, aucun état propre, instance neuve par appel,
interpréteur choisi par la recherche : Wasmi 2, Pulley en repli, DEC-361 ; composants WIT ; un appel par mod et par pas). Le dossier
des mods et le droit d'Apple sont à 023 (§3.43 de sa partie 030) : ce design ne les redit pas.

### 3.28 Ce qu'est un mod

- **Un fichier** : un **composant** WebAssembly (`.wasm`), produit par l'auteur avec la crate
  `t3dd_mod_guest` et `wit-bindgen` 0.64.1 (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT,
  crates.io lu le 2026-12-18), compilé pour `wasm32-unknown-unknown` puis mis en composant (`wit-component`
  0.264). Aucune interface WASI n'est importée : un mod n'a ni horloge, ni fichier, ni réseau
  (étude `005-…` §5.7).
- **Son manifeste** : une section personnalisée `t3dd.mod` du composant, en TOML lu par le lecteur des
  réglages : `name`, `version`, `author`, `interface` (plage `ExtensionApiRange`, `core.md` §3.16 point
  6, forme `1.0..2.0`), `systems` (pour chacun : lectures, écritures, événements lus et émis, commandes
  envoyées, modèles créés, place dans le graphe : `after`, `before`), `caps` (les trois plafonds,
  §3.31), `rights` (classes d'effet demandées, §3.37), `predicted` (vrai par défaut), `on_stop`
  (`keep` ou `destroy` pour ses entités).
- **Son empreinte** : BLAKE3 du fichier (`ContentHash` de `t3dd_collections`), clé du cache des modules
  compilés et de la liste des droits accordés.
- **Sa validation, avant tout chargement**, par `wasmparser` 0.264 (même licence) : imports hors du
  monde `t3dd:game/mod` refusés ; mémoire partagée et fils refusés ; une mémoire sans maximum, ou de
  maximum au-delà du plafond, refusée ; SIMD relâché refusé sauf `mods.relaxed_simd = deterministic` ;
  section `t3dd.mod` absente ou illisible refusée. Chaque refus nomme le mod, l'auteur et la raison
  (`mods.invalid`). Règle tirée de la doc de Wasmtime, « Deterministic Execution » (lue le 2026-12-18) :
  croissance de mémoire et de table déterministe.

### 3.29 L'interface : un monde WIT (DEC-353, EX-28)

Le monde `t3dd:game/mod@1.0.0`, versionné avec `ExtensionApiVersion` :

| Sens | Élément | Forme | Rôle |
|------|---------|-------|------|
| export | `step` | `func(info: step-info, input: list<u8>) -> result<list<u8>, mod-fault>` | un appel par système du mod et par pas ; `input` porte les tables lues, `result` porte les sorties |
| export (facultatif) | `on-stop` | `func(normal: bool, input: list<u8>) -> list<u8>` | le nettoyage à l'arrêt ; il sait si l'arrêt fut normal (EX-27) |
| import | `log` | `func(level: u8, text: string)` | journal, nom du mod préfixé par l'hôte ; facturé (§3.30) |
| import | `draw` | `func(stream: u32) -> u64` | tirage déterministe (Philox de `t3dd_math`, graine = monde, mod, pas, flux) |
| type | `step-info` | `record { step: u64, rate-num: u32, rate-den: u32, system: u16 }` | le pas et sa cadence, jamais l'heure réelle |

**Les tables** (`input`) : pour chaque lecture déclarée, un en-tête (rang de la table, nombre de lignes)
puis une colonne par champ, valeurs contiguës en petit-boutiste. Les lignes viennent dans l'ordre de la
clé stable des entités : identique sur le serveur et le client. **Les sorties** : une suite
d'opérations : écrire un champ d'une ligne, créer d'après un modèle déclaré, détruire une ligne, émettre
un événement déclaré, envoyer une commande déclarée. Une entité se dit par ses bits de poignée, valables
**pour cet appel seulement** (le mod n'a pas d'état) ; une colonne d'identité stable s'ajoute si le
système la déclare.

**Le manifeste**, exemple complet (section `t3dd.mod`, TOML) :

```toml
name = "orchard"
version = "1.2.0"
author = "Camille R."
interface = "1.0..2.0"
predicted = true
on_stop = "keep"

[caps]
fuel_per_step = 400000
max_entities = 128
memory_bytes = 2097152

[rights]
commands = ["mygame.harvest"]

[[systems]]
name = "grow"
reads = ["mygame.tree", "mygame.season"]
writes = ["mygame.tree"]
creates = ["mygame.models.apple"]
emits = ["mygame.fruit_ripe"]
after = ["mygame.weather"]
```

Toute clé inconnue est refusée (`mods.invalid`, avec la clé) ; toute valeur hors de ses bornes aussi. Un
type, un modèle, un événement ou une commande que le jeu ne déclare pas visible des mods est refusé au
chargement, nommé.

**L'encodage des tables** (`input`), petit-boutiste, sans bourrage :

| Bloc | Octets | Contenu |
|------|:---:|---------|
| en-tête de l'appel | 8 | nombre de tables (`u16`), réservé (`u16`), nombre d'événements lus (`u32`) |
| en-tête d'une table | 8 | rang de la table dans le manifeste (`u16`), nombre de champs (`u16`), nombre de lignes (`u32`) |
| colonne | `lignes × taille` | les valeurs d'un champ, ligne après ligne ; un champ par colonne, dans l'ordre du manifeste |
| colonne des poignées | `lignes × 8` | les bits de poignée de chaque ligne (valables pour cet appel) |
| événement | `4 + charge` | rang de la sorte (`u16`), longueur (`u16`), charge plate |

**L'encodage des sorties** (`result`) : une suite d'opérations, chacune avec son code et son coût en
carburant facturé par l'hôte (en plus des instructions du mod) :

| Code | Opération | Arguments | Coût facturé |
|:---:|-----------|-----------|--------------|
| 1 | écrire un champ | table, ligne, champ, valeur | `per_host_op` + octets |
| 2 | créer d'après un modèle déclaré | rang du modèle, position (3 × `f64`) | `per_host_op` + compte au quota d'objets |
| 3 | détruire une ligne | table, ligne (une entité `ModOwned` du mod seulement) | `per_host_op` |
| 4 | émettre un événement déclaré | sorte, charge | `per_host_op` + octets |
| 5 | envoyer une commande déclarée et accordée | rang, arguments (JSON réfléchi borné) | `per_host_op` + octets |

**Ce qui traverse la frontière** : seulement les types que le module du jeu déclare visibles des mods
(`ModVisibleDecl` à son `declare`) et dont les champs sont plats : booléens, entiers, flottants de 32 et
64 bits, vecteurs de `t3dd_math`, références d'entité, noms internés (par rang), textes bornés. Un type
non plat est refusé au gel (`mods.type_not_flat`, avec le champ).

**Moins de code à écrire** : `mods.interface.generate` écrit, depuis le catalogue de l'API de jeu
(partie 008, §3.4), le fichier `.wit` du jeu **et** un module Rust de vues typées pour
`t3dd_mod_guest` (lire une colonne par son nom de champ, écrire une sortie par sa commande). L'auteur de
mod n'écrit ni l'encodage ni le décodage. L'hôte ne génère rien : il lit et écrit par la réflexion.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| le moteur n'appelle une fonction de contenu tiers que publique, marquée, **sans paramètre ni retour** (§18.1 de `001-…`) | fonctions typées, tables et sorties typées, déclarées par le mod | contenu tiers qui lit et écrit le monde sans code d'hôte écrit à la main | essai `mod_reads_declared_tables_and_writes_declared_fields` ; `mods_interface_generate_is_stable` |

### 3.30 Un appel par mod et par pas (DEC-353)

Un système d'un mod est un **nœud du graphe** du pas, avec les accès de son manifeste : l'ordonnanceur
le range, le met en parallèle avec ce qui ne le gêne pas, comme un système natif (EX-20).

1. **Lecture** : le nœud copie les colonnes déclarées dans un tampon gardé du worker (aucune allocation
   en régime : réserve agrandie seulement au premier pas d'une taille neuve).
2. **Instance neuve** : depuis l'`InstancePre` du mod (lien fait une fois au chargement ; Wasmtime et
   Wasmi en ont chacun un), un `Store` neuf
   avec son limiteur et son carburant ; 0,02 ms mesurés ailleurs pour une instance suivante (Wasmtime
   49, Apple M1 Max, module de 213 Ko : étude `005-…` §5.1) — à mesurer ici.
3. **Appel** de `step`.
4. **Sorties** : décodées par la réflexion, vérifiées (champ déclaré, commande déclarée, droit accordé,
   valeur dans ses bornes), **facturées** en carburant (ci-dessous), puis posées dans le
   `DeferredWriter` du nœud. Elles s'appliquent **tout ou rien** au point d'application : une seule
   sortie refusée annule toutes les sorties du pas pour ce système et arrête le mod (§3.32).
5. **Fin** : le `Store` est jeté ; rien ne reste du mod entre deux appels.

**Le travail de l'hôte coûte du carburant** (étude `005-…` §5.5, d'après Oxeon) : chaque opération de
sortie coûte `mods.fuel.per_host_op`, chaque appel de `log` aussi, et chaque octet copié vers ou depuis
le mod coûte `mods.fuel.per_copied_byte_quarter` par 4 octets. Un mod ne peut pas faire créer un million
d'entités pour quelques instructions.

**Aucun état propre** (DEC-353) : ce qu'un mod retient vit dans des composants du monde qu'il déclare en
écriture. Cinq conséquences, de l'étude `005-…` §5.4 : retour en arrière et rejeu justes sans
photographier sa mémoire ; remplacement à chaud trivial ; sauvegarde des seuls champs marqués ; aucune
fuite d'un appel à l'autre ; plafond de mémoire par appel.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| le contenu tiers tourne sur une machine à tas et ramasse-miettes propres, état gardé (§18.1 de `001-…`) | instance neuve par appel, état dans le monde | mods rejouables et rembobinables ; remplaçables entre deux pas | `prep-mods-appel` ; essai `mod_has_no_state_between_calls` (mêmes entrées, mêmes sorties, à deux pas éloignés) |

### 3.31 Le carburant et les trois plafonds (DEC-352, DEC-353, EX-27)

| Plafond | Unité | Déclaré par | Borné par (réglage du jeu) | Défaut si le mod ne dit rien | Que se passe-t-il au-delà |
|---------|-------|-------------|----------------------------|------------------------------|---------------------------|
| **temps par pas** | carburant (instructions WebAssembly, coût réglable par opérateur depuis Wasmtime 43) | `caps.fuel_per_step` | `mods.caps.max_fuel_per_step` | `mods.caps.default_fuel_per_step` | trappe `OutOfFuel` : sorties du pas annulées, mod arrêté |
| **objets** | entités vivantes que le mod a créées (`ModOwned`) | `caps.max_entities` | `mods.caps.max_entities` | `mods.caps.default_entities` | la création qui dépasse est refusée : sorties du pas annulées, mod arrêté |
| **mémoire** | octets de mémoire linéaire **par appel** | `caps.memory_bytes` | `mods.caps.max_memory_bytes` | `mods.caps.default_memory_bytes` | `ResourceLimiter::memory_growing` refuse : trappe, mod arrêté |

**Pourquoi du carburant et pas une durée** : l'arrêt doit tomber à la même instruction sur le serveur et
sur le client, sinon le retour en arrière désaccorde les mondes ; la doc de Wasmtime dit de prendre le
carburant, pas l'époque, pour une interruption déterministe (« Deterministic Execution », <https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html>, lue le
2026-12-18). Coût mesuré ailleurs : +31 % (Cranelift) et +35 % (Pulley) pour le carburant, +21 % et
+24 % pour l'époque (Kalem D28, M1 Max, Wasmtime 49 ; étude `005-…` §5.3).

**L'époque, en filet, sur Wasmtime seulement** (Wasmi n'a pas d'époques : sur Wasmi, le carburant seul
sert de plafond, DEC-361) : un minuteur de l'hôte (`t3dd_tasks`) appelle `Engine::increment_epoch` toutes les
`mods.epoch.tick_ms` **pendant les pas** ; chaque appel a une échéance de `mods.epoch.deadline_ticks`.
Elle attrape ce que le carburant ne voit pas : une copie de mémoire énorme en cours, une machine
surchargée (doc `Config::epoch_interruption`). **Elle ne décide jamais du monde** : sur l'autorité, une
coupure par l'époque y envoie une commande datée `mods.stop {mod, reason: "watchdog"}` que tous les
mondes appliquent au même pas ; sur un monde qui prédit, elle ne fait qu'annuler sa prédiction du pas.

**Qui décide de l'arrêt** : toujours l'autorité. Un client qui prédit et dont le carburant s'épuise
annule sa prédiction pour ce système et suit la correction du serveur. Le carburant égal sur toutes les
plateformes n'est donc pas une condition de justesse, seulement de bonne prédiction ; il se mesure
(`prep-mods-determinisme`) avec `memory_init_cow` éteint, comme la doc le demande pour un carburant égal
entre plateformes.

### 3.32 L'arrêt du mod seul (DEC-352, EX-27)

- **Ce qui arrête un mod** : carburant épuisé, mémoire refusée, trappe, sortie refusée (champ non
  déclaré, droit absent, valeur hors bornes), quota d'objets, `mods.stop`.
- **Ce qui s'arrête** : **tous** les systèmes du mod, d'un coup, au pas suivant (plan nul). Le jeu et les
  autres mods continuent.
- **Le nettoyage** : si le mod exporte `on-stop`, il est appelé une fois avec `normal` (vrai pour
  `mods.stop` et `mods.disable`, faux pour une faute), sous les mêmes plafonds ; ses sorties s'appliquent
  si elles passent les contrôles. Puis la règle `on_stop` du manifeste : `keep` garde ses entités
  (marquées `ModOwned`, listées) ; `destroy` les détruit au point d'application.
- **Le message** : `mods.stopped {mod, author, version, system, step, reason, fuel_used, memory_peak}` ;
  le journal écrit l'auteur dans chaque ligne (EX-27).
- **La reprise** : `mods.enable` le relance au pas suivant, sur commande seulement.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| plafond de temps de 9 s en **temps réel** pour son contenu tiers, 120 s au cuiseur ; toutes les erreurs « irrécupérables » arrêtent la portée ; test du temps à la sortie de la portée en livraison (`CL-17`, §18.1 de `001-…`) | carburant compté à l'instruction, arrêt du mod seul, nettoyage qui dit si l'arrêt fut normal ; un pas, pas 9 secondes | un mod ne gèle jamais une image ; le même arrêt sur toutes les machines | essais `mod_out_of_fuel_stops_alone`, `mod_stop_is_the_same_step_on_server_and_client`, `mod_memory_cap_holds` ; `prep-mods-moteurs` |

### 3.33 Parallélisme, ordre et prédiction

- Deux systèmes de mods (ou un mod et un système natif) aux accès disjoints tournent ensemble ;
  `Engine` de Wasmtime est partagé entre fils, chaque appel a son `Store` sur son worker.
- L'ordre d'application des sorties est celui de la clé des changements différés d'`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` : identique
  quel que soit le worker.
- **Prédiction** (DEC-359 : actifs par défaut dans les mondes qui prédisent) : un mod `predicted = true` tourne aussi dans un monde qui prédit, et donc à chaque pas
  resimulé après une correction : son coût est multiplié par la profondeur du retour en arrière. Un mod
  coûteux se déclare `predicted = false` : il ne tourne que sur l'autorité, et le client reçoit ses
  effets par la réplication (P9).

### 3.34 Les moteurs d'exécution, par plateforme (DEC-343, DEC-350, DEC-353, DEC-361)

| Plateforme | Défaut (`mods.execution = auto`) | Pourquoi | Autre choix |
|------------|----------------------------------|----------|-------------|
| macOS | interpréteur (Wasmi 2, DEC-361) | DEC-343 ; aucun droit `allow-jit` par défaut (023 §3.43) | `native` (Cranelift) si l'auteur l'allume (DEC-350) ; 023 assemble alors le droit |
| iOS, iPadOS | interpréteur (Wasmi 2) | aucune mémoire exécutable pour une application tierce | aucun |
| consoles | interpréteur (Wasmi 2, conçu) | pas de compilation à la volée attendue (étude `002-…` §6, déclaration de vendeur) | aucun avant lecture des kits |
| Windows, Linux, Android | natif (Cranelift) | Wasmtime niveau 1 sur x86-64 Windows et Linux (étude `002-…` §6) | interpréteur |
| web | l'export décide (P8) | — | — |

**L'interpréteur (DEC-361)** : `mods.interpreter = wasmi` par défaut sur les cibles sans compilation à
la volée (Apple, iOS, iPadOS, consoles, Mac par défaut) ; Pulley reste en repli (`mods.interpreter =
pulley`). Preuves reprises de DEC-361 : Wasmi 2 environ 2 à 2,5 fois Pulley (CoreMark 4 286 contre 1 786
sur M2 Pro, dépôt `wasmi-labs/wasm-coremark-rs` ; 1 839 contre 1 140 sur EPYC, 3 103 contre 1 337 sur
Xeon) ; démarrage 40 à 1 000 fois plus rapide, Pulley passant par Cranelift (blog Wasmi 2.0,
2026-09-01) ; Rust pur, toutes cibles. **Wasmi 2 ne prend pas en charge les composants** et ne le prévoit
pas ; `wcmp` (MPL-2.0) est refusé (DEC-061). Donc :

- le mod reste un **composant WIT** (DEC-353), le même fichier pour tous les moteurs ;
- sur Wasmi, l'hôte **extrait le module de base** du composant (`wasmparser`, au chargement) et l'appelle
  par l'**ABI canonique** de la spécification du modèle de composants, **réduite aux quatre fonctions du
  monde** : `step`, `on-stop`, `log`, `draw` ; les seuls types qui la traversent sont `list<u8>`, `string`,
  `u8`, `u32`, `u64`, `bool` et `result` : l'hôte écrit leur abaissement et leur relèvement une fois,
  dans `IsolatedRuntime` ;
- sur Wasmtime (Cranelift natif, ou Pulley en repli), le composant est lié tel quel ;
- un essai fait le même appel sur les deux chemins et compare les sorties octet pour octet
  (`canonical_abi_same_on_wasmi_and_wasmtime`).

Le banc `prep-mods-moteurs` confirme sur le mod type (temps par pas médian et 99e centile pour 10² et
10³ lignes, taille, instance neuve) ; il ne rouvre pas le choix sauf écart chiffré au mainteneur.

**Réglages de déterminisme** (doc « Deterministic Execution », <https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html>) : `cranelift_nan_canonicalization` allumé
(`mods.nan_canonical`, défaut vrai ; une crate tierce note environ 2 fois sur une multiplication de
matrices en `f32` : à mesurer par `prep-mods-determinisme`) ; SIMD relâché refusé ou déterministe ;
`memory_init_cow` éteint (`mods.memory_init_cow`, défaut faux).

### 3.35 Mémoire et instances

- **Réserve d'instances** (`PoolingAllocationConfig`, Wasmtime seulement ; Wasmi alloue à la demande) quand l'espace d'adresses le permet : environ 4 Gio
  d'adresses réservées par mémoire, au plus environ 32 000 mémoires sur 47 bits (doc de Wasmtime,
  étude `005-…` §5.1). La règle est **lue au démarrage** (bits d'adresse virtuelle, mémoire du système) :
  `mods.instance_allocator = auto` prend la réserve si `workers × mémoires par mod × 4 Gio` tient dans la
  moitié de l'espace d'adresses, sinon l'allocation à la demande. `Engine::release_idle_pool_memory`
  (Wasmtime 50) est appelé par `mods.trim` et par la pression mémoire du socle.
- **Cache des modules compilés** : `<cache>/<data_folder>/mods/` (023, D-9) ; clé = empreinte du mod,
  version de Wasmtime, empreinte de la configuration ; écrit par `persist`, lu en tâche de fond au
  chargement.
- **Compte** : `MemoryAccount` `mods` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), lu par `memory.status`.

### 3.36 Charger, remplacer, activer (couche 3 d'itération)

- **Sources** : le dossier des mods de 023 (`<data>/<data_folder>/mods/<nom>/`) dans un jeu livré ; un
  chemin du projet en développement ; un envoi par la liaison externe (`t3dd_link`) sur un appareil.
- **Chargement** en tâche de fond : lecture, validation (§3.28), compilation ou préparation de
  l'interpréteur, lien (`InstancePre`). Le mod entre dans le graphe au **point de service** suivant
  (recompilation du graphe du pas hors de l'image, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`).
- **Remplacement à chaud** : un mod rechargé (`mods.reload`, ou fichier changé en développement)
  remplace l'ancien entre deux pas ; aucun état à transporter (§3.30). Si ses lectures ou écritures
  changent, le graphe est recompilé hors de l'image.
- **Sauvegarde** : les composants d'un mod qu'il déclare `saved` entrent dans la sauvegarde comme les
  autres ; une sauvegarde qui nomme un mod absent garde ses blocs, non projetés, listés (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.7).

#### La vie d'un mod

| État | Entré par | Ce qui tourne | Sortie |
|------|-----------|---------------|--------|
| `Loading` | `mods.load`, fichier trouvé au démarrage | lecture, validation, préparation en tâche de fond | `Running` au point de service suivant ; refus nommé sinon |
| `Running` | chargement fini, `mods.enable` | ses systèmes, un appel par pas | `Stopped` (faute, `mods.stop`), `Disabled` (`mods.disable`), `Loading` (`mods.reload`) |
| `Stopped { reason, normal }` | une faute, `mods.stop` | rien ; `on-stop` appelé une fois | `Running` par `mods.enable` seulement |
| `Disabled` | `mods.disable`, réglage `mods.enabled = false` | rien | `Running` par `mods.enable` |

Un mod de même nom chargé deux fois est refusé (`mods.duplicate`) ; deux mods qui écrivent le même type
sont permis, ordonnés par leur place déclarée dans le graphe, puis par leur nom.

### 3.37 Les droits (EX-19, DEC-209)

**Aucun troisième système de droits** (`core.md` §3.16 point 6) : les droits d'un mod sont les **classes
d'effet** des commandes (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2). Un mod demande, dans son manifeste, les classes et la
liste exacte des commandes qu'il enverra. **Plafond dur** : un mod n'a jamais `persist`, `destroy` ni
`external` (aucun fichier, aucune destruction de donnée de la personne, aucun réseau) ; il peut avoir
`observe` et `control` sur les commandes de jeu listées. Les droits sont **accordés un à un** (étude
`005-…` §6, d'après Calcite) par `mods.grant.add {mod, command}`, gardés dans un réglage de portée `user`
indexé par l'empreinte du mod, **révocables** par `mods.grant.remove` (effet au pas suivant). Un mod
neuf n'a aucun droit tant que la personne ne l'a pas accordé, sauf la liste que l'auteur du jeu ouvre
(`mods.default_grants`, projet). Les droits accordés se lisent par `mods.describe`.

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|-------------|--------------|--------------|---------------|
| scripts et code natif avec tous les droits : commandes de console, quitter, ouvrir une adresse, écrire des fichiers (`SCR-F3`) ; mods Java d'autres jeux sans bac à sable, 3 820 fichiers malveillants en 2026 (étude `005-…` §6) | aucun code natif de tiers ; droits par commande, accordés un à un, jamais `persist`, `destroy`, `external` | un mod ne peut ni lire un fichier ni joindre le réseau | essais `mod_cannot_send_unlisted_command`, `mod_never_gets_persist_destroy_external`, `revoked_grant_applies_next_step` |

### 3.38 Sécurité de la dépendance, extensions et web

- **Versions fixées** : `wasmtime` et ses crates à `=51.0.2` (Apache-2.0 WITH LLVM-exception, crates.io lu
  le 2026-12-18) ; une version majeure sort environ chaque mois (étude `005-…` §2) : chaque montée est un
  lot nommé, après `cargo deny` avec les avis de sécurité (`tools/check.sh advisories`). Deux avis de 2026
  à retenir : limites des ressources WASI à activer soi-même (GHSA-852m-cvvp-9p4w) — **sans objet ici**,
  aucun WASI n'est donné ; allocation de l'hôte pilotée par l'invité sur les flux WASI 0.3
  (GHSA-x84v-gj2h-g759) — sans objet pour la même raison.
- **Extensions isolées de l'éditeur** (DEC-209, T-EDI-18) : l'hôte de P8 **réemploie** le noyau de cette
  crate (`IsolatedRuntime` : configuration de Wasmtime, carburant, époque, limiteur, validation, cache) ;
  seul son monde WIT diffère (commandes et panneaux de l'éditeur). Aucun second hôte WebAssembly dans le
  dépôt.
- **Export web** : la même interface vaut pour les deux chemins (T-JEU-10, DEC-215). Un navigateur n'a pas
  de carburant : l'export doit insérer un compteur dans le module ou réduire la promesse ; c'est une
  décision de l'export (P8), écrite dans « Export web » de la tête.
- **Ce que l'auteur de mod reçoit** : la page `docs/help/en/game-code/mods.md` (format, manifeste,
  plafonds, droits, encodage), le fichier `.wit` et les vues typées générés par le jeu, et le mod
  d'exemple `examples/p7-mod/`. Aucune partie du moteur n'est livrée à l'auteur de mod (DEC-044) : la
  crate `t3dd_mod_guest` ne dépend d'aucune crate du moteur.
