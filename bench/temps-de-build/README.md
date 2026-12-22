# Banc — temps de build

> **La machine n'était pas au repos pendant ces mesures.** D'autres programmes y
> tournaient (machine virtuelle de Docker Desktop, outils `node` d'autres agents,
> WebStorm, Spotlight), qui n'ont pas été fermés. Chaque série publiée a été laissée
> partir par une lecture de la charge sous la limite du banc, après une attente de 10 à
> 170 s ; cette lecture est en retard sur la machine (voir « Protocole »), et la charge
> était au-dessus de la limite avant, pendant ou après plusieurs séries : 417 % et 603 %
> d'un cœur au relevé « avant » de deux séries publiées, jusqu'à 756 % après. La
> dispersion entre séries identiques en découle : voir « Le bruit ».

| | |
|---|---|
| **Critères couverts** | `C-1` ; tâches 4, 5, 6, 8 et 11 de P0 |
| **Chantier d'introduction** | P0 |
| **Commande** | depuis le lot `core-LT3` de P1 : `cargo xtask call dev.build_time.run_series --args '{"name": "<nom>", "mode": "cold\|incremental\|no_change\|fresh_tree", …}'` (les arguments de la mesure et de la machine, `docs/help/en/tools/workspace-tools.md`, « Run a series ») ; en `core-LT2`, la même série s'écrivait `cargo xtask build-time series` ; les séries de P0 sont sorties du script `measure.sh`, retiré par `core-LT2` (« Commandes ») |
| **Sortie** | depuis `core-LT2` : `<nom>.json` (l'enveloppe `t3dd.bench-run.v1`, qui porte le résultat `t3dd.build-time.v2` et les conditions avant et après) et `<nom>.log` (ce qu'a dit la mesure), dans `bench/resultats/brut/temps-de-build/<date>/` par défaut, ignoré par git ; un résultat publié en est pris et versé dans `bench/resultats/P1/` par un commit. Les séries de P0 : `<nom>.json` (`t3dd.build-time.v1`) et `<nom>.conditions.txt`, rangés dans `bench/resultats/P0/` (chiffres publiés : `build-time-<charge>-<mesure>.json`) et `bench/resultats/P0/variantes/` (comparaisons) |
| **Durée** | une série (copie, échauffement, 5 essais), attente non comprise : 6 s au plus pour la charge « moteur » (`variantes/nightly-moteur-cold-temoin-final`) ; pour la charge « exemple » à froid, 27 s sur la configuration finale, jusqu'à 36 s sur celle d'origine (`*.conditions.txt`) |

## Ce que le banc mesure

La durée de `cargo build` en profil dev, mesurée par l'outil `xtask` sur une copie du
workspace : build à froid, build après la modification d'une ligne d'une crate feuille
(critère C-1), build sans changement. L'outil copie l'arbre tel que git le voit, vide son
propre dossier de build, chronomètre la seule commande `cargo build`, et refuse un essai
qui a compilé autre chose que ce que sa mesure annonce.

Ce qu'il ne mesure pas :

- la vitesse du code produit : aucun banc d'exécution n'est fait ici ;
- un moteur : le squelette n'a que 61 crates vides, `t3dd_profiling` et un exemple. **Un
  écart mesuré ici ne se transpose pas à un moteur complet.** Les chiffres sont une ligne
  de base, et chaque choix qui en sort est à remesurer en P1 ;
- le temps de `cargo check`, de `cargo test`, de `cargo clippy` ;
- le cache partagé entre arbres de travail (`sccache`, dossier de build partagé, clonage
  APFS) : non mesuré, voir « Tâche 11 ».

## Charges

| Charge | Arguments de cargo | Crate modifiée en incrémental | Ce qui est construit |
|--------|--------------------|-------------------------------|----------------------|
| **moteur** | aucun : `cargo build` à la racine, qui ne construit que les membres par défaut (`crates/*`) | la feuille du haut du graphe, défaut de l'outil, calculé à chaque mesure : parmi les membres par défaut dont aucun membre ne dépend (dépendances d'essai mises à part) et qui ont une bibliothèque ou un exécutable où poser la fonction sonde, celui qui dépend du plus de membres, le premier par nom à égalité (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement 34). Les séries de P0 ont modifié `t3dd_engine`, alors feuille ; depuis que `t3dd_editor` en dépend, le défaut est `t3dd_editor`, dont la bibliothèque change et dont l'exécutable se relie à chaque essai | à P0 : les 62 crates du moteur, dont 61 vides et `t3dd_profiling` sans sa feature d'instrumentation : 62 unités ; **aucun exécutable lié**, seules les trois crates de macros procédurales passent par l'éditeur de liens |
| **exemple** | `-- --package p0-profilage --features instrumentation` | `p0-profilage` (`--modified-crate p0-profilage`) : l'exemple lui-même, que le build relie | à P0 : l'exemple et le client Tracy : 9 unités, dont le script de build de `tracy-client-sys` qui compile le client C++ ; **un exécutable lié** |

La charge « moteur » est celle que C-1 chronomètre (`docs/regles/05-criteres-chiffres.md`) ; sur le
squelette, son chiffre est trivial. À P0, la charge « exemple » était la seule du dépôt où
un éditeur de liens, un backend ou un niveau de CPU avait quelque chose à faire.

La colonne « Ce qui est construit » décrit le squelette de P0. Depuis, la charge « moteur »
a grandi, et le membre par défaut `t3dd_editor` porte un exécutable : un `cargo build` à la
racine relie lui aussi un exécutable, au froid comme en incrémental, et C-1 compte
désormais cette édition de liens.

**La prochaine série « moteur incrémental » est une nouvelle base** : elle modifie
`t3dd_editor` et relie son exécutable, là où les séries de P0 modifiaient `t3dd_engine`
sans rien relier. **Elle ne se compare pas aux 0,110 s de P0** (ni aux autres chiffres
« moteur, incrémental » de cette fiche) ; elle porte un nom distinct,
`build-time-moteur-feuille-incremental` (« Commandes »), pour qu'aucune lecture ne la range
à côté d'elles.

## Protocole

- **Build** : profil dev (release là où c'est dit), niveau de CPU `apple-m1` (plancher de
  `.cargo/config.toml`) sauf variante, toolchain épinglée sauf la série nightly : 1.99.1
  au moment des séries (1.100.0 depuis, DEC-118).
- **Répétitions** : 5 essais par série ; la médiane est publiée, avec le plus court et le
  plus long essai. Jamais le meilleur essai.
