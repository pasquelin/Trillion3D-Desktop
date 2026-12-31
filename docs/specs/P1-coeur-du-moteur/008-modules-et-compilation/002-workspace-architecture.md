# workspace — 3. Architecture … 3.6 Contrôles et CI
Index : [workspace.md](001-workspace-sommaire-et-validation.md)

## 3. Architecture

### 3.1 Vue d'ensemble

```text
workspace (Cargo, resolver 3, édition 2024)
├── crates/                 62 crates du moteur, six couches (tools/crates.tsv fait autorité)
│   └── t3dd_profiling      couche 0, seule crate de P0 ; les 61 autres restent vides
├── examples/p0-profilage   exemple de P0, hors couches
├── xtask                   outillage du workspace, hors couches, sans dépendance
├── tools/check.sh          tous les contrôles d'un lot, une étape par contrôle
├── .github/workflows/ci.yml  appelle tools/check.sh étape par étape
├── deny.toml               licences, sources, interdits, avis de sécurité
├── Cargo.toml              membres, lints, stack centralisée, profils
├── .cargo/config.toml      niveau de CPU, alias `xtask`
├── rust-toolchain.toml     toolchain épinglée et composants
└── bench/temps-de-build    fiche et commande du banc ; résultats dans bench/resultats/P0/
```

Membres : `crates/*`, `examples/p0-profilage`, `xtask`. Membres par défaut : `crates/*`
seulement. Un `cargo build` sans option construit donc le moteur, ni l'outil ni
l'exemple : c'est la commande que C-1 chronomètre, et l'outil ne doit pas se
chronométrer lui-même. Les commandes avec `--workspace` et `cargo run -p …` couvrent tout.

### 3.2 `t3dd_profiling` : l'instrumentation

Une seule option de compilation, la feature Cargo `instrumentation`, coupée par défaut.

- **Coupée** : chaque fonction, macro et type se compile en rien. Les gardes sont de
  taille nulle et sans destructeur ; les points d'entrée sont vides et toujours mis en
  ligne ; le client Tracy n'est même pas compilé. `tests/zero_cost.rs` le prouve : un
  programme qui appelle toute l'interface donne, octet pour octet, le même exécutable que
  le même programme sans les appels, en profil `dev` et en profil `release`. Un programme
  témoin, qui ajoute une opération par frame, doit différer : la comparaison sait donc
  distinguer deux programmes. **La preuve se fait informations de débogage coupées**
  (`--config profile.<profil>.debug=false` dans le test) : ces informations décrivent le
  texte source, qui diffère entre les variantes par construction. Le vrai profil `dev`
  garde ses tables de lignes ; la preuve porte sur le code et les données, pas sur elles.
- **Active** : les événements vont au client Tracy compilé dans l'exécutable
  (`tracy-client` 0.19.0, qui embarque Tracy 0.14.1, protocole 82). Options du client :
  `enable` et `only-localhost` ; sous Apple, `manual-lifetime` en plus (§5). Tout le reste est coupé : annonce sur le réseau,
  échantillonnage des piles, traçage du système, gestionnaire de plantage, mode
  `ondemand`.

Deux implémentations, choisies à la compilation : `sink_inert` et `sink_tracy`. Les
modules `cpu` et `gpu` sont les mêmes dans les deux builds : ils délèguent. Un binaire
relaie l'option par une feature à lui. Les builds instrumentés utilisent le profil
`profiling`, qui garde les symboles.

**Zones GPU : ce qui est livré, et ce qui attend P2 (tâche 2).**

| Livré en P0 | Attend P2 |
|-------------|-----------|
| L'interface : `GpuTimeline` (une par file de commandes), `begin_zone`, `end_zone`, `resolve`, `resynchronize`, `GpuClock`, `GpuTimestampSlot`, `GpuTimelineError` | Tout ce que fait un backend : lire l'horloge du GPU, l'échantillonner dans le flux de commandes, relire les instants (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`) |
| La tenue des numéros de requête (`TimestampRing`) : quelques compteurs, ni allocation ni verrou | Le branchement sur Metal (`t3dd_gpu_metal`) |
| Des tests avec une horloge inventée | Une capture réelle de zones GPU dans Tracy |

Le contrat avec le backend : il ne doit **jamais attendre** le GPU. Il rend chaque instant
quand le GPU a exécuté les commandes, le plus ancien d'abord. Sans instrumentation,
`begin_zone` et `end_zone` rendent toujours `None` : un backend qui traite chaque numéro
sous son propre `if let Some(slot)` ne laisse rien dans l'exécutable.

La bibliothèque cliente n'offre pas encore l'étiquette Metal : une timeline Metal porte
l'étiquette Vulkan dans le profileur, et son nom la distingue. C'est le ticket demande 134 de
`rust_tracy_client`, ouvert (https://github.com/nagisa/rust_tracy_client/issues/134) ;
Tracy lui-même a cette étiquette.

### 3.3 `xtask crate-graph` : les couches et les cycles

- **Trois déclarations de la couche d'une crate** : la table `tools/crates.tsv`, qui fait
  autorité ; le manifeste de la crate ; la carte générée `docs/regles/16-decoupage-en-crates.md`.
  Les trois doivent concorder, pour qu'aucune ne puisse être pliée.
- **Toutes les sortes de dépendances sont suivies** : normales, de script de build, de
  développement. Cargo accepte un cycle qui passe par une dépendance de développement ;
  l'outil le refuse.
- **Une option `test-support` n'est allumée que par une déclaration de `[dev-dependencies]`** ;
  elle est refusée quand une déclaration de `[dependencies]` ou une option d'une crate
  l'allume, et quand elle-même allume une dépendance ou une option (elle s'écrit
  `test-support = []`). Une dépendance d'essai d'une crate sur elle-même qui n'allume que
  `test-support` n'est pas un cycle. (amendement [`032-audit-des-macros-et-des-aides-d-outillage`](amendements/032-audit-des-macros-et-des-aides-d-outillage.md), points 9 à 13.)
