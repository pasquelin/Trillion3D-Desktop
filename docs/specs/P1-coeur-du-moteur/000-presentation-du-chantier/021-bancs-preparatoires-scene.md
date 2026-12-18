# Demande de bancs préparatoires — design `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (P1)

Auteur : l'architecte de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, le 2026-11-17 ; mise à jour aux deuxième et
troisième passes du design (Q-SC1 : la traduction en événements de valeur et l'option `simd` ;
Q-SC2 : le découpage vectorisé ; Q-SC6 et règle 6 : ce que fait une synchronisation sous macOS,
établi dans le source de la bibliothèque standard ; `rustix` ; règle 7). La table des questions et
les règles de décision font foi dans le design (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §12) ; cette demande en est
le document de travail, pour l'agent qui écrira le banc. Pour l'agent de mesures
(rôle `mesures`, modèle `opus` pour écrire le banc). Règles : `docs/regles/03-techniques-de-pointe.md`
(« Mesurer avant la porte »), `docs/regles/05-criteres-chiffres.md`, `bench/README.md`,
`docs/regles/gabarits/banc.md`. Les contraintes communes sont **celles de la demande de `core.md`**
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md`, « Contraintes communes ») : aucune logique du moteur, aucun
`unsafe`, aucun nom de l'app de référence ; profil `release` du workspace, sans instrumentation, niveau de
CPU `apple-m2` ; mesure lancée dès que le banc est prêt, même si la machine travaille à côté
(DEC-103), conditions de la machine relevées avant et après et dites dans la fiche ; médiane
d'au moins 10 échantillons après échauffement, écart interquartile publié ; **un écart qui ne
dépasse pas deux fois le plus grand écart interquartile des deux s'écrit « dans le bruit » et
ne tranche rien** ; `criterion` 0.8.2 ou `divan` 0.1.21 ; projet Cargo autonome **exclu du
workspace** ; sortie JSON dans `bench/resultats/P1/prep-scene-formats.json` et fiche
`README.md`. Un seul banc à la fois sur la machine.

**Ce que ce banc ne refait pas.** Le banc `prep-reglages-formats` (demande
`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/020-bancs-preparatoires-reglages.md`) mesure déjà, sur de **petits** fichiers de réglages, la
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

1. **Lecture de la forme TOML** (§3.4, §3.12). Deux **budgets absolus**, que DEC-130 garde, et
   leur raison (design §12) : `toml_parser` à événements lit la forme canonique à **≥ 150 Mo/s sur
   un thread** à 10⁶ objets, **dans la variante « événements de valeur »**, qui est la forme du
   moteur (Q-SC1) — environ 600 Mo en 4 s sur un fil, donc sous les 3 s de la règle 2 sur huit — et
   sa mémoire de pointe reste **≤ 1,5 fois la taille du fichier** (Q-SC3) — une lecture en flux ne
   garde que le texte et une demi-fois pour ses structures. Les deux tenus : le moteur lit les
   scènes par `toml_parser`, sans lecteur à nous annoncé. Entre 50 et 150 Mo/s : `toml_parser` reste
   le lecteur de tout fichier, et le design annonce un lecteur rapide de la seule forme canonique,
   écrit chez nous ; sous 50 Mo/s, il est dû dès le premier lot. Un tel lecteur, s'il est écrit,
   est gardé dès qu'il lit plus vite que `toml_parser` **au-delà du bruit** sur le banc annoncé
   `bench/scene-document`, quelle que soit la taille du gain (DEC-130 ; « au moins deux fois mieux »
   est retiré). Dans tous les cas, la forme du fichier reste du TOML 1.1 valide.
2. **Changer de forme.** La forme se choisit d'abord sur ce qu'elle sait faire (DEC-102,
   « capable ») : TOML garde les commentaires et la forme d'un fichier écrit à la main, se fusionne
   ligne à ligne par git, et c'est la famille des réglages ; JSON Lines ne couvre pas ces besoins
   et ne gagne donc pas sur sa seule vitesse, même au-delà du bruit. Le design n'est amendé que si
   la lecture TOML de 10⁶ objets dépasse le **budget absolu de 3 s** sur 8 threads (Q-SC2) ; JSON
   Lines est publié à côté. (Le seuil relatif d'origine, « plus de 4 fois plus vite », est retiré
   par DEC-130, passe de cohérence du 2026-11-19.) Sinon TOML est gardé.
3. **Taille de tranche** : la valeur de `chunk` dont l'accélération à 8 threads n'est battue par
   aucune autre au-delà du bruit (Q-SC2, lue avec DEC-130 : plus de seuil de 10 %) ; si plusieurs
   sont invaincues, le repli, 1 Mio, s'il est lui-même invaincu ; sinon la plus rapide des
   invaincues (le bruit n'est pas transitif : deux tailles invaincues peuvent battre le repli).
4. **Formateur des nombres** : `zmij` si Q-SC4 le donne plus rapide que la bibliothèque
   standard au-delà du bruit et que l'exactitude est totale ; sinon la bibliothèque
   standard. `ryu` n'est retenu que s'il bat les deux. Une valeur qui ne se relit pas au bit
   près exclut la candidate. (Mesuré : `ryu` bat les deux sur les `f32` de scène, `zmij` sur les
   trois autres jeux ; DEC-221, 2026-11-19, lu avec DEC-130 : on combine, `ryu` pour les `f32` de
   scène, `zmij` ailleurs.)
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
   du bruit à 10⁶ objets (Q-SC1) ; le découpage par `memchr::memmem` est retenu s'il découpe plus
   vite que la boucle simple au-delà du bruit (Q-SC2), quelle que soit la part du découpage dans la
   lecture (DEC-130 ; la condition « pèse plus de 5 % » est retirée).

## Ce que le banc ne mesure pas

Rien du moteur : la réflexion qui décode vers les vrais composants, la projection dans le
monde, l'application sous budget, l'annulation, la mémoire du document se mesurent sur le
banc annoncé `bench/scene-document` après l'implémentation (design, §12). Le temps de build
et le poids des bibliothèques TOML : `prep-reglages-formats`, F5 et F6.

---

## Seconde passe (2026-11-18) : deux bancs neufs, un banc conçu, un banc partagé

Ajouté le 2026-11-18 par un agent de mesures, à la demande de l'agent qui conduit le chantier
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/003-lots.md` §1.8), sur `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.19 à §3.21, §12 et §14 (DEC-143,
DEC-181, T-DOC-5, T-DOC-8), sur les études `etude-p1-commandes-reglages-scene.md` §6 et
`etude-usages-hors-jeu.md` §12 (B3, B4). **`prep-scene-formats` ne change pas.** Aucun chiffre
ci-dessous n'est une mesure, sauf ceux que la fiche cite de `bench/resultats/P1/prep-scene-formats.json`
par le design. Le design se retouche peut-être en ce moment : la fiche suit le texte lu le
2026-11-18. Contraintes : celles de la seconde passe de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/007-bancs-preparatoires-core.md`
(« Contraintes communes de la seconde passe »).