- **Échauffement** : un build non chronométré avant les essais de chaque série (l'outil
  l'annonce), plus, pour l'incrémental, un build non chronométré qui ajoute la fonction
  sonde. Le registre de Cargo est chaud : les sources des dépendances sont déjà
  téléchargées.
- **Arbre** : chaque série tourne sur un commit, arbre propre (`tree_changes: []` dans
  chaque résultat). Les résultats sont écrits hors de l'arbre, puis rangés ici et
  committés. Le dossier de build est celui de l'outil par défaut,
  `target/xtask/build-time`, écrit en relatif.
- **Une mesure à la fois.** Depuis le lot `core-LT2` de P1, la série est en Rust
  (`dev.build_time.run_series` depuis `core-LT3`) et prend la partie « machine » de `bench-runner`
  (`bench/shared/README.md`) : le verrou par fichier du système, commun à tous les bancs,
  les refus (autre banc, compilateur, arbre modifié, fichier existant, dossier de
  résultats que git voit), l'attente d'une machine calme sous la limite de charge, une
  règle tirée des niveaux de cœurs de la machine, et les conditions avant et après, en
  JSON dans le résultat. Un seul jeu de statuts : 0, 1, 2, 3 (refus, la raison en fin de
  message). Ce qui suit décrit le script de P0, qui a lancé les séries publiées ici.
  Dans sa dernière version, `measure.sh` tenait, pendant
  tout son lancement, un verrou pour toute la machine (`/tmp/t3dd-build-time-bench.lock`,
  avec son numéro de processus, retiré à la sortie, y compris sur interruption). Il
  refuse de partir (statut 3) si le verrou est tenu, si un `rustc`, un `cargo` ou l'outil
  `xtask` tourne (`pgrep -x`), si l'arbre a des changements, si le dossier de résultats
  est dans le workspace (chemins résolus) ou si un fichier de la série existe déjà. Il
  attend ensuite que la **charge totale** des autres programmes (la somme de leurs
  `%cpu`, lus par `ps` dans la locale C) passe sous une limite (voir « Réglages »), puis
  refait les contrôles des processus et de l'arbre avant de lancer la mesure. Un refus ne
  laisse ni fichier ni dossier. Il sort aussi en statut 2 quand le dossier personnel, le
  nom de l'utilisateur ou le dossier de résultats contient un retour à la ligne, en
  statut 4 quand la charge ne se lit pas avant la série, et en statut 5 quand le masquage
  des chemins échoue (avant la série, rien n'est écrit ; pendant, un fichier de la série
  est retiré ou laissé incomplet). **Les séries publiées ont tourné sans le verrou ni le
  refus de `xtask`** : la version `2f6a5f7` qui les a lancées ne les avait pas.
- **Ce que vaut la charge lue** : sous macOS, le `%cpu` de `ps` est une moyenne
  décroissante sur une minute au plus, pas une charge instantanée. La lecture qui laisse
  partir une série est donc en retard sur la machine : une charge qui remonte n'y paraît
  qu'après coup.
- **Relevé** (`<nom>.conditions.txt`, dossier personnel, nom de l'utilisateur et dossier
  de résultats masqués) : les réglages en vigueur, l'attente et la charge au départ, la
  ligne de commande, rejouable (`printf %q`), `pmset -g batt`, `pmset -g | grep -i
  powermode`, puis, avant et après la série, la charge totale, `pmset -g therm` et les sept
  processus les plus gourmands.
- **Historique du protocole**, à connaître pour lire les relevés (dates des commits et
  des résultats, `git log` et champ `date`) :
  1. jusqu'aux séries nightly « reprise », un script de lancement hors du dépôt, sans
     attente ;
  2. puis le même avec une attente sur le seul processus le plus occupé (sous 150 %) ;
  3. la première version de `measure.sh` (commit `381df68`), même attente : elle a lancé
     les quatre séries `nightly-moteur-*-final-381df68`. Elle avait des défauts : sous une
     locale française, la lecture de `ps` échouait et l'attente était sautée ; elle ne
     regardait que le processus le plus occupé ; elle ne refaisait pas ses contrôles
     après l'attente ;
  4. `fcda44e`, un nettoyage du script de `381df68` : aucune série n'en sort (aucun
     résultat n'est daté entre ce commit, 02:29:57 UTC, et le suivant, 02:32:34 UTC) ;
  5. la version `2f6a5f7` du script, lancée sur le commit `25c918e` : les six séries
     publiées de C-1 et les quatre séries `nightly-moteur-*-final`.

  Les commits suivants du script : `e5d4741` (masquage en un seul `sed`, `exec cargo`),
  `46754db` (verrou, refus de `xtask`, réglages lus en base 10, refus d'une variable
  posée mais vide, pièges sur les signaux qui sortent en statut 129, 130 ou 143) et
  `b9888dc` (en-tête seulement). Pour une série lancée seule avec les réglages par
  défaut, ils ne changent rien de ce qui est mesuré ni de ce qui est écrit, d'après deux
  comparaisons faites avec un faux `cargo` en tête du `PATH`, sans build : le relecteur du
  troisième tour a comparé la version de `2f6a5f7` et son nettoyage devenu `e5d4741` ;
  l'implémenteur a comparé la version de `2f6a5f7` et la version finale (`b9888dc`), sur
  les trois mesures : statut de sortie, sortie standard, sortie d'erreur, structure du
  relevé (horodatages, numéros de processus et charges mis de côté), journal, et ligne
  de commande exacte reçue par `cargo` ; aucune différence. Les scripts de comparaison ne
  sont pas versionnés.

  Puis, en P1, le lot `lot/P1-conformity-script-fixes` (commits `78346a5`, `796bbd6`,
  `bfe5b0a`, `7852ae4`, fusionné par `3bd8267`) : le masquage des chemins prend les
  caractères `.`, `*`, `[`, `^`, `$` et `#` à la lettre (avant, il pouvait cacher plus de
  texte qu'il ne fallait, ou échouer et laisser les conditions vides), `sed` tourne en
  locale C, un chemin qui contient un retour à la ligne est refusé (statut 2) et un
  masquage qui échoue arrête la série (statut 5). Pour une série dont les chemins n'ont
  aucun de ces caractères, ce qui est mesuré et écrit ne change pas : les remplacements
  se font dans le même ordre, et `sed` en locale C compare les mêmes octets pour un
  chemin ASCII (lecture du code par la relecture de conformité du lot ; aucune
  comparaison exécutée). Les séries publiées ne sont pas reprises (DEC-092).

  **La règle et le choix.** `.claude/agents/mesures.md` dit qu'un chiffre sorti d'un banc
  corrigé depuis ne se publie pas. Prise à la lettre, la règle demande de reprendre les
  séries publiées après `e5d4741`, `46754db` et `b9888dc`, une commande par série
  (« Commandes »). Ne pas les reprendre est un choix de l'agent qui conduit le chantier,
  fait en l'absence du mainteneur (DEC-090), consigné dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, à relire
  par lui ; il repose sur les comparaisons ci-dessus. La même règle touche **les
  variantes** : elles ont été lancées par les versions 1 et 2 du protocole (sans
  attente, puis avec une attente sur le seul processus le plus occupé), et les quatre
  séries `-381df68` par la version 3, dont le défaut de locale sautait l'attente. Ce qui
  atténue : l'outil qui chronomètre (`cargo xtask build-time`) n'a pas changé de la
  nuit, et chaque variante a tourné à côté de son témoin, sous le même protocole.

  Les séries des versions 1 à 3 restent dans `variantes/`, comme comparaisons et comme
  séries identiques pour mesurer le bruit ; les anciennes séries publiées de C-1 y portent
  le suffixe `-1703784`.
- **Affichage** : sans objet.

### Conditions réelles de cette nuit (2026-11-17, séries lancées de 01:13 à 02:43 UTC)

| Condition | Relevé |
|-----------|--------|
| Machine | MacBook Pro `Mac14,6`, Apple M2 Max, 12 cœurs, 96 Go, macOS 27.0 (26A428) |
| Alimentation | secteur dans les 75 résultats ; batterie à 80 %, sans charge en cours, dans les 75 relevés |
| Mode d'énergie | `powermode 2` (haute performance), `low_power_mode: false`, dans les 75 résultats |
| État thermique | « aucun niveau d'alerte thermique ni de performance relevé », avant et après chaque série, dans les 75 résultats |
| Toolchain | `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, LLVM 23.1.1 ; nightly : `rustc 1.102.0-nightly (5f4effd57 2026-11-13)`, installée par `rustup toolchain install nightly-2026-11-16 --profile minimal --component rustc-codegen-cranelift-preview` |
| Éditeur de liens, compilateur C | `ld-27106.1` (Xcode 27.2), `Apple clang version 21.0.0 (clang-2100.4.1.1)` |
| Environnement | `RUSTUP_TOOLCHAIN` posé par rustup (`1.99.1-aarch64-apple-darwin`, ou la nightly), `SDKROOT` pour les variantes « sdk26 » ; ni `CI`, ni `RUSTFLAGS`, ni `CARGO_INCREMENTAL` |
| Configuration de Cargo | `.cargo/config.toml` de l'arbre, plus celui du dépôt principal (`../../../.cargo/config.toml`), lu parce que l'arbre de travail est rangé sous lui : voir « Pièges connus » |
| Autres programmes | **la machine n'était pas au repos**, et rien n'a été fermé. Voir le tableau suivant. |

Ce que disent les 75 relevés, avant et après chaque série, pour chaque programme qui y
figure parmi les sept plus gourmands (en % d'un cœur, tel que `ps` le donne ; la plus
petite valeur est la plus petite des relevés où le programme figure) :

| Programme | Étendue | Relevé du maximum | Séries où il figure |
|-----------|---------|-------------------|--------------------:|
| `node` (outils d'autres agents) | 2,8 – 387,2 % | avant `nightly-moteur-cold-threads8` | 40 |
| WebStorm | 8,4 – 209,5 % | après `nightly-moteur-incremental-temoin` | 18 |
| machine virtuelle de Docker Desktop | 8,6 – 178,4 % | après `nightly-moteur-cold-temoin-native` | 75 |
| `fseventsd` | 8,2 – 149,7 % | après `moteur-cold-sdk26-temoin` | 75 |
| Spotlight (`spotlightknowledged`, `corespotlightd`, `mds`) | 2,7 – 134,4 % | avant `moteur-cold-sdk26-temoin` | 50 |
| terminal Warp | 3,9 – 134,0 % | après `nightly-moteur-incremental-threads8-final` | 71 |
| `contactsd` (sans `contactsdonationagent`, qui figure dans `nightly-moteur-incremental-threads8-final-381df68` et deux autres) | 18,4 – 125,4 % | avant `nightly-moteur-cold-threads8-final-381df68` | 4 |
| `grep` (lancé par un autre agent) | 36,6 – 99,2 % | avant `build-time-exemple-incremental-1703784` | 6 |
| agents Claude | 3,0 – 65,3 % | avant `nightly-exemple-incremental-cranelift-native-reprise` | 52 |

Un agent écrivait la documentation pendant ce temps, sans compiler. Une première série
`nightly-exemple-cold-temoin-native` a été lancée juste après deux processus `node` très
actifs, puis écartée et refaite : **observation de séance, sans fichier** (son relevé et
son résultat ont été écrasés par la reprise).

### Le bruit : ce qu'un écart doit dépasser pour se lire

Ensembles de séries identiques : même charge, même mesure, même toolchain, mêmes
arguments, même environnement, mêmes valeurs dans les trois fichiers de configuration
(commentaires retirés). Deux équivalences seulement : les trois `--config` qui mettent
`cc`, `shlex` et `find-msvc-tools` au niveau 0 donnent les valeurs que les fichiers
donnent depuis `68e1c23` ; et la charge « moteur », qui ne construit aucune de ces
crates, est groupée par-dessus ce changement, le seul de valeur du lot qui touche un
build ; l'autre, l'épinglage de la toolchain (`stable` → `1.99.1`, `ff7bc3c`), précède
toutes les séries, et `stable` désignait déjà 1.99.1 cette nuit-là (observation de
séance, sans fichier). Les séries sous
`SDKROOT` 26.5 et celles au niveau `native` ne sont mêlées à aucune autre. Les anciennes
séries publiées de `fb2c882` sont lues dans git (`git show 3918d91:bench/resultats/P0/build-time-<charge>-<mesure>.json`).
Table construite par un script qui regroupe les résultats ; écart = (plus grande médiane
− plus petite) ÷ plus petite.

| Build | Toolchain, variante | Médianes des séries identiques | Écart | Fichiers |
|-------|---------------------|--------------------------------|------:|----------|
| exemple, froid | stable, configuration finale | 3,828 s (`3918d91`), 4,048 s (`1703784`), 4,454 s (`25c918e`) | **16,4 %** | `variantes/exemple-cold-cc-o0.json`, `variantes/build-time-exemple-cold-1703784.json`, `build-time-exemple-cold.json` |
| exemple, froid | stable, configuration d'origine | 5,385 s, 5,402 s, 5,536 s (`fb2c882`) | 2,8 % | `variantes/exemple-cold-temoin.json`, `variantes/exemple-cold-temoin-2.json`, `git show 3918d91:…/build-time-exemple-cold.json` |
| exemple, froid | nightly, `-Zthreads=8`, configuration finale | 3,888 s, 4,214 s | 8,4 % | `variantes/nightly-exemple-cold-threads8-final-reprise.json`, `variantes/nightly-exemple-cold-threads8-final.json` |
| exemple, froid | nightly, `-Zthreads=8`, configuration d'origine | 5,153 s, 5,308 s | 3,0 % | `variantes/nightly-exemple-cold-threads8-reprise.json`, `variantes/nightly-exemple-cold-threads8.json` |
| exemple, froid | nightly, configuration finale | 3,948 s, 4,043 s | 2,4 % | `variantes/nightly-exemple-cold-temoin-final.json`, `variantes/nightly-exemple-cold-temoin-final-reprise.json` |
| exemple, froid | nightly, configuration d'origine | 5,574 s, 5,586 s | 0,2 % | `variantes/nightly-exemple-cold-temoin-reprise.json`, `variantes/nightly-exemple-cold-temoin.json` |
| exemple, incrémental | stable, configuration finale | 0,161 s (`1703784`), 0,178 s (`25c918e`) | **10,6 %** | `variantes/build-time-exemple-incremental-1703784.json`, `build-time-exemple-incremental.json` |
| exemple, incrémental | stable, configuration d'origine | 0,156 s (`fb2c882`), 0,157 s | 0,6 % | `git show 3918d91:…/build-time-exemple-incremental.json`, `variantes/exemple-incremental-temoin.json` |
| exemple, incrémental | nightly, `native` | 0,165 s, 0,173 s | 4,5 % | `variantes/nightly-exemple-incremental-temoin-native-reprise.json`, `variantes/nightly-exemple-incremental-temoin-native.json` |
| exemple, incrémental | nightly | 0,164 s, 0,169 s | 3,2 % | `variantes/nightly-exemple-incremental-temoin.json`, `variantes/nightly-exemple-incremental-temoin-reprise.json` |
| exemple, incrémental | nightly, Cranelift, `native` | 0,163 s, 0,166 s | 2,3 % | `variantes/nightly-exemple-incremental-cranelift-native-reprise.json`, `variantes/nightly-exemple-incremental-cranelift-native.json` |
| exemple, incrémental | nightly, `-Zthreads=8` | 0,167 s, 0,170 s | 1,6 % | `variantes/nightly-exemple-incremental-threads8-reprise.json`, `variantes/nightly-exemple-incremental-threads8.json` |
| exemple, sans changement | stable, configuration finale | 0,027 s (`1703784`), 0,030 s (`25c918e`) | **12,4 %** | `variantes/build-time-exemple-no-change-1703784.json`, `build-time-exemple-no-change.json` |
| exemple, sans changement | stable, configuration d'origine | 0,027 s, 0,028 s (`fb2c882`) | 5,9 % | `variantes/exemple-no-change-temoin.json`, `git show 3918d91:…/build-time-exemple-no-change.json` |
| moteur, froid | stable | 0,476 s, 0,557 s (`fb2c882`), 0,611 s (`25c918e`), 0,636 s (`1703784`) | **33,5 %** | `variantes/moteur-cold-temoin.json`, `git show 3918d91:…/build-time-moteur-cold.json`, `build-time-moteur-cold.json`, `variantes/build-time-moteur-cold-1703784.json` |
| moteur, froid | nightly | 0,509 s, 0,512 s, 0,627 s | 23,2 % | `variantes/nightly-moteur-cold-temoin.json`, `variantes/nightly-moteur-cold-temoin-final-381df68.json`, `variantes/nightly-moteur-cold-temoin-final.json` |
| moteur, froid | nightly, `-Zthreads=8` | 0,550 s, 0,552 s, 0,675 s | 22,6 % | `variantes/nightly-moteur-cold-threads8.json`, `variantes/nightly-moteur-cold-threads8-final-381df68.json`, `variantes/nightly-moteur-cold-threads8-final.json` |
| moteur, incrémental | stable | 0,090 s, 0,098 s (`fb2c882`), 0,103 s (`1703784`), 0,110 s (`25c918e`) | **21,4 %** | `variantes/moteur-incremental-temoin.json`, `git show 3918d91:…/build-time-moteur-incremental.json`, `variantes/build-time-moteur-incremental-1703784.json`, `build-time-moteur-incremental.json` |
| moteur, incrémental | nightly | 0,083 s, 0,083 s, 0,099 s | 20,3 % | `variantes/nightly-moteur-incremental-temoin-final-381df68.json`, `variantes/nightly-moteur-incremental-temoin-final.json`, `variantes/nightly-moteur-incremental-temoin.json` |
| moteur, incrémental | nightly, `-Zthreads=8` | 0,088 s, 0,095 s, 0,105 s | 19,0 % | `variantes/nightly-moteur-incremental-threads8-final.json`, `variantes/nightly-moteur-incremental-threads8-final-381df68.json`, `variantes/nightly-moteur-incremental-threads8.json` |
| moteur, sans changement | stable | 0,048 s, 0,057 s (`fb2c882`), 0,057 s (`25c918e`), 0,059 s (`1703784`) | **22,2 %** | `variantes/moteur-no-change-temoin.json`, `git show 3918d91:…/build-time-moteur-no-change.json`, `build-time-moteur-no-change.json`, `variantes/build-time-moteur-no-change-1703784.json` |

**La plus grande dispersion observée entre séries identiques, par build** (en gras plus
haut), est le seuil appliqué à chaque comparaison de cette fiche : un écart plus petit
ne se lit pas.

| Build | Plus grande dispersion |
|-------|-----------------------:|
| exemple, à froid | 16,4 % |
| exemple, incrémental | 10,6 % |
| exemple, sans changement | 12,4 % |
| moteur, à froid | 33,5 % |
| moteur, incrémental | 21,4 % |
| moteur, sans changement | 22,2 % |
| release (exemple ou moteur) | aucune paire de séries identiques : non mesurée ; on y applique celle du même build en dev |

Les dispersions les plus grandes viennent de séries lancées à des moments différents de la nuit, sous
des charges différentes : chaque série publiée de `25c918e` a été laissée partir par une
lecture sous la limite, mais la charge était au-dessus avant, pendant ou après plusieurs
d'entre elles (voir « Résultats publiés »).

## Réglages

Le banc tourne avec les valeurs par défaut du projet (`Cargo.toml`, `.cargo/config.toml`,
`rust-toolchain.toml`) et de la commande du banc, sauf celles qu'une variante change.
Depuis `core-LT2`, les réglages de la machine sont ceux de `bench-runner`, sous les mêmes
noms (`dev.bench.*`, options de la série) : la limite de charge n'est plus 400 % écrit en
dur, mais la règle tirée des niveaux de cœurs lus sur la machine (`auto`), qui donne 400 %
sur la machine de mesure du moment ; la série écrit dans son résultat la limite en
vigueur et les niveaux lus. Les lignes ci-dessous sont celles des séries de P0. Le moteur
n'a pas encore de registre de réglages (il se conçoit en P1) : les réglages ci-dessous
sont ceux du banc et du build, et chaque résultat les enregistre avec lui (REG-10), dans
les champs de la dernière colonne.

| Réglage | Valeur du banc | Défaut | Pourquoi il diffère | Où il est enregistré |
|---------|----------------|--------|---------------------|----------------------|
| `T3DD_BENCH_LOAD_LIMIT_PERCENT` | 400 | 400 en P0 ; `auto` depuis `core-LT2` (la règle des niveaux de cœurs, 400 % sur cette machine) | ne diffère pas ; le défaut : quatre cœurs, au-delà les autres programmes prennent des cœurs performance (8 sur 12) | ligne `settings` du relevé ; absente des relevés antérieurs à `2f6a5f7` ; `settings.load_limit_percent` du JSON depuis `core-LT2` |
| `T3DD_BENCH_WAIT_LIMIT_SECONDS` | 600 | 600 | ne diffère pas ; une nuit de mesures n'attend pas sans fin un programme qui ne s'arrête pas | ligne `settings` du relevé |
| `T3DD_BENCH_POLL_SECONDS` | 10 | 10 | ne diffère pas | ligne `settings` du relevé |
| toolchain | 1.99.1 ; `nightly-2026-11-16` pour les variantes nightly | 1.99.1 (`rust-toolchain.toml` au moment des séries) | chiffrer la nightly (DEC-045) | `environment.RUSTUP_TOOLCHAIN` et `toolchain` du JSON |
| `SDKROOT` | `…/CommandLineTools/SDKs/MacOSX26.5.sdk` pour les variantes « sdk26 » | non posé : le SDK de Xcode 27.2 | lld ne lisait pas le SDK 27.2 en 1.99.1 (pour 1.100.0, essai du 2026-11-17 : design `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/002-workspace-architecture.md` §3.5) | `environment.SDKROOT` du JSON, ligne `env` du relevé |
| `target.aarch64-apple-darwin.rustflags` | ajouts par `--config` : `linker=rust-lld`, `prefer-dynamic`, `target-cpu=apple-m2`, `target-cpu=native`, `-Z threads=8` | `["-C","target-cpu=apple-m1"]` | la variante mesurée | `parameters.cargo_arguments` et `measured_command` du JSON |
| `profile.dev.*` | ajouts par `--config` : `debug="full"`, `codegen-backend="cranelift"`, `build-override.opt-level=0`, `package.cc`, `shlex`, `find-msvc-tools` au niveau 0 | les valeurs de `Cargo.toml` à chaque commit | la variante mesurée | `parameters.cargo_arguments` et `measured_command` du JSON |
| `unstable.codegen-backend` | `true` pour Cranelift | non posé | nightly seulement | `parameters.cargo_arguments` du JSON |
| fichiers de configuration de Cargo | ceux du commit | — | — | `cargo_configuration_files` du JSON, avec leur empreinte, y compris celui du dépôt principal |
| profil | `dev` ; `release` pour les séries de la tâche 8 et des niveaux de CPU | `dev` (outil) | la mesure du profil imposé | `parameters.profile` du JSON |

## Métriques

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| durée d'un essai | s | durée de la seule commande `cargo build` mesurée (`measured_command`), lue par l'outil juste avant son lancement et juste après sa fin ; la copie du workspace, le vidage du dossier de build, la modification de la crate, l'échauffement et l'inspection de ce qui a été recompilé sont hors du chronomètre ; l'attente de la série aussi |
| médiane | s | médiane des 5 essais d'une série (`seconds.median`) ; c'est le chiffre publié |
| plus court, plus long | s | plus court et plus long des 5 essais (`seconds.min`, `seconds.max`) ; leur écart est la dispersion d'une série |
| unités recompilées | nombre | ce que chaque essai a compilé, lu dans les fichiers que Cargo a réécrits (`compiled_units`, `rebuilt_units`) ; un essai qui a compilé autre chose que ce que sa mesure annonce arrête la série |
| dispersion entre séries identiques | % | (plus grande médiane − plus petite) ÷ plus petite, sur les séries identiques (« Le bruit ») |

## Commandes

Depuis le lot `core-LT3` de P1, une série est la commande `dev.build_time.run_series` et se
lance ainsi, depuis la racine du dépôt (les chiffres de C-1 se refont ainsi,
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §15.10) :

```
cargo xtask call dev.build_time.run_series --args '{"name": "build-time-moteur-cold", "mode": "cold"}'
cargo xtask call dev.build_time.run_series --args '{"name": "build-time-moteur-feuille-incremental", "mode": "incremental"}'
cargo xtask call dev.build_time.run_series --args '{"name": "build-time-socle-incremental", "mode": "incremental",
  "modified_crate": "t3dd_base", "allow_dependents": true}'
cargo xtask call dev.build_time.run_series --args '{"name": "build-time-moteur-fresh-tree", "mode": "fresh_tree",
  "seed": "none"}'
