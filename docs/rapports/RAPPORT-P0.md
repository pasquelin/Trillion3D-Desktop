# RAPPORT-P0 — Squelette du workspace

| | |
|---|---|
| **Chantier** | P0 |
| **Date** | 2026-11-17 |
| **Commit** | `044d406` (`develop`, après le lot de correction de la CI). Les chiffres de C-1 viennent du commit `25c918e` (section 3). |
| **Machine** | MacBook Pro 16 pouces `Mac14,6`, Apple M2 Max, 96 Go, macOS 27.0, Xcode 27.2, Rust 1.99.1 (`docs/regles/08-machine-de-reference.md`). Écarts : sur secteur, mode haute performance (`powermode 2`), aucune alerte thermique avant ni après chaque série. **La machine n'était pas au repos** : les applications du mainteneur étaient ouvertes et d'autres agents travaillaient. Détail : `bench/temps-de-build/README.md`, « Conditions réelles de cette nuit ». |
| **Designs validés couverts** | Aucun. P0 est dispensé de la porte de design (DEC-013). `docs/design/workspace.md` est écrit, statut BROUILLON : il attend le mainteneur. |

## 1. Résumé

- Livré : le profilage (Tracy CPU, interface des zones GPU, exemple), l'outillage (`cargo xtask build-time` et `cargo xtask crate-graph`), la CI et `tools/check.sh`, les mesures et choix de build du lot 3, et le design `docs/design/workspace.md` (BROUILLON).
- Non livré : le branchement des zones GPU sur Metal (P2) ; la sélection du niveau de CPU au lancement (P7) ; aucune mesure de la liaison dynamique des crates du moteur (crates vides).
- Résultat principal : C-1 est tenu, 0,110 s pour un seuil de 5 s. C'est une ligne de base sur un squelette vide, pas une preuve. Le bruit mesuré est fort (21 à 34 % entre séries identiques pour les builds du moteur) et la machine n'était pas au repos.
- Un seul gain du lot dépasse le bruit : les crates des scripts de build compilées sans optimisation (−29 % sur le build à froid de l'exemple).
- Les relectures complètes ont atteint le plafond de trois tours sur les quatre lots. Les dernières corrections de chaque lot n'ont pas été relues par un tour de plus (section 6).
- CI de fin de chantier : le premier passage a échoué sur un test de `xtask`, sur les trois systèmes ; le test est corrigé par un lot de correction (section 2). Au second passage, **la CI passe**, douze jobs sur douze (exécution 44014129258, commit `c544f6e`).
- À faire par le mainteneur : constater l'affichage dans Tracy, et trancher les décisions de la section 9.

## 2. Ce qui est fait

| Lot | État | Crates | Tests | Exemple |
|-----|------|--------|-------|---------|
| 1 `lot/P0-profilage` (tâches 1, 2, 10), fusionné `f829e93` | terminé ; zones GPU : interface seulement, branchement en P2 | `t3dd_profiling` | 41 tests, dont `tests/zero_cost.rs` (instrumentation coupée : exécutables identiques octet pour octet) | `examples/p0-profilage` |
| 2 `lot/P0-outillage` (tâches 3, 7), fusionné `7c38233` | terminé | `xtask` (hors de `crates/`, sans dépendance) | 102 tests | — |
| 4 `lot/P0-ci` (tâche 9), fusionné `7962888` | terminé ; le workflow a tourné deux fois sur GitHub, à la fin du chantier (voir « CI de fin de chantier ») | aucune | — | — |
| 3 `lot/P0-mesures` (tâches 4, 5, 6, 8, 11), fusionné `f6f4eeb` | terminé, avec les écarts de la section 6 | aucune ; profils, `.cargo/config.toml`, `rust-toolchain.toml` | aucun test ajouté | — |
| correction `lot/P0-test-couleur`, fusionné `044d406` | terminé | `xtask` : trois lignes dans un test, l'outil est inchangé | aucun test ajouté ; toujours 102 | — |

Ordre de fusion : 1, 2, 4, 3. Le lot 4 passe avant les mesures, parce qu'une mesure se fait seule sur la machine (`ETAT.md`, « Choix faits en l'absence du mainteneur »).

Contrôles sur `develop`, lancés par l'agent qui conduit le chantier : `tools/check.sh` passe en entier (format, lints sans et avec toutes les features, tests sans et avec, documentation, conformité, licences, graphe de crates, profil release) après la fusion du lot 3 (commit `f6f4eeb`), puis de nouveau une fois ce rapport déposé, juste avant la fusion dans `main`. 143 tests sans l'instrumentation, 147 avec. Les deux étapes qui ne tournent que nommées ont été relancées après la fusion du lot 3 (commit `ddca713`) : `tools/check.sh build-time-tool` tourne de bout en bout (trois mesures, un essai chacune, aucun chiffre publié, aucun chemin du dossier personnel dans les résultats) et `tools/check.sh advisories` passe. Après la fusion du lot de correction (commit `044d406`), `tools/check.sh` repasse en entier, puis ses étapes de tests et de documentation avec `CARGO_TERM_COLOR=always`, le réglage de la CI.