- **Le moteur ne dépend jamais de ce qui vit hors de `crates/`** (outillage, exemples,
  bancs). Ce qui vit hors de `crates/` n'a pas de couche et peut dépendre du moteur.
- **Recherche des cycles itérative** : la profondeur du graphe ne borne pas la pile du
  programme.
- **Le test porte sur le vrai workspace**, en plus des workspaces d'essai.
- **Chemin hors du workspace.** Une crate prise d'un chemin hors du workspace échapperait
  aux couches et au contrôle des licences. L'agent qui conduit le chantier a vérifié, le
  2026-11-17, avec `cargo-deny` 0.21.0 et le `deny.toml` du dépôt, ce que `cargo-deny`
  en voit. Premier essai : un membre dépend par chemin de deux crates hors du workspace,
  l'une publiable, l'autre `publish = false`. Second essai : un vrai `[patch.crates-io]`
  vers un chemin ; son paquet sort de `Cargo.lock` sans ligne `source`, et
  `cargo metadata --no-deps` le montre comme une crate de registre. Constat : le contrôle
  `sources` ne regarde pas une dépendance par chemin, et le contrôle des licences saute
  une crate `publish = false`. `crate-graph` ferme ce trou par deux contrôles : un membre
  ne dépend d'un chemin que là où vit un autre membre ; tout paquet que `Cargo.lock`
  liste sans source doit être un membre. Le second attrape `[patch]` et `[replace]`.
  Limite : la clé `paths` de la configuration de Cargo n'est vue ni par l'un ni par
  l'autre.
- **La carte est lue par ses titres en français** (`### Couche N`), dans une
  documentation provisoire (DEC-059). Si la carte est traduite, le générateur
  `tools/gen-carte-crates.sh` et la constante de l'outil changent dans le même commit. Si
  l'un change sans l'autre, la vérification échoue bruyamment : la carte ne liste plus
  aucune crate. Si la carte disparaît, la vérification garde la table et les manifestes.

### 3.4 `xtask build-time` : la mesure du temps de build

Trois mesures, une commande chacune : `cold` (dossier de build vide), `incremental` (une
ligne modifiée dans une crate feuille), `no-change` (rien de changé). Chaque mesure fait
des essais chronométrés et publie leur médiane, leurs extrêmes et chaque essai.

**Le protocole.**

1. Tout ce qui peut refuser la mesure est vérifié avant le premier build.
2. **L'arbre de travail n'est jamais écrit.** La mesure copie le workspace tel que git le
   voit (fichiers suivis et fichiers que git suivrait), puis construit et modifie la
   copie.
3. **Le dossier de la mesure** (par défaut `<dossier de build>/xtask/build-time`) porte
   un fichier marqueur : seul un dossier marqué, ou vide, est repris. Un `.gitignore` y
   est écrit. Il est renommé avant d'être effacé : un effacement interrompu laisse un
   dossier que le passage suivant retire.
4. **Un verrou**, tenu pendant toute la mesure, refuse deux mesures dans le même dossier.
   « Un seul banc à la fois sur la machine » est tenu par la commande du banc, pour les
   séries qu'elle lance (voir plus bas) ; une mesure lancée à la main, hors d'elle, reste
   sous la seule consigne.
5. **La commande chronométrée est le build qu'on tape**, pointé sur la copie et lancé
   depuis sa racine : `cargo build --profile <profil> --manifest-path <copie>/Cargo.toml
   --target-dir <cible> --config build.build-dir=<cible> [arguments après --]`. Le
   dossier des fichiers intermédiaires est épinglé au même endroit : un `build-dir`
   configuré ailleurs ne peut pas réchauffer un build froid. Aucun message lisible par
   machine n'est demandé : il coûterait du temps.
6. **L'horloge n'entoure que `cargo`.** Copie, vidage, modification et inspection se font
   hors du chronomètre.
7. **Aucun build caché.** Un build d'amorçage, annoncé et non chronométré, liste les
   unités. La mesure incrémentale fait aussi un build de sonde non chronométré : chaque
   essai mesure ensuite le même changement, une ligne du corps d'une fonction.
8. **Un essai mesure ce que sa mesure dit, ou rien n'est publié.** Un essai froid compile
   toutes les unités ; un essai sans changement, aucune ; un essai incrémental, la crate
   modifiée et, si c'est permis, ses dépendants. Ce qu'un essai a compilé se lit sur les
   fichiers que Cargo a annoncés pour chaque unité (date et taille), après le build.

Deux angles morts du contrôle par les dates de fichiers, écrits dans le code. Un script
de build relancé qui ne réécrit pas sa bibliothèque ne se voit pas. Une unité recompilée
plus vite que la précision des dates de fichiers, en fichiers de même taille, non plus.

**La mesure incrémentale.**

- La crate modifiée par défaut est la feuille du haut du graphe, lue par la mesure dans
  l'espace de travail qu'elle mesure (amendement [`033-mesure-incrementale-d-une-crate-feuille`](amendements/033-mesure-incrementale-d-une-crate-feuille.md)) : parmi les membres par défaut dont aucun
  membre ne dépend et qui peuvent porter la sonde, celui qui dépend du plus de membres. La
  mesure refuse une crate nommée qui a des dépendants, sauf `--allow-dependents`.
