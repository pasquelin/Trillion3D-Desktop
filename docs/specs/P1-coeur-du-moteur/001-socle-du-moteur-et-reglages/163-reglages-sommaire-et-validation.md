# Design — Réglages : déclaration, sources, profils, lecture sans coût

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (relecture de conformité de `13e9e7f` reprise ; seconde passe : DEC-105, plusieurs mondes et la frontière comme nœud du graphe du pas, un seul lecteur de texte, réponses aux « Attendu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` » des autres designs ; puis les réponses du mainteneur du 2026-11-17 reportées, DEC-108 et DEC-116, et le fait `os.user_data_dir` demandé par `commandes.md`, §13 ; puis, le 2026-11-18, les choix qui attendaient le banc préparatoire `prep-reglages-formats` tranchés depuis sa mesure (`bench/resultats/P1/prep-reglages-formats.json`, commit `4979a19`, machine pas au repos ; décisions et chiffres au §12, « Résultats de `prep-reglages-formats` ») : TOML par `toml_edit` pour les fichiers de l'auteur, JSON pour le fichier du joueur ; puis les réponses du mainteneur du 2026-11-18 aux questions 7 et 8 reportées, DEC-127, §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : un réglage `simulation` est par monde et imposé à un client par le monde qui fait foi, empreinte des réglages de simulation, réglages secrets, liste des réglages du multijoueur posés en P1 et règle de leurs défauts ; §3.17 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : secrets renvoyés à P9b, une seule profondeur de retour, nouveaux réglages de capacité, état de l'art ; puis, le même jour, la deuxième relecture de conformité de DEC-136 reprise (imposition par le crochet du nœud S1, réglages de capacité) ; puis la sixième relecture de conformité de DEC-136 reprise (horloge du miroir imposée à l'autorité, `frame.rewind.from_start`) ; puis la dixième relecture de conformité de DEC-136 reprise (`ecs.apply.world_batch_rows_per_step`) ; puis la onzième relecture de conformité de DEC-136 reprise (`ecs.apply.world_batch_bytes_per_step`)) ; puis, le 2026-11-18, la **seconde passe d'amendement**, qui reporte ce qui a été tranché depuis la soumission (DEC-142 à DEC-184 ; études `etude-p1-commandes-reglages-scene.md`, `docs/specs/P8-editeur-complet-export-web-et-ia/366-travail-en-equipe/001-etude-equipe.md`, `docs/specs/P8-editeur-complet-export-web-et-ia/365-outils-de-debogage/001-etude-debug.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md`) : types de réglage rationnel et espace colorimétrique, portée par sortie à côté de la portée par piste, réglages partagés contre locaux, fusion des fichiers de réglages par clé, schéma écrit dans le projet, preuve de la lecture sans coût contre trois rivales, texte non fiable dans `setting.export`, marque « développement seulement », familles réservées (débogage, animation, audio, PNJ), réglages audio par plateforme, table des chemins par plateforme ; §3.18 et §3.19 nouvelles, table en tête du §13 ; puis l'accord fini avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` sur la portée `output` : entrée commune, étage `main`, frontière au début d'une image, maître de phase en portée `global`, deux codes ; puis la relecture de conformité de la seconde passe reprise : format des codes temporels, nom unique du budget d'une famille, techniques de DEC-150 au §8, tables par plateforme à une colonne par plateforme, réponses aux questions des fiches de bancs au §12 ; puis, le 2026-11-18, la **troisième passe d'amendement** (DEC-185 à DEC-210 ; études de l'audio, de l'interface en jeu, des grands mondes, des effets visuels, du code de jeu et de l'éditeur ; familles T-AUD, T-UI, T-MON, T-EFX, T-JEU de la règle 03) : portée `user`, familles neuves (`ui_access`, `input`, sous-domaines cédés de `world`, `water`, `traffic`, `effects`, `editor`), accord avec les réglages de l'autre architecte ; §3.20 nouvelle ; table en tête du §13) ; **2026-11-19, passe de cohérence** (relecture de cohérence des designs soumis) : `KnownModule`, `HostKind` et `HostProfile` pris de `t3dd_base` (plus de boucle avec `t3dd_module`, plus de dépendance vers la façade), domaines au singulier (`settings.*` devient `setting.*`, `tasks.*` devient `task.*`) ; table en tête du §13 ; **2026-11-19, préparation de la validation (DEC-223)** : chaque point qui attend une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; la mesure de `cpu.level_ratio` décrite comme celle du banc (retrait des boucles interrompues, deux réglages) ; les cinq questions de `prep-reglages-lecture` ; §13, « Préparation de la validation » ; puis, le même jour, la question 9 tranchée en (a) par DEC-224 ; 2026-11-19, amendement validé par DEC-226 : chaque lot qui crée une crate inscrit sa ligne dans `tools/crates.tsv` (§14 : L2) |
| **Specs d'entrée** | `docs/specs/000-etudes/007-pilotage-et-automatisation/etude-reference.md` (flux 5 et 6, INV-11 à INV-15, CL-21 à CL-34, EX-16 à EX-25, Q-13 à Q-18 ; relue et corrigée deux fois) ; `docs/regles/10-tout-reglable.md` (REG-1 à REG-14) ; étude `docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/trillion3d-niveaux-de-rendu.md` (§1.4, §3.5, §4, §8, §10) ; DEC-105 (« Choix du mainteneur » des specs) |
| **Crates concernées** | `t3dd_settings` (couche 1) ; **demandée par ce design** : `t3dd_settings_macros` (couche 1, macros) |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`1773564`), `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (`d26ac42`), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (`d740c20`), `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (`d26ac42`) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité. Ce que ce design attend de chacun et ce qu'il répond à leurs attentes sont en §13 ; après le tour d'accord final, il ne reste de marque `[à accorder]` que ce qui attend une mesure ou le mainteneur |

