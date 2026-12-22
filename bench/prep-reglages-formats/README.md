# Banc — prep-reglages-formats

Banc préparatoire de P1 (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la
porte »), demandé par l'architecte de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` le 2026-11-17
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, qui fait foi). Il compare des formats de
fichier et leurs bibliothèques tierces pour les **fichiers de réglages** ; il ne contient
aucune logique du moteur et n'entre dans aucune crate.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré ; les choix marqués `[à mesurer : banc préparatoire prep-reglages-formats]` dans `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (§3.11, §8, §10) |
| **Chantier d'introduction** | P1 |
| **Commande** | depuis la racine du dépôt : `cargo run --locked --manifest-path bench/prep-reglages-formats/Cargo.toml --target-dir target/bench/prep-reglages-formats --` ; sur une machine qui travaille à côté (DEC-103), voir « Mesurer tout de suite sur une machine chargée » |
| **Sortie** | `bench/resultats/P1/prep-reglages-formats.json` ; sorties brutes (logs des builds, un JSON par lancement du programme mesuré, les relevés de F7) dans `bench/resultats/brut/prep-reglages-formats/<date>/`, ignoré par git |
| **Durée** | mesurée sur `4979a19`, la machine pas au repos : 1 034 s de lancement (`seconds.run`, environ 17 min), plus 462 s de builds, de pause et d'attente (`seconds.build_cooldown_and_wait`), soit environ 25 min ; voir « Durée » |

**Résultats : mesurés le 2026-11-18 sur le commit `4979a19`**
(`bench/resultats/P1/prep-reglages-formats.json`), **la machine pas au repos** : le résultat
dit `"machine_at_rest": false`, la charge des autres programmes à 481 % à la fin du lancement
pour une limite de 400 %. La mesure a été faite quand même (DEC-103) ; un écart qui reste dans
la dispersion ne tranche donc rien (`docs/regles/05-criteres-chiffres.md`, règles de mesure,
point 4, « Conditions » ; la règle « dans le bruit » de ce banc est dans « Protocole »).

**Puis le banc a été corrigé** par la relecture du 2026-11-17 et ses suites, en cinq points :

1. C4 porte des commentaires de fin de ligne, et les contrôles de F4 vérifient que la forme
   gardée les garde, sur une valeur commentée et sur une valeur sans commentaire de chaque
   genre ;
2. la fiche dit ce que RON fait de `abc` sans guillemets (une unité que le parcours refuse) ;
3. une propriété de F7 lue sur aucune faute est fausse, jamais vraie par défaut ;
4. le build `kdl-span` est lint et testé par les contrôles (`work-kdl-span/`) ;
5. le dossier de travail est résolu comme le système le résoudra, et contrôlé hors du dépôt
   (garde commun de `bench/shared`).

