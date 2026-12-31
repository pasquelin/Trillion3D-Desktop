# mires — 9. Surface de commande … Dans l'éditeur
Index : [mires.md](001-mires-sommaire-et-validation.md)

## 9. Surface de commande

Domaine `test_scenes` (le nom du module). Classes d'effet de [commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md).

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `test_scenes.list` | `family?` | les mires : nom, famille, deux phrases, régimes, niveaux, mutants, état (jouable ou bloquée, et pourquoi) | `observe` | non | — |
| `test_scenes.describe` | `name` | la description complète : preuves et source de chaque seuil, isolement, mesures, chemins des seuils | `observe` | non | — |
| `test_scenes.run` | `name`, `regime?`, `quality?`, `display?`, `seed?`, `mutant?`, `repeat?`, `dry_run?` | un travail ; à sa fin, le rapport (§3.10) ; l'essai à blanc dit ce qui serait joué, la durée estimée et le verrou à prendre | `persist` (prend la machine ; écrit son résultat sous `test_scenes.output_dir`, et les images d'une partie rouge à leur chemin stable par `replace_files`, la version d'avant gardée ; [commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.4) | oui : `undone_by = "backup.restore"` (le résultat et les images de la partie précédente, même mire et même chemin) | `test_scenes.run_started`, `test_scenes.run_finished` (verdict) |
| `test_scenes.batch.run` | `names` (ou `family?`), `keep_going?`, `repeat?`, `mutants?` (joue aussi chaque mutant), `dry_run?` | un travail : la série du §3.8, un processus neuf par mire ; à sa fin, un rapport par mire et un JSON au format de `bench/shared` ; l'essai à blanc dit l'ordre, la durée estimée et le verrou | `persist` (prend la machine ; écrit son résultat sous `test_scenes.output_dir`, et les images d'une partie rouge à leur chemin stable par `replace_files`, la version d'avant gardée ; [commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.4) | oui : `undone_by = "backup.restore"` (le résultat et les images de la partie précédente, même mire et même chemin) | `test_scenes.batch_started`, `test_scenes.batch_finished` (verdicts) |
| `test_scenes.show` | `name`, `regime?`, `quality?`, `display?`, `mutant?` | la mire chargée en mode regarder, en boucle ; avec `mutant`, son défaut volontaire allumé, pour le voir ; jamais de verdict (R1) ; au-delà de `test_scenes.batch.max` mires montrées ou jouées sur la machine, refus nommé `test_scenes.too_many_shown`, qui dit le réglage à changer | `control` | non | `test_scenes.shown` |
| `test_scenes.readings` | — | les comptes de la mire chargée depuis le début du mode regarder (ceux du §3.5 que l'hôte tient), sans seuil ni couleur de verdict ; rien n'est compté de plus quand personne ne lit | `observe` | non | — |
| `test_scenes.stop` | — | la partie, la série ou le mode regarder arrêtés ; le monde de la mire retiré | `control` | non | `test_scenes.stopped` |
| `test_scenes.load.set` | `gpu?`, `cpu?` (en fractions de la période lue, ou en valeurs) | les charges de la mire chargée, et celles d'avant | `control` | non | — |
| `test_scenes.speed.set` | `factor` | la vitesse des mouvements de la mire chargée | `control` | non | — |
| `test_scenes.isolation.set` | `isolated` | passes coupées ou toutes allumées (mire chargée) | `control` | non | — |
| `test_scenes.status` | — | mire chargée, mode, instant, charges, verrou tenu ou non, partie ou série en cours et son avancement | `observe` | non | — |
| `test_scenes.result.list` | `cursor?` | les résultats gardés : mire, date, verdict, chemin | `observe` | non | — |
| `test_scenes.result.get` | `id` | le rapport complet | `observe` | non | — |
| `test_scenes.result.clear` | `id?`, `dry_run?` | résultats retirés, le JSON et les images fautives, par `remove_files` dans son travail de fond (`JobCtx::remove_files`, au code de `t3dd_command` ; `PersistCtx` le porte aussi, [commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.4) : une copie de chacun dans la réserve commune, un groupe par appel, rendu par le résultat ; l'essai à blanc liste ce qui part et sa taille (§3.10) | `persist`, déclarée `destructive`, `undo = recoverable`, `undone_by = "backup.restore"` ([commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.4 et [§3.4.1](../../P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md)) : des sorties de l'outil, pas « ce qu'une personne a fait ou gardé » ; accordée sans confirmation au lien local ([commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.9.2), l'agent qui conduit nettoie donc à chaque étape (DEC-131) | **oui** : `backup.restore {group}` remet ce qui est parti ensemble | — |
| `test_scenes.threshold.get` | `name`, `path?` | les seuils d'une mire par chemin, leur source, leur bruit et leur date | `observe` | non | — |
| `test_scenes.threshold.write` | `name`, `run`, `dry_run?` | le premier fichier de seuils d'une mire neuve ou d'un chemin neuf, à la partie verte donnée plus son bruit (§3.4.4) ; refus nommés si le fichier existe (`test_scenes.threshold_exists`) ou si un mutant de la mire n'a pas été joué rouge dans la même série (`test_scenes.threshold_needs_red_mutants`) | `persist` | non (crée un fichier, n'en remplace aucun) | `test_scenes.threshold_written` |
| `test_scenes.threshold.tighten` | `name`, `run`, `dry_run?` | les seuils abaissés à la partie verte donnée plus son bruit ; refus nommé si une valeur monterait | `persist` | oui : le fichier change ; version d'avant gardée, `undone_by = "backup.restore"` | `test_scenes.threshold_tightened` |
| `test_scenes.threshold.raise` | `name`, `path`, `values`, `reason`, `decision` (la référence de l'accord du mainteneur ; dans ce dépôt, un numéro de « Choix du mainteneur » des specs), `dry_run?` | les seuils relevés aux valeurs données, la raison et la décision écrites dans le fichier ; refus nommé sans numéro de décision (`test_scenes.raise_needs_decision`) | `destroy` (retire une promesse, DEC-264) : confirmation d'une personne par défaut sur toute surface d'agent ([commandes](../../P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md) §3.9.2) ; un travail de fond qui écrit par `JobCtx::replace_files` (§3.4.4) ; `undo = recoverable`, `undone_by = "backup.restore"` (version d'avant gardée) | **oui** | `test_scenes.threshold_raised` |
| `test_scenes.anchor.write` | `name`, `run`, `dry_run?` | l'ancre et le recensement d'une mire neuve ou d'une mire dont le sujet a changé par un amendement | `persist` | oui : version d'avant gardée, `undone_by = "backup.restore"` | — |

Le banc `bench/mires` n'appelle que ces commandes (`test_scenes.batch.run` d'abord), par le lien de
l'hôte (`t3dd_link`). Rien n'est accessible uniquement par une interface.

### Réglages

Les défauts disent leur origine dans les mots du gabarit et de [reglages](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md) : mesure, règle lue sur
le matériel, Trillion3D (indice, T3D-9), à mesurer, ou `reasoning:` avec la raison d'un choix.

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `test_scenes.proof.width`, `.height` | entier | 320 × 180 (Trillion3D, indice : son régime « petit ») ; à mesurer | 64 à la définition de l'écran | pixels | moteur | immédiat (prochaine partie) | — |
| `test_scenes.display` | choix : `fullscreen`, `window`, `offscreen` | `fullscreen` pour une mire qui chronomètre (DEC-285 (4)), `offscreen` pour une preuve | — | — | utilisateur | immédiat | — |
| `test_scenes.fullscreen_mode` | choix : `borderless`, `exclusive` | `borderless` (`reasoning:` garde le mode et la cadence de l'écran, §3.6) ; `exclusive` en régime nommé | — | — | utilisateur | immédiat | — |
| `test_scenes.window.width`, `.height` | entier | la moitié de l'écran lu (`reasoning:` une fenêtre qui laisse voir le reste du bureau) | 64 à l'écran | pixels | utilisateur | immédiat | — |
| `test_scenes.named_resolution` | choix | 3840 × 2160 (`reasoning:` une définition que la plupart des écrans récents affichent, pour comparer deux machines sur la même ; à revoir quand un banc compare deux machines) | liste | pixels | projet | immédiat | — |
| `test_scenes.quality` | choix : un niveau nommé, `each` | `each` (R3) ; `auto` refusé | niveaux listés par [niveaux de rendu](../../P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md) | — | utilisateur | immédiat | — |
| `test_scenes.repeat` | entier | 3 (Trillion3D, indice) ; à mesurer | 1 à 20 | parties | utilisateur | immédiat | — |
| `test_scenes.slow_run_factor_permille` | entier | 1 500 (Trillion3D, indice) | 1 100 à 5 000 | ‰ de la médiane | moteur | immédiat | — |
| `test_scenes.slow_run.replays` | entier | 2 (Trillion3D, indice) | 0 à 10 | parties | moteur | immédiat | — |
| `test_scenes.batch.max` | entier | 5 (Trillion3D, indice ; à remesurer à `mires-L3` avec la mémoire d'un enfant) ; description : « mires jouées en même temps, en série comme dans le calibreur » | 1 à 100 | mires | utilisateur | immédiat | — |
| `test_scenes.max_run_minutes` | entier | 60 (Trillion3D, indice) | 1 à 600 | minutes | moteur | immédiat | — |
| `test_scenes.warmup_images` | entier | 120 ; à mesurer (assez pour que les histoires et les réserves se stabilisent) | 0 à 10 000 | images | moteur | immédiat | — |
| `test_scenes.measure_seconds` | entier | 10 (Trillion3D, indice) ; à mesurer | 1 à 600 | s | utilisateur | immédiat | — |
| `test_scenes.idle.seconds` | entier | 60 (la fenêtre de C-5 de [frame](../../P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md) §3.10) | 1 à 3 600 | s | moteur | immédiat | — |
| `test_scenes.hold_ms` | entier | 2 500 (Trillion3D, indice) | 0 à 60 000 | ms | utilisateur | immédiat | — |
| `test_scenes.speed_factors` | liste de rationnels | 1/4, 1, 4, 16 (Trillion3D, indice) | 1/64 à 64 | — | moteur | immédiat | — |
| `test_scenes.rate_caps` | liste | la cadence lue de l'écran, 120, 30, 12 (Trillion3D, indice : ses régimes à 12, 30 et 120) ; un plafond au-dessus de la cadence lue est retiré et dit | 1 à la cadence lue | images par seconde | moteur | immédiat | — |
| `test_scenes.dynamic_resolution` | choix : `off`, `on`, `both` | `both` (EX-5 : jouer aussi la résolution qui varie en plein mouvement) | — | — | moteur | immédiat | — |
| `test_scenes.dynamic_resolution.range_permille` | paire d'entiers | 500 à 1 000 (`reasoning:` de la moitié à la pleine définition, l'écart que l'agrandisseur doit tenir) ; à mesurer | 100 à 1 000 | ‰ de la définition de sortie | moteur | immédiat | — |
| `test_scenes.dynamic_resolution.period_images` | entier | 60 (`reasoning:` un aller-retour par seconde à 60 images, assez lent pour que chaque échelle tienne plusieurs images) ; à mesurer | 2 à 10 000 | images | moteur | immédiat | — |
| `test_scenes.cadence.load_fractions_permille` | liste | 0, 500, 1 250 (`reasoning:` rien, une demi-période, au-delà d'une période) | 0 à 10 000 | ‰ de la période lue | moteur | immédiat | — |
| `test_scenes.cadence.bar_screens_per_second` | entier | 500 (`reasoning:` la barre traverse l'écran en deux secondes ; un pas plus long se voit à l'œil) | 1 à 10 000 | ‰ de la largeur de l'écran par seconde | utilisateur | immédiat | — |
| `test_scenes.cadence.ticks_per_period` | entier | 1 (`reasoning:` un tic par image à la cadence de l'écran : une image en retard saute un tic) | 1 à 16 | tics | utilisateur | immédiat | — |
| `test_scenes.cadence.gpu_copies_max` | entier | 256 ; à mesurer (borne l'étalonnage de la charge GPU, §3.5) | 1 à 65 536 | copies par image | moteur | immédiat | — |
| `test_scenes.mutant.timer_period_steps` | entier | 1 (`reasoning:` le pire cas, un réveil à chaque pas) | 1 à 10 000 | pas | moteur | immédiat | — |
| `test_scenes.mutant.jitter_max_permille` | entier | 1 500 (`reasoning:` au-delà d'une période, une image manque à coup sûr) | 1 001 à 10 000 | ‰ de la période lue | moteur | immédiat | — |
| `test_scenes.mutant.latency_hold_images` | entier | 3 (`reasoning:` 3 T dépasse 2,5 T, le seuil du p99 de C-7, par construction) | 3 à 60 | images | moteur | immédiat | — |
| `test_scenes.scaling.sizes` | liste | 10³, 10⁴, 10⁵, 10⁶ (`reasoning:` quatre décades : assez de points pour un exposant, le plus grand reste court en CI) | 1 à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.scaling.movers` | entier | 1 000 (`reasoning:` sous la plus petite taille de la série) | 1 à la plus petite taille | entités | moteur | immédiat | — |
| `test_scenes.scaling.content_world_size` | entier | 10⁵ (`reasoning:` dix fois le plus grand nombre de mobiles de la série du contenu) | le plus grand de `mover_counts` à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.scaling.mover_counts` | liste | 0, 10, 100, 1 000, 10 000 (`reasoning:` 0 pour `b`, le plus petit pour `a`, au moins deux pour juger, par décades, §3.4.2) | au moins quatre valeurs, 0 compris | entités | moteur | immédiat | — |
| `test_scenes.idle.world_size` | entier | règle lue sur le matériel : la plus petite puissance de dix d'entités dont les blocs dépassent `test_scenes.idle.cache_multiple` fois le plus grand cache lu (`cpu.levels`) ; la valeur prise est dite en première ligne du rapport. Les comptes n'en dépendent pas ; la taille ne sert qu'à rendre visible au banc un parcours inutile | 1 à `ecs.entity.max` | entités | moteur | immédiat | — |
| `test_scenes.idle.cache_multiple` | entier | 4 (`reasoning:` un monde plusieurs fois plus grand que le plus grand cache ne tient dans aucun) ; à mesurer | 1 à 64 | — | moteur | immédiat | — |
| `test_scenes.flicker.gaps_permille` | liste | 12, 39, 98 (Trillion3D, indice : 3, 10 et 25 pas d'une sortie 8 bits, ramenés à l'étendue) | 1 à 1 000 | ‰ de l'étendue de la sortie | moteur | immédiat | — |
| `test_scenes.flicker.frame_gaps` | liste d'entiers | 1 (le défaut tant que `mires-L2` n'a pas tranché) ; 1, 2, 3 si l'essai `flicker_share_sees_a_slow_blink_that_one_gap_misses` montre le gain (arXiv 2510.13349 : écarts d'un, deux et trois intervalles) | 1 à 8 | images | moteur | immédiat | — |
| `test_scenes.gpu_memory.sizes` | liste | 64 Kio, 1 Mio, 16 Mio (`reasoning:` un petit, un moyen, un grand placement : les trois chemins de placement de la carte) ; à mesurer | 4 Kio à 1 Gio | octets | moteur | immédiat | — |
| `test_scenes.gpu_memory.counts` | liste | 0, 16, 64, 256, 1 024 (`reasoning:` 0 pour `b`, le plus petit pour `a`, au moins deux pour juger, §3.4.2) | au moins quatre valeurs, 0 compris | ressources par sorte | moteur | immédiat | — |
| `test_scenes.gpu_memory.cycles` | entier | 8 (`reasoning:` assez de tours pour qu'une fuite d'une ressource par tour se voie à l'octet près) | 2 à 1 000 | tours | moteur | immédiat | — |
| `test_scenes.gpu_memory.max_budget_share_permille` | entier | 250 (`reasoning:` un quart du budget **lu** au démarrage, pour laisser le reste au système et aux autres programmes) | 10 à 900 | ‰ du budget de la carte | moteur | immédiat | — |
| `test_scenes.anchor.grid` | paire d'entiers | 48 × 32 (Trillion3D, indice) | 4 à 512 | cellules | moteur | immédiat | — |
| `test_scenes.anchor.cell_moved_permille`, `.level_moved_permille`, `.mean_moved_permille` | entiers | 20 ‰, 31 ‰, 25 ‰ (Trillion3D, indices ; 31 ‰ = ses 8 pas sur 255) ; à mesurer | 0 à 1 000 | ‰ | moteur | immédiat | — |
| `test_scenes.estimated_share_permille` | entier | 0 sous Metal avec heures gardées (`reasoning:` Metal rapporte l'heure de chaque image gardée ; c'est aussi le protocole de `bench/latence`) ; ailleurs à mesurer | 0 à 1 000 | ‰ des images | plateforme | immédiat | — |
| `test_scenes.origin_offset_m` | réel double | 0 ; la partie D12 joue 10⁶ (`reasoning:` à un million de mètres, un flottant simple ne garde plus que des pas de plusieurs centimètres) | 0 à 10¹² | m | utilisateur | immédiat | — |
| `test_scenes.max_read_share_permille` | entier | 62 (`reasoning:` environ 1/16 de la mémoire permise au processus, **lue** au démarrage, pour laisser l'essentiel au moteur jugé) ; à mesurer | 1 à 500 | ‰ de la mémoire permise | moteur | immédiat | — |
| `test_scenes.keep_images` | choix : `on_failure`, `never`, `always` | `on_failure` (DEC-131) | — | — | utilisateur | immédiat | — |
| `test_scenes.output_dir` | chemin | `bench/resultats/brut/mires/` (`bench/README.md` : les sorties brutes, ignorées par git) ; sous lui, un chemin stable par mire et par chemin de rendu (§3.10) | sous le projet | — | projet | immédiat | — |

Aucun réglage de marge : la marge d'un seuil est le bruit mesuré (§3.4.4), lu dans `bench/shared`.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| version du format du rapport | 1 | identifie le format ; un changement est une nouvelle version, pas un réglage |
| `auto` refusé comme niveau de qualité | — | une règle (R3), pas une valeur |
| au moins deux contenus jugés par une loi L-CONTENU, au moins quatre points par série | 2, 4 | une règle (R2, §3.4.2) : avec moins, `a` et `b` seraient libres |

### Le panneau de mesures (`debug_panel`)

Précision du 2026-12-22 ([004](004-mires-les-familles-de-l-image-le-cadre.md) §3.15).

| Commande | Arguments | Résultat | Effet |
|----------|-----------|----------|-------|
| `debug_panel.status` | — | panneau montré ou caché ; par fenêtre, les chiffres du panneau ; un chiffre absent n'est pas mesuré | `observe` |
| `debug_panel.visibility.set` | `visible?` ; absent : l'inverse de l'état présent | panneau montré ou caché, jusqu'au prochain changement du réglage | `control` |

| Réglage | Défaut | Bornes | Raison |
|---------|--------|--------|--------|
| `debug_panel.visible` | vrai | — | qui prend le module veut voir ses chiffres |
| `debug_panel.refresh_ms` | 500 | 100 à 2 000 | un chiffre qui change deux fois par seconde se lit sans effort |
| `debug_panel.window_ms` | 1 000 | 250 à 10 000 | la dernière seconde |
| `debug_panel.rest_gap_ms` | 250 | 50 à 5 000 | sous quatre images par seconde, une fenêtre qui n'en demande pas est immobile |
| `debug_panel.dot_px` | 2 | 1 à 8 | lettres de quatorze points, multipliées par l'échelle de la fenêtre |
| `debug_panel.margin_dots` | 6 | 0 à 100 | presque la hauteur d'une lettre : le panneau se lit à l'écart du bord |
| `debug_panel.ground_color` | 0,055 0,063 0,078 | 0 à 1 par canal | presque noir : des lettres claires se lisent sur toute image |
| `debug_panel.figure_color` | 0,94 0,957 0,973 | 0 à 1 par canal | presque blanc : le plus fort contraste |
| `debug_panel.name_color` | 0,588 0,659 0,729 | 0 à 1 par canal | sous les chiffres, au-dessus du contraste de 4,5 (WCAG 2.2) |
| `debug_panel.columns` | 34 | 20 à 120 | la plus longue ligne tient ; une ligne trop longue est coupée (demande 370) |
| `debug_panel.screen_share_least` | 0,97 | 0,5 à 1 | trois images manquées sur cent se voient déjà (demande 370) |
| `debug_panel.untold_most` | 16 | 1 à 240 | un quart de seconde sans réponse du système, avant de le dire (demande 370) |

Chaque réglage prend effet tout de suite. Leur page dans l'éditeur : « Debug ».

### Dans l'éditeur

Le panneau des mires de l'éditeur prend la forme du **calibreur de mires** (§3.14, fichiers
[007](007-mires-calibreur-dans-l-editeur.md) et [008](008-mires-calibreur-commandes-couts-et-verifications.md)) :
un sous-menu `Outils › Débogage`, un onglet où jusqu'à quatre mires jouent côte à côte, chacune dans son
programme, et qui suivent en direct tout réglage du moteur changé dans la fenêtre Réglages. Il n'appelle
que les commandes de ce §9 et celles du §3.14.6 ; il garde le dernier verdict, ses chiffres et les images
fautives d'une partie rouge. Son code dans l'éditeur est tenu par la spec de l'éditeur
([éditeur](../../P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md), pas 7).
La mire `editor-cadence` se joue dans l'hôte de l'éditeur, en plein écran (§3.11).

---
