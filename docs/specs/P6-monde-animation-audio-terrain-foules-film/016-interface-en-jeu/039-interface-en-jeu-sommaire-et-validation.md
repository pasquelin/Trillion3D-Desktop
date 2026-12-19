# Design — L'interface en jeu : menus, HUD, panneaux du monde, texte, focus, accessibilité, sous-titres

| | |
|---|---|
| **Chantier** | P6 (dossier 016) ; les lots de socle partent dès la validation, avant les lots propres aux jeux (§14) |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Specs d'entrée** | `024-etude-reference.md` (toute : § 1 à § 19, EX-1 à EX-44, Q-1 à Q-26, GUI-F1 à GUI-F62) |
| **Études d'entrée** | `025-etudes-etude-interface-jeu.md` à `027-…` (2026-11-18) ; `028-etudes-trillion3d-interface.md` à `037-…` (Trillion3D) ; **`038-etudes-etude-interface-jeu-mise-a-jour-du-2026-12-18.md`** (état de l'art, brevets, une recommandation prouvée par EX-26 à EX-44 et Q-17 à Q-26) |
| **Décisions qui l'encadrent** | DEC-191 (texte à deux chemins), DEC-292 (neuf choix interface et éditeur), DEC-323 (format, sources, aucun doublon), DEC-329 (traductions en fichiers par langue), DEC-332 (jamais une technique brevetée), DEC-343 (réglages du joueur sous liste blanche), DEC-349 (courbes à clés dans `t3dd_scene`), DEC-352 (un seul module d'entrées), **DEC-356** (portée complète, une seule table de raccourcis, réécriture), **DEC-358** (panneaux du monde, navigation, Parley et Skrifa, Slug, voix, sous-titres), **DEC-360** (crate-frontière de la voix, marque de focus au clavier ou à la manette, HarfBuzz GPU en outil de test externe) ; DEC-148 (toutes plateformes à égalité), DEC-265 (une écriture par composant), DEC-275 (l'éditeur utilise le système) |
| **Crates concernées** | `t3dd_ui` (existe, vide, couche 4) ; neuves, couche 4 : `t3dd_ui_text`, `t3dd_ui_draw`, `t3dd_ui_access` ; étendue sans réécriture : `t3dd_controls` ; crate-frontière accordée par DEC-360 : `t3dd_speech_bridge` (§10) |
| **Designs dont celui-ci dépend** | validés : `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (partie 010, § 3.11 : le passage des composants en place) ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` (§ 3.10 : la carte d'entrées `InputMap`) ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§ 3.17 point 2 : l'étape « interface ») ; `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/` (lien ordonné, `changed_rows`) ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; brouillons dont un lot dépend : `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/` (§ 3.48, format `T3TX`), `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/` (lot `animation-evaluateur-de-courbes`), `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/` (passe finale) |
| **Remplace** | l'ancien brouillon `001-…` à `023-…` de ce dossier (DEC-356) ; il reste en place jusqu'à la relecture ; l'agent qui conduit le retire ensuite |

Sources de ce design, lues le 2026-12-18 : la spec `024` en entier ; les études `025` à `038` ; le code de
`crates/t3dd_controls/`, `crates/t3dd_input/`, `crates/t3dd_editor/src/hand.rs` et `command.rs`, `crates/t3dd_ui/` ;
les designs listés ci-dessus ; DEC-191, DEC-292, DEC-323 à DEC-358 (texte complet). Recherches de ce jour,
en plus de `038` : la synthèse vocale des plateformes (§8, §10). Rien ici ne vient du source de l'app de
référence : les constats sur elle sont ceux de la spec `024` et de l'étude `038`.

## Parties du document

| Partie | Contenu |
|---|---|
| [040-exigences-architecture-et-liaison.md](040-exigences-architecture-et-liaison.md) | 2. Exigences reprises : EX-1 à EX-44, Q-1 à Q-26 ; DEC-191, DEC-292, DEC-356, DEC-358 à la lettre ; ce qui existe déjà et que ce design réutilise ; qui possède quoi ; 3.1 à 3.8 : crates, monde d'interface, aspects sales, liaison avec l'état du jeu, contrat des composants, mise en page, styles, animations, module, petite et grosse machine ; 5. Modèle d'exécution ; 6. Mémoire |
| [041-dessin-texte-entrees-et-accessibilite.md](041-dessin-texte-entrees-et-accessibilite.md) | 3.9 à 3.13 : dessin par instances et tuiles, effets écrits par le jeu (3.9 bis), texte à deux chemins, texte riche et emoji en couleur (3.10 bis), localisation, panneaux du monde, composition HDR, table des chemins ; 3.14 à 3.21 : table unique des raccourcis, focus par joueur, navigation sans brevet, pointeur du monde, champs et listes, accessibilité, voix, sous-titres, brevets |
| [042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md) | 4. API publique ; 9. Surface de commande complète, réglages, constantes ; 10. Stack, licences, frontières non Rust ; 12. Tests et bancs ; 13. Écarts, risques, demandes aux autres specs, questions ; 14. Lots |

## Résumé pour le mainteneur

**Ce que fait ce design.** Il donne au moteur une interface de jeu qui ne coûte rien au repos, qui
écrit un texte net à toute taille, et qui est accessible d'origine. Il ne refait aucun composant : les
composants relus de l'éditeur (`t3dd_controls`) **sont** ceux des jeux. Il leur ajoute les mécanismes
qui manquent : un arbre retenu dans l'ECS, la mise en page, le dessin par la carte graphique, le focus
à la manette, le lecteur d'écran, les sous-titres, les panneaux posés dans le monde.

**Trois choix structurants.**

1. **Aucun doublon.** `t3dd_ui` apporte des mécanismes ; `t3dd_controls` garde les composants. Le texte
   (`text/`, `font.rs`) est **déplacé** dans `t3dd_ui_text` ; le dessin sur le processeur
   (`widgets/paint.rs`) est **déplacé** dans `t3dd_ui::paint::reference`, comme le design validé de
   l'éditeur le dit (partie 010, § 3.11). Les raccourcis vivent dans **une seule table**, la carte
   d'entrées de `t3dd_input` (DEC-352, DEC-356) ; la table `KEYS` de l'éditeur y passe.
2. **Rien n'est refait quand rien ne change.** Chaque propriété appartient à un aspect (style, mise en
   page, texte, dessin, sens) ; seul ce qui est sali repasse. L'écran est coupé en tuiles ; une tuile
   propre ne coûte ni processeur ni envoi à la carte. Un panneau du monde est composé à chaque image,
   mais repeint seulement s'il est sale (DEC-358).