- La sonde est une fonction `xtask_build_time_probe`, ajoutée à la bibliothèque de la
  crate (à défaut, à son binaire).
- **À P0, aucune édition de liens dans la charge par défaut** : les membres par défaut étaient
  des bibliothèques. Le lot 3 a donc mesuré deux charges (§3.5) : « moteur », celle que C-1
  chronomètre, et « exemple », qui relie un vrai exécutable. Depuis que le membre par défaut
  `t3dd_editor` porte un exécutable, la charge « moteur » en relie un elle aussi, au froid
  comme en incrémental (amendement [`033-mesure-incrementale-d-une-crate-feuille`](amendements/033-mesure-incrementale-d-une-crate-feuille.md), point 3).
- **La mesure « socle » d'EX-10** : `--modified-crate t3dd_base --allow-dependents`. Non
  faite en P0 (§12).

**Le format `t3dd.build-time.v1`.** Un document JSON par mesure.

| Champ | Contenu |
|-------|---------|
| `format`, `measure` | identifiant et version du format ; `cold`, `incremental` ou `no-change` |
| `command`, `measured_command`, `paths_relative_to` | la commande qui rejoue la mesure ; la commande chronométrée ; `workspace root` |
| `date`, `commit`, `tree_changes` | date UTC ; commit ; chemins qui diffèrent du commit, chacun avec l'empreinte de son contenu |
| `machine` | modèle, puce, architecture, processeurs, mémoire, système, source d'énergie, mode basse consommation, mode d'énergie |
| `toolchain` | Cargo, compilateur, hôte, LLVM ; première ligne de version de l'éditeur de liens et du compilateur C |
| `environment` | les variables qui pèsent sur le build et qui sont posées |
| `cargo_configuration_files` | les fichiers de configuration que Cargo fusionne, avec leur empreinte, et si le commit les contient |
| `parameters` | essais, profil, crate et fichier modifiés, dépendants recompilés, `allow_dependents`, `keep_build_directory`, dossier de build, arguments de Cargo |
| `workspace` | membres au total, membres construits, unités |
| `trials` | secondes et unités compilées de chaque essai, avec leurs noms sauf pour un essai froid |
| `thermal_state` | ce que le système écrit de l'état thermique, avant et après les essais |
| `seconds` | `median`, `min`, `max` |

- **La médiane** : l'essai du milieu, ou la moyenne des deux du milieu pour un nombre pair.
- **Les durées** sont tronquées à la microseconde.
- **Politique de version.** Un programme qui lit un résultat vérifie sa version. Le format
  a reçu des champs pendant P0, avant toute publication. `v1` est figé par les premiers
  résultats publiés, ceux du lot 3 : désormais, un champ ajouté ou un sens changé fait
  passer à `v2`.

**La provenance.** Ni le contenu des fichiers de configuration (seulement leur empreinte),
ni les variables hors de la liste, ni le nom de l'utilisateur ne sont enregistrés.

- **Étiquettes.** Dans le résultat, le dossier personnel s'écrit `<home>` et le dossier de
  Cargo `<cargo home>`. Quand `CARGO_HOME` désigne sa place par défaut, sa valeur s'écrit
  `<default>`. Limite, déduite du code et non essayée : seul le texte exact du dossier
  personnel est remplacé ; une autre casse ou un lien symbolique passe.
- **Empreintes** : FNV-1a sur 64 bits. Elles distinguent deux contenus ; elles ne
  protègent rien.
- **Variables enregistrées** : celles que lisent Cargo et le compilateur ; celles qui
  choisissent l'éditeur de liens du système, le SDK et le compilateur C ; celles qui
  partagent les tâches avec un autre outil ; les familles `CARGO_BUILD_`,
  `CARGO_PROFILE_`, `CARGO_TARGET_`, `CARGO_UNSTABLE_`. `CI` en fait partie : depuis
  Cargo 1.99, elle coupe l'incrémental par défaut
  (https://github.com/rust-lang/rust/blob/master/RELEASES.md).
- **Conditions** : une machine hors secteur ou en mode basse consommation est signalée
  avant la mesure, qui continue.

Ce que le résultat n'enregistre pas (la fiche le note à la main) : le SDK utilisé quand
`SDKROOT` n'est pas posé, la version de Xcode, les autres programmes qui tournent
(relevés par la commande du banc, `*.conditions.txt`), l'arbre parent dont Cargo lit la
configuration. L'état thermique ne donne que des niveaux d'alerte, ni température ni
fréquence.

**Pièges du protocole** (fiche du banc, « Pièges connus ») :

- **Un arbre de travail rangé dans le dépôt principal** (`.claude/worktrees/…`) lit aussi
  le `.cargo/config.toml` du dépôt principal : Cargo remonte les dossiers parents. Les
  résultats du lot 3 listent deux fichiers de configuration, et le compilateur a reçu
  deux fois `-C target-cpu=apple-m1`, sans effet
  (`bench/resultats/P0/configuration-heritee.txt`). Une configuration différente sur la
  branche du dépôt principal se mélangerait à celle du lot.
- **`RUSTFLAGS`** remplace les options de `.cargo/config.toml` : une variante passe par
  `--config`, dont les tableaux s'ajoutent (le dernier `-C target-cpu` l'emporte).
- **Un résultat écrit dans l'arbre** fausse la mesure suivante : la commande du banc
  refuse un dossier de résultats dans le workspace.
