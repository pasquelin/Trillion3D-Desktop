# Demande de bancs préparatoires — design `docs/design/scene.md` (P1)

Auteur : l'architecte de `docs/design/scene.md`, le 2026-11-17 ; mise à jour aux deuxième et
troisième passes du design (Q-SC1 : la traduction en événements de valeur et l'option `simd` ;
Q-SC2 : le découpage vectorisé ; Q-SC6 et règle 6 : ce que fait une synchronisation sous macOS,
établi dans le source de la bibliothèque standard ; `rustix` ; règle 7). La table des questions et
les règles de décision font foi dans le design (`docs/design/scene.md` §12) ; cette demande en est
le document de travail, pour l'agent qui écrira le banc. Pour l'agent de mesures
(rôle `mesures`, modèle `opus` pour écrire le banc). Règles : `docs/regles/03-techniques-de-pointe.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/gabarits/banc.md`. Les contraintes communes sont **celles de la demande de `core.md`**
(`docs/plan/P1-bancs-preparatoires/core.md`, « Contraintes communes ») : aucune logique du moteur, aucun
`unsafe`, aucun nom d'Unreal ; profil `release` du workspace, sans instrumentation, niveau de
CPU `apple-m2` ; mesure lancée dès que le banc est prêt, même si la machine travaille à côté
(DEC-103), conditions de la machine relevées avant et après et dites dans la fiche ; médiane
d'au moins 10 échantillons après échauffement, écart interquartile publié ; **un écart qui ne
dépasse pas deux fois le plus grand écart interquartile des deux s'écrit « dans le bruit » et
ne tranche rien** ; `criterion` 0.8.2 ou `divan` 0.1.21 ; projet Cargo autonome **exclu du
workspace** ; sortie JSON dans `bench/resultats/P1/prep-scene-formats.json` et fiche
`README.md`. Un seul banc à la fois sur la machine.

**Ce que ce banc ne refait pas.** Le banc `prep-reglages-formats` (demande
`docs/plan/P1-bancs-preparatoires/reglages.md`) mesure déjà, sur de **petits** fichiers de réglages, la
lecture et l'écriture par `toml`, `toml_edit`, `serde_json`, `ron` et `kdl`, le temps de build
(F5), le poids ajouté à l'exécutable (F6) et la qualité des messages d'erreur (F7). Ce banc
ne refait aucune de ces mesures : il renvoie à F5, F6 et F7 et mesure ce qui est propre à une
**grosse scène** : la lecture en flux sans arbre, le découpage en blocs lus en parallèle, la
mémoire de pointe, l'écriture des nombres, la fusion par git et le coût d'un enregistrement
sûr.

Un banc : `bench/prep-scene-formats/`, sept questions.

## Candidates (résolues le 2026-11-17 hors du dépôt ; `cargo-deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses ok, sources ok`)

| Candidate | Version | Options | Remarque |
|-----------|---------|---------|----------|
| `toml_parser` | 1.1.5+spec-1.1.0 | sans défaut ; `std` ; et, pour la variante vectorisée, `std`, `simd` (qui active `winnow/simd`, donc `memchr`) | analyseur **à événements** (trait `EventReceiver` : ouverture de table, de tableau de tables, clé, valeur, commentaire, chacun avec son empan) ; aucun arbre construit ; `forbid(unsafe)` sauf son option `unsafe`, **non activée** ; déjà dans la chaîne de `toml` |
| `toml` | 1.2.1+spec-1.1.0 | sans défaut ; `std`, `parse`, `serde`, `display` | lecture en arbre (`toml::Table`), pour comparer |
| `serde_json` | 1.0.154 | défaut | même contenu en **JSON Lines** (un objet par ligne), lu par `StreamDeserializer` vers une structure `serde` ; déjà lié par `t3dd_command` |
| `ron` | 0.12.3 | défaut | même contenu, lu vers une structure `serde` (format des anciennes scènes de Bevy) |
| `kdl` | 6.7.1 | sans défaut | même contenu en KDL 2, lu en arbre (`KdlDocument`) ; s'arrêter à 10⁵ objets si 10⁶ dépasse 8 Gio de mémoire, et le dire |
| `zmij` | 1.0.23 | défaut | écriture des flottants au plus court ; déjà dans la chaîne de `serde_json` |
| `ryu` | 1.0.23 | défaut | écriture des flottants au plus court, témoin |
| formatage de la bibliothèque standard | toolchain 1.99.1 | — | `write!(out, "{}", x)` pour `f32` et `f64`, témoin sans dépendance |
| `memchr` | 2.8.3 | défaut | `memchr::memmem` pour le découpage vectorisé de Q-SC2 ; licence Unlicense OR MIT ; déjà dans le `Cargo.lock` du dépôt |
| `rustix` | 1.1.6 | sans défaut ; `std`, `fs` | `rustix::fs::fsync` (un `fsync` simple, que la bibliothèque standard n'offre pas sous macOS) pour la variante (ii) de Q-SC6 ; interface sûre ; chaîne : `libc` 0.2.191, `errno` 0.3.15, `bitflags` |

Chaînes tirées : `toml_parser` → `winnow` 1.0.5 ; `toml` → `toml_datetime`, `toml_writer`,
`serde_spanned`, `serde_core` ; `kdl` → `miette` 7.6.0, `winnow` 0.7.15, `num-traits` ;
`ron` → `serde`, `bitflags`, `typeid` ; licences toutes dans la liste blanche (MIT,
Apache-2.0, et leurs variantes ; `ryu` : Apache-2.0 OR BSL-1.0). L'agent refait le contrôle
avec les options exactes du banc.

## Jeu de données

Généré par le banc, graine écrite dans le banc. Trois tailles : **10⁴, 10⁵, 10⁶ objets**.
Chaque objet :

- un identifiant de 128 bits écrit `<16 chiffres hexadécimaux>-<16 chiffres hexadécimaux>` ;
  les 64 premiers bits sont une « graine de session » tirée parmi 8, les 64 derniers un
  compteur par graine ;
- un nom (texte de 6 à 24 caractères), un parent (identifiant d'un objet déjà créé, ou aucun
  pour 1 % des objets), une clé d'ordre (texte de 2 à 6 caractères sur l'alphabet
  `0-9A-Za-z`) ;
