# Design — Réglages : déclaration, sources, profils, lecture sans coût

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (relecture de conformité de `13e9e7f` reprise ; seconde passe : DEC-105, plusieurs mondes et la frontière comme nœud du graphe du pas, un seul lecteur de texte, réponses aux « Attendu de `reglages.md` » des autres designs ; puis les réponses du mainteneur du 2026-11-17 reportées, DEC-108 et DEC-116, et le fait `os.user_data_dir` demandé par `commandes.md`, §13 ; puis, le 2026-11-18, les choix qui attendaient le banc préparatoire `prep-reglages-formats` tranchés depuis sa mesure (`bench/resultats/P1/prep-reglages-formats.json`, commit `4979a19`, machine pas au repos ; décisions et chiffres au §12, « Résultats de `prep-reglages-formats` ») : TOML par `toml_edit` pour les fichiers de l'auteur, JSON pour le fichier du joueur ; puis les réponses du mainteneur du 2026-11-18 aux questions 7 et 8 reportées, DEC-127, §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : un réglage `simulation` est par monde et imposé à un client par le monde qui fait foi, empreinte des réglages de simulation, réglages secrets, liste des réglages du multijoueur posés en P1 et règle de leurs défauts ; §3.17 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : secrets renvoyés à P9b, une seule profondeur de retour, nouveaux réglages de capacité, état de l'art ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (imposition par le crochet du nœud S1, réglages de capacité) ; puis la sixième relecture de conformité de DEC-136 reprise (horloge du miroir imposée à l'autorité, `frame.rewind.from_start`) ; puis la dixième relecture de conformité de DEC-136 reprise (`ecs.apply.world_batch_rows_per_step`) ; puis la onzième relecture de conformité de DEC-136 reprise (`ecs.apply.world_batch_bytes_per_step`)) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission (DEC-142 à DEC-184 ; études `etude-p1-commandes-reglages-scene.md`, `etude-equipe.md`, `etude-debug.md`, `etude-usages-hors-jeu.md`, `etude-animation.md`, `etude-pnj-navigation.md`, `etude-audio.md`) : types de réglage rationnel et espace colorimétrique, portée par sortie à côté de la portée par piste, réglages partagés contre locaux, fusion des fichiers de réglages par clé, schéma écrit dans le projet, preuve de la lecture sans coût contre trois rivales, texte non fiable dans `setting.export`, marque « développement seulement », familles réservées (débogage, animation, audio, PNJ), réglages audio par plateforme, table des chemins par plateforme ; §3.18 et §3.19 nouvelles, table en tête du §13 ; puis l'accord fini avec `frame.md` sur la portée `output` : entrée commune, étage `main`, frontière au début d'une image, maître de phase en portée `global`, deux codes ; puis la relecture de conformité de la seconde passe reprise : format des codes temporels, nom unique du budget d'une famille, techniques de DEC-150 au §8, tables par plateforme à une colonne par plateforme, réponses aux questions des fiches de bancs au §12 ; puis, le 2026-11-18, la **troisième passe d'amendement** (DEC-185 à DEC-210 ; études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels, du code de jeu et de l'éditeur ; familles T-AUD, T-UI, T-MON, T-EFX, T-JEU de la règle 03) : portée `user`, familles neuves (`ui_access`, `input`, sous-domaines cédés de `world`, `water`, `traffic`, `effects`, `editor`), accord avec les réglages de l'autre architecte ; §3.20 nouvelle ; table en tête du §13) ; **2026-11-19, passe de cohérence** (relecture de cohérence des designs soumis) : `KnownModule`, `HostKind` et `HostProfile` pris de `t3dd_base` (plus de boucle avec `t3dd_module`, plus de dépendance vers la façade), domaines au singulier (`settings.*` devient `setting.*`, `tasks.*` devient `task.*`) ; table en tête du §13 ; **2026-11-19, préparation de la validation (DEC-223)** : chaque point qui attend une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; la mesure de `cpu.level_ratio` décrite comme celle du banc (retrait des boucles interrompues, deux réglages) ; les cinq questions de `prep-reglages-lecture` ; §13, « Préparation de la validation » ; puis, le même jour, la question 9 tranchée en (a) par DEC-224 ; 2026-11-19, amendement validé par DEC-226 : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` (§14 : L2) |
| **Specs d'entrée** | `docs/specs/pilotage-et-automatisation.md` (flux 5 et 6, INV-11 à INV-15, CL-21 à CL-34, EX-16 à EX-25, Q-13 à Q-18 ; relue et corrigée deux fois) ; `docs/regles/10-tout-reglable.md` (REG-1 à REG-14) ; étude `docs/references/trillion3d-niveaux-de-rendu.md` (§1.4, §3.5, §4, §8, §10) ; DEC-105 (`docs/plan/decisions.md`) |
| **Crates concernées** | `t3dd_settings` (couche 1) ; **demandée par ce design** : `t3dd_settings_macros` (couche 1, macros) |
| **Designs dont celui-ci dépend** | `core.md` (`d740c20`), `commandes.md` (`1773564`), `ecs.md` (`d26ac42`), `frame.md` (`d740c20`), `ordonnanceur.md` (`d740c20`), `scene.md` (`d26ac42`) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité. Ce que ce design attend de chacun et ce qu'il répond à leurs attentes sont en §13 ; après le tour d'accord final, il ne reste de marque `[à accorder]` que ce qui attend une mesure ou le mainteneur |

Règle servie : n°4, « tout est réglable » (`docs/regles/10-tout-reglable.md`), et la part
de la règle n°3 qui la touche : chaque réglage se lit et s'écrit par commande.

Sources lues pour ce design le 2026-11-17, citées là où elles servent : les documents
ci-dessus ; `docs/design/core.md` (§3.3, §3.6, §3.7, §3.9, §4, §9) et
`docs/design/commandes.md` (§3.2, §3.3, §3.5, §3.11, §5, §6, §9.3, §9.4, §13) ; pour la
seconde passe, `docs/design/frame.md` (§3.4 à §3.8, §3.11, §13), `docs/design/ecs.md`
(§3.1, §3.10, §3.14, §13) et `docs/design/ordonnanceur.md` (§3.3, §3.15, §9, §13) ; le
source de `toml` 1.2.1, `toml_parser` 1.1.5, `toml_edit` 0.25.19, `winnow` 1.0.5,
`kdl` 6.7.1 et `ron` 0.12.3, tels que Cargo les télécharge ; la documentation publique
citée en §8. Un projet d'essai hors du dépôt (toolchain 1.99.1, édition 2024,
`unsafe_code = "forbid"`) a compilé et fait tourner les points que ce design affirme sur
le compilateur (§3.9, §3.11, §3.13). Rien ici ne vient du source d'Unreal : les constats
sur Unreal sont ceux de la spec, et ce que la spec marque `[à vérifier]` n'appuie aucun
choix.

## 1. Objectifs et non-objectifs

Ce design livre le **registre de réglages** du moteur et des jeux :

- une **déclaration unique** par réglage, dans le code de la crate qui s'en sert : nom,
  type, défaut et son origine, bornes, unité, description, sources admises, qui peut
  l'écrire, moment de prise d'effet, groupe de niveau de rendu ;
- **six sources** de valeur dans un ordre écrit, fixe, et une seule règle de composition
  pour les **profils** (jeux nommés de valeurs : niveaux de rendu, profils d'appareil) ;
  des **limites d'appareil** qui bornent toutes les sources sans en être une ;
- la **provenance** de chaque valeur, lisible par commande : qui l'a posée, ce qu'elle
  masque, ce qui reviendrait si on la retirait ;
- des **défauts qui ne supposent jamais la machine** (DEC-105) : un réglage qui dépend du
  matériel a pour défaut une règle sur les faits de la machine, jamais un nombre relevé
  sur la machine de mesure ; une machine qu'aucun fichier ne reconnaît reçoit ces
  règles ; tout se recalcule quand un fait change en marche ; une table de machines
  synthétiques le prouve en CI (§3.6) ;
- une **lecture sans coût** dans les systèmes : un champ d'une structure déjà en main ;
- des **changements** résolus par un seul écrivain, puis appliqués à la frontière du pas
  suivant de **chaque** monde (chaque piste de `frame.md`), qui ne préviennent que les
  consommateurs du réglage changé, et seulement si sa valeur effective change ;
- les **fichiers** de réglages (projet, plateformes, profils, utilisateur), lus et écrits
  hors de la frame, et la ligne de commande ;
- les commandes `setting.*`, le **schéma** dont l'éditeur tire ses formulaires (P3b) et
  les agents leur vocabulaire ;
- le **test de couverture** C-9 et le **contrôle des valeurs en dur** dans le moteur.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Les niveaux de rendu eux-mêmes : leur nombre, leurs noms, leurs groupes, leurs valeurs, la mesure de la machine et le choix automatique, l'adaptation en cours de jeu (T-REG-2). Ce design en fournit le mécanisme (sélecteurs, profils, faits, limites) | `niveaux-de-rendu.md`, P3 |
| Les réglages de chaque système : leur liste et leurs défauts | le design de chaque système ; ce design fixe la forme et les règles |
| Le format cuit des sources du projet dans un jeu livré (sans dossier de projet) | `assets.md` (P4) et `application-native.md` (P7) ; ce design fixe la table qu'ils doivent produire (§3.11) |
| La surveillance des fichiers sur disque (relecture automatique quand l'auteur enregistre) | P4 (`io-et-streaming.md`) ; en P1, la relecture se fait par commande |
| Les formulaires et le panneau de l'éditeur | P3b (`editeur.md`) : il ne lit que le schéma et n'appelle que des commandes (§3.14) |
| Le stockage des valeurs de scène dans le document | `scene.md` (§13) ; ce design en fixe le sens (une source) |
| La correspondance de nos réglages avec ceux de Trillion3D | `export-web.md`, P8b |

**En quoi ce système fait mieux qu'Unreal.**

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Six sources** dans un ordre écrit et fixe, au lieu de seize rangs ajoutés au fil des versions ; une seule règle pour les profils ; aucun résultat ne dépend de l'ordre d'arrivée ou de chargement ; la provenance complète de chaque valeur se lit par une commande (source, profil, fichier et ligne, valeurs masquées, ce qui reviendrait) | INV-11 et sa table, CL-21, CL-27, `AUT-F19`, `AUT-F28` ; spec §12 (« priorités numérotées, à trous ») | tests `source_list_shows_what_comes_back`, `same_inputs_same_result` (ordre de découverte des fichiers mélangé, même résultat), `platform_order_is_written_order` |
| **Lire un réglage dans un système coûte une lecture de champ** : ni verrou, ni atomique, ni recherche par nom, ni allocation, ni copie par thread ; **rien n'est fait quand rien ne change** | spec §6 (trois variantes de lecture, copie du thread de rendu mise à jour par une file), `AUT-F26` | banc annoncé `bench/reglages`, scénario « lecture » : écart à une constante dans le bruit ; test `no_work_when_nothing_changes` (compteur de résolutions à 0 sur 1 000 frames sans écriture) |
| Une écriture rend l'**état effectif relu**, `unchanged` pour une valeur identique, et **nomme la source qui la masque** ; seuls les consommateurs du réglage changé sont prévenus, et seulement si sa valeur effective change | CL-28, `AUT-F26`, `AUT-F29`, REG-14 | tests `identical_write_notifies_nobody`, `masked_write_warns_and_names_source` ; banc : écriture ≤ 1 µs dans la tâche de réglages, 0 allocation à l'étape 1c |
| **La valeur déclarée est celle qui tourne** ; une valeur qui attend un rechargement se lit comme telle, avec ce qu'il faut recharger | CL-31, CL-33, `AUT-F24`, `AUT-F25` | tests `declared_default_is_running_value`, `pending_reload_visible_until_target_reloads` |
| Bornes, unité, description, droits et moment d'effet **déclarés une fois**, vérifiés à **chaque** écriture par tous les chemins ; un nom inconnu est signalé avec son fichier et sa ligne ; un choix explicite du joueur n'est **jamais perdu** à l'enregistrement | CL-23, CL-26, CL-29, CL-30, `AUT-F20` à `AUT-F23`, `AUT-F27` | C-9 (100 %) ; tests de §12 |
| **Aucun défaut ne suppose la machine** : la macro refuse un nombre pour défaut d'un réglage qui dépend du matériel ; un appareil inconnu reçoit des règles sur ses capacités au lieu d'un profil vide ; les défauts suivent les faits quand ils changent en marche | spec flux 6 (choix du profil par le nom de la plateforme, profil vide créé pour un nom inconnu : CL-32, `AUT-F31`) ; DEC-105 | test `resolves_on_synthetic_machines` (§3.6, §12) ; tests de compilation refusée de la macro |

Ce design ne touche pas à l'image (C-11 sans objet). Il touche au temps de frame par deux
points seulement : la lecture d'un réglage dans un système, qui coûte ce que coûte la
lecture de n'importe quel champ, et l'application d'une version à l'étape 1c d'un pas
(quelques écritures de champs), qui n'a pas lieu quand rien ne change. Il n'apporte rien à C-10 par lui-même et ne
lui retire rien ; le banc `bench/reglages` le montre. Il prépare C-10 et C-11 pour P3 :
les niveaux de rendu s'y appuient pour choisir, par appareil, le meilleur rapport entre
images par seconde et beauté de l'image, sans qu'un niveau coûte quoi que ce soit à lire.

## 2. Exigences reprises des specs

### Spec `pilotage-et-automatisation.md`

`commandes.md` (§2) répond à EX-1 à EX-15 et à Q-1 à Q-12 et renvoie ici EX-16 à EX-25 et
Q-13 à Q-18. Leurs formulations ne sont pas prises pour acquises : chacune reçoit une
garantie de ce design.

| Exigence | Prise en compte |
|----------|-----------------|
| `EX-2` (part réglages) : réglages et provenance lisibles par commande | §3.7, §9 : `setting.get`, `setting.source.list` |
| `EX-3` (part réglages) : résultat structuré, `unchanged` distingué | §3.8 : l'enveloppe de `commandes.md` §3.5.2, avec les avertissements typés de ce design |
| `EX-7` sources hiérarchisées, tracées, retirables | §3.4 (six sources), §3.7 (provenance), `setting.clear` et ses variantes par source (§9) |
| `EX-16` une déclaration : type, défaut et origine, bornes, unité, description, catégorie, moment d'effet ; validité vérifiée à chaque écriture, par tous les canaux, avec la plage admise | §3.3 (déclaration), §3.8 (validation, une seule fonction pour tous les chemins : commande, fichier, ligne de commande, profil) ; la catégorie est le domaine et le groupe du nom (§3.3) |
| `EX-17` la valeur lue est celle qui tourne ; la valeur déclarée est appliquée | §3.9 : les consommateurs lisent la structure publiée, faite des défauts déclarés au démarrage ; aucun effet n'est porté par un rappel qui ne tournerait qu'à une écriture (le même appel sert au démarrage et au changement, §3.10) ; une valeur en attente de rechargement se lit à part (§3.10) |
| `EX-18` nom inconnu signalé, avec nom et source ; module connu mais absent : valeur gardée ; écriture non convertible refusée | §3.11 : nom inconnu → erreur avec fichier, ligne et noms proches ; domaine d'un module absent du projet → ligne gardée dans le fichier, non appliquée, signalée ; aucune conversion (§3.8, essai en §3.11) |
| `EX-19` profil nommé, choisi et retiré par son nom, composition prévisible, profil inconnu ou parenté incohérente signalés | §3.5 : un profil est choisi par un **sélecteur**, qui est un réglage ; composition sans dépendance à l'ordre d'arrivée ; profil inconnu, parent absent, cycle : erreurs |
| `EX-20` niveaux de qualité lisibles par commande, avec groupes, niveaux et effet de chacun | §3.5, §9 : `setting.selector.list`, `setting.profile.describe`, `setting.profile.diff` ; le contenu des niveaux est à `niveaux-de-rendu.md` |
| `EX-21` provenance : source gagnante, sources masquées, valeur qui reviendrait ; refus avec ce qui a bloqué ; écriture identique distinguée | §3.7, §3.8 |
| `EX-22` ordre écrit, sans dépendance à l'arrivée ; un choix explicite de l'utilisateur n'est pas écrasé par une couche ultérieure | §3.4 : l'ordre est une constante ; aucune source ne s'ajoute en cours de route (§3.4, « pas de source qui va et vient ») |
| `EX-23` choix de l'utilisateur distingué des défauts, retirable, enregistrable ; un changement de version dit ce qui est gardé ou perdu | §3.11 : le fichier utilisateur garde les choix explicites, même égaux au défaut ; `setting.user.clear`, `setting.save` ; migration avec rapport |
| `EX-24` liste, bornes, unité, défaut, valeur effective, moment d'effet et attente de rechargement par commande, avec un schéma ; l'éditeur en tire ses formulaires | §3.14, §9 : `setting.list`, `setting.describe`, `setting.get_schema`, `setting.pending.list` |
| `EX-25` invalidation fine : un consommateur est prévenu de ce réglage, seulement quand la valeur effective change | §3.10 : détection de changement par structure et bits par champ ; écriture identique : personne n'est prévenu |

Questions de la spec :

| Question | Réponse |
|----------|---------|
| `Q-13` niveau de qualité : profil comme les autres, ou axe à part ? Le choix de l'utilisateur face à un profil qui impose ? | **Un niveau est un profil, choisi par un sélecteur.** Un sélecteur est un réglage de choix dont chaque valeur nomme un profil ; il y a un sélecteur par groupe (un axe), et un sélecteur global dont les profils posent les sélecteurs de groupe (§3.5). Ce qu'un profil d'appareil voulait **imposer** pour protéger la machine devient une **limite** (§3.6), qui borne toutes les sources ; ce qu'il **préfère** est une valeur de la source « plateforme », que le choix de l'utilisateur bat. Le joueur qui baisse un groupe voit donc toujours l'effet (contraire de CL-22), dans les limites de sa machine, et la réponse le dit quand une limite a joué |
| `Q-14` deux profils actifs sur le même réglage : ordre, priorité déclarée ou erreur ? | **Erreur au chargement, sauf préséance écrite.** Les profils d'un sélecteur de groupe ne touchent que les réglages de leur groupe, déclaré à côté de chaque réglage : deux groupes ne peuvent pas se chevaucher. Deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare passer après l'autre (`after`). Deux profils de plateforme suivent l'ordre écrit dans le projet (§3.5, §3.6) |
| `Q-15` retour en arrière d'un profil, retour au défaut, sans écraser un niveau posé plus haut entre-temps | Il n'y a **ni pile de sauvegarde ni restauration** : chaque source garde ses valeurs à part, et la valeur effective se recalcule. Retirer un choix (`setting.clear` sur la source qui l'a fait) fait reparaître ce qui est dessous ; ce qu'une source plus haute a posé n'est jamais touché, puisque rien n'a été écrasé (§3.7) |
| `Q-16` une préférence égale au défaut est-elle une préférence ? Que garde le fichier quand le défaut change ? | **Oui**, si l'utilisateur l'a choisie : le fichier garde chaque choix explicite, pas une différence avec le défaut du moment. Quand un défaut change dans une version suivante, le choix reste ; ce qui n'a pas été choisi suit le nouveau défaut. La migration dit ce qui est gardé, renommé ou abandonné (§3.11). Confirmé par le mainteneur (§13, question 2, DEC-108) |
| `Q-17` la ligne de commande : une source ordinaire, ou toujours au-dessus ? | Elle écrit dans la source **session**, la plus forte, et y reste : une couche relue plus tard (fichier modifié, faits nouveaux) ne la dépasse jamais, puisqu'aucune source ne s'ajoute au-dessus. Dans la session, l'ordre est celui des appels (ligne de commande d'abord, puis les commandes dans l'ordre où l'écrivain unique du registre les applique, §3.10) ; la provenance distingue les deux (§3.12). Une valeur de session peut viser un seul monde (`nom@piste`), et bat alors la valeur de session commune à tous (§3.4) |
| `Q-18` un réglage peut-il changer d'effet sans être réécrit, et comment le consommateur le sait-il ? | Oui : un profil choisi plus bas, un fait de l'appareil, un fichier relu ou une limite peuvent changer la valeur effective. Le consommateur est prévenu de la même façon que pour une écriture, puisque la notification suit la **valeur effective**, pas l'écriture ; l'événement `setting.changed` en porte la cause (§3.10) |

### Règle `10-tout-reglable.md`

| Exigence | Prise en compte |
|----------|-----------------|
| `REG-1` rien en dur | §3.15 : contrôle automatique des littéraux dans le code du moteur, bloquant (DEC-108) ; ce qui reste à la relecture de conformité est dit |
| `REG-2` une déclaration, une fois | §3.3 : la structure de réglages est la déclaration ; le défaut du code n'existe qu'à cet endroit (le constructeur par défaut de la structure en est tiré) |
| `REG-3` toujours un défaut justifié ; démarrage sans aucun fichier | §3.3 : `origin` obligatoire (mesure, indice de Trillion3D, norme, fait de l'appareil, ou « à mesurer » avec son banc) ; test `starts_without_any_file` |
| `REG-4` fichier, ligne de commande, commande, éditeur : même registre | §3.8 : une seule fonction de validation et d'écriture ; l'éditeur n'a pas d'autre voie que les commandes (P3b) |
| `REG-5` priorité explicite, origine par commande | §3.4, §3.7 |
| `REG-6` validé ; combinaisons invalides détectées et expliquées | §3.8 : bornes à l'écriture ; contrôles de combinaison déclarés par ensemble de réglages, qui nomment les réglages en cause et leurs sources |
| `REG-7` à chaud par défaut ; rechargement ou build déclarés avec la raison | §3.10 : trois moments, et la cible du rechargement ; §3.13 pour le build |
| `REG-8` sans coût : valeurs résolues aux frontières de frame, sans recherche ni verrou ; un changement n'invalide que ce qui en dépend | §3.9, §3.10 : résolues par la tâche de réglages, appliquées à l'étape 1c du pas de chaque monde, figées pour tout le pas |
| `REG-9` découvrable ; l'éditeur tire ses formulaires du schéma | §3.14 |
| `REG-10` reproductible : l'ensemble effectif s'exporte et se réapplique ; chaque banc l'enregistre | `setting.export`, `setting.import` (§9) ; la commande d'un banc enregistre `setting.export` avec ses résultats (§3.14) |
| `REG-11` regroupable : niveaux, profils | §3.5 |
| `REG-12` ouvert aux jeux | §3.3 : un jeu déclare ses réglages par la même macro ; son domaine est le sien (`game.*` ou celui de ses modules) |
| `REG-13` vérifié en CI : défaut, bornes, description, trois surfaces | §12, test C-9 |
| `REG-14` jamais sans effet en silence | §3.8 : avertissement `setting.masked`, qui nomme la source ou le réglage qui l'emporte ; `setting.outweighs` pour une valeur qui en emporte une autre (amendement 45) |

Points que la règle laisse au design :

| Point à trancher | Réponse |
|------------------|---------|
| Format du fichier de réglages, lecture sans blocage | §3.11 : TOML 1.1 par `toml_edit` pour les fichiers de l'auteur (règle 1 de `prep-reglages-formats` tenue : 1 000 clés lues en 0,34 ms pour un budget de 2 ms) ; **JSON pour le fichier du joueur** (règle 2 : `toml_edit` ajoute 161,8 Kio au jeu livré, au-delà de 150 Kio) ; chiffres et sources au §12, « Résultats de `prep-reglages-formats` » ; lecture et écriture en tâche de fond, échange par la tâche de réglages |
| Forme de la déclaration, ce que la compilation vérifie | §3.3 |
| Comment un système reçoit ses valeurs sans recherche par nom | §3.9 |
| Comment s'exprime la dépendance entre un réglage et ce qu'il invalide | §3.10 : par la structure que lit le consommateur, les bits par champ, et une étiquette de coût déclarée (`rebuilds`) |
| Le contrôle des valeurs en dur | §3.15 |
| Frontière entre réglage à chaud et réglage de build, et sa mesure | §3.13 |
| Les droits dans un jeu livré | §3.8 : `writer = player` ou `author`, déclaré par réglage ; seuls les réglages « au joueur » s'y changent, par le menu, le fichier du joueur et la ligne de commande (§13, question 4, DEC-108) |

### Décision DEC-105 : le moteur ne suppose jamais la machine

| Ce que la décision demande | Prise en compte |
|----------------------------|-----------------|
| le défaut d'un réglage qui dépend du matériel est une règle, pas un nombre | §3.3 : chaque réglage déclare `machine = none` (un défaut fixe, valable sur toute machine) ou un défaut `derived(…)` (une règle sur les faits) ; la macro refuse un nombre sans `machine = none`, et C-9 liste pour relecture les `machine = none` dont l'origine est une mesure sur la machine de mesure |
| dire ce que la règle donne sur une très petite et une très grosse machine | §3.6 : table de machines synthétiques, évaluée en CI pour tous les réglages (test `resolves_on_synthetic_machines`) ; `setting.machine.check` rend la même table pour un projet |
| suivre le matériel quand il change en marche | §3.6 : un fait qui change (cœurs disponibles, mode d'énergie, état thermique, mémoire permise, pression mémoire ; en P2 l'écran et le GPU) recalcule les défauts `derived` qui le lisent et les conditions de plateforme, et prévient les consommateurs comme pour une écriture |
| ce qui ne se mesure que sur la machine de mesure est conçu pour les autres et le dit | §3.6 : une machine qu'aucun fichier ne reconnaît reçoit les règles ; la reconnaissance par capacité est préférée au nom ; `setting.profile.check` signale un projet qui ne reconnaît les appareils que par leur nom |

### Étude `trillion3d-niveaux-de-rendu.md`

Ses propositions qui touchent le registre : EX-4 (sources ordonnées) → §3.4 ; EX-5 (crochet
seulement sur changement de la valeur résolue) → §3.10 ; EX-6 (validation, refus nommés)
→ §3.8 ; EX-7 (schéma généré et table des écritures par niveau) → §3.14 ; EX-19 (tout
pilotable, y compris le choix de niveau) → §9 ; Q-6 (où persister, une source de
préférences du joueur) → §3.4, §3.11 ; Q-10 (événement quand la mesure change) → §3.6 ;
Q-12 (signaler un réglage sans effet) → §3.8 ; EX-21 (nos noms l'emportent, la
correspondance se fait à l'export) → §8 « Export web », la table relevant d'`export-web.md`.
EX-20 (prouver un niveau par un banc qui l'épingle) porte sur les niveaux eux-mêmes :
`niveaux-de-rendu.md` ; ce design lui fournit `setting.export` et `setting.profile.diff`
(§9). Q-1 et Q-11 sont closes par l'étude elle-même (Q-1 par T3D-5 et DEC-071, Q-11 par
DEC-060) : rien à trancher ici. Les autres (EX-1 à EX-3, EX-8 à EX-18, Q-2 à Q-5, Q-7 à
Q-9) portent sur le contenu des niveaux : `niveaux-de-rendu.md`.

## 3. Architecture

### 3.1 Vue d'ensemble

```text
 déclarations (code)      fichiers (tâches de fond)      faits de la machine      commandes setting.*
 #[derive(Settings)]      projet · plateformes ·         (topologie, énergie,     (`scope = global`)
        │                 profils · utilisateur ·        P2 : GPU, écran)              │
        │                 scènes de chaque monde               │                       │
        ▼                         ▼                            ▼                       ▼
 ┌──────────── t3dd_settings : le registre — UN propriétaire, tenu par le conducteur ────────────┐
 │ déclarations figées · six sources · profils et sélecteurs · faits, limites, défauts dérivés   │
 │ quand quelque chose l'attend : il entre dans le nœud S1 d'UN lot de service, qui résout ce    │
 │ qui a changé et rend une VERSION v : les champs changés, globaux et par monde                 │
 └───────┬───────────────────────────────┬───────────────────────────────┬───────────────────────┘
         │ S1 dépose v dans la file      │ nœud S3 du même lot :         │ setting.changed
         ▼ datée de chaque piste          ▼ settings_changed des modules  ▼ (abonnés externes)
 piste A : frontière du pas suivant, étape 1c : applique v à SES ressources publiées
 piste B : idem, à son propre pas — les systèmes de chaque monde lisent un champ ordinaire
```

Le registre est **une donnée à un seul propriétaire**. Il n'appartient à aucun monde :
`frame.md` fait avancer plusieurs mondes en parallèle, chacun sur sa piste, et deux
frontières de pas peuvent tomber au même instant sur deux workers. Le registre vit donc
avec la façade, **tenu par le conducteur** (`frame.md` §3.5) ; quand une écriture, une
source relue ou un fait nouveau l'attend, il part, possédé, dans le nœud S1 « registre des
réglages » d'**un**
lot de service (`frame.md` §3.8),
comme un monde part dans un lot : à tout instant, un seul code peut l'écrire, et le
compilateur le garantit par la propriété, sans verrou. La tâche rend au conducteur une
**version** numérotée des valeurs changées ; chaque monde l'applique à la frontière de
son pas suivant. Ce qui est lent (lire, analyser, écrire un fichier) se fait dans d'autres
tâches de fond et arrive au registre comme une valeur prête à échanger.

### 3.2 Module au choix ou socle (DEC-101)

`t3dd_settings` et `t3dd_settings_macros` sont du **socle**, toujours présents : `core.md`
§3.2 les y range, et la règle n°4 ne peut pas dépendre d'un choix de projet. Rien n'est
« éteint » : sans écriture, sans fichier qui change et sans fait qui change, le registre ne
fait **aucun travail** par frame (il n'a pas de tâche à lui ; c'est la file de commandes
qui reste vide). Ce qu'il pèse dans un jeu livré est tenu au plus bas : la lecture des
fichiers de l'auteur (`toml_edit`, 161,8 Kio mesurés par `prep-reglages-formats`, §12) est
derrière l'option `author-files`, que la préparation d'un jeu livré éteint ; le jeu livré ne
garde que le lecteur JSON du fichier du joueur (§3.11).

Les réglages d'un **module** suivent l'état du module (`commandes.md` §3.2, `core.md`
§3.7) :

| État du module | Ses réglages | Ce que reçoit l'appelant |
|----------------|--------------|--------------------------|
| absent du projet | **n'existent pas** : ni dans le registre, ni dans le schéma, ni dans les trois surfaces | `command.module_absent`, avec le module et la commande qui l'ajoute (`project.module.add`). Une ligne d'un fichier qui les nomme est **gardée** dans le fichier, non appliquée, et signalée (§3.11) |
| pris, éteint | existent, se lisent, s'écrivent ; `setting.describe` et `setting.get` disent `module_state: off` | l'écriture est faite et rend l'avertissement `setting.module_off` : la valeur prendra effet quand le module s'allumera |
| pris, allumé | existent | le résultat |

Un module éteint ne prend aucune mémoire **à lui** pour ses réglages : sa structure
résolue est tenue par le registre (sa taille, plus un en-tête de version et de bits
changés : `[à mesurer : bench/reglages, scénario « gel », mémoire par ensemble]`), et n'est
publiée dans le monde que quand le module démarre (§3.9).

### 3.3 La déclaration

Un réglage se déclare **une fois**, comme un champ d'une structure Rust, dans la crate qui
s'en sert. La structure **est** ce que lisent les systèmes (§3.9) : il n'y a pas de
seconde définition à tenir à jour.

```rust
/// Shadow map settings of the `shadow` module.
#[derive(Settings, Reflect)]
#[reflect(name = "shadow.settings", version = 1, default)]   // `default`: the Default that `Settings` generates
#[settings(domain = "shadow", group = "shadow_budget", check = shadow_settings_valid)]
pub struct ShadowSettings {
    /// Edge length of the shadow atlas: a rule on the memory the GPU may use, never a number.
    #[reflect(range(256..=16384), unit = "px")]
    #[setting(default = derived(atlas_edge_rule, reads = ["gpu.memory_bytes", "memory.allowed_bytes"]),
              origin = "fact: gpu.memory_bytes (P2), memory.allowed_bytes",
              sources = "project, platform, user, session", writer = player,
              takes_effect = reload(module, reason = "the atlas is allocated when the module starts"))]
    pub atlas_size: u32,

    /// Cascades of the directional light, per world. A quality choice the player tunes; what
    /// a weak device can afford is bounded by a device limit, not by this default.
    #[reflect(range(1..=8), unit = "cascades")]
    #[setting(default = 4, machine = none,
              origin = "reasoning: a visual choice, not a capacity; device limits bound it",
              scope = track, sources = "project, platform, scene, user, session", writer = player)]
    pub cascades: u8,
}

/// Workers of the frame family (ordonnanceur.md): a rule on the machine, never a number.
#[derive(Settings, Reflect)]
#[reflect(name = "task.settings", version = 1, default)]
#[settings(domain = "task", group = none)]
pub struct TaskSettings {
    /// Workers that run the frame graph.
    #[reflect(range(0..=4095), unit = "workers")]
    #[setting(default = derived(frame_workers_rule, reads = ["cpu.levels"]),
              origin = "fact: ordonnanceur.md §3.3", sources = "project, platform, user, session",
              writer = author)]
    pub frame_workers: u32,
}
```

| Élément | Sens | Vérifié par |
|---------|------|-------------|
| nom | `domaine.chemin`, d'après `domain` et le nom du champ ; une structure imbriquée ajoute un segment (`shadow.cascade.split`) ; grammaire de `commandes.md` §9.3 (minuscules, chiffres, `_`, segments par `.`, 64 caractères au plus) | la macro ; le registre au gel (unicité, domaine possédé par le module ou le socle) |
| type | une liste fermée : `bool`, entiers de 8 à 64 bits, `f32`, `f64` (finis), un choix (énumération qui dérive `SettingChoice`), `SettingText` (texte borné), `SettingList<T>` (liste bornée d'éléments d'un type admis), petits vecteurs de `t3dd_math`, réglage à clé (`KeyedSetting<T>`, ci-dessous) ; **depuis la seconde passe** (DEC-181) : **`Rate`**, la cadence rationnelle de `core.md` (`core-L1`), écrite `"24000/1001"` ou `120` (qui vaut 120/1), bornée par deux cadences (`range("1/1"..="1000/1")`), comparée exactement (jamais en flottant), et **`ColorSpace`**, le choix d'espace colorimétrique de `core.md`, dont la liste des valeurs est celle du type ; et la **forme facultative `Option<T>`** (seconde passe, demandée par `frame.md` pour `frame.output.rate_hz`, « vide, ou une `Rate` ») sur tout type de la liste sauf `SettingList<T>` (une liste vide le dit déjà), `KeyedSetting<T>` et une autre forme facultative (pas d'`Option<Option<T>>`) : la valeur **vide** (`None`) est une vraie valeur, qu'une source peut poser et qui bat les sources plus faibles, à ne pas confondre avec une entrée **absente** (la source ne dit rien, la suivante décide ; `setting.reset` retire l'entrée). Texte : la valeur vide s'écrit `{}` (table en ligne vide) dans un fichier TOML, `null` en JSON (fichier du joueur, commandes, MCP, UTCP) ; une valeur présente s'écrit comme son type. Schéma : `anyOf` du schéma du type et de la forme vide (`{"type": "null"}` pour JSON, une table sans clé pour TOML) ; les bornes, les choix et l'unité ne portent que sur la valeur présente. Un défaut, fixe ou dérivé, peut être vide ; une règle dérivée rend alors `None` | la macro refuse tout autre type, et en particulier tout type à mutabilité intérieure (cellule, atomique) : la lecture d'un champ est une lecture ordinaire (§3.9) ; tests `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values`, `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` (L1) |
| `default` | une valeur en Rust dans l'attribut ; ou `by_host(development = …, shipped = …)` (selon le profil de lancement de `core.md`, `HostProfile`) ; ou **`derived(fonction, reads = [faits ou réglages])`** : une fonction pure des faits de la machine (§3.6) **et d'autres réglages** (par exemple `frame.sim.max_ticks_per_job = auto` = `catchup_span_ms` × `rate_hz`, `frame.md` §9), qui déclare ce qu'elle lit ; un défaut qui ne lit que des réglages, aucun fait, se déclare `machine = none` ; les dépendances entre réglages ne forment jamais de cycle (refusé au gel, avec le cycle nommé) ; son suivi et sa prise d'effet sont au §3.10. Le défaut s'écrit **une seule fois**, ici : la macro en tire le `Default` de la structure, et la réflexion le reprend par `#[reflect(default)]` au lieu d'en recevoir un second (accordé : `ecs.md` remplit `TypeDesc::default_value` à partir du `Default` du type) | la macro ; C-9 : le défaut tient dans les bornes pour chaque profil d'hôte et **pour chaque machine synthétique** de §3.6 |
| `machine` | **DEC-105.** Un défaut fixe (`default = 2048`) n'est admis qu'avec `machine = none` : l'auteur déclare que la bonne valeur ne dépend pas de la machine (une taille de format, un délai d'interface, un choix de qualité que le joueur règle). Un réglage qui dépend du matériel (nombre de threads, taille d'une réserve proportionnelle à la mémoire ou aux cœurs, alignement, taille d'un bloc liée au cache) a un défaut `derived(…)`, jamais un nombre. Un réglage à défaut dérivé accepte, dans toute source, la valeur réservée `auto`, qui veut dire « la règle » à cette position (`task.frame_workers = "auto"` dans un fichier de plateforme qui voudrait revenir à la règle au-dessus du projet) | la macro : un défaut fixe sans `machine = none` ne compile pas ; C-9 liste à part, pour la relecture de conformité, chaque `machine = none` dont l'origine est une mesure sur la machine de mesure (la preuve que la valeur ne dépend pas d'elle est alors à écrire) |
| `scope` | `global` (défaut) : une valeur pour tout l'hôte ; `track` : une valeur **par monde** (piste de `frame.md`), qui peut différer d'un monde à l'autre et qui seule admet la source « scène » (§3.4) ; `output` (seconde passe) : une valeur par étage de sortie ; `user` (troisième passe) : une valeur **par profil d'utilisateur**, sans source scène (§3.4) | la macro : la source `scene` sans `scope = track` ne compile pas ; `scope = user` avec la source `scene` non plus |
| `simulation` | drapeau facultatif : la valeur change le résultat de la simulation (cadence des pas, constantes de physique, quotas des actions de jeu). Au rejeu, sa valeur vient du relevé, jamais de la machine qui rejoue (§3.10) ; un tel réglage ne peut avoir un défaut dérivé que si son relevé l'impose ; **depuis DEC-136**, il est forcément `scope = track` (deux canaux d'un même serveur peuvent avoir leurs règles) et, dans un monde client, sa valeur est **imposée** par le monde qui fait foi (§3.17) | la macro (`simulation` sans `scope = track` ne compile pas) ; le test de rejeu de `frame.md` ; `mirror_track_simulation_settings_imposed` ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un drapeau voisin, `admin`, marque un réglage qui accorde des portées, lève une confirmation, décide d'où viennent ces valeurs, choisit un programme que le moteur lance ou choisit un fichier que le moteur écrit sans que la porte en voie le chemin (amendement 24 point 1) |
| `origin` | d'où vient le défaut : `measure: <banc et fichier de résultat>`, `trillion3d: <étude, section>` (indice permis, T3D-9, jamais une valeur établie venir d'Unreal), `standard: <norme ou API>`, `fact: <fait>`, `reasoning: <phrase>`, ou `to_measure: <banc>` | la macro (forme) ; C-9 (présence) ; le rapport de chaque chantier liste les `to_measure` restants |
| bornes | `#[reflect(range(..))]` pour un nombre (bornes incluses, toujours deux), les variantes pour un choix, `#[reflect(length(..))]` pour un texte ou une liste, `#[reflect(pattern = "…")]` pour un texte : ce sont les **attributs de la réflexion** (`ecs.md` §3.14), les mêmes que pour les arguments des commandes : une seule syntaxe, une seule source pour la validation et le schéma ; `t3dd_settings` n'en a pas de second. **Une borne qui est un fait de la machine** (la mémoire permise) n'est pas une borne de la réflexion, fixée à la compilation : elle s'écrit dans l'attribut du réglage, `fact_limit(max = "memory.allowed_bytes")` (ou `min`), et c'est une **limite de l'appareil** (§3.6), qui resserre la plage déclarée sur cette machine sans la remplacer (amendement 20 point 13) | la dérivation `Settings` refuse un nombre sans `range` dans la réflexion, et `fact_limit` sans côté, avec un côté deux fois, un nom hors de la grammaire, sur un réglage à clé ou fixé par le build ; le gel refuse un fait inconnu ou un réglage qui n'est pas un nombre |
| `unit` | `#[reflect(unit = "…")]`, dans la liste fermée d'unités de la réflexion ; `"none"` explicite pour une grandeur sans unité | idem, pour un nombre sans unité |
| description | le commentaire de documentation du champ, en anglais, écrit pour un auteur et pour un agent ; il entre au niveau « textes » de la réflexion (`ecs.md` §3.14) | la macro : absent ou vide, ne compile pas. Un jeu livré sans le niveau « textes » garde ses réglages, sans leurs descriptions (`setting.describe` le dit) |
| `sources` | les sources où une valeur peut être posée (§3.4), au moins une autre que le défaut ; sinon c'est une constante, pas un réglage | la macro |
| `writer` | `player` : le joueur d'un jeu livré peut le changer (sources utilisateur et session) ; `author` : seulement l'auteur (projet, plateforme, scène, et session dans un hôte de développement). Aucun défaut : chaque réglage le déclare | la macro ; §3.8 |
| `takes_effect` | `next_boundary` (défaut), `reload(<cible>)` ou `build` ; la cible d'un rechargement est `resource("<nom>")`, `scene`, `module` ou `host` (§3.10) ; un rechargement ou un build porte sa raison (`reason = "…"`) | la macro : `reload` et `build` sans raison ne compilent pas |
| `group` | le groupe de niveau de rendu auquel le réglage appartient (§3.5), au niveau de la structure ou du champ ; `group = none` explicite pour un réglage qu'aucun niveau ne touche | C-9 ; `setting.profile.check` |
| `rebuilds` | facultatif : ce qu'un changement fait refaire (`pipelines`, `gpu_memory`, `scene_projection`…) ; publié au schéma et dans le plan d'un essai à blanc | relecture |
| `check` (structure) | une fonction pure qui valide une combinaison de champs et rend une erreur qui nomme les champs en cause (REG-6) | §3.8 |
| `since`, `renamed_from`, `deprecated` | version d'apparition ; ancien nom (migration des fichiers, §3.11) ; remplaçant et échéance | la macro ; le registre (un ancien nom ne peut pas être aussi un nom courant) |
| `only_in` (seconde passe, DEC-144) | `development`, `test` ou `all` (défaut), comme la marque d'un module (`core.md` §3.2) : un réglage de débogage déclaré par une crate du socle n'existe que dans les sorties qui le nomment | la macro ; C-9 les liste par sortie ; `project.module.check_presence` vérifie qu'un réglage `development` n'est pas dans une sortie « production » |

**Pourquoi un mot de plus sur chaque réglage (DEC-105).** Coût : `machine = none` à écrire
sur chaque réglage à défaut fixe, c'est-à-dire la plupart. Gain : un nombre relevé sur la
machine de mesure ne peut plus devenir, sans que personne l'ait décidé, le défaut de
toutes les machines ; l'oubli ne compile pas, et le mensonge (`machine = none` sur un
réglage qui dépend du matériel) se voit dans la liste que C-9 donne à la relecture. Sans
l'attribut, la règle de DEC-105 ne tiendrait que par la relecture, réglage par réglage :
c'est retenu. Premiers concernés, à reprendre dans leurs tables (§13) : `task.*` (nombre de
workers, plafond de service, participants), `memory.*` (tailles de blocs liées à la page et
au cache), `ecs.chunk.*` (taille d'un bloc liée aux caches), `journal.thread_ring_records`
et tout ce qui est « par cœur » ou « par Gio ».

**Réglage à clé.** Quelques réglages existent une fois par élément d'un ensemble connu au
démarrage : le niveau de journal par canal (`journal.level.<canal>`, `core.md` §9), l'état
initial par module (`module.<nom>.initial_state`). Ils se déclarent une fois, avec le nom
de l'ensemble (`keys = "journal_channels"`), et le registre crée au gel un réglage par clé
présente. Le champ de la structure est un `KeyedSetting<T>` : un tableau de taille fixée au
gel, indexé par l'identifiant de la clé, lu comme un tableau.

**Le défaut est dans le code, et nulle part ailleurs.** La macro produit le constructeur
par défaut de la structure à partir des attributs `default` ; aucune autre copie du défaut
n'existe (pas de « valeur du fichier par défaut » qui pourrait diverger, `AUT-F23`).
Démarré sans aucun fichier, le moteur tourne sur ces défauts (REG-3), et ce sont eux que
les consommateurs reçoivent à leur démarrage (§3.10).

**Qui peut déclarer.** Toute crate de couche 1 ou plus, et tout jeu (REG-12), y compris
`t3dd_tasks` et `t3dd_ecs` : elles dépendent de `t3dd_settings`, qui ne dépend ni de l'une
ni de l'autre (graphe de `ecs.md` §3.1 : `t3dd_settings` ← `t3dd_reflect`, `t3dd_command`).
Les crates de couche 0 (`t3dd_alloc`, `t3dd_journal`, `t3dd_collections`, `t3dd_topology`)
ne peuvent pas dépendre du registre : leurs réglages sont déclarés par la façade
(`t3dd_engine`) dans un ensemble à elle, qui leur passe des valeurs ordinaires à leur
démarrage et à chaque changement (accordé : `core.md`, `EngineCoreSettings`, §13). Le nom reste celui du
domaine de la crate (`journal.thread_ring_records`).

**Le même chemin sert à `t3dd_command`** (`P1-lots.md` §4 point 20 ; accordé avec `core.md`
§3.7 et §9). `t3dd_settings` dépend de `t3dd_command` : la crate des commandes ne peut donc
pas dépendre du registre, bien qu'elle soit en couche 1. Ses réglages (`command.*`, `job.*`,
`event.*`, `persist.*` et les autres domaines que `commandes.md` §9.4 range dans
`t3dd_command`) sont déclarés par la façade (`t3dd_engine`, lot `core-L7`), avec la même macro,
dans un ensemble à elle, **`CommandCoreSettings`**, à côté d'`EngineCoreSettings` ; la façade
les passe en valeurs ordinaires à `t3dd_command` : **`CommandSettingsValues` à sa
construction**, puis **en marche par `Registry::apply_settings`**, appelé depuis
`settings_changed` (nœud S3 du lot de service, §3.10), comme pour les crates de couche 0
(accordé avec `commandes.md`). Rien dans ce design ne s'y oppose : la règle est « qui ne peut pas dépendre du
registre passe par la façade », pas « la couche 0 seulement » ; le nom reste celui du domaine ;
C-9 les voit comme les autres (§3.15). Les crates qui peuvent dépendre de `t3dd_settings` sans
cycle déclarent les leurs elles-mêmes : les réglages `link.*` par `t3dd_link` ; ceux de l'outil
(`http.*`, `mcp.*`, `utcp.*`, `cli.*`) par l'outil (accordé avec `commandes.md`).

**Ce que la macro produit** (rien n'est construit par réflexion à l'exécution, appel par
appel) : une table statique de déclarations (`SettingSetDecl`) qui nomme le
`&'static TypeDesc` de la réflexion pour chaque champ, le `Default` de la structure, une
fonction qui écrit un champ par son index et une qui le lit, toutes deux par un `match` sur
l'index, sans recherche par nom ; une constante par champ
(`ShadowSettings::ATLAS_SIZE : SettingRef`) pour qu'un code de jeu ou un test désigne un
réglage sans écrire son nom en texte. **Aucune dérivation `serde`** : un fichier de
réglages se lit et s'écrit par les descripteurs (§3.11).

### 3.4 Les six sources

Une valeur peut venir de six sources, du plus faible au plus fort. **L'ordre est une
constante** : le changer serait changer le sens de tous les fichiers existants, et aucune
source ne s'ajoute ni ne s'insère en cours d'exécution (EX-22).

**Renvoi du 2026-12-03** (amendement 26 ; validé par le mainteneur le 2026-12-03 au questionnaire, « Oui,
ajoute-le », pour son principe ; son texte écrit par l'architecte en brouillon, sa validation revient à
l'agent qui conduit, DEC-233) : une septième source, **Global** (`all_projects` dans le code), entre le défaut
déclaré et le projet ; l'ordre relatif des six ne change pas ; une résolution parcourt quatorze positions.

| Rang | Source | Qui l'écrit | Où elle vit | Persistance |
|:---:|--------|-------------|-------------|-------------|
| 1 | **défaut déclaré** | le code (moteur ou jeu) | la déclaration (§3.3) | livrée avec le binaire |
| 2 | **projet** | l'auteur du jeu | `settings/project.toml` du projet | versionnée avec le projet |
| 3 | **plateforme** | l'auteur, par famille d'appareils | `settings/platforms/<nom>.toml` du projet ; appliqués quand leurs conditions sur les faits de l'appareil tiennent, dans l'ordre écrit par le projet (§3.6) | versionnée avec le projet |
| 4 | **scène** | l'auteur de la scène | dans le document de scène racine **de chaque monde** (`scene.md`) ; seulement pour les réglages `scope = track` | dans la scène |
| 5 | **utilisateur** | le joueur, ou l'utilisateur de l'éditeur | un fichier local, hors du projet (§3.11) | sur sa machine |
| 6 | **session** | la ligne de commande, les commandes, l'interface | en mémoire ; une entrée peut viser un monde (`nom@piste`, réglages `scope = track`) | perdue à la fermeture, sauf `setting.save` |

**Plusieurs mondes.** `frame.md` fait avancer plusieurs mondes, chacun sur sa piste (le
jeu, un aperçu, en P3b le monde de l'éditeur et celui du mode Play, une piste d'essai).
Deux sortes de réglages :

| Portée | Une valeur pour | Sources | Exemples |
|--------|-----------------|---------|----------|
| `global` | tout l'hôte | défaut, projet, plateforme, utilisateur, session | `task.*`, `memory.*`, `link.*`, `journal.*` |
| `track` | chaque monde | les six ; la scène est celle du document racine **de ce monde** ; en session, une entrée `nom@piste` bat l'entrée commune `nom` pour ce monde seulement | `frame.sim.rate_hz`, `frame.time_scale` (`frame.md`), les réglages de rendu d'un monde (P3) |

**Par sortie** (seconde passe, DEC-181, `etude-usages-hors-jeu.md` §9.6). Un écran à 120 Hz, un
mur d'écrans à 60, un casque à 90, un flux vidéo à 24000/1001 : plusieurs **étages de sortie** de
`frame.md` (l'autre architecte), chacun à sa cadence. Une troisième portée, `scope = output`, donne
une valeur **par étage de sortie**, comme `track` en donne une par monde : mêmes sources que
`global` (pas la scène), une entrée de session peut viser une sortie (`nom@output:<sortie>` ;
`nom@track:<piste>` est l'adresse longue d'une piste, `nom@<piste>` reste sa forme courte), une
sortie qui naît reçoit la résolution de tous les réglages `output`, une sortie qui disparaît rend
ses entrées. La version qui en sort est appliquée par le propriétaire de l'étage, à sa propre
frontière, par le même `SettingsPublisher` (§3.10). Ce que `frame.md` y range (la cadence d'une
sortie en `Rate`, `frame.sim.rate_hz` devenu une `Rate` par piste) est à lui ; ce design en donne
le mécanisme. Tests `output_scope_resolves_per_output`, `output_born_gets_resolution` (L1).

Accord avec `frame.md` fini (§3.16, point 5), vérifié mot à mot :

| Ce que `frame.md` emploie | Ce que ce design en dit |
|---------------------------|-------------------------|
| adresse `nom@output:<étage>` (`frame.output.rate_hz@output:wall`) | une entrée de session pour cet étage seulement ; elle bat l'entrée commune `nom` pour lui, comme `nom@piste` pour un monde ; `<étage>` est le nom donné à `add_output_stage` |
| l'étage principal `main` « se lit sans adresse » | l'entrée commune `nom`, sans adresse, vaut pour **tout** étage qui n'a pas d'entrée à lui, donc pour `main` quand il est seul ; `nom@output:main` est admis et le vise seul ; une **lecture** sans adresse (`setting.get`) rend une ligne par étage vivant, comme pour `track` (§9) |
| « un étage applique la version de réglages de sa portée au début de chaque image » | la frontière d'un étage est le début de son image : il y prend la dernière version publiée pour lui, sans attente ni verrou (§3.10) ; une valeur posée pendant une image vaut à l'image suivante de cet étage |
| le **maître de phase**, `frame.output.phase_master` (`main` par défaut) | un réglage de portée **`global`**, pas `output` : il n'a qu'une valeur pour l'hôte, de type nom d'étage ; le registre le type comme un nom et ne sait pas quels étages vivent : un nom qui ne désigne aucun étage vivant est accepté (l'étage peut naître ensuite) ; c'est `frame.md` qui le dit dans `frame.status` et prend `main` en attendant |
| la portée des réglages `frame.output.*` | `scope = output` pour ceux qui ont une valeur par étage (cadence, D, cas `auto`) , comme le porte la table des réglages de `frame.md` (§9, `frame.output.rate_hz` en portée `output`) |

Tests de plus (L1) : `output_common_entry_applies_to_every_stage` (l'entrée sans adresse vaut pour
`main` et pour un second étage sans entrée ; `nom@output:wall` ne change que `wall` ; une lecture
sans adresse rend deux lignes) et `unknown_output_address_refused` (`nom@output:absent` rend
`setting.unknown_output` ; une adresse `@output:` sur un réglage `global` rend
`setting.not_per_output`).

**Par utilisateur** (troisième passe ; T-UI-7, T-JEU-12, DEC-192, DEC-206). L'accessibilité (taille de
texte, contraste, vision des couleurs, réduction du mouvement, sous-titres) et les cartes d'entrées
appartiennent à **une personne**, pas à la machine ni au monde : deux joueurs sur un même écran ont
chacun les leurs. Une quatrième portée, **`scope = user`**, donne une valeur **par profil
d'utilisateur**. C'est **la seule** portée « de la personne » du moteur : la portée « joueur » de
l'étude du code de jeu (cartes d'entrées, accessibilité des entrées) et la portée « utilisateur » de
l'étude de l'interface (T-UI-7) sont celle-ci, sous un seul nom.

- **Un profil** est une identité locale de personne (`UserProfileId`, un nom stable écrit par le jeu ou
  par la plateforme : le compte de la console, l'utilisateur du système, un profil créé dans le
  menu) ; un hôte en tient plusieurs à la fois (écran partagé), chacun lié à un ou plusieurs joueurs
  (`PlayerId`, `commandes.md` §3.16) par le module qui les crée (P2, P7).
- **Sources** : défaut déclaré, projet (le défaut du jeu), plateforme, **utilisateur** (un fichier par
  profil, dans le dossier de l'utilisateur, §3.11 : `users/<profil>.json`) et session ; ni la scène ni
  un monde. Adresse d'une entrée de session : `nom@user:<profil>` ; sans adresse, une entrée vaut pour
  tout profil qui n'a pas la sienne ; une lecture sans adresse rend une ligne par profil vivant, comme
  pour `track` et `output`.
- **Lue de la plateforme au premier lancement.** Un réglage `user` peut avoir un défaut dérivé de
  **faits d'accessibilité de la plateforme** (`platform.a11y.text_scale`,
  `platform.a11y.high_contrast`, `platform.a11y.reduce_motion`, `platform.a11y.captions`, lus au
  démarrage et à leur changement, §3.6 ; table par plateforme, §3.19). À la **création d'un profil**,
  ces valeurs dérivées sont **écrites** dans son fichier comme valeurs de départ : le jeu les garde
  ensuite stables, et le joueur les change dans le jeu. `setting.user.follow_platform` (booléen,
  défaut `false`, `machine = none` ; raison : un réglage qui change seul pendant une partie surprend ;
  à `true`, le profil suit la plateforme tant que la personne n'a rien posé) le change.
- **Les défauts** des réglages d'accessibilité sont les minimums de la ligne directrice Xbox XAG 101
  (taille de texte) et 102 (contraste) et des Game Accessibility Guidelines, cités par T-UI-7 et
  DEC-192 : ils se déclarent à P3b et P6b, avec `origin = "standard: …"`, valeurs relues sur les textes
  publiés ; P1 ne pose aucun nombre.
- **Dans un jeu livré**, ces réglages sont `writer = player` : les seuls que le joueur change (§3.8).
- **Coût éteint** : sans profil créé, la portée n'a aucune entrée ; une lecture d'un réglage `user`
  est un champ de la copie publiée du profil, comme toute lecture (§3.9).

Tests (L1) : `user_scope_resolves_per_profile` (deux profils, une entrée commune et une entrée
`@user:p2` ; chaque profil lit sa valeur), `user_profile_starts_from_platform_facts` (des faits
d'accessibilité synthétiques ; un profil créé les écrit dans son fichier ; un changement de fait
ensuite ne change rien tant que `setting.user.follow_platform` est faux), `unknown_user_address_refused`
(`setting.unknown_user`, `setting.not_per_user`).

Un réglage global ne peut pas venir d'une scène : deux mondes ouverts en même temps
pourraient en donner deux valeurs, et aucune règle ne départagerait sans dépendre de
l'ordre d'ouverture. La clé suffixée que proposait `frame.md` (`frame.sim.rate_hz@apercu`)
est retenue, comme **adresse** d'une entrée de session et d'un résultat de lecture, pas
comme nom d'un réglage : le registre ne crée pas un réglage par piste, il garde, pour un
réglage `track`, une entrée de session par piste qui en a une. Une piste qui naît reçoit la
résolution de tous les réglages `track` pour elle (sa scène, ses entrées) ; une piste qui
meurt rend ses entrées.

**Une règle de composition, la même partout.** Dans chaque source autre que le défaut, il y
a deux sortes d'entrées : des **valeurs directes** (`shadow.atlas_size = 1024`) et des
**choix** de profil (un sélecteur posé à une valeur, §3.5). Les valeurs d'un profil choisi
dans une source prennent place **juste sous les valeurs directes de cette même source**, et
au-dessus de tout ce que les sources plus faibles apportent. Les profils choisis par
défaut (la valeur déclarée d'un sélecteur) se posent sur les défauts déclarés. D'où les
douze positions qu'une résolution parcourt, de la plus forte à la plus faible :

```text
 session : directes (d'abord nom@piste, puis nom) ▸ session : profils choisis
 utilisateur : directes ▸ utilisateur : profils choisis
 scène : directes ▸ scène : profils choisis
 plateforme : directes ▸ plateforme : profils choisis
 projet : directes ▸ projet : profils choisis
 défaut : profils choisis par défaut ▸ défaut déclaré
```

Conséquences, écrites pour qu'un auteur les devine :

- **Une valeur posée à la main bat toujours un profil choisi au même endroit.** Choisir un
  niveau ne réécrit jamais ce qu'on a posé à la main (contraire du piège « réglage sans
  effet » de Trillion3D, étude §4.4) ; retirer la valeur directe laisse reparaître celle du
  niveau.
- **Le choix du joueur bat ceux de l'auteur** pour ce que l'auteur lui laisse (`writer =
  player`) : un joueur qui baisse les ombres voit l'effet. Ce qui doit protéger la machine
  est une **limite** (§3.6), pas une valeur ; ce qui fait l'ambiance d'une scène est
  déclaré `writer = author` et le joueur ne peut pas le toucher. Ce rang de l'utilisateur
  au-dessus de la scène est décidé par le mainteneur (§13, question 1, DEC-108).
- **La plateforme bat le projet** : un fichier de plateforme précise le projet pour une
  famille d'appareils. **La scène bat la plateforme** : ce qu'une scène pose lui est
  propre.
- **La ligne de commande et les commandes battent tout** (session), y compris un fichier
  relu plus tard (Q-17).
- **Pas de source qui va et vient.** Un module ne pose aucune valeur dans la source d'un
  autre : il ne déclare que ses propres réglages. S'il veut qu'un réglage d'un autre
  module change quand on le prend, il livre un **profil**, que le projet choisit
  explicitement (`setting.project.set`), visible dans le fichier et dans la provenance.
  Deux modules ne peuvent donc jamais se disputer un réglage selon leur ordre de
  chargement (`AUT-F28`, CL-27).

**Pourquoi six, et pas seize.** Les seize rangs que la spec relève (INV-11) mélangent trois
choses : qui décide (code, projet, appareil, joueur, session), comment un jeu de valeurs
s'applique (niveaux de qualité, profils, fragments, aperçu, valeurs temporaires) et ce qui
protège la machine. Ici, « qui décide » donne six sources ; « comment un jeu de valeurs
s'applique » est la règle des profils, la même dans chaque source ; « ce qui protège la
machine » devient des limites (§3.6). Un aperçu d'une autre plateforme n'est pas une
source : c'est une résolution faite avec d'autres faits (§3.6). Une valeur temporaire est
une valeur de session qu'on retire (`setting.clear`).

### 3.5 Profils et sélecteurs

Un **profil** est un jeu nommé de valeurs, écrit dans un fichier de données (§3.11) :

```toml
format = "t3dd.settings.v1"

[profiles.shadow_budget.small]
extends = "mid"                     # optional: one parent, its values below ours
"shadow.atlas_size" = 1024
"shadow.cascades" = 2
```

Un **sélecteur** est un réglage de choix dont chaque valeur nomme un profil. Choisir un
profil, c'est **écrire un réglage** (`setting.set {name: "shadow_budget", value: "small"}`) :
le choix a donc des sources, une provenance, des bornes (les profils qui existent) et une
notification, comme tout réglage. Il n'y a pas de commande à part pour « appliquer un
profil », ni de mécanisme de restauration.

| Règle | Ce qu'elle garantit |
|-------|---------------------|
| Un sélecteur actif choisit **un** profil ; le profil entre dans la source d'où vient la valeur effective du sélecteur (§3.4) | un seul niveau actif par groupe, et le choix le plus fort gagne comme une valeur |
| Un réglage déclare son **groupe** (§3.3) ; les profils d'un sélecteur de groupe ne peuvent poser que des réglages de ce groupe | deux groupes ne se chevauchent jamais : pas de conflit à résoudre (Q-14) ; un réglage « rangé ailleurs que son sujet » (Trillion3D, étude §8, piège 7) est refusé au chargement ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : un réglage marqué `admin` ne prend aucune valeur d'un profil, libre ou de groupe (amendement 24 point 6) |
| Un sélecteur **global** a des profils qui posent les sélecteurs de groupe (eux-mêmes déclarés dans le groupe du sélecteur global) ; les sélecteurs forment un graphe sans cycle, vérifié au chargement | un niveau global, des groupes réglables un par un par-dessus (EX-2 de l'étude) ; le joueur choisit « bas » puis remonte un groupe : le groupe le garde (valeur directe du même rang, au-dessus du profil global) |
| `extends` : un parent au plus, ses valeurs sous celles de l'enfant ; profondeur bornée par réglage ; parent inconnu ou cycle : erreur au chargement, avec la chaîne | `AUT-F31`, INV-13 tenu sans ses cas silencieux |
| **Profils libres** (non rattachés à un groupe : un mode de démonstration, un réglage de banc) : un sélecteur booléen par profil (`profile.demo_mode`) ; deux profils libres qui posent le même réglage sont refusés au chargement, sauf si l'un déclare `after = ["autre"]` | Q-14 : la préséance est écrite, jamais tirée de l'ordre d'arrivée |
| Un profil se **décrit** (`setting.profile.describe` : valeurs, parent, groupe, fichier), se **compare** à un autre (`setting.profile.diff`), et l'état d'un sélecteur dit quels groupes s'écartent du profil global (`setting.selector.list`) | EX-20 : l'effet de chaque niveau est lisible pour tous les groupes ; plus d'état « personnalisé » opaque (`AUT-F30`) |

Les **niveaux de rendu** de P3 sont exactement cela : un sélecteur global, un sélecteur par
groupe, des profils livrés avec le moteur, modifiables par le projet (un profil du projet
de même nom remplace celui du moteur, avec un avertissement au chargement qui le dit).
Leur nombre, leurs noms, leurs groupes et leurs valeurs sont à `niveaux-de-rendu.md`. Les
**profils d'appareil** sont les fichiers de plateforme (§3.6).

Un profil se crée, se modifie (valeurs, `extends`, `after`), se vide et se retire par
commande (`setting.profile.create`, `set`, `clear`, `remove`, §9), dans le fichier qui le
porte, avec la même validation qu'une écriture (§3.8) ; un profil livré par le moteur ou par
un module n'est jamais modifié en place : la commande écrit dans le projet un profil de
même nom, qui le remplace.

### 3.6 Faits, machines inconnues et limites (DEC-105)

**Le moteur ne suppose jamais la machine.** Tout ce qui dépend du matériel se tire de
**faits** lus sur la machine au démarrage et relus quand ils changent ; un nombre relevé
sur la machine de mesure n'est qu'un exemple de ce qu'une règle donne.

**Les faits** sont des valeurs lues, jamais écrites par un auteur. Chacun a un nom, un
type, un fournisseur, et dit s'il peut changer en marche. La liste suit la topologie de
`ordonnanceur.md` §3.3, **par niveaux de cœurs, quel qu'en soit le nombre** (un, deux,
trois ou plus), jamais « performance » et « efficacité » comme deux cases fixes :

| Fait | Type | Fournisseur | Change en marche ? |
|------|------|-------------|:---:|
| `os`, `os.version`, `arch` | texte, version, texte | façade (`core.md`) | non |
| `os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir` | chemin, ou absent : les dossiers de l'utilisateur que le système définit — configuration (macOS : `~/Library/Application Support` ; Windows : `%APPDATA%` ; Linux : `$XDG_CONFIG_HOME`, sinon `$HOME/.config`), données (`~/Library/Application Support` ; `%LOCALAPPDATA%` ; `$XDG_DATA_HOME`, sinon `$HOME/.local/share`), cache (`~/Library/Caches` ; `%LOCALAPPDATA%` ; `$XDG_CACHE_HOME`, sinon `$HOME/.cache`), exécution (`$TMPDIR` ; `%LOCALAPPDATA%` ; `$XDG_RUNTIME_DIR`). Lus une fois au démarrage, par la bibliothèque standard (variables d'environnement et dossier personnel), sans `unsafe`. **Absent** quand le système n'en donne aucun : une règle qui le lit rend alors un chemin vide, et chaque consommateur refuse d'écrire avec son propre code (`persist.no_data_dir` de `commandes.md`) ; pour `setting.user_file`, le fichier utilisateur n'est ni lu ni écrit, et `setting.file.list` le montre sans chemin | façade (`core.md`) | non |
| `cpu.model` | texte | `t3dd_topology` | non |
| `cpu.levels` | liste, du niveau le plus rapide au plus lent : pour chacun, `name`, `available` (unités que le processus a le droit d'utiliser : mode d'énergie, masque d'affinité, quota), `max`, `l1d_bytes`, `l2_bytes`, `cores_per_l2` | `t3dd_topology` (`CpuTopology`) | oui (`available`) |
| `cpu.allowed_units`, `cpu.quota` | entier ; fraction de temps processeur accordée au processus (conteneur, système) | idem | oui |
| `cpu.occupied_units` | entier : unités que des threads du moteur attachés ou dédiés occupent pendant une frame (`DuringFrame`, `ordonnanceur.md` §3.19) ; **0 en P1** (aucun thread ne le déclare), à partir de P2 selon les threads de la présentation | `t3dd_tasks` (accepté, demande d'`ordonnanceur.md` `13a337d`) | oui (un thread attaché qui arrive ou part) |
| `cpu.available_total` | entier : somme des `available` | idem | oui |
| `cpu.throttled` (troisième passe ; **fait dérivé**, ci-dessous) | booléen : vrai quand la boucle témoin de la sonde de vitesse est plus lente que sa **référence** d'un facteur au moins égal à `task.throttle.slowdown_factor`, pendant `task.throttle.confirmations` sondes de suite, ou, quand `task.throttle.confined_probes` vaut N > 0 (coupé par défaut, §3.20), quand les N dernières sondes sont toutes plus lentes que `task.throttle.release_factor` fois la référence ; il redevient faux après autant de sondes sous le seuil de retour distinct `task.throttle.release_factor` ; la référence est **la meilleure durée vue**, qui ne remonte jamais ; la sonde (`task.throttle.probe_iterations` tours) tourne sur **un worker de frame au repos, juste avant qu'il ne s'endorme**, jamais chez le conducteur, et **jamais quand une exécution est ouverte** (un pas, une image ou un lot de service lancé et pas fini) ; le fait devient **absent dès que la dernière sonde est plus vieille que `task.throttle.max_probe_age_ms`** ; **bloquée et dite** là où l'horloge est trop grossière (`clock.resolution_ns`) et dans le navigateur ; avec `task.throttle.probe = off`, le fait est absent et la sonde ne coûte rien ; événements `task.throttled` et `task.unthrottled` (`ordonnanceur.md` §3.25, point 3) | la **façade** (`core-L7`), lue depuis `t3dd_tasks` (`ordonnanceur-L2`) : `t3dd_tasks` garde l'état de la sonde (hystérésis, confirmations, âge) dans une **valeur atomique** ; la façade la lit à son point de service et n'écrit le fait dérivé au registre **que lorsqu'il change** (§3.10) ; le registre ne recalcule que les défauts `derived(…)` qui le lisent | oui |
| `cpu.level_ratio` (passe de cohérence du 2026-11-19, demande d'`ordonnanceur.md` §3.25 point 3) | réel, ou **absent** : le rapport de vitesse entre le niveau de cœurs le plus rapide et le plus lent, **mesuré au démarrage** là où le système ne donne pas la capacité des niveaux (macOS, iOS, iPadOS), par la **méthode saturée avec la boucle de la sonde**, **la même que celle du banc** `prep-ordonnanceur` (partie Aprobe, `threshold.level_ratio_measure` de sa fiche ; préparation de la validation, DEC-223) : hors de toute frame, **un participant par cœur physique permis** quand la topologie distingue cœurs et fils matériels (`cpu.levels`, `ordonnanceur.md` §3.3 : deux fils d'un même cœur se ralentiraient l'un l'autre et formeraient un groupe qui n'est pas un niveau), sinon un par processeur logique permis, et `task.topology.get` le dit (`level_ratio_hardware_threads_not_told`) ; partis ensemble, ils rejouent la boucle témoin entière jusqu'à une **échéance commune**, `task.throttle.level_calibration_ms` après que tous sont prêts (la place de leurs durées est réservée avant le départ : rien n'est alloué pendant que tous les cœurs tournent, `ordonnanceur.md` §3.25 point 3). Puis, **dans cet ordre** : (1) **les boucles interrompues sont retirées d'abord** : la durée attendue d'une boucle est **la plus grande des médianes des participants qui ont gardé au moins `task.throttle.level_least_durations` durées** ; une durée au-delà de `task.throttle.level_interrupt_factor` fois cette durée attendue est une interruption (le fil a perdu son cœur des millisecondes, quand la boucle dure quelques microsecondes), retirée et comptée ; prendre la plus grande de ces médianes laisse à un niveau lent toutes ses durées, si lent soit-il, même visité par un fil que le système déplace d'un cœur rapide vers un cœur lent, et un participant qui n'a rendu qu'une ou deux longues durées ne fixe pas la limite de tous ; sans ce retrait, une traîne de boucles interrompues (une machine chargée) capterait la coupure ; (2) les durées restantes se coupent en **autant de groupes que de niveaux lus** (`cpu.levels`), deux quand les niveaux ne sont pas lus, par la coupure qui laisse le moins de dispersion dans chacun, sur le logarithme (un partage optimal sur une dimension, `ordonnanceur.md` §3.25 point 3) ; (3) le rapport est celui de la médiane du groupe le plus lent à celle du groupe le plus rapide. **Absent**, chaque raison dite et gardée : si **aucun participant n'a gardé `level_least_durations` durées** (pas de durée attendue, donc pas de rapport : raison `no_participant_at_least_durations`) ; si le groupe le plus lent et le plus rapide ne se séparent pas au-delà du bruit (la règle commune de DEC-103 sur leurs médianes et leurs écarts interquartiles, et le cas de l'horloge ; deux niveaux voisins presque égaux n'empêchent pas la mesure) ; si un participant n'a gardé aucune durée (les participants ne couvrent plus tous les cœurs permis, ou tous les processeurs logiques quand cœurs et fils ne se distinguent pas) ; si **la mesure a été coupée** (un lot posé pendant qu'elle tournait) ; ou si la sonde est éteinte ; **son absence se voit** : `setting.fact.list` le montre absent avec sa raison, et, tant que `task.throttle.level_ratio` n'est pas posé par l'auteur, la sonde de bridage est bloquée (`cpu.throttled` absent, raison `level_ratio_unmeasured` dans `task.topology.get`), sans repli chiffré ; jamais lu là où la capacité est donnée ; mesuré au démarrage, hors de toute frame, après l'étalonnage de la rotation et jamais avec lui ; après une relecture de la topologie qui change un fait, **remesuré seulement quand rien n'est en vol**, et **coupé dès qu'un lot est posé** (le fait n'est alors pas changé, la mesure se retente à l'intervalle de relecture suivant) : en jeu, la remesure n'aboutit donc pas, elle aboutit **en pratique au chargement suivant** (`ordonnanceur.md` §3.25 point 3, §9) ; d'ici là, l'ancien fait reste | `t3dd_tasks` le mesure et en tient la valeur ; la **façade** (`core-L7`) l'écrit au registre, comme `cpu.throttled` ; ce n'est **pas** un fait dérivé : il n'est pas recalculé quand un réglage change ; `level_calibration_ms`, `level_interrupt_factor` et `level_least_durations` disent comment la mesure se fait, et un changement de l'un d'eux vaut à la **prochaine mesure** | oui (remesuré quand rien n'est en vol, après une relecture de la topologie qui change un fait) |
| `clock.resolution_ns` (troisième passe) | entier : la résolution de l'horloge monotone (`core.md`), lue au démarrage ; la sonde de bridage est bloquée là où elle est trop grossière pour mesurer sa boucle témoin (le navigateur, où l'horloge est volontairement arrondie) | façade (`core.md`) | non |
| `cpu.cache_line_bytes`, `memory.page_bytes` | entiers | `t3dd_alloc` (une seule lecture, `core.md` §6.3) | non |
| `memory.total_bytes` | entier : mémoire physique de la machine | `t3dd_alloc` (`read_machine_memory_facts`, `core.md` §3.7) | non |
| `memory.allowed_bytes` | entier : mémoire que **le processus** a le droit d'utiliser : la plus petite de la mémoire physique et d'une limite posée au processus (limite de mémoire du groupe de contrôle sous Linux, limite d'un objet de tâche sous Windows, non lue en P1 faute d'interface sûre : la mémoire physique, et `memory.status` le dit ; sous macOS, aucune limite par processus n'est exposée : la mémoire physique) ; **c'est ce fait, jamais `memory.total_bytes`, que lit une règle « par Gio »** | `t3dd_alloc` (accordé, `core.md` `ee9006c` §6.3), relu à l'intervalle de la pression | oui (une limite de conteneur peut changer) |
| `memory.pressure` | choix (`normal`, `warning`, `critical`) : la pression mémoire que le système annonce | `t3dd_alloc` (la lecture de `core.md` §6.4 : `pressure()`, événement `memory.pressure.changed`), relu à son intervalle `memory.pressure.poll_interval_ms` | oui |
| `power.low_power_mode`, `power.thermal_state` | booléen, choix (`cool`, `warm`, `hot`, `overheat`) : l'échelle thermique à nous (`ordonnanceur.md` §3.23), sur laquelle chaque plateforme range ses propres niveaux | `t3dd_topology` | oui |
| `host.kind`, `host.profile` | choix | façade | non |
| `host.caller_may_wait` (troisième passe, DEC-215) | booléen : le fil qui appelle le moteur peut-il attendre ? Faux sur le fil principal d'un navigateur (les deux chemins de l'export web) ; vrai partout ailleurs (`commandes.md` §3.18.8) | façade | non |
| `memory.returns_to_system` (troisième passe, DEC-215) | booléen : la mémoire rendue revient-elle au système ? Faux pour la mémoire de WebAssembly, qui ne rétrécit jamais ; `World::trim` le lit (`ecs.md` §3.22.8) | `t3dd_alloc` (`core.md`) | non |
| `device.class` (troisième passe, DEC-215) | choix : `desktop`, `laptop`, `console`, `handheld`, `tablet`, `phone`, `browser` ; il fixe le plafond du budget mémoire (`memory.budget_bytes`, `core.md`) ; la ligne par plateforme est au §3.19 | façade, ou donné par l'hôte (un kit de console, la page d'un navigateur) | non |
| `memory.copy_saturation_threads` (troisième passe) | entier, ou **absent** avant sa mesure : le nombre de fils au-delà duquel une copie en mémoire n'accélère plus (la bande passante sature) ; la règle du défaut de `frame.publish.threads` le lit avec `task.frame_workers` et `cpu.levels`, et prend tant qu'il manque les unités disponibles du niveau le plus rapide, bornées par les workers de frame | mesuré par une **tâche de fond** de la boucle au **premier démarrage** sur une machine, publié par la façade ; c'est une mesure, pas un réglage : rangé **par machine** dans le dossier de cache de l'utilisateur (`os.user_cache_dir`), **jamais** dans le cache du projet ni dans un fichier versionné ; sans ce dossier, la valeur ne vit que le temps du processus et se remesure au lancement suivant ; un changement de topologie (`task.topology.changed`) rend le fait absent et relance la mesure | oui (il apparaît quand la mesure finit, disparaît quand la topologie change) |
| `gpu.*`, `display.*` (P2), `machine.index` (mesure de la machine, P3) | — | leurs designs | oui |

La façade réunit les faits du socle avant le gel ; un fournisseur qui relit un fait qui a
changé (relecture de la topologie en tâche de service, toutes les 2 s par défaut,
`task.topology.changed`, `ordonnanceur.md` §3.3 et §3.15 ; la mémoire permise et la
pression mémoire relues par `t3dd_alloc` à l'intervalle de `core.md` §6.4 ; en P2
un écran débranché ; en P3 une mesure qui arrive) le pousse au registre comme un
changement (§3.10) ; accordé avec `core.md` et `ordonnanceur.md` (la relecture est une tâche
de service, jamais faite par le conducteur, `frame.md` §3.8).

**Un fait dérivé** (troisième passe, forme choisie pour `cpu.throttled`). Un fait reste une valeur
**lue, jamais écrite par un auteur** : aucun fichier, aucune commande `setting.*` ne le pose. Mais un
fournisseur peut **classer** sa mesure par des seuils qui sont des réglages à lui : c'est un **fait
dérivé**, déclaré comme tel, avec la liste des réglages qu'il lit (`cpu.throttled`, tenu par
`t3dd_tasks` et écrit au registre par la façade, lit les réglages `task.throttle.*`), comme `memory.pressure` est un classement que le système fait de sa propre
mesure. Deux règles le tiennent : (1) le fournisseur seul l'écrit, d'après sa mesure et ces
réglages, et `setting.fact.list` dit lesquels ; (2) au gel, le registre **refuse un cycle** : un
réglage dont la règle dérivée lit un fait dérivé ne peut pas être l'un des réglages que ce fait lit
(`setting.fact_cycle`, avec le chemin). Publier le rapport de vitesse brut comme fait et faire de
`cpu.throttled` une règle a été écarté : le passage au vrai demande `k` sondes de suite et un seuil de
retour distinct, donc un état gardé entre deux relectures, qu'une règle dérivée, fonction pure des
faits, ne porte pas. Test `derived_fact_cycle_refused` (L1).

**Une machine forcée : un seul mécanisme.** Pour jouer sur la machine de mesure ce que
les règles donneraient sur une autre (un cœur, trois niveaux, 256 participants), il y a
**un** moyen : des **faits donnés**. Au lancement, `setting.facts_override` (un fichier de
description de faits, au format des machines synthétiques ; `writer = author`, sources
projet et session, `reload(host)`) ou `--fact` ; en marche, `setting.fact.simulate`. La
façade construit alors la topologie de l'ordonnanceur à partir des faits donnés
(`CpuTopology::from_description`, `ordonnanceur.md` §3.21) au lieu de la lire. Le réglage
`task.topology.override` que proposait `ordonnanceur.md` devient ce réglage-là : il ne
faut pas deux façons de mentir au moteur sur la machine, dont l'une échapperait aux
réglages dérivés (tranché par l'accord final, point 7). `setting.fact.list` et
`task.topology.get` disent si les faits sont lus ou donnés.

**Les défauts dérivés suivent les faits.** Un défaut `derived(f, reads = [...])` est
calculé au gel, puis **recalculé chaque fois qu'un des faits qu'il lit change** : seuls les
réglages qui lisent ce fait sont recalculés, et les consommateurs sont prévenus comme pour
une écriture. C'est ainsi que le nombre de workers suit un mode basse consommation sans
redémarrer : le fait `cpu.levels[i].available` baisse, `task.frame_workers = auto` donne
moins, la façade le passe à `Scheduler::apply` (`ordonnanceur.md` §3.15), qui retire des
workers sans immobiliser les autres. Une fonction dérivée est pure, totale (elle rend une
valeur pour tout jeu de faits, y compris un niveau vide ou un fait absent) et ne lit que les
faits qu'elle déclare (vérifié dans les builds de test). Si elle rend une valeur hors des
bornes, la valeur est ramenée dans les bornes, l'erreur `setting.derived_out_of_bounds` part
au journal, et le test des machines synthétiques échoue.

**Un fichier de plateforme** porte ses conditions sur les faits, des valeurs, des choix de
profil et des **limites**. Les conditions portent **de préférence sur des capacités**
(cœurs disponibles, mémoire, niveaux, indice mesuré, en P2 la carte graphique et ses
fonctions), qui reconnaissent une machine sortie après le jeu, plutôt que sur des noms :

```toml
format = "t3dd.settings.v1"

[match]                                     # every condition must hold
os = "macos"
"memory.allowed_bytes" = { max = 17179869184 }
"cpu.available_total" = { max = 8 }

[values]
"shadow.cascades" = 3

[select]
"example_level" = "light"                   # names of the real selectors belong to niveaux-de-rendu.md

[limits]
"shadow.atlas_size" = { max = 4096 }        # bounds every source on this device
```

**Une machine qu'aucun fichier ne reconnaît** (une puce sortie après le jeu, un système
inconnu) ne reçoit pas un profil vide, contrairement au profil créé pour un nom inconnu
(CL-32) : elle reçoit le **projet** et les **défauts**, dont les défauts dérivés calculés
sur **ses** faits. Pour qu'un jeu choisisse seul un niveau de rendu sur une machine jamais
vue, un **sélecteur peut avoir un défaut dérivé** : `example_level` de `default =
derived(level_from_capabilities, reads = ["cpu.levels", "memory.allowed_bytes", "gpu.*",
"machine.index"])` ; la règle est à `niveaux-de-rendu.md` (P3), le mécanisme est ici.
`setting.profile.check` dit d'un projet :

- quels fichiers de plateforme ne portent des conditions que sur des noms (`cpu.model`,
  `os.version` exacte) : avertissement « un appareil sorti après le jeu ne sera pas
  reconnu ; préférez une condition sur ses capacités » ;
- quels sélecteurs ont un défaut fixe sans fichier de plateforme qui le complète pour
  toutes les machines synthétiques : avertissement ;
- pour chaque machine synthétique ci-dessous, quels fichiers de plateforme s'appliquent et
  quels réglages en sortent (`setting.machine.check`, la même table pour un projet).

**Les machines synthétiques (la preuve).** Le test `resolves_on_synthetic_machines` résout
**tous** les réglages de toutes les crates du moteur, pour les trois compositions de modules
du test de parité, sur chacun de ces jeux de faits, et aux deux profils d'hôte :

| Machine synthétique | Faits posés |
|---------------------|-------------|
| un cœur | un niveau, 1 cœur disponible, 1 Gio |
| deux cœurs | un niveau, 2 cœurs, 2 Gio |
| quatre cœurs, un niveau | un niveau, 4 cœurs, 4 Gio |
| la machine de mesure | deux niveaux (8 et 4), 96 Go (`docs/regles/08-machine-de-reference.md`) : un exemple, pas une cible |
| trois niveaux | 2 + 4 + 4 cœurs, caches différents par niveau |
| 64 cœurs | un niveau, 64 cœurs, 256 Gio |
| 192 cœurs, deux niveaux | 128 + 64 cœurs, 1 Tio |
| peu de mémoire | quatre cœurs, 512 Mio |
| conteneur étroit | hôte de 64 cœurs et 256 Gio ; le processus n'a droit qu'à 2 unités (`cpu.allowed_units`), un quota de 0,5, et 512 Mio (`memory.allowed_bytes`) : toute règle « par cœur » ou « par Gio » doit donner la petite machine, pas l'hôte |
| pression critique | la référence, `memory.pressure = critical` ; puis retour à `normal` en marche |
| basse consommation | deux niveaux dont le plus rapide n'a que 2 cœurs disponibles sur 8 |
| surchauffe | la référence, `power.thermal_state = overheat` |
| puce inconnue | `cpu.model` jamais vu, capacités ordinaires |
| système inconnu | `os` jamais vu, aucun fait facultatif (ni GPU, ni écran, ni indice) |
| niveau vide | un niveau dont `available` vaut 0 |

Pour chacun : toute résolution réussit ; chaque valeur tient dans ses bornes et dans les
limites qui s'appliquent ; aucun défaut dérivé ne sort de ses bornes ; aucun contrôle de
combinaison n'échoue sur les seuls défauts ; le passage d'une machine à une autre en marche
(fait qui change) donne le même résultat qu'un démarrage direct sur la seconde. La table
est une donnée du test, que chaque design complète quand il ajoute un fait (P2 : GPU sans
mémoire dédiée, écran à 360 Hz…).

- **Ordre** : le projet écrit la liste ordonnée de ses plateformes (`[platforms] order =
  […]`) ; un fichier de plateforme absent de la liste est une erreur. Tous les fichiers
  dont les conditions tiennent s'appliquent, dans cet ordre : sur un même réglage, le
  dernier de la liste l'emporte, et la provenance montre les deux. Jamais l'ordre de
  découverte sur le disque. Créer, retirer, ordonner un fichier de plateforme et écrire ses
  conditions passent par `setting.platform.create`, `remove`, `order.set`, `match.set` et
  `match.clear` (§9).
- **Limites** : une limite resserre les bornes déclarées d'un réglage sur cet appareil.
  Elle vient d'une ligne `[limits]` d'un fichier de plateforme qui s'applique, ou **d'un
  fait** que la déclaration nomme (`fact_limit`, §3.3 : la mémoire permise), lu sur cette
  machine ; plusieurs limites se fondent côté par côté, la plus étroite gagne, et chaque
  côté garde son origine. Elle s'applique à **toutes** les sources. Une écriture directe
  au-delà est refusée (`setting.beyond_device_limit`, avec la valeur, et le fichier et la
  ligne de la limite ou le fait et sa valeur ici) ; une valeur lue au-delà (un fichier,
  une scène, un import de session) est gardée dans sa source et ramenée à la limite, avec
  l'avertissement `setting.clamped` ; la valeur d'un profil au-delà suit
  `setting.profile_limit_policy` (§9). Quand une limite se resserre en marche (un fait qui
  baisse, une plateforme qui commence à s'appliquer), la valeur rangée reste, la valeur
  effective est ramenée, et la série le dit par une note `setting.clamped` ; quand elle se
  relâche, la valeur rangée revient d'elle-même. Un fait absent ne borne rien. Ce qui
  protège la machine ne masque donc plus le choix du joueur : il le borne, et le dit
  (amendement 20 point 13).
- **Faits qui changent** (cœurs disponibles, mode d'énergie, état thermique, mémoire permise,
  pression mémoire ; en P2 un écran
  débranché ; en P3 une mesure qui arrive) : les conditions des fichiers de plateforme et
  les défauts dérivés qui lisent ces faits sont réévalués ; seuls les réglages touchés sont
  recalculés, et les consommateurs sont prévenus comme pour une écriture
  (`setting.fact.changed`, puis `setting.changed` par réglage). Le manque relevé dans
  Trillion3D (un monde ouvert ne relit pas une nouvelle mesure, étude §3.3) n'existe pas.
  **Une baisse s'applique tout de suite, une hausse attend.** Un fait qui retire des moyens
  (cœurs disponibles en baisse, état thermique qui s'aggrave, mémoire permise en baisse,
  pression qui monte) est appliqué dès sa relecture : la machine ne doit pas porter plus de
  workers ou de mémoire qu'elle n'en a. Un fait qui en rend (cœurs qui reviennent, état
  thermique qui s'améliore, pression qui retombe) doit rester stable `setting.fact_settle_ms`
  avant d'être appliqué : un état qui va et vient ne fait pas osciller les réglages, et
  l'oscillation ne coûte que des moyens rendus un peu plus tard.
- **Aperçu d'un autre appareil** : `setting.get {facts: {...}}` résout sans rien appliquer
  (lecture seule) ; `setting.fact.simulate` remplace des faits pour la session, en mode
  développement, et `setting.fact.clear` les rend. Aucune source de plus.

### 3.7 Résolution et provenance

La **valeur effective** d'un réglage est la première trouvée en parcourant les douze
positions (§3.4) de la plus forte à la plus faible, puis bornée par les limites de
l'appareil (§3.6). Un réglage en attente de rechargement a en plus une **valeur qui tourne**
(§3.10).

La **provenance** se calcule à la demande, jamais à l'écriture (rien n'est fait pour la
préparer) :

| Champ rendu par `setting.source.list` | Sens |
|--------------------------------------|------|
| `effective` | la valeur effective, sa position (source, directe ou profil, et lequel par quel sélecteur), son fichier et sa ligne, ou l'invocation de commande qui l'a posée |
| `running`, `pending` | la valeur qui tourne et la cible du rechargement attendu, si elles diffèrent (§3.10) |
| `candidates` | chaque position qui a une valeur, de la plus forte à la plus faible, avec son origine et `masked: true` pour celles qui ne gagnent pas |
| `would_return` | la valeur qui reviendrait si l'on retirait la valeur gagnante (EX-21) |
| `limits` | les limites qui s'appliquent, côté par côté, chacune avec son origine (son fichier et sa ligne, ou le fait et sa valeur sur cette machine), et si la valeur effective a été ramenée |
| `module_state` | absent, éteint, allumé |
| `derived` | pour un défaut dérivé : la règle, les faits lus et leurs valeurs |
| `track` | pour un réglage `scope = track` : la piste demandée (`nom@piste`) ; sans piste, la réponse donne une ligne par piste vivante |

**Déterminisme.** Mêmes déclarations, mêmes fichiers, mêmes faits, même suite de commandes
→ même résultat, quel que soit l'ordre de découverte des fichiers, de démarrage des
modules ou de fin des tâches de fond. Le test `same_inputs_same_result` mélange ces
ordres. **Retirer** une valeur ne restaure rien : comme chaque source garde ses entrées à
part, la valeur suivante reparaît d'elle-même, et rien de ce qu'une source plus forte a
posé entre-temps n'est touché (Q-15).

### 3.8 Écrire : validation, droits, réponses

Tous les chemins d'écriture passent par **une seule fonction** : une commande, une ligne
d'un fichier, la ligne de commande, la valeur d'un profil. Dans l'ordre :

1. **Nom** : connu ? sinon `setting.unknown` (avec au plus `setting.suggestions` noms
   proches, à `setting.suggestion_max_distance` modifications au plus, jamais une variable
   fantôme, `AUT-F20`) ou `command.module_absent` (domaine d'un module que le projet ne
   prend pas, même annuaire que `commandes.md` §3.2.1).
2. **Source** : le réglage admet-il cette source (`sources`) ? sinon
   `setting.source_not_allowed`, avec les sources admises.
3. **Droits** : dans un jeu livré, seules les sources utilisateur et session existent en
   écriture, et seulement pour les réglages `writer = player` ; sinon
   `setting.not_writable_by_player`. Dans un hôte de développement, tout est inscriptible
   dans les sources admises (**accord en place du 2026-12-01**, écrit par l'architecte, validé par DEC-233 après sa conformité : sauf, par une commande, un réglage marqué `admin` pour qui n'a pas cette portée, dont l'écriture attend une personne ; amendement 24 point 3). Une adresse `nom@piste` n'est admise que pour un réglage
   `scope = track` et une piste vivante (`setting.not_per_track`, `setting.unknown_track`) ; de
   même, une adresse `nom@output:<étage>` pour un réglage `scope = output` et un étage vivant
   (`setting.not_per_output`, `setting.unknown_output`, seconde passe), et une adresse
   `nom@user:<profil>` pour un réglage `scope = user` et un profil vivant (`setting.not_per_user`,
   `setting.unknown_user`, troisième passe).
4. **Type** : la valeur est lue dans le type déclaré, **sans conversion** : `"abc"`, `2.7`
   pour un entier, `"On"` pour un booléen sont refusés (`setting.wrong_type`) ; jamais
   remplacés par zéro (`AUT-F21`, CL-29 ; essai en §3.11).
5. **Bornes** : hors des bornes déclarées → `setting.out_of_range`, avec la plage ;
   au-delà d'une limite d'appareil, d'un fichier de plateforme ou d'un fait →
   `setting.beyond_device_limit` (§3.6), avec la valeur, la limite et son origine. Un
   choix hors de ses variantes → `setting.not_in_choices`, avec la liste.
6. **Réglage de build** : `setting.build_time`, avec la commande qui change la
   configuration du build (§3.13).
7. **Combinaison** : la fonction `check` de l'ensemble, appliquée à la structure résolue
   telle qu'elle serait après l'écriture ; échec → `setting.invalid_combination`, qui
   nomme les autres réglages en cause et leurs sources (REG-6).
8. **Pose** dans la source, puis résolution du seul réglage écrit (§3.7). Selon le
   résultat, l'enveloppe de `commandes.md` §3.5.2 rend :

| Cas | `status` | `result` | `warnings` |
|-----|----------|----------|------------|
| la valeur effective change | `done` | l'état effectif relu : valeur effective et qui tourne, source gagnante | `setting.pending_reload` (avec la cible) si le moment est un rechargement ; `setting.module_off` si le module est éteint ; `setting.lost_at_close` si c'est une valeur de session d'un réglage qui ne prend effet qu'au redémarrage de l'hôte (elle disparaîtra avant d'agir : la réponse dit d'utiliser `setting.save` ou la ligne de commande) |
| la valeur effective était déjà celle-là | `unchanged` | l'état effectif relu | — ; personne n'est prévenu, aucun événement, aucun pas d'annulation |
| la valeur est posée mais **masquée** par une source plus forte | `done` (la source a bien reçu la valeur) | l'état effectif relu, inchangé | **`setting.masked`**, qui nomme la source et la position qui l'emportent, et sa valeur (REG-14) |
| refus (étapes 1 à 7) | `failed` | — | — ; le code d'erreur dit ce qui a bloqué, avec la plage, la limite ou les réglages en cause |

**Renvoi de l'amendement 45** (deux lignes de plus à cette table) : la valeur posée est
**emportée par un autre réglage** de son ensemble (un plancher, un plafond) : `done` ou
`unchanged`, l'état relu avec `outweighed_by`, avertissement `setting.masked` ; la valeur posée
**emporte celle d'un autre réglage** : `done`, l'état relu avec `outweighs`, avertissement
`setting.outweighs`.

Une source plus forte ne provoque jamais de refus : l'écriture plus faible est posée dans
sa source, masquée, et la réponse le dit (ligne « masquée »). Elle reprendra effet d'elle-même
quand la source plus forte sera retirée. Rien n'est jeté en silence, contrairement à la
spec (INV-2, CL-28), où le refus par priorité ne va qu'au journal.

L'**essai à blanc** (`dry_run`, exigé par `commandes.md` §3.6) rend le plan : valeur
effective avant et après, consommateurs prévenus (ensembles et champs), ce qu'ils
refont (`rebuilds`), rechargement attendu.

### 3.9 Lire sans coût

**Ce que coûte une lecture.** Un système lit `settings.atlas_size` sur une
`&ShadowSettings` qu'il tient déjà : **un chargement mémoire d'un champ**, exactement ce
que coûte la lecture de n'importe quelle donnée. Ni verrou, ni opération atomique, ni
recherche par nom ou par index dans une table, ni allocation, ni copie par thread. La
structure ne contient aucun type à mutabilité intérieure (la macro le refuse, §3.3), donc
le compilateur peut garder la valeur dans un registre pour toute la boucle. Obtenir
`&ShadowSettings` coûte ce que coûte l'accès à une ressource de l'ECS (`ecs.md` §3.10),
payé une fois par exécution du système, pas par lecture. **À trancher par la mesure** (points R-M1
à R-M6 du §13, DEC-223) : la copie publiée est le défaut, et le code part avec elle ; le banc
`prep-reglages-lecture` la compare à la lecture d'une constante et à ses rivales (lecture
atomique, verrou, `arc-swap`) ; un écart au-delà du bruit avec la constante se corrige par
amendement.

**Une copie publiée par monde.** Le registre tient la résolution de référence ; chaque
monde (chaque piste) tient, pour chaque ensemble de réglages qu'un de ses systèmes lit, sa
**copie publiée** : une ressource du monde (`ecs.md` §3.10), avec les valeurs globales et
les valeurs `scope = track` résolues **pour ce monde**. Deux mondes qui avancent en même
temps sur deux workers lisent chacun la leur : rien n'est partagé entre eux, donc rien à
protéger.

| Moment | Qui | Ce qui se passe |
|--------|-----|-----------------|
| un monde naît (sa piste aussi) | le nœud S2 du lot de service (`frame.md` `f7c95d5` §3.8), exclusif, qui tient le registre dans l'entrée possédée du lot : après avoir créé le monde, il appelle `track_born(track, scene)` | le registre résout les réglages `scope = track` de la piste (sa scène, ses entrées de session) et rend leurs copies publiées, que la façade insère dans le monde avant son pas 0. S1 ne le peut pas : il passe avant S2 et ne sait pas si la commande qui crée la piste réussira |
| un module démarre | le nœud S3 du lot de service (`install`) | la façade insère dans chaque monde les copies publiées des ensembles du module, faites des valeurs résolues pour sa piste |
| un module s'arrête, ou un monde meurt | S3 pour un module ; S2 pour un monde, qui appelle `track_removed(track)` sur le registre | les copies sont retirées ; le registre retire les entrées et les valeurs de la piste ; leurs textes repartent en tâche de fond |
| une version de réglages v est prête (§3.10) | le **nœud de frontière** du pas suivant de la piste, sur un worker, qui tient le monde en exclusif (`frame.md` §3.7, étape 1c) | il applique à **ses** copies les champs changés que porte v pour cette piste : écriture des champs, marque de version de la ressource (qui réveille les systèmes réactifs), bits des champs changés. Rien d'autre : aucune résolution, aucune recherche |

Dans ce design, « étape 1c » désigne le point (c) du nœud « frontière et horloge » du graphe
d'un pas (`frame.md` §3.7, seconde passe). La mise à jour se fait donc à l'**étape 1c** de
chaque pas, comme `frame.md` le demande, et
non au point de service comme le proposait `ecs.md` : l'étape 1c tient aussi le monde en
exclusif, et elle donne au changement un numéro de pas exact par piste, que le rejeu
reproduit (ci-dessous). Les systèmes du pas k voient la nouvelle valeur ; ceux du pas k−1
ne l'ont jamais vue.

**La préparation du rendu**, qui tourne en même temps que la simulation du pas suivant
(D3), ne lit pas la ressource vivante : à l'extraction, elle copie dans l'emplacement de
la frame en vol les ensembles qu'elle déclare lire, **et seulement ceux dont la marque de
version a avancé** ; sinon elle garde sa copie précédente (accordé : un canal de publication à lui, `frame.md`
§3.9).

**Hors de l'ECS** (l'ordonnanceur, le point d'entrée `link`, les crates du socle), le
module propriétaire reçoit les valeurs à son `start` et à chaque version par l'appel
`settings_changed` (§3.10), au nœud S3 du lot de service, et les range où ses threads les lisent
(par exemple `Scheduler::apply` pour `task.*`, `ordonnanceur.md` §3.15) : c'est son
affaire, avec sa propre structure de données.

L'essai compilé (§3.11) a fait tourner, en Rust sûr, une écriture sur un stockage dense et
une boucle de 1 000 lectures d'un champ : **0 allocation** sous un allocateur de comptage
(`stats_alloc` 0.1.10, dans le seul projet d'essai ; les tests des lots comptent avec les
allocateurs que `core.md` retient par `prep-memoire` : `cap` 0.1.2 pour tout le processus, Q-E1,
et `allocation-counter` 0.8.1 par thread, Q-E2, `core.md` §10 et §12), valeur résolue et notification correctes dans les
cas « changé », « inchangé », « masqué », « hors bornes ».

### 3.10 Changer : un écrivain, des versions, chaque monde à son pas

**Trois moments de prise d'effet, ceux de la règle n°4, pas un de plus.**

| Moment | Sens précis ici | Ce qui le déclenche | Ce qui se lit entre-temps |
|--------|-----------------|---------------------|---------------------------|
| `next_boundary` (« immédiat ») | la valeur est appliquée, dans chaque monde, à l'étape 1c du premier pas qui suit sa résolution ; la simulation de ce pas la voit ; la préparation du rendu la voit à sa prochaine extraction ; un module hors de l'ECS la reçoit par `settings_changed`, au nœud S3 du lot de service qui a produit la version | l'écriture | rien d'autre : la valeur effective est celle qui tourne |
| `reload(cible)` | la valeur est résolue tout de suite, mais le consommateur ne l'applique qu'au prochain chargement de la **cible** : une ressource nommée (`resource("shadow_atlas")`, par exemple un pool qu'on refait), la **scène** du monde, le **module** (arrêt puis démarrage, au nœud S3 d'un lot de service), ou l'**hôte** (le processus) | la cible qui se recharge : à ce moment, le registre fait de la valeur résolue la valeur qui tourne et l'annonce | la valeur qui tourne **et** la valeur en attente, avec la cible (`setting.get`, `setting.pending.list`) : le redémarrage en attente reste lisible, contrairement à CL-33 |
| `build` | la valeur est fixée à la compilation (§3.13) | un nouveau build | la valeur compilée ; une écriture est refusée et dit comment changer la configuration |

Un réglage de rechargement de l'**hôte** posé par la **ligne de commande** prend effet à
ce lancement même, puisqu'elle est lue avant le gel du registre. Un réglage de
rechargement de **module** qu'on veut appliquer tout de suite s'applique en éteignant et
rallumant le module (`module.disable`, `module.enable`, `core.md` §3.7) quand le module le
permet.

**Un défaut `auto` qui lit d'autres réglages les suit.** Quand la valeur effective d'un réglage
lu change, la tâche de réglages recalcule, dans la même version, les défauts dérivés qui le
lisent (dans l'ordre des dépendances, sans cycle) ; seuls ceux-là, et seulement si leur valeur
change, entrent dans la version. Si le réglage lu prend effet par un rechargement, la valeur
dérivée **suit ce rechargement** : elle est calculée sur la valeur en attente, reste en
attente, et devient la valeur qui tourne au même lot de service que lui, jamais avant ; si son
propre `takes_effect` est plus tardif, c'est le plus tardif des deux qui vaut. Exemple, accordé
avec `frame.md` : `frame.sim.rate_hz` prend effet par `reload(resource("track_clock"))`, et
changer la cadence recharge aussi l'anneau des emplacements (`frame.md` §3.6) ;
`frame.sim.max_ticks_per_job = auto` (= `catchup_span_ms` × `rate_hz`), et par lui
`max_backlog_ticks` et `max_pending_ticks`, passent donc à leurs nouvelles valeurs au lot de
service qui pose la nouvelle ancre, en même temps que la cadence. Un défaut dérivé d'un réglage
`simulation` est rejoué comme lui : au rejeu, il est recalculé sur la valeur relevée.

**Un seul écrivain à la fois, sans verrou, sous la direction R1.** Le registre n'est écrit
que par des nœuds exclusifs du lot de service de la piste principale, l'un après l'autre :
S1 pour les valeurs, S2 pour la naissance et le retrait d'une piste (`track_born`,
`track_removed`, `frame.md` `f7c95d5` §3.8) ; le registre est dans l'entrée possédée du
lot, que le conducteur lui donne quand des entrées de réglages attendent ou qu'une piste
naît ou se retire. Direction R1 : le monde part dans un lot possédé, la frontière de
commandes est un nœud exclusif du graphe du pas, le conducteur ne tient le monde qu'entre
deux lots. Les réglages sont **globaux à l'hôte** : ils ne
peuvent pas s'écrire à la frontière d'une piste, puisque deux pistes peuvent passer leur
frontière au même instant. Leur chemin :

| # | Où | Thread | Ce qui se fait |
|---|----|--------|----------------|
| 1 | une commande `setting.*` arrive (surface, interface), ou une source préparée (fichier relu, scène chargée), ou un fait nouveau | thread du point d'entrée, de l'interface ou de la tâche de fond qui a préparé | une commande `setting.*` qui touche le registre est `scope = global` (`commandes.md` §3.15) : elle est **acceptée à la frontière de la piste principale**, où elle prend son pas et son rang dans l'ordre total ; une source préparée ou un fait nouveau entre dans la même file, au même endroit. Les arguments sont déjà désérialisés et validés pour leur forme, hors de toute frame |
| 2 | le **lot de service** qui suit ce lot de la piste principale (`frame.md` §3.8), quand des entrées attendent et que le registre est rentré | un worker, dans le nœud exclusif **S1** « registre des réglages » de ce lot (accord final, point 2 : le conducteur ne fait que décider) | le registre (possédé) entre dans l'entrée possédée du lot avec le lot d'entrées ; le nœud S1 est **la tâche de réglages**, qui écrit les valeurs : il n'y en a jamais deux en même temps, parce qu'il n'y a qu'un registre |
| 3 | la tâche de réglages (nœud S1) | un worker de service | pour chaque entrée, dans l'ordre d'arrivée : validation complète (§3.8), pose dans la source, résolution du seul réglage, comparaison ; puis, s'il y a des changements, une **version** v : pour chaque piste vivante, un tampon de champs changés (valeurs globales et valeurs de cette piste), pris dans une réserve recyclée, **déposé par S1 dans la file datée de la piste**, au premier pas qu'elle n'a pas encore commencé (`frame.md` §3.8) ; les enveloppes de réponse ; les événements |
| 4 | nœud S3 (modules) du même lot de service, puis retour du lot | un worker de service, puis le conducteur | `settings_changed` des modules dont un ensemble a changé tourne au **nœud S3** du lot (`frame.md` `b388049` §3.8 : S1 registre des réglages, S3 modules), après S1, avec son `ServiceContext` (`core.md` §3.7 : jamais sur le thread du conducteur) ; au retour du lot, le registre rentre ; le conducteur ne fait que décider de lancer le lot et de rendre ses sorties, il n'écrit pas le registre et n'appelle aucun module ; les rechargements de module demandés passent au lot de service suivant ; les réponses partent |
| 5 | frontière du pas suivant de chaque piste | le nœud de frontière, sur un worker, monde en exclusif | **étape 1c** : application de v à ses copies publiées (§3.9) ; le tampon vidé retourne à la réserve |

Ce que coûte une écriture scalaire, dans la tâche de réglages : validation, pose dans une
case préallouée, résolution sur douze positions au plus, puis les limites, comparaison ;
**égale : on s'arrête là** — ni version, ni tampon, ni événement, ni réveil d'une piste.
Différente : une entrée de taille fixe dans le tampon de chaque piste concernée, et
l'événement `setting.changed` **s'il a un abonné**. À l'étape 1c : une écriture de champ par
entrée, la marque de version de la ressource, un bit. Budgets proposés : **≤ 1 µs** par
réglage scalaire changé dans la tâche ; **≤ 50 ns** par champ appliqué à l'étape 1c ;
**0 allocation** à l'étape 1c, et **0 allocation dans la tâche pour une écriture
scalaire** en régime établi (tampons recyclés). Une écriture de texte ou de liste alloue
dans la tâche : la valeur neuve est allouée par le thread qui a désérialisé l'appel, puis
clonée une fois par piste qui la reçoit ; l'ancienne repart en tâche de fond
`[à mesurer : banc annoncé bench/reglages]`.

**Les lectures par commande** (`setting.get`, `setting.source.list`,
`setting.pending.list`) passent aussi par la tâche de réglages : elles voient un état
cohérent, sans copie publiée de plus. Latence : jusqu'au lot de service qui suit le lot
de la piste principale, plus la tâche ; attendue sous la durée d'une frame en régime
ordinaire `[à mesurer : bench/reglages, scénario « plusieurs mondes », délai p50 et p99]`. Les métadonnées figées (`setting.list`,
`setting.describe`, `setting.get_schema`) se lisent tout de suite, sans le registre.

**Ce que le relevé de session écrit, pour le rejeu** (`commandes.md` §3.8.2,
`frame.md` §3.11) : chaque entrée de la file des réglages, avec son pas et son rang dans
l'ordre total de la piste principale (`commandes.md` §3.15) et la version v qu'elle a
produite ; pour un fichier relu, l'empreinte de son
contenu ; pour un fait nouveau, sa valeur ; et, **pour chaque piste, le numéro du pas où
elle a appliqué v**. Le rejeu refait les écritures dans le même ordre et force chaque piste
à appliquer v au pas relevé, ni avant ni après : un changement de cadence ou d'échelle de
temps tombe au même pas de chaque monde, quelle que soit la vitesse du rejeu. Les réglages
qui changent le résultat de la simulation se déclarent `simulation` (§3.3) : au rejeu,
leurs valeurs viennent du relevé, pas de la machine qui rejoue ; les autres (nombre de
workers…) se recalculent sur elle, ce que `frame.md` §3.11 admet.

**Un système ne change pas un réglage** (décidé : §13, question 6, DEC-108). Une commande `setting.*` est de portée `global`, pas une commande de
frontière de piste : un système qui en enverrait une ne pourrait pas avoir la garantie de
`frame.md` (« appliquée à la frontière du pas k »), puisque la valeur ne s'applique qu'au
pas où la version arrive. D'où, dans la forme de `commandes.md` (`391a616`, §3.15 et §4) et
d'`ecs.md` (`5734fe3`, §3.8) :

- une commande n'est envoyable par un système que si sa portée est `track` : le trait
  `SystemSendable`, que la macro des commandes implémente **pour elles seules** ;
- `DeferredWriter::send` (le seul moyen qu'a un système d'envoyer une commande) exige ce
  trait : une écriture de réglage envoyée par un système **ne compile pas** ;
- sur les chemins où le type de la commande n'est pas connu à la compilation (un
  identifiant lu dans une donnée, du code de jeu rechargé), le refus nommé
  `command.not_sendable_from_system`.

Ce qui doit changer pendant la partie, sous le contrôle du jeu (une difficulté qui
s'adapte), est une donnée du monde, pas un réglage.

| Qui est prévenu | Comment | Quand |
|-----------------|---------|-------|
| les systèmes d'un monde qui lisent l'ensemble | la marque de version de la ressource : un système réactif tourne au pas où v est appliquée, et lit les **champs changés** (un ensemble de bits par ensemble de réglages, remis à zéro à l'étape 1c suivante) pour ne refaire que ce qui dépend du champ | au pas qui applique v, dans chaque monde |
| le module propriétaire, pour ce qu'il tient hors de l'ECS | `settings_changed(&mut self, set, changed_fields, values)` de son `RunningModule`, au nœud S3 (modules) du lot de service, après S1, avec son `ServiceContext` (`core.md` §3.7) ; jamais sur le thread du conducteur ; accès exclusif à ce qu'il possède (accordé, `core.md` §3.7) | dans le lot de service qui a produit la version, seulement si un de ses ensembles a changé |
| la préparation du rendu | sa copie à l'extraction (§3.9) | à l'extraction suivante |
| les clients externes | le sujet `setting.changed {name, track?, source, cause, version, invocation, old?, new?}` (anciennes et nouvelles valeurs seulement pour les scalaires : la charge reste de taille fixe) ; `cause` : écriture, profil, fait, fichier, limite, rechargement | à la fin du nœud S1, s'il y a un abonné |

**Le démarrage est un changement comme un autre.** Au `start` d'un module, son
`settings_changed` est appelé avec **tous** les champs marqués changés, sur les valeurs
résolues, et ses copies publiées sont faites des mêmes valeurs : il n'existe pas de chemin
où un effet ne serait porté que par un rappel d'écriture et ne tournerait jamais au
démarrage (CL-31, `AUT-F24`). Le test `declared_default_is_running_value` le vérifie pour
chaque ensemble.

**Une bascule de profil** (un sélecteur qui change) recalcule l'union des réglages de
l'ancien et du nouveau profil, listes triées précalculées au chargement : coût
proportionnel à la taille des profils, jamais au nombre total de réglages ni à la longueur
d'une chaîne recalculée en entier. Budget proposé : 200 réglages ≤ 100 µs dans la tâche de
réglages `[à mesurer : bench/reglages]`.

**Une source de fichier relue** est analysée en tâche de fond, comparée à l'ancienne hors
du registre (liste des réglages dont l'entrée change), et **échangée** par la tâche de
réglages : seuls les réglages de la liste sont recalculés. Un fichier enregistré sans
changement donne une liste vide : rien n'est fait. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : relue sans `admin`, une entrée qui changerait un réglage marqué `admin` n'est pas échangée (amendement 24 point 5).

### 3.11 Les fichiers

**Format des fichiers de l'auteur : TOML 1.1** (spécification publiée en décembre 2025,
https://toml.io/en/v1.1.0), identifiant `format = "t3dd.settings.v1"` en tête de chaque
fichier. Choix fait sur les trois critères de DEC-102 (§10), **confirmé par la règle 1 du
banc préparatoire `prep-reglages-formats`** (§12, « Résultats ») : `toml_edit` lit 1 000 clés
en 0,34 ms et 10 000 en 3,5 ms (budgets 2 et 20 ms), change une clé en ne touchant qu'une
ligne pour chaque genre de valeur, et rend la position de chaque valeur et de chaque erreur
de syntaxe. Une clé par ligne, des noms
pointés entre guillemets (`"shadow.atlas_size" = 2048`), triés par le registre quand il
écrit : un changement de valeur est un diff d'une ligne, et deux auteurs qui changent deux
réglages ne se gênent pas à la fusion. **Le fichier du joueur est en JSON** (règle 2 du même
banc, ci-dessous et §12), sous le même identifiant de format, une clé par ligne lui aussi.

| Fichier | Sections | Source |
|---------|----------|--------|
| `settings/project.toml` (projet) | `[values]`, `[select]`, `[platforms] order`, `[profiles.<sélecteur>.<nom>]` | projet |
| `settings/platforms/<nom>.toml` (projet) | `[match]`, `[values]`, `[select]`, `[limits]` | plateforme |
| `settings/profiles/*.toml` (moteur, projet) | `[profiles.<sélecteur>.<nom>]` | profils : n'entrent que par un choix |
| fichier utilisateur, **en JSON** (`settings.json`) | objets `values`, `select`, `meta` (version du jeu, version du format), après la clé `format` | utilisateur |
| un fichier passé à la ligne de commande (`--settings-file`) | `[values]`, `[select]` en TOML (`.toml`), ou `values`, `select` en JSON (`.json`), d'après l'extension ; un jeu livré n'accepte que JSON | session |

**Un seul lecteur de valeurs, dans `t3dd_reflect` (accord final, point 6).** Aucun type de
réglage ne dérive `serde`. Un fichier de l'auteur se lit en deux temps (le fichier du joueur,
en JSON, suit le même schéma avec sa propre syntaxe : ci-dessous) :

1. **la syntaxe** : `toml_edit` analyse le fichier en un arbre où chaque valeur garde son
   **genre** (entier, flottant, booléen, texte, tableau, table) et sa **position** ; c'est
   le même arbre qui sert ensuite à réécrire le fichier sans perdre sa forme ;
2. **le sens** : `t3dd_settings` **parcourt l'arbre** de `toml_edit` et passe chaque valeur,
   avec sa position (`span()`), à **`ReflectReader`** de `t3dd_reflect` (`ecs.md` §3.14 et
   §4, `5734fe3`) : un lecteur à événements, **sans `serde`**, qui vérifie les genres
   strictement (un texte n'est jamais un nombre, un flottant jamais un entier, `"On"` jamais
   un booléen), contrôle les bornes en une passe, résout les alias (variantes d'énumération
   comprises), et rend des erreurs qui donnent le chemin du champ, la plage admise et la
   position. **Exigence** : une erreur par entrée fautive, avec le fichier (ou le document),
   la ligne et la colonne, **sans s'arrêter à la première**. L'écriture d'un fichier de
   l'auteur passe par `Reflect::visit`, puis par l'édition de l'arbre de `toml_edit` ; celle du
   fichier du joueur par notre écrivain JSON (ci-dessous), jamais par `toml_edit`.

Les trois garanties (lecture stricte, position de chaque erreur, réécriture sans perte de
forme, cette dernière pour les seuls fichiers de l'auteur) viennent ainsi d'un seul lecteur de
valeurs, partagé avec les commandes et la scène, et d'un seul analyseur de syntaxe TOML.

**Le fichier du joueur, en JSON (règle 2 de `prep-reglages-formats`).** La règle prenait TOML
par `toml_edit` pour ce fichier si `toml_edit` ajoutait au plus 150 Kio au jeu livré par rapport
à `serde_json` seul ; il en ajoute **161,8 Kio** (165 680 octets ; 168,1 Kio en taille des
sections, §12), lus à la lettre de la demande, comme le mainteneur l'a décidé (2026-11-17,
DEC-126). La règle donne alors JSON, « lu par un analyseur qui garde les
positions (à choisir alors), avec le même lecteur de valeurs et les mêmes contrôles ». Ce
design prend, par la décision du mainteneur du 2026-11-18 (§13, questions 7 et 8, DEC-127) :

1. **la syntaxe** : un **petit lecteur JSON à nous**, dans le module `file` de `t3dd_settings`
   (JSON de la RFC 8259, rien de plus : ni commentaire, ni virgule finale), qui produit
   directement les **événements de valeur** de `ReflectReader` (`ecs.md` §4 : table, clé,
   liste, scalaire avec son genre et son **empan**). Un nombre sans point ni exposant est un
   entier, sinon un flottant (lu par la bibliothèque standard, `str::parse`, exacte) ; une
   **clé écrite deux fois** dans un même objet est une erreur, avec sa position (`serde_json`
   lu dans une table la garde en silence : F7) ; une erreur de syntaxe rend sa ligne et sa
   colonne ; une erreur de sens ne l'arrête pas : toutes les entrées sont lues, une erreur par
   entrée fautive, comme pour TOML. **Profondeur bornée par le schéma** (invariant
   `player_file_depth_within_schema`) : le lecteur garde une pile explicite, sans appel récursif,
   et refuse (`setting.file_invalid`, avec la position) tout objet ou liste plus profond que
   l'objet du fichier plus la plus grande profondeur d'un type de réglage déclaré, calculée au gel
   du registre depuis les descripteurs de la réflexion ; la pile ne dépasse donc jamais cette
   profondeur, quel que soit le texte. Aucune bibliothèque de plus ;
2. **le sens** : `ReflectReader`, le même que pour TOML, les mêmes contrôles ;
3. **l'écriture** : notre écrivain, une clé par ligne dans l'ordre du registre, flottants par
   `zmij` (déjà lié par `serde_json`, retenu par `scene.md`). Le moteur réécrit le fichier
   entier (il n'y a ni commentaire ni mise en forme du joueur à garder : JSON n'a pas de
   commentaires), mais **rien de ce qu'il n'a pas appliqué ne se perd** : toute entrée du
   dernier fichier lu qui n'a pas été appliquée telle quelle est **recopiée à l'identique**
   (son nom et le texte d'origine de sa valeur, par l'empan que rend `ReflectReader`), après
   les entrées appliquées du même objet, dans l'ordre où elle a été lue. Cela couvre le nom
   inconnu, le domaine d'un module absent, le réglage retiré du moteur et la valeur refusée
   (hors type ou hors bornes) : chacune reste dans le fichier, non appliquée, jusqu'à
   `setting.file.migrate` (qui la renomme ou l'abandonne, avec son rapport) ou jusqu'à ce que
   le joueur choisisse une valeur pour ce réglage (la valeur refusée est alors remplacée). Une
   entrée sous un **ancien nom** (`renamed_from`) est appliquée au nouveau nom mais **garde son
   ancien nom** dans le fichier : si le joueur change cette valeur, l'écrivain remplace la valeur
   sous l'ancien nom ; seul `setting.file.migrate` renomme, avec son rapport (table ci-dessous).
   Test : `player_file_keeps_unapplied_entries`.

Ainsi **`toml_edit` n'entre pas dans le jeu livré** : la lecture et l'écriture des fichiers de
l'auteur vivent derrière l'option Cargo `author-files` de `t3dd_settings`, **déclarée comme
réglage de build** `setting.author_files` (§3.13, §9) : vrai par défaut (éditeur, outil
`t3dd`, jeu en développement), mis à faux par la préparation d'un jeu livré, aux deux sorties
« test » et « production » (DEC-113 ; la commande de préparation est à `application-native.md`,
P7), qui construit `t3dd_settings` sans l'option ; le jeu livré lit la table cuite des sources
de l'auteur (ci-dessous) et le fichier du joueur en JSON. **Sans l'option**, les commandes qui
écrivent un fichier de l'auteur (`setting.project.set`, `setting.project.clear`, et les
écritures de `setting.platform.*` et de `setting.profile.*` : `create`, `set`, `clear`,
`remove`, `match.*`, `order.set`) ainsi que `setting.file.reload`, `setting.file.migrate` et
`setting.file.check` visant un fichier `.toml` restent au catalogue et répondent toutes
`setting.author_files_absent`, avec le message « this build reads no author file
(setting.author_files = false); the player file is the only settings file » ; elles ne font
rien d'autre. Les lectures (`setting.profile.list`, `setting.platform.list`…) répondent sur la
table cuite. Sur le fichier du joueur, `setting.file.reload`, `setting.file.migrate` et
`setting.file.check` marchent dans tous les builds. Le poids et la vitesse de notre lecteur ne sont
pas mesurés : `[à mesurer : bench/reglages, scénario « fichier du joueur », octets ajoutés au jeu
livré par rapport à serde_json seul et temps de lecture et d'écriture de 200 clés]` ; seuils
§12.

**Le format commun avec la scène.** `scene.md` (§3.4, §3.16, §10) prend **TOML 1.1** comme ce
design, sous une forme canonique, lu en flux par `toml_parser` ; ce design prend `toml_edit`.
Ce sont deux couches sur **le même analyseur de base** : `toml_edit` 0.25.19 est bâti sur
`toml_parser` 1.1.5 (vérifié par `cargo tree` : une seule `toml_parser`, une seule `winnow`
1.0.5 dans l'arbre). Pourquoi deux couches, et non une :

| | Réglages : `toml_edit` | Scène : `toml_parser` en flux |
|---|---|---|
| taille d'un fichier | quelques dizaines à quelques milliers de lignes | jusqu'à des millions d'objets |
| qui écrit | surtout l'auteur, à la main ; l'outil change une clé à la fois | surtout l'éditeur, en entier, sous une forme canonique |
| ce qu'il faut garder à la réécriture | commentaires, ordre, mise en forme de l'auteur : l'arbre de `toml_edit` le fait | rien de plus que la forme canonique, que l'écrivain de la scène produit seul |
| ce qu'il ne faut pas | perdre une ligne de l'auteur | construire un arbre en mémoire pour 10⁶ objets |

Contrat commun, écrit ici et dans `scene.md` : même version de TOML (1.1) ; mêmes versions
de `toml_parser` et de `winnow`, montées ensemble dans un seul lot : `toml_parser` (et
`toml_writer`) **épinglées** dans `[workspace.dependencies]` sur les versions que tire
`toml_edit`, `winnow` **tenue par `Cargo.lock`** (amendement 2 : aucune crate du moteur ne nomme
`winnow`, elle n'a donc pas de clé à elle ; une clé sans crate qui la prend serait refusée par le
contrôle des entrées citées de `workspace.md` §15.2 ; `Cargo.lock` n'en garde qu'une version,
celle que tire `toml_parser`, et `cargo tree --duplicates` le vérifie à chaque changement) ; même lecteur de valeurs (`ReflectReader`, à qui la scène passe
les événements de `toml_parser` et ce design les valeurs de l'arbre de `toml_edit`) ; même table de réglages
(`[settings.values]` et `[settings.select]` d'une scène ont le sens de `[values]` et
`[select]` d'un fichier de réglages, §3.4). Une scène lit sa table `[settings]` par son
lecteur en flux et me la remet comme une source préparée (ci-dessous) ; ce design ne lit
jamais un document de scène lui-même.

**La source « scène » (ce que `scene.md` demande, §13 de ce design-là).**

- **Seul le document racine d'une piste** porte la source « scène » : c'est la règle de
  `scope = track` de ce design (§3.4), confirmée. Une entrée de la table d'une scène qui vise
  un réglage global est refusée (`setting.source_not_allowed`), gardée dans le document et
  signalée ; les réglages des documents inclus ou instanciés ne s'appliquent pas
  (`scene.settings_ignored`, côté `scene.md`).
- **Validation, une erreur par entrée.** La scène remet sa table `[settings.values]` et
  `[settings.select]` avec, pour chaque entrée, sa position (document, ligne, colonne) ; le
  registre valide chaque entrée par la même fonction que les autres chemins (§3.8) et rend
  une erreur **par entrée** avec cette position. Une entrée refusée n'est pas appliquée ;
  elle reste dans le document, telle quelle (la scène ne réécrit rien). L'entrée d'un
  réglage dont le module est absent est **gardée** et signalée
  (`setting.module_absent_kept`), et reprend effet si le module est ajouté.
- **Quand la table entre dans le registre, et à quel pas elle vaut.**
  - un monde qui **naît** de son document (chargement ou création de la piste) : la table,
    lue et validée par la tâche de fond du chargement, est portée par la commande qui crée la piste
    et donnée à `track_born(track, scene)` par le nœud S2 du lot de service, après qu'il a créé
    le monde (`frame.md` `f7c95d5` §3.8) ; les copies
    publiées du monde en sont faites avant son premier pas : elle vaut **dès le pas 0** ;
  - une table qui **change dans un document ouvert** (`scene.setting.set`, appliquée à la
    frontière de sa piste, ou document racine relu) : la scène en remet la nouvelle version
    comme source préparée dans la file des réglages ; elle est échangée par la tâche de
    réglages au lot de service suivant, et la version qui en sort vaut à l'**étape 1c du
    premier pas de cette piste qui n'a pas encore commencé** ; le pas d'application est
    relevé (§3.10).
- **Ses réglages** (`scene.*`) se déclarent par la macro, à la forme de §3.3 ; `history.*`
  appartient désormais à `t3dd_command` (accord final, point 10) et s'y déclare.

**Ce que l'essai a vérifié** (projet d'essai hors du dépôt, toolchain 1.99.1) :

- **le parcours de l'arbre**, refait pour cette forme dans un projet d'essai qui ne dépend
  que de `toml_edit` (`parse`, `display`, **sans** `serde`) : un lecteur strict d'essai (à la
  place de `ReflectReader`, qui n'est pas encore écrit) reçoit chaque valeur avec la position
  tirée de son `span()` ; il lit `3`, puis refuse `"abc"` (« found string », ligne 3,
  colonne 23), `2.7` (« found float », ligne 4, colonne 17), `"On"` pour un booléen (ligne 5,
  colonne 20) et `99` hors de 1..=8 (ligne 6, colonne 19) : **quatre erreurs, toutes les
  entrées lues**, aucune conversion ;
- `toml_edit` change une clé dans un fichier commenté et rend un texte où seule la ligne de
  cette clé a changé, commentaires et ordre gardés ;
- `toml_parser` (sans son option `unsafe`, que rien n'active), `toml_writer` et
  `toml_datetime` se déclarent `forbid(unsafe_code)` ; `toml_edit` ne contient aucun
  `unsafe` (lu dans leur source) ; chaîne de `toml_edit` sans l'option `serde` :
  `toml_parser` 1.1.5, `toml_writer` 1.2.0, `toml_datetime` 1.1.3, `winnow` 1.0.5,
  `indexmap` 2.14.2, `hashbrown` 0.17.1, `equivalent` 1.0.3 — ni `serde_core` ni
  `serde_spanned` ; `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : `bans ok, licenses
  ok, sources ok`.

**Lire sans bloquer.** Au démarrage, avant la première frame, l'ordonnanceur n'existe pas
encore quand le registre se gèle (`core.md` §3.7 : faits, `EngineCoreSettings`, `declare`,
fichiers et gel, puis ordonnanceur) : la façade lit et analyse donc les fichiers sur son
thread de démarrage, ce qui n'est pas une frame ; ce temps entre dans le seuil
d'avertissement `setting.freeze_warn_ms`. Ensuite, toute lecture (commande `setting.file.reload`, scène
chargée) se fait en tâche de fond et
arrive à la tâche de réglages comme une source prête à échanger (§3.10). Une frame ne lit
jamais un fichier (D13).

**Écrire sans bloquer, sans perdre.** Une écriture de fichier (`setting.user.set`,
`setting.project.set`, `setting.save`…) est une commande de classe `persist` (`commandes.md`
§3.4) : la valeur est posée dans la source par la tâche de réglages, puis le fichier est écrit par
une tâche de fond, dans un fichier temporaire renommé ensuite, la version précédente
gardée par le mécanisme commun de `commandes.md` §3.4.1 (`PersistCtx::replace_file` :
lien dur ou copie, jamais zéro ; `backup.list`, `backup.restore`). Les fichiers de l'auteur sont **édités** par
`toml_edit`, qui garde ses commentaires et son ordre ; si le fichier a changé sur le
disque depuis sa lecture (empreinte de contenu), l'écriture est refusée par
`command.conflict`, avec la commande qui le relit. Le fichier du joueur est réécrit en entier
par notre écrivain JSON (ci-dessus), avec la même copie de la version précédente et le même
contrôle d'empreinte. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : le contrôle d'empreinte manque au travail de `setting.user.save` ; le lot `reglages-ecriture-admin` le code ; une entrée marquée `admin` qu'une relecture a refusée y est écrite telle que le fichier la tient, jamais depuis la mémoire (amendement 24 points 5 et 7).

**Le fichier utilisateur garde des choix, pas des différences.** Chaque valeur que
l'utilisateur a **choisie** y est écrite, même égale au défaut du moment ;
`setting.user.clear` la retire (Q-16, `AUT-F27`, CL-26 dépassé). Il vit hors du projet,
dans le dossier de configuration de l'utilisateur de la plateforme (`~/Library/Application
Support/<studio>/<jeu>/settings.json` sous macOS ; `%APPDATA%` sous Windows ;
`$XDG_CONFIG_HOME` sous Linux), chemin réglable (`setting.user_file`). Un fichier
utilisateur illisible ne fait jamais tomber le jeu : il est signalé, mis de côté sous son
nom suivi de `setting.unreadable_user_file_suffix` et de la date (rien n'est effacé), et le
jeu démarre sur les autres sources.

**Noms inconnus, modules absents, versions** (EX-18, EX-23). À la lecture d'un fichier :

| Ligne | Ce qui se passe |
|-------|-----------------|
| nom inconnu, domaine connu ou inconnu | erreur `setting.unknown` avec le fichier, la ligne, la colonne et les noms proches ; la ligne n'est pas appliquée ; le reste du fichier l'est. Avec `setting.strict_files` (CI), le démarrage échoue ; **renvoi du 2026-12-03** (amendement 26 point 4, validé par DEC-233) : sauf pour le fichier Global, dont une faute n'arrête jamais un démarrage (la CI ne le lit pas, et il ne doit pas empêcher d'ouvrir chacun des projets de la personne) |
| domaine d'un module que le projet ne prend pas | la ligne est **gardée** dans le fichier (jamais réécrite ni effacée), non appliquée, signalée par `setting.file.check` et au journal ; elle reprend effet si le module est ajouté |
| ancien nom (`renamed_from`) | appliquée au nouveau nom ; `setting.file.migrate` réécrit le fichier ; le rapport dit ce qui est renommé |
| réglage retiré du moteur | non appliquée ; le rapport de migration la liste comme abandonnée, avec sa valeur, et la ligne reste dans le fichier tant qu'on ne migre pas |
| valeur hors type ou hors bornes | erreur avec ligne et colonne, la ligne n'est pas appliquée |
| valeur au-delà d'une limite de l'appareil (fichier de plateforme ou fait, §3.6) | gardée dans la source et ramenée à la limite à la résolution, avec `setting.clamped` ; ce n'est pas une ligne refusée : `setting.strict_files` n'arrête pas le démarrage, la CI ne tournant pas sur la machine du joueur ; `setting.machine.check` montre ces valeurs machine par machine |
| `format` plus récent que le moteur | `setting.file_version_too_new` : le fichier n'est pas lu, et n'est jamais réécrit par un moteur plus ancien |

Les fichiers de l'auteur sont édités en place par `toml_edit` : ces lignes y restent d'elles-mêmes.
Le fichier du joueur est réécrit en entier, et tient la même promesse par recopie : chaque ligne
non appliquée de cette table (nom inconnu, module absent, réglage retiré, valeur refusée) est
recopiée à l'identique, et une entrée sous un ancien nom garde ce nom, jusqu'à
`setting.file.migrate` et son rapport (§3.11, « Le fichier du joueur », point 3 ;
`player_file_keeps_unapplied_entries`).

**Dans un jeu livré**, il n'y a pas de dossier de projet : les sources projet et
plateforme et les profils arrivent comme une **table déjà validée** (noms résolus en
identifiants, valeurs typées, positions d'origine gardées pour la provenance), produite au
build ; sa forme cuite est à `assets.md` (P4) et `application-native.md` (P7). Seul le
fichier utilisateur est lu et écrit comme texte par le jeu livré, en JSON, sans `toml_edit`
(option `author-files` éteinte, ci-dessus).

**Partagé ou local** (seconde passe, DEC-145, `etude-equipe.md` §3.6, §4 point 4). Ce que
l'équipe partage se versionne ; ce qui appartient à une personne ne se versionne jamais, sinon il
part dans git et ne s'en retire pas proprement :

| Fichier | Partagé ou local | Où | Dans git |
|---------|------------------|----|----------|
| `settings/project.toml`, `settings/platforms/*.toml`, `settings/profiles/*.toml`, la table `[settings]` d'une scène | **partagés** : la règle du jeu, les choix de l'auteur | le projet | oui ; une clé par ligne, triée, fusionnée par clé (ci-dessous) |
| le fichier utilisateur d'un **hôte de développement** (éditeur, outil, jeu lancé par l'outil) | **local** : les essais d'une personne sur ce projet | `<dossier de configuration de l'utilisateur>/t3dd/projects/<identité du projet>/settings.json`, hors du projet : un projet par fichier, pour qu'un réglage essayé sur l'un ne fuie pas sur l'autre | non |
| le fichier utilisateur d'un **jeu livré** | **local** : les choix du joueur | `<studio>/<jeu>/settings.json` (inchangé) | — |
| l'état de l'éditeur (disposition des fenêtres, derniers fichiers, sélection) | **local**, et **pas un réglage** : un état de l'interface (P3b) | `.t3dd/local/` dans le projet | non : `.t3dd/` est dans le `.gitignore` que `project.create` écrit (`core.md`, DEC-145) |
| le schéma des réglages (ci-dessous) | **dérivé** : il se recalcule | `.t3dd/schema/settings.schema.json` | non |

Test `dev_user_file_is_per_project_and_outside` (L3) : deux projets ouverts l'un après l'autre
gardent deux fichiers utilisateur distincts, aucun sous le dossier du projet.

**Fusionner un fichier de réglages par clé** (seconde passe, DEC-143, `etude-equipe.md` §4 point 5 :
les mêmes règles pour tout fichier de projet versionné). Une clé par ligne ne suffit pas : deux
auteurs qui changent deux réglages **voisins** font deux lignes voisines, que git rend en conflit,
comme deux champs voisins d'une scène. La fonction `file::merge3` (L3) fusionne trois versions d'un
fichier de l'auteur **par nom de réglage** et par section (`[values]`, `[select]`, profils,
plateformes, `[match]`, `[limits]`) : changée d'un côté, elle passe ; changée des deux côtés vers
deux valeurs, la nôtre reste et le conflit est rangé dans une table `[[merge_conflict]]` du même
fichier (`name`, `base`, `ours`, `theirs`), comme le décide DEC-188 (le conflit se garde dans le
fichier, qui reste valide et s'ouvre ; `project.validate` de `commandes.md` §9.2 refuse un projet qui
en garde un) ; le fichier reste du TOML valide, ses commentaires et
son ordre gardés par `toml_edit`. `setting.file.check` liste les conflits restants,
`setting.strict_files` (la CI) refuse un fichier qui en garde, et `setting.project.set` sur le nom
en cause règle le conflit et retire l'entrée. Le pilote de git `t3dd merge-driver` (`commandes.md`
§3.12.1) l'appelle pour un fichier de format `t3dd.settings.v1` ; `setting.file.merge` le fait par
commande. Le fichier du joueur, local, ne se fusionne pas. Tests `settings_merge3_disjoint_keys_clean`,
`settings_merge3_same_key_listed`, `settings_merge3_keeps_comments` (L3).

**Le schéma écrit dans le projet** (seconde passe, T-REG-4, DEC-154, `etude-p1-commandes-reglages-scene.md`
R6). `setting.schema.generate {path?}` écrit le schéma JSON 2020-12 de `setting.get_schema` (§3.14)
dans `.t3dd/schema/settings.schema.json`, à la création d'un projet et à son ouverture par
l'éditeur ; chaque fichier de l'auteur que le moteur crée porte en première ligne la directive
`#:schema ../.t3dd/schema/settings.schema.json` (chemin relatif au fichier ; **renvoi du 2026-12-03**,
amendement 26 point 4, brouillon, à valider par l'agent qui conduit : sauf le fichier Global, hors de tout
projet, pour qui un chemin relatif au projet n'a pas de sens et qui tient des réglages de plusieurs
projets), que `toml_edit` garde aux éditions suivantes : coloration, complétion et erreurs dans tout éditeur de TOML qui la lit
(Tombi : https://tombi-toml.github.io/tombi/docs/json-schema, lu par l'étude). Les fichiers de
l'auteur s'écrivent en TOML 1.0 (comme la scène, `scene.md` §3.4) ; le lecteur accepte le 1.1. Tests
`schema_file_validates_all_shipped_files` (tout fichier livré, dont ceux de `p1-simulation`, valide
contre le schéma écrit, par un validateur JSON Schema de test, `jsonschema`) et
`author_file_written_is_toml_1_0` (L3, L4).

### 3.12 La ligne de commande

`--set nom=valeur` (répétable ; `--set nom@piste=valeur` pour un réglage `scope = track`
et une piste nommée au lancement), `--settings-file chemin` et `--fact nom=valeur` (mode
développement ; c'est ainsi qu'un test lance un hôte sur une machine synthétique, §3.6). Elles écrivent dans la source **session**, avant le gel du registre, dans
l'ordre des arguments, par la même fonction que les autres chemins (§3.8) : une valeur
fausse fait échouer le lancement avec le statut 2 de `commandes.md` §3.12.1 et un message
qui donne la plage admise. Choisir un profil est un `--set` de son sélecteur. La provenance
dit « session, ligne de commande, argument n » (Q-17). Dans un jeu livré, seuls les
réglages `writer = player` sont acceptés (§3.8 ; décidé par le mainteneur, §13, question 4).
`--settings-file` lit le format que nomme l'extension du fichier, `.toml` ou `.json` (casse
ignorée) ; toute autre extension, ou aucune, fait échouer le lancement avec le statut 2 et le
code `setting.file_format_unknown`, dont le message nomme le fichier et les deux extensions
admises (le moteur ne devine pas un format au contenu). Un jeu livré, qui n'a que le lecteur
JSON (§3.11), refuse un fichier `.toml` de la même façon, avec `setting.author_files_absent`.

### 3.13 Les réglages de build

Un réglage de build reste un réglage : déclaré, décrit, borné, lisible par commande ; sa
valeur se change par la configuration du build, jamais en éditant le code. Deux formes :

- un **choix ou un booléen** devient une **option Cargo** de la crate qui le déclare
  (`math.deterministic` → l'option `deterministic` de `t3dd_math`), choisie par le
  manifeste du jeu ;
- une **valeur numérique** est lue à la compilation dans la configuration de Cargo du
  projet (section `[env]`, écrite par la commande `project.build_setting.set` de l'outil
  `t3dd`),
  par `option_env!` et une analyse en fonction constante, avec le défaut déclaré quand
  elle manque. L'essai l'a compilé et lancé sur 1.99.1 : `u32::from_str_radix` est
  utilisable en contexte constant, une valeur fausse arrête la compilation, et Cargo
  recompile la crate quand la variable change (constaté : 4 096 puis 8 192).

Le réglage de build de ce design est **`setting.author_files`** (§9) : l'option Cargo
`author-files` de `t3dd_settings`, vraie par défaut, posée à faux par la préparation d'un jeu
livré (DEC-113, P7), jamais par le manifeste d'un jeu à la main. Il passe au build pour **ce
qu'il retire du jeu livré** (DEC-101 : ce qui ne sert pas n'y est pas), mesuré par F6 de
`prep-reglages-formats` (161,8 Kio dans un programme d'essai minimal, §12), et non pour le coût
d'une lecture chaude : la règle ci-dessous ne s'y applique pas. Il se lit par `setting.get`
comme tout réglage ; l'écrire à l'exécution rend `setting.build_time`.

**La frontière entre chaud et build se mesure** (lue avec DEC-130 : tout gain lisible compte).
Un réglage lu dans une boucle chaude passe au build dès que le banc `bench/reglages`, scénario
« build contre exécution », montre que le lire comme constante est plus rapide que le lire comme
champ **au-delà du bruit du banc** (règle de DEC-103), quelle que soit la taille du gain (par
exemple parce qu'une constante permet de dérouler une boucle ou de retirer une branche). Chaque
forme gagnant sur un point (le champ garde le changement à chaud, la constante la vitesse), on
cherche d'abord à **combiner** les deux, comme DEC-130 le demande : lire le champ une fois avant
la boucle, ou choisir avant la boucle entre deux versions de la boucle compilées pour les valeurs
utiles ; le réglage ne passe au build que si aucune combinaison ne rattrape l'écart au-delà du
bruit. Un écart dans le bruit garde le réglage à chaud, et se remesure. Sans cette mesure, un
réglage est à chaud. L'ancien seuil de 2 % du temps de la boucle, qui protégeait la forme à
chaud, tombe avec DEC-130.

### 3.14 Le schéma : formulaires de l'éditeur, vocabulaire des agents

`setting.get_schema` rend un document **JSON Schema 2020-12** de tous les réglages présents,
**construit une fois** au gel du registre, mis en cache avec son empreinte (comme le
catalogue des commandes) :

- par réglage : le schéma de son type, écrit par le rédacteur de schémas unique de
  `commandes.md` (§3.3.1) à partir des descripteurs de la réflexion et des attributs
  `range`, `length`, `pattern`, `unit` ; puis les métadonnées propres aux réglages, en
  mots-clés d'annotation (`x-t3dd-default` et `x-t3dd-default-origin`, `x-t3dd-sources`,
  `x-t3dd-writer`, `x-t3dd-takes-effect`, `x-t3dd-group`, `x-t3dd-module`,
  `x-t3dd-rebuilds`, `x-t3dd-since`) ;
- l'arbre des domaines et des groupes, qui donne à un formulaire ses sections ;
- les sélecteurs, leurs profils et la **table exacte de ce que chaque profil écrit** (la
  notion de la table des écritures par niveau de Trillion3D, étude §4.5) ;
- deux formes, comme le catalogue des commandes : `index` (noms, types, bornes, une ligne
  de description) et `full` (descriptions complètes), pour que le premier chargement de
  l'éditeur ou d'un agent reste petit (leçon de l'étude : 738 Kio ramenés à 215 Kio en
  séparant les aides).

L'éditeur (P3b) construit tous ses formulaires de réglages depuis ce document, sans
formulaire écrit à la main, et la validation qu'il fait en direct est un `setting.set` en
essai à blanc : il ne peut pas annoncer une borne que le registre n'applique pas. La page
de manuel des réglages (`docs/manual/settings.md`, en anglais) est générée du même
document : l'aide ne peut pas dériver du code (Trillion3D, étude §8, piège 6).

**Reproductible (REG-10).** `setting.export` rend l'ensemble des valeurs effectives avec
leur provenance (format `t3dd.settings.v1`, section `[values]`, plus les faits) ;
`setting.import` le réapplique dans la session. La commande de chaque banc enregistre
`setting.export` à côté de ses résultats ; deux exports se comparent par `setting.diff`.

**Texte non fiable** (seconde passe, DEC-152, T-PIL-5). Une valeur `SettingText` ou une liste de
textes peut venir d'un fichier, d'une scène, d'une session ouverte par un agent : dans les résultats
de `setting.export`, `setting.get`, `setting.source.list` et `setting.list`, chaque valeur de texte
et chaque position de fichier citée sont marquées `untrusted` par le rédacteur de schémas
(`commandes.md` §3.9.4) ; une description de réglage vient du code, jamais d'un fichier. Test
`export_marks_file_texts_untrusted` (L4).

Une borne qui est un fait (`fact_limit`, §3.3) n'entre pas dans `minimum` et `maximum`,
qui restent la plage déclarée : le schéma est figé et vaut pour toutes les machines ;
l'annotation `x-t3dd-fact-limit` nomme le fait, et `setting.describe` dit la limite de
cette machine (amendement 20 point 13).

### 3.15 Aucune valeur de comportement en dur

Deux contrôles, l'un automatique, l'autre humain.

**Automatique : `dev.hardcoded.check`** (commande de l'outillage du dépôt, `xtask`, domaine
`dev`, `commandes.md` §3.14), lancée par `tools/check.sh` et par la CI. Elle analyse le
code Rust du moteur avec `syn` (option `full`, `visit`) et refuse tout **littéral
numérique** en position d'expression, sauf :

| Admis | Pourquoi |
|-------|----------|
| les attributs de déclaration (`#[setting(...)]`, `#[range]`, `#[length]`…) | c'est la déclaration elle-même |
| l'initialiseur d'un `const` ou d'un `static` dont la documentation commence par `Fixed (<sorte>):` avec l'une des quatre sortes de la règle n°4 (`math`, `format`, `standard`, `structure`) et une raison | une constante nommée et justifiée (règle n°4, « Ce qui reste une constante ») |
| les littéraux de la liste admise (`dev.hardcoded.allowed_literals`, défaut `0` et `1`) | un compteur qui démarre, un pas d'index ; pas une valeur de comportement |
| un littéral binaire ou hexadécimal opérande d'une opération de bits | un masque ou un décalage écrit en clair est un invariant de structure lisible |
| le code de test (`#[cfg(test)]`, `tests/`), les bancs et les exemples | hors du moteur livré |

Un tableau de taille littérale dans un type (`[u8; 32]`) doit passer par une constante
nommée et justifiée. **Le contrôle bloque** (DEC-108, question 5) : un littéral refusé fait
échouer l'étape `hardcoded` de `tools/check.sh` et la CI, donc la fusion du lot. Qu'il entre
bloquant dès le lot d'outillage LT de `core.md`, sans période où il ne ferait qu'avertir, est un
choix de l'architecte, conforme à l'option (a) que le mainteneur a retenue, et confirmé par lui
(DEC-224, question 9 (a)). Le taux
de fausses alertes sur le code de P1 se mesure au premier lot qui l'active `[à mesurer :
dev.hardcoded.check sur le code de P1]` ; il ne retarde pas le blocage : une fausse alerte se
lève par une constante nommée et justifiée, ou par la liste admise, qui est un réglage, donc
chaque ajout se discute et se trace.

**Humain : la relecture de conformité** garde ce qu'un outil ne peut pas juger : une
constante nommée « structure » qui est en fait un choix de comportement ; une valeur cachée
dans un calcul (`n / 2` où le 2 est une politique) ; un booléen littéral qui choisit un
comportement (`with_retry(true)`) ; un texte qui porte un comportement (un nom de fichier
par défaut) ; un défaut dont l'`origin` ne dit pas la vérité.

**DEC-105 dans C-9, sans exception.** Le test `every_setting_states_machine_dependence`
parcourt la table figée des déclarations (`SettingSetDecl`) de **toutes** les crates du
moteur, des trois compositions de modules, **y compris l'ensemble `EngineCoreSettings` que
la façade déclare pour les crates de couche 0, et l'ensemble `CommandCoreSettings` qu'elle
déclare pour `t3dd_command` (§3.3)** (`memory.*`, `journal.*`, `name.*`, `id.*`,
`module.*`, `engine.*`) et les réglages à clé développés au gel : il **échoue** pour tout
réglage qui n'a ni `machine = none` ni défaut `derived(…)`, en nommant le réglage, sa crate
et l'ensemble qui le déclare. La macro le refuse déjà à la compilation ; le test le vérifie
quand même sur la table, pour qu'une déclaration écrite autrement (un ensemble construit à
la main par la façade, un réglage à clé, un jeu) ne passe pas à côté. Un défaut dérivé doit
aussi tenir dans ses bornes sur chaque machine synthétique (§3.6), dans les mêmes crates.

**Couverture (C-9, REG-13).** Le test `settings_coverage` parcourt toutes les déclarations
de toutes les crates du moteur, `EngineCoreSettings` et `CommandCoreSettings` de la façade
comprises, pour les trois compositions de modules du test de parité
de `commandes.md` (§12) : chaque réglage a un défaut dans ses bornes et son `origin`, des
bornes, une unité, une description, au moins une source autre que le défaut, un `writer`,
un moment d'effet (et sa raison s'il n'est pas immédiat), un groupe ou `group = none`,
`machine = none` ou un défaut dérivé ; son défaut tient dans ses bornes **sur chaque
machine synthétique de §3.6** et pour chaque profil d'hôte ; il se lit et s'écrit par le
terminal, par MCP et par UTCP (aller-retour `setting.set` puis `setting.get` sur chacune,
par le banc de parité de `commandes.md`) ; et `setting.describe` rend son schéma. Le
résultat est un rapport (`setting.coverage.check`) que le rapport de chaque chantier
recopie, avec la liste des `to_measure` et celle des `machine = none` dont l'origine est
une mesure sur la machine de mesure (à relire, DEC-105).

### 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse

| Design | Reçoit d'ici | Lui reste |
|--------|--------------|-----------|
| tous | la macro `Settings`, les six sources, les trois moments, les défauts dérivés et la table des machines synthétiques, les codes `setting.*`, le contrôle des valeurs en dur, le test C-9 | la liste de ses réglages, leurs défauts et la règle de chacun qui dépend du matériel, dans sa table « Réglages » |
| `core.md` | l'ensemble de réglages de la façade pour les crates de couche 0 (`EngineCoreSettings`), et `CommandCoreSettings` pour `t3dd_command` (§3.3) ; l'appel `settings_changed` (nœud S3) ; la tâche de réglages (nœud S1) et la file des réglages ; les faits du socle, dont la mémoire permise et la pression | voir §13 |
| `frame.md` | les versions de réglages à appliquer à l'étape 1c ; l'adresse `nom@piste` ; le relevé des pas d'application | la file datée de chaque piste, l'étape 1c, le rejeu |
| `ordonnanceur.md` | les défauts dérivés de `task.*`, recalculés quand la topologie change | `Scheduler::apply`, la relecture de la topologie |
| `frame.md` (pistes appariées, DEC-136) | les valeurs imposées d'une piste `mirror`, posées au même pas que chez son autorité ; l'empreinte des réglages `simulation` (§3.17) | l'appariement, la marche liée |
| `ecs.md` | des ensembles publiés comme ressources, mis à jour à l'étape 1c | les ressources, leur marque de version, la réflexion et son lecteur de valeurs |
| `commandes.md` | les commandes `setting.*` et le sujet `setting.changed` dans la forme de son §3.11 | voir §13 |
| `niveaux-de-rendu.md` (P3) | sélecteurs, profils, groupes, faits, limites, schéma des écritures par profil | le contenu des niveaux, la mesure de la machine, l'adaptation en cours de jeu |
| `scene.md` | le sens de la source « scène » et la validation des valeurs | leur stockage dans le document, les commandes `scene.setting.*` |
| `editeur.md` (P3b) | le schéma, les commandes, la provenance | les formulaires |
| `export-web.md` (P8b) | `setting.export` et le schéma | la table de correspondance avec Trillion3D (§8, « Export web ») |

### 3.17 Le multijoueur par défaut : réglages imposés, empreinte, secrets (DEC-136)

Tout est pensé pour le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du
serveur et ne paie rien pour eux (DEC-136 et sa précision du 2026-11-18). Pour les réglages, cela
donne quatre règles, toutes du socle, qui ne coûtent rien à un jeu solo (il n'a qu'un monde, qui
fait foi, et rien à imposer).

**1. Un réglage de simulation est par monde.** `simulation` exige `scope = track` (§3.3) : un
serveur qui tient plusieurs canaux (P9b) peut leur donner des règles différentes, et rien de
global ne les mêle. Les réglages `simulation` de P1 le sont déjà : `frame.sim.rate_hz`,
`frame.sim.step_mode`, `frame.sim.variable.*` (`frame.md` §9), `command.play.*`
(`commandes.md` §9.4).

**2. Dans un monde qui ne fait pas foi, son autorité impose ses valeurs.** Les réglages
`simulation` d'une piste `mirror` ou `predicting` (`frame.md` §3.15) ne se résolvent pas sur ses
sources : ils prennent la valeur de son autorité. Ce n'est pas une septième source (l'ordre des
six est une constante, §3.4) : c'est le **même mécanisme que le rejeu**, qui impose déjà au monde
la valeur relevée (§3.10). Une **valeur imposée** se pose par piste, avec le pas où elle vaut :

- pistes appariées (P1, option `paired-tracks`) : au nœud S2 qui fait naître le miroir, puis, à
  chaque version qui change un réglage `simulation` de l'autorité, la même valeur dans la file
  datée des deux pistes, **au même numéro de pas** — le premier qu'aucune n'a commencé. C'est le
  crochet de réglages du nœud S1 (`SettingsFanout`, `frame.md` §3.15, lot `frame-L3`) qui
  l'appelle : `frame-L9` y branche l'imposition, sans toucher S1. Dans l'autre sens, et pour
  les seuls réglages d'horloge (`frame.time_scale`, `frame.clock_mode`) : une paire n'a qu'une
  horloge, celle du miroir ; ses valeurs sont imposées à l'autorité par la même fonction
  (`frame.md` §3.15), et les écrire sur l'autorité rend `setting.imposed_by_authority`, avec le
  miroir pour piste qui impose ;
- client distant (P9) : posée par la connexion, à son ouverture puis à chaque changement venu du
  serveur, par la même fonction (`impose`, §4).

Écrire une valeur imposée (`setting.set nom@piste`) rend `setting.imposed_by_authority`, avec la
piste qui fait foi ; `setting.source.list` montre l'imposition comme ce qui gagne, et d'où elle
vient. `impose` et `release_imposed` sont du socle (lot L1) : la mécanique de l'option ne fait que
les appeler (`frame-L9`).

**3. L'empreinte des réglages de simulation.** `setting.get_fingerprint {track}` rend
l'empreinte (`ContentHash`) des réglages `simulation` de la piste, rangés par nom, valeurs sous
leur forme canonique : deux mondes qui la partagent jouent la même partie. P9 la compare à
l'ouverture d'une connexion et refuse un client qui ne l'a pas (l'idée « doit correspondre » de
l'étude, `docs/references/etude-multijoueur.md`, « Ce que les designs de P1 doivent prévoir ») ;
en P1, `frame.pairing.status` la compare entre les pistes d'une paire, et le test
`mirror_track_simulation_settings_imposed` aussi.

**4. Les secrets : à P9b.** Un jeu en ligne gardera sur la machine du joueur des valeurs qui ne
doivent jamais sortir du processus en clair (un jeton de connexion). Aucun réglage de P1 n'en a
l'usage : le drapeau n'est donc pas écrit en P1 (un code sans usage n'entre pas). P9b l'ajoutera
par amendement de ce design, avec cette règle : une valeur secrète n'a que la source de session
(posée par la connexion ou la ligne de commande, jamais écrite sur le disque par le registre), et
elle est masquée dans le journal, le relevé, l'export, les sujets et `setting.get`.

**Les réglages du multijoueur posés en P1, et la règle de leurs défauts.** Chacun est déclaré par
la crate qui s'en sert, dans son domaine — sauf les `command.play.*`, que la façade déclare dans
`CommandCoreSettings` (`core.md` §9, lot `core-L7`), comme les autres réglages de `t3dd_command`,
qui ne dépend pas du registre des réglages ; aucun n'est un nombre de la machine (DEC-105) : ce
sont des durées, des fractions du pas, des capacités de format, ou des règles sur d'autres
réglages.

| Réglage | Design | Défaut et sa règle | Option qui le fait exister |
|---------|--------|--------------------|----------------------------|
| `engine.role` | `core.md` §3.12 | `solo` | toujours |
| `command.play.max_per_second`, `max_per_tick`, `max_lead_ms`, `late_policy` | `commandes.md` §9.4 | 600 par seconde ; `auto` = ⌈par seconde ÷ cadence⌉ ; 250 ms ; `apply_now` | toujours |
| `command.play.max_players`, `pending_capacity`, `seq_sources_per_player` | `commandes.md` §9.4 | 64 joueurs ; `auto` = actions par pas × joueurs × pas d'avance permis ; 4 sources | toujours |
| `ecs.authority.check` | `ecs.md` §9 | `off` | toujours |
| `ecs.apply.world_batch_rows_per_step`, `ecs.apply.world_batch_bytes_per_step` | `ecs.md` §9 | 16 384 lignes et 2 Mio par pas, la plus petite des deux s'applique ; **`simulation`**, donc imposés au miroir d'une paire ; une propriété du jeu, jamais une valeur de la machine (DEC-148) | toujours |
| `ecs.rollback.window_ticks` | `ecs.md` §9 | `auto` = 0 pour un monde qui ne prédit pas, ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ pour un monde qui prédit (30 pas à 120 pas par seconde), au plus 4 096 — le plus grand `auto` possible vaut 2 000 | `rollback` |
| `ecs.rollback.max_bytes` | `ecs.md` §9 | 1/256 de la mémoire permise, **pour tout le processus**, partagé à parts égales entre les mondes qui prédisent, parts recalculées au lot de service quand l'un arrive ou part (`ecs.md` §9) | `rollback` |
| `frame.resim.budget_permille`, `frame.effects.late_max_ms` | `frame.md` §9 | 500 ‰ du pas ; 100 ms | `rollback` |
| `frame.pairing.compare` | `frame.md` §9 | faux (une paire a un seul miroir en P1 : aucun réglage du nombre) | `paired-tracks` |
| `command.play.pair_queue_capacity` | `commandes.md` §9.4 | `auto` = 2 pas d'actions au plus | `paired-tracks` |
| `command.play.log_capacity` | `commandes.md` §9.4 | `auto` = actions de la fenêtre | `rollback` |
| `frame.effects.max_per_step`, `frame.effects.ledger_capacity` | `frame.md` §9 | 4 096 effets par pas ; `auto` = effets de la fenêtre | `rollback` |
| `frame.rewind.from_start` | `frame.md` §9 | faux (vrai : la piste principale naît `predicting`, portée `all`) | `rollback` |

L'avance permise d'une action et la profondeur de retour d'un monde qui prédit sont **un seul
réglage**, `command.play.max_lead_ms` : deux réglages auraient permis une combinaison incohérente
(une action admise plus loin que le monde ne peut revenir), ce que REG-6 interdit.

Un réglage d'une option absente du build **n'existe pas** (comme celui d'un module absent, §3.2) :
`setting.describe` rend `command.module_absent` avec l'option et le module qui l'apporte. Les
réglages du réseau lui-même (`net.*` : cadence d'envoi, budget d'octets, quantification,
simulateur de conditions) appartiennent au module `net` (P9) et n'existent qu'avec lui.

### 3.18 Les familles réservées, et les règles qu'elles tiennent (seconde passe)

Des modules à venir déclareront beaucoup de réglages. P1 n'en déclare aucun, mais pose **leur nom
et leur règle**, pour qu'aucun ne naisse en dur ni d'après la machine de mesure. Les domaines sont
réservés par `commandes.md` §9.3 (le domaine d'un réglage est celui de son module) :

| Famille | Module (chantier) | Ce que ses réglages tiendront | Règle posée en P1 |
|---------|-------------------|-------------------------------|-------------------|
| `debug.*` | `debug` (DEC-144) | catégories du dessin de débogage (`debug.draw.<catégorie>.enabled`, éteintes par défaut), couleurs, échelles, vues | marque `only_in = development` ou `test` (§3.3) ; réglages à clé par catégorie ; **le débogage ne change jamais la simulation** : aucun réglage `debug.*` n'est `simulation` (refus de la macro) |
| `anim.*` | `anim` (P6b, DEC-180) | nombre d'influences, tolérance du codec de clips ; **ni cadence ni budget d'une famille** : la cadence de la recherche du motion matching (5 à 20 Hz) est celle de sa famille (`SystemFamily`, `frame.md` §3.16, point 9) et son budget vit sous la seule clé `frame.family.<famille>.budget_permille` (`frame.md` §9) | ce qui touche la **classe A** (l'autorité) est `simulation` et `scope = track` ; ce qui touche la classe B est local, jamais `simulation` |
| `npc.*`, `nav.*`, `crowd.*` | modules de P6d (DEC-170, DEC-171) | niveaux de détail de l'IA, rayons de perception, paramètres des chemins ; **ni budget ni cadence de famille ici** : le budget de temps d'IA par pas vit sous la seule clé `frame.family.<famille>.budget_permille` (`frame.md` §9, par exemple `frame.family.npc_decide.budget_permille`), la cadence de décision ou de perception est celle de la famille (`frame.md` §3.16, point 9) | un nom de famille est un seul segment `snake_case` (`ecs.md` §3.9) ; ce budget est une **fraction du pas**, jamais une durée fixe, et le quota qui en sort est relevé, donc rejoué tel quel (`frame.md` §3.16) ; un système `predicted` ne prend jamais de quota mesuré à l'horloge (une coupe à l'horloge changerait le monde selon la machine : `ecs.md` §3.8) ; les noms sont en anglais (`commandes.md` §9.3) |
| `audio.*` | `audio` (P6b ; `etude-audio.md` §2.1, §2.7) | ci-dessous | lus et adaptés au démarrage, **jamais figés d'après la machine de mesure** (DEC-148) |
| `ui_access.*` (troisième passe) | `ui_access` (P3b, P6b ; T-UI-7 ; le module de l'accessibilité, à côté de `ui`) | taille de texte, contraste, mode de vision des couleurs, réduction du mouvement, sous-titres et leur taille | `scope = user`, `writer = player` ; défaut dérivé des faits `platform.a11y.*`, écrit dans le profil à sa création (§3.4) ; défauts aux minimums de XAG 101 et 102 et des Game Accessibility Guidelines, `origin = "standard: …"`, aucun nombre posé en P1 |
| `input.*` (troisième passe) | module `input` (P2, P6b, P7 ; T-JEU-11, T-JEU-12) | cartes d'entrées (intentions nommées), inversion par axe, bascule et maintien, sensibilité | `scope = user`, `writer = player` ; une carte est une donnée rechargeable à chaud ; la ligne directrice XAG 107 est le plancher (DEC-206) |
| `world.cell.*`, `world.source.*`, `world.layer.*` (troisième passe) | module `world` (P6 ; T-MON-1, T-MON-4, T-MON-6) ; le domaine `world` reste au socle et le module ne prend que les sous-domaines cédés (`commandes.md` §3.18.1, DEC-218), réglages compris | taille de base des cellules (`world.cell.base_size_m`), hystérésis (`world.cell.hysteresis_m`), budgets d'activation (`world.cell.activation_budget_permille`), rayon et vitesse de référence d'une source de streaming (`world.source.radius_m`, `world.source.reference_speed_mps`) | la taille de cellule change le sens de chaque `CellKey` : `simulation`, sources projet seulement, `takes_effect = build` ; le rayon est **dérivé** (`v × L + r`, T-MON-4) des faits de lecture du disque de P4, jamais une valeur de la machine de mesure ; un budget d'activation est une **fraction du pas** ; une hystérésis est une distance |
| `water.*`, `traffic.*` (troisième passe) | modules `water` (P6c) et `traffic` (P6d), domaines réservés (`core.md` §3.2) | cascades de l'océan ; niveaux de circulation (flux, agrégé, simulé, physique) et leurs seuils | par profil de plateforme ; les niveaux de circulation se choisissent par le **budget**, jamais par la seule distance (T-MON-14) |
| `effects.*` (troisième passe) | `effects` (P6b ; T-EFX-24) | plafonds (instances, particules), quatre niveaux de détail (plein, demi-débit, demi-résolution, flipbook) et leur hystérésis, taille de grille, résolution de rendu des effets | **par plateforme** (profils, §3.5) ; le budget est en temps GPU par image mesuré par horodatage, déclaré en **fraction de la période d'image** (`effects.gpu_budget_permille`), jamais en nombre de particules ; défaut dérivé du profil de la plateforme |
| `editor.*` (troisième passe) | module `editor`, hôte `editor` seulement (P3b, P8 ; `etude-editeur.md` §5) | disposition des panneaux, raccourcis, thèmes, échelle par écran (à clé par écran) | `only_in = development` ; `scope = user` ; **jamais dans le projet versionné** : la macro refuse les sources `project`, `platform` et `scene` pour cette famille ; ce qui est propre au poste (l'échelle d'un écran) vit dans `.t3dd/local/` (§3.11) |

**Les réglages audio par plateforme** (demande de `etude-audio.md` à ce design). La taille de bloc
qu'un périphérique accepte, sa période et sa latence se **lisent à l'ouverture du flux** et se
relisent à chaque changement de périphérique (un casque débranché) ; ils deviennent des **faits**
(§3.6 : `audio.device.min_period_frames`, `audio.device.default_period_frames`,
`audio.device.max_period_frames`, `audio.device.sample_rate`, lus par le module audio et donnés au
registre comme les autres faits, P6b). Les réglages qui en dépendent ont un défaut **dérivé**,
jamais un nombre de la machine de mesure ; leur déclaration est à `audio.md` (P6b), dans cette forme.
Ces réglages tiennent les choix de DEC-185 : le mélangeur est le nôtre sur `cpal`, **sans** son
option `realtime` (qui tirerait `audio_thread_priority`, MPL-2.0), donc aucun réglage ne règle une
priorité de fil audio par cette voie ; les valeurs publiées passent au fil audio par la file sans
attente `rtrb` de `core.md` (`SpscRing`), jamais par un verrou ; l'horloge du périphérique fait
foi, d'où des tailles de bloc lues sur lui et des dates en échantillons (`commandes.md` §3.16) :

| Réglage (déclaré en P6b) | Type | Défaut, et d'où il vient | Machine |
|--------------------------|------|--------------------------|---------|
| `audio.block.start_frames` | entier (unité : échantillons) | `derived(audio_start_block, reads = ["audio.device.min_period_frames", "audio.device.default_period_frames"])` : la plus petite période que le périphérique déclare, si elle tient sous la période par défaut, sinon la période par défaut ; `reasoning:` la latence la plus basse que le système accepte ; à mesurer par `bench/audio-latence` (B-AUD-1 de l'étude) | `derived` |
| `audio.block.max_frames` | entier (échantillons) | `derived(audio_max_block, reads = ["audio.device.max_period_frames"])` : la plus grande période déclarée, bornée par `audio.block.max_ms` ; le bloc monte jusqu'à elle après des sous-alimentations, jamais au-delà | `derived` |
| `audio.block.max_ms` | réel (ms) | `machine = none` : 10 ; `reasoning:` au-delà, un son de jeu se sent en retard (`etude-audio.md` §2.1) ; **hypothèse, à relire** au design de P6b | `none` |
| `audio.loudness.target_lkfs` | réel (unité : LKFS) | par **profil de plateforme** (§3.5) : −24 pour une console de salon, −18 pour un appareil portable ou un téléphone, d'après le document ASWG-R001 de Sony (v1.10, 2013) cité par **des sources secondaires** : **hypothèse, à relire** sur le texte de Sony avant le design de P6b (question 7 de l'étude) ; le défaut déclaré, sans profil, est −24 | `none` (un choix de mixage, pas une capacité ; ce qui varie est la plateforme, portée par son profil) |
| `audio.loudness.true_peak_dbtp` | réel (unité : dBTP) | −1, même source, même réserve | `none` |

La liste fermée d'unités de la réflexion (`ecs.md` §3.14) prend pour cela les **décibels** (`dB`,
`dBTP`), la **sonie** (`LKFS`) et les **échantillons** (`samples`). Ce que P1 vérifie, sans le module
audio : la table de machines synthétiques (§3.6) gagne trois périphériques audio synthétiques
(une période minimale de 32, de 128 et de 480 échantillons), et `resolves_on_synthetic_machines`
y vérifie qu'un réglage déclaré dans cette forme par un module de test tient dans ses bornes.

### 3.19 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)

| Capacité | Windows | Xbox | Linux | Android | macOS | iOS | PlayStation | Web | Repli | État |
|----------|---------|------|-------|---------|-------|-----|-------------|-----|-------|------|
| dossier du fichier utilisateur (§3.11) | `%APPDATA%` | l'interface de sauvegarde du constructeur (P7) | `$XDG_CONFIG_HOME` | dossier de l'application | `~/Library/Application Support` | dossier de l'application | l'interface de sauvegarde du constructeur (P7) | chemin 1 : le stockage de Trillion3D ; chemin 2 : `WebStorage`, OPFS et IndexedDB (P8b) ; derrière `StorageBackend` partout | `setting.user_file` réglable ; dossier illisible : le jeu démarre sur les autres sources (§3.11) | macOS mesuré ; le reste conçu sans être mesuré |
| écriture sans perte d'un fichier, par le mécanisme commun de `commandes.md` §3.4.1 | chemin de `scene.md` §3.21 | idem | idem | idem | idem | idem | idem | idem | — | `scene.md` §3.21 |
| faits de la machine (cœurs, mémoire, énergie, plus tard GPU, écran) : lus au démarrage et en marche (§3.6) ; ce qu'un système ne dit pas manque, et la règle prend son repli nommé | lus | lus par le kit | lus | lus | lus | lus | lus par le kit | ce que le navigateur dit | les machines synthétiques en CI (§3.6) | règles écrites pour toutes ; mesurées sur le M2 Max seulement |
| faits du périphérique audio (`audio.device.*`, §3.18), lus à l'ouverture du flux par `cpal` (DEC-185) | WASAPI | l'interface du kit, non vérifié | ALSA | l'interface audio d'Android | Core Audio | Core Audio | l'interface du kit, non vérifié | Web Audio (P8b) | périphériques audio synthétiques en CI ; un fait absent prend le repli nommé de sa règle | P6b ; rien mesuré en P1 |
| faits d'accessibilité de la plateforme (`platform.a11y.*`, troisième passe, §3.4), lus au démarrage et à leur changement, valeurs de départ d'un profil | mise à l'échelle du texte, contraste élevé, animations réduites, sous-titres, par les réglages d'accessibilité du système | les réglages d'accessibilité du kit, non vérifié | selon le bureau (portail d'accessibilité du bureau), non vérifié | échelle de police et options d'accessibilité du système | taille du texte, contraste, réduction des animations, sous-titres du système | taille dynamique du texte, contraste, réduction des animations, sous-titres | les réglages d'accessibilité du kit, non vérifié | les préférences du navigateur (`prefers-reduced-motion`, `prefers-contrast`), P8b | un fait absent : le défaut déclaré du réglage, dit | conçu ; rien mesuré en P1 ; macOS lu en P3b |
| classe d'appareil (`device.class`, troisième passe, DEC-215), plafond du budget mémoire | `desktop` ou `laptop` (lu : batterie présente ou non) | `console` | `desktop` ou `laptop` (même lecture) | `phone`, `tablet` ou `handheld` (taille d'écran et type d'appareil du système) | `desktop` ou `laptop` (même lecture) | `phone` ou `tablet` (modèle de l'appareil) | `console` | `browser`, donné par l'hôte (la page de Trillion3D au chemin 1, la nôtre au chemin 2) | sans lecture possible : `desktop`, dit au journal ; l'hôte peut le donner | conçu ; macOS lu en P1 par la façade |
| fil appelant et mémoire rendue (`host.caller_may_wait`, `memory.returns_to_system`, troisième passe) | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | vrai ; vrai | **faux ; faux** (fil principal d'une page, mémoire de WebAssembly ; aux deux chemins : le module de jeu de Trillion3D au chemin 1, notre moteur au chemin 2, P8b) | — | conçu ; le web en P8b |
| lecture des fichiers de l'auteur | `toml_edit` (option `author-files`, hôte de développement) | table cuite | `toml_edit` | table cuite | `toml_edit` | table cuite | table cuite | table cuite | un jeu livré lit la table cuite et le JSON du joueur | indépendant de la plateforme |
| lecture d'un réglage dans une boucle chaude : un champ de la copie publiée | idem | idem | idem | idem | idem | idem | idem | idem | — | `prep-reglages-lecture` sur le M2 Max ; x86-64 conçu (l'ordre de la mémoire diffère, la copie publiée ne dépend d'aucun ordre : aucune lecture atomique) |

### 3.20 Troisième passe : la portée de la personne, les familles neuves, l'éditeur (DEC-185 à DEC-210)

- **La portée `user`** est définie au §3.4 : la seule portée « de la personne » (accessibilité, cartes
  d'entrées), sous un seul nom pour T-UI-7 et pour le code de jeu ; `frame.md`, `ordonnanceur.md` et
  les modules de P2, P3b, P6b et P7 y renvoient.
- **Les familles neuves** (`ui_access.*`, `input.*`, `world.cell.*` et les autres sous-domaines cédés
  de `world`, `water.*`, `traffic.*`, `effects.*`, `editor.*`) sont au §3.18, avec leur règle ; P1 n'en déclare aucun réglage.
- **La cible `module` d'un rechargement** (`takes_effect = reload(module)`, §3.10) est, pour un module
  du jeu, **le rechargement de son code** (P7, `code-de-jeu.md`) sur le poste de développement ; dans un
  jeu livré, qui n'a pas de rechargeur (DEC-203), un tel réglage prend effet au prochain lancement, et
  le schéma le dit.
- **Un jeu livré ne laisse changer que les réglages « au joueur »** (`writer = player`, §3.8) : la
  règle tient pour la portée `user` comme pour les autres.
- **L'éditeur, jamais dans le projet versionné** (`etude-editeur.md` §5) : disposition des panneaux,
  raccourcis, thèmes et échelle par écran sont des réglages `editor.*` de portée `user` (le fichier de
  l'utilisateur, hors du projet) ou propres au **poste** (`.t3dd/local/`, non versionné, §3.11) ; la
  macro refuse pour eux les sources `project`, `platform` et `scene` (`setting.source_not_allowed`).
  DEC-145 le disait des réglages ; la disposition l'est aussi.

- **Lire et écrire par l'interface de stockage** (DEC-215, T-WEB-5, les deux chemins de l'export
  web : au chemin 1, le stockage de Trillion3D derrière `StorageBackend` ; au chemin 2, notre moteur
  dans le navigateur, P8b, avec `WebStorage`). Les fichiers de l'auteur, le fichier du joueur, les fichiers de profil
  (§3.4), le fichier utilisateur de développement et le schéma passent par `StorageBackend`
  (`commandes.md` §3.18.7), par des chemins logiques (`project`, `user`, `local`) ; `t3dd_settings`
  n'appelle jamais `std::fs`. La lecture reste en tâche de fond et l'écriture garde la promesse de
  `persist` (§3.11). Sur le web, les fichiers du joueur et des profils vont dans `WebStorage` (OPFS et
  IndexedDB, persistance demandée). **Coût pour un jeu natif : rien** (`NativeFiles` fait ce que fait
  P1 aujourd'hui). Test `settings_round_trip_on_memory_storage` (L3).

**Les réglages de l'autre architecte, relus contre la grammaire et les règles de ce design** (accord de
la troisième passe) :

| Réglage (`frame.md`, `ordonnanceur.md`) | Ce que ce design en dit |
|------------------------------------------|-------------------------|
| `frame.output.background_rate_hz` | un `Option<Rate>` (§3.3) : vide, ou une cadence ; portée `output` (§3.4) ; sources utilisateur et session admises |
| `frame.ui.budget_permille` | nom conforme ; un budget en millièmes, la règle des budgets en fraction (§3.18) tenue |
| `frame.reload.max_pause_steps`, `frame.reload.snapshot_max_permille` (remplacent `frame.reload.max_pause_ms`) | noms conformes ; **relatifs au pas**, comme T-JEU-5 le veut : le plafond de toute la pause d'échange en pas nominaux (défaut 30, 250 ms à 120 pas par seconde, il suit la cadence), la durée maximale de la photo en millièmes d'un pas (défaut 1 000 ‰) ; la photo du monde (`ecs.md` §3.22.6) **est** cette photo et se compare à ce second réglage, sans troisième nom |
| `frame.publish.threads` | nom conforme ; un entier au défaut **dérivé** (§3.3) : sa règle lit `task.frame_workers`, le fait `memory.copy_saturation_threads` (le nombre de fils où la copie en mémoire sature, mesuré sur la machine où l'on tourne, table des faits §3.6) et `cpu.levels` ; **avant la mesure**, elle prend les unités en usage du niveau de cœurs le plus rapide que le processus a le droit d'employer (`cpu.levels`, le premier niveau dont `CpuLevel::units_in_use` n'est pas nul, amendement 22 point 11), borné par le nombre de workers de frame (`frame.md`) ; jamais une valeur de la machine de mesure |
| `frame.output.redraw` | nom conforme ; un choix fermé (§3.3) ; portée `output` |
| `task.panic.on_system` | un choix fermé `suspend` \| `stop` (§3.3), nom conforme ; DEC-204 |
| `task.throttle.probe` | un choix fermé `auto` \| `off` ; à `off`, la sonde ne tourne pas et `cpu.throttled` est absent : elle ne coûte rien |
| `task.throttle.probe_iterations` | entier ou `auto` (défaut) : **dérivé** au démarrage de `clock.resolution_ns`, pour que la boucle dure au moins `task.throttle.min_resolution_multiple` pas d'horloge, avec un plafond de 1 048 576 tours ; nom conforme |
| `task.throttle.min_resolution_multiple` | entier, défaut 100, bornes 10 à 10 000 : la boucle de la sonde dure au moins ce nombre de pas d'horloge ; nom conforme |
| `task.throttle.factor_margin` | réel, défaut 0,25, bornes 0,1 à 4 : la marge au-dessus du rapport entre niveaux ; nom conforme |
| `task.throttle.level_ratio` (passe de cohérence du 2026-11-19 ; remplace `task.throttle.assumed_level_ratio`, `ordonnanceur.md` §3.25 point 3 et §9) | **`Option<f64>`**, la forme facultative de §3.3 (une règle dérivée qui ne rend rien rend la valeur **vide**, `None`, ce que seule cette forme admet) ; `auto` (défaut) ; défaut **dérivé** : `derived(level_ratio_rule, reads = ["cpu.levels", "cpu.level_ratio"])` : capacité des niveaux donnée par le système (Linux, Windows), le rapport de capacité du niveau le plus rapide au plus lent ; un seul niveau, 1 ; niveaux sans capacité donnée (macOS, iOS, iPadOS), le fait `cpu.level_ratio` (§3.6) ; **fait absent : la règle rend la valeur vide, la sonde de bridage est bloquée et le dit** (`cpu.throttled` absent, raison `level_ratio_unmeasured` dans `task.topology.get`) ; **aucun repli chiffré** (décision de l'agent qui conduit le chantier, 2026-11-19, DEC-142, DEC-105 point 1, DEC-148 point 2 : le 4 d'un seul M2 Max, mesuré sur un autre noyau que la boucle de la sonde, serait devenu la valeur de tout macOS et iOS) ; l'auteur qui connaît sa puce peut poser `task.throttle.level_ratio` dans un fichier de plateforme, et la provenance le dit ; bornes 1 à 50, unité « fois », source plateforme ; nom conforme |
| `task.throttle.level_calibration_ms` (même passe) | entier, défaut 20, bornes 5 à 1 000, ms, `machine = none` : la durée de l'étalonnage saturé qui donne `cpu.level_ratio` (le défaut de 20 ms est celui que le banc mesure, `PROBE_LEVEL_CALIBRATION_MS`) ; prise d'effet à la **prochaine mesure** (comme `ordonnanceur.md` §9) ; **à trancher par la mesure** (point R-M8 du §13) : la comparaison à une mesure longue de `prep-ordonnanceur` (Aprobe, course `calm`), lue par la règle d'`ordonnanceur.md` §9, que son architecte tient ; nom conforme |
| `task.throttle.level_interrupt_factor` (préparation de la validation, DEC-223 : la mesure du moteur se fait comme celle du banc ; **déclaré par `ordonnanceur.md` §9**, qui fait foi, repris ici) | réel, défaut 2, bornes strictement au-dessus de 1 jusqu'à 10⁶ (comme le banc : à 1, une boucle de la durée attendue serait une interruption), « fois », `machine = none` : un rapport de durées, pas une capacité ; `reasoning:` une interruption dure des millisecondes quand la boucle témoin dure quelques microsecondes : au double de la plus grande médiane, une interruption reste bien au-delà, et un niveau lent garde ses durées ; c'est le facteur du banc (`A_INTERRUPT_FACTOR`) ; `to_measure: prep-ordonnanceur` (Aprobe : `probes_interrupted` et la séparation des deux groupes) ; prise d'effet à la prochaine mesure ; portée moteur, source plateforme et projet ; nom conforme |
| `task.throttle.level_least_durations` (même passe ; **déclaré par `ordonnanceur.md` §9**) | entier, défaut 64, bornes 1 à 1 048 576, durées, `machine = none` (DEC-105 : un nombre minimal d'échantillons pour une médiane ne dépend pas de la machine) ; `reasoning:` les durées qu'un participant doit garder pour que sa médiane compte dans la durée attendue ; l'erreur type d'une médiane de n échantillons vaut environ 1,25 σ ÷ √n, soit 0,16 σ à 64 (0,22 σ à 32, 0,11 σ à 128) : contre une limite au double de la médiane, doubler le minimum gagnerait peu ; c'est le minimum du banc (`PROBE_LEVEL_LEAST_DURATIONS`), un choix raisonné, non mesuré ; **aucun participant au minimum : le fait `cpu.level_ratio` est absent**, avec cette raison ; **la place réservée par participant est une règle dérivée** (règle n°4 ; `ordonnanceur.md` §9 fait foi) : `max(level_least_durations, ⌈level_calibration_ms ÷ d⌉ + 1)` durées, où `d` est la meilleure durée de la boucle témoin vue à son étalonnage (la référence de la sonde) : elle tient toujours ce minimum, et toutes les boucles que la fenêtre laisse jouer au plus rapide, si bien qu'aucune durée n'est perdue faute de place et que **le minimum ne peut plus dépasser la place** (le refus de la fiche du banc disparaît ; toute la borne de 1 048 576 est atteignable) ; elle est réservée avant le départ, hors de toute frame, et `task.topology.get` en dit la taille (participants × place × 8 octets) ; `to_measure: prep-ordonnanceur` (Aprobe) ; prise d'effet à la prochaine mesure ; nom conforme |
| `task.throttle.confined_probes` (même passe ; **déclaré par `ordonnanceur.md` §9 et §3.25 point 3**, qui font foi : ce design ne le redéfinit pas) | entier, défaut 0 (coupé), bornes 0 à 1 000, sondes, `machine = none` ; le troisième indice de la sonde de bridage : posé à N > 0, le fait dérivé `cpu.throttled` passe à vrai quand les N dernières sondes sont toutes plus lentes que `task.throttle.release_factor` fois la référence (un processus confiné aux cœurs lents), une sonde rapide le remet à faux ; à 0, rien de plus ne s'exécute ; prise d'effet à la sonde suivante, source plateforme ; **à trancher par la mesure** (TM-4 d'`ordonnanceur.md`, son architecte) ; admis tel quel, nom conforme ; il s'ajoute à ce que lit `cpu.throttled` (§3.6) |
| `task.throttle.slowdown_factor` | **`Option<f64>`** (forme facultative, §3.3), défaut **dérivé** : `derived(throttle_factor_rule, reads = ["task.throttle.level_ratio", "task.throttle.factor_margin"])` (§3.3) : `task.throttle.level_ratio` × (1 + `task.throttle.factor_margin`) ; une machine **d'un seul niveau** : rapport 1, facteur 1,25 ; **Linux et Windows** : le vrai rapport des capacités des niveaux × 1,25 ; là où les niveaux n'ont **pas de capacité donnée** (macOS, iOS, iPadOS) : le rapport mesuré au démarrage (`cpu.level_ratio`), ou celui que l'auteur pose par fichier de plateforme ; sans l'un ni l'autre, `level_ratio` est vide, donc le facteur aussi : la sonde est bloquée (`level_ratio_unmeasured`) ; lu par le fait dérivé `cpu.throttled` (§3.6) |
| `task.throttle.release_factor` | **`Option<f64>`** (forme facultative, §3.3), défaut dérivé de `slowdown_factor` ; **vide** quand le facteur l'est ; le seuil de retour, distinct du seuil d'entrée ; lu par `cpu.throttled` ; **combinaison refusée** (REG-6, contrôle de l'ensemble `task.throttle`, §3.8) : `release_factor` ≥ `slowdown_factor` rend `setting.invalid_combination`, qui nomme les deux réglages et leurs sources ; le contrôle ne porte que sur deux valeurs présentes |
| `task.throttle.confirmations` | entier, défaut 3 sondes de suite ; lu par `cpu.throttled` |
| `task.throttle.max_probe_age_ms` | défaut de 10 intervalles de relecture de la topologie (dérivé de l'intervalle, jamais une durée de la machine de mesure) ; dès que la dernière sonde est plus vieille, `cpu.throttled` est absent ; **0 est refusé** (`setting.invalid_combination` par le même contrôle : un âge nul rendrait le fait toujours absent) |
| `task.service_class` | sa règle dérivée lit `[os, cpu.levels]` ; le défaut reste `economy` jusqu'à la remesure au calme ; `idle` n'est permis que là où il est mesuré (une limite d'appareil, §3.6) ; **il n'y a pas de choix `idle_while_imaging`** : la classe par image reste une candidate au §13 de `ordonnanceur.md`, hors du choix fermé de P1 |
| `task.editor.class_while_playing` | nom conforme ; lu par le seul hôte `editor` : il prend `only_in = development` (§3.3), si bien qu'il n'existe pas dans un jeu livré — **demande à l'autre architecte** de l'écrire ainsi |
| les nouveaux réglages qui prennent les sources « utilisateur » et « session » et la portée `output` | admis tels quels ; aucune autre source n'est demandée |

Le profil de build `game-release` (`panic = "unwind"`, `workspace.md` §15.18) n'est pas un réglage :
c'est un profil de Cargo, hors du registre (§3.13) ; ce design n'y ajoute rien.

**Coût éteint, en un mot.** Une portée de plus, sans entrée tant qu'aucun profil n'existe ; des noms de
familles réservés ; un attribut de source refusé pour l'éditeur.

## 4. API publique

Esquisses de signatures. Aucun générique dans l'API du registre entre crates (D14) :
les ensembles de réglages passent par un objet de trait et une table statique, les
réglages par une référence statique. La seule forme générique, `KeyedSetting<T>`, est un
conteneur, comme ceux de `core.md` §4.

```rust
// t3dd_settings_macros
#[proc_macro_derive(Settings, attributes(settings, setting))]   // emits a static SettingSetDecl and the impl below
#[proc_macro_derive(SettingChoice)]                               // closed choices; variant names in snake_case

// t3dd_settings — what a declaration produces (static data)
pub struct SettingSetDecl {
    pub domain: &'static str, pub type_name: &'static str, pub group: GroupName,
    pub settings: &'static [SettingDecl],
    pub new_default: fn(&DefaultContext<'_>) -> Box<dyn SettingSetValue>,   // host profile and facts, for `by_host` and `derived`
    pub check: Option<fn(&dyn SettingSetValue) -> Result<(), CombinationError>>,
}
pub struct SettingDecl { /* path, ty: &'static TypeDesc (reflection: bounds, unit, doc), default: DefaultRule,
                            machine: MachineRule, origin: DefaultOrigin, sources: SourceSet, writer: Writer,
                            scope: Scope, simulation: bool, takes_effect: TakesEffect, group, rebuilds, keys,
                            since, renamed_from, deprecated */ }
pub enum DefaultRule { Fixed(SettingValue), ByHost { development: SettingValue, shipped: SettingValue },
                       Derived { rule: fn(&FactView<'_>) -> SettingValue, reads: &'static [FactName] } }
pub enum Scope { Global, Track, Output, User }   // Output: second pass; User: third pass (one value per user profile)
pub struct UserProfileId(pub NameKey);          // a local person: console account, system user, profile made in the menu
pub enum Source { Declared, Project, Platform, Scene, User, Session }
pub enum Writer { Author, Player }
pub enum TakesEffect { NextBoundary, Reload { target: ReloadTarget, reason: &'static str }, Build { reason: &'static str } }
pub enum ReloadTarget { Resource(&'static str), Scene, Module, Host }
pub enum SettingValue { Bool(bool), Signed(i64), Unsigned(u64), Float(f64), Choice(u16), Vector([f32; 4]),
                        Text(Box<str>), List(Box<[SettingValue]>) }      // 24 bytes (checked by the trial)
pub struct SettingRef { pub set: &'static SettingSetDecl, pub field: FieldIndex }   // one constant per field
pub use t3dd_base::{TrackId, TickIndex};   // from the foundation (core-L1), not declared here

/// Implemented by the derive. Read and write by index: commands, provenance, publication.
pub trait SettingSetValue: Send + Sync + 'static {
    fn decl(&self) -> &'static SettingSetDecl;
    fn read(&self, field: FieldIndex) -> SettingValue;
    fn write(&mut self, field: FieldIndex, value: &SettingValue) -> Result<(), KindMismatch>;   // never converts
    fn as_any(&self) -> &dyn core::any::Any;
}
pub struct KeyedSetting<T> { /* Box<[T]> sized at freeze, indexed by the key id */ }
pub struct FieldBits;   // changed fields of one set, cleared at the next step 1c

// facts (DEC-105)
pub struct FactSet;     // typed facts, levels of any count, each with its provider and whether it can change
pub struct FactView<'f>;   // what a derived rule reads; test builds check it reads only its declared facts
pub struct CpuLevel { pub name: NameKey, pub available: u32, pub max: u32, pub l1d_bytes: u64, pub l2_bytes: u64, pub cores_per_l2: u32 }   // one level of cpu.levels, from the fastest
impl CpuLevel { #[inline] pub fn units_in_use(&self) -> u32; }   // the least of available and max: the one test of a level in use (amendment 22 point 11)

// building, before the first frame (the façade)
pub struct SettingsBuilder;
impl SettingsBuilder {
    pub fn new(directory: &'static [KnownModule], host: HostKind, profile: HostProfile) -> Self;   // t3dd_base types (core.md §4)
    pub fn add_set(&mut self, module: ModuleName, set: &'static SettingSetDecl) -> Result<(), SettingsError>;
    pub fn add_facts(&mut self, facts: FactSet);
    pub fn add_source_file(&mut self, parsed: ParsedSettingsFile);       // parsed by a background task
    pub fn add_command_line(&mut self, arguments: &[RawSetting]);        // `--set`, `--settings-file`, `--fact`
    pub fn freeze(self) -> Result<(SettingsRegistry, FreezeReport), SettingsError>;
}

// the registry: one owner (held by the conductor, moved into the settings service task)
pub struct SettingsRegistry;
impl SettingsRegistry {
    pub fn current(&self, set: &'static SettingSetDecl, track: Option<TrackId>) -> &dyn SettingSetValue; // start, commands
    pub fn schema(&self) -> &SchemaBytes;                                                                // built once
    /// Called by node S2 of the service batch, after it created the world (frame.md §3.8).
    pub fn track_born(&mut self, track: TrackId, scene: Option<PreparedSource>) -> TrackSnapshot;       // its copies
    /// Called by node S2 when it removes the track.
    pub fn track_removed(&mut self, track: TrackId);
    /// The settings service task: applies a batch in order, returns the version and the replies.
    pub fn apply_batch(&mut self, batch: &mut SettingsBatch, out: &mut VersionOut) -> Option<SettingsVersion>;
}
pub enum SettingsEntry { Write(WriteRequest), Clear(ClearRequest), SwapSource(PreparedSource),
                         Facts(FactSet), Reloaded(ReloadTarget), Read(ReadRequest) }
pub struct SettingsVersion { /* number; per track: a recycled buffer of (set, field, value) entries */ }
pub struct TrackDelta;   // what one track applies at step 1c; moved, never shared between tracks

/// Step 1c of a track (frame.md), on the boundary node that owns the world: no resolution, no lookup.
pub trait SettingsPublisher {
    fn apply_delta(&mut self, delta: &mut TrackDelta);   // field writes, version mark, changed bits; old texts moved out
}

// files, off the frame (background tasks); syntax by toml_edit (author files) or by our JSON reader
// (player file), meaning by the reflection reader
#[cfg(feature = "author-files")]   // the build setting setting.author_files (§3.13)
pub fn parse_settings_file(text: &str, origin: FileOrigin, index: &DeclIndex) -> ParsedSettingsFile;  // never panics
#[cfg(feature = "author-files")]
pub fn edit_settings_file(text: &str, edits: &[FileEdit]) -> Result<String, SettingsFileError>;       // keeps comments and order
pub fn parse_player_file(text: &str, origin: FileOrigin, index: &DeclIndex) -> ParsedSettingsFile;    // JSON; never panics
pub fn write_player_file(source: &SourceSnapshot, kept: &KeptEntries, out: &mut String);              // JSON, one key per line
/// Every entry of the last player file read that was not applied as written (unknown name, absent
/// module, removed setting, refused value, old name): its key, its original value text, its reason.
pub struct KeptEntries { /* per object: (key, original text, KeptReason), in reading order */ }
pub fn prepare_source(old: &SourceSnapshot, new: ParsedSettingsFile) -> PreparedSource;               // diff off the frame
```

Une structure de réglages publiée se lit dans un système par l'accès aux ressources de
l'ECS (`ecs.md` §3.10) ; un code d'interface, un outil ou un test **écrit** un réglage
seulement par une commande (`setting.set`, avec un `SettingRef` et une valeur typée) : il
n'existe pas d'autre chemin d'écriture (REG-4), et un système de simulation n'en a aucun
(§3.10). `t3dd_settings` ne dépend pas de `t3dd_ecs` : la publication passe par le trait
`SettingsPublisher`, que le monde implémente.

Ajouts de DEC-136 (§3.17), esquisses :

```rust
// `simulation` implies `scope = track` (checked by the macro)
impl SettingsRegistry {
    /// Impose on a client track the values of its authority, valid from `tick` (S1 or S2 only).
    pub fn impose(&mut self, track: TrackId, values: &ImposedValues, tick: TickIndex) -> Result<(), SettingsError>;
    pub fn release_imposed(&mut self, track: TrackId);                 // the track leaves its pair
    pub fn simulation_fingerprint(&self, track: TrackId) -> ContentHash;   // by name, canonical values
}
pub struct ImposedValues { /* (SettingRef, value) of the `simulation` settings of the authority */ }
// SettingsError gains: ImposedByAuthority { authority: TrackId }
```

## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| Lecture d'un réglage | tout système de tout monde, en parallèle | à chaque usage | aucune : lecture d'un champ de la copie publiée de son monde, ressource déclarée en lecture (`ecs.md` §3.10) |
| `declare` des ensembles | thread de démarrage de la façade, dans l'ordre du tri (`core.md` §3.7, étape 3) | démarrage | valeurs privées fusionnées dans l'ordre du tri des modules |
| Lecture et analyse des fichiers, faits du socle | au démarrage : thread de démarrage de la façade, avant que l'ordonnanceur existe (`core.md` §3.7, étapes 1 et 4) ; ensuite : tâches de fond (`ordonnanceur.md` §3.13) | démarrage, puis à la demande | rien de partagé : chaque lecture rend une source préparée |
| Gel et première résolution | thread de démarrage de la façade | avant le démarrage des services du socle qui lisent leurs réglages, et avant le premier pas (accordé, `core.md` §3.7) | accès exclusif |
| Écritures, effacements, échange d'une source, faits nouveaux, rechargements, lectures d'état ; dépôt de la version dans la file datée de chaque piste | **la tâche de réglages** : le nœud S1 « registre des réglages » du lot de service de la piste principale (`frame.md` `b388049` §3.8), qui possède le registre, une seule à la fois (§3.10) | dans le lot de service que le conducteur décide de lancer quand la file des réglages n'est pas vide ; le conducteur ne fait que cette décision | propriété du registre, transmise par déplacement : aucun verrou ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : l'écriture d'un réglage marqué `admin` est vérifiée avant, à la porte, sans verrou ni lecture du disque, sans allocation pour un appel seul (une ligne de script : ses arguments lus une fois de plus, hors de toute image) (amendement 24 points 4 et 9) |
| `settings_changed` des modules dont un ensemble a changé | le nœud S3 « modules » du même lot de service, après S1, avec le `ServiceContext` de chaque module (`core.md` §3.7) | dans le même lot, jamais sur le thread du conducteur | accès exclusif du nœud à ce que possède chaque module ; aucun verrou |
| Application d'une version à un monde | nœud de frontière du pas, étape 1c (`frame.md` §3.7), sur un worker | au premier pas de la piste après le dépôt | le nœud tient le monde en exclusif (direction R1) |
| Copies publiées d'un module ou d'un monde qui naît, s'arrête, meurt | le lot de service de la piste, qui tient le monde : nœud S2 pour la naissance et la mort d'un monde, nœud S3 pour le démarrage et l'arrêt d'un module (`frame.md` §3.8) | au démarrage ou à l'arrêt du module, à la naissance ou à la mort du monde | accès exclusif du nœud au monde ; aucun verrou |
| Copie pour la préparation du rendu | extraction de la frame en vol (`frame.md`) | seulement les ensembles dont la marque de version a avancé | lecture de la ressource à un point où la simulation ne l'écrit pas (accordé, `frame.md` §3.9) |
| Lectures de métadonnées figées (`setting.list`, `setting.describe`, `setting.search`, `setting.get_schema`) | thread de l'appelant, phase `immediate` | tout de suite | données figées au gel, lues sans verrou |
| Écriture d'un fichier | tâche de fond | après la tâche de réglages qui a posé la valeur | la tâche reçoit une copie du texte à écrire |
| Libération des anciennes valeurs (textes, listes, sources échangées, copies retirées) | tâche de fond | après leur remplacement | rendues par une file ; ni la tâche de réglages ni l'étape 1c ne libèrent elles-mêmes |

**Place dans le pipelining** (D3) : une version s'applique à l'étape 1c du pas suivant de
chaque monde ; la préparation du rendu de la frame N, qui tourne en même temps, garde la
copie qu'elle a extraite ; le GPU N-1 n'est touché par rien. Aucun étage n'attend le
registre, et aucune piste n'attend une autre : chacune applique la version à son propre
pas.

**Ce que la frame fait quand rien ne change** : rien. Pas de tâche de réglages (la file est
vide : le conducteur ne lance pas de nœud S1, une lecture) ; à l'étape 1c, une lecture de « une
version est-elle déposée ? » qui répond non ; une piste endormie n'est pas réveillée par le
registre tant qu'aucune version ne la concerne.

## 6. Mémoire

| Donnée | Allocateur | Durée de vie | Sur le chemin de la frame ? |
|--------|------------|--------------|-----------------------------|
| déclarations (`SettingSetDecl`, `SettingDecl`) | statiques, dans le binaire ; les descripteurs de type sont ceux de la réflexion | programme | lues seulement ; environ 200 octets par réglage `[à mesurer : bench/reglages, scénario « gel », taille des déclarations par réglage]` |
| index nom → réglage | `FastMap` (`core.md`), construit au gel | session | non : commandes et fichiers seulement |
| sources **session** et **utilisateur** | un tableau dense par source, une case de 24 octets par réglage, alloué au gel ; plus, pour la session, une table creuse des entrées `nom@piste` | session | non : écrites par la tâche de réglages, dans des cases préallouées |
| sources **projet**, **plateforme**, **scène** (une par monde), profils | tables creuses triées par identifiant (identifiant, valeur, position d'origine : environ 40 octets par entrée présente, estimés sur la somme des champs `[à mesurer : bench/reglages, scénario « fichier »]`), construites en tâche de fond | jusqu'au prochain échange | échangées par la tâche de réglages (un déplacement) ; l'ancienne table est libérée en tâche de fond |
| valeurs effectives, position gagnante | tableau dense pour les réglages globaux ; un tableau par piste pour les réglages `scope = track` (24 + 2 octets par réglage : une valeur scalaire de 24 octets et une position gagnante sur 2 octets, tailles de conception `[à mesurer : bench/reglages, scénario « gel », taille par réglage]`) | session ; la piste | non |
| valeurs qui tournent d'un réglage en attente de rechargement | table creuse préallouée au nombre de réglages à rechargement | jusqu'au rechargement de la cible | non |
| résolution de référence de chaque ensemble | une structure par ensemble présent (et par piste pour un ensemble qui a des champs `track`), tenue par le registre | tant que le module est présent | non |
| **copies publiées** | une ressource par ensemble lu, **dans chaque monde** | tant que le module est allumé et le monde vivant | oui : écrites champ par champ à l'étape 1c, sans allocation |
| tampons de version | une réserve recyclée de tampons d'entrées de taille fixe, un par piste et par version en vol ; capacité réglable (`setting.delta_capacity`) | une version | oui, lus à l'étape 1c ; aucune allocation en régime établi |
| bits des champs changés | un mot de 64 bits par 64 champs, par ensemble et par monde | session | oui, sans allocation |
| texte et listes nouveaux | alloués par le thread qui désérialise l'appel, ou par la tâche qui lit un fichier ; clonés une fois par piste dans la tâche de réglages | jusqu'au remplacement | l'étape 1c déplace la valeur ; l'ancienne repart en tâche de fond |
| schéma, en deux formes | un bloc construit au gel | session | non |

**Budget, pour 2 000 réglages** (l'ordre de grandeur attendu à la fin de P3) : environ
400 Kio de déclarations dans le binaire, 150 Kio en mémoire hors schéma, plus, par monde,
la taille des ensembles qu'il lit (quelques Kio) ; pour 10 000 réglages, environ cinq fois
plus `[à mesurer : banc annoncé bench/reglages, scénario « gel »]`. Gel et première
résolution de 10 000 réglages : ≤ 5 ms au démarrage sur la machine de mesure (critère du
banc, pas un défaut ; ailleurs, le seuil d'avertissement `setting.freeze_warn_ms`). **Zéro
allocation** à l'étape 1c, et dans la tâche de réglages en régime établi pour une écriture
scalaire, un effacement, l'échange d'une source préparée et une bascule de profil.

**Quand rien ne change** : aucune allocation, aucune résolution, aucune tâche, aucune
copie, aucun événement ; le test `no_work_when_nothing_changes` le compte.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun `Rc`/`Arc` : le registre a un seul propriétaire, transmis par déplacement entre le conducteur et la tâche de réglages ; les tampons de version sont déplacés, une copie par piste, jamais partagés ; les déclarations sont statiques et désignées par `SettingRef` ; les copies publiées sont des ressources de chaque monde | relecture ; aucune occurrence de `Rc` ni `Arc` dans la crate (contrôle de la relecture complète) |
| D2 | oui | Aucun thread des réglages : une tâche de service quand il y a du travail ; les lectures sont parallèles dans chaque monde ; plusieurs mondes avancent en même temps sans rien partager des réglages ; chaque monde applique une version à son propre pas ; fichiers en tâches de fond | tests `systems_read_settings_in_parallel`, `tracks_apply_version_concurrently` (deux pistes qui passent leur étape 1c au même instant) (R1, accord final, point 1) |
| D3 | oui | La préparation du rendu garde, pour sa frame en vol, la copie des réglages qu'elle a extraite ; une version s'applique à l'étape 1c d'un pas, jamais au milieu d'un étage ; aucun étage n'attend le registre | test `render_slot_keeps_its_settings` (un changement pendant la préparation de la frame N n'apparaît qu'en N+1) |
| D4 | oui | Sources denses préallouées, profils en listes précalculées, tampons de version recyclés, valeurs neuves allouées hors de la frame et anciennes libérées en tâche de fond ; lecture = champ ; étape 1c = écritures de champs | tests C-2 `step_1c_allocates_nothing`, `hot_read_allocates_nothing`, `settings_task_allocates_nothing_in_steady_state` ; l'essai de §3.9 (0 allocation) |
| D5 | oui | Déclaration par une macro dérivée, à la compilation ; tables statiques ; aucune réflexion à l'exécution sur le chemin d'une lecture ou d'une écriture ; le schéma est écrit une fois | compteur `schema_builds` = 1 après démarrage (test) ; relecture de la macro |
| D6 | non | Sans objet en P1 : aucun pipeline. L'attribut `rebuilds = pipelines` dit à P2 quels réglages changent la clé d'un pipeline, pour qu'il compile d'avance les variantes atteignables | P2 |
| D7 | non | Sans objet : aucun rendu | — |
| D8 | non | Sans objet : aucune synchronisation GPU | — |
| D9 | oui | Profils, conditions de plateforme, limites : des données, sans langage ni expression évaluée (conditions d'égalité, d'appartenance et de bornes sur des faits typés) | relecture du format `t3dd.settings.v1` ; tests de chargement |
| D10 | oui | Un réglage change à chaud par défaut, sans redémarrage ; ajouter un réglage = un champ, recompilé par l'incrémental ; les fichiers se relisent par commande sans relancer | C-1 mesuré avec les crates des réglages (rapport de P1) ; test `file_reload_applies_without_restart` |
| D11 | oui, pour sa part | Un fichier ou une valeur fautifs ne font jamais tomber l'hôte : l'analyse rend des erreurs, jamais une panique ; un fichier utilisateur illisible est mis de côté et signalé | test `parse_never_panics` (entrées aléatoires) ; test `broken_user_file_starts_on_defaults` |
| D12 | oui (DEC-136) | Un réglage `simulation` est par monde et, dans un monde client, imposé par le monde qui fait foi, par le mécanisme du rejeu ; empreinte des réglages de simulation pour refuser un client qui joue une autre partie ; P9 n'ajoute ni source ni chemin (§3.17) ; un réglage de position utilise les types de `t3dd_math` | `mirror_track_simulation_settings_imposed` ; revue de `reseau.md` (P9) contre §3.17 |
| D13 | oui | Aucune entrée-sortie dans une frame : fichiers lus, comparés et écrits en tâche de fond, échangés par la tâche de réglages ; le jeu livré lit une table déjà validée | relecture ; banc `bench/reglages` : aucun pas au-delà de son budget pendant une relecture de fichier de 10 000 clés |
| D14 | oui | Pas de générique dans l'API du registre ; macros dans une crate à part ; ce que la macro produit tient en une table et deux `match` par ensemble ; la bibliothèque des fichiers de l'auteur est celle qui se construit le plus vite parmi celles qui gardent la forme : F5 de `prep-reglages-formats`, build à froid d'un programme minimal, `toml_edit` 2,04 s, `kdl` 3,82 s, `toml` 2,63 s, `ron` 6,27 s, `serde_json` 2,32 s (dans le bruit de `toml_edit`) ; machine chargée, §12 | C-1 (rapport de P1) ; temps de build de la crate de macros publié |
| D15 | oui | Aucune attente bloquante ; l'étape 1c ne fait que des écritures de champs, bornées par la taille de la version ; la résolution, les bascules de profil et les sources relues se font dans la tâche de réglages, hors du graphe du pas | banc `bench/reglages` : durée de l'étape 1c au p99 sous une rafale de 1 000 écritures et pendant une bascule de profil de 200 réglages |
| D16 | oui | Aucun travail par frame ; une écriture identique ne prévient personne ; seuls les champs changés sont publiés ; la préparation du rendu ne copie que les ensembles changés ; une source relue sans différence ne déclenche rien | `no_work_when_nothing_changes` ; `identical_write_notifies_nobody` ; contribution à C-5 sur `p1-simulation` (dans le bruit du banc) |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `AUT-F14` disponibilité selon le type de build | le même registre dans tous les builds ; un jeu livré limite l'écriture par des droits déclarés, pas en retirant le registre | test : un hôte au profil « jeu livré » lit tous les réglages et écrit ceux du joueur |
| `AUT-F19` ordre qui contredit l'intuition | six sources, une règle ; le joueur bat l'auteur pour ce que l'auteur lui laisse ; la protection de la machine est une limite qui se dit | `user_level_choice_takes_effect` ; `masked_write_warns_and_names_source` |
| `AUT-F20` nom inconnu ignoré | erreur avec fichier, ligne, colonne et noms proches ; module absent : ligne gardée et signalée ; pas de variable fantôme | `unknown_name_in_file_reported_with_line`, `absent_module_line_kept_not_applied` |
| `AUT-F21` écriture non typée | lecture dans le type déclaré, sans conversion | `unconvertible_value_refused` (« abc », 2,7, « On ») |
| `AUT-F22` ni bornes, ni unité, ni description | obligatoires dans la déclaration, vérifiés à chaque écriture, publiés au schéma | C-9 ; `out_of_range_refused_with_range` |
| `AUT-F23` deux systèmes de déclaration | une déclaration, un défaut, un schéma | relecture ; `default_exists_once` (le défaut publié au schéma est celui du constructeur) |
| `AUT-F24` valeur déclarée ≠ effective | structure faite des défauts ; démarrage traité comme un changement de tous les champs | `declared_default_is_running_value` |
| `AUT-F25` moment d'effet non déclaré, redémarrage invisible | trois moments déclarés ; attente de rechargement lisible avec sa cible | `pending_reload_visible_until_target_reloads` |
| `AUT-F26` invalidation grossière | notification par valeur effective changée ; bits par champ ; rien pour une écriture identique | `identical_write_notifies_nobody`, `only_changed_fields_flagged` |
| `AUT-F27` intention perdue à l'enregistrement | le fichier utilisateur garde les choix explicites ; migration avec rapport | `user_choice_equal_to_default_is_kept`, `user_file_migration_reports_kept_renamed_dropped` |
| `AUT-F28` résultat à rang égal imprévisible | aucune source qui va et vient ; plateformes dans l'ordre écrit ; profils sans chevauchement ou avec préséance écrite | `same_inputs_same_result`, `profile_overlap_refused_unless_ordered` |
| `AUT-F29` retour d'écriture pauvre | état effectif relu, `unchanged`, `setting.masked`, refus typés | `write_returns_effective_state` (`commandes.md`) appliqué aux réglages |
| `AUT-F30` niveaux de qualité opaques | un niveau est un profil lisible ; écarts des groupes listés ; comparaison de deux profils | `selector_deviations_listed`, `profile_diff_lists_all_values` |
| `AUT-F31` chaîne de profils : cas dégénérés silencieux | profil inconnu, parent absent, cycle, profondeur : erreurs au chargement, avec la chaîne ; un appareil qu'aucun fichier ne reconnaît reçoit les règles sur ses faits, jamais un profil vide (§3.6) | `profile_cycle_refused`, `profile_unknown_parent_refused` |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-REG-1` registre unique, déclaration unique, lecture sans coût | MUST | oui | §3.3, §3.9 | mesurable (`bench/reglages`) |
| `T-REG-3` test de couverture des réglages en CI | MUST | oui | §3.15, §12 | mesurable |
| `T-NET-1` réseau : réglages qui font la partie, imposés par l'autorité | SHOULD (P9) | préparé (DEC-136) | `simulation` par monde, valeurs imposées, empreinte (§3.17) | spécifiée seulement en P1 ; mesurable avec P9 |
| `T-REG-2` niveaux de rendu | MUST (P3) | préparée | sélecteurs, profils, faits, limites (§3.5, §3.6) ; le contenu est à `niveaux-de-rendu.md` | — |
| `T-REG-4` schéma des réglages écrit dans le projet, directive `#:schema` | SHOULD | **oui** (seconde passe) | `setting.schema.generate`, directive en tête des fichiers de l'auteur (§3.11) ; renvoi du 2026-12-03 (amendement 26 point 4, validé par DEC-233) : pas de directive dans le fichier Global, hors de tout projet | `schema_file_validates_all_shipped_files` |
| `T-REG-5` lecture dans un système chaud : un chargement de la copie publiée, prouvé contre ses rivales | MUST | **oui** | la copie publiée (§3.9) ; banc contre `AtomicU64`, `RwLock` et `arc-swap` 1.9.5 (MIT OR Apache-2.0, dans le banc seulement) | `prep-reglages-lecture` : 1, 4 et 8 threads, avec et sans écritures concurrentes, publié avec la machine |
| `T-PIL-5` texte non fiable | MUST | **oui** (ses commandes) | textes des valeurs et positions de fichiers marqués `untrusted` (§3.14) | `export_marks_file_texts_untrusted` |
| `T-DOC-5` fusion par champ, étendue aux fichiers de réglages (DEC-145 : mêmes règles pour tout fichier versionné) | MUST | **oui** (sa part) | `file::merge3` par nom de réglage, conflits listés dans le fichier (§3.11) | `settings_merge3_*` |
| `T-DOC-8` écriture d'un fichier sans le perdre | SHOULD | **oui** (sa part) | les fichiers de réglages s'écrivent par le mécanisme commun de `commandes.md` §3.4.1 (remplacement, synchronisation du fichier et du dossier) ; table de §3.19 | `prep-durable-plateforme` (conçu pour Linux et Windows) |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | type de réglage `Rate`, cadence rationnelle exacte, jamais un flottant (§3.3) ; portée `output` pour une cadence par étage de sortie (§3.4) | `rate_setting_round_trips_exactly`, `output_scope_resolves_per_output` (L1) |
| `T-FILM-10` espace colorimétrique déclarable | MUST | **oui** (sa part) | type de réglage `ColorSpace` (§3.3) | `color_space_setting_lists_its_values` (L1) |
| `T-CAO-9` unités photométriques déclarables | SHOULD | **oui** (sa part) | l'unité d'un réglage vient de la même liste fermée que la réflexion, dont `PhotometricUnit` (§3.3) | tests de déclaration (L2) |
| `T-ANI-15` budget d'animation lu par la boucle | MUST | **sa part seulement** | aucun budget sous `anim.*` : la seule clé est `frame.family.<famille>.budget_permille` (§3.18, `frame.md` §9) | revue de la table des réglages ; `prep-anim-budget` (P6b) |
| `T-UI-7` accessibilité : portée de réglages « utilisateur » lue de la plateforme | MUST | **oui** (sa part) | `scope = user` (§3.4), faits `platform.a11y.*` (§3.19), famille `ui_access.*` (§3.18) ; l'arbre AccessKit et les contrôles sont à P2 et P3b | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts` (L1) ; `prep-ui-a11y` (P3b) |
| `T-MON-1`, `T-MON-4` réglages du monde | MUST | **sa part** | famille `world.*` : taille de cellule `simulation` et de build, rayon dérivé de `v × L + r`, budgets en fraction du pas (§3.18) ; déclarés en P6 | — |
| `T-EFX-24` effets réglables par plateforme | MUST (P2, P6b) | **sa part** | famille `effects.*`, budget en fraction de la période d'image, quatre niveaux de détail avec hystérésis (§3.18) | — |
| `T-JEU-12` accessibilité des entrées dans le modèle | MUST (P6b, P7) | **sa part** | famille `input.*` en portée `user` (§3.18) ; XAG 107 plancher | — |
| `T-WEB-5` interface de stockage asynchrone (les deux chemins de DEC-215) | MUST | **oui** (sa part) | tous les fichiers de réglages par `StorageBackend` (§3.20) ; au chemin 1, le stockage de Trillion3D ; au chemin 2, `WebStorage` | `settings_round_trip_on_memory_storage` (L3) |
| `T-PIL-1`, `T-PIL-2`, `T-PIL-3` | MUST | oui (par `commandes.md`) | commandes génériques `setting.*` dans le registre de commandes ; elles marchent sans fenêtre ; elles entrent au test de parité | mesurable |
| `T-CPU-1` alignement, pas de faux partage | MUST | oui (ce qui le concerne) | le registre n'a qu'un propriétaire à la fois ; chaque monde a ses copies publiées, aucune ligne de cache partagée entre deux mondes | mesurable |
| `T-CPU-3` mimalloc, arènes, pools | MUST | oui (usage) | aucune allocation à l'étape 1c ni, en régime établi, dans la tâche de réglages ; libérations rendues aux tâches de fond | mesurable |
| `T-CPU-5` pas de mutex sur le chemin d'une frame | MUST | oui | aucun verrou : un seul écrivain par propriété (le registre déplacé dans la tâche de réglages) ; l'étape 1c tient son monde en exclusif | mesurable |
| `T-LAT-6` rien de bloquant dans une frame | MUST | oui | fichiers en tâche de fond ; travail de l'étape 1c borné par la taille de la version | mesurable |
| `T-CPU-8` changements différés appliqués en lot | SHOULD | oui | les écritures sont regroupées en une version, appliquée en lot à l'étape 1c de chaque monde | mesurable |
| `T-CPU-2`, `T-CPU-4`, `T-CPU-6`, `T-CPU-7` | — | sans objet | aucune boucle de calcul, aucun thread à placer, aucun pas de simulation, aucun gros tas | — |

### État de l'art

Recherches du 2026-11-17. Rien ici ne touche à l'image ; le gain attendu est l'absence de
coût de la lecture et la prévisibilité, pas des images par seconde de plus.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| Pile des origines d'une clé de réglage (chaque fichier qui l'a posée, la plus récente en tête) | registre de réglages d'O3DE, version 26.05 : https://docs.o3de.org/docs/api/frameworks/azcore/class_a_z_1_1_settings_registry_origin_tracker | répondre « d'où vient cette valeur » sans lire le journal | oui, et dépassée : la provenance donne aussi les valeurs masquées, la position (directe ou profil), la limite appliquée et ce qui reviendrait | `source_list_shows_what_comes_back` |
| Métadonnées de provenance portées par chaque valeur extraite, gardées à travers les fusions et dans les erreurs | `figment` 0.10.19 : https://docs.rs/figment | messages d'erreur qui nomment la source fautive | l'idée, oui ; la bibliothèque, non (§11) | `unknown_name_in_file_reported_with_line` |
| Spécialisations par plateforme : réglages surchargés par des étiquettes de fonctionnalité ; fichiers spécialisés par étiquette, dans un ordre fixé | Godot, étiquettes de fonctionnalité : https://docs.godotengine.org/en/4.4/tutorials/export/feature_tags.html ; O3DE, spécialisations : https://docs.o3de.org/docs/user-guide/settings/ | des valeurs par famille d'appareils sans copier le projet | oui, en fichiers de plateforme à conditions sur des faits, dans un ordre écrit ; dépassée : chez Godot la lecture ordinaire ignore les surcharges (il faut une autre fonction) ; ici il n'y a qu'une valeur effective, et les conditions se réévaluent quand un fait change | `platform_order_is_written_order`, `fact_change_reresolves_only_affected` |
| Profils de build qui surchargent les réglages du projet et choisissent les niveaux de qualité inclus | Unity 6, « Customize settings with build profiles » : https://docs.unity3d.com/Manual/build-profiles-override-settings.html (lu par résumé de recherche) | — | non sous cette forme : la plateforme se choisit à l'exécution par les faits, pas au build ; le build ne fixe que les réglages de build (§3.13) | — |
| Portées déclarées par réglage (application, machine, espace de travail, ressource, langage) | Visual Studio Code, « User and workspace settings » : https://code.visualstudio.com/docs/configure/settings (lu par résumé de recherche) | dire où un réglage a le droit d'être posé | oui : `sources` et `writer` par réglage (§3.3) | C-9 (présence) ; `setting.source_not_allowed` testé |
| Configuration typée avec contraintes évaluées et modèles amendables | Pkl, publié par Apple le 2024-02-01 : https://pkl-lang.org/blog/introducing-pkl.html | refuser une valeur fausse avant qu'elle serve | l'idée (types, bornes, contrôles de combinaison), oui ; le langage, non : un fichier de réglages reste une donnée sans évaluation (D9) | `invalid_combination_names_settings` |
| TOML 1.1 (tables en ligne sur plusieurs lignes, nouvelles séquences d'échappement) et édition qui garde la forme | https://toml.io/en/v1.1.0 (publiée en décembre 2025) ; `toml_edit` 0.25.19 | fichiers lisibles, commentés, fusionnables ligne à ligne, que l'éditeur modifie sans les réécrire | oui, pour les fichiers de l'auteur ; non pour le fichier du joueur (JSON, règle 2) | `prep-reglages-formats` (§12, « Résultats ») : F1 0,34 ms pour 1 000 clés, F4 une seule ligne changée pour chaque genre, F7 position de chaque valeur ; F6 : 161,8 Kio ajoutés au jeu livré, au-delà des 150 Kio de la règle 2 |
| Détection de changement des ressources de l'ECS (`is_changed`, écriture qui marque le tic) | Bevy, `DetectChanges` : https://docs.rs/bevy/latest/bevy/prelude/trait.DetectChanges.html | systèmes qui ne tournent que si leurs réglages changent | oui, par celle de notre ECS (accordé, `ecs.md` §3.6) ; dépassée par les bits par champ | `only_changed_fields_flagged` |
| Réflexion à une seule dérivation qui sert la sérialisation, l'affichage et l'analyse d'arguments | `facet` 0.50 (préversion) : https://crates.io/crates/facet | une dérivation pour le schéma et les fichiers | renvoyée à `ecs.md`, qui conçoit la réflexion : ce design en consomme les descripteurs | — |
| Schémas JSON 2020-12 d'où une interface tire ses formulaires | spécification JSON Schema 2020-12 ; pratique des générateurs de formulaires | formulaires de l'éditeur sans code écrit à la main | oui, par le rédacteur de schémas de `commandes.md` | `schema_matches_validation` (le schéma ne ment pas sur la validation) |
| Une empreinte des réglages et des listes de contenu qui doivent correspondre, comparée quand un client se connecte (Netcode for GameObjects : `NetworkConfig.GetConfig` rend un hachage SHA-256 d'une partie de la configuration, `CompareConfig` le compare ; DEC-136) | https://docs.unity3d.com/Packages/com.unity.netcode.gameobjects@2.3/api/Unity.Netcode.NetworkConfig.html (lu le 2026-11-18) ; étude `docs/references/etude-multijoueur.md` | un client aux règles différentes refusé avant de jouer | **oui, et au-delà** : l'empreinte ne couvre que ce qui change la partie (les réglages `simulation`, par monde) ; ces réglages sont **imposés** au monde qui ne fait pas foi par le mécanisme du rejeu, si bien qu'un écart ne peut pas apparaître en cours de partie ; une commande la rend (`setting.get_fingerprint`) | `mirror_track_simulation_settings_imposed` |

### Notions tirées de Trillion3D

Étude `trillion3d-niveaux-de-rendu.md` (lue le 2026-11-16). Le registre à sources
ordonnées, la validation, les refus nommés et le schéma généré sont du mainteneur (classe
3, étude §10.0) ; l'échelle, les groupes et les valeurs des niveaux, établis venir d'Unreal,
ne se reprennent pas et ne servent pas ici.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Registre typé à cinq sources (défaut, scène, qualité, page, éditeur), défaut qui référence la constante du moteur (§4.1) | dépassé : six sources, dont la plateforme et l'utilisateur ; les profils ne sont pas une source mais un choix dans une source ; le défaut n'existe qu'une fois | `same_inputs_same_result` |
| Un crochet n'est appelé que si la valeur résolue change ; une écriture cachée n'appelle rien (§4.1) | retenu ; dépassé : l'écrivain apprend qu'il est masqué, et par quoi | `identical_write_notifies_nobody`, `masked_write_warns_and_names_source` |
| Piège « réglage sans effet » : une valeur écrite à la main sur un groupe à niveau nommé est réécrite par le niveau (`noEffect`, §4.4 et §8, piège 1) | dépassé : un profil ne réécrit jamais une valeur directe ; la valeur directe de même source le bat toujours | `selecting_level_keeps_direct_values` |
| Un groupe posé à un niveau nommé écrase ce que la page avait posé à la main sur ses réglages (§4.1) | dépassé par la même règle | idem |
| Validation par type et bornes, refus nommés (§4.2) | retenu ; dépassé : codes stables, plage admise dans le message, limites d'appareil | `out_of_range_refused_with_range` |
| Réglages décidés à l'ouverture, écriture ensuite refusée (`atOpen`, §3.5) | dépassé : moment `reload` déclaré ; l'écriture est acceptée et l'attente se lit | `pending_reload_visible_until_target_reloads` |
| Un monde ouvert ne relit pas une nouvelle mesure de la machine (§3.3, piège 5, Q-10) | dépassé : un fait qui change réévalue les plateformes et prévient les consommateurs | `fact_change_reresolves_only_affected` |
| Réglages rangés ailleurs que leur sujet (§8, piège 7) | dépassé : le groupe se déclare à côté du réglage ; un profil qui sort de son groupe est refusé | `profile_writes_outside_group_refused` |
| Dérive de la documentation : un texte décrit un niveau qui n'est pas le bon (§8, piège 6) | dépassé : manuel et aides générés du schéma | `manual_matches_schema` |
| Schéma généré, aides séparées (738 Kio ramenés à 215 Kio, §4.5) | retenu : forme `index` et forme `full` | test : taille de la forme `index` publiée par le rapport |
| La lecture du résultat de mesure rendait les tableaux partagés, qu'un script pouvait modifier (`hardware`, §8) | sans objet en natif : une commande rend une copie sérialisée ; aucune référence au registre ne sort | — |
| Familles de réglages refusées tant que le module est éteint (§4.3) | changé : DEC-101 veut qu'un réglage d'un module éteint se lise et s'écrive, avec un avertissement ; seul un module absent n'a pas de réglages | `module_states_reported` (réglages) |
| Aucune préférence de qualité du joueur persistée par le jeu exporté (§4.4) | dépassé : source utilisateur, fichier de choix explicites | `user_choice_equal_to_default_is_kept` |

### Export web

DEC-215 : deux chemins. **Chemin 1**, le principal : le projet est converti vers Trillion3D, et seule
la logique de jeu est compilée en WebAssembly. **Chemin 2**, plus tard (P8b, `export-web-webgpu.md`) :
notre moteur entier tourne dans le navigateur avec WebGPU, registre de réglages compris.

| Fonction du système | Chemin 1 : conversion vers Trillion3D | Chemin 2 : notre moteur avec WebGPU (P8b) |
|---------------------|----------------------------------------|-------------------------------------------|
| valeurs du projet et de la scène | gardées : la table de correspondance d'`export-web.md` relie chaque réglage exportable au réglage de Trillion3D ; un réglage sans équivalent est listé avant l'export (T3D-8) | gardées telles quelles |
| sélecteurs et profils de niveaux de rendu | réduits : chaque profil est relié à un niveau de Trillion3D par la table de l'export ; ce qui ne correspond pas est listé | gardés ; une plateforme « web » du projet se choisit par ses faits (`device.class = browser`) |
| fichiers de plateforme, conditions sur les faits, limites | réduits : l'export choisit une plateforme « web » du projet et l'aplatit en valeurs du projet | gardés |
| source utilisateur, fichier du joueur, profils (`scope = user`) | perdus : Trillion3D ne garde pas de préférence du joueur (étude §4.4), listé comme perdu | gardés, dans `WebStorage` (§3.20) ; faits d'accessibilité lus des préférences du navigateur (§3.19) |
| stockage des fichiers (T-WEB-5) | celui de Trillion3D, derrière `StorageBackend`, pour ce que le module de jeu lit | `WebStorage`, OPFS et IndexedDB (§3.20, `commandes.md` §3.18.7) |
| réglages de build | réduits : la valeur compilée devient une valeur du projet, ou est listée si le web n'a pas l'équivalent | comme en natif (une sortie compilée pour la cible web) |
| provenance, commandes `setting.*`, événements | perdus : outils du natif | gardés, par le pont de l'hôte (`commandes.md` §3.18.8) |
| réglages `simulation`, valeurs imposées, empreinte (DEC-136) | réduits : les réglages `simulation` se reportent comme des valeurs du projet ; l'imposition et l'empreinte ne passent pas | gardés ; le multijoueur est à `export-web-webgpu.md` |

## 9. Surface de commande

Toutes les commandes sont **génériques** : aucune commande par réglage, le catalogue ne
grossit pas avec leur nombre (`commandes.md` §3.11). Domaine `setting`, du socle. Phases :
`immediate` pour les métadonnées figées, `frame_boundary` en `scope = global`
(`commandes.md` §3.15 : acceptées à la frontière de la piste principale, exécutées au point
de service) pour tout ce qui lit ou change l'état du registre, `background` pour l'écriture d'un fichier
après la pose par la tâche de réglages. Toutes rendent l'enveloppe
`t3dd.result.v1` et acceptent l'essai à blanc.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `setting.list` | `prefix?`, `module?`, `group?`, `changed_only?` (différent du défaut), `pending_only?`, `cursor?`, `limit?` | page : nom, type, valeur effective, source gagnante, unité, état du module | `observe` | non | — |
| `setting.search` | `query`, `limit?` | noms classés et leur ligne de description | `observe` | non | — |
| `setting.describe` | `name` | déclaration complète : schéma, défaut et origine, bornes et limites de l'appareil, unité, description, sources admises, `writer`, moment et raison, groupe, `rebuilds`, module et son état, `since`, `renamed_from` | `observe` | non | — |
| `setting.get_schema` | `format: index\|full`, `fingerprint_only?` | schéma JSON 2020-12 de tous les réglages présents, sélecteurs, profils et leurs écritures (§3.14) | `observe` | non | — |
| `setting.get` | `names` (un ou plusieurs, `nom@piste` admis) ou `prefix`, `facts?` (aperçu d'un autre appareil, sans effet) | valeur effective, valeur qui tourne, attente et cible, source et position gagnantes, limites appliquées, règle dérivée et faits lus ; pour un réglage `track` sans piste : une ligne par piste | `observe` | non | — |
| `setting.source.list` | `name` | provenance complète (§3.7) | `observe` | non | — |
| `setting.pending.list` | — | réglages en attente de rechargement, leur cible, la valeur qui tourne et celle qui attend | `observe` | non | — |
| `setting.set` | `name` (`nom@piste` admis pour un réglage `track`), `value` (ou `"auto"` pour un défaut dérivé), `dry_run?` | état effectif relu, numéro de version ; avertissements | `control` : source session | non | `setting.changed` si la valeur effective change |
| `setting.clear` | `names` ou `prefix` ou `all`, `dry_run?` | réglages retirés de la session, valeurs qui reparaissent | `control` | non | `setting.changed` |
| `setting.user.set`, `setting.user.clear` | comme `setting.set`, `setting.clear` | état relu ; fichier utilisateur réécrit en tâche de fond | `persist` (copie précédente gardée) | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.changed`, `setting.file.changed` |
| `setting.project.set`, `setting.project.clear` | idem ; `select` pour un choix de profil | état relu ; `settings/project.toml` édité en gardant sa forme | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.set`, `setting.platform.clear` | `platform`, puis idem ; `limit {min?, max?}` pour une limite | idem, sur le fichier de la plateforme | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.save` | `names` ou `prefix` ou `all`, `to: user\|project\|platform`, `platform?`, `keep_in_session?` | valeurs déplacées de la session vers le fichier visé | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.file.changed` |
| `setting.export` | `path?`, `include: effective\|explicit`, `with_provenance?` | ensemble des valeurs (REG-10), ou chemin écrit | `observe` sans `path`, `persist` avec | non (récupérable : copie gardée par `replace_file`, toujours) | — |
| `setting.import` | `path` ou `values` | valeurs posées dans la session, refus ligne par ligne | `control` | non | `setting.changed` |
| `setting.diff` | `a`, `b` : chacun un export, un fichier ou une source | réglages qui diffèrent, avec les deux valeurs | `observe` | non | — |
| `setting.selector.list` | — | sélecteurs, leurs profils, le profil actif, la source du choix, les groupes qui s'écartent du profil global | `observe` | non | — |
| `setting.profile.list` | `selector?` | profils, fichiers, parents | `observe` | non | — |
| `setting.profile.describe` | `selector`, `profile` | valeurs posées (chaîne de parents résolue), groupe, fichier et lignes | `observe` | non | — |
| `setting.profile.diff` | `selector`, `a`, `b` | réglages qui diffèrent entre deux profils (comparer deux niveaux, EX-20) | `observe` | non | — |
| `setting.profile.check` | — | chevauchements, cycles, parents absents, profondeur, écritures hors groupe, profils du projet qui remplacent ceux du moteur | `observe` | non | — |
| `setting.profile.create` | `selector`, `profile`, `file?` (par défaut `settings/profiles/<sélecteur>.toml` du projet), `extends?`, `after?`, `values?` (nom → valeur), `dry_run?` | profil écrit dans le fichier, en gardant sa forme ; chaque valeur validée par la fonction de §3.8 (type, bornes, groupe du sélecteur) ; résultat de `setting.profile.check` sur l'ensemble ; réglages changés si le profil est choisi | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.file.changed`, `setting.changed` |
| `setting.profile.set` | `selector`, `profile`, `values?`, `extends?` (`null` retire le parent), `after?` (liste complète), `dry_run?` | idem, sur un profil existant ; un profil livré par le moteur ou un module n'est jamais modifié : la commande écrit dans le projet un profil de même nom, qui le remplace (avertissement `setting.profile_replaced`, §3.5) | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.profile.clear` | `selector`, `profile`, `names` ou `all`, `dry_run?` | valeurs retirées du profil ; ce qui reparaît dans chaque piste | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.profile.remove` | `selector`, `profile`, `dry_run?` | profil retiré de son fichier ; refusé tant qu'une source le choisit ou qu'un autre profil l'étend (`setting.profile_in_use`, avec la liste) | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.list` | — | fichiers de plateforme dans l'ordre du projet, résultat de leurs conditions et la raison, limites | `observe` | non | — |
| `setting.platform.create` | `platform`, `match?` (fait → valeur, ou `{min?, max?}`), `position?` (`first`, `last` par défaut, `before: <nom>`, `after: <nom>`), `dry_run?` | `settings/platforms/<nom>.toml` créé, le nom inscrit dans `[platforms] order` de `settings/project.toml` ; conditions validées (fait connu, type du fait) ; résultat des conditions sur la machine courante | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | `setting.file.changed`, `setting.changed` si elle s'applique |
| `setting.platform.remove` | `platform`, `dry_run?` | fichier retiré (sa dernière version gardée dans la réserve de copies commune) et nom retiré de l'ordre ; réglages changés | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.match.set` | `platform`, `conditions` (fait → valeur ou `{min?, max?}`), `dry_run?` | conditions posées dans `[match]` ; une condition qui ne porte que sur un nom rend l'avertissement `setting.platform_matches_by_name_only` ; résultat sur la machine courante et sur les machines synthétiques | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.match.clear` | `platform`, `facts` ou `all`, `dry_run?` | conditions retirées ; un fichier sans condition s'applique partout, et la réponse le dit | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.platform.order.set` | `order` (liste complète des plateformes), `dry_run?` | `[platforms] order` réécrite ; refusé si un nom n'a pas de fichier (`setting.platform_unknown`) ou si un fichier existant manque à la liste (`setting.platform_not_listed`) ; réglages changés | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) | idem |
| `setting.fact.list` | — | faits (niveaux de cœurs, quel qu'en soit le nombre, cœurs disponibles, énergie…), leur valeur, leur fournisseur, s'ils changent en marche, simulés ou non | `observe` | non | — |
| `setting.machine.check` | `machines?` (par défaut la table synthétique de §3.6), `prefix?` | pour chaque machine : fichiers de plateforme qui s'appliquent, valeurs effectives, défauts dérivés, valeurs ramenées par une limite, erreurs | `observe` | non | — |
| `setting.fact.simulate` | `facts` | faits remplacés pour la session (développement seulement) ; réglages changés | `control` | non | `setting.fact.changed`, `setting.changed` |
| `setting.fact.clear` | `names?` | faits réels rendus | `control` | non | idem |
| `setting.file.list` | — | fichiers lus : source, chemin, format, empreinte, état, erreurs, lignes gardées d'un module absent, et si le fichier a changé sur le disque depuis sa lecture (empreinte) ; les copies gardées se listent par `backup.list` de `commandes.md` | `observe` | non | — |
| `setting.file.check` | `path?` | erreurs et avertissements avec ligne et colonne ; valeurs du projet masquées sur chaque plateforme ; depuis la seconde passe, conflits de fusion restants | `observe` | non | — |
| `setting.file.merge` (seconde passe, §3.11 ; verbe `merge` de `commandes.md` §9.3) | `base`, `ours`, `theirs` (chemins), `out?`, `dry_run` | conflits listés (nom, base, nôtre, leur) ; fichier écrit | `persist` avec `out`, `observe` sinon | non | — |
| `setting.schema.generate` (seconde passe, T-REG-4) | `path?` (défaut `.t3dd/schema/settings.schema.json`) | chemin écrit, empreinte | `persist` | non | — |
| `setting.user.create` (troisième passe, §3.4) | `profile`, `from_platform?` (vrai par défaut) | profil créé ; valeurs de départ écrites depuis les faits d'accessibilité de la plateforme | `persist` (le fichier du profil) | non | `setting.changed` |
| `setting.user.list` / `setting.user.remove` (troisième passe) | — / `profile` | profils vivants et leurs joueurs liés / profil retiré, son fichier mis à la corbeille (`commandes.md` §3.4.1) | `observe` / `persist` | non | `setting.changed` |
| `setting.file.reload` | `path?` (tous si absent) | sources relues ; réglages changés | `control` | non | `setting.file.changed`, `setting.changed` |
| `setting.file.migrate` | `path`, `dry_run?` | fichier réécrit : noms renommés, format monté ; rapport gardé, renommé, abandonné, **avec la valeur de chaque ligne abandonnée** | `persist` | non (récupérable : copie gardée par `replace_file`, toujours) ; les lignes abandonnées restent aussi dans le rapport | `setting.file.changed` |
| `setting.coverage.check` | — | rapport C-9 : réglages incomplets, `to_measure` restants | `observe` | non | — |
| `setting.get_fingerprint` | `track?` | empreinte des réglages `simulation` de la piste, et la liste de leurs noms (DEC-136, §3.17) | `observe` | non | — |
| `project.build_setting.set` (outil `t3dd`, domaine `project`) | `name`, `value`, `project` | configuration du build du projet écrite (option ou `[env]`, §3.13) ; un nouveau build est nécessaire | `persist` | non | — |
| `project.build_setting.list` (outil `t3dd`) | `project` | réglages de build, valeur configurée, valeur du dernier build | `observe` | non | — |

**Éditer les profils et les plateformes.** Tout ce qu'un fichier de profils ou de
plateforme contient s'écrit par commande : un profil (ses valeurs, `extends`, `after`) par
`setting.profile.create`, `set`, `clear` et `remove` ; un fichier de plateforme, ses
conditions et l'ordre des plateformes par `setting.platform.create`, `remove`,
`match.set`, `match.clear` et `order.set` ; ses valeurs et ses limites par
`setting.platform.set` et `clear`. Toutes sont de classe `persist`, acceptent l'essai à
blanc, éditent le fichier en gardant sa forme (§3.11) et passent par la même validation
(§3.8). L'éditeur de P3b édite les niveaux et les plateformes par elles seules.

**Destructrice ? Pourquoi « non » pour les commandes qui retirent des lignes.** Une
commande `persist` qui retire une ligne, un profil ou un fichier (`*.clear`, `*.remove`,
`setting.file.migrate`) écrit par `PersistCtx::replace_file`, **le seul mécanisme de copie
de secours du moteur** (`commandes.md` §3.4.1, DEC-072) : la version précédente du fichier
est **toujours** gardée (un lien dur quand le système de fichiers le permet, une copie
sinon ; jamais zéro copie), dans la réserve commune (`persist.backup_dir`,
`persist.backups_kept`), et `backup.restore` la remet. Ce design n'a ni réglage ni commande
de copie à lui. Ce qui est retiré se récupère donc par une commande, sans outil de
versions : c'est la classe `persist` de `commandes.md` §3.4 (« récupérable : corbeille ou
copie »), et non `destroy` (« écrasement sans copie »).

**Ce que déclenche la remise d'un fichier de réglages** (ce qui est propre à ce design) :
une fois `backup.restore` fait sur un fichier que le registre a lu, ce fichier est relu en
tâche de fond et échangé par la tâche de réglages comme par `setting.file.reload` (§3.10) :
seuls les réglages dont l'entrée change sont recalculés, `setting.file.changed` et
`setting.changed` partent. Comment le registre apprend la remise est un point ouvert (§13) ;
en attendant, le repli de §13 s'applique. `setting.file.migrate` met en plus, dans son rapport, la valeur de chaque ligne
abandonnée.

Commandes déclarées par d'autres designs avec ce mécanisme : `scene.setting.set`,
`scene.setting.clear`, `scene.setting.list` (source scène, classe `edit`, un pas
d'annulation : `scene.md`) ; `dev.hardcoded.check` (outillage du dépôt, `xtask`, §3.15).
Le verbe `reload` n'est pas dans la liste de `commandes.md` §9.3 : ce design en demande
l'ajout (« relire depuis le disque et appliquer », §13).

Portée : les commandes qui lisent ou changent l'état du registre sont `scope = global`
(`commandes.md` §3.15) : acceptées à la frontière de la piste principale, appliquées par
la tâche de réglages, au nœud S1 du lot de service qui suit (§3.10). Un système ne peut pas envoyer une écriture : `DeferredWriter::send` exige
`SystemSendable`, que les commandes `scope = global` n'ont pas (refus à la compilation) ;
`command.not_sendable_from_system` sur les chemins sans type connu (§3.10 ; décidé, §13,
question 6).

Sujets d'événements : `setting.changed {name, track?, source, cause, version, invocation, old?, new?}` ;
`setting.pending.changed {name, target, state}` ; `setting.file.changed {path, source,
changed_count}` ; `setting.fact.changed {names}`.

Codes d'erreur du domaine `setting` (liste fermée, `commandes.md` §3.5.3) : `unknown`,
`source_not_allowed`, `not_writable_by_player`, `wrong_type`, `out_of_range`,
`not_in_choices`, `beyond_device_limit`, `build_time`, `invalid_combination`,
`text_too_long`, `list_too_long`, `not_per_track`, `unknown_track`, `not_per_output`, `unknown_output`, `not_per_user`, `unknown_user`, `fact_cycle`, `profile_unknown`, `profile_cycle`, `profile_too_deep`,
`profile_overlap`, `profile_outside_group`, `profile_exists`, `profile_in_use`,
`platform_not_listed`, `platform_unknown`, `platform_exists`, `fact_unknown`,
`file_invalid`, `file_version_too_new`, `file_format_unknown` (extension ni `.toml` ni `.json`,
§3.12), `author_files_absent` (build sans `setting.author_files`, §3.11) ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : `profile_admin_setting` s'ajoute à cette liste, et seize commandes de ce tableau vérifient à la porte l'écriture d'un réglage marqué `admin`, leur classe inchangée (amendement 24 points 4 et 6) ; **renvoi du 2026-12-03** (amendement 26, validé par DEC-233) : `all_projects_absent` s'ajoute à cette liste, les commandes `setting.all_projects.set` et `setting.all_projects.clear` s'ajoutent au tableau, et les seize commandes vérifiées deviennent dix-huit (amendement 26 point 8). Avertissements typés : `masked`, `clamped`, `module_off`,
`pending_reload`, `lost_at_close`, `module_absent_kept`, `profile_replaced`,
`derived_out_of_bounds`, `platform_matches_by_name_only` ; **renvoi de l'amendement 45** :
`outweighs` (la valeur écrite emporte celle d'un autre réglage de son ensemble).

Ce qui ne peut pas être exposé : rien. Un réglage de build ne s'écrit pas à l'exécution,
mais il se lit, et sa commande d'écriture existe dans l'outil `t3dd`.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `setting.strict_files` | booléen | faux ; `reasoning:` un jeu ne doit pas refuser de démarrer pour une ligne fausse, la CI doit la refuser (elle le pose à vrai par `--set`) ; `machine = none` : une politique, pas une capacité | — | — | `global`, `group = none` ; projet, session ; auteur | `reload(resource("settings_files"))` : au prochain chargement des fichiers | — |
| `setting.schema_directive` (seconde passe, T-REG-4) | booléen | vrai ; `reasoning:` une ligne de commentaire qui donne le schéma à tout éditeur de TOML ; `machine = none` | — | — | `global`, `group = none` ; projet ; auteur | prochaine écriture d'un fichier | — |
| `setting.dev_user_dir` (seconde passe, §3.11) | chemin | `derived(user_config_dir, reads = ["os.user_config_dir"])`, puis `t3dd/projects/<identité du projet>` ; `fact` : hors du projet, un fichier par projet | — | — | `global`, `group = none` ; session ; auteur | `reload(resource("settings_files"))` | — |
| `setting.user.follow_platform` (troisième passe, §3.4) | booléen | `false`, `machine = none` ; `reasoning:` une valeur d'accessibilité qui change seule pendant une partie surprend : les faits de la plateforme donnent les valeurs de départ d'un profil, puis la personne décide ; à `true`, un réglage du profil sans entrée posée suit la plateforme en marche | — | — | `user` ; plateforme, utilisateur, session ; `player` | `next_boundary` | — |
| `setting.user_file` | chemin | `derived(user_config_dir, reads = ["os.user_config_dir"])` (fait du §3.6), puis `<studio>/<jeu>/settings.json` (JSON : règle 2 de `prep-reglages-formats`, §3.11) ; `standard:` le dossier de configuration de l'utilisateur que chaque système définit (macOS : `Application Support` ; Windows : dossier connu `%APPDATA%` ; Linux : `$XDG_CONFIG_HOME` de la spécification XDG Base Directory), §3.11 | longueur ≤ `setting.max_text_bytes` | — | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `setting.author_files` | booléen, **réglage de build** (option Cargo `author-files` de `t3dd_settings`, §3.13) | vrai ; `measure: bench/resultats/P1/prep-reglages-formats.json` (règle 2, DEC-126 : `toml_edit` ajoute 161,8 Kio à un programme d'essai minimal, au-delà de 150 Kio) : l'éditeur, l'outil et le jeu en développement lisent et éditent les fichiers de l'auteur ; la préparation d'un jeu livré le pose à faux, à ses deux sorties « test » et « production » (DEC-113, `application-native.md` P7), et le jeu ne lit plus que la table cuite et le fichier du joueur ; `machine = none` : un choix de build, pas une capacité | — | — | `global`, `group = none` ; build ; auteur | au build (§3.13) ; sans lui, les commandes qui touchent un fichier de l'auteur rendent `setting.author_files_absent` (§3.11) | — |
| `setting.user_save_delay_ms` | entier | 500 ; `reasoning:` un curseur qu'on fait glisser écrit à chaque frame ; une demi-seconde sans écriture marque la fin du geste, et une fermeture brutale juste après ne perd que ce geste ; `to_measure: bench/reglages, scénario « rafale »` (nombre d'écritures de fichier pour un glissé de 2 s) ; `machine = none` : le rythme d'un geste humain, pas une capacité | 0 à 60 000 | ms | `global`, `group = none` ; projet, utilisateur, session ; joueur | immédiat | — |
| `setting.unreadable_user_file_suffix` | texte | `".unreadable"` ; `reasoning:` un fichier utilisateur illisible est mis de côté sous son nom suivi de ce suffixe et de la date (§3.11) : jamais relu, jamais effacé, et son nom dit pourquoi ; `machine = none` | longueur 1 à 32, mêmes caractères | — | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.max_text_bytes` | entier | 4 096 ; `standard:` la longueur de chemin la plus grande des systèmes visés (`PATH_MAX` de Linux, 4 096 octets) ; un texte de réglage plus long n'est pas un réglage mais une donnée ; `machine = none` | 16 à 1 048 576 | octets | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.max_list_items` | entier | 1 024 ; `reasoning:` une liste de réglage s'écrit à la main ou se choisit dans un formulaire (canaux, chemins, valeurs admises) ; au-delà de mille éléments, c'est une donnée (un fichier de données ou un asset), pas un réglage ; la borne protège la tâche de réglages d'une liste démesurée lue dans un fichier ; `machine = none` | 1 à 1 048 576 | éléments | `global`, `group = none` ; projet ; auteur | immédiat | — |
| `setting.max_profile_depth` | entier | 8 parents ; `reasoning:` au-delà, une chaîne n'est plus lisible par un auteur ; `machine = none` | 1 à 64 | profils | `global`, `group = none` ; projet ; auteur | au prochain chargement des fichiers | — |
| `setting.profile_limit_policy` | choix : `clamp`, `refuse` | `clamp` ; `reasoning:` une valeur de profil au-delà d'une limite d'appareil est ramenée, avec un avertissement (§3.6), pour qu'un profil écrit pour une grosse machine reste utilisable sur une petite ; `machine = none` | — | — | `global`, `group = none` ; projet, session ; auteur | au prochain chargement des fichiers | — |
| `setting.suggestions` | entier | 3 ; `reasoning:` assez pour couvrir une faute de frappe et un renommage, assez peu pour qu'une réponse d'erreur se lise d'un coup d'œil ; `machine = none` | 0 à 16 | noms | `global`, `group = none` ; utilisateur, session ; joueur | immédiat | — |
| `setting.suggestion_max_distance` | entier | 2 ; `reasoning:` nombre de modifications d'une lettre (ajout, retrait, remplacement, interversion de deux voisines) au-delà duquel un nom n'est plus une faute de frappe vraisemblable ; 2 couvre une lettre oubliée plus une interversion ; un nom proposé est aussi un nom du même domaine ou un ancien nom (`renamed_from`) ; `machine = none` | 0 à 8 | modifications | `global`, `group = none` ; utilisateur, session ; joueur | immédiat | — |
| `setting.list_page_size` | entier | 100 ; `reasoning:` la taille de page de `setting.list` et `setting.search` quand l'appel ne donne pas `limit` : une page qu'un agent lit en un appel sans remplir son contexte, et qu'une interface montre sans long défilement ; `limit` la remplace appel par appel, dans les mêmes bornes ; `machine = none` | 1 à 10 000 | entrées | `global`, `group = none` ; projet, utilisateur, session ; joueur | immédiat | — |
| `setting.event_values` | booléen | vrai ; `reasoning:` un client qui suit les changements n'a pas à relire chaque valeur ; seulement pour les scalaires, donc une charge bornée ; un client qui ne veut que les noms le coupe ; `machine = none` | — | — | `global`, `group = none` ; session ; auteur | immédiat | — |
| `setting.fact_settle_ms` | entier | 2 000 ; `reasoning:` un fait qui **rend** des moyens doit rester stable ce temps avant d'être appliqué ; une baisse s'applique tout de suite (§3.6) ; égal à l'intervalle de relecture de la topologie (`ordonnanceur.md`), pour qu'une hausse soit confirmée par une seconde lecture ; `to_measure: prep-ordonnanceur, partie E` (fréquence réelle des changements de mode d'énergie) ; `machine = none` : un délai de confirmation, pas une capacité | 0 à 60 000 | ms | `global`, `group = none` ; projet, session ; auteur | immédiat | — |
| `setting.facts_override` | chemin ou vide | vide ; `reasoning:` les faits sont lus sur la machine ; un fichier de faits donnés remplace la lecture (tests, autre forme de machine, §3.6) ; remplace `task.topology.override` ; `machine = none` | longueur ≤ `setting.max_text_bytes` | — | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `setting.queue_capacity` | entier | 1 024 entrées ; `reasoning:` la rafale la plus grosse attendue entre deux lots de service est un agent qui écrit un à un les réglages d'un profil (quelques centaines) : elle tient entière ; au-delà, `command.busy` dit d'attendre plutôt que de laisser grossir la file ; `to_measure: bench/reglages, scénario « rafale »` ; `machine = none` : le rythme des appels, pas la machine | 16 à 65 536 | entrées | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `setting.delta_capacity` | entier | 4 096 champs par version et par piste ; `reasoning:` la plus grosse version attendue est la bascule d'un sélecteur global, qui touche au plus tous les réglages des groupes de rendu (de l'ordre du millier à la fin de P3, §6) : elle tient sans grandir ; au-delà, le tampon grandit dans la tâche de réglages (une allocation hors de l'étape 1c, comptée et signalée au journal) : une version n'est jamais coupée entre deux pas ; `to_measure: bench/reglages, scénario « profil »` ; `machine = none` : la taille des profils, pas la machine | 64 à 1 048 576 | champs | `global`, `group = none` ; projet ; auteur | `reload(host)` | — |
| `setting.freeze_warn_ms` | entier | 100 ; **un seuil d'avertissement, pas un budget** : au-delà, un avertissement au journal nomme les étapes lentes du gel et de la première résolution ; rien n'est arrêté ni changé ; `reasoning:` un démarrage plus long que ce qu'une personne perçoit comme immédiat (de l'ordre du dixième de seconde) mérite d'être expliqué ; `machine = none` : il ne règle aucune charge. Sur une très petite machine (un cœur, 1 Gio), un projet de 10 000 réglages peut le dépasser : le journal le dit, rien ne casse ; sur une très grosse, il ne sonne jamais. Le chiffre mesuré sur la machine de mesure (≤ 5 ms pour 10 000 réglages, §12) est un critère du banc, pas un défaut | 1 à 60 000 | ms | `global`, `group = none` ; projet, session ; auteur | `reload(host)` | — |
| `dev.hardcoded.allowed_literals` | liste d'entiers | `[0, 1]` ; `reasoning:` les deux littéraux qui ne portent pas de choix (un compte vide, un élément, un indice de départ), §3.15 ; `machine = none` | 16 éléments au plus | — | `global`, `group = none` ; projet (le dépôt du moteur est le projet de l'outil `xtask`), session ; auteur | au prochain lancement de la commande | — |
| `dev.hardcoded.paths` | liste de chemins | le code du moteur et de son outillage, `crates/*/src`, `xtask/src`, `tools/*/src`, `examples/*/src`, `bench/*/src`, `bench/*/*/src` (`workspace.md` amendements 24, 26 et 37) ; `reasoning:` la règle n°4 vaut pour le moteur, les outils, les exemples et les bancs ; les tests ont leurs propres données ; `machine = none` | 256 éléments au plus | — | `global`, `group = none` ; projet (même projet), session ; auteur | au prochain lancement de la commande | — |
| `dev.hardcoded.excluded_paths` | liste de chemins (dossiers ou fichiers) | les seize bancs préparatoires de `bench/`, nommés un par un (`workspace.md` amendements 26 et 37) ; `reasoning:` ces bancs restent tels quels, la liste est fermée ; `machine = none` | 256 éléments au plus ; `*`, la racine et un chemin absent refusés | — | `global`, `group = none` ; projet (même projet), session ; auteur | au prochain lancement de la commande | — |

Tous ces réglages sont `scope = global` (aucun ne varie d'un monde à l'autre), `group = none`
(aucun niveau de rendu ne les touche) et, sauf `setting.user_file` (dérivé du système),
`machine = none`, avec pour chacun la raison écrite dans sa ligne : délais d'interface,
tailles liées au rythme des appels ou à la taille des profils, politiques ; aucun ne suit le
nombre de cœurs ni la mémoire.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| nombre et ordre des sources | six, §3.4 ; **sept par l'amendement 26** (renvoi du 2026-12-03, Global entre le défaut et le projet, l'ordre relatif des six inchangé ; validé par DEC-233) | contrat : changer l'ordre changerait le sens de tous les fichiers existants (EX-22) |
| règle de composition des profils | §3.4 | contrat, pour la même raison |
| moments de prise d'effet | trois, et quatre sortes de cible | règle n°4 |
| identifiant du format | `t3dd.settings.v1` | identifiant de format |
| liste des types admis dans une structure de réglages | §3.3 | contrat de la macro : un type à mutabilité intérieure ferait de la lecture autre chose qu'une lecture de champ |
| taille d'une valeur scalaire | 24 octets | invariant de structure (stockage dense) |
| grammaire des noms | celle de `commandes.md` §9.3 | contrat de nommage, vérifié par test |
| codes d'erreur et avertissements `setting.*` | §9 | contrat stable : un code ne change jamais de sens |
| les quatre sortes de constantes du contrôle des valeurs en dur | `math`, `format`, `standard`, `structure` | règle n°4, « Ce qui reste une constante » |

### Dans l'éditeur

Sans objet en P1 : l'éditeur arrive en P3b (DEC-063). Ce que ce design lui impose : tous
les formulaires de réglages sont tirés de `setting.get_schema` ; une case modifiée appelle
`setting.set` en essai à blanc pour valider, puis la commande de la source visée ; à côté
de chaque valeur, la source gagnante et un accès à `setting.source.list` ; un réglage
masqué ou ramené par une limite le montre ; un réglage en attente de rechargement le dit,
avec sa cible. Le panneau des réglages et celui des niveaux de rendu se conçoivent dans
`editeur.md` (P3b) et `niveaux-de-rendu.md` (P3).

## 10. Stack et dépendances

Trois critères (DEC-102) : ce que chaque candidate sait faire face aux besoins, chantiers
à venir compris ; sa vitesse mesurée ; ce que changer toucherait.

**Le format des fichiers.**

| Besoin du moteur (et le chantier où il arrive) | TOML (`toml_edit`) | KDL (`kdl`) | JSON (`serde_json`) | RON (`ron`) | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------|------|------|-----------------------------------------------|
| commentaires dans un fichier de l'auteur (P1) | offert | offert | absent | offert | un format sans commentaires ne se complète pas |
| éditer une clé sans réécrire le fichier (éditeur P3b, outil P1) | offert (`toml_edit`, essayé ; F4 : une ligne changée, la valeur écrite à sa place, pour les quatre genres) | offert, à condition de réécrire nous-mêmes le texte gardé de la valeur (F4 : `set_value` seul ne change rien au fichier) | absent | absent | écrire nous-mêmes un éditeur qui garde la forme : un analyseur complet de plus |
| un diff d'une ligne par changement, fusion simple dans un outil de versions (P1, travail à plusieurs en P8) | offert (une clé par ligne) | offert | partiel (virgules, accolades) | partiel | — |
| valeurs typées par le format, aucune conversion implicite (`AUT-F21`) | offert (essayé) | offert | offert | offert | — |
| position (ligne, colonne) de chaque valeur, pour le lecteur piloté par la réflexion (B3) | offert (`toml_edit`, essayé ; F7 : chaque valeur fautive sur sa ligne, chaque erreur de syntaxe aussi, une clé en double refusée) | offert avec l'option `span` (F7, build `kdl-span`) | absent (F7 : aucune position de valeur ; une clé en double gardée en silence dans une table) : pour le fichier du joueur, **notre lecteur JSON** (§3.11) | absent hors de `serde` (F7 : clé en double gardée en silence) | pour JSON, notre lecteur à positions, quelques centaines de lignes (commandes : sans objet, une commande n'a pas de lignes) |
| norme stable et outils tiers (coloration, validation) | offert (TOML 1.1, décembre 2025) | partiel (KDL 2, peu d'outils) | offert | partiel (format propre à Rust) | — |
| conversion vers l'export web (P8b) | offert : table typée | offert | offert | offert | — |
| profils par appareil, conditions en données (P1, P3) | offert (tables) | offert (nœuds) | offert | offert | — |
| Rust sûr | `forbid(unsafe_code)` dans `toml_parser`, `toml_writer`, `toml_datetime`, `serde_spanned` ; aucun `unsafe` dans `toml_edit` ; `winnow` en contient (46 occurrences, surtout des variantes non vérifiées de découpage) | aucun `unsafe` dans `kdl` (compté) ; tire `miette` | `unsafe` éprouvé | 8 occurrences | — |
| poids dans un jeu livré (F6, ajouté à `serde_json` seul, sans la base commune, niveau `apple-m1`) | **+165 680 octets** (161,8 Kio), au-delà des 150 Kio de la règle 2 | +215 040 octets (210,0 Kio), avec ou sans `span` | 0 : déjà lié par `t3dd_command` ; notre lecteur `[à mesurer : bench/reglages, scénario « fichier du joueur »]` | +165 472 octets (161,6 Kio) | — |
| vitesse (F1 : 1 000 clés lues ; F3 : 206 clés écrites ; F4 : une clé changée dans un document gardé ; médianes, machine chargée, §12) | F1 0,336 ms, F3 80,5 µs, F4 65,5 µs | F1 11,6 ms (avec `span`), F3 0,30 ms, F4 86,0 µs | F1 0,180 ms, F3 21,6 µs (lecture dans une table, sans positions) | F1 0,497 ms, F3 49,5 µs | — |

**Choix** : TOML 1.1, lu et écrit par `toml_edit` (syntaxe, positions, réécriture sans
perte de forme), le sens étant donné par `ReflectReader` de `t3dd_reflect`, à qui le parcours
de l'arbre passe chaque valeur avec sa position (§3.11) : pas de `toml`, pas de `serde` dans
la chaîne des réglages ; même analyseur de base que la scène (`toml_parser` 1.1.5) ; **pour les
fichiers de l'auteur** (règle 1 tenue). KDL écarté : il dépasse le budget de lecture de 5,8 fois à
1 000 clés (11,6 ms pour 2 ms) et pèse plus. **Le fichier du joueur est en JSON** (règle 2 : TOML y
pèse 161,8 Kio, au-delà de 150), lu par notre lecteur à positions et écrit par notre écrivain
(§3.11), `ReflectReader` pour le sens ; `toml_edit` reste hors du jeu livré (option
`author-files`). Règles de décision dans la demande de banc préparatoire
(`docs/plan/P1-bancs-preparatoires/reglages.md`), chiffres au §12. **Ce que changer
toucherait** : le format ne vit que dans le module `file` de `t3dd_settings` (lecture,
écriture, édition) ; le reste du registre ne voit que des tables typées
(`ParsedSettingsFile`) ; changer de format, c'est réécrire ce module et migrer les fichiers
par `setting.file.migrate`, sans toucher une seule déclaration ni un seul consommateur.

**Les bibliothèques de configuration** (`figment` 0.10.19, `config` 0.15.27) ne sont pas
retenues : elles fusionnent des arbres par clés textuelles et rendent les valeurs par
désérialisation, ce qui alloue et cherche par nom à chaque extraction ; aucune ne connaît
les profils, les limites ni la lecture par champ. Leur idée de provenance est retenue
(§8).

**Licences**, résolues le 2026-11-17 dans un projet d'essai hors du dépôt, avec les
options ci-dessous, puis `cargo deny` 0.21.0 avec le `deny.toml` du dépôt :
`bans ok, licenses ok, sources ok` (un avertissement : deux versions de `winnow`, l'une
tirée par `kdl` seulement).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `toml_edit` | 0.25.19+spec-1.1.0 | sans défaut ; `parse`, `display` (**sans** `serde` : la lecture passe par `ReflectReader`) | MIT OR Apache-2.0 | `toml_parser` 1.1.5 (la même que `scene.md`, **avec son option `simd`**, que `scene.md` retient par la règle 7 de `prep-scene-formats` : Cargo unit les options d'une crate partagée, donc `toml_edit` lit aussi par la voie vectorisée), `toml_writer` 1.2.0, `toml_datetime` 1.1.3 : MIT OR Apache-2.0 ; `winnow` 1.0.5 : MIT, avec `winnow/simd` ; **`memchr` 2.8.3 : Unlicense OR MIT** (tiré par `winnow/simd` ; déjà dans `Cargo.lock` ; licence de la liste blanche, contrôlée par `prep-scene-formats` avec ces options : `licenses ok`) ; `indexmap` 2.14.2, `hashbrown` 0.17.1, `equivalent` 1.0.3 : Apache-2.0 OR MIT ; ni `serde_core` ni `serde_spanned` ; `cargo deny` 0.21.0, refait sur un projet qui ne dépend que d'elle : ok ; la chaîne avec `simd` contrôlée de nouveau par `prep-reglages-formats` (fiche du banc : `bans ok, licenses ok, sources ok`) | admise ; **optionnelle**, derrière l'option `author-files` de `t3dd_settings` (active par défaut) : dans l'éditeur, l'outil et le jeu en développement, **pas dans le jeu livré** (règle 2, F6 : 161,8 Kio, §12) ; versions de `toml_parser` et `winnow` épinglées et montées avec celles de `scene.md` |
| `zmij` (écriture des flottants du fichier du joueur) | 1.0.23 | défaut | MIT | aucune dépendance | admise ; déjà dans la chaîne de `serde_json`, que lie `t3dd_command`, et retenue par `scene.md` (sa table des licences) : ne devrait rien ajouter à l'exécutable, attendu et non mesuré (`bench/reglages`, scénario « fichier du joueur ») |
| `toml` | 1.2.1+spec-1.1.0 | — | MIT OR Apache-2.0 | même chaîne, plus `serde_spanned`, `serde_core` | **non retenue** en seconde passe : la lecture passe par la réflexion ; gardée dans le banc comme témoin |
| `kdl` (seconde candidate, pour le banc) | 6.7.1 | sans défaut | Apache-2.0 | `miette` 7.6.0 : Apache-2.0 ; `winnow` 0.7.15 : MIT ; `unicode-width` : MIT OR Apache-2.0 | **non retenue** (règle 1 : la candidate retenue tient ; `kdl` dépasse lui-même le budget de F1) |
| `ron` (candidate du banc seulement) | 0.12.3 | défaut | MIT OR Apache-2.0 | `bitflags` 2.13.2, `serde` 1.0.229, `serde_derive` 1.0.229, `serde_core`, `typeid` 1.0.3 : MIT OR Apache-2.0 ; par `serde_derive` : `syn` 3.0.10, `quote` 1.0.47, `proc-macro2` 1.0.107 : MIT OR Apache-2.0, `unicode-ident` 1.0.27 : (MIT OR Apache-2.0) AND Unicode-3.0 ; `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : ok | admise pour le banc ; non retenue pour le moteur (§11 : aucune édition qui garde la forme, et elle tirerait `serde` dans la chaîne des réglages) |
| `syn`, `quote`, `proc-macro2` | celles de `t3dd_command_macros` (résolues ici : `syn` 3.0.10, `quote` 1.0.47, `proc-macro2` 1.0.107) | `syn` : `full`, `visit` pour `dev.hardcoded.check` ; dérivation : celles des macros de commandes | MIT OR Apache-2.0 ; `unicode-ident` : (MIT OR Apache-2.0) AND Unicode-3.0 | admise | `t3dd_settings_macros` ; `xtask` (contrôle des valeurs en dur) |

### Frontières non Rust

Aucune. Tout tient en Rust sûr : lecture et écriture de fichiers par la bibliothèque
standard, chemins de configuration de l'utilisateur par les variables d'environnement de
chaque système, faits du socle par les interfaces que fournissent `core.md` et
`ordonnanceur.md`. Les bibliothèques tierces qui contiennent du `unsafe` : `winnow`
(analyseur éprouvé, utilisé par Cargo lui-même au travers de `toml`), `serde_json`,
`indexmap`, `hashbrown` (éprouvées, déjà dans l'arbre du moteur).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Une source par mécanisme (qualité, profil, greffon, correctif, aperçu, valeur temporaire…), chacune à son rang | elle couvre chaque usage | c'est la pile de seize rangs de la spec (INV-11) : un ordre que personne ne devine (`AUT-F19`), des sources qui vont et viennent et dont le résultat dépend de l'ordre d'arrivée (`AUT-F28`) ; ici six sources et une règle de profils |
| Les profils d'appareil au-dessus du choix du joueur | protège la machine d'un choix trop lourd | le joueur ne voit plus l'effet de son choix (CL-22) ; la protection passe par des limites qui bornent sans masquer, et le disent |
| Des valeurs posées par un module dans les réglages d'un autre à son chargement | un module se configure seul | dernier chargé gagne (`AUT-F28`) ; remplacé par un profil livré par le module et choisi explicitement par le projet |
| Une pile de sauvegarde pour revenir en arrière d'un profil | défait proprement un remplacement | une restauration saute ce qui a été posé plus haut entre-temps (spec flux 6, étape 5) ; ici chaque source garde ses entrées, rien n'est écrasé, rien n'est à restaurer |
| Une variable fantôme pour un nom inconnu | une valeur peut précéder son module | une faute de frappe ne s'entend jamais (`AUT-F20`) ; ici le domaine dit si c'est un module absent (ligne gardée) ou une faute (erreur) |
| Lire un réglage par son nom ou par un index dans une table à chaque usage | une seule façon de lire partout | une recherche ou une indirection par lecture, et pas de garantie qu'une frame voie des valeurs cohérentes ; ici un champ |
| Une valeur atomique par réglage, lisible de n'importe quel thread | pas de publication à faire | une lecture atomique empêche de garder la valeur dans un registre, ne couvre ni les textes ni plusieurs champs cohérents, et une frame pourrait voir deux réglages liés à moitié changés |
| Une copie par thread de rendu, mise à jour par une file à chaque écriture | lecture locale au rendu | une commande par écriture (spec §6, `AUT-F26`) ; ici une copie à l'extraction, seulement des ensembles changés |
| Des observateurs appelés une fois par frame après tout changement, sans nom | simple à brancher | tous relisent tout, même pour une écriture identique (`AUT-F26`) |
| Déclarer les réglages dans un fichier de données (un schéma) et les lire par nom dans le code | un seul fichier lisible pour tous les réglages | deux endroits à tenir d'accord (`AUT-F23`) ; une lecture par nom dans le code ; ici la structure Rust est la déclaration |
| Une macro déclarative (`macro_rules!`) au lieu d'une macro dérivée | pas de crate de macros, build plus court | messages d'erreur illisibles pour un auteur, pas d'accès aux attributs de la réflexion (`range`, `unit`), structures imbriquées difficiles ; le coût de build de la crate de macros se mesure (D14) |
| `schemars` ou les seules dérivations de `serde` pour décrire les réglages | mûres | une seconde description des types à côté de la réflexion du moteur ; bornes et unités en double (`commandes.md` §10) |
| Un fichier utilisateur qui ne garde que les différences avec le défaut du moment | évite de recopier les défauts | l'intention du joueur se perd quand un défaut change (`AUT-F27`, CL-26) |
| Des préfixes d'ajout et de retrait de liste dans les fichiers (ajouter, retirer, vider) | composer des listes couche par couche | un retrait qui précède l'ajout ne fait rien, sans message (CL-25) ; ici une liste est une valeur, remplacée en entier par la source qui gagne |
| La fusion par « JSON Merge Patch » des fichiers | norme, utilisée ailleurs | ne sait ni poser une valeur nulle ni modifier une liste sans la remplacer : autant poser des valeurs, ce qui est plus lisible |
| YAML | répandu, commentaires | typage implicite (« no », « on » deviennent des booléens) : le défaut même à éviter (`AUT-F21`) ; bibliothèques Rust déclarées obsolètes (`serde_yaml` 0.9.34, `serde_yml`) |
| JSON pour les fichiers de l'auteur | déjà lié | pas de commentaires ; fusions plus difficiles ; retenu pour le seul fichier du joueur, que le moteur écrit (règle 2, §3.11) |
| RON | proche de Rust | aucune édition qui garde la forme ; peu d'outils hors de Rust ; aucune position de valeur et une clé en double gardée en silence (F7) ; 1,5 fois plus lent que `toml_edit` à 1 000 clés (F1 : 0,497 contre 0,336 ms) ; build à froid 6,27 s contre 2,04 s (F5) |
| KDL (`kdl` 6.7.1) pour les fichiers de l'auteur | garde la forme et les positions (option `span`), commentaires | règle 1 : `toml_edit` la tient, donc pas de repli ; et `kdl` ne tiendrait pas le budget de lecture : 11,6 ms à 1 000 clés pour 2 ms, 34 à 40 fois plus lent que `toml_edit` à toutes les tailles, avec ou sans `span` (F1, au-delà du bruit) ; 210,0 Kio ajoutés au jeu livré (F6) ; garder la forme demande de réécrire nous-mêmes le texte de la valeur (F4) |
| TOML par `toml_edit` pour le fichier du joueur aussi | un seul format, un seul lecteur de syntaxe | règle 2 : 161,8 Kio ajoutés au jeu livré, au-delà de 150 Kio (F6, lu à la lettre, décision du mainteneur) ; sur la base commune de la bibliothèque standard, 129,4 Kio, publié sans verdict : le reprendre demanderait d'amender la règle ; non retenu par le mainteneur (§13, question 7, DEC-127) |
| `serde_json` seul pour lire le fichier du joueur, par l'adaptateur `ReflectSeed` de `t3dd_reflect` (`ecs.md` §4 : option `serde`, qui traduit les appels du visiteur `serde` en événements de `ReflectReader` ; c'est la voie des commandes) | déjà lié, rien à écrire, rien de plus dans le jeu | il ne garde pas la position des valeurs (F7), que la règle 2 demande ; une erreur nommerait le réglage, pas sa ligne, sauf une faute de syntaxe ; lu dans une table, il garde en silence une clé en double (F7) ; et cette voie remettrait `serde` dans la chaîne des réglages, que §3.11 exclut (« aucun type de réglage ne dérive `serde` », lecture sans `serde`) ; non retenu par le mainteneur (§13, question 8, DEC-127) |
| Une bibliothèque JSON existante qui garde les positions (une recherche du 2026-11-18 en a trouvé une, `struson`, lecteur en flux dont la documentation montre une position courante : https://docs.rs/struson/latest/struson/reader/struct.JsonReaderPosition.html) | les positions sans code à nous | **pas proposée** : la licence de chaque paquet de sa chaîne, ses options, son `unsafe` et son poids ne sont pas vérifiés (`cargo deny` ne peut pas tourner pendant les bancs) ; à vérifier sur toute la chaîne avant d'être proposée, et seulement si notre lecteur dépasse son budget (§12) |
| `figment` ou `config` comme registre | provenance, fusion de sources | extraction par désérialisation et recherche par nom ; ni profils, ni limites, ni lecture par champ (§10) |
| Des lectures `setting.get` immédiates sur une copie publiée sans verrou | réponse sans attendre la tâche de réglages | une seconde copie de tout l'état et un protocole de publication pour une latence d'au plus un lot de la piste principale, sans usage qui la demande en P1 ; à reprendre par amendement si le banc montre qu'un agent en souffre |
| Une commande dédiée pour appliquer un profil | plus explicite | deux chemins pour une même écriture ; ici choisir un profil, c'est écrire son sélecteur, avec la même provenance et les mêmes droits |
| Le registre comme ressource d'un monde, écrit à la frontière de commandes | le premier brouillon ; aucun transfert | plusieurs mondes passent leur frontière en même temps sur plusieurs workers (`frame.md` §3.4) : il n'y a pas « le » monde, et deux frontières ne peuvent pas écrire le même registre sans verrou |
| Un registre partagé sous verrou, écrit à la frontière de chaque piste | une seule copie | un verrou sur le chemin d'un pas (T-CPU-5) ; et une écriture appliquée au pas de la piste qui l'a reçue en premier ferait dépendre les autres mondes de l'ordre des workers |
| Une valeur atomique par réglage, publiée pour tous les mondes | aucune copie par monde | une valeur peut changer au milieu d'un pas (deux systèmes d'un même pas verraient deux valeurs) ; pas de numéro de pas pour le rejeu ; ni textes ni ensembles cohérents |
| Mettre à jour les copies au point de service (proposition de `ecs.md`) | le conducteur tient déjà le monde | une version déposée pendant un lot de plusieurs pas attendrait la fin du lot ; l'étape 1c de `frame.md` tient aussi le monde en exclusif et donne un numéro de pas exact par piste |
| Un réglage distinct par piste (`frame.sim.rate_hz@apercu` comme nom déclaré) | simple à lire | les pistes naissent et meurent en marche ; un nom par piste ferait varier le catalogue des réglages ; retenu comme adresse d'une entrée de session et d'une lecture, pas comme réglage |
| Laisser un système envoyer `setting.set` | le code de jeu change ses options lui-même | la valeur ne pourrait pas s'appliquer « au pas suivant » de façon déterministe (elle passe par l'écrivain unique) ; ce qui change pendant la partie est une donnée du monde |
| Un défaut numérique mesuré sur la machine de mesure, avec une note | simple ; le chiffre est vrai ici | DEC-105 : le chiffre devient le défaut de toutes les machines sans que personne l'ait décidé ; ici un défaut fixe exige `machine = none`, et le reste est une règle |
| Reconnaître les appareils par le nom de leur puce | précis pour les machines connues | une puce sortie après le jeu ne correspond à rien ; les conditions par capacité sont préférées, et un projet qui ne reconnaît que des noms est signalé |
| Lire les fichiers par `serde` (dérivation sur les types de réglages) | bibliothèques mûres | une seconde description des noms et des bornes à côté de la réflexion ; pas de position par valeur sans `serde_spanned` partout ; ici un seul lecteur, piloté par la réflexion (§3.11) |

## 12. Plan de tests et de mesures

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-9 couverture des réglages | toutes les déclarations des crates du moteur, pour les trois compositions de modules du test de parité de `commandes.md` : défaut dans les bornes et son origine, bornes, unité, description, source admise, `writer`, moment et raison, groupe, `machine = none` ou défaut dérivé ; aller-retour `setting.set` puis `setting.get` par le terminal, MCP et UTCP ; `setting.describe` rend le schéma | test `settings_coverage` (`#[ignore]`, lancé par l'étape `settings-coverage` de `tools/check.sh`, `dev.settings_coverage.check`) ; `setting.coverage.check` | 100 % |
| Valeurs en dur | `dev.hardcoded.check` sur le code des crates du moteur | étape `hardcoded` de `tools/check.sh` | 0 littéral hors des cas admis |
| réglages imposés (DEC-136, §3.17) | deux pistes appariées ; `frame.sim.rate_hz` et `command.play.max_per_second` changés sur l'autorité ; une écriture directe sur le client | `mirror_track_simulation_settings_imposed` (lot L1, avec un faux de `frame.md`) | mêmes valeurs au même pas dans les deux mondes ; empreintes égales ; écriture refusée (`setting.imposed_by_authority`) |
| `simulation` par monde | un réglage `simulation` déclaré `global` | test de compilation refusée (lot L2) | ne compile pas, message qui nomme la règle |
| C-2 zéro allocation | application d'une version à l'étape 1c (écritures scalaires, bascule de profil de 200 réglages) ; 1 000 lectures d'un champ publié dans un système ; tâche de réglages en régime établi, comptée à part ; fenêtre par thread de `core.md` | `step_1c_allocates_nothing`, `hot_read_allocates_nothing`, `settings_task_allocates_nothing_in_steady_state` ; `bench/alloc-frame` | 0 sur les threads du graphe de frame ; 0 dans la tâche de réglages pour des écritures scalaires |
| DEC-105 : aucune machine supposée | résolution de tous les réglages, trois compositions de modules, deux profils d'hôte, sur chaque machine synthétique de §3.6 ; passage en marche d'une machine à une autre | `every_setting_states_machine_dependence` (toutes les crates, `EngineCoreSettings` de la façade compris), `resolves_on_synthetic_machines`, `fact_change_equals_direct_start` | 0 réglage sans `machine = none` ni défaut dérivé ; 100 % des résolutions réussies, dans les bornes et les limites |
| C-5 scène immobile (contribution) | `p1-simulation` en pause, sans écriture ni fichier qui change : compteur de résolutions, de publications et d'événements | `no_work_when_nothing_changes` ; `bench/scene-immobile-cpu` | 0 ; écart dans le bruit du banc |
| Coût de lecture | une boucle chaude qui lit un champ publié contre la même boucle sur une constante | `bench/reglages`, scénario « lecture » | dans le bruit du banc |
| Coût d'un changement | écriture scalaire changée, identique, masquée ; bascule de profil de 200 réglages ; échange d'une source de 1 000 et 10 000 clés ; rafale de 1 000 écritures ; glissé d'un curseur de 2 s (écritures du fichier utilisateur) | `bench/reglages`, scénarios « écriture », « profil », « fichier », « rafale », « plusieurs mondes » (quatre pistes qui appliquent la même version) | ≤ 1 µs par écriture dans la tâche ; ≤ 100 µs par bascule de 200 ; ≤ 50 ns par champ à l'étape 1c ; délai entre l'écriture et l'application dans chaque piste publié (p50, p99) |
| Gel et première résolution ; mémoire | 2 000 et 10 000 réglages, avec fichiers de projet, de plateformes et de profils ; mémoire tenue par ensemble, par réglage et par entrée de source (§3.2, §6) | `bench/reglages`, scénario « gel » | ≤ 5 ms pour 10 000 sur la machine de mesure (critère du banc ; le défaut `setting.freeze_warn_ms` n'en dépend pas) ; mémoire publiée face aux estimations de §6 |
| Chaud ou build | une boucle chaude qui lit un réglage comme champ, puis comme constante compilée | `bench/reglages`, scénario « build contre exécution » | un réglage passe au build dès que la constante est plus rapide au-delà du bruit et qu'aucune combinaison ne rattrape l'écart (§3.13, DEC-130) |
| Format des fichiers | lecture, écriture, édition, poids, temps de build des candidates | banc préparatoire `prep-reglages-formats`, **mesuré** (ci-dessous, « Résultats ») | règles de la demande : appliquées |
| Fichier du joueur en JSON | octets que notre lecteur et notre écrivain JSON ajoutent au jeu livré, par rapport à `serde_json` seul ; lecture et écriture d'un fichier de 200 clés ; erreurs de chaque genre, chacune sur sa ligne | `bench/reglages`, scénario « fichier du joueur » ; tests `player_file_error_has_line_and_column`, `player_file_duplicate_key_refused` | ≤ 150 Kio ajoutés (le budget de la règle 2 ; attendu bien en dessous) ; écriture ≤ 1 ms pour 200 clés (celui de F3) ; lecture publiée |

Tests unitaires et d'intégration prévus, outre la table : `starts_without_any_file`,
`declared_default_is_running_value`, `default_exists_once`, `identical_write_notifies_nobody`,
`masked_write_warns_and_names_source`, `source_list_shows_what_comes_back`,
`same_inputs_same_result` (ordre de découverte des fichiers, de démarrage des modules et de
fin des tâches mélangés), `platform_order_is_written_order`, `selecting_level_keeps_direct_values`,
`user_level_choice_takes_effect`, `profile_writes_outside_group_refused`,
`profile_overlap_refused_unless_ordered`, `profile_cycle_refused`,
`profile_unknown_parent_refused`, `selector_deviations_listed`, `profile_diff_lists_all_values`,
`beyond_device_limit_refused_names_file`, `profile_value_clamped_with_warning`,
`fact_change_reresolves_only_affected`, `unknown_name_in_file_reported_with_line`,
`absent_module_line_kept_not_applied`, `unconvertible_value_refused`,
`out_of_range_refused_with_range`, `invalid_combination_names_settings`,
`not_writable_by_player_in_shipped_game`, `pending_reload_visible_until_target_reloads`,
`session_host_reload_warns_lost_at_close`, `command_line_beats_reloaded_file`,
`user_choice_equal_to_default_is_kept`, `user_file_migration_reports_kept_renamed_dropped`,
`broken_user_file_starts_on_defaults`, `file_reload_applies_without_restart`,
`file_conflict_detected`, `edit_keeps_comments_and_order`, `parse_never_panics` (entrées
aléatoires, TOML et JSON), `player_file_error_has_line_and_column`,
`player_file_duplicate_key_refused`, `player_file_keeps_unapplied_entries` (nom inconnu, module
absent, réglage retiré, valeur refusée recopiés à l'identique ; ancien nom gardé jusqu'à la
migration), `player_file_depth_within_schema`, `player_file_unknown_extension_refused`,
`shipped_build_links_no_toml` (deux parties : le test lit le graphe résolu par
`cargo tree --offline --locked -p t3dd_settings --no-default-features -e normal --prefix none`, lancé par le
`cargo` que Cargo donne au test dans la variable `CARGO`, et vérifie que ni `toml_edit` ni
`toml_parser` n'y sont ; et `t3dd_settings` sans ses options par défaut se construit, lit et
écrit le fichier du joueur : une construction demandée au lot d'outillage LT de `core.md`,
seul propriétaire de `tools/check.sh` et de la CI, dans l'étape qui construit chaque crate
avec ses options, DEC-117), `only_changed_fields_flagged`, `render_slot_keeps_its_settings`,
`systems_read_settings_in_parallel`, `tracks_apply_version_concurrently`,
`version_applied_at_recorded_tick_on_replay`, `track_setting_differs_per_track`,
`global_setting_refused_from_scene`, `system_cannot_send_setting_command` (compilation
refusée : `DeferredWriter::send` d'une commande `setting.*`),
`untyped_setting_command_from_system_refused` (refus nommé
`command.not_sendable_from_system` sur le chemin sans type connu), `fact_change_reresolves_only_affected_derived`, `fixed_default_without_machine_none_refused`
(compilation refusée), `auto_value_returns_to_rule`, `name_only_platform_reported`,
`unknown_machine_gets_rules`, `reader_error_has_line_and_column`,
`schema_matches_validation` (valeurs tirées du schéma,
même verdict que la validation), `manual_matches_schema`, `module_states_reported`, et les
tests de compilation refusée de la macro (champ sans bornes, sans unité, sans description,
sans `writer`, type à mutabilité intérieure, rechargement sans raison).

L'exemple `examples/p1-simulation` part de fichiers `settings/project.toml` et
`settings/platforms/*.toml` ; le script de démonstration (`scripts/reglages-demo.jsonl`), tous à
`reglages-L6` (§14), change un réglage par `t3dd setting
set`, lit sa provenance par `t3dd setting source list`, sauve la session dans le fichier
utilisateur, relance et retrouve la valeur.

### Tests et bancs de la seconde passe

| Ce qui est vérifié | Test ou banc | Lot | Seuil |
|--------------------|--------------|-----|-------|
| types `Rate` et `ColorSpace` | `rate_setting_round_trips_exactly` (`24000/1001`, `120`, bornes), `color_space_setting_lists_its_values` | L1 | aller-retour exact, aucune conversion en flottant ; valeurs du type listées dans le schéma |
| forme facultative `Option<T>` | `optional_setting_round_trips_empty` (`Option<Rate>` : `{}` en TOML et `null` en JSON relus vides, `"24000/1001"` relu tel quel, schéma `anyOf` validé sur les deux formes), `optional_setting_empty_is_not_absent` (projet à `120`, session vide : la valeur effective est vide ; session sans entrée : `120` ; `setting.reset` sur la session redonne `120`) | L1 | vide et absent ne se confondent jamais ; bornes appliquées à la seule valeur présente ; `Option<SettingList<T>>` et `Option<Option<T>>` refusés par la macro |
| portée par sortie | `output_scope_resolves_per_output`, `output_born_gets_resolution` | L1 | une valeur par sortie ; une sortie neuve reçoit la résolution avant son premier usage |
| partagé ou local | `dev_user_file_is_per_project_and_outside` | L3 | deux fichiers distincts, aucun sous le projet |
| fusion par clé | `settings_merge3_disjoint_keys_clean`, `settings_merge3_same_key_listed`, `settings_merge3_keeps_comments` | L3 | deux clés voisines changées : aucune marque ; même clé : conflit listé, fichier valide ; commentaires gardés |
| schéma écrit, TOML 1.0 | `schema_file_validates_all_shipped_files`, `author_file_written_is_toml_1_0` | L3, L4 | tout fichier livré valide ; aucune construction de 1.1 |
| texte non fiable | `export_marks_file_texts_untrusted` | L4 | chaque texte venu d'un fichier marqué |
| marque « développement seulement » | `development_settings_absent_from_production` | L2, L4 | un réglage `only_in = development` absent du registre d'une sortie « production » |
| familles réservées | `debug_setting_cannot_be_simulation` (compilation refusée) | L2 | refusé, la règle nommée |
| réglages audio de forme dérivée | `resolves_on_synthetic_machines` avec trois périphériques audio synthétiques et un module de test | L1 | dans les bornes sur chaque machine synthétique |
| lecture sans coût contre ses rivales (T-REG-5) | `prep-reglages-lecture` : champ de la copie publiée, `AtomicU64`, `RwLock`, `arc-swap` ; 1, 4, 8 threads ; avec et sans écritures concurrentes | banc préparatoire (aucun code du moteur : la copie publiée est un champ ordinaire, modélisé dans le banc), écrit (`bf7aa95`), mesuré **après** la validation (DEC-223) | publié sans seuil ; la copie publiée ne doit coûter qu'un chargement (un écart au-delà du bruit avec la lecture d'une constante se dit et se corrige, par amendement) ; défauts et règles des cinq questions de la fiche : points R-M2 à R-M6 du §13 |

### Résultats de `prep-reglages-formats`, et les décisions qu'ils donnent

**La mesure.** `bench/resultats/P1/prep-reglages-formats.json` (fiche :
`bench/prep-reglages-formats/README.md` ; demande : `docs/plan/P1-bancs-preparatoires/reglages.md`),
le 2026-11-18 (horodatage du résultat : 02 h 23 UTC), commit mesuré `4979a19`, Rust 1.100.0,
MacBook Pro M2 Max (`Mac14,6`), macOS 27.0, sur secteur, sans alerte thermique. **La machine
n'était pas au repos** (`machine_at_rest: false`) : charge des autres programmes de 385 % au début
de l'attente, 305 % au relevé de départ après 280 s d'attente, de 268 à 676 % après les neuf
lancements du programme mesuré, de 90 à 917 % après les 35 tours de F5, et **481 % à la fin,
au-dessus de la limite de 400 %** ; aucun compilateur Rust (`rustc`, `cargo`, `clippy`) ni autre
banc ne tournait, ni avant ni après ; les programmes les plus gourmands étaient ceux d'autres
sessions (`node`, un terminal, une machine virtuelle) et, au relevé de fin, l'indexeur Spotlight
(`corespotlightd`, 97,1 %) et `trillion3d-compiler` (18,2 %). Permis par DEC-103. 17 min de mesure (1 034 s), plus 462 s de pause et
d'attente. Profil `release` redit, niveau `apple-m2` pour F1 à F4, `apple-m1` (le plancher du
dépôt) pour F5 et F6. 30 échantillons gardés par cas (trois lancements de chaque build, cinq tours
d'échauffement), 30 builds gardés par ensemble pour F5 ; médiane, écart interquartile (EIQ), p95.
Chaîne principale : `toml_edit` avec l'option `simd` de `toml_parser` (DEC-125) ; la variante sans
`simd` est publiée à côté, sans verdict.

**Ce que la charge touche.** Les temps de F1 à F4 : leur dispersion reste petite (EIQ de 1 à 3 %
de la médiane pour `toml_edit` dans le build `base`), et aucune décision ne se joue près d'un seuil
(la plus proche, F1 à 1 000 clés, est six fois sous son budget). Les temps de build de F5 en
souffrent le plus (EIQ de 5 à 9 % à froid) ; aucune règle ne les lit. Les tailles de F6, les contrôles de F4 et
le relevé de F7 ne dépendent pas de la charge. **Rien ne reste à trancher faute d'une machine calme.**

| Règle | Chiffres lus | Décision |
|-------|--------------|----------|
| 1. Fichiers de l'auteur | F1, `toml_edit` (build `base`) : 1 000 clés **0,336 ms** (EIQ 0,004 ; p95 0,340) pour un budget de 2 ms ; 10 000 clés **3,50 ms** (EIQ 0,065 ; p95 3,58) pour 20 ms. F4 : pour un entier, un flottant, un booléen et un texte, une seule ligne changée, la nouvelle valeur écrite à la place de l'ancienne, le texte relu redonne le fichier. F7 : les trois fautes de syntaxe (clé en double, `abc` sans guillemets, guillemet non fermé) rendues sur leur ligne ; les trois valeurs fautives lues (`"abc"` et `2.7` pour un entier, `"On"` pour un booléen) avec leur genre (texte, flottant, texte) et leur position, sur la ligne de la faute ; aucune clé en double gardée | **TOML par `toml_edit`** : aucune des trois conditions de repli n'est remplie. `kdl`, le repli, n'aurait pas tenu F1 : 11,6 ms à 1 000 clés, 120,9 ms à 10 000 (build `kdl-span`) |
| 2. Fichier du joueur | F3, `toml_edit` : 206 clés écrites (les 200 de `[values]`, plus `[meta]`, `[select]` et `format`) en **80,5 µs** (EIQ 1,9 ; p95 81,9), sous 1 ms. F6 à la lettre, sans la base commune : programme avec `serde_json` seul 352 320 octets, avec `serde_json` et `toml_edit` 518 000 : **+165 680 octets, 161,8 Kio, pour un budget de 150 Kio (153 600 octets)** ; en taille des sections, exacte à l'octet, +172 138 octets (168,1 Kio). La taille du fichier avance par pages de 16 Kio et l'écart au seuil (11,8 Kio) est sous une page, mais la taille des sections confirme le dépassement. Sans verdict : sur la base commune, +132 480 octets (129,4 Kio ; sections +135 005, 131,8 Kio) | **JSON pour le fichier du joueur** : F3 tient, F6 non. L'analyseur qui garde les positions, « à choisir alors » : notre lecteur (§3.11), choisi par le mainteneur (question 8, DEC-127) ; `toml_edit` hors du jeu livré (option `author-files`). La lecture à la lettre est la décision du mainteneur du 2026-11-17, DEC-126 ; la lecture sur la base commune (question 7) n'est pas retenue : DEC-127 |
| 3. Arbre à positions contre `serde` | F1, `toml_edit` contre le témoin `toml` (lecture par `serde` dans une table, sans positions) : 100 clés 30,2 contre 29,5 µs, **dans le bruit** ; 1 000 clés 0,336 contre 0,421 ms (`toml` 1,25 fois plus lent, au-delà du bruit, seuil 10,5 µs) ; 10 000 clés 3,50 contre 5,12 ms (1,46 fois, seuil 0,21 ms) | publié : lire par l'arbre à positions **ne coûte rien**, c'est même plus rapide dès 1 000 clés ; le choix ne change pas |
| 4. Bruit | aucune décision ne tient à un écart dans le bruit | sans emploi |

Autres chiffres publiés, qui ne tranchent rien ici (médianes ; build `base` sauf mention) :

- **F2**, 50 profils de 200 clés : `toml_edit` 3,63 ms (EIQ 0,05), `toml` 4,07, `serde_json` 1,77
  (sans positions), `ron` 4,95, `kdl` 118,1 ms.
- **F3**, autres écrivains : `toml` 36,9 µs, `serde_json` 21,6, `ron` 49,5, `kdl` 301,7 ; `toml_edit`
  écrit 2,2 fois plus lentement que `toml`, au-delà du bruit, sans effet ici : les fichiers de
  l'auteur sont édités, pas réécrits, et le fichier du joueur n'est plus en TOML.
- **F4** : depuis le texte (analyse, changement, écriture), `toml_edit` 0,453 ms, `kdl` 11,65 ms ;
  sur un document gardé, 65,5 contre 86,0 µs. L'éditeur et l'outil, qui gardent l'arbre, lisent
  le second chiffre.
- **F1, témoin `serde_json`** : 1 000 clés en 0,180 ms (EIQ 0,003), 1,9 fois plus vite que
  `toml_edit`, dans une table et sans positions. F7 : aucune position de valeur, une clé en double
  gardée en silence ; les fautes de syntaxe rendues sur leur ligne.
- **F5**, build `dev` à froid du programme minimal (médiane, EIQ) : sans candidate 0,25 s ;
  `serde_json` 2,32 s (0,15) ; `toml_edit` 2,04 s (0,12) ; sans `simd` 1,86 s (0,16) ; `toml`
  2,63 s (0,19) ; `kdl` 3,82 s (0,19), avec `span` 3,81 s (0,24) ; `ron` 6,27 s (0,37). Incrémental :
  de 169 à 226 ms pour tous (`toml_edit` 199 ms, EIQ 10). Le banc ne compare pas F5 ; par la règle
  de DEC-103, calculée ici sur ses quartiles : `toml_edit` contre `serde_json` à froid, écart de
  283 ms pour un seuil de 308 : dans le bruit ; avec et sans `simd`, 181 ms pour 328 : dans le
  bruit ; `toml_edit` se construit plus vite que `toml`, `kdl` et `ron`, au-delà du bruit.
- **Variante sans `simd`** (sans verdict ; le banc ne compare pas deux builds entre eux) : F1
  1 000 clés 0,347 ms (EIQ 0,005), 10 000 clés 3,65 ms ; F3 81,2 µs ; F6 +165 680 octets (le même
  nombre de pages), sections +169 333 (2 805 octets de moins qu'avec `simd`) ; sur la base commune
  +115 968 octets (une page de moins), sections +132 208. `simd` ne change aucune décision.

**Où une règle ne s'applique pas proprement** (lectures de l'architecte, écrites, confirmées par le
mainteneur : DEC-126 et DEC-127 ; §13) :

- **Règle 2, « un analyseur qui garde les positions (à choisir alors) »** : la règle ne dit pas
  lequel. Lecture : notre petit lecteur, qui donne exactement les événements de `ReflectReader` et
  n'ajoute aucune bibliothèque (§3.11) ; `serde_json` seul ne garde pas les positions (F7) et
  s'écarterait de la lettre de la règle ; une bibliothèque JSON à positions n'est pas proposée
  tant que les licences de toute sa chaîne ne sont pas vérifiées (§11). Question 8 : notre lecteur, DEC-127.
- **Règle 2, ce que compte « par rapport à `serde_json` seul »** : tranché par le mainteneur, à la
  lettre. Le chiffre sur la base commune (129,4 Kio) tiendrait le seuil ; il est publié sans
  verdict, et le reprendre demanderait d'amender la règle. Question 7 : la règle s'applique, JSON
  pour le fichier du joueur, DEC-127.
- **Règle 1, budget de F1** lu sur la médiane, comme le banc ; le p95 tient aussi (0,340 et
  3,58 ms).

**Lues avec DEC-130** (tout gain lisible compte ; les budgets absolus restent) : rien ne change.
Les règles 1 et 2 ne lisent que des budgets absolus (2 et 20 ms, 150 Kio, 1 ms). La règle 3
gardait `toml_edit` « tant que le budget de F1 tient » : selon DEC-130, l'option plus rapide
au-delà du bruit est prise, et c'est `toml_edit` (1,25 fois à 1 000 clés, 1,46 fois à 10 000 ;
dans le bruit à 100, ce qui garde l'option en place). `toml` gagne un seul point, l'écriture
complète d'un fichier (F3 : 36,9 contre 80,5 µs, au-delà du bruit) : rien à combiner, car le
moteur n'écrit jamais un fichier TOML en entier (ceux de l'auteur sont édités, ce que `toml` ne
sait pas faire, F4 ; celui du joueur est en JSON). La règle 4 (un écart dans le bruit garde la
candidate en place) est celle de DEC-130. La variante sans `simd` ne se choisit pas ici (Cargo
unit les options de `toml_parser`, `simd` pris par DEC-125). Le lecteur JSON à mesurer n'a
qu'un budget absolu (§12) ; s'il a un jour une autre forme en face, la plus rapide au-delà du
bruit sera prise.

**Ce qui reste non mesuré** : le poids et la vitesse de notre lecteur et de notre écrivain JSON
(`bench/reglages`, scénario « fichier du joueur », §12 ci-dessus) ;
la part de la base commune qu'un vrai jeu contient déjà ; F5 sur une machine calme ; Linux et
Windows (non exécutables ici).

### Tests de la troisième passe

| Point | Cas | Test (lot) | Attendu |
|-------|-----|-----------|---------|
| portée `user` | deux profils, une entrée commune et une entrée `@user:p2` | `user_scope_resolves_per_profile` (L1) | chaque profil lit sa valeur ; une lecture sans adresse rend deux lignes |
| premier lancement | faits d'accessibilité synthétiques ; un profil créé ; le fait change ensuite | `user_profile_starts_from_platform_facts` (L1), `user_profile_follows_platform_when_asked` (L4) | valeurs écrites à la création, stables ensuite ; à `follow_platform = true`, elles suivent le fait tant que rien n'est posé |
| adresses | `nom@user:absent` ; `@user:` sur un réglage `global` | `unknown_user_address_refused` (L1) | `setting.unknown_user` ; `setting.not_per_user` |
| éditeur | un réglage `editor.*` déclaré avec la source `project` | `editor_settings_refuse_project_source` (L2) | ne compile pas, le message nomme la famille et la règle |
| fichier de profil | un profil écrit puis relu | `user_profile_file_round_trips` (L3) | mêmes valeurs, même format que le fichier du joueur |
| stockage | les fichiers de l'exemple lus et réécrits sur `MemoryStorage` | `settings_round_trip_on_memory_storage` (L3) | mêmes valeurs et mêmes octets que sur disque |

### Question ouverte de la fiche de banc : réponse (seconde passe)

La fiche de `docs/plan/P1-bancs-preparatoires/reglages.md` (commit `5ba746a`) demande si les 1, 4 et
8 fils lecteurs de `prep-reglages-lecture` se lisent, sur une autre machine, comme « 1, la moitié et
la totalité du niveau de cœurs le plus rapide ». **Oui** : le nombre de fils se lit au démarrage
(`cpu.levels`), jamais d'après la machine de mesure (DEC-148) ; sur le M2 Max, dont le niveau rapide a
8 cœurs, cela redonne 1, 4 et 8. Une machine à un seul niveau prend ses cœurs ; un niveau d'un cœur
donne 1, 1 et 1, mesuré une fois et dit.

## 13. Écarts, risques, questions ouvertes

### Préparation de la validation (DEC-223, 2026-11-19)

Le mainteneur valide les designs **sans attendre les mesures préparatoires** (DEC-223). Pour
chaque point qui attend une mesure, ce design dit le défaut qu'il prend en attendant, le banc qui
tranchera et la règle qui choisira : entre deux options mesurées, la plus rapide au-delà du bruit
l'emporte, quelle que soit la taille du gain ; dans le bruit, le défaut reste et se remesure ; quand
chaque option gagne sur un point, on les combine (DEC-103, DEC-130). Là où c'est possible, le défaut
est un réglage déclaré (DEC-105). Le code part sur ces défauts ; la mesure les corrige par
amendement. Rien ne suppose un trait de la machine de mesure (DEC-148). Le design reste `SOUMIS`.

**Ce qui change dans cette passe**

| Point | Où | Ce qui change |
|-------|----|---------------|
| la mesure du rapport entre niveaux de cœurs (`cpu.level_ratio`) ne disait pas comment écarter les boucles interrompues, que le banc `prep-ordonnanceur` retire d'abord : le moteur aurait mesuré autrement que le banc | §3.6, §3.20 | la méthode du banc, pas à pas, alignée sur `ordonnanceur.md` §3.25 point 3 : un participant par cœur physique permis quand la topologie distingue cœurs et fils (sinon par processeur logique, dit par `level_ratio_hardware_threads_not_told`), échéance commune, **retrait des boucles interrompues** (au-delà de `task.throttle.level_interrupt_factor` fois la plus grande des médianes des participants qui ont gardé au moins `task.throttle.level_least_durations` durées), coupure en **autant de groupes que de niveaux lus**, rapport des médianes du groupe le plus lent et du plus rapide ; **aucun participant au minimum : le fait est absent** (raison `no_participant_at_least_durations`) ; trois réglages, déclarés par `ordonnanceur.md` §9 et repris au §3.20 : `level_interrupt_factor` (2), `level_least_durations` (64), et `task.throttle.confined_probes` (0, coupé), troisième indice de `cpu.throttled` |
| textes restés d'avant la passe de cohérence | §13 (tables des passes) | `assumed_level_ratio` et le repli de 4 ne sont plus décrits comme en vigueur ; `level_calibration_ms` garde 20 ms, la valeur que le banc mesure |
| `prep-reglages-lecture` n'est plus « avant la porte » | §3.9, §12, §14 | mesuré après la validation ; L1 code la copie publiée ; les cinq questions de la fiche sont tranchées ou ont un défaut (R-M2 à R-M6) |

**À trancher par la mesure** (chaque ligne : le point, le défaut pris en attendant, le banc, la règle)

| N° | Point | Défaut pris en attendant | Réglage ? | Banc qui tranchera | Règle qui choisira |
|:--:|-------|--------------------------|-----------|--------------------|--------------------|
| R-M1 | lire un réglage dans une boucle chaude (T-REG-5, §3.9) | la **copie publiée** : un champ ordinaire, pris une fois par exécution du système | non : c'est la forme même de la lecture ; un réglage mettrait un test dans chaque lecture, le coût que la copie évite | `prep-reglages-lecture` | une série de `R1` (copie publiée) plus lente que `R0` (constante) au-delà du bruit, à un nombre de lecteurs ou sous un écrivain : la cause se cherche et se corrige par amendement (un champ que le compilateur ne garde plus dans un registre, par exemple) ; `R1` plus rapide que `R0` au-delà du bruit : le témoin est faussé, rien ne se lit avant d'en avoir trouvé la cause ; les rivales (`AtomicU64`, `RwLock`, `arc-swap`) sont publiées, preuve chiffrée de T-REG-5 ; 0 allocation par passe attendu |
| R-M2 | question 1 de la fiche : une colonne par lecteur, ou une colonne partagée ? | **tranchée par le design** : une colonne par lecteur, comme le banc est écrit. Dans le moteur, les workers d'un système prennent des plages disjointes d'une même colonne, alignées sur les blocs de l'ECS (`ecs.md`) : c'est le même accès à la mémoire que des colonnes séparées ; une colonne partagée découpée sans cet alignement mesurerait un faux partage que l'ECS évite | — | — | — |
| R-M3 | question 2 : l'opération `y = x × réglage` est-elle la bonne ? | **tranchée** : oui. C'est l'usage le plus courant d'un réglage dans une boucle (un facteur), et celui où l'écart compte le plus : la copie publiée laisse le compilateur sortir la lecture de la boucle et la vectoriser, une lecture atomique ou un verrou à chaque élément l'interdisent | — | — | — |
| R-M4 | question 3 : publier, ou non, le coût de la prise de la référence de `R1` ? | **tranchée** : non, pas par ce banc. Il la prend derrière un verrou du banc, qui tient lieu de l'ordonnanceur ; son chiffre ne serait pas celui du moteur. Le vrai coût (l'accès à la ressource de l'ECS et sa marque de version, payés une fois par exécution d'un système) se publie sur le vrai code par `bench/reglages`, scénario « lecture » (`reglages-L7`), et par les bancs de l'ECS | — | — | — |
| R-M5 | question 4 : `R1` sous l'écrivain à 120 écritures par seconde | **tranchée** : gardé et lu par la même règle que R-M1. C'est le cas du moteur : une version s'applique à l'étape 1c, entre deux exécutions des systèmes, jamais pendant une lecture ; l'effet de l'écrivain sur `R1` (`writer_effect`) est publié | — | — | — |
| R-M6 | question 5 : la classe de qualité de service des lecteurs | **à trancher par la mesure** : aucune classe posée, comme le banc est écrit (la comparaison de `R1` à `R0` est relative : les deux subissent le même placement) | non (un réglage du banc, pas du moteur) | `prep-reglages-lecture`, avec une variante qui pose aux lecteurs la classe des workers de frame (`ordonnanceur.md`), à ajouter au banc | si le verdict de `R1` face à `R0` change d'une variante à l'autre, celui de la variante à la classe des workers de frame fait foi : c'est la condition du moteur ; sinon, rien ne change |
| R-M7 | lire un réglage en marche ou le figer au build (§3.13) | lu en marche (un champ de la copie publiée) | le moment de prise d'effet de chaque réglage est déjà déclaré | `bench/reglages`, scénario « build contre exécution » (`reglages-L7`) | un réglage passe au build dès que la constante est plus rapide au-delà du bruit et qu'aucune combinaison ne rattrape l'écart (DEC-130) |
| R-M8 | la mesure de `cpu.level_ratio` et le troisième indice de `cpu.throttled` : `task.throttle.level_calibration_ms` (20 ms, TM-2), `level_interrupt_factor` (2), `level_least_durations` (64), `confined_probes` (0, coupé, TM-4) | les défauts du banc ; le troisième indice coupé | oui, les quatre (déclarés par `ordonnanceur.md` §9) | `prep-ordonnanceur`, partie Aprobe (comparaison à une mesure longue, boucles interrompues comptées, séparation des groupes) | la règle d'`ordonnanceur.md` §3.25 point 3 et §9, que son architecte tient |
| R-M9 | la classe des workers de service (`task.service_class`) | `economy` | oui | remesure au calme de `prep-ordonnanceur` | la règle d'`ordonnanceur.md` (son architecte) |
| R-M10 | le poids et la vitesse de notre lecteur et de notre écrivain JSON du fichier du joueur (DEC-127) | notre lecteur et notre écrivain | non : le choix est celui du mainteneur (DEC-127) | `bench/reglages`, scénario « fichier du joueur » (`reglages-L7`) | budgets : au plus 150 Kio ajoutés au jeu livré, écriture de 200 clés en 1 ms au plus ; lecture publiée. Un budget manqué se corrige dans notre code ; si rien ne le fait tenir, le repli (`serde_json` seul) rouvre DEC-127 : la question revient au mainteneur avec les chiffres |
| R-M11 | les tailles et délais de la tâche de réglages : `setting.user_save_delay_ms` (500), `setting.queue_capacity` (1 024), `setting.delta_capacity` (4 096), `setting.fact_settle_ms` (2 000) | les valeurs du §9 | oui, tous | `bench/reglages`, scénarios « rafale » et « profil » ; `prep-ordonnanceur`, partie E (fréquence des changements de mode d'énergie) | délai d'écriture : le plus petit pour lequel un glissé de 2 s n'écrit le fichier qu'une fois, après le geste ; file : elle tient la plus grosse rafale mesurée sans `command.busy` ; tampon de version : la plus grosse version mesurée y tient sans grandir ; délai de confirmation d'un fait : au-delà de l'intervalle le plus court mesuré entre deux bascules du mode d'énergie |

Se mesurent sans rien choisir (budgets publiés ; un budget manqué est un défaut, corrigé) : le coût
d'une écriture, d'une bascule de profil, d'un champ appliqué à l'étape 1c, du gel et de la première
résolution, la mémoire face aux estimations du §6 et le délai entre une écriture et son application
dans chaque piste (`bench/reglages`) ; le taux de fausses alertes du contrôle des valeurs en dur
(`dev.hardcoded.check` sur le code de P1), qui ne retarde pas le blocage.

**Ce que les bancs doivent changer** (transmis par l'agent qui conduit ; ce design n'écrit pas dans
`bench/`) : `prep-reglages-lecture` ajoute la variante de R-M6, une classe posée aux lecteurs, celle
des workers de frame.

**Questions au mainteneur : toutes tranchées.** Les huit questions du design sont tranchées
(DEC-108, DEC-127 ; texte et réponses plus bas) ; tout ce qui se tranche par la mesure est dans la
table ci-dessus. La lecture de l'architecte qui restait, la question 9, est **tranchée le
2026-11-19 par DEC-224, option (a)** (recommandation suivie) ; son texte reste ci-dessous pour
mémoire.

9. **Le contrôle des valeurs écrites en dur bloque-t-il dès son entrée ?** (question 5, DEC-108 :
   il bloque ; §3.15) — **tranchée : (a), DEC-224** : il bloque dès son entrée, à `core-LT5`,
   sans lot où il ne ferait qu'avertir. *Pour l'auteur d'un jeu* : rien ne change dans son jeu ; c'est la façon dont
   le moteur se garantit tout réglable.
   (a) **recommandé** — bloquant dès son entrée (passe `core-LT5`) : une fausse alerte arrête une
   fusion jusqu'à ce qu'une constante nommée et justifiée ou la liste admise la lève ; le taux de
   fausses alertes est publié ;
   (b) un lot où il ne fait qu'avertir, le temps de corriger le code déjà écrit, puis bloquant.
   (Qu'il avertisse seulement est exclu : DEC-108 le veut bloquant.)

### Passe de cohérence (2026-11-19) : ce qui a changé, et où

Écarts relevés par la relecture de cohérence des designs soumis. Le design reste `SOUMIS`.

| Écart | Où | Ce qui change |
|-------|----|---------------|
| boucle `t3dd_settings` ↔ `t3dd_module` et dépendance de `t3dd_settings` vers la façade (`SettingsBuilder::new` nommait `KnownModule`, de `t3dd_module`, et `HostKind`, de `t3dd_engine`) | §4, §14 (L1) | `KnownModule`, `HostSet`, `HostKind`, `HostProfile` sont des formes de donnée de `t3dd_base` (`core.md` §4, lot `core-L1`) ; `t3dd_settings` ne dépend ni de `t3dd_module` ni de `t3dd_engine` ; l'annuaire n'a qu'un nom, `&'static [KnownModule]` |
| deux formes de domaine : `settings.*` pour les réglages de ce design, `setting.*` pour ses commandes ; `tasks.*` pour ceux de l'ordonnanceur, `task.*` pour ses commandes | §3.3, §3.6, §3.9, §3.11, §9, et partout | un seul espace de domaines, au singulier (`commandes.md` §9.3) : les réglages de ce design s'écrivent `setting.*` (`setting.author_files`, `setting.user_file`, `setting.facts_override`…), ceux de l'ordonnanceur `task.*` (exemple de §3.3 compris). Les noms de fichiers et de formats (`settings.json`, `t3dd.settings.v1`, `settings.schema.json`) et les tables `[settings.values]` et `[settings.select]` d'une scène ne sont pas des noms de réglage : ils ne changent pas. `ordonnanceur.md` renomme ses réglages de même (demande, ci-dessous) |
| un objet, deux noms : `SettingSet` (`core.md`) et `SettingSetDecl` | — | le nom de ce design, `SettingSetDecl`, est repris par `core.md` (`ModuleDeclarations::settings`) |
| rapport entre niveaux de cœurs fixé à 4 sous macOS et iOS (`task.throttle.assumed_level_ratio`), DEC-105, DEC-148 ; amendement d'`ordonnanceur.md` (`fbc4886`, §3.25 point 3, §9) | §3.6, §3.20 | `task.throttle.level_ratio` (`auto`, dérivé du fait **`cpu.level_ratio`**, déclaré au §3.6 : mesuré au démarrage par la méthode saturée avec la boucle de la sonde), `task.throttle.level_calibration_ms` (20) ; `task.throttle.slowdown_factor` lit `level_ratio`. **Aucun repli chiffré** : aucun rapport fixe ne remplace la mesure (décision de l'agent qui conduit, 2026-11-19 ; DEC-142, DEC-105 point 1, DEC-148 point 2) : quand le fait manque, la sonde est bloquée et le dit (`level_ratio_unmeasured`), et l'auteur peut poser le rapport par fichier de plateforme. Dernière lecture : `level_ratio`, `slowdown_factor` et `release_factor` sont des `Option<f64>` (la forme facultative, seule à admettre une règle qui rend vide) ; le fait peut manquer aussi quand sa mesure est coupée ; sa remesure n'a lieu que quand rien n'est en vol, donc au chargement suivant ; `level_calibration_ms` prend effet à la prochaine mesure |

**Demande à `ordonnanceur.md`** (passe de cohérence) : ses réglages `tasks.*` deviennent `task.*`
(domaine au singulier, celui de ses commandes) ; la table de §3.20 de ce design les nomme déjà
ainsi.

### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la seconde passe : DEC-185 à DEC-210 ; les familles T-AUD, T-UI, T-MON,
T-EFX, T-JEU, T-EDI et T-WEB de `docs/regles/03-techniques-de-pointe.md` ; DEC-215 à DEC-218.

| Écart ou décision | Où | Ce qui change | Test qui le tient |
|-------------------|----|---------------|-------------------|
| DEC-192, DEC-206, T-UI-7, T-JEU-12 : une seule portée de la personne | §3.3, §3.4, §3.8, §9, §14 (L1, L3, L4) | `scope = user`, une valeur par profil ; adresse `nom@user:<profil>` ; valeurs de départ lues de la plateforme à la création du profil, `setting.user.follow_platform` ; défauts aux minimums XAG 101 et 102 et des Game Accessibility Guidelines, posés par P3b et P6b | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts`, `unknown_user_address_refused` (L1), `user_profile_file_round_trips` (L3), `user_profile_follows_platform_when_asked` (L4) |
| T-MON-1, T-MON-4, T-MON-14, T-EFX-24 : familles neuves | §3.18 | `ui_access.*`, `input.*`, `world.cell.*` et voisins (sous-domaines cédés), `water.*`, `traffic.*`, `effects.*` et leurs règles (taille de cellule `simulation` et de build, rayon dérivé, budgets en fraction, effets par plateforme en fraction de la période d'image) | revue de la table ; C-9 quand ils seront déclarés |
| DEC-185 : réglages audio | §3.18 | inchangés depuis la seconde passe (blocs lus à l'ouverture, unités dB, dBTP, LKFS, échantillons) | `resolves_on_synthetic_machines` |
| DEC-203, T-JEU : rechargement et jeu livré | §3.20 | `reload(module)` = rechargement du code sur le poste, au prochain lancement dans un jeu livré ; seuls les réglages `player` se changent dans un jeu livré | — |
| `etude-editeur.md` §5 : l'éditeur hors du projet | §3.18, §3.20, §14 (L2) | `editor.*` en portée `user` ou sur le poste, sources `project`, `platform`, `scene` refusées | `editor_settings_refuse_project_source` (L2) |
| accord avec l'autre architecte | §3.20 | `frame.output.background_rate_hz` en `Option<Rate>` ; `frame.ui.budget_permille`, `frame.reload.max_pause_steps` et `frame.reload.snapshot_max_permille` (relatifs au pas, T-JEU-5), `frame.output.redraw`, `frame.publish.threads` (défaut dérivé au démarrage), `task.panic.on_system` conformes ; `task.editor.class_while_playing` à marquer `only_in = development` | — |
| DEC-142, DEC-148 : faits d'accessibilité par plateforme | §3.19 | une ligne par plateforme | conçu |
| sonde de bridage de l'autre architecte (`ordonnanceur.md` §3.25, point 3) | §3.6, §3.20, §14 (L1) | fait **dérivé** `cpu.throttled` (lu, jamais écrit par un auteur ; classé par son fournisseur `t3dd_tasks` avec les réglages `task.throttle.*` ; cycle refusé au gel) ; fait `clock.resolution_ns` ; réglages `task.throttle.*` relus, dont `min_resolution_multiple`, `factor_margin`, le rapport entre niveaux (aujourd'hui `level_ratio`, dérivé du fait mesuré `cpu.level_ratio`, sans repli chiffré : passe de cohérence ci-dessus et préparation de la validation), `probe_iterations = auto` et la règle du facteur, et deux combinaisons refusées ; `task.service_class` sans choix `idle_while_imaging` (la classe par image reste une candidate, `ordonnanceur.md` §13) ; fait affiché par la façade, lu depuis `t3dd_tasks` | `derived_fact_cycle_refused` (L1) ; table des machines synthétiques |
| DEC-215 : faits de la troisième passe | §3.6, §3.19 | `host.caller_may_wait` (façade), `memory.returns_to_system` (`t3dd_alloc`), `device.class` (façade ou hôte), chacun avec sa ligne par plateforme ; `os` reste le nom du système (aucun `os.family`) | table des machines synthétiques |
| DEC-215, T-WEB-5 : les deux chemins de l'export web | §3.19, §3.20, §14 (L3), Export web | tous les fichiers par `StorageBackend`, jamais `std::fs` dans `t3dd_settings` ; rien pour un jeu natif | `settings_round_trip_on_memory_storage` (L3) |


### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient

Ce qui a été tranché depuis la soumission : DEC-142, DEC-143, DEC-144, DEC-145, DEC-148,
DEC-152, DEC-154, DEC-170, DEC-171, DEC-180, DEC-181 ; les lignes T-REG-4, T-REG-5, T-PIL-5 de
`docs/regles/03-techniques-de-pointe.md` ; les parties « P1 » de
`etude-p1-commandes-reglages-scene.md`, `etude-equipe.md`, `etude-debug.md`,
`etude-usages-hors-jeu.md`, `etude-animation.md`, `etude-pnj-navigation.md`, `etude-audio.md`. Le
design reste `SOUMIS`.

| Écart ou décision | Où | Ce qui change | Test ou banc qui le tient |
|-------------------|----|---------------|---------------------------|
| DEC-181 : types rationnel et espace colorimétrique | §3.3 | `Rate` et `ColorSpace` (types de `core.md`) dans la liste fermée | `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values` |
| accord avec `frame.md` : `frame.output.rate_hz` « vide, ou une `Rate` » | §3.3, §12, §14 (L1) | forme facultative `Option<T>` sur les types de la liste fermée : vide (`{}` en TOML, `null` en JSON) distinct d'absent, schéma `anyOf`, bornes sur la seule valeur présente | `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent` (L1) |
| DEC-181 : cadences par piste et par sortie | §3.4 | portée `output` à côté de `track`, adresses `nom@output:<sortie>` et `nom@track:<piste>` ; le contenu est à `frame.md` ; puis l'accord fini avec `frame.md` §3.16 point 5 : entrée commune pour tout étage, `main` sans adresse, frontière d'un étage au début de son image, maître de phase en portée `global`, codes `not_per_output` et `unknown_output` ; `frame.output.rate_hz` est en portée `output` dans `frame.md` §9 | `output_scope_resolves_per_output`, `output_born_gets_resolution`, `output_common_entry_applies_to_every_stage` |
| DEC-145 : partagé contre local | §3.11, §9 | table de ce qui se versionne ; fichier utilisateur de développement par projet, hors du projet (`setting.dev_user_dir`) ; état de l'éditeur dans `.t3dd/local/`, non versionné | `dev_user_file_is_per_project_and_outside` |
| DEC-143, DEC-145, DEC-188 : fusion des fichiers de réglages par clé | §3.11, §8, §9 | `file::merge3`, conflits dans `[[merge_conflict]]` gardés dans le fichier (DEC-188), `setting.file.merge`, appelée par le pilote de git | `settings_merge3_*` |
| T-REG-4, DEC-154 : schéma dans le projet, TOML 1.0 à l'écriture | §3.11, §8, §9 | `setting.schema.generate`, directive `#:schema`, `setting.schema_directive` | `schema_file_validates_all_shipped_files`, `author_file_written_is_toml_1_0` |
| T-REG-5 : lecture sans coût prouvée | §8, §12 | banc contre `AtomicU64`, `RwLock`, `arc-swap` | `prep-reglages-lecture` |
| DEC-152, T-PIL-5 : texte non fiable | §3.14, §8 | textes et positions de fichiers marqués dans `setting.export` et les lectures | `export_marks_file_texts_untrusted` |
| DEC-144 : débogage | §3.3, §3.18 | marque `only_in` ; famille `debug.*`, jamais `simulation` | `development_settings_absent_from_production`, `debug_setting_cannot_be_simulation` |
| DEC-180, DEC-170, DEC-171 et l'étude audio : familles réservées | §3.18 (nouvelle) | `anim.*`, `npc.*`, `nav.*`, `crowd.*`, `audio.*` : noms et règles ; aucun budget de famille redéclaré, la seule clé est `frame.family.<famille>.budget_permille` (`frame.md`) ; réglages audio par plateforme de forme dérivée (bloc de départ, bloc maximal, sonie à −24 et −18 LKFS, **hypothèses à relire**) ; unités dB, dBTP, LKFS, échantillons (`ecs.md` §3.14) | `resolves_on_synthetic_machines` (périphériques audio synthétiques) |
| DEC-142, DEC-148 : chemins par plateforme | §3.19 (nouvelle) | table capacité, chemin, repli, état | — |
| techniques | §8 | lignes T-REG-4, T-REG-5, T-PIL-5, T-DOC-5 (sa part) | — |

**Ce qui n'est pas repris, et pourquoi.** Le « profil de rendu hors ligne » (un profil nommé qui
change d'un coup échantillons, obturateur, résolution et passes, `etude-usages-hors-jeu.md` §9.6) est
à P6e : le mécanisme des profils (§3.5) suffit déjà. Les valeurs audio elles-mêmes se déclarent en
P6b, qui relira le texte de Sony.

### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où

Décision du mainteneur (DEC-136, DEC-137) et sa précision du 2026-11-18 : tout est pensé pour
le multijoueur dès P1 ; un jeu solo peut retirer les modules du réseau et du serveur et ne
paie rien pour eux. Sources : `docs/plan/P9-reseau.md`, `docs/plan/P9b-serveurs.md`, l'étude
`docs/references/etude-multijoueur.md`. Le design reste `SOUMIS`.

| Point | Ce qui a changé | Sections touchées |
|-------|-----------------|-------------------|
| `simulation` par monde | exige `scope = track` | §3.3, §3.17 (nouvelle) |
| valeurs imposées | un monde client prend les réglages `simulation` de son autorité, par le mécanisme du rejeu, au même pas ; écriture refusée | §3.16 (ce que ce design fournit), §3.17, §4 |
| empreinte | `setting.get_fingerprint` sur les réglages `simulation` d'une piste | §3.17, §9 |
| réglages du multijoueur | la liste de ceux que P1 pose, leur design, leur règle, l'option qui les fait exister ; `net.*` reste au module de P9 | §3.17 |
| D12 | passe à « oui » | §7 |
| preuves | trois tests | §12 |
| secrets | **retirés de P1** (relecture de conformité) : aucun réglage de P1 n'en a l'usage, et un code sans usage n'entre pas ; la place est réservée à P9b, avec la règle qu'il devra tenir (source de session seulement) | §3.3 (ligne retirée), §3.17, §4, §12, §14 |
| état de l'art, techniques, export | une ligne d'état de l'art (valeurs qui doivent correspondre entre serveur et client) ; `T-NET-1` ; les réglages imposés à l'export | §8 |
| lots | aucun lot nouveau : L1 (imposition, empreinte), L2 (refus de compilation), L4 (`setting.get_fingerprint`, code `setting.imposed_by_authority`) | §14 ; `docs/plan/P1-lots.md` |

### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où

Les huit questions ci-dessous (« Questions pour le mainteneur ») sont tranchées, le conseil suivi
partout : les six premières le 2026-11-17 (DEC-108), les questions 7 et 8 le 2026-11-18, après la
mesure de `prep-reglages-formats` (DEC-127). Les six premières réponses ne faisaient aucune mesure ; les choix qui attendaient
le banc préparatoire `prep-reglages-formats` sont tranchés depuis sa mesure (dernières lignes de
la table) ; les `[à mesurer : bench/…]` attendent les bancs annoncés.

| Réponse | Ce qui a changé | Sections touchées |
|---------|-----------------|-------------------|
| DEC-130 (2026-11-18) : tout gain lisible compte, plus de seuil relatif entre deux options mesurées | aucun choix ne change (§12, « Lues avec DEC-130 ») ; la règle « chaud ou build » de §3.13 perd son seuil de 2 % : une constante compilée est prise dès qu'elle est plus rapide au-delà du bruit et qu'aucune combinaison (lecture sortie de la boucle, deux versions de la boucle) ne rattrape l'écart | §3.13, §12 (table, « Résultats »), §13 |
| Q7 et Q8 (2026-11-18, DEC-127) : JSON pour le fichier du joueur ; un petit lecteur JSON écrit pour le moteur | conseil suivi : ce que le design appliquait « en attendant » devient le choix ; rien d'autre ne change dans le corps ; le poids et la vitesse du lecteur et de l'écrivain JSON restent à mesurer (`bench/reglages`, scénario « fichier du joueur ») | en-tête, §3.11, §11, §12 (« Résultats »), §13 (écarts, risques, questions 7 et 8), §14 (L3) |
| Q1 : le joueur l'emporte, sauf ce qui est réservé à l'auteur | « question au mainteneur » devient « décidé » | §3.4 (conséquences), §13 (risques) |
| Q2 : tout choix du joueur est gardé, même égal au défaut | idem | §2 (Q-16) |
| Q3 : fichier du joueur en texte lisible | rien : c'était le conseil | — |
| Q4 : dans un jeu livré, seulement les réglages « au joueur », par menu, fichier et ligne de commande | « question au mainteneur » devient « décidé » | §2 (points laissés au design), §3.12 |
| Q5 : le contrôle des valeurs en dur bloque | dit en clair : il bloque (DEC-108) ; bloquant dès son entrée au lot d'outillage LT, sans période d'avertissement, est un choix de l'architecte, conforme à l'option (a) ; une fausse alerte se lève par une constante nommée ou la liste admise | §2 (REG-1), §3.15, §13 (risques) |
| Q6 : le code du jeu ne change pas un réglage en pleine partie | « sous réserve de la question 6 » retiré ; le paragraphe « se reprend par amendement » retiré | §3.10, §9, §13 (écarts, réponses, attendu de `commandes.md`) |
| DEC-116 : un nouveau jeu avance 120 fois par seconde | rien à recalculer : aucun défaut ni budget de ce design n'est exprimé en cadence ; `frame.sim.rate_hz` est déclaré par `frame.md` | — |
| Point ouvert de `commandes.md` §13 : le fait `os.user_data_dir` | réglé : quatre faits « dossiers de l'utilisateur » déclarés, acceptés par `core.md` (§3.7) ; `setting.user_file` lit `os.user_config_dir` | §3.6 (table des faits), §9 (`setting.user_file`), §13 (réponses, attendu de `core.md`) |
| `docs/plan/P1-lots.md` §4 (points 1, 9, 12, 13, 17, 18, 20, 21) et l'amendement de `core.md` (`core-L0b`), décisions de l'agent qui conduit le chantier | ligne de `t3dd_settings_macros` dans `tools/crates.tsv` par `core-L0`, sans régénérer de squelette ; clés de `[workspace.dependencies]` par `core-L0b` seulement (les « lignes ajoutées » de L1 tombent), L1 et L2 l'attendent ; dépendances nommées par lot ; L4 se termine sur les déclarations présentes, C-9 sur `p1-simulation` passe à L6 ; L6 ne possède plus que `settings/project.toml` (coquille de `core-L7`) et `tests/settings_integration.rs`, écrit les réglages de projet que demande `frame-L7`, dépend de `ecs-L8`, `core-L7`, `frame-L7` ; le branchement dans la façade, le module et la frame devient une demande écrite à `core-L7`, `core-L6`, `frame-L1`, `L3`, `L4`, `L6` ; réglages de `commandes.md` déclarés par la façade dans `CommandCoreSettings` (`CommandSettingsValues` à la construction, `Registry::apply_settings` en marche), `link.*` par `t3dd_link`, ceux de l'outil par l'outil | §3.3 (« Qui peut déclarer »), §3.15 (C-9), §3.16, §13 (écarts, attendu de `core.md`), §14 |
| Lecture de conformité courte, point 9 (crates neuves de P1) | le manifeste de L1 nomme ses dépendances une à une ; `t3dd_collections` et `t3dd_journal` sont des crates neuves : L1 attend aussi `core-L5` (sans coût : il attend déjà les sept validations) ; `t3dd_settings_macros` n'est pas nommé par L1 : L2 ajoute cette ligne et la réexportation, exception écrite | §14 (texte d'ouverture, L1, L2) |
| Demande de `scene.md` (résultats de `prep-scene-formats`, règle 7) | `toml_parser` prend l'option `simd` pour tout le moteur (options unies par Cargo) ; `memchr` 2.8.3 (Unlicense OR MIT) entre dans la chaîne de `t3dd_settings`, inscrit à la table des licences. Pour `prep-reglages-formats` : la demande a été amendée le 2026-11-17 (décision du mainteneur : mesurer la chaîne réelle) ; le banc mesure `toml_edit` **avec `toml_parser/simd`** (donc `winnow/simd` et `memchr`), F1 à F6 et leurs règles se lisent sur cette chaîne, la variante sans `simd` est publiée sans verdict ; l'option est confirmée par DEC-125 (`scene.md` validé, `simd` pris). Mesuré : `simd` ne change aucune décision (§12, « Résultats ») | §10 (licences), §12, §13 |
| `P1-lots.md` §4, points 34 et 36 | `settings/platforms/*.toml` et `scripts/reglages-demo.jsonl` de l'exemple donnés à `reglages-L6`, qui les crée ; `TrackId` (avec `TickIndex`) repris de `t3dd_base` (`core-L1`) dans l'esquisse d'API, plus déclaré ici | §4, §12, §14 (L6) |
| `workspace.md` §15.16, demande D1 (amendement du lot LT) | le test `settings_coverage` est marqué `#[ignore = "run by the settings-coverage step"]` : seule l'étape `settings-coverage` de `tools/check.sh` le lance, par `dev.settings_coverage.check` | §12 (C-9), §14 (L4) |
| Lecture de conformité : prise d'effet de `frame.sim.rate_hz` | `reload(resource("track_clock"))` confirmé par l'agent qui conduit le chantier ; un défaut `auto` peut lire d'autres réglages, et ceux dérivés de la cadence suivent son rechargement | §3.3 (`default`), §3.10, §13 (réponse « `frame.md` 2 ») |
| **Décision du mainteneur sur F6** (2026-11-17, DEC-126) | la règle 2 se lit **à la lettre de la demande** : les octets ajoutés par `toml_edit` se comptent par rapport à `serde_json` seul, sans la base commune de la bibliothèque standard ; le chiffre sur la base commune est publié sans verdict ; le lire demanderait d'amender la règle 2. Écrite ici et dans la demande | §3.11, §12 (« Résultats »), §13 (question 7, tranchée : DEC-127) ; `docs/plan/P1-bancs-preparatoires/reglages.md` |
| **Résultats de `prep-reglages-formats`** (`bench/resultats/P1/prep-reglages-formats.json`, commit `4979a19`, Rust 1.100.0, machine pas au repos ; règles 1 à 4 appliquées) | **TOML par `toml_edit`** pour les fichiers de l'auteur (règle 1 : 0,336 ms pour 1 000 clés, une ligne changée, positions rendues) ; **JSON pour le fichier du joueur** (règle 2 : F6 +161,8 Kio au-delà de 150 Kio, F3 tient), lu par notre lecteur à positions et écrit par notre écrivain, flottants par `zmij` ; `toml_edit` hors du jeu livré, derrière l'option `author-files`, déclarée comme réglage de build `setting.author_files` ; les entrées non appliquées du fichier du joueur recopiées à l'identique ; `setting.user_file` en `settings.json` ; `--settings-file` d'après l'extension ; règle 3 publiée (l'arbre à positions est plus rapide que `toml` dès 1 000 clés) ; KDL écarté ; toutes les marques « à mesurer » de ce banc préparatoire remplacées ; deux questions au mainteneur (7 et 8), tranchées par DEC-127 ; demande de banc mise à jour (toolchain 1.100.0, décision sur F6, renvoi aux résultats) | en-tête, §2, §3.2, §3.11, §3.12, §3.13 (`setting.author_files`), §4, §7 (D14), §8, §9 (`setting.user_file`, `setting.author_files`, codes `author_files_absent` et `file_format_unknown`), §10, §11, §12 (« Résultats », scénario « fichier du joueur », tests `player_file_*`), §13, §14 (L1, L3, L7) |

### Écarts

| Écart | Coût | Raison |
|-------|------|--------|
| Une crate ajoutée : `t3dd_settings_macros` (couche 1, macros) | une crate de plus au squelette (DEC-015 le permet) ; son build (D14), mesuré au rapport | une macro dérivée vit dans une crate de macros ; la mettre dans celle des commandes mêlerait deux propriétaires |
| Les réglages des crates de couche 0, et ceux de `t3dd_command`, sont déclarés par la façade, pas par leur crate | la déclaration n'est pas à côté du code qui lit la valeur | une crate de couche 0 ne peut pas dépendre du registre (couche 1), ni `t3dd_command`, dont `t3dd_settings` dépend ; le nom reste celui de son domaine ; ensemble `CommandCoreSettings`, `CommandSettingsValues` à la construction, puis `Registry::apply_settings` depuis `settings_changed` (§3.3) |
| Le verbe `reload` est demandé à la grammaire de `commandes.md` | un amendement de ce design | « relire depuis le disque et appliquer » n'a pas de verbe dans la liste ; P4 en aura besoin aussi |
| Un système ne peut pas envoyer une écriture `setting.*` : `SystemSendable` n'est implémenté que pour les commandes `scope = track` (`commandes.md` `391a616` §3.15), `DeferredWriter::send` (`ecs.md` `5734fe3` §3.8) la refuse à la compilation, `command.not_sendable_from_system` sur les chemins sans type connu | un système ne peut pas écrire un réglage ; décidé par le mainteneur (question 6, DEC-108) | les réglages sont globaux, appliqués par l'écrivain unique (nœud S1 du lot de service), puis à l'étape 1c de chaque monde : un système n'aurait pas la garantie « appliquée au pas suivant » (§3.10) |
| Les lectures d'état `setting.get`, `setting.source.list` et `setting.pending.list` passent par la tâche de réglages | une latence jusqu'au lot de service suivant de la piste principale, plus le lien | un état cohérent sans seconde copie ni verrou (§11) |
| Un attribut de plus sur chaque réglage à défaut fixe (`machine = none`) | un mot par réglage | DEC-105 tenue par la compilation et par C-9 (§3.3) |
| `xtask` prend `syn` pour le contrôle des valeurs en dur | build de l'outillage ; amendement de `workspace.md` | aucun contrôle des littéraux sans analyse du code ; les lints du compilateur stable ne le font pas |
| Deux formats de fichier : TOML pour l'auteur, JSON pour le joueur ; un lecteur et un écrivain JSON à nous ; une option `author-files` dans `t3dd_settings` | deux syntaxes à tenir et à tester (`parse_never_panics` sur les deux) ; quelques centaines de lignes de plus dans le module `file` ; le fichier du joueur n'a pas de commentaires | règle 2 de `prep-reglages-formats` : TOML pèse 161,8 Kio dans le jeu livré, au-delà de 150 (§12) ; le sens passe toujours par le seul `ReflectReader` ; décidé par le mainteneur (questions 7 et 8, DEC-127) |

### Risques

- Ce design dépend de six designs écrits en même temps (`core.md`, `commandes.md`,
  `ecs.md`, `frame.md`, `ordonnanceur.md`, `scene.md`) : un désaccord se règle par
  amendement avant validation. Le modèle à un écrivain et à versions (§3.10) repose sur la
  direction R1 donnée aux designs de la frame, de l'ECS et de l'ordonnanceur ; s'ils la
  changent, §3.9 et §3.10 se reprennent.
- Le délai entre une écriture et son application dans chaque monde (un cycle du
  conducteur, la tâche, puis le pas suivant de chaque piste) n'est pas mesuré ; le banc
  « plusieurs mondes » le publie. Si une interface d'éditeur le trouve trop long (un
  curseur qui glisse), le repli est une écriture groupée de l'interface, pas un second
  chemin.
- Si l'ECS n'a pas de marque de version des ressources, ou si elle coûte, le repli est un
  compteur de génération par ensemble, lu par le système en début d'exécution.
- `toml_edit` publie souvent : version épinglée exactement, montée dans un lot à part.
- Notre lecteur JSON est du code neuf qui lit un fichier qu'un joueur peut modifier à la main :
  il ne doit jamais paniquer ni boucler (`parse_never_panics` sur des entrées aléatoires ; une pile
  explicite, bornée par la profondeur du schéma, invariant `player_file_depth_within_schema`,
  §3.11). S'il pèse plus que son budget (§12), le repli est `serde_json` seul, avec des erreurs qui
  nomment le réglage sans sa ligne et une clé en double à refuser par notre lecteur de valeurs
  (l'option b de la question 8, non retenue par DEC-127 : un repli qui demanderait de rouvrir la
  question) ; une bibliothèque JSON à positions ne serait proposée qu'après la vérification
  des licences de toute sa chaîne (`cargo deny`, §11).
- Revenir à TOML pour le fichier du joueur (l'option b de la question 7, non retenue par DEC-127)
  serait un amendement : le lecteur et l'écrivain
  JSON disparaissent, le réglage de build `setting.author_files` et l'option `author-files`
  aussi, les codes `setting.author_files_absent` et `setting.file_format_unknown` avec eux, et
  `setting.user_file` revient à `settings.toml` : seuls §3.2, §3.11, §3.12, §3.13, §4, §9 (table
  « Réglages » et codes), §10, §11, §12 (scénario « fichier du joueur », tests `player_file_*`,
  `shipped_build_links_no_toml`), L1, L3 et L7 changeraient, aucun consommateur.
- Le contrôle des valeurs en dur peut donner des fausses alertes, et il bloque (question 5) ;
  qu'il bloque dès son entrée, sans période d'avertissement, est un choix de l'architecte,
  conforme à l'option (a) retenue, confirmé par le mainteneur (DEC-224, question 9 (a)) : une
  fausse alerte arrête une fusion jusqu'à ce qu'une constante
  nommée ou la liste admise la lève. Le taux est mesuré sur le code de P1 et publié ; s'il
  gêne, on corrige l'outil, pas le blocage.
- Le rang de l'utilisateur au-dessus de la scène est tranché (question 1) ; un auteur qui
  oublie la marque « réservé à l'auteur » laisse le joueur changer l'ambiance d'une scène.
  Changer cet ordre après P3 toucherait tous les fichiers.
- Une règle dérivée mal écrite peut donner une valeur absurde sur une machine que la table
  synthétique n'a pas prévue : la valeur est ramenée dans les bornes et l'erreur se voit
  au journal ; la table s'enrichit à chaque fait nouveau (P2, P3).

### Réponses aux « Attendu de `reglages.md` » des autres designs

| Design, point | Réponse |
|---------------|---------|
| `ecs.md` 1 : déclarer ses réglages par ce mécanisme ; `t3dd_settings` ne dépend pas de `t3dd_ecs` | **acceptée.** `t3dd_settings` ne dépend que de `t3dd_reflect`, `t3dd_command` et du socle ; la publication passe par le trait `SettingsPublisher`, que le monde implémente (§4). `t3dd_ecs` déclare ses réglages `ecs.*` par la macro ; `ecs.chunk.*` reçoit un défaut dérivé des caches (DEC-105) |
| `ecs.md` 2 : le monde copie les réglages d'un module dans une ressource à chaque changement, au point de service ; la version de la ressource réveille les systèmes réactifs | **acceptée sur la forme, modifiée sur le moment, et accordée** (`ecs.md` `dca7ceb` : une ressource des valeurs résolues par piste, écrite à la frontière ; le registre reste à la façade) : la copie se fait à l'**étape 1c** du pas, pour un numéro de pas exact par monde (§3.9). Le registre fournit la version, les valeurs typées et les bits des champs changés |
| `ecs.md` 3 : bornes, unités et documentation viennent de `t3dd_reflect`, sans seconde description | **acceptée et accordée** : `#[reflect(range(..), unit = "…")]` ; le défaut s'écrit une fois dans `#[setting(default = …)]`, la réflexion le reprend par `TypeDesc::default_value` (rempli à partir du `Default` du type, `ecs.md` §3.14) ; les fichiers de réglages se lisent par `ReflectReader` de `t3dd_reflect`, sans `serde` (`ecs.md` `5734fe3`, §3.14 et §4 ; §3.11) |
| `frame.md` 1 : réglages résolus mis à jour à l'étape 1c de chaque pas, après les commandes | **acceptée, avec une précision** : l'étape 1c **applique** une version déjà résolue (écritures de champs), elle ne résout rien ; la résolution se fait dans la tâche de réglages (§3.10). L'ordre « après les commandes de 1a et 1b » convient |
| `frame.md` 2 : ses réglages ; la portée « scène » pour `frame.sim.rate_hz` et `frame.time_scale` ; changement de cadence au point de service (nouvelle ancre) | **acceptée, et le pas est fixé ici.** Ces deux réglages sont `scope = track` ; `frame.sim.rate_hz` est `simulation` (rejeu). **`frame.sim.rate_hz` se déclare `takes_effect = reload(resource("track_clock"), reason = "the step duration changes only with a new anchor")`** : la nouvelle valeur est résolue tout de suite et se lit comme « en attente » ; le lot de service de la piste pose la nouvelle ancre et fait d'elle la valeur qui tourne ; elle vaut **à partir du premier pas qui suit ce lot de service**, et ce pas est relevé. Aucun pas ne voit donc une cadence que son horloge n'applique pas. `frame.time_scale` reste immédiat (étape 1c). La forme `auto` d'un défaut demandée par `frame.md` est le défaut `derived` (§3.3), qui peut lire d'autres réglages autant que des faits, et dont `setting.describe` affiche la règle et ce qu'elle lit ; les défauts `auto` dérivés de la cadence (`frame.sim.max_ticks_per_job`, et par lui `max_backlog_ticks`, `max_pending_ticks`) suivent le rechargement de `track_clock` (§3.10). Prise d'effet confirmée par l'agent qui conduit le chantier : `reload(resource("track_clock"))`, `frame.md` s'aligne |
| `frame.md` 3 : réglage par piste, clé suffixée `frame.sim.rate_hz@apercu`, à défaut la piste principale | **acceptée comme adresse, refusée comme nom de réglage** : un réglage `scope = track` a une valeur par monde ; `nom@piste` adresse une entrée de session et une lecture ; sans piste, une écriture de session vaut pour tous les mondes, et une lecture rend une ligne par piste, pas seulement la principale (§3.4) |
| `ordonnanceur.md` 1 : `task.*` déclarés par ce mécanisme ; la façade construit `SchedulerConfig` des valeurs résolues | **acceptée** |
| `ordonnanceur.md` 2 : un changement `task.*` immédiat arrive, la façade le transmet à `Scheduler::apply` | **acceptée** : par `settings_changed` du module de l'ordonnanceur, au nœud S3 du lot de service (§3.10), y compris quand le changement vient d'un fait (topologie relue) |
| `ordonnanceur.md` 3 : le test de couverture vérifie que la valeur déclarée est la valeur effective au démarrage | **acceptée** : `declared_default_is_running_value`, pour chaque ensemble, sur chaque machine synthétique |
| `ordonnanceur.md` 4 : `t3dd_tasks` déclare-t-il lui-même, ou par une donnée que la façade inscrit ? | **lui-même** : `t3dd_tasks` est en couche 1 et peut dépendre de `t3dd_settings`, qui ne dépend pas de lui (§3.3). Seule `t3dd_topology` (couche 0) passe par la façade, et elle n'a pas de réglage : elle **fournit des faits** |
| `ordonnanceur.md` 5 : faits de cœurs par niveau et caches, fournis par `CpuTopology`, défauts `auto` des `task.*` tirés par `from_fact` | **acceptée et étendue** : les faits suivent les niveaux de `CpuTopology`, quel qu'en soit le nombre, avec les cœurs **disponibles** ; `from_fact` s'appelle `derived(…, reads = […])` ; un défaut dérivé accepte la valeur `auto` dans toute source ; il est recalculé quand la topologie relue change (§3.6) |
| `ordonnanceur.md` (troisième passe) : la topologie relue en marche, avec unités permises et quota ; `t3dd_tasks` dépend de `t3dd_settings` (repli : la façade) ; droit « auteur » pour `task.topology.override` | **acceptée** pour la relecture (tâche du lot de service, chaque fait changé poussé au registre, défauts dérivés de `task.*` recalculés, §3.6) ; **acceptée** pour la dépendance (pas de repli) ; **tranchée** pour l'override (accord final, point 7) : un seul mécanisme, les faits donnés (`setting.facts_override`, `--fact`, `setting.fact.simulate`, `writer = author`), d'où la façade construit `CpuTopology::from_description` ; `task.topology.override` disparaît |
| `ordonnanceur.md` (`13a337d`, §13) : le fait `cpu.occupied_units`, fourni par `t3dd_tasks` (unités qu'occupent les threads attachés ou dédiés), qui vaut 0 en P1 | **acceptée** : ligne ajoutée à la table des faits (§3.6), fournisseur `t3dd_tasks`, **change en marche** (un thread attaché qui arrive ou part, à partir de P2) ; poussé au registre comme les autres faits, il recalcule les défauts dérivés qui le lisent (le nombre de workers de frame en premier) |
| `core.md` (troisième passe) : défauts dérivés pour les arènes, les pools et les anneaux du journal ; table à la forme de ce design ; `EngineCoreSettings` ; `settings_changed`, `start`, `stop`, `trim` en tâches de service ; ordre de démarrage | **acceptée** ; l'ordre de démarrage de `core.md` §3.7 fixe la lecture des fichiers au démarrage sur le thread de la façade (§3.11) ; `settings_changed` en tâche de service avec son `ServiceContext` (§3.10) |
| `commandes.md` (troisième passe) : table refaite, `link.enabled` retiré, verbe `reload`, domaine `setting`, avertissements en codes `domaine.raison`, lecture pilotée par la réflexion, §3.15 « plusieurs pistes », `scope = track \| global` | **acceptée** : les écritures de réglages sont `scope = global`, acceptées à la frontière de la piste principale, exécutées par le nœud S1 du lot de service (§3.10) ; un système ne peut pas envoyer d'écriture de réglage : `SystemSendable` n'est implémenté que pour les commandes `scope = track`, donc `DeferredWriter::send` la refuse à la compilation, et `command.not_sendable_from_system` couvre les chemins sans type connu (décidé, question 6, DEC-108) |
| `ordonnanceur.md` 6 : la portée « moteur » est le défaut, chaque réglage nomme une autre portée | **acceptée** ; à quoi s'ajoute DEC-105 : `task.service_workers_max` (« 4, les cœurs efficacité des puces Apple courantes ») devient une règle dérivée ou passe `machine = none` avec une raison qui ne tient pas à la machine ; de même `task.max_participants = auto` est dérivé, `task.service.max_blocking` (« la moitié des workers de service ici ») est dérivé du nombre de workers de service |
| `commandes.md` §3.11 et §13 (« `reglages.md` : §3.11 ») | **acceptée** : domaine `setting`, commandes génériques, `unchanged`, avertissements dans `warnings`, `setting.changed` seulement sur changement effectif, classes d'effet, `module_absent` et `module_off` (§3.2, §3.8, §9) |
| `core.md` §3.9 (ligne `reglages.md`) : sa table de réglages ; l'étape `declare` qui inscrit les réglages d'un module ; réglage d'un module absent inexistant, d'un module éteint lisible | **acceptée** (§3.2) ; ce que sa table doit changer est ci-dessous |
| `commandes.md` §13 : déclarer le fait `os.user_data_dir` (dossier de données de l'utilisateur, jamais un cache), à côté de `os.user_cache_dir` et `os.user_runtime_dir` ; repli écrit chez lui en attendant | **acceptée** (2026-11-17, après la porte) : les quatre dossiers de l'utilisateur sont des faits du §3.6 (`os.user_config_dir`, `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir`), fournis par la façade, absents quand le système n'en donne pas ; `persist.backup_dir` dérive d'`os.user_data_dir` et `persist.no_data_dir` couvre le cas absent. Son repli (calcul dans `t3dd_command`) peut tomber dès que `core.md` les fournit |

### Attendu de `core.md`

1. **Ordre de démarrage** (accordé, `core.md` §3.7) : faits de la machine,
   `EngineCoreSettings`, `declare` des modules, lecture des fichiers et gel, ordonnanceur,
   valeurs passées aux crates de couche 0, `start` des modules, conducteur. Avant le gel,
   le socle tourne sur les défauts déclarés et les règles dérivées.
2. **Réglages de couche 0.** La façade déclare un ensemble (`EngineCoreSettings`, domaines
   `memory`, `journal`, `name`, `id`, `module`, `engine`) pour `t3dd_alloc`,
   `t3dd_journal`, `t3dd_collections` et `t3dd_base` ; à côté, `CommandCoreSettings`, les
   réglages de `commandes.md` pour `t3dd_command` (accordé, `core.md` §3.7 et §9 ;
   `CommandSettingsValues` à sa construction, puis `Registry::apply_settings` depuis
   `settings_changed`, §3.3) ; elle leur passe des valeurs ordinaires
   au démarrage et à chaque version.
3. **`settings_changed`.** Un appel facultatif de `RunningModule`, au nœud S3 (modules) du
   lot de service, avec son `ServiceContext`, quand le nœud S1 a produit une version
   (accordé : `core.md` §3.7 et §4) :
   `fn settings_changed(&mut self, set: &'static SettingSetDecl, changed: &FieldBits,
   values: &dyn SettingSetValue)`, appelé seulement pour les ensembles changés, et au
   `start` avec tous les champs marqués (§3.10).
4. **Le registre est tenu par la façade**, passé au conducteur ; la façade fournit la
   tâche de réglages (le nœud S1 du lot de service de `frame.md` §3.8) et la file des
   réglages.
5. **Copies publiées.** Au `start` d'un module et à la naissance d'un monde, au point de
   service de la piste, la façade insère dans le monde les copies publiées des ensembles
   du module ; elle les retire au `stop` et à la mort du monde.
6. **Faits du socle** (§3.6) — **accepté en entier** par `core.md` (`ee9006c`, §6.3, §6.4,
   §13), avec un écart qu'il dit : sous Windows, la limite d'objet de tâche n'est pas lue en
   P1 (aucune interface sûre), la mémoire permise y vaut la physique. Le contrat : `os`, `os.version`, `arch`, `memory.total_bytes`,
   `memory.page_bytes`, `cpu.cache_line_bytes`, `host.*` ; les niveaux de cœurs et
   l'énergie viennent de `t3dd_topology`. La façade pousse un fait qui change.
   **Quatre faits de plus, ajoutés après la porte (2026-11-17)** : `os.user_config_dir`,
   `os.user_data_dir`, `os.user_cache_dir`, `os.user_runtime_dir` (§3.6), que la façade lit
   au démarrage avec les autres faits `os.*` ; demandés par `commandes.md` §13 pour
   `persist.backup_dir`, `link.socket_dir` et `cli.catalog_cache_dir`, et lus ici par
   `setting.user_file`. Acceptés par `core.md` (§3.7, étape 1 ; sa table des attentes de
   `reglages.md` au §13 ; son lot L7).
   **Deux faits mémoire de plus, demandés à `t3dd_alloc`** (DEC-105 : la mémoire comme le
   processeur, ce que le processus a le droit d'utiliser, pas ce que l'hôte possède) :
   (a) `memory.allowed_bytes`, la plus petite de la mémoire physique et de la limite posée
   au processus (Linux : limite de mémoire du groupe de contrôle du processus ; Windows :
   limite de l'objet de tâche ; macOS : aucune limite par processus exposée, donc la
   mémoire physique), lue avec `read_machine_memory_facts` puis **relue à l'intervalle de la
   pression**, dans la même tâche de service ; (b) `memory.pressure`, le niveau que
   `core.md` §6.4 publie déjà (`pressure()`, `memory.pressure.changed`) : la façade le pousse
   au registre quand il change, sans seconde lecture. La source d'événements que pose la
   question 8 de `core.md` ne change rien à ce contrat : lue par interrogation ou par
   événement, la pression arrive au registre comme un fait. `t3dd_alloc` fournit ces faits
   comme `t3dd_topology` fournit ceux du processeur ; le journal (`journal.rings_max_bytes`,
   0,1 % de la mémoire) et toute règle « par Gio » lisent `memory.allowed_bytes`, pas la
   mémoire physique. Enfin, la commande `memory.pressure.simulate` de `core.md` et le fait
   simulé `memory.pressure` (`setting.fact.simulate`) doivent être une seule chose (l'une
   alias de l'autre, au choix de `core.md`) : un seul moyen de mentir au moteur sur la
   machine (§3.6), et une pression simulée que voient à la fois le vidage des caches et
   les réglages qui lisent le fait.
7. **Profil de lancement.** `HostProfile` et `HostKind` passés au `SettingsBuilder` : défauts
   `by_host`, droits du jeu livré.
8. **Ta table « Réglages » (§9)** : (a) la portée « moteur » n'est pas une source où l'on
   écrit ; chaque réglage nomme au moins une autre source ; (b) les prises d'effet
   « démarrage » et « création du pool » deviennent `reload(host)` et
   `reload(resource("<pool>"))`, avec leur raison ; (c) `module.<nom>.initial_state` et
   `journal.level.<canal>` sont des réglages à clé (§3.3) ; (d) `id.session_seed` :
   source session seulement, `reload(host)`, `simulation` ; (e) `math.deterministic` :
   réglage de build, option `deterministic` de `t3dd_math` (§3.13) ; (f) un `writer` pour
   chacun ; (g) **DEC-105** : `memory.arena.initial_bytes` (« 1 Mio par worker »),
   `memory.pool.default_block_bytes` (« 4 pages »), `journal.thread_ring_records`
   et `journal.max_writer_threads` (« 64 ») reçoivent soit une
   règle dérivée (de la page, des caches, du nombre de cœurs disponibles), soit
   `machine = none` avec une raison qui ne tient pas à la machine de mesure.
9. **Annuaire des modules** : le même que pour les commandes, pour répondre
   `command.module_absent` à un réglage d'un module absent.
10. **Le lot d'outillage LT** (`core.md` `ee9006c` §14), seul propriétaire de `xtask/**` et de
    `tools/check.sh`, porte ce qui était le lot L5 de ce design (§14) : `dev.hardcoded.check`
    et les étapes `hardcoded` et `settings-coverage` (accordé : il les a inscrites).
11. **Allocateur de comptage par thread** : déjà demandé par `commandes.md` ; ce design
    s'en sert pour `step_1c_allocates_nothing` et `settings_task_allocates_nothing_in_steady_state`.

### Attendu de `commandes.md`

1. **Domaine `setting`** du socle, possédé par `t3dd_settings` ; `scene.setting.*` dans le
   domaine `scene`.
2. **Les écritures de réglages en `scope = global`** (§3.15 de `commandes.md`, accordé) ;
   l'enveloppe d'une écriture de réglage porte le numéro de version du registre ; un système
   ne peut pas envoyer d'écriture de réglage (accordé, `391a616` §3.15 et §4 : `SystemSendable`
   implémenté par la macro pour les seules commandes `scope = track`, d'où un refus à la
   compilation par `DeferredWriter::send`, et `command.not_sendable_from_system` sur les
   chemins sans type connu). Appliqué ici ; décidé par le mainteneur (question 6, DEC-108).
3. **Le verbe `reload`** ajouté à la liste de §9.3 : « relire depuis le disque et
   appliquer ».
4. **Avertissements typés** dans l'enveloppe (§9).
5. **Le rédacteur de schémas** accepte des mots-clés d'annotation propres aux réglages
   (`x-t3dd-*`, §3.14) et la valeur réservée `auto` d'un défaut dérivé ; le schéma des
   réglages est construit une fois et mis en cache par empreinte, comme le catalogue.
6. **La lecture des arguments par la réflexion** (voie (a) de `ecs.md` §3.14) : le même
   lecteur de valeurs lit le JSON des commandes et le TOML des réglages (§3.11).
7. **Le banc de parité** expose un moyen d'appeler une commande par chacune des trois
   surfaces dans un test, pour l'aller-retour de C-9.
8. **Le relevé des appels** note, pour une écriture de réglage, son pas et son rang dans
   l'ordre du conducteur, sa version, et le pas d'application de chaque piste (§3.10).
9. **Ta table « Réglages » (§9.4)** : (a) la portée « moteur » seule ne suffit pas ; (b)
   prises d'effet : « rechargement (redémarrage du point d'entrée) » → `reload(module)` du
   module `link` ; « au prochain abonnement », « nouvelles connexions », « à la prochaine
   liste » → immédiat ; « à la génération », « au lancement de `t3dd serve --http` » →
   `reload(host)` de l'outil ; (c) **`link.enabled`** fait double emploi avec
   `module.link.initial_state` de `core.md` : un seul réglage ; (d) le domaine `surface`
   n'est pas dans la liste des domaines de §9.3 ; (e) un `writer` et `machine = none` (ou
   une règle) pour chacun : `link.thread_stack_bytes` est le seul qui pourrait dépendre de
   la machine.
10. **Les réglages de l'outil `t3dd`** (`http.*`, `mcp.*`, `utcp.*`, `cli.*`) : l'outil lie
    `t3dd_settings` et a ses propres sources (défaut, fichier utilisateur, session).

### Attendu de `ecs.md`

1. **Ressources** : une copie publiée par ensemble et par monde, lue en lecture partagée
   dans les systèmes, écrite seulement à l'étape 1c par `SettingsPublisher` (que le monde
   implémente) ; marque de version qui réveille les systèmes réactifs ; coût d'obtention de
   la ressource par exécution d'un système.
2. **Réflexion** : les attributs `range`, `length`, `pattern`, `unit` et la documentation ;
   `#[reflect(default)]` qui reprend le `Default` du type au lieu d'un second défaut ; les
   types admis d'un réglage (§3.3) ; le lecteur de valeurs piloté par les descripteurs
   (voie (a)), qui accepte un arbre de valeurs avec leurs positions, refuse toute
   conversion entre genres et rend la position de chaque erreur.
3. Un **test de compilation** : une structure de réglages qui contient un type à mutabilité
   intérieure est refusée.

### Attendu de `frame.md`

1. **L'étape 1c** applique la version déposée pour ce pas (§3.9) ; la file datée de chaque
   piste accepte une entrée « version v », datée au premier pas non commencé ; le rejeu la
   force au pas relevé.
2. **Le lot de service** qui suit un lot de la piste principale (accordé, `b388049` §3.8) :
   le conducteur décide seulement de le lancer, quand des entrées attendent et que le
   registre est rentré ; le **nœud S1** écrit le registre et dépose la version dans la file
   datée de chaque piste ; le **nœud S3** (modules), après S1, appelle `settings_changed` des
   modules dont un ensemble a changé. Le conducteur n'écrit pas le registre et n'appelle
   aucun module.
3. **La préparation du rendu** copie, à l'extraction, les ensembles de réglages qu'elle lit
   dont la marque de version a avancé (§3.9).
4. **Réglages par monde** : `frame.sim.rate_hz` et `frame.time_scale` déclarés
   `scope = track` ; l'adresse `nom@piste` ; `frame.sim.rate_hz` en
   `reload(resource("track_clock"))` : la nouvelle cadence vaut à partir du premier pas qui
   suit le lot de service de la piste, qui pose la nouvelle ancre (réponse « `frame.md` 2 »
   ci-dessus).
5. **Commandes doublons** : une commande `frame.set_fixed_step` doublerait `setting.set` :
   la supprimer, ou n'en faire qu'un alias qui écrit la source session par `setting.set`.
6. **Les nœuds du lot de service** où passent la naissance et le retrait d'un monde et le
   démarrage, l'arrêt et le rechargement d'un module (accordé, `f7c95d5` §3.8) : S2, après
   avoir créé le monde, appelle `track_born(track, scene)` sur le registre et insère les
   copies publiées qu'il rend, avant le pas 0 ; au retrait, S2 appelle `track_removed(track)` ;
   S3 insère et retire les copies d'un module qui démarre ou s'arrête. Le second argument de
   `track_born` est la table de réglages de la scène, préparée par le chargement et portée
   par la commande qui crée la piste.

### Attendu de `ordonnanceur.md`

1. **Le lot de service** (`frame.md` §3.8), dont le nœud S1 reçoit le registre
   possédé (un à la fois, garanti par la
   propriété), et des tâches de fond pour lire, analyser, comparer et écrire les fichiers,
   et pour libérer les anciennes valeurs.
2. **Faits** : `CpuTopology` par niveaux, quel qu'en soit le nombre, avec cœurs
   disponibles et maximum, caches par niveau, mode d'énergie et état thermique ; la
   relecture qui change un fait le pousse au registre (§3.6).
3. **Ses réglages** déclarés par `t3dd_tasks` lui-même, avec les défauts dérivés de §3.3 et
   la liste DEC-105 de la réponse au point 6 ci-dessus ; les règles de §3.3 de
   `ordonnanceur.md` deviennent les fonctions `derived`.

### Attendu de `scene.md`

1. **Source « scène », par monde** : le document de scène **racine de chaque monde** porte
   une table de valeurs de réglages `scope = track` (nom, valeur typée) ; les documents
   inclus n'en portent pas (ou la règle que `scene.md` choisit, écrite) ; au chargement, la
   table est lue par le lecteur de valeurs, validée, et échangée par la tâche de réglages.
2. **Commandes** `scene.setting.set`, `scene.setting.clear`, `scene.setting.list`, classe
   `edit`, un pas d'annulation par appel ; un réglage global y est refusé
   (`setting.source_not_allowed`).
3. **Rien de perdu** : la valeur d'un réglage d'un module absent est gardée dans le
   document et signalée.
4. **Un lecteur commun et le même analyseur de base** (accordé, accord final point 6) :
   `ReflectReader` de `t3dd_reflect` (sans `serde`) ; TOML 1.1 des deux côtés ; `toml_edit` ici, `toml_parser`
   en flux pour la scène, sur la même `toml_parser` (épinglée) et la même `winnow` (tenue par
   `Cargo.lock`), montées ensemble (§3.11, amendement 2).
5. **Le moment où la table d'une scène vaut** : dès le pas 0 d'un monde qui naît de son
   document ; sinon à l'étape 1c du premier pas de sa piste qui suit le lot de service qui
   l'a échangée (§3.11).

### Ce que ce design laisse à `niveaux-de-rendu.md` (P3)

Le nombre, les noms, les groupes et les valeurs des niveaux ; le sélecteur global et sa
**règle dérivée** pour une machine inconnue ; la mesure de la machine et son fait ;
l'adaptation en cours de jeu ; les profils livrés avec le moteur ; leur correspondance à
l'export.

### Points ouverts, à traiter par amendement après la porte

Besoins apparus au tour de clôture ; ils ne sont pas demandés aux autres designs avant la
porte. Pour chacun, le repli que ce design applique en attendant.

| Point | Envers | Repli appliqué en attendant |
|-------|--------|-----------------------------|
| Le registre doit apprendre qu'un fichier de réglages qu'il a lu vient d'être remis par `backup.restore` (§9) : un événement `backup.restored {path}`, ou un appel au domaine propriétaire du chemin | `commandes.md` §3.4.1 (aucun événement à la remise dans `1a9ad54`) | la remise ne relit rien côté réglages : `setting.file.list` et `setting.file.check` montrent que le fichier a changé sur le disque (empreinte) ; `setting.file.reload {path}` le relit et applique ; d'ici là, toute écriture par commande sur ce fichier est refusée par `command.conflict`, avec la commande qui le relit (§3.11). Rien n'est écrasé ni perdu en silence ; l'effet de la remise attend seulement un appel de plus |
| `frame.md` (`f7c95d5` §3.8) écrit `track_born(track)` ; ce design a besoin du second argument, la table de réglages de la scène préparée par le chargement, portée par la commande qui crée la piste | `frame.md` | l'API de ce design garde `track_born(track, scene: Option<PreparedSource>)` ; si la commande de S2 ne porte pas la table, S2 appelle `track_born(track, None)` et la scène remet sa table comme source préparée dans la file des réglages : elle vaut alors à l'étape 1c du premier pas de la piste qui suit le lot de service suivant, au lieu du pas 0 ; la piste naît en pause (`frame.md` §3.8), donc aucun pas de jeu ne tourne sans elle |

### Questions pour le mainteneur

Formulées comme des choix, la recommandation en premier, avec ce que chacun change pour
l'auteur d'un jeu. **Les huit sont tranchées** (DEC-108, DEC-127) ; elles restent ici avec leur
réponse, pour la trace. La question 9, née de la préparation de la validation, est au début du
§13 (« Préparation de la validation ») ; elle est tranchée en (a) par DEC-224.

1. **Le choix du joueur face aux valeurs d'une scène** :
   (a) **recommandé** — pour un réglage que l'auteur laisse au joueur, le choix du joueur
   l'emporte sur la scène et sur le projet ; ce qui fait l'ambiance d'une scène, l'auteur
   le marque « réservé à l'auteur » et le joueur ne peut pas le changer ;
   (b) la scène l'emporte toujours sur le joueur.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui baisse la qualité voit toujours
   l'effet, et l'auteur protège ce qui compte pour lui en un mot ; avec (b), une scène peut
   annuler sans le dire un choix du joueur.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le choix du joueur
   l'emporte sur la scène et le projet, sauf pour ce que l'auteur marque « réservé à l'auteur ».
2. **Une préférence du joueur égale au réglage par défaut** :
   (a) **recommandé** — tout choix du joueur est gardé, même égal au défaut du moment ;
   (b) seules les différences avec le défaut sont gardées.
   *Pour l'auteur d'un jeu :* avec (a), une mise à jour du jeu qui change un réglage par
   défaut ne change pas ce que le joueur avait choisi ; avec (b), le fichier est plus
   court, mais le joueur peut voir ses choix changer après une mise à jour.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Tout choix du joueur
   est gardé, même égal au défaut du moment.
3. **Le fichier de réglages du joueur dans un jeu livré** :
   (a) **recommandé** — un fichier texte lisible, que le joueur peut ouvrir et modifier ;
   chaque ligne est vérifiée, une ligne fausse est signalée et ignorée, jamais de
   plantage ;
   (b) un fichier illisible pour le joueur.
   *Pour l'auteur d'un jeu :* avec (a), ses joueurs peuvent régler à la main ce que le menu
   ne propose pas, dans les limites qu'il a fixées ; avec (b), seul le menu du jeu change
   les réglages.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le fichier du joueur
   est un texte lisible ; une ligne fausse est signalée et ignorée, jamais un plantage.
4. **Ce qu'un joueur peut changer dans un jeu livré, y compris par la ligne de commande** :
   (a) **recommandé** — seulement les réglages que l'auteur marque « au joueur », par le
   menu, par son fichier et par la ligne de commande ;
   (b) les mêmes, mais pas par la ligne de commande ;
   (c) tout réglage.
   *Pour l'auteur d'un jeu :* avec (a), il décide réglage par réglage de ce qui est ouvert,
   et un lanceur ou un outil de test peut passer ces réglages au lancement ; avec (c), un
   joueur peut changer des réglages qui touchent le jeu lui-même.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Dans un jeu livré,
   seuls les réglages marqués « au joueur » se changent, par le menu, le fichier et la ligne
   de commande.
5. **Le contrôle automatique des valeurs écrites en dur dans le moteur** :
   (a) **recommandé** — il bloque la fusion d'un lot, avec une courte liste de valeurs
   admises (0 et 1) et les constantes nommées et justifiées ;
   (b) il avertit seulement, et la relecture de conformité tranche.
   *Pour l'auteur d'un jeu :* avec (a), tout ce que le moteur fait se règle, garanti par la
   CI ; avec (b), une valeur figée peut passer et ne se découvrir que quand il voudra la
   changer.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le contrôle bloque la
   fusion d'un lot ; il entre au lot d'outillage LT de `core.md` (§3.15, §14 ligne L5).
6. **Le code du jeu peut-il changer un réglage en pleine partie, depuis la simulation ?**
   (a) **recommandé** — non : un réglage change par le menu, l'éditeur, un outil ou la ligne
   de commande, et prend effet au pas suivant de chaque monde ; ce qui doit changer pendant
   la partie sous le contrôle du jeu (une difficulté qui s'adapte, une vitesse de ralenti)
   est une donnée du jeu, pas un réglage ;
   (b) oui, avec un délai : le changement demandé par la simulation prend effet quelques
   pas plus tard, et le rejeu le refait au même pas grâce au relevé.
   *Pour l'auteur d'un jeu :* avec (a), une partie rejouée donne exactement la même chose,
   et un réglage ne change jamais au milieu d'un calcul ; avec (b), son code de jeu peut
   piloter ses propres options, au prix d'un effet qui n'arrive pas tout de suite.
   *En attendant la réponse*, le design applique (a), comme `commandes.md` et `ecs.md` :
   le code de la simulation qui tente d'écrire un réglage ne compile pas (§3.10). Choisir (b)
   se ferait par amendement de ces trois designs.

   **Réponse du mainteneur (2026-11-17, DEC-108)** : conseil suivi, (a). Le code du jeu ne
   change pas un réglage en pleine partie ; ce qui doit varier sous son contrôle est une donnée
   du jeu. Ce que le design appliquait en attendant est donc la règle (§3.10).

**Après la mesure de `prep-reglages-formats`** (§12, « Résultats »). Deux questions, tranchées par le
mainteneur le 2026-11-18 (DEC-127) : conseil suivi, (a) aux deux ; aucune ne change un chiffre.

7. **Le fichier de réglages du joueur, dans un jeu livré : quel format ?** Mesuré : la
   bibliothèque qui lit les fichiers de l'auteur (TOML) ajouterait 161,8 Kio dans un programme
   d'essai minimal ; la règle écrite avant la mesure fixait 150 Kio au plus, et vous avez décidé
   de la lire à la lettre (DEC-126). Comptée en retirant ce qu'un jeu contient probablement déjà
   (non mesuré : la lecture et l'écriture des nombres à virgule, une table de recherche), elle
   n'ajouterait que 129,4 Kio.
   (a) **recommandé** — appliquer la règle : le fichier du joueur est en JSON, un format texte que
   le moteur lira avec un petit lecteur à lui (question 8) ; les fichiers de l'auteur restent en
   TOML ; le jeu livré n'embarque pas la bibliothèque TOML ;
   (b) garder TOML aussi pour le fichier du joueur, en changeant la règle pour compter « ce qu'un
   jeu contient déjà » : un seul format partout, 129 à 162 Kio de plus dans chaque jeu livré.
   *Pour l'auteur d'un jeu :* avec (a), son jeu est attendu plus léger (ce que gagne le jeu, lecteur
   JSON compris, sera mesuré par le banc des réglages), et le fichier du joueur reste un texte
   lisible et modifiable à la main, mais sans commentaires ; les fichiers qu'il écrit lui-même ne
   changent pas. Avec (b), un seul format à connaître, même pour le joueur, et des commentaires
   possibles dans son fichier ; le jeu pèse un peu plus.

   **Réponse du mainteneur (2026-11-18, DEC-127)** : conseil suivi, (a). Le fichier du joueur est en
   JSON ; les fichiers de l'auteur restent en TOML par `toml_edit` ; le jeu livré n'embarque pas la
   bibliothèque TOML (`setting.author_files` éteint). Ce que le jeu y gagne, lecteur JSON compris,
   reste à mesurer (`bench/reglages`, scénario « fichier du joueur », §12).
8. **Si le fichier du joueur est en JSON : qui le lit ?** La règle demande un lecteur qui sache dire
   à quelle ligne est une erreur.
   (a) **recommandé** — un petit lecteur écrit pour le moteur : il donne la ligne et la colonne de
   chaque erreur, les signale toutes d'un coup, refuse un réglage écrit deux fois, et n'ajoute
   aucune bibliothèque ; son poids et sa vitesse seront mesurés par le banc des réglages ;
   (b) la bibliothèque JSON déjà présente dans le moteur (`serde_json`), seule : rien à écrire, rien
   de plus dans le jeu, mais une erreur nomme le réglage fautif sans sa ligne (sauf une faute de
   syntaxe), un réglage écrit deux fois est gardé en silence (le dernier l'emporte, mesuré par
   F7), et la lecture repasserait par `serde`, que ce design avait écarté : cela s'écarte de la
   règle.
   *Pour l'auteur d'un jeu :* avec (a), un joueur qui a mal modifié son fichier voit « ligne 12,
   colonne 20 : un nombre entier est attendu » pour chaque faute ; avec (b), il voit le nom du
   réglage fautif, sans la ligne, et une ligne recopiée deux fois par erreur passe sans message.
   Une bibliothèque existante qui donne aussi les lignes n'est pas proposée ici : la licence de
   tous les paquets qu'elle tire n'a pas encore pu être vérifiée (§11).

   **Réponse du mainteneur (2026-11-18, DEC-127)** : conseil suivi, (a). Le fichier du joueur est lu
   par un petit lecteur JSON écrit pour le moteur (§3.11) : ligne et colonne de chaque faute, toutes
   signalées d'un coup, réglage écrit deux fois refusé, aucune bibliothèque de plus. Son poids et sa
   vitesse restent à mesurer (`bench/reglages`, scénario « fichier du joueur » : au plus 150 Kio
   ajoutés, écriture de 200 clés en 1 ms au plus, lecture publiée, §12).

### Ce qui n'a pas pu être vérifié

- La vitesse et le poids des formats : **mesurés** par `prep-reglages-formats` (§12,
  « Résultats »), sur une machine qui n'était pas au repos ; aucune décision n'en dépend, mais F5
  (temps de build) serait à refaire sur une machine calme pour être cité comme chiffre sûr.
- `kdl` 6.7.1 garde la forme si l'on réécrit nous-mêmes le texte gardé de la valeur, et rend la
  position de chaque valeur avec `span` : vérifié par F4 et F7 ; sans objet depuis la règle 1.
- Le poids et la vitesse de notre lecteur et de notre écrivain JSON : non mesurés (`bench/reglages`,
  scénario « fichier du joueur »). Une bibliothèque JSON à positions trouvée par recherche
  (`struson`, §11) : ni essayée, ni pesée, licences de sa chaîne non résolues, donc non proposée.
- Le coût d'accès à une ressource de l'ECS, sa marque de version et le coût d'une étape 1c :
  `ecs.md` et `frame.md` sont des brouillons ; rien n'est mesuré.
- Le délai entre une écriture et son application dans chaque monde : banc annoncé.
- Ce que la machine fait réellement du mode basse consommation (cœurs disponibles qui
  baissent) : `ordonnanceur.md` le laisse à `prep-ordonnanceur` E ; les machines
  synthétiques de §3.6 le simulent, sans preuve sur du matériel.
- La date exacte de publication de TOML 1.1 (fin décembre 2025) ; les pages de Unity et de
  Visual Studio Code citées en §8 n'ont été lues que par des résumés de recherche.
- Le dossier de configuration de l'utilisateur sous macOS (`Application Support`) est la
  convention du système ; sa documentation Apple n'a pas été relue pour ce design.
- Les faits du GPU et de l'écran viendront de P2 ; aucun n'a été lu ici.
- Le nombre réel de réglages du moteur à la fin de P3, sur lequel reposent les budgets de
  §6 : estimé, pas compté.
- `scene.md` est en seconde passe (`26b08a8` committé, la suite dans l'arbre de travail) :
  l'accord sur le format, le lecteur commun et la source « scène » (§3.11) repose sur
  `26b08a8` et sur l'accord final ; ce que la seconde passe changerait se reprend par
  amendement.

## 14. Découpage en lots

Les noms de lots des autres designs sont ceux de `docs/plan/P1-lots.md` §1. La ligne de
`t3dd_settings_macros` dans `tools/crates.tsv` est écrite par **L2**, qui crée la crate, et
la carte `docs/architecture/crates.md` est régénérée par `tools/gen-carte-crates.sh` (par
`dev.crate_map.generate` une fois le script retiré par `core-LT4`), dans le même commit que la
crate (amendement DEC-226 : `cargo xtask crate-graph` refuse une ligne sans crate derrière ;
ces deux fichiers ont plusieurs écrivains, une ligne chacun, `core.md` §14) ; aucun squelette
n'est régénéré : la crate naît entière dans L2, manifeste compris. La ligne, colonnes séparées
par des tabulations :

```
t3dd_settings_macros	P1	1	docs/design/reglages.md	macro	Derive macros for t3dd_settings.
``` **Aucun lot de ce design n'écrit
`[workspace.dependencies]`** : les clés de ce design (`toml_edit`, `zmij`, la même que celle de
`scene.md`, et, s'il les faut, `syn`, `quote`, `proc-macro2`) sont écrites une seule fois par la passe `core-L0b` de `core.md`,
après les sept validations, qui recopie les versions et options du §10 ; tout lot qui en
emploie une attend `core-L0b`. `Cargo.lock` se raccorde à la fusion (DEC-082). L1 crée l'arbre des modules de la crate, avec `src/file/mod.rs` et
`src/commands/mod.rs` vides ; une fois L1 fusionné, ces deux dossiers passent à L3 et à L4,
qui seuls y écrivent, avec leurs tests (`tests/files_*` à L3, `tests/commands_*` à L4). Le
manifeste de la crate n'a qu'un propriétaire, L1 : il y déclare d'emblée toutes les
dépendances du design, si bien que ni L3 ni L4 n'ont à le toucher ; s'il en manque une, elle
s'ajoute par un correctif de L1, jamais par L3 ou L4. Seule exception : la ligne
`t3dd_settings_macros` (crate neuve, née à L2) et sa réexportation dans `lib.rs`, ajoutées par
L2 (tableau ci-dessous). Le manifeste de `t3dd_settings_macros` est à L2. **Renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : la marque `admin` et ce qu'elle demande se codent au lot `reglages-ecriture-admin`, en deux temps (amendement 24 point 10). **Renvoi du 2026-12-03** (amendement 26, validé par DEC-233) : la source Global se code au lot `reglages-source-global` (amendement 26 point 13).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L1 | `t3dd_settings` : déclarations, valeurs, sources (dont l'adresse `nom@piste`), profils et sélecteurs, faits, défauts dérivés et leur recalcul, limites, résolution globale et par piste, provenance, validation, réponses d'écriture, versions et tampons par piste, `SettingsPublisher`, gel ; table des machines synthétiques ; DEC-136 : valeurs imposées par piste (`impose`, `release_imposed`), empreinte des réglages `simulation` | `crates/t3dd_settings/**` sauf `src/file/**`, `src/commands/**`, `tests/files_*` et `tests/commands_*` ; **le manifeste `crates/t3dd_settings/Cargo.toml`**, où L1 déclare toutes les dépendances de la crate, celles dont L3 et L4 se servent comprises : `toml_edit` (par `workspace = true`, **optionnelle**, tirée par l'option `author-files`, que L1 déclare et met dans les options par défaut, avec le réglage de build `setting.author_files` qui la décrit ; §3.11, §3.13), `zmij` (par `workspace = true`), `t3dd_base` (dont, depuis la passe de cohérence, `KnownModule`, `HostKind` et `HostProfile` que prend `SettingsBuilder::new` : ni `t3dd_module` ni `t3dd_engine`, qui dépendent de cette crate), `t3dd_collections`, `t3dd_journal`, `t3dd_reflect`, `t3dd_command` (les crates du squelette existent depuis P0, une dépendance vers une crate pas encore écrite compile donc, **sauf les six crates neuves de P1, attendues par leur lot** : ici `t3dd_collections` par `core-L4` et `t3dd_journal` par `core-L5`). Il ne nomme **pas** `t3dd_settings_macros`, qui naît à L2 : c'est L2 qui ajoute cette seule ligne au manifeste, avec la réexportation des dérivations dans `src/lib.rs` (une ligne), exception écrite à « L1 seul propriétaire du manifeste et de `lib.rs` » (même design, lots successifs, jamais en même temps) ; ainsi une crate qui déclare des réglages ne nomme que `t3dd_settings` | les six autres designs validés ; `core-L1`, `core-L4`, `core-L5` (`t3dd_journal`) ; `ecs-L1` ; `core-L0b` (clés `toml_edit`, `zmij`) | tests de résolution, de provenance, de profils et de limites ; `same_inputs_same_result` ; `resolves_on_synthetic_machines` ; `settings_task_allocates_nothing_in_steady_state` avec des pistes factices ; `mirror_track_simulation_settings_imposed` |
| L2 | `t3dd_settings_macros` : `Settings`, `SettingChoice`, réglages à clé, défauts dérivés, `machine`, `scope`, `simulation` (qui exige `scope = track`, DEC-136), diagnostics | `crates/t3dd_settings_macros/**`, manifeste compris ; et, par exception écrite (ligne L1), la seule ligne `t3dd_settings_macros` du manifeste de `t3dd_settings` et la ligne de réexportation de `crates/t3dd_settings/src/lib.rs` ; **DEC-226** : dans `tools/crates.tsv`, la seule ligne `t3dd_settings_macros` (texte ci-dessus), et `docs/architecture/crates.md` (régénéré), dans le commit qui crée la crate | L1 (interface publiée, DEC-082) ; `ecs-L2` (`t3dd_reflect_macros`) ; `core-L0` ; `core-L0b` (clés `syn`, `quote`, `proc-macro2`) | tests de compilation réussie et refusée (dont un défaut fixe sans `machine = none`, une source scène sans `scope = track`, un type à mutabilité intérieure) ; `default_exists_once` |
| L3 | fichiers : syntaxe par `toml_edit` (fichiers de l'auteur, derrière l'option `author-files`) et par notre lecteur JSON (fichier du joueur), sens par le lecteur de valeurs de la réflexion, écriture (notre écrivain JSON, flottants par `zmij`), édition qui garde la forme, fichier utilisateur, migration, ligne de commande (`--set`, `nom@piste`, `--fact`, `--settings-file` d'après l'extension), table du jeu livré (forme d'échange) | `crates/t3dd_settings/src/file/**`, `crates/t3dd_settings/tests/files_*` | L1 ; `ecs-L1` (lecteur de valeurs de `t3dd_reflect`) ; le banc préparatoire `prep-reglages-formats` est mesuré et ses règles appliquées (§12) ; réponses aux questions 7 et 8 : DEC-127 (§13) ; `commandes-L1` (troisième passe : le trait `StorageBackend`) | `parse_never_panics` (TOML et JSON), `reader_error_has_line_and_column`, `edit_keeps_comments_and_order`, `unknown_name_in_file_reported_with_line`, `user_file_migration_reports_kept_renamed_dropped`, `player_file_error_has_line_and_column`, `player_file_duplicate_key_refused`, `player_file_keeps_unapplied_entries`, `player_file_depth_within_schema`, `player_file_unknown_extension_refused`, `shipped_build_links_no_toml` |
| L4 | commandes `setting.*` (`scope = global`), `setting.machine.check`, `setting.get_fingerprint` et le code `setting.imposed_by_authority` (DEC-136), sujets, codes, schéma, test `settings_coverage`, marqué `#[ignore = "run by the settings-coverage step"]` (l'étape `settings-coverage` de `tools/check.sh` le lance par `dev.settings_coverage.check` ; il ne tourne pas une seconde fois avec l'étape `test`, `workspace.md` §15.16, D1), page de manuel générée `docs/manual/settings.md` | `crates/t3dd_settings/src/commands/**`, `crates/t3dd_settings/tests/commands_*`, `docs/manual/settings.md` | L1, L2 ; `commandes-L1`, `commandes-L2` (avec la phase « service ») | C-9 sur les déclarations présentes (celles de `t3dd_settings` et des crates déjà fusionnées ; C-9 sur `p1-simulation` est à L6) ; `schema_matches_validation` ; `system_cannot_send_setting_command`, `untyped_setting_command_from_system_refused` |
| L5 | **pas un lot de ce design : une demande au lot d'outillage LT de `core.md`** (`ee9006c` §14), seul propriétaire de `xtask/**` et de `tools/check.sh`, qui l'a inscrite : `dev.hardcoded.check` (contrôle des valeurs en dur, §3.15, déclarée avec la macro des commandes), et les étapes `hardcoded` et `settings-coverage` de `tools/check.sh` | aucun fichier : ce design n'écrit ni dans `xtask/**` ni dans `tools/check.sh` ; il fournit la spécification du contrôle (§3.15) et les échantillons positifs et négatifs à tester | L4 (pour `settings-coverage`) ; amendement validé de `workspace.md` | ceux que LT tient pour cette demande : l'étape `hardcoded` **bloquante** (DEC-108, question 5), dès son entrée (choix de l'architecte, conforme à l'option (a), confirmé par DEC-224, question 9 (a)) : un littéral refusé fait échouer `tools/check.sh` et la CI ; taux de fausses alertes publié sur le code de P1 ; échantillons positifs et négatifs testés ; les deux étapes présentes dans `tools/check.sh --help` et dans la CI |
| L6 | intégration sur l'exemple : les réglages de projet de `p1-simulation`, dont ceux que `frame-L7` demande (`frame.output.rate_hz` à 120, et les autres réglages du projet que nomme `frame.md`) ; le test d'intégration de bout en bout ; C-9 sur `p1-simulation`. Le branchement du registre dans la façade, le module et la frame n'est **pas** à ce lot : il est demandé aux lots qui possèdent ces fichiers (ci-dessous) | `examples/p1-simulation/settings/project.toml` (créé vide par `core-L7`, propriétaire de l'exemple, puis à ce lot seul) ; `examples/p1-simulation/settings/platforms/*.toml`, `examples/p1-simulation/scripts/reglages-demo.jsonl` (le script de démonstration, §12) et `examples/p1-simulation/tests/settings_integration.rs`, créés par ce lot, aucun autre lot n'y écrit ; aucun fichier de `t3dd_engine`, `t3dd_module` ni `t3dd_frame` | L1 à L4 ; `ecs-L8`, `core-L7`, `frame-L7` | C-9 sur `p1-simulation` ; dans `settings_integration.rs` : `declared_default_is_running_value`, `tracks_apply_version_concurrently`, `version_applied_at_recorded_tick_on_replay`, `render_slot_keeps_its_settings`, `no_work_when_nothing_changes` |
| L7 | banc `bench/reglages` (fiche, commande, résultats), par un agent de mesures ; dont le scénario « fichier du joueur » (poids de notre lecteur et de notre écrivain JSON dans un jeu livré, par rapport à `serde_json` seul, et leur vitesse sur 200 clés) | `bench/reglages/**` | L6 | budgets de §6 et §12 mesurés et publiés |

**Ce que la seconde passe ajoute à chaque lot** (aucun lot nouveau, aucun fichier partagé) :

| Lot | Contenu ajouté | Tests et bancs ajoutés au critère de fin ; dépendances nouvelles |
|-----|----------------|------------------------------------------------------------------|
| L1 | types `Rate` et `ColorSpace` ; forme facultative `Option<T>` (texte `{}` et `null`, schéma `anyOf`) ; portée `output` et ses adresses ; périphériques audio synthétiques dans la table des machines | `rate_setting_round_trips_exactly`, `color_space_setting_lists_its_values`, `optional_setting_round_trips_empty`, `optional_setting_empty_is_not_absent`, `output_scope_resolves_per_output`, `output_born_gets_resolution`, `output_common_entry_applies_to_every_stage`, `unknown_output_address_refused` ; `core-L1` déjà dépendance (types de `core.md`) |
| L2 | attribut `only_in` ; refus d'un réglage `debug.*` déclaré `simulation` | `development_settings_absent_from_production` (partie macro), `debug_setting_cannot_be_simulation` |
| L3 | partagé ou local, fichier utilisateur de développement par projet ; `file::merge3` et la table `[[merge_conflict]]` ; directive `#:schema` et écriture en TOML 1.0 | `dev_user_file_is_per_project_and_outside`, `settings_merge3_disjoint_keys_clean`, `settings_merge3_same_key_listed`, `settings_merge3_keeps_comments`, `author_file_written_is_toml_1_0` |
| L4 | `setting.file.merge`, `setting.schema.generate` ; réglages `setting.schema_directive`, `setting.dev_user_dir` ; marques `untrusted` | `schema_file_validates_all_shipped_files`, `export_marks_file_texts_untrusted`, `development_settings_absent_from_production` ; parité, couverture |
| L6 | les fichiers de réglages de `p1-simulation` portent la directive `#:schema` | `schema_file_validates_all_shipped_files` sur l'exemple |
| L7 | rien de plus dans `bench/reglages` | — |

**Ce que la troisième passe ajoute à chaque lot** (aucun lot nouveau, aucun fichier partagé) :

| Lot | Contenu ajouté | Tests ajoutés au critère de fin |
|-----|----------------|---------------------------------|
| L1 | portée `user` : profils, adresses `nom@user:<profil>`, fichier par profil, valeurs de départ écrites depuis les faits `platform.a11y.*` ; faits d'accessibilité, `host.caller_may_wait`, `memory.returns_to_system`, `device.class`, `memory.copy_saturation_threads` (présent et absent), `cpu.throttled` (vrai et faux) et `clock.resolution_ns` (une valeur fine et une valeur grossière, celle d'un navigateur) dans la table des machines synthétiques ; règle des faits dérivés et refus d'un cycle ; codes `not_per_user`, `unknown_user` | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts`, `unknown_user_address_refused`, `derived_fact_cycle_refused` |
| L2 | refus des sources `project`, `platform`, `scene` pour la famille `editor.*` ; refus de `scope = user` avec la source `scene` | `editor_settings_refuse_project_source` (compilation refusée) |
| L3 | fichiers de profil `users/<profil>.json` dans le dossier de l'utilisateur ; lecture et écriture de tous les fichiers par `StorageBackend` (DEC-215, T-WEB-5, les deux chemins) | `user_profile_file_round_trips`, `settings_round_trip_on_memory_storage` ; **dépend en plus de `commandes-L1`** pour le trait `StorageBackend` |
| L4 | commandes `setting.user.create`, `setting.user.list`, `setting.user.remove` ; réglage `setting.user.follow_platform` | parité, couverture ; `user_profile_follows_platform_when_asked` |

Banc préparatoire neuf : `prep-reglages-lecture` (T-REG-5), écrit, mesuré après la validation
(DEC-223) ; aucun lot ne l'attend : L1 code la copie publiée, le défaut du point R-M1 du §13. Demandes aux lots des
autres designs : `core-L7` lit le fait `os.user_config_dir` (déjà) et range `.t3dd/` dans le
`.gitignore` de `project.create` (`core.md`, DEC-145) ; `commandes-L6` appelle `file::merge3` depuis
le pilote `t3dd merge-driver`.

L2 peut démarrer pendant la relecture de L1 (DEC-082) ; L3 et L4 en parallèle après L1 et
L2. Les réglages des autres designs se déclarent dans leurs propres lots, avec ce
mécanisme, une fois L1 et L2 fusionnés.

**Ce que ce design demande aux lots qui possèdent la façade, le module et la frame** (le
branchement du registre ; ce n'était pas à L6, qui ne possède aucun de leurs fichiers). Chacun
l'écrit dans son propre code, avec l'interface publiée de `t3dd_settings` (L1) :

| Lot | Ce qui lui est demandé | Où ce design le décrit |
|-----|------------------------|------------------------|
| `core-L7` (façade, `t3dd_engine`) | lecture des faits du socle et de la topologie, dont les quatre dossiers de l'utilisateur ; ligne de commande (`--set`, `--settings-file`, `--fact`) ; ensembles `EngineCoreSettings` et `CommandCoreSettings`, valeurs passées à la construction (`CommandSettingsValues` pour `t3dd_command`), puis `Registry::apply_settings` depuis `settings_changed` ; lecture des fichiers et gel avant les services du socle ; registre passé au conducteur ; profil de lancement | §3.3, §3.6, §3.11, §3.12, §13 (attendu de `core.md`, points 1, 2, 4, 6, 7) |
| `core-L6` (`t3dd_module`) | `settings_changed` des modules au nœud S3, seulement pour les ensembles changés, et au `start` avec tous les champs marqués ; copies publiées insérées au `start` d'un module et retirées à son `stop` ; annuaire des modules pour `command.module_absent` | §3.10, §13 (attendu de `core.md`, points 3, 5, 9) |
| `frame-L1` (temps et pistes) | entrée « version v » dans la file datée de chaque piste, datée au premier pas non commencé, forcée au pas relevé au rejeu ; les calculs purs des défauts `auto` (la déclaration de `frame.sim.rate_hz` en `reload(resource("track_clock"))` et des enveloppes `auto` revient à `frame-L6`, `frame.md` amendement 4 point 7) | §3.10, §13 (attendu de `frame.md`, points 1, 4) |
| `frame-L3` (graphe du pas et service) | nœud S1 « registre des réglages » (la tâche de réglages) et nœud S3 du lot de service ; `track_born(track, scene)` et `track_removed(track)` au nœud S2, copies publiées insérées avant le pas 0 ; application de la version à l'étape 1c de la frontière | §3.9, §3.10, §13 (attendu de `frame.md`, points 1, 2, 6) |
| `frame-L4` (publication) | copie, à l'extraction, des ensembles lus par la préparation du rendu dont la marque de version a avancé | §3.9, §13 (attendu de `frame.md`, point 3) |
| `frame-L6` (commandes et réglages de la frame) | pas de commande `frame.set_fixed_step` qui doublerait `setting.set` | §13 (attendu de `frame.md`, point 5) |

Ce qui est demandé à `frame-L7` en retour : rien d'écrit dans `settings/project.toml` ; son test
de rejeu passe ses valeurs par la source session, et L6 les écrit au projet.

## 15. Amendements

Amendement 1 (2026-11-19, DEC-226, validé avec la décision) : le lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` et régénère la carte (§14 : L2).

**Amendement 2 (2026-11-19, validé par DEC-227)**, relevé par le lot `core-L0b`
en écrivant `[workspace.dependencies]` : le §3.11 disait `winnow` « épinglée dans
`[workspace.dependencies]` ». Aucune crate du moteur ne nomme `winnow` ; une clé qu'aucune crate
ne prend serait refusée par le contrôle des entrées citées (`workspace.md` §15.2). `winnow` est
donc **tenue par `Cargo.lock`** : une seule version dans l'arbre, celle que tire `toml_parser`
1.1.5, elle-même épinglée (`=1.1.5`) avec `toml_writer` (`=1.2.0`) sur les versions que tire
`toml_edit`. Le contrat commun avec `scene.md` ne change pas de sens : même analyseur de base, mêmes
versions, montées ensemble (§3.11, point 4 des accords). La clé `syn` du workspace garde le jeu
d'options d'`ecs.md` ; `visit`, que demande `dev.hardcoded.check` (§10), s'ajoute à la reprise de
la clé par la crate qui parcourt un arbre de syntaxe (`workspace.md`, amendement 2).

**Amendement 3 (2026-11-23, validé par DEC-233)** : ce que le lot `reglages-L1` a précisé. Le statut et
le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `KeyedSetting<T>` et les petits vecteurs de `t3dd_math` (variante `Vector`) sont écrits par L1, comme le dit la liste des types admis : `SettingSetValue` gagne `read_keyed` et `write_keyed` (le champ et la clé) ; `t3dd_math` entre aux dépendances de `t3dd_settings` | §3.1, §3.9, §4, §10 |
| 2 | choix des profils : le sélecteur d'un groupe est un `NameId` (`SettingValue::Name`), pour qu'une bascule n'alloue rien ; les sélecteurs sont de portée `global` (refus au gel sinon) ; un profil libre a un sélecteur booléen déclaré dans le code (`Selects::Free(nom)`), le registre n'en fabrique pas depuis les fichiers ; dans une même source, un profil libre passe devant le profil du groupe ; le contrôle d'existence du profil choisi vaut pour une commande, et `setting.profile.check` (L4) le signale pour un fichier | §3.5 |
| 3 | `SettingSetValue` hérite de `Reflect` et ajoute `swap` et `clone_set` (`as_any` retiré) ; le trait `SettingType` (liste fermée des types admis, pour la dérivation de L2) et `SetCheck` entrent au §4 ; `DefaultRule::Fixed` et `ByHost` ne portent pas de valeur : le défaut vient du `Default` de l'ensemble | §4 |
| 4 | signatures : `track_born(track, name: Option<NameKey>, scene)` (pour l'adresse `nom@piste`) ; `ImposedValues` porte la piste qui fait foi ; `output_born`, `output_removed`, `user_born`, `user_create`, `user_removed`, `Reloaded { target, module, track }` ; `SettingsEntry::SwapSource(Box<PreparedSource>)` ; les entrées d'un fichier lu sont nommées par `SettingKey` (`DeclIndex`, `ParsedSettingsFile::push_value`) | §4 |
| 5 | un cycle entre deux défauts dérivés de réglages, sans fait dérivé, a son propre code : `setting.default_cycle` | §9 |
| 6 | une liste publiée se déplace vers le monde sans conversion ni allocation à l'étape 1c (même forme que le champ `SettingList<T>`) : `settings_task_allocates_nothing_in_steady_state` couvre une liste changée | §3.9 |
| 7 | `only_in` : un réglage `development` ou `test` est retiré quand l'hôte est `ShippedGame` | §3.2 |
| 8 | les réglages `setting.*` du registre sont déclarés à la main dans `own.rs` (L1), avec leurs défauts ; ils passent à la dérivation quand `ecs-L2` est fusionné. Les réglages `setting.user.follow_platform`, `queue_capacity`, `strict_files`, `user_file`, `dev_user_dir`, `user_save_delay_ms`, `unreadable_user_file_suffix`, `list_page_size`, `schema_directive` et `facts_override` sont déclarés par les lots qui les lisent | §9, §14 |
| 9 | `t3dd_settings` porte `web-target = true` (`workspace.md` §15.18) | §10 |
| 10 | précisions de L1 : le nom déclaré d'un réglage à clé porte un segment `*` que chaque clé remplace (`journal.level.*` → `journal.level.render`) ; `SettingsBuilder::declare_keys(nom, &[NameKey])` déclare une liste de clés, et une liste inconnue est refusée au gel (`SettingsError::UnknownKeySet`) ; `SettingsError::Cycle` devient `FactCycle` et `DefaultCycle` ; `SettingList<T>` garde ses éléments sous la forme d'une version (`Box<[SettingValue]>`), échangée sans conversion ; `TrackDelta::value_of_key` | §4, §9 |

**Amendement 4 (2026-11-23, validé par DEC-233)** : ce que la relecture de `reglages-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | une sortie et un profil de joueur ne reçoivent une copie que des ensembles qui ont des champs de leur portée ; ils n'ont rien à lire ailleurs, et chaque publication leur parvient | §3.9, §6 |
| 2 | un réglage se marque toujours dans le contexte de sa portée, quelle que soit la couche qui l'a changé ; un fichier de profil de joueur ou de scène qui pose un réglage d'une autre portée est refusé à la lecture | §3.4, §3.9 |
| 3 | ordre du gel : fichiers, résolution des seuls réglages de `setting.*` (`own_set()`), ligne de commande, résolution, `reshape`, résolution ; les sélecteurs de profils sont résolus avant les réglages de leurs profils | §3.6 |
| 4 | un essai à blanc ne prend pas de numéro de version | §4 |
| 5 | les machines synthétiques de la table (§3.6) couvrent aussi x86-64, des lignes de cache de 64 octets et des pages de 4 Kio (Windows, Linux, console, navigateur), pour prouver qu'aucun défaut ne suppose les valeurs d'une machine (DEC-148) | §3.6, §12 |

**Amendement 5 (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 1 de `reglages-L1` ont précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un profil de joueur créé deux fois est refusé avec `setting.user_exists` (`SettingsError::UserProfileExists`), distinct de `setting.profile_exists` (deux profils de réglages du même nom) ; `user_create` rend un `Result` | §4, §9 |
| 2 | la tâche de réglages ne libère rien, réponses comprises : les valeurs d'avant et d'après qu'`apply_write` rend vivent dans un tampon de réponses réutilisé, et ce qu'il remplace part dans `released_values` ; écrit par `reglages-L1` | §6 |
| 3 | un fichier dont seules les lignes ont bougé (`PreparedSource::moved`) recompile les profils et les limites pour leurs origines, sans `reshape` ni nouvelle résolution | §3.4 |
| 4 | à la lecture de la ligne de commande, seuls le type, la largeur et les bornes sont contrôlés ; le profil choisi, les limites de l'appareil et le contrôle de l'ensemble le sont à la fin du gel, comme pour une commande | §3.6 |
| 5 | entrent au §4 : `WriteOutcome::dry_run`, le champ `suggested` de `SettingsError::CommandLine`, `KnownFact::names_machine` ; le gel émet une note `setting.clamped` pour chaque valeur ramenée à une limite | §4, §9 |

**Amendement 6 (2026-11-23, validé par DEC-233)** : la tâche de réglages ne libère rien sur aucun chemin (§6).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `VersionOut` porte aussi `released_replies`, `released_notes`, `released_prepared`, `released_facts`, `released_fact_values`, et `free_released()` les vide hors de l'image ; `SettingType` gagne `take_value` et `into_value` ; `FactSet::replace` | §4, §6 |
| 2 | les profils se compilent hors de l'image, dans la tâche qui lit les fichiers, à côté de `prepare_source` : un fichier de profils ou de plateforme qui change de forme (ou dont les lignes bougent) donne un recueil compilé que la tâche de réglages échange contre l'ancien, rendu dans une liste à libérer ; `reshape` n'alloue ni ne libère plus rien dans la tâche ; écrit par `reglages-L1` | §3.4, §6 |
| 3 | entrent au §4 : `ProfileCompiler` (créé par `SettingsRegistry::profile_compiler()` une fois le registre gelé ; il garde sa copie de ce que la compilation lit), `CompiledShape` (seul `notes()` public), `PreparedSource::shape`, `released_shapes` ; la façade passe chaque fichier de forme par le compilateur, dans l'ordre où le registre les reçoit. La tâche de réglages ne compile jamais : une forme reçue sans compilation applique ses valeurs, garde profils et rangs, et la réponse porte `setting.shape_not_compiled` (§9) | §4, §9 |
| 4 | `ProfileCompiler::compile(&mut self, prepared, own: &RegistrySettings)` : la façade lui donne à chaque compilation les réglages `setting.*` courants (profondeur, plafonds), qui ne sont que des nombres ; le compilateur ne garde pas de copie qui vieillit | §4 |

**Amendement 7 (2026-11-23, validé par DEC-233)** : ce que les corrections du tour 2 de `reglages-L1` ont précisé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4 : `SettingsRegistry::registry_settings()`, `Refusal::AddressInvalid` ; au §9 : le code `setting.address_invalid` (un bon nom avec une adresse mal écrite) | §4, §9 |
| 2 | une règle qui lit une famille (`x.*`) dont son réglage fait partie n'est pas reliée à elle-même (une lecture exacte de soi reste un cycle) ; une famille se lit toujours aussi comme des faits | §3.6 |
| 3 | un espace couleur seul ou facultatif se vérifie par écrire-relire ; une liste d'espaces couleur échange sa boîte, comme toute liste | §6 |

**Amendement 8 (2026-11-23, validé par DEC-233)** : ce que la relecture de `reglages-L1` (tour 3) a trouvé.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un espace couleur nommé (`named:<clé>`) se garde dans `SettingValue` comme une clé de nom tassée (`SettingValue::Key(PackedKey)` : longueur puis lettres en base 37, 22 octets, pour que la valeur reste à 24 octets ; `PackedKey::pack` / `unpack` depuis et vers la `NameKey` de `t3dd_base`, sans tas), pas comme un texte ; un texte est refusé comme espace couleur : écrire, vider ou échanger un espace couleur, seul, facultatif ou en liste, n'alloue ni ne libère jamais ; le texte n'est fabriqué qu'à la lecture par une commande, hors de l'image | §3.9, §4, §6 |
| 2 | `FactSet::replace_owned(Box<str>, valeur)` garde le nom reçu pour un fait nouveau ; pour un fait connu, l'ancienne valeur et le nom en trop partent dans les listes à libérer | §3.7 |
| 3 | une adresse mal écrite d'un réglage dont le module est absent répond `ModuleAbsent` | §3.10 |

**Amendement 9 (2026-11-23, validé par DEC-233)** : ce que la conformité de `reglages-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | entrent au §4, publics parce que la façade de commandes, l'image, la scène ou les tests d'intégration s'en servent : `Address`, `AddressInvalid`, `TrackName`, `UserProfileId` ; `KeyedSetting`, `SettingList` ; `CombinationError`, `DefaultContext`, `DefaultOrigin`, `DefaultRule`, `Deprecation`, `FieldBits`, `FieldIndex`, `GroupName`, `MachineRule`, `OnlyIn`, `ReloadTarget`, `Scope`, `Selects`, `SetCheck`, `SettingSetValue`, `Source`, `SourceSet`, `TakesEffect`, `Writer` ; `CpuLevel`, `DEVICE_CLASSES`, `FactValue`, `FactView`, `KNOWN_FACTS`, `KnownFact`, `Means`, `PRESSURE_LEVELS`, `THERMAL_STATES` ; `DeclIndex`, `Lookup`, `SettingKey`, `Suggestions` ; `ProfileLimitPolicy`, `REGISTRY_SET`, `RegistrySettings` ; `ScalarKind`, `SettingKind`, `Shape` ; `PublishTarget`, `PublishedCopies`, `TrackDelta::set_rank` ; `Candidate`, `Cause`, `ClearOutcome`, `ClearRequest`, `ClearWhat`, `FactsOutcome`, `Note`, `Position`, `Provenance`, `ProvenanceRow`, `ReadRequest`, `Refusal`, `Reloaded`, `ReplyOutcome`, `SettingChanged`, `SettingTarget`, `SwapOutcome`, `VersionOut`, `WriteOutcome`, `WriteRequest`, `WriteStatus` ; `CommandLineSetting`, `CompiledShape`, `FreezeReport`, `ImposedValues`, `ProfileCompiler`, `SettingsError` ; `ConditionTest`, `EntryValue`, `FileCondition`, `FileEntry`, `FileError`, `FileLayer`, `FileLimit`, `FileOrigin`, `FilePosition`, `KeptEntry`, `ParsedSettingsFile`, `ProfileDef`, `SourceEntry`, `SourceSnapshot`, `ValueOrigin`, `prepare_source` ; `SyntheticMachine`, `synthetic_machines` ; `KindMismatch`, `SettingType`, `choice_value`, `SettingValue::Empty`, `SettingValue::Rate` ; le module `codes`. Le reste est privé à la crate (`FactSet::replace` et `replace_owned` compris) | §4 |
| 2 | `track_born(&mut self, track, name: Option<NameKey>, scene: Option<PreparedSource>) -> PublishedCopies` (les copies rangées par rang de l'ensemble) ; `add_command_line(&mut self, arguments: &[CommandLineSetting])` | §4 |
| 3 | aucun hachage de nom sur le chemin d'une écriture : le rang d'un ensemble se trouve par l'adresse de sa déclaration statique, triée au gel ; une seule résolution par écriture ; l'étape 1c applique les copies par rang, sans recherche | §3.9, §6 |
| 4 | la longueur maximale d'un nom est `t3dd_base::NAME_MAX_BYTES` (64), commune à toutes les crates (`core.md` amendement 22) | §3.10 |

**Amendement 10 (2026-11-23, validé par DEC-233)** : ce que le second passage de conformité de `reglages-L1` a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | `PublishedCopies::into_sets -> Vec<Option<Box<dyn SettingSetValue>>>`, indexé par le rang de l'ensemble (celui que rend `TrackDelta::set_rank`) : le monde applique l'étape 1c par rang, sans recherche ; une déclaration que le registre n'a pas reçue n'a pas de rang (aucun repli par nom) | §3.9, §4 |
| 2 | `current(...) -> Option<&dyn SettingSetValue>` et `simulation_fingerprint(...) -> Option<ContentHash>` (rien pour une piste inconnue) ; `pub use t3dd_base::{TickIndex, TrackId}` | §4 |
| 3 | entrent au §4 les méthodes publiques que la façade, l'image, la scène ou les tests emploient : `SettingsRegistry::{decl_index, len, is_empty, name, effective, running, position, facts, next_fact_due, changed_sets, set_module_on, simulation_values, provenance}` ; `SettingsBuilder::{declare_derived_fact, decl_index}` ; `ImposedValues::{new, push, authority, iter, len, is_empty}` ; `TrackDelta::{target, version, at, len, is_empty, set_count, set_rank, apply_set}` ; `SettingsVersion::{number, deltas, take_delta, drain}` ; `PublishedCopies::{sets, get, changed, clear_changed}` ; `SettingsBatch::{new, push, give_back, give_back_version, is_empty}` ; `VersionOut::new` ; `Position::source`, `Refusal::code`, `SettingsError::code` ; `ParsedSettingsFile::{new, push_value}`, `SourceSnapshot::get`, `PreparedSource::empty` ; `DeclIndex::{len, is_empty, lookup, location, decl, module, name, key_slot, suggest}`, `SettingKey::index`, `Suggestions::{iter, is_empty}` ; `FactSet::{new, set, with, get, iter, len, is_empty}`, `FactValue::{is_present, as_number}`, `Means::gives_back`, `FactView::{of_facts, fact, unsigned, float, boolean, text, levels, setting}` ; `SettingValue::{is_scalar, as_signed, as_unsigned, as_float, as_bool, as_text, compare_number}` ; `FieldIndex::index`, `FieldBits::{for_fields, all, mark, contains, is_clear, clear, iter}` ; `SourceSet::{of, contains, has_writable_source}`, `Source::as_str`, `Scope::as_str`, `ReloadTarget::lateness`, `DefaultRule::is_derived`, `SettingSetDecl::group_of`, `SettingRef::decl` ; `SettingList<T>::{new, len, is_empty, values, of, get, iter}`, `KeyedSetting<T>::{new, get, as_slice, default_value, read, write}` | §4 |
| 4 | `SettingsRegistry::schema` (§4) reste à écrire : par le lot qui écrit le schéma des fichiers de réglages | §4 |

**Amendement 11 (2026-11-23, validé par DEC-233)** : ce que le lot L2 (macros) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | L2 possède aussi, dans `t3dd_settings`, `src/derive_refusals.rs` (compilations refusées, en doctests), `tests/derive_settings.rs` (dérivation réelle : gel, résolution, écriture, publication, zéro allocation), la ligne `#[cfg(doctest)] mod derive_refusals;` de `lib.rs` et `t3dd_settings_macros` dans `public-deps` du manifeste (les tests ne peuvent vivre que là : le graphe refuse un cycle) | §14 |
| 2 | pas de structure imbriquée dérivée : un ensemble a un domaine de plusieurs segments (`domain = "shadow.cascade"`), et un second ensemble remplace la structure imbriquée du §3.3 | §3.3 |
| 3 | le `Default` d'un champ à défaut dérivé tient la valeur de la règle sur une machine sans faits ; si la règle rend une valeur d'un autre genre, le `Default` du type du champ (le type doit l'avoir) | §3.6 |
| 4 | `by_host` : « livré » = `HostProfile::ShippedGame` ; développement et sans affichage prennent la valeur de développement ; le `Default` simple est celui de l'hôte de développement ; une crate qui emploie `by_host` dépend de `t3dd_base` | §3.6 |
| 5 | un `Rate` n'a pas de `range` vérifié à la compilation (pas d'intervalle rationnel dans la réflexion) mais exige son `unit` ; un vecteur des maths exige `range` et `unit` | §3.3 |
| 6 | la longueur d'un nom (`t3dd_base::NAME_MAX_BYTES`) se vérifie à l'ajout de l'ensemble au registre ; la macro vérifie la grammaire par `t3dd_reflect::derive_support::is_name_segment` | §3.3 |
| 7 | syntaxe de la macro, chaque attribut à un champ de `SettingDecl` : `selects = group("…")` ou `free("…")`, `rebuilds = [...]`, `renamed_from = [...]`, `deprecated(replaced_by = "…", removed_in = "…")`, `resource("nom")` pour la cible de rechargement, `domain.field.*` pour un réglage par clé ; un ensemble dit son `domain`, un `group` sur l'ensemble ou sur chaque champ ; `writer`, `sources`, `origin` et une description sont exigés pour chaque réglage | §3.3, §4 |
| 8 | le passage de `own.rs` à la dérivation (amendement 3 point 8) demandera `extern crate self as t3dd_settings;` | §14 |
| 9 | un ancien nom (`renamed_from`) d'un réglage par clé a la forme `domaine.ancien.*` ; la macro refuse à la compilation un ancien nom par clé sans `.*` final (sans lui, toutes les clés recevraient le même ancien nom et le gel refuserait l'ensemble pour un doublon). Le remplaçant d'un `deprecated` n'a pas cette exigence : un réglage par clé peut être remplacé par un réglage simple | §3.3, §4 |
| 10 | un nom qui n'a qu'un segment (groupe, jeu de clés, `rebuilds`, `selects`, ressource rechargée) se vérifie en entier par `is_name_segment` : un point y est refusé | §3.3 |

**Amendement 12 (2026-11-23, validé par DEC-233)** : ce que la conformité du lot L2 (macros) a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | un réglage par clé (`KeyedSetting<T>`) tient **une valeur scalaire par clé** : ni texte, ni `Option`, ni liste, ni autre conteneur ; la macro le refuse à la compilation. Raison : l'écriture d'une clé après le gel n'alloue rien (§3.3, zéro allocation), ce qu'un texte ou un conteneur par clé ne tiendrait pas. Un besoin de texte par clé passe par un ensemble par domaine | §3.3 |

**Amendement 13 (2026-11-24, validé par DEC-233)** : ce que l'écriture de L3 (fichiers) a précisé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | L3 ajoute au manifeste de `t3dd_settings` `t3dd_command` (dans `public-deps` : les fichiers passent par `StorageBackend` et `persist`), `toml_edit` (optionnel, option `author-files`, par défaut) et `zmij` (DEC-234) | §10, §14 |
| 2 | signatures du §4 précisées : les lecteurs reçoivent les réglages du registre (noms proches d'un nom inconnu) ; `parse_player_file` rend aussi ce qui n'a pas été appliqué ; `write_player_file` et `edit_settings_file` reçoivent l'index des noms ; entrent `FileEdit`, l'erreur des fichiers et les fonctions de création, fusion, migration et stockage | §4 |
| 3 | une entrée `[[merge_conflict]]` d'un fichier de réglages porte aussi `section` (le même réglage peut être en conflit dans `[values]` et dans un profil) | §3.11 |
| 4 | les réglages que lisent les fichiers (`setting.user_file`, `setting.dev_user_dir`, `setting.unreadable_user_file_suffix`, `setting.schema_directive`, `setting.strict_files`) arrivent en paramètres ; ils sont déclarés par L4 avec les autres `setting.*` | §9, §14 |
| 5 | sur la ligne de commande, une valeur est lue comme du JSON si elle en est (`4`, `true`, `"4"`), comme un texte sinon (`fast`, `24000/1001`) ; dans un fichier existant, une clé nouvelle s'ajoute en fin de section (un diff d'une ligne), seul un fichier neuf est trié | §3.11 |
| 6 | `shipped_build_links_no_toml` se vérifie par l'étape de `tools/check.sh` qui construit `t3dd_settings` sans ses options par défaut, ajoutée par le prochain lot d'outillage (`core-LT`) avec l'étape « sans engine » de la scène | §12, §14 |


**Amendement 14 (2026-11-24, validé par DEC-233)** : ce que le tour 1 de la relecture de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | fusion à trois voies (`setting.file.merge`, `t3dd merge-driver`) : une table retirée par les leurs n'est retirée que si tout son contenu (entrées et sous-tables) est inchangé chez nous ; les valeurs se comparent sous une forme canonique et se recopient telles quelles (une liste de tables reste une liste de tables) ; un fichier d'un format plus récent n'est jamais réécrit (les trois textes passent par le contrôle d'édition) ; un conflit présent dans la base et réglé par les leurs disparaît ; un seul conflit par couple (section, nom) | §3.11 |
| 2 | une clé de bornes autre que `min` et `max` est refusée (`setting.file_invalid`), comme une borne `auto` dans une limite | §3.11 |
| 3 | toute édition d'un réglage règle ses conflits, où qu'ils soient (`[values]`, `[select]`, profils, `[limits]`, `[match]`, et `setting.project.clear`) | §3.11 |
| 4 | une copie mise de côté n'écrase jamais une copie déjà mise de côté (un compteur s'ajoute au nom) | §3.11 |
| 5 | la migration verse dans son rapport les entrées d'un objet de premier niveau écrit deux fois, ajoute `format` quand il manque, et renomme aussi les tables de profil d'un sélecteur renommé | §3.12 |
| 6 | un sélecteur écrit dans `[values]`, ou un réglage ordinaire dans `[select]`, d'un fichier d'auteur est refusé avec un message | §3.11 |
| 7 | `inf`, `-inf` et `nan` s'écrivent à la main dans un fichier d'auteur (jamais par une fonction qui ne les définit pas) | §3.11 |
| 8 | la profondeur maximale des valeurs déclarées est calculée une fois, au gel, et rangée dans l'index des déclarations ; L3 touche pour cela le fichier de L1 qui le tient (exception) | §3.11, §14 |
| 9 | le fichier du joueur : la profondeur et la taille d'un fichier sont bornées par des limites données en paramètres (`FileLimits`, défauts écrits par L3, réglages `setting.file_max_depth` et `setting.file_max_bytes` déclarés par L4), jamais par la profondeur du schéma appliquée au fichier entier ; la profondeur de chaque valeur reste vérifiée par la réflexion ; un nombre hors des limites (64 bits, plage des flottants) refuse son entrée seule, gardée telle quelle ; une clé écrite deux fois, ou un second objet `values`/`select`, est gardée telle quelle et signalée ; un champ optionnel vide n'est pas écrit (clé absente = vide), un vide dans une liste est refusé ; une marque d'ordre des octets en tête est retirée avant la lecture (positions justes) ; un fait entier au-delà de ±2⁵³ est refusé | §3.11, §3.13 |
| 10 | une valeur lue d'un fichier ou de la ligne de commande part des défauts de l'hôte réel, jamais de ceux d'un autre hôte ni de la lecture précédente | §3.11 |
| 11 | `schema_directive` reçoit le chemin du schéma en paramètre (`setting.schema.generate {path?}`) | §3.11 |
| 12 | un refus `SOURCE_NOT_ALLOWED` ou `BUILD_TIME` dit pourquoi et de quelles sources le réglage peut venir | §3.11 |
| 13 | ce que les corrections ont précisé : `FileLimits` a pour défauts 128 niveaux et 16 Mio (réglages déclarés par L4) ; `parse_player_file` et `migrate_player_file` prennent un `&FileLimits` ; `schema_directive(file, schema)` prend le chemin du schéma ; `merge_conflicts` rend `Vec<MergeConflict>` (`MergeConflictEntry` disparaît) ; `DeclIndex::host()` et `DeclIndex::max_value_depth()` sont publics ; un réglage refusé à la fois par sa source et parce que le build le fixe reçoit `BUILD_TIME` ; l'exception du point 8 couvre aussi une ligne de `registry/build.rs` (l'index connaît l'hôte réel) | §3.11, §4, §14 |
| 14 | ce que le tour 2 a précisé : à la fusion, une section se lit pareil en-tête ou en ligne, et une entrée sous une section est une seule valeur (un côté qui change `min` et l'autre `max` d'une même borne fait un conflit) ; l'écriture suit la forme de notre section ; `read_settings_text(storage, path, limits)` refuse un fichier trop gros avant l'empreinte et l'UTF-8 ; `MigrationReport::left_unrenamed` dit les tables qu'une collision de noms a laissées sous l'ancien nom ; une marque d'ordre des octets en tête d'un `--set` est refusée ; une lecture bornée (`max_bytes + 1` octets, ou la taille lue avant) reste à donner au stockage de `t3dd_command`, demandée à L4 | §3.11, §3.12, §4 |
**Amendement 15 (2026-11-24, validé par DEC-233)** : ce que la conformité de L3 a trouvé. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (DEC-080) la position d'une entrée (ligne, colonne) se calcule par un curseur qui reprend le compte là où il s'est arrêté : la lecture d'un fichier reste linéaire, même écrit sur une seule ligne | §3.11 |
| 2 | le lecteur des fichiers d'auteur refuse une source interdite comme celui du joueur (`source_refusal`, avec le motif `BUILD_TIME` avant `SOURCE_NOT_ALLOWED`), avant le registre | §3.11 |
| 3 | la surface publique de `t3dd_settings::file` entre au §4, telle que L3 l'écrit : `read_command_line`, `CommandLineRead`, `ArgumentError`, `SettingsFileArgument`, `SettingsFileFormat`, `settings_file_format`, `UserFilePlace`, `SettingsText`, `PLAYER_FILE_NAME`, `USER_PROFILES_FOLDER`, `origin_of`, `check_unchanged`, `set_aside_unreadable`, `FORMAT`, `FileSection`, `new_settings_file`, `MergeOutcome`, `RenamedEntry`, `DroppedEntry`, `KeptPlayerEntry`, `KeptReason`, `PlayerSection` ; `lib.rs` (fichier de L1) gagne `pub mod file`, exception écrite | §4, §14 |
| 4 | le fichier du joueur écrit toujours son objet `meta` : la version du format, et la version du jeu reçue en paramètre de `write_player_file` (un `meta` lu d'un fichier plus ancien est mis à jour, ses autres champs gardés) | §3.11 |
| 5 | un `--set` dont la valeur commence par une marque d'ordre des octets est refusé, quel que soit le genre du réglage | §3.11 |
| 6 | un fait entier, lu de `--fact` comme de `[match]`, va de −2⁵³ à 2⁵³ (négatifs compris, des deux côtés) : au-delà, refusé ; il se compare sans perte | §3.11 |
| 7 | le fichier du joueur n'écrit jamais un flottant non fini : `write_player_file` le refuse | §3.11 |
| 8 | un `values` ou un `select` qui n'est pas un objet est signalé et gardé tel quel (`kept`) ; une entrée gardée sans clé n'est pas réécrite quand la source tient une valeur de même nom ; un fichier d'auteur plus récent mal lu reçoit `setting.file_version_too_new` (`newer_format_in`), et la marque d'ordre des octets ne décale pas les colonnes de la ligne 1 | §3.11 |
| 9 | codes : un argument de ligne de commande mal formé reçoit `setting.argument_invalid` (neuf, dans la table des codes) ; un réglage d'un module absent reçoit `command.module_absent`, comme au registre | §3.11, §9 |
| 10 | la marque et le suffixe d'une copie mise de côté refusent `/` comme `:` ; le message d'une clé trop longue se forme depuis `NAME_KEY_MAX_BYTES` | §3.11 |
| 11 | à la fusion à trois voies, une section retirée par nous où les leurs ont ajouté une entrée fait un conflit (symétrique de la règle des leurs), jamais un retour silencieux de leur seule entrée | §3.11 |
| 12 | ce que les corrections ont précisé : `meta` porte `format_version` (entier) et `game_version`, puis les autres membres du `meta` lu, gardés tels quels (`KeptEntries::meta()` rend ces membres ; un `meta` qui n'est pas un objet est gardé comme `values`) ; `write_player_file(index, source, kept, game_version, out)` ; une entrée gardée n'est sautée à l'écriture que pour « nom inconnu » et « module absent » quand la source tient ce nom, une clé écrite deux fois reste réécrite (rien ne se perd sans le dire) ; `migrate_settings_file` (appelée par `setting.file.migrate`, L4) entre aussi au §4 | §3.11, §4 |

**Amendement 16 (2026-11-24, validé par DEC-233)** : comment une commande `setting.*` atteint le registre. L'implémenteur de L4 s'est arrêté avant le code : le design ne le disait pas, et `t3dd_command` (lots `commandes-L1`, `L2`) ne prêtait un état qu'aux commandes globales `control`, `destroy` et `external`. L'agent qui conduit a retenu sa proposition A et un découpage de L4 (DEC-233) ; l'architecte l'a vérifiée dans le code et corrigée là où elle était fausse ou plus lente (points 2, 6, 8, 9, 11). Accordé avec `commandes.md` amendement 25. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Deux objets dans `t3dd_settings::commands`** (`lib.rs`, fichier de L1, passe de `mod commands` à `pub mod commands` : exception écrite pour L4a). **`SettingsService`**, l'état prêté : il possède le registre, le lot des entrées qui ne viennent d'aucune commande, la sortie (`VersionOut`), le compilateur des profils (`ProfileCompiler`), les profils de joueur à écrire et une source d'appel locale (point 9). La façade le crée au gel ; le conducteur le tient entre deux lots ; le lot de service de la piste principale le prête à S1 et à S2 comme une ressource de ce qu'il prête (`GlobalInput::lent` ; une commande l'atteint par `with_module_state::<SettingsService>`). **`SettingsCatalog`**, le catalogue figé : une copie de l'index des noms (`DeclIndex`, déjà `Clone`) et le schéma (`SchemaBytes` : formes `index` et `full`, empreinte). Il est fait une fois, au gel, par `SettingsCatalog::freeze(&SettingsRegistry)`, sur le fil de la façade, puis publié avec le registre de commandes (`RegistryBuilder::publish`, `commandes.md` amendement 25). Une commande `immediate`, un plan, un travail de fond ou une pose le lisent par `t3dd_command::published::<SettingsCatalog>(ctx.registry())`. Le catalogue ne tient **aucune valeur vivante** : ce qui change après le gel se lit à S2. Ni `Arc` ni `Rc` : le service est possédé et déplacé, le catalogue appartient au registre de commandes | §3.1, §3.10, §4 |
| 2 | **Une passe de réglages par lot de service, une version au plus.** La proposition faisait poser chaque commande par `apply_batch` : une version par commande, donc pour un agent qui écrit 300 réglages dans un lot, 300 versions et 300 tampons par piste, chacun réservé à `setting.delta_capacity` champs et alloué dans la tâche. Le registre gagne `open_pass`, `apply_entry` et `close_pass` ; `apply_batch` devient `open_pass`, ses entrées, puis `close_pass` (même code, même comportement). La passe s'ouvre au premier usage du lot (S1, ou la première commande de réglages à S2). Chaque entrée y est validée, posée, résolue, et **répond tout de suite**. La passe se ferme à la fin de S2 : une seule version, faite des champs changés de toute la passe. Le numéro qu'une écriture annonce est celui de la passe : réservé à son premier changement, gardé même si la passe finit sans changement (un numéro sauté, jamais un numéro donné deux fois). Une piste née pendant la passe (S2) reçoit ses copies de l'état du moment ; la version ne lui porte que ce qui change après sa naissance. Budgets inchangés ; le zéro allocation d'une écriture scalaire vaut pour la passe | §3.10, §4, §6, §12 |
| 3 | **Qui dépose la version** : le code du lot de service (`frame-L3`), une fois par lot, après S2. `SettingsService::close_pass(&Registry)` rend la version et émet `setting.changed` aux abonnés ; `frame-L3` remet le tampon de chaque piste dans sa file datée (`frame-L1`), au premier pas qu'elle n'a pas commencé, et appelle `SettingsFanout::deposited` ; S3 lit les ensembles changés de la passe (`take_changed_sets`, `core-L6`) ; S5 libère ce que la passe a rendu (`free_released`, hors du pas). **S1 ne dépose plus rien.** La ligne S1 de `frame.md` §3.8 est à aligner par un amendement de `frame.md` | §3.10, §5 |
| 4 | **Ce que garde S1** : les entrées qui ne viennent d'aucune commande : faits nouveaux, cibles rechargées (S3, S6), et le lancement des fichiers de joueur à écrire (point 9). Une source de fichier relue n'y passe plus : après le gel, toute relecture d'un fichier d'auteur passe par `setting.file.reload`, que la façade appelle aussi quand elle voit un fichier changer. Raison : le compilateur des profils n'a qu'un propriétaire et doit recevoir les fichiers dans l'ordre où le registre les échange (amendement 6, point 3). `setting.queue_capacity` ne borne plus que cette file : quelques faits et rechargements entre deux lots ; défaut de 1 024 gardé. Les rafales de commandes sont bornées par les files de `t3dd_command` (`busy`) | §3.10, §9 |
| 5 | **Les commandes s'exécutent à S2**, et non plus par une entrée qu'exécuterait S1. Elles y prennent l'ordre total de la piste principale, au milieu des autres commandes globales : un `module.enable` suivi d'un `setting.set` sur un réglage de ce module garde son ordre, ce que S1 (avant S2) cassait. Une lecture lit `&SettingsService` ; une écriture passe par `apply_entry` dans la passe. Dans le tableau du §3.10, la ligne 1 dit « acceptée à la frontière de la piste principale, exécutée à S2 », la ligne 3 vaut pour S1 et S2 dans la même passe ; au §5, la ligne « Écritures… » dit « S1 et S2 du lot de service » ; au §9, « Portée » dit S2 | §3.10, §5, §9 |
| 6 | **Où tourne chaque commande** : tableau ci-dessous. `setting.list` et `setting.describe` ne sont plus des lectures figées : la première rend la valeur effective et la source gagnante, la seconde l'état du module et les limites de l'appareil, qui changent après le gel. Elles lisent le registre à S2. Restent `immediate` : `setting.search`, `setting.get_schema`, `setting.coverage.check` (le §3.10, dernier paragraphe des lectures, et le §5 le disent ainsi) | §3.10, §5, §9 |
| 7 | **Essai à blanc** : il se planifie à S2 (`commandes.md` amendement 25), avec le service en lecture. Le registre gagne `try_write(&self, &WriteRequest)` et `try_clear(&self, &ClearRequest)` : même verdict et même relecture que l'écriture, rien de posé, aucun numéro. Le chemin `dry_run` d'`apply_write` les appelle, pour n'avoir qu'un code | §3.8, §4 |
| 8 | **Les fichiers d'auteur** (`project.*`, `platform.*` et `profile.*` qui écrivent, `save {to: project\|platform}`, `file.migrate`, `file.reload`, `import {path}`) passent en trois temps. La proposition disait : valider par le catalogue, écrire, puis poser. Elle écrivait sur le disque une valeur que le registre aurait refusée (limite de l'appareil, contrôle de l'ensemble, valeur imposée), et deux commandes sur le même fichier pouvaient s'écraser l'une l'autre. **(a) À S2, la préparation** : validation complète (§3.8) par le registre ; liste des éditions ; empreinte du contenu que le registre tient pour ce fichier, et la liste de ses noms ; réglages `setting.*` du moment (`FileLimits`, `schema_directive`…). Elle **emporte le compilateur des profils** : un seul travail sur les fichiers d'auteur à la fois, sans verrou. S'il est déjà parti, la commande attend son retour (`Prepared::Later`, `commandes.md` amendement 25). **(b) Le travail de fond** lit le texte (lecture bornée), l'édite en gardant sa forme, l'écrit par `replace_files`, le relit en source et prépare l'échange. Si le texte lu a l'empreinte remise, l'échange se calcule contre lui. Sinon (le fichier a changé à la main sans être relu), la liste des changements est l'union des noms remis et des noms du nouveau texte, et la réponse porte l'avertissement neuf `setting.file_changed_on_disk`. Le travail compile la forme. **(c) À S2, la pose** (`applied_at_boundary`) : échange de la source dans la passe, retour du compilateur, réponse avec l'état relu et la version. La pose a lieu même si le travail échoue ou est annulé : elle rend alors le compilateur, et l'enveloppe garde l'échec. Une pose refusée après l'écriture (l'état a changé entre-temps) répond `setting.written_not_applied` (code neuf) : la ligne reste dans le fichier, lue comme une ligne refusée, et `backup.restore` rend l'ancien fichier. Le §9 (« la pose d'abord, le fichier ensuite ») devient : la validation par le registre d'abord, le fichier ensuite, la pose enfin | §3.11, §5, §9 |
| 9 | **Le fichier du joueur** (`user.set`, `user.clear`, `user.create`, `save {to: user}`) : la valeur est posée **tout de suite**, à S2, dans la source utilisateur (la personne entend le volume changer pendant qu'elle fait glisser le curseur), et le fichier est écrit plus tard, `setting.user_save_delay_ms` après la dernière écriture du profil. La proposition écrivait le fichier à chaque appel : une écriture et une copie de secours par image pendant un glissé, ce que ce réglage évite. L'écriture passe par une commande neuve, `setting.user.save {profile?}` (`persist`, globale) : la préparation copie, à S2, la source du profil et ses entrées gardées ; le travail écrit par `replace_files` ; la pose marque le profil écrit s'il n'a pas changé depuis la copie. L'échéance se lit par `SettingsService::next_due()`, avec celle des faits ; S1 appelle `setting.user.save` pour les profils échus (`start_due_saves`), par la source d'appel locale que la façade donne au service ; à l'arrêt, la façade l'appelle pour tous les profils en attente et attend. Un seul travail d'écriture par profil à la fois. Ces commandes gardent la classe `persist` | §3.11, §9 |
| 10 | `user.remove` : le profil quitte le registre à S2 (`user_removed`), son fichier va à la corbeille par le travail. `machine.check`, `export {path}`, `file.merge`, `file.check {path}` et `diff` avec un fichier : préparation à S2 (réglages du moment, et la copie de ce que la commande lit de l'état), puis un travail qui répond. `machine.check` gèle un registre par machine depuis le catalogue et les fichiers relus, dans le travail, jamais à S2 : il coûte des millisecondes | §9 |
| 11 | **Le schéma.** `SettingsRegistry::schema` (§4 ; amendement 10, point 4) devient `SettingsCatalog::schema`. Il se fait depuis l'index et les déclarations statiques, par le rédacteur de schémas de `commandes.md` (`schema_of`), sans toucher `registry/`. Il porte les réglages et leurs annotations, l'arbre des domaines et des groupes, et les sélecteurs (déclarés dans le code). **La table de ce que chaque profil écrit n'y est plus** : les profils viennent de fichiers relus après le gel, et un document figé mentirait ; elle se lit par `setting.profile.describe` et `setting.profile.list`, à S2. `schema_builds` reste à 1 | §3.14, §4, §9 |
| 12 | **`setting.user.follow_platform` vit dans le registre** (L4a, exception à `registry/engine.rs`). `user_create` ne pose pas les valeurs de départ des réglages qui lisent `platform.*` quand ce réglage vaut vrai pour le nouveau profil : sans entrée posée, ils suivent les faits. Quand il passe de vrai à faux pour un profil, la passe pose pour ce profil les valeurs du moment des réglages qui suivaient (aucune valeur ne change, aucun `setting.changed`). De faux à vrai, rien n'est retiré : les entrées posées sont les choix de la personne. Le réglage est déclaré par L4a dans un ensemble de portée `user` (domaine `setting.user`) | §3.4, §9 |
| 13 | La **lecture bornée** du stockage (amendement 14, point 14) est écrite par `commandes-L11` (`StorageOp::ReadAtMost`, `StorageCalls::read_at_most`, au plus `max_bytes + 1` octets). `read_settings_text` la prend, par L4b (exception à `src/file/storage.rs` : l'appel de lecture seul) | §3.11, §14 |
| 14 | Neufs au §9 : la commande `setting.user.save` ; les codes `setting.written_not_applied` et `setting.file_changed_on_disk`. Les sujets (`setting.changed`, `setting.pending.changed`, `setting.file.changed`, `setting.fact.changed`) sont déclarés par L4a, qui les émet, et inscrits dans le jeu de commandes par L4b. Au §6 : la copie de l'index (la taille de celui du registre) et le schéma en deux formes, une fois | §6, §9 |
| 15 | **§14 : L4 devient L4a, puis L4b**, avec leurs fichiers et ce qui est demandé aux autres lots (tableaux ci-dessous, et `docs/plan/P1-lots.md` §1.6). `frame-L3` et `core-L7` ne prévoyaient pas ce branchement : `frame-L3` avait le nœud S1, son dépôt et `track_born` à S2, sans état prêté à S2 ; `core-L7` passait le registre au conducteur, sans catalogue. Rien n'est écrit deux fois | §14 |
| 16 | ce que l'écriture de L4a a précisé : L4a touche aussi une ligne de `registry/build.rs` (l'état de la passe est un champ du registre), `own.rs` (une description par réglage du registre, que C-9 exige) et une ligne de test du manifeste (`t3dd_reflect` avec `descriptions`) ; `setting.file_max_depth` va de 16 à 1 024 niveaux, `setting.file_max_bytes` de 64 Kio à 1 Gio, sources projet et session, rechargement des fichiers ; `setting.user_file` et `setting.dev_user_dir` ont pour défaut une règle (`settings.json`, ou `t3dd/projects`, si le système fournit un dossier de configuration ; vide sinon) ; le service gagne `give_back`, `give_back_version`, `replies`, `schema_builds`, `settings_manual`, et le protocole d'écriture du fichier du joueur (`mark_user_changed`, `user_generation`, `user_saved`, `user_saves`) que L4b emploie ; `push` rend l'entrée quand la file est pleine ; le registre écrit une valeur dans ses copies de référence dès qu'elle change (une piste née pendant la passe reçoit l'état du moment) ; le catalogue précise la forme d'une cadence et du nom d'un espace de couleur, et refuse un réglage de build dans un fichier | §3.10, §4, §9, §14 |
| 17 | ce que le tour 1 de la relecture de L4a a réglé : une valeur imposée ou relâchée par une autorité ouvre la passe (le service le dit dans `next_due`) et part au pas où elle est demandée (le travail en attente s'applique avant la publication) ; un retrait de contexte corrige les positions retenues des pistes nées dans la passe ; un champ changé de nouveau après une naissance n'est envoyé qu'une fois aux pistes plus anciennes ; les copies de référence ne se recopient pas à chaque changement ; l'arrêt du suivi de la plateforme ne se déclenche que sur une écriture de la source utilisateur et ne pose que les réglages encore à leur défaut dérivé ; une écriture `Unchanged` de la source utilisateur marque aussi le fichier à écrire ; `take_changed_sets` vide ce qu'il rend ; une écriture de fichier échouée se relance après `setting.user_save_delay_ms`, et une sauvegarde en attente tombe avec son profil ; `setting.changed` nomme le profil ou la sortie visés, `setting.pending.changed` est émis une fois quand une valeur se met à attendre et une fois quand l'attente prend fin ; le schéma porte `setting.max_text_bytes` et `setting.max_list_items`, garde la description et l'unité d'une cadence et d'un réglage par clé, refuse un réglage fixé par le build dans un profil et `auto` dans `limits` ; l'essai (`try_write`) remplit `pending` et `running` comme l'écriture ; le test des fichiers livrés part des fichiers suivis par git | §3.4, §3.8, §3.10, §3.14, §9 |
| 18 | ce que les corrections du tour 1 de L4a ont trouvé : le lecteur d'un fichier de plateforme borne la valeur d'un réglage par clé dans `[limits]` comme le schéma (`probe.level.sun = 7` hors de 0 ‥ 5 est refusé à la lecture, avec sa position) ; corrigé par `reglages-L4a` dans `file/author.rs` ou `file/meaning.rs` (exception à la propriété des lots, L2 et L3 déjà fusionnés) ; la constante des nanosecondes par milliseconde vit à un seul endroit de la crate ; le registre gagne les accesseurs publics `kind` et `field_desc`, et le service le type public `EventTarget` (la cible de `setting.changed`) | §3, §4, §9 |
| 19 | ce que le tour 2 de la relecture de L4a a réglé : `setting.pending.changed` porte sa cible (monde, sortie ou profil) comme `setting.changed` (`EventTarget`) ; le retrait d'un contexte annonce la fin de chacune de ses attentes, et l'ouverture d'une passe ne jette pas les fins d'attente non encore prises ; l'arrêt du suivi de la plateforme pose aussi les valeurs `"auto"` venues d'une source autre que l'utilisateur ou la session (projet, fichier de plateforme) ; (DEC-080) la copie d'un contexte ne se rattrape que s'il y a du neuf : un compteur des changements communs dans la passe et un compteur « vu » par contexte (`registry/mod.rs`, `engine.rs`, exceptions déjà écrites) ; les valeurs imposées en attente s'appliquent au début d'`apply_entry` (cause et numéro d'appel justes) ; une écriture `Unchanged` ne marque le fichier du joueur que si sa position change ; un réglage fixé par le build n'a aucune source écrivable, et C-9 ne lui en demande pas | §3, §4, §9, §14 |
| 20 | ce que les corrections du tour 2 de L4a ont précisé : L4a touche aussi `file/meaning.rs` (bornes d'une valeur par clé, dans `[limits]`, `values` et les profils), `registry/build.rs` (la constante des nanosecondes par milliseconde, un réglage du build sans source) et `own.rs` (`setting.author_files` sans source) ; la macro `#[setting]` accepte un réglage `takes_effect = build` sans source (corrigé par L4a dans `t3dd_settings_macros`, exception), et `probe.fixed` perd sa source ; les notes de `own.rs` s'écrivent en anglais simple ; type public `PendingChangedEvent` (la cible au mot 4 de `setting.pending.changed`) | §3, §4, §9 |
| 21 | ce que le tour 3 de la relecture de L4a a réglé : le lecteur contrôle seulement la valeur par clé qu'il vient de lire, et remet la case à son défaut quand il la refuse (une clé refusée ne fait jamais refuser les suivantes) ; une limite sur un réglage qui n'est pas un nombre est refusée à la lecture comme par le schéma ; la cible de `setting.pending.changed` est le contexte qui attend (monde, sortie, profil), y compris pour une fin par rechargement, et l'événement dit aussi le genre du rechargement attendu ; une écriture `Unchanged` marque le fichier du joueur quand l'entrée posée change (le point 19 se lit ainsi) ; `apply_batch` sans le service vide ses attentes à sa fin ; l'essai d'écriture décide du rattrapage par le compteur « vu » ; un fichier de projet livré se valide contre le schéma de son projet : le test des fichiers livrés ignore, en le disant, un nom d'un module absent de son registre, et échoue sur un fichier illisible sous `settings/` en le nommant | §3, §4, §9, §14 |
| 22 | ce que les corrections du tour 3 de L4a ont précisé : `PendingChangedEvent` porte `key`, `ended`, `moment` et `target` (une fin par valeur appliquée, avec son contexte ; plus de `count`) ; type public `WaitMoment` (`Resource`, `Scene`, `Module`, `Program`) ; le rattrapage des copies se fait par positions (`Resolved::listed`, `Context::caught` : seulement ce qui a été listé depuis), à la place des compteurs du point 19 ; dans le schéma, `x-t3dd-default-origin` est le texte pour une personne (le même qu'au manuel) et `x-t3dd-default-origin-kind` le genre de l'origine ; une limite sur un réglage qui n'est pas un nombre rend `setting.wrong_type` à la lecture ; L4a touche aussi `file/author.rs` et `t3dd_settings_macros` (`expand.rs`, `lib.rs`, son test) | §3, §4, §9 |
| 23 | ce que la conformité de L4a et `frame.md` amendement 7 ont réglé : un événement tient en six mots fixes, donc `setting.file.changed` porte la source, la tête de l'empreinte du contenu et le compte des changements (le client relit le chemin par `setting.file.list`, en cherchant l'empreinte), et `setting.fact.changed` deux comptes (le client relit les noms par `setting.fact.list`) ; les événements du service portent l'invocation de l'écriture qui les cause quand il y en a une, et le pas 0 (le pas où la version prend effet n'est connu qu'au nœud 1 de la piste, `frame.md` amendement 7) ; l'essai à blanc dans la passe contrôle en place (plus rapide), `try_write` sur une copie hors passe ; un réglage du build se refuse par `setting.build_time` avant tout contrôle de source, en commande comme en ligne de commande ; la macro refuse à la compilation un réglage du build qui déclare une source ; `next_due()` rend « maintenant » quand des entrées attendent dans la file du service ; (DEC-080) `begin_lot` trouve les identités de ses quatre sujets une fois, au gel, et ne lit plus à chaque lot que leurs nombres d'abonnés (lecture par identité donnée par `t3dd_command`, `commandes.md` amendement 25 point 18) ; le test des fichiers livrés n'ignore que les noms d'un module absent (`Lookup::ModuleAbsent`) et échoue sur un nom inconnu d'un domaine présent | §3, §4, §9 |
| 24 | ce que les corrections de la conformité de L4a ont précisé : l'appel qui cause un événement se range dans un mot de 64 bits par `invocation_word(InvocationId) -> u64` (le numéro de la source dans la moitié haute, le rang dans la moitié basse, 0 pour aucun appel) et se relit par `invocation_of(u64)` ; le numéro de rejeu n'y est pas porté (un appel rejoué se dit comme l'appel qu'il copie) ; L4b passe l'appel au service par ce mot ; L4a touche aussi `tests/files_suite/common.rs`, `tests/registry/writes.rs`, `tests/registry/scopes.rs` et `src/derive_refusals.rs` ; avant L6, le test des fichiers livrés reçoit l'annuaire des modules de son projet (un `settings/project.toml` d'exemple qui nomme `frame.*` doit passer) | §4, §9, §14 |
| 25 | ce que la seconde lecture de conformité de L4a a réglé : chaque attente porte l'appel qui l'a fait naître (0 pour une valeur imposée ou relâchée par une autorité, et pour la fin d'attente d'un contexte retiré), jamais celui de l'écriture suivante ; `check_entry` (L1, exception pour L4a) contrôle le build avant la source, comme les trois autres places ; `begin_lot` passe à la lecture du nombre d'abonnés par identité (`commandes-L11`) dans L4b, et L4a parcourt `topic_decls()` une fois par lot en attendant ; le mot 0 d'`invocation_word` se confond avec l'appel « source 0, rang 0 », qui n'existe pas (le rang commence à 1) | §3, §4, §9 |

Esquisses (L4a) :

```rust
// t3dd_settings::commands
pub struct SettingsCatalog { /* index: DeclIndex (copy made at the freeze), schema: SchemaBytes; nothing live */ }
impl SettingsCatalog {
    pub fn freeze(registry: &SettingsRegistry) -> SettingsCatalog;   // once, on the facade's thread
    pub fn index(&self) -> &DeclIndex;
    pub fn schema(&self) -> &SchemaBytes;
}
pub struct SchemaBytes { pub index: Box<[u8]>, pub full: Box<[u8]>, pub fingerprint: ContentHash }

pub struct SettingsService { /* registry, batch, out, pass, compiler, users to write, local call source */ }
impl SettingsService {
    pub fn new(registry: SettingsRegistry, compiler: ProfileCompiler, saves: CallSource) -> Self;
    pub fn registry(&self) -> &SettingsRegistry;
    pub fn registry_mut(&mut self) -> &mut SettingsRegistry;        // S2: track_born, track_removed, impose
    pub fn begin_lot(&mut self, now: Nanos, commands: &Registry);   // reads whether `setting.changed` has subscribers
    pub fn push(&mut self, entry: SettingsEntry);                   // entries that come from no command
    pub fn apply_waiting(&mut self);                                // S1
    pub fn apply(&mut self, invocation: u64, entry: SettingsEntry) -> ReplyOutcome;   // S2, inside the pass
    pub fn close_pass(&mut self, commands: &Registry) -> Option<SettingsVersion>;     // end of S2
    pub fn take_changed_sets(&mut self) -> &[usize];                // S3
    pub fn set_count(&self) -> usize;                               // the sets of the frozen registry, read once by the host at launch_recipe (core.md amendment 25 point 199)
    pub fn free_released(&mut self);                                // S5
    pub fn next_due(&self) -> Option<Nanos>;                        // facts that mature, player files to write
    pub fn start_due_saves(&mut self, commands: &Registry, now: Nanos);   // S1: calls setting.user.save
    pub fn take_compiler(&mut self) -> Option<ProfileCompiler>;
    pub fn give_back_compiler(&mut self, compiler: ProfileCompiler);
}
// registry (exception to registry/engine.rs for L4a)
impl SettingsRegistry {
    pub fn open_pass(&mut self, now: Nanos, subscribed: bool, out: &mut VersionOut);
    pub fn apply_entry(&mut self, invocation: u64, entry: SettingsEntry, out: &mut VersionOut) -> ReplyOutcome;
    pub fn close_pass(&mut self, out: &mut VersionOut) -> Option<SettingsVersion>;
    pub fn try_write(&self, request: &WriteRequest) -> Result<WriteOutcome, Refusal>;
    pub fn try_clear(&self, request: &ClearRequest) -> Result<ClearOutcome, Refusal>;
}
```

Où tourne chaque commande `setting.*` (point 6) :

| Où | Commandes | Ce qu'elle lit ou écrit |
|----|-----------|-------------------------|
| tout de suite, sur le fil de l'appelant (`immediate`) | `setting.search`, `setting.get_schema`, `setting.coverage.check` | le catalogue publié ; `search` lit l'index de recherche que L4b publie à côté (`SettingsSearch`, construit au gel par le classement de `t3dd_command`, une seule fois dans le moteur) |
| travail de fond lancé par la porte | `setting.schema.generate` | le schéma du catalogue, puis `replace_files` |
| S2, en lecture (`observe`, globale) | `setting.list`, `describe`, `get`, `source.list`, `pending.list`, `selector.list`, `profile.list`, `profile.describe`, `profile.diff`, `profile.check`, `platform.list`, `fact.list`, `file.list`, `file.check` sans `path`, `get_fingerprint`, `user.list`, `export` sans `path`, `diff` entre sources ou exports donnés | `&SettingsService`, après tout ce que la passe a posé avant elle |
| S2, dans la passe (`control`) | `setting.set`, `clear`, `fact.simulate`, `fact.clear`, `import {values}` | `apply_entry` |
| S2, dans la passe, classe `persist` ; la préparation répond seule, sans travail | `setting.user.set`, `user.clear`, `user.create`, `save {to: user}` | pose dans la source utilisateur ; profil marqué à écrire (point 9) |
| S2, puis un travail, puis S2 (préparation, travail, pose) | `setting.project.set`, `project.clear`, `platform.set`, `platform.clear`, `platform.create`, `platform.remove`, `platform.match.set`, `platform.match.clear`, `platform.order.set`, `profile.create`, `profile.set`, `profile.clear`, `profile.remove`, `save {to: project\|platform}`, `file.migrate`, `file.reload`, `import {path}` | point 8 ; le compilateur des profils part avec le travail et revient à la pose |
| S2, puis un travail qui répond | `setting.user.save`, `user.remove`, `export {path}`, `file.merge`, `file.check {path}`, `diff` avec un fichier, `machine.check` | ce que la préparation a copié, et le catalogue |

L'essai à blanc d'une commande des deux dernières lignes suit les mêmes étapes : son travail n'écrit rien (`commandes.md` amendement 25), sa pose ne pose rien (`try_*`), et la réponse est un plan.

§14, ce qui remplace la ligne L4 :

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| L4a | les réglages `setting.*` laissés à L4 (amendements 3 point 8, 13 point 4, 14 points 9 et 13) : `setting.strict_files`, `schema_directive`, `dev_user_dir`, `user_file`, `user_save_delay_ms`, `unreadable_user_file_suffix`, `list_page_size`, `facts_override`, `queue_capacity`, `file_max_depth` et `file_max_bytes` (qui forment `FileLimits`), et `setting.user.follow_platform` (ensemble de portée `user`) ; `SettingsCatalog` et le schéma (point 11) ; `SettingsService` et la passe (points 1 à 4, 9) ; `try_write`, `try_clear` (point 7) ; `follow_platform` (point 12) ; le travail de `schema.generate`, `file.merge` et `file.migrate` en fonctions ordinaires, sans le registre de commandes ; les codes du §9 qui manquent, dont les deux neufs ; les sujets ; la page de manuel `docs/manual/settings.md`, tirée du schéma | `crates/t3dd_settings/src/commands/mod.rs`, `service.rs`, `catalog.rs`, `declared.rs`, `topics.rs`, `work.rs` ; `crates/t3dd_settings/tests/commands_service.rs`, `commands_schema.rs`, `commands_coverage.rs` ; `docs/manual/settings.md` ; **exceptions écrites** : dans `src/lib.rs`, `pub mod commands` ; dans `src/codes.rs`, les codes neufs et leur place dans `ALL` ; dans `src/registry/engine.rs`, la passe (`apply_batch` réécrit sur elle), `try_write`, `try_clear` et `follow_platform` (`user_create`, et le passage de vrai à faux) ; dans `src/registry/mod.rs`, ce qu'il faut pour les rendre publics ; au manifeste, `serde_json` et, pour les tests, `jsonschema` (DEC-234) | L1, L2, L3 ; `commandes-L1`, `L2` (fusionnés) ; **pas** `commandes-L11` | `one_pass_one_version`, `pass_equals_batch`, `pass_allocates_nothing_in_steady_state`, `track_born_in_pass_gets_later_changes_only`, `try_write_matches_write`, `user_profile_follows_platform_when_asked`, `follow_platform_off_poses_current_values`, `schema_matches_validation`, `schema_builds_once`, `manual_matches_schema`, `schema_file_validates_all_shipped_files`, `development_settings_absent_from_production`, `settings_coverage` (C-9 sur les déclarations présentes, `#[ignore]`, lancé par l'étape `settings-coverage`), `two_setting_sets_pass_the_domain_check` (l'ensemble de `own.rs` et ceux de L4a, domaine `setting`, au gel) |
| L4b | les commandes `setting.*` du §9 et `setting.user.save`, par la macro (dont les préparations et les poses du point 8), le jeu de commandes (sujets inscrits), `SettingsSearch` publié, les marques `untrusted`, parité C-8, les deux refus | `crates/t3dd_settings/src/commands/**` sauf les fichiers de L4a ; `crates/t3dd_settings/tests/commands_*` sauf ceux de L4a ; **exceptions écrites** : dans `src/commands/mod.rs`, les lignes de ses modules et de leurs réexportations ; dans `src/file/storage.rs`, l'appel de lecture de `read_settings_text` (point 13) ; dans `docs/manual/settings.md`, la section des commandes | L4a ; `commandes-L11` | `setting_commands_reachable` (C-8, trois surfaces), `system_cannot_send_setting_command`, `untyped_setting_command_from_system_refused`, `export_marks_file_texts_untrusted`, `setting_order_kept_among_global_commands`, `author_file_command_waits_for_the_compiler`, `failed_author_file_job_gives_the_compiler_back`, `pose_refused_after_write_says_so`, `file_changed_on_disk_is_taken_in`, `user_file_written_once_after_the_delay`, `dry_run_of_a_file_command_writes_nothing` |

Ce que ce design demande en plus aux autres lots :

| Lot | Ce qui lui est demandé |
|-----|------------------------|
| `core-L7` | créer `SettingsService` au gel (le registre, `profile_compiler()`, la source d'appel locale de `setting.user.save`, droits `persist`) ; faire `SettingsCatalog::freeze` et l'index de recherche de L4b (`SettingsSearch`), et les publier (`RegistryBuilder::publish`) avant de geler le registre de commandes ; remettre le service au conducteur ; à l'arrêt, écrire les profils en attente ; quand un fichier d'auteur change sur le disque, appeler `setting.file.reload` (plus d'autre chemin après le gel) ; dépend de L4a et de `commandes-L11` |
| `frame-L3` | le lot de service de la piste principale tient `SettingsService` (au lieu du registre seul) et le prête à S1 et à S2 ; S1 : `begin_lot`, `apply_waiting`, `start_due_saves` ; S2 : `apply_global_writes`, puis `close_pass`, puis le dépôt du tampon de chaque piste et `SettingsFanout::deposited` ; `track_born` et `track_removed` par `registry_mut()` ; S5 : `free_released` ; le constat du service lit `next_due()` ; dépend de L4a |
| `core-L6` | `settings_changed` au nœud S3 depuis `SettingsService::take_changed_sets` |
| `commandes-L11` | ce que dit `commandes.md` amendement 25 |

**Amendement 17 (2026-11-24, validé par DEC-233)** : ce que l'écriture de `reglages-L4b` a montré. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (point A du rapport) `SettingsService` ne possède plus la source d'appel : il doit se prêter à S2 par `GlobalInput::lent`, qui demande un état partageable entre fils (`Sync`), ce qu'une source d'appel n'est pas (l'état d'une commande préparée est `Box<dyn Any + Send>`). La façade (`core-L7`) garde la source d'appel locale de `setting.user.save` et la passe à `start_due_saves(commands, &mut source, now)` ; le service ne garde que son identité. Écrit par `reglages-L4b` dans `service.rs` (exception) ; aucun verrou ne reste, ni dans le code ni dans les tests | §3.13, §4, amendement 16 |
| 2 | une valeur passe aux commandes en texte, écrite comme sur la ligne de commande (`4`, `"fast"`, `auto`, `24000/1001`) : la réflexion n'a pas de type « valeur JSON quelconque » ; les réponses la rendent comme l'écrit le fichier du joueur | §9 |
| 3 | la façade publie `UserFilePlace` (où est le fichier du joueur) et donne la version du jeu au service ; d'ici là, la version du jeu est reprise du fichier lu, vide pour un fichier neuf | §3.13, §14 (`core-L7`) |
| 4 | ni le registre ni le service ne gardent les entrées non appliquées du fichier du joueur : le travail de `setting.user.save` relit le fichier pour les recopier | §3.13 |
| 5 | `setting.get {facts}` (aperçu d'un autre appareil, §3.6) est un travail de fond préparé à S2, sur la même copie de la forme du registre que `setting.machine.check` ; écrit par `reglages-L4b` | §3.6, §9 |
| 6 | `setting.profile.check` ne recompile jamais à S2 : il se prépare à S2 (copie de la forme) et compile dans un travail de fond, comme le point 5 (DEC-080 : S2 est sur le chemin de la frontière) ; écrit par `reglages-L4b` | §3.5, §9 |
| 7 | `setting.user.remove` retire d'abord le fichier (travail de fond), puis le profil à S2 au retour du travail : si le travail échoue, le profil reste et l'échec est rendu ; un profil n'est jamais retiré en laissant son fichier, qui le ferait revenir au lancement suivant ; écrit par `reglages-L4b` | §9 |
| 8 | une vraie opération de retrait avec copie gardée (`persist`), au lieu de réécrire le fichier à l'identique puis de le retirer : `persist::remove_files(storage, paths, options)` vit dans `t3dd_command`, à côté de `replace_files` (même réserve de copies, même numérotation, même élagage par `persist.backups_kept`), servie aux travaux par `JobCtx::remove_files(&[StoragePath])` ; `user.remove`, `platform.remove` et `profile.remove` l'appellent ; écrite par `reglages-L4b` dans `t3dd_command` (exception à la propriété des lots des commandes, déjà fusionnés), avec les corrections de sa relecture | §3.12, `commandes.md` §3.4.1 |
| 9 | la règle de couverture C-9 vit à un seul endroit, celui de la commande `setting.coverage.check` ; le test `settings_coverage` de L4a l'appelle ; elle ne couvre que les critères de déclaration (les autres se vérifient en marche) ; écrit par `reglages-L4b` (exception à `tests/commands_coverage.rs`) | §9, C-9 |
| 10 | sans `limit`, `setting.search` prend la taille de page figée au gel ; `setting.file.list` ne lit rien sur le disque à S2 (il ne dit pas si un fichier a changé ; `setting.file.reload` le fait) ; `setting.file.check` sans chemin rend les valeurs du projet masquées par une plateforme ; les commandes de fichier ne rendent pas de numéro de version ; `setting.import {path}` ne prend pas le compilateur des profils (une source de session n'a pas de forme à compiler) ; `setting.user.create {from_platform: false}` crée le profil puis retire les valeurs de départ | §9 |
| 11 | les gestionnaires `persist` de `user.set`, `user.clear` et `user.create`, exigés par la macro, ne sont jamais appelés (ces commandes posent à S2 et le fichier s'écrit par `setting.user.save`) : ils répondent une faute interne, et un commentaire le dit ; `export` et `file.merge` sont `persist` avec `checked_by` (sans fichier, `observe` suffit) ; `diff`, `file.check` et `machine.check` sont des travaux de fond `observe` préparés | §9 |
| 12 | la parité des trois surfaces se vérifie par l'étape `command-parity` du dépôt ; `t3dd_settings` ne dépend pas de `t3dd_utcp` | C-8 |
| 13 | entrent dans les fichiers de `reglages-L4b` : dans `service.rs` (L4a), `apply_call` (règle du rejeu), `save_source`, `create_user`, `remove_user`, `simulate_facts`, `clear_simulated`, `simulated_facts` et le champ qui garde les vraies valeurs des faits simulés, `file_settings` visible dans la crate, `hold_user_file` et `release_user_file` (aucune écriture du fichier du joueur pendant son retrait ; après un échec, les changements faits entre-temps redeviennent dus) ; dans `src/file/mod.rs` (L3), `ValueReader` et `json_value` visibles dans la crate (un seul écrivain de valeurs) ; `crates/t3dd_settings/tests/commands_calls/**` | §14 |

**Amendement 18 (2026-11-25, validé par DEC-233)** : ce que la première relecture complète de `reglages-L4b` a tranché. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **la couche d'un fichier vérifié ou comparé** (`setting.file.check`, `setting.diff` avec un fichier) est celle que le registre lui donne quand il le lit, sinon celle de son dossier (`settings/project.toml` → projet, `settings/platforms/` → plateforme, `settings/profiles/` → profils du projet, `.json` → joueur), par la même fonction que les écritures d'auteur ; `diff` rend aussi les entrées refusées | §9 |
| 2 | **un travail rejoué depuis son début** (lecture du stockage qui répond plus tard) retrouve son état entier : rien n'est sorti de l'état remis avant la dernière lecture ; une erreur « répond plus tard » ne devient jamais une ligne de résultat | §9, `commandes.md` §3.4 |
| 3 | `setting.user.remove` rejoué ne retire rien (`frame.md` amendement 7 point 7) ; toute écriture préparée du fichier d'un profil, du service ou d'un appel extérieur, marque le profil « en écriture » jusqu'à sa pose (une seule écriture par profil à la fois, amendement 16 point 9, retrait compris) ; `file.migrate` et `file.reload` d'un fichier du joueur le tiennent comme `user.remove` | §3.12, §9 |
| 4 | un fichier du joueur illisible trouvé par `user.save` ou `user.remove` est mis de côté (`setting.unreadable_user_file_suffix`, comme au démarrage, §3.13), puis le fichier est écrit ou retiré ; une écriture du service qui ne peut pas démarrer pour une cause qui ne change pas seule (lieu des fichiers non publié) arrête ses reprises, le dit au journal, et reprend au prochain changement | §3.13 |
| 5 | **tout ou rien** : `setting.clear`, `setting.user.clear` et `setting.save {to: user}` contrôlent toutes leurs demandes avant d'en poser une ; seules les écritures `Done` comptent ; une sauvegarde vers un fichier d'auteur n'efface de la session que les clés écrites, non refusées, dont l'entrée de session est encore celle qui a été écrite ; un nom adressé (`x@1`) est refusé par `save` (`ADDRESS_INVALID`) | §9 |
| 6 | `setting.profile.set` sur un profil du moteur écrit dans le projet un profil de même nom qui reprend d'abord toutes les valeurs du profil du moteur, puis celles de l'appel ; `setting.platform.set {limit}` passe par les contrôles de la valeur (source, build, auteur) et refuse `min > max` ; une condition refuse `min > max`, un ordre refuse un nom donné deux fois ; la valeur d'une condition se lit comme `--fact` la lit (une seule lecture) ; `profile.create {file}` n'admet que `project:settings/profiles/*.toml` ou le fichier du projet ; un profil cité dans `after` d'un autre compte comme utilisé ; `profile.diff` refuse un profil inconnu (`PROFILE_UNKNOWN`) et ne lit les noms que par `find_name` (jamais `intern` sur un texte de l'appelant) | §9 |
| 7 | **un fait simulé le reste jusqu'à `setting.fact.clear`** : une valeur poussée par un fournisseur pendant la simulation met à jour la vraie valeur gardée, pas la valeur vue ; la simulation prend la valeur en attente de `fact_settle_ms` comme vraie valeur ; un nom inconnu du registre n'entre pas dans la liste des faits simulés ; `fact.simulate`/`fact.clear` sans effet répondent `Unchanged` | §3.5, §9 |
| 8 | (DEC-080) `setting.get {prefix}` est paginé comme `setting.list` (`setting.list_page_size`, curseur) ; l'ordre des clés par nom est figé une fois au gel (`SettingsSearch`) et sert `list`, `get {prefix}` et `export` ; `changed_only` ne calcule pas le défaut d'une valeur à sa position par défaut ; une relecture d'un fichier dont l'empreinte est celle tenue n'échange rien ; un fichier dont le texte neuf égale le texte lu n'est pas réécrit ; les changements d'une écriture d'auteur se comparent à la source tenue par le registre ; l'index des déclarations n'est plus copié par travail : `JobCtx::registry` rend une référence de la durée du contexte (exception dans `t3dd_command`, une ligne) ; le texte du schéma par réglage n'est pas gardé deux fois : le catalogue garde la plage d'octets de chaque réglage dans le schéma complet (exception dans `catalog.rs`, L4a, qui partage aussi `first_sentence`) | §9 |
| 9 | **marques de confiance** : tout texte venu d'une personne ou d'un fichier est `untrusted` partout, dans toutes les formes (noms de profils d'utilisateur et de plateformes, `masked_by`, cibles, positions) ; les erreurs déclarées par chaque commande sont toutes celles qu'elle rend (une constante par famille : refus d'écriture, erreurs de fichier), un test le vérifie ; une origine de valeur héritée nomme son fichier ; `setting.file.list` liste le fichier du joueur ; les bornes de longueur des noms de profil et de plateforme sont tirées de `NAME_KEY_MAX_BYTES` | §9 |
| 10 | fichiers hors de la liste de `reglages-L4b`, permis par les corrections de sa première relecture : dans `t3dd_command`, `persist::remove_files` (la reprise des écritures interrompues partagée avec `replace_files`), `JobCtx::remove_files`, et `registry` à la durée du contexte sur `JobCtx`, `ControlCtx` et `CallSite` (DEC-080 : sans ces deux derniers, `setting.get`, `list`, `describe` et `export` recopieraient à S2, à chaque appel, l'ordre des noms publié) ; dans le registre de `t3dd_settings`, `user_origin` (l'origine du fichier du joueur, déplacée sans allocation à l'échange, pour `setting.file.list`) et `ProfileCompiler::recompile` ; dans `catalog.rs` (L4a), la plage d'octets du schéma de chaque réglage et `first_sentence` partagée ; dans `service.rs` (L4a), `hold_user_file`/`release_user_file` pour le fichier du joueur et `stall_user_save`. L'arrêt des reprises d'une écriture sans lieu publié se dit dans la réponse en échec de l'appel du service, pas au journal (`t3dd_settings` ne dépend pas de `t3dd_journal`) | §14 |
| 11 | ce que la deuxième relecture de `reglages-L4b` a réglé : `FactSet::retain` dans `fact.rs` (exception) ; `FreezeReport.file_errors` porte le fichier de chaque erreur (`Vec<(Box<str>, FileError)>`) et `FileError` un champ `key` ; dans `t3dd_command` (exception), les retraits inscrits au plan (`staged_removals`), `JobCtx::job_settled` (types nommés `Settled`, `SettledCall`), et la forme `#[command(errors = FAMILLE)]` des macros (une liste d'erreurs par famille, écrite une fois) ; `persist.write_torn` déclaré par toute commande qui écrit ou retire un fichier ; pour `user.remove`, la copie gardée dans la réserve commune vaut la mise de côté du point 4 ; un minimum au-dessus du maximum (limite ou condition) rend `INVALID_ARGUMENTS` ; une édition d'auteur au même texte n'est pas réécrite mais ses lignes sont reprises contre le texte lu, et le fichier du joueur au même texte n'est pas réécrit | §9, §14 |
| 12 | ce que la troisième relecture de `reglages-L4b` a réglé : `SwapOutcome` porte `posed` (ce que l'échange a posé, seul compte de l'import) et `read_errors` (les erreurs de lecture en tête de la liste, jamais lues comme « écrite puis refusée ») ; un import à blanc ne rend que son plan, sans rien compter ; la relecture du fichier du joueur quand une écriture est en attente le relit et l'échange tel quel (point 8 précisé) ; une édition au même texte dont chaque ligne est déjà tenue n'échange rien ; `tools/check.sh` gagne une étape qui teste et passe clippy sur `t3dd_settings` sans ses options par défaut (`--no-default-features`), écrite par `reglages-L4b` (exception) | §9, §14 |
| 13 | ce que les quatrième et cinquième relectures de `reglages-L4b` ont réglé : le format d'un fichier se juge par sa couche, jamais par son extension (fichiers du joueur et de profils toujours en JSON), par une seule règle (`files::file_format(chemin, couche)`) que suivent la lecture, la migration, `is_author_file` et `setting.file.list` ; une écriture due marque le fichier `pending`, relu ou migré alors même si son empreinte n'a pas changé ou s'il n'existe pas encore ; **un profil qui n'a jamais eu de fichier n'est pas relu** (ses valeurs de départ restent, l'écriture due le crée) ; une relecture ou une migration qui jette une modification en attente oublie l'écriture due, **sauf si le fichier a changé dans le registre pendant le travail** (sa génération, gardée à la préparation, a monté) : alors ce fichier n'est pas échangé, le changement le plus récent gagne, l'écriture reste due et l'avertissement `setting.changed_during_read` le dit (déclaré dans `src/codes.rs` et `warnings::ALL`, exception au lot `reglages-L4b`) ; les fautes de lecture d'un fichier dont le texte ne change pas sont dites dans `FileWritten.refused` ; un essai à blanc ne rend que son plan, sans les fautes, comme l'import | §9 |
| 14 | exceptions de fichiers à `reglages-L4b` : ses lignes de `docs/manual/workspace-tools.md` et de `.github/workflows/ci.yml` (l'étape `settings-no-default`, point 12) ; `src/commands/declared.rs` (`PAGE_SIZE_MAX`, fichier de L4a) et `tests/commands_service.rs` (fichier de L4a, adapté à l'amendement 17 point 1) | §14 |
| 15 | ce que la conformité de `reglages-L4b` a tranché : `SelectorRow.source` est un texte de fichier, marqué `untrusted` comme `SettingRow.source`, et le test de l'export vérifie la marque de chaque champ, pas seulement qu'il est classé ; **les bornes des arguments des commandes** (longueurs de noms, de chemins, de textes, de listes) sont des constantes nommées et commentées, une par sens (comme `NAME_CHARS`) : ce sont des limites du protocole, pas des réglages de comportement ; tout nom de profil ou de plateforme, optionnel compris, est borné par `NAME_KEY_MAX_BYTES`, tout chemin par la même constante de chemin ; le test de surface compte exactement les commandes `setting.*` (liste exacte) ; la forme `errors = FAMILLE` des macros a ses tests d'acceptation et de refus ; la même règle des bornes nommées vaut pour `t3dd_command` (déjà fusionné) : demande à `commandes-L10b` | §9, §14, `commandes.md` |

**Amendement 19 (2026-11-26, validé par DEC-233 et DEC-236)** : ce que le premier passage du contrôle des valeurs en dur (`core-LT5`) et l'audit du code fusionné ont montré. 1 673 nombres refusés dans 504 fichiers ; le mainteneur : « je veux pas de valeurs en dur » ; tout est levé avant la fusion de `core-LT5` (DEC-236). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **ce qui n'est que de la structure est admis sans constante**, et seulement cela : l'indice d'un tableau, d'une tranche ou d'un n-uplet écrit entre crochets ou après un point (`b[8]`, `t.0`) ; le décalage ou la largeur d'une opération de bits, même écrit en décimal (`x >> 32`, `1 << 8`) ; la base d'une conversion de nombre (`from_str_radix(s, 16)`, `to_digit(10)`) ; un nombre de bits ou d'octets d'un type du langage s'écrit par sa constante (`u64::BITS`, `size_of::<u64>()`), jamais à la main. Le reste des nombres en position d'expression est refusé comme avant | §3.15 |
| 2 | **un défaut ou une borne de réglage n'est jamais une constante `Fixed`** : il est écrit une seule fois, dans les attributs de la déclaration du réglage, et le code le lit de là (une configuration par défaut se construit depuis les déclarations, jamais à la main) ; une copie ailleurs est refusée par le contrôle et par la relecture | §3.15, règle n°4 |
| 3 | **aucune cinquième sorte de constante** : une part, un seuil, une taille de réserve ou un nombre d'essais qui règle un comportement est un réglage, même quand il entre dans une règle dérivée (une règle dérivée peut lire d'autres réglages, §3.3) ; les quatre sortes `math`, `format`, `standard`, `structure` restent les seules | §3.3, §3.15 |
| 4 | une table de données de référence (les machines synthétiques des tests de couverture) n'est pas du code : elle vit dans un fichier de faits lu par ce qui s'en sert, pas dans des constantes | §3.15, C-9 |
| 5 | le contrôle lit aussi le corps des `macro_rules!` du moteur (une limite écrite dans une macro est un nombre comme un autre) ; un booléen littéral qui choisit un comportement (`COUNT_HARDWARE_THREADS`) est un réglage, et la relecture humaine le cherche | §3.15 |
| 6 | **ordre** : `core-LT5` (le contrôle, bloquant) n'est fusionné qu'après les lots de nettoyage qui lèvent tous les refus du code fusionné, crate par crate (`docs/plan/P1-lots.md`, lots `levee-*`) ; chaque lot écrit depuis ce jour lance `dev.hardcoded.check` sur ses fichiers avant de rendre la main | §3.15, §14 |
| 7 | précision du point 2 pour les crates que `t3dd_settings` ne peut pas atteindre (le socle : `t3dd_base`, `t3dd_alloc`, `t3dd_math`, `t3dd_collections`, `t3dd_journal`, `t3dd_profiling`, dont `t3dd_settings` dépend, et toute crate en dessous d'elle) : leur défaut ou leur borne vit une seule fois, dans une constante publique de la crate dont la documentation commence par `Setting default (<clé>):` ou `Setting bound (<clé>):` ; la déclaration du réglage (dans la façade) lit cette constante, jamais une copie ; le contrôle admet ces constantes, et `setting.coverage.check` vérifie que chacune est lue par la déclaration du réglage qu'elle nomme et que ce réglage existe. Un facteur d'une règle dérivée suit la même voie (un réglage, ou un paramètre de la règle passé par l'attribut de la déclaration), jamais un nombre dans le corps de la règle | §3.3, §3.15 |
| 8 | **qui déclare** (application du point 2 aux crates au-dessus de `t3dd_settings`) : une crate qui peut dépendre de `t3dd_settings` sans cycle déclare elle-même ses réglages par `#[derive(Settings)]`, défauts et bornes dans les attributs ; l'hôte (la façade, l'outil `t3dd`, `xtask`) ne fait qu'inscrire l'ensemble. La façade ne déclare que pour les crates sous `t3dd_settings` (point 7) : `t3dd_base`, `t3dd_alloc`, `t3dd_math`, `t3dd_collections`, `t3dd_journal`, `t3dd_profiling`, `t3dd_reflect`, `t3dd_command`. Cela remplace « déclaré par l'outil `t3dd` » pour `mcp.*` et `utcp.*` (`commandes.md` amendement 26 point 7) et pour `project.*` (`core.md` §9). Raison : le défaut vit une fois, à côté de son lecteur. Lots : `levee-mcp-utcp`, `levee-project` ; `commandes-L6` inscrit les ensembles | §3.3, §14 |
| 9 | **une borne ou un défaut qui est exactement une limite imposée** par la structure, un format, une norme ou le matériel (ce que tient une référence de tâche : `task.graphs.limit` a pour borne haute et pour défaut `MOST_GRAPHS = 1 << 14` ; les tranches qu'admet le format d'une scène ; la longueur d'un chemin de Windows ; `ENTITY_MAX_MAX`) : la déclaration **lit la constante** `Fixed (structure)`, `Fixed (format)` ou `Fixed (standard)` de cette limite, dans ses attributs (`#[reflect(range(2..=MOST_GRAPHS))]`, `#[setting(default = MOST_GRAPHS)]`). La valeur n'est écrite qu'une fois, dans la constante : ce n'est pas un défaut écrit deux fois, et le point 2 n'est pas enfreint. Toute autre borne et tout autre défaut restent écrits seulement dans la déclaration (point 2). `dev.hardcoded.check` admet la constante (sa phrase `Fixed (<sorte>):` suffit) et son nom dans l'attribut ; la relecture vérifie que la valeur est bien la limite, pas un choix de comportement habillé. Raison : une seule source, et la structure ou le format garde sa limite là où il s'en sert. Lots : chaque lot `levee-*` ; reprise de `core-LT5` (admission) | §3.15 |
| 10 | un **réglage de build numérique** (§3.13, `option_env!`) garde son défaut dans une constante `Setting default (<clé>):` de la crate qui le compile, puisqu'une constante ne lit pas une déclaration ; la déclaration nomme cette constante ; admission et vérification du point 7. Raison : le seul endroit où un défaut de compilation peut vivre une fois | §3.13, §3.15 |
| 11 | **le coût compte** (règle n°4 : comportement, qualité, coût, limites) : une taille de tampon, une capacité fixe ou un compte de tours qui ne change que la vitesse ou la mémoire, jamais un résultat (une fenêtre sur la pile, une profondeur de parcours, un nombre de tours entre deux lectures d'horloge), est un réglage ; lu dans un chemin chaud ou longueur d'un tableau, c'est un réglage de build (point 10). Restent structure, et seulement eux, l'invariant dont dépend la correction (largeur d'un champ de bits, double tampon, croissance par doublement de segments qui ne bougent pas) et la forme d'un code généré (nombre de n-uplets). Raison : « jamais un mauvais résultat » ne fait pas d'un coût une structure. Lots : chaque lot `levee-*` | §3.15 |
| 12 | **un fait illisible** : son repli est un réglage de la crate dont la règle le lit (`memory.unread_total_bytes`, `ecs.chunk.unread_l1d_bytes`), jamais une constante ; seule exception, un repli qui est la plus petite valeur qu'admettent les systèmes visés et dont l'arrondi ne coûte jamais (la page de 4 Kio), constante `Fixed (standard)`. Raison : un repli fixe un budget, donc un comportement (point 3). Lots : `levee-alloc`, `levee-ecs-a` | §3.6 |
| 13 | **une déclaration naît avec son lecteur** : un lot ne déclare que ce qu'un code fusionné ou le sien lit ; un réglage déclaré sans lecteur est refusé par la relecture (`ecs.archetype.warn_tail_fraction` l'a montré). Les lots `levee-*` déclarent ce que le code fusionné tient déjà ; chaque lot suivant ajoute les siens dans **son fichier** du module des réglages de la crate, que le lot de levée crée vide. Raison : aucun réglage sans effet, aucun fichier partagé entre lots | §3.3, §14 |
| 14 | **aucune crate ne recopie une borne pour ramener une valeur** : une valeur entre dans une crate déjà contrôlée par le registre (REG-6) ; les `clamp` et `max(1)` qui recopiaient une borne disparaissent ; un constructeur ouvert au code sans registre (`World::new`, `Scheduler::new`, `Project::new`) contrôle ses valeurs par la déclaration de l'ensemble (constantes associées du point 15, ou constantes du point 7) et refuse avec la plage, jamais en silence. Raison : REG-6, REG-14, une borne à un endroit. Lots : chaque lot `levee-*` | §3.15 |
| 15 | la dérivation expose, pour chaque champ d'un ensemble, son défaut et ses bornes en **constantes associées** (`<Ensemble>::<CHAMP>_DEFAULT`, `<Ensemble>::<CHAMP>_RANGE`), pour le code qui en a besoin hors du registre (une règle calculée dans la boucle, comme le plafond de `frame.sim.max_ticks_per_job`) ; elle garde aussi, dans la déclaration, le texte de chaque expression de défaut et de borne (point 16). Raison : lire une borne sans la recopier. Lot : `levee-settings` | §3.3, §4 |
| 16 | **vérification des points 7 et 10** : `dev.hardcoded.check` rend la liste des constantes `Setting default (<clé>):` et `Setting bound (<clé>):` avec leur chemin ; `dev.settings_coverage.check` la joint aux textes du point 15 des ensembles inscrits dans le jeu : chaque constante est nommée par la déclaration de la clé qu'elle cite, et la clé existe. Tant que le jeu (`p1-simulation`, `core-L7`) n'existe pas, la jointure rend ces constantes dans `unverified_setting_constants` sans échouer ; dès qu'il existe, elle échoue. Raison : le point 7 promet une vérification. Lots : reprise de `core-LT5` (jointure, liste), `levee-settings` (textes) | §3.15, C-9 |
| 17 | (audit, écart E1) `RegistrySettings`, `FileSettings` et `UserSettings` passent à `#[derive(Settings)]` (`extern crate self as t3dd_settings;`), comme l'amendement 3 point 8 le prévoyait dès `ecs-L2` ; `FileLimits::default()` se tire du `Default` de `FileSettings`. Raison : REG-2, et les refus de la macro s'appliquent enfin aux réglages du registre. Lot : `levee-settings` | §3.3, §9 |
| 18 | (E2) `CoverageResult` gagne `measured_without_machine` (les `machine = none` dont l'origine est une mesure sur la machine de mesure, §3.15) et `unverified_setting_constants` (point 16) ; le test `commands_coverage` lit ces listes dans le résultat de la commande, sans recalculer `to_measure` ni ses propres contrôles de défaut. Raison : amendement 17 point 9, la règle C-9 vit à un endroit. Lot : `levee-settings` | §3.15, §9 |
| 19 | (E3) `setting.search` a sa propre taille de page, `setting.search_page_size` (table ci-dessous), figée au gel comme le veut l'amendement 17 point 10 ; `setting.list_page_size` ne sert plus que `setting.list`, `get {prefix}` et `export`, et sa description le dit. Raison : REG-7, REG-14 (un effet dit immédiat qui ne l'était pas pour la recherche). Lot : `levee-settings` | §9 |
| 20 | (E4) le journal de `setting.freeze_warn_ms` nomme chaque étape lente du gel et sa durée (fichiers, première résolution, ligne de commande, remise en forme, résolution), comme le dit le §9. Lot : `levee-settings` | §9 |
| 21 | (E5) corrige l'amendement 18 point 10 : `t3dd_settings` dépend de `t3dd_journal` ; l'arrêt des reprises d'une écriture sans lieu publié s'écrit donc aussi au journal, comme le point 4 du même amendement le voulait. Lot : `levee-settings` | §3.13 |
| 22 | (E6) `setting.schema_path` (table ci-dessous) : le chemin que nomme la directive `#:schema` et le défaut de `path` de `setting.schema.generate`, au lieu de `SCHEMA_PATH` figé. Raison : un texte qui porte un comportement (§3.15). Lot : `levee-settings` | §3.12, §9 |
| 23 | (E7) `UserFilePlace::shipped()` disparaît : la place du fichier du joueur se construit toujours depuis `setting.user_file` (`UserFilePlace::at`), comme `commands/player.rs` le fait déjà. Raison : un seul chemin vers ce fichier (REG-2, REG-4). Lot : `levee-settings` | §3.11 |
| 24 | (E8) des tests du §7 et du §12 sont introuvables sous leur nom : ceux dont le comportement n'est testé nulle part sont écrits ; ceux qui le sont sous un autre nom sont listés dans le rapport du lot, et l'agent qui conduit les reporte au §12. Raison : un critère de lot doit se retrouver. Lot : `levee-settings` | §7, §12 |
| 25 | (E9) « un jeu livré ne lie pas `toml_edit` » se vérifie aussi sur le graphe sans options (`cargo tree --no-default-features -e normal -p t3dd_settings`), qui refuse `toml_edit` et `toml_parser`, dans l'étape `settings-no-default`. Raison : l'étape passerait encore si `toml_edit` cessait d'être optionnel. Lot : reprise de `core-LT5` (propriétaire de `tools/check.sh`) | §12 |
| 26 | (E10) une constante une fois : les unités de temps et de taille, et la règle de `Rate`, viennent de `t3dd_base` (`core.md` amendement 24 point 9) ; `VALUES`, `SELECT`, `AUTO` une fois dans la crate ; `KEY_BASE` vaut `KEY_LETTERS.len()`, `NAME_CHARS` vaut `NAME_KEY_MAX_BYTES` ; les rangs des portées passent par `scope_rank`. Lot : `levee-settings` | §3.15 |
| 27 | (E11) le §3.3 (ligne « type ») et le §12 nomment `setting.clear`, la commande du §9 ; `setting.reset` n'existe pas | §3.3, §12 |
| 28 | (point 4) la table des machines synthétiques sort du code : un fichier de faits de la crate (`crates/t3dd_settings/data/synthetic_machines.facts`, la forme de `--fact`), inclus à la compilation et lu par le lecteur de faits existant ; un design qui ajoute un fait ajoute une ligne de données. Lot : `levee-settings` | §3.6, C-9 |
| 29 | les constantes de `t3dd_settings` et `t3dd_settings_macros` reçoivent leur phrase `Fixed (<sorte>):` (sortes de l'audit du 2026-11-26) ; une liste écrite avec sa longueur devient une tranche (`&[&str]`). Lot : `levee-settings` | §3.15 |
| 30 | ordre, fichiers et tailles des lots `levee-*` : `docs/plan/P1-lots.md` ; un lot de levée possède les fichiers de sa crate qu'aucun lot en cours ne tient, et rien d'autre sans exception écrite au design de la crate | §14 |
| 31 | (relevé par `levee-base` et sa conformité) **le numéro écrit d'une variante d'énumération est admis** quand la documentation de l'énumération commence par `Fixed (<sorte>):` : la variante est le nom du nombre, et sa place lisible est la déclaration (`Signed = 2`, le niveau `Trace = 1` du journal). Un test fige les numéros d'une énumération qui est un format. Une énumération dont le numéro n'est pas un format, une norme ou une structure n'en écrit pas. Raison : avec l'ordre de déclaration seul, une variante insérée décale les suivantes sans bruit à la compilation, un numéro retiré ne peut pas rester libre, et un format qui ne commence pas à zéro ne s'écrit pas. Lots : reprise de `core-LT5` (admission, comme pour une constante) ; `levee-base` (remet les numéros d'`ArgKind`), `levee-journal-collections-profiling`, `levee-settings`, `levee-tasks` (gardent ou remettent les leurs) | §3.15 |
| 32 | (précision du point 11, relevée par la conformité de `levee-base`) **la taille sur place d'un type de valeur public est une constante**, `Fixed (structure)` ou `Fixed (format)`, quand elle fait la disposition d'un type que plusieurs crates portent ou qu'un format écrit (`FIELD_PATH_BYTES`, `NAME_KEY_MAX_BYTES`, `MESSAGE_ARGS_SLOTS`, `ENCODED_ARGS_SLOTS`) : la changer change le type pour tous ses porteurs, et un réglage de build rendrait deux constructions du moteur incompatibles entre elles (journaux, liaisons, documents). Le point 11 vise ce qu'une instance réserve pour travailler (tampon, fenêtre, réserve sur la pile, profondeur, compte de tours), qui reste un réglage | §3.15 |
| 33 | (précision du point 11, relevée par la conformité de `levee-scene`) **la croissance par doublement d'une table qui grandit** est `Fixed (structure)`, que ses segments bougent ou non (`RING_GROWTH` de `t3dd_ecs`, `CATALOG_GROWTH_FACTOR` de `t3dd_scene`) : le doublement est ce qui rend l'ajout amorti constant ; ce qui règle le coût, la capacité de départ et le plafond, reste un réglage | §3.15 |
| 34 | (relevé par les conformités de `levee-reflect` et de `levee-scene` : la lecture d'un réglage de build numérique était écrite deux fois, sous deux formes) **un réglage de build numérique se lit par une seule aide du socle** : `t3dd_base` publie le type `BuildSetting` (clé, variable, défaut, bornes) et sa fonction `const` qui lit le texte d'`option_env!`, rend la valeur compilée ou arrête la compilation avec la clé, la variable et la plage dans le message, plus la macro qui écrit `option_env!` une fois et vérifie à la compilation que la variable est le nom tiré de la clé (`T3DD_`, majuscules, `.` en `_`). **Une seule forme** dans chaque crate : le défaut dans une constante publique `Setting default (<clé>):`, chaque borne dans une constante publique `Setting bound (<clé>):`, et la valeur compilée dans une constante publique à part, que `setting.get` rend ; `setting.describe` donne le défaut, et la provenance dit « build » quand la valeur compilée en diffère. Lots : `levee-base` (publie) ; `levee-reflect`, `levee-scene`, `levee-journal-collections-profiling`, `levee-command` (lisent ; les deux premiers remplacent leur copie après la fusion de `levee-base`) | §3.13, §3.15 |
| 35 | (défaut du code fusionné, relevé par `levee-scene` et vérifié par sa conformité : `registry/engine.rs`, le contrôle d'ensemble ne tourne que pour une écriture directe) **le contrôle d'un ensemble vaut pour toute source** (§3.8, étape 7) : les lignes d'un fichier et les valeurs d'un profil passent le contrôle de leur ensemble une fois les fichiers mis en forme, comme la ligne de commande le fait déjà ; une ligne refusée l'est avec `setting.invalid_combination` et sa position dans le fichier, et la source suivante décide. Test : une valeur de fichier qu'un contrôle d'ensemble refuse (48 tranches là où il faut une puissance de deux) est refusée à la lecture, avec sa position. Lot : `levee-settings` | §3.8 |
| 36 | (précision du point 28, demandée par `levee-settings`, qui s'est arrêté : le lecteur de faits ne lisait qu'une valeur simple) **la forme du fichier des machines synthétiques** : `read_fact` lit aussi le fait `cpu.levels`, un tableau JSON d'objets (`name`, `available`, `max`, `l1d_bytes`, `l2_bytes`, `cores_per_l2`), ce qui donne à `--fact` et à `setting.fact.simulate` la simulation d'une topologie ; `synthetic_machines.facts` a une ligne `nom=valeur` par fait (la forme de `--fact`), des commentaires qui commencent par `#`, un bloc `[*]` pour les faits de départ de toutes les machines, un bloc `[<nom de la machine>]` par machine, qui pose ou remplace des faits, et `nom=null` pour un fait absent ; chaque niveau dit ses `cores_per_l2`, et le `clamp` de `synthetic.rs` disparaît (point 14) ; le fichier est inclus par `include_str!` et lu à chaque appel de `synthetic_machines()` (tests et `setting.machine.check`, jamais dans une image) ; une ligne fautive fait échouer `the_table_covers_each_fact_present_and_absent`. Lot : `levee-settings` | §3.6, C-9 |
| 37 | (point 24, relevé par `levee-settings`) **`setting.selector.list` dit quels groupes s'écartent du profil global** (§3.5, §9, EX-20, AUT-F30), ce que le code fusionné ne fait pas : il liste les mondes, sorties et profils d'utilisateur dont le choix diffère du choix commun. La liste des écarts de groupes est ajoutée à la réponse (un sélecteur de groupe dont le profil actif n'est pas celui que le niveau global choisirait), celle des mondes reste ; test `selector_deviations_listed`. Les tests du §7 et du §12 qui existent sous un autre nom se lisent sous leur nom réel (rapport de `levee-settings`, point 24). Exception de fichier : la partie générée de `docs/manual/settings.md`, régénérée par la commande du test quand un réglage ou une commande change. Lot : `levee-settings` | §3.5, §9, §12 |
| 38 | (conformité courte de `levee-settings`) (a) **précision du point 35** : une source se juge **entière, sur la structure qu'elle donnera** (§3.8, étape 7 : « telle qu'elle serait après l'écriture »), jamais ligne à ligne contre l'ancienne version d'elle-même : les lignes d'un même fichier sont posées ensemble, dans le contexte de ce fichier (le monde d'un fichier de scène, le profil d'un fichier de profil d'utilisateur, les valeurs propres d'un profil d'un groupe, dans l'ordre du fichier et non celui des clés), puis les lignes fautives sont retirées à partir de la dernière écrite, comme le gel le fait déjà ; une ligne que la session masque n'entre pas dans le jugement des suivantes. Tests : un fichier cohérent dont les lignes viennent dans l'ordre défavorable passe, en marche comme au gel ; une ligne masquée ; un profil non actif de son groupe ; une ligne de scène. (b) `setting.schema.generate` est préparé au nœud S2 (cela remplace sa ligne de la table de l'amendement 16 point 6) : un chemin trop long est refusé tout de suite. (c) **Précision du point 15** : le texte des expressions vit dans `DECL_TEXTS` et `SettingSetValue::texts()`, pas dans la structure de la déclaration, pour que les déclarations écrites à la main compilent toujours ; `<CHAMP>_DEFAULT` existe quand le défaut est une expression constante (pas pour un défaut par hôte ni dérivé) ; `<CHAMP>_RANGE` existe pour tout type numérique du langage, que la borne soit un nombre ou le chemin d'une constante, les deux formes que la dérivation de la réflexion admet (une expression comme `1 << 30` n'est pas une borne admise : elle s'écrit dans une constante nommée, ou en nombre) ; une cadence (`Rate`) n'en a pas, puisqu'elle n'a pas de plage déclarée (amendement 11 point 5 : ses bornes sont tenues par le contrôle de son ensemble ; la première rédaction de ce point disait le contraire, sur un relevé faux, corrigé le 2026-11-26) ; `<CHAMP>_LENGTH` existe pour la borne de longueur d'une liste ou d'un texte ; la documentation de la dérivation dit ces règles. (d) **Précision du point 18** : la commande rend `named_constants`, les constantes que les déclarations nomment, de toute sorte ; `unverified_setting_constants` reste le nom de ce que rend la jointure de `dev.settings_coverage.check` (point 16). (e) Le §4 suit : `REGISTRY_SET` sort ; `SettingTexts`, `BoundTexts`, `texts()`, `DECL_TEXTS`, les constantes associées, `WaitMoment::ALL` et `SettingsSearch::coverage` entrent. (f) Le dédoublement des déclarations de `commands/search.rs` n'est plus quadratique (DEC-080). Lot : `levee-settings` | §3.8, §4, §9 |
| 39 | (conformité finale de `levee-base`, précision du point 34) **ce que l'aide des réglages de build refuse, et sa largeur.** Elle refuse, toujours à la compilation et toujours avec la clé, la variable et la plage : une clé qui n'est pas un nom du moteur (au moins deux segments en minuscules joints par des points, `NAME_MAX_BYTES` au plus) ; une variable qui n'est pas celle que donne la clé ; un défaut hors de ses propres bornes, quoi que donne la variable ; un texte qui n'est pas un décimal canonique (des chiffres seuls, ni signe, ni blanc, ni zéro en tête, sauf `0`) ; un nombre au-delà de 64 bits, dit au-dessus de la borne haute ; une valeur hors bornes. Rien n'est ramené dans les bornes. **La largeur** : l'aide lit en `u64` (pas de générique dans une API publique entre crates) ; une crate qui garde sa valeur compilée en `u32` ou en `usize` la lit par `value_u32()` ou `value_usize()` (`core.md` amendement 24 point 28), jamais par un `as` écrit chez elle. **Le tracé de la variable depuis la clé** (`T3DD_`, majuscules, `.` en `_`) reste à un seul endroit : quand `project.build_setting.set` (§3.13) écrira la section `[env]`, `t3dd_base` publiera la fonction qui écrit la variable d'une clé, et l'outil la lira ; rien à coder avant ce lot-là | §3.13 |
| 40 | (premier tour de relecture de `levee-settings`, zone du registre : un défaut grave et cinq moyens dans le jugement d'une source) **la règle du jugement, écrite en entier** (précision des points 35 et 38 (a), §3.8 étape 7). (a) **Ce qui se juge** : un ensemble contrôlé se juge sur **sa structure résolue, toutes les sources en place**, dans le contexte où elle vaut (le commun, un monde, un profil d'utilisateur) ; la structure se résout avec toutes les lignes de la source qui arrive, **ses sélecteurs compris** (un fichier qui pose `render.level` et un champ que ce niveau donne aussi se juge avec ce niveau), et les règles dérivées lisent la structure à venir, pas celle d'avant ; une ligne masquée par une source plus forte n'entre ni dans la structure ni dans le jugement. (b) **Quand** : chaque fois que les lignes en vigueur d'un ensemble contrôlé changent : une source arrive, change ou **perd une ligne** (un ensemble est touché par les lignes d'avant comme par celles d'après) ; une source s'en va (fichier retiré, session remise, monde ou profil d'utilisateur qui meurt) ; une plateforme **commence ou cesse** de s'appliquer (fichier neuf, conditions qui deviennent vraies ou fausses, fait qui change en marche) ; un sélecteur change le profil actif d'un groupe ; le gel. Aucun de ces chemins ne laisse en vigueur une combinaison que le contrôle refuse. (c) **Quelle ligne sort**, tant que le contrôle refuse : parmi les champs **que le refus nomme** (tous les champs de l'ensemble seulement si aucun nom rendu n'est un de ses champs), on prend ceux dont la valeur résolue vient d'une ligne et non du défaut ; sort d'abord une ligne de **la source qui arrive**, la dernière écrite **dans l'ordre du fichier** (la position d'écriture, jamais l'ordre des clés) ; si la source qui arrive n'en a aucune (elle a retiré une ligne, ou elle s'en va), sort la ligne de **la source la plus forte** parmi celles-là, et dans une même source la dernière écrite ; au gel, où tout arrive ensemble, c'est cette seconde règle qui vaut, les plateformes dans l'ordre de leur force (l'ordre où elles s'appliquent), pas celui de leurs noms. Une ligne juste d'un champ que le refus ne nomme pas ne sort jamais ; si aucun champ nommé n'a de ligne (les défauts seuls sont en cause), rien ne sort et l'erreur est celle de la déclaration, dite au gel. La boucle retire au plus une ligne par tour. (d) **Ce que devient une ligne sortie** : elle ne compte plus, **même si elle n'a pas changé depuis la version d'avant** (sa clé est résolue à nouveau : c'était le défaut grave, une ligne dite refusée gardait sa valeur) ; elle est rendue avec `setting.invalid_combination`, sa position dans son fichier, les autres réglages en cause et leurs sources, **à qui a provoqué le changement** : la réponse d'un rechargement, et aussi celle d'une naissance (`track_born`, `user_born` rendent leurs refus comme un rechargement, au lieu de les écrire au seul journal : une commande qui crée un monde avec sa scène reçoit l'erreur). (e) **Un import de session** garde, pour une ligne refusée, la valeur de session déjà en place : la suite du jugement lit cette valeur, pas celle de la source plus faible. (f) **Les réglages par clé** se jugent dans le contexte de leur source, comme les autres, et une ligne masquée n'y est pas jugée. (g) **Coût** (DEC-080) : le jugement ne tourne jamais dans une image ; il ne coûte rien quand aucun ensemble contrôlé n'est touché ; la ligne d'une clé se trouve directement (pas de parcours de toutes les lignes par champ) ; la liste des ensembles contrôlés est fixée au gel, pas recalculée à chaque source ; aucune allocation en régime établi, **prouvé par un test qui passe par le jugement** (ses fichiers touchent un ensemble contrôlé). (h) Tests, chacun vu échouer sur le code d'avant : une ligne inchangée refusée après le retrait d'une autre ; deux lignes fautives écrites dans l'ordre inverse des clés, même résultat au gel et en marche ; un ensemble à deux contraintes où seule la ligne nommée sort ; un projet incohérent à lui seul et une ligne juste du joueur, qui reste ; une plateforme qui commence à s'appliquer par chacun de ses trois chemins, et une qui cesse ; deux plateformes dont l'ordre des noms n'est pas celui de leur force ; un import de session après une ligne refusée ; un sélecteur posé dans la même source ; une naissance qui rend son refus. Lot : `levee-settings` ; `frame-L3` lit la nouvelle réponse de `track_born` | §3.8, §4 |
| 41 | (même tour, zone des commandes) (a) **`setting.schema_path` a une forme** : un chemin relatif du projet, de 1 octet à la longueur d'un chemin du moteur, sans caractère de contrôle (ni saut de ligne) : la même vérification que l'argument `path` de `setting.schema.generate`, faite à l'écriture du réglage ; sa ligne du §9 ne dit plus « — » pour ses bornes. Raison : son texte est recopié après `#:schema` en tête de chaque fichier d'auteur neuf ; vide, il laissait la directive sans chemin, et un saut de ligne y glissait des lignes TOML relues comme des valeurs. (b) **La couverture se calcule à la demande** (`setting.coverage.check` et le contrôle du gel la lisent ; un jeu livré ne la calcule pas à chaque démarrage, et un défaut fixe se lit sans être recopié : DEC-080). (c) La couverture voit une constante nommée dans une expression (`Some(CONSTANTE)`, `CONSTANTE * 2`), rend un défaut dérivé hors de ses bornes dans le résultat de la commande, et confronte un défaut à son motif. (d) Sur un système sans dossier de configuration, un jeu livré dit une fois, avec la vraie raison, que les réglages du joueur ne se gardent pas ; il n'avertit pas à chaque série de changements. (e) Le plan de `setting.schema.generate` appelé sans chemin dit le chemin qu'il écrira (`setting.schema_path`). Lot : `levee-settings` | §3.12, §9 |
| 42 | (même tour, zones de la dérivation et des fichiers) (a) **la table des machines synthétiques et `setting.machine.check` ne partent pas dans un jeu livré** (DEC-101) : elles se compilent sous l'option `author-files` (le réglage de build `setting.author_files`, §3.13 : allumée pour l'éditeur, l'outil et un jeu en développement, éteinte à la préparation d'un jeu livré), dont la description dit maintenant qu'elle porte aussi les contrôles de l'auteur ; la table est lue **une fois**, pas à chaque appel. (b) **Précision du point 36** : la table est stricte : un nom de fait inconnu, une ligne que la forme ne reconnaît pas (`os =linux`), un fait écrit deux fois dans un bloc, un second bloc `[*]` sont refusés avec le numéro de ligne et la raison ; `nom=null` garde le fait **marqué absent** (comme `--fact`), si bien qu'une machine posée par-dessus d'autres faits les retire ; un refus de `cpu.levels` dit la clé et la faute ; un test tient la règle « les cœurs disponibles ne dépassent pas ceux que la machine permet », que la table écrit maintenant à la main. (c) **Précisions du point 15** : `<CHAMP>_DEFAULT` n'est engendrée pour un défaut qui contient un opérateur que si le champ est un nombre ou un booléen (un défaut comme `Vec3::Y * 9.81`, qui ne se calcule pas dans une constante, compile toujours) ; une borne écrite que la réflexion refuse n'engendre aucune constante, pour que le refus clair de la réflexion passe le premier ; `DECL_TEXTS` est un `static` (une seule copie, une adresse sûre) ; la couverture lit une constante nommée sous une conversion (`CONSTANTE as u32`) ou un signe. (d) Le numéro de version écrit dans le fichier du joueur est `Fixed (format)` et figé par un test (point 31). Lot : `levee-settings` | §3.6, §3.13, §9 |
| 43 | (même tour, zone des tests ; précision du point 40 (d)) (a) **la forme du refus d'une naissance** : `track_born` et `user_born` gardent leur type de retour (§4) ; les lignes refusées s'y lisent par un accesseur de ce qu'ils rendent (`refused()`), vide dans le cas courant, sans allocation ; les appelants d'avant compilent sans changement, et `frame-L3` lit l'accesseur. (b) **Le contrôle d'un ensemble nomme ses champs par leur nom complet** (`task.throttle.release_factor`, jamais `release`) : c'est ce que le jugement lit pour savoir quelle ligne sort (point 40 (c)) ; un nom rendu qui n'est aucun champ de l'ensemble est une faute de la déclaration, que `setting.coverage.check` rend. (c) Les neuf tests de la liste (h) du point 40 s'écrivent avec des données qui éprouvent la règle : des lignes dans l'ordre inverse des clés, un ensemble de test à trois champs et deux contraintes, une plateforme et un import de session dans un ensemble contrôlé. Lot : `levee-settings` | §3.8, §4, §12 |
| 44 | (conformité courte de `levee-command` ; précision du point 11) **une profondeur de parcours qui change un résultat** (ce que publie un schéma, ce qu'une vérification trouve) n'est pas un coût : c'est une limite de format des types parcourus, une constante `Fixed (format)`. Le point 11 ne vise qu'une profondeur qui ne change que la vitesse ou la mémoire | §3.13 |
| 45 | (conformité courte de `levee-frame`) (a) **la dérivation ne prend ni structure imbriquée ni point dans un nom de champ** (corrige la ligne « nom » du §3.3, qui promettait qu'une structure imbriquée ajoute un segment) : un sous-domaine est un ensemble à part, et la crate réunit ses ensembles dans une structure ordinaire (`TaskSettingSets`, `FrameConductorSettings`, `EcsSettings`). (b) **`NameKey` entre dans la liste fermée des types d'un réglage** (§3.3) : la clé de nom de `t3dd_base` (un nom court, de taille fixe, rangé en place sans tas), écrite comme un texte ; un texte qui n'est pas une clé est refusé à l'écriture (`setting.wrong_type`, avec la forme attendue) ; son défaut est une constante. Raison : un réglage qui nomme un étage ou une sortie (`frame.output.phase_master`) n'a rien à interner et ne se replie pas en silence. (c) Le refus du mot `auto` pour un réglage facultatif dit comment écrire la valeur vide (`{}` dans un fichier, `null` en JSON). Lot : `levee-settings` | §3.3 |
| 46 | (conformité courte de `levee-tasks` ; précise les points 2, 7 et 16) **une borne partagée, ou que l'attribut ne sait pas dire** : une borne que deux réglages d'une même crate partagent (`task.job_slots` et `task.job_slots.least`), ou qu'une fonction de contrôle tient parce que l'attribut ne sait pas la dire (une plage à trou : `task.topology.reread_interval_ms` vaut 0, ou de 500 à 600 000), vit une fois, dans une constante `Setting bound (<clé>):` de la crate, visible dans la crate seulement ; les déclarations la nomment dans leur attribut quand il le peut, la fonction de contrôle la lit sinon ; la jointure du point 16 admet une telle constante quand la déclaration de la clé la nomme, ou quand le corps de la fonction de contrôle de son ensemble la nomme | §3.15 |
| 47 | (second tour de relecture de `levee-settings`, zone du registre ; précise le point 40) (a) **Un sélecteur qui arrive** (40 (c)) : quand la source qui arrive pose ou change un sélecteur et que le profil qu'il choisit rend faux un ensemble contrôlé, la ligne qui sort est **celle du sélecteur**, avant toute ligne des champs que le refus nomme : elle est la cause. Le profil d'avant reste en vigueur ; les valeurs du profil refusé ne sortent pas du livre, et une ligne plus forte (celle du joueur) non plus ; le refus dit le sélecteur, le profil, les champs nommés et la raison. Quand aucun sélecteur n'arrive (un profil par défaut, une source qui s'en va), la règle générale vaut. (b) **Une écriture dont la ligne sort n'a pas réussi** : la réponse d'une écriture se rend après le jugement de sa série de changements ; si la ligne écrite est sortie (un défaut dérivé qui lit le champ écrit, une valeur qui attendait un rechargement, un sélecteur refusé), l'écriture répond par le refus, jamais par `Done` avec un numéro de version. (c) **Un refus se dit là où il naît** : dans la réponse du changement qui l'a causé (l'écriture, le rechargement, la naissance), avec le fichier, la ligne et la colonne **de la ligne sortie**, qui peut être d'un autre fichier que celui qui arrive ; jamais dans les notes de la série suivante, ni dans le `refused()` d'un monde qui naît plus tard ; au gel, une valeur de profil refusée se dit avec le fichier de son profil, pas un chemin fabriqué. (d) **Le gel et la naissance passent par le chemin de la marche** (40 (b)) : après chaque ligne sortie, les ensembles que la nouvelle résolution atteint sont notés et jugés à nouveau (un défaut dérivé ou un profil d'un autre ensemble peut rendre faux un ensemble déjà jugé) ; test à deux ensembles qui se tiennent. (e) **Coûts** (DEC-080) : au gel, une ligne sortie ne relance que la résolution des clés qu'elle atteint, pas celle de tous les réglages ; la liste des ensembles à juger se tient sans recherche linéaire par ajout ; une naissance sans ligne propre à son contexte ne juge rien. (f) Une ligne commune refusée dans un seul contexte sort partout : c'est la règle (une écriture fausse dans un monde est une écriture fausse), dite dans le refus avec le contexte en cause. Lot : `levee-settings` | §3.8, §4 |
| 48 | (même tour, zone des commandes) (a) **La couverture se calcule à chaque appel, au nœud S2** (remplace le point 41 (b) et la place de `setting.coverage.check` dans la table de l'amendement 16 point 6, comme le point 38 (b) pour `setting.schema.generate`) : la commande est servie comme `setting.get` (`phase = background`) et calcule sa réponse depuis l'état du service (le défaut dérivé sur la machine, qui suit les faits ; une copie de chaque ensemble ; les contrôles mal nommés), que le catalogue publié ne porte pas ; **aucun hôte ne la calcule à son démarrage**, ni un jeu livré, ni un serveur, la CI ou un banc (le profil sans écran la calculait encore à chaque gel, et un banc qui chronomètre le gel la mesurait avec) ; seul le contrôle du gel d'un hôte de développement appelle la même fonction ; le champ facultatif du catalogue, la branche du jeu livré et son refus partent ; la commande répond juste après un `setting.fact.simulate`. (b) **Aucun code qui compilait avec la dérivation d'avant ne perd une constante** (précise le point 38 (c)) : une borne négative au bout de son type (`range(-128..=127)` sur un `i8`, le minimum d'un `i32` ou d'un `i64`) garde sa `<CHAMP>_RANGE` ; un défaut facultatif à opérateur (`Some(-4)`) garde sa `<CHAMP>_DEFAULT`. (c) `setting.schema_path` refuse tout texte que le chemin du moteur normaliserait autrement (une barre finale, `./x`, `a//b`), et chaque refus dit la vraie règle (précise le point 41 (a)). (d) L'aide sur la valeur vide (point 45 (c)) ne s'ajoute pas pour un texte facultatif, où `auto` est un texte ordinaire. (e) La recherche des constantes nommées par une déclaration ne lit pas l'intérieur d'un texte entre guillemets. (f) Les quatre blocs de la table des machines d'essai qui répètent les mêmes faits restent tels quels : la forme de la table (point 36) n'a pas de bloc qui parte d'un autre, et l'ajouter compliquerait une table d'outil lue strictement. Lot : `levee-settings` | §3.8, §3.13, §4 |
| 49 | (corrections du second tour de `levee-settings`, 2026-11-27 ; précise le point 47) (a) **Une écriture refusée publie quand même un aller-retour** : sa réponse n'a pas de numéro de version et la valeur revient à l'identique, mais la série a marqué le réglage changé puis revenu, si bien qu'une version part avec la même valeur et qu'une copie d'un monde voit le champ « changé » ; un lecteur qui réagit à la marque relit la même valeur. C'est accepté : un refus est rare, et l'éviter demanderait de garder la valeur d'avant chaque série, une copie par réglage changé à chaque écriture, sur le chemin de toutes les écritures qui réussissent. (b) **Un refus du jugement que n'attend aucune réponse de commande** (un fait de l'appareil qui change, une autorité qui impose) reste une note de sa série (`VersionOut::notes`) ; le lot de service l'écrit au journal du moteur, niveau `warn`, avec la clé, la cause et le fichier de la ligne sortie, une fois par série ; `setting.changed` part comme pour tout changement effectif. (c) **Ce que les lots lisent** : `PublishedCopies::refused()` rend le chemin puis l'erreur ; `SwapOutcome`, `WriteOutcome` et `ClearOutcome` portent `refused` (les refus du jugement ne sont plus dans les erreurs de l'échange) ; `Refusal::Judged` ; les résultats `Written` et `Cleared` des commandes portent `refused` ; `SettingsSearch::coverage()` part, `coverage_of` reste. (d) Un défaut dérivé du mauvais genre reste décrit comme hors de ses bornes : seule une faute de programmation y mène. Lot : `levee-settings` ; (b) `frame-L3` | §3.6, §3.11, §4 |
| 50 | (troisième tour de relecture de `levee-settings`, zone des tests ; complète les points 40 (b) et (c), 47 et 49 (b)) (a) **Une valeur imposée qui casse un ensemble ne reste pas en vigueur.** Une valeur imposée (par une autorité, ou par un relevé au rejeu) l'emporte sur les lignes de rang inférieur : celles qui la contredisent sortent, une à une, comme pour toute source. Mais quand plus aucune ligne ne peut sortir et que le contrôle refuse encore (la valeur imposée contre des défauts, ou contre une autre valeur imposée), **c'est l'imposition de cet ensemble qui sort** : ses valeurs d'avant reviennent (les anciennes valeurs imposées, ou aucune), et **les lignes retirées pour elle reviennent** : rien n'est retiré pour rien. Le refus est une note de sa série, avec la clé, la valeur refusée et le contrôle ; le lot de service la remet à qui a créé le monde et l'écrit au journal (point 49 (b)) : ce que fait de ce refus la couche qui impose (imposer l'ensemble entier, arrêter le rejeu, écarter le client) est à elle. Aucun chemin ne laisse donc en vigueur une combinaison que le contrôle refuse, imposition comprise : un consommateur peut tenir pour vrai ce que le contrôle garantit. Coût : l'essai et le retour ne tournent qu'à une imposition refusée ; une imposition admise et une passe sans imposition ne paient rien de plus. (b) Le manuel dit ce que fait le code : un refus se lit dans la réponse de la commande qui l'a causé ; celui d'un fait de l'appareil ou d'une valeur imposée est une note de sa série. (c) Tests : une imposition que le retrait d'une ligne répare (la ligne sort, les valeurs relues passent le contrôle) ; une imposition que rien ne répare (elle sort, la ligne du joueur est restée, les valeurs relues sont celles d'avant) ; une naissance sans scène, visée par une entrée de la ligne de commande ; le test « zéro allocation » exige aussi qu'aucun refus du jugement ne soit rendu. Lot : `levee-settings` ; la remise de la note : `frame-L3` | §3.8, §3.16, §3.17 |
| 51 | (troisième tour de relecture de `levee-settings`, zone du code ; complète les points 40 (c), 47 (c) et 49) (a) **Un champ nommé qui tient sa valeur d'un défaut dérivé nomme aussi ce que sa règle lit** : quand le refus d'un contrôle nomme un champ dont la valeur vient d'un défaut dérivé, les champs de sa liste `reads` comptent comme nommés, de proche en proche ; la ligne qui a fait bouger le défaut dérivé peut donc sortir, et l'écriture qui l'a posée est refusée au lieu de répondre « fait » avec un ensemble refusé en vigueur. S'il ne reste alors aucune ligne (les défauts seuls, ou un fait de l'appareil que lit une règle), rien ne sort : c'est l'erreur de la déclaration, dite au gel, et **en marche une note de la série le dit** (point 49 (b)) au lieu du silence. Ce calcul ne tourne que sur un refus. (b) **Une naissance ne perd pas le travail en attente** : le jugement d'un monde qui naît met de côté le travail commun en attente (des valeurs imposées à un autre monde, posées juste avant) et le remet ensuite ; il était vidé, et ces valeurs, résolues sans être publiées, n'arrivaient jamais à leur monde. (c) **Les refus d'une remise à zéro se disent** : quand la commande qui vide une source ne rend pas elle-même ces refus (la session vidée après une écriture au fichier du projet, la création d'un profil sans valeurs de plateforme), ils sont des notes de son lot, comme avant le point 47, jamais jetés. (d) **Le fichier d'une ligne sortie** n'est dit que pour une ligne qui vient d'un fichier, et c'est le sien : une ligne posée par une commande n'a ni fichier ni position ; une ligne d'un import ancien ne prend pas le nom du fichier qu'on importe. Lot : `levee-settings` | §3.8, §3.11, §3.16 |
| 52 | (corrections du troisième tour de `levee-settings` ; précise les points 50 (a) et 51 (d)) (a) **Une imposition qui sort hors de sa propre série** (une écriture, ou un fait qui change des défauts, sous une imposition déjà en vigueur) ne fait pas revenir les lignes sorties avant elle dans cette série : le retour des lignes du point 50 (a) vaut pour la série où l'imposition arrive, où elles sont gardées jusqu'à sa fin ; ailleurs le cas demande un fait qui change sous une imposition en vigueur, son effet est une ligne revenue à son défaut, et la note de la série dit chaque ligne sortie. (b) **Une ligne de session venue d'un import ancien n'a pas de fichier** : nommer le sien demanderait de garder un fichier par entrée de la session ; elle se dit sans fichier ni position, comme une ligne posée par une commande. (c) La session vidée après une écriture au fichier du projet rend ses refus dans la réponse de la commande, qui a un champ pour eux ; la création d'un profil et l'enregistrement vers un profil en font des notes de leur lot. Lot : `levee-settings` | §3.8, §3.11 |
| 53 | (quatrième tour de relecture de `levee-settings` ; complète les points 50 (a) et 51 (a)) (a) **Où se cherche l'imposition qui casse** : sur un refus où plus aucune ligne ne peut sortir, les valeurs imposées se cherchent parmi les membres de l'ensemble **et parmi les champs en cause** : ceux que le refus nomme et, de proche en proche, ceux que lisent les règles des défauts dérivés nommés (point 51 (a)), qu'ils soient ou non membres de l'ensemble. Celles-là sortent. Une valeur imposée lue par la règle d'un défaut dérivé, ou posée sur un champ que le refus ne nomme pas, restait en vigueur contre le contrôle, et la note accusait « les défauts ou un fait ». Si rien n'est retiré, c'est le cas sans ligne du point 51 (a), et sa note. (b) Quand une imposition sort, **chaque clé de l'imposition d'avant revient**, y compris celle que la nouvelle ne porte plus. (c) **À une naissance, un ensemble que rien ne répare se dit** : la note part avec les refus de la naissance, au lieu d'un effacement muet. (d) **La note « rien ne peut sortir » se dit à la fin de la série**, pour les ensembles encore refusés : jamais pour un ensemble réparé plus tard dans la même série, et une fois par état, pas à chaque passe tant qu'il dure. Lot : `levee-settings` | §3.8, §3.16 |
| 54 | (cinquième tour de relecture de `levee-settings` ; généralise le retour des lignes des points 50 (a) et 53 (a)) (a) **Une imposition qui sort, c'est comme si elle n'avait pas été posée dans cette série** : quand une ou plusieurs valeurs imposées sortent, **toutes** les lignes gardées depuis le début de la série reviennent, quel que soit l'ensemble pour lequel elles étaient sorties ; les valeurs imposées d'avant reviennent pour les clés qui sortent ; puis les ensembles touchés sont jugés à nouveau avec les impositions qui restent, qui peuvent faire sortir à nouveau des lignes : celles-là sortent alors pour une imposition en vigueur. L'état final est celui qu'aurait donné la série sans les impositions sorties : un test le compare à un registre où seules les impositions restantes sont posées. La reprise finit toujours : chaque tour retire au moins une valeur imposée. Rien de cela ne coûte hors d'un refus. Avant : une ligne du joueur sortie pour un autre ensemble à cause d'une imposition ne revenait pas quand cette imposition sortait pour l'ensemble jugé (une valeur imposée que lit le défaut dérivé d'un autre ensemble) : une ligne perdue pour rien, contre le point 50 (a). Le point 52 (a) reste : hors de la série où l'imposition arrive, rien n'est gardé. (b) **La note d'une imposition qui sort nomme chaque clé avec sa valeur**, et la valeur d'avant qui revient : jamais une suite de valeurs derrière le nom de la première clé, jamais une liste vide. (c) Un test fait passer un ensemble par refusé, juste, puis refusé à nouveau : la note est redite (point 53 (d)). Lot : `levee-settings` | §3.8, §3.16 |
| 55 | (conformité finale de `levee-settings`, 2026-11-27 ; précise les points 36, 38 (c), 40 (a), 45 (a) et 49 (a)) (a) **Une écriture directe n'a qu'un juge** : le contrôle d'avance de l'étape 7, fait sur les valeurs en marche avec la valeur écrite posée de force, disparaît ; le jugement qui suit la série (point 40 (a)) est le seul, comme pour toute source. Une écriture masquée par une source plus forte n'est donc pas jugée et répond `done` avec `setting.masked` (§3.8) ; une écriture juste sur la structure résolue, valeurs en attente d'un rechargement comprises, n'est pas refusée ; un refus garde son code et sa forme (point 47 (b)) et publie l'aller-retour du point 49 (a) ; une écriture admise dans un ensemble contrôlé paie un contrôle, pas deux. Ce contrôle d'avance existait avant `levee-settings`, qui n'y touche pas : il part dans un lot à lui, **`reglages-ecriture-directe`**, juste après. (b) **`setting.fact.list` rend un fait sous la forme que `--fact` relit**, avec tous ses champs (`cpu.levels` compris) : une réponse se rejoue telle quelle. Même lot. (c) **Précision du point 38 (c)** : `<CHAMP>_DEFAULT` existe quand le défaut est un nombre, un texte, un booléen, le chemin d'une constante ou une expression faite de ceux-là ; pas pour un appel de fonction, même constante, ni pour une structure écrite en entier, que la dérivation ne peut pas recopier dans une constante sans connaître leur type : un tel défaut se lit de la déclaration. Une borne écrite avec le suffixe de son type (`0u64`, `0.5f64`) est un nombre : la dérivation la prend comme la réflexion. (d) **Une table des machines mal formée est une erreur dite** : `setting.machine.check` la rend, avec la ligne et la raison ; jamais zéro machine en silence (point 36). (e) **Une structure imbriquée dans une déclaration** (point 45 (a)) est refusée par un message qui dit quoi écrire (l'attribut de diagnostic du langage sur le trait d'une valeur de réglage), pas par le message ordinaire du compilateur. (f) Les bits d'un type se tirent de sa constante ; une constante de borne que la crate seule lit n'est visible que dans la crate (point 46) ; la raison d'une limite de chemin dit qu'elle vaut pour tous les systèmes visés, pas pour un seul. (g) (septième tour de relecture de `levee-settings`) **Un monde qui quitte son autorité ne garde rien d'elle** : quand les valeurs imposées d'un monde sont levées (il quitte sa paire), l'imposition d'avant gardée pour la série en cours part avec elles ; sans cela, un ensemble qui casse dans le même intervalle faisait revenir (point 54) une ancienne valeur imposée dans un monde qui n'a plus d'autorité. Aucun hôte n'impose encore de valeur : le cas arrive avec le multijoueur. Test : imposer, lever dans la même série, casser un ensemble : l'état est celui d'un registre où rien n'a été imposé. Lots : `levee-settings` pour (c) à (f) ; `reglages-ecriture-directe` pour (a), (b) et (g) | §3.3, §3.8, §3.18 |
| 56 | (arrêts de l'auteur de `reglages-ecriture-directe`, 2026-11-27 ; précise le point 55 (a) et (b), l'amendement 16 point 7) (a) **L'essai à blanc d'une écriture rend le verdict de l'écriture** : il ne juge plus les valeurs en marche avec la valeur écrite posée de force ; sur la copie qu'il fait déjà, il juge l'ensemble sur la structure résolue que l'écriture donnerait : les valeurs résolues, celles qui attendent un rechargement comprises, et la valeur que rend la résolution essayée (masquée, c'est la valeur qui masque : rien ne change, et il répond `done` avec `setting.masked`) ; il refuse par `setting.invalid_combination` quand le contrôle refuse et nomme le champ écrit, ou ne nomme aucun champ de l'ensemble. Ce qu'il ne rejoue pas, et qu'il dit : une autre ligne qui sortirait à la place de celle écrite, et les défauts dérivés qui lisent le champ écrit ; le jugement de la série reste seul à les trancher. Son coût reste une copie de l'ensemble par essai, hors de la passe. (b) **Là où un refus doit tomber avant d'écrire un fichier** (`setting.project.set`, `setting.platform.set`, `setting.save` vers le projet ou la plateforme), le contrôle d'avance est celui de l'essai à blanc, la valeur posée dans sa source : une valeur que la session masque n'y est plus refusée à tort. Une seule fonction pour les deux. (c) **Le refus d'une écriture a la forme du jugement** (point 47 (b)) : c'est elle que reçoit tout appelant, avec le code `setting.invalid_combination` ; un test d'une autre crate qui attendait l'ancienne forme suit, sans rien vérifier de moins. (d) **Un fait s'écrit par la fonction voisine de celle qui le relit** (point 55 (b)) : une seule liste des clés d'un niveau, un seul écrivain de texte ; un fait absent s'écrit comme il se relit. (e) Au gel, le contrôle d'un argument de la ligne de commande avant le jugement fait double emploi, une fois au démarrage : noté, laissé. Fichiers en plus de la ligne du lot : `crates/t3dd_settings/src/commands/project.rs` (le seul contrôle d'avance), `src/file/command_line.rs` (l'écrivain d'un fait), `src/file/mod.rs` (une ligne de visibilité), `crates/t3dd_mcp/src/settings.rs` (le seul test qui attendait l'ancienne forme). Lot : `reglages-ecriture-directe` | §3.8, §3.18 |
| 57 | (conformité courte de `reglages-ecriture-directe`, 2026-11-27 ; corrige et précise le point 56 (a) et (b), l'amendement 16 points 7 et 23) (a) **Un essai à blanc posé dans une passe juge en place** : là où l'appelant tient le registre en écriture, le verdict se rend sans copie de l'ensemble ni allocation, par le tampon gardé que le contrôle de la structure résolue emploie déjà (amendement 16 point 23) ; seul l'essai fait hors de la passe, qui ne tient le registre qu'en lecture, copie l'ensemble. Une seule logique de verdict pour les deux, et une seule résolution de la valeur essayée par essai. Le test de régime établi « zéro allocation » pose un essai à blanc dans la passe. (b) **Une commande qui écrit plusieurs clés d'un fichier juge chaque ensemble une fois**, pas une fois par clé (`setting.save`), et ne copie un ensemble qu'une fois. (c) **Une valeur écrite pour une plateforme qui n'est pas celle où l'on tourne** n'entre pas dans la structure résolue ici : la commande juge la valeur seule (son type, sa plage, les sources que le réglage admet) ; l'ensemble est jugé là où le fichier se lit, sur cette plateforme ; la description de la commande et le manuel le disent. Pour la plateforme où l'on tourne, le point 56 (b) vaut en entier, et deux tests le tiennent (une valeur masquée écrite ; une vraie mauvaise combinaison refusée, le fichier non écrit). (d) **« Même verdict »** veut dire : admis ou refusé de même, avec le même code. La forme du refus peut différer : l'écriture rend le jugement de sa série (les lignes sorties), l'essai à blanc l'erreur du contrôle, puisque rien n'est sorti ; la documentation de l'essai à blanc le dit, avec ce qu'il ne rejoue pas, là où un appelant la lit (la fonction publique, le manuel). (e) **`setting.save` sans `keep_in_session`** : la valeur écrite au fichier est celle en marche, déjà jugée quand la session l'a reçue ; tant que la session la tient, le contrôle d'avance n'y ajoute rien ; ce que donne ensuite le retrait de la ligne de session est jugé par la série qui la retire. C'est voulu, et dit. (f) La valeur d'un fait listé se dit rejouable par `--fact` dans sa description ; un rang écrit une fois se lit là où il est écrit. Fichiers en plus de la ligne du lot : `crates/t3dd_settings/tests/commands_calls/host.rs` (un ensemble d'essai qui admet la source plateforme), `src/commands/forms.rs` (la description d'un champ), `docs/manual/settings.md` (l'essai à blanc, une valeur pour une autre plateforme). Lot : `reglages-ecriture-directe` | §3.8, §3.18 |
| 58 | (premier tour de relecture complète de `reglages-ecriture-directe`, 2026-11-27 ; précise les points 56 (a), (b) et 57 (b), (d)) (a) **Un `auto` est jugé comme une valeur** : l'essai à blanc d'un `auto` et le contrôle fait avant d'écrire un fichier jugent l'ensemble sur la valeur que la résolution essayée donne ; un `auto` reste parmi les valeurs essayées d'une commande qui écrit un fichier. (b) **Une valeur commune d'un ensemble qui a des champs par contexte** (par monde, par sortie, par profil d'utilisateur) est jugée, à l'essai à blanc comme avant d'écrire un fichier, dans le commun **et dans chaque contexte qui tient une copie de l'ensemble**, comme la série le fait : même verdict (point 57 (d)) ; dans une passe, par le même tampon gardé, sans allocation ; un ensemble sans champ par contexte ne paie rien de plus. (c) **Le contrôle fait avant d'écrire un fichier ne résout que ce qu'il juge** : seules les valeurs dont l'ensemble a un contrôle sont résolues et gardées, aucune quand le jugement est éteint ; chaque ensemble se trouve en une passe, sans reparcourir la liste pour chaque valeur. (d) **Une valeur qui tient le tas ne se libère pas dans la passe**, quelle que soit l'imposition qu'elle quitte : celles de l'imposition en cours partent par la même voie que celles d'avant. (e) `setting.save` vers une plateforme refuse un nom de plateforme invalide avant de juger les valeurs : l'appelant reçoit l'erreur du nom. (f) Les deux formes de l'essai à blanc (en place dans une passe, sur des copies hors de la passe) partagent la suite de leurs étapes, écrite une fois ; la vraie écriture n'en paie rien de plus. Lot : `reglages-ecriture-directe` | §3.8, §3.18 |
| 59 | (conformité courte de `core-LT5`, 2026-11-27 ; précise les points 1, 5, 16 et 46) **le contrôle ne laisse rien passer sans le dire** : (a) un appel de macro dont le contenu ne se lit pas comme des expressions (`json!`, `thread_local!`, `quote!`, un message à syntaxe propre, la garde d'un `matches!`) est lu jeton par jeton, comme le corps d'un `macro_rules!` (point 5) : jamais sauté ; (b) une borne d'intervalle écrite dans un indice (`&b[4..12]`, `&t[..100]`) n'est pas un indice au sens du point 1 : refusée ; (c) la jointure du point 16 échoue quand la couverture lit les déclarations du jeu (le point « jeu », que `core-LT6` écrit, rend les constantes que les déclarations du jeu nomment), pas à la seule présence de l'exemple : d'ici là les constantes non jointes restent dans `unverified_setting_constants`, sans échec ; elle admet une constante `Setting bound` que le corps de la fonction de contrôle de son ensemble nomme (point 46) ; deux constantes de même nom, clé et sorte dans deux modules d'une crate sont refusées ; (d) une valeur de l'outil vit une fois : la longueur de chemin, la borne de l'entier exact du JSON (celle de `dev.hardcoded.allowed_literals`), le défaut de `dev.conformity.threads` (lu de la constante de l'outil de conformité), le chemin de l'exemple du jeu ; un texte nomme un réglage sans recopier sa valeur ; (e) l'étape `settings-coverage` ne laisse pas un rapport daté par lancement (DEC-131) ; (f) **à trancher sur le compte que rend `core-LT5`** : un littéral décalé d'un littéral hors d'une constante (`1 << 20` peut être une capacité), un nombre dans un motif (`0..=63 =>`, `Some(5)`), et la liste admise dans l'initialiseur d'un `const` ou d'un `static` sans phrase `Fixed`. Ce que (a) et (b) font refuser dans le code déjà levé se lève avant la fusion de `core-LT5` (DEC-236) : par lui, sous exception nommée, si c'est une poignée ; sinon par un lot `levee-restes`. **(f) tranché le 2026-11-27, sur les comptes de `core-LT5`** (9, 33 et 229 sites dans `crates/*/src`) : le décalage reste admis comme le point 1 le dit (les neuf sites sont des masques de bits : de la structure) et les motifs restent hors de la règle (les 33 sites décodent un format : des numéros de variantes, des largeurs de types, des mois, un caractère de contrôle) ; la relecture humaine y cherche une capacité ou un seuil. **Une constante dit toujours ce qu'elle est** : un `const` ou un `static` d'un type de nombre dont l'initialiseur est un seul littéral, même de la liste admise, porte sa phrase `Fixed (<sorte>):` ou `Setting` (un compteur atomique à zéro, une valeur construite, une expression ne sont pas visés). Le lot `levee-restes` (neuf) lève ce que ce point fait refuser dans le code déjà fusionné, avant la fusion de `core-LT5`. Consigné : `dev.hardcoded.check` a l'argument facultatif `root` (la racine absolue d'un autre arbre) et rend le champ `build_settings` (chaque réglage de build, sa clé et sa variable, deux clés ne donnant jamais la même). Lots : `core-LT5` ; `core-LT6` (le point « jeu ») ; `core-L7b` (créer l'exemple ne fait pas échouer la jointure) | §3.15 |

Réglages ajoutés au §9 par les points 19 et 22 :

| Réglage | Type | Défaut et origine | Bornes | Unité | Portée ; sources ; écrivain | Prise d'effet |
|---------|------|-------------------|--------|-------|-----------------------------|---------------|
| `setting.search_page_size` | entier | 100, `machine = none` ; `reasoning:` la page de `setting.list`, qu'il remplace pour la recherche | 1 à `PAGE_SIZE_MAX` (10 000) | entrées | `global` ; projet, utilisateur, session, joueur ; auteur, joueur | `reload(host)` : l'index de recherche est figé au gel |
| `setting.schema_path` | chemin | `.t3dd/schema/settings.schema.json`, `machine = none` ; `reasoning:` un seul schéma pour tous les fichiers de l'auteur, rangé dans le dossier que le moteur tient dans le projet, à part des fichiers de l'auteur | 1 octet à la longueur d'un chemin du moteur ; chemin relatif du projet, sans caractère de contrôle (amendement 19 point 41) | octets | `global` ; projet, session ; auteur | immédiat (prochaine écriture d'un fichier d'auteur, prochain `schema.generate`) |


**Amendement 20 (2026-11-27, validé par DEC-233)** : ce que `frame.md` amendement 13 point 75 demande à ce design : le budget d'une famille de systèmes est un réglage à clé dont chaque module donne le défaut. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (`frame.md` amendement 13 point 75) **un réglage à clé peut avoir un défaut par clé** : `SettingsBuilder::declare_keys` reçoit avec chaque clé un défaut facultatif ; sans lui, la clé prend le défaut du réglage. Le gel vérifie chaque défaut contre la plage du réglage (`setting.out_of_range`, avec la clé et le module qui l'a donné) ; `setting.describe` et `setting.explain` disent ce défaut et sa provenance (le module). Toujours une valeur scalaire par clé, aucune allocation après le gel (amendement 17 point 1) ; rien de plus sur une lecture ni sur une passe où rien ne change. Les signatures se fixent par amendement au départ du lot. Test `keyed_default_per_key_is_explained`. Lot : `reglages-defaut-par-cle` (neuf), après `reglages-ecriture-directe` | §3.3, §4 |
| 2 | (au départ de `reglages-defaut-par-cle`, 2026-11-27 ; fixe les signatures du point 1, sur la proposition de son auteur) **Les signatures** : `SettingsBuilder::declare_keys(&mut self, name: &'static str, keys: &[DeclaredKey])`, une seule entrée (les onze appelants d'aujourd'hui, tous dans `t3dd_settings`, changent d'une ligne) ; `DeclaredKey { key: NameKey, default: Option<KeyDefault> }` (`plain`, `with_default`, `From<NameKey>`) ; `KeyDefault { value: SettingValue, module: ModuleName, text: &'static str }`, écrit par la macro `key_default!(module, CONSTANTE)`, qui tire la valeur et le texte de la même expression (le texte sert à la jointure de l'amendement 19 point 16 : `setting.coverage.check` rend une ligne `named_constants` par clé qui a son défaut) ; aucun générique. **Où il vit** : la valeur, dans la case de défaut que chaque clé a déjà (rien de plus sur une lecture, une écriture, un retour au défaut ni une passe où rien ne change ; aucune allocation après le gel) ; le module et le texte, avec les ensembles de clés, qui passent du constructeur à l'index des noms (`DeclIndex`) et que lisent les seules commandes qui décrivent ; un registre refait pour une autre machine (`setting.machine.check`, `setting.get` avec `facts`, `setting.profile.check`) relit les ensembles de clés dans l'index, défauts compris, ce qui corrige aussi un nom dont l'étoile est au milieu (`frame.family.*.budget_permille`), que la reconstruction d'avant ne retrouvait pas. **Les refus, au gel** : un défaut de clé hors de la plage, d'un autre type ou hors des choix (`SettingsError::KeyDefaultRefused`, qui porte le code du refus, `setting.out_of_range`, `setting.wrong_type` ou `setting.not_in_choices`, et nomme la clé et le module) ; une clé donnée deux fois dans un ensemble ; un ensemble de clés déclaré deux fois différemment (à l'identique : accepté) ; un défaut de clé sur un réglage dont le défaut suit une règle ; un ensemble de clés qui porte un défaut et sert deux réglages (`SettingsError::BadKeySet` et `KeySetFault`, sans code, comme les autres fautes de déclaration). Voulu : le défaut d'une déclaration hors de ses bornes reste signalé par `setting.coverage.check` ; celui d'une clé, donné par un autre module au lancement, est refusé au gel. **Ce que disent les commandes** : `setting.describe` gagne `default_module` (vide quand le défaut vient de la déclaration) ; `setting.source.list` dit `module <nom>` sur la rangée du défaut d'une telle clé ; « `setting.explain` » du point 1 se lit `setting.source.list`, la commande qui dit d'où vient une valeur ; rien ne change pour un réglage sans défaut par clé. **Conformité courte (2026-11-27, « conforme après retouches »)** : une faute de `declare_keys` (qui ne rend rien) sort par l'`add_set` qui suit, et toujours au gel en premier ; elle nomme l'ensemble de clés, jamais le module de l'appel qui la reçoit ; le message d'un refus au gel donne la plage admise, comme tout refus d'une valeur (REG-6) ; pour une clé qui a son défaut, `default_origin` de `setting.describe` rend le chemin de la constante qui le donne (sa raison est dans la phrase `Setting default (<clé>):` de cette constante), jamais la raison de la déclaration, qui ne vaut pas pour cette valeur ; `KeySetFault` a des champs nommés ; `key_default!` prend un chemin. Tests : `keyed_default_per_key_is_explained` et ceux de la ligne du plan. Lot : `reglages-defaut-par-cle` | §3.3, §4, §9 |
| 3 | (relevé par `reglages-defaut-par-cle` et sa conformité courte, 2026-11-27) **la dérivation apprend une clé au milieu du nom** : un réglage à clé peut placer sa clé ailleurs qu'à la fin de son nom (`frame.family.*.budget_permille`, `module.*.initial_state`) ; aujourd'hui la dérivation `Settings` met toujours l'étoile à la fin (`domaine.champ.*`), alors que le registre accepte une étoile au milieu. L'attribut de la dérivation dit où va la clé : une seule étoile, qui tient un segment entier ; toute autre forme est refusée à la compilation, avec un message qui dit quoi écrire ; un réglage dont la clé est à la fin ne change pas (aucun appelant d'aujourd'hui ne bouge). Rien ne change à l'exécution : le nom est une donnée de la déclaration, bâtie à la compilation. **Aucune déclaration à la main d'un réglage du moteur** (amendement 19 point 17) : écarté. La forme exacte de l'attribut se fixe par amendement au départ du lot, sur la proposition de son auteur. Tests : `keyed_name_with_the_key_in_the_middle`, `keyed_name_with_two_stars_is_refused` (un essai de compilation refusée). Lot neuf : `reglages-cle-au-milieu`, avant `frame-L3b` et `core-L6` | §3.3, §4 |
| 4 | (au départ de `reglages-cle-au-milieu`, 2026-11-27 ; fixe la forme du point 3, sur la proposition de son auteur) **La forme** : une clé facultative de plus dans l'attribut d'un champ, `#[setting(name = "frame.family.*.budget_permille", keys = "frame_families")]` ; admise sur un réglage à clé seulement ; le nom est écrit en entier, comme les autres noms que l'attribut porte déjà (`renamed_from`, `replaced_by`, `reads`) ; il contient une seule étoile, qui tient un segment entier ; il commence par le domaine de l'ensemble ; l'étoile ôtée, il finit par le nom du champ (une seule façon de renommer un réglage) ; sans `name`, rien ne change : la clé reste à la fin. Écartés : un chemin relatif au domaine (un auteur qui écrirait le nom entier doublerait le domaine sans aucun refus) ; un mot de position à la place d'une étoile écrite (le lecteur ne voit plus le nom). **Les refus à la compilation**, chacun avec un message qui dit quoi écrire : deux étoiles ; une étoile qui ne tient pas un segment entier ; un nom sans étoile sur un réglage à clé ; `name` sur un réglage sans clé ; un nom qui ne commence pas par le domaine ; un nom qui ne finit pas par le champ ; un segment hors de la grammaire des noms. Les anciens noms (`renamed_from`) et le remplaçant (`replaced_by`) d'un réglage à clé peuvent porter leur étoile au milieu. Une règle dérivée ne lit toujours pas toutes les clés d'un nom à étoile au milieu (déjà refusé à la compilation ; aucun design ne le demande). **À l'exécution, rien ne change** : le nom est une chaîne d'une table bâtie à la compilation. **Les tests** : les refus se vérifient dans la crate de la macro, comme tous ses refus (`derive` appelé, le texte de l'erreur lu) : `keyed_name_with_two_stars_is_refused` et un test par refus, dans `src/expand/tests/key_in_name.rs` ; le cas accepté, `keyed_name_with_the_key_in_the_middle`, dans un fichier neuf des tests de `t3dd_settings`. **Conformité courte et premier tour de relecture (2026-11-27)** : (a) ce que la phrase sur la règle dérivée veut dire : une famille de `reads` écrite par préfixe lit tout ce qui commence par ce préfixe, donc aussi les clés d'un nom à étoile au milieu ; la documentation de la dérivation et le manuel disent ce que le code admet et ce qu'il refuse, tels qu'il le fait. (b) Le remplaçant (`replaced_by`) mal formé d'un réglage à clé reçoit le même refus parlant qu'un ancien nom mal formé, pas le seul message de la grammaire. (c) Le message de refus d'un ancien nom dit où l'étoile est admise tel que le code l'admet (aussi en tête) ; le refus d'un segment hors de la grammaire nomme l'ensemble, comme les six autres. (d) La règle « où est l'étoile, que vaut le nom sans elle » est écrite une fois dans la macro, par une seule découpe du nom ; un message de refus ne se bâtit que dans le cas refusé. (e) Le test `keyed_former_name_ends_with_its_key` devient `keyed_former_name_holds_its_key_once` (son ancien nom ne dit plus la règle). (f) **Ordre des fusions** : `reglages-defaut-par-cle` d'abord (il corrige la seule lecture qui se trompe sur une étoile au milieu, `src/commands/files.rs`), ce lot ensuite ; à sa reprise de `develop`, ce lot adapte l'appel de `declare_keys` de son test, le paragraphe du manuel, et range dans un module commun des tests les deux aides que son test partage avec `tests/derive_settings.rs`. Lot : `reglages-cle-au-milieu` **Précision de la conformité finale (2026-11-27), sur (c)** : le refus d'un `name` posé sur un réglage sans clé nomme le champ et l'attribut, pas l'ensemble : l'erreur du compilateur pointe la ligne de l'attribut, qui dit où l'on est ; « comme les six autres » vaut pour la forme du texte, non pour le nom de l'ensemble. | §3.3, §4 |
| 5 | (conformité courte de `core-L7a`, 2026-11-27) **`id.session_seed` ne porte pas la marque `simulation`** : deux designs se contredisaient (le §13 point 8 (d) la voulait, `core.md` §9 ne la porte pas) ; une graine imposée par le monde qui fait foi ferait tirer les mêmes identités à deux machines. `core.md` §9 fait foi | §13 point 8 (d) |
| 6 | (premier et second tours de relecture complète de `reglages-defaut-par-cle`, 2026-11-27 ; **précise** le point 2) (a) **le contrôle d'une valeur à clé ne lit que la case de sa clé**, à l'écriture comme au gel, par la même fonction que la lecture d'un fichier : une écriture n'est jamais refusée à cause de la valeur d'une autre clé (un défaut de déclaration hors bornes n'accuse plus le module d'une autre clé) ; le contrôle d'ensemble voit toujours la liste entière, avec la valeur essayée ; le gel de K clés fait K contrôles et une seule mise à la taille de la liste (il en faisait de l'ordre de K² ÷ 2 et K réallocations) ; une écriture pendant le jeu vérifie une case au lieu de K. Tests `keyed_freeze_checks_each_cell_once` (un compte de lectures) et `declaration_out_of_bounds_does_not_accuse_a_module`. (b) **l'origine du défaut d'une clé se dit à un seul endroit** : pour une clé dont un module donne le défaut, le schéma (`x-t3dd-default-origin`), le manuel généré et `setting.describe` rendent tous le chemin de la constante, et la sorte d'origine est `constant` (la phrase `Setting default (<clé>):` de cette constante dit pourquoi) ; `setting.describe` relit le schéma, sans cas à part (exception : `src/commands/catalog.rs`, la seule origine d'une clé dans `annotate`). Test : le schéma, le manuel généré et `setting.describe` disent la même origine pour une clé qui a son défaut. (c) **tout refus au gel dit ce qui est admis**, par le texte même des commandes (une fonction rend le texte d'un refus sans le nom du réglage, lue par les commandes et par le gel) : hors bornes, hors des choix, mauvais type, au-delà de la limite de l'appareil. Test : un défaut de clé d'un autre type, et une valeur de la ligne de commande au-delà de la limite d'un fichier de plateforme, refusés au gel avec ce qui est admis. Lot : `reglages-defaut-par-cle` **Exception à (c), jugée juste au troisième tour et à la conformité finale** : une valeur de la ligne de commande qui vise un **module absent** garde son propre texte (il nomme le module et dit qu'il manque au projet) : ce n'est pas un refus de valeur, rien n'y est « admis » ou non. | §3.3, §3.8, §4 |
| 7 | (conformité finale d'`ecs-L7`, 2026-11-28) **Une origine n'a qu'une sorte, celle de son premier préfixe** (`DefaultOrigin`) : un défaut qui a à la fois une raison et une mesure à faire commence par `to_measure: <banc>`, puis donne sa raison dans le texte ; écrit dans l'autre ordre, il n'entre pas dans la liste des mesures restantes que `setting.coverage` rend et que le rapport de chaque chantier reprend (deux réglages d'`ecs.spatial` l'étaient, quatre tours de relecture ne l'avaient pas vu). Le contrôle de la couverture des réglages refuse une origine dont le texte contient le préfixe d'une autre sorte que la sienne. Lots : `ecs-L7` (ses deux réglages) ; `core-LT6` (le refus) | §3 (`origin`), C-9 |
| 8 | (second tour de la relecture complète de `core-LT5`, 2026-11-28 ; **précise** l'amendement 19 point 46 et `workspace.md` amendement 16 point 5) **Une borne tenue par une fonction de contrôle peut n'être visible que dans sa crate.** Le point 46 la veut « visible dans la crate seulement » ; écrite `pub(crate)`, sa traduction directe, elle était refusée (`setting-constant-not-public`) avec une raison fausse pour elle (« la déclaration, dans une autre crate, ne peut pas la lire » : ici c'est la fonction de contrôle de la même crate qui la lit), et le dépôt contournait le refus par `pub` dans un module privé. Le contrôle admet donc, **pour une constante `Setting bound` seulement**, `pub` ou `pub(crate)` ; une constante `Setting default` reste `pub` ; une constante de réglage sans aucun `pub`, ou `pub(super)`, `pub(in …)`, reste refusée, et le texte du refus dit ce qui est admis pour sa sorte. La jointure (point 16) dit toujours si personne ne la lit. Les deux formes déjà écrites dans le dépôt restent admises : rien n'est à reprendre dans le code fusionné. Lot : `core-LT5` (un cas admis `pub(crate)` pour une borne, un cas refusé `pub(crate)` pour un défaut, un cas refusé `pub(super)`, un cas admis `pub` dans un module privé) | §3.15 |
| 9 | (arrêt de l'auteur de `frame-L3b`, second temps, 2026-11-28) **Les notes d'une série se lisent** : `SettingsService::notes(&self) -> &[Note]`, les notes de la dernière série appliquée (un refus, une valeur ramenée), que le nœud S2 de la boucle écrit au journal ; vide quand la série n'en a laissé aucune ; aucune allocation à la lecture. Test : `the_notes_of_a_series_are_read_after_it`. Lot : `frame-L3b` (exception : dans `crates/t3dd_settings/src/commands/service.rs`, cette seule lecture et son test) | §3.11, §4 |
| 10 | (conformité courte de `frame-L3b`, 2026-11-28 ; précise le point 9 et l'amendement 19 point 49 (b)) (a) **Les notes d'une série ne se lisent qu'une fois** : `begin_lot` range les notes de la série d'avant parmi ce que le lot libère (la liste que S5 vide déjà : aucune allocation de plus) ; `SettingsService::notes()` ne rend donc que les notes d'une série fermée depuis le début du lot, et S2 les écrit au journal dès qu'il y en a ; le test `the_notes_of_a_series_are_read_after_it` gagne le cas d'un lot sans série, qui ne rend rien. (b) **Les valeurs qui attendent le rechargement d'une ressource se lisent par cible** : `SettingsService::pending_reloads(&self, target: ReloadTarget) -> &[PendingReload]`, où `pub struct PendingReload { pub track: TrackId, pub key: SettingKey, pub value: SettingValue }` porte la piste, la clé et la valeur résolue qui attend, aux types que le registre a déjà pour eux : les attentes de cette cible ouvertes par la dernière série, une lecture, sans allocation (le service garde déjà le début de chaque attente pour `setting.pending`). C'est ce qui permet à la boucle de recharger la ressource avec la valeur neuve, puis de pousser `Reloaded` : la valeur ne devient celle qui tourne qu'au lot où elle prend effet, jamais avant (`frame.md` amendement 13 point 98 (b)). Test `the_pending_values_of_a_target_are_read_after_the_series`. Lot : `frame-L3b`, par exception sur `crates/t3dd_settings/src/commands/service.rs` | §3.11, §4 |
| 11 | (premier tour de la relecture complète de `frame-L3b`, 2026-11-29, un défaut grave ; **précise** le point 10 (b)) **Une attente qui change ou qui finit se dit aussi.** `pending_reloads` ne rendait que le début d'une attente, avec la valeur de ce moment ; deux cas échappaient à son lecteur, qui rechargeait alors la ressource avec une valeur périmée, sans aucun message : une valeur qui attend et qu'une écriture change (le registre gardait l'attente sans rien émettre), et une attente qui finit dans un lot suivant (la valeur revenue à celle qui tourne, ou l'attente close). `PendingReload` devient `{ pub track: TrackId, pub key: SettingKey, pub value: Option<SettingValue> }` : `Some(valeur)` pour une attente qui commence ou dont la valeur change, `None` pour une attente qui finit sans rechargement ; le registre dit aussi le changement d'une valeur qui attend toujours ; le service rend ces trois cas dans la liste de la cible, dans l'ordre des écritures : toujours une lecture, sans allocation. La liste des valeurs relâchées ne reçoit que ce qui tient de la mémoire, par l'aide du registre qui écarte déjà les nombres (`release_into`, en `pub(crate)`). Tests : `a_value_written_then_put_back_ends_its_pending_reload`, `a_value_written_twice_tells_its_last_pending_value`. Lot : `frame-L3b` ; exception sur `crates/t3dd_settings/src/registry/**` pour ces seules lignes | §3.11, §4 |
| 12 | (2026-11-29 ; demandé par `presentation.md` §13.6, validé par DEC-251) **les faits des écrans et de l'accessibilité** : faits neufs de la famille `display.*` (§3.6), écrits par le module `window` : `display.count` (entier), `display.max_refresh_hz` (la plus haute cadence des écrans lus, que lit la règle de `gpu.timing.history_images`), `display.any_hdr` (booléen), `display.any_variable_refresh` (booléen). Le module `window` est l'auteur des faits `platform.a11y.*` (§3.4, §3.19), avec un fait de plus : `platform.a11y.screen_reader` (booléen : un lecteur d'écran est actif). Les lignes et profils d'un joueur sont des `SettingList<SettingText>` de portée `user`, adressées par profil : aucune forme neuve. Lots : ceux de `presentation.md` qui écrivent ces faits (`fenetre-L1`, `fenetre-L2`) | §3.4, §3.6, §3.19 |
| 13 | (2026-11-29 ; `core.md` amendement 25 points 20 (e) et 22 (c) ; lot `reglages-borne-fait`) **Une borne qui est un fait de la machine est une limite de l'appareil** (§3.6, « Limites ») : elle n'a pas de règle à elle ; elle vient d'un fait que la déclaration nomme au lieu d'une ligne `[limits]` d'un fichier de plateforme, et suit tout ce que le §3.6 et le §3.8 disent d'une limite. **(a) La déclaration** : une clé de plus dans l'attribut d'un champ, `#[setting(…, fact_limit(max = "memory.allowed_bytes"))]`, `min = "…"` aussi, un côté au moins, chacun une fois au plus ; chaque côté nomme un fait entier (grammaire des noms, sans `*`). La plage déclarée (`#[reflect(range(..))]`) reste la borne de toujours, celle du schéma, des constantes `<CHAMP>_RANGE` et des arguments : le fait ne fait que la resserrer sur cette machine. Refusés à la compilation, chacun avec un message qui dit quoi écrire : `fact_limit` sans côté ; un côté donné deux fois ; un nom hors de la grammaire ou une famille ; sur un réglage à clé (aucun design ne le demande) ; sur un réglage fixé par le build. La dérivation écrit `<Ensemble>::DECL_FACT_LIMITS: &'static [FactLimit]` (les seuls champs qui en déclarent une, dans leur ordre), que rend une méthode neuve du trait, `SettingSetValue::fact_limits(&self) -> &'static [FactLimit]`, vide par défaut : la voie de `DECL_TEXTS` et de `texts()` (amendement 19 point 38 (c)), pour que les déclarations écrites à la main compilent sans changement. `pub struct FactLimit { pub field: FieldIndex, pub min: Option<&'static str>, pub max: Option<&'static str> }`, sans générique. Au gel, le registre les lit une fois par ensemble et refuse, par `SettingsError::BadFactLimit { setting: &'static str, fact: &'static str, fault: FactLimitFault }` (`FactLimitFault::{UnknownFact, NotANumber}` ; sans code, comme les autres fautes de déclaration), un fait que le catalogue des faits (`KNOWN_FACTS`) ne connaît pas, ou un réglage qui n'est pas un nombre (entier, réel, ou leur forme facultative). Il range la table `(SettingKey, FactLimit)`, triée, figée au gel, dans l'index des noms (`DeclIndex::fact_limit(key) -> Option<&FactLimit>`), que lisent le registre, le schéma, `setting.describe` et le registre refait pour une autre machine (`setting.machine.check`, `setting.get {facts}`, `setting.profile.check`, qui bornent alors par les faits donnés). **(b) La valeur de la borne** : lue sur le fait comme une condition d'un fichier de plateforme le lit (`FactValue::as_number`, et l'entier exact quand le fait est un entier) ; mise dans le genre du réglage, arrondie vers l'intérieur (un réel sous un entier : `max` à l'entier inférieur, `min` au supérieur) ; ramenée dans la plage déclarée : elle resserre, n'élargit jamais, ne vide jamais la plage (un fait sous le minimum déclaré donne le minimum). Elle se fond avec les limites des plateformes qui s'appliquent par la même fonction, côté par côté, la plus étroite gagne (`narrow`), au seul endroit où les limites se font (`apply_platforms`) : au gel (`reshape`), et à chaque changement de fait (`facts_changed`, qui l'appelle déjà). **(c) Chaque côté dit d'où il vient** : la limite interne devient le type public `DeviceLimit { pub min: Option<(SettingValue, LimitOrigin)>, pub max: Option<(SettingValue, LimitOrigin)> }`, avec `pub enum LimitOrigin { Platform { platform: u16, at: FilePosition }, Fact { name: &'static str, value: SettingValue } }` (la valeur du fait telle que lue, avant l'arrondi) ; cela corrige aussi deux plateformes dont l'une donne le minimum et l'autre le maximum, qu'une seule origine par limite confondait ; `ProvenanceRow::limit` devient `Option<DeviceLimit>` ; deux limites qui ne diffèrent que par la ligne de leur fichier ne font rien résoudre de nouveau, comme aujourd'hui. **(d) Le refus à l'écriture** : le code existant `setting.beyond_device_limit` (même sens : la valeur passe ce que cet appareil permet ; un client qui le traite déjà n'a rien à apprendre) ; `Refusal::BeyondDeviceLimit { min: Option<SettingValue>, max: Option<SettingValue>, origin: LimitOrigin, value: SettingValue }`, l'origine du côté franchi et la valeur refusée ; le message dit la valeur, le fait, sa valeur sur cette machine, la plage admise ici et où relire les faits (`34359738368 is past what this machine allows: memory.allowed_bytes is 17179869184 here; it admits 67108864 to 17179869184 (setting.fact.list)`) ; pour une limite de plateforme, la valeur, le fichier et la ligne. Les écritures, toutes par l'étape 5 du §3.8 : une commande (`setting.set`, `setting.user.set`) est refusée ; une commande qui écrit un fichier d'auteur (`setting.project.set`, `setting.save`, `setting.platform.set` de la plateforme où l'on tourne) est refusée par son contrôle d'avance (point 56 (b)), et le fichier n'est pas écrit ; pour une autre plateforme, rien (point 57 (c) : la valeur seule) ; la ligne de commande (`--set`) est refusée à la fin du gel (`check_command_line`, `SettingsError::CommandLine`) : l'hôte ne démarre pas ; l'essai à blanc rend le même verdict. **Une valeur lue n'est pas une écriture** : celle d'un fichier du projet, d'une plateforme, d'une scène, du joueur, d'un import de session, gardée dans sa source, est ramenée à la limite à la résolution, avec `setting.clamped` (note du gel, provenance), comme pour une limite de plateforme aujourd'hui ; une valeur de profil suit `setting.profile_limit_policy` ; `setting.strict_files` ne l'arrête pas, ce n'est pas une ligne refusée : la CI ne tourne pas sur la machine du joueur (DEC-148), un projet réglé pour 32 Gio ne casse pas sur un exécutant de 8 Gio ; ce que donne un projet sur une petite machine se lit par `setting.machine.check`, qui liste les valeurs ramenées par machine synthétique. **(e) Un fait absent** (ou qui n'est pas un nombre) **ne borne rien** : la plage déclarée seule, comme un fait absent ne tient aucune condition de plateforme (§3.6) ; la façade réunit les faits avant le gel, donc « pas encore lu » au gel est « absent » ; aucune écriture n'est jugée contre une limite avant `reshape`, la ligne de commande l'est après ; un fait qui arrive en marche est un changement (point f) ; `setting.describe` dit la borne déclarée et que le fait manque. Pour les quatre réglages de la mémoire, la façade refuse déjà de démarrer sans la mémoire permise (`core-L7a`). **(f) Le fait qui change** : la règle des faits du §3.6 telle quelle. Une baisse (`Means::MoreIsMore` : moins de mémoire) s'applique tout de suite ; une hausse attend `setting.fact_settle_ms`. `apply_platforms` refait les limites et ne marque que les réglages dont une borne a bougé ; la passe les résout de nouveau. Une valeur rangée au-delà de la borne neuve **reste dans sa source** et la valeur effective est la borne ; `setting.fact.changed`, puis `setting.changed` (cause `fact`) pour chaque valeur effective changée ; un réglage à rechargement attend le sien comme pour tout changement ; le contrôle d'un ensemble juge la structure ramenée (amendement 19 point 40). Quand le fait remonte, la valeur rangée revient d'elle-même (§3.7 : rien n'est jeté). `setting.fact.simulate` passe par le même chemin. **Ce qui est dit, pour toute limite, de plateforme ou de fait** : quand une valeur passe, hors du gel, de « dans la limite » à « ramenée » (un fait qui baisse, une plateforme qui commence à s'appliquer, un fichier relu), la série porte une note `setting.clamped` (la clé, le contexte, la valeur rangée, la limite et son origine), une fois par passage et par contexte, jamais à chaque série tant que cela dure ; le lot de service l'écrit au journal comme toute note d'une série (amendement 19 point 49 (b), amendement 20 point 10 (a)) ; jusqu'ici seul le gel la donnait. **(g) Ce que voient les lectures** : `setting.get` rend la valeur effective (ramenée), `limit` (chaque côté avec son origine : `max 17179869184 (fact memory.allowed_bytes)`, `min 1024 (platform low_end, line 12)`) et `clamped` ; `setting.source.list` de même, la valeur rangée restant parmi les candidats ; `setting.describe` : `limit_min` et `limit_max` sont les limites de cet appareil ici, de plateforme ou de fait, et gagne `limit_min_from`, `limit_max_from` (l'origine de chaque côté, en texte) et `fact_limits` (la déclaration, `max: memory.allowed_bytes`, dite même quand le fait manque) ; le schéma publié reste figé, sans valeur vivante (amendement 16 point 1) : `minimum` et `maximum` restent la plage déclarée, et l'annotation `x-t3dd-fact-limit` (`{"max": "memory.allowed_bytes"}`) dit le fait ; `schema_matches_validation` tient une borne de fait comme une limite de l'appareil (une valeur que le schéma admet peut être refusée sur une machine) ; le manuel généré dit `At most the fact memory.allowed_bytes of the machine` ; un paragraphe de `docs/manual/settings.md` dit qu'une limite vient d'un fichier de plateforme ou d'un fait, et ce qu'elle fait à une écriture, à une valeur lue et quand le fait change. **(h) Le coût** (DEC-080, DEC-130) : une lecture de réglage, rien (un champ) ; une passe où rien ne change, rien ; une écriture, rien de plus (le contrôle de limite, une recherche dichotomique et une comparaison, existe déjà pour toute écriture directe) ; une résolution, rien de plus (elle borne déjà par la limite) ; un changement de fait, un parcours de la table des bornes de faits (figée au gel, quatre lignes aujourd'hui) avec une recherche du fait par nom chacune (table triée), sans allocation : la réserve de la table des limites est faite au gel pour les bornes de faits ; la note seulement au passage d'un réglage à « ramené ». Le gel : une lecture des bornes par ensemble. **(i) Un défaut ne dépasse jamais sa borne de fait** : la règle d'un défaut dérivé qui a une borne de fait lit ce fait et s'y tient ; un défaut ramené est une faute de la règle, que dit la note du gel et que refuse le test des machines synthétiques. Pour cela, la règle de `memory.budget.class_cap_bytes` lit aussi `memory.allowed_bytes` et rend le plus petit des deux (le budget, qui prend déjà le plus petit de la mémoire permise et du plafond, ne change pas) ; les trois autres s'y tiennent déjà (une part de la mémoire permise, sous un plafond ; le plus petit de la mémoire permise et du plafond). **(j) Les quatre réglages** : `memory.pressure.available_warning_bytes`, `memory.budget_bytes`, `memory.budget.class_cap_bytes` (forme facultative : la valeur vide passe) et `history.max_total_bytes` déclarent `fact_limit(max = "memory.allowed_bytes")` ; leur plage déclarée garde `MEMORY_BYTES_HIGHEST` en haut ; leur description redevient « bornée à la mémoire permise » : `At most the memory allowed to the process (memory.allowed_bytes): a write past it is refused; a value read past it, from a file or because the fact fell, is brought to it, and said.` ; les phrases que `core-L7a` avait écrites pour dire le dépassement (`taken as written, neither brought back nor refused` et leur suite) sont retirées ; le contrôle de `t3dd_command` garde sa borne haute ouverte pour `history.max_total_bytes` : la valeur lui arrive bornée par le registre (amendement 19 point 14). `memory.pressure.available_critical_bytes` n'en a pas besoin : le contrôle de son ensemble le tient sous le seuil d'alerte (`core.md` amendement 25 point 20 (d)). **(k) Les tests**, chacun pour une règle, aucun ne dépendant d'un délai (l'heure est donnée au registre, jamais attendue) : dans `t3dd_settings`, `a_write_past_a_fact_limit_is_refused_with_the_fact` (commande et session : le code, la valeur, le fait, sa valeur, la plage), `a_dry_run_past_a_fact_limit_gives_the_same_verdict`, `a_command_line_value_past_a_fact_limit_stops_the_freeze`, `a_file_value_past_a_fact_limit_is_kept_and_brought_within` (au gel, une note `setting.clamped`, aucune erreur de fichier, la valeur toujours dans sa source), `a_profile_value_past_a_fact_limit_follows_the_policy` (`clamp` et `refuse`), `a_fact_that_falls_brings_the_value_down_at_once_and_says_it` (cause `fact`, une note au passage, aucune à la série suivante), `a_fact_that_rises_gives_the_value_back_after_the_settle_time`, `an_absent_fact_bounds_nothing_until_it_comes`, `a_fact_limit_and_a_platform_limit_keep_each_their_origin` (le minimum d'une plateforme, le maximum d'un fait : chaque refus nomme le bon), `a_fact_below_the_declared_range_never_empties_it`, `a_fact_limit_on_an_unknown_fact_or_a_non_number_is_refused_at_freeze`, `a_fact_change_that_moves_a_limit_allocates_nothing` (sans passage à « ramené »), `a_platform_limit_that_starts_to_apply_says_the_clamp` (la note vaut pour toute limite), `fact_limit_is_declared_by_the_derivation`, `describe_get_and_schema_say_a_fact_limit`, `project_set_past_a_fact_limit_writes_no_file`, `machine_check_lists_values_brought_within_a_fact_limit` ; `pass_allocates_nothing_in_steady_state` pose aussi une écriture admise sur un réglage à borne de fait ; dans `t3dd_settings_macros`, un refus par test : `fact_limit_without_a_side_is_refused`, `fact_limit_side_given_twice_is_refused`, `fact_limit_naming_a_family_is_refused`, `fact_limit_outside_the_grammar_is_refused`, `fact_limit_on_a_keyed_setting_is_refused`, `fact_limit_on_a_build_setting_is_refused` ; dans `t3dd_engine`, `memory_settings_past_the_allowed_memory_are_refused` (par le vrai programme, la mémoire permise donnée par `--fact`) et `memory_defaults_stay_within_the_allowed_memory_on_every_synthetic_machine`. **(l) Lot** : `reglages-borne-fait`, après `core-L7a` (les quatre déclarations) et `frame-L3b` (qui tient des lignes de `registry/**` par exception, point 11) fusionnés ; ses fichiers sont ceux de sa ligne de `docs/plan/P1-lots.md` | §3.3, §3.6, §3.7, §3.8, §3.11, §3.14, §4, §9, §12 |
| 14 | (`ecs.md` amendement 31 point 36 ; **précise** le §3.13 et l'amendement 19 points 10 et 34) **un réglage de build qui ne règle que la compilation** : `reflect.pattern.program_capacity` borne le travail de la dérivation et la taille qu'un motif peut avoir ; rien à l'exécution ne le lit. Il garde la forme d'un réglage de build numérique : une seule déclaration, lue à la compilation par la crate de la macro et par la crate qui publie la valeur compilée, par le même fichier ; la règle « la frontière entre chaud et build se mesure » ne s'y applique pas, comme pour `setting.author_files`. Un réglage qui ne servait qu'à tailler la pile d'une vérification (`reflect.pattern.kept_on_stack`, `reflect.pattern.stack_room_bytes`) ou un tableau qu'elle n'a plus (`reflect.pattern.interval_capacity`) est retiré, pas gardé sans effet | §3.13 |
| 15 | (corrections du second tour de `frame-L3b`, 2026-11-29 ; **précise** le point 11) **la fin d'une attente se dit quelle que soit sa fin** : `None` dit qu'une attente a fini, qu'elle finisse sans rechargement (la valeur revenue à celle qui tourne, l'attente close), par le rechargement lui-même, ou par le retrait de son contexte ; le point 11 ne nommait que la première. Lot : `frame-L3b` | amendement 20 point 11 |
| 16 | (demandé par `core.md` amendement 25 point 36, 2026-11-29) **la crate publie la liste de ses ensembles** : `t3dd_settings::SETTING_SETS`, une constante `&[&SettingSetDecl]` (les ensembles `setting.*` que la crate déclare), que `declare_sets` parcourt : une seule liste, lue par l'hôte qui inscrit ces ensembles et par l'essai qui vérifie que chacun l'est une fois. Rien ne change à l'exécution. Lot : `core-L7a` | §4, §9 |

**Amendement 21 (2026-11-29, validé par DEC-233)** : ce que les arrêts de l'auteur de `core-L6` (la crate des modules) demandent à ce design (`core.md` amendement 25 points 37 à 53) : les copies publiées d'un module vivent avec le monde, un seul preneur des ensembles changés par lot, un défaut de clé venu du manifeste d'un module, un ensemble changé lu par son rang. Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : non conforme** (avec `core.md` amendement 25 points 37 à 53 : quatre bloquants, treize majeurs) ; un architecte reprend ces lignes : seul ce que la reprise confirme se code. **Repris le 2026-11-29 : `core.md` amendement 25 points 56 à 84.**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (A9 de `core-L6`, 2026-11-29 ; `core.md` amendement 25 point 50) **retire** l'exigence « copies publiées insérées au `start` d'un module et retirées à son `stop` » (§14, ligne `core-L6`) ; dans le tableau du §3.9, la ligne « un module démarre » devient « un module démarre : rien à insérer, ses copies sont dans chaque monde depuis sa naissance ; `install` les lit » ; au §6, la durée de vie des copies publiées devient « tant que le monde vit » | §3.9, §6, §14 |
| 2 | (`core.md` amendement 25 point 46) **un seul preneur de `take_changed_sets` par lot** : dans un hôte qui a des pistes, le nœud S3 ; dans la boucle de service sans piste (`core-L7a`), cette boucle. Aucun changement de code du service | §3.10, §4 |
| 3 | (`core.md` amendement 25 point 42) **le défaut d'une clé peut venir du manifeste d'un module** : texte d'origine `manifest: <clé du manifeste>` (ici `manifest: initial-state`), avec le module dans `KeyDefault::module` ; `setting.coverage.check` ne cherche pas de constante pour une telle clé et la range sous la sorte « manifeste » ; le schéma, le manuel généré et `setting.describe` disent la même origine. Lot : `core-L6`, exception sur le seul fichier de `t3dd_settings` qui fait la jointure des défauts de clé (l'auteur le nomme) | §3.3, §3.15 |
| 4 | (`core.md` amendement 25 point 46, performance) `SettingsRegistry::changed_set(&self, rank: usize) -> Option<(&'static SettingSetDecl, &FieldBits, &dyn SettingSetValue)>` : un ensemble changé par son rang, une lecture, sans parcours. Test `a_changed_set_is_read_by_its_rank`. Lot : `core-L6`, exception sur `crates/t3dd_settings/src/registry/mod.rs`, cette seule lecture | §4 |

**Amendement 22 (2026-11-29, validé par DEC-233)** : ce que la reprise du contrat des modules demande à ce design (`core.md` amendement 25 points 56 à 67) : un module peut fournir un fait ; un compteur de génération des faits. Conformité de ces lignes à faire. Le statut et le bloc « Validation » ne changent pas. **Conformité du 2026-11-29 : non conforme, mais proche** (`core.md` amendement 25 point 86) : retouches chez un architecte. **Retouche versée le 2026-11-29 : point 6.** **Points 7 à 9 versés le 2026-11-29.** **Point 10 versé le 2026-11-30.** **Point 11 versé le 2026-11-30.** **Point 12 versé le 2026-11-30.** **Point 13 versé le 2026-11-30.** **Point 14 versé le 2026-11-30** (`FactSet::clear`).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (B4 ; **précise** §3.6) **Le fournisseur d'un fait peut être un module** : `KnownFact::provider` porte alors le nom du module (`gpu`, `window`) ; la ligne qu'un design de P2 ajoute à `KNOWN_FACTS` le nomme. Un module publie ses faits par `FactOutbox` (`core.md` amendement 25 point 59) et la façade les remet au registre en `SettingsEntry::Facts`, comme les siens. Rien ne change dans le registre | §3.6 |
| 2 | (B4) `SettingsRegistry::facts_generation(&self) -> u64` : un compteur, augmenté quand une entrée de faits change au moins une valeur, faits mûris compris (`setting.fact_settle_ms`). Une lecture, rien de plus à l'application qu'une addition quand une valeur change. Essai : `facts_generation_moves_only_on_a_change` (fichier d'essai neuf `crates/t3dd_settings/tests/facts_generation.rs`). Lot : `core-L6`, exception sur `crates/t3dd_settings/src/registry/mod.rs` et sur le seul endroit qui applique une entrée de faits (`registry/engine.rs`) | §3.10, §4 |
| 3 | (m4 ; **précise** l'amendement 20 point 6 (b) et l'amendement 21 point 3) Pour une clé dont le défaut vient du manifeste d'un module, la sorte d'origine est `manifest`, et non `constant`. Le schéma, le manuel généré, `setting.describe` et `setting.coverage.check` disent cette sorte, et la jointure `named_constants` ne cherche pas de constante pour elle. La clé `initial-state`, désormais exigée, fait passer le format du catalogue des modules à `t3dd.modules.v2` ; un catalogue `v1` est refusé avec la commande qui le régénère. Essai : `a_manifest_key_default_needs_no_constant` (`tests/key_default_from_manifest.rs`). Lot : `core-L6`, exceptions de `core.md` amendement 25 point 84 | §3.3, §3.15 |
| 4 | (M7 ; **remplace** l'amendement 21 point 1, l'exigence revient) Le §3.9 (« un module démarre » : la façade insère les copies de ses ensembles), le §5, le §6 (« tant que le module est allumé et le monde vivant ») et le point 5 d'« Attendu de `core.md` » **restent** tels qu'ils étaient avant l'amendement 21. Le registre gagne `published_copy(&self, track: TrackId, set: &'static SettingSetDecl) -> Box<dyn SettingSetValue>` (une allocation, hors d'un pas). `track_born` ne rend que les copies du socle et des modules allumés (`set_module_on`). L'étape 1c saute, pour un ensemble, une version dont le monde n'a pas la copie. Essais : ceux de `core.md` amendement 25 point 75. Lot : `copies-modules` | §3.9, §5, §6 |
| 5 | (M9) la lecture par rang `SettingsRegistry::changed_set` (amendement 21 point 4) a son essai dans `crates/t3dd_settings/tests/changed_set_by_rank.rs` (neuf) | §4 |
| 6 | (M5 ; **précise** l'amendement 22 point 1) `name_matches` et `known_fact` (`fact.rs`) deviennent publiques : la règle des noms de faits et des familles n'est écrite qu'ici. Les lignes de `KNOWN_FACTS` d'un module sont écrites par le lot du module qui les fournit (`core.md` amendement 25 point 96). Lot : `core-L6` (la visibilité) | §3.6, §4 |
| 7 | (M8 ; **précise** le point 6) `known_fact` cherche d'abord un nom exact, puis la famille au plus long préfixe. Coût : une passe sur une table statique, que le nom exact arrête ; la famille au plus long préfixe vue jusque-là est gardée, la dernière de deux aussi longues, à la déclaration et à la publication. Essai : `an_exact_fact_wins_over_its_family`. Lot : `core-L6` | §3.6 |
| 8 | (m7 du contrat ; **précise** `core.md` point 98 (c)) `FactSet::members<'a>(&'a self, pattern: &'a str) -> FactMembers<'a>` : un itérateur concret sur la plage triée des membres d'une famille, trouvée par recherche dichotomique. Seul un motif qui finit par `.*` est une famille, comme pour `name_matches` ; tout autre motif est un nom exact. L'empreinte d'une famille coûte alors ses membres, pas tous les faits. Lot : `core-L6`, exception sur `crates/t3dd_settings/src/fact.rs`. Essai : `family_members_are_its_range` | §3.6, §4 |
| 9 | (mineur 12 de la première relecture de l'hôte ; **précise** le point 3) le refus d'un catalogue `t3dd.modules.v1` donne la commande qui le régénère, mot pour mot : `t3dd project.module.export_catalog`. Lot : `core-L6`, `crates/t3dd_project/src/catalog.rs`. Essai : `an_old_catalog_names_its_regeneration` | §3.3 |
| 10 | (`core.md` amendement 25 point 214 ; **précise** le §4) `SettingsRegistry::set_count(&self) -> usize` entre au §4 : le nombre de jeux du registre figé, lu une fois par l'hôte au lancement de la recette, pour réserver le tampon des rangs (`core.md` amendement 25 point 199) ; rien par image ni par pas. Lot : `core-L6`, par exception sur `crates/t3dd_settings/src/registry/mod.rs`, déjà écrite | §4 |
| 11 | (`frame.md` amendement 21 point 38 ; **précise** le §4 ; règle : aucun doublon) `CpuLevel::units_in_use(&self) -> u32` entre au §4 : les unités du niveau que le processus a le droit d'employer, le plus petit de `available` et de `max`. C'est le seul endroit du test « niveau en usage » que `t3dd_ecs`, `t3dd_tasks` et `t3dd_frame` écrivaient chacun. **Coût** : aucun (une comparaison, en ligne). Lot : `frame-L4`, par exception sur `crates/t3dd_settings/src/fact.rs`, `crates/t3dd_ecs/src/settings/world.rs` et `crates/t3dd_tasks/src/commands/settings.rs` (les lignes de ce test : dans `world.rs`, la recherche de `frame_level_l1d` ; dans `commands/settings.rs`, le filtre de `levels_in_use` et le `cores` de `topology_of_facts`, qui est le même calcul ; `given_topology` de `t3dd_engine` garde `available` tel quel, car il refuse un niveau dont `available` passe `max`). Essai : `units_in_use_is_the_least_of_available_and_max`, dans le module d'essais de `fact.rs` (un niveau à `available` sous `max`, égal, au-dessus, et à zéro) | §4 |
| 12 | (conformité du point 11 ; **précise** le §4 et le §3.20) `CpuLevel` et `CpuLevel::units_in_use` entrent au bloc du §4 ; le point 11 dit les lignes que la méthode remplace et ce qui ne change pas (`given_topology` de `t3dd_engine` garde `available` tel quel) ; l'essai vit dans le module d'essais de `fact.rs` ; le §3.20 dit le défaut de `frame.publish.threads` par les unités en usage. Dans `fact.rs`, que quatre lots non fusionnés touchent aussi, la méthode s'écrit près de `CpuLevel`, et celui qui fusionne après l'autre garde les lignes de chacun. **Coût** : aucun. Lot : `frame-L4` | §3.20, §4 |
| 13 | (corrections du second tour de relecture de `core-L6` ; **précise** les points 7 et 8) La recherche d'un fait connu lit sa table une seule fois (point 7) ; `FactSet::members` prend un motif de toute durée de vie, et seul un motif qui finit par `.*` est une famille (point 8). **Coût** : en moins (une passe au lieu de deux). Lot : `core-L6` | §3.6, §4 |
| 14 | (demandé par `core.md` amendement 25 point 236 (e)) **`FactSet::clear(&mut self)`** : vide l'ensemble de faits en gardant la place qu'il a réservée (ses noms et ses valeurs partis, sa capacité gardée) ; `FactSet` n'a pas de génération ; vider une boîte ne change aucun fait, et `SettingsRegistry::facts_generation` ne bouge pas. Sert à l'hôte des modules, qui rend à une boîte copiée son ensemble vidé : une republication n'alloue plus la table de la boîte ; ses noms s'allouent encore, au fil du module, hors d'une image. Lot `core-L6` (exception de fichier : `crates/t3dd_settings/src/fact.rs`). Coût : aucun | §4 |

**Amendement 23 (2026-11-30, validé par DEC-233 et DEC-270 après sa conformité)** : ce que la réponse du mainteneur à la question 11 de `commandes.md` (DEC-270 : une action qui ne peut pas s'annuler est permise, avec un avertissement et un accord ; **là où garder de quoi revenir coûte peu, le moteur le garde**) et la règle de `commandes.md` amendement 43 (points 60, 62, 67, 69, 73 : une seule définition de « destructrice », celle de l'indice MCP ; chaque commande destructrice déclare son retour, `way_back`) demandent à ce design ; avec la troisième conformité de ces amendements (M3). Il balaie la colonne « Destructrice ? » du §9, toutes les commandes `setting.*` et `project.build_setting.*` ; **ce point fait foi pour la colonne**. Aucune commande de ce design n'est sans retour. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Les écritures de fichier** (« non (récupérable : copie gardée) » se lit « **oui** », la copie étant le retour) : `setting.user.set`, `setting.user.clear`, `setting.project.set`, `setting.project.clear`, `setting.platform.set`, `setting.platform.clear`, `setting.profile.create`, `setting.profile.set`, `setting.profile.clear`, `setting.profile.remove`, `setting.platform.create`, `setting.platform.remove`, `setting.platform.match.set`, `setting.platform.match.clear`, `setting.platform.order.set`, `setting.user.remove`, `setting.file.migrate`, et, sur un fichier qui existe, `setting.user.create`, `setting.export {path}`, `setting.file.merge {out}`, `setting.schema.generate`, `project.build_setting.set` : `undo = recoverable`, `undone_by = "backup.restore"` (la copie gardée par `replace_files`, son rang rendu par le résultat ; un fichier de réglages remis par `backup.restore` est relu par le registre, §9, « ce que déclenche la remise d'un fichier de réglages »). `setting.save` : la copie du fichier visé, et, sans `keep_in_session`, les valeurs retirées de la session, rendues par le résultat ; `undone_by = result` (`backup.restore`, puis `setting.import` des valeurs rendues) | §9 |
| 2 | **Les valeurs de la session** (un retour qui coûte peu : une valeur) : `setting.set` rend la valeur de session d'avant ou « absente » ; `setting.clear` rend la valeur retirée ; `undone_by = result` (`setting.set` de la valeur d'avant, ou `setting.clear` quand elle était absente). `setting.import` rend, pour chaque réglage touché, sa valeur de session d'avant ou « absente » ; `undone_by = result` (`setting.import` de cet ensemble ; une valeur « absente » s'y lit comme un retrait de la session `[à vérifier au départ du lot : la forme d'import qui retire]`). Le coût : les valeurs d'avant sont lues au moment où la session les remplace, dans le lot de service (nœud S1), hors de la frame ; leur nombre est celui de l'appel | §9 |
| 3 | **Les faits simulés** : `setting.fact.simulate` remplace un fait par une valeur simulée ; son résultat rend ce qu'il a remplacé : la simulation d'avant quand il y en avait une, sinon « lu » ; `undone_by = result` : `setting.fact.simulate` avec la simulation d'avant, ou `setting.fact.clear` (qui retire la simulation et rend le fait lu) quand il n'y en avait pas (m7 de la quatrième conformité). `setting.fact.clear` retire une simulation ; le résultat rend la valeur simulée retirée ; `undone_by = "setting.fact.simulate"` avec elle | §9 |
| 4 | **`setting.file.reload`** relit un fichier de réglages : quand un autre outil l'a réécrit, la version que la mémoire tient n'est plus sur le disque. **Retour qui coûte peu** (la même règle que `scene.reload`, `scene.md` amendement 22 point 2) : le travail de fond qui relit le fichier compare son empreinte à celle gardée ; si elle a changé, l'écrivain des fichiers de réglages sérialise la source en mémoire et la garde en copie d'origine `discarded` (`JobCtx::keep_copies`, `commandes.md` amendement 43 point 68 (c)) avant de l'appliquer ; si la copie ne s'écrit pas, rien n'est remplacé ; `undone_by = result` (`backup.restore` de cette copie, son rang rendu par le résultat ; le registre relit le fichier remis). Coût : rien quand le fichier n'a pas changé (une empreinte comparée, déjà calculée à la relecture) ; sinon, l'écriture d'un fichier de réglages, en fond | §3.11, §9 |
| 5 | **Ne sont pas destructrices** : les `observe` ; `setting.export` sans `path` ; `setting.file.merge` sans `out` | §9 |
| 6 | **Le lot** (quatrième conformité du 2026-11-30, N1, m2, m7, justes : `setting.file.restore`, que ce design a retirée et que le code ne connaît pas, est remplacée partout ici par `backup.restore` ; `project.build_setting.*` a son lot ; `setting.fact.simulate` sur une simulation déjà posée a son retour) : `reglages-L4b` (les commandes `setting.*`) est fusionné ; **lot de complément neuf, `reglages-retours`** (P1) : les déclarations `way_back` des commandes des points 1 à 4, les valeurs d'avant dans leurs résultats, la copie de `setting.file.reload` ; **fichiers** : `crates/t3dd_settings/src/commands/**` (les seules lignes de ces déclarations et de ces résultats) et ses essais ; **dépendances** : `commandes-destruction-annulable` (qui tient d'abord, par exception, des lignes de `src/commands/{work,files,edit,player}.rs` et de `src/file/storage.rs` : les deux lots ne sont jamais ouverts ensemble) ; **critère de fin** : `tools/check.sh` ; `session_set_way_back_round_trips`, `import_way_back_round_trips`, `fact_simulate_and_clear_undo_each_other`, `file_reload_keeps_the_version_another_tool_replaced`, `file_writes_restore_from_their_copy`, et `destroy_with_way_back_round_trips` de `commandes.md` sur leurs exemples. **`project.build_setting.set` et `project.build_setting.list`** (outil `t3dd`, domaine `project` ; aucun code aujourd'hui) sont écrites, `set` avec son retour `backup.restore`, **par ce même lot `reglages-retours`** (m2 de la quatrième conformité : `workspace.md` amendement 32 et cet amendement se renvoyaient l'un à l'autre) ; fichiers en plus, par exception : le fichier de l'outil `t3dd` qui déclare les commandes `project.*` et son essai `[à vérifier au départ du lot : `t3dd_project` ou `t3dd_cli`, et qu'aucun lot ouvert ne le tient]` ; essai `build_setting_set_restores_from_its_copy` | §14 |

**Amendement 24 (2026-12-01, écrit par l'architecte, validé par DEC-233 après sa conformité)** : ce que `commandes.md` amendement 43 point 88 (un réglage qui accorde des portées, lève une confirmation, décide d'où viennent ces valeurs, choisit un programme que le moteur lance ou choisit un fichier que le moteur écrit sans que la porte en voie le chemin ne change, par une commande, qu'avec la portée `admin` de l'appelant, ou avec l'accord d'une personne donné sur le moment) demande à ce design ; majeur M1 de la conformité des points 86 à 88 (`.claude/worktrees/comptes-rendus/conformite/accords-commandes-L3-points-86-87-88-conformite-2026-12-01.md`). Accord de défaut (l'écart de sécurité de `docs/plan/ETAT.md` du 2026-12-01 vers 3 h 50, DEC-266). Il **précise** le §3.3, le §3.5, le §3.8, le §3.10, le §3.11, le §3.14, le §4, le §5, le §9 et le §14 (m4) ; **aucune promesse n'est retirée** : la fonction d'écriture unique du §3.8 ne change pas, les six sources et leur ordre non plus, ce que lit le démarrage est appliqué comme avant, et toute écriture qu'une personne fait aujourd'hui, elle la fait encore, avec `admin` ou en confirmant sur le moment. **Retouché le 2026-12-01 après la seconde lecture de sa conformité** (non propre : deux majeurs, neuf mineurs pour ce point et `commandes.md` amendement 43 point 88 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; rien ne va au mainteneur) : une entrée marquée refusée reste au fichier du joueur telle que la personne l'a écrite (point 5, M-A) ; `persist.backup_dir` et `job.checkpoint_dir` marqués, `backup:` et `checkpoint:` gardés, la garde faite sur les dossiers réels des racines et sa règle des noms (points 2 et 4, M-B) ; m3 (point 3), m4 (cet en-tête), m6 (point 7) ; le lot en deux temps (point 10) ; des phrases de renvoi, datées et validées de même par DEC-233, au §3.3, au §3.5, au §3.8, au §3.10, au §3.11, au §5, au §9 et au §14. **Retouché le 2026-12-01 après la troisième lecture de sa conformité** (non propre : trois majeurs, sept mineurs pour ce point et `commandes.md` amendement 43 point 88 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; rien ne va au mainteneur, aucune promesse n'est retirée) : `setting.file_max_bytes` et `setting.file_max_depth` marqués (à la quatrième lecture, de même `setting.max_text_bytes` et `setting.max_list_items`), et un fichier du joueur illisible qui tient une entrée n'est plus mis de côté par un appel sans `admin` (points 2, 5 et 7, M-C) ; les réglages qui choisissent un programme que le moteur lance (points 1 et 2, M-D) ; les fichiers de `--settings-file` gardés (point 4, M-E) ; `setting.schema_path`, `journal.file` et `session.calls_file` marqués, des passes de l'architecte (points 1 et 2) ; m-d (points 4 et 9), m-e (renvois du §3.11 et du §5), m-f (point 5). Le statut et le bloc « Validation » ne changent pas. **Cet amendement, ses retouches et ses renvois en place sont validés par DEC-233 le 2026-12-01**, après quatre lectures de leur conformité (`.claude/worktrees/comptes-rendus/conformite/accords-commandes-L3-points-86-87-88-conformite-2026-12-01.md`), les deux dernières phrases versées. **Point 11 écrit le 2026-12-01 par l'architecte, validé par DEC-233 après sa conformité** : ce que les arrêts de l'auteur du premier temps de `reglages-ecriture-admin` font préciser aux points 6 et 8 (`commandes.md` amendement 43 point 89) ; point neuf, ajouté à la fin du tableau ; rien n'est retiré ni changé (DEC-264). **Point 11 retouché le 2026-12-01 après sa conformité** (validé de même par DEC-233) : l'essai à blanc des deux commandes de profil, et l'échéance de l'écart de la valeur avant. **Point 11 validé par DEC-233 le 2026-12-01, après deux lectures de sa conformité (`.claude/worktrees/comptes-rendus/conformite/accords-reglages-ecriture-admin-point-89-conformite-2026-12-01.md`).**

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **La marque `admin`** (§3.3, §4). Un mot de plus dans l'attribut d'un champ : `#[setting(…, admin)]`, sans valeur, une fois au plus. La dérivation remplit un champ public neuf, `SettingDecl::admin: bool`, écrit juste après `simulation` (faux par défaut ; les déclarations écrites à la main ajoutent `admin: false`, une ligne chacune). **Ce qu'il veut dire** : le réglage accorde une portée, lève une confirmation, décide de quel fichier ou de quels faits viennent les valeurs de tels réglages (dont les limites qui décident quels fichiers sont lus), choisit un programme que le moteur lance, ou choisit un fichier que le moteur écrit sans que la porte en voie le chemin ; son écriture par une commande suit `commandes.md` amendement 43 point 88. **Refusés à la compilation**, chacun avec un message qui dit quoi écrire : `admin` sur un réglage qui n'est pas de portée `global` (« a setting marked admin is global: one value for the host ») ; `admin` dans un groupe nommé (« a setting marked admin has group = none: no profile of a group may set it »). Essais (dans `t3dd_settings_macros`) : `admin_off_the_global_scope_is_refused`, `admin_in_a_named_group_is_refused` ; l'essai de la dérivation lit `admin: true` sur un champ marqué | §3.3, §4 |
| 2 | **Ce qui est marqué dans ce design** : `setting.dev_user_dir` (il choisit le dossier du fichier du joueur d'un hôte de développement ; relu par `setting.file.reload`), `setting.user_file` (il choisit le fichier du joueur ; lu au démarrage) et `setting.facts_override` (il remplace les faits, dont `os.user_config_dir`, que lit le défaut dérivé des deux premiers). Sans la marque, un agent les déplace, et une réduction de portées écrite par une personne dans son fichier cesse d'agir. Leurs sources, leurs défauts et leurs prises d'effet ne changent pas. Les autres réglages marqués sont déclarés par leurs designs : `link.grants`, `link.terminal_grants`, `link.confirm_classes` (`commandes.md` §9.4), `mcp.grants`, `mcp.confirm_classes` (`t3dd_mcp`), `http.grants`, `http.confirm_classes` quand un lot les déclare ; `persist.backup_dir` et `job.checkpoint_dir` (`commandes.md` §9.4, déclarés par la façade : ils placent les dossiers dont le moteur relit les copies gardées, les lots interrompus et les points de reprise ; `commandes.md` amendement 43 point 88 (b), M-B). **Depuis la troisième lecture**, marqués dans ce design : `setting.file_max_bytes` et `setting.file_max_depth` (ils décident quels fichiers sont lus : baissés, ils font refuser en entier la relecture d'un fichier du joueur où une personne a baissé une portée, puis mettre ce fichier de côté, M-C), `setting.max_text_bytes` et `setting.max_list_items` (`crates/t3dd_settings/src/own.rs`, source `project` : baissés, ils font refuser au démarrage suivant la ligne où une personne a allongé `*.confirm_classes` ou écrit un long chemin, et la valeur retombe au défaut ; premier temps, deux marques, et l'essai `the_file_limits_and_the_schema_path_are_marked_admin` les couvre aussi) et `setting.schema_path` (où `setting.schema.generate` écrit quand l'appel ne nomme pas de chemin : la porte ne voit pas ce chemin, qui pourrait nommer `settings/project.toml`) ; marqués par leurs designs : `project.cargo.program`, `project.rustc.program`, `project.vcs.program` (`core.md` §9 : le programme que le moteur lance, M-D), `mcp.approve_new_tools` quand `commandes-L6` le déclare (`commandes.md` §9.4 : il lève l'accord d'une personne pour un outil nouveau, M-D), `journal.file` (`core.md` §9 : un chemin du système où le journal ajoute ses lignes) et `session.calls_file` (`commandes.md` §9.4). Leurs sources, leurs défauts et leurs prises d'effet ne changent pas ; ce qui n'en est pas une élévation est nommé au point 88 (a). Essais : `the_settings_that_move_the_players_file_are_marked_admin`, `the_file_limits_and_the_schema_path_are_marked_admin` (faute posée : une marque retirée) | §9 |
| 3 | **L'étape 3 du §3.8 se lit** : « **Droits** : dans un jeu livré, seules les sources utilisateur et session existent en écriture, et seulement pour les réglages `writer = player` ; sinon `setting.not_writable_by_player`. Dans un hôte de développement, tout est inscriptible dans les sources admises. **Une écriture faite par une commande d'un réglage marqué `admin` demande la portée `admin` de l'appelant ; sans elle, l'écriture attend toujours qu'une personne la confirme sur le moment (`commandes.md` amendement 43 point 88). Cette règle se tient là où l'appelant est connu : à la porte des commandes, par la vérification que la commande déclare, et dans le travail qui lit un fichier ; la fonction d'écriture de ce paragraphe ne connaît pas l'appelant et ne change pas. Les fichiers lus au démarrage et les `--set` de la ligne de lancement sont appliqués tels qu'écrits, sauf la ligne d'un profil qui pose un réglage marqué (point 6).** (m3) » La suite de l'étape (les adresses `nom@piste`, `nom@output:`, `nom@user:`) ne change pas | §3.8 |
| 4 | **Ce que lit la porte** (§9). **(a)** Une vérification (`checked_by`, `commandes.md` §3.3) sur seize commandes : par les noms qu'elles donnent, `setting.set`, `setting.clear`, `setting.user.set`, `setting.user.clear`, `setting.save`, `setting.import` (ses valeurs), `setting.project.set`, `setting.project.clear`, `setting.platform.set`, `setting.platform.clear` ; par les faits qu'elles donnent, `setting.fact.simulate`, `setting.fact.clear` ; par le chemin qu'elles écrivent, `setting.export {path}`, `setting.file.merge {out}`, `setting.file.migrate`, `setting.schema.generate {path}` (les deux premières ont déjà la leur, étendue). Elle fait le contrôle de classe de la commande, puis, pour qui n'a pas `admin`, attend une personne quand l'écriture est marquée (`commandes.md` amendement 43 point 88 (b)). La classe de chaque commande au tableau du §9 ne change pas. **(b)** Au gel, le catalogue (`SettingsCatalog`) gagne deux listes : les réglages marqués, et les faits que lisent leurs défauts dérivés (`reads`) ; un nom se cherche par `DeclIndex::lookup` (les noms et les anciens noms, `renamed_from`), le suffixe d'adresse coupé. **(c)** Les **fichiers gardés** : toute la racine `user:` (le fichier du joueur de chaque projet et les fichiers des profils d'utilisateur, §3.11), toutes les racines `backup:` et `checkpoint:` (M-B), et, pour chaque source admise par un réglage marqué, les fichiers de l'auteur de cette source (`project` : `settings/project.toml` ; `platform` : `settings/platforms/`, aucun aujourd'hui), et les fichiers que nomme `--settings-file`, connus au gel, gardés comme `settings/project.toml` (leur dossier réel et leur nom, que la façade donne à `files_guard` ; M-E). Une fonction publique neuve, `t3dd_settings::commands::files_guard(catalog: &SettingsCatalog, place: Option<&UserFilePlace>, real_roots: &[(StorageRoot, PathBuf)], launch_files: &[PathBuf]) -> t3dd_command::FilesGuard`, les donne au gel, sur les dossiers réels des racines et des fichiers de `--settings-file` que la façade lit à ce moment, sur le fil de démarrage (une racine dont le dossier réel ne se lit pas est tenue pour contenir toutes les autres et y être contenue, et le journal le dit une fois, m-d) (une racine dont le dossier réel est celui d'une racine qui garde des chemins, le contient ou y est contenu reçoit ces chemins rapportés à elle : `local:` quand il est le dossier du projet) ; la façade publie la garde avec le registre des commandes, à côté de `UserFilePlace` ; à la porte, rien ne lit le disque. La règle des noms, la même sur tous les systèmes (les points et espaces de fin ôtés ; un segment hors ASCII, ou du côté de l'appelant un segment qui tient un `~`, égal à tout segment ; sinon l'ASCII sans la casse : une confirmation de trop, jamais une de moins), les liens et les chemins relatifs : `commandes.md` amendement 43 point 88 (iii). **(d)** Sans catalogue publié, la vérification refuse (`unavailable`) ; sans garde publiée, tout chemin est gardé. Essais : ceux de `commandes.md` amendement 43 point 88 (g), dans `crates/t3dd_settings/tests/commands_calls/admin_writes.rs` | §9 |
| 5 | **Ce que trie un travail qui lit un fichier** (§3.10, §3.11). `setting.import {path}` et `setting.file.reload` (dont la relecture que demande une remise par `backup.restore`, le repli du §13) appliquent les entrées lues par les portées de l'appelant : sans `admin`, une entrée qui poserait, changerait ou retirerait la valeur d'un réglage marqué (une entrée absente du fichier relu compte) n'est pas appliquée ; la valeur d'avant reste ; l'entrée est rendue refusée à sa place, comme tout refus de ces commandes, avec le code `command.permission_denied`, les détails `setting` et `scope = admin`, et la commande qui la pose sous la confirmation d'une personne. Les autres entrées sont posées. Le fichier sur le disque ne change pas : la même relecture faite avec `admin` l'applique, et le démarrage suivant l'applique tel qu'écrit. **Une entrée ainsi refusée dans le fichier du joueur est tenue par le fichier** (M-A ; un fichier de profil d'utilisateur ne tient aucun réglage `global`, donc aucun réglage marqué, m-f) : la réécriture suivante de ce fichier (§3.11, que fait `setting.user.save`) l'écrit telle que le fichier relu la tient, posée, changée ou absente, jamais depuis la mémoire, comme une valeur refusée par son type, jusqu'à une relecture faite avec `admin` ou une écriture de ce réglage dans ce fichier faite avec `admin` ou confirmée ; le service de réglages tient pour cela un bit par réglage marqué, posé au nœud S2 (`commandes.md` amendement 43 point 88 (b)). **Tant qu'une entrée y est tenue, l'écriture du fichier du joueur ne met pas de côté un fichier qu'elle ne peut pas lire** (M-C) : elle rend `command.conflict`, rien n'est écrit, et l'écriture du service attend la relecture (point 7) ; seul un appel fait avec `admin` qui n'est pas l'écriture du service le met de côté comme l'amendement 18 point 4, puis écrit le fichier, et les entrées tenues tombent. Les fichiers de l'auteur, édités en place, gardent d'eux-mêmes une entrée refusée. Essais : `a_marked_entry_read_from_a_file_keeps_its_value_without_admin`, `a_refused_marked_entry_survives_the_next_save`, `an_admin_reload_or_a_confirmed_write_ends_the_hold_of_the_file`, `an_unreadable_players_file_keeps_its_held_entries` | §3.10, §3.11, §9 |
| 6 | **Un réglage marqué ne prend aucune valeur d'un profil** (§3.5). Un profil de groupe ne le pouvait déjà pas (un réglage marqué est `group = none`, point 1) ; un profil libre n'a pas de contrôle de source, et choisir un profil, c'est écrire un sélecteur : sans cette règle, un agent choisirait un profil libre qui élève des portées. La ligne d'un profil qui pose un réglage marqué est refusée à la lecture des profils, avec un code neuf du domaine `setting`, `profile_admin_setting` (à ajouter à la liste fermée du §9), la ligne gardée comme refusée, comme une ligne hors de son groupe ; `setting.profile.create` et `setting.profile.set` la refusent avec le même code ; `setting.profile.check` la liste. Rien n'est retiré : aucun programme du moteur ne déclare de sélecteur libre, et la valeur s'écrit toujours dans le fichier du joueur, la session, `--set` ou par commande. Essai : `a_marked_setting_takes_no_value_from_a_profile` | §3.5, §9 |
| 7 | **Le fichier du joueur changé à la main** (§3.11) : « le même contrôle d'empreinte » du §3.11 vaut pour `setting.user.save` : un fichier du joueur changé sur le disque depuis sa lecture n'est pas réécrit (`command.conflict`, avec `setting.file.reload`) ; une réduction écrite à la main n'est donc jamais écrasée par la mémoire. Le travail de `setting.user.save` ne le fait pas aujourd'hui (vérifié par la conformité : `user_save_run`, `commands/player.rs`) : le lot le code. L'écriture que le service fait lui-même, quand elle rend `command.conflict`, n'est pas reprise toutes les `setting.user_save_delay_ms` : elle attend la relecture du fichier et le dit une fois (m6) ; un fichier du joueur illisible n'est pas mis de côté tant qu'une entrée y est tenue (point 5, M-C). Essais : `the_players_file_changed_on_disk_is_not_written_over`, `the_service_waits_for_a_reload_after_a_conflict` | §3.11 |
| 8 | **Ce que la personne lit** (§3.14, §9). `setting.describe` gagne un champ `admin` (booléen) ; le schéma publié porte l'annotation `x-t3dd-admin: true` sur un réglage marqué ; le manuel généré écrit, sous un réglage marqué, une seule phrase tirée de la marque (jamais recopiée à la main dans les descriptions) : « Writing it needs the scope admin; without it, a person confirms each change at the moment it is asked. » ; le plan d'une écriture marquée (essai à blanc, et ce que montre la boîte de confirmation) nomme le réglage, sa valeur avant et après, et dit ce qu'il accorde ; `docs/manual/settings.md` gagne un paragraphe qui dit la marque, qui écrit sans confirmation (un terminal de l'hôte, l'éditeur, un hôte lancé avec `--grant admin`) et que les fichiers lus au démarrage sont appliqués tels qu'écrits. Essai : `describe_and_schema_say_the_admin_mark` | §3.14, §9 |
| 9 | **Le coût** (DEC-080) : une lecture de réglage, rien ; une écriture, rien dans la fonction d'écriture ; à la porte, une recherche par nom dans l'index gelé, ou un passage sur une liste faite au gel (une vingtaine de noms, deux faits), ou une comparaison de chemin sans allocation ; dans un travail qui lit un fichier, un bit par entrée ; au gel, la lecture du dossier réel de chaque racine et de chaque fichier de `--settings-file` (une résolution par racine, cinq au plus, et par fichier, plus un essai par segment absent, sur le fil de démarrage) ; au nœud S2, un bit par entrée tenue par le fichier, et, dans l'écriture du fichier du joueur, un bit lu par réglage marqué ; une écriture du service qui rend `command.conflict` ne relit plus le fichier à chaque délai. Jamais sur le chemin d'une image | §5 |
| 10 | **Le lot** : `reglages-ecriture-admin`, en deux temps relus et fusionnés l'un après l'autre : la marque et la porte par nom, puis les voies de fichiers (`commandes.md` amendement 43 point 88 (f), les fichiers, les essais et l'ordre de chaque temps). **Écart suivi, hors de ce lot** : `setting.export {path}` écrit avec `KeptEntries::default()` et perd, sur un fichier existant, les entrées gardées d'un module absent ; une écriture faite avec `admin` ou confirmée sur le fichier du joueur peut donc perdre une réduction d'un réglage d'un module que cet hôte ne prend pas : une perte de données, pas une élévation | §14 |
| 11 | (2026-12-01 ; écrit par l'architecte, validé par DEC-233 après sa conformité ; **retouché le 2026-12-01 après sa conformité**, validé de même : la phrase de l'essai à blanc des commandes de profil, l'échéance de l'écart ; **ajoute** aux points 6 et 8 sans rien en retirer ni en changer, DEC-264) **Ce que tranchent les arrêts du premier temps** (`commandes.md` amendement 43 point 89). **Point 6** : `setting.profile.create` et `setting.profile.set` refusent un réglage marqué là où elles lisent leurs valeurs (`profile_values`), par la même règle que la lecture des profils, écrite une seule fois dans `src/registry/profiles.rs` ; pour tout appelant, `admin` compris ; leur essai à blanc rend le même refus, par la même règle lue dans leur plan (`src/commands/set.rs`, point 89 (a)) ; rien n'est écrit (point 89 (a)). **Point 8** : le plan d'une écriture marquée nomme la valeur avant et après dans l'essai à blanc de chaque forme d'écriture, par nom, par retrait et par un fait, dès le premier temps (point 89 (c), premier pas) ; ce que montre la boîte de confirmation devient ce plan quand le lot `commandes-plan-de-confirmation` fait au nœud S2 le plan d'un appel global mis en attente (point 89 (c), second pas) ; d'ici là, à la porte, le plan nomme le réglage, la valeur demandée et ce que le réglage décide, et l'écart reste dans `docs/plan/ETAT.md` jusqu'à la fusion de ce lot (le rapport de P1 le dit s'il n'est pas fusionné à la porte). Essais : `a_marked_setting_takes_no_value_from_a_profile`, `a_marked_dry_run_names_the_values_before_and_after`, `the_plan_a_person_sees_names_the_value_before` (leurs fautes posées : `commandes.md` amendement 43 point 89) | §3.5, §3.14, §9 |
| 12 | (2026-12-02 ; écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité ; **précise** les points 4 et 11, et redit côté réglages ce que `commandes.md` amendement 43 point 91 (a) à (c) précise du point 88, sans rien en retirer (DEC-264) ; seule la lettre du refus sans catalogue change, pour un appelant `admin` (point 91 (d) (2)) ; retouché le 2026-12-02 après sa conformité, en brouillon de même ; pendant de `commandes.md` amendement 43 point 91, écrit sur la relecture complète, tour 1, du lot, arbre `lot-reglages-ecriture-admin`, tête `73aa3c2d`) **Ce que la relecture complète du lot a fait préciser.** (a) **Au point 4 (d)**, « Sans catalogue publié, la vérification refuse (`unavailable`) » vaut pour un appelant sans `admin` ; à un appelant qui a `admin`, la vérification répond par sa classe seule, sans chercher le catalogue (`admin_writes_check`, `src/commands/admin_writes.rs`) : la marque ne force rien pour lui, la vérification ne lit rien, donc ne laisse rien passer qu'elle ne sait pas lire ; une recherche de moins à chaque écriture de l'éditeur ou du terminal de l'hôte. Essais : `the_check_refuses_without_a_catalogue` (sans `admin`) et `an_admin_caller_needs_no_catalogue` (`commandes.md` amendement 43 point 91 (d)). (b) **Au point 11 (« Point 8 », la valeur avant et après)** : pour une écriture dans un fichier de l'auteur (`setting.project.*`, `setting.platform.*`), la valeur après n'est pas celle de `try_write`, qui refuse ces sources ; c'est la valeur que l'écriture laisse, résolue comme pour `setting.save` : une source plus forte que ce fichier garde sa valeur, sinon la valeur donnée, lue par son type (`written_in_file`, `src/commands/session.rs`) ; ce qui n'en est pas promis (les bornes et la forme canonique) : `commandes.md` amendement 43 point 91 (d). (c) **Les scripts** : un script qui tient une écriture marquée par `command.call`, à n'importe quelle profondeur, est refusé à qui n'a pas `admin` avant de rien jouer, comme celui qui la tient en ligne directe ; un essai à blanc par `command.call` n'attend personne ; un script confirmé par une personne reçoit au rejeu les classes que demandent ses lignes vérifiées (un `script.run` imbriqué : celles de ses lignes) : `commandes.md` amendement 43 point 91 (a) à (c) ; un script qui en joue un autre lu d'un chemin garde au rejeu la règle d'avant (`commandes.md` amendement 43 point 91 (b)) | §9 ; points 4, 8 et 11 |

**Amendement 25 (2026-12-02, écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité)** : pendant côté réglages d'`ecs.md` amendement 33, accord de défaut. Relevé par l'auteur de `commandes-L3-second-temps` : aucune liste de choix non vide ne s'écrit dans un réglage, par aucune voie (`setting.set` de `link.grants` à `["observe","control","persist"]`, fait avec `admin`, rend `setting.file_invalid`, « `ecs.reflect_no_default: /grants/0` »). La cause et la règle sont dans `ecs.md` amendement 33 : le lecteur de la réflexion ne faisait de la valeur lue qu'un élément scalaire ; il fait désormais de même d'une variante sans champ nommée par un texte. **Ce design ne change pas** : `SettingList<T>` garde ses éléments sous la forme d'une version (amendement 3 point 10), ne prête aucun élément et ne grandit que par `push_item` ; sa forme, la fonction d'écriture du §3.8 et le §3.11 (étape 2, le sens d'une valeur) restent tels quels, sauf le coût d'une liste lue, que le point 3 corrige (DEC-080). Il **précise** le §3.3 (« `SettingList<T>`, liste bornée d'éléments d'un type admis ») : chaque type admis s'y écrit par toutes les voies du §3.4, ce que REG-4 et REG-10 demandent déjà ; **aucune promesse n'est retirée** (DEC-264). **Retouché le 2026-12-02 après sa conformité** (`.claude/worktrees/comptes-rendus/conformite/reglages-listes-de-choix-conformite-2026-12-02.md`, en brouillon de même) : le coût d'une liste lue (point 3, M1), le message d'un nom inconnu (point 2, M2), l'option vide d'un choix (points 1 et 2, m1), une liste d'espaces connus essayée (point 2, m5), un essai coupé en deux (point 2, m6). Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Ce qui se tient par ce design.** Une liste d'un choix (`SettingList<E>`, `E` qui dérive `SettingChoice`) et une liste d'espaces connus (`SettingList<ColorSpace>`) s'écrivent par `setting.set` et toute commande qui écrit une valeur, par le fichier du joueur, par les fichiers de l'auteur, par `--set` et par `setting.import`, comme une liste de nombres ou de textes ; de même une forme facultative vide d'un choix (`Option<E>`) reçoit un nom ; un nom inconnu est refusé avec `setting.not_in_choices` (et non plus `setting.file_invalid`), au chemin de l'élément ; un `setting.export` de la liste se réapplique par `setting.import`. Les réglages touchés au commit `7fa33c5d` : `link.grants`, `link.terminal_grants`, `link.confirm_classes`, `mcp.grants`, `mcp.confirm_classes`. Une liste de petits vecteurs ou d'espaces nommés par le projet suit au second temps (`ecs.md` amendement 33 point 4) ; aucun réglage n'en déclare aujourd'hui | §3.3, §3.11 |
| 2 | **Les essais** (lot `reflect-variantes-par-nom`, premier temps), sur un jeu d'essai qui déclare un réglage `SettingList` d'un choix d'essai, chacun vu tomber sur la faute posée seule d'`ecs.md` amendement 33 point 5 (la branche qui lit entier un élément d'énumération retirée) : `a_list_of_choices_is_written_by_setting_set_and_read_back` (`setting.set` de `["b","c"]`, `setting.get` rend `["b","c"]` venu de la session ; puis `[]`, puis `["a"]` ; puis un réglage d'essai `SettingList<ColorSpace>` reçoit `["srgb","acescg"]` et le rend) ; `an_unknown_choice_in_a_list_is_refused_by_its_name` (`["b","nope"]` : `setting.not_in_choices` ; le message nomme le chemin de l'élément `1`, comme le refus d'un choix seul le fait aujourd'hui ; la valeur d'avant reste) ; `an_empty_optional_choice_takes_a_name_by_setting_set` (un réglage d'essai `Option` du choix d'essai (un choix sans `Default`, comme ceux du lien), vide par défaut, reçoit `"b"` par `setting.set` ; faute : la branche de l'option vide retirée du lecteur, `setting.file_invalid`) ; `a_list_of_choices_is_read_from_every_file` (dans `tests/files_suite/choice_lists.rs` : le fichier du joueur, un fichier de l'auteur, `--set`) et `a_list_of_choices_exports_and_imports_back` (dans `tests/commands_calls/choice_lists.rs` : `setting.export` de la liste, puis `setting.import` de ce qu'il rend, donnent la même valeur). **Fichiers** : `crates/t3dd_settings/tests/commands_calls/choice_lists.rs` et `tests/files_suite/choice_lists.rs` (neufs), leur ligne `mod` dans les deux `main.rs`, et, par exception, le réglage d'essai et son choix là où les hôtes d'essai déclarent leurs jeux (`tests/commands_calls/host.rs`, `tests/files_suite/common.rs`) `[à vérifier au départ du lot : si un essai qui lit le schéma ou la liste des réglages de ces jeux change avec le réglage ajouté, il est repris dans le lot]`. Les essais du lien restent à `commandes-L3-second-temps` (ses deux pas du point 88 (g) remis sur `link.grants`) | §12, §14 |
| 3 | **Le coût d'une liste lue** (DEC-080) : `ecs.md` amendement 33 point 3 ; `SettingList` garde sa forme ; ses deux `push_item` réservent une seule place, et la lecture des valeurs refuse une liste à son premier élément au-delà de `setting.max_list_items`. **Fichiers** en plus au premier temps : `src/containers.rs`, `src/file/meaning.rs`, et les trois fichiers qui lisent une valeur, où `ValueReader` ne reçoit aujourd'hui que l'index et où le plafond est déjà là (`own: &RegistrySettings`) : `src/file/author.rs` (`parse_settings_file`), `src/file/command_line.rs` (`read_command_line`, `read_set`), `src/file/player.rs` (`parse_player_file`) ; le plafond est donné à `ValueReader::read`, si bien que les créations qui ne font qu'écrire (`edit_settings_file`, `new_settings_file`, `write_player_file`, `ValueTexts` de `src/commands/answer.rs`) ne changent pas ; essai `a_long_setting_list_is_refused_at_its_cap_while_read` | §3.3, §3.11 |
| 4 | (2026-12-02 ; **écrit par l'architecte, validé par DEC-233 après trois lectures de sa conformité** ; tranche R2 de la relecture complète, tour 1, du lot `reflect-variantes-par-nom`, `.claude/worktrees/comptes-rendus/relecture-reflect-variantes/tour-1-relecteur.md` ; **ajoute** au point 3 sans rien en retirer, DEC-264) **Le plafond d'une lecture qui précède la résolution du plafond.** Le défaut : au démarrage, les fichiers et `--set` sont lus avec `RegistrySettings::default()` (`crates/t3dd_engine/src/boot/mod.rs`, l. 547), donc au plafond par défaut (1 024) ; un `settings/project.toml` qui relève `setting.max_list_items` et tient une liste plus longue la voit refusée à la lecture, avec un message qui dit de relever un plafond déjà relevé ; avant le lot, seul `--set` la gardait (jugé par `take_command_line` après `settle_own`, `registry/build.rs` l. 515 à 517) ; une liste d'un fichier était déjà refusée par le registre au-delà de 1 024 : au gel, parce qu'`install_files` juge les valeurs des fichiers (`validate_snapshot`, l. 1080) avant `settle_own`, donc avec `RegistrySettings::default()` (l. 694) ; au rechargement, parce que `swap_source` les juge (`registry/engine.rs` l. 2485) au plafond d'avant la passe, que le registre ne relit qu'à sa fin (l. 288). **Retouché le 2026-12-02 après sa conformité** (`.claude/worktrees/comptes-rendus/conformite/reglages-listes-points-4-6-conformite-2026-12-03.md`, M1 : la voie (1) est prise, un plafond que relève le projet vaut aussi pour les listes de ses propres fichiers ; M6 tranché par l'agent qui conduit : la borne des refus est retirée, chaque faute est gardée compacte ; m1, m4 ; m2 et m3 sans objet, le réglage qu'ils visaient n'est plus). **La règle** : une lecture qui peut précéder la résolution du plafond, ou qui peut le relever elle-même, se fait au **plafond le plus haut que le réglage admet** (la borne haute de la plage de `setting.max_list_items`, une constante nommée écrite une fois dans `src/own.rs` et prise par cette plage : l'attribut `range` accepte une constante nommée, comme `range(1..=CONNECTIONS_MOST)` de `crates/t3dd_link/src/settings.rs`) ; le registre juge ensuite la valeur au plafond que donne la résolution qui l'accueille (d). Concrètement : **(a)** un fichier de l'auteur (`file/author.rs` : le projet, une plateforme, un profil, `--settings-file`), au démarrage comme au rechargement, se lit toujours au plafond le plus haut ; **(b)** au démarrage, tout ce qui se lit avant le gel (le fichier du joueur, `--set`) se lit au plafond le plus haut : le démarrage donne à ses lectures `RegistrySettings::reading_at_launch()` (neuf, `src/own.rs` : les défauts, le plafond des listes au plus haut ; une ligne dans `boot/mod.rs`) ; **(c)** après le gel, le fichier du joueur et une valeur donnée par une commande (`setting.set`, `setting.import` de valeurs, `setting.project.set`…) se lisent au plafond résolu : le fichier du joueur, `setting.set` et `setting.import` ne peuvent pas le relever (le réglage n'admet que la source `project`) ; `setting.project.set` pose un seul réglage par appel, et le registre jugeait déjà sa valeur au plafond résolu avant le lot (`check_for_file`) ; **(d)** le registre juge les plafonds d'une valeur de fichier au plafond que donne la résolution qui l'accueille. Au gel, `install_files` les juge au plafond le plus haut ; puis, après `settle_own`, le registre refuse au plafond résolu, avec le code et le message d'aujourd'hui, la valeur qui le passe. Au rechargement, `swap_source`, pour le fichier du projet (`FileLayer::Project`, la seule couche qui donne ce réglage), juge d'abord l'entrée `setting.max_list_items` de la source qui arrive, puis prend sa valeur admise, ou le défaut si elle manque ou est refusée ; pour toute autre couche, le plafond résolu ; et juge les autres valeurs de cette source au plafond qu'elle donne. Le refus d'une liste lue au plafond le plus haut dit : « a list past {n} items, the most setting.max_list_items admits » ; au plafond résolu, le message d'aujourd'hui ; les deux viennent de la fonction unique du message du plafond (R4 de la relecture). Rien n'est retiré (DEC-264) : une liste qui tient dans le plafond résolu passe comme avant ; seul change le projet qui abaisse le plafond sous son défaut : une liste plus longue que ce plafond, que le registre gardait avant le lot (jugée au gel au plafond par défaut, au rechargement au plafond d'avant la passe), est refusée avec le code et le message d'aujourd'hui, comme le plafond déclaré le promet ; la lecture reste bornée (le plafond le plus haut, puis `setting.file_max_bytes`), et son coût est linéaire (point 5). **Écarté** : lire d'abord les réglages `setting.*` du fichier, puis le reste (une seconde passe sur l'arbre de chaque fichier de l'auteur, une règle de plus pour un profil ou un fichier `--settings-file` qui le poserait, et le fichier du joueur lu au démarrage avant le projet resterait faux) ; lire sans plafond (la borne de la lecture retomberait à `setting.file_max_bytes`, la promesse d'`ecs.md` amendement 33 point 3 (b) tomberait). **Essais** : `a_project_file_that_raises_the_list_cap_keeps_its_long_list` (`tests/files_suite/` : un fichier de l'auteur pose `setting.max_list_items = 2048` et une liste de textes sans `length` de 1 500 éléments ; la lecture ne rend aucune erreur ; le registre résout 2 048 et garde la liste ; la même liste de 2 049 éléments est refusée par le registre, avec le message d'aujourd'hui ; fautes, chacune posée seule : le fichier de l'auteur lu au plafond qu'on lui passe, refusé à l'élément 1 025 ; `install_files` juge au plafond de `RegistrySettings::default()`, liste refusée au gel) ; `a_reload_of_a_project_file_that_raises_the_cap_keeps_its_long_list` (`tests/commands_calls/` : le registre gelé à 1 024, le fichier du projet réécrit avec 2 048 et la liste de 1 500, `setting.file.reload` l'applique ; faute : `swap_source` juge au plafond d'avant la passe) ; `the_launch_reads_a_long_list_under_a_raised_cap` (`crates/t3dd_engine/tests/launch_list_cap.rs`, neuf : le projet relève le plafond à 2 048, le fichier du joueur et un `--set` portent chacun une liste de 1 500 éléments d'un réglage d'essai ; le démarrage les garde ; fautes, chacune posée seule : le démarrage lit avec `RegistrySettings::default()`, refus à l'élément 1 025 ; pour le fichier du joueur, `install_files` au plafond par défaut) ; `a_project_file_that_lowers_the_list_cap_refuses_its_longer_list` (`tests/files_suite/` : le projet pose `setting.max_list_items = 512` et une liste de 800 éléments ; le registre la refuse au gel, à la ligne de son entrée, avec le message d'aujourd'hui ; faute : le refus au plafond résolu après `settle_own` retiré, la liste gardée) ; `the_cap_message_names_the_most_when_it_reads_at_it` (essai de module de la fonction du message ; faute : un seul texte pour les deux cas) `[à vérifier au départ : si un hôte d'essai du démarrage déclare un réglage de liste de sources user et command_line sans length, sinon le fichier d'essai le déclare]`. **Chaque faute gardée compacte** (DEC-080 ; écrit avec ce point, en brouillon de même ; M6 tranché par l'agent qui conduit : la borne `setting.max_refusals_per_value` d'un premier état de ce point est retirée, aucun réglage neuf) : lue au plafond le plus haut, une liste dont chaque élément est refusé (des noms inconnus, des nombres hors bornes) donnerait jusqu'à 1 048 576 fautes ; écrites chacune en texte au moment de la lecture, ce serait autant de textes alloués. **DEC-127 tient en entier** : chaque faute garde sa ligne et sa colonne, et toutes les fautes d'une lecture sont signalées d'un coup. **La règle** : `ValueReader::read` (`src/file/meaning.rs`) garde chaque faute sous une forme compacte, sans texte alloué par faute (il reçoit la table des lignes du texte lu, `LineIndex` de `src/file/mod.rs`, et place chaque faute suivante au moment où il la range ; ses appelants `src/file/author.rs`, `src/file/player.rs` et `src/file/command_line.rs`, déjà au lot, la lui donnent) : la première faute d'une entrée garde ce qu'il faut pour écrire son texte (le `ReadError` du lecteur, sans tas : l'erreur, le chemin, l'empan, ce qui est admis ; et le descripteur lu) ; chaque faute suivante d'un élément de la même entrée qui a la même erreur, le même « admis » et le même chemin sous l'élément ne garde que son rang d'élément, sa ligne et sa colonne (`ElementFault { rank: u32, at: FilePosition }`, 12 octets ; son code, son texte et son chemin sont ceux de la première, au rang près), rangée dans la `FileError` de la première faute de sa sorte dans son entrée (`FileError::further`, vide sinon) ; la première faute d'une autre sorte ouvre sa propre `FileError`, où se rangent de même les fautes suivantes de sa sorte : une entrée a au plus une `FileError` par sorte (l'erreur du lecteur, ce qui est admis, le chemin sous l'élément), un nombre que borne la déclaration du réglage, jamais le nombre de ses éléments. Le texte d'une faute suivante n'est écrit qu'au rapport, quand une personne ou un appelant le lit : `FileError::message` reste le texte de la première faute de l'entrée, écrit à la lecture, un par sorte de faute d'une entrée fautive ; `FileError` gagne le rang d'élément de cette faute quand il y en a un, et `further` ; le texte de chaque faute suivante n'est écrit qu'au rapport, par une seule fonction (`FileError::write_further`), que chaque écrivain d'un rapport appelle, si bien que chaque faute y a sa ligne. **La mémoire** reste bornée : au plus 12 octets par faute d'élément suivante, donc au plus le plafond le plus haut d'une liste fois 12 octets (12 Mio) par entrée ; une `FileError` par sorte de faute d'une entrée fautive, et au gel une copie du chemin de son fichier pour chacune (`registry/build.rs` l. 1083 à 1090), et jamais plus de fautes que le texte n'a d'éléments, lui-même borné par `setting.file_max_bytes` ; le temps, linéaire (point 5), sans texte formé pendant la lecture. Une seule écriture, à l'endroit où toutes les voies lisent une valeur (fichiers, `--set`, commandes). **Essai** : `every_fault_of_a_long_list_keeps_its_place_without_a_text` (`tests/files_suite/choice_lists.rs` : un fichier de l'auteur donne à un réglage de liste d'essai sans `length` 1 000 éléments tous refusés ; la lecture rend 1 000 fautes, chacune à la ligne et à la colonne de son élément, vérifiées contre le texte ; les allocations comptées pendant la lecture dépassent d'au plus `ilog2(1 000) + 4` celles de la même liste de 1 000 éléments tous admis ; le rapport écrit 1 000 lignes, chacune nommant son élément ; puis la même liste où alternent un texte et un nombre hors bornes : deux `FileError` de 499 fautes suivantes chacune, et la même borne d'allocations ; fautes, chacune posée seule : le texte de chaque faute formé à la lecture, au moins 1 000 allocations comptées ; une faute d'une autre sorte que la première de l'entrée dans sa propre `FileError`, 500 textes alloués). **Fichiers** : `src/file/meaning.rs` (déjà au lot), `src/source.rs` (`FileError`, `ElementFault`, `FileError::write_further`) ; ceux qui font une `FileError` littérale : `src/file/mod.rs`, `src/file/author.rs`, `src/file/player.rs`, `src/file/storage.rs`, `src/registry/engine.rs`, `src/commands/edit.rs`, `src/commands/work.rs`, `src/commands/service.rs` (son essai) et, hors de la crate, `crates/t3dd_engine/src/boot/files.rs` ; ceux qui écrivent une `FileError` pour une personne, et donc ses fautes suivantes : `src/registry/types.rs` (`line_refusal_text`), `src/commands/files.rs` (`finding`, `refused_entry`), `crates/t3dd_engine/src/boot/mod.rs` (le rapport du démarrage) et `crates/t3dd_frame/src/service/birth.rs` (le journal d'une naissance). **Ce qui reste du changement de `FileError`** (seconde conformité, N2, après la voie (A) de N1) : `message` garde son type (`Box<str>`), donc aucun lecteur qui le lit comme un texte ne change, ni les essais qui le lisent (`tests/files_suite/`, `tests/registry/`), ni `crates/t3dd_frame/tests/l2_cases/declared.rs`, ni `crates/t3dd_tasks/tests/l5_settings.rs` (tenu par la branche ouverte `lot/P1-tasks-fin-sans-blocage` : aucun contact) ; restent les deux champs neufs, qui touchent les seules constructions littérales nommées plus haut, et l'écriture des fautes suivantes, chez les quatre écrivains d'un rapport nommés plus haut ; aucune branche ouverte ne tient ces fichiers (vérifié le 2026-12-03 sur les arbres de travail ouverts) | §3.3, §3.11, §3.12 |
| 5 | (2026-12-02 ; **écrit par l'architecte, validé par DEC-233 après trois lectures de sa conformité** ; tranche R3 de la même relecture ; **précise** le point 3 et l'amendement 3 points 6 et 10 sans rien en retirer, DEC-264 ; retouché après sa conformité : M2, M3, M4, m1, m5, m6) **Une liste lue en travail linéaire.** Le défaut : chaque `push_item` refait la boîte de la liste ; même avec une seule place réservée (`ecs.md` amendement 33 point 3 (a)), lire *n* éléments déplace de l'ordre de *n*²/2 valeurs : rien à 1 024, de l'ordre de 5·10¹¹ près du plafond le plus haut (1 048 576), que le point 4 fait jouer pendant une lecture. **La forme** : **(a)** le champ `SettingList<T>` tient ses éléments dans un `Vec<SettingValue>` au lieu d'une `Box<[SettingValue]>` ; les éléments restent des valeurs de la forme d'une version, et la version publiée garde sa forme (`SettingValue::List(Box<[SettingValue]>)`, donc l'invariant de 24 octets d'une valeur ne bouge pas) ; **(b)** `push_item` fait croître ce `Vec` par doublement (`push`, sans place réservée à la main) : la lecture d'une liste coûte au plus le double de ses éléments en déplacements, et de l'ordre de log₂ *n* allocations ; `ecs.md` amendement 33 point 3 (a) (une place réservée par ajout) est remplacé par cette croissance (le point 3 (a) d'`ecs.md` amendement 33 est remplacé en place, en brouillon) ; **(c)** tout ce qui fait un champ hors de la lecture le fait **exact** (longueur égale à la place tenue) : `new`, `of`, `take_value` (la boîte d'une version devient un `Vec` sans copie ni allocation), `set_from` (une copie exacte, jamais `Vec::clone_from` qui garde une place en trop) ; `from_value`, donc `assign` et l'écriture d'un champ par `SettingSetValue::write` (la copie publiée d'un monde, `copies_for`), et `Clone` : une place exacte (`Vec::with_capacity` de la longueur, jamais le `collect` d'un `Result`, qui laisse une place en trop) ; seul le champ du jeu de lecture, qui grandit par `push_item`, a une place en trop, et il ne sort que par `to_value`, qui copie exactement, une fois, hors image ; **(d)** à l'étape 1c, `swap_value` échange comme avant : la boîte de la version devient le `Vec` du champ (sans copie), et l'ancien `Vec`, exact, redevient une boîte (sans copie) : ni conversion des éléments, ni allocation, ni libération ; la promesse de l'amendement 3 points 6 et 10 tient, sa phrase se lit « garde ses éléments sous la forme d'une version (`SettingValue`), dans un `Vec` exact hors de la lecture, échangé sans conversion ni allocation avec la boîte d'une version » ; au point 6, « même forme que le champ » se lit : mêmes éléments, échangés sans conversion avec le `Vec` exact du champ ; **(e)** de même `KeyedSetting<T>` : ses valeurs dans un `Vec<T>`, son `push_item` par doublement, `write` en place comme avant. Le champ grandit de 16 à 24 octets par liste de réglage `[à vérifier au départ : qu'aucun contrôle de taille d'un jeu de réglages ne s'y oppose]`. **Écarté** : la version tient un `Vec` (24 octets de plus dans `SettingValue`, l'invariant de 24 octets tombe) ; lire la liste entière à part puis poser une seule boîte à la fin (le lecteur ne dit pas à une liste qu'elle est finie : un état caché de plus, ou une méthode de plus au trait, pour le même travail que la croissance par doublement) ; une boîte refaite par blocs (le même carré, divisé). **Essais** (`src/containers.rs`) : `a_long_setting_list_is_read_in_linear_work` (65 536 entiers ajoutés par `push_item` (aucun tas par élément) : au plus `ilog2(65 536) + 2` allocations, comptées ; faute : la place réservée une par une, `reserve_exact(1)`, une allocation par élément) ; `a_setting_list_swaps_without_allocation_whatever_made_it` (des champs faits par `of`, par `take_value`, par `from_value` d'une liste de trois éléments (au travers de `SettingSetValue::write` ; le `collect` d'un `Result` en garderait quatre places), par `clone` et par `set_from` d'une liste qui a grandi par `push_item`, dans un champ qui tenait d'abord plus d'éléments qu'elle (`of` de huit éléments, puis `set_from` d'une liste de trois), chacun échangé avec une version : zéro allocation, zéro libération ; fautes, chacune posée seule : `set_from` par `Vec::clone_from`, qui garde les huit places du champ, une allocation comptée à l'échange ; `from_value` par `collect::<Result<Vec<_>, _>>()`, une allocation comptée à l'échange) ; `a_keyed_setting_grows_in_linear_work` (de même pour `KeyedSetting` ; faute : `reserve_exact(1)`) ; `settings_task_allocates_nothing_in_steady_state` passe sans changement ; `a_list_read_grows_by_one_allocation_per_item`, l'essai d'`ecs.md` amendement 33 point 3 (a) écrit au lot, est retiré, remplacé par les trois | §3.3, §3.9, §6 |
| 6 | (2026-12-02 ; **écrit par l'architecte, validé par DEC-233 après trois lectures de sa conformité**) **Ce que le lot `reflect-variantes-par-nom` gagne, au premier temps, pour les points 4 et 5** (retouché après sa conformité, M1, M5, M6) : `crates/t3dd_settings/src/own.rs` (la constante nommée de la borne haute du plafond, prise par sa plage ; `RegistrySettings::reading_at_launch`) ; `src/registry/build.rs` (`install_files` au plafond le plus haut, puis le refus au plafond résolu après `settle_own`) et `src/registry/engine.rs` (`swap_source` au plafond que donne la source qui arrive) ; `src/containers.rs` (déjà au lot : `Vec`, croissance par doublement, champs exacts, essais) ; `src/file/author.rs` (déjà au lot : le plafond le plus haut) ; la fonction unique du message du plafond, là où R4 la place (`src/file/meaning.rs` ou `src/codes.rs`, et `src/commands/answer.rs`, que le lot gagne) ; les fautes compactes, rangées dans la `FileError` de la première faute de leur entrée, et leur texte écrit au rapport (point 4) : `src/source.rs`, `src/file/mod.rs`, `src/file/author.rs`, `src/file/player.rs`, `src/file/storage.rs`, `src/registry/engine.rs`, `src/registry/types.rs`, `src/commands/edit.rs`, `src/commands/work.rs`, `src/commands/service.rs` (son essai), `src/commands/files.rs`, et hors de la crate `crates/t3dd_engine/src/boot/files.rs` et `crates/t3dd_frame/src/service/birth.rs` ; `docs/manual/settings.md` (la référence générée, refaite par `manual_matches_schema` avec `T3DD_REGENERATE_MANUAL` si le lot change un réglage qu'elle décrit ; le réglage neuf d'un premier état du point 4 étant retiré, elle ne devrait pas changer) ; `tests/files_suite/` et `tests/commands_calls/` (les essais du point 4, dans les fichiers d'essai neufs du lot) ; **hors de `t3dd_settings`** : `crates/t3dd_engine/src/boot/mod.rs` (la ligne de `own` et le rapport des fautes) et `crates/t3dd_engine/tests/launch_list_cap.rs` (neuf). Aucune branche ouverte ne tient ces fichiers (vérifié le 2026-12-02 sur les arbres de travail ouverts). L'ordre ne change pas : le premier temps, puis `commandes-L3-second-temps` | §14 |
| 7 | (2026-12-03 ; **écrit par l'architecte, validé par DEC-233 après deux lectures de sa conformité** ; tranche D1, D2, R1 et l'avis 5 de la relecture complète, tour 2, du lot `reflect-variantes-par-nom`, `.claude/worktrees/comptes-rendus/relecture-reflect-variantes/tour-2-relecteur.md`, et l'arrêt de son auteur, `.claude/worktrees/comptes-rendus/reflect-variantes-par-nom-corrections-tour-1-2026-12-03.md` ; **précise** le point 4 sans rien en retirer, DEC-264 ; une règle : **les mêmes fichiers donnent le même résultat, au démarrage comme au rechargement**) **Retouché le 2026-12-03 après sa conformité** (`.claude/worktrees/comptes-rendus/conformite/reglages-listes-point-7-conformite-2026-12-03.md` : à reprendre, six majeurs, trois mineurs, rien pour le mainteneur ; en brouillon de même ; M1 à M6 et m1 à m3 versés). **(a) Un plafond qui baisse au rechargement (D1).** Le fichier du projet est la seule voie qui change ce plafond ((b)). Quand son échange (`swap_source`) apporte un plafond plus bas que le plafond résolu, le registre rejuge aussitôt, dans cet échange et avant la publication de la passe, les listes de toutes les couches qu'il tient (le joueur, la session et ses entrées adressées, `--set`, les plateformes, les profils, le projet, et dans chaque contexte la scène de sa piste ou le profil de son utilisateur) au plafond neuf. Il le fait par la fonction qui juge une couche à un plafond (`refuse_in_snapshot` et `entry_past_cap`, `registry/build.rs`), une seule écriture, que le gel emploie aussi. Une liste qui le passe est refusée, avec le code et le message d'aujourd'hui. Son refus va avec ceux de l'échange, dans la réponse de la commande qui recharge ou écrit le projet, et en note du lot (`note_refused`). Il nomme le fichier de l'entrée : `user_origin` pour le joueur ; pour une liste de la session venue d'un fichier `--settings-file`, le chemin que le registre garde depuis le gel avec sa clé (la table des listes de la session et du joueur faite au gel, gardée et tenue à jour à chaque échange de ces couches). Il donne aussi la ligne de l'entrée quand elle en a une. Une valeur de la session venue d'une commande ou de `--set` nomme sa source, sans fichier ni ligne. Le réglage retombe sur la source suivante dans la même passe, jugé et publié avec elle, comme au démarrage avec les mêmes fichiers. Quand il monte, une entrée déjà refusée pour le plafond ne revient qu'au prochain chargement de sa couche (`setting.file.reload` de son fichier, le démarrage suivant), comme toute entrée refusée qu'une personne corrige : le registre ne garde pas une valeur qu'il a refusée. **Une liste du fichier du joueur que le registre refuse pour le plafond** (à cette passe comme au gel, point 4 (d)) **n'est pas perdue** : elle entre dans les entrées non appliquées de ce fichier (`KeptPlayerEntry`, raison `Refused(setting.list_too_long)`). La réécriture suivante la recopie (§3.11), jusqu'à ce que le joueur choisisse une valeur pour ce réglage. Le registre garde, avec la source du joueur et avec celle de chaque profil d'utilisateur, les clés dont il a refusé la liste pour le plafond depuis le dernier chargement de ce fichier. Une clé en sort quand ce fichier se charge à nouveau ou quand le joueur pose une valeur pour ce réglage. La copie de `setting.user.save` (`UserWrite`) les emporte. Sa relecture, au plafond en vigueur comme aujourd'hui, garde comme entrée non appliquée, sous `Refused(setting.list_too_long)` et par l'empan de son texte (§3.11), toute entrée d'une de ces clés, quel que soit le plafond à l'enregistrement. La relecture seule ne suffit pas : sous un plafond qui a monté depuis le refus, la liste s'y lirait sans refus et ne serait plus écrite. **Pour l'implémenteur** (seconde lecture de la conformité de ce point) : rejuger les profils du projet couvre aussi leur recueil compilé (`self.book`) : les entrées du recueil sont rejugées avec les fichiers de profils. **Coût** : au nœud S2 de la passe où le fichier du projet abaisse le plafond, une fois, une passe sur les entrées de liste des couches tenues, linéaire en leurs éléments ; jamais dans un jeu livré, qui ne lit pas les fichiers de l'auteur (`setting.author_files`) et où ce plafond, de seule source `project`, ne change pas après le gel. **Quand le plafond ne baisse pas, aucun travail** : l'échange du projet compare le plafond qu'il apporte au plafond résolu, deux entiers, et ne parcourt rien. **(a bis) Un même rechargement qui porte le fichier du projet** (`setting.file.reload` sans chemin, la relecture d'une remise par `backup.restore`) : le fichier du joueur et ceux des profils d'utilisateur s'y lisent au plafond le plus haut, comme au démarrage (point 4 (b)). Le projet s'échange le premier. À partir de son échange, le plafond qu'il apporte ((b)) est le plafond du registre pour tout ce que la passe juge ensuite : une couche échangée, une écriture, la copie de `setting.user.save`. `swap_source` le pose et ne remet plus l'ancien ; `close_pass` le relit à l'identique. **(b) Le plafond qu'apporte un rechargement du projet (D2).** « sa valeur admise, ou le défaut si elle manque ou est refusée » (point 4 (d)) est juste et reste. Le fichier du projet est la seule source qui donne `setting.max_list_items` : `sources = "project"` ; marqué `admin`, il ne prend aucune valeur d'un profil (amendement 24 point 6) ; il n'est pas `simulation`, donc aucune autorité ne l'impose (§3.17 point 2). La résolution qui accueille le fichier qui arrive donne donc son entrée admise, sinon le défaut. Ce n'est jamais le plafond en vigueur tel quel, qui peut venir de l'entrée que le fichier qui arrive vient de retirer. D2 de la relecture est sans objet. Une seule écriture (`arriving_list_cap`), réemployée par (c). **(c) `setting.file.check` et la lecture des valeurs d'un fichier (R1).** Un fichier de l'auteur se lit au plafond le plus haut (point 4 (a)) ; `check_run` et `file_values` (`src/commands/files.rs`) jugent donc ensuite chaque liste lue au plafond qu'aurait la source : pour le fichier du projet, celui de (b) ; pour une autre couche, le plafond résolu ; une liste qui le passe donne un constat `setting.list_too_long` à la ligne de son entrée (`setting.file.check`), ou une entrée refusée sous ce code, retirée des valeurs comparées (`setting.diff`), avec le texte de la fonction unique du message du plafond. La promesse d'avant le lot (la vérification signale une liste trop longue) tient. **(d) La borne d'allocations du cas alterné** de `every_fault_of_a_long_list_keeps_its_place_without_a_text` (point 4), que l'auteur a montré intenable : les éléments donnés en texte allouent dans le lecteur TOML lui-même, et chaque sorte fait croître son propre `further`. Elle se lit : « les allocations comptées pendant la lecture dépassent d'au plus `sortes × (ilog2(n) + 4)` celles du même texte où l'entrée porte le nom d'un réglage d'un module absent (la même lecture du TOML, la valeur non lue) », soit `2 × (ilog2(1 000) + 4)` pour le cas alterné ; le cas d'une seule sorte garde sa borne et sa comparaison écrites. **Accord du point 7 (d) (2026-12-03 ; écrit par l'architecte, validé par DEC-233 après une lecture de sa conformité, ses écarts versés ; tranche l'arrêt de l'auteur du lot, `.claude/worktrees/comptes-rendus/reflect-variantes-par-nom-corrections-tour-2-2026-12-03.md` ; précise (d) sans rien en retirer, DEC-264).** La phrase ci-dessus ne tient pas : 578 allocations lues contre 535 non lues pour le texte alterné de 1 000 éléments (43 de plus, elle en admet 26), et déjà 39 contre 20 pour la même entrée de deux éléments, soit 19 qui ne dépendent pas de *n* ; de 2 à 1 000 éléments, l'écart ne monte que de 24. **D'où vient l'écart fixe** (lu dans le code du lot, tête `e84cb3e7`) : une valeur non lue ne paie que son `KeptEntry` (son nom, la place de son vecteur) ; une valeur lue paie, quel que soit *n*, d'abord ce que coûte toute lecture, admise ou fautive : le jeu de lecture de son ensemble, ouvert à la première lecture (`reading_set`, deux copies des défauts de l'ensemble), le retour du champ à son défaut, et les piles du lecteur de la réflexion, refaites à chaque valeur (`ReflectReader::new` : au moins la pile des cadres et celle des champs vus) ; puis ce que coûte une entrée fautive : la première place du vecteur des erreurs et de celui des sortes, et le texte de la première faute de chaque sorte, que le point 4 promet, mais formé dans une `String` neuve qui grandit par morceaux (`value_error` : trois ou quatre places pour un message de 60 à 100 octets), puis rétrécie en `Box<str>`. **Deux défauts de performance s'y trouvent, qui se suppriment à bon prix ; ce sont des règles (DEC-080), avec un troisième, dans ce qui fait la montée ((iii) ci-dessous)** : **(i) les piles du lecteur de la réflexion se prêtent d'une valeur à l'autre** : `ValueReader` garde un `ReaderStacks` (public dans `t3dd_reflect`, fait pour un chargeur qui lit beaucoup de valeurs) et le prête au lecteur de chaque valeur par `ReflectReader::reusing`, pris et rendu comme il le fait déjà de `sorts` ; une fois les premières valeurs lues, une lecture n'alloue plus rien pour ses piles, à chaque entrée d'un fichier et à chaque `--set` après la première valeur du même lecteur, admise ou non ; une commande d'une seule valeur, qui fait son propre lecteur (`read_value`, `src/commands/answer.rs`, par `read_command_line`), n'y gagne rien, et ce chemin froid ne demande pas de correction (retouché après la conformité courte, m1) ; **(ii) le texte d'une faute se forme en une seule allocation** : `ValueReader` garde un texte de travail, vidé à chaque faute, où s'écrit tout texte de faute qu'il forme (`value_error`, le refus des bornes d'un réglage par clé, le complément d'`auto`), et la `FileError` en reçoit une copie exacte (`Box<str>` de sa longueur, aucun rétrécissement). Esquisse : `fn value_error(error: &ReadError, root: &'static TypeDesc, kind: Option<SettingKind>, cap: Option<u32>, text: &mut String) -> ValueError`, son `message` en `Box<str>`. Le reste de l'écart fixe est juste et reste : le jeu de lecture, une fois par lecteur et par ensemble ; la première place des deux vecteurs, une fois par fichier lu ; le texte de chaque sorte, promis. (i) et (ii) ne changent que `src/file/meaning.rs`, déjà au lot ; `t3dd_reflect` ne change pas. **(iii) Le contrôle de profondeur d'une valeur TOML n'empile que ce qui a une profondeur** (relevé par la conformité courte, `.claude/worktrees/comptes-rendus/conformite/reglages-point-7-d-conformite-2026-12-03.md`, observation hors du texte ; DEC-080) : `Node::check` (`src/file/author.rs`) met aujourd'hui sur sa pile chaque enfant d'un tableau ou d'une table, scalaires compris, alors qu'un scalaire n'a pas de profondeur à contrôler : une liste lue au plafond le plus haut (1 048 576 éléments, point 4) y tiendrait de l'ordre de 24 Mio de pile temporaire (24 octets par entrée), plus la copie de chaque doublement. **La règle** : un enfant scalaire (texte, entier, nombre, booléen) est jugé sur place, du même jugement qu'aujourd'hui (sa profondeur comparée à `max_depth`, à son empan ; une date refusée à son empan), et jamais empilé ; seuls un tableau, une table en ligne, une table ou un tableau de tables vont sur la pile ; le parcours tient une entrée par niveau ouvert (l'itérateur de ce niveau et sa profondeur), non une par frère, si bien que la pile ne passe jamais `max_depth + 1` entrées, quel que soit le nombre d'éléments ; les itérateurs de `toml_edit` 0.25.19 (la version épinglée, `Cargo.lock`) sont déjà chacun une boîte (`ArrayIter`, `InlineTableIter`, `table::Iter` : `Box<dyn Iterator>`, `src/array.rs` l. 25, `src/inline_table.rs` l. 530, `src/table.rs` l. 568 de la crate), faite une fois par conteneur visité aujourd'hui comme demain : la règle n'en ajoute aucune. Les refus restent les mêmes, à la même place et dans le même ordre de premier refus rencontré `[à vérifier au départ : si un essai fixe l'ordre de deux refus d'une même valeur, il passe sans changement ; sinon l'ordre du parcours en profondeur par niveau, le même que l'ordre du texte, est retenu et l'essai le dit]`. **Écarté** : n'empiler que les conteneurs, frères compris (une liste de 1 048 576 petits vecteurs tiendrait encore autant d'entrées) ; un parcours par appels récursifs (le texte déciderait de la profondeur d'un appel, ce que la pile explicite évite). `src/file/author.rs` est déjà au lot (point 3, point 4 (a)) : (iii) y tient, sans fichier de plus. **La borne juste compare la montée, pas le coût total** : (d) se lit désormais « les allocations de la lecture, moins celles du même texte où l'entrée porte le nom d'un réglage d'un module absent, dépassent d'au plus `(sortes + 1) × (ilog2(n) + 2)` la même différence prise pour la même entrée de `sortes` éléments, un de chaque sorte », soit `3 × (ilog2(1 000) + 2) = 33` pour le cas alterné (deux éléments à la base). La montée ne compte que ce qui grandit avec *n* : le `further` de chaque sorte, et la pile du contrôle de profondeur de la valeur lue (`Node::check`, qui ne tourne que pour une clé trouvée, jamais pour l'entrée d'un module absent), chacun par doublement, donc chacun au plus `ilog2(n) + 2` allocations ; la liste du jeu de lecture, elle, ne grandit pas dans le cas alterné : un élément refusé n'y entre jamais (un entier est lu entier, puis ajouté seulement s'il est admis). L'auteur la mesure à 24 en tout ; d'après la lecture du code, non mesuré : deux `further` de 499 fautes, huit places chacun, et la pile de `Node::check`, huit places de plus qu'à deux éléments (retouché après la conformité courte, M2). Après (iii), cette pile ne grandit plus avec *n* : la montée attendue tombe aux deux `further`, et la borne, inchangée, reste une borne haute. La phrase d'avant prenait le coût fixe pour une croissance ; aucune promesse ne tombe : rien ne grandit avec *n* qu'une place par doublement, aucun texte n'est formé par faute pendant la lecture, et l'écart fixe est désormais borné à part, par l'essai de module ci-dessous. Le cas d'une seule sorte garde sa borne et sa comparaison écrites. **Essais de l'accord** : dans `every_fault_of_a_long_list_keeps_its_place_without_a_text`, le cas alterné comparé ainsi, par quatre lectures comptées (le texte alterné de 1 000 et de 2 éléments, chacun lu tel quel et sous le nom `water.weights` d'un module connu jamais pris) ; ses deux fautes du point 4 restent, chacune posée seule : le texte de chaque faute formé à la lecture (une montée d'au moins 998) ; une faute d'une autre sorte que la première de l'entrée dans sa propre `FileError` (au moins 499) ; et, neuf, `a_warm_value_reader_allocates_only_the_text_of_a_fault` (essai de module de `src/file/meaning.rs` : un même `ValueReader` lit une fois une valeur admise puis une valeur hors bornes d'un réglage borné du registre, `setting.max_text_bytes` par exemple, le vecteur des erreurs réservé, la même table des lignes pour les quatre lectures (elle se fait à la première place demandée : neuve, elle compterait une allocation de plus ; m2) ; puis les relit, comptées : la valeur admise, aucune allocation ; la valeur fautive, une seule, son texte ; fautes, chacune posée seule : `ReflectReader::new` à chaque valeur, au moins une allocation pour la valeur admise ; le texte formé dans une `String` à lui puis rétréci, au moins deux pour la valeur fautive) `[à vérifier au départ : que le lecteur de la réflexion n'alloue rien d'autre pour un nombre hors bornes d'un réglage seul ; sinon l'essai dit la valeur fautive égale à son texte plus ce que le lecteur de la réflexion alloue pour la même faute, compté au départ et écrit dans l'essai avec sa raison, et ce surplus est nommé à l'agent qui conduit]` (retouché après la conformité courte, M1) ; et, neuf pour (iii), `checking_a_list_of_scalars_stacks_none_of_its_items` (essai de module de `src/file/author.rs` : `Node::check` de l'entrée d'un texte qui tient une liste de 2 entiers, puis de 65 536, compté : le même nombre d'allocations ; une liste de petits vecteurs plus profonde que `max_depth` reste refusée à l'empan de l'élément fautif, et une date dans une liste à la sienne ; faute posée seule : chaque élément empilé, comme aujourd'hui, au moins `ilog2(65 536) − 1 = 15` allocations de plus). **Essais** : `a_reload_that_lowers_the_cap_refuses_the_longer_lists_of_every_layer` (`tests/commands_calls/` : gel au plafond 2 048, une liste du joueur de 800 éléments ; le projet réécrit à 512 et rechargé : la liste du joueur est refusée, le réglage retombe comme au démarrage avec les mêmes fichiers, dans la version publiée de cette passe, et le refus est dans la réponse du rechargement ; une scène d'une piste née avant le rechargement tient une liste de 800 : refusée de même ; dans la passe du rechargement, après lui, un `setting.set` d'une liste de 800 dans la session : refusé ; fautes, chacune posée seule : seule la couche qui arrive jugée, la liste de 800 encore servie ; les contextes oubliés, la liste de la scène encore servie ; l'ancien plafond remis après l'échange, la liste admise et servie) ; `a_raised_cap_brings_a_refused_list_back_at_its_next_loading` (gel à 1 024, une liste du joueur de 1 500 refusée ; le projet seul rechargé à 2 048 : toujours refusée ; `setting.file.reload` du fichier du joueur : gardée ; faute : le fichier du joueur relu avec `RegistrySettings::default()`, refus à l'élément 1 025) ; `a_reload_of_every_file_that_raises_the_cap_keeps_the_players_list` (gel à 1 024 ; le fichier du projet réécrit à 2 048 et celui du joueur avec une liste de 1 500 ; un seul `setting.file.reload` sans chemin : la liste est gardée, comme au démarrage ; fautes, chacune posée seule : le fichier du joueur lu au plafond résolu, refus à l'élément 1 025 ; la couche du joueur jugée au plafond d'avant la passe, la liste refusée) ; `the_cap_a_reload_brings_is_the_entry_of_the_arriving_project` (`tests/commands_calls/` : un fichier du projet qui posait 4 096 et tient une liste de 2 000 perd son entrée et se recharge : la liste est refusée à 1 024, comme au démarrage avec le même fichier ; faute : le plafond en vigueur pris, la liste gardée) ; `a_players_list_refused_for_the_cap_survives_the_next_save` (`tests/commands_calls/` : la liste de 800 du premier essai, refusée au rechargement du projet à 512, puis `setting.user.set` d'un autre réglage et `setting.user.save` : le fichier réécrit tient encore la liste ; puis le projet seul rechargé à 2 048 avant un second enregistrement : le fichier tient encore la liste ; fautes, chacune posée seule : la relecture de l'enregistrement faite au plafond le plus haut, la liste lue sans refus, absente du fichier ; les clés refusées oubliées, la liste lue sans refus à 2 048, absente du fichier) ; `file_check_reports_a_list_past_the_cap_it_would_have` (plafond 1 024, un fichier du projet sans entrée de plafond tient une liste de 1 500 : `setting.file.check` rend un constat `setting.list_too_long` à la ligne de l'entrée, et `setting.diff` une entrée refusée sous ce code, hors des valeurs comparées ; faute : la lecture au plus haut sans jugement, aucun constat). **Fichiers** : `src/registry/engine.rs`, `src/registry/build.rs` (la table des listes de la session et du joueur gardée après le gel), `src/commands/files.rs`, `src/file/player.rs` et les fichiers d'essai neufs, déjà au lot ; `src/commands/player.rs` (les clés refusées emportées par `UserWrite` et gardées à la relecture), qui entre au lot ; `src/commands/edit.rs` (déjà au lot) pour l'ordre des échanges d'un rechargement complet | §3.10, §3.11, §9, §12 |

**Amendement 26 (2026-12-03, la source « Global » ; validé par le mainteneur le 2026-12-03 au questionnaire (« Oui, ajoute-le ») pour son principe ; son texte écrit par l'architecte, validé par DEC-233 après une lecture de sa conformité, ses écarts versés)** : la demande A d'`editeur-reglages.md` (§3.4, §3.4bis, §13.5), rendue nécessaire par la hiérarchie que le mainteneur a choisie pour les réglages (« reglage Default > global > projet en hierachie », questionnaire du 2026-12-03) : **une septième source, affichée « Global » et nommée `all_projects`** dans le code, les commandes, les fichiers et les essais, **sous le projet et au-dessus du défaut déclaré**. Le mot `global` n'est pas repris dans le code : il nomme déjà une portée de ce registre (`scope = global`, `x-t3dd-scope`), et un schéma qui porterait `"x-t3dd-scope": "global"` et `"x-t3dd-sources": ["global", …]` dirait deux choses sous un mot ; « Global » reste le mot affiché. Cet amendement change une promesse de ce design validé, la constante « six sources » (§9, « Constantes gardées en dur ») : ce changement est au mainteneur (DEC-264), qui l'a donné. **Rien d'autre n'est retiré** : l'ordre relatif des six sources ne bouge pas ; aucun fichier existant ne change de sens (aucun ne tient d'entrée Global) ; la fonction d'écriture du §3.8, la lecture sans coût du §3.9, la règle de composition des profils, les portées, le fichier du joueur et la règle `admin` (amendement 24) restent ce qu'ils sont ; l'ordre reste une constante du code, et aucune source ne s'ajoute ni ne s'insère en cours d'exécution (EX-22). Code lu pour l'écrire : `develop` `8e48c20b` (`crates/t3dd_settings`, `crates/t3dd_settings_macros`, `crates/t3dd_engine/src/boot/`). Le statut et le bloc « Validation » ne changent pas. Rien ne se code avant la validation de ce texte par l'agent qui conduit, après sa conformité. **Repris le 2026-12-03 après sa conformité** (`.claude/worktrees/comptes-rendus/conformite/reglages-amendement-26-conformite-2026-12-03.md`, à `e0eb1821` : cinq majeurs, six mineurs, tous versés ; toujours en brouillon, même marque) : les réglages du registre et de l'outillage (`setting.*`, `dev.*`) n'admettent pas Global, et l'amendement 25 reste vrai tel qu'il est (point 7, M1) ; la liste des fichiers du lot complétée, les essais de la façade rangés dans `t3dd_engine` (point 13, M2) ; un essai par commande changée (point 12, M3) ; ce que voit un agent par l'hôte sans fenêtre `p1-settings-host`, et le rechargement par chemin fermé hors de `Development` (point 5, M4) ; toute commande qui vise Global là où il n'existe pas répond `setting.all_projects_absent` (point 8, M5) ; les renvois au §3.11 et au §8 (m1), l'ordre de lecture réel (m2), l'ordre des deux codes « absent » (m3), le nom de la source au manuel (m4), les autres mentions de « six sources » (m5), les noms `controls.look.` (m6). Rien n'est retiré d'une promesse validée (DEC-264).

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Ce qu'elle fait mieux, et l'état de l'art.** Unreal range les fichiers propres à la machine et à l'utilisateur, hors dépôt, **au-dessus** du projet et de la plateforme du projet (spec `pilotage-et-automatisation.md`, CL-24) : un fichier personnel change en silence ce que fait le projet, et rien ne dit d'où vient la valeur. Ici, Global est **sous** le projet, qui l'emporte toujours ; la provenance nomme son fichier et sa ligne (`setting.source.list`) ; une écriture en Global sous une valeur du projet le dit avant d'écrire (essai à blanc, `setting.masked`) ; Global n'existe ni dans un jeu livré, ni dans l'export web, ni dans la CI, un banc ou un serveur (point 5) ; un réglage `simulation` le refuse (point 7) ; la préparation d'un jeu livré liste ce qui en vient (point 11). Les outils de référence rangent de même le choix de la personne pour tout son poste sous celui du dépôt : `git config` lit les fichiers `system`, `global` (`~/.gitconfig`) et `local` dans cet ordre, « with last value found taking precedence over values read earlier » (https://git-scm.com/docs/git-config, section FILES, lue le 2026-12-03) ; l'éditeur de code de Microsoft : « Workspace settings are specific to a project and override user settings », et certains réglages n'y sont admis qu'au niveau de la personne (https://code.visualstudio.com/docs/configure/settings, lue le 2026-12-03). Ce design les rejoint pour l'ordre et les dépasse par la provenance à la ligne, l'avertissement avant l'écriture et l'absence garantie hors d'un hôte de développement. Aucun effet sur l'image ni sur le temps d'une image (point 10) : rien pour C-10 ni C-11 | §1, §8 |
| 2 | **La constante : sept sources.** Du plus faible au plus fort : 1 défaut déclaré ; **2 Global (`all_projects`)** : la personne, pour tous ses projets, sur ce poste ; le fichier Global (point 4) ; gardé sur le poste, jamais versionné ni livré ; 3 projet ; 4 plateforme ; 5 scène ; 6 utilisateur (le joueur) ; 7 session. Dans le code, `Source::AllProjects`, entre `Declared` et `Project` ; `Source::ALL` en compte sept ; `as_str` rend `all_projects` ; `SourceSet` reste un octet (sept bits). La ligne « nombre et ordre des sources » des constantes se lit « sept, §3.4 et amendement 26 » ; le paragraphe « Pourquoi six, et pas seize » du §3.4 se lit « sept » : « qui décide » donne le code, la personne pour tous ses projets, le projet, l'appareil, la scène, le joueur et la session. **Toute autre mention de « six sources » dans ce design** (§1, §2, §3.1, §3.16, §7, §8) se lit « sept sources » ; la table des portées du §3.4 gagne Global à sa place : `global` et `output` ont pour sources défaut, Global, projet, plateforme, utilisateur, session ; `track` les sept ; `user` défaut, Global, projet, plateforme, utilisateur, session (pour un réglage qui admet Global, point 7). **Le rang d'une source n'est écrit nulle part hors du code** (vérifié à `8e48c20b`) : les fichiers, le schéma (`x-t3dd-sources`), la provenance et les réponses nomment les sources ; seuls deux mots d'événement portent un rang (le mot de tête de `setting.changed`, le premier mot de `setting.file.changed`, `commands/topics.rs`), codé et décodé par `Source::ALL` au même endroit et jamais gardé dans un fichier : les rangs de `project` à `session` y montent d'un, sans autre effet | §3.4, §4, §9 |
| 3 | **Les quatorze positions.** La règle de composition vaut pour Global comme pour les autres sources : ses valeurs directes, puis les profils qu'il choisit (`[select]`), juste sous le projet. Le parcours devient, de la plus forte à la plus faible : session (directes, d'abord `nom@piste`, puis `nom` ; profils choisis) ▸ utilisateur ▸ scène ▸ plateforme ▸ projet ▸ **Global : directes ▸ Global : profils choisis** ▸ défaut : profils choisis par défaut ▸ défaut déclaré. « Douze positions » se lit « quatorze » (§3.4, §3.7, §3.10 ; commentaires de `registry/types.rs` et `registry/mod.rs`). **Conséquence, écrite pour qu'un auteur la devine** : le projet bat Global en entier, profils compris ; un projet qui choisit le niveau « élevé » donne les valeurs de ce profil même là où Global pose une valeur directe ; la ligne de Global est alors `masked`, et la provenance nomme le profil et le sélecteur du projet. Un profil choisi par Global vaut là où ni le projet ni une source plus forte ne choisit ni ne pose. Le reste de la règle ne change pas | §3.4, §3.7 |
| 4 | **Le fichier Global.** Un fichier de l'auteur : TOML 1.1, `format = "t3dd.settings.v1"` en tête, lu par `toml_edit` et édité en gardant sa forme (commentaires, ordre, une clé par ligne, triée quand le registre écrit), comme `settings/project.toml` ; couche `FileLayer::AllProjects`, dont la règle unique du format (amendement 18 point 13, `file_format(chemin, couche)`) dit TOML. **Ses sections** : `[values]` et `[select]` seulement ; une autre section (`[platforms]`, `[profiles.*]`, `[match]`, `[limits]`) est refusée à la lecture, avec sa position (`setting.file_invalid`, « the all-projects file holds values and choices of profiles only »), et reste dans le fichier comme toute ligne refusée d'un fichier de l'auteur. Raison : les profils et les plateformes sont au projet ; un fichier de la personne qui en définirait changerait ce que veulent dire les choix du projet. **Sa place** : la racine logique `user:` (le dossier de configuration que donne le système, §3.11, §3.19), au chemin du réglage `setting.all_projects_file` (point 6), `t3dd/all-projects.toml` par défaut, à côté du dossier `t3dd/projects` des fichiers du joueur de développement. **Absent** : la source est vide ; la première écriture le crée, avec sa ligne `format`. **Pas de directive de schéma** (`setting.schema_directive` ne s'y applique pas) : le schéma est celui d'un projet (`.t3dd/schema/settings.schema.json`), et un fichier pour tous les projets n'en nomme aucun ; la fenêtre Réglages de l'éditeur est l'outil pour l'écrire (renvoi daté au §3.11, « Le schéma écrit dans le projet », et au §8, T-REG-4). **Une faute n'arrête jamais un démarrage** (renvoi daté à la table des erreurs du §3.11) : chaque entrée fautive est dite avec sa ligne et sa colonne (réponse du démarrage, journal, `setting.file.list`), les autres sont posées ; `setting.strict_files` ne s'y applique pas : il est fait pour la CI, qui ne lit pas ce fichier (point 5), et un fichier de la personne ne doit pas l'empêcher d'ouvrir chacun de ses projets. **Écriture** : par `PersistCtx::replace_file`, la version d'avant gardée (`backup.list`, `backup.restore`) ; le contrôle d'empreinte du §3.11 vaut : un fichier changé sur le disque depuis sa lecture n'est pas réécrit (`command.conflict`, avec `setting.file.reload`). **Les gardes de l'amendement 24** : le fichier est sous la racine `user:`, déjà gardée en entier (amendement 24 point 4 (c)) ; rien à ajouter à `files_guard` | §3.11 |
| 5 | **Où elle existe.** Global n'est lu que par un hôte de profil **`Development`** (l'éditeur, l'outil `t3dd`, un jeu lancé par l'outil, les programmes des mires), derrière `setting.author_files`. **Jamais par un jeu livré** (`ShippedGame`), par deux verrous : le build sans l'option `author-files` (aucun lecteur TOML) et le profil ; **jamais cuit** dans la table que prépare un jeu livré, faite des seules sources du projet et de ses plateformes (§3.11 ; point 11) ; jamais dans l'export web, qui est un jeu livré. **Jamais par un hôte `Headless`** (la CI, un banc, un serveur) : précision de ce design sur la demande A, qui disait « un hôte de développement » ; un banc ou la CI rend le même résultat sur toutes les machines, quoi que la personne ait écrit pour elle. Quatre endroits le tiennent : la façade ne lit pas le fichier hors de `Development` (`crates/t3dd_engine/src/boot/files.rs`, `Reader`, à côté de la lecture du projet) ; le registre refuse au gel une source préparée de couche `AllProjects` hors de `Development` (`registry/build.rs` ; une erreur du gel, nommée, jamais une valeur posée) ; **l'échange** d'une source préparée après le gel la refuse de même (`registry/engine.rs`, l'hôte lu par `DeclIndex::host()`), si bien qu'aucune relecture ne la fait entrer ; et **les commandes qui nomment un chemin** (`setting.file.reload {path}`, `setting.file.check {path}`, `setting.file.migrate {path}`) répondent `setting.all_projects_absent` hors de `Development` quand le chemin est celui de `setting.all_projects_file` (`layer_of`, `commands/files.rs`, le classe `AllProjects` ; point 8), sans rien lire ni échanger. Les essais ne lisent jamais le fichier de la personne qui les lance : aucun essai d'aujourd'hui ne démarre la façade en `Development` (vérifié à la conformité : les hôtes d'essai de la façade sont `Headless`, avec les dossiers de l'utilisateur donnés en faits), et les essais neufs de ce lot démarrent un hôte `Development` sur une racine `user:` à eux. **L'hôte sans fenêtre des agents** (`examples/p1-settings-host`, outil de profil `Headless`, qui sert les réglages par MCP, PIL-5) ne lit donc jamais Global : un agent y voit les valeurs du projet sans celles de la personne, comme la CI ; il le constate (PIL-4) : `setting.file.list` n'y a pas de ligne Global, `setting.source.list` n'y nomme jamais Global, et toute commande qui vise Global y répond `setting.all_projects_absent`, dont le message nomme le profil de l'hôte. **La voie d'un agent vers Global** est un hôte `Development` : le lien de l'éditeur, ouvert au pas 3 d'`editeur.md` (demande C d'`editeur-reglages.md`), et l'outil `t3dd` quand il sera écrit (`crates/t3dd_cli`, vide aujourd'hui) ; d'ici là, seule la personne écrit Global, par la fenêtre Réglages (lot L2 d'`editeur-reglages.md`, qui part après ce lot). `p1-settings-host` ne change pas. **L'ordre de lecture au démarrage** : aujourd'hui, la façade lit les fichiers du projet, puis ceux de `--settings-file` (`boot/mod.rs`) ; le fichier Global se lit **avant** ceux du projet, sous les mêmes limites qu'eux (`Reader`, `FileLimits` du défaut). L'ordre de lecture ne change aucune valeur, la résolution allant par rang ; et Global ne donne jamais les bornes de lecture (`setting.file_max_bytes`, `setting.file_max_depth` sont des réglages du registre, qui ne l'admettent pas, point 7). `value_before_freeze` prend la couche Global à son rang pour les réglages qui l'admettent | §3.2, §3.11, §3.19 |
| 6 | **Le réglage `setting.all_projects_file`**, déclaré dans `FileSettings` (`commands/declared.rs`), à côté de `setting.dev_user_dir` : texte, un chemin dans le stockage de l'utilisateur ; défaut dérivé `derived(all_projects_file_rule, reads = ["os.user_config_dir"])` : `t3dd/all-projects.toml` (constante `Fixed (format)` à côté de `DEV_USER_FOLDER`) quand le système donne un dossier de configuration, vide sinon ; **vide = pas de source Global** (rien n'est lu, rien n'est écrit, et les commandes le disent, point 8) ; origine « fact: os.user_config_dir: outside every project, one file for all the projects of the person » ; sources `session` seulement (un projet ne déplace jamais le fichier d'une personne, et le réglage ne peut pas venir du fichier qu'il désigne) ; `writer = author` ; portée `global` ; **marqué `admin`** (il décide d'où viennent des valeurs, amendement 24 point 1) ; prise d'effet `reload(resource("settings_files"))`, comme `setting.dev_user_dir` | §9 (Réglages) |
| 7 | **Ce qu'elle admet** (`t3dd_settings_macros`). Le mot `all_projects` entre dans `sources = "…"`. **Règle par défaut de la macro**, sans rien écrire : une déclaration qui admet `project` admet aussi `all_projects` ; les réglages dont le nom commence par `editor.` ou par `controls.look.`, qui n'admettent pas `project` (T-EDI-6), admettent `all_projects` : ce sont les préférences de l'éditeur, premier usage de Global (choix du mainteneur, « En global »). La macro range un réglage par son nom entier, comme elle le fait déjà pour la famille `editor` (`expand.rs`). **Jamais** : un réglage `simulation` (deux personnes dans une même partie verraient deux mondes) : la règle par défaut ne l'y ajoute pas, et la macro refuse à la compilation `all_projects` écrit sur un réglage `simulation` (« a simulation setting never comes from the all-projects file: two people in one game would see two worlds ») ; un réglage du build (il n'a aucune source) ; **les réglages du registre lui-même, dont le nom commence par `setting.`** (M1) : ils disent comment les fichiers se lisent, où ils sont et ce qu'ils peuvent tenir (`setting.max_list_items`, `setting.max_text_bytes`, `setting.max_profile_depth`, `setting.file_max_bytes`, `setting.file_max_depth`, `setting.user_file`, `setting.facts_override`, `setting.schema_path`, `setting.all_projects_file`…) ; l'amendement 25 (points 4 et 7, validés) tient le plafond des listes pour « de seule source projet », et il le reste : la règle par défaut ne leur ajoute pas Global, et la macro refuse `all_projects` écrit à la main sur eux (« a setting of the registry itself never comes from the all-projects file: it says how the files are read ») ; **les réglages de l'outillage, dont le nom commence par `dev.`** (M2) : leurs hôtes (`cargo xtask`, `tools/check.sh`, la CI) ne lisent jamais Global (point 5), et une source qu'aucun de leurs hôtes ne lit serait une promesse sans effet ; la règle par défaut ne la leur ajoute pas, la macro refuse `all_projects` écrit à la main sur eux, et la colonne « Sources » de `docs/manual/workspace-tools.md`, que compare l'essai `the_table_of_the_manual_says_what_the_declarations_give` (`xtask/src/settings.rs`), ne change pas. Pour tout autre réglage, `all_projects` écrit à la main est admis. Une valeur Global d'un réglage qui ne l'admet pas est refusée à la lecture avec sa position et gardée dans le fichier ; par commande, `setting.source_not_allowed`, qui nomme les sources admises (amendement 14 point 12). **Les portées** : un réglage `track`, `output` ou `user` qui admet Global en reçoit une entrée commune (un fichier ne porte pas d'adresse, comme le projet) ; un réglage marqué `admin` qui admet `project` et n'est ni `setting.*` ni `dev.*` admet Global (les programmes de `project.*` admettent `user, session` et ne sont donc pas touchés), et toute écriture par commande passe la porte de l'amendement 24 (point 8). Le schéma publie `all_projects` dans `x-t3dd-sources` ; `setting.describe` le liste parmi les sources admises | §3.3, §3.20, §4 |
| 8 | **Les commandes** (§9). **Neuves** : `setting.all_projects.set` (`name`, `value`, `select` pour un choix de profil, `dry_run?`) et `setting.all_projects.clear` (`names` ou `prefix` ou `all`, `dry_run?`), comme `setting.project.set` et `setting.project.clear` : état relu ; le fichier Global édité en gardant sa forme, créé s'il manque ; classe `persist` ; destructrice : oui, retour `backup.restore`, la copie gardée (amendement 23) ; événements `setting.changed`, `setting.file.changed`. Une écriture sous une valeur plus forte répond `setting.masked` en nommant ce qui masque, et l'essai à blanc le dit avant (§3.8). **Toute commande qui vise la source Global là où elle n'existe pas** (M5, REG-14 : jamais une écriture ni une lecture sans effet en silence) répond un refus et ne fait rien d'autre : rien n'est écrit, lu ni échangé. Ce sont `setting.all_projects.set`, `setting.all_projects.clear`, `setting.save {to: all_projects}`, `setting.diff` dont `a` ou `b` vaut `all_projects`, `setting.list {winning_source: all_projects}`, et `setting.file.reload`, `setting.file.check` et `setting.file.migrate` avec pour `path` le chemin de `setting.all_projects_file` (point 5). **L'ordre des deux refus** (m3) : sans l'option `author-files`, `setting.author_files_absent` (§3.11), d'abord ; un jeu livré, toujours construit sans elle (DEC-113), répond donc celui-là ; sinon, là où la source n'existe pas (hôte d'un autre profil que `Development`, ou `setting.all_projects_file` vide), un **code neuf** de la liste fermée, `all_projects_absent`, au message « this host reads no all-projects file: its profile is <profil>, not development, or setting.all_projects_file is empty ». Un `setting.save {to: all_projects}` refusé garde ses valeurs dans la session (`keep_in_session` sans objet : rien n'en part). **Changées** : `setting.save` prend `to: user\|project\|platform\|all_projects` ; `setting.list` gagne `winning_source?` (seulement les réglages dont la source gagnante est celle-là ; pour le point 11 et le filtre `@source:all_projects` de l'éditeur) ; `setting.diff` accepte `all_projects` pour `a` ou `b`. **Qui nomment Global sans changer de forme** : `setting.source.list` et `setting.get` (`effective`, `candidates`, `would_return` : la source `all_projects`, son fichier, son chemin logique `user:t3dd/all-projects.toml` et sa ligne), `setting.list` (la source gagnante), `setting.describe` (les sources admises), `setting.export {include: explicit}` (ses entrées, avec leur provenance), `setting.file.list` (une ligne, source `all_projects`, format TOML, empreinte, état, erreurs), `setting.file.reload`, `setting.file.check {path}` et `setting.file.migrate {path}` sur ce fichier, le schéma (`x-t3dd-sources`), les sujets `setting.changed` et `setting.file.changed`. **La porte de l'amendement 24** (point 4 (a)) : les deux commandes neuves vérifient, par les noms qu'elles donnent, l'écriture d'un réglage marqué ; les seize commandes vérifiées deviennent dix-huit, leur classe inchangée. Le terminal, MCP et UTCP les ont par la macro des commandes (étape `command-parity`) ; l'essai de surface compte exactement les commandes `setting.*` (amendement 18 point 15) : deux de plus | §9 |
| 9 | **Le manuel** (`docs/manual/settings.md`, en anglais, écrit par le lot). La table « Where a value comes from » gagne, entre `default` et `project`, la ligne « `all_projects` (“Global” in the editor) \| `t3dd/all-projects.toml` in your configuration folder, outside every project (`setting.all_projects_file`) \| you, for all your projects on this computer ». Un paragraphe neuf dit : ce qu'elle est (vos choix pour tous vos projets, sur ce poste) ; qu'elle est sous le projet, qui l'emporte, profils compris ; qu'elle n'est lue que par l'éditeur, l'outil et ce qu'ils lancent, jamais par un jeu livré, la CI, un banc ou un serveur ; qu'un réglage de simulation, un réglage du registre (`setting.*`) et un réglage de l'outillage (`dev.*`) ne la prennent jamais ; qu'un hôte sans fenêtre (dont celui qui sert les réglages aux agents) ne la lit pas et le dit ; comment l'écrire (`setting.all_projects.set`, la cible « Global » de la fenêtre Réglages) et voir d'où vient une valeur (`setting.source.list`) ; qu'une faute dans ce fichier n'arrête jamais un démarrage ; que la préparation d'un jeu livré liste ce qui en vient. La liste générée des réglages montre `all_projects` parmi les sources de chacun | `docs/manual/settings.md` |
| 10 | **Le coût** (DEC-080). Une lecture de réglage : rien ne change (un champ de la copie publiée, §3.9). Une résolution, faite seulement quand quelque chose change : deux positions de plus, essayées seulement pour un réglage qui admet `all_projects`, chacune une recherche dans l'instantané de la source, comme pour le projet ; aucune allocation après le gel. La mémoire : un instantané de source de plus, de la taille du fichier, aucun quand le fichier manque. Le démarrage d'un hôte `Development` : un fichier lu de plus, sur le fil de démarrage, avant le gel (quelques dizaines de lignes ; `toml_edit` lit 1 000 clés en 0,34 ms, §3.11). Les événements gardent leurs six mots. Jamais sur le chemin d'une image | §5, §6 |
| 11 | **Ce que ce design fournit à `application-native.md`** (P7, la demande F d'`editeur-reglages.md` §13.5, que ce design reprend à son compte) : la préparation d'un jeu livré lit `setting.list {winning_source: all_projects}` dans l'hôte de développement de la personne qui prépare, liste les réglages dont la valeur effective vient de Global (le jeu livré ne les aura pas), et propose de les mettre dans le projet (`setting.project.set`) ou de partir sans eux ; la table qu'elle cuit ne prend jamais la source Global. `application-native.md` n'est pas écrit : la demande y entre à son écriture | §3.16 |
| 12 | **Les essais**, chacun avec sa faute posée. Dans `t3dd_settings` : `the_seven_sources_keep_the_order_of_the_six` (faute : `AllProjects` rangé ailleurs qu'entre `Declared` et `Project`, ou deux des six permutées) ; `all_projects_is_under_project_and_over_default` (une valeur à chaque niveau : le projet gagne ; le projet retiré, Global reparaît ; Global retiré, le défaut ; faute : Global au-dessus du projet, ou un retrait qui saute un niveau) ; `a_project_value_beats_the_all_projects_one` (une écriture Global sous une valeur du projet est gardée dans le fichier et répond `setting.masked` en nommant le projet, l'essai à blanc le dit avant ; faute : l'avertissement absent, ou la valeur jetée) ; `a_profile_chosen_by_the_project_beats_an_all_projects_value` (faute : les positions de Global rangées au-dessus des profils choisis par le projet) ; `a_profile_chosen_in_all_projects_applies_under_the_project` (faute : le `[select]` du fichier Global ignoré) ; `the_freeze_refuses_an_all_projects_source_outside_development` (faute : le contrôle du gel retiré) ; `the_swap_refuses_an_all_projects_source_outside_development` (une source préparée de couche `AllProjects` remise après le gel d'un hôte `Headless` n'est pas échangée ; faute : le contrôle de l'échange retiré) ; `a_command_by_path_on_the_all_projects_file_outside_development_says_absent` (`setting.file.reload`, `check` et `migrate` sur ce chemin, hôte `Headless` : `setting.all_projects_absent`, rien de lu ni d'échangé ; faute : `layer_of` le classe et la relecture le fait entrer) ; `simulation_setting_refuses_all_projects` (à la lecture, l'entrée refusée avec sa position et gardée ; par commande, `setting.source_not_allowed` ; faute : la règle par défaut ajoute `all_projects` à un réglage `simulation`) ; `the_default_rule_admits_all_projects_where_project_is` (faute : un réglage qui admet `project`, un réglage `editor.*` ou un réglage `controls.look.*` laissé sans Global) ; `the_registry_and_tooling_settings_never_admit_all_projects` (`setting.max_list_items`, `setting.file_max_bytes`, un réglage `dev.*` qui admet `project` : sans `all_projects` dans leurs sources publiées ; faute : la règle par défaut les touche, et le plafond des listes de l'amendement 25 viendrait de Global) ; `all_projects_file_keeps_comments` (changer une valeur est un diff d'une ligne, commentaires et ordre gardés, la version d'avant dans `backup.list` ; faute : le fichier réécrit en entier) ; `all_projects_file_changed_on_disk_is_not_written_over` (faute : le fichier changé à la main écrasé) ; `all_projects_file_holds_values_and_choices_only` (une section `[profiles.*]` et une section `[limits]` refusées avec leur position et gardées ; faute : une section de profils appliquée) ; `a_broken_all_projects_file_never_stops_the_start` (avec `setting.strict_files` vrai ; faute : la règle stricte appliquée au fichier Global) ; `an_empty_all_projects_file_setting_means_no_source` (faute : un chemin vide lu comme la racine `user:`) ; `all_projects_commands_say_absent_where_there_is_no_source` (hôte `Headless`, puis réglage vide : chacune des commandes du point 8 qui vise Global, dont `setting.save {to: all_projects}` et `setting.diff {a: all_projects}`, répond `setting.all_projects_absent`, aucun fichier écrit, les valeurs de `setting.save` restées en session ; sans l'option `author-files`, `setting.author_files_absent` d'abord ; faute : une écriture au chemin par défaut, jamais relue, ou un refus muet) ; `the_all_projects_file_setting_is_marked_admin` (faute : la marque retirée) ; `an_all_projects_write_of_a_marked_setting_waits_for_a_person` (sans `admin` ; faute : les deux commandes laissées hors de la porte) ; `events_carry_each_of_the_seven_sources` (chaque source, aller et retour par les mots de `setting.changed` et de `setting.file.changed` ; faute : un rang codé sur l'ancienne table) ; `source_list_names_the_all_projects_file_and_line` (faute : la provenance dit `project`, ou pas de ligne) ; `setting_list_keeps_only_the_winning_source_asked` (faute : le filtre retient un réglage où Global n'est qu'un candidat masqué) ; **un essai par commande changée** (M3) : `save_to_all_projects_writes_the_file_once_and_leaves_the_session` (`setting.save {names, to: all_projects}` : le fichier Global écrit une fois, sa version d'avant gardée, les valeurs quittent la session sans changer la valeur effective ; faute : l'écriture part au fichier du projet, ou les valeurs restent en session) ; `diff_compares_the_all_projects_source` (`setting.diff {a: all_projects, b: project}` rend les réglages qui diffèrent avec les deux valeurs ; faute : `all_projects` refusé comme côté, ou lu comme le projet) ; `export_explicit_carries_the_all_projects_entries` (`setting.export {include: explicit, with_provenance: true}` porte les entrées Global, source `all_projects`, fichier et ligne, et se réapplique par `setting.import` ; faute : les entrées Global absentes, ou rangées sous `project`) ; `file_list_has_one_all_projects_row` (une ligne, source `all_projects`, format TOML, empreinte, état, erreurs ; aucune ligne quand la source n'existe pas ; faute : le fichier absent de la liste, ou classé `user`) ; `reloading_the_all_projects_file_swaps_only_what_changed` (le fichier changé sur le disque, `setting.file.reload` : seuls les réglages dont l'entrée Global change sont recalculés, `setting.file.changed {source: all_projects}` part ; faute : la relecture ignore le fichier, ou recalcule tout) ; `the_reading_bounds_never_come_from_the_all_projects_file` (`setting.file_max_bytes` écrit dans le fichier Global : refusé à la lecture avec sa position, les bornes de lecture restent celles du défaut et de la session ; faute : `limits_before_freeze` prend une valeur de Global). L'essai d'allocation de la résolution (L1) couvre les quatorze positions (faute : une allocation dans le parcours). **Dans `t3dd_engine`** (la façade ; M2), dans un fichier d'essai neuf, sur une racine `user:` à l'essai : `all_projects_read_by_a_development_host` (un hôte `Development` lit le fichier Global avant ceux du projet, et la valeur Global vaut là où le projet ne pose rien ; faute : la façade ne le lit pas) ; `all_projects_never_read_by_a_shipped_game` (un fichier Global dans le stockage d'un hôte `ShippedGame` ne change aucune valeur, et la table préparée n'en tient rien ; faute : le verrou du profil retiré) ; `all_projects_never_read_by_a_headless_host` (faute : la façade lit le fichier hors de `Development`) ; `a_headless_settings_host_says_it_has_no_all_projects_source` (un hôte `Tool` `Headless` comme `p1-settings-host` : pas de ligne Global dans `setting.file.list`, `setting.all_projects.set` répond `setting.all_projects_absent` en nommant le profil ; faute : un refus sans le profil, ou une écriture faite). Dans `t3dd_settings_macros` et `derive_refusals.rs` : le refus à la compilation de `all_projects` sur un réglage `simulation`, sur un réglage `setting.*` et sur un réglage `dev.*` (faute : un des trois refus retiré). L'essai de surface et l'essai du schéma comptent les deux commandes et la source neuves | §12 |
| 13 | **Le lot `reglages-source-global`**, un seul temps. **Fichiers** : dans `crates/t3dd_settings/src/`, `decl.rs`, `source.rs`, `codes.rs`, `derive_refusals.rs`, `registry/mod.rs`, `registry/build.rs`, `registry/engine.rs`, `registry/types.rs`, `registry/shape.rs` (sa correspondance complète sur `FileLayer`), `file/mod.rs`, `file/author.rs`, `file/storage.rs`, `file/player.rs` (`source_of`, correspondance complète sur `FileLayer`, qui sert aussi au contrôle des entrées d'un fichier de l'auteur), `commands/edit.rs` (la directive de schéma d'un fichier créé, que le fichier Global n'a pas), `commands/declared.rs`, `commands/set.rs`, `commands/project.rs`, `commands/session.rs`, `commands/observe.rs`, `commands/topics.rs`, `commands/catalog.rs`, `commands/admin_writes.rs`, `commands/files.rs`, `commands/forms.rs` ; `crates/t3dd_settings_macros/src/attrs.rs`, `expand.rs`, `lib.rs` et ses essais ; les essais neufs `crates/t3dd_settings/tests/registry/all_projects.rs` et `crates/t3dd_settings/tests/commands_calls/all_projects.rs` (sa ligne dans `tests/commands_calls/main.rs`) ; les essais existants qui listent les sources d'un réglage ou comptent les commandes `setting.*` (`tests/commands_calls/surface.rs`, `tests/commands_schema.rs`), adaptés ; **par exception**, dans la façade de `core.md` (lot `core-L7`, fusionné) : `crates/t3dd_engine/src/boot/files.rs` (la lecture du fichier Global dans `Reader`, hôte `Development` seulement) et `crates/t3dd_engine/src/boot/mod.rs` (l'ordre de lecture, la place du fichier), et le fichier d'essai neuf `crates/t3dd_engine/tests/all_projects_host.rs` (les quatre essais de la façade du point 12, sur `tests/common/`) ; `docs/manual/settings.md`. **Hors du lot, et pourquoi** : `xtask/src/settings.rs` et `docs/manual/workspace-tools.md` ne changent pas, les réglages `dev.*` n'admettant pas Global (point 7) ; `examples/p1-settings-host` ne change pas (point 5). Vérifié à `8e48c20b` : les autres correspondances complètes sur `FileLayer` et `Source` sont dans les fichiers de cette liste (`commands/answer.rs`, `commands/service.rs` passent par un bras commun, sans changement) ; hors de `t3dd_settings` et de la façade, le code ne fait que nommer des variantes ; le lot le revérifie sur le code à jour à son départ. **Dépend de** : la validation de ce texte ; la fusion de `reflect-variantes-par-nom` (ouvert, il touche `source.rs`, `registry/*`, `file/*`, `commands/files.rs`, `commands/player.rs`, `boot/files.rs` et `boot/mod.rs`) ; sa place dans la file, que fixe l'agent qui conduit (DEC-266). **Débloque** : la cible « Global » d'`editeur-reglages.md` (lot L2), qui ne paraît qu'une fois ce lot fusionné. **Critère de fin** : les essais du point 12 verts, chacun vu échouer sur sa faute posée ; les étapes `test`, `clippy`, `settings-coverage`, `hardcoded`, `command-parity`, `settings-no-default` et `conformity` vertes ; le manuel écrit ; relecture complète, conformité, contrôle complet ; fusionné | §14 |

**Amendement 27 (2026-12-05, écrit par l'architecte ; repris le même jour avec `frame.md` amendement 30 après leur conformité ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les cinq autres amendements du défaut du service à vide, après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit)** : ce que `frame.md` amendement 30 (le conducteur qui tourne à vide ou ne répond plus tant qu'un travail attend, arrêt 1 de `core-L7b` ; sources trouvées par la mesure, aucune dans ce service) établit de `SettingsService::next_due`. Se valident ensemble : `frame.md` amendement 30, `core.md` amendements 31 et 32, `reglages.md` amendement 27, `commandes.md` amendement 45, `ordonnanceur.md` amendement 37. Précision ; aucune promesse retirée (DEC-264) ; le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | (**précise** le §3.10, l'échéance du service) **`next_due` dit « au prochain lot », pas un instant d'horloge, quand il rend l'instant du lot.** (a) **Le constat**, vérifié : `next_due` (`crates/t3dd_settings/src/commands/service.rs:495`) rend `Some(self.now)` quand des entrées attendent dans le lot du service ou que des valeurs imposées attendent ; `self.now` est l'instant où le lot a commencé (`begin_lot`). Ce n'est **pas** la cause du défaut : dans l'hôte à conducteur, le nœud S1 vide ce lot avant que S6 lise l'échéance (les entrées que la file refuse restent du côté du conducteur, `frame.md` amendement 30 point 4 (c)) ; la mesure n'a vu à aucun lot une échéance des réglages passée, et l'imposition n'existe qu'avec une paire ; dans l'hôte sans piste, le lot suivant applique ce qui attend. (b) **La règle, écrite dans la doc de la fonction** : une échéance rendue égale à l'instant du lot veut dire « le lot suivant a du travail » et se sert au lot suivant, qui l'applique : S1 vide alors ce qui attendait (un lot qui n'applique rien est compté à vide, `frame.md` amendement 30 point 4 (b)) ; toute autre échéance est l'instant d'horloge d'un fait qui se pose ou d'un fichier du joueur à écrire. (c) **Essai** (dans le module d'essai de `service.rs`) : `next_due_is_none_once_a_lot_applied_what_waited` : des entrées poussées, `apply_waiting`, puis `next_due` rend `None` sans fait ni fichier à écrire, et l'instant du fait ou de l'écriture sinon ; **faute posée** : `apply_waiting` qui laisse une entrée, l'essai voit « maintenant ». (d) **Fichier** : `crates/t3dd_settings/src/commands/service.rs` (la doc de `next_due` et l'essai), au lot `service-sans-boucle-a-vide` ; aucun code de comportement ne change | §3.10, §12 |

**Amendement 28 (2026-12-05, écrit par l'architecte ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les trois autres amendements de la transcription du lot `service-sans-boucle-a-vide`, après deux lectures de leur conformité, les mineurs de la seconde versés mot pour mot et relus par l'agent qui conduit)** : précision ; `SettingsService::start_due_saves` rend le nombre d'écritures de fichiers du joueur qu'il a lancées (`-> u32`), que le nœud S1 ajoute au `progress` de son lot (`frame.md` amendement 31 point 2 (a)) ; l'esquisse des signatures de l'amendement 16 (`pub fn start_due_saves(&mut self, commands: &Registry, now: Nanos);`) se lit avec ce retour et la source d'appel prêtée par la façade (amendement 17 point 1) ; aucun comportement ne change ; fichier : `crates/t3dd_settings/src/commands/service.rs`, déjà au lot `service-sans-boucle-a-vide`. Se valide avec `frame.md` amendement 31, `commandes.md` amendement 46 et `core.md` amendement 34. Aucune promesse retirée (DEC-264) ; le statut et le bloc « Validation » ne changent pas.

**Amendement 29 (2026-12-06 ; écrit par l'architecte d'après l'audit OpenCode du 2026-12-05 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243) ; repris le 2026-12-05 après sa première conformité, `.claude/worktrees/comptes-rendus/conformite/audit-amendements-ecs-scene-frame-reglages-conformite-2026-12-05.md`, m4 versé ; point 2 ajouté le même jour, demandé par `commandes.md` amendement 50 point 1 (e) (numéroté 48 dans son brouillon) ; relu le 2026-12-06 dans `develop` à `940b963e6` : `crates/t3dd_settings/src`, `crates/t3dd_ecs/src/resource/settings.rs` et `xtask/src/hardcoded` n'ont pas changé depuis l'audit, aucun point n'est réglé ; point 1 se valide avec `ecs.md` amendement 35, point 2 avec `commandes.md` amendement 50 et `workspace.md` amendement 33)** : **une règle, une écriture**, le constat C2 de l'audit du code du 2026-12-05 (`.claude/worktrees/comptes-rendus/audit-code-2026-12-05/moteur-reglages.md`), relu dans le code de `develop` à `996af51d2` ; le mainteneur a demandé de tout corriger. Il **ajoute** une fonction publique au §4 (point 1) et **précise** le §3.15 (point 2) ; aucun comportement du moteur ne change ; **aucune promesse retirée (DEC-264)**. Aucun réglage, aucun code d'erreur, aucune commande neuve. Le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **L'adresse d'une déclaration d'ensemble, ce qui distingue deux ensembles, s'écrit une fois** : `SettingSetDecl::address(&'static self) -> usize` (publique, `crates/t3dd_settings/src/decl.rs`), l'adresse de la déclaration statique. Lu : la même règle (`core::ptr::from_ref(set).addr()`) est écrite sept fois dans `t3dd_settings` (`src/registry/publish.rs` l. 371, `declaration_address` ; `src/registry/mod.rs` l. 344 ; `src/registry/build.rs` l. 790 ; `src/file/meaning.rs` l. 104 ; `src/commands/files.rs` l. 1451, 1458 et 1462) et une fois dans `t3dd_ecs` (`crates/t3dd_ecs/src/resource/settings.rs` l. 38, `declaration_address`), deux copies dont chacune dit, par un commentaire, qu'elle doit rester la règle de l'autre : la table des copies publiées et celle des copies d'un monde se rejoignent par cette adresse, une divergence ferait qu'un monde ne trouve plus la copie de son ensemble. Les huit sites l'appellent ; les deux `declaration_address` et leurs commentaires partent (`ecs.md` amendement 35 point 6 pour le site de l'ECS). Une adresse plutôt qu'un nom : la règle d'aujourd'hui, une comparaison d'entiers, sans recherche ; l'ensemble n'existe qu'une fois par déclaration statique (les déclarations dérivées sont des `static`, `crates/t3dd_settings_macros/src/expand/tests.rs` l. 79). **Les comparaisons par `core::ptr::eq` restent** (m4 de la conformité ; `src/registry/build.rs` l. 795, `src/registry/publish.rs` l. 162, `src/registry/engine.rs` l. 3477, 4177, 5379 et 5380 ; les deux dernières, dans un essai, ajoutées par m7 de la conformité du groupe 1) : elles comparent deux références d'un même coup, par la fonction de la bibliothèque standard, sans écrire de règle à soi ni garder d'adresse dans une table ; aucune divergence n'est possible avec `address()`, qui ne sert qu'à ranger ou chercher une adresse gardée. **Coût** : aucun (la fonction est en ligne). **Essai** : `a_set_is_told_apart_by_the_address_of_its_declaration` (dans `src/decl.rs` : la même déclaration lue deux fois rend la même adresse, deux déclarations deux adresses ; faute posée : une adresse prise sur une copie de la déclaration, vue rouge) ; les essais existants de la publication et des copies d'un monde restent verts. Lot : **`lot/P1-audit-reglages`** (ligne 2 du tableau « Ordre des lots de l'audit du 2026-12-05 » de `core.md` amendement 36, le seul texte de l'ordre) : `crates/t3dd_settings/src/decl.rs`, `src/registry/publish.rs`, `src/registry/mod.rs`, `src/registry/build.rs`, `src/file/meaning.rs`, `src/commands/files.rs` (ces lignes), et par exception `crates/t3dd_ecs/src/resource/settings.rs` (ces lignes) ; aucun de ces fichiers n'est tenu par `lot/P1-core-L7b` (qui tient `crates/t3dd_settings/src/codes.rs`) ni par `lot/P1-audit-ecs` | §4 |
| 2 | (**précise** le §3.15, ligne « le code de test (`#[cfg(test)]`, `tests/`), les bancs et les exemples » de la table des admis ; demandé par `commandes.md` amendement 50 point 1 (e), qui pose la règle des options d'essai `test-support`) **Le code sous un `cfg` dont chaque branche d'un `any` ne tient qu'en essai, ou est la branche des aides d'essai partagées, est du code d'essai pour le contrôle des valeurs en dur** (repris le 2026-12-06 après la conformité du groupe 1, G2 et m3 : la règle des aides est celle des deux barrières, `docs/regles/07-conventions-rust.md`, « Les aides d'essai partagées entre crates », `cfg(any(test, all(feature = "test-support", debug_assertions)))`, que la première écriture de ce point aurait refusée). Lu : `requires_test` (`xtask/src/hardcoded/reader.rs` l. 408 à 418) n'admet un `any` que si **toutes** ses branches ne tiennent que dans un build d'essai, donc `test` ou un `all` qui en tient un ; la condition des aides d'essai partagées, `#[cfg(any(test, all(feature = "test-support", debug_assertions)))]` (`07-conventions-rust.md`, « Les aides d'essai partagées entre crates » ; `commandes.md` amendement 50 point 1 (b) (2)), est refusée, comme la forme à une barrière de ses exceptions nommées (m-d de la seconde lecture du groupe 1 : la première écriture citait l'ancienne condition), et les graines, cadences et bornes des aides d'essai partagées seraient refusées comme des valeurs en dur. **Ce qui change** : dans la branche `any` de `requires_test` (l. 414 à 416), chaque élément est admis s'il ne tient que dans un build d'essai (la règle d'aujourd'hui), **ou** s'il est la branche des deux barrières, `all(feature = "test-support", debug_assertions)`, dans un ordre ou dans l'autre (un `all` de deux éléments exactement : un `Meta::NameValue` dont le chemin est `feature` et la valeur le texte `test-support`, et le chemin `debug_assertions`), **ou** s'il est exactement `feature = "test-support"`, la forme des seules exceptions nommées par la règle (les trois aides de `t3dd_tasks` et `t3dd_topology` lues sous `bridge-alloc`, `ordonnanceur.md` amendement 40 point 1) ; un `any` vide reste refusé. Rien d'autre ne change : `feature = "test-support"` seul ou `all(feature = "test-support", debug_assertions)` seul, hors d'un `any` avec `test`, ne sont pas admis (le module se déclare toujours avec `test` dans son `any`) ; un `all` reste admis par un élément qui ne tient qu'en essai ; toute autre option (`feature = "shown"`, un nom voisin, `all(feature = "test-support", unix)`) laisse le code contrôlé. Que la forme à une barrière ne serve qu'aux exceptions nommées n'est pas tenu par ce contrôle, qui ne connaît pas les noms : c'est la relecture de conformité qui le tient (`commandes.md` amendement 50 point 1 (c) (iv)). **`t3dd_controls`** : la branche de l'éditeur (`apercu/relecture`) porte déjà des aides sous deux barrières (`crates/t3dd_controls/src/widgets.rs:168` et suivantes) ; si elle fusionne avant ce lot, le lot vérifie que le contrôle les accepte sur le vrai espace de travail ; sinon, elle reprend `develop` et passe le contrôle avant de fusionner (`commandes.md` amendement 50 point 1 (e)). **Pourquoi c'est juste** : l'option n'entre jamais dans un build livré (les gardes de `commandes.md` amendement 50 point 1 (c) (i) à (iii) et (v) : le résolveur, l'étape `release`, le contrôle du graphe des crates, et les assertions de débogage, qu'aucun build livré n'a) ; le code qu'elle garde est du code d'essai au sens de la règle n° 4. La doc de `requires_test`, celle de `test_only` et la tête du module (`reader.rs` l. 21 et 22) le disent. **Coût** : aucun dans le moteur ; une comparaison de plus par branche d'un `any` lu par le contrôle. **Essais** : dans l'échantillon admis (`xtask/tests/hardcoded/admitted.rs`), trois fonctions qui rendent un littéral, sous `#[cfg(any(test, all(feature = "test-support", debug_assertions)))]`, sous `#[cfg(any(test, all(debug_assertions, feature = "test-support")))]` (l'autre ordre) et sous `#[cfg(any(test, feature = "test-support"))]` (la forme des exceptions) : `the_admitted_sample_has_nothing_refused` reste vert ; **fautes posées**, chacune vue rouge seule : la branche `any` de `requires_test` telle qu'aujourd'hui (les trois refusées) ; la branche `all` lue dans un seul ordre (la deuxième refusée). Dans l'échantillon refusé (`xtask/tests/hardcoded/refused.rs`, à côté du cas `any(test, feature = "shown")`), cinq cas marqués `// refused: literal-in-expression` : `#[cfg(feature = "test-support")]` seul ; `#[cfg(all(feature = "test-support", debug_assertions))]` seul, hors d'un `any` avec `test` ; `#[cfg(any(test, feature = "test-supports"))]` (un nom voisin) ; `#[cfg(any(test, all(feature = "test-support", unix)))]` (un `all` qui n'est pas celui des deux barrières) ; `#[cfg(any(test, all(feature = "test-support", debug_assertions, unix)))]` (trois éléments) ; `every_refused_case_is_found_with_its_reason` les trouve ; **fautes posées** : une branche qui admet toute `feature = …` (le troisième admis) ; une branche `all` admise dès qu'elle nomme `test-support` (les quatrième et cinquième admis), chacune vue rouge. Lot : **`lot/P1-outillage-test-support`** (ligne 3 du même tableau ; lot court neuf d'outillage, le même que `workspace.md` amendement 33 point 13 ; le brouillon le nommait `lot/P1-audit-test-support`, le nom du lot des options, qui vient après lui) : `xtask/src/hardcoded/reader.rs`, `xtask/tests/hardcoded/admitted.rs`, `xtask/tests/hardcoded/refused.rs` ; il précède les aides d'essai qui portent des nombres (`commandes.md` amendement 50 point 1 (e) et le lot `lot/P1-audit-test-support` de son point 11 (c)), qui ne s'écrivent qu'après la validation de ce point et la fusion de ce lot. Aucun lot n'est lancé par cet amendement ; **coût pendant le jeu : aucun** (point 1 : une fonction en ligne ; point 2 : un contrôle de l'outillage) | §3.15 |


**Amendement 30, « Le nom d'un réglage cité » (2026-12-07 ; écrit par l'agent qui conduit d'après la conformité de la chasse aux doublons ordonnée par le mainteneur, branche `lot/doublons-graphify` (`.claude/worktrees/comptes-rendus/conformite/doublons-conformite-2026-12-07.md`) ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, en l'absence du mainteneur (DEC-090) ; amendement de précision : il écrit la surface publique que la réunion des copies a rendue commune ; aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe` ; précise le §4)** : `SettingRef::name(&self) -> &'static str` : le nom de la déclaration, ou le domaine de l'ensemble pour un champ non déclaré ; la seule façon dont un refus ou un message cite un réglage (les copies d'`t3dd_ecs` et de `t3dd_gpu` retirées). Le statut et le bloc « Validation » ne changent pas.

**Amendement 31, « Les aides d'essai des réglages, écrites une fois » (2026-12-07 ; écrit par l'agent qui conduit d'après la relecture complète de la seconde partie de la chasse aux doublons ordonnée par le mainteneur le 2026-12-07, branche `lot/doublons-2` ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, en l'absence du mainteneur (DEC-090) ; amendement de précision : il écrit les aides d'essai que la réunion des copies a rendues communes ; aucune promesse retirée (DEC-264), aucun réglage, aucun `unsafe`, rien qui entre dans un build livré (les deux barrières de `docs/regles/07-conventions-rust.md`) ; précise l'amendement 29 point 2 et l'amendement 30)** : les aides d'essai partagées de `t3dd_settings` (`src/test_support.rs`, deux barrières) gagnent `name_key`, `user_profile`, `put_text`, `interned`, `setting_key`, `atlas_edge_rule`, `memory_facts` et `session_write`, qui remplacent leurs copies dans les essais de la crate. Le statut et le bloc « Validation » ne changent pas.

**Amendement 32, « Les copies publiées d'un monde et les textes d'une liste, écrits une fois » (2026-12-07 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-3`, tour 4 ; validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé ; amendement de précision : il écrit une fois ce que deux crates écrivaient chacune ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`) : (1) **Au §4, `PublishedCopies` gagne** `places()` (le nombre des places, une par rang jusqu'au dernier ensemble reçu), `rank_of(set)` (rendue publique), `get_with_changed(set)` (la copie et ses champs changés, une seule lecture de la table) `forget_refused()` (oublie les refus de la naissance et rend leur place : un propriétaire qui garde les copies après les avoir lues, un monde, l'appelle), `journal_refused()` (écrit au journal chaque refus de la naissance, chaque faute sur sa ligne, à sa place dans son fichier : la seule écriture de ces refus, qu'appellent la naissance d'un monde de `t3dd_frame` (`service/birth.rs`, qui l'écrivait à la main) et celle du monde principal au démarrage (`t3dd_engine/src/run/start.rs`, qui ne les écrivait pas : relevé par la conformité courte du conducteur du 2026-12-07 ; ses refus de scène sont désormais dits comme ceux de tout autre monde) et `apply_run(delta, run)` (applique le `run`-ième ensemble du tampon à sa copie et marque ses champs changés, ceux écrits avant un refus compris ; rend le rang et la déclaration, ou le refus ; sans allocation, la place des ensembles changés étant réservée quand les copies sont posées) ; `apply_delta` passe par elle. **Pourquoi** : le monde de l'ECS (`t3dd_ecs/src/resource/settings.rs`) refaisait, à partir de `into_sets`, la même table (les copies, leurs champs changés, leurs rangs, la liste des ensembles touchés) et la même application d'un ensemble, mot pour mot ; il tient désormais un `PublishedCopies` et n'y ajoute que la version de chaque copie (`ecs.md` amendement 38 point 4). `into_sets` reste (promis par le §4, pour un propriétaire qui range lui-même les copies) ; sa doc et celle de `clear_changed` disent qu'un monde garde désormais tout le `PublishedCopies`. Rien ne change de ce que voit un monde ni de son coût : même lecture par rang, même marque, même effacement des seuls ensembles touchés. (2) **Au §4, `SettingList<String>` gagne `texts()`** : les textes de la liste, dans leur ordre ; écrite une fois au lieu de `SceneIndexSettings::root_paths` (`t3dd_scene`) et de la fonction `names` de `t3dd_controls`, qui l'appellent. Non générique : un bloc `impl` sur le seul `SettingList<String>`. (3) **Au §4, `CombinationError` gagne `unless_at_most(set, (low, high), refused)`** : la vérification d'un ensemble dont le nombre entier du champ `low` reste au plus celui du champ `high`, `refused` sinon, acceptée quand l'un des deux n'est pas un nombre entier ; écrite une fois au lieu des sept vérifications « au plus » qui la recopiaient (`command.list_limit`, `event.read_limit`, et les deux de `journal.*` — le budget des anneaux et le moindre anneau — dans `t3dd_engine` ; les seuils de `gpu.memory` ; les lignes d'un bloc et le plancher du journal dans `t3dd_ecs`), chacune gardant ses réglages en cause et sa raison. (4) **Au §4, `FactView` gagne `folder_under(name, folder)`** : le dossier `folder` sous le dossier que donne le fait texte `name`, en réglage texte, vide où le système n'en donne pas ; écrite une fois au lieu de `under_data_dir` (`t3dd_engine`, dossiers de sauvegarde et de reprise) et du corps de `socket_dir` (`t3dd_link`). (5) **Essai** : `a_clearing_touches_only_the_sets_a_buffer_changed` (dans `registry/publish.rs`) couvre désormais aussi le monde ; la copie de cet essai dans `t3dd_ecs` (`a_clearing_touches_only_the_sets_a_version_changed`), qui éprouvait le même code recopié, part avec lui ; ce que le monde ajoute (la version de chaque copie, `World::with_settings`) reste éprouvé par les essais de `t3dd_ecs` (`tests/l5_world/resources.rs`, `tests/l8a_share_read.rs`). Le statut et le bloc « Validation » ne changent pas.

**Amendement 33, « Le nombre d'un réglage lu une fois ; la valeur commune des essais » (2026-12-07 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-4`, tour 7 ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`** ; amendement de précision : il écrit une fois ce que plusieurs endroits écrivaient chacun ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`) : (1) **Au §4, `SettingsRegistry` gagne `common_count(key) -> Option<u32>`** : la valeur commune d'un réglage lue comme un compte (un nombre de passes, d'éléments), `None` quand elle ne tient pas de nombre entier ou dépasse `u32`. La seule lecture d'un compte que l'hôte des modules (`t3dd_module`, `host/serve.rs`, l'ancien `count_of`), le démarrage (`t3dd_engine`, `run/start.rs`, les comptes des passes) et les essais des passes de `t3dd_frame` écrivaient chacun. (2) **`test_support` gagne `effective_value(registry, name) -> SettingValue`** : la valeur commune d'un réglage qu'un essai a déclaré, l'essai échouant quand elle manque ; les essais du registre, de la dérivation et de `t3dd_tasks` (`l5_settings`) la prennent au lieu de leurs copies ; `l5_settings` prend aussi `file_origin` et `file_with_values` au lieu d'écrire un fichier à la main, et l'essai `l6_sim_rate_and_wait` de `t3dd_frame` prend `common_value`. **Tour 13 (2026-12-08).** Les aides d'essai des réglages gagnent `registry_of_sets` (un registre d'ensembles déclarés, de faits et de valeurs), `synthetic_facts` (sous `author-files`), `named_request` et `named_write` (l'écriture d'un réglage par son nom), et `all_marked_admin` (les réglages marqués `admin`) ; elles remplacent les copies des essais des commandes, du moteur, du lien, du GPU, des modules, des entrées, du frame, du projet et de MCP. Le statut et le bloc « Validation » ne changent pas.

**Amendement 34, « Les attentes d'un rechargement lues une fois par les essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-6` ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète de la branche, sa conformité et `tools/check.sh`** ; amendement de précision de l'amendement 33 ; aucune promesse retirée (DEC-264), aucun réglage nouveau, aucun `unsafe`, rien de ce que la crate livre ne change)** : **`t3dd_settings::test_support` gagne `reload_waits(service, target)`** (les attentes de `target` que le dernier lot du service a dites : chaque monde et la valeur qui attend). Les essais du service dans la crate (`commands/service.rs`, `waits_of`) et l'essai d'intégration `commands_service` (`scene_waits`) l'écrivaient chacun ; ils la prennent. Le statut et le bloc « Validation » ne changent pas.

**Amendement 35, « Une liste de notes des essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-7` ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète de la branche, sa conformité et `tools/check.sh`** ; aucune promesse retirée, DEC-264)** : les aides d'essai de la crate (`test_support`, derrière l'option `test-support` et les assertions de débogage) gagnent `notes_json(count)`, une liste de `count` textes courts en JSON, assez longue pour atteindre un plafond de listes. Elle remplace les deux écritures de la même liste, dans les essais des commandes des réglages (`notes_list`) et dans l'essai du plafond des listes au lancement du moteur (`notes`). Rien ne change hors des essais. Le statut et le bloc « Validation » ne changent pas.

**Amendement 36, « Un chemin du projet des essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-8` ; **validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète de la branche, sa conformité et `tools/check.sh`** ; aucune promesse retirée, DEC-264)** : les aides d'essai de la crate (`test_support`, derrière l'option `test-support` et les assertions de débogage) gagnent `project_path(relative)`, le chemin `relative` dans le projet, qui arrête l'essai pour tout texte que `StoragePath::new` refuse (vide, une partie vide, `.` ou `..`, une barre inverse, deux-points, un caractère de contrôle). Elle remplace quatre écritures du même chemin : dans les essais du service des réglages (`commands_service.rs`), dans l'hôte des essais des commandes (`commands_calls/host.rs`) et deux dans les essais du stockage des fichiers (`files_suite/storage.rs`). Les essais qui rendent une erreur au lieu de s'arrêter (`ok_or("a path")?`, dans `choice_lists.rs`, `exchange.rs`, `admin_writes.rs`) gardent leur écriture : l'aide arrête l'essai. Rien ne change hors des essais. Le statut et le bloc « Validation » ne changent pas.

**Amendement 37, « Un réglage écrit par son nom en session, une fois pour les essais » (2026-12-08 ; écrit par la session de la chasse aux doublons, branche `lot/doublons-10` ; **validé par le mainteneur le 2026-12-08, par questionnaire** ; amendement de précision, sur le modèle de l'amendement 29 ; aucune promesse retirée, DEC-264 ; rien ne change hors des essais)** : les aides d'essai de la crate (`test_support`, derrière l'option `test-support` et les assertions de débogage) gagnent `write_in_session(service, commands, name, value)` : elle écrit un réglage par son nom dans la portée de la session, exige que l'écriture soit acceptée (`Written(Ok)`) et ferme la passe. Elle remplace les deux écritures de ce geste dans les essais du module GPU (`ServingHost::change`) et dans ceux du module de l'entrée (`change`). Le statut et le bloc « Validation » ne changent pas.

**Amendement 38, « Les workers de frame de chaque niveau de cœurs, dans le fait `cpu.levels` » (2026-12-09 ; écrit par l'architecte, branche `design/ecs-L8-demandes`, partie de `develop` à `3c7c3c425`, d'après la demande d'`ecs.md` amendement 44 point 11 (le point 33 (g) de l'amendement 31) ; repris après sa conformité du même jour ; **validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux tours de conformité et leurs corrections (`999ca249e`) ; le module déclaré par une crate de jeu accepté par le mainteneur le 2026-12-09 (questionnaire)** ; le numéro 37 est tenu par `lot/doublons-10a` ; aucune promesse retirée (DEC-264), aucun `unsafe`, aucun réglage neuf)** : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **`CpuLevel` gagne `frame_workers: u32`** (`crates/t3dd_settings/src/fact.rs` ; sa lecture JSON est dans `crates/t3dd_settings/src/file/command_line.rs`) : les workers de la famille de frame que l'ordonnanceur a placés sur ce niveau ; 0 : aucun, ou pas dit. La forme JSON du fait (`--fact=cpu.levels=[…]`, `setting.fact.simulate`) accepte le champ et le lit absent comme 0 : un fait écrit avant ce point reste valide. La ligne de `cpu.levels` du §3.6 s'allonge de ce champ ; sa source : le plan de workers appliqué, poussé par la façade (`core.md` amendement 49 point 3), jamais supposé d'une machine (DEC-148). **Pas de boucle** : aucune règle de `task.*` ne lit `frame_workers` (il sort de leur plan) ; un fait poussé à nouveau dont seuls ces champs changent ne change donc aucune valeur de `task.*`, et ne relance pas le plan. Lecteur : la règle d'`ecs.chunk.target_bytes` (`ecs.md` amendement 52 point 8). L'éditeur le montre avec les autres champs du fait, dans sa page des faits. Essais : `a_level_without_frame_workers_reads_zero` ; `frame_workers_change_no_task_setting` | §3.6 |
| 2 | **(`ecs.md` amendement 52 point 4) Les clés des types de lien** passent par le mécanisme existant, sans rien y ajouter : `declare_keys` avec un défaut par clé (amendement 20 point 1), le nom déclaré `ecs.relation.on_target_destroyed.*`, la clé à la fin ; une clé invalide ou en double refuse le démarrage par le refus d'aujourd'hui | §3.3 |
| 3 | **Le lot** : le point 1 est codé par **`ecs-L8b`** (`ecs.md` amendement 52 point 11), qui le lit le premier ; la façade le remplit ensuite (`facade-pour-le-monde`). Le champ touche, par exception de `ecs-L8b`, `crates/t3dd_settings/src/fact.rs`, sa lecture JSON (`crates/t3dd_settings/src/file/command_line.rs`, ses écritures complètes de `CpuLevel` comprises) et chaque autre écriture complète de `CpuLevel` : `crates/t3dd_engine/src/boot/facts.rs`, `crates/t3dd_tasks/src/commands/settings.rs`, `crates/t3dd_tasks/tests/l5_settings.rs`, `crates/t3dd_frame/tests/l4_publication.rs`, `crates/t3dd_gpu/src/settings/tape.rs`. Branches en vol sur ces fichiers (`git diff --name-only develop...<branche>`, 2026-12-09) : `doublons-9-en-jeu` (`crates/t3dd_tasks/src/commands/settings.rs`) et `ecs-L7c` (`crates/t3dd_frame/tests/l4_publication.rs`), dont `ecs-L8b` attend la fusion | §14 |

**Amendement 39, « Les attentes des valeurs communes, lues par cible » (2026-12-10 ; écrit par l'implémenteur de `lot/reglages-graphe-de-pas`, partie de `develop` à `13fea8546`, d'après l'écart ouvert d'`ecs.md` amendement 53 point 3 ; **validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète et la conformité finale du lot, ses retouches relues** ; pendant côté moteur : `ecs.md` amendement 55 ; aucune promesse retirée (DEC-264), aucun `unsafe`, aucun réglage neuf)** : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le défaut.** Une valeur neuve d'un réglage dont la cible de rechargement est une ressource unique pour tous les mondes (`ecs.spatial.depth_passes`, portée `global`, cible `step_graph`) commence d'attendre dans l'**ensemble commun** : le registre émet l'attente (`Wait`, lieu `None`), mais le service ne la gardait pas (`take_waits` ne suivait que les attentes d'un monde, amendement 20 points 10 (b) et 11) ; la valeur qui tourne ne change pas, donc aucun ensemble n'est changé (`take_changed_sets` ne la donne pas) ; personne ne la voyait, rien ne rechargeait la cible, et la valeur attendait pour toujours | §3.11 |
| 2 | **La lecture.** `SettingsService::pending_common_reloads(&self, target: ReloadTarget) -> &[PendingCommonReload]`, où `pub struct PendingCommonReload { pub key: SettingKey, pub value: Option<SettingValue> }` : les attentes des valeurs communes de cette cible qui ont commencé, changé ou fini dans une série fermée depuis le début du lot, la dernière de chaque réglage, dans l'ordre des écritures ; `Some(valeur)` pour une attente qui commence ou dont la valeur change, `None` pour une attente qui finit (valeur remise à celle qui tourne, ou rechargement) ; exactement ce que `pending_reloads` rend pour les mondes (amendement 20 points 10 (b) et 11), lu de la même façon : une lecture, sans allocation ; le début du lot suivant les relâche, les valeurs qui tiennent de la mémoire parmi ce que le lot libère. Un réglage d'une autre portée écrit à l'adresse commune donne les deux : l'attente commune ici, celle de chaque monde qui le suit dans `pending_reloads`. `PendingReload` ne change pas | §3.11, §4 |
| 3 | **Une écriture, pas deux** (DEC-265) : les attentes des mondes et celles des valeurs communes sont gardées par le même code privé du service (`ReloadWaits`, la liste et les cibles au même rang, lue par cible, la dernière attente de chaque lieu et réglage) ; `pending_reloads` le lit comme avant | `crates/t3dd_settings/src/commands/service.rs` |
| 4 | **Qui lit** : le nœud S3, pour `step_graph` (`ecs.md` amendement 55) ; il dit ensuite la cible rechargée (`Reloaded { target, module: None, track: Some(<monde principal>) }`), qui termine l'attente commune et celle du monde principal (`apply_reload` d'aujourd'hui, inchangé) | §3.11 ; `ecs.md` am. 55 |
| 5 | **Essai** : `the_common_waits_of_a_target_are_read_after_the_series` (`service.rs`, un réglage de portée `global` ajouté à l'ensemble d'essai `ProbeReloads`) : une valeur commune qui attend se lit par sa cible, à part des mondes ; l'écriture commune d'un réglage par monde donne l'attente commune et celle de chaque monde ; une valeur réécrite pendant qu'elle attend dit la dernière ; remise à la valeur qui tourne, elle se dit finie ; le lot suivant ne rend plus rien | §12 |
| 6 | **Le lot** : `reglages-graphe-de-pas` (ses fichiers sont dans `ecs.md` amendement 55 point 8) | §14 |

**Amendement 40, « Qui dit rechargées les cibles d'un module » (2026-12-10 ; écrit par l'implémenteur de `lot/modules-ressources-rechargees`, partie de `develop` à `3cb15723f`, d'après la conformité de `presentation-L1` ; **validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches** ; jumeau de `core.md` amendement 52 ; aucune promesse retirée (DEC-264), aucun `unsafe`, aucun réglage, aucune commande ni aucun code d'erreur neufs)** : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le défaut.** Le §3.10 dit qu'au rechargement de la cible « le registre fait de la valeur résolue la valeur qui tourne et l'annonce », mais pour une cible d'un module (`reload(resource("…"))` d'un de ses réglages, `reload(module)`) personne ne disait la cible rechargée : seuls le conducteur et le nœud S3 (graphe de pas) poussaient `Reloaded`. La valeur attendait pour toujours | §3.10 |
| 2 | **Qui le dit.** Le module, par son contrat (`core.md` amendement 52) : il apprend la valeur qui attend (`RunningModule::settings_waiting`, lu par le nœud S3 dans `pending_common_reloads`, ou dans le registre à son installation), refait sa ressource avec elle, puis dit la cible rechargée (`ModuleOpener::say_reloaded`) ; le nœud S3 pousse `Reloaded { target, module: Some(<le module>), track: None }`. **Le registre ne change pas** : `apply_reload` compare déjà la cible et le module, et `track: None` vaut pour chaque contexte où la valeur attend, le commun compris | §3.10 ; `core.md` am. 52 |
| 3 | **Un module qui ne dit rien laisse la valeur en attente** : `setting.get` donne la valeur qui tourne et celle qui attend, `setting.pending.list` la ligne du réglage avec ce qu'elle attend (`resource <nom>` ou `module`) ; c'est le comportement du §3.10, qui ne change pas | §3.10, §9 |
| 4 | **Une aide d'essai** : `t3dd_settings::test_support::pending_rows(service) -> Vec<(String, String)>`, le nom et ce qu'attend (`waits_for`) chaque ligne que rend `setting.pending.list` (`observe::pending_list`, la même écriture que la commande, rendue visible aux seules aides d'essai) : ce que lisent les essais de `core.md` amendement 52 point 11 | `crates/t3dd_settings/src/test_support.rs`, `src/commands/mod.rs` |
| 5 | **Le lot** : `modules-ressources-rechargees` (ses fichiers sont dans `core.md` amendement 52 point 12) | §14 |

**Amendement 42, « Une erreur de fichier écrite par sa sorte ; le choix d'un rang » (2026-12-11 ; écrit par l'implémenteur de `lot/doublons-15-moteur`, partie de `develop` à `0e1c1bfbd`, pour la chasse aux doublons ; **décision du mainteneur du 2026-12-11, par questionnaire : « Valider »** (les codes et messages visibles qui changent) ; le numéro 41 est tenu par `lot/doublons-17-macros` ; aucune promesse retirée (DEC-264), aucun réglage neuf, aucun code d'erreur neuf, aucun `unsafe` ; ce qu'affichent la console, l'éditeur et MCP ne change qu'en ces points : un fichier absent répond `command.not_found` (« <chemin>: no such file », texte que le démarrage du moteur dit aussi, d'une seule écriture), point (d) de la reprise du tour 2 ; un fichier refusé avant d'être lu dit son message sans préfixe de code ni de place, reprise du tour 3 ; `setting.schema.generate` sur un chemin hors du projet répond `command.invalid_arguments` au lieu de `setting.file_invalid`, message « <chemin>: not a path in the project » sans préfixe, reprise du tour 4 ; `setting.file.check` dit un texte illisible à la ligne et à la colonne de la faute, son message seul, le code dans son champ, au lieu de 0:0 et d'un message qui recopiait code et place, reprise du tour 4)** : (1) **`FileError` s'écrit par trois constructeurs, un par sorte de place** (`crates/t3dd_settings/src/source.rs`) : `FileError::at_start` (ligne 1, colonne 1 : le fichier entier refusé, sa taille, son format, un moteur plus récent, un fichier absent), `FileError::unplaced` (ligne 0, colonne 0, `FilePosition::default`, la place qu'aucun texte n'a, ses places comptant de 1 : ce qui n'est écrit dans aucun fichier, un nom de copie refusé, une combinaison de valeurs, une forme non compilée ; ces erreurs disaient déjà 0:0, et continuent), et **`FileError::of_entry(code, at, message: Box<str>, key: Option<SettingKey>)`**, public et non générique (une faute à une place d'un texte, d'une entrée ou non), que `t3dd_engine` emploie aussi au démarrage ; et `ValueOrigin::place()`, la place d'une valeur dans son fichier, 0:0 pour une valeur donnée autrement. `at_start` et `unplaced` s'écrivent sur `of_entry` : la liste des champs de `FileError` n'est écrite qu'une fois. Les copies écrites à la main (seize champs à champs) sont retirées. (2) **Le derive `SettingChoice` écrit aussi `const fn from_rank(rank: usize) -> Option<Self>`**, le choix d'un rang dans l'ordre où ses variantes sont écrites (`crates/t3dd_settings_macros/src/choice.rs`, la seule expansion changée), dans un `impl` marqué `#[automatically_derived]`, sur lequel sa lecture d'une valeur (`from_value`) s'écrit aussi, la table des rangs n'étant écrite qu'une fois : `t3dd_link` (`ScopeWord`) et `t3dd_mcp` (`McpSettings::with_grants`) lisent ainsi un choix par son rang, sans valeur intermédiaire ni générique (`commandes.md` amendement 69). Le statut et le bloc « Validation » ne changent pas. **Repris au tour 2 de la relecture complète (même décision)** : (a) l'ordre des lignes d'une source (`LineRank::written`) se lit par `ValueOrigin::place`, une `FilePosition` (ligne, puis colonne), et `written_at` est retiré ; (b) le texte de `setting.author_files_absent` s'écrit une fois, `codes::AUTHOR_FILES_ABSENT_TEXT`, que prennent la ligne de commande, la réponse d'une commande et l'erreur d'un fichier ; l'erreur de fichier de ce refus s'appelle `author_files_refused` (`commands/work.rs`), pour ne plus porter le nom de la réponse `author_files_absent` (`commands/answer.rs`) ; (c) le refus d'un argument de la ligne de commande s'écrit une fois, `argument_failure` (`commands/answer.rs`), à ses quatre places ; (d) **un fichier absent se lit et se dit d'une seule façon** : `commands::work::read_existing`, que prend aussi `commands/files.rs`, et `no_such_file`, au code **`command.not_found`** (celui que gardaient déjà `setting.export` et la lecture de `files.rs`) ; `setting.file_invalid` reste aux textes présents et fautifs (§9, la liste des codes : « fichier invalide » ; `commandes.md`, `not_found` : « référence introuvable »). **Ce qui change à l'écran** (console, éditeur, MCP) : un fichier absent répond `command.not_found` là où `setting.file.merge`, `setting.file.migrate` et l'édition d'un fichier de l'auteur répondaient `setting.file_invalid` ; son message reste « <chemin>: no such file » (reprise du tour 3). **Repris au tour 3 de la relecture complète (même décision)** : `SettingsFileError` gagne deux variantes sans place inventée, `NotFound { path }` (code `command.not_found`, message « <chemin>: no such file ») et `Refused { code, message }` (le fichier nommé refusé avant d'être lu : son chemin, ou un build sans les fichiers de l'auteur ; le message seul, sans code ni place). Avant, ces refus passaient par `Invalid` et disaient « <code>: line 1, column 1: … », une place que le fichier n'avait pas et un code écrit deux fois. **Ce qui change à l'écran** : le message d'un chemin qui ne nomme pas un fichier de réglages (`setting.file.migrate`, édition) et celui de `setting.author_files_absent` venu d'une fusion, d'une migration ou d'une édition perdent leur préfixe « <code>: line 1, column 1: » ; leurs codes ne changent pas. Le refus des fichiers de l'auteur s'écrit une fois, `SettingsFileError::author_files_absent`, que la réponse d'une commande (`commands::answer::author_files_absent`) rend telle quelle ; `author_files_refused` est retirée. L'enveloppe de `commands/files.rs` s'appelle `read_answered` (elle ne cache plus `work::read_existing`), et `check_run` dit pourquoi il lit lui-même. Essais : `commands_service.rs` vérifie qu'une migration et une fusion d'un fichier absent répondent `command.not_found` avec ce seul message. **Repris au tour 4 (même décision)** : le refus d'un chemin hors du projet s'écrit une fois, `SettingsFileError::project_path` et `not_in_project` (`Refused`, code `command.invalid_arguments`, message « <chemin>: not a path in the project »), que prennent `setting.schema.generate` (`schema_file`) et les commandes d'un fichier du projet (`commands/project.rs`, `project_path`) ; **ce qui change à l'écran** : `setting.schema.generate` sur un chemin hors du projet répond `command.invalid_arguments` (le code des autres commandes pour la même faute) au lieu de `setting.file_invalid`, et son message perd le préfixe « <code>: line 1, column 1: ». Le texte d'un fichier absent s'écrit une fois, `SettingsFileError::not_found`, rendue publique, que le démarrage du moteur (`t3dd_engine`, `boot/mod.rs`, le fichier des faits donné) prend au lieu d'écrire le sien. Deux essais gardent ces changements, chacun vu rouge sur l'ancien chemin : `a_text_that_cannot_be_read_is_found_at_its_place_its_message_alone` (`tests/commands_calls/author.rs`) et `schema_file_writes_the_catalogue` (`tests/commands_schema.rs`, le code et le message du refus). Le couple code et texte de `setting.author_files_absent` s'écrit une fois, `ArgumentError::author_files_absent(argument)` (`file/command_line.rs`), sur lequel `SettingsFileError::author_files_absent` est écrite. `setting.file.check` dit le constat d'un texte illisible à sa place (ligne et colonne de la faute, son message seul, le code dans son champ) au lieu de 0:0 et d'un message qui recopiait code et place (**à l'écran** : la ligne et la colonne du constat, et un message sans préfixe). (Le contrôle du projet, `t3dd_project` : `core.md` amendement 61.) `SettingsFileError::invalid`, sans autre appelant, est retirée ; la fabrique d'un fichier absent devient `SettingsFileError::not_found(path)`, à côté de `author_files_absent`, et `commands::work::no_such_file` est retirée.

**Amendement 45, « Une valeur qu'un autre réglage emporte se dit » (2026-12-11 ; écrit par l'implémenteur de `lot/reglages-plancher-averti`, partie de `develop` à `b07804040`, sur la consigne de l'agent qui conduit ; **validé par l'agent qui conduit le 2026-12-12 (DEC-233), après trois tours de la relecture complète, la conformité et le contrôle complet ; un avertissement neuf, aucune promesse retirée (DEC-264)** ; le numéro vérifié libre : 43 est tenu par `lot/doublons-22-drapeaux` et `lot/doublons-23-aides-essai`, 44 par `lot/conducteur-rangeur` ; ferme le défaut ouvert REG-14 d'`ordonnanceur.md` amendement 64 point 6 (b) ; **précise** le §3.8 (étape 8 et la table des réponses), le §4 (`SettingSetDecl`, l'état relu) et le §9 (un avertissement neuf) ; aucune promesse retirée (DEC-264) ; aucun réglage, aucune commande, aucun code d'erreur de commande, aucune crate ni dépendance neufs ; un avertissement neuf, `setting.outweighs` ; un refus neuf à la construction du registre, `SettingsError::OutweighsAcrossScopes` ; aucun `unsafe`)** : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le défaut.** Depuis `ordonnanceur.md` amendement 64, `task.service_class_floor` relève la classe des ouvriers de service : la classe posée est la plus haute de `task.service_class` et du plancher (`lifted_to_floor`). Écrire `task.service_class = idle` sous un plancher `economy` répond `done`, l'état relu dit `idle`, et rien ne dit que la classe qui tourne est `economy`. REG-14 (« jamais sans effet en silence ») est enfreinte : le registre ne savait dire qu'une **position** plus forte (`setting.masked`) ou une **limite de l'appareil** (`setting.clamped`) ; il ignorait qu'un **autre réglage** emporte la valeur écrite | §3.8 |
| 2 | **La déclaration.** Un ensemble déclare, à côté de `check`, une fonction pure **`outweighs`** : `#[settings(…, outweighs = fonction)]`, de type `SetOutweighs = fn(&dyn SettingSetValue, FieldIndex) -> Option<FieldIndex>`. Pour un champ de l'ensemble, elle rend le champ dont la valeur emporte la sienne dans l'ensemble tel qu'il est (un plancher qui la relève, un plafond qui l'abaisse), `None` quand la valeur du champ est celle qui agit. `SettingSetDecl` gagne le champ `outweighs: Option<SetOutweighs>` ; un ensemble qui n'en déclare pas ne coûte rien. La règle reste écrite une fois, chez le consommateur : l'ordonnanceur la tient (`lifted_to_floor`), la fonction de l'ensemble l'appelle. Le registre n'apprend aucune sémantique de plancher : il demande seulement « qui l'emporte ? » | §3.3, §4 |
| 3 | **Le calcul.** `SettingsRegistry::outweighing(clé, contexte, valeur)` lit la référence de l'ensemble pour le contexte (ce qui tourne, ce que lit le consommateur), la valeur effective du réglage posée dans une copie **seulement** quand elle diffère de celle qui tourne (un essai à blanc, une valeur qui attend un rechargement). Il rend `Outweighing { by, over }` : le réglage qui emporte celui-ci et sa valeur ; les réglages que celui-ci emporte, chacun avec sa valeur. Un réglage par clé, un ensemble sans `outweighs` : rien, sans allocation | §3.7, §4 |
| 4 | **L'état relu** (`SettingState`, que rendent `setting.get`, `setting.set`, `setting.user.set` et toute écriture d'un fichier de l'auteur : `setting.project.set`, `setting.platform.set`…) gagne deux champs : **`outweighed_by`**, « `<réglage>: <valeur>` » du réglage qui l'emporte, et **`outweighs`**, la liste des « `<réglage>: <valeur>` » des réglages qu'il emporte. `ProvenanceRow` gagne `outweighing` (le calcul du point 3, sur la valeur effective de la ligne). L'état relu dit donc toujours la valeur écrite **et** ce qui agit à sa place | §3.7, §3.8, §9 |
| 5 | **Les réponses** (table du §3.8, deux lignes neuves). (a) **La valeur écrite est emportée par un autre réglage** : `status` celui de l'écriture (`done`, ou `unchanged` pour une valeur identique), `result` l'état effectif relu (sa valeur, et `outweighed_by`), avertissement **`setting.masked`**, et `masked_by` (réponse de `setting.set` et de `setting.user.set`) nomme « `<réglage>: <valeur>` ». Pourquoi le mot existant : pour la personne, le sens est le même — la valeur est posée, elle n'agit pas tant que plus fort l'emporte, la réponse nomme ce qui l'emporte et sa valeur (REG-14). Une différence, dite : la valeur du réglage change bel et bien (sa version est prise, ses consommateurs sont prévenus et appliquent la règle) ; elle agira dès que l'autre réglage la laissera faire, comme une valeur masquée reprend effet quand la source plus forte est retirée. (b) **La valeur écrite emporte celle d'un autre réglage** (le plancher écrit au-dessus de la classe réglée) : `done`, l'état relu avec `outweighs`, avertissement neuf **`setting.outweighs`**. Pourquoi un mot voisin et pas `setting.masked` : la valeur écrite agit ; c'est celle d'un autre réglage qui cesse d'agir. Dire `masked` ferait croire à la personne que son écriture est sans effet, le contraire du vrai. Les deux mots peuvent venir ensemble (un plancher lui-même emporté par un troisième réglage). Un avertissement de plus par écriture concernée, dans la limite `command.envelope.max_warnings` | §3.8, §9 |
| 6 | **Les fichiers de l'auteur.** Une écriture par un fichier (`FileWritten`, la fin appliquée d'un travail sur les fichiers) rend les mêmes avertissements, lus sur ses états relus : `setting.masked` si l'un d'eux a `outweighed_by`, `setting.outweighs` si l'un d'eux a `outweighs`. C'est le chemin des deux réglages de l'ordonnanceur, dont les sources sont `project, platform` | §3.8, §3.11 |
| 7 | **Le premier emploi.** `TaskSettings` (`t3dd_tasks`) déclare `outweighs = task_outweighs` : `task.service_class` est emporté par `task.service_class_floor` quand `lifted_to_floor(classe, plancher)` n'est pas la classe écrite. Écrire `idle` sous un plancher `economy` répond `setting.masked`, `outweighed_by` « `task.service_class_floor: "economy"` » (la valeur écrite comme `setting.get` l'écrit) ; écrire `standard` au-dessus du plancher, aucun avertissement ; écrire le plancher au-dessus de la classe réglée répond `setting.outweighs`, et `outweighs` nomme `task.service_class` et sa valeur. `ordonnanceur.md` amendement 64 point 6 (b) est fermé ; la description des deux réglages et le manuel (`docs/manual/scheduler.md`, `docs/manual/settings.md`) disent l'avertissement | `ordonnanceur.md` am. 64 ; §9 |
| 8 | **Le coût.** Rien sur le chemin d'une frame : le calcul ne tourne qu'à la lecture d'un état par une commande, et seulement pour un ensemble qui déclare `outweighs`. Pour lui : un appel de la fonction par champ de l'ensemble (le sens inverse, point 5 (b)), une copie de l'ensemble quand la valeur effective diffère de celle qui tourne (un essai à blanc, une valeur qui attend un rechargement), que le réglage prenne part à une paire ou non : la règle ne le dit que sur les valeurs, et poser la valeur sans copie demanderait une vue de l'ensemble qui recouvre un champ, une réflexion de plus pour un chemin de commande (choix du tour 1 de la relecture complète) ; sans copie quand la valeur est en place, et alors aucune liste quand rien n'est emporté (une liste vide n'alloue pas) ; la lecture d'un champ par la règle est celle de `check` (`SettingSetValue::read`, sans copie pour un nombre ou un choix) | §6 |
| 9 | **Aucune promesse retirée (DEC-264).** La ligne « masquée » du §3.8 ne change pas : une position plus forte se dit comme avant, sa version n'est pas prise. `setting.clamped` ne change pas. Un réglage n'est jamais refusé parce qu'un autre l'emporte (comme pour une source plus forte, §3.8) : la valeur est posée, et la réponse le dit | §3.8 |
| 10 | **Mieux qu'Unreal, et l'état de l'art (DEC-313, vérifié sur le web le 2026-12-11).** Unreal rend le même texte pour une écriture qui prend et pour une écriture sans effet (spec, AUT-F29, CL-28). Unity documente que `Application.targetFrameRate` « is ignored » quand `QualitySettings.vSyncCount` n'est pas nul, sans rien dire à l'appelant : c'est le défaut que ce point évite (https://docs.unity3d.com/ScriptReference/Application-targetFrameRate.html, lu le 2026-12-11). PostgreSQL sépare la valeur demandée et l'état effectif : `huge_pages = try`, et la variable `huge_pages_status` qui dit ce qui a pris (https://www.postgresql.org/docs/current/runtime-config-resource.html, version courante, lue le 2026-12-11) ; `pg_settings.pending_restart` dit qu'une valeur écrite n'agit pas encore (https://www.postgresql.org/docs/current/view-pg-settings.html, lue le 2026-12-11). Kubernetes, depuis 1.19, laisse le serveur **accepter une requête et rendre un avertissement** à l'appelant pour « a configuration known not to work well » (« Warning: Helpful Warnings Ahead », blog Kubernetes, 2020-09-03, https://kubernetes.io/blog/2020/09/03/warnings/, lu le 2026-12-11). Ce point prend les deux idées : la valeur écrite et ce qui agit, dans le même état relu, et un avertissement typé qui nomme l'autre réglage et sa valeur, sur toutes les surfaces (terminal, MCP, UTCP, éditeur) | §8 |
| 11 | **Les essais**, chacun vu rouge avant le code. Dans `t3dd_tasks` (`commands/settings.rs`) : `the_floor_outweighs_a_class_below_it` (la fonction de l'ensemble : `idle` sous `economy` est emporté par le plancher ; `standard` au-dessus, rien ; le plancher n'est jamais emporté ; faute posée : la classe égale au plancher dite emportée). Dans `t3dd_settings` (`tests/commands_calls/surface.rs`, un ensemble d'essai `FloorSettings` déclaré par l'attribut, `tests/commands_calls/host.rs`) : `a_value_under_its_floor_names_the_floor` — `setting.set` d'une valeur sous son plancher répond `setting.masked`, `masked_by` et `outweighed_by` nomment le plancher et sa valeur, la version est prise ; au-dessus, rien ; le plancher écrit au-dessus répond `setting.outweighs` ; `setting.get` dit ensuite `outweighed_by` (faute posée : l'avertissement lu sur la seule position masquée). Dans `t3dd_engine` (`tests/l7a_host.rs`) : `a_class_written_below_its_floor_names_the_floor` — le projet pose le plancher `economy` ; `setting.project.set` de `task.service_class = idle` répond `setting.masked`, et l'état relu nomme `task.service_class_floor: economy` ; `standard` répond sans avertissement ni `outweighed_by` ; le plancher écrit au-dessus de la classe `standard` répond `setting.outweighs` et nomme `task.service_class: "standard"` ; vu rouge avant le code (« idle under the floor is said masked ») | §12 |
| 12 | **Fichiers.** `crates/t3dd_settings/src/decl.rs` (`SetOutweighs`, le champ), `src/lib.rs` (l'export), `src/codes.rs` (`setting.outweighs`), `src/registry/engine.rs` (`outweighing`), `src/registry/mod.rs` (la ligne de provenance), `src/registry/types.rs` (`Outweighing`, `ProvenanceRow`), `src/commands/forms.rs` (`SettingState`), `src/commands/observe.rs`, `src/commands/session.rs`, `src/commands/set.rs`, `src/commands/player.rs`, `src/commands/edit.rs` (les avertissements), les ensembles écrits à la main des essais (`outweighs: None`) dans `crates/t3dd_settings/tests/` et `crates/t3dd_frame/tests/`, `crates/t3dd_settings/tests/commands_calls/host.rs` et `surface.rs` (l'ensemble `FloorSettings`, l'essai, les marques de confiance des deux champs) ; `crates/t3dd_settings_macros/src/attrs.rs`, `src/expand.rs`, `src/lib.rs` (l'attribut) ; `crates/t3dd_tasks/src/commands/settings.rs` ; `crates/t3dd_engine/tests/l7a_host.rs` ; `docs/manual/settings.md`, `docs/manual/scheduler.md` ; ce design | — |
| 13 | **Le lot** : `reglages-plancher-averti` | §14 |
| 14 | **Repris au tour 1 de la relecture complète.** (a) **Une règle, `Said::of`** (`commands/observe.rs`, `Said::codes` qui donne les deux avertissements à toute écriture et tout effacement) : chaque état relu vient avec « une position plus forte masque-t-elle la valeur écrite ? » ; `setting.masked` se dit si elle la masque ou si un autre réglage l'emporte ; **`setting.outweighs` ne se dit que si la valeur écrite agit**, masquée par rien de plus fort (pour `setting.set` et `setting.user.set` : `masked_by` absent) : sinon il nommerait ce que fait la valeur plus forte, que l'écriture n'a pas touchée. (b) **Une écriture d'un fichier de l'auteur masquée par une position plus forte** (un projet sous la session ou sous une plateforme) répond `setting.masked` (§3.8, ligne « masquée », REG-14) : la source écrite est la plus forte des fichiers que le registre reprend (`file::source_of`), et une ligne est masquée quand cette source y tient une valeur et que la position qui gagne est d'une source plus forte (`masked_above`). Ce défaut précédait le lot ; il est sur son chemin. (c) **Les valeurs refusées** par le registre une fois écrites ne disent rien d'autre que leur refus. (d) **Les effacements** (`setting.clear`, `setting.user.clear`, et `setting.project.clear` par le chemin des fichiers) disent la même chose de ce qui revient : `setting.outweighs` quand un plancher effacé ramène un défaut au-dessus de la valeur qu'il borne (sous macOS, effacer `task.service_class_floor` ramène `economy`, qui relève une classe `idle`), `setting.masked` quand la valeur qui revient est emportée. (e) **L'essai à blanc** le dit dans son plan : `setting.set` et `setting.user.set` (une ligne « `outweighed by <réglage>: <valeur>` », une ligne « `outweighs <réglage>: <valeur>` » par réglage emporté, rien de cela quand une position plus forte masque la valeur), et `setting.project.set` (« `masked by the <position>` » quand une source plus forte que le projet tient le réglage, sinon les mêmes lignes) ; rien n'est posé. `setting.platform.set` n'a pas encore ces lignes : une plateforme qui ne s'applique pas sur la machine n'agit pas, et son plan le demanderait en plus. (f) **Une règle `outweighs` ne lie que deux réglages de même portée, aucun par clé** : la valeur de l'un se tient alors à côté de celle de l'autre dans chaque monde, sortie ou profil. L'ajout de l'ensemble refuse une paire de deux portées (`SettingsError::OutweighsAcrossScopes`, qui nomme le réglage emporté), jugée sur le défaut de l'ensemble pour l'hôte ; une paire que le défaut ne montre pas est écartée à la lecture (`outweighs_admitted`, une seule écriture de la règle). (g) Le manuel dit que `setting.set` et `setting.user.set` remplissent `masked_by`. **Essais**, chacun vu rouge avec sa faute posée : `the_plan_of_a_write_says_what_outweighs_it` et `a_clear_says_what_shows_again` (`tests/commands_calls/surface.rs`) ; `a_file_write_says_what_masks_or_outweighs_it` (`tests/commands_calls/author.rs` : le plan du projet, le plancher masqué par la session qui disait `setting.outweighs` sans `setting.masked`, la valeur masquée par la session) ; `a_rule_of_outweighing_across_scopes_is_refused` (`tests/registry/scopes.rs`) ; dans `t3dd_settings_macros`, `set_shapes_refused` (`outweighs` donné deux fois) et `a_set_gives_its_rule_of_outweighing` (la règle émise dans la déclaration). Fichiers de plus : `src/registry/build.rs`, `tests/commands_calls/author.rs`, `tests/registry/scopes.rs`, `crates/t3dd_settings_macros/src/expand/tests.rs` | §3.8, §4, §6, §12 |
| 15 | **Repris au tour 2 de la relecture complète.** (a) **Une écriture se juge à la place qu'elle remplit** (`observe::Aim`, porté par le travail sur les fichiers) : une entrée directe à sa position, une plateforme par son rang dans l'ordre (`posed_in`), le profil d'un sélecteur seulement s'il est choisi ; la ligne dit « agit » si cette place gagne, « masquée » si une autre la masque, et rien si la source n'y tient aucune valeur (une plateforme dont les conditions ne tiennent pas, un profil non choisi, les valeurs d'un profil retirées) : jamais la lecture de la valeur effective d'une autre source. Le §14 (b), qui comparait la source de la position gagnante, se lit ainsi : une valeur d'un profil choisi par la session n'est plus dite masquée par la source de son sélecteur, et une valeur directe de la session au-dessus de ce profil le masque. (b) **Seule la ligne de l'adresse écrite** (la commune pour un fichier) est jugée, comme pour `setting.set`. (c) **Un effacement ne dit que ce qu'il retire** : les clés dont la source tenait une entrée, lues avant lui (`SettingsRegistry::cleared_keys`, préfixe et tout compris) ; rien d'une clé non tenue, ni d'une clé dont la position gagnante est d'une source plus forte que celle effacée. (d) **`setting.save {to: user}`** dit les mêmes avertissements que toute écriture, sur les clés sauvées. (e) **La portée.** La règle `outweighs` doit lier des champs de même portée, aucun par clé, **pour toute valeur** : c'est l'engagement du module qui la déclare. Le refus à l'ajout de l'ensemble ne voit que ses défauts pour l'hôte ; une paire de deux portées que d'autres valeurs montreraient est écartée à la lecture, jamais dite. La macro ne peut pas la refuser à la compilation : la règle est une fonction sur les valeurs, et les paires qu'elle forme ne sont pas écrites dans la déclaration. (f) La règle n'est appelée, pour le sens inverse, que sur une paire que la déclaration admet. (g) Le plan de `setting.project.set` d'un réglage marqué `admin` garde sa ligne « stays » quand la ligne de provenance manque. **Essais**, chacun vu rouge à sa première étape avec l'ancienne lecture posée en faute : `a_profile_write_is_judged_at_its_place` et `a_platform_write_is_judged_at_its_place` (`tests/commands_calls/author.rs`) ; `a_clear_says_what_it_removed_alone` et `a_save_to_the_user_says_what_its_values_do` (`tests/commands_calls/surface.rs`). `FloorSettings` admet la source `platform`. Fichiers de plus : `src/commands/project.rs` | §3.8, §3.11, §4 |
| 16 | **Repris au tour 3 de la relecture complète.** (a) **L'effacement d'une plateforme** se juge à sa place : `posed_in(Platform, Some(plateforme))`, une plateforme qui ne s'applique pas ne dit rien (`Aim::Unplaced`) ; sinon la ligne ne se juge que si sa position est au rang de cette plateforme ou au-dessous (`Aim::Cleared(Position)`, `at_or_under` ; l'effacement du projet et des sources de la personne garde la comparaison des sources). (b) **Un effacement d'un fichier** ne parle que des clés que le fichier tenait (`held_in`). (c) **Un profil est placé** dans chaque source dont le choix du sélecteur est ce profil ou un profil qui l'étend (la chaîne `extends` suivie, au plus une fois par profil tenu) ; si le choix qui gagne en est, la ligne se juge aux places `Position::Profile` de ces sources ; si seul un choix masqué y mène (le projet choisit `high`, la session `low`), l'écriture est dite masquée (`Aim::ChoiceMasked`). Le profil qui en étend un autre et redonne lui-même la valeur n'est pas distingué : la ligne dit alors « agit » (cas rare). (d) **Les clés dont une ligne est refusée** par le jugement d'un effacement ou d'une sauvegarde vers la personne ne disent rien de plus. (e) **Les états d'un effacement** suivent `args.names` dans leur ordre, puis les clés que seul le préfixe atteint ; aucune ligne n'est relue deux fois ; les doublons entre requêtes se cherchent par un ensemble, plus par une recherche linéaire. (f) **`setting.save {to: user}`** ne juge que la ligne commune, sans bâtir l'état des autres lignes (`observe::written_said`). **Essais** : `a_profile_reached_by_extends_or_by_another_choice_is_masked` (`tests/commands_calls/author.rs`), rouge sur ses deux cas, chacun avec sa faute posée (la chaîne `extends` non suivie ; le choix masqué non dit) ; les essais des tours 1 et 2 passent. Les constats sur l'adresse commune des clés d'un effacement et sur le rang d'une plateforme figé à la préparation sont notés par l'agent qui conduit dans la note des cas rares | §3.8, §3.11 |
| 17 | **Repris à la conformité.** (a) **Dans l'éditeur** (`editeur-reglages.md`, l'essai à blanc d'une ligne, qui renvoie ici) : une valeur **emportée par un autre réglage** ne se lit pas comme une valeur masquée par un niveau plus fort, et ses remèdes ne sont pas « Écrire pour ce projet » ni « La retirer », qui n'y changent rien. La ligne dit « Relevé par `task.service_class_floor` (economy) » — le nom et la valeur de `outweighed_by` —, et son remède mène à ce réglage (sa ligne dans la fenêtre, pour l'abaisser). Une valeur qui en emporte une autre dit « Relève `task.service_class` (idle) », d'après `outweighs`. Un client distingue les deux cas par `outweighed_by` : présent, l'autre réglage l'emporte ; absent avec `setting.masked`, c'est une position plus forte (`masked_by`). Le code de l'éditeur n'est pas dans ce lot. (b) **Renvois en place** : §3.8 (sous la table, les deux lignes), §9 (la liste des avertissements typés, `outweighs`), la table des exigences (REG-14 : « ou le réglage qui l'emporte ») ; l'en-tête de cet amendement nomme `SettingsError::OutweighsAcrossScopes` ; `ordonnanceur.md` amendement 64 (en-tête et point 6 (b)) dit le défaut fermé par cet amendement. (c) **Le profil plus proche** : la chaîne `extends` est suivie du profil choisi jusqu'au profil écrit ; si un profil plus proche redonne lui-même la valeur, l'écriture est dite masquée (`Reached::Losing`). Le cas rare du point 16 (c) est fermé. Les deux constats du point 16 renvoyés à la note des cas rares y sont **notés par l'agent qui conduit**. (d) **Le manuel** ne promet que ce que fait le code : l'essai à blanc d'un effacement et `setting.platform.set` n'ont pas encore les lignes du plan. (e) **Performance** : les clés refusées sont tenues par un ensemble (`session.rs`, `edit.rs`, `player.rs`) ; `choosing_sources` tient un `SourceSet` (`SourceSet::with`, neuve) et un drapeau, sans liste ; le compte des profils tenus est fait une fois par appel, pas à chaque chaîne. (f) Les `use` de `session.rs` et `edit.rs` remis en ordre. **Essais**, chacun vu rouge avec sa faute posée : `a_profile_under_a_closer_one_that_gives_the_value_is_masked` (la chaîne suivie sans ses valeurs), `a_file_clear_says_what_it_removed` (14 (d) et 16 (b) : tous les noms jugés ; l'effacement du projet jugé nulle part), `a_clear_of_a_platform_that_does_not_hold_says_nothing` (16 (a) : la plateforme jugée à sa source) dans `tests/commands_calls/author.rs` ; `a_clear_names_once` (16 (e) : le nom relu deux fois) dans `tests/commands_calls/surface.rs`. Fichiers de plus : `src/decl.rs`, `docs/design/editeur-reglages.md`, `docs/design/ordonnanceur.md` | §3.8, §9, §2 ; `editeur-reglages.md` ; `ordonnanceur.md` am. 64 |

**Amendement 48, « Une édition écrit dans la table que le fichier tient »** — **brouillon, à valider par l'agent qui conduit (DEC-233)** (2026-12-12 ; écrit par l'implémenteur de `lot/reglages-section-de-profil`, partie de `develop` à `7f5523ccb`, sur la consigne de l'agent qui conduit, d'après un défaut antérieur relevé par une relecture ; numéro vérifié libre le 2026-12-12 sur `develop`, `main`, `origin/*`, les branches `lot/*`, `design/*`, `docs/*` et `worktree-agent-*` : 45 est le dernier sur `develop`, 46 est tenu par `lot/commandes-abonnement-classe`, 47 par `lot/doublons-22-drapeaux` ; **précise** le §3.5 (l'édition d'un profil par commande), le §3.11 (la table `[profiles.<sélecteur>.<nom>]`) et le §9 (le plan de `setting.profile.create`, `set`, `clear` et `remove`) ; **dit** l'ordre, que le design ne disait pas, entre deux écritures d'un même profil dans deux fichiers du projet ; le message de `setting.profile_exists` nomme le fichier de l'écriture écartée ; aucune promesse retirée (DEC-264) ; aucun réglage, aucune commande, aucun code d'erreur, aucune crate ni dépendance neufs ; aucun `unsafe`) : le statut et le bloc « Validation » ne changent pas.

| # | Ce qui change | Où |
|:--:|---------------|----|
| 1 | **Le défaut.** Le lecteur d'un fichier de l'auteur accepte deux noms pour le sélecteur d'une table de profil : le nom du réglage (`[profiles."calls.tier".high]`) et celui du groupe ou du profil libre qu'il choisit (`[profiles.calls_tier.high]`, la forme de l'exemple du §3.5). L'édition, elle, écrivait toujours sous le nom donné à la commande, celui du réglage. Sur un fichier écrit à la main sous le nom du groupe, `setting.profile.set` ajoutait une seconde table à la fin ; à la relecture, le compilateur des profils garde la première écrite (l'ancienne) et note `setting.profile_exists` : **les valeurs écrites par la commande se perdaient en silence** (REG-14). `setting.profile.clear` ne retirait rien, `setting.profile.remove` laissait la table du groupe, relue comme le profil retiré | §3.5, §3.11 |
| 2 | **La règle.** Une édition d'un profil (valeur, `extends`, `after`, effacement) cherche, sous `[profiles]`, les tables dont la clé nomme le sélecteur — par son nom, un ancien nom, ou le nom de son groupe ou de son profil libre, la même résolution que le lecteur, écrite une fois (`selector_of_table`) — et qui tiennent le profil ; elle écrit dans celle-là, à sa place, ses commentaires et son ordre gardés. **Aucune n'existe** : la table neuve s'écrit sous le nom du groupe (ou du profil libre), `[profiles.<groupe>.<nom>]`, la forme que montre le §3.5 et une clé nue, que TOML 1.1 recommande hors nécessité ; une seule forme écrite, quel que soit le nom donné à la commande. **Le fichier tient le profil deux fois** (une table par forme, déjà signalé `setting.profile_exists` par `setting.profile.check`) : l'édition écrit dans **la première écrite**, celle que le compilateur garde (l'ordre des lignes, pas celui où le fichier nomme ses tables de sélecteur), **jamais dans celle qu'il écarte** ; la seconde reste, toujours signalée, et l'auteur la retire à la main. `setting.profile.remove` retire le profil **sous tous les noms** que le fichier tient : aucune table écartée ne revient comme le profil retiré | §3.5, §3.11 |
| 3 | **L'API.** `FileSection::Profile`, `FileEdit::SetProfileLinks` et `FileEdit::RemoveProfile` portent le sélecteur par sa clé (`selector: SettingKey`) et non plus par un texte « comme la table le nomme » : la table se trouve dans le document au moment de l'édition. `profile_def` (commandes) rend la définition que garde le compilateur, par la même règle (point 11) | §4 |
| 4 | **L'essai à blanc** de `setting.profile.create`, `set`, `clear` et `remove` nomme la table : « `<fichier>, line <n>: the table of the profile <nom>` » pour la table que garde le lecteur, « `<fichier>: a new table [profiles.<groupe>.<nom>]` » pour une table neuve (un profil neuf, un profil du moteur remplacé dans le projet). La ligne vient du registre prêté à S2 : aucun fichier n'est lu sur la frame. À la porte, où aucun service n'est prêté, le plan garde son résumé seul | §9 |
| 5 | **Mieux, et l'état de l'art (DEC-313, vérifié sur le web le 2026-12-12).** TOML 1.1.0 (https://toml.io/en/v1.1.0, lu le 2026-12-12) : une clé nue et une clé entre guillemets de même texte sont la même clé, définir une clé deux fois est invalide, et « best practice is to use bare keys except when absolutely necessary » — d'où la forme du groupe pour toute table neuve ; `"calls.tier"` et `calls_tier` sont deux clés pour TOML, leur équivalence est la nôtre, et c'est donc à l'édition de la connaître. `toml_edit` 0.25 (https://docs.rs/toml_edit/latest/toml_edit/, et `Table::position`, « the position of the Table within the DocumentMut », posée à la lecture ; lus le 2026-12-12) garde commentaires, espaces et ordre relatif, et donne l'ordre des en-têtes : c'est lui qui désigne la table la première écrite. `cargo add`, l'éditeur de `Cargo.toml` bâti sur `toml_edit` (https://doc.rust-lang.org/cargo/commands/cargo-add.html, lu le 2026-12-12) : « When you add a package that is already present, the existing entry will be updated » — l'entrée existante est retrouvée et mise à jour, jamais doublée ; ce point fait de même pour une clé que le moteur tient pour équivalente | §8 |
| 6 | **Le coût.** Rien sur le chemin d'une frame : une commande de fichier, dans son travail. Seules les clés que le sélecteur peut porter (son nom, ses anciens noms, son groupe) sont résolues ; la recherche du groupe parmi les réglages ne tourne que pour elles | §6 |
| 7 | **Les essais**, chacun vu rouge avant la correction, puis vert (`tests/commands_calls/profile_tables.rs`) : `a_profile_set_writes_in_its_table_under_either_name` (rouge sur l'ancien code pour la forme du groupe : seconde table, ancienne valeur relue ; la forme du nom du réglage, que l'ancien code passait, vue rouge avec la faute posée « toujours une table neuve sous le nom du groupe ») ; `a_profile_clear_removes_from_its_table_under_either_name` (rouge : rien retiré de la table du groupe ; la forme du réglage, rouge avec la même faute posée) ; `a_profile_written_twice_is_edited_where_the_reader_reads_it` (rouge : écrit dans la table écartée ; puis rouge avec la faute posée « l'ordre où le fichier nomme ses tables de sélecteur ») ; `a_profile_removed_leaves_no_table_under_another_name` (rouge : la table du groupe laissée) ; `a_new_profile_is_written_under_the_name_of_its_group` (rouge : `[profiles."calls.tier".top]`) ; `the_dry_run_of_a_profile_write_names_its_table` (rouge : aucune table nommée ; puis rouge avec la faute posée « la définition trouvée la première dans l'ordre des tables », qui nommait la ligne 9, la table écartée) ; `a_profile_written_in_two_files_is_kept_where_the_edit_writes` (point 11 ; rouge sur le code d'avant : le profil de `settings/profiles/tier.toml`, ligne 3, gardé devant celui de `settings/project.toml`, ligne 9, la valeur relue 2 et non 6, alors que l'édition écrit dans le projet ; vérifie aussi que l'écriture écartée est dite avec son fichier, et que de deux fichiers de profils, `a.toml` passe devant `b.toml` quelles que soient leurs lignes) ; `the_dry_run_of_a_profile_remove_names_its_table` (rouge : aucune table nommée). `tests/files_suite/edit.rs` passe le sélecteur par sa clé | §12 |
| 8 | **Fichiers.** `crates/t3dd_settings/src/file/author.rs` (`selector_of_table`, `selected_name`, `profile_tables`, `profile_path`, les trois variantes), `src/file/mod.rs`, `src/commands/project.rs` (`profile_def`, `profile_table_line`), `src/commands/set.rs` (les plans), `src/registry/profiles.rs` (`written_rank`, `compile_from`), `tests/commands_calls/profile_tables.rs`, `tests/commands_calls/main.rs`, `tests/files_suite/edit.rs` ; `docs/manual/settings.md` ; ce design | — |
| 9 | **Hors de cet amendement, noté.** Le nom par défaut d'un fichier de profils neuf reste `settings/profiles/<sélecteur>.toml`, du nom donné à la commande (§9) | §3.5 |
| 10 | **Le lot** : `reglages-section-de-profil` | §14 |
| 11 | **Un profil écrit dans deux fichiers du projet** (demandé par l'agent qui conduit, même lot). Le défaut : le compilateur des profils (`compile_from`) rangeait les écritures du projet et de `settings/profiles/*.toml` par leur ligne, comparant les lignes de deux fichiers différents, alors que les commandes (`profile_def`) prenaient celle de `settings/project.toml` : l'édition écrivait dans une écriture que le compilateur écartait, la valeur se perdait en silence. Le design ne disait aucun ordre entre ces fichiers (§3.5, §3.11 et §9 relus) ; **la règle**, une seule fonction lue par les deux, `written_rank` (`registry/profiles.rs`) : (a) un profil du projet avant un profil du moteur, qu'il remplace (`setting.profile_replaced`, inchangé) ; (b) dans une couche, `settings/project.toml` d'abord, puis les fichiers de profils dans l'ordre de leur chemin (leur nom) ; (c) puis la ligne dans le fichier (le point 2 pour les deux formes d'une même table). La première écriture est gardée, et c'est là que l'édition écrit ; chaque autre reste signalée `setting.profile_exists`, et son message dit maintenant où : « `<profil>: written again in <fichier>, line <n>; the one of <fichier>, line <n>, is kept` ». Deux écritures du moteur se départagent de même | §3.5, §3.11 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
