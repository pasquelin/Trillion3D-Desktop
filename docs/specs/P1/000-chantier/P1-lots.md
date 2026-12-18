# P1 — Lots de code : table, ordre, conflits, consignes

> Pour l'agent qui conduit le chantier. Rédigé le 2026-11-17 par un architecte, à partir du
> §14 « Découpage en lots » des sept designs de P1 (tous `SOUMIS`, aucun `VALIDÉ`), du §14 de
> `docs/specs/P1/008-modules-et-build/spec-technique/workspace.md` (passes du lot LT), de `docs/specs/P1/000-chantier/P1-coeur.md`, de
> `docs/regles/agents/README.md` (« Règles de parallélisme ») et de `docs/specs/000-etudes/suivi/ETAT.md`.
> **Mis à jour sur les designs du commit `154fa75`.** `e26283b` a fermé les 24 incohérences
> de la première version (`6d459c3`), `db22750` les 14 de la deuxième (`82d71a7`), `154fa75`
> les trois de la troisième (§4.3) : plus aucune n'est ouverte. Ce document ne change aucun
> design : là où un §14 se tait ou se contredit, il le dit.
> **Mis à jour le 2026-11-18 pour DEC-136** (tout est multijoueur par défaut, et sa précision
> par le mainteneur : un jeu solo retire les modules du réseau et du serveur et ne paie rien
> pour eux), sur les §14 amendés des sept designs : **quatre lots neufs** (`ecs-L10`, `ecs-L11`,
> `frame-L9`, `frame-L10`), **une passe neuve** (`core-LT7`) et des contenus complétés, marqués
> « DEC-136 » dans les tables (§4.4) ; repris le même jour sur la relecture de conformité
> (aucune boucle entre lots, vagues et comptes refaits).
> **Mis à jour le 2026-11-18 pour la seconde passe d'amendement** (études de P1 et des chantiers
> suivants, DEC-142 à DEC-184, étude du son) : contenus, tests et dépendances des sept designs, sur
> les §14 amendés de `core.md`, `ordonnanceur.md`, `frame.md` et `workspace.md` et sur ce que
> l'architecte de `ecs.md`, `scene.md`, `commandes.md` et `reglages.md` a transmis ; **un lot neuf**
> (`scene-L10`, la fusion des scènes, DEC-143) ; marques « seconde passe » dans les tables ; bancs
> préparatoires nouveaux au §1.8 ; vagues et comptes refaits (§2.2, §2.3, §4.5).
> **Mis à jour le 2026-11-18 pour la troisième passe d'amendement** (études de l'audio, de l'interface,
> des grands mondes, des effets, du code de jeu, de l'éditeur et de l'export web, DEC-185 à DEC-215) :
> aucun lot neuf ; contenus, tests et trois dépendances nouvelles, marqués « troisième passe » ; bancs
> `prep-panne-systeme` et `prep-monde-cle` au §1.8 ; vagues recalculées, inchangées (§2.2, §2.3, §4.5,
> points 77 à 82).
> **Mis à jour le 2026-11-19 pour la passe de cohérence** (`ordonnanceur.md`, `frame.md` et `ecs.md`
> au commit `fbc4886`, puis `7875b83` pour les domaines `task.*` et `setting.*` ; `core.md`,
> `commandes.md`, `reglages.md`, `scene.md`, `workspace.md` au commit `2fac2a7` ; accords entre
> designs au commit `11d31d1` ; contre-relecture de l'exécution : `67ce740` pour `core.md`, `commandes.md`, `reglages.md`, `40f6081` pour `ordonnanceur.md`, `frame.md`, `ecs.md`) : aucun lot neuf, aucune dépendance neuve entre lots ;
> contenus de `core-L1`, `core-L6`, `core-L0b`, `commandes-L3`, `commandes-L4`, `core-LT2` et
> `core-LT3` complétés, marqués « passe de cohérence » ; vagues inchangées.
> **Mis à jour le 2026-11-19 pour DEC-223** (les designs de P1 se valident sans attendre leurs bancs de
> mesure ; commit `6cf53b3` et les §13 « Préparation de la validation » des designs) : **aucun lot de code
> n'attend plus un banc** ; un point qui attendait une mesure code son défaut, et la mesure, après la
> validation, ne change qu'une valeur ou quelques lignes derrière une interface inchangée ; **un lot neuf**,
> `commandes-L10` (la table de synonymes) ; contenus, réglages et tests ajoutés à `core-L1`, `L3`, `L8`,
> `commandes-L1`, `L3`, `ordonnanceur-L1`, `L2`, `L5`, `ecs-L3`, `frame-L6`, `scene-L1`, `scene-L10`,
> marqués « DEC-223 » dans les tables ; 74 lancements ; vagues inchangées (§2.2, §4.5, point 86).
> **Mis à jour le 2026-11-19 pour DEC-226** (amendement validé de `core.md`, `commandes.md` et
> `reglages.md`, §14) : `core-L0` n'inscrit plus les six crates neuves ; chaque lot qui crée une
> crate inscrit sa ligne dans `tools/crates.tsv` et régénère la carte, dans le même commit
> (`core-L4`, `L5`, `L6`, `L8`, `commandes-L3`, `reglages-L2`) ; aucun lot neuf, aucune
> dépendance neuve (§3.1, §4.5 point 89, §5).
> **Mis à jour le 2026-11-26 pour DEC-236 et DEC-237** (les valeurs en dur levées avant la fusion de
> `core-LT5` ; la façade coupée, le registre d'abord) : **seize lots neufs** — les treize lots `levee-*`
> et `levee-tooling` (§1.9), `commandes-L4c` (`commandes.md` amendement 32 point 18) et `commandes-L4d`
> (`commandes.md` amendement 33) — ; `core-L7` remplacé par `core-L7a` puis `core-L7b` (`core.md`
> amendement 25) ; la reprise de `core-LT5` sur sa branche ; lignes reprises : `ecs-L6c`, `ecs-L7`,
> `ecs-L8`, `frame-L3`, `frame-L6`, `scene-L4`, `scene-L7`, `commandes-L3`, `commandes-L6`,
> `commandes-L10b`, `core-LT5`, `core-LT6`, et partout où `core-L7` était attendu ; vagues refaites à
> partir de V12 (§2.2), ordre de fin à la fin du fichier.

Règles qui s'appliquent à tout ce qui suit :

- **DEC-107** : aucun lot d'un design ne part avant que ce design porte `Statut : VALIDÉ`.
  Un lot qui dépend d'un lot d'un autre design attend en plus la fusion de ce lot.
- **DEC-238** (remplace DEC-106) : jamais plus de huit sous-agents en même temps — implémenteurs, agents de
  mesures, de conformité, relecteurs compris.
- **DEC-082, DEC-089** : un arbre part du dernier `develop` ; un lot qui ne dépend pas du
  code du précédent n'attend pas sa relecture ; les lots se fusionnent un à un ; seuls la
  ligne `members` du `Cargo.toml` racine et `Cargo.lock` se raccordent à la fusion.
- **DEC-121** : chaque relecture complète se lance dans Claude Code par le mainteneur.
- Les bancs se **mesurent** un à un sur la machine, jamais pendant un autre banc ; ils
  peuvent s'**écrire** en parallèle.
- **DEC-223** : les bancs préparatoires se mesurent après la validation de leur design, sans
  retenir de lot ; aucune colonne « Dépend de » n'attend plus de « réponses de `prep-…` ». Chaque
  point qui attendait une mesure code son défaut et la règle qui le décidera (les §13 des
  designs) ; la mesure, ensuite, change une valeur, ou quelques lignes derrière une interface
  inchangée, par un amendement. Les seuls résultats cités dans une colonne « Dépend de » sont
  ceux déjà reçus.
- **`[workspace.dependencies]` n'a que deux auteurs en P1** : `core-L0` (sections
  « Foundation » et « Commands ») et `core-L0b` (une section par autre design). Aucun autre
  lot, ni l'agent qui conduit, n'y écrit (`core.md:2649`, `core.md:2710-2712`).
- **Une dépendance de chemin vers une crate qui n'existe pas encore ne compile pas.** Les
  crates du squelette de P0 existent toutes (vides) ; les six crates neuves de P1
  (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`, `t3dd_link`,
  `t3dd_settings_macros`) n'existent qu'après la fusion du lot qui les crée. Un manifeste qui
  en nomme une attend ce lot (§4.2, point 26, fermé dans les designs) ; un manifeste qui n'attend
  pas ce lot ne la nomme pas, et le lot qui l'attend ajoute **sa seule ligne** : deux exceptions
  écrites, `scene-L7` pour `t3dd_module` et `reglages-L2` pour `t3dd_settings_macros` (§3.1).

Notation : `core-L3` = lot L3 de `docs/specs/P1/001-core/spec-technique/core.md`. Préfixes : `core`, `commandes`,
`ordonnanceur`, `ecs`, `frame`, `reglages`, `scene`. Branche d'un lot :
`lot/P1-<préfixe>-<L#>` ; passe de LT : `lot/P1-core-LT<n>`. Les colonnes « Dépend de »
reprennent les §14 tels quels : ce document n'y ajoute plus rien.

---


## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, l'en-tête, les sections courtes et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md) | 22 | 1. Table des lots |
| [01-01-p2-1-1-core-md-14.md](P1-lots/01-01-p2-1-1-core-md-14.md) | 5 | 1.1 core.md (§14) |
| [01-01-p3-lignes-de-tableau-id.md](P1-lots/01-01-p3-lignes-de-tableau-id.md) | 14 | lignes de tableau : Id … core-L6b |
| [01-01-p4-lignes-de-tableau-modules-garde.md](P1-lots/01-01-p4-lignes-de-tableau-modules-garde.md) | 11 | lignes de tableau : modules-garde … core-L7a (core.md amendement 25, DEC-237 : la façade coupée, |
| [01-01-p5-lignes-de-tableau-core-l7b-core-md-a.md](P1-lots/01-01-p5-lignes-de-tableau-core-l7b-core-md-a.md) | 11 | lignes de tableau : core-L7b (core.md amendement 25) … core-LT |
| [01-01-p6-suite-passes-de-lt-core-md-14-worksp.md](P1-lots/01-01-p6-suite-passes-de-lt-core-md-14-worksp.md) | 15 | suite : Passes de LT (core.md §14, workspace.md §14, qui nomme les sept depuis la seconde passe ; LT7 née de DEC-136), jamais … |
| [01-01-p7-1-2-commandes-md-14.md](P1-lots/01-01-p7-1-2-commandes-md-14.md) | 7 | 1.2 commandes.md (§14) |
| [01-01-p8-lignes-de-tableau-id.md](P1-lots/01-01-p8-lignes-de-tableau-id.md) | 12 | lignes de tableau : Id … commandes-L4 |
| [01-01-p9-lignes-de-tableau-commandes-l4d-comm.md](P1-lots/01-01-p9-lignes-de-tableau-commandes-l4d-comm.md) | 23 | lignes de tableau : commandes-L4d (commandes.md amendement 33, DEC-237) … commandes-L15 |
| [01-01-p10-1-3-ordonnanceur-md-14.md](P1-lots/01-01-p10-1-3-ordonnanceur-md-14.md) | 17 | 1.3 ordonnanceur.md (§14) |
| [01-01-p11-1-4-ecs-md-14.md](P1-lots/01-01-p11-1-4-ecs-md-14.md) | 5 | 1.4 ecs.md (§14) |
| [01-01-p12-lignes-de-tableau-id.md](P1-lots/01-01-p12-lignes-de-tableau-id.md) | 21 | lignes de tableau : Id … mondes-graphe-de-pas (créé par le conducteur le 2026-12-10,  |
| [01-01-p13-lignes-de-tableau-modules-ressources.md](P1-lots/01-01-p13-lignes-de-tableau-modules-ressources.md) | 24 | lignes de tableau : modules-ressources-rechargees (créé par le conducteur le 202 … ecs-L9 |
| [01-01-p14-lignes-de-tableau-ecs-l10.md](P1-lots/01-01-p14-lignes-de-tableau-ecs-l10.md) | 9 | lignes de tableau : ecs-L10 … ecs-L12 (ecs.md amendement 28 point 1, 2026-11-27) |
| [01-01-p15-suite-ecs-l3-et-core-l5-verifie-le-m.md](P1-lots/01-01-p15-suite-ecs-l3-et-core-l5-verifie-le-m.md) | 16 | suite : ecs-L3 et core-L5, vérifié : le manifeste de t3dd_ecs nomme t3dd_journal, crate neuve |
| [01-01-p16-1-5-frame-md-14.md](P1-lots/01-01-p16-1-5-frame-md-14.md) | 7 | 1.5 frame.md (§14) |
| [01-01-p17-lignes-de-tableau-id.md](P1-lots/01-01-p17-lignes-de-tableau-id.md) | 10 | lignes de tableau : Id … frame-L3b (frame.md amendement 12, 2026-11-27) |
| [01-01-p18-lignes-de-tableau-frame-l4.md](P1-lots/01-01-p18-lignes-de-tableau-frame-l4.md) | 13 | lignes de tableau : frame-L4 … frame-jeton-arret |
| [01-01-p19-lignes-de-tableau-frame-l6b-frame-md.md](P1-lots/01-01-p19-lignes-de-tableau-frame-l6b-frame-md.md) | 16 | lignes de tableau : frame-L6b (frame.md amendement 14 points 121 à 139 ; frame.m … frame-regel (créé par le conducteur le 2026-12-09, demandes  |
| [01-01-p20-1-6-reglages-md-14.md](P1-lots/01-01-p20-1-6-reglages-md-14.md) | 54 | 1.6 reglages.md (§14) … 1.7 scene.md (§14) |
| [01-01-p21-1-8-bancs-preparatoires-ajoutes-ou-e.md](P1-lots/01-01-p21-1-8-bancs-preparatoires-ajoutes-ou-e.md) | 51 | 1.8 Bancs préparatoires ajoutés ou étendus par les seconde et troisième passes |
| [01-01-p22-1-9-levee-des-valeurs-en-dur-dec-236.md](P1-lots/01-01-p22-1-9-levee-des-valeurs-en-dur-dec-236.md) | 34 | 1.9 Levée des valeurs en dur (DEC-236, 2026-11-26) |
| [01-01-p23-lignes-de-tableau-id.md](P1-lots/01-01-p23-lignes-de-tableau-id.md) | 25 | lignes de tableau : Id … modules-amorcage (core.md amendement 25 point 54 ; sur le ch |
| [01-01-p24-lignes-de-tableau-tasks-travaux-pani.md](P1-lots/01-01-p24-lignes-de-tableau-tasks-travaux-pani.md) | 8 | lignes de tableau : tasks-travaux-panique … commandes-reprise-une-place (neuf, 2026-12-01 ; commandes.md |
| [01-01-p25-lignes-de-tableau-tasks-fin-sans-blo.md](P1-lots/01-01-p25-lignes-de-tableau-tasks-fin-sans-blo.md) | 11 | lignes de tableau : tasks-fin-sans-blocage (neuf, 2026-11-30 ; ordonnanceur.md a … tasks-fil-image (neuf, 2026-12-02 ; ordonnanceur.md amendeme |
| [01-01-p26-lignes-de-tableau-ordonnanceur-banc.md](P1-lots/01-01-p26-lignes-de-tableau-ordonnanceur-banc.md) | 18 | lignes de tableau : ordonnanceur-banc-tir (neuf, 2026-12-02 ; validé par DEC-233 … build-aux-bornes |
| [01-01-p27-lignes-de-tableau-reflect-motifs-a-l.md](P1-lots/01-01-p27-lignes-de-tableau-reflect-motifs-a-l.md) | 11 | lignes de tableau : reflect-motifs-a-la-compilation (ecs.md amendement 31 point  … essais-communs (frame.md amendement 13 point 87, 2026-11-27) |
| [01-01-p28-suite-commandes-l4c-les-evenements-e.md](P1-lots/01-01-p28-suite-commandes-l4c-les-evenements-e.md) | 17 | suite : commandes-L4c (les événements en ressources MCP) et commandes-L4d (l'hôte qui sert MCP lui-même) |
| [01-01-p29-1-10-lots-inscrits-le-2026-11-30-apr.md](P1-lots/01-01-p29-1-10-lots-inscrits-le-2026-11-30-apr.md) | 42 | 1.10 Lots inscrits le 2026-11-30, après les conformités des designs (DEC-270, DEC-271, DEC-274) … 1.11 Lots nés d'un blocage |
| [02-01-2-ordre-de-lancement.md](P1-lots/02-01-2-ordre-de-lancement.md) | 181 | 2. Ordre de lancement … 2.3 Ce qui débloque le plus |
| [04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md) | 145 | 4. Incohérences entre les §14 … 4.5 Ce que les seconde et troisième passes changent au découpage (2026-11-18) |
| [05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md) | 119 | 5. Consignes de lancement … 5.3 ordonnanceur.md |
| [05-01-p2-5-4-ecs-md.md](P1-lots/05-01-p2-5-4-ecs-md.md) | 144 | 5.4 ecs.md … 5.8 Lots de levée des valeurs en dur (DEC-236) |

## 1. Table des lots
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.1 `core.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.2 `commandes.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.3 `ordonnanceur.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.4 `ecs.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.5 `frame.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.6 `reglages.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.7 `scene.md` (§14)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.8 Bancs préparatoires ajoutés ou étendus par les seconde et troisième passes
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.9 Levée des valeurs en dur (DEC-236, 2026-11-26)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.10 Lots inscrits le 2026-11-30, après les conformités des designs (DEC-270, DEC-271, DEC-274)
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
### 1.11 Lots nés d'un blocage
[01-01-p1-1-table-des-lots.md](P1-lots/01-01-p1-1-table-des-lots.md)
## 2. Ordre de lancement
[02-01-2-ordre-de-lancement.md](P1-lots/02-01-2-ordre-de-lancement.md)
### 2.1 Ce que chaque validation ouvre
[02-01-2-ordre-de-lancement.md](P1-lots/02-01-2-ordre-de-lancement.md)
### 2.2 Vagues, cinq agents au plus
[02-01-2-ordre-de-lancement.md](P1-lots/02-01-2-ordre-de-lancement.md)
### 2.3 Ce qui débloque le plus
[02-01-2-ordre-de-lancement.md](P1-lots/02-01-2-ordre-de-lancement.md)
## 3. Conflits de fichiers

### 3.1 Fichiers à plusieurs écrivains

| Fichier | Écrivains | Comment l'éviter |
|---------|-----------|------------------|
| `Cargo.toml` racine, `[workspace.dependencies]` | `core-L0` (« Foundation », « Commands »), `core-L0b` (cinq sections) | `core-L0b` part après la fusion de `core-L0` ; une clé, un auteur. Fermé dans les designs (§4 point 13) |
| `Cargo.toml` racine, `members` | `core-L7a` (`examples/p1-settings-host`), `core-L7b` (l'exemple `p1-simulation`), `core-LT2` (`bench/shared`), `core-LT4` (`tools/conformity`) | chacun **son entrée** ; l'agent qui conduit raccorde à la fusion (DEC-082) ; les crates neuves entrent par `crates/*` |
| `Cargo.lock` | tous | committé tel que Cargo l'écrit ; raccordé à chaque fusion |
| `tools/crates.tsv`, `docs/regles/crates.md` (DEC-226) | `core-L0` (la description de `t3dd_base`), puis, une ligne chacun, `core-L4` (`t3dd_collections`), `core-L5` (`t3dd_journal`), `core-L6` (`t3dd_module`), `core-L8` (`t3dd_project`), `commandes-L3` (`t3dd_link`), `reglages-L2` (`t3dd_settings_macros`) | chaque lot inscrit sa ligne dans le commit qui crée sa crate et régénère la carte par `tools/gen-carte-crates.sh` (par `dev.crate_map.generate` une fois le script retiré par `core-LT4`) ; jamais une ligne sans sa crate (`cargo xtask crate-graph` la refuse : `MissingFromWorkspace`) ; si deux de ces lots tournent ensemble, l'agent qui conduit garde les deux lignes et régénère la carte à la fusion, comme pour `Cargo.lock` |
| `xtask/**`, `tools/check.sh`, `.github/workflows/ci.yml`, `docs/help/en/tools/workspace-tools.md` | `core-LT` seul | jamais deux passes à la fois |
| `bench/shared/**` et les tests de listes de `bench/*/src/main.rs` | les lots de bancs préparatoires jusqu'à la fusion de `core-LT2`, puis `core-LT` seul (`workspace.md:1615-1620`) | LT2 après la fusion des bancs préparatoires encore ouverts à la validation, `prep-pistes` et `prep-commandes-recherche`, fusionnés le 2026-11-19 (§4.5 point 87 ; `workspace.md` §15.5) ; un lot de bancs de P1 qui a besoin d'y changer quelque chose le demande à LT |
| `tools/check-conformite.sh`, section « Licences » comprise, et `tools/conformity/**` | `core-LT` (`core.md` §14, demande D5 faite) ; `core-LT4` retire le script | A2 tranchée en (a) par DEC-224 : la section disparaît avec le script, sans portage dans `tools/conformity/` (l'étape `deny` la couvre) |
| `crates/t3dd_scene/Cargo.toml`, `src/state.rs`, `src/lib.rs` | `scene-L0` (créés), puis chaque lot pour les lignes qu'emploie son code (dépendances, champs d'état ; exports `MODULE` par `scene-L7` et `scan_types` par `scene-L1`) | DEC-234, `scene.md` amendements 3 et 4 ; une ligne chacun, raccordée à la fusion |
| `crates/t3dd_settings/Cargo.toml` et `src/lib.rs` (**exception de manifeste**) | `reglages-L1` (tout le manifeste, sans `t3dd_settings_macros` ; `lib.rs`), puis `reglages-L2` (la seule ligne `t3dd_settings_macros` et la ligne de réexportation de `lib.rs`) | lots successifs du même design, jamais en même temps ; `reglages-L2` crée la crate (`reglages.md` §14) |
| `crates/t3dd_command/data/search_synonyms.tsv` (**exception de fichier**, DEC-223) | `commandes-L1` (le crée vide, une ligne de commentaire), puis `commandes-L10` (la table, seul propriétaire dès sa fusion) | lots successifs de la même crate, jamais en même temps ; `commandes-L10` attend `commandes-L1` |
| `docs/help/en/README.md` (table « Pages ») | `commandes-L6`, `reglages-L4a`, `frame-L6`, `frame-L9` (`rewind.md`, DEC-136), `scene-L7` y ajoutent chacun une page, aucun ne possède l'index | l'implémenteur rend la ligne dans son message ; l'agent qui conduit l'ajoute sur `develop` après la fusion |
| `bench/README.md` (table « Bancs prévus ») | les lots de bancs | même traitement |
| `crates/t3dd_ecs/src/stage/**`, `crates/t3dd_ecs_macros/**`, `docs/help/en/world/systems.md`, et les fichiers d'`ecs-L3` à `ecs-L5` que nomment les exceptions de l'amendement 24 d'`ecs.md` (point 8) | `ecs-L6a`, puis `ecs-L6b`, puis `ecs-L6c` | lots successifs du même design, jamais en même temps : chacun attend la fusion du précédent ; `ecs-L6c` peut tourner avec `ecs-L7` et `frame-L3`, qui ne touchent aucun de ces fichiers |
| `crates/t3dd_engine/src/lib.rs`, `crates/t3dd_engine/Cargo.toml` (`core.md` amendement 25) | `core-L7a` (`lib.rs` entier, dont `pub mod run;` ; ses lignes du manifeste), puis `core-L7b` (ses seules lignes du manifeste, DEC-234 ; son code sous `src/run/**`, coquille de `core-L7a`) | lots successifs du même design : `core-L7b` attend la fusion de `core-L7a` et ne touche pas `lib.rs` |
| `crates/t3dd_mcp/**` (DEC-236, DEC-237) | `levee-mcp-utcp`, puis `commandes-L4d` (`Cargo.toml`, `lib.rs`, `places.rs`, `plan_b.rs`, `settings.rs`, `gate_host.rs`, ses tests), puis `commandes-L4c` (`server.rs`, `plan_b.rs`, `rmcp_server.rs`, ses tests) | lots successifs, chacun après la fusion du précédent |
| les modules des réglages de `t3dd_ecs`, `t3dd_frame`, `t3dd_scene` (`src/settings/`, DEC-236, `reglages.md` amendement 19 point 13) | le lot de levée crée le module et y déclare ce que le code fusionné lit (`levee-ecs-a`, `levee-frame`, `levee-scene`) ; chaque lot suivant qui déclare (`ecs-L7`, `ecs-L8`, `frame-L6`, `scene-L7`) a **son fichier** dans le module, créé vide par le lot de levée | aucun fichier commun : un fichier par lot |
| les fichiers d'`ecs-L6a` que lève `levee-ecs-b`, puis qu'`ecs-L6c` reprend (`src/entity/world.rs`, `src/storage/mod.rs`, `src/change/log.rs`, `src/deferred/lanes.rs`…) | `ecs-L6a`, puis `levee-ecs-b`, puis `ecs-L6c` | lots successifs : `levee-ecs-b` attend la fusion d'`ecs-L6a`, `ecs-L6c` celle de `levee-ecs-b` |
| `xtask/**`, `tools/conformity/**`, `bench/shared/**` après `core-LT5` | `levee-tooling`, puis `core-LT6` | `core-LT6` attend la fusion de `levee-tooling` |
| `docs/specs/000-etudes/suivi/ETAT.md` | l'agent qui conduit seul | jamais dans un arbre de lot |

Dans une crate, les §14 règlent le partage par coquilles (`ordonnanceur-L2`, `ecs-L3`,
`frame-L0`, `scene-L0`, `reglages-L1`) et par un seul propriétaire du manifeste, qui déclare
d'emblée toutes les dépendances (`ordonnanceur-L0`, `ecs-L3`, `frame-L0`, `scene-L0`,
`reglages-L1`, `core-L7b` pour l'exemple) ; une dépendance qui manque s'ajoute par un
correctif de ce propriétaire. Seules exceptions : les deux lignes de crate neuve ci-dessus
(`t3dd_module` à `scene-L7`, `t3dd_settings_macros` à `reglages-L2`).

### 3.2 Lots qui ne peuvent pas tourner ensemble

- `core-L0` et `core-L0b` (le `Cargo.toml` racine) ; `core-L7a` (ou plus tard `core-L7b`), `core-LT2` et `core-LT4`
  peuvent tourner ensemble (entrées distinctes de `members`), mais ne se lancent pas en même
  temps qu'un lot qui touche `[workspace.dependencies]` (`core-LT2` et `core-LT4` ne tournent
  de toute façon pas ensemble : jamais deux passes à la fois).
- `scene-L0` avec `scene-L7`, `reglages-L1` avec `reglages-L2` (manifeste partagé) : jamais
  ensemble, ce que leurs dépendances imposent déjà.
- Les sept passes de `core-LT` entre elles.
- `core-LT2` et tout lot de banc (préparatoire ou de P1) ouvert.

### 3.3 `examples/p1-simulation` : fichiers et propriétaires

Tranché par l'agent qui conduit et écrit dans les designs (`core.md:2656`,
`core.md:2661-2678` ; depuis `core.md` amendement 25, le lot est `core-L7b` ; `core-L7a` ne touche pas
à cet exemple, il crée le sien, `examples/p1-settings-host`, à lui seul) : **`core-L7b` crée l'exemple** et crée vides les fichiers des autres
lots (une fonction d'entrée vide et un commentaire de module, appelés par `main.rs` avec une
signature que fixe la façade) ; chacun est au lot nommé dès la fusion de `core-L7b`, qui n'y
touche plus. Les fichiers neufs des autres lots sont créés par eux.

| Fichier | Propriétaire | Créé par | Source |
|---------|--------------|----------|--------|
| `Cargo.toml` (toutes les dépendances d'emblée, correctifs par `core-L7b` seul) | `core-L7b` | `core-L7b` | `core.md:2656` |
| `src/main.rs`, `README.md` | `core-L7b` | `core-L7b` | `core.md:2656` |
| `src/engine_modules.rs` (généré) | `core-L7b` | `core-L7b` | `core.md:2656` |
| `tests/alloc_frame.rs`, `tests/alloc_per_task.rs` (C-2) | `core-L7b` | `core-L7b` | `core.md:2656` |
| entrée de l'exemple dans `members` du `Cargo.toml` racine | `core-L7b` | `core-L7b` | `core.md:2713` |
| `src/world_demo/**` (coquille `mod.rs`) | `ecs-L8` | `core-L7b` | `core.md:2667`, `ecs.md:2993` |
| `src/scene_demo/**` (coquille `mod.rs`) | `scene-L7` | `core-L7b` | `core.md:2668`, `scene.md:2538` |
| `scenes/**` (coquille `scenes/.gitkeep`) | `scene-L7` | `core-L7b` | `core.md:2669`, `scene.md:2538` |
| `src/output_stage.rs` | `frame-L7` | `core-L7b` | `core.md:2670`, `frame.md:1903` |
| `scripts/frame-replay.jsonl` | `frame-L7` | `frame-L7` (neuf) | `frame.md:1903`, `core.md:2676` |
| `tests/replay.rs` | `frame-L7` | `frame-L7` (neuf) | `frame.md:1903`, `core.md:2677` |
| `tests/frame_transitions.rs` | `frame-L7` | `frame-L7` (neuf) | `frame.md:1904`, `core.md:2679` |
| `tests/pairing.rs` (DEC-136 : `solo_matches_paired`, `local_pair_role_starts_a_pair`, `script_and_ui_same_player_in_pair`, sur l'exemple construit avec `multiplayer-test`) | `frame-L9` | `frame-L9` (neuf) | `frame.md` §12, §14 |
| `settings/project.toml` | `reglages-L6` | `core-L7b` | `core.md:2671`, `reglages.md:2158` |
| `tests/settings_integration.rs` | `reglages-L6` | `reglages-L6` (neuf) | `reglages.md:2161`, `core.md:2680` |
| `tests/commands_end_to_end.rs`, `tests/shipped_outputs.rs` | `commandes-L8` | `core-L7b` | `core.md:2672-2673`, `commandes.md:2766` |
| `scripts/commandes-demo.jsonl` | `commandes-L8` | `core-L7b` | `core.md:2674`, `commandes.md:2740` |
| `settings/platforms/*.toml`, `scripts/reglages-demo.jsonl` | `reglages-L6` | `reglages-L6` (neufs) | `reglages.md:1747`, `reglages.md:2161`, `core.md:2680-2682` (« tout `settings/**` de l'exemple est à `reglages-L6` ») |

Les fichiers neufs de `frame-L7`, de `frame-L9` et de `reglages-L6` le sont chacun à un
seul lot : aucun conflit. `ecs-L8`, `frame-L7`, `frame-L9`, `scene-L7`, `reglages-L6`,
`commandes-L8` attendent la fusion de `core-L7b`.

---

## 4. Incohérences entre les §14
[04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md)
### 4.1 Les 24 de la première version
[04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md)
### 4.2 Les 14 de la deuxième version
[04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md)
### 4.3 Les trois de la troisième version
[04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md)
### 4.4 Ce que DEC-136 change au découpage (2026-11-18)
[04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md)
### 4.5 Ce que les seconde et troisième passes changent au découpage (2026-11-18)
[04-01-4-incoherences-entre-les-14.md](P1-lots/04-01-4-incoherences-entre-les-14.md)
## 5. Consignes de lancement
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.1 `core.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.2 `commandes.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.3 `ordonnanceur.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.4 `ecs.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.5 `frame.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.6 `reglages.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.7 `scene.md`
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
### 5.8 Lots de levée des valeurs en dur (DEC-236)
[05-01-p1-5-consignes-de-lancement.md](P1-lots/05-01-p1-5-consignes-de-lancement.md)
## 6. Ce qui coche « P1 terminé »

`P1-coeur.md:378-384`.

| Case | Ce qui la tient | Ce qui manque aujourd'hui |
|------|-----------------|---------------------------|
| Les sept designs portent `Statut : VALIDÉ` | le mainteneur, design par design, sans attendre leurs bancs préparatoires (DEC-223) ; et l'amendement de `workspace.md` pour LT | — |
| Une scène s'enregistre, se recharge et redonne le même monde, test à l'appui | `scene-L7` : `save_reload_gives_same_world` (`crates/t3dd_scene/tests/end_to_end.rs`), sur les aller-retour de `scene-L6` et les empreintes de `ecs-L3` ; démontré dans l'exemple (`scene_demo`, `scenes/`) | — |
| C-2 tenu par un test bloquant | `core-L7b` : `examples/p1-simulation/tests/alloc_frame.rs` et `tests/alloc_per_task.rs`, dans le workspace donc dans `tools/check.sh`, sur l'allocateur `counting` de `core-L3` et la sonde d'`ordonnanceur-L5` ; contributions : `commandes-L1`, `frame-L2`, `frame-L7` (`tests/frame_transitions.rs`), `ecs-L4`, `L5`, `L7`, `scene-L4`, `L5`, `reglages-L1`, `ordonnanceur-L2` ; `core-L9` publie `bench/alloc-frame` | — |
| C-8 tenu par un test bloquant | `commandes-L6` (trois compositions, parité dans les deux sens), `core-LT3` (étape `command-parity`), `commandes-L7` (`dev.*`), `commandes-L8` (bout en bout) ; parité de chaque domaine : `ordonnanceur-L5`, `ecs-L8`, `frame-L6`, `reglages-L4b`, `scene-L7`, `core-L6`, `L7b`, `L8` | — |
| C-4 mesuré | `ecs-L9` écrit `bench/ecs-scaling` ; mesuré seul (8 cœurs performance) ; `ordonnanceur-L6` l'éclaire | — |
| C-5 mesuré | `frame-L8` écrit `bench/scene-immobile-cpu`, avec les scénarios de `core`, `commandes`, `reglages`, `scene` ; mesuré seul | — |
| L'exemple tourne sans fenêtre et se pilote par commandes | `core-L7b` (l'exemple, son démarrage ; `core-L7a` en avance : `p1-settings-host` se pilote par MCP dès V15), `commandes-L8` (`t3dd`, MCP, UTCP ; `commandes-demo.jsonl` rejoué deux fois) ; démonstrations de `ecs-L8`, `frame-L7`, `reglages-L6`, `scene-L7` ; `core-LT6` (`module-presence`) | — |
| `tools/check.sh` et la CI passent ; le rapport est déposé | les sept passes de `core-LT` (dont `hardcoded`, `settings-coverage`, `command-parity`, `module-presence`, CI dans `ci.yml`) ; l'agent qui conduit fusionne `develop` dans `main`, pousse, lit la CI (DEC-089) ; un agent de mesures écrit `docs/specs/000-etudes/suivi/RAPPORT-P1.md` avec les bancs et les reçus de P0 (`P1-coeur.md:48-69`) | — (A2 tranchée par DEC-224) |

C-9 : `reglages-L4a` sur les déclarations présentes, `reglages-L6` sur `p1-simulation`,
`core-LT5` (étape `settings-coverage`).

### À faire trancher avant les premiers lancements

Plus aucun point de découpage ne bloque un lancement. Restent :

1. **Les portes** : les sept designs `VALIDÉ` (DEC-107), `scene.md` compris, qui repasse
   devant le mainteneur (DEC-219) sans attendre ses nouveaux bancs (DEC-223) ; et l'amendement 1 de
   `docs/specs/P1/008-modules-et-build/spec-technique/workspace.md` pour LT.
2. ~~La question A2 de `workspace.md`~~ (section « Licences ») : **tranchée en (a) par DEC-224** —
   la section est retirée avec le script à `core-LT4`, sans portage.
3. Fermés par `154fa75`, sans effet sur l'ordre : `core-LT2` n'attend plus que `prep-pistes` et
   `prep-commandes-recherche`, fusionnés le 2026-11-19 (point 39 assoupli par DEC-223, point 87) ; le paragraphe de
   `core.md` n'est plus périmé (point 40) ; LT6 attend `commandes-L6` (point 41).

### Ordre de fin de P1 (2026-11-26 : DEC-235, DEC-236, DEC-237)

Ce qui reste, dans l'ordre où cela se ferme ; le détail est aux vagues V12 à V22 (§2.2).

1. **La levée des valeurs en dur** (§1.9) : la reprise de `core-LT5`, puis les treize lots `levee-*`
   (V12 à V17), chacun relu, conforme et fusionné ; puis **la fusion de `core-LT5`**, son étape
   `hardcoded` bloquante (fin de V17) ; puis `levee-tooling` (V18), qui étend le contrôle aux outils
   et aux bancs. Dès la fusion de `core-LT5`, tout lot lance `dev.hardcoded.check` sur ses fichiers.
2. **Les réglages par MCP** : `commandes-L4d` (V14), puis `core-L7a` (V15) : `p1-settings-host` lit,
   contrôle et écrit tout réglage ; ceux du socle et de l'ordonnanceur prennent effet aussitôt.
3. **La boucle d'images et les modules** : `ecs-L6b`, `frame-L3`, `core-L6`, `commandes-L3`, puis
   `core-L7b` (V18) : l'exemple `p1-simulation` tourne ; les réglages du monde et de la boucle d'images,
   gardés depuis `core-L7a`, prennent effet.
4. **Les surfaces et l'exemple complet** : `ecs-L8`, `commandes-L6`, `frame-L7`, `scene-L7` (V19), puis
   `ecs-L10`, `commandes-L8`, `core-LT6`, `reglages-L6`, `commandes-L7` (V20).
5. **Le multijoueur et les deux bancs de la porte** : `frame-L9`, `ecs-L9` (C-4), `frame-L8` (C-5)
   (V21) ; puis `core-LT7` et `commandes-L10b` (V22).
6. **La porte** : la série de mesures de nuit de `ecs-L9`, `frame-L8` et `ordonnanceur-banc-reprise` (DEC-235 ; le troisième par la décision du mainteneur du 2026-12-02, en brouillon, `ordonnanceur.md` amendement 34 point 34), `develop` fusionnée
   dans `main` et poussée, la CI lue (DEC-089), le rapport `docs/specs/000-etudes/suivi/RAPPORT-P1.md`, STOP-chantier.
7. **Après la porte** (DEC-235) : les sept autres lots de bancs (`core-L9`, `commandes-L9` après
   `commandes-L10b`, `ordonnanceur-L6`, `ecs-L11`, `frame-L10`, `reglages-L7`, `scene-L9`), écrits et
   mesurés quand la machine est libre ; le rapport de P1 les dit reportés.
