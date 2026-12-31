# workspace — 13. Écarts, risques, questions ouvertes … Questions du §15 (lot LT de P1)
Index : [workspace.md](001-workspace-sommaire-et-validation.md)

## 13. Écarts, risques, questions ouvertes

**Écarts au brief ou aux règles.**

- **T-BUILD-2 (MUST) livrée en partie** : pas de sélection du niveau de CPU au lancement.
  Elle se tranche et se livre en P7 (`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`), qui produit l'exécutable
  livré. Coût en P0 : aucun, rien n'est livré.
- **DEC-067 n'est pas entièrement tenue** : l'exécutable release garde 68 chemins de
  fichiers source, dont 3 sous le dossier personnel de qui l'a construit
  (`bench/resultats/P0/symboles-release-profiling.txt`). Le nom de l'utilisateur partirait
  avec un build livré. L'obstacle n'est pas le profil release imposé. Le remplacement des
  préfixes de chemins est une option du compilateur, pas une clé de profil : posée dans la
  configuration, elle s'appliquerait à tous les profils. Le bon endroit est la commande de
  livraison, en P7. L'option de profil `trim-paths`, annoncée stable en Cargo 1.101, serait
  l'autre voie ; elle toucherait le profil release, donc demande le mainteneur.
- **Exceptions de l'instrumentation demandées, non acquises** (§5) : threads hors de
  l'ordonnanceur, verrous sur le chemin d'une frame, client hors de l'ordonnanceur,
  threads de l'exemple. Plus, sans règle qui l'interdise : allocations et enregistrement
  sans profileur dans un build instrumenté (§6).
