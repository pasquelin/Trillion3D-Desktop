# commandes — 2. Exigences reprises des specs … Notions de Trillion3D sur les actions et MCP : `EX-1` à `EX-20`, `Q-1` à `Q-14`
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### Règle n°3 : `PIL-1` à `PIL-12`

| Exigence | Prise en compte |
|----------|-----------------|
| `PIL-1` une action = une commande | §3.3 : une déclaration (nom, arguments et résultat typés, description, exemples) ; tests `names_follow_grammar`, `schemas_validate_examples` |
| `PIL-2` trois surfaces, une source | §3.12 : terminal, MCP et UTCP dérivés du catalogue ; chaque sous-commande du terminal est une commande, sauf les points d'entrée de processus déclarés avec leur raison (§3.12.1) |
| `PIL-3` l'interface est un client | §3.10 : `CommandRef` seulement ; `parity_ui_bindings` |
| `PIL-4` lire autant qu'agir | §3.3 (chaque système déclare ses lectures) ; §9.1 : `command.status`, `session.*`, `job.*`, `history.list`, `link.*` ; §9.2 ; les captures avec leur système (P2, P3b), rendues comme des images (§3.12.2) |
| `PIL-5` sans fenêtre | §3.13 |
| `PIL-6` sorties pour machines | §3.5 (enveloppe, codes stables, `hint_command`) ; §3.12.1 (rendu humain, statuts de sortie) |
| `PIL-7` découvrable | `command.list`, `command.search`, `command.describe`, `command.get_catalog` ; catalogue gardé sans hôte (§3.12) |
| `PIL-8` rejouable | §3.8.3 (relevé, scripts), §3.8.4 (identités) |
| `PIL-9` sûr | §3.4 et §3.4.1 (classes, ce que garantissent `persist` et `destroy`), §3.6 (essai à blanc), §3.7.2 (lots atomiques), §3.8 (un appel = un pas), §3.9 (portées, confirmation, modèle de menace) ; toute commande qui retire ou remplace est marquée `destructive`, quelle que soit sa classe, et dit son chemin de retour : un pas, une copie gardée, ou une commande qui refait à l'identique ; une commande `destroy` déclare le sien, vérifié par un aller-retour ; ce qui n'a pas de retour par nature (une partie en cours, une panne provoquée pour un essai) est l'exception écrite de DEC-270 (réponse du mainteneur à la question 11, 2026-11-30) : la commande porte la marque « ne se défait pas », que l'essai à blanc et le résultat affichent, et que `check_decl` exige ; celle qui fait perdre le travail d'une personne attend d'abord l'accord d'une personne, qu'une IA ne donne jamais ; là où un retour coûte peu, il est donné |
| `PIL-10` sans coût sur le chemin chaud | §5, §6 : une lecture atomique par frontière sans appel, zéro allocation sur la frame |
| `PIL-11` parité vérifiée | §12 : dans les deux sens, catalogue → surfaces et terminal → catalogue, et liaisons d'interface |
| `PIL-12` événements | §3.7.3 |

### Spec `001-commandes-sommaire-et-validation.md`

