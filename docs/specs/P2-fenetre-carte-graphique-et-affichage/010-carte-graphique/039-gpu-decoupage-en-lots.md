# gpu — 14. Découpage en lots (partie 1/6)
Index : [gpu.md](001-gpu-sommaire-et-validation.md)

## 14. Découpage en lots

**Règle de partage des fichiers.** Deux lots ne possèdent jamais le même fichier. Seules
exceptions, faites dans l'ordre des dépendances, et qui valent pour **toutes** les crates de
ce design, crates-frontière comprises : chaque lot ajoute **une ligne** `mod` dans le
`src/lib.rs` de sa crate, que le lot L1 de cette crate possède (par exemple `metal-pont-L2`
dans le `src/lib.rs` de `metal-pont-L1`) ; chaque lot de `t3dd_gpu` ajoute **une ligne**
d'enregistrement (ses commandes, ses réglages) dans `src/module.rs`, que `gpu-L1` possède.
Pour une crate-frontière, le lot L2 (et, par l'ancien texte `007-les-reponses-aux-questions-10-11-et-12-openxr` (archive), les lots `vulkan-pont-xr` et
`d3d12-pont-xr`, qui y ajoutent l'option `xr`, la dépendance `openxr` sous elle, et la ligne `mod`
de `src/xr.rs` sous elle) ajoute aussi, dans les fichiers du lot L1, **ses
réexportations** dans la façade de `src/lib.rs` (une ligne par fonction ou type de la surface
F1 à F34 qu'il écrit) et **les options d'`objc2-metal`** (ou de sa liaison) qu'il emploie, dans le
`Cargo.toml` de la crate (l'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 19). La seconde partie de `metal-pont-L1` ajoute
aussi l'étape `bridge-alloc` à `tools/check.sh` et son profil au `Cargo.toml` racine (§12 ;
L'ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive), ligne 23), une étape et un profil, comme une crate ajoute sa ligne au registre ;
elle ne touche `.github/workflows/ci.yml` que si elle fusionne après `levee-tooling`, pour y écrire
la ligne de l'étape dans le même commit (`008-modules-et-compilation/001-workspace-sommaire-et-validation.md` amendement [`017-essais-d-allocation-des-crates-frontiere-de-la-carte`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/017-essais-d-allocation-des-crates-frontiere-de-la-carte.md), point 3 ; amendement [`002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web`](../../P1-coeur-du-moteur/008-modules-et-compilation/amendements/002-relecture-de-lt1-profiling-full-et-liste-de-l-analyse-web.md)). **Chaque lot qui crée une crate-frontière** (`vulkan-pont-L1`, `d3d12-pont-L1`) ajoute
son `-p` à la commande de l'étape `bridge-alloc` de `tools/check.sh`, une ligne, dans le commit qui
crée la crate : l'étape ne nomme que les crates qui existent.
Chaque lot qui **crée une crate** ajoute en plus, en une ligne chacun : sa ligne dans
`tools/crates.tsv` (DEC-226), la crate aux membres et aux dépendances du workspace dans le
`Cargo.toml` racine, et la carte régénérée `docs/regles/16-decoupage-en-crates.md` (fichier produit par
`dev.crate_map.generate`, jamais écrit à la main). Le format des bandes est écrit **en
entier** par `gpu-L3` (tous les codes d'opération, y compris ceux que les réalisations
n'exécutent qu'ensuite : un code non encore encodé rend `gpu.path_blocked` avec la raison).
Les réglages d'un lot vivent dans un fichier de réglages à lui (`src/settings/<lot>.rs`).

**Deux lots du 2026-12-21, en brouillon** : `gpu-besoins-du-rendu` (G-R3.15 à G-R3.17) et `gpu-empreinte` (G6.10 à
G6.12). Leur texte entier est en [partie 016](016-gpu-api-publique.md), « Ce que la première image 3D attend de cette couche ».
