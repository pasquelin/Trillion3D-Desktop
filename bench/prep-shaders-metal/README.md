# Banc — prep-shaders-metal

Banc préparatoire B-GPU-8 de la spec des shaders et des pipelines
(`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/`, §3.3, §12, §14 ; ligne
de `docs/specs/P3-rendu-3d-editeur-et-personnages/324-shaders-banc-chaine-vers-metal/`). Il compare
les chaînes vers Metal dont l'outil est admis, sur les mêmes sources Slang. Il ne lie aucune crate
du moteur : il lance des programmes tiers (`slangc`, `spirv-cross`, les outils Metal d'Apple).

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `05-criteres-chiffres.md` ; B-GPU-8 (choix de la chaîne de Metal, §3.3 de la spec des shaders), EX-4 (octets identiques d'une compilation à l'autre), EX-12 (disposition scalaire), EX-16 (une chaîne par plateforme) |
| **Chantier d'introduction** | P3 (banc préparatoire de la spec des shaders, avant `shader-build-L1`) |
| **Commande** | depuis la racine du dépôt, arbre propre : `cargo run --locked --manifest-path bench/prep-shaders-metal/Cargo.toml --target-dir target/bench/prep-shaders-metal --` |
| **Sortie** | `bench/resultats/P3/prep-shaders-metal.json` ; un essai (`--trial`) écrit sous `bench/resultats/brut/prep-shaders-metal/` |
| **Durée** | environ 13 s par niveau d'optimisation et par tour sur la machine de mesure (30 compilations), soit environ 40 s par tour pour les trois niveaux (90 compilations) ; 17 tours par défaut (2 d'échauffement, 15 gardés), soit environ 11 min ; plus la pause de 60 s après la préparation et l'attente d'une machine calme (au plus 600 s) |

## Ce que le banc mesure

Pour chaque chaîne, chaque version du langage Metal, chaque niveau d'optimisation et chaque sonde : le temps de compilation,
étape par étape, et ce que la chaîne laisse dans la bibliothèque Metal.

Ce qu'il lit dans la bibliothèque, par son AIR (la forme intermédiaire de Metal, lue par
`metal-objdump -d`) :

- les instructions de chaque point d'entrée, et de tout le module ;
- l'empreinte du code (le nom du fichier retiré) : deux chaînes au même code donnent la même
  empreinte ;
- la sonde `alu` : la constante de spécialisation devient-elle une constante de fonction de Metal ;
- la sonde `layout` : les octets d'une structure à vecteurs de trois composantes, dans un tampon
  lu par indice et dans le bloc des données poussées (28 octets en disposition scalaire) ;
- la sonde `fetch` : le fragment lit-il sa cible dans la mémoire de la tuile (`[[color(0)]]`) ;
- l'empreinte des octets de la bibliothèque à chaque tour : sont-ils les mêmes d'une compilation à
  l'autre (EX-4).

Il lit aussi les étapes que `slangc` connaît (`slangc -h stage`) : existe-t-il une étape de tuile.

**Ce qu'il ne mesure pas :**

- la chaîne (4), Slang → DXIL par DXC → convertisseur d'Apple. Elle attend la question 7 de la
  spec des shaders (DXC) et la lecture de la licence du convertisseur. Le résultat la dit « non
  mesurée », sans rien conclure contre elle. Une reprise du banc la mesurera une fois admise ;
- la vitesse sur la carte de chaque bibliothèque. La spec nomme l'interface sûre de
  `t3dd_metal_bridge`. Ce pont ne prend que des paquets scellés par la clé de son build, et la
  convention de liaison arrive avec `shader-build-L1`. Un banc préparatoire ne lie aucune crate du
  moteur. Les instructions de l'AIR et l'empreinte du code en tiennent lieu ici ;
- la couverture de rust-gpu 0.11.0 (seconde partie de B-GPU-8), qui attend la question 5 ;
- le temps de création du pipeline par le pilote (B-GPU-7, `bench/prep-gpu-pipelines`).

## Scène ou charge

Cinq sondes Slang, dans `shaders/` :

| Sonde | Points d'entrée | Ce qu'elle porte |
|-------|-----------------|------------------|
| `alu` | `alu_main` (calcul, 64 fils) | boucle de calcul, son nombre de tours en constante de spécialisation (64 par défaut) |
| `layout` | `layout_main` (calcul) | structure `{ float3 a; float3 b; float c; }` dans un tampon lu, un tampon écrit et le bloc des données poussées |
| `fetch` | `fetch_main` (fragment) | lecture de la cible courante par une entrée de sous-passe |
| `bindless` | `bindless_main` (calcul) | accès d'un tampon par son adresse sur la carte, lue dans la table des ressources (liaison 0), bloc des données poussées en liaison 2 : la convention du moteur |
| `material` | `material_vertex`, `material_fragment` | une matière simple : positions lues par le shader, une texture et son échantillonneur, lumières lues dans une boucle, lobe spéculaire |

