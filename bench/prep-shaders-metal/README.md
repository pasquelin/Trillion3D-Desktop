# Banc — prep-shaders-metal

Banc préparatoire B-GPU-8 de la spec des shaders et des pipelines
(`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/`, §3.3, §12, §14 ; ligne
de `docs/specs/P3-rendu-3d-editeur-et-personnages/324-shaders-banc-chaine-vers-metal/`). Il compare
les chaînes vers Metal dont l'outil est admis, sur les mêmes sources Slang, sans GPU. Il ne lie
aucune crate du moteur : il lance des programmes tiers (`slangc`, `spirv-cross`, les outils Metal
d'Apple).

**Il compare et ne choisit pas.** Il ne déclare aucune chaîne gagnante. Choix du mainteneur du
2026-12-21 : les chaînes admises restent jusqu'à la ligne 235 (spec 332). Cette ligne mesure leur
vitesse sur le GPU, puis choisit.

| | |
|---|---|
| **Critères couverts** | aucun critère chiffré de `05-criteres-chiffres.md` ; B-GPU-8 (comparaison sans GPU des chaînes de Metal, §3.3 de la spec des shaders ; le choix revient à la ligne 235, spec 332), T-GPU-8 (chaque chaîne sait-elle écrire une fonction de tuile), EX-4 (octets identiques d'une compilation à l'autre), EX-12 (disposition scalaire) ; EX-16 (une chaîne par plateforme) : préparé ici, tranché à la ligne 235 |
| **Chantier d'introduction** | P3 (banc préparatoire de la spec des shaders, avant `shader-build-L1`) |
| **Commande** | depuis la racine du dépôt, arbre propre : `cargo run --locked --manifest-path bench/prep-shaders-metal/Cargo.toml --target-dir target/bench/prep-shaders-metal --` |
| **Comptes exacts sans le Mac** | le contrôle `.github/workflows/shader-chains.yml`, à chaque envoi d'une branche `lot/bench-prep-shaders-metal…` ; il ne publie aucune durée |
| **Sortie** | `bench/resultats/P3/prep-shaders-metal.json` ; un essai (`--trial`) écrit sous `bench/resultats/brut/prep-shaders-metal/` |
| **Durée** | estimation d'un essai, pas une mesure : un tour compile 108 cas. L'essai du 2026-12-21 (commande ci-dessus suivie de `--trial`, un tour, commit `8a53e5eb3`) a donné 23,6 s de compilation (somme des temps), machine chargée, 18 cas de la chaîne 3 arrêtés à leur échec (corrigé au commit `aa5f2deef`). Un essai plus ancien donnait 40 s par tour de 90 cas. Estimation : environ 50 s par tour, 17 tours par défaut (2 d'échauffement, 15 gardés), soit environ 14 min ; plus la pause de 60 s après la préparation et l'attente d'une machine calme (au plus 600 s) |

## Deux parties : les comptes exacts et les durées

| Partie du résultat | Contenu | Où elle vaut |
|--------------------|---------|--------------|
| `exact` | fonctions refusées, octets, instructions, empreinte du code, disposition, lecture de la tuile, fonction de tuile | sur toute machine qui a les mêmes versions d'outils (`tools`) |
| `durations` | temps de compilation, par cas et par outil, et leur comparaison | sur la machine du résultat seulement |

- **Comptes exacts.** GitHub les produit. Le contrôle lance un essai de deux tours, puis publie
  `exact` seul (fichier `prep-shaders-metal-exact` et tableau du passage).
- **Durées.** Une machine de GitHub ne vaut pas mesure (`docs/regles/08-machine-de-reference.md`).
  Lance la commande ci-dessus sur le Mac, sans `--trial`, machine au calme et sur secteur.
- **Outils du contrôle.** `slangc` 2026.24 : archive publiée, empreinte SHA-256 vérifiée.
  `spirv-cross` : compilé depuis le commit `9386697e` de l'étiquette `vulkan-sdk-1.4.370.0`. Les
  outils de Metal sont ceux de l'image de GitHub : le contrôle ne les télécharge pas. Leur version
  peut donc différer de celle du Mac ; `tools` la dit.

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
- la sonde `tile` : la chaîne écrit-elle une fonction de tuile, c'est-à-dire un noyau dont un
  argument est un `imageblock` (la mémoire de la tuile), marqué `air.imageblock` dans l'AIR. Une
  chaîne qui n'en écrit pas : le résultat le dit, avec la raison, sans échec du banc (voir
  « Fonction de tuile ») ;
- l'empreinte des octets de la bibliothèque à chaque tour : sont-ils les mêmes d'une compilation à
  l'autre (EX-4).

**Ce qu'il ne mesure pas :**

- la chaîne (4), Slang → DXIL par DXC → convertisseur d'Apple. Elle attend la question 7 de la
  spec des shaders (DXC) et la lecture de la licence du convertisseur. Le résultat la dit « non
  mesurée », sans rien conclure contre elle. Une reprise du banc la mesurera une fois admise ;
- la vitesse sur le GPU de chaque bibliothèque : mesurée à la ligne 235 (spec 332), choix du
  mainteneur du 2026-12-21 ;
- la couverture de rust-gpu 0.11.0 (seconde partie de B-GPU-8), qui attend la question 5 ;
- le temps de création du pipeline par le pilote (B-GPU-7, `bench/prep-gpu-pipelines`).

## Scène ou charge

Six sondes Slang, dans `shaders/` :

| Sonde | Points d'entrée | Ce qu'elle porte |
|-------|-----------------|------------------|
| `alu` | `alu_main` (calcul, 64 fils) | boucle de calcul, son nombre de tours en constante de spécialisation (64 par défaut) |
| `layout` | `layout_main` (calcul) | structure `{ float3 a; float3 b; float c; }` dans un tampon lu, un tampon écrit et le bloc des données poussées |
| `fetch` | `fetch_main` (fragment) | lecture de la cible courante par une entrée de sous-passe |
| `tile` | `tile_main` (calcul, 8 × 8 fils) | une fonction de tuile, écrite au plus près de ce que Slang permet : les pixels de la tuile gardés dans la mémoire du groupe |
| `bindless` | `bindless_main` (calcul) | accès d'un tampon par son adresse sur la carte, lue dans la table des ressources (liaison 0), bloc des données poussées en liaison 2 : la convention de liaison du moteur |
| `material` | `material_vertex`, `material_fragment` | une matière simple : positions lues par le shader, une texture et son échantillonneur, lumières lues dans une boucle, lobe spéculaire |

Trois chaînes (numéros de la spec des shaders, §3.3) :

| N° | Nom | Étapes |
|:--:|-----|--------|
| 1 | `slangc-metallib` | `slangc -target metallib -capability <capacité> <niveau de Slang>` |
| 2 | `slangc-msl-metal` | `slangc -target metal -capability <capacité> <niveau de Slang>`, puis `metal -std=<langage> -mmacosx-version-min=<système> <niveau de Metal> -fno-strict-aliasing -c`, puis `metallib` |
| 3 | `slangc-spirv-cross-metal` | `slangc -target spirv -fvk-use-scalar-layout -fvk-use-entrypoint-name <niveau de Slang>`, puis par point d'entrée `spirv-cross --msl --msl-version <version> --msl-framebuffer-fetch [--msl-decoration-binding] --entry <nom> --stage <étape>` et `metal … -c` (mêmes options que la chaîne 2), puis `metallib` |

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

**La convention de liaison du moteur sous la chaîne 3.** Le moteur lie les ressources en 0, les
échantillonneurs en 1, les données poussées en 2. `slangc` garde ces numéros sous Metal
(`register(bN)` devient `[[buffer(N)]]`). Sans option, `spirv-cross` numérote les ressources dans
leur ordre : sous la sonde `bindless`, le bloc des données poussées prenait `[[buffer(0)]]` et la
table `[[buffer(1)]]`. L'option `--msl-decoration-binding` garde chaque liaison comme indice : la
table en 0, le bloc en 2, comme la chaîne 1. Le banc la donne à la sonde `bindless` seulement,
la seule écrite selon la convention. Les autres sondes laissent Slang numéroter leurs ressources
et gardent leurs données poussées dans un bloc de constantes poussées, sans liaison. Avec
l'option, `spirv-cross` met ce bloc en `[[buffer(0)]]`, avec la première ressource, et `metal` le
refuse (lu sur la machine de mesure le 2026-12-21, sondes `alu`, `layout`, `material`).

**Fonction de tuile.** Une fonction de tuile est le noyau d'un pipeline de tuile. Elle lit et
écrit les pixels de sa tuile par un argument `imageblock`. Le banc lit dans l'AIR de la sonde
`tile` si un argument porte `air.imageblock`. Lu sur la machine de mesure le 2026-12-21 (essai au
commit `8a53e5eb3`) : aucune des trois chaînes n'en écrit, pour aucune version ni aucun niveau.
Les raisons, écrites aussi dans le résultat (`tile_function_why_not`) :

| Chaîne | Pourquoi elle n'écrit pas de fonction de tuile |
|--------|-----------------------------------------------|
| 1 et 2 | `slangc` 2026.24 ne connaît aucune étape de tuile (`slangc -h stage`) ni aucun type `imageblock`. Il refuse la lecture de la tuile hors d'un fragment (erreur E36107). Un type déclaré pour Metal par l'utilisateur n'est pas repris en argument. Une source Slang ne peut donc pas écrire une fonction de tuile : la sonde compile en noyau de calcul. |
| 3 | `spirv-cross` 1.4.370.0 n'écrit aucune fonction de tuile (`spirv-cross --help-msl`). SPIR-V porte le travail d'une tuile seulement par l'extension `SPV_QCOM_tile_shading`, que `spirv-cross` ne traduit pas vers Metal. `slangc` n'en écrit pas non plus (raison des chaînes 1 et 2). |

La spec des shaders (T-GPU-8) dit : si la chaîne retenue ne sait pas écrire un shader de tuile, la
recette de tuile est bloquée et dite. Le banc donne ce fait ; il ne retire aucune promesse.

Outils lus sur la machine de mesure le 2026-12-21 : `slangc` 2026.24 ; `metal` et `metallib`
32023.928 (chaîne d'outils Metal 27.3) ; `spirv-cross` 1.4.370.0 (Homebrew, du 2026-12-02).
Le résultat écrit les versions lues à chaque passage.

## Protocole

- Build : le programme du banc, profil `dev`, niveau de CPU par défaut de la cible (il ne mesure
  pas son propre code) ; commit : celui de l'arbre, écrit dans le résultat (`commit`). Les outils
  mesurés sont les programmes publiés par leurs auteurs, lancés tels quels : leur niveau de CPU
  est celui de leur build publié.
- Machine : la partie « machine » de `bench/shared/` (verrou, refus d'un compilateur ou d'un
  programme mesuré qui tourne, pause, attente d'une machine calme, conditions avant et après,
  pression thermique). Le banc refuse de partir si `slangc`, `spirv-cross`, `metal` ou `metallib` tourne déjà.
- Un tour compile chaque cas une fois (chaîne × version × niveau × sonde, 108 cas par défaut), dans un ordre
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
comprise ou un texte vide arrête le passage (code 2). Ceux de la partie « machine » sont dans
`bench/shared/src/lib.rs`.

| Réglage | Valeur du banc | Défaut | Pourquoi il diffère |
|---------|----------------|--------|---------------------|
| `T3DD_PREP_SHADERS_METAL_CHAINS` | les trois | `slangc-metallib,slangc-msl-metal,slangc-spirv-cross-metal` | — |
| `T3DD_PREP_SHADERS_METAL_VERSIONS` | les deux | `metal3.1,metal4.0` | — |
| `T3DD_PREP_SHADERS_METAL_OPTIMIZATIONS` | les trois | `none,size,speed` | — |
| `T3DD_PREP_SHADERS_METAL_PROBES` | les six | `alu,layout,fetch,tile,bindless,material` | — |
| `T3DD_PREP_SHADERS_METAL_SAMPLES` | 15 | 15 (1 en essai) ; au moins 10 en mesure | — |
| `T3DD_PREP_SHADERS_METAL_WARMUP_ROUNDS` | 2 | 2 (0 en essai) | — |
| `T3DD_PREP_SHADERS_METAL_SEED` | 0x5EED5A9E | 0x5EED5A9E | — |
| `T3DD_PREP_SHADERS_METAL_SLANGC` | `slangc` | `slangc`, cherché dans le `PATH` | — |
| `T3DD_PREP_SHADERS_METAL_SPIRV_CROSS` | `spirv-cross` | `spirv-cross`, cherché dans le `PATH` | — |
| `T3DD_PREP_SHADERS_METAL_XCRUN` | `xcrun` | `xcrun`, qui trouve `metal`, `metallib`, `metal-objdump` | — |

Niveau de rendu : sans objet.

## Métriques

Par cas, dans `durations.cases` :

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `compile_ms` | ms | temps écoulé de toutes les étapes d'une compilation, lancements compris ; dispersion sur les tours gardés |
| `tool_ms` | ms | même temps, par outil (`slangc`, `spirv-cross`, `metal`, `metallib`), ses étapes additionnées |

Par cas, dans `exact.cases` :

| Métrique | Unité | Définition exacte |
|----------|-------|-------------------|
| `refused_functions` | noms | points d'entrée absents de la bibliothèque : la chaîne échoue (`failure` dit pourquoi) ou les omet |
| `library_bytes` | octets | taille de la bibliothèque Metal |
| `library_bytes_same_every_round` | oui ou non | une seule empreinte des octets de la bibliothèque sur tous les tours ; `null` après une seule compilation, qui ne prouve rien |
| `air.entry_instructions` | nombre | lignes d'instruction de l'AIR de chaque point d'entrée (lignes indentées du corps, sans commentaire ni étiquette) |
| `air.all_instructions` | nombre | même compte sur toutes les fonctions du module |
| `air.code_hash` | empreinte | FNV-1a 64 bits du texte de l'AIR, lignes du fichier et nom de l'initialiseur retirés |
| `air.function_constants` | oui ou non | sonde `alu` : le module déclare `!air.function_constants` |
| `air.layout` | octets | sonde `layout` : octets du type pointé par chaque argument du point d'entrée, mémoire du device (tampons) et mémoire constante (bloc des données poussées) ; `*_scalar` vrai si tous valent 28 ; `null` si le banc ne sait pas lire le type d'un argument |
| `air.tile_read` | oui ou non | sonde `fetch` : un argument porte `air.render_target` (lecture de la cible dans la tuile) |
| `air.tile_function` | oui ou non | sonde `tile` : un argument porte `air.imageblock` (une fonction de tuile) |

Par chaîne, version et niveau, toutes les sondes ensemble :

- `exact.chains` : toutes les sondes compilent, fonctions refusées, octets, octets identiques à
  chaque tour, instructions des points d'entrée, les quatre lectures. Une somme vaut `null` quand
  une fonction manque : elle ne compte jamais pour zéro. `tile_function_why_not` dit pourquoi la
  chaîne n'écrit pas de fonction de tuile. Ce texte est lu à la main le 2026-12-21, pour les
  versions qu'il nomme ; le passage ne le relit pas.
- `durations.chains` : somme des temps médians.

Un cas qui échoue à un tour, même tard, ne garde ni compte ni temps : `failure` dit pourquoi. Les
autres cas continuent. Une bibliothèque écrite que `metal-objdump` ne lit pas arrête le banc :
le banc ne sait pas alors si le défaut vient de la chaîne ou du lecteur.

Par paire de chaînes :

- `exact.comparisons` : même code AIR ou non, instructions des points d'entrée, octets.
- `durations.comparisons` : verdict de la règle du bruit sur le temps.

## Comparaison avec l'app de référence

Sans objet : banc préparatoire, sans scène `cmp-*`.

## Format du résultat

Le JSON de `bench/shared/` : machine, OS, commit, commande, date, réglages, conditions avant et
après, charge. Sous `result` : `tools` (versions lues), `chain_chosen` (aucune : le choix revient à
la ligne 235), `exact`, `durations`, `designed_not_measured_here` (la chaîne (4), la vitesse sur le
GPU, rust-gpu, le temps de création du pipeline par le pilote, les hôtes autres que macOS).

## Seuils

| Métrique | Seuil | Source |
|----------|-------|--------|
| octets d'une compilation à l'autre | identiques | spec des shaders, EX-4 (`same_sources_same_package_bytes`) |
| disposition des tampons lus par indice | scalaire (28 octets) | spec des shaders, §3.3 et §3.7 |
| fonction de tuile | un argument `air.imageblock` dans l'AIR de la sonde `tile` | spec des shaders, T-GPU-8 ; sinon la recette de tuile est bloquée et dite |

Le banc ne choisit pas et ne déclare aucune gagnante. Le rapport de la spec 324 lit le résultat
et compare. La ligne 235 (spec 332) mesure la vitesse sur le GPU et choisit la chaîne (choix du
mainteneur du 2026-12-21).

## Licences des outils lancés

Le banc lance ces outils comme programmes. Il n'en lie aucun et n'en livre aucun. Licences lues
le 2026-12-21 :

| Outil | Licence | Source lue |
|-------|---------|------------|
| `slangc` 2026.24 | Apache-2.0 avec exception LLVM (`SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception`) | fichier `LICENSE` de l'archive publiée ; dépôt [shader-slang/slang](https://github.com/shader-slang/slang) |
| `spirv-cross` 1.4.370.0 | Apache-2.0 | fichier `LICENSE` du paquet Homebrew ; dépôt [KhronosGroup/SPIRV-Cross](https://github.com/KhronosGroup/SPIRV-Cross) |
| `metal`, `metallib`, `metal-objdump` (chaîne d'outils Metal 27.3), `xcrun` | licence de Xcode : « Xcode and Apple SDKs Agreement » (identifiant `EA2002` de `LicenseInfo.plist`) | `Xcode.app/Contents/Resources/en.lproj/License.rtf`. Le §2.2 A (i) permet d'employer les outils de développement de Xcode pour essayer et développer un logiciel, sur un ordinateur Apple. Le §2.7 interdit de les redistribuer et de les lancer sur un autre matériel. La chaîne d'outils Metal, téléchargée par Xcode, n'a aucun fichier de licence à elle. |

## Sources officielles

Lues le 2026-12-24, à la version exacte des outils quand la source en a une.

| Fait | Source |
|------|--------|
| Les niveaux `-O0` à `-O3` de `slangc` ; `-capability` ajoute des capacités à une cible ; `-fvk-use-scalar-layout` met les tampons en disposition scalaire pour SPIR-V ; `-fvk-use-entrypoint-name` garde le nom du point d'entrée | [options de `slangc`, v2026.24](https://github.com/shader-slang/slang/blob/v2026.24/docs/command-line-slangc-reference.md) |
| La liste des étapes de `slangc` n'a aucune étape de tuile | même page, section « stage » |
| Sous Metal : `register(bN)` devient `[[buffer(N)]]` ; `SubpassInput` devient `[[color(N)]]`, dans un fragment seulement ; une constante de spécialisation devient une `function_constant` | [guide de Slang pour Metal, v2026.24](https://github.com/shader-slang/slang/blob/v2026.24/docs/user-guide/a2-02-metal-target-specific.md) |
| `--msl-version <MMmmpp>`, `--msl-framebuffer-fetch`, `--msl-decoration-binding` de `spirv-cross` | [`main.cpp`, commit 9386697e](https://github.com/KhronosGroup/SPIRV-Cross/blob/9386697ee5848b5244ebd39009568822a9d915bb/main.cpp) |
| Le texte `spirv_msl.cpp`, qui écrit Metal, ne nomme ni `TileShading` ni `TileAttachment` | [`spirv_msl.cpp`, commit 9386697e](https://github.com/KhronosGroup/SPIRV-Cross/blob/9386697ee5848b5244ebd39009568822a9d915bb/spirv_msl.cpp) |
| Un shader de tuile est une fonction de calcul ou de fragment lancée dans une passe de rendu ; il lit et écrit la mémoire de la tuile par un `imageblock` | [Apple, rendu par tuiles](https://developer.apple.com/documentation/metal/tailor-your-apps-for-apple-gpus-and-tile-based-deferred-rendering) |
| Metal 3.1 part de macOS 14.0, Metal 4.0 de macOS 26.0 | [Apple, `version3_1`](https://developer.apple.com/documentation/metal/mtllanguageversion/version3_1), [`version4_0`](https://developer.apple.com/documentation/metal/mtllanguageversion/version4_0) |

Apple ne documente ni le texte de l'AIR, ni les marques `air.*`, ni l'option `-d` de
`metal-objdump`. Le banc s'appuie sur ce que la machine de mesure a montré.

## Pièges connus

- Le `spirv-cross` de Homebrew ne dit pas son commit (`--revision` le laisse vide) : le résultat ne
  porte que sa date de compilation. Lis la version par `brew list --versions spirv-cross`.

- Le premier lancement d'un outil le lit sur le disque : l'échauffement l'écarte.
- `xcrun` cherche ses outils à chaque appel : le banc les trouve une fois (`xcrun -f`) et lance le
  chemin trouvé.
- La chaîne 1 lance elle-même le compilateur de Metal : son temps ne se coupe pas par outil.
- Un fichier de nom différent change les octets de la bibliothèque : chaque cas compile toujours
  dans le même dossier, aux mêmes noms.
- Une autre compilation sur la machine (un agent, un contrôle complet) fausse les temps : la partie
  « machine » refuse de partir et relève la charge.
