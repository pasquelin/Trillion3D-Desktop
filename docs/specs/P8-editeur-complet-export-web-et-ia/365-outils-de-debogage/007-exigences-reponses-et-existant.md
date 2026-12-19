# Outils de débogage — exigences, réponses et existant

Index : [006-outils-de-debogage-sommaire-et-validation.md](006-outils-de-debogage-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Exigences et réponses

Exigences de la spec `004` (§14). Chaque ligne dit la section qui y répond.

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` formes, messages, mesures datés par numéro de pas, heure murale à part | `004` (`DBG-F12`) | §3.2 (en-tête `DebugStamp`), §3.9 |
| `EX-2` remettre le monde à un pas passé et reprendre le jeu | `004` (`DBG-F1`) | §3.12 (`replay.examine.open`, `replay.resume`) |
| `EX-3` voir formes, messages, valeurs de n'importe quel pas passé sans préparation | `004` (`DBG-F2`, `DBG-F3`) | §3.11 (capture après coup), §3.13 (relecture rétroactive) |
| `EX-4` une donnée de débogage = un enregistrement typé lisible par commande, éditeur, IA | `004` (`DBG-F8`, `DBG-F20`) | §3.2 ; `debug.draw.read`, `debug.log.read` (§9) |
| `EX-5` dessin par catégories, coût nul éteint, arguments non construits | `004` (`DBG-F5`) | §3.3.2 (macro à garde atomique) |
| `EX-6` coût du dessin suit ce qui change | `004` (`DBG-F4`) | §3.3.4 (magasin persistant sur la carte) |
| `EX-7` catégorie, vue, extension déclarées par le créateur, sans recompiler le moteur | `004` (`DBG-F11`) | §3.5 (vues de données, Rust du projet) |
| `EX-8` chaque module déclare ses vues : nom, phrase, catégorie, coût, présence | `004` §12 | §3.5 (`DebugViewDecl`) |
| `EX-9` un seul tableau dit, par sortie, ce qui est compilé et allumé | `004` (`DBG-F7`) | §3.17 |
| `EX-10` toutes les plateformes de DEC-148 | `004` (`DBG-F6`) | §3.18 ; table des chemins §3.18.3 |
| `EX-11` pilotage sans clavier : manette, toucher, commande, MCP, UTCP | `004` (`DBG-F9`) | §3.18.1 (surimpression à la manette et au toucher) |
| `EX-12` choix de l'objet sans balayage, tout objet | `004` (`DBG-F10`) | §3.7 |
| `EX-13` enregistrement borné, pertes dites | `004` (`DBG-F13`) | §3.10, §3.11 ; compteurs `lost_*` |
| `EX-14` un seul format, un seul axe de temps | `004` (`DBG-F15`) | §3.9, §3.10 (`t3dd.debug.rec.v1`) |
| `EX-15` capture après coup, coût et borne déclarés | `004` §13 | §3.11 ; DEC-364 : active par défaut en développement |
| `EX-16` ralenti et pas à pas sur le pas fixe ; pas à pas en sortie « test » | `004` (`DBG-F16`) | §3.12.5 ; `frame.step`, `frame.time_scale` de P1 |
| `EX-17` allumer ne change jamais la simulation | `004`, DEC-144 | §3.2 règle R1 ; `debug_tools_change_nothing` étendu |
| `EX-18` les actions qui changent le monde sont des commandes datées, annulables, rejouées | `004` §12 | §3.6.3 ; tricheries en commandes (§3.6.4) |
| `EX-19` point d'arrêt sur une valeur et un événement, à la frontière du pas, sans code | `004` (`DBG-F17`) | §3.8 |
| `EX-20` le jeu depuis l'éditeur est un processus enfant | `004` (`DBG-F18`) | T-EDI-1 (éditeur de P8) ; §3.6.1 |
| `EX-21` données d'un serveur distant par le fil de commandes | `004` (`DBG-F19`, `DBG-F21`) | §3.18.2 (`link` et transports de 028) |
| `EX-22` multijoueur débogué par défaut : deux pistes, empreintes, pas de divergence | `004`, DEC-136 | §3.14 |
| `EX-23` tout objet, ses composants et champs, suivis par abonnement | `004` | §3.6 |
| `EX-24` modifications en jeu reportées dans la scène par commande, vues dans l'historique | `004` | §3.6.3 (`inspect.change.save`) |
| `EX-25` coûts annoncés mesurés par banc avant de figer un défaut | `004` | §12.2 ; défauts « à mesurer » (§9) |
| `EX-26` brevets vérifiés avant d'adopter rejeu, trace, compression | `004`, DEC-332 | étude `005` §9 ; §13.2 |

Exigences du brief de P8 (`001-chantier-editeur.md`) : « jouer par commande (entrées et actions de jeu
injectées, état de la partie lu, partie enregistrée et rejouée) ». Ce design possède l'enregistrement et
le rejeu de la partie (§3.10). Le lancement du Play reste à l'éditeur de P8.

### 2.2 Questions et réponses (DEC-364)

| Question de `004` | Réponse | Section |
|-------------------|---------|---------|
| `Q-1` voir le passé, ou le reprendre avec un changement ? | **le reprendre avec un changement** (DEC-364) ; voir seulement reste possible (`replay.examine.open` sans reprise) | §3.12 |
| `Q-2` axe de temps commun ? | **le numéro de pas**, l'heure murale en second champ (DEC-364) | §3.9 |
| `Q-3` point d'arrêt sur une valeur du monde ici ? | **oui, ici**, évalué à la frontière du pas (DEC-364) ; le point d'arrêt dans le code Rust reste à 029 | §3.8 |
| `Q-4` capture après coup par défaut en développement ? | **oui, active par défaut en développement, mémoire bornée déclarée** (DEC-364) | §3.11 |
| `Q-5` manette et toucher ? | **oui**, et pour un jeu exporté au web (DEC-364) | §3.18.1 |
| `Q-6` appareils distants ? | **appareils du créateur en P8**, avec jeton et portées ; **serveurs en ligne en P9** (DEC-364) | §3.18.2 |
| `Q-7` débogage d'un jeu exporté au web ? | **oui**, en sortie « test » (DEC-364) | §3.18.1, §8 « Export web » |
| `Q-8` catégorie en données seulement, ou aussi en Rust du projet ? | **les deux** : données pour une vue de champs et de formes simples ; Rust du projet pour une logique ; le moteur ne se recompile jamais | §3.5 ; recommandation de ce design, sans question au mainteneur (elle étend sans rien retirer) |

### 2.3 Défauts locaux `DBG-F1` à `DBG-F21`

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `DBG-F1` « rembobiner » ne rend pas l'état | photo de P1 + resimulation ; `replay.examine.open` rend l'état exact ; `replay.resume` reprend avec un changement | `resume_from_past_step_is_exact`, `goto_state_equals_live_state` |
| `DBG-F2` il faut préparer avant d'enregistrer | capture après coup active en développement ; relecture rétroactive (catégorie allumée au pas k, resimulée) | `retroactive_shapes_equal_live_shapes` |
| `DBG-F3` propriétés tracées en texte chaque image | rien n'est tracé ; une valeur se lit au pas voulu dans le monde d'examen, par réflexion, en binaire | `bench/debogage-journal` ; revue |
| `DBG-F4` reconstruction du lot à chaque appel | formes persistantes gardées sur la carte par clé ; seul l'écart monte ; durée comptée en pas, pas de parcours linéaire | `idle_persistent_shapes_cost_nothing` ; `bench/debogage-dessin` |
| `DBG-F5` dessin sans catégories | catégorie obligatoire à chaque appel ; réglage `debug.draw.<catégorie>.enabled` | `draw_without_category_refused` (compilation) |
| `DBG-F6` outils absents du jeu livré et des plateformes | tous les outils en sortie « test » sur toutes les plateformes ; surimpression en module `debug_overlay` | `test_output_has_debug_tools` par plateforme (§12) |
| `DBG-F7` cinq interrupteurs de compilation | un seul module `debug` (et `debug_overlay` qui en dépend) ; un tableau des sorties (§3.17) lu par `debug.output.list` | `project.module.check_presence` |
| `DBG-F8` surimpression sans lecture | tout ce qui est dessiné se lit par `debug.draw.read` et `debug.log.read` | test de parité |
| `DBG-F9` pilotage au clavier | surimpression à la manette et au toucher, gestes réglables ; commandes partout | `overlay_driven_by_gamepad`, `overlay_driven_by_touch` |
| `DBG-F10` balayage de tous les objets toutes les 10 ms | choix par identifiant au pixel (tampon de visibilité) ou par requête ; aucun balayage | `pick_costs_constant` |
| `DBG-F11` étendre demande du code natif du moteur | vues de données ; Rust du projet compilé avec le jeu, jamais le moteur | `data_view_needs_no_engine_build` |
| `DBG-F12` temps en secondes de monde ou horloge murale | numéro de pas + piste ; heure murale en colonne | `stamp_is_step_and_track` |
| `DBG-F13` journal sans borne | toutes les mémoires bornées par réglage ; pertes comptées et dites | `capture_respects_memory_bound` |
| `DBG-F14` couleur sur 8 bits, rayon entier | couleur RGBA 8 bits par canal (32 bits) ; tailles en `f32` ; positions en `f64` | `shape_record_layout` |
| `DBG-F15` un format par domaine | un seul format de blocs par pas pour formes, messages, mesures, photos, actions | `debug_record_roundtrip` |
| `DBG-F16` ralenti et avance changent la simulation | ralenti sur la cadence d'affichage, pas fixe ; avance = un pas fixe (`frame.step`) | `slow_motion_keeps_fingerprints` |
| `DBG-F17` points d'arrêt réservés au script et à l'éditeur | points d'arrêt sur valeur, événement, message, divergence, dépassement de budget, en jeu « test » aussi | `breakpoint_on_value_stops_at_boundary` |
| `DBG-F18` jeu et éditeur dans un processus | processus enfant (T-EDI-1) ; un arrêt ne fige que le pas du jeu | `paused_game_keeps_editor_live` |
| `DBG-F19` données du serveur par le réseau du jeu | `link` seul, jamais le canal de jeu | revue ; `debug_never_uses_game_channel` |
| `DBG-F20` console en texte libre | commandes à schéma ; la console (module `console`, DEC-144) ne tape que des commandes | test de parité |
| `DBG-F21` trace réseau sans authentification | `link` : jeton, portées, chiffrement hors de la machine (§3.18.2) | `remote_link_refuses_without_token` |

### 2.4 Ce qui existe déjà et que ce design réutilise

| Pièce | Où | Ce que ce design en fait |
|-------|----|--------------------------|
| rejeu exact, indépendant de l'écran, du ralenti, des workers | `002-boucle-d-image` §3.11 | base du retour dans le temps et de la relecture rétroactive |
| pause, pas, reprise, ralenti (`frame.pause`, `frame.step`, `frame.resume`, `frame.time_scale`) | `002-boucle-d-image`, surface de commande | appelés tels quels ; la frise les affiche |
| retour en arrière, resimulation (`frame.rollback.restore`, `frame.resim.run`, option `rollback`) | `002-boucle-d-image` | le saut proche passe par eux ; le saut lointain par la photo de la capture |
| pistes liées et leurs empreintes (`frame.pairing.*`) | `002-boucle-d-image` | outil de divergence (§3.14) |
| historique des pas (`frame.history.read`) | `002-boucle-d-image` | marques de la frise (pas sautés, commandes appliquées) |
| photo du monde par bloc, complète ou par écart | `004-monde-entites-et-composants` (lot 75) | photos de la capture après coup |
| vue « au pas k » (`StepView`) | ECS, DEC-364 | lecture d'un pas publié sans verrou par l'inspection |
| empreintes par composant (`World::fingerprint_components`) | `004-monde-entites-et-composants` §3.17 | divergence, contrôle des branches |
| détection de changement | `004-monde-entites-et-composants` §3.6 | points d'arrêt et abonnements ne lisent que ce qui a changé |
| réflexion (bornes, unités, `read_only`, `entity_ref`) | `004-monde-entites-et-composants` §3.14 | inspection, vues de champs, conditions de points d'arrêt |
| journal sans allocation, sujet facultatif (entité, pas) | `001-socle` §3.5, §3.15 | messages du journal visuel = enregistrements du journal à sujet |
| profileur par zones, compteurs à domaine, `profiling.status` | `t3dd_profiling`, `001-socle` §3.15 | source unique du flux de mesures |
| `link` : jeton, portées, abonnements, événements | `007-commandes-et-pilotage` | seul fil des outils ; accès distant levé pour les appareils du créateur |
| domaines réservés `debug`, `inspect`, `trace`, `replay` ; module `debug` marque `test` | `001-socle` §3.15 | possédés par le module `debug` |
| famille de réglages `debug.*`, jamais `simulation` | `169-reglages-…` | tous les réglages de ce design |
| crate `t3dd_debug_draw`, nom réservé, couche 1 | `001-socle` §3.15 | créée par ce design |
| catégories `debug.draw.physics_*` | 027 | premières catégories déclarées par un module |
| transports QUIC, WebTransport, WebSocket | 028 (DEC-355) | transport de `link` à distance |
| conditions de réseau, coût, prédiction (`net.*`) | 028 | lus par le profil et la frise ; non refaits ici |
| mode Play en processus enfant | brief de P8, T-EDI-1 | ce design s'y branche par `link` |
| texte et menus de l'interface en jeu | 016 | surimpression `debug_overlay` |

### 2.5 Qui possède quoi

| Sujet | Propriétaire | Ce design |
|-------|--------------|-----------|
| dessin de débogage (macros, tampons, passe) | **365** | possède |
| catégories de dessin d'un domaine | spec du domaine (027, 028, 019, IA) | déclare la forme ; le domaine déclare ses catégories |
| journal visuel par entité | **365** | possède |
| catalogue des vues | **365** | possède ; les modules déclarent |
| inspection vivante du jeu | **365** (abonnements, modification datée) | possède ; l'inspecteur de P3b affiche |
| points d'arrêt sur une valeur, un événement | **365** | possède |
| point d'arrêt dans le code Rust, pas à pas du code | 029 | renvoie |
| enregistrement de partie, capture après coup, retour, reprise, branches | **365** | possède (brief de P8 : « partie enregistrée et rejouée ») |
| photo, resimulation, pistes liées | P1 | réutilise |
| enregistrement du flux réseau pour spectateurs (`server.record.*`) | 028 | autre usage ; aucun doublon : flux d'écarts pour regarder, pas pour reprendre |
| outil de divergence | **365** | possède ; lit les empreintes de P1 |
| conditions simulées, coût réseau, prédiction | 028 | lit seulement |
| flux de mesures, profil, export | **365** (sur `t3dd_profiling`) | possède le flux et le panneau ; P0 possède l'émission |
| durées de la carte par passe | P2, 012 | lit seulement |
| capture de la carte | **365** (commande) | possède la commande ; l'outil est celui de la plateforme |
| lancement du Play | éditeur de P8 | renvoie |
| rapports de plantage | 023 | renvoie |

### 2.6 Les fonctions d'Unreal, une par une

Chaque fonction lue dans `004` a sa place. « Mieux » dit par quel moyen.

| Fonction d'Unreal (notion neutre) | Ici | Mieux par |
|-----------------------------------|-----|-----------|
| surimpression par catégories pour un objet choisi, en réseau | §3.5 vues, §3.7 choix, §3.18.1 surimpression | lecture par commande ; manette et toucher ; données par `link` |
| catégories avec emplacements, états par défaut gardés par nom | §3.5 ; réglages utilisateur | défaut déclaré et visible sans code |
| intervalle de collecte par catégorie | §3.5 (`collect_every_steps`) | réglage déclaré pour toute vue |
| ne payer que ce qu'on regarde | §3.3.2, §3.5 | une lecture atomique éteint ; rien pour le reste |
| dessin dans le monde (segments, boîtes, sphères, cônes, cylindres, capsules, flèches, maillages, texte) | §3.3.1 | volumes en une primitive ; durée en pas ; couleur 32 bits |
| interrupteur global qui vide | `debug.draw.clear`, `debug.draw.enabled` | plus des catégories |
| journal visuel : messages et formes par objet, frise, filtres, volumes de filtre, double clic vers l'objet | §3.4 | axe par pas ; borne ; lecture par commande ; formes de tout pas passé |
| instantané d'état à la création d'une entrée | §3.13 | l'état entier de tout pas, pas seulement un instantané |
| redirection d'un enfant vers son parent | §3.4.2 (`log_owner`) | réglage par type, déclaré |
| relecteur à pistes avec curseur | §3.4, §3.12 | le curseur **rend** l'état, et on peut reprendre |
| trace unique de télémétrie, en direct ou sur fichier ; signets, régions ; jeux de canaux | §3.15 | même axe que les formes ; export Perfetto et navigateur |
| queue en mémoire écrite après coup | §3.11 | toute la partie récente, pas seulement la télémétrie ; active par défaut en développement |
| débogueur de physique : capture complète puis écarts ; deux enregistrements côte à côte | §3.11, §3.14 | photo complète ou par écart de P1 ; deux mondes comparés champ par champ |
| statistiques et affichage de débogage par acteur | §3.5 (vues de champs), §3.15 (compteurs) | lisibles par commande |
| variables et commandes de console | commandes et réglages (P1) ; module `console` (DEC-144) | schéma, types, provenance |
| tricheries | §3.6.4 | commandes datées, annulables, rejouées |
| ralenti, pause, avance d'une image | P1 (`frame.*`) ; §3.12.5 | pas fixe ; ne change pas la simulation ; en sortie « test » |
| jeu en processus de l'éditeur, inspection et modification en direct, garder les changements | §3.6 | processus enfant ; modification datée ; report dans la scène par commande |
| points d'arrêt du script visuel : entrer, passer, sortir, pile | §3.8 (valeur, événement) ; 029 (code) | point d'arrêt sans code ; système fautif retrouvé |
| éjecter le joueur, caméra libre | §3.6.4 (`debug.free_camera.enable`) | commande ; la caméra libre ne touche pas la simulation |
| capture d'image de la carte (outil tiers) | §3.16 | par commande, sur chaque plateforme |
| drapeaux d'affichage (collision, bornes, navigation, volumes) | §3.5 : chaque drapeau est une **vue** du catalogue, déclarée par son domaine (027 collision, 014 bornes, navigation de P6d) ; `debug.view.enable` | une seule liste, coût annoncé, lisible par commande ; aucun drapeau figé en sortie « test » |
| suivi de la mémoire avec piles d'appels, recherche de fuites, mémoire par asset | §3.15.1 ; compteurs par étiquette de P1 | piles échantillonnées et réglables ; même frise que les formes ; arènes effacées d'un coup |
| impression de texte et de valeurs depuis un shader | §3.3.7 | toutes les cartes, sans couche de validation ; filtré au pixel ; lu sans attente |
| lecture continue du passé, avant et arrière, vitesse, caméra qui rejoue | §3.12.6 | sur l'état rendu, pas sur des traces ; caméra libre sans effet sur le jeu |