Trois chaînes (numéros de la spec des shaders, §3.3) :

| N° | Nom | Étapes |
|:--:|-----|--------|
| 1 | `slangc-metallib` | `slangc -target metallib -capability <capacité> <niveau de Slang>` |
| 2 | `slangc-msl-metal` | `slangc -target metal -capability <capacité> <niveau de Slang>`, puis `metal -std=<langage> -mmacosx-version-min=<système> <niveau de Metal> -fno-strict-aliasing -c`, puis `metallib` |
| 3 | `slangc-spirv-cross-metal` | `slangc -target spirv -fvk-use-scalar-layout -fvk-use-entrypoint-name <niveau de Slang>`, puis par point d'entrée `spirv-cross --msl --msl-version <version> --msl-framebuffer-fetch --entry <nom> --stage <étape>` et `metal … -c` (mêmes options que la chaîne 2), puis `metallib` |

Deux versions du langage Metal, les mêmes pour les trois chaînes :

| Version | Capacité de `slangc` | `-std` | Système minimal | `--msl-version` |
|---------|----------------------|--------|-----------------|-----------------|
| `metal3.1` | `metallib_3_1` | `metal3.1` | macOS 14.0 | 30100 |
| `metal4.0` | `metallib_4_0` | `metal4.0` | macOS 26.0 | 40000 |

Le système minimal est celui que `slangc` 2026.24 écrit lui-même dans la bibliothèque pour la même
capacité : les chaînes 2 et 3 visent la même cible que la chaîne 1.

Trois niveaux d'optimisation, les mêmes pour les trois chaînes : les choix de
`shader_build.compile.optimization` de la spec des shaders (`none` en développement, `speed` en
livraison, `size` à la demande).

| Niveau | Niveau de Slang | Niveau de Metal (chaînes 2 et 3) |
|--------|-----------------|----------------------------------|
| `none` | `-O0` | `-O0` |
| `size` | `-O1` | `-Os` |
| `speed` | `-O2` | `-O2` |

La chaîne 1 laisse `slangc` lancer lui-même le compilateur de Metal : elle ne choisit pas ses
options. Les chaînes 2 et 3 lui donnent celles que `slangc` lui donne. Elles ont été lues sur la
machine de mesure le 2026-12-21 : à `size` et à `speed`, l'AIR de la chaîne 1 et celle de la
chaîne 2 sont les mêmes, nom du fichier mis à part. `-fno-strict-aliasing` en fait partie. Sans ces
options, la chaîne 2 compilait au niveau par défaut de `metal`, la chaîne 1 à `-Os` : la
comparaison n'était pas à égalité. À `none`, les deux AIR diffèrent un peu ; `same_air_code` le dit.