Règle servie : n°4, « tout est réglable » (`docs/regles/10-tout-reglable.md`), et la part
de la règle n°3 qui la touche : chaque réglage se lit et s'écrit par commande.

Sources lues pour ce design le 2026-11-17, citées là où elles servent : les documents
ci-dessus ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (§3.3, §3.6, §3.7, §3.9, §4, §9) et
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§3.2, §3.3, §3.5, §3.11, §5, §6, §9.3, §9.4, §13) ; pour la
seconde passe, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` (§3.4 à §3.8, §3.11, §13), `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
(§3.1, §3.10, §3.14, §13) et `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` (§3.3, §3.15, §9, §13) ; le
source de `toml` 1.2.1, `toml_parser` 1.1.5, `toml_edit` 0.25.19, `winnow` 1.0.5,
`kdl` 6.7.1 et `ron` 0.12.3, tels que Cargo les télécharge ; la documentation publique
citée en §8. Un projet d'essai hors du dépôt (toolchain 1.99.1, édition 2024,
`unsafe_code = "forbid"`) a compilé et fait tourner les points que ce design affirme sur
le compilateur (§3.9, §3.11, §3.13). Rien ici ne vient du source de l'app de référence : les constats
sur l'app de référence sont ceux de la spec, et ce que la spec marque `[à vérifier]` n'appuie aucun
choix.


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-01-2-exigences-reprises-des-specs.md](164-reglages-exigences-reprises-des-specs.md) | 90 | 2. Exigences reprises des specs … Étude `trillion3d-niveaux-de-rendu.md` |
| [03-01-p1-3-architecture.md](165-reglages-architecture.md) | 385 | 3. Architecture … 3.5 Profils et sélecteurs |
| [03-01-p2-3-6-faits-machines-inconnues-et-limi.md](166-reglages-faits-machines-inconnues-et-limi.md) | 277 | 3.6 Faits, machines inconnues et limites (DEC-105) … 3.8 Écrire : validation, droits, réponses |
| [03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md) | 182 | 3.9 Lire sans coût … 3.10 Changer : un écrivain, des versions, chaque monde à son pas |
| [03-02-p2-3-11-les-fichiers.md](168-reglages-les-fichiers.md) | 455 | 3.11 Les fichiers … 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse |
| [03-03-3-17-le-multijoueur-par-defaut-reglage.md](169-reglages-le-multijoueur-par-defaut-reglage.md) | 206 | 3.17 Le multijoueur par défaut : réglages imposés, empreinte, secrets (DEC-136) … 3.20 Troisième passe : la portée de la personne, les familles neuves, l'éditeur (DEC-185 à DEC-210) |
| [04-01-4-api-publique.md](170-reglages-api-publique.md) | 120 | 4. API publique |
| [09-01-9-surface-de-commande.md](171-reglages-surface-de-commande.md) | 189 | 9. Surface de commande … Dans l'éditeur |
| [12-01-12-plan-de-tests-et-de-mesures.md](172-reglages-plan-de-tests-et-de-mesures.md) | 191 | 12. Plan de tests et de mesures … Question ouverte de la fiche de banc : réponse (seconde passe) |
| [13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md) | 232 | 13. Écarts, risques, questions ouvertes … Risques |
| [13-01-p2-reponses-aux-attendu-de-reglages-md.md](174-reglages-reponses-aux-attendu-de-reglages-md.md) | 380 | Réponses aux « Attendu de reglages.md » des autres designs … Ce qui n'a pas pu être vérifié |
| [14-01-14-decoupage-en-lots.md](175-reglages-decoupage-en-lots.md) | 82 | 14. Découpage en lots |
| amendements/README.md | 83 | amendements 2-40, 42-51, 52-70 : un fichier par amendement, une ligne chacun dans cet index (75 fichiers) |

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
  suivant de **chaque** monde (chaque piste de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), qui ne préviennent que les
  consommateurs du réglage changé, et seulement si sa valeur effective change ;
- les **fichiers** de réglages (projet, plateformes, profils, utilisateur), lus et écrits
  hors de la frame, et la ligne de commande ;
- les commandes `setting.*`, le **schéma** dont l'éditeur tire ses formulaires (P3b) et
  les agents leur vocabulaire ;
