# presentation — 14. Découpage en lots (partie 2/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

**Règle de partage des fichiers** (la même que `gpu.md` §14). Deux lots ne possèdent jamais le même
fichier. **Seules exceptions**, faites dans l'ordre des dépendances, chacune d'**une ligne** par lot,
dans un fichier que possède le premier lot de sa crate (ou de son exemple, ou de son banc) ; les
deux puces du sommaire du manuel et de `Cargo.lock` visent des fichiers communs du dépôt, qu'aucun
lot ne possède, et disent leur propre règle (amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md) point 4) :
- une ligne `mod` dans `src/lib.rs` (ou `src/main.rs` pour l'exemple et les bancs) ;
- une ligne `mod` dans chacun des fichiers de rangement : `src/settings/mod.rs`,
  `src/commands/mod.rs`, pour `t3dd_present` `src/source/mod.rs`, et pour `t3dd_input`
  `src/native/mod.rs` (créé par `entrees-L2`, le premier lot qui y range un fichier,
  `pad_path.rs` ; `entrees-gameinput` et `entrees-L4` y ajoutent leurs lignes ; amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md),
  points 20 et 27) ;
- une ligne dans `crates/t3dd_input/src/native/windows.rs` (à `entrees-L4`) : celle qui ouvre la
  session GameInput et la passe à la boucle de FW2, écrite par `entrees-gameinput`, qui attend
  `entrees-L4` pour ce seul branchement (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 27) ;
- une ligne d'enregistrement (ses commandes, ses réglages) dans `src/module.rs` ;
- dans le `Cargo.toml` d'une crate, **les lignes de dépendance et d'options qu'un lot emploie**,
  ajoutées par le premier lot qui les emploie (un manifeste grandit avec le code qui s'en sert,
  DEC-234) : `entrees-L4`, qui fusionne le premier (point 27), ajoute à
  `crates/t3dd_input/Cargo.toml` (à `entrees-L1`) la table des dépendances propres à Windows et,
  dedans, `t3dd_win32_bridge` (pour FW2) et `rusty-xinput` ; `entrees-gameinput` emploie la même
  ligne de `t3dd_win32_bridge` (pour `PadSink`) sans rien y ajouter ; `entrees-gameinput` ajoute à la liste des options de
  `windows` de `crates/t3dd_win32_bridge/Cargo.toml` (à `win32-pont-L1`) les deux options que lit
  son chargeur (les versions de fichier, `Win32_Storage_FileSystem` ; le dossier du système,
  `Win32_System_SystemInformation`), sans toucher aux autres (amendement [`012-gameinput-des-p2-pour-les-manettes-sous-windows`](amendements/012-gameinput-des-p2-pour-les-manettes-sous-windows.md), point 20) ;
- la ligne de sommaire d'une page neuve du manuel, dans `docs/help/en/README.md`, **écrite par
  le lot qui crée la page**, une ligne par lot (comme `entrees-L1` le fait, amendement [`008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite`](amendements/008-les-arrets-de-l-auteur-de-entrees-l1-et-de-sa-conformite.md) point 68 ;
  accordé par le amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md) point 4) ;
- `Cargo.lock`, que Cargo réécrit quand un lot ajoute ou change une dépendance : touché par ce
  lot, jamais à la main, sur autant de lignes que Cargo en réécrit (hors de la tête de cette liste :
  un fichier du workspace, pas d'une ligne ; amendement [`013-le-balayage-de-la-colonne-destructrice-du-9`](amendements/013-le-balayage-de-la-colonne-destructrice-du-9.md) point 4) ;
- pour la partie présentation de `bench/scene-immobile-gpu` (banc de `gpu.md`), une ligne `mod`
  dans le fichier du lot de `gpu.md` qui possède ce banc.
Chaque lot qui **crée une crate** ajoute en plus sa ligne dans `tools/crates.tsv` (DEC-226 ;
`t3dd_platform`, `t3dd_input`, `t3dd_present` y sont déjà), la crate aux membres et aux dépendances
du workspace dans le `Cargo.toml` racine, et la carte régénérée `docs/regles/16-decoupage-en-crates.md`
(produite par `dev.crate_map.generate`). Les réglages d'un lot vivent dans un fichier à lui
(`src/settings/<lot>.rs`). **Les bancs** sont écrits par un agent de mesures (rôle `mesures`), code
et fiche, dans les lots `bancs-L*`, qui possèdent leurs dossiers.