La spec est en reprise de forme pendant la rédaction de ce design (relecture de
conformité du 2026-11-17) : ses faits restent ; la liste numérotée des sources de valeur
d'un réglage et la liste des couches de configuration disparaissent, et EX-17, EX-19,
EX-20, EX-23 seront réécrites en garanties. Ce design ne reprend ni ces numéros ni ces
listes, et ne prend pas les formulations actuelles de ces exigences pour acquises : il
les renvoie à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, qui conçoit l'ordre de nos sources à partir de REG-5.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-1` une déclaration, nom, arguments et résultat typés, description, exemples, caractère destructeur ; surfaces dérivées | §3.3 (déclaration), §3.12 (surfaces) ; test de parité §12 |
| `EX-2` tout état observable lisible par commande | §3.3 : chaque système déclare ses lectures ; ce design fournit `command.*`, `job.*`, `event.*`, `session.*` ; le journal du moteur, la mémoire et l'instrumentation par la façade (§9.2) ; les captures avec leur système (P2, P3) |
| `EX-3` résultat structuré, code stable, message actionnable, succès / échec / rien à faire ; sortie humaine | §3.5 (enveloppe, codes) ; §3.12.1 (rendu humain du terminal) |
| `EX-4` l'interface n'appelle que des commandes | §3.10 : l'interface ne reçoit qu'un émetteur de commandes ; test de parité dans les deux sens |
| `EX-5` sans fenêtre et sans GPU ; dire ce qui est impossible | §3.13 : capacités de l'hôte ; code `unsupported_in_mode` avec la raison |
| `EX-6` frontière de frame définie, sans bloquer, résultat même différé | §5 ; l'appelant reçoit toujours son enveloppe, y compris après une application différée |
| `EX-7` sources de valeur d'un réglage tracées et retirables | renvoi à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; ce design fournit l'enveloppe qui porte la provenance (§3.11) |
| `EX-8` destructrices marquées, essai à blanc, transaction ; client externe transactionnel par défaut | §3.4 (classes d'effet) et §3.4.1 (ce que garantissent `persist` et `destroy` ; toute commande destructrice marquée et munie d'un retour, `destroy` par un pas et une copie gardée ; ce qui ne se défait pas par nature : la marque et l'accord de DEC-270), §3.6 (essai à blanc universel), §3.7 (lots atomiques), §3.8 (un appel = un pas), §3.9 (confirmation) |
| `EX-9` local par défaut ; distant authentifié à portées ; aucune restriction par case à cocher ; pas d'identité déclarée | §3.9 : jeton toujours exigé (constante, pas un réglage), portées par surface, identité tirée du transport |
| `EX-10` événements abonnables numérotés sur tous les transports | §3.7.3 |
| `EX-11` suite enregistrée rejouable, arrêt sur erreur, export d'une session | §3.8.3 |
| `EX-12` liste, schémas et documentation par commande, outillage compris | `command.list`, `command.search`, `command.describe`, `command.get_catalog` ; outillage fédéré (§3.14) |
| `EX-13` aucun coût sur le chemin chaud pour un client connecté | §5, §6 ; test d'allocation C-2 avec commandes en vol |
| `EX-14` test de parité des surfaces | §12, `parity_*` |
| `EX-15` code de sortie du terminal qui reflète le résultat | §3.12.1, table des statuts de sortie |
| `EX-16` à `EX-25` (réglages : déclaration, valeur effective, inconnus, profils, niveaux, provenance, ordre, fichier utilisateur, découverte, invalidation fine) | renvoi à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`. Ce que ce design lui fournit : §3.11 |

Questions de la spec :

| Question | Réponse |
|----------|---------|
| `Q-1` instantané, long avec progression et annulation, flux | Trois phases d'exécution (`immediate`, `frame_boundary`, `background`) et un modèle unique de travail de fond (§3.7.1) ; les flux sont des abonnements (§3.7.3) et des lectures paginées par curseur |
| `Q-2` moment d'application sans que l'appelant le sache | La déclaration porte la phase ; l'enveloppe d'appel est la même pour toutes ; l'appelant reçoit son résultat quand il est prêt, ou un ticket de travail (§5) |
| `Q-3` commandes, tampons différés de l'ECS, transactions | Trois couches distinctes (§3.8.1) : la commande est l'unité publique ; le tampon différé est interne à l'ECS ; le pas d'annulation n'existe que pour les commandes d'édition d'un document. Une commande n'est pas toujours une transaction ; un lot atomique en est une |
| `Q-4` portées et authentification | Portées = classes d'effet + `admin` + `approve` (§3.9) ; jeton aléatoire de 256 bits par session, dans un dossier réservé à l'utilisateur (§3.9.1, et sa limite sous Windows) ; pair vérifié sur la socket de domaine Unix |
| `Q-5` garanties sur plusieurs commandes | `command.run_batch` avec `atomic` : une seule frontière, tout ou rien, un seul pas d'annulation (§3.7.2) |
| `Q-6` programme de traitement par lots : mode ou binaire dédié | Mode du même hôte : `--headless`, choisi avant l'initialisation des systèmes ; toute opération par lots est une commande, jouée par `t3dd script run` (§3.13) |
| `Q-7` compatibilité avec une ligne de commande existante | Rupture complète : nos noms, nos arguments typés, aucune syntaxe reprise |
| `Q-8` découvrabilité dans un jeu livré | Le jeu livré garde son registre (socle). Le point d'entrée externe est un module, `link`, que la préparation d'un jeu livré garde ou retire (DEC-113, §3.2.3) : en sortie « test », il est présent, éteint au lancement, et le catalogue complet, explications comprises, se lit dès qu'on l'allume ; en sortie « production », il est retiré avec les explications, et rien ne se pilote de l'extérieur (§3.2, §3.9) |
| `Q-9` forme des événements, garantie | Sujets abonnables, anneau par sujet, numéro de séquence global ; livraison ordonnée par sujet, au moins une fois dans la rétention ; un trou est signalé, jamais tu (§3.7.3) |
| `Q-10` référence stable à une entité pour une IA | Union `ObjectRef` : identifiant stable du document, chemin, ou poignée de session générationnelle ; les résultats rendent l'identifiant stable et la poignée (§3.8.4) ; formes arrêtées par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| `Q-11` version UTCP | **UTCP 1.1**, dernière version publiée de la spécification (instantané `versions.json` du dépôt, re-coupé le 2026-09-16) ; conçu contre les règles de sécurité de la bibliothèque de référence 1.2.0 du même jour (§3.12.3) |
| `Q-12` essai à blanc d'un effet qui dépend de la simulation | L'essai à blanc décrit le changement immédiat (document, monde, fichiers) sans rien appliquer ; il ne simule pas les frames suivantes. Un aperçu simulé sur une copie du monde en tâche de fond est une piste, hors P1 (§13) |
| `Q-13` niveau de qualité : profil ou axe à part ; choix de l'utilisateur face au profil | répondue par `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §2 (réponse à `Q-13`) : un niveau est un profil, choisi par un sélecteur ; ce qu'un profil d'appareil impose devient une limite |
| `Q-14` deux profils sur le même réglage | répondue par `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §2 (réponse à `Q-14`) : erreur au chargement, sauf préséance écrite (`after`) |
| `Q-15` retour en arrière d'un profil, retour au défaut | renvoi à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` |
| `Q-16` une préférence égale au défaut est-elle une préférence | répondue par `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §2 (réponse à `Q-16`) : oui, si l'utilisateur l'a choisie ; confirmé par le mainteneur (DEC-108) |
| `Q-17` place de la ligne de commande parmi les sources | renvoi à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` |
| `Q-18` un réglage qui change d'effet sans être réécrit | renvoi à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; ce design fournit l'événement `setting.changed`, émis seulement quand la valeur effective change (§3.11) |

### Autres specs

| Point | Prise en compte |
|-------|-----------------|
| `002-boucle-d-image/001-frame-sommaire-et-validation.md`, `Q-9` : commandes aux frontières de frame sans coût sans client | §5 : une lecture atomique de file par frontière ; aucun thread, aucune socket tant que le point d'entrée est éteint |
| `002-boucle-d-image/001-frame-sommaire-et-validation.md`, `FRM-R14` : pause, ralenti, pas-à-pas dépendants d'un contrôleur ou de l'éditeur | Les commandes `frame.*` (de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) passent par ce registre, sans joueur ni objet de jeu ; une frontière « commandes seules » s'applique même en pause (§5) |
| `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` §9 : rattacher l'outillage de P0 | §3.14 |

### Notions de Trillion3D sur les actions et MCP : `EX-1` à `EX-20`, `Q-1` à `Q-14`

Les exigences et les questions tirées de Trillion3D, chacune avec sa réponse ou son renvoi. La
table « Notions tirées de Trillion3D » (§8) donne les tests qui couvrent les difficultés.

| Exigence ou question | Réponse ou renvoi |
|---------------------------------|-------------------|
| `EX-1` une déclaration, toutes les surfaces | retenue et étendue : résultat typé, exemples, manuel UTCP (§3.3, §3.12) |
| `EX-2` porte unique qui ne lève jamais | retenue, avec des codes stables (§3.5) |
| `EX-3` l'action ne lit pas sa source | **interdit** : le contexte ne porte ni la surface ni le client (§3.5.1) |
| `EX-4` risque déclaré, relié aux indices MCP, recoupé ; ce que `destructive` implique | la classe d'effet fixe le type du contexte (§3.4), recoupée par `effect_matches_reach` ; ce que `persist` et `destroy` impliquent : §3.4.1 |
| `EX-5` raison lisible, action d'un module éteint listée | `unavailable` avec raison et `hint_command`, `module_off` (§3.2, §3.5.3) |
| `EX-6` un pas par action, identité du pas hors du contenu ; contexte d'édition capturé avant une attente | §3.8.1 ; le document et la piste d'un appel sont fixés à son acceptation, et une suite interne d'un travail de fond s'applique à ceux-là (§3.7.1) |
| `EX-7` historique par commande ; **historique joint** quand un lot touche deux documents | §3.8.2 : une pile par document ; un lot qui touche deux documents d'une même piste pousse un pas dans chacun, liés par l'identité du lot, et `history.undo {group}` les défait ensemble ; test `batch_two_documents_undo_together` |
| `EX-8` le document est la vérité, le monde sa projection | renvoi à `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`35b7bf8`, §3.14 et §3.15), qui le porte ; ce design donne `EditCtx` et l'historique générique |
| `EX-9` deux formes d'actions longues, annulation honnête | §3.7.1 |
| `EX-10` lire autant qu'agir ; **l'image rendue comme une image** | lectures : §3.3, §9 ; un résultat de type image devient un bloc image en MCP, un fichier écrit au terminal (§3.12) ; la capture elle-même (sans les aides d'édition, après le chargement) est une commande du rendu (P2) et de l'éditeur (P3b), renvoyée à leurs designs |
| `EX-11` événements ; chaque appel d'agent visible côté humain | §3.7.3 ; sujet `command.applied` et relevé des appels, qui portent l'origine ; l'indicateur dans l'éditeur : P3b |
| `EX-12` transports et sécurité par défaut, portées | §3.9 |
| `EX-13` découverte sans lire le code | §3.12 : catalogue gardé sans hôte, consignes du serveur MCP, `command.list` filtré, `summary` d'une ligne, mode `search` |
| `EX-14` pas de rejeu aveugle ; fondé sur le risque | §3.9.3 : seuls les appels `observe` sont rejoués, plus la clé de requête |
| `EX-15` parité dans les deux sens ; **test des textes en dur** ; **test de grisure par raison** | §12 : `parity_*` dans les deux sens ; `no_hardcoded_text` (chaque `title` est une clé de texte qui existe) ; `greying_follows_reason` (la disponibilité qui grise une entrée est la fonction qui rend l'erreur, même code et même raison) ; les noms interdits : le contrôle de conformité du dépôt |
| `EX-16` textes pour un agent, bornes tirées d'un schéma | §3.3 : `summary`, `details`, `title`, schémas générés |
| `EX-17` déterminisme du rejeu, source d'identifiants et de temps injectables | §3.8.4 ; le temps du rejeu est le numéro de pas, jamais l'horloge (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.11) |
| `EX-18` essai à blanc général | §3.6 |
| `EX-19` pas de dépendance à une fenêtre | §3.13 |
| `EX-20` version explicite, évolution d'un nom ou d'un schéma | §3.5.3 : niveau d'API, alias déclarés, nom nouveau pour un schéma incompatible ; formats versionnés (`.v1`) |
| `Q-1`, `Q-2` vocabulaire | nos noms (DEC-060) ; la correspondance vit dans `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` |
| `Q-3` conventions de données des arguments | chaque champ qui a une dimension déclare son unité (`unit`, réflexion), publiée au schéma : longueurs en mètres, durées en secondes (ou en millisecondes quand le nom finit par `_ms`), **angles en degrés** dans les arguments (convertis à la lecture : un agent et une personne écrivent des degrés, comme dans les inspecteurs des éditeurs 3D courants), couleurs, repère et axe vertical selon `t3dd_math` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; `session.info` publie ces conventions. Choix fait par ce design, consigné en §13 |
| `Q-4` format de projet | export (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`) |
| `Q-5` un agent, deux serveurs | `session.info` dit l'hôte (genre, projet, processus, version) |
| `Q-6` action absente ou indisponible | `module_absent` ou `unknown_command` (absente), `unsupported_in_mode` (capacité de l'hôte, §3.13), `unavailable` (maintenant) : trois codes distincts |
| `Q-7` taxonomie de risque et d'erreur | six classes (§3.4) ; `external` couvre ce qui coûte ; codes §3.5.3 |
| `Q-8` modèle d'abonnement | §3.7.3 |
| `Q-9` actions longues, délais | §3.7.1 ; `job.wait_max_ms` sous `cli.call_timeout_ms` (§9.4) |
| `Q-10` quelles commandes annulables | §3.8.1 : trois couches ; seules les commandes `edit` font un pas |
| `Q-11` sécurité distante, portées | §3.9 ; distant refusé en P1, conçu avec TLS et jetons à portées |
| `Q-12` taille du catalogue | mode `search`, index compact (§3.12.2) |
| `Q-13` versions | §3.5.3 |
| `Q-14` UTCP | §3.12.3 |

