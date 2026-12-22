# Banc — prep-scene-formats

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` le 2026-11-17
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, qui fait foi). Il compare des formes de fichier
et des lecteurs tiers pour une **grosse scène**, et mesure ce que coûte un enregistrement sûr ;
il ne contient aucune logique du moteur et n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; questions Q-SC1 à Q-SC7 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/011-plan-de-tests-et-de-mesures.md` §12 (`[à mesurer : banc préparatoire, …]`) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-scene-formats/Cargo.toml --target-dir target/bench/prep-scene-formats --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-scene-formats.json` ; sorties brutes (logs des builds, un JSON par partie et par lancement, un par relevé de mémoire, le journal des parties) dans `bench/resultats/brut/prep-scene-formats/<date>/`, ignoré par git, écrites au fur et à mesure |
| **Durée** | mesurée sur `6515a8d`, la machine au repos : 4 440 s de mesure (`seconds.run`, 74 min), plus 96 s de builds, de pause et d'attente (`seconds.build_cooldown_and_wait`) ; l'estimation d'avant (65 à 90 min de mesure) est dans « Durée » |
| **Mémoire** | mesurée sur `6515a8d` : pic de 21 527 985 632 o (20,05 Gio) pour l'arbre de `toml` à 10⁶ objets (`result.results.q_sc3`, `peak_footprint_median`) ; `kdl` à cette taille n'a pas été lu, sa mémoire prévue passant la limite réglée ; l'estimation d'avant était d'environ 25 Gio ; la machine de mesure a 96 Gio |
| **Seuils** | voir « Règles de décision » |

**Résultats : mesurés le 2026-11-17** (`bench/resultats/P1/prep-scene-formats.json`), publiés
sous le commit `6515a8d`, **la machine au repos** (`machine_at_rest: true`, 92 % de charge
des autres programmes au départ, aucune attente). Des documents ont été committés pendant la
mesure : le résultat a été mis de côté par le banc, puis publié sous le commit de départ par
DEC-124, la preuve dans `publication_note` (rien de ce que le banc construit ou lit n'avait
changé). Chemin du dossier temporaire masqué le 2026-11-18 (`<temp>`), aucun chiffre changé.

Le lot de la relecture de `prep-reglages-formats` (2026-11-18) **ne change aucun code
mesuré** de ce banc : seulement le garde du dossier de travail (pris dans `bench/shared`),
`rust-version` et le lint des dépendances inutilisées. **Le résultat tient**, sans remesure.

Le lot de la passe de cohérence du 2026-11-19 ne change aucun code mesuré non plus : la règle
du bruit passe par celle de `bench/shared` (la même règle, mêmes verdicts), et l'aide à la
lecture suit la demande lue avec DEC-130 (voir « Règles de décision »). Le résultat versé garde
l'aide d'avant : `reading_aid.rule_2.factor` (4), `reading_aid.rule_7.cut_share_threshold`
(5 %) et, pour la règle 3, `smallest_chunk_within_10_percent_of_the_best` (64 Kio),
`a_gap_between_chunks_past_the_noise` et `slice_size_without_a_readable_gap`. Relu avec la
règle d'aujourd'hui, sans remesure : les 95 verdicts de `comparisons` sont les mêmes ; règle 3,
les six comparaisons entre tailles sont dans le bruit, aucune taille n'est battue, le repli
est donc invaincu et la règle le prend, **1 Mio** (l'aide d'avant écrivait 64 Kio dans son
champ des 10 %, et 1 Mio « à défaut d'écart lisible ») ; règle 2, 0,69 s sous le budget de
3 s, TOML gardé (le rapport de 3,06 en temps, sous l'ancien facteur 4, ne compte plus) ;
règle 7, `memmem` plus rapide au-delà du bruit, retenu (la part de 4,7 % à 1 Mio et 8 threads,
`share_of_cut_by_memmem` 0,04745, ne compte plus) ; règle 1, budgets inchangés. Les décisions
du design (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/011-plan-de-tests-et-de-mesures.md` §12) ne changent pas.

## La question

Le design `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` choisit du TOML 1.1 sous une forme canonique, lu par l'analyseur à
événements `toml_parser`, découpé en blocs lus en parallèle, et écrit par un écrivain
canonique ; il enregistre les fichiers par une écriture sûre. Le banc dit, sur la machine de
mesure, si ce choix tient ses budgets (règles 1 et 2), quelle taille de tranche prendre
(règle 3), quel formateur de flottants (règle 4), quel ordre des objets dans le fichier
(règle 5), quel défaut pour `persist.sync` (règle 6) et si les voies vectorisées valent leur
place (règle 7). Il donne aussi le poids d'un fichier de 10⁶ objets (Q-SC7).

Il ne mesure rien du moteur : ni la réflexion qui décode vers de vrais composants, ni la
projection, ni la mémoire du document (banc annoncé `bench/scene-document`) ; ni le temps de
build, le poids dans l'exécutable et les messages d'erreur des bibliothèques TOML (banc
`prep-reglages-formats`, F5 à F7).

## Candidates

| Candidate | Version résolue | Options | Licence |
|-----------|-----------------|---------|---------|
| `toml_parser` | 1.1.5+spec-1.1.0 | `default-features = false`, `std` ; dans le build `simd`, en plus `simd` (`winnow/simd`) ; option `unsafe` **non activée** | MIT OR Apache-2.0 |
| `toml` | 1.2.1+spec-1.1.0 | `default-features = false`, `std`, `parse`, `serde`, `display` (`display` ne sert à rien ici — le banc écrit le TOML lui-même —, mais la demande la nomme : elle est gardée) | MIT OR Apache-2.0 |
| `serde_json` | 1.0.154 | défaut **et `float_roundtrip`** (voir « Équité ») | MIT OR Apache-2.0 |
| `ron` | 0.12.3 | défaut | MIT OR Apache-2.0 |
| `kdl` | 6.7.1 | `default-features = false` | Apache-2.0 |
| `zmij` | 1.0.23 | défaut | MIT |
| `ryu` | 1.0.23 | défaut | Apache-2.0 OR BSL-1.0 |
| bibliothèque standard | toolchain 1.100.0 (celle de la mesure publiée, `result.toolchain`) | `write!(out, "{}", x)` et `write!(out, "{:?}", x)` | — |
| `memchr` | 2.8.3 | défaut ; `memchr::memmem` pour le découpage | Unlicense OR MIT |
| `rustix` | 1.1.6 | `default-features = false`, `std`, `fs` ; `rustix::fs::fsync` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| `serde` | 1.0.229 | `derive` : la structure des lecteurs `serde` | MIT OR Apache-2.0 |

