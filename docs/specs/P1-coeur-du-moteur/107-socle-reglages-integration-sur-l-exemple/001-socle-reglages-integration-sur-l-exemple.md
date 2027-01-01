# 107 — `reglages-L6`

- **Famille** : P1
- **État** : FAIT EN PARTIE : quatre des cinq essais sont faits ; le cinquième, le rejeu, attend le moteur (« Ce qui reste »)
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

Quatre sont faits, dans `tests/settings_integration.rs`. Le cinquième ne l'est pas.

| Essai | Ce qu'il prouve | Faute qui le rend rouge |
|---|---|---|
| `declared_default_is_running_value` | Sur chaque machine synthétique, seuls les réglages écrits par les fichiers quittent leur défaut. Les copies du monde les portent dès le pas 0. | une plateforme qui reconnaît une autre machine |
| `tracks_apply_version_concurrently` | La seconde piste applique la version pendant que la piste principale est retenue dans son pas. | une seconde piste qui attend la principale |
| `render_slot_keeps_its_settings` | L'image N garde ses réglages ; l'image N+1 prend les nouveaux. | une image qui lit les copies du monde |
| `no_work_when_nothing_changes` | Sur 1 000 pas sans écriture : aucune version, aucun événement de réglage, aucune relecture du budget. | une écriture de plus pendant ces pas |
| `version_applied_at_recorded_tick_on_replay` | **Pas fait** : voir « Ce qui reste ». | |

`a_session_done_again_applies_each_version_at_the_same_step` prouve la part qui tient sans rejeu. Une
session refaite, en temps réel puis au plus vite, applique chaque version au même pas. Une écriture faite
un pas plus tard le rend rouge.

### Choix pris

- **Les plateformes.** Un téléphone et une console portable jouent 60 pas par seconde, pour ménager leur
  batterie. Aucun autre type de machine ne change.
- **Le réglage de la démonstration** est `frame.interpolation.mode`. Le fichier de l'utilisateur l'admet ;
  il refuse `frame.output.rate_hz`.
- **Les lignes de la démonstration sont jouées comme par une personne.** Un rejeu par `script.run`
  n'écrit jamais le fichier de l'utilisateur : c'est la règle du moteur.
- **L'essai du repos n'écoute pas `setting.fact.changed`.** La machine peut redire un fait sans qu'aucun
  réglage soit écrit.

### Ce qui reste

L'essai `version_applied_at_recorded_tick_on_replay` attend ces trois points du moteur. Leurs fichiers ne
sont pas à ce lot. Aucune promesse n'est retirée.

1. **Le pas d'application n'est ni relevé ni forcé.** La promesse est dans
   `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/167-reglages-lire-sans-cout.md`
   (« Ce que le relevé de session écrit, pour le rejeu »). Une écriture faite pendant que la piste joue
   tombe donc à un pas qui dépend de la charge.
2. **Un export inverse une pause et l'écriture qui la suit.** Une commande globale donnée en pause est
   datée du pas `T-1` (`crates/t3dd_frame/src/service/nodes.rs`), et la pause du pas `T`. L'export trie par
   pas : il écrit le réglage avant la pause.
3. **`script.run` n'est pas fiable après une pause.** Le script essayé était : pause, écriture, reprise.
   Répété sur GitHub (Linux), il échoue de deux façons, en temps réel comme au plus vite :
   - il reste endormi plus de 60 s, la piste en pause et la ligne suivante jamais donnée ;
   - il donne la reprise avant que l'ordre de pause soit pris, et s'arrête sur
     `frame.control_in_progress`.
   La cause n'est pas prouvée. Un essai écrit sur ce chemin serait instable : il n'est pas livré.