**Sont à remesurer F4 et la taille de C4** : les temps et les contrôles publiés de F4
(`edit_checks`), et la taille de C4 dans chaque format (`loads`, entrée `edit`, octets par
format), viennent du fichier C4 d'avant, sans commentaires de fin de ligne. Les passes
chronométrées de F1 à F3 et le relevé de F7 ne changent pas. La structure de la charge, elle,
gagne un champ : chaque `Item` porte `trailing: Option<String>` (`work/src/data.rs`), y compris
les items que F3 écrit. **La remesure relance donc le banc entier et remplace le fichier de
résultat entier**, sans garder aucun chiffre d'avant. Hors ce résultat, les tailles d'essai de
la base commune de F6 (voir « F6 : la base commune ») ne sont pas des mesures. Le chemin
brut du dossier temporaire que ce résultat gardait (`/var/folders/…/T/`, dans
`bench_settings.scratch`, d'avant le masquage) y est écrit `<temp>/` depuis le 2026-11-19 :
c'est la valeur qu'aurait écrite le masquage commun de `bench/shared` (`hide_personal`, par
lequel passent aujourd'hui ce champ et tout le résultat ; il garde la barre finale),
remplacée à la main dans le résultat versé. Aucun autre champ n'a changé. Une remesure
changera ce champ (voir « Fichiers », dans « Protocole »).

Le lot de la passe de cohérence du 2026-11-19 ne change aucun code mesuré : la règle du bruit
passe par celle de `bench/shared` (la même règle), et seul le texte de `noise_rule` change dans
un résultat à venir. Relus avec elle, sans remesure, les verdicts des 51 comparaisons versées
(dont 3 reprises dans `rules.rule_3_toml_edit_against_toml_in_f1`) sont les mêmes.

## La question tranchée

Le design `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` lit et écrit ses fichiers en **TOML 1.1 par `toml_edit`** : un arbre
qui garde la position de chaque valeur (pour que le lecteur de valeurs nomme la ligne d'une
erreur), et qui réécrit un fichier sans perdre les commentaires, l'ordre ni la mise en forme
de l'auteur. Le banc dit, sur la machine de mesure, si ce choix tient les trois règles de
la demande, et chiffre l'écart avec les autres candidates :

1. le format des fichiers de l'auteur (projet, plateformes, profils) : `toml_edit`, `kdl` en
   repli (F1, F4, F7) ;
2. le fichier du joueur dans un jeu livré : `toml_edit`, ou JSON s'il pèse trop ou écrit trop
   lentement (F3, F6) ;
3. ce que coûte de lire par un arbre à positions plutôt que par `serde` (F1, `toml_edit`
   contre le témoin `toml`).

Il dit aussi ce que coûte chaque candidate au build (F5, défaut D14).

Il ne mesure pas notre lecteur de valeurs piloté par la réflexion (`ReflectReader`, du code
du moteur, mesuré après l'implémentation), ni rien d'autre du moteur : la résolution des
sources, l'écriture à la frontière de frame, la lecture dans un système et la bascule de
profil se mesurent sur le banc annoncé `bench/reglages` (design, §12). Il ne mesure pas
YAML (la demande l'écarte : `serde_yaml` et `serde_yml` sont déclarés obsolètes, et son
typage implicite est le défaut que le design évite, `AUT-F21`).

## Candidates

| Candidate | Version résolue | Options | Licence | Rôle |
|-----------|-----------------|---------|---------|------|
| `toml_edit` | 0.25.19+spec-1.1.0 | `default-features = false`, `parse`, `display` (**sans** `serde`) ; **et `toml_parser` avec son option `simd`** (donc `winnow/simd` et `memchr`), la chaîne réelle de `t3dd_settings` ; puis, pour information, sans `simd` | MIT OR Apache-2.0 | la candidate retenue par le design |
| `toml` | 1.2.1+spec-1.1.0 | `default-features = false`, `std`, `parse`, `serde`, `display` ; `toml_parser` avec `simd`, comme `toml_edit` (il tire le même) | MIT OR Apache-2.0 | témoin : la lecture par `serde` |
| `serde_json` | 1.0.154 | défaut | MIT OR Apache-2.0 | témoin : déjà lié par `t3dd_command` |
| `ron` | 0.12.3 | défaut | MIT OR Apache-2.0 | écartée sur le papier, mesurée pour chiffrer l'écart |
| `kdl` | 6.7.1 | `default-features = false`, puis avec `span` (un build à part, voir « Protocole ») | Apache-2.0 | candidate qui garde la forme et les positions |
| `serde` | 1.0.229 | celles que `ron` lui donne (`std`, `alloc`) ; plus déclarée par le banc | MIT OR Apache-2.0 | commune, tirée par `ron` (`toml` et `serde_json` tirent `serde_core`) ; aucun fichier n'en dérive rien (les témoins lisent dans des tables). La demande l'épingle avec `derive` pour figer la version de la chaîne : `Cargo.lock` le fait, et la version reste celle de la demande. Elle n'est plus nommée dans `work/Cargo.toml`, où rien ne l'employait ; `derive` n'est donc plus demandé, ce qui ne change rien de mesuré (`ron` tire `serde_derive` de lui-même) |

Versions épinglées (`=`) dans `work/Cargo.toml` et `minimal/Cargo.toml`, figées par leurs
`Cargo.lock`, sauf `serde`, qu'aucun des deux ne nomme : leurs `Cargo.lock` seuls la
figent. Chaînes tirées : `toml_parser` 1.1.5, `toml_writer` 1.2.0, `toml_datetime` 1.1.3,
`winnow` 1.0.5 (`toml_edit`, `toml`), et avec `simd` `memchr` 2.8.3 (Unlicense OR MIT ; déjà
tiré par `serde_json` seulement : le `winnow` de `kdl` est pris sans `simd`, donc sans
`memchr`) ; `winnow` 0.7.15 et `miette` 7.6.0 (`kdl`) ; `serde_core` 1.0.229. Les versions
communes sont celles de `prep-scene-formats` (comparées aux `Cargo.lock` de sa branche).
`tools/check.sh bench` passe `cargo deny check bans licenses sources` avec le `deny.toml` du
dépôt : `bans ok, licenses ok, sources ok`, avec l'avertissement attendu (deux versions de
`winnow`).

## La chaîne réelle : `toml_parser` avec `simd` (amendement de la demande, 2026-11-17)

La demande amendée fait mesurer **la chaîne que `t3dd_settings` liera** : `toml_edit` avec
l'option `simd` de `toml_parser` (donc `winnow/simd` et `memchr`), puisque `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` la prend
et que Cargo unit les options du `toml_parser` partagé. `work/` et `minimal/` ont une option
`simd` (`toml_parser/simd`, le paquet nommé pour cela seul), active par défaut pour les
contrôles de `bench/` ; le banc construit toujours avec `--no-default-features` et la nomme ou
non. **La mesure principale a `simd`** : le build `base` et le build `kdl-span` de F1 à F4,
les ensembles `toml_edit` et `toml` de F5, `serde_json` + `toml_edit` et `serde_json` + `toml`
de F6. C'est sur elle que se lisent les règles (F5 et F6 compris). **La variante sans `simd`**
est mesurée à côté et publiée **sans verdict** : un troisième build du programme mesuré
(`no-simd`, les mêmes candidates que `base` : celles qui ne tirent pas `toml_parser`, `kdl`,
`serde_json`, `ron`, y servent de témoin du bruit entre les deux builds), l'ensemble
`toml_edit-no-simd` de F5 et `serde_json+toml_edit-no-simd` de F6 ; `result.rules.
toml_edit_without_simd_no_verdict` en reprend les chiffres, sans les lire contre un seuil.
`kdl` n'est pas touché : il tire un autre `winnow` (0.7).

## Charges

Générées par le programme mesuré (`work/src/data.rs`) depuis une graine
(`T3DD_PREP_REGLAGES_FORMATS_SEED`, 20261117), une suite tirée par charge (SplitMix64).

- **Valeurs.** Un tiers d'entiers dans [-10⁶, 10⁶], un tiers de flottants k/1024 avec
  |k| ≤ 2²⁰ (exacts en binaire, écrits avec un point par `{:?}`, relus au bit près par toutes
  les candidates : un test le vérifie), un sixième de booléens, un sixième de textes de 1 à 32
  octets (lettres, chiffres, espace, `_`, `-`, `.` : rien à échapper) ; les genres mélangés.
  Clés pointées `domaine.groupe.nom_<i>`, uniques.
- **C1** (F1) : un fichier de 100, 1 000 et 10 000 clés
  (`T3DD_PREP_REGLAGES_FORMATS_FLAT_SIZES`), un commentaire avant une clé sur dix. **Deux
  écarts à la lettre de la demande** : (1) « fichier plat » : les clés sont sous la table
  `[values]`, après la ligne `format = "t3dd.settings.v1"`, comme le design écrit un fichier
  de réglages (§3.11) ; elles restent une par ligne, sans imbrication ; (2) « un commentaire
  toutes les dix lignes » : le commentaire vient avant une clé sur dix, soit, en TOML, une
  ligne de commentaire sur onze lignes de clés et de commentaires (le décompte suit les
  réglages, le même dans chaque format, pas les lignes, que chaque format compte autrement).
- **C2** (F2) : 50 profils de 200 clés (`…_PROFILES`, `…_PROFILE_KEYS`), dans des tables
  `[profiles.<sélecteur>.<nom>]`, cinq sélecteurs (`platform`, `quality`, `device`,
  `network`, `accessibility`) pris à tour de rôle ; chaque profil commence par `extends`
  (le profil précédent du même sélecteur, `base` pour le premier) ; un commentaire toutes les
  dix clés.
- **C3** (F3, F5, F6) : le fichier du joueur, `[meta]` (deux clés), `[values]` de 200 clés
  (`…_USER_KEYS`), `[select]` (trois clés) ; sans commentaire (c'est le moteur qui l'écrit).
- **C4** (F4) : un fichier C1 de 1 000 clés (`…_EDIT_KEYS`), où une clé change. **Un écart à
  la lettre de la demande** : C4 porte en plus un commentaire **en fin de ligne**, après la
  valeur, sur la première valeur de chaque genre et sur une clé sur dix (`TRAILING_COMMENT_EVERY`,
  à partir de la sixième), jamais sur la deuxième valeur d'un genre, soit de 96 à 104
  commentaires de fin de ligne à 1 000 clés (`work/src/data.rs`, `edit_file`) : chaque genre a
  ainsi une valeur commentée et une sans, que les contrôles de F4 exigent toutes deux ; en TOML `# …`, en KDL et en RON `// …`, en JSON aucun. C'est la décoration qu'un auteur laisse après une
  valeur, et que F4 doit garder ; sans eux, la forme « décor gardé » de `toml_edit` et
  l'affectation simple écrivaient les mêmes octets, et la propriété n'était jamais exercée. Les
  valeurs sont celles du fichier C1 de même graine et de même nom : les commentaires sont posés
  après les tirages. C1, C2 et C3 n'en ont pas.

Le **même contenu** est écrit dans les quatre formats :

- **TOML** : `"clé.pointée" = valeur`, une par ligne, en-têtes de table ; commentaires `#`.
- **KDL 2** : un nœud par clé, sa valeur pour seul argument (`"clé.pointée" 42`), un nœud
  avec enfants par table, booléens `#true` ; commentaires `//`.
- **JSON** : des objets imbriqués, une valeur par ligne. **JSON n'a pas de commentaires** :
  ceux de la charge n'y sont pas écrits (une perte du format, pas du banc ; les tailles en
  octets de chaque format sont dans le résultat).
- **RON** : des tables (`{ "clé": valeur, }`) imbriquées ; commentaires `//`.

Les bornes des tirages sont des constantes nommées en tête de `work/src/data.rs` : elles
décrivent la charge, pas le comportement du banc, et sont figées par le commit.

## Équité : le même récepteur pour toutes

Chaque lecture fait le même travail (`work/src/tally.rs`) : chaque valeur est passée, par un
appel indirect (`&mut dyn Sink`, caché derrière `std::hint::black_box`), à un **lecteur strict
d'essai** qui reçoit la valeur **typée par le format** (entier, flottant, booléen, texte :
aucune conversion), l'empreinte de son chemin de clés et, quand la candidate l'a, sa
position (ligne et colonne, la colonne en octets). Il somme une empreinte de chaque valeur
(genre et bits compris) et les positions ; ce sont des sommes, que l'ordre des valeurs ne
change pas (les témoins lisent dans des tables triées, les arbres gardent l'ordre du
fichier). Le générateur calcule les sommes attendues, positions comprises pour TOML et KDL ;
**chaque passe chronométrée compare la sienne et arrête le banc si elle diffère**. Le banc ne
contient pas notre lecteur de valeurs : il mesure l'analyse et le parcours, seuls.