Toutes les versions sont épinglées (`=`) dans `work/Cargo.toml` et figées par
`work/Cargo.lock`. Chaînes tirées : `winnow` 1.0.5 (`toml_parser`), `winnow` 0.7.15 et
`miette` 7.6.0 (`kdl`), `toml_datetime`, `toml_writer`, `serde_spanned` (`toml`), `libc`
0.2.191 et `errno` (`rustix`). `tools/check.sh bench` passe `cargo deny check bans licenses
sources` avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`, avec un
avertissement attendu (deux versions de `winnow`, l'une sous `kdl`, l'autre sous
`toml_parser`).

**Compression (Q-SC7) : non mesurée.** La demande veut `zstd` niveau 3 « si disponible en
Rust sûr sans nouvelle licence ». `zstd` lie la bibliothèque C ; `ruzstd` 0.9.1 (MIT), en
Rust, n'implémente pas le niveau 3 (`CompressionLevel::Default` est marqué « UNIMPLEMENTED »
dans son source) ; son niveau `Fastest` existe, mais la demande veut le 3. Le banc publie la
taille brute seule, comme la demande le prévoit.

## Jeu de données

Généré par le banc depuis une graine (`T3DD_PREP_SCENE_FORMATS_SEED`, 20261117), aux tailles
10⁴, 10⁵ et 10⁶ objets (`work/src/data.rs`). Chaque objet, comme la demande le décrit :

- un identifiant de 128 bits écrit `<16 hex>-<16 hex>` : 64 bits de « graine de session »
  tirée parmi 8, 64 bits de compteur par graine ; le document a le sien ;
- un nom de 6 à 24 caractères (lettres, chiffres, espace, `-`, `_` : rien à échapper), un
  parent tiré parmi les objets déjà créés (aucun pour 1 objet sur 100, et pour le premier),
  une clé d'ordre de 2 à 6 caractères sur `0-9A-Za-z` ;
- `spatial.placement@1` : position (3 × `f64` dans [-5000, 5000) m), rotation (quaternion
  normé, 4 × `f32`), échelle (3 × `f32` dans [0,1, 10]) ;
- 0 à 3 blocs de plus (chaque nombre également probable, blocs distincts), parmi
  `render.mesh_ref@4` (identifiant d'asset, 1 à 4 matières), `physics.body@1` (masse,
  frottement, drapeaux `u32`, sorte parmi 4 textes), `game.health@1` (`points` `f32`, `lives`
  `i32`), `anim.curve@2` (4 à 16 couples `{ t, v }` en `f32`) ;
- un commentaire d'une ligne avant 1 objet sur 100.

Chaque `f32` tiré est gardé seulement si son écriture la plus courte, lue en `f64` puis
arrondie en `f32`, redonne la même valeur : c'est ainsi que `toml`, `serde_json`, `kdl` et le
décodeur de `toml_parser` lisent un `f32` (double arrondi possible, très rare, sinon). Les
lecteurs donnent alors tous la même somme.

À titre d'ordre de grandeur (propriété du générateur, pas une mesure de vitesse) : 1 000
objets font 606 037 octets en TOML, 551 576 en JSON Lines, 732 676 en RON, 584 305 en KDL ;
le banc écrit les tailles exactes de chaque taille dans le résultat (Q-SC7).

### Formes

Le **même contenu** est écrit dans les quatre formes, objets triés par identifiant, blocs
triés par nom de type, un champ par ligne, nombres par `{:?}` (le plus court, toujours avec
un point ou un exposant) :

- **TOML** : la forme canonique du design (§3.4), celle de la demande. Chaque bloc qui
  commence par `[[object]]`, commentaires qui le précèdent compris, est un document valide à
  lui seul (vérifié par un test sur tous les blocs d'un fichier).
- **JSON Lines** : une ligne d'en-tête `{"format":…,"id":…}`, puis un objet par ligne, blocs
  sous leur nom de type (`"spatial.placement@1": {…}`). **JSON n'a pas de commentaires** : ceux
  du jeu de données ne sont pas écrits. C'est une perte de la forme, pas du banc.
- **RON** : une structure `(format, id, objects: [ … ])`, un objet par structure. Un
  identifiant RON ne peut pas contenir `@` (même sous la forme `r#…`) : les blocs y sont écrits
  `spatial_placement_v1`, `anim_curve_v2`, etc. (alias `serde` de la structure lue).
  Commentaires `//`.
- **KDL 2** : un nœud `object` par objet, ses propres champs en propriétés, un nœud enfant
  par bloc (`"spatial.placement@1" { position 1.0 2.0 3.0 … }`), les couples de courbe en
  nœuds `key t=… v=…`. Commentaires `//`.

## Équité : le récepteur de référence

Chaque lecture fait **le même travail** (`work/src/checksum.rs`) : chaque nombre décodé dans
le type de son champ (`f64` pour `position`, `u32` pour `flags`, `i32` pour `lives`, `f32`
ailleurs), chaque texte vu, et une somme de contrôle (somme des bits des nombres, nombre et
longueur des textes, nombre d'objets et de blocs, erreurs). Le générateur calcule la somme
attendue ; **chaque passe chronométrée compare la sienne et arrête le banc si elle diffère**.

- `toml_parser`, **lecture directe** : le récepteur de référence est le récepteur
  d'événements de la crate ; clés et scalaires décodés par le décodeur de la crate
  (`Raw::decode_key`, `Raw::decode_scalar`), puis `str::parse`. Un texte entre guillemets ne
  se décode qu'avec son encodage : le banc reçoit les événements par la forme « fermeture » du
  récepteur de la crate (`impl<F: FnMut(Event)> EventReceiver for F`), dont chaque événement
  porte son empan et son encodage, et `Source::get(&event)` rend le `Raw` qui porte les deux.
  Aucun travail de plus que ce que fait la crate : chaque événement passe, comme avec un
  récepteur à méthodes, par un appel indirect ; les blancs et les séparateurs y passent aussi
  et n'y font rien.
- `toml_parser`, **événements de valeur** (la forme du moteur, §3.4) : une couche traduit les
  événements de la crate en événements de valeur (début et fin de table, clé, début et fin de
  liste, scalaire typé, chacun avec son empan) et les pousse, **un appel indirect par
  événement**, à un lecteur derrière `&mut dyn` (un trait à une méthode `push(event, span)`) ;
  le lecteur fait la somme. Le lecteur passe par `std::hint::black_box` : le compilateur ne
  peut pas voir lequel il est, l'appel reste indirect.
- `toml_parser`, **document entier** (`whole`) : tout le fichier lexé une fois en une liste de
  jetons (`Lexer::into_vec`, la réservation de la crate, allouée à chaque passe), puis analysé
  — l'usage simple de la crate.
- `toml_parser`, **bloc par bloc** (`blocks`) : le fichier découpé en blocs (`memmem`), puis
  lu par tranches d'au moins `T3DD_PREP_SCENE_FORMATS_BLOCK_CHUNK` octets (1 Mio, le repli de
  la règle 3), chacune lexée et analysée seule, sur un thread ; la liste de jetons est gardée
  d'une tranche à l'autre (comme le ferait un travailleur). C'est la lecture du design, et
  celle dont la mémoire ne suit pas la taille du fichier. **Ajoutée par le banc** : la demande
  ne distingue pas ces deux lectures, mais `toml_parser` lexe tout le document avant de
  l'analyser, et la différence de mémoire tranche la règle 1.
- `toml` : `str::parse::<toml::Table>()`, puis un parcours de l'arbre.
- `serde_json` : la ligne d'en-tête, puis `StreamDeserializer` vers une structure dérivée,
  un objet à la fois.
- `ron` : la même structure dérivée, la liste des objets lue un objet à la fois
  (`DeserializeSeed`) : aucune liste de tous les objets n'est construite, comme pour JSON
  Lines.
- `kdl` : `KdlDocument::parse_v2`, puis un parcours de l'arbre.

Les textes `serde` sont des `Cow<str>` empruntés au fichier quand c'est possible.
**`serde_json` est pris avec `float_roundtrip`** : sans cette option, sa lecture rapide des
nombres décimaux peut tomber à une unité de dernière position de la valeur écrite (sa
documentation le dit) ; la somme diffèrerait alors des autres et la demande déclare la mesure
fausse. Une scène doit se relire exactement : c'est l'option qu'un moteur prendrait. Le banc
mesure donc `serde_json` à son coût exact, plus lent que son défaut.