3. **L'accessibilité vient du composant.** Chaque composant déclare son rôle et son nom ; un composant
   muet ne se construit pas. L'arbre accessible n'existe que si un lecteur écoute ; il se met à jour par
   morceaux. Les consoles et la narration passent par une voix (`Speech`) ; les sous-titres sont actifs
   par défaut (DEC-358).

**Ce qui vous revient** : la validation. Aucune question n'est ouverte : DEC-332 et DEC-360 ont tranché celles du premier rendu (§13.4, partie 042).

## 1. Objectifs et non-objectifs

**Objectifs.** Une interface de jeu complète : menus, HUD, listes, champs, dialogues, panneaux dans le
monde 3D, texte et polices de toutes les écritures, mise en page, navigation au clavier, à la souris, à
la manette et au toucher, focus par joueur local, lecteur d'écran sur toutes les plateformes, voix de
narration, sous-titres et légendes de sons, liaison avec l'état du jeu sans sondage, localisation par
fichiers de langue. Le même socle sert l'éditeur sans que le jeu en paie le coût (EX-16).

**Non-objectifs, et où c'est traité.**

| Hors de ce design | Où |
|---|---|
| Les composants eux-mêmes, leurs valeurs de charte, les panneaux et menus de l'éditeur | `009-editeur` (validé) ; ce design ne les réécrit pas, il les étend (§3.5) |
| Ce que l'éditeur ouvre par-dessus son contenu (menus, bulles, alertes du système) | `009-editeur` § 3.3 et `011-presentation` (DEC-275) ; dans un jeu, ce design le pose dans une racine de couche (§3.2) |
| La lecture des appareils, la carte d'entrées, le remappage | `011-presentation` (`t3dd_input`) ; ce design la lit et lui demande huit précisions (partie 042, §13.5) |
| Le format des fichiers de traduction et leur cuisson | `018-registre-et-preparation-des-assets` § 3.48 (`T3TX`) ; ce design lit la forme des messages |
| La lecture des sons et leur bus | `020-audio` ; ce design lui demande un événement de réplique (partie 042) |
| Le mode immédiat de débogage (module `ui_debug`) et le dessin vectoriel (module `ui_vector`) | `365-outils-de-debogage` (P8) et l'éditeur complet (P8) ; rien d'un jeu n'en dépend |
| La conversion de l'arbre en page web | export web par Trillion3D (T-UI-12, P8) ; table « Export web » (§8) |
| L'éditeur visuel d'écrans : poser et glisser des éléments sur une page, régler leurs propriétés, ligne de temps des animations d'interface, aperçu à plusieurs résolutions (la notion du « mode GUI » de Trillion3D, `035-…` § 8.3) | éditeur complet (P8). Cette spec lui fournit tout ce qu'il lit et écrit ; il n'ajoute aucun format ni chemin à part : (1) **le format** : un écran est un document de scène à identités stables (§3.2, partie 040) ; l'éditeur le change par les commandes de document de `006-scenes-et-sauvegarde` (`scene.object.create`, `scene.object.set`, `scene.object.destroy`, `scene.component.set`), donc une seule histoire d'annulation ; (2) **le rechargement par différence** : l'écran ouvert réapplique les seuls changements, focus et défilement gardés (D10, `screen_reload_keeps_focus_and_scroll`) ; (3) **l'aperçu** : une racine `Offscreen` ou `Window`, réglée par `ui.root.set` (taille, échelle, zone sûre, miroir, langue) et capturée par `ui.capture` ; (4) **la sélection et la lecture** : `ui.tree.get`, `ui.element.get`, `ui.element.find`, `ui.debug.tiles`, `ui_access.check` ; (5) **les animations** : les pistes sont des courbes à clés de `t3dd_scene` (DEC-349, §3.8), la ligne de temps de P8 les écrit comme toute courbe, `ui.motion.play` et `ui.motion.stop` les jouent ; (6) **les liaisons** : les sources de `UiWatch` (§4) se choisissent dans une liste typée par la réflexion, jamais par un nom tapé (D5). Ce qu'il fait mieux que le concepteur d'écrans d'Unreal se mesure par ces commandes : un écran édité ne recompile rien et ne recrée aucun objet du jeu en cours |