- **Mesures faites sur une machine qui n'était pas au repos**, contre `bench/README.md`
  (« rien d'autre »), et sous des conditions qui ne sont pas les mêmes pour toutes les
  séries (§3.5).
- **Des séries publiées sorties d'une version du banc retouchée depuis.** La règle
  (`.claude/agents/mesures.md`) : un chiffre sorti d'un banc corrigé depuis ne se publie pas.
  Les six séries de C-1 ont été reprises après la correction du second tour de relecture,
  qui changeait la règle d'attente : elles sortent de la version `2f6a5f7` du script. Les
  trois retouches suivantes (le nettoyage `e5d4741` ; le verrou, le refus de l'outil de
  mesure et la lecture des réglages, `46754db` ; l'en-tête seul, `b9888dc`) ne les ont pas
  fait reprendre. Raison : deux comparaisons avec un faux `cargo`, pour une série lancée
  seule avec les réglages par défaut — le relecteur du troisième tour entre la version
  `2f6a5f7` et le nettoyage, l'implémenteur entre la version `2f6a5f7` et la version
  finale, sur les trois mesures — n'ont montré aucune différence (statut, sorties, relevé,
  journal, commande reçue par `cargo`) ; et aucune des 75 séries n'en chevauche une autre.
  Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la
  limite ; les scripts de comparaison ne sont pas versionnés. Prise à la lettre, la règle
  demande une reprise, une commande par série. C'est un choix de l'agent qui conduit le
  chantier, consigné dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`, à relire par le mainteneur.
- **Les variantes sortent des premières versions du protocole.** Tous les chiffres qui
  portent un choix du lot 3 (`cc` au niveau 0, `lld`, Cranelift, `-Zthreads=8`, release,
  niveaux de CPU) ont été lancés sans attente, puis avec une attente sur le seul processus
  le plus occupé ; ils n'ont pas été repris. Ce qui atténue : l'outil qui chronomètre n'a
  pas changé de la nuit, et chaque variante a tourné à côté de son témoin, sous le même
  protocole (fiche, « La règle et le choix »).
- **La mesure « socle » d'EX-10 n'est pas faite en P0** (§12).
- **PIL-6 en partie** : les scripts de contrôle répondent en texte, pas en JSON (§9).
- **Règle n°3 et C-9** : pas de registre de commandes ni de réglages ; rattachement en P1.
- **Lots qui partagent des fichiers** : `.cargo/config.toml` est touché par L2 (l'alias)
  et par L3 ; `Cargo.toml` par L1, L2 et L3 (membres, profils, commentaires). Le tableau
  du brief avait déjà ce chevauchement ; les lots se sont suivis dans le temps, et l'agent
  qui conduit le chantier a raccordé ces fichiers à chaque fusion (DEC-082).
- **`tools/check.sh conformity` est écrit en français** (identifiants, commentaires,
  messages), contre `07-conventions-rust.md` ; son en-tête dit encore « autorisées par le
  mainteneur », dépassé par DEC-086 (l'ancien suivi des lots (archive), « En attente du mainteneur »). Résolu depuis :
  DEC-098, script traduit et en-tête corrigé, fusionné le 2026-11-17 (commit `2c570ad`).

**Choix faits en l'absence du mainteneur (DEC-090)**, repris tels quels de
`docs/specs/A-FAIRE-DANS-L-ORDRE.md` :

| Date | Choix | D'où vient la réponse |
|------|-------|-----------------------|
| 2026-11-17 | Un `cargo build` sans option à la racine ne construit que les crates du moteur (`default-members = ["crates/*"]`) : ni `xtask`, ni l'exemple. Les commandes avec `--workspace` et `cargo run -p …` couvrent tout. | Critère C-1 (`05-criteres-chiffres.md`) : il chronomètre `cargo build` ; l'outil de mesure ne doit pas se chronométrer lui-même. Pratique courante des workspaces Cargo. |
| 2026-11-17 | L'outil `xtask` reste sans dépendance (JSON lu et écrit à la main). | Brief P0, tâche 3 ; ses dépendances entreraient dans le `Cargo.lock` du workspace et dans tout build `--workspace`. |
| 2026-11-17 | Le lot 4 (CI) démarre pendant la relecture du lot 2 et se fusionne à son rang, après le lot 3. Ses étapes qui utilisent `xtask` sont écrites d'après l'interface du lot 2 et vérifiées à la fusion. | DEC-082 ; `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant le lot 3. |
| 2026-11-17 | `cargo-deny` 0.21.0 installé sur la machine de référence. | Brief P0, tâche 9. |
| 2026-11-17 | Deux mesures lancées en même temps dans le même dossier de build sont refusées par un verrou ; le verrou « un seul banc sur la machine » reste une consigne, à faire tenir par l'outillage des bancs. | `bench/README.md` (« un seul banc à la fois ») ; noté pour le lot 3. |
| 2026-11-17 | Un seul script, `tools/check.sh`, déroule tous les contrôles d'un lot, avertissements refusés ; la CI appelle le même script. Les contrôles d'`AGENTS.md` y renverront à la fusion du lot 4. | DEC-089 : la CI ne tourne qu'à la porte, donc ce qu'elle refuse doit être refusé avant la fusion d'un lot. Pratique courante : une seule source pour les contrôles locaux et ceux de la CI. |
| 2026-11-17 | La CI installe `cargo-deny` par `cargo install` à version épinglée, sans action tierce de plus. Elle contrôle aussi les avis de sécurité et les versions retirées, dans un job à part : un avis publié entre deux portes peut la faire échouer sans aucun commit. | Brief P0, tâche 9 ; DEC-061. Pratique courante des dépôts Rust pour les avis de sécurité. |
| 2026-11-17 | La CI refuse les avertissements par le réglage `build.warnings` de Cargo, et non plus par `RUSTFLAGS`, qui remplaçait les options de `.cargo/config.toml` (le niveau de CPU `apple-m1` n'était pas appliqué). Elle compile aussi le build instrumenté (`--all-features`) et la documentation. | Brief P0, tâche 9 ; notes de version de Cargo 1.97. |
| 2026-11-17 | Le lot 4 possède, en plus de `ci.yml` et `deny.toml`, `tools/check.sh` et la section « Licences » de `tools/check.sh conformity`. | Mêmes raisons ; le brief ne donnait que les deux premiers fichiers. |
| 2026-11-17 | Le lot 4 (CI) se fusionne juste après le lot 2, avant les mesures du lot 3, et non à son rang. | `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant. Les fichiers des lots 3 et 4 ne se croisent pas, et le lot 3 reçoit ainsi le script de contrôles unique. |
| 2026-11-17 | L'outil de mesure du temps de build tourne de bout en bout par une étape de `tools/check.sh` lancée seulement quand on la nomme (`build-time-tool`), que la CI appelle ; ses résultats s'appellent `<mesure>.not-a-measure.json` et la CI les garde 7 jours. | Relecture de conformité du lot 4 : ce que la CI refuse doit pouvoir être refusé avant la fusion d'un lot (DEC-089) ; `08-machine-de-reference.md` : rien de ce que la CI chronomètre n'est une mesure. |
| 2026-11-17 | La règle « une feature Cargo compile sur les trois systèmes » n'est pas écrite : c'est une règle nouvelle, laissée au mainteneur. La CI et `tools/check.sh` construisent avec `--all-features` parce que la seule feature d'aujourd'hui, `instrumentation`, le permet ; le script dit quoi changer le jour où une feature sera liée à une plateforme. | `04-stack-imposee.md` isole les SDK propriétaires « derrière une option de compilation », sans dire laquelle. |
| 2026-11-17 | `cargo xtask crate-graph` refuse tout paquet pris par un chemin hors du workspace : une dépendance déclarée par un membre, mais aussi un `[patch]` ou un `[replace]`, lus dans `Cargo.lock`. | DEC-061 et DEC-077. Vérifié sur un workspace d'essai avec `cargo-deny` 0.21.0 : son contrôle des sources ne regarde pas une dépendance par chemin, et son contrôle des licences saute une crate `publish = false` où qu'elle vive. |
| 2026-11-17 | Un résultat de mesure enregistre en plus l'empreinte de chaque fichier modifié, l'état thermique avant et après, l'éditeur de liens et le compilateur C. Le dossier personnel n'y paraît jamais (`<home>`). | `05-criteres-chiffres.md`, « Conditions », et « ne jamais publier un chiffre non reproductible » ; relecture de conformité du lot 2. |
| 2026-11-17 | Le lot 3 possède, en plus des fichiers du brief, la fiche du banc `bench/temps-de-build/README.md` et la commande du banc `bench/temps-de-build/measure.sh`, et traduit en anglais les commentaires français des trois fichiers de configuration. | `bench/README.md` : un banc a sa fiche ; `07-conventions-rust.md` : commentaires en anglais. |
| 2026-11-17 | Pour chiffrer ce que la version expérimentale ferait gagner (tâche 6), le lot 3 installe une nightly datée par rustup, hors de `rust-toolchain.toml`. | Brief P0, tâche 6 ; DEC-045 : le canal reste stable, le mainteneur décide sur les chiffres. |
| 2026-11-17 | La liaison dynamique des crates du moteur n'est mesurée que dans ce que le squelette permet : aucune crate du moteur n'a encore de code à lier. Le lot 3 décrit le mécanisme et la commande à relancer en P1. | Brief P0, tâche 4 : « chaque choix porte son chiffre » ; un chiffre sur des crates vides ne dirait rien. Notre choix : liaison statique par défaut, liaison dynamique en option de développement. |
| 2026-11-17 | Deux charges de mesure : « moteur » (`cargo build` simple, ce que C-1 chronomètre, sans édition de liens) et « exemple » (l'exemple instrumenté, seul exécutable du dépôt qui lie du code). En incrémental, la crate modifiée de la charge « exemple » est l'exemple lui-même. | `05-criteres-chiffres.md`, C-1 ; un éditeur de liens ou un backend ne se compare que là où quelque chose se lie. |
| 2026-11-17 | Les crates `cc`, `shlex` et `find-msvc-tools`, qui ne servent qu'aux scripts de build, passent à `opt-level = 0` en dev. C'est le seul changement de valeur du lot 3. | Mesure : −29 % sur le build à froid de l'exemple (`bench/resultats/P0/variantes/exemple-cold-cc-o0.json` contre `exemple-cold-temoin-2.json`). |
| 2026-11-17 | Éditeur de liens d'Apple par défaut ; pas de Cranelift ; aucune liaison dynamique activée ; `debug = "line-tables-only"` gardé. | Mesures du lot 3 (`bench/temps-de-build/README.md`) : `lld` ne lisait pas le SDK de macOS 27 en 1.99.1 (un programme d'essai a lié en 1.100.0, essai du 2026-11-17 et pas une mesure, §3.5 ; son gain se chiffre en P1) ; Cranelift demande la nightly (DEC-045), refuse le plancher `apple-m1` et ne gagne rien en incrémental ; les autres écarts sont dans le bruit. |
| 2026-11-17 | Le mécanisme de sélection du niveau de CPU au lancement n'est pas livré en P0 : seul le plancher `apple-m1` est activé, et la recette d'un build au niveau de la machine est écrite. Recommandation du lot 3, à trancher en P7 : sur Apple, un seul exécutable au plancher et des noyaux choisis à l'exécution ; sur x86-64, un exécutable par niveau et un lanceur. | Brief P0, tâche 5 : « décrire le mécanisme de sélection ». Vérifié sur la machine : la détection à l'exécution répond juste sous macOS. C'est un écart à T-BUILD-2, déclaré dans le design. |
| 2026-11-17 | La toolchain est épinglée à 1.99.1, la version de la machine de référence, et non à la stable du jour (1.100.0, sortie le 2026-11-12). Remplacée par la ligne suivante (DEC-118). | Brief P0, tâche 6. Cargo 1.100 change la disposition de son dossier de build, et les tests de l'outil de mesure n'ont tourné qu'avec 1.99 ; l'épinglage avance quand ils passent avec la nouvelle disposition, et les chiffres se refont alors. |
| 2026-11-17 | La toolchain passe à 1.100.0 (DEC-118). L'outil de mesure n'avait rien à adapter à la nouvelle disposition du dossier de build : il suit les fichiers que lui annoncent les messages JSON de Cargo, pas les chemins du dossier, et ses tests passent en 1.100.0. Les chiffres de P0 restent ceux de 1.99.1 ; ceux de C-1 se refont en P1. | DEC-118 ; lot `P1-toolchain-1-100` et sa relecture complète. Cargo 1.100 rend stables ses propres lints (CHANGELOG de Cargo, https://doc.rust-lang.org/nightly/cargo/CHANGELOG.html : « Stabilize Cargo's own linting system » en 1.100 ; `build.warnings`, stable en 1.97, ne couvre ces lints que depuis cette stabilisation : sa prise en charge des lints de Cargo n'est notée qu'en nightly dans la 1.98) : `unused_workspace_dependencies` est permis dans le workspace, la pile imposée y étant déclarée avant usage (liste de départ de la règle `docs/regles/04-stack-imposee.md`, l. 28-30, et en-tête de `[workspace.dependencies]` ; le lot L0 de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` déclare les dépendances de tous ses lots) ; ce `allow` est compensé par un contrôle demandé au lot d'outillage LT : chaque entrée de `[workspace.dependencies]` doit être citée par un design ; `unused_dependencies` est refusé, dans le workspace par `tools/check.sh` (`CARGO_BUILD_WARNINGS=deny`), dans les projets de `bench/` par leur table `[lints.cargo]`. Ce lint ne s'exerce que quand Cargo compile toutes les cibles du paquet hors tests (`check`, `build`, `clippy`, `test`, ou `run` sans filtre de cible) : l'étape `bench` de `tools/check.sh` (`clippy --all-targets`) et la commande du banc (`build --release` complet, ou `run` sans filtre) le font passer ; une commande qui choisit ses cibles (`--lib`, `--bin`), `cargo doc`, `fmt`, `tree` ou `metadata` ne le passent pas. Il ne regarde que `[dependencies]` et `[build-dependencies]` : Cargo ne vérifie pas les `[dev-dependencies]`. |
| 2026-11-17 | Pas de cache de build partagé entre arbres de travail pour l'instant. | Mesure du lot 3 : le premier build d'un arbre neuf coûte moins d'une seconde pour le moteur, quatre pour l'exemple. La question se repose en P1 et se tranche avant P2, à l'arrivée des grosses dépendances. |
| 2026-11-17 | Le verrou « un seul banc à la fois sur la machine » est tenu par la commande du banc (`bench/temps-de-build/measure.sh`), qui refuse aussi de partir quand un compilateur ou une mesure tourne, attend une machine calme et relève les conditions. Ses seuils sont des réglages : charge totale 400 %, attente 600 s. L'outil `cargo xtask build-time`, lancé directement, ne tient que le verrou de son dossier de build. | `bench/README.md` : un seul banc à la fois ; relecture complète du lot 3. La limite de 400 % est un raisonnement (quatre cœurs sur douze), pas une mesure. |
| 2026-11-17 | Les séries publiées ont été reprises après la correction du script du banc au second tour de relecture, qui changeait la règle d'attente : elles sortent de sa version `2f6a5f7`, lancée sur le commit `25c918e`. Elles n'ont **pas** été reprises après les trois retouches suivantes du script : le nettoyage du troisième tour (`e5d4741`), le verrou pour toute la machine, le refus quand l'outil de mesure tourne et la lecture des réglages (`46754db`), puis l'en-tête seul (`b9888dc`). Les variantes, qui portent les choix du lot, sortent elles des premières versions du protocole (sans attente, puis attente sur le seul processus le plus occupé) et n'ont pas été reprises non plus. | `.claude/agents/mesures.md` : « un chiffre sorti d'un banc corrigé depuis ne se publie pas ». Deux comparaisons avec un faux `cargo`, pour une série lancée seule avec les réglages par défaut : le relecteur du troisième tour entre la version `2f6a5f7` et le nettoyage ; l'implémenteur entre la version `2f6a5f7` et la version finale, sur les trois mesures (statut, sorties, relevé, journal, commande reçue par `cargo`) : aucune différence. Aucune des 75 séries n'en chevauche une autre. Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la limite, et les scripts de comparaison ne sont pas versionnés. Pour les variantes : l'outil qui chronomètre n'a pas changé, et chaque variante a tourné à côté de son témoin. La règle prise à la lettre demande une reprise : une commande par série, si le mainteneur la veut (fiche du banc, « La règle et le choix »). |
| 2026-11-17 | La CI de fin de chantier a échoué à son premier passage ; sa correction passe par un lot de correction (`lot/P0-test-couleur`) : un implémenteur, la relecture complète, la conformité, les contrôles, la fusion dans `develop`, puis `develop` dans `main` une seconde fois. Seul le test est corrigé : l'outil de mesure n'est pas touché. | DEC-078 : toute livraison de code est relue, même petite ; DEC-089 : l'agent corrige si la CI échoue. L'outil ne lit jamais le texte du journal de Cargo, seul le test le faisait ; toucher à l'outil obligerait à reprendre les séries publiées. |
| 2026-11-17 | La CI garde `CARGO_TERM_COLOR=always`, que les contrôles locaux ne posent pas. La différence est écrite au design (§3.6) ; le test fautif fixe lui-même la couleur du build qu'il lit. | Pratique des autres projets : les workflows Rust sur GitHub posent cette variable, parce que la CI n'a pas de terminal ; en local, Cargo choisit seul. Un test ne dépend pas de l'environnement de qui le lance. Limite : si le `--color never` du test est retiré, seuls la CI ou un poste réglé de même le verront. |
| 2026-11-17 | La commande du banc sort en statut 3, 4 ou 5 en plus de 0, 1 et 2 (refus, charge illisible, masquage échoué) ; le §9 ne promet « 0, 1 ou 2 » que pour `tools/check.sh` et `cargo xtask`. Écart laissé tel quel jusqu'au portage de la commande en Rust (DEC-100), qui fixera un seul jeu de statuts. | Relecture de conformité du lot `P1-conformity-script-fixes`. |
| 2026-11-17 | Étape `bench` ajoutée à `tools/check.sh` par le lot `P1-prep-maths`, en avance sur le lot d'outillage LT de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, qui la reprend : elle contrôle les projets de `bench/`, hors du workspace, et seule la machine de référence la lance. | Relecture de conformité du lot `P1-prep-maths` : un banc est du code, contrôlé avant sa fusion (DEC-078, DEC-089) ; ses boucles lisent la bibliothèque de maths de Trillion3D par un lien local. |

**Propositions de règles de ce design.** DEC-090 permet de trancher un doute, pas d'écrire
une règle : ces deux propositions attendent le mainteneur.

1. **Aucun chiffre publié, critère ou banc, ne vient d'un build instrumenté.** Le profil
   `profiling` sert à comprendre, pas à publier. Raison : la règle « coût nul quand
   l'instrumentation est désactivée », et les coûts de §5 et §6.
2. **Aucune de nos crates n'a de script de build sans justification dans son design**
   (EX-12, `BLD-R9`). Aucun contrôle automatique ne le ferait tenir aujourd'hui ; il
   pourrait s'ajouter à `crate-graph`.

**Risques.**

- **Les chiffres de P0 ne disent rien d'un moteur** : chaque choix de §3.5 se remesure en
  P1, et se change par amendement s'il ne tient plus.
- **La mesure par défaut ne lie aucun exécutable** : C-1, tel que défini, ne voit pas
  l'éditeur de liens. À partir de P1, le rapport publie aussi une charge qui relie un
  exécutable du moteur.
- **Le bruit** : jusqu'à 16,4 % entre séries identiques sur l'exemple, 21 à 34 % sur la charge
  « moteur » (§3.5). Pour lire un écart de quelques pour cent en P1, il faut une machine
  au repos, des reprises, et un témoin de la même session.
- **Un arbre de travail lit la configuration de Cargo du dépôt principal** (§3.4). Remède
  possible : ranger les arbres hors du dépôt principal.
- **La clé `paths` de Cargo** échappe à `crate-graph` et à `cargo-deny`.
- **La preuve de coût nul ne tourne que sous macOS.**
- **Un build instrumenté laissé sans profileur grossit sans limite.** Piste pour P1 : une
  option de build « enregistrer seulement quand un profileur est connecté ».
- **Le profil `profiling` hérite de la LTO complète** : non chronométré, mais le release
  dont il hérite coûte 2,112 s après une seule ligne changée
  (`bench/resultats/P0/variantes/exemple-release-incremental-apple-m1.json`).
- **La toolchain a changé depuis les chiffres de P0** : ils ont été pris en 1.99.1, la
  toolchain est 1.100.0 (DEC-118) ; ceux de C-1 se refont en P1. `lld`, qui ne lisait
  pas le SDK de macOS 27 en 1.99.1 : un programme d'essai a lié avec en 1.100.0 (essai
  du 2026-11-17, pas une mesure, `bench/resultats/P1/lieurs-1.100.txt`, §3.5). L'éditeur
  de liens d'Apple reste le défaut tant que le gain de `lld` avec ce SDK n'est pas
  chiffré, en P1.