## Ce que le banc mesure, question par question

Chaque partie tourne dans le programme mesuré (`work/`), lancé par la commande ; les tailles
« la plus grande » valent 10⁶ par défaut.

| Id | Ce que le banc fait | Écart à la demande |
|----|---------------------|--------------------|
| **Q-SC1** | lecture sur un thread, aux trois tailles : temps par passe, Mo/s (10⁶ octets par seconde) et ns par objet, pour les huit lectures ci-dessus ; les quatre lectures `toml_parser` **avec et sans `simd`** (deux builds, lancés à tour de rôle avec exactement la même liste de cas, voir « Protocole ») ; les quatre autres lectures dans le build `base`, dans un lancement à elles | lectures `whole` et `blocks` ajoutées (voir plus haut) ; `kdl` n'est pas lu à une taille dont la mémoire prévue passe 8 Gio (voir Q-SC3) ; la prévision de mémoire de `kdl` à 10⁶ ajoute à son pic propre les octets des autres formes, que la lecture tient à côté (`KdlForeseen`, `src/main.rs`) ; le pic de Q-SC3, lui, est relevé sur `kdl` seul et jugé sur sa mémoire seule, comme la demande le dit. Au résultat publié, les deux jugements donnent la même chose ; `serde_json` est pris avec `float_roundtrip` alors que la demande dit « défaut » (voir « Équité ») |
| **Q-SC2** | à la plus grande taille : le découpage seul, par une boucle sur les lignes et par `memchr::memmem` (`\n[[object]]`), commentaires rattachés au bloc suivant ; puis la lecture par tranches de `chunk` ∈ {64 Kio, 256 Kio, 1 Mio, 4 Mio} sur 1, 2, 4, 6 et 8 threads (`std::thread::scope`, chaque tranche prise par le prochain thread libre, un compteur atomique, aucun verrou), `toml_parser` en événements de valeur, et JSON Lines par `serde_json` pour comparer. Les deux lectures parallèles font le même travail : la passe trouve ses tranches sur un thread, chacune par une recherche qui part `chunk` octets après son début (pour TOML, le bloc suivant par `memmem`, commentaires compris, ce qui donne les mêmes tranches que le découpage complet, test `probing_gives_the_slices_of_the_whole_cut` ; pour JSON Lines, la fin de ligne suivante), puis lit l'en-tête, crée les threads et lit les tranches. Le découpage complet n'est donc pas dans la passe ; il est mesuré seul (`cut/*`). La part du découpage (`share_of_cut_by_*`) : le temps du découpage nommé, rapporté à la passe qui découperait d'abord tout le fichier par lui, soit la passe plus ce découpage (les recherches par tranche y restent comptées, ce qui baisse un peu la part) | la lecture parallèle se fait dans la forme du moteur (événements de valeur). La demande décrit « découpage puis lecture » ; la passe trouve ses tranches par sonde, sans découpage complet, et JSON Lines fait le même travail (une sonde par tranche, vers la fin de ligne suivante), si bien que les deux passes se comparent à travail égal. Pour la règle 2, le temps TOML à lire est `reading_aid.rule_2.toml_best_plus_cut_by_memmem_seconds` (la meilleure passe à 8 threads plus la médiane de `cut/memmem`, soit découpage puis lecture comme la demande les décrit, un peu majoré par les sondes) ; la passe seule (`toml_best_seconds_on_most_threads`) est écrite à côté, face à `jsonl_best_seconds_on_most_threads` |
| **Q-SC3** | à la plus grande taille : la mémoire de pointe de chaque lecture de Q-SC1, par le relevé du processus (`/usr/bin/time -l` : `peak memory footprint` et `maximum resident set size`), une lecture par processus, médiane de 3 lancements, chaque lancement vérifié venir du build `base` ; puis la même chose pour le fichier chargé et non lu (référence par forme). Publié : la mémoire ajoutée par la lecture, rapportée à la taille du fichier, seule et avec le texte du fichier | relevé du processus (la demande le permet) plutôt que le compteur de `divan` : un compteur d'allocations demanderait un allocateur global, donc un `unsafe impl`. Pics relevés dans le build `base` seulement : l'option `simd` change la façon dont le lexeur cherche les octets, pas ce qu'il alloue (la même liste de jetons, les mêmes textes) ; la demande veut la mémoire « de toutes les candidates de Q-SC1 », le banc ne la relève pas pour `simd` |
| **Q-SC4** | ns par valeur `f32` et `f64` pour `{}`, `{:?}`, `ryu`, `zmij`, sur deux jeux de 2²⁰ valeurs (valeurs de scène : `f32` une fois sur deux une composante de rotation dans [-1, 1), sinon une échelle dans [0,1, 10) ; `f64` une composante de position dans [-5000, 5000) ; et motifs de bits quelconques finis) ; exactitude sur 10⁷ valeurs par type (valeurs spéciales, puis 70 % de motifs quelconques, NaN et infinis compris, 20 % de sous-normales, 10 % de valeurs de scène) écrites puis relues par `str::parse` du même type, au bit près ; NaN relus NaN et charges perdues comptés ; textes qui ne sont pas un flottant TOML tel quel comptés (`1` pour 1.0, `NaN`). Puis le fichier TOML entier de la plus grande taille écrit par chaque formateur, Mo/s ; chaque fichier relu par `toml_parser` contre la somme attendue | `{:?}` ajouté : `{}` écrit `1` pour 1.0, que TOML lit comme un entier ; l'écrivain par `{}` ajoute alors `.0` (ce que l'écrivain canonique devrait faire) |
| **Q-SC5** | 1 000 essais ; une base de 10⁴ objets ; deux auteurs (une graine de session neuve chacun) ajoutent 20 objets (parent tiré dans la base, clé d'ordre placée entre deux frères) et changent un champ (nom, position, rotation ou échelle) de 50 objets disjoints ; les trois fichiers écrits dans chacune des six dispositions (a) triés par identifiant, (b) hiérarchie, (c) création, croisées avec (d) une clé d'ordre par enfant, (e) une liste des enfants dans le parent (une ligne par enfant, et une liste `roots` dans l'en-tête) ; `git merge-file -p`, lancé sans la configuration du système ni celle de l'utilisateur (`GIT_CONFIG_NOSYSTEM=1`, `GIT_CONFIG_GLOBAL=/dev/null` : une option comme `merge.conflictStyle` changerait ce qui est compté) ; essais en conflit, blocs en conflit, intervalle de Wilson à 95 %, et pour une fusion propre : valide (relue par `toml_parser`) et identique au fichier écrit depuis les deux jeux de changements. Puis, sur (a)+(d), deux auteurs qui changent la position et la rotation du même objet (lignes voisines) | aucun ; les essais tournent sur plusieurs threads (rien n'y est chronométré) |
| **Q-SC6** | sur le volume de la machine (`T3DD_PREP_SCENE_FORMATS_DURABLE_DIR`, par défaut le dossier temporaire du système, APFS ; volume relevé dans le résultat) : N ∈ {1, 16, 256} fichiers de {64 Kio, 1 Mio} écrits sous un nom temporaire, chacun rendu durable et fermé avant le suivant, puis renommés ; (i) `full` : `File::sync_all` par fichier ; (ii) `once` : `rustix::fs::fsync` par fichier, et en plus un `sync_all` sur le dernier, avant les renommages ; (iii) `none` ; (iv) `full+folder` et `once+folder` : (i) et (ii) suivis d'un `sync_all` sur le dossier ouvert en lecture, écartés si le dossier ne peut pas être synchronisé (le résultat dit pourquoi : `folder_sync`). Durée totale, médiane, quartiles et p95, 11 échantillons après un tour d'échauffement. Après chaque enregistrement, hors mesure : les fichiers effacés, puis `sync()` (qui lance les écritures sans les attendre), un `sync_all` sur le dossier quand il se synchronise, et un petit fichier témoin du dossier dont l'octet est réécrit avant chaque `sync_all`, l'attente du disque qui a toujours lieu, pour que le suivant parte d'un disque propre | aucun. Le banc mesure le coût de (iv), il ne prouve pas qu'un renommage soit durable |
| **Q-SC7** | taille de chaque forme à chaque taille (le fichier de 10⁶ objets compris) | taille brute seule (voir « Candidates ») |

## Règles de décision, recopiées de la demande

La demande telle qu'elle est depuis la passe de cohérence du 2026-11-19, lue avec DEC-130 :
plus aucun seuil relatif entre deux options (ni « au moins deux fois mieux », ni « plus de
4 fois plus vite », ni « 10 % de la meilleure », ni « pèse plus de 5 % ») ; les budgets
absolus restent.

1. **Lecture de la forme TOML** (§3.4, §3.12). Deux **budgets absolus**, que DEC-130 garde :
   `toml_parser` à événements lit la forme canonique à **≥ 150 Mo/s sur un thread** à 10⁶
   objets, **dans la variante « événements de valeur »**, qui est la forme du moteur (Q-SC1),
   et sa mémoire de pointe reste **≤ 1,5 fois la taille du fichier** (Q-SC3). Les deux tenus :
   le moteur lit les scènes par `toml_parser`, sans lecteur à nous annoncé. Entre 50 et
   150 Mo/s : `toml_parser` reste le lecteur de tout fichier, et le design annonce un lecteur
   rapide de la seule forme canonique, écrit chez nous ; sous 50 Mo/s, il est dû dès le premier
   lot. Un tel lecteur, s'il est écrit, est gardé dès qu'il lit plus vite que `toml_parser`
   **au-delà du bruit** sur le banc annoncé `bench/scene-document`, quelle que soit la taille
   du gain (« au moins deux fois mieux » est retiré). Dans tous les cas, la forme du fichier
   reste du TOML 1.1 valide.
2. **Changer de forme.** La forme se choisit d'abord sur ce qu'elle sait faire (DEC-102,
   « capable ») : JSON Lines ne couvre pas les besoins de la scène (commentaires, forme écrite
   à la main, fusion ligne à ligne par git, même famille que les réglages) et ne gagne donc pas
   sur sa seule vitesse, même au-delà du bruit. Le design n'est amendé que si la lecture TOML
   de 10⁶ objets dépasse le **budget absolu de 3 s** sur 8 threads (Q-SC2) ; JSON Lines est
   publié à côté. Sinon TOML est gardé.
3. **Taille de tranche** : la valeur de `chunk` dont l'accélération à 8 threads n'est battue
   par aucune autre au-delà du bruit (Q-SC2) ; si plusieurs sont invaincues, le repli, 1 Mio,
   s'il est lui-même invaincu ; sinon la plus rapide des invaincues (le bruit n'est pas
   transitif : deux tailles invaincues peuvent battre le repli).
4. **Formateur des nombres** : `zmij` si Q-SC4 le donne plus rapide que la bibliothèque
   standard au-delà du bruit et que l'exactitude est totale ; sinon la bibliothèque
   standard. `ryu` n'est retenu que s'il bat les deux. Une valeur qui ne se relit pas au bit
   près exclut la candidate. (Mesuré : `ryu` bat les deux sur les `f32` de scène, `zmij` sur
   les trois autres jeux ; DEC-221, lu avec DEC-130 : on combine, `ryu` pour les `f32` de
   scène, `zmij` ailleurs.)
5. **Ordre du fichier** : la disposition qui a le moins d'essais en conflit à Q-SC5 ; à
   égalité (dans le bruit statistique : intervalle de confiance à 95 % sur la proportion),
   (a), triée par identifiant. Si deux champs voisins du même bloc changés par deux auteurs
   donnent un conflit dans plus de la moitié des essais, le design le dit comme limite
   (conflit réel à résoudre) et renvoie l'outil de fusion par champ à P8.
6. **Durabilité** : `persist.sync` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1) vaut `full` par défaut si (i) tient
   en **≤ 200 ms** pour 16 fichiers de 1 Mio ; sinon `once` (ii), s'il fait mieux que `full`
   au-delà du bruit, et `rustix` entre alors dans les dépendances de `t3dd_command`, pour les
   seules plateformes Apple ; sinon `full`, et `rustix` n'entre pas. Le coût de la
   synchronisation des dossiers (iv) est publié ; elle est faite avec `full` et `once`, sous
   macOS et Linux. La durabilité d'un renommage n'est promise qu'avec la documentation d'Apple.
7. **Vectorisation.** L'option `simd` de `toml_parser` est retenue si elle lit plus vite au-delà
   du bruit à 10⁶ objets (Q-SC1) ; le découpage par `memchr::memmem` est retenu s'il découpe
   plus vite que la boucle simple au-delà du bruit (Q-SC2), quelle que soit la part du
   découpage dans la lecture (la condition « pèse plus de 5 % » est retirée) ; la part est
   publiée.

Règle de bruit (DEC-103, `docs/regles/05-criteres-chiffres.md`, règle 9) : celle de
`bench/shared` (`bench_runner::noise_gap`, entre deux médianes), la seule. Un écart qui ne
dépasse pas deux fois le plus grand écart interquartile des deux s'écrit « dans le bruit » et
ne tranche rien. Le banc ne donne pas de pas d'horloge : chaque échantillon est un temps par
passe, une passe dure bien plus que le pas, et le cas « sous la résolution de l'horloge » ne se
présente pas. Le texte de la règle (`result.noise_rule`) et le seuil publié à côté de chaque
verdict (`noise_threshold`) viennent de `bench/shared` (`noise_rule_text`, `noise_threshold`) :
depuis le lot de nettoyage du 2026-11-19, le texte écrit est « DEC-103, the noise rule of
bench_runner between two medians (noise_gap), no step of the clock given: a gap is read only
past 2 times the larger interquartile range of the two; otherwise: in the noise » (avant :
« the rule of bench_runner (noise_gap, between two medians, no clock step given): … ») ; le
seuil est le même nombre, aucun verdict ne change.

Le banc **ne tranche pas** : il publie, pour chaque règle, les chiffres qu'elle lit à côté de
ses budgets (`result.results.reading_aid`), et chaque comparaison avec son verdict de bruit
(`result.results.comparisons`). Le design applique la règle. Trois lectures y sont précisées :

- règle 3 : « l'accélération réelle » est rapportée au meilleur temps sur le moins de threads
  mesuré, toutes tailles de tranche confondues (`speedup`), l'accélération rapportée à la même
  taille de tranche publiée à côté. Les tailles se comparent deux à deux par la règle de bruit
  sur leurs temps au plus de threads (chaque accélération est le même meilleur temps divisé
  par l'un d'eux : même ordre ; la règle se lit sur les temps) ; `reading_aid.rule_3` écrit
  les tailles qu'aucune autre ne bat au-delà du bruit
  (`chunks_beaten_by_no_other_past_the_noise`), le repli
  (`fallback_when_it_is_one_of_several_unbeaten`) et la taille de la règle
  (`chunk_of_the_rule`) : la seule invaincue ; quand elles sont plusieurs, le repli s'il en
  est, sinon la plus rapide d'entre elles (la plus grande accélération). Exemple : 64 Kio à
  100 (écart interquartile 1), 256 Kio à 103 (écart 5), 1 Mio à 115 (écart 1) ; 64 et 256 Kio
  sont dans le bruit l'une de l'autre, toutes deux battent 1 Mio, la règle prend 64 Kio (test
  `rule_3_takes_the_fastest_unbeaten_when_both_beat_the_fallback`). L'accélération de la
  taille de la règle est écrite à côté (`speedup_of_the_rule`, vide sans taille) ;
  `best_speedup` reste la plus grande accélération de toutes les tailles mesurées, qui est
  aussi celle des seules invaincues (la plus petite médiane n'est jamais battue) : quand la
  règle prend le repli, les deux peuvent différer ;
- règle 1 : `reading_aid.rule_1.thresholds_mb_per_s` (50 et 150 Mo/s) et `memory_factor`
  (1,5) sont les deux budgets absolus de la règle ; le champ garde son nom pour ne pas changer
  le format du résultat ;
- règle 6 : les verdicts lus sont ceux de la configuration que le seuil nomme (16 fichiers de
  1 Mio) : `once` contre `full`, et `once+folder` contre `full+folder` ; ceux des autres
  configurations restent dans `comparisons`.

## Protocole

- **Où vit le banc.** Deux projets Cargo autonomes, chacun avec sa table `[workspace]`, hors
  du workspace du moteur :
  - `bench/prep-scene-formats/` : la commande ; elle ne dépend que de `bench/shared/` et de
    `serde_json`, porte tous les réglages et leurs défauts, calcule les statistiques ;
  - `bench/prep-scene-formats/work/` : le programme mesuré et les candidates, construit deux
    fois ; il reçoit ses réglages de la commande.
  La partie « machine » (verrou, refus, pause, attente, conditions, JSON) est celle de
  `bench/shared/`, inchangée ; le dossier de travail en vient aussi désormais : son choix,
  son contrôle hors du dépôt et le dossier de lancement avec son nettoyage
  (`bench_folder`, `RunFolder` : voir sa fiche, « Le dossier de travail hors
  du dépôt »). Chaque projet porte les lints du workspace
  (`unsafe_code = "forbid"`), et, comme les autres bancs, `rust-version = "1.100"` (la
  toolchain du dépôt, DEC-118) et `[lints.cargo] unused_dependencies = "deny"` : une
  dépendance déclarée et jamais employée est refusée quand Cargo compile toutes les cibles
  hors tests (`tools/check.sh bench` le fait, par `clippy --all-targets`). Ce lint, posé le
  2026-11-18, n'a rien relevé : chaque dépendance déclarée est employée. Vu à l'essai sur une
  copie hors du dépôt dont le programme ne nomme plus rien : Cargo relève alors `kdl`, `ron`,
  `rustix`, `ryu`, `serde_json` et `toml`, pas `serde`, `memchr`, `toml_parser` ni
  `zmij`, que d'autres dépendances tirent aussi ; ces quatre-là sont employées, vu dans les
  sources de `work/src`. Un test tient les deux
  réglages dans les deux manifestes. Son `Cargo.lock` est committé.
- **Build.** Profil `release` du moteur redit dans `work/Cargo.toml` (`opt-level = 3`, `lto =
  "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = "symbols"`), et ses clés redites à
  chaque build par `--config`, comme `prep-maths` (toutes sauf `strip`, qui ne change aucune
  instruction mesurée ; un test vérifie que les clés redites sont celles de `work/Cargo.toml`) ;
  niveau de CPU `apple-m2` par `--config
  'target."<hôte>".rustflags=["-C","target-cpu=apple-m2"]'` (l'hôte lu sur la machine par le compilateur, `aarch64-apple-darwin` sur celle de la mesure, jamais écrit dans le banc ; un niveau que le compilateur ne connaît pas est refusé, `CpuLevel::named`), jamais `RUSTFLAGS`.
  Sans instrumentation (DEC-094). Les variables qui changeraient un build (`RUSTFLAGS`,
  `CARGO_PROFILE_*`…) sont refusées ; celles qui le situent sont relevées (mêmes listes que
  `prep-maths`, vérifiées par un test). Ce que cela ne couvre pas : un fichier de
  configuration de Cargo hors du dépôt qui ajouterait des options (voir la fiche de
  `prep-maths`).
- **Deux builds**, chacun dans son dossier (`target/bench/prep-scene-formats-work/<build>`) :
  `base`, et `simd` (`toml_parser/simd`). Les features s'unifient : dans `simd`, `toml` lit
  aussi par la voie vectorisée ; seules les lectures `toml_parser` y sont chronométrées.
  Chaque build dit pour quoi il a été compilé (`describe` : option `simd`, extensions du
  niveau `apple-m2`, aucune assertion de débogage), contrôlé par le contrôle commun par niveau de processeur (`CpuLevel::check_release_described` de `bench/shared/`) : chaque extension que le programme décrit, active exactement quand le compilateur l'active à ce niveau sur cette machine, lue et jamais supposée (DEC-148), un niveau qui demanderait une extension absente de la machine refusé avant tout build ; la commande
  vérifie aussi par `cargo tree -e features -i
  winnow@1.0.5` que la feature `simd` de `winnow` est allumée dans `simd` et éteinte dans
  `base` ; chaque partie, et chaque lancement d'un relevé de mémoire, revérifie le build
  qu'elle a lancé.
- **Fichiers.** Sous le dossier donné par `T3DD_PREP_SCENE_FORMATS_SCRATCH` (par défaut le
  dossier temporaire du système ; refusé s'il est dans le dépôt), la commande travaille
  toujours dans un dossier à elle, `t3dd-prep-scene-formats/`, et n'efface rien ailleurs. Elle
  y crée `run-<pid>`, y écrit les fichiers de scène et ceux de la fusion, et l'efface à la fin,
  quelle que soit la fin du programme (y compris en erreur), puis son dossier et les dossiers
  que sa création a créés au-dessus de lui (un dossier donné qui n'existait pas encore), tant
  qu'ils sont vides, **seulement si c'est le lancement qui les a créés** : son dossier, s'il
  existait avant, reste
  (`RunFolder` de `bench/shared`) ; un `run-*` laissé là par un lancement tué est effacé au lancement suivant. Les
  enregistrements de Q-SC6 se font de même sous `T3DD_PREP_SCENE_FORMATS_DURABLE_DIR` (même
  défaut, même dossier à elle, le même `run-<pid>` quand les deux dossiers sont les mêmes). Le
  dépôt ne reçoit que les JSON du dossier brut et le résultat.
- **Échauffement.** Chaque cas tourne au moins `T3DD_PREP_SCENE_FORMATS_WARMUP_MS` (500 ms)
  et au moins une passe avant ses échantillons ; le nombre de passes par échantillon est
  calibré, à l'allure de toutes les passes de l'échauffement après la première, froide (elle
  seule tant qu'aucune autre n'a tourné) ; la même allure taille les lots de l'échauffement.
  Un échantillon dure ainsi au moins `T3DD_PREP_SCENE_FORMATS_SAMPLE_MS` (200 ms). À 10⁶
  objets, une passe dure plus : un échantillon est une passe. Une passe non chronométrée
  précède chaque échantillon (pour qu'il parte de ses propres données en cache et
  de ses tampons déjà grandis). La durée réelle d'échauffement est écrite (`warmup_spent_ms`).
- **Échantillons.** 15 par cas (au moins 10 pour une mesure), pris par tours : à chaque tour,
  un échantillon de chaque cas, dans un ordre tiré à nouveau. Pour Q-SC1, les quatre lectures
  `toml_parser` sont lancées dans les deux builds à tour de rôle, trois fois chacun (`base`,
  `simd`, puis `simd`, `base`…), avec exactement la même liste de cas (les mêmes voisins dans
  le même processus, pour la règle 7) ; les quatre autres lectures, dans `base`, ont leur
  propre lancement à chaque tour ; les échantillons sont répartis sur les lancements. Q-SC6 :
  11 échantillons par configuration, un tour d'échauffement, ordre des configurations tiré à
  chaque tour.
- **Cadre de mesure : diffère de la demande.** La demande nomme `criterion` 0.8.2 ou `divan`
  0.1.21 (contraintes communes). Le banc a son propre chronométrage, celui des bancs : `warm_up` et `measure`
  dans `bench_runner::timing` (`bench/shared/src/timing.rs`), les statistiques par `bench_runner::spread`, comme
  `prep-maths`, et le quantile commun des bancs (`bench_runner::quantile`).

  *Pourquoi.* Le protocole demande ce qu'aucun des deux n'offre :
  - les cas d'une même partie **alternés échantillon par échantillon**, dans un ordre mélangé
    à chaque tour, chaque échantillon précédé d'une passe non chronométrée. `criterion` et
    `divan` mesurent un banc après l'autre : une dérive de la machine tomberait sur une seule
    candidate ;
  - les échantillons d'une lecture **répartis sur plusieurs processus**, les deux builds
    alternés, avec des statistiques sur leur ensemble ; ni l'un ni l'autre ne fusionne des
    échantillons venus de plusieurs processus ;
  - le **contrôle de chaque passe** (la somme de contrôle comparée à l'attendue, ce qui sert
    aussi de barrière : le résultat de la passe est lu), dans le même JSON que les temps ;
  - des parties qui ne se chronomètrent pas par passe : le relevé de mémoire d'un processus
    entier (Q-SC3), les enregistrements de Q-SC6 (une durée par enregistrement, suivie d'un
    nettoyage hors mesure).

  *Ce que l'outil maison garantit à la place :* une horloge monotone (`std::time::Instant`) ;
  un échauffement par cas et par taille ; un nombre de passes calibré pour qu'un échantillon
  dure au moins `T3DD_PREP_SCENE_FORMATS_SAMPLE_MS` ; la médiane, les quartiles et l'écart
  interquartile de tous les échantillons, au moins 10 pour une mesure, jamais le meilleur ;
  les échantillons bruts publiés ; le calcul des quantiles testé dans `bench/shared`
  (`quantiles_are_interpolated_between_ranks`, `an_empty_series_has_no_quantile_and_no_mean`).

  *Ce qu'il ne donne pas :* l'analyse de `criterion` (intervalles de confiance par
  rééchantillonnage, repérage des valeurs aberrantes). La règle de bruit de la demande en
  tient lieu.
- **Statistique.** Médiane, quartiles (interpolés entre rangs voisins), écart interquartile,
  p95, extrêmes, sur tous les échantillons d'un cas, tous lancements. Jamais le meilleur
  essai. Chaque échantillon est publié.
- **Machine.** Conditions relevées avant, après chaque partie (et chaque lancement de Q-SC1),
  et après (`result.parts`) : charge, moyennes de charge, pression thermique, alimentation,
  mode d'énergie, programmes les plus actifs, compilateurs. Mesure lancée même si la machine
  travaille à côté (DEC-103) : le résultat dit alors `"machine_at_rest": false` et pourquoi.

## Réglages

Variables d'environnement, lues avant tout build ; un réglage incompris arrête tout
(sortie 2). Un essai (`--trial`) a des défauts plus petits, donnés en second.

| Variable | Défaut (mesure / essai) | Rôle |
|----------|-------------------------|------|
| `T3DD_PREP_SCENE_FORMATS_PARTS` | toutes | parties lancées (une partie d'entre elles nomme le résultat d'après elles : `prep-scene-formats-read-merge.json`), parmi `read,peak,parallel,floats,write,merge,durable` ; quel que soit l'ordre donné, elles tournent dans celui-ci : la mémoire de `kdl` (dès que `read` ou `peak` est choisie), `peak`, `read`, `parallel`, `floats`, `write`, `merge`, `durable` |
| `T3DD_PREP_SCENE_FORMATS_SIZES` | `10000,100000,1000000` / `1000,5000` | tailles des fichiers de scène ; la plus grande sert à Q-SC2, Q-SC3, Q-SC4 (fichier entier) et Q-SC7 |
| `T3DD_PREP_SCENE_FORMATS_SAMPLES` | 15 / 2 | échantillons par cas ; au moins 10 pour une mesure |
| `T3DD_PREP_SCENE_FORMATS_RUNS` | 3 / 2 | lancements de Q-SC1 par build, à tour de rôle ; au plus les échantillons |
| `T3DD_PREP_SCENE_FORMATS_SAMPLE_MS` | 200 / 1 | durée minimale d'un échantillon, en ms |
| `T3DD_PREP_SCENE_FORMATS_WARMUP_MS` | 500 / 1 | échauffement de chaque cas, en ms (au moins une passe) |
| `T3DD_PREP_SCENE_FORMATS_SEED` | 20261117 | graine des données et de l'ordre des échantillons |
| `T3DD_PREP_SCENE_FORMATS_CHUNKS` | `65536,262144,1048576,4194304` / `65536,1048576` | tailles de tranche de Q-SC2, en octets |
| `T3DD_PREP_SCENE_FORMATS_THREADS` | `1,2,4,6,8` / `1,2` | nombres de threads de Q-SC2 |
| `T3DD_PREP_SCENE_FORMATS_BLOCK_CHUNK` | 1048576 | tranche de la lecture bloc par bloc sur un thread (Q-SC1, Q-SC3) |
| `T3DD_PREP_SCENE_FORMATS_PEAK_RUNS` | 3 / 1 | lancements par cas de Q-SC3 |
| `T3DD_PREP_SCENE_FORMATS_KDL_MEMORY_LIMIT` | 8589934592 (8 Gio) | `kdl` n'est pas lu à une taille dont la mémoire prévue la dépasse : le pic de `kdl` à la taille d'en dessous, mis à l'échelle des objets, plus les octets des autres formes de la taille, que la lecture de Q-SC1 garde en même temps ; le relevé du pic de Q-SC3 ne tient que `kdl` et est jugé sans ces octets |
| `T3DD_PREP_SCENE_FORMATS_KDL_FIRST_FACTOR` | 100 | à la plus petite taille, où aucun pic n'a encore été relevé : le pic de `kdl` prévu, en fois la taille de son fichier (une borne haute prudente pour un lecteur en arbre ; elle ne sert qu'à cette taille) |
| `T3DD_PREP_SCENE_FORMATS_FLOAT_TIMING_VALUES` | 1048576 / 10000 | valeurs par passe de Q-SC4 |
| `T3DD_PREP_SCENE_FORMATS_FLOAT_EXACT_VALUES` | 10000000 / 100000 | valeurs par type de l'exactitude |
| `T3DD_PREP_SCENE_FORMATS_MERGE_TRIALS` | 1000 / 5 | essais de Q-SC5 |
| `T3DD_PREP_SCENE_FORMATS_MERGE_BASE_OBJECTS` | 10000 / 1000 | objets de la base ; plus de deux fois `MERGE_CHANGED` |
| `T3DD_PREP_SCENE_FORMATS_MERGE_ADDED` | 20 | objets ajoutés par auteur |
| `T3DD_PREP_SCENE_FORMATS_MERGE_CHANGED` | 50 | objets changés par auteur |
| `T3DD_PREP_SCENE_FORMATS_MERGE_THREADS` | `auto` | threads de Q-SC5 ; `auto` : ce que le système dit (`available_parallelism`) |
| `T3DD_PREP_SCENE_FORMATS_DURABLE_COUNTS` | `1,16,256` / `1,16` | nombres de fichiers de Q-SC6 |
| `T3DD_PREP_SCENE_FORMATS_DURABLE_BYTES` | `65536,1048576` | tailles de fichier de Q-SC6 |
| `T3DD_PREP_SCENE_FORMATS_DURABLE_SAMPLES` | 11 / 2 | échantillons par configuration de Q-SC6 ; au moins 10 pour une mesure |
| `T3DD_PREP_SCENE_FORMATS_DURABLE_WARMUP_ROUNDS` | 1 | tours non chronométrés de Q-SC6 |
| `T3DD_PREP_SCENE_FORMATS_SCRATCH` | le dossier temporaire du système | dossier sous lequel le banc écrit, dans un dossier à lui (`t3dd-prep-scene-formats/`) ; hors du dépôt, refusé s'il porte un `..` après un dossier qui n'existe pas encore (garde commun de `bench/shared`, `resolved` et `in_repository` : voir sa fiche) ; le banc travaille dans le chemin résolu ; peut être un disque en mémoire |
| `T3DD_PREP_SCENE_FORMATS_DURABLE_DIR` | le dossier temporaire du système | la même chose pour les enregistrements de Q-SC6, qui chronomètrent le disque : à garder sur le volume de la machine ; hors du dépôt, avec le même garde |
| `T3DD_PREP_SCENE_FORMATS_TIME` | `/usr/bin/time` | programme qui relève la mémoire de pointe (`-l`) |
| `T3DD_PREP_SCENE_FORMATS_GIT` | `git` | le git de Q-SC5 |

Et ceux de `bench/shared/` (`T3DD_BENCH_*` : limite de charge, attente, pause, compilateurs
permis…), décrits dans sa fiche. Les constantes du jeu de données (nombre de graines,
proportions, bornes des tirages) sont celles de la demande : elles décrivent la charge, pas
le comportement du banc, et sont écrites dans `work/src/data.rs` et dans le résultat.

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-scene-formats/Cargo.toml --target-dir target/bench/prep-scene-formats --
```

Un autre banc, l'outil de temps de build ou un programme `prep-scene-formats-work` laissé
par un lancement interrompu font toujours refuser : un seul banc à la fois. Le résultat dit
`"machine_at_rest": false` et pourquoi ; le rapport le reprend.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-scene-formats.json` :

- l'enveloppe de `bench/shared/` (banc, essai, machine au repos ou non et pourquoi, date,
  commit, commande rejouable, réglages posés, machine et OS, réglages, conditions avant et
  après, durées) ;
- `result.builds` (commande de build rejouable, ce que le build dit de lui, `winnow/simd`),
  `result.toolchain`, `result.resolved_versions` (nom, version, licence) ;
- `result.scratch` (dossier, volume : ligne `df` et ligne `mount` de son disque) et
  `result.durable` (la même chose pour le dossier de Q-SC6) ;
- `result.dataset` (graine, tailles en octets par forme et par taille, sommes attendues) ;
- `result.parts` (durée de chaque partie et conditions après elle) ;
- `result.results` : `q_sc1` à `q_sc7` (statistiques et échantillons), `kdl_by_size` (à chaque
  taille, la mémoire prévue de `kdl`, d'où elle est prévue, et le pic relevé ou la taille
  sautée (`skipped` pour le pic, `reading_skipped` pour la lecture) ; écrit dès que la partie `read` ou `peak` tourne), `comparisons` (chaque
  paire comparée : médianes, rapport, seuil de bruit, verdict `a faster`, `b faster` ou `in
  the noise`), `reading_aid` (règle par règle, les chiffres lus et les budgets).

Les sorties de chaque partie, telles que le programme mesuré les écrit, restent dans le
dossier brut, écrites au fur et à mesure : un JSON par partie et par lancement, un par relevé
de mémoire (`peak-<cas>-<objets>.json`), `kdl-by-size.json` et le journal des parties
(`parts.json`), réécrit après chaque partie ; une écriture ratée est dite et n'arrête pas la mesure, car le résultat porte aussi ce journal. Si une partie échoue, la commande écrit en plus
`measured-before-the-failure.json` (tout ce qui a été mesuré avant, et le journal ; rien
n'est écrit si aucune partie n'a donné de résultat, `generate` ne mesurant rien) ; le
résultat mis de côté (`failed.json`, écrit par `bench/shared/`) ne porte que le message
d'arrêt, qui nomme les parties faites et les résultats (« none » quand il n'y en a pas), et
ce fichier. Les chemins sous le dossier personnel sont écrits `<home>`.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| débit de lecture | Mo/s | octets du fichier ÷ temps de la passe, 1 Mo = 10⁶ octets ; médiane des échantillons |
| coût par objet | ns par objet | temps de la passe ÷ nombre d'objets du fichier |
| coût par valeur | ns par valeur | temps d'écriture d'un flottant `f32` ou `f64` par un formateur, sur un jeu de 2²⁰ valeurs |
| mémoire de pointe | octets | `peak memory footprint` du processus (`/usr/bin/time -l`), médiane de 3 lancements ; publiée aussi comme mémoire ajoutée par la lecture, rapportée à la taille du fichier (rapport sans unité), seule et avec le texte du fichier |
| durée d'un enregistrement | ms par enregistrement | durée totale de l'enregistrement de N fichiers (Q-SC6) pour une configuration, médiane de 11 échantillons après un tour d'échauffement, avec quartiles et p95 |
| essais en conflit | nombre sur 1 000, et intervalle de Wilson à 95 % | essais où `git merge-file` laisse au moins un bloc en conflit (Q-SC5) |
| taille d'un fichier | octets | taille brute de chaque forme à chaque taille (Q-SC7) |

Seuils : voir « Règles de décision ».

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Durée

**Mesurée** sur `6515a8d`, la machine au repos : `seconds.run` = 4 440 s (74 min) et
`seconds.build_cooldown_and_wait` = 96 s ; la durée de chaque partie est dans
`result.parts[].seconds`.

L'estimation faite avant la mesure reste ci-dessous : à partir de lectures faites à la main
pendant l'écriture du banc, à 10⁵ objets, sur une machine occupée par d'autres compilations,
extrapolées linéairement (aucune n'est une mesure ni n'est publiée).

La passe non chronométrée avant chaque échantillon double à peu près le temps des cas dont
l'échantillon tient en une passe (la plupart à 10⁶ objets) ; les estimations ci-dessous l'ont
ajoutée aux lectures faites à la main avant elle.

| Partie | Estimation |
|--------|------------|
| builds, pause, attente | 1 à 2 min, 60 s, 0 à 10 min |
| génération des fichiers (10⁴ à 10⁶, quatre formes) | moins d'une minute |
| mémoire de `kdl` (10⁴, 10⁵ ; 10⁶ probablement non lu : la prévision du banc en décidera) | environ 1 min |
| Q-SC3 à 10⁶ (sept lectures et quatre références, trois fois) | 2 à 3 min |
| Q-SC1 (deux builds, trois tailles, 15 échantillons, neuf lancements) | 35 à 45 min |
| Q-SC2 (deux découpages, 40 lectures parallèles) | 15 à 20 min |
| Q-SC4 (valeurs, exactitude, fichier entier) | 4 à 6 min |
| Q-SC5 (1 000 essais, sept fusions chacun, sur tous les cœurs) | environ 5 min |
| Q-SC6 (30 configurations, 12 tours, un nettoyage synchronisé après chaque enregistrement) | 3 à 6 min |

Total de la mesure : 65 à 90 min, après les builds, la pause et l'attente.

## Limites et pièges connus

- **La machine qui travaille à côté** (DEC-103) : la dispersion le montre, un écart dans le
  bruit ne tranche rien. Q-SC2 et Q-SC5 occupent plusieurs cœurs ; Q-SC2 y est sensible.
- **Écritures sur le disque.** Q-SC5 écrit trois fichiers d'environ 6 Mo par fusion, sept
  fusions par essai : de l'ordre de 125 Go réécrits en place sur 1 000 essais, la plupart
  remplacés dans le cache avant d'atteindre le SSD ; Q-SC6 en écrit environ 18 Go (273
  fichiers de 64 Kio et autant de 1 Mio par manière, cinq manières, douze tours). Un disque
  en mémoire peut être donné par `T3DD_PREP_SCENE_FORMATS_SCRATCH` ; Q-SC6 écrit ailleurs,
  sous `T3DD_PREP_SCENE_FORMATS_DURABLE_DIR`, qui doit rester sur le volume de la machine.
- **Q-SC6 et le cache du disque.** `F_FULLFSYNC` vide toute la file du disque : un
  enregistrement `none` laisse des données en cache, qu'un `full` suivant paierait. Après
  chaque enregistrement, hors mesure, ses fichiers sont effacés, puis `sync()` lance
  l'écriture de ce que le système garde encore, sans l'attendre (`man 2 sync`, section BUGS :
  il peut rendre la main avant la fin des écritures), un `sync_all` sur le dossier le rend
  durable quand il peut l'être, et en dernier un `sync_all` sur un petit fichier témoin du
  dossier (`F_FULLFSYNC`) vide la file du disque et l'attend, que le dossier se synchronise ou
  non. L'octet du témoin est réécrit juste avant (`write_all_at`) : le témoin a toujours une
  écriture à rendre durable, et un système de fichiers qui sauterait la synchronisation d'un
  fichier inchangé attend quand même. Chaque enregistrement part ainsi d'un disque propre.
  L'ordre des configurations reste tiré à chaque tour.
- **Q-SC3** mesure le processus entier : la référence (le fichier chargé, non lu) retire le
  programme et le texte ; ce qui reste comprend aussi ce que l'allocateur garde sans le
  rendre. La règle 1 dit « mémoire de pointe ≤ 1,5 fois la taille du fichier » sans dire si le
  texte du fichier compte : les deux rapports sont publiés.
- **`kdl`** lit très lentement et construit un arbre bien plus gros que son fichier : sa
  mémoire est attendue bien au-delà de 8 Gio à 10⁶, mesurée par le banc (`kdl_by_size`) ; à
  10⁶, la règle de la demande l'arrête alors, et le résultat le dit (`kdl_skipped_at`,
  `kdl_by_size`).