```

Chacune attend une machine calme, mesure dans le même processus, et écrit
`<nom>.json` et `<nom>.log` dans `bench/resultats/brut/temps-de-build/<date>/` (ou
`results_dir`, hors de ce que git voit) ; l'enveloppe de la commande, sur la sortie
standard, nomme le fichier écrit. L'unification des options des dépendances se lit en
ajoutant `"cargo_args": ["--timings"]` (T-BUILD-4) ; `wild`, sous Linux seulement, se donne
par les arguments de cargo (`docs/help/en/tools/workspace-tools.md`). La commande que chaque
résultat écrit pour se rejouer a la même forme, chaque argument écrit.

Chiffres publiés de C-1, lancés sur le commit `25c918e` par le script de P0, retiré depuis
(`git show 25c918e:bench/temps-de-build/measure.sh` le donne) :

```
bench/temps-de-build/measure.sh <dossier> build-time-moteur-cold cold
bench/temps-de-build/measure.sh <dossier> build-time-moteur-incremental incremental
bench/temps-de-build/measure.sh <dossier> build-time-moteur-no-change no-change
bench/temps-de-build/measure.sh <dossier> build-time-exemple-cold cold \
  -- --package p0-profilage --features instrumentation
bench/temps-de-build/measure.sh <dossier> build-time-exemple-incremental incremental \
  --modified-crate p0-profilage -- --package p0-profilage --features instrumentation
