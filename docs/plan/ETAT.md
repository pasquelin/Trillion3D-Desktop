# État du projet

> À lire avant toute action. À mettre à jour à la fin de chaque étape, par un seul agent à
> la fois. Dernière mise à jour : 2026-11-27 (lots) ; 2026-11-19 (**P1 : les huit designs sont VALIDÉS par le
> mainteneur (DEC-225), sans attendre leurs bancs (DEC-223, DEC-224) ; le code de P1 démarre
> après la série de mesures de nuit, lancée par l'agent ; la conduite se fait dans Claude Code, et l'agent
> qui conduit lance lui-même la relecture complète** ; **P0 accepté par le mainteneur, porte
> STOP-P0 franchie, DEC-091** ; branche `develop` pour le développement, `main` pour la CI,
> DEC-089 ; en l'absence du mainteneur, pas de question, DEC-090 ; relecture complète de
> chaque livraison, DEC-078 ; agent conducteur autonome, DEC-079 ; performances prioritaires
> dans la relecture, DEC-080 ; `unsafe` seulement si l'on ne peut pas faire autrement, après
> recherche sur le web, DEC-083 ; modèles des sous-agents, DEC-084 ; tout gain compte, plus
> de seuil entre deux options mesurées, DEC-130 ; rien ne traîne sur la machine, DEC-131 ;
> la machine du mainteneur n'est pas une référence, DEC-148).

## Où on en est

**Lots en cours, le 2026-11-26.** **`ordonnanceur-L5` est fusionné** (`0aaef188`) : les commandes `task.*` (graphes, travaux, participants, réglages) et la page `docs/manual/scheduler.md`, après vingt-deux tours de relecture (le vingt-deuxième propre) et la conformité (`ordonnanceur.md` amendement 25 points 1 à 23) ; ses valeurs en dur restantes vont à `levee-tasks` (DEC-236). **`core-LT4` est fusionné** (`c76820fc`) : le contrôle de conformité en Rust (`tools/conformity`, une seule passe, environ 0,2 s au lieu de 12 à 14 s, réglage `dev.conformity.threads`, 267 cas de corpus), après quatre zones, douze tours de relecture (le douzième propre) et deux passages de conformité (`workspace.md` amendement 15 points 1 à 12) ; les cinq fichiers de `.claude/` qui nommaient l'ancien script sont mis à jour avec l'accord du mainteneur (`0615293b`), ainsi que `risques.md` R-29 et `P1-coeur.md` (`2bbc9cf9`). Arrêt du 2026-11-24 sur la limite hebdomadaire d'`opus`, puis
reprise le 2026-11-25 à la demande du mainteneur (« je t'ai pas demandé de t'arrêter ») : les
agents arrêtés ont été repris par un message. **`reglages-L4b` est fusionné** (`a19eee67`) : les commandes `setting.*` et leurs fichiers, après douze tours de relecture et deux passages de conformité (`reglages.md` amendement 18 points 1 à 15 ; bornes des arguments en constantes nommées, demande à `commandes-L10b` : `commandes.md` amendement 31 point 6). **`ecs-L5` est fusionné** (`8977b634`) : écritures différées, lots de création, ressources, événements, après sept tours de relecture et deux passages de conformité (`ecs.md` amendement 23 points 1 à 15 ; le test d'identité entre architectures `l5_architectures` se joue avec `t3dd_math/deterministic`, l'étape `xarch-identity` de `core-LT7` le reprendra ; demandes à `ecs-L8` : déclarer `ecs.entity.max`, poser `WorldSeed` par une commande). **`frame-L2` est fusionné** (`ccdaeefa`) : le conducteur d'images, après quatorze tours de relecture (le quatorzième propre) et deux passages de conformité ; sa logique se prouve en temps simulé, les 9 tests au chrono ne tournent que dans l'étape nommée `frame-realtime` (frame.md amendement 9 point 34) ; trois retouches vont à `frame-L3` (point 35 : deux tests sensibles à la charge, un commentaire, un nombre écrit en dur) ; restent ouverts E6 (attente par futex jamais compilée ici, la CI de fin de chantier la compilera) et E13 (réveil sous Windows jusqu'à 50 ms en retard). **`ecs-L4` est fusionné** (`647f2d12`), après trois
tours de relecture et deux passages de conformité (le second sur un trou du journal qui pouvait
disparaître). **`commandes-L10` est fusionné** (`a20ce17b`) : 366 paires, la table livrée est vraiment le défaut ; ce que sa conformité a laissé va à `commandes-L10b` (amendement 29). **`commandes-L4` est fusionné** (`571c4ef6`) : le serveur MCP, après trois tours de relecture et quatre passages de conformité (amendement 30, points 1 à 12 ; ce qui revient à `commandes-L6` est sur sa ligne). **`scene-L8` est fusionné** (`56d21130`) : la comparaison, après quatre tours de relecture (le quatrième propre) et trois passages de conformité ; la lecture de l'identité par `World::stable_id_of` revient à `scene-L7` (`scene.md` amendement 18 point 10, `ecs.md` amendement 22 point 17). **Règle rappelée : la relecture complète continue jusqu'à un tour sans défaut réel** (`docs/agents/README.md`), pas de plafond de trois tours. Les autres lots :

| Lot | Où il en est | Suite |
|-----|--------------|-------|
| `ecs-L6a`, `ecs-L6b`, `ecs-L6c` | `ecs-L6` coupé en trois (`ecs.md` amendement 24, points 1 à 17) ; `ecs-L6a` relu en zones A, B, C, D1 et D2 (tests et manuel), puis huit tours sur ses corrections (reprise d'un système après un échec, files d'événements, réserve du journal, amendement 24 points 18 à 20) ; neuvième tour propre (`a199115a`) ; conformité finale : un point bloquant (deux nombres en dur dans `t3dd_ecs_macros`) et dix mineurs, corrigés (`37cd77bf` : B1, M1, M2, M6 à M11 ; 23 refus de `dev.hardcoded.check` levés, 135 refus d'avant le lot laissés à `levee-ecs-b`) ; M3 à M5 consignés (`ecs.md` amendement 24 point 21) ; dixième tour (un défaut de performance : `SameBits` d'une `NameKey` relisait le texte ; corrigé par `NameKey::padded_bytes`, `core.md` amendement 24 point 25) ; onzième tour sans défaut grave ni moyen, six retouches faites (`5e3608e6`) ; douzième tour propre ; **`ecs-L6a` fusionné** le 2026-11-26 (`56ba0801`), `tools/check.sh` complet passé sur `develop` après la fusion (les quatorze étapes) ; **`ecs-L6b` fusionné** le 2026-11-27 (`33cd7070`) : les attributs des systèmes (`predicted`, `cosmetic`, `derived`, l'autorité, `touches`, `destroys_with`, les familles, les sous-passes), le filtre des entités prédites, le refus des maths de la plateforme dans un système rejoué, le mode d'autorité comparé à la liaison ; quatre tours de relecture (le quatrième propre), conformité finale « conforme » après sept retouches de texte et de test (`ecs.md` amendement 24 points 23 à 43) ; `tools/check.sh` complet passé sur `develop` après la fusion (les quatorze étapes) ; arbre, branche et dossier de travail effacés | `levee-ecs-b` en écriture depuis le 2026-11-27 (parti de `develop` avec `ecs-L6b` et de la branche de `levee-ecs-a` ; il tient aussi les points 42 (c) et 43 : le graphe compare son mode là où il se lie) ; `ecs-L7` et `frame-L3` attendent `levee-ecs-a` et `levee-frame`, donc la fusion de `levee-settings` ; `ecs-L6c` après `levee-ecs-a` et `levee-ecs-b` |
| levée des valeurs en dur (DEC-236) | amendements committés (`c6ae9ae5` : `reglages.md` 19 points 8 à 30, `core.md` 24, `commandes.md` 32, `ordonnanceur.md` 26, `ecs.md` 25, `frame.md` 11, `scene.md` 19, `workspace.md` 16) ; la façade est coupée, `core-L7a` d'abord (DEC-237, choix du mainteneur) ; la coupe (`core.md` amendement 25, `commandes.md` amendement 33) et les lots `levee-*` sont dans `P1-lots.md` (`edf4ffdd`) ; `core-LT5` a repris sa branche pour la règle précisée (`3b2546b2`, `workspace.md` amendement 16 point 5) : il reste 1 381 refus dans `crates/*/src` ; **huit agents au plus** (DEC-238, « faut avancer plus vite ») ; **état des premiers lots, dans la nuit du 26 au 27 novembre** : `levee-math` (**fusionné** le 2026-11-26, `1aac5be2` : 117 refus levés, dimensions et `draw::BLOCK_WORDS` publiques ; conformité courte, relecture sans défaut de comportement, conformité finale, code machine identique avant et après ; `tools/check.sh` complet passé sur `develop` après la fusion, les quatorze étapes), `levee-base` (**fusionné** le 2026-11-27, `d8620597` : 142 refus levés, unités communes, `Rate::WHOLE_MAX`, `FieldPath::step_bytes`, `DECIMAL_BASE`, l'aide commune des réglages de build `BuildSetting` avec `value_u32()`/`value_usize()` jugées sur la borne haute déclarée, `core.md` amendement 24 points 28 et 29 ; six tours de relecture, les trois derniers propres ; conformité finale ; `tools/check.sh` complet passé sur `develop` après la fusion, les quatorze étapes), `levee-alloc` (**fusionné** le 2026-11-27, `60819596` : 50 refus levés, les unités lisent le socle, une seule lecture de sonde, neuf facteurs de règles devenus des réglages, plus aucune valeur ramenée en silence, `Pool::set_limits` qui refuse au lieu de corriger, `core.md` amendement 24 point 35 ; trois tours de relecture, conformité finale et relecture de ses deux retouches ; `tools/check.sh` complet passé sur `develop` après la fusion, les quatorze étapes), `levee-mcp-utcp` (**fusionné** le 2026-11-27, `8af43b26` : 42 refus levés, les treize réglages `mcp.*` déclarés une fois avec leur vraie prise d'effet, listes bornées, grammaire des noms, `commandes.md` amendement 32 point 33 ; trois tours de relecture, le troisième propre, conformité finale et relecture de ses deux retouches ; `tools/check.sh` complet passé sur `develop` après la fusion, les quatorze étapes), `levee-reflect` (**fusionné** le 2026-11-27, `f94199da` : 67 refus levés, quatre réglages de build des motifs, dont `reflect.pattern.stack_room_bytes` ; la place de pile compte 55 720 octets aux défauts et un test prouve la promesse ; sans aucune optimisation la place ne tient pas, et la promesse vaut pour les profils que le dépôt construit, `ecs.md` amendement 25 point 19 ; **reste à proposer au mainteneur, par questionnaire** : un petit lot qui compile les motifs à la dérivation, ce qui retirerait cette place de pile), `levee-scene` (**fusionné** le 2026-11-27, `edd827a2` : 111 refus levés, les neuf réglages du document déclarés, la fenêtre d'ancêtres en réglage de build, 47 constantes étiquetées, `scene.md` amendement 19 points 1 à 10 ; trois tours de relecture, le troisième propre, conformité finale et relecture de ses trois retouches ; `tools/check.sh` complet passé sur `develop` après la fusion, les quatorze étapes), `levee-settings` (238 refus → 2 copies d'unités ; table des machines en données, une source jugée entière sur la structure qu'elle donnera, `setting.selector.list` complété, constantes `_DEFAULT`, `_RANGE`, `_LENGTH` ; conformité courte corrigée ; relecture en cinq zones en cours). **Lancés le 2026-11-27, après la fusion du socle** : `levee-command` (branche `lot/P1-levee-command`) et `levee-journal-collections-profiling`. **Lancés le même jour sans attendre la fusion de `levee-settings`** (choix de conduite, pour ne pas bloquer le chemin critique : `frame-L3` attend `levee-frame`, qui lit les constantes associées de la dérivation) : `levee-frame` et `levee-ecs-a`, dont la branche part de `develop` puis fusionne `c98c3d06`, le dernier état compilé de `lot/P1-levee-settings` ; la relecture de la dérivation n'a trouvé aucun défaut dans la forme de ces constantes ; ces lots ne touchent aucun fichier des réglages, refusionnent quand `levee-settings` est corrigé, et ne sont fusionnés qu'après lui. **`ecs-L6b` est écrit** (`7da903b3`, 3 400 lignes, contrôles complets passés) : conformité courte en cours, dix points de design à trancher (dont la clé des événements de présentation, que le design ne décrit pas assez). **`levee-settings`, premier tour de relecture en cinq zones** : la dérivation et les commandes sans défaut grave ; le registre, un défaut grave et cinq moyens dans le jugement d'une source, d'où la règle écrite en entier (`reglages.md` amendement 19 points 40 et 41). **Outil** : le contrôle des valeurs en dur est compilé une fois pour tous les lots, dans le dossier de travail de la session (le compiler dans le `target/` d'un lot y laissait d'anciennes pièces du socle). **Suite du 2026-11-27.** `levee-tasks` (parti de `c98c3d06` puis de `72017fc3`, le dernier état de `levee-alloc`) et `levee-project` (parti de `c98c3d06`) sont lancés de la même façon. **`ecs-L6b`, conformité courte : « à reprendre »** sur la règle d'autorité (DEC-136 : un système du serveur qui crée des entités répliquées, ou un système exclusif, tournait encore chez un client) ; ses quatre arrêts étaient justes ; tranché par `ecs.md` amendement 24 points 23 à 32, `core.md` amendement 24 point 30 et `frame.md` amendement 11 point 48 : la clé des événements de présentation va à `ecs-L10`, `row-tracking-default` à `levee-ecs-a`, la règle des deux segments rendue publique à `levee-reflect` ; onze corrections chez l'auteur. **Choix pris sans question (DEC-233), que le mainteneur peut reprendre** : un système exclusif non prédit ne tourne pas dans un monde `Remote` (le plus sûr, sans coût ; l'autre voie, contrôler ses écritures une à une chez le client, reste ouverte par amendement). **`levee-frame` s'est arrêté à mi-chemin** (la déclaration ne compile pas sans `t3dd_reflect` en dépendance normale, et le manifeste n'était pas dans ses fichiers) : tranché par `frame.md` amendement 11 point 49 (le manifeste et les tests de la crate lui sont permis ; les cinq réglages « entier ou `auto` » en forme facultative ; `FrameRing::new` refuse au lieu de relever en silence), lot relancé. **`levee-settings`, premier tour fini sur les cinq zones** : aucun défaut grave hors du jugement d'une source ; aucun des neuf tests que la règle du jugement demande n'existait ; `reglages.md` amendement 19 points 42 et 43 ; une seule liste de corrections chez l'auteur, un commit par zone. `levee-mcp-utcp`, `levee-reflect`, `levee-scene` et `levee-alloc` ont fini leurs passages et attendent leur tour de relecture final (deux places chacun). **Nuit du 2026-11-27, suite.** Écrits et rendus, contrôles complets passés : `levee-command` (`5e8fac96` : 139 refus levés, 124 constantes face au §9.4 toutes justes ; conformité courte « à reprendre » sur des `max(1)` restants et sur `set_lock_attempts` ; `commandes.md` amendement 32 points 23 à 31 ; dix corrections chez l'auteur), `levee-ecs-a` (`a80a7832` : 104 refus levés ; `ecs.md` amendement 25 points 20 à 24 : quatre morceaux passent à `levee-ecs-b`, qui grossit à 900 lignes ; trois corrections chez l'auteur), `levee-frame` (`8be69749` : 46 refus levés, les 19 réglages du conducteur déclarés ; conformité courte en cours), `levee-journal-collections-profiling` (`bcb45279` : 42 refus levés à 1 près). **`ecs-L6b`** : corrections de la conformité faites (`e61a2b28`), relecture complète en trois zones ; la première (le monde) rend quatre défauts moyens, dont deux du design. **Choix pris sans question (DEC-233), que le mainteneur peut reprendre** : (1) chez un client, un système prédit ne reçoit le filtre des entités prédites que sur ses requêtes qui écrivent ; une requête qui lit voit tout le monde, sans quoi un personnage prédit traversait le décor non prédit (`ecs.md` amendement 24 point 34) ; (2) un système cosmétique qui change la structure dit ce qu'il touche, et un système qui le dit n'émet pas d'événement par son rédacteur (point 35) ; (3) ce qu'un système déclare toucher est vérifié aussi dans un monde `remote`, par `ecs-L10` (point 36) ; (4) un enregistrement fixe porte son tampon : la limite commune de 32 mots disparaît, le journal met à zéro 16 mots au lieu de 32 par écriture et par lecture (`core.md` amendement 24 point 32 ; gain raisonné, non mesuré) ; (5) le profileur lit son réglage de build par l'aide du socle, qui n'est sa dépendance qu'avec `instrumentation` (point 33, qui corrige le point 31 : la preuve du coût nul reste telle quelle) ; (6) `ecs.log.retained_ticks` en forme facultative, comme les réglages « entier ou `auto` » de la frame ; profondeur des références au plus 32 ; (7) le facteur de la règle de `history.max_total_bytes` devient le réglage `history.total_memory_permille` ; une seule profondeur des types de commandes ; le pas passé à S2 est le dernier pas joué (`frame-L3`). `core-LT5` a repris le contrôle une seconde fois (`11f4b385`, `workspace.md` amendement 16 point 6). **Précisions écrites en chemin** (DEC-233) : `reglages.md` amendement 19 points 31 à 37 ; `core.md` amendement 24 points 21 à 27 et amendement 25 points 12 et 13 ; `ecs.md` amendement 24 point 22 et amendement 25 points 13 à 16 ; `commandes.md` amendement 32 points 20 à 22 ; `scene.md` amendement 19 points 3 (corrigé) et 8 ; `workspace.md` amendement 16 point 6. **Charge de la machine** : avec huit agents qui compilent, la charge moyenne dépasse 100 et des tests chronométrés de `t3dd_tasks` (`l2_core.rs`, `l2_probe.rs`, limite de 60 s) dépassent leur délai par moments ; ils passent seuls ; les contrôles de fusion se rejouent à charge plus basse. **Choix de conduite (2026-11-26, 23 h)** : la charge moyenne atteint 140, six `tools/check.sh` complets tournent à la fois et prennent plus de trente minutes chacun ; pendant les tours de correction, un auteur ne lance donc plus que les contrôles de ses crates (fmt, clippy, tests) ; le `tools/check.sh` complet reste obligatoire avant toute fusion, rejoué par l'agent qui conduit sur le résultat fusionné ; dit au mainteneur, qui peut revenir dessus. **Choix de conduite** : les lots qui n'attendaient `levee-base` que pour les unités communes partent sans l'attendre ; ils laissent leurs copies d'unités, listées dans leur rapport, et les remplacent dès que `levee-base` est dans `develop` (consigne commune : `brief-levee-commun.md` du scratchpad) **Le 2026-11-27, au matin** : dix lots sont fusionnés : `levee-settings` (sept tours de relecture, conformité finale en deux zones, fusion `075a7428`) et `levee-ecs-a` (fusion `27d740ec`) s'ajoutent aux huit de la nuit ; contrôle complet de `develop` passé après les deux fusions, poussé. `levee-project` (fusion `a401bae9`) et `levee-frame` (fusion `8bab030c`) : fusionnés à leur tour, contrôle complet de `develop` passé après les deux, poussé : **douze lots fusionnés**. `frame-L3` et `ecs-L7`, qui attendaient ces levées, peuvent partir. `levee-command` : cinquième tour propre ; dernier passage (trois tests rendus, une file de paire qui n'existe que s'il y a des actions de jeu) et un défaut plus ancien que le lot tranché (`commandes.md` amendement 32 point 40 : les tables d'une piste se dimensionnent sur la file qu'elle tient, une piste rouverte garde sa file) ; un sixième tour relit ce passage. `levee-tasks` : troisième tour fait : un seul défaut, faible, dans un test, en correction. `levee-ecs-b` : écrit en entier (`ecs.md` amendement 25 point 32), a repris `develop` sans conflit, conformité courte en cours. `reglages-ecriture-directe` : écrit (`reglages.md` amendement 19 points 55 et 56 : une écriture, son essai à blanc et les commandes qui écrivent un fichier du projet ou d'une plateforme n'ont qu'un juge ; une valeur masquée par une source plus forte n'est plus refusée à tort), a repris `develop` sans conflit, conformité courte en cours. `commandes-L4d` : écrit, conformité courte faite et retouchée, relecture complète en deux zones en cours. `base-horloge-hote` : écrit ; la correction n'est pas de trois lignes : l'analyse du web pose une condition de compilation, le code d'hôte de `t3dd_base` porte une attente sous cette condition, jamais une permission, et l'analyse refuse une attente qui n'est plus remplie (`workspace.md` amendement 17) ; conformité courte faite et retouchée, relecture à venir ; d'ici sa fusion, l'étape `web-target` échoue sur `develop` dans `t3dd_base` seulement, ce qui est vérifié après chaque fusion. Ce que ce lot a trouvé pour l'outillage (un avertissement n'arrête pas les compilations vers iOS, Android et le web) part à `levee-tooling`. **Le test `no_wake_is_lost_when_a_task_is_posted_as_the_worker_sleeps`** a fait échouer deux fois de suite le contrôle complet de `develop` sous la charge de huit agents : sa correction entre seule, par le lot `tasks-test-reveil` (`ordonnanceur.md` amendement 26 point 21), en cours. **Choix de conduite** : pendant les tours de correction, un auteur ne rejoue que les contrôles de ses crates ; le contrôle complet est rejoué une fois avant la fusion, puis sur `develop` après elle, avec l'étape `web-target`. **Le 2026-11-27, en fin de matinée** : `tasks-test-reveil` est fusionné (`ce97dd0d`, relecture propre au premier tour, conformité sans écart) : **treize lots de levée fusionnés** ; le contrôle complet de `develop` passe sous la charge, sans étape à rejouer. Les agents ont été coupés une fois par la limite d'usage hebdomadaire du modèle des sous-agents, puis repris par un message, sans rien perdre. `levee-command` : sixième tour propre ; relecture des retouches par la conformité et refusion en cours, puis fusion. `levee-tasks` : quatrième tour en cours (un test, des commentaires). `levee-ecs-b` : conformité courte « à reprendre » pour un défaut (une fenêtre du journal agrandie en marche faisait allouer les pas suivants), corrigé (`ecs.md` amendement 25 point 33) ; relecture complète à venir, en deux zones. `reglages-ecriture-directe` : conformité courte « conforme après retouches » (`reglages.md` amendement 19 point 57 : l'essai à blanc posé dans une passe juge en place, sans copie), en correction. `commandes-L4d` : premier tour de relecture en deux zones : quatre défauts moyens (un réveil du routeur qui pouvait se perdre, des pages refaites sous un verrou, deux tests sensibles à la charge), en correction. `base-horloge-hote` : conformité courte faite et retouchée, relecture à venir. **Lancés** : `frame-L3` (le graphe d'un pas et le lot de service) et `ecs-L7` (le placement et la hiérarchie), que les fusions de `levee-frame` et de `levee-ecs-a` ont débloqués. **Choix du mainteneur (DEC-239)** : tout le cœur d'abord : aucun lot de P1 n'est reporté après le premier éditeur. **Le 2026-11-27, vers midi** : `levee-command` est fusionné (`42ae894b`, six tours de relecture, conformité finale « conforme », contrôle complet passé du premier coup) : **quatorze lots de levée fusionnés** ; contrôle complet de `develop` passé, poussé. `levee-tasks` : quatrième tour propre, `develop` repris sans conflit, conformité finale en deux zones en cours. `levee-ecs-b` : premier tour de relecture en deux zones : un défaut moyen (dans un banc d'essai) et des faibles, tranchés (`ecs.md` amendement 25 point 34), en correction. `commandes-L4d` : second tour : le réveil du routeur ne se perd plus ; un test encore sensible à la charge et cinq défauts faibles, tranchés (`commandes.md` amendement 33 point 13), en correction. `reglages-ecriture-directe` : premier tour de relecture en cours. `base-horloge-hote` : relecture à venir. `frame-L3` et `ecs-L7` : en écriture. **Le 2026-11-27, après-midi** : `frame-L3` est livré en partie sur `lot/P1-frame-L3` (de `fd7db9f6` à `96a291f9`, contrôle complet passé) : le gabarit du pas, le lot de service (S1, S2 par la route, S5, S6), les familles, le crochet d'échange du code, le manuel ; son auteur s'est arrêté sur dix points où le design ne s'écrit pas tel quel (l'état d'une piste dans l'entrée du lot, trois manques de `t3dd_command`, les lectures de frontière en parallèle, la charge typée du paquet de service, neuf réglages lus piste par piste) : un architecte prépare les amendements, que le conducteur écrit. `levee-tasks` : conformité finale « conforme après retouches » dans ses deux zones, tranchée par `ordonnanceur.md` amendement 26 point 22, retouches en cours, puis un tour de relecture complète sur ces retouches. `levee-ecs-b` : corrections du premier tour faites (`9a77f820`), second tour en cours. `reglages-ecriture-directe` : premier tour : deux défauts moyens (l'essai à blanc ne rendait pas toujours le verdict de l'écriture), tranchés par `reglages.md` amendement 19 point 58, en correction. `base-horloge-hote` : relecture complète faite (un test et deux retouches de forme), retouches et reprise de `develop` en cours. `commandes-L4d` : corrections du second tour en cours. `ecs-L7` : en écriture. **Le 2026-11-27, fin d'après-midi** : `ecs-L7` est écrit sur `lot/P1-ecs-L7` (de `1a90443c` à `caacf8af`, contrôle complet passé) : le placement, la table de hiérarchie, la propagation sous ses deux formes, le bit de saut, le lien `spatial.parent`, deux réglages ; son auteur s'est arrêté sur dix points (le premier : la propagation tourne sur un seul cœur) : un second architecte prépare les amendements ; conformités courtes de `frame-L3` et d'`ecs-L7` en cours. `base-horloge-hote` : conformité finale « conforme » sur `5b04737a`, l'étape `web-target` passe sur les douze crates ; contrôle complet en cours avant la fusion. `levee-ecs-b` : second tour **propre** ; dernières retouches (deux tests, deux gardes de frontière, des textes), puis la conformité finale. `reglages-ecriture-directe` : corrections du premier tour faites (`8dfb145a`), second tour à lancer. **Le 2026-11-27, en soirée** : `base-horloge-hote` est fusionné (`cc01f62a` : relecture complète, conformité finale « conforme », contrôle complet et étape `web-target` passés dans l'arbre du lot ; le code fusionné est celui qui a été contrôlé) : **`tools/check.sh web-target` passe à nouveau sur `develop`, sur les douze crates** ; `levee-tooling` n'attend plus que la fusion de `core-LT5`, qui attend elle-même les derniers lots `levee-*` (`levee-tasks`, `levee-ecs-b`). Le commit de fusion de `develop` fait par l'auteur du lot (`5b04737a`) porte le message par défaut de git : noté pour le rapport. `frame-L3` : les dix points d'arrêt sont tranchés par `frame.md` amendement 12 (avec `ecs.md` amendement 26, `commandes.md` amendement 34, `core.md` amendement 25 point 14) : le lot est coupé : `frame-L3` retouche ce qui est livré (en cours), `frame-L3b` écrira la frontière, les naissances et les réglages par piste après deux petits lots neufs, `commandes-L12` et `ecs-L8a` (consignes prêtes). `levee-ecs-b` : retouches du second tour faites ; l'auteur ajoute un lecteur direct du mode d'autorité en attente et reprend `develop`, puis la conformité finale. `commandes-L4d` : troisième tour de relecture en cours. `reglages-ecriture-directe` : second tour en cours. `levee-tasks` : retouches de la conformité finale posées, contrôles de l'auteur en cours. **Le 2026-11-27, tard** : `ecs-L7` : les dix points d'arrêt sont tranchés par `ecs.md` amendement 27 : la propagation du placement tourne sur tous les cœurs, profondeur par profondeur, sur des blocs d'une seule profondeur ; l'auteur reprend sur ses fichiers ; deux lots de suite au plan, `ecs-L7b` (les points d'accroche dans le monde, après `levee-ecs-b`, avant `ecs-L6c`) et `ecs-L7c` (les passes allumées, la page du manuel). `levee-ecs-b` : commit final `58a50172` (`develop` repris), conformité finale en cours, en deux zones. `commandes-L12` : en écriture. `ecs-L8a` : consigne prête, attend une place. `commandes-L4d` : troisième tour : un défaut de performance et des tests, en correction ; ce qui demande `t3dd_command` est inscrit à `commandes-L4e` (`commandes.md` amendement 33 point 14). `reglages-ecriture-directe` : second tour : trois défauts faibles, en correction. **Le 2026-11-27, midi** : `levee-ecs-b` : conformité finale « conforme après retouches » dans ses deux zones ; neuf retouches faites (`6821d46a`), `develop` repris (`e8c1e3b0`) ; la conformité a relu la zone du monde : conforme ; le tour de relecture complète des retouches et la relecture de l'autre zone sont en cours ; puis contrôle complet et fusion. `levee-tasks` : quatorze retouches sur quinze faites ; l'auteur s'est arrêté avec raison sur la combinaison de `task.max_participants` (le conducteur ne prend aucune place de participant) : `ordonnanceur.md` amendement 26 point 22 (g) corrigé, il reprend. `frame-L3` : retouches rendues (`7aa1f5c1`), deux arrêts tranchés (`frame.md` amendement 12 points 70 (b) et (e) : la dépendance à `t3dd_alloc`, le crochet de fin posé par le conducteur), l'auteur les finit ; puis relecture complète en zones. `ecs-L8a` : écrit (`68b74741`), `tools/check.sh` passe ; relecture complète en file. `commandes-L4d` : corrections du troisième tour rendues (`9709ceda`), quatrième tour en file. `reglages-ecriture-directe` : troisième tour : deux défauts faibles, des tests et deux doublons, en correction. `ecs-L7` : l'auteur reprend sur l'amendement 27. `commandes-L12` : écrit, l'auteur finit son contrôle complet. **Le 2026-11-27, après-midi** : **`levee-ecs-b` est fusionné** (`5b2c907b`), le quinzième lot de levée : un monde prend ses réglages `ecs.*` pendant que le jeu tourne, des règles hors plage sont refusées, plus aucun nombre en dur dans le monde ; quatre tours de relecture complète, conformité finale en deux zones et un dernier regard avant la fusion ; `tools/check.sh` et la cible web passent sur `0f06e333`. Reste un lot de levée, `levee-tasks` (retouches de la conformité faites, quatre points en correction, puis un tour de relecture) ; ensuite `core-LT5`, puis `levee-tooling`. Lancé à la suite : `ecs-L7b` (les points d'accroche du placement dans le monde). `frame-L3` : première relecture complète en trois zones, non propre (rien de grave) ; un architecte étudie les points que le design ne tranche pas (le quota d'une famille tenu de façon identique sur toute machine, l'ordre des systèmes à plusieurs passages). `ecs-L7` : conformité courte de la reprise « conforme après retouches » (`ecs.md` amendement 27 point 20), en correction. `commandes-L12` : conformité courte faite, retouches rendues (`b6b7c63b`), relecture complète en file ; un lot neuf au plan, `commandes-L13` (les changements de joueurs datés d'une paire). `ecs-L8a` : relu, un doublon plus ancien à retirer et deux tests à durcir. `commandes-L4d` : cinquième tour en cours. `reglages-ecriture-directe` : quatrième tour en file. **Le 2026-11-27, fin d'après-midi** : `frame-L3` : la première relecture complète (trois zones, aucune propre, rien de grave) est tranchée au design, `frame.md` **amendement 13** (points 73 à 87), avec `ecs.md` amendement 28 et `reglages.md` amendement 20 : un nœud de famille tourne en une seule tâche (le monde dépendait du nombre de cœurs), la règle d'ordre d'une phase (le départage reste l'ordre de déclaration), ce que le nœud 1 prépare une fois, le budget d'une famille en réglage à clé ; l'auteur corrige. **Quatre lots neufs au plan** : `ecs-L12` et `frame-L11` (la fenêtre de rangs, qui rend à un nœud de famille son parallélisme), `reglages-defaut-par-cle`, `essais-communs` (les faits d'essai écrits une fois entre crates). `ecs-L7` : relecture complète en quatre zones ; la zone A (la propagation) a trouvé un défaut grave (un parent sans placement arrête toute la propagation dès le deuxième pas) et un défaut de performance (le compte des nœuds à recalculer surestimé pour un squelette animé) ; les trois autres zones suivent, puis l'auteur corrige tout. `ecs-L8a` : relu, retouches faites, contrôle complet passé ; il reçoit en plus les ressources lues par clé et la version des réglages du monde (amendement 28 points 2 et 3), avant son second tour. `levee-tasks` : cinquième tour, quatre défauts faibles en correction (`ordonnanceur.md` 22 (f) et (g) corrigés : au-delà de la borne, la règle des workers de frame cède aux workers de service retenus). `commandes-L4d` : cinquième tour corrigé (une place rendue ne réveille plus personne quand aucun appel n'attend), sixième tour en file. `reglages-ecriture-directe` : dernier doublon levé (`release_into` pour tout le registre), quatrième tour en file. `commandes-L12` : relecture complète en cours. `ecs-L7b` : en écriture. | relecture complète de chaque lot, puis `levee-command`, `levee-journal-collections-profiling`, `levee-project`, `levee-tasks` (après `levee-alloc`), `levee-frame` (après le point 15 de `levee-settings`), `levee-ecs-a` et `levee-ecs-b` (après `ecs-L6a`) ; puis fusion de `core-LT5`, puis `core-L7a` **2026-11-27 : sept lots de levée fusionnés** (`levee-math`, `levee-base`, `levee-alloc`, `levee-mcp-utcp`, `levee-scene`, `levee-reflect`, `levee-journal-collections-profiling`). `levee-journal-collections-profiling` : fusionné le 2026-11-27, `e40294dc` ; un enregistrement fixe porte son tampon (le journal ne met plus à zéro que 16 mots au lieu de 32 à chaque écriture et à chaque lecture), la règle des anneaux lue des bornes de son réglage, la borne haute du texte d'une zone du profileur ramenée à ce que son client admet (`core.md` amendement 24 point 37 : à la valeur d'avant, un texte de cette longueur arrêtait le processus) ; deux tours de relecture, conformité finale et relecture de ses retouches ; `tools/check.sh` : treize étapes passées au premier passage ; l'étape `test` a échoué sur un test de `t3dd_frame` que le lot ne touche pas (`a_slow_skipping_stage_never_starves_the_master`, passé dans `test-all-features` du même passage : il dépend de la charge de la machine), puis a passé en entier, rejouée seule ; ce test est à rendre sûr par `levee-frame` (`frame.md` amendement 11 point 53 (e)). `levee-reflect` : fusionné le 2026-11-27, `f94199da` ; les réglages de build des motifs lus d'une seule source par les deux crates, la place de pile d'une vérification prouvée par un test (sous Windows : la place plus ce que la plateforme garde, à vérifier par la CI à la porte), `ecs.md` amendement 25 points 9 à 19 et 28 ; quatre tours de relecture, conformité finale et relecture de ses retouches ; `tools/check.sh` : onze étapes passées au premier passage, les trois autres (`test`, `test-all-features`, `conformity`) rejouées et passées après la correction d'une ligne de `core.md` (amendement 24 point 37 citait un nom de fichier C++ du client du profileur, que le contrôle de conformité refuse dans `docs/` : la faute venait de la ligne de design, pas du lot). **Où en sont les autres** : `ecs-L6b`, premier tour de relecture fini sur ses trois zones (aucun défaut grave ; `ecs.md` amendement 24 points 34 à 38), une seule liste de corrections chez l'auteur ; `levee-settings`, premier tour corrigé (le jugement d'une source récrit en un seul code, contrôles complets passés), second tour en trois zones : la zone du registre rend un défaut moyen et sept faibles, tranchés par `reglages.md` amendement 19 point 47 ; `levee-reflect`, troisième tour : deux défauts réels (un test de pile qui pouvait déborder sous Windows, un lien de documentation), en correction, `ecs.md` amendement 25 point 28 ; `levee-scene`, attend son tour final ; `levee-journal-collections-profiling`, conformité courte corrigée (`core.md` amendement 24 point 36 : la règle des anneaux du journal ne sort plus de ses bornes), attend sa relecture ; `levee-command`, `levee-frame`, `levee-project` et `levee-ecs-a`, conformités courtes corrigées (`commandes.md` amendement 32 point 32, `frame.md` amendement 11 point 51, `core.md` amendement 24 point 34, `ecs.md` amendement 25 points 25 à 27), attendent leur relecture complète, diffs écrits ; `levee-tasks`, écrit (226 refus levés), conformité courte « à reprendre » : le refus d'une valeur hors bornes se fait dans le lot (`ordonnanceur.md` amendement 26 points 15 et 16), en correction. **Choix pris sans question (DEC-233), que le mainteneur peut reprendre** : (1) un profil de réglages choisi qui rend faux un ensemble est refusé et l'ancien profil reste, au lieu de faire sortir une ligne du joueur (`reglages.md` amendement 19 point 47 (a)) ; (2) une écriture dont la ligne sort ne répond plus « fait » ; (3) `PROBE_PIECES` et `THREADS_PER_PLACE` de l'ordonnanceur deviennent des réglages (`task.throttle.probe_pieces`, `task.threads.per_place`). **Défaut du moteur trouvé, avec son lot** : sur une machine chargée, quitter le jeu pouvait attendre des dizaines de secondes des fils de service endormis ; l'arrêt ne les attendra plus (`ordonnanceur.md` amendement 26 point 17, lot `tasks-arret`, après `levee-tasks`). **Le 2026-11-27, dans la nuit** : huit lots sont fusionnés (les sept levées `levee-math`, `levee-base`, `levee-alloc`, `levee-mcp-utcp`, `levee-scene`, `levee-reflect`, `levee-journal-collections-profiling`, et `ecs-L6b`). `levee-settings` (celui que cinq autres attendent) : six tours de relecture, le sixième propre ; conformité finale en deux zones : conforme après des retouches mineures, en cours chez l'auteur (`reglages.md` amendement 19 point 55). Son seul écart majeur (une écriture directe est jugée d'avance sur les valeurs en marche : une écriture masquée par une source plus forte, ou juste une fois comptée une valeur en attente, peut être refusée) existait avant le lot, qui n'y touche pas : il part dans le lot **`reglages-ecriture-directe`**, juste après. `levee-command` : quatre tours, le quatrième propre ; la conformité finale trouve un défaut (un relevé d'appels réglé à zéro gardait quand même un appel) et des retouches (`commandes.md` amendement 32 point 38), en correction. `levee-ecs-a` : conforme, attend `levee-settings`. `levee-project` : conforme à une ligne près, en retouche (`core.md` amendement 24 point 41). `levee-frame` : conformité finale faite (des bornes écrites deux fois, `frame.md` amendement 11 point 54), retouches faites, quatrième tour de relecture en cours. `levee-tasks` : corrections du premier tour faites, contrôles complets passés ; trois précisions de design à faire (`ordonnanceur.md` amendement 26 point 20), puis second tour de relecture. `levee-ecs-b` : écrit en partie ; ses arrêts sont tranchés (`ecs.md` amendement 25 point 31 : les règles vivantes d'un monde, `apply_rules` qui peut refuser, un mode d'autorité gardé en attente, un plancher `ecs.archetype.warn_tail_min_bytes` et une seule ligne pour l'avertissement de fragmentation), l'auteur finit. `commandes-L4d` (un hôte qui sert MCP lui-même) : écrit ; ses arrêts sont tranchés (`commandes.md` amendement 33 point 11), l'auteur finit ; par cet hôte, une commande d'attente répond « en cours » tout de suite : la vraie attente est le lot **`commandes-L4e`**. **Risque levé** : le test `no_wake_is_lost_when_a_task_is_posted_as_the_worker_sleeps` de `t3dd_tasks`, resté bloqué 60 s une fois sous forte charge, ne montrait pas un réveil perdu : sa limite portait sur la somme de ses cycles ; l'auteur de `levee-tasks` a relu chaque barrière du protocole et fait 496 passages chargés sans perte (`ordonnanceur.md` amendement 26 point 20 (a)) ; la limite par cycle arrive dans `develop` avec le lot : d'ici là, en cas d'échec de ce test, le rejouer seul. **Autre test sensible à la charge** : `a_slow_skipping_stage_never_starves_the_master` (`t3dd_frame`), corrigé dans `levee-frame`, pas encore fusionné : en cas d'échec de l'étape `test` sur `develop`, la rejouer seule. **Défaut trouvé sur `develop`, avec son lot** : l'étape `web-target` (le moteur compilé et analysé pour le navigateur), que la CI lance mais qui ne tourne pas dans le contrôle par défaut, échoue depuis la fusion de `levee-reflect` : une crate de macros fait compiler `t3dd_base` aussi pour la machine de build, et l'analyse du web jugeait à tort cette compilation ; correction de trois lignes, lot `base-horloge-hote` (`workspace.md` amendement 17) ; l'étape est désormais rejouée sur `develop` après chaque fusion. **Choix de conduite** : les conformités finales de `levee-ecs-a` et de `levee-project` passent avant la fusion de `levee-settings`, pour qu'il ne reste ensuite qu'une refusion et les contrôles. Le défaut d'une écriture directe, déjà dans `develop`, ne retient pas `levee-settings` : il a son lot, avec sa relecture complète, pendant que les cinq lots qui attendaient refusionnent. |

Le test `the_opening_call_cancelled_gets_no_answer_at_the_end` de `t3dd_mcp` est rendu sûr (`92e7a1d3`, reprise de `commandes-L4`) : il attend la lecture de l'annulation (réponse à un `ping`) avant de libérer l'appel ; défaut du test, pas du serveur ; 600 sur 600 sous charge.

Les dossiers `fr-*` sont dans le scratchpad de la session ; ils se perdent si la machine
redémarre : dans ce cas, réécrire les diffs depuis les commits ci-dessus.

**P0 est terminé et accepté : le mainteneur a donné son accord sur le rapport le
2026-11-17 (DEC-091), la porte STOP-P0 est franchie. P1 est lancé.** Étape atteinte de P1
(`docs/plan/P1-coeur.md`, « Déroulé ») : **l'étape 5, le code. Les huit designs portent
`Statut : VALIDÉ` depuis le 2026-11-19 (DEC-225)** : le mainteneur les a validés sans attendre
leurs bancs (DEC-223, qui remplace l'ordre de DEC-107). Chaque point qui attend une mesure porte
« à trancher par la mesure », avec son défaut, son banc et sa règle ; les huit dernières
questions sont tranchées (DEC-224). Présentation : `docs/plan/P1-designs-en-mots-simples.md`. **Aucun design ne porte `Statut : VALIDÉ`.** `scene.md`, que
DEC-125 disait validé le 2026-11-17, repasse devant lui (DEC-219) : l'accord portait sur le
commit `5c8df84`, son bloc « Validation » n'a jamais été rempli, et trois passes
d'amendement l'ont changé depuis ; il sera représenté avec ses nouveaux bancs
(`prep-scene-fusion`, `prep-pistes`). Aucun code de P1 avant qu'un design porte
`Statut : VALIDÉ`. Ce qui continue sans attendre : les bancs préparatoires (`bench/`, hors
des crates), leurs mesures, et les amendements des designs par leurs architectes.

**Conduite.** Elle se fait dans Claude Code. L'agent qui conduit lance lui-même la
relecture complète de chaque livraison, dans l'arbre du lot, puis la conformité (commits
`74d5c95` et `aa8f3ea`, « full review, conformity ») ; DEC-121, qui renvoyait cette
relecture au mainteneur tant que la conduite se faisait dans OpenCode, n'a plus d'objet, et
`docs/plan/REPRISE-P1.md` ne décrit plus la conduite en cours.

Où en est P1, le 2026-11-19 :

| Étape | État |
|-------|------|
| 1. Relire les specs | faites et committées : `core-memoire-conteneurs`, `core-boucle-de-frame`, `core-taches-threads` (topologie et qualité de service de macOS, relues sur la machine), `pilotage-et-automatisation` (profils nommés, couches de configuration, bornes), `modules-et-build`, `reseau`, `monde` ; `core-modele-objet` (versions d'un document, compositions, identités stables, pour `scene.md`). Le brief de P1 est corrigé là où il disait plus que les specs. **Relecture de conformité des sept premières : écarts corrigés et committés**. Elle avait trouvé des passages qui rapportaient des commentaires du source d'Unreal, trois listes de membres traduites une à une, trois affirmations fausses (précision des réels simples, retour de la mémoire au système, vue d'éditeur) et des exigences qui imposaient un mécanisme ; la sous-section sur la topologie de macOS, recontrôlée sur la machine, tenait. Les architectes au travail en ont été prévenus ; quatre phrases du brief sont corrigées. **Relecture de conformité de `core-modele-objet` : écarts corrigés et committés** : commentaires et identifiants traduits retirés, deux affirmations fausses rectifiées (un domaine de version inconnu est fatal pour le descripteur d'un Actor du monde partitionné, et ce descripteur n'est pas un fichier ; la préparation asynchrone de l'état physique est éteinte par défaut), exigences ramenées à des garanties. **Second contrôle de conformité des huit specs : fait, écarts corrigés et committés**. Il avait encore trouvé des phrases reprises de commentaires, et des faits faux ou trop forts : la scène de physique n'est pas décalée en bloc quand l'origine du monde se déplace ; l'ordre des seize sources d'un réglage ; le thread de jeu sur Mac se donne une priorité et sort des classes de qualité de service ; la composition de l'en-tête d'un objet ; la clé des surcharges d'une instance de niveau. Ce qui reste incertain est marqué `[à vérifier]` dans chaque spec, avec ce qui le lèverait, et se remet aux architectes. L'historique local qui portait les versions fautives a été nettoyé avant d'être poussé, à la demande du mainteneur (DEC-104) : les specs n'y paraissent que dans leur état final. |
| 2. Rédiger les designs | **Faite : les sept designs sont écrits, committés et `SOUMIS`**, sans plus aucun brouillon. Amendés depuis le 2026-11-17 : les réponses du mainteneur (DEC-107 à DEC-121) ; première passe (`7f7faa4` : tout est multijoueur par défaut, DEC-136, DEC-137, DEC-147, DEC-168, DEC-169) ; seconde passe (`502b202` : vocabulaire commun du temps, de la couleur et de l'identité dans `t3dd_base`, horloges extérieures, mode image par image, familles de systèmes, tables par plateforme, conflits de fusion gardés) ; troisième passe (`920ae5c` : les études audio, interface, grands mondes, effets, code de jeu, éditeur et export web, DEC-195 à DEC-218) ; les mesures d'`ordonnanceur.md` (`7ccf976`) ; la lecture de chaque règle de banc par DEC-130 (`d1f8ce1`). **Passe de cohérence du 2026-11-19** (quatrième passe) : `fbc4886` (ordonnanceur, frame, ecs : lot de service dans la bande « image », au moins six nœuds exclusifs par pas, qui clôt un pas interrompu, Q-S2 et question 7 sur les vrais chiffres, vol sans seuil de 5 %, rapport des niveaux de cœurs dérivé d'une règle mesurée au démarrage), `2fac2a7` (core, commandes, reglages, scene, workspace : types d'hôte dans `t3dd_base`, plus de cycle de dépendance, domaines de commandes au singulier `setting.*` et `task.*`, sockets de domaine Unix sous Windows avec TCP en repli, `ryu` pour les `f32` de scène), `7875b83` (les trois designs de l'ordonnanceur suivent les domaines au singulier : 328 noms), `11d31d1` (accords entre designs, `P1-lots.md` et `ETAT.md` alignés) ; règles et consignes alignées sur les décisions déjà prises (`36d5a81`, contre-relecture `d776eb5`). **La relecture de conformité de ces amendements est faite** : deux contre-relectures, puis une dernière lecture « prêt » (commits `67ce740`, `40f6081`, `1dfc499`). Trois sujets les traversent : DEC-105 et DEC-148 (rien ne suppose la machine), DEC-142 (aucune fonction absente parce que la machine de mesure ne la porte pas), DEC-130 (tout gain compte). Détail des choix : les designs, §13 |
| 3. Conformité de chaque design | **faite pour les sept** (cinq sous-agents au plus à la fois, DEC-106). Chaque design a été relu par un agent de conformité qui n'en avait rien écrit, rendu « à reprendre », corrigé par son architecte, puis **relu une seconde fois sur ses corrections**. Premières lectures : un nom d'exemple venu d'Unreal et la mémoire permise au processus (`core.md`), des actions sans commande (`commandes.md`, `ecs.md`, `reglages.md`, `scene.md`), des noms repris d'une autre bibliothèque (`ecs.md`), une réallocation dans la fenêtre du test de zéro allocation (`frame.md`), des classes de threads que la bibliothèque n'offre pas sous Linux et Windows (`ordonnanceur.md`), un enregistrement interrompu ni détecté ni testé (`scene.md`). Secondes lectures et suivantes : `core.md` et `reglages.md` prêts ; `commandes.md` §3.4.1 (la copie de secours commune) repris trois fois — dossiers synchronisés avant le premier renommage, réserve dans un dossier de données et non un cache, jamais zéro copie, reprise qui n'exige une copie que pour les fichiers déjà renommés — et confirmé prêt à la quatrième lecture ; le mécanisme des graphes, écrit à trois (`ordonnanceur.md`, `frame.md`, `ecs.md`), repris jusqu'à une seule suite : un graphe est compilé hors de la frame, lié dans le lot de service où ses nœuds prennent leur part du stockage, puis installé ; une piste naît avec ses deux graphes ; un changement de modules attend ses graphes ; tout nœud d'un module absent a un plan nul. Les demandes de bancs préparatoires sont versionnées dans `docs/plan/P1-bancs-preparatoires/`. Ce qui n'a pas été relu après sa dernière retouche est listé dans « En attente du mainteneur » |
| 4. STOP-design | **atteinte le 2026-11-17** : les sept designs portent `SOUMIS`, leur bloc « Validation » est vide. **Le mainteneur a répondu aux 41 questions** (DEC-108 à DEC-116) **et valide chaque design après ses bancs préparatoires** (DEC-107). Aujourd'hui aucun design n'est validé : `scene.md` repasse devant lui avec ses nouveaux bancs (DEC-219). Chaque design lui est représenté avec ses résultats (`bench/resultats/P1/`) quand ses bancs sont mesurés et que son architecte a amendé les `[à mesurer]`. `ecs.md` attend le second tour de `prep-ecs` (DEC-128) ; `core.md` attend les compléments de `prep-memoire` (DEC-129) ; `frame.md`, `commandes.md` et `ordonnanceur.md` attendent leurs remesures (voir « En attente du mainteneur ») |
| Bancs préparatoires | **Les treize bancs écrits sont fusionnés dans `develop` et mesurés** : treize résultats dans `bench/resultats/P1/` (`prep-maths`, `prep-maths-rotation`, `prep-scene-formats` ; `prep-memoire`, `prep-ecs`, `prep-reglages-formats`, `prep-commandes-mcp-liste`, `prep-commandes-compilation` versés par `304f318` ; `prep-commandes-socket`, `prep-commandes-reveil`, `prep-frame-attente` par `838186d`, les deux derniers publiés « pas au repos » (DEC-103) ; `prep-ordonnanceur` et `prep-ordonnanceur-basse-consommation` par `6312072`). **Les cinq lots de correction des bancs sont fusionnés le 2026-11-19**, chacun après sa relecture complète, sa conformité et les contrôles (comptes rendus dans `.claude/worktrees/comptes-rendus/`) :
- `lot/P1-bancs-ecs-memoire-bruit` (`9bface5`) : prep-ecs et prep-memoire sur la règle du bruit commune ;
- `lot/P1-bancs-scene-maths-reglages` (`7a9cf41`) : seuils DEC-130 retirés, règle 3 de la scène selon `b769cd3`, `speedup_of_the_rule` ;
- `lot/P1-bancs-frame-cpu` (`88394dc`) : niveau de CPU lu sur la machine (`bench_runner::machine_cpu`, `CpuLevel` ; les extensions de `native` font foi, l'écart à son nom est ajouté au build), DEC-148 ;
- `lot/P1-bancs-commandes-dec130` (`d3264fc`) : règles (a) et (b) par DEC-130, niveau des quatre bancs de commandes lu sur la machine, `<temp>` dans deux résultats ;
- `lot/P1-ordonnanceur-rapport-niveaux` (`29bf5cf`) : le rapport entre niveaux mesuré par la boucle de la sonde, bloquée sans lui (DEC-142), comparé en `calm` à un étalonnage saturé long.

Puis `lot/P1-bancs-nettoyage-commun` (`b7f9e29`) : la règle du bruit, le pas d'horloge et les contrôles du niveau de CPU écrits une fois dans `bench_runner` ; les règles publiées qui citaient la règle du bruit prennent son texte commun ; le nom d'un programme, jamais son chemin, dans les relevés de charge ; `twice_the_larger_iqr` devient `noise_threshold` dans prep-ordonnanceur. Aucun verdict ni seuil ne change ; seuls des textes publiés changent, chacun dit dans sa fiche.

**Bancs neufs écrits (pas mesurés)** : `prep-reglages-lecture` (`bf7aa95`, T-REG-5), `prep-temps-rationnel` (`6125e64`, `core.md` §3.13 ; le défaut de l'inverse `index_at` qu'il publiait est corrigé dans le design, `6cf53b3`), `prep-pistes` (`002c127`, `scene.md` ; parties GPU et WebAssembly écrites et bloquées) et `prep-commandes-recherche` (`cd6f691`, `commandes.md`). Chacun : trois tours de relecture complète, conformité, puis une relecture ciblée ou une conformité finale (comptes rendus dans `.claude/worktrees/comptes-rendus/`). **Plus aucun nouveau banc avant la validation (DEC-223).**

**Fusionnés, à mesurer à la prochaine nuit** (arbre `mesures-p1` à `b7f9e29`, série `nuit`) : le second tour de `prep-ecs` (DEC-128), les parties A et D de `prep-frame-attente`, la remesure de `prep-commandes-reveil`, la forme A de `prep-commandes-socket`, la seconde passe de `prep-ordonnanceur` (C4, C5, D2nd), puis la commande 6 (`calm`, avec la nouvelle sonde) et les commandes 7 et 8 (bridées, basse consommation). Les deux compléments de `prep-memoire` (`30de245`, DEC-129), quand on voudra. **Pas encore écrits** : les bancs neufs et la plupart des compléments des 22 lignes de `docs/plan/P1-lots.md` §1.8 (`prep-image-par-image`, les neuf bancs de `ecs.md`, `prep-scene-fusion`, `prep-pistes`, `prep-commandes-recherche`, `prep-monde-cle`, `prep-panne-systeme`, `prep-durable-plateforme`…) : leurs fiches sont écrites, aucun dossier ne les porte dans `bench/`. Un seul banc à la fois sur la machine |
| À part | DEC-098 : `tools/check-conformite.sh` traduit en anglais, **fusionné dans `develop`** (commit `2c570ad`). Puis le lot `lot/P1-conformity-script-fixes`, **fusionné dans `develop`** le 2026-11-17 (commit `3bd8267`, dernier commit du lot `869db8a`) : le contrôle environ trois fois plus rapide (mesure de l'auteur, machine occupée), `cfg_attr(…, allow(` vu, filtre de la section 2 ancré, « ok » par section, « lumen » dans un nom de fichier, extensions comptées en toute casse, lints du workspace hérités par chaque manifeste (paquet écrit sous toute forme), masquage des chemins de `measure.sh` pris à la lettre. Trois tours de relecture complète, le troisième sans bloquant ; **les dernières retouches (`869db8a`) n'ont pas été relues par un tour de plus** (204 cas d'essai rejoués, contrôles passés). Conformité : conforme avec remarques ; documents raccordés à la fusion. **Non corrigé** : un `#[expect(…)]` sans `reason` n'est pas refusé (laissé au lot LT). Puis le lot `lot/P1-conformity-quoted-names`, conduit par le mainteneur depuis Claude Code et **fusionné dans `develop`** (commit `c08076b`, parti de `58b3481` ; commits `aa6bfc5`, `3cb7095`, `78d163a`, `8692ebf`, `04eb7b7`) : le contrôle refuse un nom de table ou de clé entre guillemets qui compte (régression de `869db8a`). Trois tours de relecture complète, conformité avec remarques traitées ; **`04eb7b7` n'a pas été relu par un tour de plus** |

Ce que P0 laisse : ses quatre lots et un lot de correction dans `develop` et dans `main`,
CI verte (exécution 44014129258) ; le design `docs/design/workspace.md`, statut
SOUMIS (amendement 1 pour le lot d'outillage LT, en attente du mainteneur) ; le rapport `docs/rapports/RAPPORT-P0.md`, dont le bloc « Validation » reste
à remplir par le mainteneur. Les neuf questions du design de P0 sont tranchées (DEC-092
à DEC-100) ; ce qu'elles laissent à faire est plus bas.

**Le développement se fait sur la branche `develop` depuis le 2026-11-17 (DEC-089).**
`main` est la branche de la CI : elle n'avance qu'à la fin d'un chantier, juste avant la
porte, quand `develop` y est fusionnée et poussée.

P0 se fait en quatre lots, l'un après l'autre (`docs/plan/P0-squelette.md`, « Ordre et
fichiers »). Chaque lot livré passe par la relecture complète (DEC-078), où les
performances sont prioritaires (DEC-080), puis par la conformité et les contrôles.
L'agent qui conduit le chantier le fusionne alors dans `develop`, sans attendre de demande
(DEC-079), puis pousse `develop` (DEC-085, DEC-089). Un lot qui ne dépend pas du code du précédent
démarre pendant sa relecture (DEC-082). Les lots se fusionnent dans l'ordre 1, 2, 4, 3 :
le lot 4 passe avant les mesures (voir « Choix faits en l'absence du mainteneur »). Les designs
de P1 ne démarrent qu'après la validation de P0.

| Lot | Branche | Tâches | État |
|:---:|---------|--------|------|
| 1 | `lot/P0-profilage` | 1, 2, 10 | **fusionné** le 2026-11-17 (commit `f829e93`, dans `main` avant DEC-089 ; `develop` en part), après trois tours de relecture complète, la conformité et les contrôles |
| 2 | `lot/P0-outillage` | 3, 7 | **fusionné** le 2026-11-17 (commit `7c38233`), après trois tours de relecture complète, la conformité et les contrôles |
| 3 | `lot/P0-mesures` | 4, 5, 6, 8, 11 | **fusionné** le 2026-11-17 (commit `f6f4eeb`, dernier commit du lot `a669015`), après trois tours de relecture complète (19, 16, puis 10 corrections ; plafond atteint), la conformité (aucun écart bloquant, six corrections, sept remarques reprises) et les contrôles : 75 séries de mesure et 7 relevés dans `bench/resultats/P0/`, la fiche du banc `bench/temps-de-build/README.md` et sa commande `bench/temps-de-build/measure.sh` |
| 4 | `lot/P0-ci` | 9 | **fusionné** le 2026-11-17 (commit `7962888`), juste après le lot 2, après trois tours de relecture complète, la conformité et les contrôles |
| — | `lot/P0-test-couleur` | correction de la CI | **fusionné** le 2026-11-17 (commit `044d406`) : trois lignes dans un test de `xtask`, l'outil de mesure inchangé ; un tour de relecture complète sans défaut réel, conformité sans écart, contrôles |

Un arbre de travail part du dernier commit de `develop` (DEC-062, DEC-089) : ce qui n'y est pas
committé n'existe pas pour lui. À la fusion du lot 2, la liste des membres du workspace
et `Cargo.lock`, que les lots 1 et 2 modifiaient tous les deux, ont été raccordés
(DEC-082) : l'exemple et `xtask` sont membres, seules les crates du moteur sont membres
par défaut.

### Lot 3 : ce qui est mesuré

C-1, médianes de 5 essais, commit `25c918e`, toolchain 1.99.1, séries lancées par la
commande du banc (`bench/temps-de-build/measure.sh`). Machine de référence sur secteur, en
mode haute performance, **mais pas au repos** : les applications du mainteneur étaient
ouvertes et n'ont pas été fermées ; chaque série est partie sous une charge totale de
400 %, après 10 à 170 s d'attente, et la charge est remontée jusqu'à 756 % autour de
plusieurs séries. Le squelette est vide : ce sont des lignes de base, pas une épreuve.

| Charge | À froid | Incrémental | Sans changement | Fichiers |
|--------|--------:|------------:|----------------:|----------|
| moteur : `cargo build` simple, aucun exécutable lié (ce que C-1 chronomètre) | 0,611 s | **0,110 s** | 0,057 s | `bench/resultats/P0/build-time-moteur-*.json` |
| exemple : `-- --package p0-profilage --features instrumentation`, un exécutable lié | 4,454 s | 0,178 s | 0,030 s | `bench/resultats/P0/build-time-exemple-*.json` |

C-1 est tenu (seuil : 5 s). **Le bruit est fort**, et il est mesuré : entre séries
identiques de la même nuit, les médianes diffèrent jusqu'à 16 % pour le build à froid de
l'exemple, 11 % pour son incrémental, et de 21 à 34 % pour les builds du moteur, tous sous
la seconde. Aucun écart plus petit ne se lit, et aucun choix ne repose sur un tel écart.
Un seul gain du lot dépasse le bruit : les crates des scripts de build compilées sans
optimisation (−29 % sur le build à froid de l'exemple).

Choix sortis des mesures : éditeur de liens d'Apple, rien à configurer (`lld` ne lisait pas le
SDK de macOS 27 en 1.99.1 ; en 1.100.0, un programme d'essai lie, `bench/resultats/P1/lieurs-1.100.txt`, gain à chiffrer en P1 ; ce fichier est un essai, pas une mesure : à retirer selon DEC-131, par le mainteneur) ; pas de Cranelift (nightly, plancher de CPU refusé, gain à froid non
établi, perte en incrémental sur la charge du moteur) ; aucune liaison dynamique activée ;
profil dev inchangé sauf les crates des scripts de build ; toolchain épinglée à 1.99.1 en P0, à 1.100.0 depuis P1 (DEC-118) ;
seul le plancher `apple-m1` activé. Détail, commandes et commits :
`bench/temps-de-build/README.md` et
`docs/design/workspace.md`, §3.5.

### Lots 2 et 4 : ce qui est livré

Lot 2 : la crate d'outillage `xtask`, sans dépendance. `cargo xtask build-time
cold|incremental|no-change` mesure sur une copie du workspace et écrit un résultat
`t3dd.build-time.v1` avec sa provenance (commit, fichiers modifiés et leur empreinte,
machine, toolchain, éditeur de liens, configuration de Cargo, variables d'environnement,
alimentation, état thermique avant et après) ; `cargo xtask crate-graph` refuse une
dépendance vers une couche supérieure, un cycle, une table, une carte et des manifestes
qui ne concordent pas, et tout paquet pris par un chemin hors du workspace. Lot 4 :
`tools/check.sh`, le script unique des contrôles d'un lot, que la CI appelle étape par
étape ; la CI sur macOS, Ubuntu et Windows ; `deny.toml`, liste blanche inchangée.

| Contrôle sur `develop` après les deux fusions (commit `7962888`) | Résultat |
|-------------------------------------------------------------------|----------|
| `tools/check.sh` : format, lints sans et avec toutes les features, tests sans et avec, documentation, conformité, licences, graphe de crates, profil release | toutes les étapes passent, avertissements refusés |
| `cargo test --workspace` | 143 tests, dont 102 de `xtask` ; 147 avec l'instrumentation |
| `tools/check.sh build-time-tool` | les trois mesures tournent de bout en bout sur le vrai workspace, un essai chacune ; aucun de ces chiffres n'est une mesure |
| Dossier personnel dans les résultats | absent des trois résultats |

Limites de la relecture, à connaître :

- Lot 2 : plafond de trois tours atteint. Les dix corrections du troisième tour et les
  neuf de la conformité n'ont pas été relues par un tour de plus ; elles ont passé les
  contrôles ci-dessus.
- Lot 4 : la correction du troisième tour (un commentaire) et les six retouches de la
  conformité n'ont pas été relues par un tour de plus. Rien de son workflow n'a encore
  tourné sur GitHub, ni sous Linux, ni sous Windows : la CI le dira à la fin du chantier.
- Lot 3 : plafond de trois tours atteint. Les dix corrections du troisième tour et celles
  de la conformité (six corrections, sept remarques) n'ont pas été relues par un tour de
  plus ; l'agent qui conduit le chantier en a relu le diff, et elles ont passé les
  contrôles. Les séries publiées sortent de la version `2f6a5f7` de la commande du banc,
  retouchée trois fois depuis sans reprise des séries (voir « Choix faits en l'absence du
  mainteneur »).
- Lot de correction `lot/P0-test-couleur` : un tour, arrêt sur un tour propre.
- 84 cas rares sont notés dans `.claude/full-review-notes.md` (hors dépôt), non corrigés.

Contrôles sur `develop` après la fusion du lot 3 (commit `f6f4eeb`) : `tools/check.sh`
passe en entier ; 143 tests sans l'instrumentation, 147 avec, comme avant le lot, qui
n'ajoute aucun test.

Écrit sur `develop` depuis : la page de manuel de `cargo xtask` et de `tools/check.sh`
(`docs/manual/workspace-tools.md`), demandée par la conformité du lot 2 ; les fichiers de
règles qui listaient les commandes de contrôle une par une renvoient à `tools/check.sh`.

### Lot 1 : ce qui est livré, et ce qui reste à écrire ailleurs

Livré : la crate `t3dd_profiling` (zones CPU, timelines GPU, tracés, marque de fin de
frame, nom de thread ; coût nul sans la feature `instrumentation`, prouvé par
`tests/zero_cost.rs`) et l'exemple `examples/p0-profilage`. Aucun `unsafe`, aucune crate
inscrite dans `tools/frontieres-autorisees.txt`.

| Contrôle après la fusion du lot 1 | Résultat |
|-------------------------------------|----------|
| `cargo fmt --all --check` | passe |
| `cargo clippy --workspace --all-targets`, sans et avec `--features p0-profilage/instrumentation` | passe, aucun avertissement |
| `cargo test --workspace` | passe, 41 tests |
| `cargo test --workspace --features p0-profilage/instrumentation` | passe, 45 tests, dont l'échange initial avec un profileur |
| `tools/check-conformite.sh` | 0 erreur, 0 avertissement ; licences vérifiées à la main par la conformité (50 paquets, tous en liste blanche), puis par `cargo-deny` 0.21.0, installé le 2026-11-17 : le contrôle passe |
| Captures sans fenêtre avec `tracy-capture` 0.14.1 | 19 traces sur 19 complètes (autant de zones « frame » que de frames jouées) : 13 avant les retouches de la conformité, 6 sur le dernier commit du lot |

Limite de la relecture : le plafond de trois tours a été atteint. Les corrections du
troisième tour et les quatre retouches de la conformité n'ont pas été relues par un tour
de plus ; elles ont passé les contrôles et les captures ci-dessus.

Relevé par la conformité du lot 1, et écrit depuis dans `docs/design/workspace.md` (§3.2, §5, §6, §10) :

- le dossier DEC-083 de l'arrêt propre du client Tracy et du verrou des événements GPU,
  avec ses sources ;
- les threads que Tracy crée hors de l'ordonnanceur en build instrumenté ;
- les verrous pris sur le chemin d'une frame en build instrumenté (un par marque de
  frame, quatre par zone GPU), à déclarer comme exception de l'instrumentation ;
- l'option `ondemand` coupée : sans profileur connecté, la mémoire d'un build
  instrumenté croît sans limite ;
- les 200 ms de calibration au démarrage d'un programme instrumenté ;
- une timeline Metal porte l'étiquette Vulkan dans le profileur ;
- la citation de `tracy-client` et de `tracy-client-sys` (C++ et `unsafe` chez eux) ;
- la méthode de capture : l'exemple d'abord, l'outil de capture ensuite.

Demandé au lot 4 (CI), et fait par lui avec `--all-features` : lancer aussi `cargo clippy`
et `cargo test` sur le build instrumenté, sans quoi il n'est jamais compilé ni testé en CI. `cargo-deny` est installé sur la machine (0.21.0).

## Portes

| Porte | État | Ouverte par |
|-------|------|-------------|
| Lancement de P0 | **franchie** le 2026-11-16 | le mainteneur |
| STOP-P0 | **franchie** le 2026-11-17 | le mainteneur, par sa réponse au questionnaire (DEC-091) |
| STOP-design P1 | **franchie** le 2026-11-19 : les huit designs portent `Statut : VALIDÉ` | le mainteneur, par questionnaire (DEC-225) |
| toutes les suivantes | fermées | — |

## Chantiers

Légende : `—` pas commencé · `B` brouillon · `S` soumis · `V` validé · `●` fait.

| # | Chantier | Specs | Références Trillion3D | Designs | Validation designs | Code | Mesures | Rapport | Validation chantier |
|:---:|----------|:---:|:---:|:---:|:---:|:---:|:---:|:---:|:---:|
| P0 | Squelette | B (1) | — | 1, SOUMIS (`workspace.md`, dont l'amendement 1 attend le mainteneur) | sans objet (DEC-013) | les 4 lots fusionnés dans `develop` | C-1 publié (`bench/resultats/P0/`) | déposé (`RAPPORT-P0.md`) | accord du mainteneur le 2026-11-17 (DEC-091) |
| P1 | Cœur | B (11 en entrée, dont 8 relues et corrigées pour P1 : étape 1 faite) | 2 | S (7/7 soumis le 2026-11-17, relus deux fois par la conformité et corrigés, amendés trois fois depuis ; `scene.md` repasse devant le mainteneur, DEC-219) | aucun validé | — | 13 bancs préparatoires mesurés | — | — |
| P2 | Couche GPU et présentation | B (4) ; relecture avant design lancée le 2026-11-27 | — | — (0/4) ; **ouverts pendant la fin de P1 sur décision du mainteneur (DEC-240, neuvième place)** : `gpu.md` d'abord, puis `presentation.md`, `render-graph.md`, `shaders-et-pipelines.md` | — | — (aucun code avant la validation de chaque design ; avant ou après la porte de P1 : à demander au mainteneur à la première porte STOP-design) | — | — | — |
| P3 | Renderer et niveaux de rendu | B (3) | 3 | — (0/4) | — | — | — | — | — |
| P3b | Premier éditeur | B (2), lecture à compléter | 2 | — (0/2) | — | — | — | — | — |
| P3c | Image complète | — (1 à écrire, plus l'étude `etude-rendu.md`) | 2 | — (0/4) | — | — | — | — | — |
| P3d | Personnages (DEC-159) | — (études d'entrée) | 2 | — (0/2) | — | — | — | — | — |
| P4 | Assets | B (2) | 2 | — (0/2) | — | — | — | — | — |
| P5 | Physique | B (1) | — | — (0/1) | — | — | — | — | — |
| P6 | Monde | B (1) | 1 | — (0/1) | — | — | — | — | — |
| P6c | Terrain et végétation (DEC-139) | — (1 à écrire) | 1 | — (0/2) | — | — | — | — | — |
| P6b | Animation, particules, audio, interface des jeux | B (2), plus 1 à écrire (particules) | 3 | — (0/3) | — | — | — | — | — |
| P6d | PNJ, navigation et foules (DEC-170) | — (étude d'entrée) | 4 | — (0/4) | — | — | — | — | — |
| P6e | Séquenceur et film (DEC-182) | — (étude d'entrée) | — | — (0/3) | — | — | — | — | — |
| P7 | Code de jeu et application native | B (1) | 1 | — (0/3) | — | — | — | — | — |
| P8 | Éditeur complet et mode Play | B (1, partagée avec P3b) | 2 | — (0/2) | — | — | — | — | — |
| P8b | Export web | sans objet | 2 | — (0/2) | — | — | — | — | — |
| P9 | Réseau | B (1) | — | — (0/1) | — | — | — | — | — |
| P9b | Serveur de simulation et protocole | étude à écrire | — | — (0/1) | — | — | — | — | — |
| P9c | Production virtuelle et grappes synchronisées (DEC-182) | — (étude d'entrée) | — | — (0/3) | — | — | — | — | — |
| P10 | Rendu avancé | B (4) | 3 | — (0/4) | — | — | — | — | — |
| P11 | Configurateurs, jumeaux numériques et revue (DEC-182) | — (étude d'entrée) | — | — (0/3) | — | — | — | — | — |

Les 27 specs sont au statut BROUILLON : rédigées par des agents lecteurs, passées au
contrôle automatique, **relues trois fois par des agents le 2026-11-16** (deux fois face
au source, une fois en conformité), jamais relues par un humain. Index : `docs/specs/README.md`.

Les 9 études de Trillion3D (`docs/references/`) sont dans le même état. Elles donnent des
notions ; elles ne fixent aucun plafond (DEC-057) et leurs noms n'engagent pas le moteur
(DEC-060).

### Ce que la relecture du 2026-11-16 a établi

| Objet | Contrôlé | Résultat |
|-------|----------|----------|
| Specs d'Unreal | un peu plus de 200 affirmations, dans le source d'Unreal 5.8 : cinq à huit par spec, les défauts graves et les chiffres d'abord | 6 fausses, une quinzaine imprécises : toutes corrigées, avec les défauts et les exigences qui s'appuyaient dessus. Aucun extrait de code ni nom de fichier d'Unreal ; les termes internes relevés sont remplacés par des descriptions neutres. |
| Études de Trillion3D | environ 75 affirmations, dans le source de Trillion3D | 1 fausse, quelques imprécises : corrigées. Exigences reformulées en propositions ; ce qui vient d'Unreal est signalé dans chaque étude ; les limites du web sont devenues des règles de l'export. |
| Stack imposée | résolue en entier hors du workspace : 820 paquets | aucune licence GPL ou LGPL imposée ; trois dépendances tiraient une licence refusée par DEC-061 : `rs-utcp` (écartée), `quinn` (option coupée), `kira` (écartée depuis, DEC-185 : le mélangeur est écrit sur `cpal`) |
| Outillage | compilation, format, lints, tests, conformité, générateurs | tout passe ; les générateurs ne produisent aucun écart |

### Ce que la troisième revue a établi et corrigé

Relecture indépendante de toute la préparation, demandée par le mainteneur le même jour.

| Objet | Contrôlé | Résultat |
|-------|----------|----------|
| Specs d'Unreal | 96 autres affirmations, dans le source d'Unreal 5.8 | 1 fausse (le thread audio est actif par défaut dans un jeu), 9 imprécises, 1 interprétation erronée (Unreal recouvre déjà simulation et rendu), des manques non annoncés : corrigés dans 26 specs, chaque fait revérifié dans le source ; les manques sont annoncés en section 15. Aucun code ni nom interne d'Unreal. |
| Études de Trillion3D | 47 affirmations, dans le source de Trillion3D | aucune valeur fausse ; 1 provenance fausse et 5 imprécisions : corrigées dans les 9 études. Chacune porte maintenant sa date de lecture et sa section « Ce qui vient d'Unreal : ne se reprend pas ». |
| Portes automatiques | essayées sur une copie du dépôt | toutes tiennent ; deux failles corrigées dans `tools/check-conformite.sh` : la porte se contournait par le manifeste d'une crate, et le dossier de build d'un arbre de travail donnait de fausses erreurs |
| Cohérence du plan | 72 décisions, 32 risques, techniques, critères, crates et designs, recoupés par script | aucun identifiant orphelin ; la stack existe aux versions déclarées sur le registre public |
| Décisions du mainteneur | DEC-069 à DEC-072 | Unreal est le minimum : critères C-10 et C-11 ; les techniques les plus récentes ; rien de ce que Trillion3D tient d'Unreal n'entre ; les maths sont communes (`t3dd_math`) |

### Relecture de conformité des revues, et questionnaire

Le mainteneur a demandé de relire les changements avant leur commit. Quatre agents de
conformité ont relu le diff par lot : socle, plan, specs, études.

| Lot | Écarts trouvés | Suite |
|-----|----------------|-------|
| Outillage | le contrôle des fichiers interdits ne voyait plus rien dans un dossier nommé `target` ; la porte se contournait encore par `tools/crates.tsv` ; le code hors de `crates/` échappait au vocabulaire et au contrôle d'`unsafe` | corrigé : seul le dossier de build de la racine est écarté, la liste des crates dispensées de la porte est figée dans le script, tout le code du dépôt est contrôlé ; douze cas de violation essayés sur une copie |
| Specs | deux passages suivaient le code d'Unreal pas à pas, dont un rapportait deux de ses commentaires ; dix écarts majeurs (limites du backend Metal d'Unreal écrites comme limites de la plateforme, exigences qui imposaient un mécanisme, valeurs par défaut sans origine) | corrigé dans 24 specs par deux agents lecteurs, chaque valeur par défaut revérifiée dans le code et dans la configuration |
| Études | trois passages rangeaient parmi ce qui est du mainteneur, ou « se transpose tel quel », ce que l'étude dit repris d'Unreal ; une même origine dite différemment d'une étude à l'autre | corrigé dans les 9 études : chaque élément est rangé dans une de trois classes (établi venir d'Unreal, origine à établir, du mainteneur) |
| Règles et plan | critères C-10 et C-11 mesurés à des chantiers différents selon le document ; une fusion sans le mainteneur dans le déroulé d'un chantier ; des lots de P0 qui partageaient des fichiers ; des faits de plateforme écrits sans réserve | corrigé ; P0 se fait en quatre lots, l'un après l'autre |

Le mainteneur a répondu à huit questions : DEC-073 à DEC-077, et la confirmation de
DEC-069 (le double est une cible) et de DEC-070 (tous les designs).

Ce contrôle a une limite : les corrections ont été vérifiées par des contrôles ciblés,
passage par passage, et par les contrôles automatiques. Elles n'ont pas été relues une
seconde fois en entier par un agent de conformité.

Ce que cette relecture **n'est pas** : une relecture humaine, ni un contrôle exhaustif.
Une affirmation non contrôlée n'est pas une affirmation confirmée. Chaque chantier
commence toujours par relire ses specs.

Lectures à compléter avant leur chantier, listées en section 15 des specs concernées :

| Spec | Ce qui manque | Avant |
|------|---------------|-------|
| `interface-en-jeu.md` | saisie de texte, menus, glisser-déposer, arbres, styles, écritures complexes, accessibilité | les designs de P3b |
| `editeur.md` | panneaux ancrables et leurs points d'accroche, arbre de scène, manipulateurs, vues multiples, raccourcis ; puis éditeurs spécialisés et extensibilité | P3b ; puis P8 |
| `ombres-ciel-et-image.md` | la spec entière | les designs de P3c |
| `animation.md` | cinématique inverse, reciblage, visages : lus en surface | le design de P6b |
| `physique.md` | ce qui est propre à Jolt : formes, capacités, détection continue, couches | le design de P5, dans la documentation de Jolt |
| `assets-registre-et-cook.md` | sortie du cook par type d'asset, navigateur d'assets, surveillance de fichiers sur macOS | les designs de P4 |
| `monde.md` | constructeurs de niveaux de détail lointains | le design de P6 |

Manques trouvés par la troisième revue, annoncés depuis en section 15 des specs :

| Spec ou source | Ce qui manque | Avant |
|----------------|---------------|-------|
| `core-modele-objet.md`, avec les deux specs d'assets | versions d'un document et leur migration, compositions réutilisables, identités stables | le design `scene.md`, en P1 |
| `pilotage-et-automatisation.md` | profils nommés, hiérarchie des fichiers de configuration, bornes et description d'un réglage | le design `reglages.md`, en P1 |
| documentation Apple | niveaux de cœurs performance et efficacité, classes de qualité de service : Unreal ne les utilise pas sur macOS, rien à y lire | le design `ordonnanceur.md`, en P1 |
| `shaders-et-pipelines.md` | spécialisation tardive et ubershaders, nombre de pipelines d'une scène type | les designs de P2 |
| `renderer-shading-et-eclairage.md` | l'éclairage groupé par grille, les contraintes du G-buffer sur GPU à tuiles | le design `eclairage.md`, en P3 |
| `interface-en-jeu.md` | contraintes de mise en page, primitives visuelles, animations d'interface, capture de la souris et curseur pour une vue 3D | les designs de P3b |
| `editeur.md` | création, suppression et parentage d'entités avec leur annulation, dessin de l'éditeur dans la vue 3D, catalogue de l'inspecteur, document de scène, mode sans fenêtre | les designs de P3b |
| `trillion3d-interface.md` | états de survol, d'appui et de focus par composant, icônes, courbes d'animation, captures de référence | les designs de P3b |
| aucune spec | structure physique d'un squelette, mouvement de personnage, données de collision cuites, édition d'un monde plus grand que ce qui est chargé | les designs de P5, P6 et P6b |
| aucune spec | ce qu'est un jeu livré : empaquetage, signature, symboles, démarrage | le design `application-native.md`, en P7 |
| `reseau.md` | poignée de main et vie d'une connexion, appels distants, lien entre pertinence et zones du monde | le design de P9 |
| `physique.md`, `reseau.md` | réplication et prédiction de la physique : aucune des deux specs ne les porte | le design de P5 (resimulation), puis celui de P9 (réplication) |
| `illumination-globale.md` | rééchantillonnage par réservoirs, éclairage à nombreuses lumières, débruitage des reflets : lus en survol | les designs de P10 |
| `trillion3d-export-web.md` | schémas champ par champ du niveau et des fichiers de tables, un exemple complet | le design de P8b |

## Designs

Soixante designs : les trente-sept d'avant, plus deux en P3d, quatre en P6d, trois en P6e, trois en P9c et trois en P11, plus `lumiere-indirecte.md` (P3c), `terrain.md` et `vegetation.md` (P6c), `particules.md` (P6b), `modeles-ia.md` (P8c), `serveurs.md` (P9b) `mecaniques-de-jeu.md` (P7) et `export-web-webgpu.md` (P8b, DEC-215).

| Design | Chantier | Statut | Crates qu'il débloque |
|--------|:---:|:---:|-----------------------|
| `workspace.md` | P0 | S (amendement 1) | `t3dd_profiling` (dispensée de la porte, DEC-013) |
| `core.md` | P1 | S | `t3dd_base`, `t3dd_math`, `t3dd_alloc`, `t3dd_engine` ; demandées par le design : `t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project` |
| `ordonnanceur.md` | P1 | S | `t3dd_topology`, `t3dd_tasks` |
| `ecs.md` | P1 | S | `t3dd_ecs`, `t3dd_ecs_macros`, `t3dd_reflect`, `t3dd_reflect_macros` |
| `scene.md` | P1 | S (repasse devant le mainteneur, DEC-219) | `t3dd_scene` |
| `frame.md` | P1 | S | `t3dd_frame` |
| `commandes.md` | P1 | S | `t3dd_command`, `t3dd_command_macros`, `t3dd_cli`, `t3dd_mcp`, `t3dd_utcp` ; demandée par le design : `t3dd_link` |
| `reglages.md` | P1 | S | `t3dd_settings` ; demandée par le design : `t3dd_settings_macros` (`reglages-L2`) |
| `gpu.md` | P2 | — | `t3dd_gpu`, `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` |
| `render-graph.md` | P2 | — | `t3dd_render_graph` |
| `shaders-et-pipelines.md` | P2 | — | `t3dd_shader` |
| `presentation.md` | P2 | — | `t3dd_platform`, `t3dd_input`, `t3dd_present` |
| `renderer.md` | P3 | — | `t3dd_renderer`, `t3dd_geometry` |
| `eclairage.md` | P3 | — | `t3dd_material`, `t3dd_lighting` |
| `upscaling.md` | P3 | — | `t3dd_upscale` |
| `niveaux-de-rendu.md` | P3 | — | `t3dd_render_levels` |
| `interface-de-jeu.md` | P3b | — | `t3dd_ui` |
| `editeur.md` | P3b | — | `t3dd_editor` |
| `ombres.md` | P3c | — | `t3dd_shadows` |
| `lumiere-indirecte.md` | P3c | — | `t3dd_indirect` (DEC-138) |
| `ciel-et-atmosphere.md` | P3c | — | `t3dd_sky` |
| `image-finale.md` | P3c | — | `t3dd_final_image` |
| `peau-et-yeux.md` | P3d | — | `t3dd_skin` (DEC-159) |
| `cheveux-et-tissu.md` | P3d | — | `t3dd_hair` (DEC-159) |
| `assets.md` | P4 | — | `t3dd_asset`, `t3dd_import`, `t3dd_cook` |
| `io-et-streaming.md` | P4 | — | `t3dd_io`, `t3dd_streaming` |
| `physique.md` | P5 | — | `t3dd_physics` |
| `monde.md` | P6 | — | `t3dd_world` |
| `terrain.md` | P6c | — | `t3dd_terrain` (DEC-139) |
| `vegetation.md` | P6c | — | `t3dd_vegetation` (DEC-139) |
| `animation.md` | P6b | — | `t3dd_animation` |
| `audio.md` | P6b | — | `t3dd_audio` |
| `particules.md` | P6b | — | `t3dd_particles` (DEC-139) |
| `navigation.md` | P6d | — | `t3dd_nav` (DEC-170) |
| `foules-et-detail-ia.md` | P6d | — | `t3dd_crowd` (DEC-170) |
| `decision-et-perception.md` | P6d | — | `t3dd_ai` (DEC-170) |
| `pnj-langage.md` | P6d | — | `t3dd_npc_language` (DEC-170 ; code après P8c) |
| `sequenceur.md` | P6e | — | `t3dd_sequencer` (DEC-182) |
| `rendu-film.md` | P6e | — | `t3dd_film` (DEC-182) |
| `sorties-et-couleur.md` | P6e | — | `t3dd_film_output` (DEC-182) |
| `code-de-jeu.md` | P7 | — | `t3dd_game`, `t3dd_hot_reload`, `t3dd_wasm_host` |
| `application-native.md` | P7 | — | `t3dd_bundle` |
| `mecaniques-de-jeu.md` | P7 | — | une crate par mécanique, à fixer par le design (DEC-205) |
| `editeur-complet.md` | P8 | — | `t3dd_editor_tools` |
| `mode-play.md` | P8 | — | `t3dd_editor_protocol`, `t3dd_player` |
| `export-web.md` | P8b | — | `t3dd_export_web` |
| `export-web-webgpu.md` | P8b | — | `t3dd_export_webgpu` |
| `modeles-ia.md` | P8c | — | à fixer par le design |
| `reseau.md` | P9 | — | `t3dd_net`, `t3dd_replication` |
| `serveurs.md` | P9b | — | à fixer par le design (serveur de simulation, protocole avec Trillion3D Server, DEC-137) |
| `grappes.md` | P9c | — | `t3dd_cluster` (DEC-182) |
| `suivi-et-temps.md` | P9c | — | `t3dd_tracking` (DEC-182) |
| `video-professionnelle.md` | P9c | — | `t3dd_video_io` (DEC-182) |
| `geometrie-virtualisee.md` | P10 | — | `t3dd_virtual_geometry` |
| `ombres-virtuelles.md` | P10 | — | `t3dd_virtual_shadows` |
| `illumination-globale.md` | P10 | — | `t3dd_gi` |
| `texturing-virtuel.md` | P10 | — | `t3dd_virtual_texture` |
| `configurateurs.md` | P11 | — | `t3dd_configurator` (DEC-182) |
| `jumeaux-numeriques.md` | P11 | — | `t3dd_twin` (DEC-182) |
| `revue-et-maquettes.md` | P11 | — | `t3dd_review` (DEC-182) |

Chaque crate a un chantier et un design : le contrôle de conformité refuse tout code
dans une crate dont le design n'est pas validé. Soixante-deux crates, toutes vides (`tools/crates.tsv`). Les designs en demandent vingt-six de plus, qui s'y ajouteront quand leur design sera rédigé ou validé : six demandées par les designs de P1 (`t3dd_collections`, `t3dd_journal`, `t3dd_module`, `t3dd_project`, `t3dd_link`, `t3dd_settings_macros` par `reglages-L2`) et vingt par les chantiers suivants (`t3dd_indirect`, `t3dd_particles`, `t3dd_terrain`, `t3dd_vegetation`, `t3dd_skin`, `t3dd_hair`, `t3dd_nav`, `t3dd_crowd`, `t3dd_ai`, `t3dd_npc_language`, `t3dd_sequencer`, `t3dd_film`, `t3dd_film_output`, `t3dd_export_webgpu`, `t3dd_cluster`, `t3dd_tracking`, `t3dd_video_io`, `t3dd_configurator`, `t3dd_twin`, `t3dd_review`).

## Critères

Un seul critère a un relevé : C-1, sur le squelette vide de P0 (une ligne de base).

| Critère | Dernier relevé | Rapport |
|---------|----------------|---------|
| C-1 build incrémental | 0,110 s (seuil : 5 s), médiane de 5 essais sur le squelette, commit `25c918e` (`bench/resultats/P0/build-time-moteur-incremental.json`) ; bruit de 21 % entre séries identiques | `RAPPORT-P0.md` |
| C-2 zéro allocation par frame | non mesuré | — |
| C-3 zéro compilation de pipeline | non mesuré | — |
| C-4 scaling de l'ordonnanceur | non mesuré | — |
| C-5 scène immobile | non mesuré | — |
| C-6 régularité | non mesuré | — |
| C-7 latence | non mesuré | — |
| C-8 couverture de commande | non mesuré | — |
| C-9 couverture des réglages | non mesuré | — |
| C-10 avance sur Unreal (plancher : plus que lui ; cible : le double) | non mesuré | — |
| C-11 qualité d'image (mesuré en P3c, P6 et P10) | non mesuré | — |
| C-S1 1 M d'instances | non mesuré | — |
| C-S2 chargement du niveau | non mesuré | — |

## Vérifications de la préparation

Relevées le 2026-11-16 sur la machine de référence, après la relecture de conformité.

| Vérification | Résultat |
|--------------|----------|
| `cargo check --workspace --all-targets` | passe (62 crates vides) |
| `cargo fmt --all --check` | passe |
| `cargo clippy --workspace --all-targets`, avertissements refusés | passe |
| `cargo test --workspace` | passe (aucun test : les crates sont vides) |
| `tools/check-conformite.sh` | 0 erreur ; sept contrôles, dont les noms d'Unreal et le code propre ; douze cas de violation essayés sur une copie après durcissement |
| Générateurs | `tools/gen-index-specs.sh` et `tools/gen-carte-crates.sh` relancés : 27 specs, 417 défauts relevés, 62 crates |
| Contrôle des licences (`cargo deny`) | **non exécuté en local** : l'outil n'est pas installé sur la machine. La CI l'a exécuté. Aucune dépendance externe n'est encore utilisée par une crate ; la stack a été résolue à part (table ci-dessus). |
| CI | **exécutée une fois, avec succès**, sur le premier commit (`6f639ff`). Elle repassera sur le commit des revues de préparation, une fois demandé et poussé par le mainteneur. |
| Git | premier commit fait et poussé ; dépôt privé `Trillion3D-Desktop` sur GitHub (DEC-043, DEC-044) |

## En attente du mainteneur

Le 2026-11-19, le mainteneur a pris quatre décisions (DEC-219 à DEC-222). Ce qui suit ne
bloque pas les bancs préparatoires ; ce qui bloque un design ou un lot est dit avec lui.
Toute question nouvelle lui est posée par un questionnaire (DEC-088).

- Remplir le bloc « Validation » de `docs/rapports/RAPPORT-P0.md` : son accord est donné
  et consigné (DEC-091), mais un agent n'écrit pas dans ce bloc.
- Les 27 choix faits en son absence : relus le 2026-11-17, 25 gardés, deux changés (règle
  des features écrite, DEC-117 ; passage à Rust 1.100, DEC-118).
- Quand il le veut : ouvrir `tracy-profiler`, lancer l'exemple
  (`cargo run -p p0-profilage --profile profiling --features instrumentation --
  --wait-for-profiler-ms 20000`), connecter le profileur, et constater que les zones et
  le marqueur de frame s'affichent. La marche à suivre, avec ce qu'on doit voir, est
  dans `docs/manual/profiling.md`.
- **Code de P1, le 2026-11-20 au soir** : `core-L2` (`ac28f96`, `t3dd_math`) et `core-L3`
  (`2273346`, `t3dd_alloc`) sont fusionnés et poussés. Chacun a passé trois tours de
  relecture complète, la conformité et `tools/check.sh`. Amendements faits sans question
  (DEC-233) : `core.md` 6 à 10 et `workspace.md` 6 et 7. Puis `core-LT2` (`7d6bcb3`, bancs
  en Rust : `bench-runner`, mesure du temps de build en séries, un seul jeu de statuts de
  sortie) est fusionné et poussé, après trois tours, la conformité et `tools/check.sh`. Puis
  `core-L4` (`71aa1f7`, `t3dd_collections`), de même, avec `core.md` amendements 11 et 12 et
  `workspace.md` amendement 8. Puis `core-LT2b` (outillage : compilateur C d'Android en CI,
  `bench-runner` portable, pression thermique lue sous Linux et Android), de même, avec
  `workspace.md` amendements 9 à 12. Puis `core-L5` (`0ae89fa`, `t3dd_journal`), de même, avec
  `core.md` amendements 13 et 16 et `frame.md` amendement 1 ; la façade (L7) devra appliquer
  les réglages du journal avant de créer les fils du moteur. Puis `ordonnanceur-L0` (`4051b3f`,
  manifestes de `t3dd_topology` et `t3dd_tasks`), propre dès le premier tour, conformité et
  `tools/check.sh` passés. Règle née de ce lot : DEC-234 (un lot n'écrit dans un manifeste
  que les dépendances que son code emploie ; `ordonnanceur.md` amendement 2, `frame.md`
  amendement 2). Puis `frame-L0` (`003c4be`, `t3dd_frame` déclaré : options et modules), un
  tour, conformité et `tools/check.sh` passés ; `frame.md` amendement 3 donne l'armement du
  réveil au repos à frame-L5. Puis `core-L8` (`414d981`, `t3dd_project` : création d'un projet,
  liste des modules, marque de build, git), après trois tours, la conformité (amendement 17)
  et `tools/check.sh` ; amendements `core.md` 14 (points 1 à 23) et 17. Les corrections du
  tour 3 et de la conformité n'ont pas eu de tour de plus.
  Puis `ecs-L1` (`f92a8ea`, `t3dd_reflect` : la réflexion), après trois tours, la conformité
  (amendement 5) et `tools/check.sh` ; amendements `ecs.md` 2 à 5, `core.md` 15. En cours :
  - état au 2026-11-23, en relecture complète (amendements `ecs.md` 9 à 12, `commandes.md` 5
    et 6, `reglages.md` 4 et 5, `ordonnanceur.md` 5, `core.md` 20) :
    - `ecs-L2` (dérivation `#[derive(Reflect)]`) : **fusionné** après trois tours et la
      conformité (amendements `ecs.md` 9, 13, 14 ; `core.md` 20) ; la seconde passe `ecs-L2b`
      (attributs `untrusted`, `trusted`, `path`, mots des drapeaux du catalogue) part dès la
      fusion de `commandes-L1` ;
    - `ecs-L3` (le monde) : **fusionné** après trois tours et la conformité (amendements
      `ecs.md` 11, 12, 15, 16) ; à `ecs-L6` : prendre le compteur d'emprunt des dispositions une
      fois par nœud (T-ECS-1), non une fois par tâche (amendement 15) ;
    - `web-target` (crates centrales pour le navigateur ; `core.md` amendement 21) : **fusionné**
      après deux tours et la conformité (trois mineurs corrigés) ; à trancher en P8b : avant
      toute source donnée par l'hôte, la date (1970) est marquée `given` comme une vraie date ;
      `tools/check.sh web-target` demande la cible web sur le compilateur épinglé ;
    - `scene-L1` (format et migration) : **fusionné** (`9533ad84`) après trois tours et trois
      passages de conformité (`scene.md` amendements 5 à 9) ; la dernière correction (quelques
      lignes, `rename`) relue par l'agent qui conduit ; `ecs-L2b` écrira les infinis et le lecteur
      de valeurs réutilisable (`ecs.md` amendement 17) ; le test qui relit `inf` dans un composant
      va au premier lot de la scène fusionné après `ecs-L2b` ;
    - `scene-L0` (squelette de `t3dd_scene`) : **fusionné** après un tour propre et la
      conformité (`scene.md` amendements 3 et 4) ; clippy passe avec et sans `engine` (lancé à
      la main) ; `scene-L1` (format et migration) en écriture ; à faire par le prochain lot d'outillage
      (`core-LT`) : une étape de `tools/check.sh` qui construit `t3dd_scene` sans `engine` ;
      `scene-L1` et `scene-L8` ferment derrière `engine` leurs sous-modules qui ont besoin du
      moteur ;
    - `reglages-L1` (`t3dd_settings`) : **fusionné** après trois tours et deux passages de
      conformité (amendements `reglages.md` 3 à 10, `core.md` 22) ; `SettingsRegistry::schema`
      reste à écrire ; `reglages-L2` (macros) : **fusionné** (`cab93966`) après trois
      tours et la conformité (`reglages.md` amendements 11 et 12) ; les tests des refus, ajoutés
      après la conformité, relus par l'agent qui conduit ; `reglages-L3`, `L4`, `commandes-L2` et
      `core-LT3` attendent `commandes-L1` ; `scene-L2` (document,
      identités, index) en écriture ;
    - `frame-L1` (temps et pistes) : **fusionné** après trois tours et la conformité (`frame.md`
      amendements 4 à 6) ; à `frame-L6` : déclarer les réglages et cibles de l'horloge, et le test
      d'une valeur relevée qui attend le rechargement de l'anneau ;
    - `commandes-L1` : **fusionné** (`c521b4bf`) après trois tours et neuf passages de
      conformité ; les points de reprise appartiennent à un processus (`commandes.md` amendements
      14 à 19 : prise unique, récolte qui lit avant de verrouiller et retient, rejeu qui repose
      toutes les lectures, points sans fiche ni copie) ; la dernière correction relue par l'agent
      qui conduit ; à vérifier sous Windows : renommer un fichier tenu garde-t-il son verrou ;
    - `ecs-L2b` (attributs `untrusted`, `trusted`, `path`, infinis gardés depuis une scène, lecteur
      réutilisable sans allocation, `#[reflect(crate = "…")]`) : **fusionné** (`2ca57588`) après
      deux tours et la conformité (`ecs.md` amendement 18) ; la dernière correction (`super` après
      un `self` en tête du chemin) relue par l'agent qui conduit ;
    - `commandes-L2` (macros `#[command_set]`, `#[command_args]`, `#[command_result]`,
      `#[event_topic]` ; les 44 commandes du socle déclarées par la macro, identiques au
      caractère près ; grammaire en `const fn` ; `phase` d'un geste vérifiée ; bornes de la
      réflexion nommées par une constante) : **fusionné** (`aaa2c421`) après trois tours, la
      conformité et la relecture de ses corrections (`commandes.md` amendements 20 à 23,
      `ecs.md` amendement 19) ; `reglages-L4` peut partir ;
    - `reglages-L3` (fichiers de réglages : fichier du joueur, fichiers d'auteur, fusion à trois
      voies, migration, stockage ; `t3dd_command`, `toml_edit`, `zmij` au manifeste, DEC-234) :
      **fusionné** (`a0daeef2`) après trois tours (les corrections du troisième non relues par un
      quatrième), la conformité et ses 12 corrections (`7e6c2c0a`) ; `reglages.md` amendements 13
      à 15 ; `reglages-L4` part ;
    - `commandes-L5` (`t3dd_utcp` : le manuel UTCP, gabarits `http`, `sse` et `cli` par système
      du client, schémas des outils) : **fusionné** (`c0711fae`) après trois tours (les
      corrections du troisième non relues par un quatrième), la conformité et ses corrections
      (`796c1cd0`) ; `commandes.md` amendement 24 points 1 à 16 ; le gabarit Windows est conçu
      sans avoir tourné : l'essai sous Windows sera son premier passage ; à suivre : l'étape
      `command-parity` couvre `t3dd_utcp/manual`, `core-L7` lit les mêmes variables de dossiers
      (`UNIX_/WINDOWS_FOLDER_VARIABLES`), `commandes-L6` tient la sortie ASCII sur la sortie
      standard seule et déclare `utcp.cli.program` et `utcp.cli.inherited_variables` ;
    - `reglages-L4a` (le service des réglages prêté, sa passe par lot de service, le catalogue
      figé, les commandes `setting.*`, le schéma, le manuel `settings.md`) : **fusionné**
      (`c8b9765d`) après trois tours, deux lectures de conformité et une dernière correction
      relue par l'agent qui conduit ; `reglages.md` amendement 16 points 1 à 25 ; un bloquant
      trouvé par la conformité (un contexte retiré dans la passe coupait les changements d'un
      autre) corrigé et prouvé par trois tests ; `reglages-L4b` attend `commandes-L11` ; à
      suivre : le test des fichiers livrés reçoit l'annuaire des modules de son projet avant L6 ;
    - `ordonnanceur-L3` (graphes : compilation, liaison, installation, lancement, nœuds
      exclusifs, jalons et signaux, ports de fin ; une famille de traits d'atomiques ; modèles
      loom sur le code du moteur) : **fusionné** (`719cc167`) après trois tours, trois
      relectures ciblées de la course signal / libération / installation, la conformité et ses
      corrections (`2b0c58f2`, non relues par un tour de plus) ; `ordonnanceur.md` amendements 12
      à 20 ; corrige aussi `l2_probe` sous forte charge ; à surveiller :
      `l2_threads::a_keeper_costs_no_wake_for_a_task` a compté 2 réveils au lieu de 1 une fois,
      sous une charge de 30 à 47, puis 14 passages verts ;
      `l3_no_allocation::every_queue_full_during_a_run_allocates_nothing` a vu 158 octets une
      fois, sous charge, puis 15 passages verts ;
      `t3dd_journal::the_file_of_the_journal_receives_each_record` a échoué une fois, trois
      contrôles complets tournant ensemble, puis 3 passages verts ; `ordonnanceur-L4` part ;
    - `commandes-L11` (état publié et catalogue figé, lectures et essais à blanc à S2,
      commandes préparées, relevé global des appels, réveil du conducteur, échéance de S2) :
      **fusionné** (`f5087db3`) après trois tours, cinq lectures de conformité et une dernière
      correction relue par l'agent qui conduit ; `commandes.md` amendement 25 points 13 à 21 ;
      `reglages-L4b` part ; à suivre : l'export d'un script fusionnera l'anneau global avec
      celui de la piste principale (point 19) ;
    - `ordonnanceur-L4` (voies ordonnées, minuteurs groupés, travaux de commande en pas, gardien
      du temps, travaux de fond qui cèdent à la chaleur) : **fusionné** (`a06b737e`) après trois
      tours (le dernier sans tour de plus), quatre lectures de conformité et une dernière
      correction de commentaires relue par l'agent qui conduit ; `ordonnanceur.md` amendements
      21 à 24 (points 1 à 14) ; deux défauts graves trouvés et prouvés par des modèles loom (une
      file ordonnée bloquée ; une voie arrêtée jamais reprise au repos, par la course d'une
      visite du masque) ; un écart assumé : un modèle lit `waiting` par `fetch_add(0)`, loom ne
      modélisant pas l'ordre total SeqCst (limite écrite de loom 0.7.3) ; `core-L6` attend
      encore `ecs-L6` et `frame-L3` ;
    - `core-LT3` (commandes `dev.*` d'`xtask` par la macro, `cargo xtask catalog|call|help` avec
      `--arg`, `dev.check.run` et son shell déclaré, `dev.target.check` par cible,
      `dev.math_api.check` et `dev.math_usage.measure` sur les listes du mainteneur, mesure du
      temps de build) : **fusionné** (`a62fc81a`) après trois tours, la conformité, ses
      corrections relues par un tour de plus, puis six dernières corrections relues par l'agent
      qui conduit ; `workspace.md` amendement 14 points 1 à 12 ; Windows (Git Bash, lanceur de WSL)
      conçu sans avoir tourné : la CI de la porte sera son premier passage ; deux tests ignorés de
      `dev.target.check` à voir à la CI ;
    - `ordonnanceur-L4` : arrêté avant le code (branchement sur L2 et L3, `JobRunner` vers
      `Registry::step_job` sans cycle, réglages, codes, état d'énergie) ; amendement 21 en écriture ;
      `scene-L3` (compositions : instances, surcharges, inclusions, résolution avec réserve
      des valeurs décodées, détachement « tout ou refus ») : **fusionné** (`71c7b5c4`) après
      trois tours, quatre lectures de conformité et une dernière correction relue par l'agent
      qui conduit ; `scene.md` amendements 15 et 16 (points 1 à 18), `ecs.md` amendement 19
      point 3 (`FrozenTypes::stamp`) ; limite écrite (point 18) : une surcharge de champ se
      réécrit par tout son composant ; DEC-235 : les lots
      de bancs passent après tous les lots du moteur, seuls `ecs-L9` et `frame-L8` avant la porte ;
    - `ordonnanceur-L2` (noyau d'exécution) : **fusionné** (`c11bfd30`) après trois tours et huit
      passages de conformité ; protocole de recherche et de sommeil écrit une fois
      (`ordonnanceur.md` amendements 9 à 11), modèle loom fidèle, un scénario ciblé par mécanisme ;
      la dernière correction (une barrière à l'armement d'une échéance) relue par l'agent qui
      conduit ; `ordonnanceur-L3` (graphe) en écriture, `ordonnanceur-L4` attend `commandes-L1` ;
    - `scene-L2` (document, identités, clés d'ordre, index, retrait et remise sans perte, index
      inverse des références) : **fusionné** (`0553921f`) après trois tours, une conformité, trois
      tours sur ses corrections et une conformité finale (`scene.md` amendements 10 à 13, le 13 en
      24 points ; `ecs.md` amendement 19 point 2) ; `scene-L3` (compositions) en écriture ;
  - `core-L8-fix` : **fusionné** (`614e9d39`) après trois tours et la conformité. Le test
    `a_creation_of_the_same_game_running_is_refused` est rendu déterministe (sous macOS, un
    programme lancé au même instant héritait un moment du fichier verrou fermé sans être
    effacé) ; une faille rare du moteur corrigée (`core.md` amendement 23) : une création
    vérifie que le chemin désigne toujours son fichier verrou et recommence sinon ; un volume
    qui ne verrouille pas envoie la copie à l'écart ; Windows (partage, accès refusé) relu sur
    la doc de std, **pas compilé sur la machine** : la CI Windows de la fin du chantier sera son
    premier passage ;
  - tests de `t3dd_tasks` (`tests/l2_probe.rs`) trop lents sous forte charge : un défaut du
    moteur (le démarrage attendait des workers de service sans cœur), corrigé dans
    `ordonnanceur-L3` (amendement 17), pas encore fusionné ;
  Puis `ordonnanceur-L1` (`dc047a1`, `t3dd_topology` : lecture du processeur), après trois tours,
  la conformité (amendement 4, `core.md` 18) et `tools/check.sh` ; le code Linux, Android et
  Windows n'est pas compilé sur la machine de mesure. Le 2026-11-23, la limite hebdomadaire
  d'`opus` a coupé les agents ; l'agent qui conduit a fini une correction de quatre lignes et le
  règlement d'un conflit, relus ensuite par un agent `opus`. Au lot LT suivant : `bench-runner`
  et `bench/prep-ordonnanceur` prennent `t3dd_base::noise` (règle du bruit, quartiles, `real`).
  Reports écrits : test du code machine des maths à `core-L9` (amendement 7) ; gain du min et
  du max sans NaN sur x86 à la remesure de L9.
  Report de `core-LT2` (`workspace.md` amendement 7, point 4) : la partie « machine » de
  `bench-runner` (verrou dans `/tmp`, date par le programme `date`, pression thermique lue sous
  macOS seulement) : faite par `core-LT2b`, sauf la liste des processus et la charge hors
  macOS (`ps`), reportées à une passe LT suivante par `sysinfo` (`workspace.md` amendement 10).
- **Code de P1, le 2026-11-20** : quatre lots fusionnés et poussés. `core-L0` (`efc21dd`) et
  `core-L0b` (`be3cfe8`) sont les clés des dépendances. `core-LT1` (`c9e3821`) est l'outillage :
  graphe des crates, features de plateforme, `target-check`, profileur à la demande.
  `core-L1` (`7645c7b`) est `t3dd_base`. Chacun a passé trois tours de relecture complète, la
  conformité et `tools/check.sh` ; le test d'horloge entre fils passe aussi en release.
  Amendements validés : `core.md` 4 et 5 (DEC-229, DEC-230), `workspace.md` 3 à 5 (DEC-229,
  DEC-231, DEC-232). En cours :
  - `core-L2` (`t3dd_math`, rebasé pour compiler) ;
  - `core-L3` (`t3dd_alloc`) ;
  - `core-LT2` (bancs en Rust).
  Les étapes `web-target` et `mobile-targets` ne contrôlent rien tant qu'aucune crate ne porte
  `kind = "socle"` ni `web-target = true`. Une étape de tests en release est demandée au lot LT
  suivant.
- **Code de P1, le 2026-11-19 au soir** : la série de nuit tourne (lancée par l'agent à
  20 h 14, arbre `mesures-p1`) ; aucun cargo pendant ce temps. Cinq lots sont écrits sans
  compilation, chacun sur sa branche : `core-L0` (relu, conformité : fusionnable),
  `core-L0b` (relu, conformité : fusionnable ; puis `libm`, `kira` et `joltc-sys` retirés),
  `core-L1` (`t3dd_base`, avec les erreurs de l'amendement 2), `core-L2` (`t3dd_math`, sur
  `libm`), `core-LT1` (contrôle du graphe des crates). Après la série : résolution et
  `cargo deny` dans un projet d'essai, `tools/check.sh`, relecture complète des trois derniers,
  puis fusions dans l'ordre L0, L0b, L1, LT1, L2. Amendements nés des lots : DEC-226, DEC-227.
- **Porte STOP-design de P1 : franchie le 2026-11-19** (DEC-225, les huit designs validés).
  Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure ; une mesure
  qui donne tort au défaut se reporte par amendement. Deux budgets des commandes sont manqués
  aujourd'hui (5 µs pour le réveil, 100 µs pour la latence ; mesures chargées : 11,8 µs et 123 à
  311 µs) : s'ils le restent au calme, ils reviennent au mainteneur avec la mesure.
- **Ce qui attend la mesure de cette nuit** (2026-11-19 ; seuls `prep-commandes-reveil` et
  `prep-ordonnanceur` sont mesurés, commandes 5 à 7 puis la 8 au matin) : la question 7 de
  l'ordonnanceur (la lecture de « quatre pas dans le bruit » contre la règle commune,
  `ordonnanceur.md`), le budget de 5 µs du côté du réveilleur (`prep-commandes-reveil`, fiche
  de `commandes.md`) et la forme de la socket de l'hôte (`prep-commandes-socket`, dont la
  forme A attend sa correction).
- Lectures des architectes à confirmer à la représentation de leur design (report des
  réponses, 2026-11-17) : « ajuster module par module » (DEC-113) = changer la marque d'un
  module dans le projet, et non une option par préparation (`core.md` §3.2,
  `commandes.md` §3.2.3) ; la marque à trois valeurs `all`, `test`, `development`, conçue
  pour servir DEC-113 ; le stockage de l'ECS : un tour d'amélioration de notre rangement,
  puis `hecs` pris s'il reste plus rapide au-delà du bruit sur une opération courante, sans
  seuil de 10 % ni de 25 % (DEC-128 lue avec DEC-130, qui amende DEC-114), notre stockage
  gardé sinon (`ecs.md` §10) ; le contrôle des valeurs en dur bloquant dès son
  entrée, sans période d'avertissement (`reglages.md` §3.15) ; le nom du module de lumière
  indirecte laissé à `illumination-globale.md`, et un projet créé avant P10 qui ne l'a pas
  (`core.md` §3.2) ; les fondus de l'interpolation laissés en pas, donc deux fois plus courts
  à 120 (`frame.md`) ; la durée de rattrapage de 67 ms, reprise de Trillion3D, d'origine non
  établie (`frame.md` §9).
- **Mode basse consommation** : pendant la partie E de `prep-ordonnanceur`, il le bascule
  lui-même quand l'agent le lui demande.
- Tout est relu : les amendements de la passe de cohérence du 2026-11-19 (`fbc4886`,
  `2fac2a7`, `7875b83`, `11d31d1`, puis `67ce740`, `40f6081`, `1dfc499` après deux
  contre-relectures) ont reçu une dernière lecture « prêt ». La lecture de conformité courte qui suivait le report des réponses du
  mainteneur a été faite (`154fa75`) : les retouches plus anciennes sont relues.
- Points ouverts, écrits, à régler dans les lots : le lot L0 de `core.md` remplace, et ne
  redéclare pas, les clés que le `Cargo.toml` racine porte déjà (`serde`, `clap`, `rmcp`,
  options contraires au §10 de `commandes.md`), et retire `schemars`
  (tranché : hors du moteur, voir plus haut) ; `commandes.md` n'offre pas encore de quoi réserver la table
  d'attente d'une piste (repli écrit dans `frame.md` §13) ; `examples/p1-simulation` appartient à `core-L7`, qui crée vides les fichiers des autres lots
  (`docs/plan/P1-lots.md`) ; le vidage des modules au
  nœud S5 se fait dans un nœud exclusif.
- Choix faits par l'agent qui conduit pendant l'accord des designs, à relire à la porte :
  une seule copie de secours, au socle (`commandes.md` §3.4.1), que les réglages et la
  scène emploient ; `scene.changes.clear` est la seule commande `destroy` de P1, sous
  confirmation, et `history.clear` se récupère ; aucune commande de P1 ne déplace ni ne
  renomme les fichiers d'un document (renvoyé à P4 avec la suppression) ; un seul lecteur
  de valeurs par la réflexion ; `xtask/**` et `tools/check.sh` à un seul lot d'outillage ;
  les noms repris d'une autre bibliothèque ou trop proches d'Unreal remplacés par les
  nôtres (table au §13 d'`ecs.md`) ; le graphe de service d'une piste installé par le
  conducteur entre deux lots ; les essais compilés des architectes cités comme essais,
  jamais comme mesures. Choix d'architectes consignés au §13 de leur design : angles en
  degrés et unité déclarée par champ pour les arguments de commande ; toute écriture de
  fichier garde la version précédente.
- À la porte de chaque chantier : relire les crates-frontière que l'agent a inscrites
  (DEC-086) ; le rapport les cite, avec leur dossier. Aucune pour l'instant.
- Plus tard : la mesure d'écart et la mesure de stabilité de l'image (O-18), à la porte
  de `image-finale.md` ; la référence, le rendu hors temps réel d'Unreal, s'essaie en P2.
- Dans Trillion3D : terminer la correction et le renommage de ce qu'il tient d'Unreal,
  puis le signaler pour que les études soient remises à jour (T3D-11).
- À retirer par le mainteneur (DEC-131) : `bench/resultats/P1/lieurs-1.100.txt`, un essai de
  liaison avec Rust 1.100.0, pas une mesure.
- Le dossier de build de 456 Mo (`bench/prep-commandes-mcp-liste/timed/target/`), entré dans
  l'historique poussé de `develop` par la fusion `4979a19` (commit `a4bdae5`, retiré par
  `ba26104`), reste dans l'historique : le dépôt est privé, on ne réécrit pas un historique
  poussé (DEC-220).

Ce que les décisions des 2026-11-17 et 2026-11-18 laissent à faire, sans attendre le mainteneur :

| Décision | À faire | Où |
|----------|---------|----|
| DEC-098 | traduire `tools/check-conformite.sh` en anglais, dans un commit qui ne fait que cela, relu comme une livraison de code | **fait**, fusionné le 2026-11-17 (commit `2c570ad` ; deux commits : la traduction, puis les retouches de la relecture complète) |
| DEC-094, DEC-100 | le contrôle « pas de script de build » dans `crate-graph` ; la commande du banc portée en Rust | lot d'outillage de P1, après amendement de `docs/design/workspace.md` |
| lot `P1-prep-maths` | l'étape `bench` de `tools/check.sh`, écrite en avance, revient au lot LT ; `bench/shared` (`bench-runner` : état de la machine, verrou, attente du calme, conditions, masquage) recouvre le portage de `measure.sh` en Rust (DEC-100) : LT s'appuie sur lui ou l'absorbe ; `bench_projects` entre dans ce portage | lot d'outillage LT de `core.md` |
| DEC-097 | remesurer la version expérimentale du compilateur avec du vrai code | rapport de P1 |
| lot `P1-conformity-script-fixes` | reportés au contrôle de conformité : un `Cargo.toml` ou un `.cargo/config` dont le nom ne diffère que par la casse ; `lumens_gi` et ses voisins ; `include!` et `#[path]` vers un fichier non `.rs` ; les liens symboliques non lus ; le nom d'une crate (`name = "…"`, `tools/crates.tsv`) jamais passé au contrôle des noms ; les étapes de shader `mesh` et `task` ; la liste des langages généraux (`py`, `js`…) ; le contrôle des chemins locaux ; le nom de composant venu d'Unreal trouvé dans `core.md`, à ajouter à la liste du script. Puis, de sa conformité : refuser un `#[expect(…)]` sans `reason` (règle de `07-conventions-rust.md`), ou activer le lint `clippy::allow_attributes_without_reason` ; accepter `lints = { workspace = true }` et `lints.workspace = true` à la racine d'un manifeste ; étendre la liste des langages refusés aux langages de script courants, ou renommer le contrôle ; corriger le commentaire du statut 5 de `measure.sh` ; un seul jeu de statuts de sortie au portage en Rust. Puis, du lot `P1-conformity-quoted-names` : un workspace déclaré seulement par `[workspace.lints]` ou par une clé `workspace…` à la racine ; un en-tête écrit dans un texte sur plusieurs lignes ; une marque d'ordre des octets (BOM) en tête de manifeste. `tools/check-conformite.sh` (hors de sa section « Licences ») entre dans les fichiers du lot LT, dans `core.md` §14. Des bancs de P1 : les listes de variables qui changent un build, recopiées de `prep-maths` dans chaque banc avec un test d'égalité, à mettre en commun dans `bench/shared` ; le contrôle refuse le suffixe `_unchecked` même sur une fonction sûre d'une bibliothèque (`toml_parser::Raw::new_unchecked`), et prend le type `&'static mut` pour un `static mut` (contourné par un alias dans `prep-ecs`), à trancher. Du lot `P1-toolchain-1-100` : exiger `[lints.cargo] unused_dependencies = "deny"` dans les manifestes des bancs hors du workspace ; contrôler que chaque entrée de `[workspace.dependencies]` est citée par un design (le lint `unused_workspace_dependencies` est coupé) | lot d'outillage LT de `core.md` |
| DEC-117, DEC-108 | le contrôle « une feature compile partout, sauf celle marquée propre à une plateforme » ; le contrôle des valeurs en dur, bloquant (`reglages.md` Q5) | lot d'outillage LT |
| DEC-118 | Rust 1.100 : **fait**, lot fusionné (`51d4770`) ; l'outil de mesure n'a rien eu à changer ; reste : les chiffres de C-1 refaits | jamais pendant une mesure |
| DEC-122 (remplace DEC-109) | rien n'est versé de la bibliothèque de maths de Trillion3D ; ses méthodes qui gagnent hors du bruit sont réécrites dans `t3dd_math` ; l'égalité au bit près avec le web passe à l'export | `core.md` §3.11 ; `export-web.md` (P8b) |
| DEC-110, DEC-113, DEC-116 | exigences pour les designs à venir : la fenêtre des modules (`editeur.md`, P3b) ; les sorties « test » et « production » (`application-native.md`, P7) ; la cadence adaptée au web (`export-web.md`, P8b) | briefs de P3b, P7, P8b, à l'ouverture de leur chantier |
| DEC-105 | chaque design de P1 dit ce que ses règles donnent sur une très petite et une très grosse machine ; aucun défaut dépendant du matériel n'est un nombre mesuré ici ; `reglages.md` propose le moyen de le faire tenir par la macro et par C-9 | secondes et troisièmes passes des designs de P1 faites ; à vérifier par la conformité de leurs amendements, en cours |
| DEC-095, DEC-096 | chemins de sources du build livré ; sélection du niveau de CPU au lancement | design `application-native.md`, en P7 |
| DEC-128 (lue avec DEC-130, qui amende DEC-114) | mesurer le second tour de `prep-ecs` (`cf32d12`), à un moment calme si possible ; `hecs` est pris sans revenir au mainteneur s'il est plus rapide au-delà du bruit sur une opération courante, sauf si une combinaison garde les gains des deux ; la taille des paquets, l'écriture suivie, la forme des marques et la forme B des vérifications se remesurent au même tour | `ecs.md` §10 et §13 ; `docs/plan/P1-bancs-preparatoires/ecs.md` |
| DEC-129 | mesurer les deux compléments de `prep-memoire` (`30de245` : mimalloc 2 contre 3 au calme, délai de purge à zéro puis « coup de pouce ») ; corriger les retards de notre pool « à plat » face à `slotmap` (lecture de gros objets, numéro périmé) et les comparer par un banc, lu avec DEC-130 | `core.md` §6.7 ; `docs/plan/P1-bancs-preparatoires/core.md` |
| DEC-130 | toutes les règles de bancs se lisent sans seuil relatif : l'option plus rapide au-delà du bruit de DEC-103 l'emporte, l'écart dans le bruit garde l'option en place et se remesure ; quand chaque option gagne sur un point, on les combine. Fait pour les designs et les fiches (`d1f8ce1`) et pour `prep-ordonnanceur` (`74d5c95`) ; `prep-ecs`, `prep-frame-attente` (A et D) et `prep-commandes-socket` (forme A) attendent leurs corrections : seuils retirés, règle de bruit commune, niveau de CPU lu sur la machine | fiches de `docs/plan/P1-bancs-preparatoires/` ; `bench/shared` (règle de bruit commune, `aa8f3ea`) |
| DEC-142 | chaque technique qui dépend du matériel a tous ses chemins écrits, choisis au démarrage d'après les capacités lues (jamais d'après un nom de machine), compilés et validés à chaque contrôle ; une fonction que le matériel ne porte pas est bloquée et visible, jamais retirée | chaque design et chaque lot de P1, puis tous les chantiers ; à vérifier par la conformité |
| DEC-148 | aucune plateforme n'est le cas général : la machine de mesure du moment ne sert qu'à mesurer, tout se lit sur le matériel au démarrage ; les trois backends graphiques s'implémentent en P2, Vulkan et D3D12 vérifiés en CI par des pilotes logiciels, l'interface des consoles écrite en P2 | chaque design (une colonne par plateforme) ; `gpu.md`, en P2 |

## Choix faits en l'absence du mainteneur

À relire par lui (DEC-090). Chacun dit d'où vient la réponse.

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
| 2026-11-17 | Le lot 4 possède, en plus de `ci.yml` et `deny.toml`, `tools/check.sh` et la section « Licences » de `tools/check-conformite.sh`. | Mêmes raisons ; le brief ne donnait que les deux premiers fichiers. |
| 2026-11-17 | Le lot 4 (CI) se fusionne juste après le lot 2, avant les mesures du lot 3, et non à son rang. | `bench/README.md` : une mesure se fait seule sur la machine, donc tout ce qui compile passe avant. Les fichiers des lots 3 et 4 ne se croisent pas, et le lot 3 reçoit ainsi le script de contrôles unique. |
| 2026-11-17 | L'outil de mesure du temps de build tourne de bout en bout par une étape de `tools/check.sh` lancée seulement quand on la nomme (`build-time-tool`), que la CI appelle ; ses résultats s'appellent `<mesure>.not-a-measure.json` et la CI les garde 7 jours. | Relecture de conformité du lot 4 : ce que la CI refuse doit pouvoir être refusé avant la fusion d'un lot (DEC-089) ; `08-machine-de-reference.md` : rien de ce que la CI chronomètre n'est une mesure. |
| 2026-11-17 | La règle « une feature Cargo compile sur les trois systèmes » n'est pas écrite : c'est une règle nouvelle, laissée au mainteneur. La CI et `tools/check.sh` construisent avec `--all-features` parce que la seule feature d'aujourd'hui, `instrumentation`, le permet ; le script dit quoi changer le jour où une feature sera liée à une plateforme. | `04-stack-imposee.md` isole les SDK propriétaires « derrière une option de compilation », sans dire laquelle. |
| 2026-11-17 | `cargo xtask crate-graph` refuse tout paquet pris par un chemin hors du workspace : une dépendance déclarée par un membre, mais aussi un `[patch]` ou un `[replace]`, lus dans `Cargo.lock`. | DEC-061 et DEC-077. Vérifié sur un workspace d'essai avec `cargo-deny` 0.21.0 : son contrôle des sources ne regarde pas une dépendance par chemin, et son contrôle des licences saute une crate `publish = false` où qu'elle vive. |
| 2026-11-17 | Un résultat de mesure enregistre en plus l'empreinte de chaque fichier modifié, l'état thermique avant et après, l'éditeur de liens et le compilateur C. Le dossier personnel n'y paraît jamais (`<home>`). | `05-criteres-chiffres.md`, « Conditions », et « ne jamais publier un chiffre non reproductible » ; relecture de conformité du lot 2. |
| 2026-11-17 | Le lot 3 possède, en plus des fichiers du brief, la fiche du banc `bench/temps-de-build/README.md` et la commande du banc `bench/temps-de-build/measure.sh`, et traduit en anglais les commentaires français des trois fichiers de configuration. | `bench/README.md` : un banc a sa fiche ; `07-conventions-rust.md` : commentaires en anglais. |
| 2026-11-17 | Pour chiffrer ce que la version expérimentale ferait gagner (tâche 6), le lot 3 installe une nightly datée par rustup, hors de `rust-toolchain.toml`. | Brief P0, tâche 6 ; DEC-045 : le canal reste stable, le mainteneur décide sur les chiffres. |
| 2026-11-17 | La liaison dynamique des crates du moteur n'est mesurée que dans ce que le squelette permet : aucune crate du moteur n'a encore de code à lier. Le lot 3 décrit le mécanisme et la commande à relancer en P1. | Brief P0, tâche 4 : « chaque choix porte son chiffre » ; un chiffre sur des crates vides ne dirait rien. Pratique des autres moteurs : liaison statique par défaut, liaison dynamique en option de développement. |
| 2026-11-17 | Deux charges de mesure : « moteur » (`cargo build` simple, ce que C-1 chronomètre, sans édition de liens) et « exemple » (l'exemple instrumenté, seul exécutable du dépôt qui lie du code). En incrémental, la crate modifiée de la charge « exemple » est l'exemple lui-même. | `05-criteres-chiffres.md`, C-1 ; un éditeur de liens ou un backend ne se compare que là où quelque chose se lie. |
| 2026-11-17 | Les crates `cc`, `shlex` et `find-msvc-tools`, qui ne servent qu'aux scripts de build, passent à `opt-level = 0` en dev. C'est le seul changement de valeur du lot 3. | Mesure : −29 % sur le build à froid de l'exemple (`bench/resultats/P0/variantes/exemple-cold-cc-o0.json` contre `exemple-cold-temoin-2.json`). |
| 2026-11-17 | Éditeur de liens d'Apple par défaut ; pas de Cranelift ; aucune liaison dynamique activée ; `debug = "line-tables-only"` gardé. | Mesures du lot 3 (`bench/temps-de-build/README.md`) : `lld` ne lit pas le SDK de macOS 27 ; Cranelift demande la nightly (DEC-045), refuse le plancher `apple-m1` et ne gagne rien en incrémental ; les autres écarts sont dans le bruit. Pratique des autres moteurs en Rust sous macOS : éditeur de liens du système. |
| 2026-11-17 | Le mécanisme de sélection du niveau de CPU au lancement n'est pas livré en P0 : seul le plancher `apple-m1` est activé, et la recette d'un build au niveau de la machine est écrite. Recommandation du lot 3, à trancher en P7 : sur Apple, un seul exécutable au plancher et des noyaux choisis à l'exécution ; sur x86-64, un exécutable par niveau et un lanceur. | Brief P0, tâche 5 : « décrire le mécanisme de sélection ». Vérifié sur la machine : la détection à l'exécution répond juste sous macOS. C'est un écart à T-BUILD-2, déclaré dans le design. |
| 2026-11-17 | **Remplacé par DEC-118 (1.100.0).** La toolchain est épinglée à 1.99.1, la version de la machine de référence, et non à la stable du jour (1.100.0, sortie le 2026-11-12). | Brief P0, tâche 6. Cargo 1.100 change la disposition de son dossier de build, et les tests de l'outil de mesure n'ont tourné qu'avec 1.99 ; l'épinglage avance quand ils passent avec la nouvelle disposition, et les chiffres se refont alors. |
| 2026-11-17 | Pas de cache de build partagé entre arbres de travail pour l'instant. | Mesure du lot 3 : le premier build d'un arbre neuf coûte moins d'une seconde pour le moteur, quatre pour l'exemple. La question se repose en P1 et se tranche avant P2, à l'arrivée des grosses dépendances. |
| 2026-11-17 | Le verrou « un seul banc à la fois sur la machine » est tenu par la commande du banc (`bench/temps-de-build/measure.sh`), qui refuse aussi de partir quand un compilateur ou une mesure tourne, attend une machine calme et relève les conditions. Ses seuils sont des réglages : charge totale 400 %, attente 600 s. L'outil `cargo xtask build-time`, lancé directement, ne tient que le verrou de son dossier de build. | `bench/README.md` : un seul banc à la fois ; relecture complète du lot 3. La limite de 400 % est un raisonnement (quatre cœurs sur douze), pas une mesure. |
| 2026-11-17 | Les séries publiées ont été reprises après la correction du script du banc au second tour de relecture, qui changeait la règle d'attente : elles sortent de sa version `2f6a5f7`, lancée sur le commit `25c918e`. Elles n'ont **pas** été reprises après les trois retouches suivantes du script : le nettoyage du troisième tour (`e5d4741`), le verrou pour toute la machine, le refus quand l'outil de mesure tourne et la lecture des réglages (`46754db`), puis l'en-tête seul (`b9888dc`). Les variantes, qui portent les choix du lot, sortent elles des premières versions du protocole (sans attente, puis attente sur le seul processus le plus occupé) et n'ont pas été reprises non plus. | `docs/agents/mesures.md` : « un chiffre sorti d'un banc corrigé depuis ne se publie pas ». Deux comparaisons avec un faux `cargo`, pour une série lancée seule avec les réglages par défaut : le relecteur du troisième tour entre la version `2f6a5f7` et le nettoyage ; l'implémenteur entre la version `2f6a5f7` et la version finale, sur les trois mesures (statut, sorties, relevé, journal, commande reçue par `cargo`) : aucune différence. Aucune des 75 séries n'en chevauche une autre. Limites : la boucle d'attente n'a pas été comparée sous une charge au-dessus de la limite, et les scripts de comparaison ne sont pas versionnés. Pour les variantes : l'outil qui chronomètre n'a pas changé, et chaque variante a tourné à côté de son témoin. La règle prise à la lettre demande une reprise : une commande par série, si le mainteneur la veut (fiche du banc, « La règle et le choix »). |
| 2026-11-17 | La CI de fin de chantier a échoué à son premier passage ; sa correction passe par un lot de correction (`lot/P0-test-couleur`) : un implémenteur, la relecture complète, la conformité, les contrôles, la fusion dans `develop`, puis `develop` dans `main` une seconde fois. Seul le test est corrigé : l'outil de mesure n'est pas touché. | DEC-078 : toute livraison de code est relue, même petite ; DEC-089 : l'agent corrige si la CI échoue. L'outil ne lit jamais le texte du journal de Cargo, seul le test le faisait ; toucher à l'outil obligerait à reprendre les séries publiées. |
| 2026-11-17 | La CI garde `CARGO_TERM_COLOR=always`, que les contrôles locaux ne posent pas. La différence est écrite au design (§3.6) ; le test fautif fixe lui-même la couleur du build qu'il lit. | Pratique des autres projets : les workflows Rust sur GitHub posent cette variable, parce que la CI n'a pas de terminal ; en local, Cargo choisit seul. Un test ne dépend pas de l'environnement de qui le lance. Limite : si le `--color never` du test est retiré, seuls la CI ou un poste réglé de même le verront. |

## Journal

| Date | Événement |
|------|-----------|
| 2026-11-16 | Préparation : règles, gabarits, plan, briefs de chantier, rôles d'agents, squelette Cargo, CI, contrôle de conformité. |
| 2026-11-16 | 24 specs de lecture d'Unreal 5.8 rédigées (P0 à P10) ; seconde passe sur les 8 specs de P1 et P2. |
| 2026-11-16 | Décisions du mainteneur : machine de référence (DEC-001), règle n°3 « tout pilotable » (DEC-005), tout en Rust (DEC-010). |
| 2026-11-16 | Décisions du mainteneur : Unreal base d'étude seulement, lisible par tout agent (DEC-017) ; aucun nom d'Unreal dans le moteur (DEC-018), avec contrôle automatique ; la couche GPU renommée `gpu` (DEC-027). |
| 2026-11-16 | Décisions du mainteneur : chantier P6b animation, audio, interface en jeu (DEC-022 à DEC-025) ; trois specs rédigées. Deux langages de shader (DEC-026). |
| 2026-11-16 | Décisions du mainteneur : Trillion3D base à nous (DEC-019, DEC-028), six études rédigées ; export natif et export web (DEC-020, DEC-021), chantier P8b. |
| 2026-11-16 | Décision du mainteneur : règle n°4 « tout est réglable » (DEC-029) ; critère C-9 ; designs `reglages.md` et `niveaux-de-rendu.md`. |
| 2026-11-16 | Décision du mainteneur : Unreal reste une référence, pas un projet à copier, y compris à travers Trillion3D (DEC-037) ; les études de rendu sont à relire avant P3 et P10. |
| 2026-11-16 | Décisions du mainteneur : éditeur bâti sur notre système d'interface, egui retiré (DEC-040) ; la vue 3D ne perd rien dans l'éditeur (DEC-039) ; logique de jeu compilée en WebAssembly pour le web (DEC-041) ; licence de Trillion3D non bloquante (DEC-038) ; « cook » gardé (DEC-035). |
| 2026-11-16 | Questionnaires : toutes les questions ouvertes sont tranchées sauf O-3 (DEC-043 à DEC-056). Agents architecte, implémenteur et conformité sur le modèle le plus capable. |
| 2026-11-16 | Décisions du mainteneur : du Rust propre, aucun `unsafe` hors crates-frontière autorisées (DEC-042), avec contrôle automatique ; Trillion3D sert au web et donne des notions, le natif vise plus haut et ne se bride qu'à l'export (DEC-057). Trois études de plus : particules, terrain et végétation, séquenceur et navigation. |
| 2026-11-16 | Le moteur s'appelle Trillion3D Desktop, préfixe `t3dd_` (DEC-058). Documentation de développement en français et provisoire ; documentation d'utilisation en anglais, dans `docs/manual/` (DEC-059). Choix de préparation confirmés en bloc. Premier commit et dépôt privé. |
| 2026-11-16 | Seconde revue de préparation. Relecture par agents des 27 specs face au source d'Unreal et des 9 études face au source de Trillion3D ; résolution de la stack ; contrôle de l'outillage. Specs corrigées, études reprises. |
| 2026-11-16 | Décisions du mainteneur, par questionnaire : Trillion3D est une cible d'export, nos noms l'emportent (DEC-060, remplace DEC-054) ; refus de MPL-2.0 et de CDLA-Permissive-2.0 (DEC-061) ; lots en arbres de travail séparés, commits sur la branche du lot (DEC-062) ; premier éditeur après P3, chantier P3b (DEC-063) ; audio tranché en P6b (DEC-064, O-17) ; image complète après le premier éditeur, chantier P3c (DEC-065) ; format de scène en P1 (DEC-066) ; code livré non lisible (DEC-067) ; lancer Unreal est permis pour comprendre (DEC-068). Quinze chantiers, trente-sept designs, soixante et une crates. |
| 2026-11-16 | Troisième revue de préparation, indépendante. Six agents lecteurs relisent les 27 specs face au source d'Unreal et les 9 études face au source de Trillion3D ; le socle, les briefs et l'outillage sont relus et recoupés. Corrections : 26 specs, 9 études, briefs P0, P1, P2, P3, P3c, P6b, P8b et P10, règles, gabarits, contrôle de conformité. |
| 2026-11-16 | Décisions du mainteneur : Unreal est le minimum à faire, toujours plus d'images par seconde que lui pour une image plus belle, avec le double pour cible (DEC-069, critères C-10 et C-11) ; toutes les techniques les plus récentes, état de l'art à chaque design (DEC-070) ; on ne copie pas, y compris à travers le code de Trillion3D (DEC-071) ; les maths sont communes, crate `t3dd_math`, la bibliothèque de maths de Trillion3D candidate (DEC-072). Quinze chantiers, trente-sept designs, soixante-deux crates. |
| 2026-11-16 | Relecture de conformité des changements des revues, à la demande du mainteneur : 6 écarts bloquants, 34 majeurs, une soixantaine de mineurs, dans l'outillage, les specs, les études, les règles et le plan. Tous corrigés : contrôle de conformité réécrit et essayé sur douze cas, 24 specs et 9 études reprises par des agents lecteurs, règles, gabarits, consignes et briefs alignés. |
| 2026-11-16 | Questionnaire au mainteneur, huit réponses : une origine non établie est un indice permis (DEC-073) ; la qualité d'image se mesure en P3c, P6 et P10 (DEC-074), face au rendu hors temps réel d'Unreal (DEC-075) ; l'allocateur de test passe par une bibliothèque, à défaut par une crate-frontière dédiée (DEC-076) ; l'export web lance le compilateur de Trillion3D comme un programme séparé (DEC-077) ; le double d'Unreal est confirmé comme cible, l'état de l'art vaut pour tous les designs. P0 se fait en quatre lots, l'un après l'autre. |
| 2026-11-16 | Le mainteneur lance P0. Lot 1, `lot/P0-profilage` (Tracy et exemple), confié à un implémenteur dans son arbre de travail, parti de `main` au commit `95a9133`. Décision du mainteneur : chaque livraison de code passe par une relecture complète avant d'être rendue (DEC-078) ; règles, consignes des rôles et commandes alignées. |
| 2026-11-16 | Tracy installé sur la machine de référence, à la demande du mainteneur : version 0.14.1, protocole 82, compilée depuis sa source officielle au tag `v0.14.1`. C'est la version que `tracy-client` 0.19.0 embarque (par `tracy-client-sys` 0.30.1), la plus récente du registre public. Le gestionnaire de paquets de la machine ne propose que Tracy 0.15.0, protocole 83, qui refuse ce client. Vérifié : les trois programmes se lancent, la fenêtre de l'interface s'ouvre. Non vérifié : une connexion avec l'exemple, qui attend la livraison du lot 1. `docs/regles/08-machine-de-reference.md`. |
| 2026-11-16 | Décisions du mainteneur pendant le lot 1 : l'agent qui conduit le chantier est autonome — il committe sur `main`, fusionne les lots relus et enchaîne, sans rendre la main pour le demander (DEC-079, qui amende DEC-062) ; dans la relecture complète, les performances sont prioritaires, un défaut de performance se corrige (DEC-080). Règles, consignes et commandes alignées, puis committées sur `main` avec celles de DEC-078. Rien n'est poussé. |
| 2026-11-16 | Décision du mainteneur, devant une maquette de l'éditeur : l'interface est celle de l'éditeur web de Trillion3D, on ne réinvente pas une interface qui existe (DEC-081). Sous macOS les menus vont dans la barre du système ; sous Windows et Linux ils restent dans la fenêtre. Briefs P3b et P8 alignés. Maquette de travail hors dépôt : l'éditeur web, capturé le jour même, dans une fenêtre de chacun des trois systèmes. |
| 2026-11-16 | Lot 1 livré sur sa branche (7 commits). Relecture complète, premier tour : nettoyage par deux relecteurs, puis recherche de bugs ; treize corrections renvoyées à l'implémenteur, huit cas rares notés. Décision du mainteneur : le lot suivant démarre pendant la relecture du précédent quand il n'en dépend pas (DEC-082) ; le lot 2 est lancé. |
| 2026-11-16 | Décision du mainteneur : `unsafe` peut être utilisé à la seule condition qu'on ne puisse pas faire autrement, justifié, et toujours après avoir vérifié sur le web si une solution existe sans lui (DEC-083). Inscrite dans `07-conventions-rust.md` (« Avant tout `unsafe` »), le gabarit de design, `AGENTS.md`, `CLAUDE.md` et les briefs des agents. |
| 2026-11-16 | Second questionnaire au mainteneur, quinze réponses. Décisions : les sous-agents suivent les règles de modèles de l'éditeur web — `opus` pour le code et ses relectures, `sonnet` pour la recherche, le travail mécanique et les textes, jamais le modèle de la session principale (DEC-084) ; `main` est poussé après chaque lot fusionné (DEC-085) ; l'agent qui conduit le chantier inscrit lui-même une crate-frontière, dossier fait, et un gain de vitesse peut justifier un `unsafe` en dernier recours (DEC-086) ; un design amendé non revalidé bloque le code (DEC-087). Confirmations : portes STOP, libellés de l'éditeur, section « Dans l'éditeur » dès P3c, bancs préparatoires, lectures de DEC-069, périmètre de P8 (DEC-088). |
| 2026-11-16 | Recherche sur le web pour le client Tracy (DEC-083), deux questions. Dernières millisecondes perdues à la sortie sous macOS : limite connue et documentée par Tracy (manuel, « Apple woes »), non corrigée en 0.15.0 ; aucune solution sans `unsafe`, et l'arrêt propre par `unsafe` pose des conditions qu'une interface sûre ne garantit pas — le lot 1 livre donc une courte attente à la sortie, sans `unsafe`. Verrou pris par chaque événement GPU : c'est aussi ce que fait le backend Metal de Tracy ; les fonctions sans verrou sont déconseillées par Tracy hors API à un seul fil — pas d'`unsafe` non plus. Le dossier complet, avec ses sources, ira dans `docs/design/workspace.md`. |
| 2026-11-17 | Lot 1 de P0 fusionné dans `main` (commit `f829e93`) et `main` poussé (DEC-085). Relecture complète en trois tours, plafond atteint : treize corrections au premier, six au deuxième, six au troisième ; puis conformité sans écart bloquant, quatre retouches mineures. Contrôles repassés sur `main`, sans et avec l'instrumentation ; 19 captures sans fenêtre complètes sur 19, dont 6 sur le dernier commit. Le lot 2 (`lot/P0-outillage`, outil de mesure du temps de build et graphe des crates) est livré sur sa branche et passe son premier tour de relecture, en quatre zones. |
| 2026-11-17 | La CI a passé sur le push du lot 1 : format, conformité, build et tests sous macOS, Ubuntu et Windows (sans l'instrumentation, que la CI ne compile pas encore : lot 4). Page de manuel `docs/manual/profiling.md` ajoutée à la demande du mainteneur : voir un run dans Tracy, pas à pas. Lot 2, premier tour de relecture trié : 33 corrections renvoyées à un implémenteur, 22 cas rares notés. |
| 2026-11-17 | Décisions du mainteneur : une branche `develop` pour le développement, `main` pour la CI, qui n'avance qu'à la fin d'un chantier, avant la porte ; `develop` poussée après chaque lot (DEC-089). En son absence, aucune question : un doute se tranche par les specs, sinon par la pratique des autres applications 3D, et le choix se consigne (DEC-090). Il s'absente jusqu'au matin. Règles, consignes et commandes alignées. Lot 4 (`lot/P0-ci`) lancé pendant la relecture du lot 2 (DEC-082). Recherche sur le web de l'état de l'art du build Rust sous macOS pour le lot 3 : éditeurs de liens, Cranelift, niveaux de CPU, toolchain, profil release, cache entre arbres de travail. |
| 2026-11-17 | Lots 2 et 4 de P0 fusionnés dans `develop` (commits `7c38233` et `7962888`), dans cet ordre, le lot 4 avant les mesures. Lot 2 : trois tours de relecture complète en zones (33, 16, puis 10 corrections), conformité sans écart bloquant, neuf retouches. Lot 4 : trois tours (9, 6, puis 1 correction), conformité sans écart bloquant, six retouches. Contrôles repassés sur `develop` par `tools/check.sh`, toutes étapes ; l'outil de mesure tourne de bout en bout sur le vrai workspace. Lot 3 (mesures) lancé ; première passe du design `docs/design/workspace.md` lancée en parallèle, sans compilation. |
| 2026-11-17 | Lot 3 de P0 fusionné dans `develop` (commit `f6f4eeb`). Relecture complète en trois tours, plafond atteint : 19 corrections, puis 16 (dont neuf défauts de la commande du banc, après quoi les dix séries concernées ont été reprises), puis 10 ; conformité sans écart bloquant, six corrections et sept remarques reprises. Contrôles repassés sur `develop` par `tools/check.sh`. C-1 : 0,110 s sur le squelette. Design `docs/design/workspace.md` en quatre passes, statut BROUILLON. |
| 2026-11-17 | Rapport `docs/rapports/RAPPORT-P0.md` déposé. `develop` fusionnée dans `main` (commit `4f6499e`) et `main` poussée. CI de fin de chantier, exécution 44011310719 : **échec**. Neuf jobs sur douze passent (format ; conformité, licences et graphe ; avis de sécurité ; profil release et outil de mesure de bout en bout sur macOS, Ubuntu et Windows). Les trois jobs « lints, tests, documentation » échouent à l'étape des tests, sur un seul test de `xtask` : il cherche un texte nu dans le journal du build mesuré, alors que la CI active la couleur de Cargo (`CARGO_TERM_COLOR=always`), ce que les contrôles locaux ne font pas. Reproduit sur la machine de référence avec cette variable ; le reste de la suite y passe. |
| 2026-11-17 | Lot de correction `lot/P0-test-couleur` fusionné dans `develop` (commit `044d406`) : le test de la mesure à froid de `xtask` passe `--color never` au build qu'il lit. Relecture complète en un tour (le nettoyage ramène la correction de 72 lignes à trois ; aucun défaut réel), conformité sans écart. `tools/check.sh` repasse en entier sur `develop`, puis ses tests et sa documentation avec `CARGO_TERM_COLOR=always`. L'outil de mesure est inchangé. |
| 2026-11-17 | `develop` fusionnée une seconde fois dans `main` (commit `c544f6e`), `main` poussée. CI de fin de chantier, second passage (exécution 44014129258) : **elle passe**, douze jobs sur douze, sur macOS, Ubuntu et Windows ; le build instrumenté y est testé et la documentation construite sous Linux et Windows pour la première fois. Résultat écrit dans le rapport. **Arrêt à la porte STOP-P0** : le rapport, le design (BROUILLON) et les choix faits en l'absence du mainteneur l'attendent. |
| 2026-11-17 | Retour du mainteneur. Questionnaire à la porte STOP-P0 : accord sur le rapport de P0 et lancement de P1 (DEC-091) ; les séries de C-1 ne sont pas reprises (DEC-092). P1 démarre par la relecture de ses specs. |
| 2026-11-17 | Second et troisième questionnaires au mainteneur : les huit autres questions du design de P0 sont tranchées (DEC-093 à DEC-100). Exceptions de l'instrumentation admises pour les builds instrumentés ; deux règles écrites (chiffres publiés sans instrumentation, pas de script de build sans justification) ; chemins de sources et niveau de CPU renvoyés à P7 ; canal stable, version expérimentale remesurée en P1 ; `tools/check-conformite.sh` à traduire ; SDK de plateforme isolé par `cfg`, toute feature compile partout ; commande du banc à porter en Rust en P1. Règles, briefs de P1 et de P7 mis à jour. |
| 2026-11-17 | Décision du mainteneur, sur sa propre question : chaque fonctionnalité du moteur est un module que le projet choisit ; non choisi, il n'est pas dans le jeu livré ; choisi mais éteint, il ne coûte rien (DEC-101). Règle écrite (`07-conventions-rust.md`, `AGENTS.md`), gabarit de design complété, briefs de P1 et de P7 mis à jour ; les architectes de `core.md` et de `commandes.md`, déjà au travail, en sont prévenus. Dernière spec relue et committée (`core-modele-objet`, pour `scene.md`). |
| 2026-11-17 | Relecture de conformité des sept specs amendées pour P1 : à reprendre. Des commentaires du source d'Unreal rapportés, même reformulés ; trois listes de membres traduites dans l'ordre du code ; trois affirmations fausses ; des exigences qui tranchent une question. `tools/check-conformite.sh` ne voit rien de cela : il passe. Corrections renvoyées aux lecteurs, architectes prévenus, brief corrigé. Les commits fautifs sont locaux ; l'historique n'est pas réécrit, la correction vient par-dessus. |
| 2026-11-17 | Designs `core.md` et `commandes.md` : premiers brouillons (BROUILLON), committés. `core.md` : le jeu dépend des modules qu'il choisit et les passe à la façade, par une liste générée et versionnée ; une durée de vie, un type pour la mémoire ; aucune crate-frontière demandée ; trois crates proposées. `commandes.md` : l'hôte ne parle qu'un fil interne sur une socket locale, MCP, UTCP et le terminal vivent dans le programme `t3dd` ; une déclaration par commande, la classe d'effet fixe le contexte ; commandes appliquées aux frontières de frame, rejouables ; une crate proposée, `schemars` non retenue pour nos crates. Relus par l'agent qui conduit et renvoyés à leurs architectes (douze points et l'accord entre les deux designs ; `tokio` dans l'hôte). Six bancs préparatoires demandés ; `prep-maths` lancé. Spec `core-modele-objet` corrigée après sa conformité ; second contrôle de conformité des huit specs lancé. |
| 2026-11-17 | Décision du mainteneur (DEC-102) : une bibliothèque se choisit sur ce qu'elle sait faire, sa vitesse et la liberté d'en changer, pas sur la vitesse seule ; règles, gabarit et brief de P1 mis à jour. `core.md` et `commandes.md` : seconde passe committée (douze points repris, accord entre les deux designs, DEC-102 ; l'arène par tâche compilée dans un projet d'essai ; trois formes côté hôte à mesurer pour le point d'entrée). Second contrôle de conformité des huit specs : corrections committées. DEC-098 : script traduit, relecture complète en un tour sans défaut dû à la traduction ; retouches de texte renvoyées à l'implémenteur ; les défauts que le script avait déjà (lenteur, attributs d'échappement non vus, filtre non ancré) partent dans un lot suivant. Les quatre designs suivants sont lancés en parallèle. |
| 2026-11-17 | Banc `bench/prep-maths/` écrit (branche `lot/P1-prep-maths`) avec la partie « machine » commune aux bancs en Rust (`bench/shared/`) ; essai à blanc passé, aucune mesure. Relecture complète lancée, en trois zones. Décision du mainteneur (DEC-103) : les bancs préparatoires de P1 se mesurent dès qu'ils sont prêts, même si d'autres sessions travaillent sur la machine ; chaque résultat le dit, charge relevée à l'appui, et un écart dans la dispersion ne tranche rien. |
| 2026-11-17 | Lot `lot/P1-conformity-script-en` fusionné dans `develop` (commit `2c570ad`, DEC-098) : relecture complète en un tour, aucun défaut dû à la traduction, comportement inchangé prouvé par 88 cas rejoués ; conformité : conforme avec remarques ; contrôles passés sur le commit de fusion. Avant le push, l'historique local de `develop` a été nettoyé à la demande du mainteneur (DEC-104) : 27 commits deviennent 17, les specs n'y paraissent que dans leur état final, contenu final identique. Design `reglages.md` : premier brouillon committé (six sources dans un ordre fixe, profils choisis par sélecteur, lecture d'un réglage au prix d'une lecture de champ, trois moments de prise d'effet ; une crate demandée, `t3dd_settings_macros` ; un banc préparatoire demandé, `prep-reglages-formats`). |
| 2026-11-17 | `develop` poussé (`d09dc89`), historique nettoyé (DEC-104), lot DEC-098 compris ; copie de secours locale supprimée. Design `frame.md` : premier brouillon committé (un conducteur qui ne bloque jamais et des données qui changent de propriétaire ; temps de simulation en entiers, indépendant de l'affichage ; la simulation s'endort quand rien ne change ; il tranche le point ouvert entre `core.md` et `commandes.md` : les arguments d'une commande envoyée par un système vivent dans un tampon par système ; un banc préparatoire demandé, `prep-frame-attente`). |
| 2026-11-17 | Banc `prep-maths` : premier tour de relecture complète, en trois zones (six relecteurs). Défauts réels renvoyés à l'auteur, avant toute mesure : une candidate désavantagée par des appels indirects et par des constantes reconstruites dans la boucle, des formes qui ne font pas le même travail, des entrées de tailles différentes, des quaternions non unitaires en double précision qui faussaient l'exactitude publiée, une alternance qui ne changeait jamais de voisin, une comparaison Q-M1 entre précisions différentes, des variantes mesurées à des minutes d'écart, le dépôt voisin de Trillion3D écrit par `git status`, l'environnement de build non filtré ; plus le réglage qui applique DEC-103. Lot `lot/P1-conformity-script-fixes` lancé (vitesse, puis corrections de comportement). Design `ordonnanceur.md` : premier brouillon committé (notre propre boucle de workers, zéro allocation par tâche, essai à l'appui ; pas de portée : emprunts vérifiés à l'exécution ; 8 workers de frame et 4 de service, classe de qualité de service posée et relue par des bibliothèques à interface sûre ; aucune crate-frontière ; un banc préparatoire demandé, `prep-ordonnanceur`). Une autre session du mainteneur a déposé un audit de P0 dans `docs/audits/` (non suivi par git) : l'agent qui conduit P1 n'y touche pas. |
| 2026-11-17 | Demande du mainteneur en lisant le brouillon de `ordonnanceur.md` : le nombre de cœurs doit être dynamique, on ne connaît pas les machines (DEC-105). Le brouillon comptait déjà les cœurs au démarrage, mais gardait un plafond tiré des puces Apple, ne suivait pas un changement en marche sans y être invité, et sa règle laissait sans emploi la plupart des cœurs d'une machine à deux cœurs rapides et huit lents, ou à trois niveaux. Design `ecs.md` : premier brouillon committé (`c10b979` : un magasin par type de composant, en Rust sûr ; détection de changement à trois niveaux sans passe périodique ; changements différés dans un ordre fixé sans clé fournie ; aucune crate-frontière). Architecte de `scene.md` lancé. |
| 2026-11-17 | Relecture par l'agent qui conduit de `ordonnanceur.md`, `ecs.md`, `frame.md` et `reglages.md` ; contestations renvoyées, secondes passes lancées, troisième passe pour `core.md` et `commandes.md`. Trouvé à la jonction de trois designs : aucun ne disait comment une tâche obtient l'accès exclusif au monde sans que le conducteur bloque ; direction donnée (lot possédé, possession partagée du stockage prise à la construction des nœuds, nœud exclusif dans le graphe), essai compilé demandé. Autres points renvoyés : le travail de fond n'avait presque pas de cœurs (un seul worker sur une machine à un niveau, quatre cœurs lents pendant un écran de chargement ici) ; la boucle vectorisée marquait tout un bloc comme changé pour ceux qui la suivent ; un pas de retard ajouté à tout ce qui est simulé, et une interpolation de chaque objet à chaque image sur le processeur ; un registre de réglages écrit par plusieurs frontières en même temps ; des défauts calculés « à 60 Hz ». |
| 2026-11-17 | Audit de P0 d'une autre session (`docs/audits/AUDIT-P0.md`, non committé) lu à la demande du mainteneur ; ses deux défauts rejoués et confirmés : le contrôle de conformité ne voit pas un `allow` placé dans un `cfg_attr` ; le masquage des chemins de `bench/temps-de-build/measure.sh` casse sur un `#` (conditions vides, mesure continuée) et masque trop sur un `.`. Troisième brèche trouvée en vérifiant : rien ne contrôle qu'une crate hérite des lints du workspace (toutes le font aujourd'hui). Les trois corrections sont ajoutées au lot `lot/P1-conformity-script-fixes`, en cours. |
| 2026-11-17 | Secondes passes rendues et committées : `ordonnanceur.md` (`7a8bf74` : le nombre de workers est une règle jouée sur 22 machines simulées, d'un cœur à 128, conteneurs compris ; il suit le matériel en marche ; les workers de frame prennent le travail de fond quand aucune étape ne tourne ; la forme commune du monde pendant un pas — entrée possédée, nœuds exclusifs, pas réarmés — prouvée par un essai compilé de 1 400 pas, qui a aussi fait trouver et corriger une course), `reglages.md` (`89b2829` : un réglage dit s'il dépend du matériel, sinon il ne compile pas ; treize machines synthétiques pour C-9 ; un registre à un seul écrivain pour plusieurs mondes), `frame.md` (`55080b6` : plus de pas de retard ajouté, l'interpolation suit l'écran quel qu'il soit, l'interpolation du rendu sur la carte graphique, un lot de service à la place du travail chez le conducteur), `ecs.md` (`dca7ceb` : même monde quels que soient la taille des blocs et le nombre de workers, marquage des seules lignes réellement modifiées sur le chemin vectorisé, placement global affine, version par type). Troisièmes passes : `core.md` (`428e254` : plus de limite fixe de threads au journal, 0,1 réveil par seconde au repos au lieu de 11), `commandes.md` (`1125d30` : la frontière en nœuds du graphe, plusieurs pistes sans verrou, `serde_json` piloté par la réflexion). Design `scene.md` : premier brouillon committé (`26b08a8` : seul celui qui édite paie le document ; TOML 1.1 en forme canonique ; valeurs gravées ; identités par graine de session ; un seul mécanisme de composition, aucune surcharge perdue ; annulation d'un pas précis ; module au choix), relu et contesté. Tour d'accord final lancé entre les sept architectes. |
| 2026-11-17 | Banc `prep-maths` : corrections du premier tour rendues par l'auteur (cinq commits sur `lot/P1-prep-maths`, essai à blanc passé, aucune mesure). Second tour de relecture complète lancé sur les seules corrections, en trois zones : nettoyage fait, recherche de défauts en cours. Zone commune (`bench/shared`, `tools/check.sh`) : la garantie « un seul banc à la fois » ne tenait pas face au banc de P0 (sous Unix, `cargo run` laisse sa place au programme lancé : plus aucun `cargo` à voir pendant la mesure) ; un outil vu après la mesure n'écartait pas le résultat ; l'étape `bench` passait quand les dépendances d'un projet ne se lisaient pas, quelle qu'en soit la raison. À corriger par l'auteur avant toute mesure. |
| 2026-11-17 | Tour d'accord final des sept designs, rendu et committé design par design (BROUILLON). Tranché par l'agent qui conduit quand deux designs écrits en même temps disaient deux choses : « le pas a-t-il écrit ? » se lit par les versions de type du monde (`ecs.md`), pas par un compteur ; le lecteur de valeurs unique est un lecteur à événements sans `serde` dans `t3dd_reflect`, les adaptateurs `serde` ne servant qu'au JSON des commandes, et les réglages comme la scène ne tirent plus `serde` ; le nœud de projection de scène du lot de service ne reçoit aucune session prêtée, l'état d'une scène vit dans le monde de sa piste. Prouvé par un nouvel essai compilé de l'ordonnanceur (`chain-essai`, indicatif, machine chargée) : un pas se termine tôt à un nœud exclusif et les nœuds prêts s'enchaînent sur le même worker sans réveil. `scene.md`, seconde passe : un document a un seul écrivain (la frontière ou le nœud de projection de sa piste d'édition), ajouter un champ ne demande plus de version, `sync_all` sous macOS fait une vidange complète du disque (lu dans le source de la bibliothèque standard) |
| 2026-11-17 | DEC-106, demande du mainteneur : jamais plus de cinq sous-agents en même temps. Écrit dans `docs/agents/README.md` et `CLAUDE.md` ; appliqué aussitôt (les contrôles de conformité des sept designs partent par vagues). Le mainteneur demande aussi l'arrêt à la fin de P1 : c'est la porte du chantier, inchangée. Banc `prep-maths` : second tour de relecture trié sur ses trois zones, corrections renvoyées à l'auteur en une fois (une candidate lisait 6 % d'octets en plus à cause d'un bourrage, des quaternions `f32` non unitaires se mêlaient à l'erreur publiée, le profil de compilation n'était pas épinglé, « un seul banc à la fois » ne tenait pas face au banc de P0) ; aucune mesure lancée |
| 2026-11-17 | Relecture de conformité des sept designs, un agent par design, cinq sous-agents au plus à la fois : tous rendus « à reprendre », tous corrigés par leur architecte et recommittés (BROUILLON). Bloquants trouvés et levés : des actions sans commande dans `reglages.md`, `commandes.md`, `ecs.md` et `scene.md` (règle n°3) ; un nom de composant venu d'Unreal dans un exemple de `core.md`, déjà en ligne depuis le premier brouillon. Tranché par l'agent qui conduit : les noms repris tels quels d'une autre bibliothèque dans `ecs.md` prennent des noms à nous ; les essais compilés ne sont cités que comme preuve de faisabilité, jamais comme mesure, et leurs sources n'entrent pas dans le dépôt ; `xtask/**` et `tools/check.sh` ont un seul propriétaire, le lot d'outillage de `core.md` ; les demandes de bancs préparatoires entrent dans `docs/plan/P1-bancs-preparatoires/` ; à la naissance d'une piste, c'est le nœud des commandes globales qui fait résoudre ses réglages ; une seule copie de secours au socle pour toute écriture de fichier. Tour de clôture lancé, le dernier |
| 2026-11-17 | Lot `lot/P1-conformity-script-fixes` livré (trois commits, base `d09dc89`) : le contrôle de conformité environ trois fois plus rapide (mesure de l'auteur, machine occupée), ses brèches fermées, et les trois défauts de l'audit de P0 corrigés (`allow` dans un `cfg_attr`, lints du workspace hérités par chaque manifeste, masquage des chemins de `measure.sh`). Non fait, reporté au lot d'outillage : le contrôle des chemins locaux, qui se déclencherait sur des données d'essai de `xtask`. Relecture complète en cours (nettoyage fait, recherche de défauts lancée) ; le mainteneur veut relancer un audit après sa fusion, à faire sur `develop`. Banc `prep-maths` : corrections du second tour rendues (`c022207`, `67ee291`, contrôles passés, essai à blanc seulement) ; troisième et dernier tour ouvert sur les seules corrections, nettoyage des trois zones fait |
| 2026-11-17 | **Porte STOP-design de P1 atteinte : les sept designs passent à `SOUMIS`.** Avant cela, seconde lecture de conformité de chaque design sur ses corrections, puis une troisième et une quatrième sur les deux passages qui bougeaient encore : la copie de secours commune (`commandes.md` §3.4.1, reprise trois fois, confirmée prête) et le mécanisme des graphes (`ordonnanceur.md`, `frame.md`, `ecs.md`, ramené à une seule suite : compilé, lié, installé). Noms encore changés : `SystemNeed`, `write_queued_now`, `ValueToSerde`, `ParentLink`. La dernière lecture rendait « prêt à soumettre » avec quatre points ; trois sont corrigés sans nouvelle lecture (identité d'un monde réservée avant lui, plan nul pour tout nœud d'un module absent, tests rattachés au bon lot), le quatrième est devenu la forme retenue (le vidage des modules dans un nœud exclusif). Ce qui n'a pas été relu après sa dernière retouche, les points ouverts et l'état des mesures préparatoires (aucune faite) sont dans « En attente du mainteneur ». Présentation en mots simples : `docs/plan/P1-designs-en-mots-simples.md`. L'agent s'arrête sur les designs ; les bancs préparatoires et le lot de correction du script de conformité continuent |
| 2026-11-17 | Réponses du mainteneur, par questionnaire, aux 41 questions des sept designs, aux lectures à confirmer et aux 27 choix faits en son absence : DEC-107 à DEC-119. Il valide chaque design après ses bancs préparatoires. Écarts au conseil : la bibliothèque de maths de Trillion3D versée dans le dépôt si elle gagne ; une fenêtre de l'éditeur pour choisir les modules ; aucun temps de compilation promis avant mesure ; la lumière indirecte active par défaut ; deux sorties « test » et « production » du jeu livré ; une bibliothèque éprouvée pour le stockage de l'ECS au-delà de 10 % de retard ; 120 pas par seconde, cadence adaptée à l'export web. Règles écrites : possession partagée d'infrastructure, features propres à une plateforme, l'outil de conformité seul à nommer Unreal. Audit de P0 de l'autre session supprimé à sa demande. |
| 2026-11-17 | Conduite de P1 reprise dans OpenCode (`docs/plan/REPRISE-P1.md`), session principale sur Opus 5.5. Deux réponses du mainteneur : les sous-agents de code tournent sur Opus 5.5 (DEC-120) ; la relecture complète, qui ne tourne que dans Claude Code, y est lancée par le mainteneur sur un texte que l'agent lui donne (DEC-121). Lot `lot/P1-prep-maths` fusionné dans `develop` (commit `ecb70d1`) avec les phrases de documentation de sa conformité (`d02b84a`) ; `tools/check.sh` et `tools/check.sh bench` passent sur le commit du lot et sur celui de la fusion, dans des arbres propres ; `develop` poussée (`94137df`). Les architectes reportent les réponses dans les sept designs ; le lot `lot/P1-conformity-script-fixes` finit ses dernières retouches. |
| 2026-11-17 | Lot `lot/P1-conformity-script-fixes` fusionné dans `develop` (commit `3bd8267`) : dernières retouches finies par un implémenteur (`869db8a`, 204 cas rejoués, non relues par un tour de plus), conformité conforme avec remarques, `tools/check.sh` passé dans l'arbre du lot et sur la fusion d'essai. Trois documents raccordés à la fusion (`04-stack-imposee.md`, la fiche du banc de temps de build, `workspace.md` §3.4) ; le reste des remarques part au lot LT. Le mainteneur peut relancer son audit sur `develop`. |
| 2026-11-17 | Banc `prep-maths` mesuré, seul sur la machine (commit `0d8b7af`, toolchain 1.99.1, machine au repos d'après le résultat ; le message du commit `1cf20c2` qui verse le résultat dit le contraire, à tort). Lancés ensuite : l'architecte de `core.md` sur ces résultats ; le lot `lot/P1-toolchain-1-100` (DEC-118) ; l'écriture des bancs `prep-ecs`, `prep-scene-formats` et `prep-memoire`, chacun dans son arbre de travail, sans vraie mesure. |
| 2026-11-17 | Décision du mainteneur sur les résultats de `prep-maths` (DEC-122, remplace DEC-109) : la performance avant tout, la forme la plus rapide mesurée calcul par calcul ; la bibliothèque de Trillion3D n'est pas versée, seules ses méthodes qui gagnent hors du bruit sont réécrites sous nos noms ; le code d'origine Sun n'entre pas ; l'égalité avec le web se traite à l'export. `core.md` amendé en conséquence. |
| 2026-11-17 | Questionnaire sur les maths (DEC-123) : `wide` partout où il gagne hors du bruit, le seuil de 1,5 fois tombe ; une rotation par paquets avec `wide` s'ajoute au banc des maths et se mesure. |
| 2026-11-17 | Lot `lot/P1-conformity-quoted-names` fusionné dans `develop` par le mainteneur depuis Claude Code (commit `c08076b`) : le contrôle de conformité refuse un nom entre guillemets qui compte, régression de `869db8a`. Ses limites écrites partent au lot LT, qui reçoit aussi `tools/check-conformite.sh` (`core.md` §14). |
| 2026-11-17 | Tous les bancs préparatoires de P1 sont écrits, chacun dans sa branche, essai à blanc seulement : `prep-memoire`, `prep-ecs`, `prep-scene-formats`, `prep-frame-attente`, `prep-reglages-formats`, `prep-ordonnanceur`, les quatre de `commandes.md`, et la rotation `wide` de `prep-maths`. Les auteurs des demandes ont tranché les écarts relevés par les auteurs des bancs. Le passage à Rust 1.100 est livré sur sa branche. Tous attendent leur relecture complète dans Claude Code. `.gitignore` ignore les dossiers de build sous `bench/`. |
| 2026-11-17 | Lot `lot/P1-toolchain-1-100` fusionné dans `develop` (commit `51d4770`) : Rust 1.100.0 (DEC-118) ; l'outil de mesure du temps de build n'a rien eu à changer ; `lld` lie avec le SDK de macOS 27 en 1.100.0 (essai, pas une mesure). Relecture complète dans Claude Code en trois tours (corrections du tour 3 non relues par un quatrième), conformité conforme avec remarques traitées (`112182c`), `tools/check.sh build-time-tool` et `tools/check.sh bench` passés avec 1.100.0. Les relectures complètes de `prep-ecs` et `prep-memoire` sont interrompues par la limite hebdomadaire d'Opus du mainteneur (retour le 19 novembre à 6 h). |
| 2026-11-17 | Rotation `wide` de `prep-maths` fusionnée (`7cc865a`) et mesurée (`prep-maths-rotation.json`, Rust 1.100.0, machine au repos) : `wide` gagne hors du bruit aux quatre tailles ; `core.md` amendé. Banc `prep-scene-formats` fusionné (`1fcf34c`), contrôles passés sur la fusion, `develop` poussée ; sa mesure est lancée, seule sur la machine (65 à 90 min estimées). |
| 2026-11-17 | Pendant les relectures des bancs dans Claude Code, sans mesure de plus (choix du mainteneur) : `docs/design/workspace.md` amendé pour le lot d'outillage LT (six passes, neuf questions A1 à A9), relu par la conformité et corrigé, statut SOUMIS ; `docs/plan/P1-lots.md` écrit (aujourd'hui 67 lots, 73 lancements, 20 vagues, après les secondes et troisièmes passes) ; ses 41 incohérences entre les découpages en lots des designs fermées par leurs architectes (aucune boucle, un propriétaire par fichier, un seul auteur de `[workspace.dependencies]` : `core-L0` puis `core-L0b`, l'exemple à `core-L7`, les bancs du socle à `core-L9`, les réglages de `commandes.md` déclarés par la façade) ; seconde lecture de conformité courte des huit designs et de leurs demandes de bancs, corrections faites (`154fa75`). Le code ne démarre vraiment qu'une fois les sept designs validés : `core-L0b` et `commandes-L1` les attendent tous. |
| 2026-11-17 | Banc `prep-scene-formats` mesuré (commit `6515a8d`, Rust 1.100.0, machine au repos, 74 min de mesure). Le banc a refusé son résultat : l'agent qui conduit avait committé des documents sur `develop` pendant la mesure. Seuls 13 documents avaient changé, rien de ce que le banc construit ou lit : publié sous le commit de départ, avec la preuve, sur décision du mainteneur (DEC-124). Règle écrite dans `bench/README.md` : aucun commit dans l'arbre mesuré pendant une mesure. |
| 2026-11-17 | Design `scene.md` représenté au mainteneur avec les résultats de `prep-scene-formats` (relus par une conformité courte : une trentaine de chiffres vérifiés dans le fichier) ; quatre questions nées de la mesure, conseil suivi ; le mainteneur donne son accord (DEC-125) sur le commit `5c8df84` ; son bloc « Validation » n'a pourtant jamais été rempli, et DEC-219 (2026-11-19) fait repasser `scene.md` devant lui. Aucun design de P1 n'est validé ; le code part avec les autres, quand les sept le seront. |
| 2026-11-18 | Bancs préparatoires fusionnés dans `develop`, chacun après trois tours de relecture complète (Claude Code), la conformité et Rust 1.100.0 : `prep-memoire` (`791ab55`), `prep-ecs` (`0e4bac1`), `prep-ordonnanceur` (`7c2aa74`), `prep-frame-attente` (`e3b31d6`), `prep-reglages-formats` (`b7a746b`), les quatre de `commandes.md` (`4979a19`). Cette dernière fusion fait entrer dans l'historique poussé de `develop` un dossier de build de 456 Mo (`a4bdae5`, retiré par `ba26104`) : il y reste (DEC-220). |
| 2026-11-18 | Lots d'audit des bancs fusionnés : `audit-memoire` (`98148ba`), `audit-ordonnanceur` (`a829528`), `audit-frame` (`32c9ed9`), `audit-commandes` (`ae25946`), `audit-reglages` (`51bdf39`), `audit-ecs` (`ed2dc4d`, avant le second tour de `prep-ecs`) ; deux chiffres du design de la scène corrigés (`d3aea84`). |
| 2026-11-18 | Résultats versés dans `bench/resultats/P1/` : cinq bancs mesurés sur `4979a19` (`304f318`), `prep-commandes-socket`, `prep-commandes-reveil` et `prep-frame-attente` sur `51bdf39` (`838186d`, les deux derniers « pas au repos », DEC-103), `prep-ordonnanceur` et son E2 (`6312072`). |
| 2026-11-18 | Second tour de `prep-ecs` fusionné (`cf32d12`, DEC-128 lue avec DEC-130) et compléments de `prep-memoire` fusionnés (`30de245`, DEC-129) : écrits et relus, pas encore mesurés. |
| 2026-11-18 | Décisions du mainteneur DEC-126 à DEC-218 (table des décisions) : tout gain compte, plus de seuil de 10 % (DEC-130) ; rien ne traîne sur la machine (DEC-131) ; tout est multijoueur par défaut (DEC-136, DEC-137) ; la machine du mainteneur n'est pas une référence (DEC-148) ; passe de recherche sur tout le plan (DEC-150), dont les études de `docs/references/etude-*.md` (28 fichiers aujourd'hui) tirent les décisions DEC-151 à DEC-218 ; vingt-trois chantiers (P3d, P6c, P6d, P6e, P9b, P9c, P11 ajoutés) et soixante designs. |
| 2026-11-18 | Trois passes d'amendement des designs de P1 : multijoueur par défaut (`7f7faa4`), vocabulaire commun du temps et de l'identité (`502b202`), études audio, interface, grands mondes, effets, code de jeu, éditeur et export web (`920ae5c`) ; puis les mesures d'`ordonnanceur.md` (`7ccf976`) et la lecture des règles de bancs par DEC-130 (`d1f8ce1`). |
| 2026-11-19 | Banc `prep-ordonnanceur`, seconde passe, fusionné dans `develop` (`74d5c95`, puis `004cc32` pour un test de la sonde qui dépendait de l'horloge murale) et poussé, après trois tours de relecture complète et deux tours de conformité sur ses corrections. Chaque verdict suit DEC-130, sans seuil relatif (10 % de Q-S1, 3 % de Q-S2, 20 % de Q-S4, la marge de 10 % de Q-S5 retirés) ; la sonde de bridage reprend les réglages du design ; la remesure `calm` prend des tranches de 2 000 µs pour la partie A et 1 000 µs pour Aservice (`A_SERVICE_SLICE_US`, nouveau réglage, 200 µs ailleurs), dont les threads de frame ne commencent plus de tranche qui déborde l'image et publient la part calculée. À porter à l'architecte après la mesure au calme : la lecture de la question 7 (quatre pas dans le bruit) contre la règle commune (moins de 1,5 pas) ; la sonde muette sous `-b` posé après le départ, contraire au design (§3.25 point 3) dans un essai chargé ; une part calculée d'Aservice bien sous 0,5 dans les essais chargés (réveils en retard, à vérifier au calme). Arbre de mesure `mesures-p1` déplacé sur `004cc32` pour la série de nuit. |
| 2026-11-19 | Fusion `aa8f3ea` : `lot/P1-remesures`, les variantes de remesure de `prep-frame-attente`, `prep-commandes-reveil` et `prep-commandes-socket` (relecture complète, conformité) ; règle de bruit commune dans `bench/shared`. Écrites, pas encore mesurées. |
| 2026-11-19 | Relecture de cohérence du plan et quatre décisions du mainteneur : `scene.md` repasse devant lui (DEC-219) ; le dossier de build de 456 Mo reste dans l'historique (DEC-220) ; flottants de la scène : `ryu` pour les `f32` de scène, `zmij` ailleurs (DEC-221) ; mise d'accord de `AGENTS.md` et de `.claude/commands` avec DEC-140, DEC-164 et DEC-084 (DEC-222). Plan, état, décisions, risques et briefs de P1 remis à jour ; `docs/plan/P1-designs-en-mots-simples.md` marqué périmé. La nuit du 2026-11-19, seuls `prep-commandes-reveil` et `prep-ordonnanceur` sont mesurés (commandes 5 à 7, puis la 8 au matin) ; `prep-ecs` (second tour), `prep-frame-attente` (A et D) et `prep-commandes-socket` (forme A) attendent leurs corrections : seuils retirés par DEC-130, règle de bruit commune, niveau de CPU lu sur la machine. |
| 2026-11-19 | Passe de cohérence des designs de P1 (quatrième passe), faite par leurs architectes : `fbc4886` (`ordonnanceur.md`, `frame.md`, `ecs.md`), `2fac2a7` (`core.md`, `commandes.md`, `reglages.md`, `scene.md`, `workspace.md`), `7875b83` (domaines `task.*` et `setting.*` au singulier dans les trois premiers), `11d31d1` (accords entre designs, `P1-lots.md` et `ETAT.md`). Règles, consignes des agents et gabarits alignés sur les décisions déjà prises : `36d5a81`, puis sa contre-relecture `d776eb5`. La relecture de conformité de ces amendements est faite : deux contre-relectures, puis une dernière lecture « prêt » (`67ce740`, `40f6081`, `1dfc499` ; le repli chiffré du rapport entre niveaux retiré, la sonde bloquée sans mesure, DEC-142). |
| 2026-11-19 | Cinq lots de correction des bancs fusionnés dans `develop` et poussés, chacun après sa relecture complète, sa conformité et les contrôles : `9bface5` (ecs et memoire, règle du bruit commune), `7a9cf41` (scene, maths, reglages : seuils DEC-130 retirés, règle 3 selon `b769cd3`), `88394dc` (niveau de CPU lu sur la machine, `CpuLevel`, `native` et son écart, DEC-148), `d3264fc` (commandes : règles (a) et (b) par DEC-130, niveau lu), `29bf5cf` (ordonnanceur : rapport entre niveaux mesuré par la sonde, comparé en `calm` à un étalonnage long, bloqué sans lui, DEC-142). Points laissés aux architectes et au lot de nettoyage notés pour la suite (retrait des boucles interrompues absent de §3.25 et de reglages.md, points ouverts DEC-148 de la coupure en deux groupes, 4,8 % contre 4,7 % dans `scene.md`, doublons de `bench/shared`). L'arbre de mesure est à `29bf5cf` pour la série de nuit complète. |
| 2026-11-19 | Lot `lot/P1-bancs-nettoyage-commun` fusionné dans `develop` (`b7f9e29`) et poussé : deux tours de relecture complète, puis trois conformités (un majeur à chaque fois : la règle du bruit encore réécrite à la main dans quatre textes publiés, puis une fiche qui en promettait trop), une relecture ciblée, contrôles passés. Aucun verdict ni seuil ne change. L'arbre de mesure passe à `b7f9e29` pour la série de nuit. |
| 2026-11-24 | Décision du mainteneur (DEC-235) : les lots de bancs du code final de P1 passent après tous les lots du moteur ; seuls `ecs-L9` et `frame-L8` précèdent la porte, les sept autres sont reportés et mesurés quand la machine est libre. |