- `toml_edit` : `toml_edit::Document::parse(&str)` (le document qui garde les positions ;
  `DocumentMut` les perd), puis un parcours de l'arbre ; la position de chaque valeur vient de
  son `span()`, changée en ligne et colonne par une table des débuts de ligne construite à
  chaque passe et une recherche dichotomique. Ce coût est compté, contre `toml_edit`.
- `kdl` : `KdlDocument::parse_v2`, puis un parcours des nœuds ; avec `span`, la position de
  chaque argument par `KdlEntry::span()`, changée de la même façon ; sans `span`, aucune
  position.
- `toml` (témoin) : `toml::from_str::<toml::Table>` (une table triée), puis un parcours.
- `serde_json` (témoin) : `serde_json::from_str::<Map<String, Value>>`, puis un parcours ; un
  nombre écrit sans point ni exposant est un entier.
- `ron` : `ron::from_str::<BTreeMap<String, ron::Value>>`, puis un parcours ; tout entier de
  `ron::Number` est pris en `i64`, tout flottant en `f64` (exact : les valeurs tiennent en
  `f32`).

Le contrôle de conformité refuse le suffixe `_unchecked` et lit `&'static mut` comme un
`static mut` : le banc n'a eu besoin ni de l'un ni de l'autre ; aucune forme n'en est
désavantagée.

## Ce que le banc mesure, mesure par mesure