**En quoi ce système fait mieux que Unreal.** Unreal est le concurrent à battre ; ce qu'il atteint est
le minimum (DEC-069, DEC-323). Les seuils sont **proposés** ; les bancs les mesurent (partie 042, §12).

| Unreal fait | Nous faisons | Gain visé | Banc ou test |
|---|---|---|---|
| refait mesure, peinture, sommets et envoi à la carte à chaque image, écran immobile compris (GUI-F1, GUI-F2) ; avec son cache de géométrie, un HUD de 16 graphiques coûte encore 0,4 ms au fil de jeu au repos, 1,0 ms sans (tutoriel du 2026-11-01, matériel non donné, `038` § 3.12) | aspects sales dans l'ECS, tuiles à bit sale, instances gardées sur la carte : un écran immobile ne lit, ne calcule et n'envoie rien | **0 µs de processeur d'interface et 0 octet envoyé** au repos, mesurés ; temps d'un changement proportionnel à ce qui change (EX-1, EX-2) | `prep-ui-couche`, `prep-ui-reactivite`, test `idle_screen_reads_nothing` |
| lit chaque liaison à chaque image (GUI-F5, CL-5) | abonnement au changement de composant (`changed_rows`), aux réglages et aux événements | 10 000 liaisons dont 1 % changent : propagation en µs, **0 lecture à vide** | `prep-ui-reactivite` |
| rastérise un glyphe sur le fil de jeu et vide tout l'atlas quand il déborde (GUI-F9, CL-8) | formation sur tâche de fond ; un glyphe neuf s'écrit d'abord en courbes exactes (Slug) ; un atlas plein n'invalide rien | **aucun accroc** au premier affichage d'une langue | `prep-ui-texte` (première apparition) |
| repeint un panneau du monde à chaque image tant qu'il a été vu dans la dernière demi-seconde (GUI-F60) | composition à chaque image, peinture seulement si une tuile du panneau est sale (DEC-358) | 64 panneaux immobiles : 64 compositions, **0 peinture** | `prep-ui-monde` |
| n'a aucun lecteur d'écran sous Linux, rien d'accessible par défaut, reparcourt tout l'arbre accessible à chaque changement de parent (GUI-F42, F44, F47) | AccessKit sur Windows, macOS, Linux, Android, iOS ; rôle et nom dans chaque composant ; mises à jour par morceaux ; voix intégrée sur console | **0 coût sans client** ; avec client, coût d'un défilement proportionnel aux lignes visibles | `prep-ui-a11y` (20 000 lignes, client attaché) |
| navigation par proximité corrigée encore en 5.8 (cône qui quittait l'écran, mauvais ancrage, `038` § 3.6) | score unique centre à centre, liens déclarés rares, test par propriétés | **aucun élément visible inaccessible** sur 10 000 dispositions tirées au hasard | `prep-ui-navigation` |
| ombres en images à neuf cases, découpe tournée par pochoir qui coupe les lots (GUI-F50, GUI-F54) | ombre calculée en forme fermée, découpe arrondie dans le nuanceur, un tirage par état | lots indépendants de la découpe | `prep-ui-shader-forme` |

**C-10 et C-11.** L'interface prend du temps à l'image : au repos, elle ne prend rien (C-10). Elle est
composée à la résolution de l'écran, après la mise à l'échelle et au blanc de papier (T-UI-5,
T-LAT-12) ; le texte est calé sur la grille de pixels aux petites tailles et exact aux grandes (C-11).

## 2. Exigences reprises des specs

[040-exigences-architecture-et-liaison.md](040-exigences-architecture-et-liaison.md)

## 3. Architecture

[040-exigences-architecture-et-liaison.md](040-exigences-architecture-et-liaison.md) (§3.1 à §3.8) ;
[041-dessin-texte-entrees-et-accessibilite.md](041-dessin-texte-entrees-et-accessibilite.md) (§3.9 à §3.13, table des chemins) ;
[041-dessin-texte-entrees-et-accessibilite.md](041-dessin-texte-entrees-et-accessibilite.md) (§3.14 à §3.21).

## 4. API publique

[042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md)

## 5. Modèle d'exécution

[040-exigences-architecture-et-liaison.md](040-exigences-architecture-et-liaison.md), § 5.

## 6. Mémoire

[040-exigences-architecture-et-liaison.md](040-exigences-architecture-et-liaison.md), § 6.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Un écran est un lot d'entités du monde d'interface, reliées par le lien ordonné de l'ECS ; aucun objet du moteur en double, aucun ramasse-miettes, aucun `Rc`/`Arc` dans les éléments ; poignées générationnelles (contre GUI-F11) | revue de `t3dd_ui` ; test `screen_open_is_one_batch` |
| D2 | oui | Les sous-étapes (formation, mise en page des sous-arbres indépendants, écriture des instances par tuile) sont des tâches de l'ordonnanceur ; le routage des entrées reste ordonné, une entrée après l'autre (contre GUI-F3, GUI-F12) | `prep-ui-mise-en-page` à 1, 2, 4 et tous les cœurs ; test `ui_stage_runs_on_workers` |
| D3 | oui | L'étape « interface » ne bloque ni la simulation ni le rendu ; au-delà de son budget, l'image part avec l'interface d'avant (`002-boucle-d-image` § 3.17 point 2) | test `ui_stage_never_waits_over_budget` (de `frame-L4`), rejoué avec le module `ui` |
| D4 | oui | Arènes des workers pour les sous-étapes ; réserves gardées pour les instances, les tuiles, les glyphes ; zéro allocation sur le chemin chaud (contre GUI-F4, GUI-F20, GUI-F30) | tests d'allocation `ui_step_allocates_nothing`, `scroll_step_allocates_nothing`, `edit_keystroke_allocates_nothing` |
| D5 | oui | Les propriétés liées et les écrans se décrivent par la réflexion à la compilation (`t3dd_reflect`, `ValueKind::TextKey`) ; aucune recherche par nom à l'exécution (contre GUI-F37) | test `screen_compiles_without_name_lookup` |
| D6 | oui | Un seul nuanceur d'interface par genre d'instance, compilé au chargement par la chaîne des nuanceurs ; aucune permutation par style. Un effet écrit par le jeu (genre `Effect`, partie 041, §3.9 bis) donne un pipeline par genre de forme, inscrit à l'inventaire de la cuisson ; tant qu'il n'est pas prêt, l'élément se dessine à sa couleur de palette, sans attente | revue ; compte des pipelines de `t3dd_ui_draw` publié ; `effect_pending_draws_palette_color` ; `prep-ui-shader-forme` (cas « effets ») |
| D7 | oui | Formes, glyphes et images par instances ; tirages groupés par état et par tuile, jamais par élément (contre GUI-F10) | `prep-ui-couche` : tirages par image publiés |
| D8 | oui | Les passes d'interface s'inscrivent au graphe de rendu ; aucune barrière à la main | revue du lot `interface-dessin-carte` |
| D9 | oui | Aucune liaison interprétée, aucun script visuel : liaisons typées en Rust, événements typés (contre GUI-F5) | revue ; `prep-ui-reactivite` |
| D10 | oui | Un écran est un document de scène rechargeable ; recharger un écran ouvert réapplique les seules différences | test `screen_reload_keeps_focus_and_scroll` |
| D11 | non | Sans objet ici : le mode Jouer et son processus enfant sont à l'éditeur complet (P8) ; l'interface du jeu tourne dans le processus du jeu | — |
| D12 | oui | Le monde d'interface est hors de la photo du monde simulé : ni prédit, ni répliqué, ni rembobiné ; il lit l'état publié (autorité ou prédit, marqué) | test `ui_world_never_in_snapshot` |
| D13 | oui | Polices, écrans et traductions arrivent par le chargeur en fond ; un glyphe absent ne bloque rien (repli en courbes) | test `missing_glyph_never_blocks_image` |
| D14 | oui | Quatre petites crates ; aucun générique dans une API publique entre crates (`&dyn`, tranches, types concrets, comme `009-editeur` § 3.2) | essai de la surface publique (lot `interface-socle`) |
| D15 | oui | L'interface lit les entrées au début de l'étape, après le dernier échantillonnage ; la molette garde sa valeur continue (DEC-291) ; les mouvements gardent leur date (`EventTime`) ; latence publiée | banc de latence `bench/ui-latence` (partie 042) |
| D16 | oui | Aspects sales, tuiles, abonnements : au repos, ni parcours, ni lecture, ni sommet, ni envoi ; pas de curseur synthétique (contre GUI-F6) ; un champ au repos ne tique pas (contre GUI-F24) | `idle_screen_reads_nothing` ; `prep-ui-couche` à l'écran immobile |

Défauts locaux relevés par la spec : la réponse à chacun des GUI-F1 à GUI-F62 est dans la table des
exigences (partie 040, § 2.1), qui les cite par exigence ; les plus lourds :

| Défaut de spec | Réponse du design | Vérification |
|---|---|---|
| `GUI-F14` mécanismes de cache empilés et exclusifs | un seul mécanisme : l'aspect sali ; aucun mode global, aucune boîte locale, aucune volatilité | revue ; test `no_volatile_flag_exists` |
| `GUI-F16` touche perdue après la fermeture d'un menu | Échap rend le focus à l'élément d'origine dans le même traitement ; une touche sans destinataire va au jeu par la carte d'entrées, jamais jetée, et se compte | test `key_after_menu_close_reaches_previous_owner` |
| `GUI-F28`, `GUI-F29`, `GUI-F33` listes et arbres en coût total | sélection en intervalles ; arbre aplati par branche ; défilement au coût des lignes visibles | test `scroll_cost_is_visible_rows_only` à 100 000 lignes |
| `GUI-F47` arbre accessible reparcouru | mises à jour par morceaux, par ligne visible | `prep-ui-a11y` |
| `GUI-F60` panneau du monde repeint à chaque image | composition à chaque image, peinture si sale | `prep-ui-monde` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 041, § 3.13).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|---|:---:|:---:|---|---|
| `T-UI-1` arbre retenu dans l'ECS, aspects sales, abonnements | MUST | oui | §3.2 à §3.4 | mesuré ici (lot `interface-socle`) |
| `T-UI-2` mise en page par Taffy derrière nos types, coupée au repos | MUST | oui | §3.6 ; Taffy 0.17 (`038` § 3.4) | mesuré ici |
| `T-UI-3` pile Parley, formation en fond, cache par contenu | MUST | oui | §3.10 ; Parley 0.14 et Skrifa 0.50 montés ensemble (DEC-358) | mesuré ici |
| `T-UI-4` texte à deux chemins (DEC-191) | MUST | oui | §3.10 ; encodeur Slug en Rust (DEC-358) | mesuré ici (Metal) ; ailleurs conçu sans être mesuré |
| `T-UI-5` formes par instances, composition au blanc de papier après la mise à l'échelle | MUST | oui | §3.9, §3.12 | mesuré ici |
| `T-UI-6` Vello en module facultatif | SHOULD | non ici | module `ui_vector`, éditeur complet (P8) ; rien d'un jeu n'en dépend | — |
| `T-UI-7` accessibilité dans le modèle de données | MUST | oui | §3.18 ; AccessKit | mesuré ici (macOS) ; ailleurs conçu sans être mesuré |
| `T-UI-8` lecteur d'écran intégré pour les consoles | SHOULD | oui | §3.19 : l'arbre accessible lu par `Speech` ; Xbox par `XSpeechSynthesizer` ; PlayStation bloquée et visible | conçu sans être mesuré |
| `T-UI-9` navigation à liens puis spatiale, focus par joueur, IME, chemins stables, parité des commandes | MUST | oui | §3.15, §3.16 ; liens rares, score à l'entrée (DEC-358) | mesuré ici |
| `T-UI-10` localisation, début et fin, pseudo-localisation | SHOULD | oui | §3.11 ; lecteur de la forme des messages de `T3TX` | mesuré ici |
| `T-UI-11` panneaux du monde à trois modes | MUST | oui | §3.12 ; DEC-358 | mesuré ici (deux modes) ; couche du compositeur conçue sans être mesurée |
| `T-UI-12` export web | NICE | plus tard (P8) | table « Export web » ci-dessous | — |
| `T-LAT-12` interface au blanc de papier | SHOULD | oui | §3.12 | mesuré ici (EDR) |
| `T-PIL-1` à `T-PIL-3` tout par commande, parité | MUST | oui | §9 ; test de parité sur `ui.*` | mesuré ici |
| `T-JEU-24` localisation des dialogues | MUST | oui (sa part) | même lecteur de messages (§3.11) | mesuré ici |