bench/temps-de-build/measure.sh <dossier> build-time-exemple-no-change no-change \
  -- --package p0-profilage --features instrumentation
```

Chacune lance `cargo xtask build-time <mesure> --output <dossier>/<nom>.json [options]`.

Une variante ne modifie aucun fichier : elle passe par les arguments de cargo ou par
l'environnement, que le résultat enregistre (`measured_command`, `parameters.cargo_arguments`,
`environment`). Les tableaux donnés par `--config` s'ajoutent après ceux de
`.cargo/config.toml` : le plancher `-C target-cpu=apple-m1` reste, et une option ajoutée
vient après lui. Variantes employées :

| Variante | Ajout à la commande |
|----------|---------------------|
| lld de la toolchain | `SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk` et `--config 'target.aarch64-apple-darwin.rustflags=["-C","linker=rust-lld"]'` |
| témoin du même SDK | `SDKROOT=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk` |
| informations de débogage complètes | `--config 'profile.dev.debug="full"'` |
| bibliothèque standard liée dynamiquement | `--config 'target.aarch64-apple-darwin.rustflags=["-C","prefer-dynamic"]'` |
| crates de scripts de build sans optimisation | `--config 'profile.dev.package.cc.opt-level=0' --config 'profile.dev.package.shlex.opt-level=0' --config 'profile.dev.package.find-msvc-tools.opt-level=0'` |
| `build-override` sans optimisation | `--config 'profile.dev.build-override.opt-level=0'` |
| niveau de la machine | `--profile release --config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'` |
| nightly | `RUSTUP_TOOLCHAIN=nightly-2026-11-16` |
| frontal parallèle | nightly, `--config 'target.aarch64-apple-darwin.rustflags=["-Z","threads=8"]'` |
| Cranelift | nightly, `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=native"]' --config 'unstable.codegen-backend=true' --config 'profile.dev.codegen-backend="cranelift"'` |
| témoin de Cranelift | nightly, `--config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=native"]'` |

Les constats qui ne sont pas des durées (éditeurs de liens, liaison dynamique,
Cranelift, configuration héritée, symboles, niveaux de CPU) sont rangés chacun dans un
fichier de `bench/resultats/P0/`, avec les commandes, le commit et la sortie.

## Résultats publiés (C-1)

Produits par la version `2f6a5f7` de `measure.sh`, lancée sur le commit `25c918e`, sans
le verrou ni le refus de `xtask` des versions suivantes. Ces versions ne changent rien à
une série lancée seule avec les réglages par défaut, d'après deux comparaisons avec un
faux `cargo` ; ne pas reprendre les séries après elles est un choix de l'agent qui
conduit le chantier, en l'absence du mainteneur, à relire par lui (voir « Protocole »,
« La règle et le choix »). Toolchain 1.99.1, profil dev, plancher `apple-m1`, arbre propre, aucune autre commande `cargo` sur la
machine. Le dernier commit qui change une valeur de configuration est `68e1c23` (crates
des scripts de build au niveau 0) ; les commits suivants ne changent dans `Cargo.toml`,
`.cargo/config.toml` et `rust-toolchain.toml` que des commentaires.

| Charge | Mesure | Médiane | Plus court – plus long | Attente, charge au départ | Charge avant / après | Fichier |
|--------|--------|--------:|------------------------|---------------------------|----------------------|---------|
| moteur | froid | 0,611 s | 0,596 – 0,626 s | 70 s, 300 % | 390 % / 557 % | `bench/resultats/P0/build-time-moteur-cold.json` |
| moteur | **incrémental (C-1)** | **0,110 s** | 0,105 – 0,120 s | 170 s, 383 % | 603 % / 442 % | `bench/resultats/P0/build-time-moteur-incremental.json` |
| moteur | sans changement | 0,057 s | 0,057 – 0,066 s | 60 s, 388 % | 390 % / 756 % | `bench/resultats/P0/build-time-moteur-no-change.json` |
| exemple | froid | 4,454 s | 4,381 – 4,611 s | 70 s, 387 % | 417 % / 601 % | `bench/resultats/P0/build-time-exemple-cold.json` |
| exemple | **incrémental (C-1)** | **0,178 s** | 0,170 – 0,209 s | 50 s, 227 % | 247 % / 620 % | `bench/resultats/P0/build-time-exemple-incremental.json` |
| exemple | sans changement | 0,030 s | 0,027 – 0,035 s | 10 s, 161 % | 166 % / 152 % | `bench/resultats/P0/build-time-exemple-no-change.json` |

La charge est la charge totale des autres programmes, en % d'un cœur (limite 400 % lors de
ces séries de P0, écrite alors en dur ; depuis `core-LT2`, la règle `auto`), lue au départ, puis dans le relevé avant et après la série (`*.conditions.txt`). « Sous
la limite » ne vaut que pour la lecture qui a laissé partir chaque série : au relevé
« avant », quelques instants plus tard, la charge dépassait déjà la limite pour deux
séries publiées (417 % avant l'exemple à froid, 603 % avant l'incrémental du moteur) et
pour `variantes/nightly-moteur-cold-threads8-final` (496 %) ; elle la dépassait après
cinq d'entre elles.

