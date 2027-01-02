# 107 — `reglages-L6`

- **Famille** : P1
- **État** : FAIT
- **Ce que c'est** : intégration sur l'exemple : réglages du projet (dont ceux de frame-L7), test de bout en bo

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/005-table-des-lots.md`

- **Id** : `reglages-L6`
- **Contenu** : intégration sur l'exemple : réglages du projet (dont ceux de `frame-L7`), test de bout en bout, C-9 sur `p1-simulation` ; seconde passe : ligne `#:schema` sur les fichiers de l'exemple
- **Fichiers possédés** : `examples/p1-simulation/settings/**` (`project.toml` est une coquille de `core-L7b`, puis à ce lot seul), `settings/platforms/*.toml`, `scripts/reglages-demo.jsonl` et `tests/settings_integration.rs`, tous trois neufs, créés par ce lot, aucun autre lot n'y écrit ; aucun fichier de `t3dd_engine`, `t3dd_module`, `t3dd_frame`
- **Dépend de** : `reglages-L1` à `L3`, `L4a`, `L4b` ; `ecs-L8`, `core-L7b`, `frame-L7`
- **Critère de fin** : C-9 sur `p1-simulation` ; cinq tests d'intégration
- **Tests et bancs portés** : `tests/settings_integration.rs`

## Rapport

### Ce qui est fait

| Demande | Résultat |
|---|---|
| Réglages du projet, dont ceux de `frame-L7` | `settings/project.toml` écrit `frame.output.rate_hz = 120` et `frame.sim.rate_hz = 120`, et donne l'ordre des plateformes |
| Plateformes | `settings/platforms/phone.toml` et `handheld.toml` : 60 pas par seconde |
| Seconde passe | la ligne `#:schema` est en tête des trois fichiers |
| Script de démonstration | `scripts/reglages-demo.jsonl` change un réglage, lit sa provenance, sauve la session dans le fichier de l'utilisateur |
| Essai de bout en bout | `a_setting_saved_by_the_demonstration_comes_back_at_the_next_launch` joue le script, relance le jeu et retrouve la valeur |
| Critère C-9 | `the_files_of_the_example_read_and_its_settings_are_complete` : `setting.coverage.check` ne trouve aucun manque dans le jeu qui tourne |

### Les cinq essais d'intégration

Les cinq sont faits, dans `tests/settings_integration.rs`.

| Essai | Ce qu'il prouve | Faute qui le rend rouge |
|---|---|---|
| `declared_default_is_running_value` | Sur chaque machine synthétique, seuls les réglages écrits par les fichiers quittent leur défaut. Les copies du monde les portent dès le pas 0. | une plateforme qui reconnaît une autre machine |
| `tracks_apply_version_concurrently` | La seconde piste applique la version pendant que la piste principale est retenue dans son pas. | une seconde piste qui attend la principale |
| `render_slot_keeps_its_settings` | L'image N garde ses réglages ; l'image N+1 prend les nouveaux. | une image qui lit les copies du monde |
| `no_work_when_nothing_changes` | Sur 1 000 pas sans écriture : aucune version, aucun événement de réglage, aucune relecture du budget. | une écriture de plus pendant ces pas |
| `version_applied_at_recorded_tick_on_replay` | Une vraie session est exportée : deux écritures en pause, une en jeu, et une seconde piste. Son rejeu applique chaque version au pas relevé, sur les deux pistes. Il le fait en temps réel sur un worker, puis au plus vite sur quatre. | une version datée un pas trop tard ; un export qui ne dit pas le pas de la seconde piste ; une piste principale qui n'attend pas l'écriture |

### Choix pris

- **Les plateformes.** Un téléphone et une console portable jouent 60 pas par seconde, pour ménager leur
  batterie. Aucun autre type de machine ne change.
- **Le réglage de la démonstration** est `frame.interpolation.mode`. Le fichier de l'utilisateur l'admet ;
  il refuse `frame.output.rate_hz`.
- **Les lignes de la démonstration sont jouées comme par une personne.** Un rejeu par `script.run`
  n'écrit jamais le fichier de l'utilisateur : c'est la règle du moteur.
- **L'essai du repos n'écoute pas `setting.fact.changed`.** La machine peut redire un fait sans qu'aucun
  réglage soit écrit.

### Ce que le rejeu a demandé au moteur

Les règles sont dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`
(« Le pas exact d'une ligne et d'une version de réglage au rejeu »).

| Défaut | Cause | Correction |
|---|---|---|
| Le pas d'application n'était ni relevé ni forcé | Aucune piste ne le notait | Chaque piste le note, l'export l'écrit, le rejeu tient la piste à ce pas |
| L'export inversait une pause et l'écriture qui la suit | Le tri suivait le pas, et l'écriture en pause porte le pas d'avant | Le tri suit d'abord l'ordre des passages |
| `script.run` restait endormi après une pause | La frontière d'avant jouait la pause un pas trop tôt ; la ligne suivante attendait un pas qui ne venait jamais | Chaque ligne porte son pas, et une frontière plus ancienne la garde |
| `script.run` restait endormi, même sans pause | Le pas d'avant la ligne passait pendant que le rejeu s'endormait ; personne ne le réveillait | Le rejeu relit le pas une fois son sommeil écrit |
| `script.run` s'arrêtait sur `frame.control_in_progress` | La reprise arrivait avant que la boucle prenne la pause | Un rejeu donne un seul ordre à la boucle par frontière |
| Un réglage écrit par une personne pendant un rejeu attendait, sur une autre piste, le pas de la ligne suivante | Le pas tenu datait toute version | Il ne date que la version de la ligne donnée et sans réponse |
| Une version récente pouvait être écrasée par une plus ancienne | La file d'une piste triait par pas seulement | Une version ne passe jamais avant une version déjà datée |
| Un rejeu qui dépassait `script.hold_max_ms` ne le disait pas pour une version | Seules les lignes données en retard étaient comptées | `lines_late` compte aussi la ligne dont la version est venue trop tard |
| L'historique perdait la marque d'une version | La version était appliquée dans un lot sans pas | La marque est gardée pour le pas qui suit |

### Limite connue, hors de ce lot

L'export n'écrit pas la version fermée par un fichier relu, par un fait de la machine ou par la fin d'un
travail. La spec `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/167-reglages-lire-sans-cout.md`
promet aussi l'empreinte du fichier et la valeur du fait. Cette promesse reste entière. Elle est à faire à la
ligne « Socle du moteur et réglages » de `docs/specs/A-FAIRE-DANS-L-ORDRE.md`.