- **Une machine qui n'est pas au repos** : voir §3.5, « Ce que valent ces chiffres ».

**Plateformes.** Seul macOS renseigne la machine ; ailleurs ces champs valent `null`. La
commande de rejeu est écrite pour un shell POSIX. Sous Linux et Windows, seule la CI fait
tourner l'outil, sans que rien n'y vaille mesure.

**Sans dépendance.** L'outil lit et écrit le JSON à la main et lit sa ligne de commande à
la main. Toute dépendance entrerait dans `Cargo.lock` et serait compilée par tout build
`--workspace`, CI comprise (§11). *Changé par le §15 (§15.1) : en P1, `xtask`
dépend de `t3dd_command`, de `bench-runner` et des analyseurs du registre ; le format passe
à `t3dd.build-time.v2` (§15.5).*

**La commande du banc**, `bench/temps-de-build/measure.sh`, lance une série de `cargo
xtask build-time` :

- elle tient un verrou pour toute la machine pendant sa série (un dossier dans `/tmp`,
  avec le numéro du processus qui le tient, retiré à la fin, interruption comprise) :
  « un seul banc à la fois » est tenu par l'outillage, pour les séries qu'elle lance ;
- elle refuse de partir (statut 3) si ce verrou est pris, si un `rustc`, un `cargo` ou
  l'outil de mesure tourne, si l'arbre a des changements, si le dossier de résultats est
  dans le workspace (chemins résolus), ou si un fichier de la série existe déjà ;
- elle attend que la **charge totale des autres programmes** (somme de leurs `%cpu`, lue
  par `ps` sous `LC_ALL=C`) passe sous une limite, puis refait ses refus avant de lancer ;
- elle relève les conditions avant et après (`<nom>.conditions.txt`), dossier personnel,
  nom de l'utilisateur et dossier de résultats masqués, chaque chemin pris à la lettre ;
- elle lit trois réglages dans l'environnement (§9), en base 10 ; une variable posée
  mais vide est refusée ;