- le **test de couverture** C-9 et le **contrôle des valeurs en dur** dans le moteur.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Les niveaux de rendu eux-mêmes : leur nombre, leurs noms, leurs groupes, leurs valeurs, la mesure de la machine et le choix automatique, l'adaptation en cours de jeu (T-REG-2). Ce design en fournit le mécanisme (sélecteurs, profils, faits, limites) | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, P3 |
| Les réglages de chaque système : leur liste et leurs défauts | le design de chaque système ; ce design fixe la forme et les règles |
| Le format cuit des sources du projet dans un jeu livré (sans dossier de projet) | `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` (P4) et `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` (P7) ; ce design fixe la table qu'ils doivent produire (§3.11) |
| La surveillance des fichiers sur disque (relecture automatique quand l'auteur enregistre) | P4 (`docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md`) ; en P1, la relecture se fait par commande |
| Les formulaires et le panneau de l'éditeur | P3b (`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`) : il ne lit que le schéma et n'appelle que des commandes (§3.14) |
| Le stockage des valeurs de scène dans le document | `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§13) ; ce design en fixe le sens (une source) |
| La correspondance de nos réglages avec ceux de Trillion3D | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, P8b |

**En quoi ce système fait mieux que l'app de référence.**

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
[02-01-2-exigences-reprises-des-specs.md](164-reglages-exigences-reprises-des-specs.md)
### Spec `pilotage-et-automatisation.md`
[02-01-2-exigences-reprises-des-specs.md](164-reglages-exigences-reprises-des-specs.md)
### Règle `10-tout-reglable.md`
[02-01-2-exigences-reprises-des-specs.md](164-reglages-exigences-reprises-des-specs.md)
### Décision DEC-105 : le moteur ne suppose jamais la machine
[02-01-2-exigences-reprises-des-specs.md](164-reglages-exigences-reprises-des-specs.md)
### Étude `trillion3d-niveaux-de-rendu.md`
[02-01-2-exigences-reprises-des-specs.md](164-reglages-exigences-reprises-des-specs.md)
## 3. Architecture
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.1 Vue d'ensemble
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.3 La déclaration
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.4 Les six sources
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.5 Profils et sélecteurs
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.6 Faits, machines inconnues et limites (DEC-105)
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.7 Résolution et provenance
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.8 Écrire : validation, droits, réponses
[03-01-p1-3-architecture.md](165-reglages-architecture.md)
### 3.9 Lire sans coût
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.10 Changer : un écrivain, des versions, chaque monde à son pas
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.11 Les fichiers
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.12 La ligne de commande
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.13 Les réglages de build
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.14 Le schéma : formulaires de l'éditeur, vocabulaire des agents
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.15 Aucune valeur de comportement en dur
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.16 Ce que ce design fournit aux autres, et ce qu'il leur laisse
[03-02-p1-3-9-lire-sans-cout.md](167-reglages-lire-sans-cout.md)
### 3.17 Le multijoueur par défaut : réglages imposés, empreinte, secrets (DEC-136)
[03-03-3-17-le-multijoueur-par-defaut-reglage.md](169-reglages-le-multijoueur-par-defaut-reglage.md)
### 3.18 Les familles réservées, et les règles qu'elles tiennent (seconde passe)
[03-03-3-17-le-multijoueur-par-defaut-reglage.md](169-reglages-le-multijoueur-par-defaut-reglage.md)
### 3.19 Par plateforme : capacité, chemin, repli, état (DEC-142, DEC-148)
[03-03-3-17-le-multijoueur-par-defaut-reglage.md](169-reglages-le-multijoueur-par-defaut-reglage.md)
### 3.20 Troisième passe : la portée de la personne, les familles neuves, l'éditeur (DEC-185 à DEC-210)
[03-03-3-17-le-multijoueur-par-defaut-reglage.md](169-reglages-le-multijoueur-par-defaut-reglage.md)
## 4. API publique
[04-01-4-api-publique.md](170-reglages-api-publique.md)
## 5. Modèle d'exécution

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| Lecture d'un réglage | tout système de tout monde, en parallèle | à chaque usage | aucune : lecture d'un champ de la copie publiée de son monde, ressource déclarée en lecture (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.10) |
| `declare` des ensembles | thread de démarrage de la façade, dans l'ordre du tri (`core.md` §3.7, étape 3) | démarrage | valeurs privées fusionnées dans l'ordre du tri des modules |
| Lecture et analyse des fichiers, faits du socle | au démarrage : thread de démarrage de la façade, avant que l'ordonnanceur existe (`core.md` §3.7, étapes 1 et 4) ; ensuite : tâches de fond (`ordonnanceur.md` §3.13) | démarrage, puis à la demande | rien de partagé : chaque lecture rend une source préparée |
| Gel et première résolution | thread de démarrage de la façade | avant le démarrage des services du socle qui lisent leurs réglages, et avant le premier pas (accordé, `core.md` §3.7) | accès exclusif |
| Écritures, effacements, échange d'une source, faits nouveaux, rechargements, lectures d'état ; dépôt de la version dans la file datée de chaque piste | **la tâche de réglages** : le nœud S1 « registre des réglages » du lot de service de la piste principale (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `b388049` §3.8), qui possède le registre, une seule à la fois (§3.10) | dans le lot de service que le conducteur décide de lancer quand la file des réglages n'est pas vide ; le conducteur ne fait que cette décision | propriété du registre, transmise par déplacement : aucun verrou ; **renvoi du 2026-12-01** (écrit par l'architecte, validé par DEC-233 après sa conformité) : l'écriture d'un réglage marqué `admin` est vérifiée avant, à la porte, sans verrou ni lecture du disque, sans allocation pour un appel seul (une ligne de script : ses arguments lus une fois de plus, hors de toute image) (amendement 24 points 4 et 9) |
| `settings_changed` des modules dont un ensemble a changé | le nœud S3 « modules » du même lot de service, après S1, avec le `ServiceContext` de chaque module (`core.md` §3.7) | dans le même lot, jamais sur le thread du conducteur | accès exclusif du nœud à ce que possède chaque module ; aucun verrou |
| Application d'une version à un monde | nœud de frontière du pas, étape 1c (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7), sur un worker | au premier pas de la piste après le dépôt | le nœud tient le monde en exclusif (direction R1) |
| Copies publiées d'un module ou d'un monde qui naît, s'arrête, meurt | le lot de service de la piste, qui tient le monde : nœud S2 pour la naissance et la mort d'un monde, nœud S3 pour le démarrage et l'arrêt d'un module (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) | au démarrage ou à l'arrêt du module, à la naissance ou à la mort du monde | accès exclusif du nœud au monde ; aucun verrou |
| Copie pour la préparation du rendu | extraction de la frame en vol (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | seulement les ensembles dont la marque de version a avancé | lecture de la ressource à un point où la simulation ne l'écrit pas (accordé, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.9) |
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
| index nom → réglage | `FastMap` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), construit au gel | session | non : commandes et fichiers seulement |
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
| D12 | oui (DEC-136) | Un réglage `simulation` est par monde et, dans un monde client, imposé par le monde qui fait foi, par le mécanisme du rejeu ; empreinte des réglages de simulation pour refuser un client qui joue une autre partie ; P9 n'ajoute ni source ni chemin (§3.17) ; un réglage de position utilise les types de `t3dd_math` | `mirror_track_simulation_settings_imposed` ; revue de `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (P9) contre §3.17 |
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
| `AUT-F29` retour d'écriture pauvre | état effectif relu, `unchanged`, `setting.masked`, refus typés | `write_returns_effective_state` (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) appliqué aux réglages |
| `AUT-F30` niveaux de qualité opaques | un niveau est un profil lisible ; écarts des groupes listés ; comparaison de deux profils | `selector_deviations_listed`, `profile_diff_lists_all_values` |
| `AUT-F31` chaîne de profils : cas dégénérés silencieux | profil inconnu, parent absent, cycle, profondeur : erreurs au chargement, avec la chaîne ; un appareil qu'aucun fichier ne reconnaît reçoit les règles sur ses faits, jamais un profil vide (§3.6) | `profile_cycle_refused`, `profile_unknown_parent_refused` |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-REG-1` registre unique, déclaration unique, lecture sans coût | MUST | oui | §3.3, §3.9 | mesurable (`bench/reglages`) |
| `T-REG-3` test de couverture des réglages en CI | MUST | oui | §3.15, §12 | mesurable |
| `T-NET-1` réseau : réglages qui font la partie, imposés par l'autorité | SHOULD (P9) | préparé (DEC-136) | `simulation` par monde, valeurs imposées, empreinte (§3.17) | spécifiée seulement en P1 ; mesurable avec P9 |
| `T-REG-2` niveaux de rendu | MUST (P3) | préparée | sélecteurs, profils, faits, limites (§3.5, §3.6) ; le contenu est à `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` | — |
| `T-REG-4` schéma des réglages écrit dans le projet, directive `#:schema` | SHOULD | **oui** (seconde passe) | `setting.schema.generate`, directive en tête des fichiers de l'auteur (§3.11) ; renvoi du 2026-12-03 (amendement 26 point 4, validé par DEC-233) : pas de directive dans le fichier Global, hors de tout projet | `schema_file_validates_all_shipped_files` |
| `T-REG-5` lecture dans un système chaud : un chargement de la copie publiée, prouvé contre ses rivales | MUST | **oui** | la copie publiée (§3.9) ; banc contre `AtomicU64`, `RwLock` et `arc-swap` 1.9.5 (MIT OR Apache-2.0, dans le banc seulement) | `prep-reglages-lecture` : 1, 4 et 8 threads, avec et sans écritures concurrentes, publié avec la machine |
| `T-PIL-5` texte non fiable | MUST | **oui** (ses commandes) | textes des valeurs et positions de fichiers marqués `untrusted` (§3.14) | `export_marks_file_texts_untrusted` |
| `T-DOC-5` fusion par champ, étendue aux fichiers de réglages (DEC-145 : mêmes règles pour tout fichier versionné) | MUST | **oui** (sa part) | `file::merge3` par nom de réglage, conflits listés dans le fichier (§3.11) | `settings_merge3_*` |
| `T-DOC-8` écriture d'un fichier sans le perdre | SHOULD | **oui** (sa part) | les fichiers de réglages s'écrivent par le mécanisme commun de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md` §3.4.1 (remplacement, synchronisation du fichier et du dossier) ; table de §3.19 | `prep-durable-plateforme` (conçu pour Linux et Windows) |
| `T-FILM-1` temps du cinéma dès P1 | MUST | **oui** (sa part) | type de réglage `Rate`, cadence rationnelle exacte, jamais un flottant (§3.3) ; portée `output` pour une cadence par étage de sortie (§3.4) | `rate_setting_round_trips_exactly`, `output_scope_resolves_per_output` (L1) |
| `T-FILM-10` espace colorimétrique déclarable | MUST | **oui** (sa part) | type de réglage `ColorSpace` (§3.3) | `color_space_setting_lists_its_values` (L1) |
| `T-CAO-9` unités photométriques déclarables | SHOULD | **oui** (sa part) | l'unité d'un réglage vient de la même liste fermée que la réflexion, dont `PhotometricUnit` (§3.3) | tests de déclaration (L2) |
| `T-ANI-15` budget d'animation lu par la boucle | MUST | **sa part seulement** | aucun budget sous `anim.*` : la seule clé est `frame.family.<famille>.budget_permille` (§3.18, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §9) | revue de la table des réglages ; `prep-anim-budget` (P6b) |
| `T-UI-7` accessibilité : portée de réglages « utilisateur » lue de la plateforme | MUST | **oui** (sa part) | `scope = user` (§3.4), faits `platform.a11y.*` (§3.19), famille `ui_access.*` (§3.18) ; l'arbre AccessKit et les contrôles sont à P2 et P3b | `user_scope_resolves_per_profile`, `user_profile_starts_from_platform_facts` (L1) ; `prep-ui-a11y` (P3b) |
| `T-MON-1`, `T-MON-4` réglages du monde | MUST | **sa part** | famille `world.*` : taille de cellule `simulation` et de build, rayon dérivé de `v × L + r`, budgets en fraction du pas (§3.18) ; déclarés en P6 | — |
| `T-EFX-24` effets réglables par plateforme | MUST (P2, P6b) | **sa part** | famille `effects.*`, budget en fraction de la période d'image, quatre niveaux de détail avec hystérésis (§3.18) | — |
| `T-JEU-12` accessibilité des entrées dans le modèle | MUST (P6b, P7) | **sa part** | famille `input.*` en portée `user` (§3.18) ; XAG 107 plancher | — |
| `T-WEB-5` interface de stockage asynchrone (les deux chemins de DEC-215) | MUST | **oui** (sa part) | tous les fichiers de réglages par `StorageBackend` (§3.20) ; au chemin 1, le stockage de Trillion3D ; au chemin 2, `WebStorage` | `settings_round_trip_on_memory_storage` (L3) |
| `T-PIL-1`, `T-PIL-2`, `T-PIL-3` | MUST | oui (par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | commandes génériques `setting.*` dans le registre de commandes ; elles marchent sans fenêtre ; elles entrent au test de parité | mesurable |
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
| Détection de changement des ressources de l'ECS (`is_changed`, écriture qui marque le tic) | Bevy, `DetectChanges` : https://docs.rs/bevy/latest/bevy/prelude/trait.DetectChanges.html | systèmes qui ne tournent que si leurs réglages changent | oui, par celle de notre ECS (accordé, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.6) ; dépassée par les bits par champ | `only_changed_fields_flagged` |
| Réflexion à une seule dérivation qui sert la sérialisation, l'affichage et l'analyse d'arguments | `facet` 0.50 (préversion) : https://crates.io/crates/facet | une dérivation pour le schéma et les fichiers | renvoyée à `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, qui conçoit la réflexion : ce design en consomme les descripteurs | — |
| Schémas JSON 2020-12 d'où une interface tire ses formulaires | spécification JSON Schema 2020-12 ; pratique des générateurs de formulaires | formulaires de l'éditeur sans code écrit à la main | oui, par le rédacteur de schémas de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `schema_matches_validation` (le schéma ne ment pas sur la validation) |
| Une empreinte des réglages et des listes de contenu qui doivent correspondre, comparée quand un client se connecte (Netcode for GameObjects : `NetworkConfig.GetConfig` rend un hachage SHA-256 d'une partie de la configuration, `CompareConfig` le compare ; DEC-136) | https://docs.unity3d.com/Packages/com.unity.netcode.gameobjects@2.3/api/Unity.Netcode.NetworkConfig.html (lu le 2026-11-18) ; étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` | un client aux règles différentes refusé avant de jouer | **oui, et au-delà** : l'empreinte ne couvre que ce qui change la partie (les réglages `simulation`, par monde) ; ces réglages sont **imposés** au monde qui ne fait pas foi par le mécanisme du rejeu, si bien qu'un écart ne peut pas apparaître en cours de partie ; une commande la rend (`setting.get_fingerprint`) | `mirror_track_simulation_settings_imposed` |

### Notions tirées de Trillion3D

Étude `trillion3d-niveaux-de-rendu.md` (lue le 2026-11-16). Le registre à sources
ordonnées, la validation, les refus nommés et le schéma généré sont du mainteneur (classe
3, étude §10.0) ; l'échelle, les groupes et les valeurs des niveaux, établis venir de l'app de référence,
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
| valeurs du projet et de la scène | gardées : la table de correspondance d'`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` relie chaque réglage exportable au réglage de Trillion3D ; un réglage sans équivalent est listé avant l'export (T3D-8) | gardées telles quelles |
| sélecteurs et profils de niveaux de rendu | réduits : chaque profil est relié à un niveau de Trillion3D par la table de l'export ; ce qui ne correspond pas est listé | gardés ; une plateforme « web » du projet se choisit par ses faits (`device.class = browser`) |
| fichiers de plateforme, conditions sur les faits, limites | réduits : l'export choisit une plateforme « web » du projet et l'aplatit en valeurs du projet | gardés |
| source utilisateur, fichier du joueur, profils (`scope = user`) | perdus : Trillion3D ne garde pas de préférence du joueur (étude §4.4), listé comme perdu | gardés, dans `WebStorage` (§3.20) ; faits d'accessibilité lus des préférences du navigateur (§3.19) |
| stockage des fichiers (T-WEB-5) | celui de Trillion3D, derrière `StorageBackend`, pour ce que le module de jeu lit | `WebStorage`, OPFS et IndexedDB (§3.20, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.7) |
| réglages de build | réduits : la valeur compilée devient une valeur du projet, ou est listée si le web n'a pas l'équivalent | comme en natif (une sortie compilée pour la cible web) |
| provenance, commandes `setting.*`, événements | perdus : outils du natif | gardés, par le pont de l'hôte (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/009-commandes-troisieme-passe-interface-grand.md` §3.18.8) |
| réglages `simulation`, valeurs imposées, empreinte (DEC-136) | réduits : les réglages `simulation` se reportent comme des valeurs du projet ; l'imposition et l'empreinte ne passent pas | gardés ; le multijoueur est à `export-web-webgpu.md` |

## 9. Surface de commande
[09-01-9-surface-de-commande.md](171-reglages-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](171-reglages-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](171-reglages-surface-de-commande.md)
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
(`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`), chiffres au §12. **Ce que changer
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
| `toml_edit` | 0.25.19+spec-1.1.0 | sans défaut ; `parse`, `display` (**sans** `serde` : la lecture passe par `ReflectReader`) | MIT OR Apache-2.0 | `toml_parser` 1.1.5 (la même que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, **avec son option `simd`**, que `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` retient par la règle 7 de `prep-scene-formats` : Cargo unit les options d'une crate partagée, donc `toml_edit` lit aussi par la voie vectorisée), `toml_writer` 1.2.0, `toml_datetime` 1.1.3 : MIT OR Apache-2.0 ; `winnow` 1.0.5 : MIT, avec `winnow/simd` ; **`memchr` 2.8.3 : Unlicense OR MIT** (tiré par `winnow/simd` ; déjà dans `Cargo.lock` ; licence de la liste blanche, contrôlée par `prep-scene-formats` avec ces options : `licenses ok`) ; `indexmap` 2.14.2, `hashbrown` 0.17.1, `equivalent` 1.0.3 : Apache-2.0 OR MIT ; ni `serde_core` ni `serde_spanned` ; `cargo deny` 0.21.0, refait sur un projet qui ne dépend que d'elle : ok ; la chaîne avec `simd` contrôlée de nouveau par `prep-reglages-formats` (fiche du banc : `bans ok, licenses ok, sources ok`) | admise ; **optionnelle**, derrière l'option `author-files` de `t3dd_settings` (active par défaut) : dans l'éditeur, l'outil et le jeu en développement, **pas dans le jeu livré** (règle 2, F6 : 161,8 Kio, §12) ; versions de `toml_parser` et `winnow` épinglées et montées avec celles de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` |
| `zmij` (écriture des flottants du fichier du joueur) | 1.0.23 | défaut | MIT | aucune dépendance | admise ; déjà dans la chaîne de `serde_json`, que lie `t3dd_command`, et retenue par `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (sa table des licences) : ne devrait rien ajouter à l'exécutable, attendu et non mesuré (`bench/reglages`, scénario « fichier du joueur ») |
| `toml` | 1.2.1+spec-1.1.0 | — | MIT OR Apache-2.0 | même chaîne, plus `serde_spanned`, `serde_core` | **non retenue** en seconde passe : la lecture passe par la réflexion ; gardée dans le banc comme témoin |
| `kdl` (seconde candidate, pour le banc) | 6.7.1 | sans défaut | Apache-2.0 | `miette` 7.6.0 : Apache-2.0 ; `winnow` 0.7.15 : MIT ; `unicode-width` : MIT OR Apache-2.0 | **non retenue** (règle 1 : la candidate retenue tient ; `kdl` dépasse lui-même le budget de F1) |
| `ron` (candidate du banc seulement) | 0.12.3 | défaut | MIT OR Apache-2.0 | `bitflags` 2.13.2, `serde` 1.0.229, `serde_derive` 1.0.229, `serde_core`, `typeid` 1.0.3 : MIT OR Apache-2.0 ; par `serde_derive` : `syn` 3.0.10, `quote` 1.0.47, `proc-macro2` 1.0.107 : MIT OR Apache-2.0, `unicode-ident` 1.0.27 : (MIT OR Apache-2.0) AND Unicode-3.0 ; `cargo deny` 0.21.0 avec le `deny.toml` du dépôt : ok | admise pour le banc ; non retenue pour le moteur (§11 : aucune édition qui garde la forme, et elle tirerait `serde` dans la chaîne des réglages) |
| `syn`, `quote`, `proc-macro2` | celles de `t3dd_command_macros` (résolues ici : `syn` 3.0.10, `quote` 1.0.47, `proc-macro2` 1.0.107) | `syn` : `full`, `visit` pour `dev.hardcoded.check` ; dérivation : celles des macros de commandes | MIT OR Apache-2.0 ; `unicode-ident` : (MIT OR Apache-2.0) AND Unicode-3.0 | admise | `t3dd_settings_macros` ; `xtask` (contrôle des valeurs en dur) |

### Frontières non Rust

Aucune. Tout tient en Rust sûr : lecture et écriture de fichiers par la bibliothèque
standard, chemins de configuration de l'utilisateur par les variables d'environnement de
chaque système, faits du socle par les interfaces que fournissent `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` et
`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`. Les bibliothèques tierces qui contiennent du `unsafe` : `winnow`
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
| `schemars` ou les seules dérivations de `serde` pour décrire les réglages | mûres | une seconde description des types à côté de la réflexion du moteur ; bornes et unités en double (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` §10) |
| Un fichier utilisateur qui ne garde que les différences avec le défaut du moment | évite de recopier les défauts | l'intention du joueur se perd quand un défaut change (`AUT-F27`, CL-26) |
| Des préfixes d'ajout et de retrait de liste dans les fichiers (ajouter, retirer, vider) | composer des listes couche par couche | un retrait qui précède l'ajout ne fait rien, sans message (CL-25) ; ici une liste est une valeur, remplacée en entier par la source qui gagne |
| La fusion par « JSON Merge Patch » des fichiers | norme, utilisée ailleurs | ne sait ni poser une valeur nulle ni modifier une liste sans la remplacer : autant poser des valeurs, ce qui est plus lisible |
| YAML | répandu, commentaires | typage implicite (« no », « on » deviennent des booléens) : le défaut même à éviter (`AUT-F21`) ; bibliothèques Rust déclarées obsolètes (`serde_yaml` 0.9.34, `serde_yml`) |
| JSON pour les fichiers de l'auteur | déjà lié | pas de commentaires ; fusions plus difficiles ; retenu pour le seul fichier du joueur, que le moteur écrit (règle 2, §3.11) |
| RON | proche de Rust | aucune édition qui garde la forme ; peu d'outils hors de Rust ; aucune position de valeur et une clé en double gardée en silence (F7) ; 1,5 fois plus lent que `toml_edit` à 1 000 clés (F1 : 0,497 contre 0,336 ms) ; build à froid 6,27 s contre 2,04 s (F5) |
| KDL (`kdl` 6.7.1) pour les fichiers de l'auteur | garde la forme et les positions (option `span`), commentaires | règle 1 : `toml_edit` la tient, donc pas de repli ; et `kdl` ne tiendrait pas le budget de lecture : 11,6 ms à 1 000 clés pour 2 ms, 34 à 40 fois plus lent que `toml_edit` à toutes les tailles, avec ou sans `span` (F1, au-delà du bruit) ; 210,0 Kio ajoutés au jeu livré (F6) ; garder la forme demande de réécrire nous-mêmes le texte de la valeur (F4) |
| TOML par `toml_edit` pour le fichier du joueur aussi | un seul format, un seul lecteur de syntaxe | règle 2 : 161,8 Kio ajoutés au jeu livré, au-delà de 150 Kio (F6, lu à la lettre, décision du mainteneur) ; sur la base commune de la bibliothèque standard, 129,4 Kio, publié sans verdict : le reprendre demanderait d'amender la règle ; non retenu par le mainteneur (§13, question 7, DEC-127) |
| `serde_json` seul pour lire le fichier du joueur, par l'adaptateur `ReflectSeed` de `t3dd_reflect` (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §4 : option `serde`, qui traduit les appels du visiteur `serde` en événements de `ReflectReader` ; c'est la voie des commandes) | déjà lié, rien à écrire, rien de plus dans le jeu | il ne garde pas la position des valeurs (F7), que la règle 2 demande ; une erreur nommerait le réglage, pas sa ligne, sauf une faute de syntaxe ; lu dans une table, il garde en silence une clé en double (F7) ; et cette voie remettrait `serde` dans la chaîne des réglages, que §3.11 exclut (« aucun type de réglage ne dérive `serde` », lecture sans `serde`) ; non retenu par le mainteneur (§13, question 8, DEC-127) |
| Une bibliothèque JSON existante qui garde les positions (une recherche du 2026-11-18 en a trouvé une, `struson`, lecteur en flux dont la documentation montre une position courante : https://docs.rs/struson/latest/struson/reader/struct.JsonReaderPosition.html) | les positions sans code à nous | **pas proposée** : la licence de chaque paquet de sa chaîne, ses options, son `unsafe` et son poids ne sont pas vérifiés (`cargo deny` ne peut pas tourner pendant les bancs) ; à vérifier sur toute la chaîne avant d'être proposée, et seulement si notre lecteur dépasse son budget (§12) |
| `figment` ou `config` comme registre | provenance, fusion de sources | extraction par désérialisation et recherche par nom ; ni profils, ni limites, ni lecture par champ (§10) |
| Des lectures `setting.get` immédiates sur une copie publiée sans verrou | réponse sans attendre la tâche de réglages | une seconde copie de tout l'état et un protocole de publication pour une latence d'au plus un lot de la piste principale, sans usage qui la demande en P1 ; à reprendre par amendement si le banc montre qu'un agent en souffre |
| Une commande dédiée pour appliquer un profil | plus explicite | deux chemins pour une même écriture ; ici choisir un profil, c'est écrire son sélecteur, avec la même provenance et les mêmes droits |
| Le registre comme ressource d'un monde, écrit à la frontière de commandes | le premier brouillon ; aucun transfert | plusieurs mondes passent leur frontière en même temps sur plusieurs workers (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.4) : il n'y a pas « le » monde, et deux frontières ne peuvent pas écrire le même registre sans verrou |
| Un registre partagé sous verrou, écrit à la frontière de chaque piste | une seule copie | un verrou sur le chemin d'un pas (T-CPU-5) ; et une écriture appliquée au pas de la piste qui l'a reçue en premier ferait dépendre les autres mondes de l'ordre des workers |
| Une valeur atomique par réglage, publiée pour tous les mondes | aucune copie par monde | une valeur peut changer au milieu d'un pas (deux systèmes d'un même pas verraient deux valeurs) ; pas de numéro de pas pour le rejeu ; ni textes ni ensembles cohérents |
| Mettre à jour les copies au point de service (proposition de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | le conducteur tient déjà le monde | une version déposée pendant un lot de plusieurs pas attendrait la fin du lot ; l'étape 1c de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` tient aussi le monde en exclusif et donne un numéro de pas exact par piste |
| Un réglage distinct par piste (`frame.sim.rate_hz@apercu` comme nom déclaré) | simple à lire | les pistes naissent et meurent en marche ; un nom par piste ferait varier le catalogue des réglages ; retenu comme adresse d'une entrée de session et d'une lecture, pas comme réglage |
| Laisser un système envoyer `setting.set` | le code de jeu change ses options lui-même | la valeur ne pourrait pas s'appliquer « au pas suivant » de façon déterministe (elle passe par l'écrivain unique) ; ce qui change pendant la partie est une donnée du monde |
| Un défaut numérique mesuré sur la machine de mesure, avec une note | simple ; le chiffre est vrai ici | DEC-105 : le chiffre devient le défaut de toutes les machines sans que personne l'ait décidé ; ici un défaut fixe exige `machine = none`, et le reste est une règle |
| Reconnaître les appareils par le nom de leur puce | précis pour les machines connues | une puce sortie après le jeu ne correspond à rien ; les conditions par capacité sont préférées, et un projet qui ne reconnaît que des noms est signalé |
| Lire les fichiers par `serde` (dérivation sur les types de réglages) | bibliothèques mûres | une seconde description des noms et des bornes à côté de la réflexion ; pas de position par valeur sans `serde_spanned` partout ; ici un seul lecteur, piloté par la réflexion (§3.11) |

## 12. Plan de tests et de mesures
[12-01-12-plan-de-tests-et-de-mesures.md](172-reglages-plan-de-tests-et-de-mesures.md)
### Tests et bancs de la seconde passe
[12-01-12-plan-de-tests-et-de-mesures.md](172-reglages-plan-de-tests-et-de-mesures.md)
### Résultats de `prep-reglages-formats`, et les décisions qu'ils donnent
[12-01-12-plan-de-tests-et-de-mesures.md](172-reglages-plan-de-tests-et-de-mesures.md)
### Tests de la troisième passe
[12-01-12-plan-de-tests-et-de-mesures.md](172-reglages-plan-de-tests-et-de-mesures.md)
### Question ouverte de la fiche de banc : réponse (seconde passe)
[12-01-12-plan-de-tests-et-de-mesures.md](172-reglages-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Préparation de la validation (DEC-223, 2026-11-19)
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Passe de cohérence (2026-11-19) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, où, et ce qui le tient
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Écarts
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Risques
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Réponses aux « Attendu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` » des autres designs
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Attendu de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Attendu de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Attendu de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Attendu de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Attendu de `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Attendu de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Ce que ce design laisse à `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3)
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Points ouverts, à traiter par amendement après la porte
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Questions pour le mainteneur
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
### Ce qui n'a pas pu être vérifié
[13-01-p1-13-ecarts-risques-questions-ouvertes.md](173-reglages-ecarts-risques-questions-ouvertes.md)
## 14. Découpage en lots
[14-01-14-decoupage-en-lots.md](175-reglages-decoupage-en-lots.md)
## 15. Amendements

Les amendements sont rangés un par fichier (texte intact), un amendement long en suites ; l'index dit en une ligne ce que porte chaque fichier :

| Fichier | Amendements | Lignes |
|---|---|---|
| amendements/README.md | 2-40, 42-51, 52-70 | 83 |

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).
