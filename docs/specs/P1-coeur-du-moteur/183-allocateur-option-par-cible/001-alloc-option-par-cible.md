# 183 — `alloc-option-par-cible`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : le socle compile pour iOS : t3dd_alloc ne prend l'option extended de mimalloc en version 3

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/048-lots-lignes-de-tableau-reflect-motifs-a-l.md`

- **Id** : `alloc-option-par-cible` (`core.md` amendement 25 points 33 et 285)
- **Contenu** : **le socle compile pour iOS** : `t3dd_alloc` ne prend l'option `extended` de `mimalloc` en version 3 que là où elle compile (la condition des lectures, processeur et système, `core.md` amendement 25 point 285) ; en version 2, comme avant, partout hors du web ; ailleurs, la version et les statistiques sont dites non disponibles par le code `memory.allocator_readings_unavailable` ; en version 3 rien ne change sous Windows, Linux et Android sur x86 et x86-64, Linux et Android sur ARM, macOS ; en version 2 rien ne change nulle part
- **Fichiers possédés** : `crates/t3dd_alloc/Cargo.toml`, `crates/t3dd_alloc/src/allocator.rs` et ses essais, `crates/t3dd_alloc/tests/engine_allocator.rs`, le manuel de l'allocateur ; par exception, `crates/t3dd_alloc/src/codes.rs` (un code et sa ligne dans `ALL`, `core.md` amendement 25 point 285)
- **Dépend de** : `core-L7a` fusionné (il touche `t3dd_alloc`) ; **avant la porte de P1** (la CI compile pour iOS)
- **Critère de fin** : le socle compilé pour `aarch64-apple-ios` sans avertissement ; `tools/check.sh` complet
- **Tests et bancs portés** : **écrit le 2026-12-01** (branche `lot/P1-alloc-option-par-cible`, tête `9b4f995d`) : selon son auteur, `t3dd_alloc` et les sept autres crates de la liste des crates compilées pour iPhone et iPad compilent pour `aarch64-apple-ios` ; la même panne existait pour tvOS et visionOS, la règle « seulement là où elle compile » y est appliquée aussi ; essais compilés pour iPhone, non exécutés ; la part Android non vérifiée (kit absent) ; **exceptions de fichier données le 2026-12-01** : `Cargo.toml` à la racine (la seule ligne `mimalloc` de `[workspace.dependencies]` et son commentaire : l'option `extended` en sort, car une option écrite là vaut pour toutes les cibles), `docs/help/en/README.md` (la ligne de la page neuve `allocator.md`), `docs/help/en/tools/workspace-tools.md` (les seules phrases sur l'état de l'étape `mobile-targets`, que le lot rend fausses) ; relecture complète, premier tour : propre, mais la panne dépend du processeur et pas du seul système (Windows sur ARM et la montre d'Apple ne compilaient pas non plus, les simulateurs sur Intel perdaient les lectures pour rien) : `core.md` amendement 25 point 285 écrit, relu deux fois et validé par DEC-233 ; ce point codé par l'auteur (`4b88c7f8`), second tour de relecture propre, un essai témoin ajouté (`da0eff64` ; `core.md` point 285 (e) accordé et validé par DEC-233), conformité finale « oui » (ses quatre mineurs fermés) ; **fusionné le 2026-12-01 (`2e340fac`), `develop` poussé** : contrôle complet passé sur `525ba113` (17 étapes) ; l'étape `mobile-targets` passe pour iOS (les huit crates de la liste, aucune refusée) et n'échoue plus que pour le kit Android absent (`socle`, `socle-test`) ; conformité du dépôt à 0 erreur (1 952 fichiers) ; non vérifié, faute de leur bibliothèque du langage sur la machine : Windows sur ARM, watchOS, les simulateurs, Mac Catalyst ; tvOS et visionOS : `t3dd_alloc` seul compilé

## Rapport

(lot fusionné avant ce rangement : son rapport est dans l'historique de `develop` et dans `docs/specs/000-suivi/ETAT*`)