- un bloc `spatial.placement` : position (3 × `f64`), rotation (4 × `f32`, quaternion
  normé), échelle (3 × `f32`) ;
- 0 à 3 blocs de plus, tirés parmi : `render.mesh_ref` (un identifiant d'asset en texte et
  une liste de 1 à 4 identifiants de matière), `physics.body` (masse `f32`, frottement
  `f32`, drapeaux `u32`, sorte en texte parmi 4), `game.health` (`f32`, `i32`),
  `anim.curve` (liste de 4 à 16 couples `{ t, v }` en `f32`) ;
- un commentaire d'une ligne avant un objet sur cent.

Le **même contenu** est écrit dans chaque forme : TOML (forme ci-dessous), JSON Lines, RON,
KDL. La forme TOML est celle du design (§3.4), essayée et validée par l'architecte avec
`toml` 1.2.1 et `toml_parser` 1.1.5 le 2026-11-17 :

```toml
format = "t3dd.scene.v1"
id = "1f2c4a1b7e3d5f60-0000000000000001"

# A crate on the floor
[[object]]
id = "1f2c4a1b7e3d5f60-000000000000002a"
name = "Crate"
parent = "1f2c4a1b7e3d5f60-0000000000000007"
order = "a0V"

[object."spatial.placement@1"]
position = [12.5, 0.0, -3.25]
rotation = [0.0, 0.0, 0.0, 1.0]
scale = [1.0, 1.0, 1.0]

[object."anim.curve@2"]
keys = [
  { t = 0.0, v = 1.0 },
  { t = 1.0, v = 0.1 },
]
```

Chaque bloc qui commence par une ligne `[[object]]` (commentaires qui le précèdent compris)
est un document TOML valide à lui seul : c'est ce qui permet la lecture en parallèle.