- **Le découpage** reconnaît une ligne qui commence par `[[object]]` ; une chaîne multiligne
  qui contiendrait cette ligne n'existe pas dans la forme canonique et n'est pas traitée.
- **Q-SC5** ne dit que ce que fait `git merge-file` (algorithme par défaut, version relevée)
  sur ces changements-là ; une autre stratégie ou un outil de fusion par champ donnerait
  autre chose.
- **Un seul volume** : celui du dossier temporaire de la machine de mesure, relevé. Linux
  et Windows ne sont pas mesurés (non exécutables ici).

## Essai à blanc

Le 2026-11-17, sur la machine de mesure, sur le code de ce lot avant son commit, avec les
défauts d'essai (tailles 1 000 et 5 000, 2 échantillons, 1 ms), d'autres agents compilant à
côté. Il a montré que les deux builds se construisent avec le profil redit, au niveau
`apple-m2`, sans assertion de débogage, `winnow/simd` allumé dans `simd` seulement ; que
chaque lecture de chaque forme redonne la somme attendue ; que les sept parties tournent et
forment le JSON (statistiques, comparaisons, aide à la lecture) ; que le dossier de travail
est effacé à la fin. Aucun de ses chiffres n'est une mesure, aucun n'est publié ; son résultat
n'est pas committé.