- elle sort en statut 2 sur une ligne de commande ou un réglage mal compris, ou un
  dossier personnel, un nom d'utilisateur ou un dossier de résultats qui contient un
  retour à la ligne ; en 4 quand la charge ne se lit pas avant la série ; en 5 quand le
  masquage des chemins échoue. Ces statuts dépassent le « 0, 1 ou 2 » du §9, qui vaut
  pour `tools/check.sh` et `cargo xtask` : l'écart est inscrit au §13, à régler au
  portage de la commande en Rust (DEC-100). Sous Windows, un chemin qui contient `\` est
  accepté (005, statuts de sortie).

Elle a pris sa forme actuelle après la plupart des séries : son historique est dans la
fiche (« Protocole »), retouches de P1 comprises (`lot/P1-conformity-script-fixes` :
masquage à la lettre, locale C, statuts 2 et 5). Les six séries publiées de C-1 ont été reprises avec sa version
`2f6a5f7`, qui a corrigé la règle d'attente ; le verrou, le refus de l'outil de mesure et
la lecture des réglages sont venus après, sans reprise des séries (§3.5, et l'écart
déclaré au §13). C'est un script bash, comme `tools/check.sh` : la question qu'il pose
face à DEC-010 est au §13.

### 3.5 Les choix de build du lot 3

Tâches 4, 5, 6, 8 et 11 du brief. Pour chaque choix : la décision, sa raison, les
chiffres qui décident, ce qui se remesure en P1. Le détail des séries est dans la fiche,
à la section nommée. Les fichiers cités sont sous `bench/resultats/P0/`.

**Ce que valent ces chiffres.**

- **Un squelette, pas un moteur.** 61 crates vides, `t3dd_profiling` et un petit exemple.
  Un écart mesuré ici ne se transpose pas à un moteur complet. Chaque choix ci-dessous se
  remesure en P1.
- **Une machine qui n'était pas au repos** (fiche, « Conditions réelles de cette nuit ») :
  secteur, mode haute performance, aucune alerte thermique, mais d'autres programmes et
  d'autres agents au travail. Les séries publiées de C-1 sont toutes parties sous la
  limite de 400 %, après une attente de 10 à 170 s ; la charge des autres programmes est
  remontée avant, pendant ou après plusieurs d'entre elles, jusqu'à 756 %
  (`build-time-*.conditions.txt`). Une première série `nightly-exemple-cold-temoin-native`,
  lancée juste après deux processus très actifs, a été écartée et refaite ; son relevé et
  son résultat ont été écrasés par la reprise.
- **Des conditions qui ne sont pas les mêmes pour toutes les séries.** Le protocole a eu
  quatre versions (fiche, « Protocole ») : sans attente ; attente sur le seul processus le
  plus occupé ; première version de `measure.sh` ; version corrigée, qui attend sur la
  charge totale. Seules les six séries publiées de C-1 et les quatre
  `nightly-moteur-*-final` ont la dernière. Les séries plus anciennes restent dans
  `variantes/`, comme comparaisons et comme séries identiques pour mesurer le bruit ; les
  anciennes séries publiées portent le suffixe `-1703784`.
- **Le bruit, mesuré sur tous les ensembles de séries identiques** (fiche, « Le bruit » :
  21 ensembles, avec leurs fichiers). Plus grande dispersion observée, par build :

  | Build | Plus grande dispersion entre séries identiques |
  |-------|-----------------------------------------------:|
  | exemple, à froid | 16,4 % |
  | exemple, incrémental | 10,6 % |
  | exemple, sans changement | 12,4 % |
  | moteur, à froid | 33,5 % |
  | moteur, incrémental | 21,4 % |
  | moteur, sans changement | 22,2 % |
  | release | non mesurée : aucune paire de séries identiques |

  Les plus grandes viennent de séries lancées à des moments différents de la nuit, sous
  des charges différentes.
- **Règle de lecture de ce design**, celle de la fiche : un écart plus petit que la plus
  grande dispersion de son build s'écrit « dans le bruit » ; on n'en conclut rien. Pour un
  build release, on applique celle du même build en dev.

**C-1 et les chiffres publiés** (commit `25c918e`, `measure.sh` corrigé, toolchain
1.99.1, profil dev, plancher `apple-m1`, arbre propre ; fiche, « Résultats publiés ») :

| Charge | Mesure | Médiane | Plus court – plus long | Fichier |
|--------|--------|--------:|------------------------|---------|
| moteur | froid | 0,611 s | 0,596 – 0,626 s | `bench/resultats/P0/build-time-moteur-cold.json` |
| moteur | **incrémental (C-1)** | **0,110 s** | 0,105 – 0,120 s | `bench/resultats/P0/build-time-moteur-incremental.json` |
| moteur | sans changement | 0,057 s | 0,057 – 0,066 s | `bench/resultats/P0/build-time-moteur-no-change.json` |
| exemple | froid | 4,454 s | 4,381 – 4,611 s | `bench/resultats/P0/build-time-exemple-cold.json` |
| exemple | incrémental | 0,178 s | 0,170 – 0,209 s | `bench/resultats/P0/build-time-exemple-incremental.json` |
| exemple | sans changement | 0,030 s | 0,027 – 0,035 s | `bench/resultats/P0/build-time-exemple-no-change.json` |

« Moteur » : `cargo build` sans argument, 62 crates, aucun exécutable lié. « Exemple » :
`-- --package p0-profilage --features instrumentation`, l'exemple modifié en
incrémental, un exécutable lié, le client C++ de Tracy compilé. **C-1 est tenu**, 0,110 s
pour un seuil de 5 s, sur un squelette : une ligne de base. Le build à froid du moteur
varie de 0,476 s (`variantes/moteur-cold-temoin.json`) à 0,636 s
(`variantes/build-time-moteur-cold-1703784.json`) selon la série cette nuit : 0,611 s est
une série parmi d'autres, pas un état stable. À remesurer en P1 et à chaque chantier.

**Éditeur de liens en dev (tâche 4 ; fiche, « Éditeur de liens »).**

- **Décision : l'éditeur de liens d'Apple, par défaut, rien à configurer.**
- **Raison** : en 1.99.1, lld, livré avec la toolchain (lld 23.1.1), ne lisait pas le
  SDK de Xcode 27.2 (`lieurs.txt`). En 1.100.0 (lld 23.1.5), un programme d'essai a lié
  avec ce SDK (essai du 2026-11-17, pas une mesure : `rustc +1.100.0 m.rs -C
  target-cpu=apple-m1 -C linker=rust-lld`, SDK 27.2, puis l'exemple `p0-profilage` ;
  la sortie est dans `bench/resultats/P1/lieurs-1.100.txt`, sur la méthode de
  `bench/resultats/P0/lieurs.txt`). Les autres options n'existent pas ici : l'ancien mode de
  l'éditeur d'Apple a disparu de Xcode 27.2 (`-ld_classic` est ignoré avec un
  avertissement) ; mold n'existe pas sous macOS ; les autres façons d'appeler lld
  échouent ou demandent des options instables (`lieurs.txt`).
- **Chiffres**, avec le SDK 26.5, face à un témoin du même SDK, charge « exemple » :
  - incrémental : 0,142 s (0,141 – 0,145) contre 0,157 s (0,154 – 0,159), −9,7 % ;
    étendues disjointes, mais sous la dispersion de ce build (10,6 %) : dans le bruit
    (`variantes/exemple-incremental-sdk26-rust-lld.json`,
    `variantes/exemple-incremental-sdk26-temoin.json`) ;
  - froid : 5,432 s (5,360 – 5,554) contre 5,304 s (5,290 – 5,346), +2,4 % ; dans le bruit
    (16,4 %) (`variantes/exemple-cold-sdk26-rust-lld.json`,
    `variantes/exemple-cold-sdk26-temoin.json`).
- Le choix a été fait sur le SDK que lld ne lisait pas en 1.99.1, sur aucun chiffre ; il
  reste en 1.100.0 tant que le gain de lld avec le SDK 27.2 n'est pas chiffré. **À
  remesurer en P1**, quand un exécutable liera le moteur, et à chaque nouvelle toolchain.

**Backend Cranelift (tâches 4 et 6 ; fiche, « Backend Cranelift »).**

- **Décision : pas de Cranelift.**
- **Raison**, qui ne repose sur aucun gain à froid : il demande la nightly (DEC-045) ; il
  refuse le plancher de CPU (`apple-m1`, `apple-m2`, `generic` : seul `native` passe) ;
  il avertit d'un mélange d'ABI (`cranelift.txt`) ; et il ne gagne rien en incrémental,
  où il perd même sur la charge de C-1.
- **Chiffres** (Cranelift et témoin LLVM, tous deux en `native`, nightly) :
  - exemple, froid, configuration finale : 3,607 s (3,483 – 3,767) contre 3,964 s
    (3,901 – 4,067), −9,0 % (`variantes/nightly-exemple-cold-cranelift-native-final.json`,
    `variantes/nightly-exemple-cold-temoin-native-final.json`). Étendues disjointes, mais
    **une seule série, sous la dispersion de ce build (16,4 %) : dans le bruit, gain non
    établi** ;
  - exemple, froid, configuration d'origine : 3,896 s (3,815 – 3,960) contre 5,375 s
    (5,352 – 5,433), −27,5 %, au-delà du bruit ; mais l'essentiel venait de `cc`, que LLVM
    compilait alors au niveau 3 (`variantes/nightly-exemple-cold-cranelift-native.json`,
    `variantes/nightly-exemple-cold-temoin-native.json`) ;
  - exemple, incrémental, configuration d'origine : 0,166 s puis 0,163 s contre 0,173 s
    puis 0,165 s, étendues qui se recouvrent : dans le bruit
    (`variantes/nightly-exemple-incremental-cranelift-native.json`, sa reprise, et leurs
    témoins `…-temoin-native*.json`) ;
  - moteur, incrémental, la charge de C-1 : 0,106 s (0,094 – 0,129) contre 0,086 s
    (0,083 – 0,087), +24,5 %, au-delà de la dispersion de ce build (21,4 %) : **une
    perte**, sur une seule paire de séries
    (`variantes/nightly-moteur-incremental-cranelift-native.json`,
    `variantes/nightly-moteur-incremental-temoin-native.json`).
- **À remesurer en P1**, sur du code où la génération de code pèse.

**Liaison dynamique (tâche 4, EX-5 ; fiche, « Liaison dynamique »).**

- **Décision : rien d'activé.**
- **Raison** : aucune crate du moteur n'a de code à lier. Seule la bibliothèque standard
  liée dynamiquement dans l'exemple (`-C prefer-dynamic`) se mesurait. À froid, 5,463 s
  (5,429 – 5,530) contre 5,385 s (5,332 – 5,406), +1,4 % : étendues disjointes, écart
  dans le bruit (16,4 %). En incrémental, 0,156 s (0,156 – 0,167) contre 0,157 s (0,152 – 0,158) :
  étendues qui se recouvrent (`variantes/exemple-cold-prefer-dynamic.json`,
  `variantes/exemple-incremental-prefer-dynamic.json`, et leurs témoins
  `variantes/exemple-cold-temoin.json`, `variantes/exemple-incremental-temoin.json`). L'exécutable ne tourne pas lancé seul : il ne trouve
  pas la bibliothèque standard (`liaison-dynamique.txt`).
- **Non mesuré** : la liaison dynamique des crates du moteur. La fiche décrit le mécanisme
  à essayer en P1 (une crate `dylib` qui réexporte la façade, activée par une feature de
  développement, jamais dans un build livré) et sa commande de mesure.

**Profil dev (tâche 4 ; fiche, « Profil dev »).**

- **Décision** : `debug = "line-tables-only"` reste. **Seul changement de valeur du profil
  dev** : `cc`, `shlex` et `find-msvc-tools`, qui ne font que piloter un script de build,
  passent à `opt-level = 0` (commit `68e1c23`).
- **Chiffres** :
  - `cc` et ses deux dépendances au niveau 0, exemple, froid : 3,828 s (3,804 – 3,912)
    contre 5,402 s (5,357 – 5,567), −29,1 % ; étendues disjointes, au-delà du bruit
    (16,4 %) (`variantes/exemple-cold-cc-o0.json`, `variantes/exemple-cold-temoin-2.json`).
    **C'est le seul gain du lot qui se lit.** Entre les séries publiées d'avant et d'après
    le changement, le build à froid de l'exemple passe de 5,536 s (commit `fb2c882`, lue
    par `git show 3918d91:bench/resultats/P0/build-time-exemple-cold.json`) à 4,454 s
    (`build-time-exemple-cold.json`), −19,5 %, au-delà du bruit lui aussi ;
  - l'incrémental n'en dépend pas : ce n'est pas une mesure, mais la composition du build.
    Chaque essai incrémental ne recompile que l'exécutable de l'exemple (champ
    `rebuilt_units`), où `cc` n'entre pas ;
  - la même intention par `[profile.dev.build-override]` : 5,624 s (5,362 – 5,649) contre
    5,402 s, étendues qui se recouvrent, aucun gain, car la table
    `[profile.dev.package."*"]` l'emporte sur elle
    (`variantes/exemple-cold-build-override-o0.json`) ;
  - informations de débogage complètes : à froid 5,462 s (5,422 – 5,479) contre 5,385 s
    (5,332 – 5,406), étendues disjointes ; en incrémental 0,161 s (0,157 – 0,163) contre
    0,157 s (0,152 – 0,158), +2,3 %, étendues qui se recouvrent ; les deux écarts sont
    dans le bruit (16,4 % et 10,6 %) (`variantes/exemple-cold-debug-full.json`,
    `variantes/exemple-incremental-debug-full.json`, mêmes témoins que ci-dessus) ;
- **À remesurer en P1**, quand les macros procédurales amèneront `syn`, `quote` et
  `proc-macro2`, compilées elles aussi pour le build. Non mesurés en P0 :
  `split-debuginfo`, `codegen-units`, le niveau d'optimisation de nos crates.

**Niveaux de CPU (tâche 5, T-BUILD-2 ; fiche, « Niveaux de CPU »).**

- **Décision** : seul le plancher `apple-m1` est activé. Un banc se construit au niveau de
  la machine par `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'`
  et un dossier de build à lui ; jamais par `RUSTFLAGS`.