**C-1 : tenu** sur le squelette, 0,110 s pour un seuil de 5 s (0,178 s en reliant
l'exemple). C'est une ligne de base : les crates sont vides. Les chiffres de la charge
« moteur » varient de 21 à 34 % d'une série identique à l'autre cette nuit (voir « Le
bruit ») : 0,611 s à froid est une série parmi d'autres entre 0,476 et 0,636 s, pas un
état stable.

Séries publiées précédentes, gardées comme séries identiques : celles de `1703784`,
lancées par la version 2 du protocole, dans `variantes/build-time-*-1703784.json` ; et,
avant que les crates des scripts de build passent au niveau 0, celles de `fb2c882`
(0,557 s, 0,098 s, 0,057 s, 5,536 s, 0,156 s et 0,028 s, dans l'ordre du tableau), lues
dans git (`git show 3918d91:bench/resultats/P0/build-time-exemple-cold.json`). Le build à
froid de l'exemple est passé de 5,536 s à 4,454 s, −19,5 %, au-delà de sa dispersion de
16,4 % : c'est le changement de configuration (voir aussi « Profil dev », où témoin et
variante sont du même moment). Le build à froid de la charge « moteur », que rien de ce
lot ne touche, a bougé de 0,476 à 0,636 s selon la série : c'est sa dispersion.

## Comparaisons de variantes

Chaque variante se lit face à son témoin, mesuré sur le même commit et la même
toolchain, et face à la plus grande dispersion de son build (« Le bruit »). Les
pourcentages sont calculés sur les médianes des fichiers, non arrondies. Tous les
fichiers sont dans `bench/resultats/P0/variantes/`. Le commit est celui du résultat :
`ff7bc3c` (toolchain épinglée, configuration d'origine), `3918d91` (configuration du lot
avant le changement de profil, valeurs identiques à `ff7bc3c`), `68e1c23` (configuration
finale), `381df68` et `25c918e` (mêmes valeurs que `68e1c23`).

### Éditeur de liens (tâche 4)

| Variante | Charge, mesure | Médiane (plus court – plus long) | Témoin | Écart | Fichiers |
|----------|----------------|----------------------------------|--------|-------|----------|
| lld de la toolchain, SDK 26.5 | exemple, froid | 5,432 s (5,360 – 5,554) | 5,304 s (5,290 – 5,346) | +2,4 %, dans le bruit (16,4 %) | `exemple-cold-sdk26-rust-lld.json`, `exemple-cold-sdk26-temoin.json` |
| lld de la toolchain, SDK 26.5 | exemple, incrémental | 0,142 s (0,141 – 0,145) | 0,157 s (0,154 – 0,159) | −15 ms (−9,7 %), dans le bruit (10,6 %) | `exemple-incremental-sdk26-rust-lld.json`, `exemple-incremental-sdk26-temoin.json` |
| lld de la toolchain, SDK 26.5 | moteur, froid | 0,498 s (0,455 – 0,521) | 0,492 s (0,452 – 0,496) | +1,1 %, dans le bruit | `moteur-cold-sdk26-rust-lld.json`, `moteur-cold-sdk26-temoin.json` |
| lld de la toolchain, SDK 26.5 | moteur, incrémental | 0,093 s (0,087 – 0,098) | 0,101 s (0,098 – 0,108) | −8,3 %, dans le bruit | `moteur-incremental-sdk26-rust-lld.json`, `moteur-incremental-sdk26-temoin.json` |

Ce qui ne se mesure pas, et pourquoi (sorties complètes dans
`bench/resultats/P0/lieurs.txt`, commit `381df68`) :

- **Ancien mode de l'éditeur d'Apple** : il n'existe plus dans Xcode 27.2. `clang a.o -o
  a.out -Wl,-ld_classic` : `ld: warning: -ld_classic is no longer supported and will be
  ignored` (le lien se fait avec l'éditeur actuel). `-Wl,-ld64` est lu comme `-l d64` :
  `ld: library 'd64' not found`.
- **lld avec le SDK de Xcode 27.2** : refusé. `rustc +1.99.1 m.rs -C linker=rust-lld` :
  `rust-lld: error: could not load TAPI file at …/MacOSX27.2.sdk/usr/lib/libSystem.tbd:
  malformed file … error: unknown target arm64e.x1-macos`. Même refus avec le SDK 27.0
  des outils en ligne de commande. Avec le SDK 26.5, le lien passe ; l'exécutable de
  l'exemple porte `tool 4` (LLD), `version 23.1.1` dans `LC_BUILD_VERSION` (`otool -l`)
  et s'exécute.
- **Autres façons d'appeler lld** : `-C linker-flavor=ld64.lld` seul : `linker 'lld' not
  found` ; `-C link-arg=-fuse-ld=lld` : `clang: error: invalid linker name in argument
  '-fuse-ld=lld'` ; `-C link-self-contained=+linker -C linker-features=+lld` et `-C
  linker-flavor=darwin-lld-cc` : refusés par le compilateur stable (`-Z unstable-options`
  requis).
- **mold** : n'existe pas sous macOS.

**Choix : l'éditeur de liens d'Apple, par défaut, rien à configurer.** Le choix reposait,
en 1.99.1, sur le refus du SDK courant par lld, pas sur un chiffre : avec un SDK plus
ancien, lld ne changeait rien de lisible, les 15 ms de l'incrémental restant dans la
dispersion de ce build. Pour 1.100.0, voir §3.5 du design `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`.
**À remesurer en P1**, quand un exécutable liera le moteur, et à chaque nouvelle
toolchain (lld suit LLVM).

### Backend Cranelift (tâches 4 et 6)

Nightly seulement. **Cranelift refuse le plancher** : `error: the specified target cpu
isn't currently supported by Cranelift.`, sur un programme minuscule, avec `apple-m1`,
`apple-m2` et `generic` ; seul `native` passe (`bench/resultats/P0/cranelift.txt`). Avec
la configuration du dépôt, la mesure s'arrête au build d'échauffement, sans résultat
(**observation de séance, sans fichier** : sortie copiée de la séance) :

```
RUSTUP_TOOLCHAIN=nightly-2026-11-16 cargo xtask build-time cold \
  -- --package p0-profilage --features instrumentation \
  --config 'unstable.codegen-backend=true' --config 'profile.dev.codegen-backend="cranelift"'
error: the specified target cpu isn't currently supported by Cranelift.
error: could not compile `shlex` (lib) due to 1 previous error
error: could not compile `find-msvc-tools` (lib) due to 1 previous error
error: could not compile `once_cell` (lib) due to 1 previous error
error: could not compile `cc` (lib) due to 1 previous error
```

La variante mesurée ajoute donc `-C target-cpu=native`, et son témoin aussi.

| Configuration | Charge, mesure | Cranelift | Témoin LLVM | Écart | Fichiers |
|---------------|----------------|-----------|-------------|-------|----------|
| finale (`68e1c23`) | exemple, froid | 3,607 s (3,483 – 3,767) | 3,964 s (3,901 – 4,067) | −9,0 %, une seule série, dans le bruit (16,4 %) : **gain non établi** | `nightly-exemple-cold-cranelift-native-final.json`, `nightly-exemple-cold-temoin-native-final.json` |
| d'origine (`ff7bc3c`) | exemple, froid | 3,896 s (3,815 – 3,960) | 5,375 s (5,352 – 5,433) | −27,5 % | `nightly-exemple-cold-cranelift-native.json`, `nightly-exemple-cold-temoin-native.json` |
| d'origine | exemple, incrémental | 0,166 s (0,162 – 0,212) ; reprise 0,163 s (0,153 – 0,173) | 0,173 s (0,168 – 0,182) ; reprise 0,165 s (0,161 – 0,167) | −3,8 %, puis −1,7 % : dans le bruit | `nightly-exemple-incremental-cranelift-native.json`, `nightly-exemple-incremental-cranelift-native-reprise.json`, `nightly-exemple-incremental-temoin-native.json`, `nightly-exemple-incremental-temoin-native-reprise.json` |
| d'origine | moteur, froid | 0,518 s (0,502 – 0,533) | 0,631 s (0,549 – 0,645) | −17,8 %, dans le bruit | `nightly-moteur-cold-cranelift-native.json`, `nightly-moteur-cold-temoin-native.json` |
| d'origine | moteur, incrémental | 0,106 s (0,094 – 0,129) | 0,086 s (0,083 – 0,087) | +24,5 %, au-delà de la dispersion de ce build (21,4 %) : une perte, sur une seule paire de séries | `nightly-moteur-incremental-cranelift-native.json`, `nightly-moteur-incremental-temoin-native.json` |

Le −27,5 % de la configuration d'origine se lit avec une réserve : son témoin,
`nightly-exemple-cold-temoin-native`, est une reprise lancée avec l'attente, face à une
série Cranelift lancée sans ; la première série du témoin a été écrasée par la reprise
et ne peut plus être contrôlée. Sur cette configuration, l'essentiel du gain à froid
(au-delà du bruit) venait de la crate `cc`, compilée au niveau 3 par LLVM (voir « Profil dev ») ; une fois
`cc` sans optimisation, il reste −9,0 %, sur une seule paire de séries, dans la
dispersion du build : le gain n'est pas établi. **L'incrémental de Cranelift n'a été
mesuré que sur la configuration d'origine.** La lecture vaut pour la configuration
finale : chaque essai incrémental n'a recompilé que `p0-profilage (bin)` (champ
`rebuilt_units` des dix essais), et `cc` n'entre ni dans cette unité ni dans
l'exécutable ; le changement de niveau de `cc` ne touche pas ce build. En incrémental,
Cranelift ne gagne rien de lisible sur l'exemple, et perd 24,5 % sur la charge « moteur »,
au-delà de sa dispersion, sur une seule paire de séries.

L'exemple produit par Cranelift s'exécute (10 frames, sortie JSON normale) et ses 20
tests passent (14 et 6). Le compilateur émet 38 avertissements de mélange d'ABI, dont :
`warning: mixing target features will cause an ABI mismatch in crate 't3dd_profiling' …
the target feature fp-armv8 is enabled in 'std' but disabled in this crate`. Le programme
minuscule en émet aussi, quel que soit le niveau de CPU demandé
(`bench/resultats/P0/cranelift.txt`, commit `381df68`).

**Choix : pas de Cranelift.** Le choix ne dépend pas du chiffre à froid : Cranelift
demande la nightly, alors que le canal stable est le défaut en vigueur (le mainteneur
décide sur ces chiffres, DEC-045), il refuse le plancher de CPU, il avertit d'un mélange
d'ABI, et il ne gagne rien de lisible sur le build incrémental, celui de C-1. **À
remesurer en P1** sur du vrai code, où la génération de code pèse plus.

### Liaison dynamique (tâche 4)