- **Une entrée abandonnée de `[workspace.dependencies]` n'est plus signalée** : le lint
  `unused_workspace_dependencies` est permis dans le workspace (journal du 2026-11-17).
  Contrôle demandé au lot d'outillage LT : chaque entrée doit être citée par un design.
  Tant qu'il n'existe pas, rien ne le vérifie.
- **Coût de la CI** : non mesuré (§3.6).
- **Version de Tracy** : le profileur de la machine doit rester à la version du client
  embarqué (0.14.1) ; à recompiler quand `tracy-client` passera à 0.15.0.

**À inscrire au brief de P1** (pour le rapport de chantier). `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md` ne
prend en entrée ni `001-workspace-sommaire-et-validation.md` ni ce design, et ne confie à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` aucun des
points suivants :

- prendre `001-workspace-sommaire-et-validation.md` et ce design en entrée ;
- l'ordre de démarrage tiré du graphe et l'arrêt inverse (EX-4, `BLD-R10`) ; l'hôte, la
  phase et les plateformes déclarés par données (EX-3) ; les dépendances publiques et
  privées (EX-2) ;
- la première mesure « socle » et les seuils du froid, du socle et du « sans changement »
  (EX-10) ;
- une charge de mesure qui relie un exécutable du moteur ;
- la décision du cache de build partagé, chiffres à l'appui, avant P2 (EX-11) ;
- les mesures à refaire : éditeur de liens, Cranelift, liaison dynamique des crates du
  moteur, profil dev (dont le niveau des crates de macros), frontal parallèle, gain
  d'exécution de `apple-m2`, coût d'un build `profiling` ;
- l'exposition par commande de l'outillage de P0 et de l'état de l'instrumentation ; le
  passage de ses options au registre de réglages ;
- si le mainteneur l'accepte, le contrôle « pas de script de build » dans `crate-graph`.

Et plus loin : le coût des verrous du client Tracy, avec de vraies zones GPU (P2) ; la
sélection du niveau de CPU et les chemins de sources dans le build livré (P7).

**Questions pour le mainteneur** (aucune posée pendant son absence ; à la porte) :

**Réponses du mainteneur, le 2026-11-17**, par questionnaire (« Choix du mainteneur » des specs) ;
le texte des questions est laissé tel qu'il a été posé :

| Question | Réponse | Décision |
|:--------:|---------|----------|
| 1 | exceptions admises, pour les seuls builds instrumentés | DEC-093 |
| 2 | les deux règles sont écrites | DEC-094 |
| 3 | correction en P7, à la livraison | DEC-095 |
| 4 | sélection du niveau de CPU livrée en P7 | DEC-096 |
| 5 | canal stable ; version expérimentale remesurée en P1 | DEC-097 |
| 6 | le script se traduit en anglais, dans un commit dédié | DEC-098 |
| 7 | `cfg` de plateforme pour un SDK ; toute feature compile sur les trois systèmes | DEC-099 |
| 8 | logique du banc portée en Rust en P1 ; scripts admis d'ici là | DEC-100 |
| 9 | écart accepté : les séries ne sont pas reprises | DEC-092 |


1. **Les exceptions de l'instrumentation** (§5) : les trois threads du client Tracy ; ses
   verrous sur le chemin d'une frame, un par marque de fin de frame et quatre par zone
   GPU, coût en temps non mesuré en P0 (mesure en P2) ; le client hors de
   l'ordonnanceur ; les threads de travail de l'exemple. **Recommandation** : les admettre
   pour les seuls builds instrumentés, jamais dans un build publié ni dans un build qui
   produit un chiffre publié.
2. **Les deux propositions de règles** ci-dessus.
3. **DEC-067** : corriger les chemins de sources par le remplacement des préfixes dans la
   commande de livraison de P7, ou par `trim-paths` dans le profil release quand il sera
   stable ?
4. **T-BUILD-2** : accepter que la sélection au lancement soit livrée en P7, avec la
   recommandation du lot 3 comme point de départ.
5. **DEC-045** : la nightly ne gagne rien de lisible sur le squelette (§3.5) ; le canal
   stable est le défaut en vigueur, la décision est au mainteneur.
6. **`tools/check.sh conformity`** en français : le traduire en un commit dédié, ou
   l'admettre ?
7. **Une feature compile sur les trois systèmes** : l'écrire comme règle, ou isoler un SDK
   propriétaire par un `cfg` de plateforme ?
8. **La commande du banc en bash** (`bench/temps-de-build/measure.sh`), alors que DEC-010
   dit que les outils s'écrivent en Rust ; `tools/check.sh` est un précédent, et ses
   conditions ne sortent qu'en texte (PIL-6). **Recommandation** : porter cette logique
   dans `cargo xtask build-time` en P1, avec le registre de commandes et de réglages ;
   l'admettre d'ici là.
9. **Reprendre les séries publiées** avec la version finale de la commande du banc, ou
   accepter l'écart déclaré plus haut ?

### Questions du §15 (lot LT de P1)

Posées au mainteneur à la porte de ce design, avec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`. Chacune porte la
recommandation de l'architecte ; rien n'est acquis avant sa réponse. **Depuis la préparation de
la validation (DEC-223, §15.20)** : A1, A2 et A6 sont **tranchées par DEC-224** (2026-11-19),
toutes trois selon la recommandation, option (a) de §15.20 ; A8 passe à la mesure, avec son
défaut ; A3, A4, A5, A7 et A9 sont des choix de l'outillage que la validation du design retient ;
A10 est close (DEC-189). La table ci-dessous reste pour la trace.