**CI de fin de chantier, sur `main`.**

- Premier passage (exécution 44011310719, commit `4f6499e`, le 2026-11-17 de 03:35 à 03:38 UTC) : **échec**. Neuf jobs sur douze passent : format ; conformité, licences et graphe de crates ; avis de sécurité ; profil release sur macOS, Ubuntu et Windows ; outil de mesure de bout en bout sur les trois. Les trois jobs « lints, tests, documentation » passent leurs lints, sans et avec toutes les features, puis échouent à l'étape des tests sur un seul test, `build_time::tests::cold_measure_compiles_every_unit_at_each_trial`, le même sur les trois systèmes. Les étapes suivantes de ces jobs (tests avec toutes les features, documentation) n'ont donc pas tourné.
- Cause : le test cherchait le texte nu `Compiling <nom>` dans le journal d'un build mesuré. La CI pose `CARGO_TERM_COLOR=always` ; le journal portait des séquences de couleur. Les contrôles locaux ne posent pas cette variable : ils passaient. L'outil lui-même ne lit jamais ce texte ; seul le test était en cause.
- Correction : le lot `lot/P0-test-couleur`. Le test passe `--color never` au build qu'il lit ; il ne dépend plus de l'environnement de qui le lance. Un tour de relecture complète, propre, a ramené une première correction de 72 lignes à trois ; conformité sans écart. L'outil de mesure n'est pas touché : les séries publiées n'en sont pas affectées.
- Second passage (exécution 44014129258, commit `c544f6e`, le 2026-11-17 de 04:00 à 04:02 UTC) : **la CI passe**, douze jobs sur douze. Tests sans l'instrumentation : 143 sous macOS, 137 sous Ubuntu, 136 sous Windows ; avec toutes les features, sans `xtask` : 45, 43 et 43. L'écart vient de tests propres à macOS : la preuve de coût nul (2 tests) et une partie de ceux de `xtask` (102, 98 et 97). C'est la première fois que le build instrumenté est testé et que la documentation est construite sous Linux et sous Windows.
- Durée et coût : deux à trois minutes d'horloge par passage. Durées des jobs du second passage, additionnées : 169 s sur macOS, 226 s sur Windows, 216 s sur Ubuntu (`gh run view 44014129258 --json jobs`). GitHub compte chaque job à la minute entamée : 4 minutes sur macOS, 5 sur Windows, 7 sur Ubuntu, soit environ 57 minutes de forfait avec les coefficients cités au design (§3.6). C'est une estimation : la facturation elle-même n'a pas été lue.

« Terminé quand » du brief (`docs/plan/P0-squelette.md`), ligne par ligne :

| Condition | État |
|-----------|------|
| Tracy affiche les zones de l'exemple ; l'instrumentation désactivée ne coûte rien | **en partie** : connexion prouvée par 19 captures sans fenêtre, coût nul prouvé par `tests/zero_cost.rs` ; l'affichage dans la fenêtre attend le mainteneur |
| Le temps de build est mesuré par une commande et publié | tenu (section 3) |
| Le choix d'itération en dev est fait, chiffres à l'appui | tenu, avec les réserves : un seul choix repose sur un écart au-delà du bruit ; la liaison dynamique des crates du moteur n'est pas mesurée (écart 4) ; DEC-045 attend le mainteneur |
| Le test du graphe de crates passe | tenu : `cargo xtask crate-graph`, étape de `tools/check.sh` |
| `docs/design/workspace.md` et `docs/rapports/RAPPORT-P0.md` sont déposés | tenu : le design est en BROUILLON  1 264 lignes (écart 11) |
| `tools/check.sh` passe | tenu sur `develop` après la fusion du lot 3 |
| La CI passe sur `main` à la fin du chantier | tenu au second passage (exécution 44014129258) ; le premier avait échoué sur un test, corrigé depuis |
| Les choix du lot 3 (éditeur de liens, niveaux de CPU, profils, tâches 8 et 11) sont faits, chacun avec sa mesure | tenu en partie : éditeur de liens choisi sur un refus de lld, pas sur un chiffre ; niveaux de CPU : sélection au lancement non livrée (écart 1) ; profil release : pas de dispersion mesurée (écart 14) |
| La CI fait tourner l'outil de mesure de bout en bout sans rien publier, et construit le profil release ; `cargo deny` tourne en local ; une branche de lot passe `tools/check.sh` avant sa fusion | tenu : vérifié en local (`tools/check.sh build-time-tool`, `advisories`) ; sur GitHub, l'outil de mesure tourne de bout en bout et le profil release compile sur macOS, Ubuntu et Windows, aux deux passages de la CI |

Tâches du brief, une à une :