Outils lus sur la machine de mesure le 2026-12-21 : `slangc` 2026.24 ; `metal` et `metallib`
32023.928 (chaîne d'outils Metal 27.3) ; `spirv-cross` 1.4.370.0 (Homebrew, du 2026-12-02).
Le résultat écrit les versions lues à chaque passage.

## Protocole

- Build : le programme du banc, profil `dev` (il ne mesure pas son propre code) ; les outils
  mesurés sont les programmes publiés par leurs auteurs, lancés tels quels.
- Machine : la partie « machine » de `bench/shared/` (verrou, refus d'un compilateur ou d'un
  programme mesuré qui tourne, pause, attente d'une machine calme, conditions avant et après,
  pression thermique). Le banc refuse de partir si `slangc`, `spirv-cross` ou `metal` tourne déjà.
- Un tour compile chaque cas une fois (chaîne × version × niveau × sonde, 90 cas par défaut), dans un ordre
  tiré de la graine à chaque tour, pour étaler la dérive de la machine sur toutes les chaînes.
- Chaque cas compile dans le même dossier à chaque tour, vidé avant : un nom de fichier ne change
  jamais d'un tour à l'autre. Le dossier est effacé à la fin.
- Chaque étape est un programme lancé et chronométré seul (temps écoulé, lancement compris), sans
  parallélisme : une compilation, un travail.
- Échauffement : 2 tours, écartés. Répétitions : 15 tours gardés ; médiane, quartiles, écart
  interquartile, p95, extrêmes publiés par cas et par outil.
- Comparer deux chaînes : règle du bruit de DEC-103 (`bench/shared/src/noise.rs`), entre deux
  chaînes de même version, même niveau et même sonde ; un écart dans le bruit s'écrit « in the
  noise ». Les instructions et les octets sont des comptes exacts, sans bruit.
- L'AIR est lue une fois par cas, à la première compilation réussie ; l'empreinte des octets à
  chaque tour, échauffement compris.
- Affichage : sans objet (rien n'est dessiné).

## Réglages

Chaque paramètre est une variable d'environnement, lue une fois avant tout ; une valeur mal
comprise arrête le passage (code 2). Ceux de la partie « machine » sont dans
`bench/shared/src/lib.rs`.

| Réglage | Valeur du banc | Défaut | Pourquoi il diffère |
|---------|----------------|--------|---------------------|
| `T3DD_PREP_SHADERS_METAL_CHAINS` | les trois | `slangc-metallib,slangc-msl-metal,slangc-spirv-cross-metal` | — |
| `T3DD_PREP_SHADERS_METAL_VERSIONS` | les deux | `metal3.1,metal4.0` | — |
| `T3DD_PREP_SHADERS_METAL_OPTIMIZATIONS` | les trois | `none,size,speed` | — |
| `T3DD_PREP_SHADERS_METAL_PROBES` | les cinq | `alu,layout,fetch,bindless,material` | — |
| `T3DD_PREP_SHADERS_METAL_SAMPLES` | 15 | 15 (1 en essai) ; au moins 10 en mesure | — |
| `T3DD_PREP_SHADERS_METAL_WARMUP_ROUNDS` | 2 | 2 (0 en essai) | — |
| `T3DD_PREP_SHADERS_METAL_SEED` | 0x5EED5A9E | 0x5EED5A9E | — |
| `T3DD_PREP_SHADERS_METAL_SLANGC` | `slangc` | `slangc`, cherché dans le `PATH` | — |
| `T3DD_PREP_SHADERS_METAL_SPIRV_CROSS` | `spirv-cross` | `spirv-cross`, cherché dans le `PATH` | — |
| `T3DD_PREP_SHADERS_METAL_XCRUN` | `xcrun` | `xcrun`, qui trouve `metal`, `metallib`, `metal-objdump` | — |

Niveau de rendu : sans objet.

## Métriques

Par cas (`cases`) :

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `compile_ms` | ms | temps écoulé de toutes les étapes d'une compilation, lancements compris ; dispersion sur les tours gardés |
| `tool_ms` | ms | même temps, par outil (`slangc`, `spirv-cross`, `metal`, `metallib`), ses étapes additionnées |
| `library_bytes` | octets | taille de la bibliothèque Metal |
| `library_bytes_same_every_round` | oui ou non | une seule empreinte des octets de la bibliothèque sur tous les tours |
| `air.entry_instructions` | nombre | lignes d'instruction de l'AIR de chaque point d'entrée (lignes indentées du corps, sans commentaire ni étiquette) |
| `air.all_instructions` | nombre | même compte sur toutes les fonctions du module |
| `air.code_hash` | empreinte | FNV-1a 64 bits du texte de l'AIR, lignes du fichier et nom de l'initialiseur retirés |
| `air.function_constants` | oui ou non | sonde `alu` : le module déclare `!air.function_constants` |
| `air.layout` | octets | sonde `layout` : octets du type pointé par chaque argument du point d'entrée, mémoire du device (tampons) et mémoire constante (bloc des données poussées) ; `*_scalar` vrai si tous valent 28 |
| `air.tile_read` | oui ou non | sonde `fetch` : un argument porte `air.render_target` (lecture de la cible dans la tuile) |

Par chaîne, version et niveau (`chains`) : toutes les sondes compilent, octets identiques à chaque tour,
somme des temps médians, somme des instructions des points d'entrée, les trois lectures.
Par paire de chaînes (`comparisons`) : verdict de la règle du bruit sur le temps, même code AIR ou
non, instructions des points d'entrée.

## Comparaison avec l'app de référence

Sans objet : banc préparatoire, sans scène `cmp-*`.

## Format du résultat

Le JSON de `bench/shared/` : machine, OS, commit, commande, date, réglages, conditions avant et
après, charge. Sous `result` : `tools` (versions lues), `slang_stages`, `chains`, `comparisons`,
`cases`, `designed_not_measured_here` (la chaîne (4), la vitesse sur la carte, rust-gpu, le
temps de création du pipeline par le pilote, les hôtes autres que macOS).

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| chaîne retenue | une seule chaîne de Metal reste, parmi les mesurées | spec des shaders, §3.3 et §12 (B-GPU-8), EX-16 |
| octets d'une compilation à l'autre | identiques | spec des shaders, EX-4 (`same_sources_same_package_bytes`) |
| disposition des tampons lus par indice | scalaire (28 octets) | spec des shaders, §3.3 et §3.7 |

Le banc ne choisit pas : le rapport de la ligne 324 lit le résultat et écrit le choix.

## Pièges connus

- Le premier lancement d'un outil le lit sur le disque : l'échauffement l'écarte.
- `xcrun` cherche ses outils à chaque appel : le banc les trouve une fois (`xcrun -f`) et lance le
  chemin trouvé.
- La chaîne 1 lance elle-même le compilateur de Metal : son temps ne se coupe pas par outil.
- Un fichier de nom différent change les octets de la bibliothèque : chaque cas compile toujours
  dans le même dossier, aux mêmes noms.
- Une autre compilation sur la machine (un agent, un contrôle complet) fausse les temps : la partie
  « machine » refuse de partir et relève la charge.