- **Faits** : `apple-m2` ajoute `bf16`, `bti` et `i8mm` à `apple-m1` ; `native` vaut
  `apple-m2` sur la machine (`niveaux-cpu.txt`). Les deux builds release coûtent autant :
  5,475 s (5,450 – 5,503) et 5,481 s (5,413 – 5,621), +0,1 %, étendues qui se
  recouvrent, dans le bruit
  (`variantes/exemple-release-cold-apple-m1.json`, `variantes/exemple-release-cold-apple-m2.json`).
  Le gain d'exécution de `apple-m2` n'est pas mesuré.
- **`is_aarch64_feature_detected!` répond juste sous macOS** : compilé au plancher, un
  programme d'essai répond vrai pour `i8mm`, `bf16` et `bti`, et `sysctl` le confirme
  (`niveaux-cpu.txt`). La documentation de la macro n'est pas à jour pour macOS.
- **Le mécanisme de sélection au lancement n'est pas livré** : écart à T-BUILD-2 (§13).
  Recommandation du lot 3, à trancher en P7 : sur Apple, un exécutable au plancher et des
  noyaux choisis à l'exécution ; sur x86-64, un exécutable par niveau et un lanceur.
  x86-64-v3 : décrit, non exécutable ici.

**Toolchain (tâche 6, DEC-045 ; fiche, « Toolchain »).**