### État de l'art

Règle DEC-070, DEC-313. Date : 2026-12-18. Sources : `038` (lue le jour même) et les recherches de ce design.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|---|---|---|:---:|---|
| Parley 0.14 : recomposition des glyphes aux bords de ligne, coupure dans une ligature, bidi après coupure | CHANGELOG de Parley, <https://github.com/linebender/parley/blob/main/CHANGELOG.md>, version du 2026-12-02, lu le 2026-12-18 (`038` § 1) | texte juste aux bords de ligne, arabe lié (C-11) | oui | `prep-ui-ecritures`, avant et après la montée |
| Taffy 0.17 : `mark_dirty`, arbre à cache, mesure avec espace disponible ; 10 000 nœuds en 2,69 ms sur M1 Pro, Yoga 3,29 ms | CHANGELOG et README de Taffy, <https://github.com/DioxusLabs/taffy>, version du 2026-12-16, lus le 2026-12-18 (`038` § 3.4) | mise en page partielle ; tient dans le budget | oui | `prep-ui-mise-en-page` |
| Slug : courbes de glyphes dans le nuanceur, brevet US 10,373,352 versé au domaine public le 2026-03-17 ; crédit exigé | dépôt <https://github.com/EricLengyel/Slug> (créé le 2026-03-13) et <https://terathon.com> (2026-03-17), lus le 2026-12-18 (`038` § 3.3) | texte exact en perspective, en VR, aux grandes tailles (C-11) | oui (encodeur en Rust) | `prep-ui-texte` |
| HarfBuzz GPU (`libharfbuzz-gpu`, 14.0 à 15.2) | notes de version, <https://github.com/harfbuzz/harfbuzz/releases>, 14.0.0 du 2026-04-01 à 15.2.0, lues le 2026-12-18 (`038` § 1) | aucun gain propre : sert d'oracle de test | outil de test externe seulement (DEC-358, DEC-360) | `prep-ui-texte` compare nos courbes à son rendu |
| AccessKit 0.34 : sous-arbres greffés, adaptateurs Android et iOS | <https://github.com/AccessKit/accesskit> (PR 655, 0.23.0 du 2026-01-15 ; `accesskit_winit` 0.34.3 du 2026-12-06), lu le 2026-12-18 (`038` § 3.7) | panneaux du monde accessibles ; toutes plateformes | oui | `prep-ui-a11y` |
| Coût d'un arbre accessible reconstruit à chaque image : 0,2 ms sans client, 38 ms avec (egui, 20 000 lignes, Windows 11) | <https://github.com/emilk/egui/issues/9054>, 2026-12-07, lue le 2026-12-18 (`038` § 3.7) | la preuve du risque que nous évitons | oui (contre-exemple) | `prep-ui-a11y` reproduit le cas |
| Ombre de boîte en forme fermée (fonction d'erreur), code CC0 ; ombre intérieure de Vello 0.12 | <https://madebyevan.com> (ombres de rectangles arrondis, code CC0) ; <https://github.com/linebender/vello/releases> (0.12.0 du 2026-11-11), lus le 2026-12-18 (`038` § 3.5) | ombres nettes à toute taille, une instance (C-11) | oui | `prep-ui-shader-forme` |
| Arbre retenu sans changement presque gratuit : +0,05 ms contre +0,84 ms (YAUI contre UI Toolkit, Pixel 5) | banc de l'auteur sur ruccho.com (page YAUI), 2026-09-30, lu le 2026-12-18 (`038` § 5) | ordre de grandeur visé au repos, ici 0 | oui (principe) | `prep-ui-couche` |
| Couches du compositeur VR (quad, cylindre) : un échantillonnage de moins | documentation Meta « Compositor layers » sur developers.meta.com, mise à jour du 2026-08-28 ; spécification OpenXR, <https://registry.khronos.org/OpenXR/>, lues le 2026-12-18 (`038` § 3.9) | texte du monde plus net en VR (C-11) | oui (troisième mode) | `prep-ui-monde`, conçu sans être mesuré ici |
| Synthèse vocale des plateformes : WinRT `SpeechSynthesizer` (méthodes sûres dans la crate `windows`), `AVSpeechSynthesizer` (méthodes `unsafe` dans `objc2-avf-audio`), GDK `XSpeechSynthesizer` (Windows, Xbox One, Xbox Series), speech-dispatcher par le protocole texte SSIP sur socket Unix | <https://microsoft.github.io/windows-docs-rs/doc/windows/Media/SpeechSynthesis/struct.SpeechSynthesizer.html> ; <https://docs.rs/objc2-avf-audio/latest/objc2_avf_audio/struct.AVSpeechSynthesizer.html> ; <https://learn.microsoft.com/en-us/gaming/gdk/docs/reference/system/xspeechsynthesizer/xspeechsynthesizer_members>, page du 2026-12-02 ; <https://github.com/brailcom/speechd/blob/master/doc/ssip.texi> ; tous lus le 2026-12-18 | narration sans dépendance C++ (contre `prismer`, `038` § 3.7) | oui | test `speech_backend_says_and_stops` par plateforme |
| Normes de jeu accessibles : XAG 104, 106, 107, 112, 113, 117 (mises à jour 2026-11-13) ; Game Accessibility Guidelines (46 px à 1080p, 40 caractères, 2 lignes) | <https://learn.microsoft.com/en-us/gaming/accessibility/guidelines>, mises à jour du 2026-11-13 ; <https://gameaccessibilityguidelines.com> ; lus le 2026-12-18 (`038` § 3.6 à § 3.8) | défauts des réglages et contrôles automatiques | oui | `prep-ui-sous-titres`, commande `ui_access.check` |
| Texte riche dans Parley 0.14 : `StyleRunBuilder` (table de styles partagée, segments indexés sans recouvrement) et `InlineBox` (boîte en ligne posée à un indice du texte) | <https://docs.rs/parley/0.14.0/parley/>, lu le 2026-12-19 | styles mêlés et icônes sans seconde pile de texte ; segments cuits, pas lus à l'image | oui (partie 041, §3.10 bis) | `prep-ui-ecritures` (cas « texte riche ») |
| Glyphes en couleur par Skrifa 0.50 : modules `color` (`COLR` 0 et 1, palette `CPAL`) et `bitmap` (`CBDT`, `sbix`) | <https://docs.rs/skrifa/0.50.0/skrifa/>, lu le 2026-12-19 | emoji vectoriels nets à toute taille par les courbes ; emoji en image par l'atlas en couleur | oui (partie 041, §3.10 bis) | `prep-ui-texte` (cas « emoji ») |
| Spécialisation à l'édition des liens de Slang, modules précompilés | <https://shader-slang.org/slang/user-guide/link-time-specialization.html>, lu le 2026-12-19 | effets du jeu liés à notre nuanceur de forme sans permutation ni compilation pendant l'image (D6) | oui (partie 041, §3.9 bis) | `prep-ui-shader-forme` (cas « effets ») |
| MessageFormat 2 | journal de <https://github.com/unicode-org/icu4x/releases> (2.4.0 du 2026-10-22), lu le 2026-12-18 : ICU4X 2.4 ne l'a pas ; crates tierces non relues (`038` § 3.11) | — | non (pas de version sûre) ; Fluent reste la forme des messages (T-UI-10) | revoir au prochain design qui touche la localisation |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|---|---|---|
| Charte visuelle : ses valeurs sont des défauts (`030-…`) | retenu : déjà dans `t3dd_controls` (`theme.rs`, `Look`), devenues jetons (§3.7) | essais de la charte de `t3dd_controls` |
| Règles des panneaux, composants partagés (`031-…`, `032-…`) | retenu : déjà tenu par `009-editeur` ; ce design n'y ajoute rien | — |
| Interface en jeu de Trillion3D (`035-…`) : HUD dessiné à chaque image sur la page | dépassé : HUD retenu, coût nul au repos | `prep-ui-couche` |
| Éditeur d'interface de Trillion3D, « mode GUI » (`035-…` § 8.3) : page, outils, arbre, détails, liaisons, historique par interface | renvoyé à l'éditeur complet (P8) ; cette spec lui donne le format, les commandes et l'aperçu (§1, non-objectifs) ; l'historique devient celui du document de scène | essai `screen_reload_keeps_focus_and_scroll` |
| Propositions et questions (`036-…`, `037-…`) | sans objet ici : elles touchent l'éditeur web | — |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---|:---:|---|
| arbre d'interface, mise en page, styles | gardée | conversion en éléments de page avec ARIA (T-UI-12, P8) |
| texte en courbes exactes | réduite | texte du navigateur ; courbes seulement dans le monde 3D |
| lecteur d'écran | gardée | ARIA du navigateur à la place d'AccessKit |
| voix `Speech` | réduite | Web Speech API si le navigateur l'offre ; sinon avertissement à l'export |
| panneaux du monde, couche du compositeur VR | réduite | texture sale seulement ; aucune couche de compositeur |

## 9. Surface de commande

[042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md), § 9 : toutes les commandes `ui.*`,
`ui_access.*`, leurs événements, et tous les réglages. Rien n'est accessible seulement par l'interface
graphique : un lecteur d'écran, un test, une IA et une personne passent par les mêmes commandes.

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|---|---|---|---|---|
| l'arbre d'un écran, ses aspects sales, ses rectangles, son focus | panneau « Interface » (arbre et propriétés) | `t3dd_editor` (panneau, par `009-editeur`) | `interface-inspection-editeur` | `ui.tree.get`, `ui.element.get`, `ui.focus.get` |
| les tuiles repeintes, les tirages, les instances | vue de diagnostic par-dessus la vue 3D | `t3dd_ui_draw` (dessin) ; `t3dd_editor` (bouton) | `interface-inspection-editeur` | `ui.debug.tiles`, `ui.stats.get` |
| l'aperçu d'un écran dans une langue, à une échelle, avec une zone sûre simulée | lignes d'inspecteur | `t3dd_editor` | `interface-inspection-editeur` | `ui.root.set`, `ui.locale.set` |
| le contrôle d'accessibilité d'un écran (taille, contraste, composant muet, 40 × 2 des sous-titres) | liste de problèmes | `t3dd_editor` (panneau Problèmes existant) | `interface-inspection-editeur` | `ui_access.check` |
| les panneaux du monde : mode, taille, dernière peinture | lignes d'inspecteur de l'entité | `t3dd_editor` | `interface-panneaux-du-monde` | `ui.panel.get`, `ui.panel.set` |
| la table unique des raccourcis, ses situations, ses conflits | page des réglages « Touches » | `t3dd_editor` (fenêtre Réglages existante) | `interface-raccourcis-uniques` | `input.row.list`, `input.row.set`, `input.command.list` (de `t3dd_input`) |

Rien n'est accessible seulement par ces panneaux : ils n'appellent que des commandes de la table du § 9.

## 10. Stack et dépendances

[042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md), § 10.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|---|---|---|
| Refaire les composants dans `t3dd_ui` | le plan de l'ancien brouillon (§ 3.16) | doublon (DEC-265, DEC-323) ; `009-editeur` § 3.11 a tranché le passage en place |
| Une seconde table de raccourcis pour l'interface, ou garder `KEYS` de l'éditeur | chaque système garde ses touches | DEC-352, DEC-356 : une seule table, celle de `t3dd_input` |
| Un type `CurveId` et un évaluateur de courbes à l'interface | les animations d'interface ont besoin de courbes | doublon de `t3dd_scene::curve_eval` (DEC-349) |
| Mode immédiat (egui) pour le HUD | simple à écrire | refait tout à chaque image (EX-1) ; arbre accessible reconstruit (`038` § 5 : 38 ms) |
| Masonry ou Xilem comme socle | architecture proche (passes séparées) | versions 0.x, bascule de winit en cours (`038` § 3.1) ; nos composants existent déjà |
| Slint, Blitz | bibliothèques complètes | licences hors liste blanche (T-NON-25, DEC-061) |
| MSDF pour tout le texte | un seul chemin | DEC-191 : pas le chemin par défaut ; pas de calage sur la grille aux petites tailles |
| Lier `libharfbuzz-gpu` (C++) par une crate-frontière | encodeur déjà écrit | DEC-358 : encodeur en Rust ; DEC-360 : outil de test externe, jamais lié ; licence « Old MIT » hors liste blanche (§10) |
| `prismer` ou `tts` pour la voix | une crate pour toutes les plateformes | `prismer` exige C++23 et CMake ; `tts` sans version depuis 2024-07-06 (`038` § 3.7) ; DEC-358 : trait `Speech` et voix des plateformes |
| Carte de focus précalculée | navigation O(1) | brevet US 10,592,070 actif jusqu'en 2038 (DEC-358, DEC-332) |
| Lissage des bords par `fwidth` sur la distance de forme | une ligne de nuanceur | brevet US 10,628,995 actif jusqu'en 2037 (DEC-332) |
| Cache de tuiles par niveau d'échelle | moins de repeinture au zoom | brevet US 9,235,873 actif ; le zoom de l'interface est rare |
| Repeindre les panneaux du monde à chaque image | DEC-292 (2) à la lettre | DEC-358 précise : composer à chaque image, repeindre si sale |
| Sous-titres éteints par défaut | moins de texte à l'écran | DEC-358 : actifs par défaut ; XAG 104 |
| Un fil d'interface séparé | isoler l'interface du jeu | la carte d'entrées et l'état publié vivent sur l'ordonnanceur ; un fil de plus ajoute une copie (D3) |

## 12. Plan de tests et de mesures

[042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md), § 12.

## 13. Écarts, risques, questions ouvertes

[042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md), § 13.

## 14. Découpage en lots

[042-api-commandes-reglages-tests-et-lots.md](042-api-commandes-reglages-tests-et-lots.md), § 14.

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