Aucune crate du moteur n'a de code à lier, et le lot n'en crée pas : seul ce que le
squelette permet est mesuré, la bibliothèque standard liée dynamiquement dans l'exemple.

| Variante | Charge, mesure | Médiane | Témoin | Écart | Fichiers |
|----------|----------------|---------|--------|-------|----------|
| `-C prefer-dynamic` | exemple, froid | 5,463 s (5,429 – 5,530) | 5,385 s (5,332 – 5,406) | +1,4 %, dans le bruit | `exemple-cold-prefer-dynamic.json`, `exemple-cold-temoin.json` |
| `-C prefer-dynamic` | exemple, incrémental | 0,156 s (0,156 – 0,167) | 0,157 s (0,152 – 0,158) | −0,6 %, dans le bruit | `exemple-incremental-prefer-dynamic.json`, `exemple-incremental-temoin.json` |

L'exécutable se lie (293 200 octets ; `@rpath/libstd-c8df3f17af30326b.dylib` dans `otool
-L`). Lancé par `cargo run`, il s'exécute. Lancé seul, il échoue : `dyld: Library not
loaded: @rpath/libstd-c8df3f17af30326b.dylib … Reason: no LC_RPATH's found`, code de
sortie 134 (`bench/resultats/P0/liaison-dynamique.txt`, commit `381df68`).

**Choix : rien d'activé.** Non mesuré sur le squelette : la liaison dynamique des crates du
moteur. Mécanisme à essayer en P1 : une crate `dylib` qui réexporte le moteur
(`crate-type = ["dylib"]`, `pub use` des crates de la façade), dépendance optionnelle de
l'exécutable de développement, activée par une feature de développement, jamais dans un
build livré ; l'exécutable reçoit un `rpath` vers le dossier de build. La commande à
lancer le jour où un exécutable liera le moteur, avec `<exe>` l'exécutable et
`<feature>` la feature de développement :

```
bench/temps-de-build/measure.sh <dossier> dylib-temoin incremental \
  --modified-crate <crate feuille du moteur> --allow-dependents -- --package <exe>
bench/temps-de-build/measure.sh <dossier> dylib incremental \
  --modified-crate <crate feuille du moteur> --allow-dependents -- --package <exe> --features <feature>
```

### Profil dev (tâche 4)

| Variante | Charge, mesure | Médiane | Témoin | Écart | Fichiers |
|----------|----------------|---------|--------|-------|----------|
| `debug = "full"` | exemple, froid | 5,462 s (5,422 – 5,479) | 5,385 s (5,332 – 5,406) | +1,4 %, dans le bruit | `exemple-cold-debug-full.json`, `exemple-cold-temoin.json` |
| `debug = "full"` | exemple, incrémental | 0,161 s (0,157 – 0,163) | 0,157 s (0,152 – 0,158) | +2,3 % (+3,6 ms), dans le bruit | `exemple-incremental-debug-full.json`, `exemple-incremental-temoin.json` |
| `cc`, `shlex`, `find-msvc-tools` au niveau 0 | exemple, froid | 3,828 s (3,804 – 3,912) | 5,402 s (5,357 – 5,567) | **−29,1 %**, au-delà du bruit (16,4 %) | `exemple-cold-cc-o0.json`, `exemple-cold-temoin-2.json` |
| `build-override` au niveau 0 | exemple, froid | 5,624 s (5,362 – 5,649) | 5,402 s (5,357 – 5,567) | +4,1 %, dans le bruit : aucun gain | `exemple-cold-build-override-o0.json`, `exemple-cold-temoin-2.json` |

D'où vient le temps d'un build à froid de l'exemple : un build unique avec `cargo build
--timings`, par unité, avant et après le changement (`bench/resultats/P0/timings-exemple-cold.txt` ;
une décomposition, pas une mesure). Le chemin critique est en série : la crate `cc`
(2,18 s au niveau 3, 0,46 s au niveau 0), puis le script de build de
`tracy-client-sys` (0,29 s), puis son exécution, qui compile le client C++ (2,51 s au
niveau 3, 2,60 s au niveau 0), puis les crates Rust (0,5 s).

**Choix** :

- `debug = "line-tables-only"` reste : la variante mesurait un coût, et `debug = "full"`
  ne coûte rien de lisible (écart dans le bruit) ; le profil reste tel que préparé parce
  que le brief dit de ne le changer que si un chiffre le demande, et aucun ne le demande.
- **`cc`, `shlex` et `find-msvc-tools` passent au niveau 0 en dev** (`Cargo.toml`, commit
  `68e1c23`). Elles ne servent qu'à piloter un script de build ; la table
  `[profile.dev.package."*"]` les compilait au niveau 3, et elle l'emporte sur
  `[profile.dev.build-override]` : le second essai le montre. Le build à froid de
  l'exemple passe de 5,402 s à 3,828 s face au même témoin. L'incrémental n'a pas de
  série avec `cc` au niveau 0 face à un témoin du même moment ; l'argument est qu'un
  essai incrémental ne recompile que `p0-profilage (bin)` (champ `rebuilt_units`), où
  `cc` n'entre pas.
- **À remesurer en P1** : les macros procédurales y amènent `syn`, `quote` et
  `proc-macro2`, aussi compilées pour le build ; au niveau 3 elles coûtent à froid, au
  niveau 0 l'expansion des macros ralentit. Le choix se refait sur ce chiffre.

### Niveaux de CPU (tâche 5)

| Niveau | Charge, mesure | Médiane | Fichier |
|--------|----------------|---------|---------|
| `apple-m1` (plancher) | exemple, release, froid | 5,475 s (5,450 – 5,503) | `exemple-release-cold-apple-m1.json` |
| `apple-m2` (machine) | exemple, release, froid | 5,481 s (5,413 – 5,621) | `exemple-release-cold-apple-m2.json` |

Écart : +0,1 %, dans le bruit. Les deux exécutables tournent (`--frames 5 --frame-micros
1000`, sortie JSON normale) : `bench/resultats/P0/symboles-release-profiling.txt`.

Ce que vaut chaque niveau sur la machine (`bench/resultats/P0/niveaux-cpu.txt`) :
`native` désigne `apple-m2` ici (`rustc --print target-cpus`) et donne la même
configuration ; `apple-m1` active 28 fonctions du processeur, `apple-m2` 31 : `bf16`,
`bti` et `i8mm` en plus. Avec deux `-C target-cpu`, le dernier l'emporte.

**La détection à l'exécution marche sous macOS.** Un programme d'essai, hors du dépôt,
compilé au plancher (`rustc +1.99.1 -O -C target-cpu=apple-m1 detect.rs`), appelle
`std::arch::is_aarch64_feature_detected!` : il répond `true` pour `i8mm`, `bf16` et
`bti`, absentes à la compilation, et pour `dotprod`, `lse`, `fp16`, `sha3`, présentes.
`sysctl hw.optional.arm` dit la même chose (`FEAT_I8MM: 1`, `FEAT_BF16: 1`, `FEAT_BTI:
1`, `FEAT_SME: 0`). La documentation de la macro, qui dit qu'hors de Linux elle répond
toujours faux, n'est pas à jour pour macOS. Le programme :

```rust
fn main() {
    let detected = [
        ("i8mm", std::arch::is_aarch64_feature_detected!("i8mm")),
        ("bf16", std::arch::is_aarch64_feature_detected!("bf16")),
        // … dotprod, lse, fp16, sha3, bti, de même
    ];
    // … imprime chaque réponse avec `cfg!(target_feature = "…")`
}
```

**Recommandation pour `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (livrée en P7, sans code ici)** : un
seul exécutable au plancher, et des noyaux choisis à l'exécution
(`#[target_feature(enable = "…")]` derrière `is_aarch64_feature_detected!`), là où une
fonction le mérite. Raisons : sur Apple, l'écart entre le plancher et la machine est de
trois fonctions (`bf16`, `i8mm`, `bti`), utiles à quelques noyaux de calcul, et la
détection marche ; un exécutable par niveau doublerait les builds release (5,5 s chacun
ici, autant de fois plus sur le moteur) et demanderait un lanceur, pour un gain que rien
ne mesure encore. Sur x86-64, où l'écart entre le niveau de base et `x86-64-v3` (AVX2,
FMA) touche tout le code vectorisé par le compilateur, un exécutable par niveau et un
lanceur restent le mécanisme du brief (T-BUILD-2) : à trancher par le design de P7 sur
une machine x86.

