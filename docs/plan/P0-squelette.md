# P0 — Squelette du workspace

| | |
|---|---|
| **But** | Un workspace où l'on itère vite, instrumenté dès le premier commit, dont le temps de build est mesuré. |
| **Spec d'entrée** | `docs/specs/modules-et-build.md` |
| **Design à produire** | `docs/design/workspace.md` (léger : il consigne les choix, il est remis avec le rapport) |
| **Crates** | `t3dd_profiling`, une crate d'outillage `xtask` à créer |
| **Porte** | **STOP-P0** : rapport déposé, puis arrêt. P1 ne démarre qu'après accord. |
| **Particularité** | P0 est dispensé de la porte « design validé avant code » (DEC-013). |

## Ce qui est déjà fait

La préparation a livré (DEC-002) :

- le workspace Cargo, 56 crates vides, chacune avec son chantier, sa couche et son design
  déclarés (`tools/crates.tsv`, `docs/architecture/crates.md`) ;
- les profils `dev`, `release` (imposé par le brief) et `profiling` ;
- la stack imposée centralisée dans `[workspace.dependencies]` ;
- la CI (`.github/workflows/ci.yml`), le contrôle de licences (`deny.toml`), le contrôle
  de conformité (`tools/check-conformite.sh`) ;
- la vérification locale : `cargo check`, `cargo fmt --check` et `cargo clippy` passent.

## Ce qu'il reste à faire

| # | Tâche | Détail | Sert |
|---|-------|--------|------|
| 1 | **Tracy CPU** | `t3dd_profiling` enveloppe `tracy-client` : zones, tracés, noms de threads, marqueur de frame. Coût nul quand l'instrumentation est désactivée à la compilation. | brief |
| 2 | **Tracy GPU** | L'API des zones GPU à horodatage est définie ici ; elle sera branchée sur Metal en P2, quand la couche GPU existera. Le rapport dit clairement ce qui est livré et ce qui attend P2. | brief |
| 3 | **Mesure du temps de build** | Crate `xtask` : build à froid, build incrémental après modification d'une crate feuille, build sans changement. Médiane de 5 essais, résultat en JSON. Tâche de CI associée. | C-1 |
| 4 | **Itération en dev** | Mesurer, puis choisir : éditeur de liens, backend Cranelift, liaison dynamique des crates du moteur. Chaque choix porte son chiffre. Sur macOS, mold n'existe pas : comparer l'éditeur de liens Apple et lld. | D14, D10 |
| 5 | **Niveaux de CPU** | Produire un build au plancher `apple-m1` et un build au niveau de la machine ; décrire le mécanisme de sélection au lancement. Le niveau x86-64-v3 est décrit, non mesuré. | T-BUILD-2 |
| 6 | **Toolchain** | Rester sur la version stable et épingler la version exacte dans `rust-toolchain.toml`. Chiffrer ce que la version expérimentale ferait gagner : le mainteneur décide sur ces chiffres. | DEC-045 |
| 7 | **Graphe de crates vérifié** | Un test échoue si une crate dépend d'une couche supérieure ou si un cycle apparaît. | D14, EX-1 de la spec |
| 8 | **Profil release** | Vérifier que le profil imposé compile et mesurer sa durée, pour savoir ce que coûtera un build de banc. | T-BUILD-1 |
| 9 | **CI** | GitHub Actions, dépôt privé (DEC-043, DEC-044) : le dépôt distant se crée à la demande du mainteneur ; faire tourner le workflow une fois, installer `cargo-deny` localement. | DEC-043 |
| 10 | **Exemple** | `examples/p0-profilage` : un programme minimal qui émet des zones et un marqueur de frame visibles dans Tracy. | livrable |

## Défauts visés

| Défaut | Ce que P0 doit montrer |
|--------|------------------------|
| D14 | Petites crates, graphe en couches vérifié, build incrémental mesuré sous le seuil. |
| D10 | La boucle modification → exécutable est chiffrée, et le choix d'itération en dev est fait. |
| D5 | Aucune étape de génération de code séparée avant la compilation : les macros dérivées restent dans des crates `*_macros`. |

Les défauts locaux `BLD-F1` à `BLD-F11` de la spec reçoivent chacun une réponse dans
`docs/design/workspace.md`.

## Critères mesurés

| Critère | Seuil | Remarque |
|---------|-------|----------|
| C-1 | < 5 s | Sur le squelette vide, le chiffre sera trivial : il sert de ligne de base. Le rapport publie aussi le build à froid et le build sans changement. La vraie épreuve viendra avec le code de P1. |

## Surface de commande

Le registre de commandes n'existe pas encore (il est conçu en P1). En attendant, tout ce
que P0 livre respecte déjà l'esprit de la règle n°3 : l'outillage se lance depuis le
terminal, sans interaction, et rend ses résultats en JSON. Il sera rattaché au registre
en P1.

## Points d'attention tirés de la spec

- Unreal règle son build pour le rebuild complet distribué, pas pour l'itération locale :
  ici, l'itération locale est le critère.
- Dans Unreal, l'itération à chaud la plus aboutie n'existe pas sous macOS : il n'y a pas
  de référence à égaler sur la machine de référence, le terrain est libre.
- Les rappels de cycle de vie des modules d'Unreal varient selon le scénario de
  chargement. Si le rechargement à chaud est préparé dès P0, son contrat doit être unique.
- Le changement de disposition d'un type pendant un rechargement est le cas difficile :
  le design le nomme, même s'il ne le résout qu'en P7.

## Déroulé

1. Lire `docs/specs/modules-et-build.md` et ce brief.
2. Faire les tâches 1 à 10. Les tâches 1, 3, 4 et 7 sont indépendantes et peuvent être
   menées en parallèle par des agents distincts.
3. Rédiger `docs/design/workspace.md` : choix faits, chiffres, alternatives rejetées,
   réponse à chaque `BLD-F#`, sections « Défauts évités » et « Techniques appliquées ».
4. Lancer `tools/check-conformite.sh` et la CI.
5. Rédiger `docs/rapports/RAPPORT-P0.md` selon le gabarit.
6. Mettre à jour `docs/plan/ETAT.md`.
7. **STOP.** Rendre la main au mainteneur.

## Terminé quand

- [ ] Tracy affiche les zones de l'exemple ; l'instrumentation désactivée ne coûte rien.
- [ ] Le temps de build est mesuré par une commande et publié.
- [ ] Le choix d'itération en dev est fait, chiffres à l'appui.
- [ ] Le test du graphe de crates passe.
- [ ] `docs/design/workspace.md` et `docs/rapports/RAPPORT-P0.md` sont déposés.
- [ ] `tools/check-conformite.sh` et la CI passent.