### Banc neuf — `bench/prep-scene-fusion/` (T-DOC-5, DEC-143)

| | |
|---|---|
| **Demandé par** | `scene.md` §3.19 (« Juste, prouvé »), §8, §12 (ligne « pilote, mesuré »), §14 ; étude `etude-p1-commandes-reglages-scene.md` §6, banc 2 |
| **Informe** | `scene-L10` (la fusion à trois voies `merge3` et le pilote `t3dd merge-driver`) : la barre qu'il doit passer |
| **Sortie** | `bench/resultats/P1/prep-scene-fusion.json` (partie avant la porte) |

**Question tranchée.** Sur les cas où la fusion de texte de git échoue — deux auteurs qui changent
deux champs voisins d'un même bloc donnent un conflit 1 000 fois sur 1 000 (Q-SC5 de
`prep-scene-formats`, cité par le design) — que font git et un pilote qui fusionne par arbre
syntaxique (Mergiraf 0.20.0, l'étalon extérieur) ? C'est la barre que notre pilote devra passer, à
**zéro conflit** sur les champs voisins et **zéro fusion fausse**.

**Deux parties, deux moments** (design, §3.19) : la partie `git merge-file` et Mergiraf se mesure
**avant la porte** ; la partie « notre pilote » après `scene-L10`, comme un banc annoncé (avec la
fusion de 10⁶ objets de `bench/scene-document`, B12, `scene-L9`). Cette fiche écrit les deux, pour
que les deux se comparent sur les mêmes données.

**Jeu de données.** Le générateur de `prep-scene-formats` (même forme TOML, mêmes règles d'identité),
une base de 10⁴ objets, deux auteurs à graines de session différentes ; ordre du fichier et ordre des
frères tels que la règle 5 les a retenus (l'ordre de la hiérarchie, une clé d'ordre par enfant :
`scene.md` §3.4, §12).

**Scénarios** (1 000 essais chacun, graines écrites) :

| Id | Ce que font les deux auteurs |
|----|------------------------------|
| S1 | deux champs **voisins** d'un même bloc, un chacun (Q-SC5 rejoué) |
| S2 | des objets différents : chacun ajoute 20 objets et change un champ de 50 objets disjoints de ceux de l'autre (Q-SC5) |
| S3 | l'un **déplace** un objet (parent ou rang changé), l'autre change un champ de ce même objet |
| S4 | **témoin ajouté par la fiche** : le même champ changé des deux côtés, à deux valeurs différentes — un vrai conflit ; une fusion propre y serait fausse. Il ne change aucune règle : il rend la mesure « zéro fusion fausse » lisible |

**Outils.** `git merge-file -p base ours theirs`, par le programme `git` du système (version écrite
dans le résultat) ; Mergiraf 0.20.0 (GPL-3.0) en pilote **extérieur** : un programme installé hors
du dépôt pour la mesure, appelé par son chemin (réglage du banc), **jamais une dépendance** ni une
ligne de son code dans le dépôt (DEC-061) ; installé dans un dossier temporaire et effacé après
(DEC-131). Notre pilote : après `scene-L10`.

**Mesures.** Essais en conflit et blocs en conflit ; **fusions fausses** : une fusion propre dont le
contenu (le TOML relu, tables comparées) diffère du résultat attendu, connu par construction (la base
plus les deux ensembles de changements) ; sorties qui ne sont pas du TOML valide ; durée d'une fusion
(p50, p99) à 10⁴ objets ; et une fusion d'un fichier de 10⁶ objets (un changement de chaque côté),
pour information.

**Règle de décision, écrite avant la mesure** (`scene.md` §3.19, §12) : **avant la porte**, rien ne se
choisit : git et Mergiraf sont publiés comme étalons, Mergiraf « qu'il gagne ou non ». **Pour notre
pilote** (après `scene-L10`) : **0** conflit sur S1, **0** fusion fausse sur S1 à S4 (S4 doit être
listé en conflit dans le document, `[[merge_conflict]]`), et toujours un fichier valide. Un seul
écart : défaut de `merge3`, revu avant de rendre le lot. Le temps d'une fusion de 10⁶ objets est
publié `[à mesurer]` (design, §12), sans seuil.

**Conçu, non mesurable ici.** Les fins de ligne et la casse des chemins de Windows (`scene.md` §3.21) ;
git sous Windows et Linux.

**Sorties et nettoyage.** Le JSON seul ; les dépôts git d'essai, les fichiers des trois versions et
l'installation de Mergiraf s'effacent à la fin de la commande.

### Banc neuf — `bench/prep-pistes/` (DEC-181 ; B4 de l'étude des usages hors jeu)

| | |
|---|---|
| **Demandé par** | `scene.md` §3.20 (« le temps en entiers », « la piste », « les types de courbes »), §12 ; étude `etude-usages-hors-jeu.md` §9.4, §12 |
| **Informe** | `scene-L1` (le schéma des pistes : ticks entiers et `Rate`) ; plus tard le séquenceur (P6e) |
| **Sortie** | `bench/resultats/P1/prep-pistes.json` |

**Question tranchée.** Évaluer 10⁵ courbes de 10 clés à chaque image coûte combien, avec le temps
écrit en ticks entiers d'une cadence rationnelle, face au temps en secondes flottantes ? Et l'aller
et retour par l'écriture du document garde-t-il chaque clé au bit près ?

**Ce qui est mesuré.** Un évaluateur **écrit dans le banc**, sans code du moteur (design, §3.20) :
courbes `step`, `linear`, `hermite`, `bezier` (les genres que P1 connaît), valeurs `f32`, 10 clés
triées par courbe, 10⁵ courbes (valeurs de l'étude). Formes du temps : (a) ticks `i64` à une `Rate`
(`24000/1001` et `120`), l'instant de l'image converti exactement aux ticks de la courbe (produit
croisé en entiers, comme `RationalTime`), recherche de la clé par comparaison d'entiers ; (b)
secondes `f32` ; (c) secondes `f64`. Deux lectures : à la suite (un curseur par courbe, comme une
lecture) et par sauts tirés au hasard (recherche par dichotomie, comme un défilement à la main).

**Mesures.** ns par courbe et par image (médiane, écart interquartile) ; le temps des 10⁵ courbes
rapporté à la période de l'image, pour information ; aller-retour : courbes écrites dans la forme de
§3.20 (`{ t = <ticks>, v = … }`), par les formateurs retenus (`ryu` pour les `f32`, `zmij` pour les
`f64` : règle 4, lue avec DEC-221), relues par `toml_parser` :
clés égales au bit près ; pour (b) et (c), le nombre de clés dont le temps relu tombe sur une autre
image de la séquence que celle d'origine.

**Règle de décision.** Le temps en ticks entiers est **décidé** (design, §3.20 : « jamais de secondes
flottantes, qui dérivent ») ; le banc ne le remet pas en cause. L'aller-retour des ticks doit être
exact (**0** clé différente), sinon défaut, revu avant la porte. Pour le coût, le design ne donne pas
de règle : **question ouverte n° 1**. Lecture proposée, à la façon de `prep-temps-rationnel` : si les
ticks coûtent plus que les secondes flottantes au-delà du bruit, l'écart est publié et l'architecte en
cherche la cause par amendement (par exemple une conversion de cadence préparée une fois par courbe),
sans changer le format.

**Conçu, non mesurable ici.** x86-64 ; WebAssembly (P8b) ; l'évaluation sur la carte graphique (P6b).

### Banc conçu, non mesuré — `bench/prep-durable-plateforme/` (T-DOC-8)

| | |
|---|---|
| **Demandé par** | `scene.md` §3.21 et §12 (ligne « durabilité par plateforme ») ; `commandes.md` §3.4.1 (le mécanisme commun) ; `reglages.md` §3.19 y renvoie ; étude `etude-p1-commandes-reglages-scene.md` §6, banc 5. `P1-lots.md` §1.8 le range sous `reglages.md` (« demande de l'autre architecte ») : sa fiche est ici, où le design le décrit |
| **Informe** | aucun lot : **conçu, non mesuré** tant qu'aucune machine Linux ou Windows n'existe ; le jour où il tourne, le défaut de `persist.sync` sur ces systèmes |
| **Sortie, le jour où il tourne** | `bench/resultats/P<n>/prep-durable-plateforme-<système>.json`, avec la machine, le système de fichiers et le type de disque |

**Question tranchée.** Sous Linux et sous Windows, que coûte une écriture sans perte — fichiers
rendus durables, renommés, dossier synchronisé là où le système le demande — et `persist.sync = full`
tient-il **200 ms pour 16 fichiers de 1 Mio**, comme sur macOS (77 ms mesurées, cité par le design) ?

**Variantes** (bibliothèque standard ; aucun `unsafe` dans le banc) : Linux, (i) `File::sync_all`
(`fsync`) de chaque fichier puis du dossier ; (ii) `File::sync_data` de chaque fichier puis le dossier ;
(iii) aucune synchronisation (témoin). Windows : `File::sync_all` (vidage des tampons du fichier) puis
renommage avec remplacement par la bibliothèque standard, sans écriture directe sur le disque (design,
§3.21) ; aucune synchronisation (témoin). Charges de Q-SC6 : N ∈ {1, 16, 256} fichiers de {64 Kio,
1 Mio} ; durée totale, médiane et p95.

**Règle de décision, écrite avant la mesure** (`scene.md` §3.21, étude) : `persist.sync = full`
partout, sauf si une plateforme dépasse 200 ms pour 16 fichiers de 1 Mio ; le dépassement est publié.
**Question ouverte n° 2** : sur une plateforme qui dépasse, quel défaut prend la place de `full` (sous
macOS, la règle 6 avait `once` en réserve ; sous Linux et Windows, le design ne dit rien) ?

**Conçu, non mesurable ici.** Tout le banc. Il s'écrit maintenant (DEC-142, DEC-148) et ne produit
aucun chiffre sur la machine de mesure. Les téléphones (le dossier de l'application) et les consoles
(l'interface de sauvegarde du constructeur, P7) ne sont pas dans ce banc.

### Banc partagé avec `ecs.md` — `bench/prep-grande-maquette/`

Sa fiche est dans `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/010-bancs-preparatoires-ecs.md` (« `bench/prep-grande-maquette/` ») ; ce
design en lit la projection partielle (`load = "deferred"`, §3.20) et la règle `[à mesurer]` de §12.

### Questions ouvertes de la seconde passe (`scene.md`)

1. **`prep-pistes`** : quelle règle pour le coût des ticks face aux secondes flottantes (lecture
   proposée ci-dessus) ? Et les secondes flottantes du témoin : `f32`, `f64`, ou les deux (la fiche
   mesure les deux) ?
2. **`prep-durable-plateforme`** : quel défaut sur une plateforme qui dépasse 200 ms ?
3. **`prep-scene-fusion`** : le témoin S4, ajouté par la fiche, convient-il à l'architecte ?

## Préparation à la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs sans attendre leurs mesures (DEC-223). Aucun nouveau banc n'est
lancé avant la validation : `prep-pistes`, en cours, finit ; `prep-scene-fusion` (pas écrit, il
demande Mergiraf) et `prep-grande-maquette` se mesurent après. **Aucun lot de `scene.md` n'attend
plus ces bancs** : `scene-L1` code le format des pistes, `scene-L10` la fusion. Le détail — défaut,
banc et règle de chaque point — est dans `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §13, « À trancher par la mesure »
(TM-S1, TM-S2 pour la fusion ; TM-S3 à TM-S9 pour les pistes ; TM-S10, TM-S11).

**`prep-scene-fusion`** : sa partie `git merge-file` et Mergiraf se mesure après la validation, et non
plus « avant la porte » ; le téléchargement de Mergiraf était la question B de `scene.md` §13,
**tranchée en (a) par DEC-224** : Mergiraf s'installe au lancement de `prep-scene-fusion`, après la
validation, dans un dossier temporaire effacé à la fin (DEC-131) ; la cible WebAssembly et `wasmtime`
à l'ouverture de P8b. La règle
de notre pilote ne change pas (0 conflit sur S1, 0 fusion fausse sur S1 à S4).

**Réponses de l'architecte aux cinq questions de `bench/prep-pistes/README.md`** :

1. **La forme qui prépare la conversion** (une fois par cadence et par image) : c'est le défaut que
   `scene.md` laisse à l'évaluateur de P6b et P6e. Le banc peut l'ajouter tout de suite comme forme
   (a′) si l'agent qui conduit l'accepte avant sa mesure ; sinon elle se mesure au banc du design du
   séquenceur. Règle : la plus rapide au-delà du bruit entre (a′) et (a) ; dans le bruit, (a′) reste.
2. **`mixed`** : lu dans la règle de coût, comme les quatre autres genres.
3. **Les clés sur une autre image** : pour les ticks, les deux définitions doivent donner 0 ; pour les
   secondes flottantes (publiées sans règle), le design lit la définition calculée en flottant,
   l'exacte publiée à côté.
4. **Le formateur de l'aller-retour** : `ryu` pour les `f32`, `zmij` pour les `f64` (DEC-221), comme
   le banc le fait ; la ligne de cette fiche qui disait `zmij` seul est corrigée.
5. **La carte graphique** : ticks `i64` là où l'appareil a les entiers de 64 bits dans ses shaders,
   capacité lue sur l'appareil au démarrage, jamais supposée (DEC-148) ;
   ailleurs, ticks ramenés sur le processeur à un décalage de 32 bits depuis le début de la séquence,
   la forme que la partie conçue mesurera à P6b ; une courbe trop longue pour ce décalage s'évalue sur
   le processeur.

**Les choix que le banc a faits faute de texte** (cadence des images 120, séquence de 60 s, aller-retour
sur 60 s, 1 h et 24 h, 4 pas de Newton pour `bezier`, pentes `hermite` en valeur par seconde, plages
des nombres tirés en constantes nommées) sont acceptés : ce sont des données de banc, écrites dans le
résultat. Le design fixe désormais ce qui touche au format (pentes en valeur par seconde, poignées en
part de l'intervalle et écart de valeur, courbe en sous-table `[object.track.curve]`, `scene.md`
§3.20). Les parties bloquées (carte graphique avant P2, WebAssembly faute de la cible et du lanceur)
le restent, et le disent (DEC-142).