| # | Question | Recommandation | Où |
|:--:|----------|----------------|-----|
| A1 | **Lecture de DEC-100 après le portage du banc.** DEC-100 n'admet les trois scripts bash que « jusqu'au portage du banc dans `cargo xtask` ». Le portage fait, que deviennent `tools/check.sh conformity`, `tools/check.sh` et **les quatre autres scripts suivis par git**, que DEC-100 ne nomme pas (`tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh`) ? | (1) `tools/check.sh conformity` se porte en Rust dans LT4, dans un paquet sans dépendance au moteur (`tools/conformity/`) dont le binaire se lance sans Cargo pendant une mesure : ses reports sont des problèmes d'analyse que le bash tient mal. (2) `tools/check.sh` reste en bash, **réduit à une liste d'étapes qui n'appellent que `cargo`, le binaire de conformité et `cargo xtask call`**, sans logique ; sous Windows il demande Git Bash, comme aujourd'hui en CI. C'est la commande que `AGENTS.md`, la CI et les relectures nomment ; `dev.check.run` la rejoint au registre ; le porter entièrement se reposerait en P2. (3) Les trois générateurs se portent en commandes (`dev.crate_map.generate`, `dev.spec_index.generate`, `dev.crate_skeleton.create`), sorties identiques à l'octet ; `tools/normaliser-etudes.sh` est retiré, ses corrections devenant des refus du contrôle. Après LT, le seul script hors de Rust est `tools/check.sh`. **Tranchée : retenue telle quelle (DEC-224, A1 (a))** | §15.7, §15.8 |
| A2 | **La section « Licences » du contrôle de conformité** (lot de la CI de P0, clos) : la porter, ou la retirer ? | La retirer : elle refait l'étape `deny` de `tools/check.sh`, que la CI lance déjà dans le même job. Une seule voie pour les licences. Conséquence : LT4 retire tout le script, section « Licences » comprise ; `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14 lui donne le script entier (D5 faite). **Tranchée : retirée (DEC-224, A2 (a))** : la section disparaît sans être portée dans `tools/conformity/`, l'étape `deny` la couvre | §15.7 |
| A3 | **Fichiers du lot LT** : réglée sans le mainteneur. `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §14 donne à LT `.github/workflows/ci.yml`, `bench/shared/**`, la ligne `members` du `Cargo.toml` racine, les tests de listes des bancs, et, depuis la demande D5 (faite), `tools/conformity/**`, les quatre scripts de `tools/` qu'il retire (A1), tout `tools/check.sh conformity`, section « Licences » comprise (A2), et, dans les projets de `bench/` qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` | Rien à décider : gardée pour la trace | §14, §15.5, §15.7, §15.16 |
| A4 | **`bench-runner` entre dans le workspace**, membre hors couches comme `xtask` (`kind = "tool"`, sans couche, hors de `tools/crates.tsv`), pour être l'endroit unique de la partie « machine » des bancs et des listes de variables de build | Oui : sinon la même logique vit deux fois (`xtask` et `bench/shared`), ou un banc compile tout `xtask` | §15.5, §15.14 |
| A5 | **« Chaque entrée de `[workspace.dependencies]` est citée par un design »** : un chantier dont aucun design n'est écrit (P2 à P10) n'a pas de design qui cite sa pile | Admettre la citation par la table de `docs/regles/04-stack-imposee.md` tant qu'aucun design du chantier de la ligne n'est `VALIDÉ` ; ensuite, seule une section 10 de design compte | §15.2 |
| A6 | **Deux reports « à trancher » du contrôle de code propre** (l'ancien suivi des lots (archive)) : (a) le suffixe `_unchecked` : refuser seulement une fonction de chez nous qui porte ce nom, et admettre l'appel d'une fonction sûre d'une bibliothèque qui le porte (`toml_parser::Raw::new_unchecked`) ? (b) le type `&'static mut` : l'admettre, en ne refusant que l'élément `static mut` ? | Oui aux deux : un appel `unsafe` est déjà refusé par `unsafe_code = "forbid"`, le nom seul chez un tiers ne dit rien ; un `&'static mut` obtenu en Rust sûr (une fuite de boîte, par exemple) est tenu par le compilateur, quand un `static mut` demande `unsafe`. **Tranchée : oui aux deux (DEC-224, A6 (a))** : LT4 écrit les deux règles précisées | §15.7 |
| A7 | **Un seul jeu de statuts de sortie** : celui de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md` §3.12.1 pour tout l'outillage (`xtask`, `bench-runner`, la série, le binaire de conformité) ; la charge illisible (4 de `bench-runner` et de `measure.sh`) devient un refus (3, code général `unavailable`, raison `load_unreadable` dans `details`) ; l'échec du masquage (5 de `measure.sh`) et les statuts de signal que le script choisissait (129, 130, 143) disparaissent | Oui | §15.5, §15.12 |
| A8 | **Cache de build partagé entre arbres de travail** : le protocole et la règle de décision du §15.11 ; la décision elle-même au rapport de P1, avant P2 | Accepter le protocole ; trancher sur les chiffres du rapport | §15.11 |
| A9 | **Étape `module-presence` en local** : profil `dev` seulement (quatre builds de `p1-simulation`), le profil `release` en CI seulement | Oui : la marque de construction ne dépend pas du profil (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §3.2) ; la CI couvre le profil livré | §15.8 |

**Écart déclaré à DEC-100** : le banc est porté (LT2) avant le registre de commandes (LT3) et
de réglages (LT5), alors que DEC-100 le porte « avec » eux ; raison et coût au §15.5.

**Demandes du lot LT aux autres designs** (détail au §15.16 ; transmises par l'agent
qui conduit le chantier, ce design ne les écrit pas chez eux) :

| # | À | Demande |
|:--:|---|---------|
| D1 | `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` (L4) | marquer le test `settings_coverage` `#[ignore = "run by the settings-coverage step"]` |
| D2 | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§12, son L7) | marquer les tests `parity_*`, `parity_terminal_to_catalog` et `dev_federation` `#[ignore = "run by the command-parity step"]` |
| D3 | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§9, L7) | `profiling.status` rend un champ `mode` (`off`, `full`, `on_demand`), lu dans `t3dd_profiling::INSTRUMENTATION_MODE` |
| D4 | `007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§9.3, son L1) | publier la liste des domaines du socle et de l'outil `t3dd` comme une constante de `t3dd_command`, que `dev.crate_graph.check` lit à LT3 |
| D5 | `001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§14, ligne LT) | ajouter aux fichiers de LT : `tools/conformity/**` ; `tools/gen-carte-crates.sh`, `tools/gen-index-specs.sh`, `tools/gen-squelette.sh`, `tools/normaliser-etudes.sh` (retirés) ; toute `tools/check.sh conformity`, section « Licences » comprise (A2) ; dans les projets de `bench/` qui recopient les listes, les copies, `LEFT_OUT_OF_XTASK` et leur `Cargo.lock` |

**Ce qui a changé dans le §15, et où :**

| Date | Version | Ce qui a changé | Où |
|------|---------|-----------------|-----|
| 2026-11-17 | première écriture (`1e9717a`) | le §15 entier | §15, §13, §14 |
| 2026-11-17 | reprise après la lecture de conformité (« à reprendre ») | commandes `dev.module_presence.check` et `dev.settings_coverage.check` ; cas du vocabulaire fabriqués à l'exécution depuis les motifs exportés ; listes qui disent une règle écrites dans le code, que seul le mainteneur étend ; les quatre générateurs en bash (A1) ; la conformité dans un paquet sans dépendance au moteur, binaire lancé sans Cargo pendant une mesure ; étape `profiling-full` ; demandes D1 à D5 ; réglages `dev.hardcoded.*` alignés sur `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §9 ; `dev.bench.cooldown_seconds` ; `&'static mut` joint à A6 ; pile du lot LT (§15.13) et §9, §10 ; fichiers de LT complétés ; corrections mineures (domaines du socle, fichiers de résultat cités, `cargo metadata --locked`, écart à DEC-100, variantes du vocabulaire, limite `.mesh`/`.task`, Windows, codes et signaux, prise d'effet des réglages, colonnes des passes) | §1, §9, §10, §13, §14, §15 |
| 2026-11-17 | points restants de `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md` §4 (demande 28, demande 29, demande 30, demande 38) | clés de LT4 déclarées par `core-L0b` ; règle de propriété de `bench/shared` et des tests de listes des bancs (seuls les lots de bancs préparatoires avant LT2, LT seul ensuite) ; devenir de la section « Licences » selon A2 ; LT6 attend `commandes-L6` | §13 (A2), §14 (LT4, LT6), §15.5 |
| 2026-11-17 | lecture de conformité courte (« à reprendre ») | LT2 attend la fusion de tous les lots de bancs préparatoires de P1 (décision de l'agent qui conduit), raison fausse retirée ; A2 et A3 mises à jour après D5 (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` donne tout le script à LT) | §13 (A2, A3), §14 (LT2), §15.5 |