**Le récepteur de référence** (le même travail pour toutes les candidates, boucle de
référence au sens de la demande de `core.md`) : pour chaque objet, décoder chaque nombre dans
son type (`f64` pour la position, `f32` ailleurs, entiers), chaque texte en `&str` ou
`String`, et accumuler une somme de contrôle (somme des bits des nombres, longueur des
textes, nombre d'objets et de blocs) ; les sommes doivent être **égales** entre candidates,
sinon la mesure est fausse. Pour `toml_parser`, le récepteur décode les valeurs scalaires par
le décodeur de la crate ; pour les candidates `serde`, une structure dérivée.

**La variante « événements de valeur »** (`toml_parser` seulement). Le moteur ne lit pas les
valeurs dans le récepteur de `toml_parser` : une couche de la scène traduit ses événements en
événements de valeur (début et fin de table, clé, début et fin de liste, scalaire typé avec son
empan) qu'elle pousse, **un appel indirect par événement**, à un lecteur derrière un
`&mut dyn` (`ReflectReader` de `t3dd_reflect`, `ecs.md` §3.14). Le banc reproduit cette forme
sans code du moteur : un trait d'objet à une méthode `push(event, span)`, un consommateur qui
fait la somme de contrôle, appelé par `&mut dyn`. Il publie l'écart avec la lecture directe.

## Questions

| Id | Mesure | Variantes | Ce qu'elle tranche dans le design |
|----|--------|-----------|------------------------------------|
| **Q-SC1** | lecture en flux, un thread : Mo/s et ns par objet, aux trois tailles | `toml_parser` à événements, lecture directe **et** variante « événements de valeur », chacune **avec et sans l'option `simd`** ; `toml` en arbre ; `serde_json` JSON Lines ; `ron` ; `kdl` en arbre | §3.4 : lire la scène en TOML par l'analyseur à événements, ou écrire notre propre lecteur de la forme canonique (sous-ensemble de TOML), ou changer de forme ; §3.12 : le temps d'ouverture |
| **Q-SC2** | lecture en parallèle par blocs : découpage (recherche des lignes `[[object]]`, commentaires qui précèdent rattachés au bloc suivant) puis lecture de tranches de `chunk` octets sur 1, 2, 4, 6, 8 threads (`std::thread::scope`), sur 10⁶ objets | `chunk` ∈ {64 Kio, 256 Kio, 1 Mio, 4 Mio} ; `toml_parser` seulement (et `serde_json` JSON Lines pour comparer) ; découpage par boucle simple **et** par `memchr::memmem` (recherche de `\n[[object]]`), avec la part du découpage dans le temps total publiée | le défaut de `scene.load.chunk_bytes` ; l'accélération réelle, que le design ne suppose pas |
| **Q-SC3** | mémoire de pointe (octets alloués au plus haut, compteur de `divan` ou relevé du processus) pour lire 10⁶ objets, rapportée à la taille du fichier | toutes les candidates de Q-SC1 | qu'une lecture en arbre est exclue pour les grosses scènes ; le facteur mémoire d'une ouverture |
| **Q-SC4** | écriture d'un flottant au plus court : ns par valeur pour `f32` et `f64` ; puis écriture de tout le fichier TOML de 10⁶ objets (Mo/s), un thread | bibliothèque standard ; `ryu` ; `zmij` ; **et** exactitude : 10⁷ valeurs par type (aléatoires, sous-normales, `-0.0`, extrêmes, infinis) écrites puis relues par `str::parse` du même type : toutes identiques au bit près (les NaN : relus NaN, charge perdue, à compter) | le formateur des nombres de l'écrivain canonique (§3.4) ; le temps d'enregistrement |
| **Q-SC5** | fusion par git : 1 000 essais par disposition ; un fichier de base de 10⁴ objets ; deux versions tirées de la base par deux « auteurs » (graines de session différentes) qui, chacun, ajoutent 20 objets et changent un champ de 50 objets **disjoints** de ceux de l'autre ; `git merge-file -p base ours theirs` ; compter les essais avec conflit et le nombre de blocs en conflit | (a) objets triés par identifiant ; (b) objets dans l'ordre de la hiérarchie (parent avant enfants, frères par clé d'ordre) ; (c) objets dans l'ordre de création (ajout en fin) ; et deux formes de l'ordre des frères : (d) une clé d'ordre par enfant, (e) une liste des enfants dans le parent ; puis, sur (a), deux auteurs qui changent **deux champs différents du même bloc** (lignes voisines) | la règle d'ordre du fichier (§3.4) ; la forme de l'ordre des frères (§3.8) ; ce que le design promet d'une fusion |
| **Q-SC6** | enregistrement sûr sur le volume de la machine (APFS) : écrire N fichiers (N ∈ {1, 16, 256}) de taille {64 Kio, 1 Mio} sous un nom temporaire, les rendre durables, puis les renommer. **Établi, pas à mesurer** (design §3.13, source de la bibliothèque standard 1.99.1, `library/std/src/sys/fs/unix.rs`, et page `fcntl(2)`) : sur une plateforme Apple, `File::sync_all` **et** `File::sync_data` font `fcntl(F_FULLFSYNC)`, qui vide toute la file du disque et fait barrière pour les données passées par `fsync` avant | (i) `File::sync_all` sur chaque fichier (`full`) ; (ii) `rustix::fs::fsync` sur chaque fichier, puis **un** `sync_all` sur le dernier, avant tous les renommages (`once`) ; (iii) aucune synchronisation (`none`) ; et, ajoutée à (i) et à (ii), (iv) un `sync_all` sur le **dossier** ouvert en lecture, après les renommages ; durée totale, médiane et p95 | le défaut de `persist.sync` (`commandes.md` §3.4.1) et l'entrée de `rustix` dans `t3dd_command` ; écrire des tranches nombreuses ou peu ; ce que coûte la durabilité, et ce que coûte la synchronisation du dossier. La garantie de (ii) vient de la page de manuel ; celle de (iv) (un renommage rendu durable) n'est **pas** établie : le banc en mesure le coût, il ne la prouve pas |
| **Q-SC7** | taille du fichier par forme pour 10⁶ objets, brute et compressée (`zstd` niveau 3 si disponible en Rust sûr sans nouvelle licence, sinon taille brute seule) | TOML, JSON Lines, RON, KDL | le poids d'une scène dans un dépôt ; l'ordre de grandeur d'un fichier de 10⁶ objets, qui sert aux seuils de §12 |

## Règles de décision, écrites d'avance

1. **Lecture de la forme TOML** (§3.4, §3.12). Si `toml_parser` à événements lit la forme
   canonique à **≥ 150 Mo/s sur un thread** à 10⁶ objets, **dans la variante « événements de
   valeur »**, qui est la forme du moteur (Q-SC1) et si sa mémoire de pointe
   reste **≤ 1,5 fois la taille du fichier** (Q-SC3) : le moteur lit les scènes par
   `toml_parser`, sans lecteur à nous. Entre 50 et 150 Mo/s : `toml_parser` reste le lecteur
   de tout fichier, et le design annonce un lecteur rapide de la seule forme canonique, écrit
   chez nous, dont le banc annoncé `bench/scene-document` montrera le gain ; il ne sera gardé
   que s'il fait au moins deux fois mieux. Sous 50 Mo/s : même chose, et le lecteur rapide
   est dû dès le premier lot. Dans tous les cas, la forme du fichier reste du TOML 1.1
   valide.
2. **Changer de forme** ne se discute que si JSON Lines lit **plus de 4 fois** plus vite que
   la meilleure lecture TOML **et** que la lecture TOML dépasse 3 s pour 10⁶ objets sur
   8 threads (Q-SC2) : le design serait alors amendé. Sinon TOML est gardé (commentaires,
   même famille que les réglages, critère « capable » de DEC-102).
3. **Taille de tranche** : la plus petite valeur de `chunk` dont l'accélération à 8 threads
   est à moins de 10 % de la meilleure (Q-SC2) ; à défaut d'écart lisible, 1 Mio.
4. **Formateur des nombres** : `zmij` si Q-SC4 le donne plus rapide que la bibliothèque
   standard au-delà du bruit et que l'exactitude est totale ; sinon la bibliothèque
   standard. `ryu` n'est retenu que s'il bat les deux. Une valeur qui ne se relit pas au bit
   près exclut la candidate.
5. **Ordre du fichier** : la disposition qui a le moins d'essais en conflit à Q-SC5 ; à
   égalité (dans le bruit statistique : intervalle de confiance à 95 % sur la proportion),
   (a), triée par identifiant. Si deux champs voisins du même bloc changés par deux auteurs
   donnent un conflit dans plus de la moitié des essais, le design le dit comme limite
   (conflit réel à résoudre) et renvoie l'outil de fusion par champ à P8.
6. **Durabilité** : `persist.sync` (`commandes.md` §3.4.1) vaut `full` par défaut si (i) tient
   en **≤ 200 ms** pour 16 fichiers de 1 Mio ; sinon `once` (ii), s'il fait mieux que `full`
   au-delà du bruit, et `rustix` entre alors dans les dépendances de `t3dd_command`, pour les
   seules plateformes Apple ; sinon `full`, et `rustix` n'entre pas. Le coût de la
   synchronisation des dossiers (iv) est publié ; elle est faite avec `full` et `once`, sous
   macOS et Linux. La durabilité d'un renommage n'est promise qu'avec la documentation d'Apple.
7. **Vectorisation.** L'option `simd` de `toml_parser` est retenue si elle lit plus vite au-delà
   du bruit à 10⁶ objets (Q-SC1) ; le découpage par `memchr::memmem` est retenu si le découpage
   pèse plus de 5 % du temps de lecture parallèle et que `memmem` le fait plus vite au-delà du
   bruit (Q-SC2).

## Ce que le banc ne mesure pas

Rien du moteur : la réflexion qui décode vers les vrais composants, la projection dans le
monde, l'application sous budget, l'annulation, la mémoire du document se mesurent sur le
banc annoncé `bench/scene-document` après l'implémentation (design, §12). Le temps de build
et le poids des bibliothèques TOML : `prep-reglages-formats`, F5 et F6.