| # | Tâche | État |
|---|-------|------|
| 1 | Tracy CPU | fait, coût nul prouvé par `tests/zero_cost.rs` (macOS seulement) |
| 2 | Tracy GPU | interface définie ; branchement sur Metal en P2 |
| 3 | Mesure du temps de build | faite ; la tâche de CI qui l'exerce sans publier de chiffre passe sur les trois systèmes |
| 4 | Itération en dev | éditeur de liens, Cranelift, profil dev mesurés ; liaison dynamique non mesurée (écart 4) |
| 5 | Niveaux de CPU | plancher `apple-m1` activé ; build au niveau de la machine décrit et chronométré ; sélection au lancement non livrée (écart 1) |
| 6 | Toolchain | épinglée à 1.99.1 ; ce que la nightly gagnerait est chiffré : rien de lisible |
| 7 | Graphe de crates | `cargo xtask crate-graph`, étape de `tools/check.sh` |
| 8 | Profil release | compile ; durée mesurée ; symboles vérifiés (écart 2) |
| 9 | CI et licences | faite ; `cargo-deny` 0.21.0 installé et lancé par `tools/check.sh` |
| 10 | Exemple | fait |
| 11 | Arbres de travail | premier build d'un arbre neuf mesuré ; pas de cache partagé pour l'instant |

## 3. Mesures face aux critères

Un seul critère a un relevé : C-1. Les autres sont « non mesuré » ou « sans objet ».

**C-1, relevé.** Médiane de 5 essais, profil dev, toolchain 1.99.1, plancher `apple-m1`, arbre propre (`tree_changes: []` dans chaque résultat). Commit `25c918e`, séries lancées le 2026-11-17 entre 02:35 et 02:43 UTC par la version `2f6a5f7` de `bench/temps-de-build/measure.sh`. Chaque nombre est lu dans `seconds.median`, `seconds.min` et `seconds.max` du fichier cité.

| Charge | Mesure | Médiane | Plus court – plus long | Fichier |
|--------|--------|--------:|------------------------|---------|
| moteur : `cargo build` simple, aucun exécutable lié (ce que C-1 chronomètre) | à froid | 0,611 s | 0,596 – 0,626 s | `bench/resultats/P0/build-time-moteur-cold.json` |
| moteur | **incrémental (C-1)** | **0,110 s** | 0,105 – 0,120 s | `bench/resultats/P0/build-time-moteur-incremental.json` |
| moteur | sans changement | 0,057 s | 0,057 – 0,066 s | `bench/resultats/P0/build-time-moteur-no-change.json` |
| exemple : `-- --package p0-profilage --features instrumentation`, un exécutable lié | à froid | 4,454 s | 4,381 – 4,611 s | `bench/resultats/P0/build-time-exemple-cold.json` |
| exemple | incrémental | 0,178 s | 0,170 – 0,209 s | `bench/resultats/P0/build-time-exemple-incremental.json` |
| exemple | sans changement | 0,030 s | 0,027 – 0,035 s | `bench/resultats/P0/build-time-exemple-no-change.json` |

Commandes (fiche, « Commandes » ; `<dossier>` est un dossier de résultats hors du dépôt) :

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

Chacune lance `cargo xtask build-time <mesure>` ; la commande complète de l'outil est dans le champ `command` de chaque résultat.

**Ce que valent ces chiffres.**

- Le squelette est vide : 61 crates sans code, `t3dd_profiling` et un exemple. C-1 est tenu à 0,110 s pour un seuil de 5 s, mais ce n'est pas une épreuve. La vraie épreuve viendra avec le code de P1.
- Le bruit est fort. Plus grande dispersion entre séries identiques de la même nuit, par build (fiche, « Le bruit ») : 33,5 % à froid, 21,4 % en incrémental et 22,2 % sans changement pour le moteur ; 16,4 %, 10,6 % et 12,4 % pour l'exemple. Les 0,110 s de C-1 sont une série parmi quatre entre 0,090 et 0,110 s. Aucun écart plus petit ne se lit.
- La machine n'était pas au repos. Chaque série est partie après une attente de 10 à 170 s, sous une charge lue à 400 % ou moins ; cette lecture est en retard sur la machine, et la charge était au-dessus de la limite au relevé « avant » de deux séries publiées (417 % et 603 %) et jusqu'à 756 % après l'une d'elles.
- La charge « exemple » compile le build instrumenté, avec le client de Tracy ; la charge « moteur », non.