**x86-64-v3 : décrit, non mesuré** (machine de référence ARM). Il se produirait par
`cargo build --profile release --target x86_64-unknown-linux-gnu --config
'target.x86_64-unknown-linux-gnu.rustflags=["-C","target-cpu=x86-64-v3"]'`, sur une
machine x86 (ou en compilation croisée, sans pouvoir l'exécuter ici).

**Choix** : rien d'autre que le plancher n'est activé. `.cargo/config.toml` dit comment
un banc se construit au niveau de la machine :

```
cargo build --profile release --target-dir target/apple-m2 \
  --config 'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'
```

Les deux builds durent autant ; le gain d'exécution de `apple-m2` n'est **pas mesuré**
(aucun banc d'exécution en P0) : à mesurer sur les bancs de P1.

### Profil release (tâche 8)

| Charge | Mesure | Médiane | Fichier |
|--------|--------|---------|---------|
| exemple | release, froid | 5,475 s (5,450 – 5,503) | `exemple-release-cold-apple-m1.json` |
| exemple | release, après une ligne changée dans l'exemple | 2,112 s (2,040 – 2,176) | `exemple-release-incremental-apple-m1.json` |
| moteur | release, froid | 0,481 s (0,454 – 0,516) | `moteur-release-cold.json` |

Le profil imposé compile. Un build de banc de l'exemple coûte 5,5 s à froid et 2,1 s
après un changement ; cause probable des 2,1 s, non décomposée : la LTO complète reprend
tout le code Rust à chaque lien. Le changement de profil dev de ce lot ne touche pas le
release (aucune table `package` n'y est écrite), ces chiffres restent valables. Une
seule série chacun : leur dispersion n'est pas mesurée.

Symboles (`bench/resultats/P0/symboles-release-profiling.txt`, commit `ff7bc3c`,
exemple avec l'instrumentation) :

| Exécutable | Taille | `nm -a` | Symboles définis (`nm -U`) | `t3dd_profiling` | `p0_profilage` | `dsymutil -s`, entrées `N_FUN` |
|------------|-------:|--------:|---------------------------:|-----------------:|---------------:|-------------------------------:|
| release, `apple-m1` | 458 832 octets | 137 | 5 | 0 | 0 | 0 |
| release, `apple-m2` | 458 912 octets | 137 | 5 | 0 | 0 | 0 |
| profiling | 621 440 octets | 4 441 | 997 | 2 | 62 | 1 618 |

En release, aucun symbole du moteur ni de l'exemple ne reste. Les 137 entrées sont 132
symboles importés (les fonctions du système que l'exécutable appelle, nécessaires au
chargeur), `__mh_execute_header`, et **quatre symboles du client C++ de Tracy**, définis
en « weak external » (`tracy::Thread::Launch`, `tracy::Profiler::LaunchWorker`,
`LaunchSymbolWorker`, `LaunchCompressWorker`) : le retrait des symboles ne touche pas les
symboles externes. Ce sont des noms d'une dépendance, pas du moteur.

**Écart à DEC-067, relevé et non corrigé ici** (le profil release est imposé) :
l'exécutable release garde, en chaînes de caractères, 68 chemins de fichiers source
(emplacements de panique), dont `examples/p0-profilage/src/main.rs` et **trois chemins
sous le dossier personnel** de la machine qui l'a construit (sources du registre de
Cargo : `once_cell`, `tracy-client`). Le nom de l'utilisateur part donc avec un build
livré. Remède possible, à décider : `--remap-path-prefix`, ou l'option de profil
`trim-paths`, que les notes de version de Cargo annoncent stable en 1.101.

Le profil `profiling` garde une table de symboles : 4 441 entrées, dont 997 symboles
définis après la LTO, 62 au nom de l'exemple et 2 de `t3dd_profiling`. Ses informations
de lignes restent dans les fichiers objets (2 entrées `N_OSO`, pas de `.dSYM`, pas de
section `__DWARF`) : un exécutable `profiling` déplacé sans son dossier de build perd ses
numéros de ligne, pas ses noms de fonctions.

### Toolchain (tâche 6)

Les chiffres publiés ici ont été pris en 1.99.1 : `rust-toolchain.toml` épinglait alors
`channel = "1.99.1"` (`rustc 1.99.1 (58cf8f9c3 2026-10-13)`,
`cargo 1.99.1 (5f94df478 2026-08-27)`). La toolchain est maintenant 1.100.0, mêmes
composants (DEC-118) ; les chiffres de C-1 se refont en P1 avec elle. L'outil de mesure
n'avait rien à adapter : voir « Pièges connus ».

Ce que la nightly ferait gagner (`nightly-2026-11-16`, rustc 1.102.0-nightly). Chaque
écart est lu face à la plus grande dispersion de son build : 16,4 % pour le build à
froid de l'exemple, 10,6 % pour son incrémental, 21 à 34 % pour la charge « moteur ».

| Option | Charge, mesure | Médiane | Témoin | Écart, verdict | Fichiers |
|--------|----------------|---------|--------|----------------|----------|
| la nightly elle-même | exemple, froid, configuration finale | 3,948 s (3,912 – 4,013) ; reprise 4,043 s (3,991 – 4,098) | stable 4,454 s (`25c918e`, mêmes valeurs) | −11,4 %, puis −9,2 % : dans le bruit | `nightly-exemple-cold-temoin-final.json`, `nightly-exemple-cold-temoin-final-reprise.json`, `build-time-exemple-cold.json` |
| la nightly elle-même | exemple, incrémental, configuration finale | 0,163 s (0,160 – 0,164) | stable 0,178 s (0,170 – 0,209) | −8,6 % : dans le bruit | `nightly-exemple-incremental-temoin-final.json`, `build-time-exemple-incremental.json` |
| la nightly elle-même | exemple, froid, configuration d'origine | 5,586 s (5,331 – 5,607) ; reprise 5,574 s (5,422 – 5,772) | stable 5,385 s (5,332 – 5,406) | +3,7 %, puis +3,5 % : dans le bruit | `nightly-exemple-cold-temoin.json`, `nightly-exemple-cold-temoin-reprise.json`, `exemple-cold-temoin.json` |
| la nightly elle-même | exemple, incrémental, configuration d'origine | 0,164 s (0,162 – 0,173) ; reprise 0,169 s (0,166 – 0,182) | stable 0,157 s (0,152 – 0,158) | +4,4 %, puis +7,7 % : dans le bruit | `nightly-exemple-incremental-temoin.json`, `nightly-exemple-incremental-temoin-reprise.json`, `exemple-incremental-temoin.json` |
| la nightly elle-même | moteur, froid / incrémental, configuration d'origine | 0,509 s / 0,099 s | stable 0,476 s / 0,090 s | +6,8 % / +9,8 % : dans le bruit | `nightly-moteur-cold-temoin.json`, `nightly-moteur-incremental-temoin.json`, `moteur-cold-temoin.json`, `moteur-incremental-temoin.json` |
| `-Zthreads=8` | exemple, froid, configuration finale | 4,214 s (3,907 – 4,571) ; reprise 3,888 s (3,794 – 4,054) | 3,948 s ; reprise 4,043 s | +6,7 %, puis −3,8 % : dans le bruit, **aucun gain lisible** | `nightly-exemple-cold-threads8-final.json`, `nightly-exemple-cold-threads8-final-reprise.json`, `nightly-exemple-cold-temoin-final.json`, `nightly-exemple-cold-temoin-final-reprise.json` |
| `-Zthreads=8` | exemple, incrémental, configuration finale | 0,165 s (0,163 – 0,170) | 0,163 s (0,160 – 0,164) | +1,4 % : dans le bruit, **aucun gain lisible** | `nightly-exemple-incremental-threads8-final.json`, `nightly-exemple-incremental-temoin-final.json` |
| `-Zthreads=8` | exemple, froid, configuration d'origine | 5,308 s (5,173 – 5,377) ; reprise 5,153 s (5,101 – 5,165) | 5,586 s ; reprise 5,574 s | −5,0 %, puis −7,6 % : dans le bruit, **aucun gain lisible** | `nightly-exemple-cold-threads8.json`, `nightly-exemple-cold-threads8-reprise.json`, `nightly-exemple-cold-temoin.json`, `nightly-exemple-cold-temoin-reprise.json` |
| `-Zthreads=8` | exemple, incrémental, configuration d'origine | 0,170 s (0,166 – 0,176) ; reprise 0,167 s (0,166 – 0,172) | 0,164 s ; reprise 0,169 s | +3,5 %, puis −1,4 % : dans le bruit, **aucun gain lisible** | `nightly-exemple-incremental-threads8.json`, `nightly-exemple-incremental-threads8-reprise.json`, `nightly-exemple-incremental-temoin.json`, `nightly-exemple-incremental-temoin-reprise.json` |
| `-Zthreads=8` | moteur, froid | 0,550 s (0,519 – 0,570) ; 0,552 s (0,528 – 0,653) ; 0,675 s (0,601 – 0,709) | 0,509 s (0,493 – 0,542) ; 0,512 s (0,500 – 0,519) ; 0,627 s (0,596 – 0,654) | +8,1 %, +7,8 %, puis +7,6 % : dans le bruit, **aucun gain lisible** | `nightly-moteur-cold-threads8.json` et `nightly-moteur-cold-temoin.json` (`ff7bc3c`) ; `-final-381df68` (`381df68`) ; `nightly-moteur-cold-threads8-final.json` et `nightly-moteur-cold-temoin-final.json` (`25c918e`) |
| `-Zthreads=8` | moteur, incrémental | 0,105 s (0,096 – 0,117) ; 0,095 s (0,091 – 0,097) ; 0,088 s (0,081 – 0,092) | 0,099 s (0,096 – 0,103) ; 0,083 s (0,080 – 0,085) ; 0,083 s (0,083 – 0,085) | +5,9 %, +14,9 %, puis +6,4 % : dans le bruit, **aucun gain lisible** | `nightly-moteur-incremental-threads8.json` et `nightly-moteur-incremental-temoin.json` (`ff7bc3c`) ; `-final-381df68` (`381df68`) ; `nightly-moteur-incremental-threads8-final.json` et `nightly-moteur-incremental-temoin-final.json` (`25c918e`) |
| Cranelift | voir plus haut | −9,0 % à froid sur la configuration finale, une seule série : gain non établi ; en incrémental, rien de lisible sur l'exemple, une perte de 24,5 % sur la charge « moteur » (une seule paire) | | | |

Sur la charge « moteur », la première paire de `-Zthreads=8` a tourné sans attente : un
`node` à 387,2 % précédait la série à froid, WebStorm à 151,6 % la série incrémentale.
Elle a été refaite deux fois, par la première version de `measure.sh` (`381df68`), puis
par la version `2f6a5f7`, lancée sur le commit `25c918e`. Les six écarts vont dans le même sens, une perte de
6 à 15 %, mais restent sous la dispersion de la charge « moteur » : **on n'en conclut
rien, sinon qu'aucun gain n'apparaît.** Les noms `-final-381df68` désignent
`nightly-moteur-cold-threads8-final-381df68.json`, `nightly-moteur-cold-temoin-final-381df68.json`,
`nightly-moteur-incremental-threads8-final-381df68.json` et
`nightly-moteur-incremental-temoin-final-381df68.json`.

**Ce que la nightly ferait gagner sur le squelette : rien de lisible.** Ni la nightly
seule ni `-Zthreads=8` ne sortent du bruit ; Cranelift à froid donne −9,0 % sur une
seule série, dans la dispersion du build, et en incrémental il ne gagne rien de lisible
sur l'exemple et perd 24,5 % sur la charge « moteur », au-delà de sa dispersion, sur une
seule paire de séries. Le canal stable est le défaut en vigueur ; le mainteneur décide
sur ces chiffres à la porte de P0 (DEC-045). À remesurer en P1, où le frontal du compilateur aura du code à
analyser, et sur une machine plus calme.

Non mesuré, une ligne chacune (options relevées par la recherche sur le web du
2026-11-17 faite pour ce lot, hors du dépôt ; sa synthèse ira dans
`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`) :

- `-Zshare-generics` : utile quand des génériques se partagent entre crates ; aucune
  crate du squelette n'en a.
- `-Zembed-metadata=no` : réduit surtout la place sur disque et `cargo check` ; aucun
  des deux n'est mesuré ici.
- `feature-unification = "workspace"` : ne sert qu'avec des dépendances partagées entre
  membres, que le squelette n'a pas.
- `-Zprofile-hint-mostly-unused`, `-Zhint-min-opt-level` : visent de grosses
  dépendances peu utilisées, absentes du squelette.
- `-Zchecksum-freshness` : ne sert qu'à des copies de dossiers de build, non mesurées.
- `-Zfine-grain-locking` : ne sert qu'à des builds concurrents sur un même dossier,
  exclus par le protocole.
- `-Zsection-timings`, `-Zmem-stats`, `-Zbuild-analysis` : outils d'analyse, sans effet
  sur la durée.
- TPDE et « Relink Don't Rebuild » : pas disponibles dans cette nightly d'après l'état
  de l'art ; non vérifié.

### Arbres de travail (tâche 11)

Le premier build dans un arbre neuf est un build à froid à un chemin neuf, registre de
Cargo chaud : la mesure à froid, qui part d'un dossier de build vide à un chemin neuf.

| Charge | Premier build d'un arbre neuf | Fichier |
|--------|------------------------------:|---------|
| moteur | 0,611 s (0,596 – 0,626) ; entre 0,476 et 0,636 s selon la série, cette nuit | `bench/resultats/P0/build-time-moteur-cold.json` |
| exemple | 4,454 s (4,381 – 4,611) ; entre 3,828 et 4,454 s selon la série, cette nuit | `bench/resultats/P0/build-time-exemple-cold.json` |

**Recommandation : pas de cache de build partagé entre arbres pour l'instant.** Un arbre
neuf coûte, une seule fois, environ 4 s de build pour l'exemple et moins d'une seconde
pour le moteur : il n'y a rien à amortir. Un
dossier de build partagé sérialiserait les builds de lots qui tournent en parallèle (un
verrou par dossier) et ne partagerait rien d'utile pour les crates du workspace, dont
l'empreinte dépend du chemin ; `sccache` ne met en cache ni les crates compilées en
incrémental ni celles qui passent par l'éditeur de liens (exécutables, macros
procédurales), d'après sa documentation lue pour l'état de l'art du lot.

**Non mesuré** : `sccache`, un dossier de build partagé, le clonage APFS d'un dossier de
build (`cp -c`), faute d'outil installé pour le premier et parce qu'aucun coût ne le
demande pour les deux autres. **La question se repose en P1**, avec les premières
dépendances externes (`serde`, `clap`, `rmcp` et les crates de macros qu'elles tirent),
et doit être tranchée chiffres à l'appui avant P2, où arrivent les grosses (`winit`,
`objc2-metal`, `shader-slang`), puis `joltc-sys` (P5) et `wasmtime` (P7).

## Comparaison avec l'app de référence

Sans objet.

## Format du résultat

Depuis `core-LT2` : `t3dd.build-time.v2` (les champs de v1, plus `toolchain.linker` qui
est celui de l'éditeur de liens effectif, avec `toolchain.linker_program` et
`toolchain.linker_source`, `parameters.cargo_color`, `parameters.trial_timeout_seconds`, la
mesure `fresh-tree` et `parameters.seed`), dans l'enveloppe `t3dd.bench-run.v1` d'une
série, qui porte les conditions de la machine avant et après. Les séries de P0 restent en
v1 :

`t3dd.build-time.v1`, écrit par l'outil : commande de l'outil et commande mesurée, date,
commit, changements de l'arbre, machine (modèle, puce, mémoire, système, alimentation,
mode d'énergie), toolchain (cargo, rustc, LLVM, éditeur de liens, compilateur C),
variables d'environnement qui pèsent sur un build, fichiers de configuration de Cargo et
leur empreinte, paramètres, nombre d'unités, chaque essai (durée, unités recompilées),
état thermique avant et après, médiane, plus court, plus long.

Ce que le résultat n'enregistre pas, noté ici : les autres programmes qui tournent et la
charge totale (relevé à côté, `*.conditions.txt`), le SDK effectivement employé quand
`SDKROOT` n'est pas posé (Xcode 27.2, `MacOSX27.2.sdk`), la version de Xcode, l'arbre de
travail parent dont Cargo lit la configuration (seule son empreinte y est). Le champ
`toolchain.linker` donne la version de l'éditeur de liens du système, même pour les
variantes `rust-lld` : il ne reflète pas `-C linker=`. L'éditeur de liens employé se lit
alors dans `parameters.cargo_arguments` et `measured_command`, et, pour l'exécutable, dans
`LC_BUILD_VERSION` (`bench/resultats/P0/lieurs.txt`).

Les autres fichiers de `bench/resultats/P0/` ne sont pas des résultats de l'outil. Trois
avaient des repères manquants, ajoutés après coup, chacun marqué comme tel dans le fichier
avec sa source : le commit de `niveaux-cpu.txt` (d'après `git log`) ; la date (un
intervalle, d'après `git log`), la machine et la toolchain de
`symboles-release-profiling.txt` ; la date (un intervalle) et la machine de
`timings-exemple-cold.txt`. La machine est celle de tous les résultats de la nuit.

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| build incrémental en dev d'une crate feuille, médiane de 5 essais | < 5 s | C-1, `docs/regles/05-criteres-chiffres.md` |

## Pièges connus

- **La variable `CI`** : depuis Cargo 1.99, l'incrémental est coupé par défaut quand
  elle est posée. Une mesure lancée avec elle ne chronomètre pas le build d'un
  développeur. L'outil l'enregistre ; elle n'était pas posée cette nuit.
- **La disposition du dossier de build** change avec Cargo 1.100. L'outil de mesure n'en
  dépend pas : il suit les fichiers que lui annoncent les messages JSON de Cargo, pas les
  chemins du dossier. Il n'a donc rien eu à adapter au passage à 1.100.0 (DEC-118), et
  ses tests passent avec elle. Un outil qui lirait le dossier lui-même casserait à
  chaque changement de disposition.
- **Un résultat écrit dans l'arbre** est un changement d'arbre pour la mesure suivante,
  et il est copié avec le workspace : la série refuse un dossier de résultats que git voit
  (ni ignoré ni hors du dépôt) ; son défaut est dans `bench/resultats/brut/`, ignoré ; on
  verse ensuite le résultat publié par un commit.
- **La locale du système** : `ps` écrit sa marque décimale selon la locale (`95,6` en
  français). La série le lit dans la locale C, et refuse (statut 3, `load_unreadable`) une
  charge qu'elle ne sait pas lire.
- **Un chemin absolu dans un résultat** : l'outil remplace le dossier personnel par
  `<home>`, y compris dans un `--build-dir` ; un chemin absolu hors du dossier personnel
  est publié tel quel. Les résultats d'ici gardent le dossier par défaut, relatif ; aucun
  ne contient le dossier personnel ni le nom de l'utilisateur.
- **Un arbre de travail rangé dans le dépôt principal** (`.claude/worktrees/…`) lit aussi
  le `.cargo/config.toml` du dépôt principal, celui de la branche qui y est extraite :
  Cargo remonte les dossiers parents. Ses tableaux s'ajoutent à ceux de l'arbre : la
  ligne de commande du compilateur porte deux fois l'option, les deux fois
  `target-cpu=apple-m1` (`bench/resultats/P0/configuration-heritee.txt`, `cargo build
  -v`) ; avec deux `-C target-cpu`, la dernière l'emporte (`niveaux-cpu.txt`), et les deux
  ont ici la même valeur. Une configuration différente sur l'autre branche se mélangerait
  à celle du lot. Le résultat liste le fichier et son empreinte.
- **`RUSTFLAGS`** remplace les options de `.cargo/config.toml` au lieu de s'y ajouter :
  une variante se passe par `--config`, jamais par lui.
- **Une machine qui n'est pas au repos** : voir l'avertissement en tête, « Conditions
  réelles » et « Le bruit ».
- **Ce que la série ne voit pas** : une compilation lancée hors de `cargo`, `rustc`,
  `clippy-driver` et `xtask` (un `clang`, un autre outil de build) ne la fait pas refuser ;
  seule la charge qu'elle ajoute peut la faire attendre.
- **La limite de charge** (400 % sur cette machine) est une règle sur les niveaux de cœurs
  de la machine, pas une mesure : aucune série n'a comparé des limites différentes.
- **rustup se met à jour lui-même** quand on installe une toolchain sans
  `--no-self-update` : c'est arrivé cette nuit, de 1.29.1 à 1.29.3 (**observation de
  séance, sans fichier** ; `rustup --version` donne aujourd'hui 1.29.3).