- **Décision : épinglée à 1.100.0** (`rust-toolchain.toml`, DEC-118), la stable du
  2026-11-12. P0 l'avait épinglée à 1.99.1 parce que Cargo 1.100 change la disposition de
  son dossier de build ; l'outil de mesure n'avait rien à adapter : il suit les fichiers
  que lui annoncent les messages JSON de Cargo, pas les chemins du dossier, et ses tests
  passent en 1.100.0. Les chiffres de temps de build de ce §3.5 ont été pris en 1.99.1 ;
  ceux de C-1 se refont en P1 avec 1.100.0.
- **Ce que la nightly ferait gagner** (`nightly-2026-11-16`) :
  - la nightly seule, configuration finale : à froid 3,948 s (3,912 – 4,013) puis
    4,043 s (3,991 – 4,098), contre la série stable publiée, 4,454 s (4,381 – 4,611) :
    −11,4 % puis −9,2 %, dans le bruit (16,4 %) ; en incrémental 0,163 s (0,160 – 0,164)
    contre 0,178 s (0,170 – 0,209), −8,6 %, dans le bruit (10,6 %)
    (`variantes/nightly-exemple-cold-temoin-final.json`, sa reprise,
    `variantes/nightly-exemple-incremental-temoin-final.json`,
    `build-time-exemple-cold.json`, `build-time-exemple-incremental.json`). **Ces séries
    ne se comparent pas directement** : la nightly a tourné sur le commit `68e1c23`, la
    série stable sur `25c918e`, à un autre moment de la nuit et sous une autre version du
    protocole ; entre les deux commits, aucune valeur de configuration ne change ;
  - frontal parallèle (`-Zthreads=8`), configuration finale : 4,214 s (3,907 – 4,571)
    puis 3,888 s (3,794 – 4,054), contre 3,948 s puis 4,043 s, étendues qui se
    recouvrent ; dans le bruit (`variantes/nightly-exemple-cold-threads8-final.json`, sa
    reprise) ;
  - frontal parallèle, configuration d'origine (commit `ff7bc3c`) : 5,308 s
    (5,173 – 5,377) contre 5,586 s (5,331 – 5,607), −5,0 %, étendues qui se recouvrent ;
    puis 5,153 s (5,101 – 5,165) contre 5,574 s (5,422 – 5,772), −7,6 %, étendues
    disjointes (`variantes/nightly-exemple-cold-threads8.json`, sa reprise, contre
    `variantes/nightly-exemple-cold-temoin.json` et sa reprise) ; les deux dans le bruit
    (16,4 %) ;
  - frontal parallèle, charge « moteur » : six paires, toutes plus lentes de 6 à 15 %,
    toutes dans le bruit de la charge (`variantes/nightly-moteur-*-threads8*.json` et
    leurs témoins ; les dernières, `…-final.json`, reprises sur `25c918e`) ;
  - Cranelift : voir plus haut.
- **Bilan** : sur le squelette, la nightly ne gagne rien de lisible : ni seule, ni avec
  le frontal parallèle, ni avec Cranelift. Le canal stable est le défaut en vigueur
  (DEC-045) ; le mainteneur décide sur ces chiffres, à la porte de P0. **À remesurer en P1**. Non mesurés,
  faute de travail à faire sur le squelette : `-Zshare-generics`, `-Zembed-metadata=no`,
  `feature-unification = "workspace"`, et les autres options instables de la fiche.

**Profil release (tâche 8, T-BUILD-1, DEC-067 ; fiche, « Profil release »).**

- **Le profil imposé compile.** Exemple : 5,475 s à froid
  (`variantes/exemple-release-cold-apple-m1.json`), 2,112 s (2,040 – 2,176) après une
  ligne changée (`variantes/exemple-release-incremental-apple-m1.json`). Le profil
  `profiling`, qui en hérite, n'a pas été chronométré.
- **Symboles** (`symboles-release-profiling.txt`) : en release, aucun symbole du moteur ni
  de l'exemple ; restent des fonctions du système importées et quatre symboles du client
  C++ de Tracy. Le profil `profiling` garde ses symboles ; ses tables de lignes restent
  dans les fichiers objets du dossier de build : déplacé sans lui, un exécutable
  `profiling` perd ses numéros de ligne, pas ses noms de fonctions.