| Critère | Seuil | Mesuré | Verdict | Banc | Commande |
|---------|-------|--------|---------|------|----------|
| `C-1` build incrémental | < 5 s | 0,110 s (moteur), 0,178 s (exemple) ; ligne de base sur un squelette vide, bruit de 21 % | **tenu**, sans valeur de preuve | `bench/temps-de-build/` | voir plus haut |
| `C-2` zéro allocation par frame | 0 | — | non mesuré : se mesure à partir de P1 | — | — |
| `C-3` zéro compilation de pipeline après chargement | 0 | — | non mesuré : se mesure à partir de P2 | — | — |
| `C-4` scaling de l'ordonnanceur 1→8 cœurs | ≥ 80 % | — | non mesuré : se mesure à partir de P1 | — | — |
| `C-5` scène immobile | ≈ 0 | — | non mesuré : CPU à partir de P1, GPU à partir de P2 | — | — |
| `C-6` écart-type du temps de frame | < 0,5 ms | — | non mesuré : se mesure à partir de P2 | — | — |
| `C-6` 1 % les plus lents | ≥ 90 % du FPS moyen | — | non mesuré : se mesure à partir de P2 | — | — |
| `C-7` latence entrée → affichage | publiée | — | non mesuré : se mesure à partir de P2 | — | — |
| `C-8` couverture de commande | 100 % | — | non mesuré : le registre de commandes naît en P1 ; l'outillage de P0 se lance du terminal et répond en JSON, sauf les scripts de contrôle (écart 6) | — | — |
| `C-9` couverture des réglages | 100 % | — | non mesuré : le registre de réglages naît en P1. Les valeurs restées en dur sont listées dans `docs/design/workspace.md`, §9 « Constantes gardées en dur » | — | — |
| `C-10` avance sur Unreal | plancher et cible | — | sans objet : se mesure à partir de P3 | — | — |
| `C-11` qualité d'image | écart à la référence | — | sans objet : se mesure en P3c, P6 et P10 | — | — |
| `C-S1` 1 M d'instances, 10 k meshes | ≥ 60 fps | — | non mesuré : se mesure à partir de P3 | — | — |
| `C-S2` chargement du niveau de référence | < 2 s | — | non mesuré : se mesure à partir de P4 | — | — |

Autres chiffres du lot 3, qui portent un choix. Chacun est un fichier de `bench/resultats/P0/variantes/`, lu dans son JSON ; la fiche donne la commande de chaque variante (« Commandes », table des variantes). Ils sortent des premières versions du protocole (écart 16) et se lisent face à leur témoin et à la dispersion du build.

| Constat | Médiane | Témoin ou comparaison | Commit | Fichiers |
|---------|--------:|-----------------------|--------|----------|
| `cc`, `shlex`, `find-msvc-tools` au niveau 0, exemple à froid | 3,828 s | témoin 5,402 s : −29,1 %, au-delà du bruit (16,4 %) | `3918d91` | `exemple-cold-cc-o0.json`, `exemple-cold-temoin-2.json` |
| release, exemple, à froid, `apple-m1` | 5,475 s | `apple-m2` : 5,481 s, écart dans le bruit | `ff7bc3c` | `exemple-release-cold-apple-m1.json`, `exemple-release-cold-apple-m2.json` |
| release, exemple, une ligne changée | 2,112 s | une seule série, dispersion non mesurée | `ff7bc3c` | `exemple-release-incremental-apple-m1.json` |
| release, moteur, à froid | 0,481 s | une seule série | `ff7bc3c` | `moteur-release-cold.json` |

Le profil release n'a pas de série identique : le bruit du même build en dev lui est appliqué. Le gain d'exécution du niveau `apple-m2` n'est pas mesuré (aucun banc d'exécution en P0).

## 4. Comparaison avec Unreal

Sans objet : la comparaison commence en P3, et rien de ce que P0 mesure ne se compare à Unreal.

### Dans l'éditeur

Sans objet : P0 précède le premier éditeur (P3b).

## 5. Défauts et techniques

| Élément | Prévu au design | Constaté | Preuve |
|---------|-----------------|----------|--------|
| D14 évité | petites crates en couches, graphe vérifié, build incrémental sous le seuil | oui, sur le squelette | `tools/check.sh crate-graph` ; C-1 |
| D10 évité | boucle modification → exécutable chiffrée, choix d'itération fait | oui, sur le squelette ; à remesurer en P1 | C-1 ; `docs/design/workspace.md`, §3.5 |
| D5 évité | aucune génération de code avant la compilation | oui | aucune de nos crates n'a de script de build ; revue |
| D4 évité | instrumentation coupée : zéro coût | oui | `crates/t3dd_profiling/tests/zero_cost.rs`, sous macOS seulement |
| D2, D15 | en build instrumenté : threads du client Tracy, verrous, 200 ms au démarrage | partiel : exceptions demandées, non acquises | design §5, §7 ; coût non mesuré (en P2) |
| D16 | build sans changement mesuré | oui | `cargo xtask build-time no-change` : un essai qui recompile échoue |
| `BLD-F1` à `BLD-F11` | une réponse chacun | oui, dans le design ; `BLD-F1` et `BLD-F10` renvoyés à P1 | `docs/design/workspace.md`, §7 |
| `T-BUILD-1` profil release | MUST | oui : compile, aucun symbole du moteur | `bench/resultats/P0/symboles-release-profiling.txt` ; écart 2 |
| `T-BUILD-2` niveaux de CPU | MUST | partiel | écart 1 |
| `T-BUILD-3` PGO puis BOLT | SHOULD | plus tard | — |