Refait le même jour après les corrections de la première relecture complète, mêmes défauts
d'essai, dossiers de travail et de Q-SC6 donnés hors du dépôt, machine chargée : les sept
parties tournent, les lectures `toml_parser` des deux builds ont la même liste de cas, la
mémoire prévue de `kdl` est écrite à chaque taille, les dossiers propres au banc sont effacés à
la fin. Un essai réduit à la seule partie `floats` forme son JSON (aide à la lecture
comprise).

Refait le même jour après les corrections de la troisième relecture complète, mêmes défauts
d'essai (tranches de 64 Kio et 1 Mio, 1 et 2 threads), dossiers de travail et de Q-SC6 donnés
hors du dépôt, machine chargée (plus de 500 % de charge, des compilateurs à côté) : les sept
parties tournent et forment le JSON, `winnow/simd` allumé dans `simd` seulement. La passe
parallèle trouve ses tranches par sonde et redonne la somme attendue sur 1 et 2 threads, dans
les deux formes ; l'aide à la lecture écrit pour la règle 2 la passe seule et la passe plus
`cut/memmem`. Le calibrage donne une passe par échantillon aux lectures, plusieurs aux cas
plus courts que l'échantillon (`cut/memmem`, les formateurs de Q-SC4). Q-SC6 tourne avec le
témoin réécrit avant chaque `sync_all` et efface ses fichiers. Un essai réduit à `merge`, dont
le git est introuvable, échoue sans écrire `measured-before-the-failure.json` (rien n'a été
mesuré) ; un essai `floats,merge` qui échoue de même l'écrit et le nomme, avec `floats` et
son résultat.

Les essais du lot de la relecture de `prep-reglages-formats` (2026-11-18), sur le commit
`d1fb68d` et l'arbre propre, en Rust 1.100.0 : deux essais à blanc (`--trial`, ses défauts),
réduits par `T3DD_PREP_SCENE_FORMATS_SIZES=1000,2000`, `SCRATCH` et `DURABLE_DIR` sur le même
dossier, la machine pas au repos (charge des autres programmes de 347 % et 221 % au départ,
d'autres agents compilant à côté), une dizaine de secondes de mesure chacun. Le premier avec
un dossier de travail qui n'existait pas encore (`$TMPDIR/aec77-new-s/a/b`), le second avec le
dossier du banc déjà là. Ils ont montré, de bout en bout, toutes les parties sur le garde du
dossier de travail et `RunFolder` de `bench/shared` : le banc a travaillé dans le dossier
résolu, écrit `<temp>/…` dans le résultat ; le dossier neuf et ceux créés au-dessus de lui
effacés à la fin, rien laissé dans `$TMPDIR` ; le dossier du banc déjà là gardé, vide. Aucun
chiffre de ces essais n'est une mesure, aucun n'est publié ; leurs sorties sont effacées.