- **Écart à DEC-067** : l'exécutable release garde 68 chemins de fichiers source, dont 3
  sous le dossier personnel de qui l'a construit (même fichier). Voir §13.
- **Non vérifié** : que les zones Tracy aient besoin des symboles du profil `profiling`.
  Les zones portent leur propre fichier et leur ligne, et l'échantillonnage des piles est
  coupé.

**Arbres de travail et cache (tâche 11, DEC-062 ; fiche, « Arbres de travail »).**

- **Décision : pas de cache de build partagé entre arbres pour l'instant.**
- **Chiffres** : le premier build d'un arbre neuf est approché par la mesure à froid,
  faite dans une copie à un chemin fixe, registre de Cargo chaud. C'est une
  approximation : 0,611 s pour la charge « moteur », 4,454 s pour la charge « exemple »
  (`build-time-moteur-cold.json`, `build-time-exemple-cold.json`, commit `25c918e`). Il
  n'y a rien à amortir.
- **Raison** : un dossier de build partagé sérialiserait les builds des lots qui tournent
  en parallèle ; `sccache` ne met en cache ni les crates compilées en incrémental ni
  celles qui passent par l'éditeur de liens (§8).
- **Non mesuré** : `sccache`, un dossier de build partagé, le clonage APFS. **La question
  se repose en P1**, avec les premières dépendances externes, et se tranche chiffres à
  l'appui **avant P2**, où arrivent les grosses dépendances.

### 3.6 Contrôles et CI

- **Un seul script, `tools/check.sh`**, déroule tous les contrôles d'un lot. Étapes par
  défaut : `fmt`, `clippy`, `clippy-all-features`, `test`, `test-all-features`, `doc`,
  `conformity`, `deny`, `crate-graph`, `release`. Étapes lancées seulement quand on les
  nomme : `advisories` (données vivantes), `build-time-tool` (trois builds, occupe la
  machine) et `bench` : les projets de `bench/`, hors du workspace (format, lints, tests,
  licences avec le `deny.toml` de la racine, la bibliothèque de maths de Trillion3D
  exclue) ; la CI ne la lance pas, puisque les boucles de `prep-maths` lisent cette
  bibliothèque par un lien qui n'existe que sur la machine de mesure ; un projet sans
  ce lien est dit « NOT VERIFIED ». Une étape qui échoue n'arrête pas les autres ; le statut final est 0, 1 ou 2.
- **Avertissements refusés par Cargo**, `CARGO_BUILD_WARNINGS=deny` (stable depuis Cargo
  1.97), et non plus par `RUSTFLAGS`, qui remplaçait les options de `.cargo/config.toml`.
- **La CI appelle le même script**, étape par étape. Elle suit `rust-toolchain.toml`,
  `.cargo/config.toml` et les profils sans les surcharger. Seule exception :
  l'installation de `cargo-deny` abaisse le profil release, pour cet outil seulement.
- **Quand la CI tourne (DEC-089)** : sur un push de `main` et sur une demande de fusion,
  nulle part ailleurs. Les contrôles d'un lot doivent donc refuser ce que la CI refusera.
  Cinq différences restent : `advisories`, `build-time-tool`, `bench`, que seule la
  machine de mesure lance, Linux et Windows, et
  l'environnement de la CI, qui pose `CARGO_TERM_COLOR=always` (l'usage des workflows
  Rust sur GitHub) quand les contrôles locaux ne posent rien. Cette dernière a coûté le
  premier passage de la CI de fin de chantier : un test de `xtask` cherchait un texte nu
  dans le journal d'un build que la CI colore. Il fixe depuis la couleur du build qu'il
  lit ; un test ne dépend pas de l'environnement de qui le lance.
- **Six jobs** : conformité, licences et graphe ; avis de sécurité, à part, car il peut
  rougir sans commit ; format ; lints, tests et documentation ; profil release ; outil de
  mesure de bout en bout. Les trois derniers tournent sur macOS, Linux et Windows :
  douze exécutions par push.
- **Build instrumenté compilé en CI** (`--all-features`). La seule feature d'aujourd'hui
  compile sur les trois systèmes ; le script dit quoi changer le jour où une feature sera
  liée à une plateforme. *Remplacé par le §15 (§15.3) : la liste des features se
  calcule par système, depuis les marques des manifestes (DEC-117).*
- **L'outil de mesure tourne en CI**, un essai par mesure. Aucun de ses chiffres n'est une
  mesure : les fichiers s'appellent `<mesure>.not-a-measure.json`, gardés 7 jours.
- **`cargo-deny`** est installé par `cargo install`, version 0.21.0 écrite une seule fois
  dans `ci.yml`.
- **`.gitattributes`** (`* text=auto eol=lf`) : un script extrait avec des fins de ligne
  Windows ne se lance pas.
- **`deny.toml`** : liste blanche inchangée (DEC-061) ; `all-features = true` ;
  `unused-allowed-license = "allow"`, car la liste vaut pour toute la stack ;
  `allow-wildcard-paths = true` : une crate non publiée peut nommer une dépendance par son
  chemin sans version. Ce que cela laisse passer est refusé par `crate-graph` (§3.3).
- **Coût d'une CI de dépôt privé : non mesuré.** Une minute sur macOS décompte dix
  minutes du forfait, une minute sur Windows deux
  (https://docs.github.com/en/billing/managing-billing-for-github-actions/about-billing-for-github-actions).
  La CI de P0 a trois jobs macOS et trois jobs Windows par push.