| Id | Ce que le banc fait | Écart à la demande |
|----|---------------------|--------------------|
| **F1** | lecture de C1 à chaque taille, par les cinq lectures ci-dessus (`kdl` sans `span` dans le build `base`, avec `span` dans le build `kdl-span` ; les cinq encore dans le build `no-simd`, pour information), temps par passe et par valeur | `kdl` mesuré aussi sans `span` (la demande nomme les deux options) |
| **F2** | lecture de C2 par les mêmes lectures : un parcours de toutes les tables de profils, chaque valeur avec le chemin `profiles.<sélecteur>.<nom>.<clé>` | aucun |
| **F3** | écriture complète de C3 depuis la table (les items de la charge) : chaque candidate construit **son** document (`DocumentMut` et ses tables pour `toml_edit` ; `toml::Table` puis `toml::to_string` ; `serde_json::Map` puis `to_string_pretty` ; `ron::Value` puis `to_string_pretty` ; `KdlDocument` de nœuds, mis en forme par `autoformat`, sans quoi `kdl` écrit sans indentation) puis le texte. Chaque texte est relu une fois, hors mesure, par la lecture de la même candidate, et doit redonner la table ; chaque passe vérifie sa longueur. Les huit premières lignes de chaque texte sont dans le résultat (`written`) | C3 a 200 clés dans `[values]` (la demande dit « 200 clés »), plus sa table `[meta]` (2 clés), sa table `[select]` (3 clés) et sa clé `format` : 206 clés écrites en tout (`work/src/data.rs`, `user`) |
| **F4** | sur C4, `toml_edit` contre `kdl` : **depuis le texte** (analyse, changement, écriture) et **sur un document gardé** entre les passes (changement, écriture) ; un entier change d'une valeur à l'autre à chaque passe, chaque passe vérifie la longueur écrite. `toml_edit` : la valeur remplacée, sa décoration (espaces, commentaire de fin de ligne) prise à l'ancienne valeur (`mem::take`, sans copie) et gardée ; `kdl` : la valeur remplacée et le texte que `kdl` garde pour elle (`value_repr`) réécrit à sa place (sans nouvelle chaîne), un texte entre guillemets gardé entre guillemets (`\` et `"` échappés) — l'affichage de `kdl` écrirait sinon `abcx` pour `"abc"` changé, une forme que l'auteur n'a pas écrite, quand `toml_edit` garde les guillemets. La clé changée des passes chronométrées est le premier entier de C4, qui porte un commentaire de fin de ligne : les deux candidates éditent la même clé. **Contrôle, hors mesure**, pour un entier, un flottant, un booléen et un texte, chacun deux fois — la première valeur du genre, qui porte un commentaire de fin de ligne, et la première qui n'en porte pas — : lignes changées (attendu : une, sans ligne ajoutée ni retirée), cette ligne est-elle l'ancienne avec la nouvelle valeur écrite à la place de l'ancienne, dans la forme du fichier, le commentaire de fin de ligne gardé après elle (`value_written_in_place`), le commentaire de fin de ligne est-il encore au bout de la ligne (`trailing_comment_kept`, `null` sans commentaire), et le texte écrit relu redonne le fichier avec cette seule valeur changée. Un genre sans valeur commentée, ou sans valeur qui ne l'est pas, arrête le banc : l'un des deux cas ne serait pas contrôlé. Deux façons naïves sont relevées sans être chronométrées : `doc[table][clé] = value(v)` pour `toml_edit`, qui perd la décoration de l'ancienne valeur, donc le commentaire de fin de ligne (`trailing_comment_kept` faux, un test le tient), `set_value` seul pour `kdl` (qui garde l'ancien texte et ne change donc rien au fichier) | les deux formes chronométrées ; la demande ne dit pas si l'analyse est comptée ; C4 a des commentaires de fin de ligne (voir « Charges ») |
| **F5** | build `dev` à froid et incrémental du programme minimal (`minimal/`, sans son option `common-std`), lu C3, par ensemble de candidates : aucune, `serde_json`, `toml_edit` (avec `simd`), `toml_edit` sans `simd` (pour information), `toml` (avec `simd`), `ron`, `kdl`, `kdl` avec `span`. À froid : un dossier de build vide (les sources des dépendances déjà dans le cache de Cargo, jamais téléchargées : `--frozen`). Incrémental : juste après, la ligne `MARK` du fichier de la candidate changée, puis `cargo build`. Temps du processus `cargo build` entier. Chaque build est contrôlé par ses lignes `Compiling` : le froid compile le programme, l'incrémental ne compile que lui. Le niveau de CPU effectif (`apple-m1`, lu dans le `.cargo/config.toml` de la racine pour l'hôte ; `null` sur un hôte qu'il ne nomme pas) est écrit dans le résultat (`f5_build_times.cpu`) | aucun ; « aucune candidate » ajouté pour situer le coût du programme seul |
| **F6** | taille du programme minimal en `release`, construit **deux fois** par ensemble, avec et sans la **base commune de la bibliothèque standard** (voir plus bas) : `serde_json` seul, `serde_json` + `toml_edit` (avec `simd`), `serde_json` + `kdl` (les trois de la demande), puis, pour information, `serde_json` + `toml_edit` sans `simd`, + `kdl` avec `span`, + `toml` (avec `simd`), + `ron`, et aucune. Les seize builds se font dans **un seul dossier de build** (les dépendances communes ne se compilent qu'une fois) ; la taille est lue juste après chaque build. Le programme lit et écrit C3 avec chaque candidate liée (`serde_json` toujours : le jeu le lie de toute façon), et le banc le lance une fois pour vérifier qu'il tourne. Publiés, pour chaque build : la taille du fichier, la taille de ses sections (`size -m`, segment par segment, au octet près), et ce que l'une et l'autre ajoutent à `serde_json` seul, sur la même base ; le niveau de CPU effectif (`f6_sizes.cpu`, `apple-m1` pour l'hôte que le `.cargo/config.toml` de la racine nomme, `null` sinon) | une taille ne varie pas d'un build à l'autre : un build par ensemble et par base, pas 30 ; **la règle 2 lit le chiffre sans la base commune**, à la lettre de la demande ; le chiffre sur la base commune est publié à côté, sans verdict (voir plus bas) |
| **F7** | relevé, pas un chiffre (`work/src/faults.rs`) : un petit fichier de quatre réglages (un entier, un flottant, un booléen, un texte), dans chaque format, et six fautes : clé en double ; `abc` **sans guillemets** pour un entier ; `"abc"` pour un entier ; `2.7` pour un entier ; `"On"` pour un booléen ; guillemet non fermé. Pour une erreur de syntaxe : le message, la ligne et la colonne que la candidate donne, et si c'est la ligne de la faute. Pour un fichier lu : le genre que la candidate donne à la valeur fautive (un lecteur strict refuse alors), sa position quand elle en a une, si c'est la ligne de la faute, et si une clé en double a été gardée en silence. Un fichier lu dont le parcours refuse une valeur (une unité, un nul) est noté `walk_refused`. Le message d'une erreur de `kdl` réunit, pour chaque diagnostic, son message, son étiquette et son aide. Une position de `serde_json` en colonne 0 (après un saut de ligne lu, il désigne le début de la ligne suivante) est ramenée au saut de ligne lui-même : la ligne d'avant, la colonne qui suit son dernier octet ; le message garde la position brute | `abc` pris sous ses deux formes : sans guillemets, c'est une erreur de syntaxe en TOML et en JSON ; RON le lit sans erreur, comme une unité (`Unit`, un identifiant nu), et le parcours la refuse (`walk_refused` : `unexpected Unit`), ni erreur de syntaxe ni erreur de genre ; KDL 2 le lit comme un texte valide, de genre « texte » (un test le tient : `work/src/faults.rs`, `abc_unquoted_is_read_by_each_format_as_recorded`) |

### F6 : la base commune de la bibliothèque standard (un chiffre d'information, sans verdict)

La demande compare le programme avec `serde_json` et `toml_edit` au programme avec
`serde_json` **seul**. Or `toml_edit` fait entrer trois morceaux de la bibliothèque standard
que `serde_json` n'emploie jamais : l'écriture d'un flottant en texte (`Display` de `f64`, par
`toml_writer`), la lecture d'un flottant (`str::parse`), et une table de hachage à graine
aléatoire (celle d'`IndexMap`) ; `serde_json` a son propre écrivain de flottants (`zmij`), son
propre lecteur et des `BTreeMap`. Vus à l'essai à blanc (pas une mesure : le sixième essai,
en Rust 1.100.0, sur le commit `284034a`, l'arbre propre, lancé depuis la racine par
`cargo run --manifest-path bench/prep-reglages-formats/Cargo.toml --target-dir
target/bench/prep-reglages-formats -- --trial --output <fichier>`), ces morceaux pèsent
49 712 o dans le fichier du programme avec `serde_json` seul (39 753 o de sections) ; avec eux
dans la base, ce que `toml_edit` ajoute baisse de 37 133 o en taille des sections, et de
33 200 o en taille du fichier (deux pages de 16 Kio, plus 432 o de la fin du fichier). En
1.99.1, le cinquième essai (commit `5e65120`) donnait 33 200 o, 38 699 o, 35 293 o et
16 672 o : la toolchain change ces tailles, la mesure les reprendra. Sans la
base, ils sont comptés contre `toml_edit` alors qu'un jeu qui lit des réglages, ou fait quoi
que ce soit avec des flottants et des tables, les a déjà : un jeu livré n'est pas `serde_json`
seul.

Le programme minimal a donc une option `common-std` : avant les candidates, il lit un flottant
depuis le texte du fichier de l'utilisateur, l'écrit en texte, et compte les mots du fichier
dans une `HashMap` à graine aléatoire, le tout écrit sur la sortie (rien que l'optimiseur
retire). F6 construit chaque ensemble avec et sans elle, « aucune » compris, et publie les deux
chiffres (`with_common_std`, `without_common_std`). **La règle 2 lit le chiffre sans la base
commune**, à la lettre de la demande (« par rapport à `serde_json` seul ») : c'est la décision
du mainteneur (2026-11-17), le verdict est dans
`rules.rule_2_user_file_of_a_shipped_game.f6_judged_without_common_std` (`within_budget`).
Le chiffre sur la base commune est publié à côté, **sans verdict**, comme la variante sans
`simd` (`rules.rule_2_user_file_of_a_shipped_game.f6_with_common_std_no_verdict`) ; il existe
parce qu'un jeu contient déjà ces morceaux de la bibliothèque standard. Le verdict ne le lit
pas : s'il faut le lire, c'est à l'auteur de la demande d'amender la règle 2. Le rapport
reprend les deux chiffres. F5 se construit sans cette option.

**La finesse de la lecture.** La taille du fichier (`bytes`, ce que la demande nomme) avance,
pour son code et ses données, par pages de 16 Kio : l'éditeur de liens d'Apple aligne chaque
segment sur une page, et seule la fin du fichier (`__LINKEDIT` : tables de liens et signature)
varie à l'octet. Un écart de quelques Kio dans le code peut donc la faire bouger de 0 ou de
16 Kio ; près du seuil de 150 Kio, c'est de l'ordre de l'écart lu. La taille des sections
(`section_bytes`, la somme des sections de chaque segment, sans celles remplies de zéros, qui
ne prennent pas de place dans le fichier) est
exacte à l'octet ; elle est publiée à côté. La règle garde la taille du fichier, comme la
demande.

## Règles de décision, recopiées de la demande

La demande (amendée le 2026-11-17) les lit **sur la chaîne avec `simd`** ; la variante sans
`simd` est publiée sans verdict (voir « La chaîne réelle »).

1. Format des fichiers écrits par l'auteur (projet, plateformes, profils) : **TOML par
   `toml_edit`**, sauf si F4 montre que `toml_edit` touche plus d'une ligne pour une clé
   changée, si F7 montre qu'il ne rend pas la position d'une valeur, ou si F1 dépasse le
   budget à 1 000 clés ; alors KDL si `kdl` tient F1, F4 et F7 ; sinon le design est amendé.
2. Fichier utilisateur du jeu livré : TOML par `toml_edit` si F6 ajoute **≤ 150 Kio** à
   l'exécutable par rapport à `serde_json` seul et si F3 tient en ≤ 1 ms pour 200 clés ;
   sinon JSON, lu par un analyseur qui garde les positions (à choisir alors), avec le même
   lecteur de valeurs et les mêmes contrôles.
3. L'écart entre `toml_edit` et le témoin `toml` en F1 est publié : il dit ce que coûte
   de lire par un arbre à positions plutôt que par `serde` ; il ne change pas le choix
   tant que le budget de F1 tient.
4. Un écart dans le bruit du banc ne départage rien : on garde la candidate déjà la plus
   capable (critère 1 de DEC-102).

Budget de F1 dans le design : 1 000 clés ≤ 2 ms, 10 000 ≤ 20 ms, hors de toute frame.

Le banc **ne tranche pas** : il calcule, dans `result.rules`, ce que chaque règle lit — pour
`toml_edit` (build `base`) et pour `kdl` avec `span` (build `kdl-span`) : les médianes et
p95 de F1 à 1 000 et 10 000 clés face au budget ; F4 (une ligne changée, la nouvelle valeur
écrite à la place de l'ancienne dans la forme du fichier, et relue, pour chaque genre ; le
commentaire de fin de ligne gardé, pour chaque genre, `trailing_comment_kept_for_every_kind`,
faux si un genre n'a été contrôlé que sur une valeur sans commentaire) ; F7
(erreurs de syntaxe sur leur ligne, genre distingué pour chaque valeur fautive lue — la clé en
double à part, ses valeurs ont le bon genre —, position de chaque valeur fautive sur sa ligne,
doublons gardés en silence ; chaque propriété lue sur aucune faute est **fausse**, jamais vraie
par défaut : un relevé absent, ou une candidate renommée, ne passe pas pour tenu, comme pour
F4) ; pour la règle 2, les octets ajoutés par `toml_edit` (F6, sans la
base commune, avec leur verdict, et la taille des sections ; sur la base commune à côté, sans
verdict) et la médiane de F3 face à 1 ms, avec le nombre de clés du fichier (le verdict est
`null` s'il ne vaut pas 200, le nombre de la demande) ; pour la règle 3, les comparaisons
`toml_edit` contre `toml` en F1 ; enfin, sans verdict, les mêmes chiffres de `toml_edit`
sans `simd` (F1 et F3 du build `no-simd`, F6 de `serde_json+toml_edit-no-simd`,
`toml_edit_without_simd_no_verdict`).
Les budgets y sont écrits tels que la demande les donne :
ce ne sont pas des réglages du banc. L'architecte lit ces chiffres avec la règle de bruit.

## Protocole

- **Où vit le banc.** Quatre projets Cargo autonomes, chacun avec sa table `[workspace]`, hors
  du workspace du moteur :
  - `bench/prep-reglages-formats/` : la commande ; elle ne dépend que de `bench/shared/` et de
    `serde_json`, porte tous les réglages et leurs défauts, fait les statistiques ;
  - `work/` : le programme mesuré (F1 à F4, F7) et les candidates ;
  - `work-kdl-span/` : **pour les contrôles seulement**, jamais construit par le banc — un
    manifeste des mêmes sources (`../work/src`), avec les dépendances, les options et les lints
    de `work/`, mais l'option `kdl-span` en plus par défaut, et le même `Cargo.lock` au nom du
    paquet près. `tools/check.sh bench` construit chaque manifeste de `bench/` avec ses options
    par défaut : sans lui, le code du build `kdl-span` (les positions de `kdl`, la liste de
    candidates de ce build) n'était ni lint ni testé par aucun contrôle, et une casse ne se
    serait vue qu'au lancement. Un test de la commande tient les deux manifestes et leurs
    `Cargo.lock` ensemble, et les options par défaut de `work/` et de `work-kdl-span/` à celles
    des builds `base` et `kdl-span` ; le build `no-simd` ne compile aucun élément de plus que
    `base` (aucune source ne met un élément sous l'option `simd`, le test le vérifie aussi) ;
  - `minimal/` : le programme minimal de F5 et F6, une option par candidate, plus
    `common-std` (la base commune de F6) ; par défaut toutes (pour que `tools/check.sh bench`
    en voie tout le code), le banc le construit avec `--no-default-features` et les options
    d'un ensemble.
  La partie « machine » (verrou, refus, pause, attente, conditions, JSON) est celle de
  `bench/shared/`, inchangée ; le dossier de travail en vient aussi désormais : son choix,
  son contrôle hors du dépôt et le dossier de lancement avec son nettoyage
  (`bench_folder`, `RunFolder` : voir sa fiche, « Le dossier de travail hors
  du dépôt »). Chaque projet porte les lints du workspace
  (`unsafe_code = "forbid"`) ; son `Cargo.lock` est committé.
- **Build du programme mesuré.** Profil `release` du moteur redit dans `work/Cargo.toml`, ses
  clés redites à chaque build par `--config` (toutes, `strip = "symbols"` compris : F6 lit
  une taille, que `strip` change), comme `prep-maths` ; niveau
  `apple-m2` par `--config 'target."<hôte>".rustflags=[…"target-cpu=apple-m2"]'` (l'hôte lu sur la machine par le compilateur, `aarch64-apple-darwin` sur celle de la mesure, jamais écrit dans le banc ; un niveau que le compilateur ne connaît pas est refusé, `CpuLevel::named`),
  jamais `RUSTFLAGS`. Sans instrumentation (DEC-094). **Trois builds**, chacun dans son dossier
  (`target/bench/prep-reglages-formats-work/<build>`), tous avec `--no-default-features` :
  `base` (`simd`), `kdl-span` (`simd`, `kdl-span` : l'option `span` de `kdl` change ses types
  et s'unifie dans un build : il n'y a pas de `kdl` sans positions dans le second) et
  `no-simd` (aucune option, pour information). Le build `kdl-span` chronomètre `toml_edit` à
  côté de `kdl`, pour que les deux se comparent dans un même processus ; les témoins ne
  tournent que dans `base` et `no-simd`. Chaque build dit pour quoi il a été compilé
  (`--describe` : option `span`, option `simd` du `toml_parser`, extensions du niveau `apple-m2`,
  aucune assertion de débogage ; le programme lit sa ligne comme tout programme mesuré, par
  `TimedLaunch` de `bench/shared/` : `--part loads|measure|faults`, `--params`, `--folder`,
  `--output`, un mot inconnu ou donné deux fois refusé, et écrit `loads` et `measure` dans la
  forme commune `compiled`, `params`, `result`, dont la commande lit `result` : le résultat du
  banc garde ses champs), et la commande le vérifie : le contrôle commun par niveau de processeur (`CpuLevel::check_release_described` de `bench/shared/`) : chaque extension que le programme décrit, active exactement quand le compilateur l'active à ce niveau sur cette machine, lue et jamais supposée (DEC-148), un niveau qui demanderait une extension absente de la machine refusé avant tout build ; puis ses options.
- **Build du programme minimal (F5, F6).** Dans le dossier de travail, hors du dépôt : la
  commande y copie `minimal/` avec le `rust-toolchain.toml` et le `.cargo/config.toml` de la
  racine, pour qu'il se construise comme le moteur (toolchain 1.100.0, DEC-118 ; la demande
  dit encore 1.99.1, l. 14 : un écart à la demande ; niveau plancher
  `apple-m1` du fichier de la racine) ; elle vérifie que `rustc -vV` y est celui du dépôt.
  Profils de la racine redits dans `minimal/Cargo.toml` : `[profile.dev]` (`opt-level = 1`,
  `debug = "line-tables-only"`, `incremental = true`), `[profile.dev.package."*"]`
  (`opt-level = 3`, `debug = false`) — le profil que C-1 mesure —, et `[profile.release]` ;
  leurs clés redites par `--config` à chaque build (`dev` pour F5, `release`, `strip`
  compris, pour F6). Le niveau effectif de F5 et F6 est donc `apple-m1`, pas l'`apple-m2` de
  F1 à F4 : le résultat l'écrit (`f5_build_times.cpu`, `f6_sizes.cpu`). Le plancher est
  celui de l'hôte lu par le compilateur : pour un hôte que ce fichier ne nomme pas, il n'y en
  a pas, le programme minimal se construit au niveau par défaut de sa cible, et ces deux
  champs valent `null`. Le banc, lui, ne tourne aujourd'hui que sur un Mac qui a les
  extensions du niveau `apple-m2` : il le demande avant tout build, et s'arrête là ailleurs
  (voir « Réglages », options de la commande). Les
  trois surcharges de la racine pour `cc`, `find-msvc-tools` et `shlex` ne sont pas reprises :
  aucun de ces paquets n'est dans le graphe, et Cargo avertit d'une surcharge qui ne trouve
  rien. Un test compare les profils redits à ceux du `Cargo.toml` de la racine et aux
  `--config`. Les dépendances sont récupérées une fois (`cargo fetch --locked`) avant toute
  mesure.
- **Environnement.** Les variables qui changeraient un build sont refusées avant tout
  build ; celles qui le situent sont relevées, triées par nom (les listes de `bench-runner`, les
  seules, que `xtask` prend aussi : `bench/shared/README.md`, « Les listes de variables, communes avec `xtask` »).
  Ce que cela ne couvre pas : un fichier de configuration de Cargo hors du dépôt (voir la
  fiche de `prep-maths`).
- **Fichiers.** La commande crée `t3dd-prep-reglages-formats/run-<pid>` dans le dossier de
  travail (`T3DD_PREP_REGLAGES_FORMATS_SCRATCH`, par défaut le dossier temporaire du système ;
  refusé s'il est dans le dépôt ou s'il y sera une fois ses dossiers manquants créés, et
  refusé s'il porte un `..` après un dossier qui n'existe pas encore, par le garde commun de
  `bench/shared` (`resolved`, `in_repository` : voir sa fiche, « Le dossier de travail hors du
  dépôt »). Le chemin contrôlé est celui du dossier du banc,
  `<dossier de travail>/t3dd-prep-reglages-formats`, celui qu'il crée : un lien de ce nom posé
  dans le dossier de travail ne mène pas dans le dépôt sans être vu ; le banc travaille dans ce
  chemin résolu, que le résultat écrit dans `bench_settings.scratch`. **Le sens de ce champ
  change** depuis `b450fb5` : c'est désormais le dossier du banc résolu (`src/main.rs`,
  `settings`), alors que le résultat publié sur `4979a19` y porte le dossier de travail
  donné), marqué par un fichier `.prep-reglages-formats-run` : la copie
  du programme minimal, ses dossiers de build, et C3 dans les quatre formats. Elle l'efface à
  la fin, quelle que soit la fin du programme (en erreur comprise), puis le dossier du banc
  et les dossiers que sa création a créés au-dessus de lui (un dossier de travail qui
  n'existait pas encore), tant qu'ils sont vides, **seulement si c'est le lancement qui les a
  créés** : un dossier du banc qui existait avant (un lien de ce nom vers un dossier, par
  exemple) reste (`RunFolder` de `bench/shared`) ; un dossier `run-*` laissé
  par un lancement tué est effacé au lancement suivant (`removed_left_runs`), **seulement
  s'il porte la marque** et seulement dans `t3dd-prep-reglages-formats` : rien d'autre du
  dossier de travail n'est touché, quel qu'il soit. Le programme mesuré n'écrit rien sur
  le disque pendant F1 à F4. Le dépôt ne reçoit que les builds sous `target/` et les JSON du
  dossier brut (ignorés par git), et le résultat.
- **Échantillons de F1 à F4.** Chaque cas est d'abord calibré : des lots de passes doublés
  jusqu'à ce qu'un lot dure `T3DD_PREP_REGLAGES_FORMATS_SAMPLE_MS` (20 ms) ; un échantillon
  fait alors au moins ce temps (une passe quand une passe dure plus). Puis des tours : à chaque
  tour, un échantillon de chaque cas, **dans un ordre tiré à nouveau**, chaque échantillon
  précédé d'une passe non chronométrée. Les `…_WARMUP_SAMPLES` (5) premiers tours de chaque
  lancement sont l'échauffement, non gardés. **30 échantillons gardés** par cas
  (`…_SAMPLES`, au moins 10 pour une mesure), répartis sur `…_RUNS` (3) lancements de chaque
  build, les trois builds à tour de rôle (`base`, `kdl-span`, `no-simd`, puis `kdl-span`,
  `no-simd`, `base`…) ; les conditions de la machine sont relevées après chaque lancement
  (`result.runs`).
- **Échantillons de F5.** `…_BUILD_WARMUP` (5) tours d'échauffement non gardés, puis
  `…_BUILD_SAMPLES` (30) tours gardés ; à chaque tour, chaque ensemble à froid puis en
  incrémental, les ensembles dans un ordre tiré à nouveau ; les conditions de la machine
  relevées après chaque tour (`f5_build_times.conditions_after_each_round`, la partie dure plus
  d'un quart d'heure).
- **Statistique.** Médiane, p95, quartiles (interpolés entre rangs voisins) et écart
  interquartile de tous les échantillons d'un cas, tous lancements ; jamais le meilleur essai.
  Chaque échantillon est publié.
- **Règle « dans le bruit »** (DEC-103, `docs/regles/05-criteres-chiffres.md`, règle 9) :
  celle de `bench/shared`, la seule (`bench_runner::noise_gap`, entre deux médianes) : un
  écart entre deux médianes ne se lit que s'il dépasse deux fois le plus grand des deux écarts
  interquartiles ; sinon le résultat dit `in the noise`. Le banc ne donne pas de pas
  d'horloge : un échantillon est un temps par passe, bien au-dessus du pas, et le cas « sous la
  résolution de l'horloge » ne se présente pas. Le texte de la règle (`result.noise_rule`) et
  le seuil publié (`noise_threshold_ns`) viennent de `bench/shared` (`noise_rule_text`,
  `noise_threshold`) : depuis le lot de nettoyage du 2026-11-19, le texte écrit est
  « DEC-103, the noise rule of bench_runner between two medians (noise_gap), no step of the
  clock given: a gap is read only past 2 times the larger interquartile range of the two;
  otherwise: in the noise » (avant : « the rule of bench_runner (DEC-103; noise_gap, between two
  medians, no clock step given): … ») ; le seuil est le même nombre, aucun verdict ne change.
  Les comparaisons (`result.comparisons`) se font **toujours dans un même
  build**, même mesure, même charge et même forme : chaque candidate contre `toml_edit`.
- **Machine.** Conditions relevées avant, après chaque lancement du programme mesuré, après
  chaque tour de F5, et à la fin. Mesure lancée même si la machine travaille à côté
  (DEC-103) : le résultat dit alors `"machine_at_rest": false` et pourquoi.
- **Relevés de la machine** : ceux de `bench/shared/` (sa fiche, « Les conditions
  relevées »), sans rien d'ajouté : alimentation sur secteur (`pmset -g batt`), mode
  d'énergie (`pmset -g`), état thermique (niveau de pression thermique), charge, compilateurs
  et autres bancs qui tournent.
- **Affichage** : sans objet (rien n'est affiché, aucune image n'est rendue).

## Réglages

Le banc ne fait tourner aucun code du moteur : aucun réglage du moteur ni niveau de rendu ne
s'applique. Ses propres réglages, variables d'environnement lues avant tout build ; un
réglage incompris arrête tout (sortie 2). Un essai (`--trial`) a des défauts plus petits,
donnés en second. Les valeurs effectives sont dans le résultat (`settings`, `bench_settings`).

| Variable | Défaut (mesure / essai) | Rôle |
|----------|-------------------------|------|
| `T3DD_PREP_REGLAGES_FORMATS_FLAT_SIZES` | `100,1000,10000` | clés des fichiers C1 (F1) ; le budget lit `flat-1000` et `flat-10000` |
| `T3DD_PREP_REGLAGES_FORMATS_PROFILES` | 50 | profils de C2 (F2) |
| `T3DD_PREP_REGLAGES_FORMATS_PROFILE_KEYS` | 200 | clés de chaque profil |
| `T3DD_PREP_REGLAGES_FORMATS_USER_KEYS` | 200 | clés de `[values]` de C3 (F3, F5, F6) ; au moins 6 ; le budget de F3 ne se lit qu'à 200 |
| `T3DD_PREP_REGLAGES_FORMATS_EDIT_KEYS` | 1000 | clés de C4 (F4) ; au moins 12 (`EDIT_KEYS_LEAST`), pour deux valeurs de chaque genre (un sixième sont des booléens) : une avec un commentaire de fin de ligne, une sans, que les contrôles de F4 exigent (un genre sans l'une ou l'autre arrête le banc) |
| `T3DD_PREP_REGLAGES_FORMATS_SAMPLES` | 30 / 3 | échantillons gardés par cas de F1 à F4, tous lancements ; au moins 10 pour une mesure |
| `T3DD_PREP_REGLAGES_FORMATS_WARMUP_SAMPLES` | 5 / 1 | tours d'échauffement par lancement, non gardés |
| `T3DD_PREP_REGLAGES_FORMATS_RUNS` | 3 / 1 | lancements de chaque build du programme mesuré ; au plus les échantillons |
| `T3DD_PREP_REGLAGES_FORMATS_SAMPLE_MS` | 20 / 2 | durée minimale d'un échantillon, en ms |
| `T3DD_PREP_REGLAGES_FORMATS_BUILD_SAMPLES` | 30 / 1 | builds gardés par ensemble de F5, à froid et en incrémental ; au moins 5 pour une mesure |
| `T3DD_PREP_REGLAGES_FORMATS_BUILD_WARMUP` | 5 / 0 | tours de builds d'échauffement, non gardés |
| `T3DD_PREP_REGLAGES_FORMATS_SEED` | 20261117 | graine des charges et des ordres |
| `T3DD_PREP_REGLAGES_FORMATS_SCRATCH` | le dossier temporaire du système | dossier des builds de F5 et F6, dans son sous-dossier `t3dd-prep-reglages-formats` ; ce sous-dossier, résolu, hors du dépôt |
| `T3DD_BENCH_*` | voir `bench/shared/README.md` | verrou, refus, pause, attente, relevés |

Options de la commande : `--trial` (essai à blanc, voir `bench/shared/README.md` ; sans
`--output`, il écrit `trial.json` dans le dossier brut de son lancement) et `--output
<fichier>`. La commande ne tourne que sous macOS (ses relevés, `pmset`, `notifyutil`,
`sysctl`, et `size -m` pour les sections de F6, n'existent pas ailleurs), et seulement sur un
Mac qui a les extensions du niveau `apple-m2`, celui de la machine de mesure : la commande
demande ce niveau avant tout build (`CpuLevel::named`), et s'arrête sur un Mac Intel (le
compilateur ne connaît pas ce niveau pour son hôte) comme sur un Mac M1 (il lui manque des
extensions de ce niveau).

## Mesurer tout de suite sur une machine chargée (DEC-103)

Depuis la racine, sur un commit, l'arbre propre :

```
T3DD_BENCH_ALLOW_COMPILERS=1 T3DD_BENCH_WAIT_LIMIT_SECONDS=0 \
  cargo run --locked --manifest-path bench/prep-reglages-formats/Cargo.toml --target-dir target/bench/prep-reglages-formats --
```

Un autre banc, l'outil de temps de build (`xtask`) ou un programme
`prep-reglages-formats-work` ou `prep-reglages-formats-minimal` laissé par un lancement
interrompu font toujours refuser : un seul banc à la fois. Le résultat dit
`"machine_at_rest": false` et pourquoi ; le rapport le reprend. **F5 en souffre le plus** :
`cargo build` prend tous les cœurs, et d'autres compilations à côté allongent un build à
froid de façon inégale ; la dispersion le montre.

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `ns_per_pass.median`, `p95`, `q1`, `q3`, `iqr` | ns | sur tous les échantillons d'un cas ; un échantillon = durée de ses passes ÷ passes |
| `ns_per_value_median` | ns | médiane ÷ nombre de valeurs du fichier |
| `samples_ns_per_pass`, `passes_per_sample`, `samples_per_run` | ns, nombre | chaque échantillon ; par lancement |
| `bytes`, `values` | octets, nombre | taille du fichier lu ou écrit dans le format de la candidate ; valeurs qu'il porte |
| `f5_build_times.sets[].cold_ms`, `incremental_ms` | ms | médiane, p95, quartiles des durées du processus `cargo build` |
| `crates_compiled_cold` | nombre | paquets compilés par un build à froid (lignes `Compiling`) |
| `f6_sizes.sets[].<base>.bytes`, `bytes_added_to_serde_json_alone` | octets | taille du fichier du programme `release` (code et données par pages de 16 Kio) ; écart à l'ensemble `serde_json` seul de la même base (`with_common_std` ou `without_common_std`) |
| `f6_sizes.sets[].<base>.section_bytes`, `section_bytes_by_segment`, `section_bytes_added_to_serde_json_alone` | octets | somme des sections du programme (`size -m`, sans les sections remplies de zéros), en tout et par segment ; écart à `serde_json` seul de la même base |
| `edit_checks[].lines_changed` | nombre | lignes différentes entre le fichier et le texte écrit, à nombre de lignes égal ; `null` si des lignes sont ajoutées ou retirées |
| `edit_checks[].value_written_in_place` | — | la ligne de la clé est l'ancienne, le texte de l'ancienne valeur remplacé par celui de la nouvelle, dans la forme que le générateur écrit (un texte entre guillemets), ce qui la suit sur la ligne (le commentaire de fin de ligne, ou rien) gardé |
| `rules.rule_1_files_of_the_author.<candidate>.f4` : `kinds_checked`, `edits_checked`, `edits_with_a_trailing_comment`, `trailing_comment_kept_for_every_kind` | nombre, — | genres distincts contrôlés (4) ; contrôles de la forme gardée (8 : chaque genre sur une valeur commentée et une sans) ; ceux sur une valeur commentée (4) ; le commentaire de fin de ligne gardé pour chaque genre contrôlé. **`kinds_checked` change de sens** : le résultat publié sur `4979a19` y compte les contrôles (4, un par genre), qui n'étaient alors que sur une valeur ; les trois autres champs n'y sont pas |
| `edit_checks[].trailing_comment`, `trailing_comment_kept` | — | le commentaire de fin de ligne de la clé dans C4 (`null` sans) ; s'il est encore au bout de la ligne de la clé dans le texte écrit (`null` sans commentaire) |
| `comparisons[].ratio_b_over_a`, `verdict` | — | médiane de la candidate ÷ médiane de `toml_edit` ; `a faster`, `b faster` ou `in the noise` |

## Comparaison avec l'app de référence

Sans objet : un banc préparatoire compare des bibliothèques tierces.

## Format du résultat

Un seul JSON, `bench/resultats/P1/prep-reglages-formats.json` :

- l'enveloppe de `bench/shared/` (banc, essai, machine au repos ou non et pourquoi, date,
  commit, commande rejouable, réglages posés, machine et OS, réglages, conditions avant et
  après, durées) ;
- `result.toolchain`, `result.resolved_versions` (`work` et `minimal` : nom, version,
  licence), `result.removed_left_runs`, `result.noise_rule`, `result.loads_c3` ;
- `result.runs` (ordre des lancements, conditions après chacun) ;
- `result.f1_to_f4[]` : par build, sa commande de build rejouable, puis ce que le programme
  mesuré a écrit — ce pour quoi il a été compilé, les tailles de chaque charge dans chaque
  format, les textes de F3 (`written`), les contrôles de F4 (`edit_checks`), et chaque cas
  (identifiant `F<n>/<charge>/<candidate>[/<forme>]`, ses statistiques et ses échantillons) ;
- `result.comparisons`, `result.f5_build_times` (niveau de CPU, ensembles, conditions après
  chaque tour), `result.f6_sizes` (niveau de CPU, ce que disent les tailles et les deux bases,
  puis chaque ensemble avec ses deux builds), `result.f7_faults` (par build : chaque faute, le
  fichier fautif entier, ce que chaque candidate en dit) ;
- `result.rules` : ce que chaque règle de décision lit (voir plus haut).

Les chemins sous le dossier personnel sont écrits `<home>` ; ceux du dossier de travail des
builds de F5 et F6 sont écrits `<minimal copy>` et `<target>` dans les commandes rejouables.

## Seuils

Aucun seuil de critère. Les budgets de la demande (F1 : 2 ms à 1 000 clés, 20 ms à 10 000 ;
F3 : 1 ms ; F6 : 150 Kio) sont lus dans `result.rules` ; le banc ne tranche pas.

## Durée

**Mesurée** sur le commit `4979a19`, la machine pas au repos (`machine_at_rest: false`, voir
« Résultats ») : `seconds.run` = 1 034 s (environ 17 min : F1 à F4, F7 et F5), et
`seconds.build_cooldown_and_wait` = 462 s (environ 8 min : les trois builds du programme
mesuré, la récupération des dépendances du programme minimal (`cargo fetch --locked`), sa copie
et le contrôle de sa toolchain, les seize builds `release` de F6 et le lancement qui vérifie
que chacun tourne, la pause et l'attente). Une machine au repos, ou une autre charge à côté, change ces
durées ; la remesure les remplacera.

L'estimation faite avant la mesure, sur la construction du banc et l'essai à blanc, reste
ci-dessous pour la répartition entre les parties, que le résultat ne détaille pas :

| Partie | Estimation |
|--------|------------|
| builds du programme mesuré (trois, LTO complète) et les seize builds `release` de F6, dans un seul dossier | 2 à 4 min |
| pause, attente | 60 s, 0 à 10 min |
| F1 à F4 (trois lancements de chaque build, 15 tours chacun) | 3 à 5 min ; `kdl` en fait la plus grande part (une passe de C2 dure de l'ordre de 0,1 s) |
| F7 | quelques secondes |
| F5 (35 tours de huit builds à froid et huit incrémentaux) | environ 17 min ; un tour a duré de l'ordre de 25 s à l'essai, sur une machine occupée |

Soit environ 25 minutes, plus l'attente : la mesure a donné à peu près autant (1 496 s en tout).

## Limites et pièges connus

- **La machine qui travaille à côté** (DEC-103) : la dispersion le montre, un écart dans le
  bruit ne tranche rien. F5 y est le plus sensible.
- **Un seul thread, sur un cœur performance : non garanti** (comme `prep-maths`) : la classe
  de qualité de service n'est pas demandée (il faudrait un appel au système, donc du code
  `unsafe` ou une dépendance de plus).
- **Les positions** sont la ligne et la colonne **en octets** du premier octet de la valeur ;
  les charges n'ont que de l'ASCII, où octets et caractères coïncident.
- **F1 compte la table des lignes** de `toml_edit` et de `kdl` avec `span` : c'est le travail
  qui donne une position lisible, les témoins ne l'ont pas.
- **F4 depuis le texte** compte l'analyse ; **sur un document gardé**, seulement le changement
  et l'écriture du fichier entier. L'éditeur et l'outil qui gardent l'arbre lisent la seconde,
  une écriture isolée la première.
- **F5** mesure un programme minimal : le coût d'une bibliothèque dans le build du moteur
  dépend de ce qui est déjà construit à côté (`serde` est déjà là par `t3dd_command`, par
  exemple). L'ensemble « aucune » situe ce que coûte le programme seul.
- **F6** mesure au niveau plancher `apple-m1`, comme un jeu livré par le dépôt aujourd'hui ;
  un autre niveau changerait un peu les tailles. La taille du fichier avance par pages de
  16 Kio (voir « F6 : la base commune ») ; la règle 2 la lit sans la base commune de la
  bibliothèque standard, à la lettre de la demande ; le chiffre sur la base commune, sans
  verdict, le rapport doit le dire à côté.
- **`kdl` sans guillemets** : KDL 2 lit `abc` comme un texte, et une clé en double comme deux
  nœuds (le relevé le montre) ; c'est le lecteur de valeurs qui doit refuser.
- **Linux et Windows** ne sont pas mesurés (non exécutables ici).

## Essai à blanc

Le 2026-11-17, sur la machine de mesure, sur le code de ce lot avant son commit, avec les
défauts d'essai (3 échantillons, 1 tour d'échauffement, 1 lancement, 2 ms, un tour de F5),
d'autres agents compilant à côté. Il a montré que les deux builds du programme mesuré se
construisent avec le profil redit, au niveau `apple-m2`, sans assertion de débogage, l'option
`span` de `kdl` dans le seul build `kdl-span` ; que chaque lecture de chaque format redonne la
somme attendue, positions comprises pour `toml_edit` et `kdl` avec `span` ; que chaque
écrivain de F3 écrit un texte que sa lecture relit ; que les formes gardées de F4 changent une
ligne et la bonne valeur pour les quatre genres, et que `set_value` seul ne change rien au
fichier de `kdl` ; que la copie du programme minimal se construit avec la toolchain du dépôt,
dans les sept ensembles, à froid, en incrémental et en `release`, et tourne sur C3 ; que F7 a
ses 6 fautes pour chaque candidate des deux builds ; que le JSON a tous ses champs et que le
dossier de travail est effacé à la fin. Il a duré environ 2 min (builds compris). La machine
n'était pas au repos : aucun de ses chiffres n'est une mesure, aucun n'est publié.

Un second essai, le même jour, après les corrections du premier tour de relecture (mêmes
défauts, la machine pas au repos, environ 2 min) a montré en plus : les quatorze builds de F6
dans un seul dossier, `strip` redit, au niveau `apple-m1` écrit dans le résultat, la taille du
fichier et celle des sections lues après chaque build, avec et sans la base commune ; le
contrôle `value_written_in_place` vrai pour les formes gardées de `toml_edit` et de `kdl`, dans
les quatre genres (un texte reste entre guillemets), faux pour `set_value` seul ; la position
de `serde_json` pour le guillemet non fermé ramenée sur la ligne de la faute ; le genre
distingué pour chaque valeur fautive lue ; les conditions relevées après le tour de F5 ; le
dossier `t3dd-prep-reglages-formats` vidé à la fin. Un troisième essai, après l'ajout de la
chaîne avec `simd` (mêmes défauts, la machine pas au repos, environ 2 min 30 s), a montré les
trois builds du programme mesuré, chacun avec l'option `simd` du `toml_parser` comme demandé
(`describe`), les huit ensembles de F5 et les seize builds de F6. Un quatrième essai, après
les corrections du deuxième tour (mêmes défauts, la machine pas au repos, environ 2 min 20 s),
a montré le verdict de la règle 2 rendu sur le chiffre sans la base commune, et le chiffre sur
la base commune publié à côté, sans verdict. Un cinquième essai, après les corrections du
troisième tour, sur le commit `5e65120` et l'arbre propre (mêmes défauts, la machine pas au
repos, environ 2 min), a redonné les mêmes tailles de F6 que les deux précédents, et les mêmes
chiffres de la règle 2 que le quatrième. Ces cinq essais tournaient en Rust 1.99.1. Un
sixième, après la mise à jour du lot en Rust 1.100.0 (DEC-118) et les corrections de la
conformité, sur le commit `284034a` et l'arbre propre (mêmes défauts, la machine pas au
repos, environ 2 min 30 s), a montré les trois builds du programme mesuré et la copie du
programme minimal construits en 1.100.0 (`result.toolchain`), les huit ensembles de F6 avec
et sans la base commune au niveau `apple-m1`, le verdict de la règle 2 rendu sur le chiffre
sans la base commune et l'autre publié sans verdict, aucun problème d'intégrité ni aucun
fichier du dépôt changé. Les tailles de ces essais ne sont pas publiées ici, hors celles de
la base commune (voir « F6 : la base commune ») : ce ne sont pas des mesures.

Les essais du lot de la relecture (2026-11-18), sur le commit `d1fb68d` et l'arbre propre, en
Rust 1.100.0 : deux essais à blanc (`--trial`, ses défauts : 3 échantillons, 1 tour
d'échauffement, 1 lancement, 2 ms, un tour de F5), réduits par
`T3DD_PREP_REGLAGES_FORMATS_FLAT_SIZES=100,1000`, `…_PROFILES=10` et `…_PROFILE_KEYS=50`, la
machine pas au repos (charge des autres programmes de 285 % et 556 % au départ, d'autres agents
compilant à côté), environ 2 min chacun. Le premier avec un dossier de travail qui n'existait
pas encore (`$TMPDIR/aec77-new-r/a/b`), le second avec le dossier du banc déjà là. Ils ont
montré, de bout en bout : C4 avec ses commentaires de fin de ligne ; les 32 contrôles de F4 par
build, et pour `toml_edit` comme pour `kdl` avec positions, la forme gardée qui change une
ligne, écrit la valeur en place, garde le commentaire et relit la valeur, pour chaque genre,
sur une valeur commentée et sur une sans (`trailing_comment_kept_for_every_kind` vrai) ; le
garde du dossier de travail et `RunFolder` de `bench/shared` : le banc a travaillé dans le
dossier résolu, écrit `<temp>/…` dans le résultat ; le dossier neuf et ceux créés au-dessus
de lui effacés à la fin, rien laissé dans `$TMPDIR` ; le dossier du banc déjà là gardé, vide.
Aucun chiffre de ces essais n'est une mesure, aucun n'est publié ; leurs sorties sont effacées.