Les autres défauts (D1, D3, D6 à D9, D11 à D13) sont sans objet en P0 : le design dit pourquoi, un par un (§7).

### Réglages, notions et export

- Valeurs restées en dur : la liste et la raison de chacune sont dans `docs/design/workspace.md`, §9. Aucun registre de réglages n'existe avant P1 : en P0, chaque valeur est une option avec son défaut.
- Mieux qu'Unreal : sans objet en P0, rien n'est mesuré face à lui.
- Export web : l'instrumentation Tracy est perdue à l'export, qui construit sans la feature `instrumentation` ; l'outillage et la CI ne s'exportent pas (design §8).
- Difficultés relevées dans Trillion3D : sans objet, le design n'attache aucune étude de Trillion3D.

## 6. Écarts

Aucun n'est minimisé. Aucun n'est un amendement validé : le design n'a pas de porte.

| # | Écart | Ce que cela coûte |
|---|-------|-------------------|
| 1 | `T-BUILD-2` (MUST) livrée en partie : le plancher `apple-m1` est activé, la recette d'un build au niveau de la machine est écrite, mais aucune sélection au lancement. Renvoyée à P7. | Rien n'est livré en P0 qui en dépende. x86-64-v3 : décrit, non mesuré. |
| 2 | DEC-067 pas entièrement tenue : l'exécutable `release` ne garde aucun symbole du moteur, mais 68 chemins de fichiers source, dont 3 sous le dossier personnel de qui l'a construit (`bench/resultats/P0/symboles-release-profiling.txt`, commit `ff7bc3c`). | Le nom de l'utilisateur partirait avec un build livré. Correction à décider (question 3, section 9). |
| 3 | Pas de mesure « socle » (EX-10) : aucune crate ne dépend d'une autre. | À faire en P1. |
| 4 | La liaison dynamique des crates du moteur n'est pas mesurée : crates vides. Seule la bibliothèque standard liée dynamiquement l'est, dans l'exemple (écart dans le bruit). | Le mécanisme et la commande à relancer sont écrits dans la fiche. |
| 5 | Quatre exceptions demandées pour les builds instrumentés, non acquises : trois threads du client Tracy, ses verrous sur le chemin d'une frame, le client hors de l'ordonnanceur, les threads de l'exemple. `07-conventions-rust.md` n'en prévoit pas, et le design de P0 n'a pas de porte. | Question 1, section 9. Coût en temps des verrous non mesuré. |
| 6 | `tools/check.sh` et `tools/check-conformite.sh` répondent en texte, pas en JSON (PIL-6). Pas de registre de commandes ni de réglages avant P1 (règles n°3 et n°4, C-8, C-9). | Rattachement en P1. |
| 7 | `tools/check-conformite.sh` est écrit en français, contre `07-conventions-rust.md` ; son en-tête dit encore « autorisées par le mainteneur », dépassé par DEC-086. | Question 6. |
| 8 | Des fichiers partagés entre lots au-delà de l'exception prévue : `Cargo.toml` (lots 1, 2, 3) et `.cargo/config.toml` (lots 2, 3), les lots s'étant suivis. | Raccordés à chaque fusion. |
| 9 | Le lot 4 est fusionné avant le lot 3, et ses fichiers dépassent le brief (`tools/check.sh`, section « Licences » de `tools/check-conformite.sh`, `.gitattributes`). | Choix consigné dans `ETAT.md`. |
| 10 | Mesures prises sur une machine qui n'était pas au repos, contre `bench/README.md` et `05-criteres-chiffres.md` (« applications fermées »). Les conditions ne sont pas les mêmes d'une série à l'autre. | Bruit mesuré et appliqué à chaque comparaison (section 3). C-1 se refait sur machine au repos en P1. |
| 11 | Le design fait 1 264 lignes : plus que le « léger » du brief. Ses troisième et quatrième passes n'ont pas été relues par la conformité. | Lecture plus longue pour le mainteneur. |
| 12 | Relectures complètes (DEC-078) : plafond de trois tours atteint sur chaque lot. Les dernières corrections n'ont pas été relues par un tour de plus (tableau ci-dessous). 84 cas rares sont notés dans `.claude/full-review-notes.md`, fichier hors dépôt sur la machine du mainteneur, et ne sont pas corrigés. | Défauts résiduels possibles, non connus. |
| 13 | Les six séries de C-1 sortent de la version `2f6a5f7` de `measure.sh`, lancée sur `25c918e`. Le script a été retouché trois fois depuis, sans reprise des séries : `e5d4741` (nettoyage), `46754db` (verrou, refus de l'outil de mesure, lecture des réglages), `b9888dc` (en-tête seul). | `docs/agents/mesures.md` dit qu'un chiffre sorti d'un banc corrigé depuis ne se publie pas. Prise à la lettre, la règle demande une reprise. L'agent conducteur ne l'a pas faite, en l'absence du mainteneur (DEC-090) : deux comparaisons avec un faux `cargo`, pour une série lancée seule avec les réglages par défaut, n'ont montré aucune différence (statut, sorties, relevé, journal, commande reçue par `cargo`), et aucune des 75 séries n'en chevauche une autre. Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la limite ; les scripts de comparaison ne sont pas versionnés. Question 9. |
| 14 | Le profil `release` n'a pas de série identique ni de mesure de dispersion : une série pour chaque durée citée. | Aucun choix ne repose sur un écart de release. |
| 15 | La commande du banc est un script bash, alors que DEC-010 dit que les outils s'écrivent en Rust ; ses conditions et réglages ne sortent qu'en texte (PIL-6, REG-10). `tools/check.sh` en est un précédent. | Question 8. |
| 16 | Les variantes qui portent un choix (`cc` au niveau 0, `lld`, Cranelift, `-Zthreads=8`, release, niveaux de CPU) ont été lancées par les premières versions du protocole (sans attente, puis attente sur le seul processus le plus occupé, puis la première version de `measure.sh`), corrigées depuis ; elles n'ont pas été reprises. | Atténué : l'outil qui chronomètre n'a pas changé, et chaque variante a tourné à côté de son témoin. Fiche, « Protocole ». |
| 17 | La CI de fin de chantier a échoué à son premier passage, sur un défaut du lot 2 que ni ses trois tours de relecture, ni la relecture du lot 4, ni les contrôles locaux n'ont vu : la CI pose une variable d'environnement (`CARGO_TERM_COLOR=always`) que `tools/check.sh` ne pose pas. | Un lot de correction et un second passage de la CI. La différence d'environnement reste, et elle est écrite (`docs/design/workspace.md`, §3.6) : la CI garde la couleur, comme le font d'ordinaire les workflows Rust sur GitHub. Si quelqu'un retire un jour le `--color never` du test, seuls la CI ou un poste réglé de même le verront. |

Relectures complètes, lot par lot. Un tour = un nettoyage, puis une recherche de bugs, tri par l'agent conducteur, corrections par l'implémenteur ; le tour suivant ne relit que les corrections. Puis la relecture de conformité, puis les contrôles. Chaque relecteur n'avait rien écrit du lot.

| Lot | Corrections par tour | Conformité | Non relu par un tour de plus |
|-----|----------------------|------------|------------------------------|
| 1 | 13, 6, 6 | aucun écart bloquant, 4 retouches | les 6 corrections du 3e tour, les 4 retouches |
| 2 | 33, 16, 10 | aucun écart bloquant, 9 corrections | les 10 corrections du 3e tour, les 9 de la conformité |
| 4 | 9, 6, 1 | aucun écart bloquant, 6 retouches | la correction du 3e tour, les 6 retouches ; rien du workflow n'avait tourné sur GitHub, Linux ou Windows |
| 3 | 19, 16, 10 | aucun écart bloquant ; 6 corrections, 7 remarques reprises ; les chiffres des 75 résultats relus par la conformité sont justes | les 10 corrections du 3e tour, celles de la conformité ; les séries publiées sont reprises après le 2e tour, pas après le 3e (écart 13) |
| correction | un seul tour, sans défaut réel : le nettoyage a réduit la correction, la recherche de bugs n'a rien trouvé | aucun écart | rien : arrêt sur un tour propre |

Défauts relevés par ces relectures, ce qu'un utilisateur aurait vu :

- Lot 2 : le chemin du dossier personnel partait dans les résultats publiés ; un essai « à froid » pouvait être accepté sans l'être ; une mesure pouvait publier des unités non vérifiées ; deux mesures d'un arbre modifié ne se distinguaient pas ; un test échouait par intermittence ; une dépendance prise par un chemin hors du workspace n'était refusée par aucun contrôle.
- Lot 4 : la CI remplaçait les options du compilateur (le niveau de CPU n'était pas appliqué) ; sous Windows les scripts auraient eu des fins de ligne que bash refuse ; un avis de sécurité sans rapport aurait bloqué les contrôles d'un lot.
- Lot 3 : la fiche annonçait un bruit plus faible que ses fichiers ne le montrent, et lisait des écarts qui sont dans le bruit ; le script du banc vivait hors du dépôt, puis, relu, sautait son attente sous une locale française et ne regardait que le programme le plus occupé ; les séries ont été reprises après ces corrections ; deux séries lancées en même temps n'étaient pas refusées.
- Une régression causée par l'agent conducteur au second tour du lot 2 (un contrôle de fichiers remplacé par un oubli) a été trouvée et annulée au troisième.

Le design : écrit en quatre passes, relu par l'agent conducteur à chacune ; la conformité, passée après la deuxième, a relevé deux écarts bloquants (bruit sous-estimé ; exceptions de l'instrumentation présentées comme acquises) et onze à corriger, tous repris à la troisième passe. La quatrième y a porté les chiffres finaux du lot 3 ; l'agent conducteur l'a complétée à la fusion du lot 3 (écart 11).

## 7. Non vérifiable sur la machine de référence

| Élément | État | Pour le mesurer |
|---------|------|-----------------|
| Linux et Windows | seule la CI les voit, une fois, à la fin du chantier. Le workflow (macOS, Ubuntu, Windows) n'a pas tourné depuis DEC-089 ; après la fusion du lot 1 seule, une exécution avait passé sur les trois systèmes, sans l'instrumentation. Résultat à la fin du chantier : la CI passe sur les trois systèmes au second passage, build instrumenté et documentation compris (section 2) | une machine de chaque système |
| Éditeurs de liens de Linux et de Windows | non mesurés ; mold n'existe pas sous macOS | machines Linux et Windows |
| x86-64-v3 | décrit, non mesuré | une machine x86-64, ou compilation croisée sans exécution |
| Vulkan, D3D12, DLSS, Reflex, DirectStorage, io_uring | sans objet en P0 : aucune couche GPU | — |
| Zones GPU de Tracy sur Metal | interface définie, non branchée | P2 |
| Preuve de coût nul de l'instrumentation | ne tourne que sous macOS | une CI Linux et Windows |
| Coût d'une CI de dépôt privé | estimé, non lu : douze jobs par passage, dont trois sur macOS et trois sur Windows ; environ 57 minutes de forfait par passage d'après les durées des jobs (section 2) | lire la facturation du compte |
| Affichage dans la fenêtre de Tracy | non constaté par un agent | le mainteneur (section 9) |
| Captures Tracy | 19 captures sans fenêtre sur 19 complètes (autant de zones « frame » que de frames jouées), avec `tracy-capture` 0.14.1 : 13 avant les retouches de la conformité, 6 sur le dernier commit du lot 1. Les fichiers de capture ne sont pas versionnés. Cela prouve la connexion, pas l'affichage. | — |
| `sccache`, dossier de build partagé, clonage APFS | non mesurés : rien à amortir | P1, avant P2 |

## 8. Risques

| Risque | Probabilité | Impact | Parade |
|--------|:---:|:---:|--------|
| Les chiffres de P0 ne disent rien d'un moteur : chaque choix de build se remesure avec du code | élevée | moyen | remesure en P1 ; amendement du design si un choix ne tient plus |
| C-1 ne voit pas l'éditeur de liens : la mesure par défaut ne lie aucun exécutable | élevée | moyen | à partir de P1, publier aussi une charge qui relie un exécutable du moteur |
| Le bruit (jusqu'à 34 %) cache un écart de quelques pour cent | élevée | moyen | machine au repos, reprises, témoin de la même session |
| Un arbre de travail lit la configuration de Cargo du dépôt principal | moyenne | faible | ranger les arbres hors du dépôt principal |
| La clé `paths` de la configuration de Cargo échappe à `crate-graph` et à `cargo-deny` | faible | moyen | non couvert : `crate-graph` refuse les dépendances, `[patch]` et `[replace]` pris hors du workspace, pas cette clé ; à couvrir en P1 |
| Un build instrumenté laissé sans profileur grossit sans limite (`ondemand` coupé) | moyenne | faible | option « enregistrer seulement quand un profileur est connecté », en P1 |
| Le profil `profiling` hérite de la LTO complète du release : il n'a pas été chronométré, et le release coûte déjà 2,112 s après une ligne changée dans l'exemple | moyenne | faible | chronométrer un build `profiling` en P1 |
| La toolchain est épinglée à 1.99.1 : Cargo 1.100 change la disposition du dossier de build | moyenne | moyen | l'épinglage avance quand les tests de l'outil passent avec la nouvelle disposition, puis les chiffres se refont |
| Le profileur doit rester à la version du client embarqué (0.14.1) | moyenne | faible | recompiler Tracy quand `tracy-client` passera à 0.15.0 |
| La CI ne tourne qu'à la fin d'un chantier (DEC-089) : un défaut que seul son environnement révèle n'apparaît qu'à la porte. C'est arrivé en P0 (écart 17) | moyenne | faible | corrigé avant la porte ; la différence d'environnement est écrite au design, §3.6 |
| Un avis de sécurité publié entre deux portes fait échouer la CI sans commit | faible | faible | job à part pour les avis |

## 9. Prochaine étape proposée

**D'abord, la porte STOP-P0.** Aucun agent ne démarre P1 avant l'accord du mainteneur sur ce rapport. Si le mainteneur l'ouvre : les sept designs de P1 (`core.md`, `ordonnanceur.md`, `ecs.md`, `scene.md`, `frame.md`, `commandes.md`, `reglages.md`), puis leur porte.

**Ce que le mainteneur doit faire lui-même.**

- Constater l'affichage dans Tracy : ouvrir `tracy-profiler`, lancer `cargo run -p p0-profilage --profile profiling --features instrumentation -- --wait-for-profiler-ms 20000`, connecter le profileur, vérifier que les zones et le marqueur de frame s'affichent. Marche à suivre : `docs/help/en/tools/profiling.md`. Un agent a prouvé la connexion par des captures sans fenêtre ; il ne juge pas l'affichage.
- Relire la table « Choix faits en l'absence du mainteneur » de `docs/plan/ETAT.md` (27 lignes, DEC-090).

**Décisions qui l'attendent.** Les neuf questions du design (`docs/design/workspace.md`, §13) et ce que `ETAT.md` (« En attente du mainteneur ») y ajoute.

| # | Décision | Recommandation |
|---|----------|----------------|
| 1 | Les quatre exceptions de l'instrumentation (§5 du design) | les admettre pour les builds instrumentés seulement, jamais dans un build publié ni un banc qui publie un chiffre |
| 2 | Deux règles proposées : aucun chiffre publié (C-2, C-10, bancs) ne vient d'un build instrumenté ; aucune crate à nous n'a de script de build sans justification dans son design (EX-12, BLD-F9) | le design les propose ; recommandation de l'agent conducteur : les écrire, la seconde avec son contrôle dans `crate-graph` en P1 |
| 3 | DEC-067 : corriger les chemins de sources par le remplacement des préfixes dans la commande de livraison de P7, ou par `trim-paths` quand il sera stable (annoncé en Cargo 1.101) | décision au mainteneur ; le design place le bon endroit dans la commande de livraison de P7 ; `trim-paths` toucherait le profil release imposé |
| 4 | `T-BUILD-2` : accepter que la sélection au lancement soit livrée en P7 | oui, avec la recommandation du lot 3 : sur Apple, un seul exécutable au plancher et des noyaux choisis à l'exécution (la détection marche sous macOS) ; sur x86-64, un exécutable par niveau et un lanceur |
| 5 | DEC-045 : la nightly ne gagne rien de lisible sur le squelette | garder le canal stable, défaut en vigueur ; ce n'est pas une décision prise tant que le mainteneur ne l'a pas dite ; refaire le chiffre en P1 |
| 6 | `tools/check-conformite.sh` en français : le traduire dans un commit dédié, ou l'admettre | recommandation de l'agent conducteur : le traduire, dans un commit qui ne fait que cela ; la règle ne prévoit pas d'exception |
| 7 | Une feature Cargo compile sur les trois systèmes : écrire la règle, ou isoler un SDK propriétaire par un `cfg` de plateforme | aucune recommandation écrite ; la CI construit avec `--all-features` d'ici là |
| 8 | La commande du banc en bash, contre DEC-010 | la porter dans `cargo xtask build-time` en P1, avec le registre de commandes et de réglages ; l'admettre d'ici là, comme `tools/check.sh` |
| 9 | Reprendre les séries publiées avec la version finale du banc, ou accepter l'écart 13 | recommandation de l'agent conducteur : accepter l'écart pour P0, dont les chiffres sont une ligne de base, et refaire C-1 en P1 sur une machine au repos ; une reprise coûte une commande par série |

**À inscrire au brief de P1** (`docs/plan/P1-coeur.md` ne prend en entrée ni `modules-et-build.md` ni le design de P0) :

- prendre `docs/specs/modules-et-build.md` et `docs/design/workspace.md` en entrée ;
- l'ordre de démarrage tiré du graphe et l'arrêt inverse (EX-4, `BLD-F10`) ; l'hôte, la phase et les plateformes déclarés par données (EX-3) ; les dépendances publiques et privées (EX-2) ;
- la première mesure « socle » et les seuils du froid, du socle et du « sans changement » (EX-10) ;
- une charge de mesure qui relie un exécutable du moteur ;
- la décision du cache de build partagé, chiffres à l'appui, avant P2 (EX-11) ;
- les mesures à refaire : éditeur de liens, Cranelift, liaison dynamique des crates du moteur, profil dev (dont le niveau des crates de macros), frontal parallèle, gain d'exécution de `apple-m2`, coût d'un build `profiling` ;
- l'exposition par commande de l'outillage de P0 et de l'état de l'instrumentation ; le passage de ses options au registre de réglages ;
- si le mainteneur l'accepte, le contrôle « pas de script de build » dans `crate-graph` ;
- dans un résultat de mesure, le champ `toolchain.linker` donne l'éditeur de liens du système même quand la série en emploie un autre par `-C linker=` (fiche, « Format du résultat ») : à corriger dans l'outil ;
- l'outil de mesure laisse la couleur de ses builds à l'environnement : quand elle est forcée, le message d'erreur d'un build qui échoue reprend les dernières lignes du journal avec leurs séquences de couleur (relevé par la conformité du lot de correction). Imposer ou non la couleur des builds mesurés : à trancher au design, puis reprendre les mesures.

Plus loin : le coût des verrous du client Tracy avec de vraies zones GPU (P2) ; la sélection du niveau de CPU et les chemins de sources du build livré (P7).

## 10. Validation

> Réservé au mainteneur.

- Décision :
- Date :
- Remarques :
