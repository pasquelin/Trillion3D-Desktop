# jeu livré — 2. Exigences, réponses, existant, propriété, demandes, brevets
Index : [jeu livré](025-jeu-livre-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Les exigences de la spec (`001-etude-reference.md` §14)

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` une commande produit l'application d'une cible, rend sa progression, s'annule ; étapes rejouables ; rien refait sans changement | spec §14 | `project.bundle.run` : un travail de `t3dd_command` (`job.*`), événements `project.bundle.progress`, `job.cancel` ; argument `steps` pour rejouer une étape ; empreinte d'entrée par étape (partie 027, §3.4 à §3.6) |
| `EX-2` la configuration de livraison est celle lancée par défaut pour tester un paquet | spec §14 | **remplacée par DEC-300 point 1** (le mainteneur) : le build essayé par défaut reste celui du développement ; la livraison se demande. Ce design donne en plus le niveau `test`, qui produit en secondes le binaire **livré**, signé en local, pour l'essayer (partie 027, §3.6) |
| `EX-3` exécutable sans nom de symbole, sans chemin de la machine de build, sans message de diagnostic ; symboles gardés ; un test le prouve | spec §14 | partie 029, §3.32 à §3.36 ; essais `shipped_binary_has_no_build_paths`, `shipped_binary_has_no_engine_symbol` ; `bench/binaire-sans-trace` |
| `EX-4` protection sans clé lisible ; signature active sans réglage | spec §14 | tables signées par 018 (§3.36), clé publique seule dans le jeu ; chiffrement facultatif, clé arrivée à l'activation (DEC-300 point 2 ; demande D-4 à 017, §2.6) |
| `EX-5` le jeu n'expose que les commandes que l'auteur laisse ouvertes ; ligne de commande et fichier du joueur n'ouvrent rien de plus | spec §14 | liste `project.bundle.player_commands` (DEC-300 point 3) ; réglages `writer = player` seulement (`reglages.md` §3.8) ; console absente par défaut (DEC-144) ; partie 030, §3.41 et §3.42 |
| `EX-6` aucun fichier publié sans classement ; règle par défaut « non » | spec §14 | **remplacée par DEC-300 point 8** : un fichier de configuration non classé est publié **avec avertissement** ; l'avertissement nomme le fichier, sa taille et la commande qui le classe (partie 027, §3.5, étape `stage`) |
| `EX-7` données du joueur dans le dossier de la plateforme, sous un nom choisi par l'auteur ; jamais dans l'application | spec §14 | partie 030, §3.40 ; `t3dd_user_folders` (existe) ; réglage `project.bundle.identity.data_folder` |
| `EX-8` signature, droits, fiche d'identité, runtime durci, notarisation dans la même commande, valeurs réglables, aucun outil lancé à la main | spec §14 | partie 029, §3.25 à §3.31 ; DEC-300 point 5, DEC-343 |
| `EX-9` démarrage sans compilation de pipeline ; temps jusqu'à la première image dit | spec §14 | partie 030, §3.37 à §3.39 ; repères demandés à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (D-1) ; C-3 |
| `EX-10` table des langues déclarée à la plateforme ; seules les langues retenues livrées | spec §14 | partie 030, §3.45 ; demande D4 de `presentation.md` (17.14) tenue ; cultures cuites par `cook.release.cultures` (018) |
| `EX-11` priorité explicite des correctifs, jamais portée par un nom de fichier | spec §14 | champ `priority` du manifeste (demande D-6 à 018) ; montage par `MountSpec::priority` de 017 ; partie 028, §3.16 |
| `EX-12` rapport local lisible avec les symboles gardés, même sans client et en version « sous licence » | spec §14 | partie 030 ; `project.crash.read` ; essai `crash_report_reads_with_kept_symbols` |
| `EX-13` droits Mac selon les besoins réels ; deux profils nommés | spec §14 | trois profils : `direct` (défaut), `direct_steam`, `store` (DEC-343) ; droits déclarés par module (partie 029, §3.27) |
| `EX-14` fenêtre à la résolution native par défaut | spec §14 | fiche d'identité `NSHighResolutionCapable` (comme l'éditeur aujourd'hui) ; la fenêtre suit `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` ; essai `info_plist_declares_high_resolution` |
| `EX-15` montage hors du chemin d'un montage archive par archive ; coût indépendant des parties non utilisées | spec §14 | montage paresseux et parallèle (partie 028, §3.14) ; demandes D-5 à 018 et D-3 à 017 |
| `EX-16` sauvegarde écrite à côté puis échangée | spec §14 | renvoi : écriture durable de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13, module de sauvegarde de `mecaniques-de-jeu.md` (T-JEU-26) ; ce design fixe le dossier (partie 030, §3.44) |
| `EX-17` aucune option écrite dans le paquet sans lecteur | spec §14 | aucun fichier d'options n'est écrit ; essai `bundle_writes_no_unread_launch_file` (partie 030, §3.41) |

### 2.2 Les exigences du brief (`000-presentation-du-chantier/001-chantier-code-de-jeu.md`, « Ce que `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` doit établir »)

| Exigence du brief | Prise en compte |
|-------------------|-----------------|
| étapes du build, ce que chacune produit, ce qui est réutilisé | partie 027, §3.5 (table des étapes) et §3.6 (empreintes) |
| profils : développement, livraison, profilage | partie 027, §3.8 : `dev` (développement), `game-release` (livraison, existe), `profiling` (existe, `Cargo.toml` racine, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` partie 003 ligne des profils : `release` plus symboles) et `game-profiling` (neuf : hérite de `profiling`, ne change que la stratégie de panique, `unwind`, DEC-204) |
| niveau de processeur et sélection au lancement (T-BUILD-2, DEC-096) | partie 027, §3.9 |
| réglages laissés au joueur, réservés à l'auteur | partie 030, §3.42 (droits `writer` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) |
| commandes exposées, fermeture de l'accès | partie 030, §3.41 (sorties de DEC-113, liste de l'auteur, console de DEC-144) |
| démarrage sans compilation de pipeline (C-3) | partie 030, §3.37 |
| langues d'un jeu livré (`presentation.md` 17.14 D4) | partie 030, §3.45 ; partie 029, §3.30 (la fonction qui écrit la fiche d'identité passe de l'éditeur à `t3dd_bundle`) |
| chemins de sources du build livré (DEC-095) | partie 029, §3.33 |
| taille avec et sans chaque module (`bench/build-application`) | partie 031, §12 |
| « Dans l'éditeur » : la commande qui produit l'application et sa progression | partie 031, « Dans l'éditeur » |

### 2.3 Les questions

| Question | Réponse | Où |
|----------|---------|----|
| `Q-1` un ou deux formats | tranchée : un seul (DEC-300 point 6) ; le format est celui de 018 | partie 028, §3.13 |
| `Q-2` qui garde les symboles | tranchée : l'auteur, un dossier par version (DEC-300 point 7) ; ici : magasin `symbols/<version>-<build_id>/`, format de Breakpad plus natif | partie 029, §3.34 |
| `Q-3` protection sans clé lisible | tranchée (DEC-300 point 2) ; ici : signature des tables par défaut (018), chiffrement par clé arrivée à l'activation (D-4) | partie 029, §3.36 |
| `Q-4` ouvrir une commande au joueur | tranchée sur le principe (DEC-300 point 3, DEC-144) ; ici : liste `project.bundle.player_commands`, vérifiée au gel du registre | partie 030, §3.41 |
| `Q-5` notarisation dans la commande | tranchée : oui (DEC-300 point 5) | partie 029, §3.26 |
| `Q-6` niveau de compression livré, qui décide quand le démarrage prime | DEC-343 : zstd 19 en production, codeur épinglé, assets du premier affichage bruts ou en LZ4 ; **déjà le défaut de 018** (`cook.pack.zstd_level` 19 en `final`) ; la classe « démarrage » est **demandée** à 018 (D-7) : décidée par la trace d'avant la première image, jamais par l'auteur asset par asset | partie 028, §3.15 |
| `Q-7` index unique ou par partie | DEC-343 : petit index racine, index par partie ; ici : racine = manifeste du jeu et registre embarqué de 018, qui reçoit le rang du conteneur (D-5) ; index de partie = table du conteneur de 018, lue au premier besoin | partie 028, §3.13, §3.14 |
| `Q-8` tester une distribution sans la signer ni l'archiver à chaque essai | DEC-343 : un binaire, trois niveaux (`test`, `check` pour « contrôle », `production`) ; contrôle local de la notarisation | partie 027, §3.7 ; partie 029, §3.26 |
| `Q-9` fichiers libres dans le jeu livré | tranchée : non (DEC-300 point 6), mods par WebAssembly (DEC-203) ; reste au design : où chercher les mods → dossier `mods/` du dossier des données du jeu | partie 030, §3.43 |
| `Q-10` envoi du rapport, par qui, avec quel accord | DEC-343 : rapport local toujours ; envoi après accord seulement, par plantage ou « toujours » révocable ; aucune adresse par défaut | partie 030, §3.52 à §3.54 |
| `Q-11` profil Mac par défaut | DEC-343 : « direct » ; « direct + Steam » et « magasin » nommés | partie 029, §3.27 |
| `Q-12` portée du fichier de réglages du joueur | DEC-343 : liste blanche ; **elle existe** : `writer = player` de `reglages.md` §3.8 ; aucun drapeau neuf | partie 030, §3.42 |
| `Q-13` correctifs sur notre canal | DEC-344 : parties immuables lues par recouvrement, index séparé, racine signée, fusion rare ; `zstd --patch-from` pour l'exécutable seul ; fichiers ordinaires aux boutiques | partie 028, §3.16 à §3.24 |
| `Q-14` brevets à lire avant ce design | sept brevets de livraison de 023 §6 et trois de 024 §5 ajoutés à la liste du conseil (DEC-214) ; DEC-344 tranche la voie : aucune voie des brevets relevés | §2.7 ci-dessous |
| `Q-15` titulaire de la signature Windows | DEC-343 : **un réglage du projet**, deux voies prises en charge (Azure Artifact Signing, certificat classique), aucun défaut imposé | partie 029, §3.28 |
| `Q-16` mods WebAssembly et mémoire exécutable sur Mac | DEC-343 : interprétés par défaut ; aucun droit de compilation à la volée ; compilation en option mesurée | partie 030, §3.43 ; demande D-9 à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` |
| `Q-17` plantages sur Windows ARM64 et Linux ARM64 | DEC-343 : couverts maintenant ; `minidump-writer` ; API du système en crate-frontière pour Windows ARM64 | partie 030, §3.55 |
| `Q-18` outil de signature et de notarisation Mac | DEC-343 : outils d'Apple, enveloppés par notre commande | partie 029, §3.26 |
| `Q-19` données Mac hors de l'application | DEC-343 : oui dans le profil « direct » | partie 027, §3.10 ; partie 029, §3.27 |

### 2.4 Les décisions appliquées à la lettre

| Décision | Ce qu'elle impose | Où ce design l'applique |
|----------|-------------------|-------------------------|
| DEC-067 | code livré illisible : symboles retirés | partie 029, §3.32, §3.33 |
| DEC-095, DEC-096 (reçus de P0) | chemins des sources remplacés ; niveau de processeur choisi au lancement | partie 029, §3.33 ; partie 027, §3.9 |
| DEC-101 | chaque fonction est un module au choix | `crash` (pris par défaut, marque `all`), `update` (non pris par défaut) ; partie 027, §3.3 |
| DEC-113, DEC-224 | deux sorties `test` et `production`, choisies à chaque préparation, sans défaut ; module gardé ou retiré par sa marque | argument `output` de `project.bundle.run` sans défaut ; partie 027, §3.7 |
| DEC-144 | console absente par défaut, protégée par un droit si l'auteur l'active | partie 030, §3.41 |
| DEC-148 | toutes plateformes à égalité | table des chemins, partie 027, §3.11 |
| DEC-203 | jeu livré statique ; mods par WebAssembly | partie 030, §3.43 |
| DEC-204 | panique attrapée par système dans le jeu livré | profil `game-release` ; le rapport de plantage note les paniques attrapées (partie 030, §3.50) |
| DEC-300 | huit choix : développement par défaut ; signature sans clé lisible ; commandes par liste ; sauvegarde jamais détruite ; notarisation dans la production ; un format ; symboles par version ; fichier non classé publié avec avertissement | §2.1 ci-dessus, point par point |
| DEC-332 | jamais une technique brevetée ; une autre voie | §2.7 |
| DEC-336 | HTTPS par `rustls` sans C ; aucun mappage mémoire | l'envoi des rapports et la mise à jour prennent le transport de 017 (D-2) |
| DEC-343 | toutes les recommandations prouvées du jeu livré ; signature Windows en réglage, deux voies ; mods interprétés sur Mac ; plantages couverts sur ARM ; outils d'Apple enveloppés ; données hors de l'application sur Mac | §2.3 ci-dessus |
| DEC-344 | correctifs par recouvrement, index séparé, racine signée, fusion rare ; `--patch-from` pour l'exécutable ; aucune voie de Valve, Sony, Microsoft relevée | partie 028 |

## Ce qui existe déjà et que ce design réutilise

Recherche faite le 2026-12-18 : `grep` dans `crates/`, `xtask/`, `tools/` et dans les designs cités, pour
chaque nom neuf de ce design (`bundle`, `crash`, `update`, `symbol`, `notary`, `signing`, `patch`,
`release`, `player_commands`, `data_folder`, `boot`, `minidump`). Les seuls résultats sont ceux de la table
ci-dessous.

| Ce qui existe | Où | Ce que ce design en fait |
|---------------|----|--------------------------|
| crate `t3dd_bundle`, vide (5 lignes), couche 5, P7, « Builds, bundles and signs a native game application » | `crates/t3dd_bundle`, `tools/crates.tsv` | **la** crate de la commande de production ; aucune autre crate d'outil neuve |
| profils `release` (outils) et `game-release` (jeu livré, `panic = "unwind"`, `strip = "symbols"`) | `Cargo.toml` racine, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | le jeu livré se compile au profil `game-release` ; un profil `game-profiling` s'y ajoute (ligne partagée du manifeste racine, partie 031) |
| marque de construction `t3dd.build_mark.v1` (sortie, options, modules, cible) et `project.module.check_presence` | `crates/t3dd_project/src/build_mark.rs`, `core.md` §3.6 | lue par l'étape `verify` pour prouver la sortie et les modules ; jamais doublée |
| `t3dd_base::ShippedOutput` (`Development`, `Test`, `Production`) | `crates/t3dd_base/src/module.rs` | le type de l'argument `output` ; aucun type neuf |
| options du jeu `t3dd-development` et `t3dd-test`, marques `only_in` (`all`, `test`, `development`) | `core.md` §3.2, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.3 | la commande allume l'option de la sortie demandée, rien d'autre |
| `dev.shipped_build.check` (aucune aide d'essai dans un build livré ; refus de la clé de développement) | `xtask/src/shipped_build.rs`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, décisions 046 et 049 de son dossier | l'étape `verify` rejoue la même règle sur le binaire du jeu (appel de la même fonction, aucune copie) ; précision D-10, lot `jeu-livre-socle-commande` |
| dossiers de la personne (`config`, `data`, `cache`, `runtime`), lus une fois, jamais devinés | `crates/t3dd_user_folders` (660 lignes) | base du dossier des données du joueur, des rapports de plantage et du cache d'installation |
| droits des réglages (`writer = player` ou `author`), fichier du joueur en JSON, table cuite des sources de l'auteur, `--set` borné aux réglages du joueur dans un jeu livré, option `author-files` éteinte par la préparation d'un jeu livré | `reglages.md` §3.8, §3.11 | la liste blanche de Q-12 ; la commande éteint `author-files` aux deux sorties (comme `reglages.md` §3.11 le demande à ce design) |
| lecture des arguments de lancement : tout argument inconnu refusé et nommé | `crates/t3dd_engine/src/boot/arguments.rs` | reprise ; deux refus de plus en sortie « production » demandés à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (D-1) |
| travaux de fond, progression, annulation (`job.*`) | `commandes.md` §3.4 | la commande de production est un travail ; aucun suivi à nous |
| transport d'un processus enfant (arbre arrêté entier, lignes lues au fil) | `crates/t3dd_process_transport` | tous les outils externes de la commande |
| écriture de la fiche d'identité de l'éditeur (`Info.plist` dans le paquet, et section `__info_plist` liée au binaire) | `crates/t3dd_editor/src/bundle.rs`, `crates/t3dd_editor/build.rs` | la fonction passe dans `t3dd_bundle::apple::facts` (une seule écriture), l'éditeur la prend de là (D4 de `presentation.md` 17.14) ; lot `jeu-livre-fiche-apple`, lignes partagées de l'éditeur |
| conteneur `.t3c`, table, recherche bornée, étendues, signature Ed25519 des tables, chiffrement par étendue, manifeste `game.t3dm`, paquet de démarrage, registre embarqué | 018, partie 013 (§3.29 à §3.38) | le seul format livré ; ni redéfini ni enveloppé ; quatre champs demandés (D-5 à D-8) |
| cuisson de livraison `cook.release`, `cook.release.control`, `cook.release.seal`, `cook.release.report` ; réglages `cook.release.*` et `cook.pack.*` (dont zstd 19) | 018, parties 012 et 015 | l'étape `cook` de la commande appelle ces trois commandes, dans cet ordre ; aucune cuisson à nous |
| montage `io.mount` avec priorité, vérification des tables par la clé du projet (`io.trust.project_key`), source téléchargée, cache d'installation, installation d'avance, HTTPS par `rustls` sans C | 017, parties 010, 013, 014 | lecture des parties de correctif (priorité), mise à jour sur notre canal (installation d'avance), transport de l'envoi des rapports |
| crate-frontière `t3dd_zstd_c_bridge` (décompression ; `compress_to` sous l'option `encode`) | 017, §10 | le correctif de l'exécutable ; une fonction de plus demandée (D-11) |
| l'écriture d'un fichier par une commande : fichiers temporaires verrouillés et synchronisés, copies gardées, relevé de reprise, dossiers synchronisés, renommages | `crates/t3dd_command/src/persist.rs` (`StorageBackend`, `NativeFiles`, `StorageCalls::write`, `StorageCalls::rename`) | l'échange du manifeste actif (partie 028, §3.21), `steps.json` (partie 027), les rapports de plantage (partie 030) ; appelé, jamais recopié |
| hôte des mods (`t3dd_wasm_host`, vide), `wasmtime` 50 au manifeste | `tools/crates.tsv`, `Cargo.toml` | rien ici ; D-9 à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` |
| module `link`, catalogue avec ou sans textes, `session.info` qui dit la sortie | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/003-commandes-architecture.md` §3.2.3 | sortie `test` : `link` présent et éteint ; `production` : absent |

## Qui possède quoi

| Chose | Possédée par | Ce design |
|-------|--------------|-----------|
| commande de production, son plan, ses étapes, ses événements | ce design (`t3dd_bundle`) | écrit |
| assemblage `.app`, `.exe` et ressources, dossier Linux, APK et AAB, IPA | ce design (`t3dd_bundle::{apple,windows,linux,android,ios}`) | écrit |
| fiche d'identité Apple et droits | ce design (`t3dd_bundle::apple`) | écrit ; reçu de l'éditeur |
| signature, notarisation, agrafage, contrôle local | ce design (enveloppes des outils des plateformes) | écrit |
| symboles séparés, magasin de symboles, lecture d'un rapport | ce design (`t3dd_bundle::symbols`) | écrit |
| fabrication des parties de correctif et de la fusion | ce design (`t3dd_bundle::patch`), par l'écrivain de conteneurs de 018 | écrit ; demande D-8 |
| format des conteneurs, de la table, du manifeste, du registre embarqué | 018 | demandes D-5 à D-8 |
| cuisson de livraison, compression, signature et chiffrement des tables | 018 | appelé |
| montage, priorité de lecture, vérification, déchiffrement, téléchargement, cache d'installation | 017 | appelé ; demandes D-2 à D-4 |
| ordre de démarrage, lecture des arguments, marque de construction | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | précisions D-1 et D-16, lots `jeu-livre-precision-demarrage` et `jeu-livre-precision-main` |
| droits des réglages, fichier du joueur | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | appelé |
| sorties, module `link`, grammaire des commandes, travaux | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | appelé |
| profils de Cargo du manifeste racine, `dev.shipped_build.check` | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` | une ligne partagée (profil `game-profiling`) ; précision D-10, lot `jeu-livre-socle-commande` |
| gestionnaire de plantage, veilleur, rapport, accord, envoi | ce design (`t3dd_crash`, `t3dd_crash_bridge`) | écrit |
| client de mise à jour de notre canal | ce design (`t3dd_update`) | écrit |
| hôte des mods | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | demande D-9 |
| écriture d'une sauvegarde | `mecaniques-de-jeu.md` sur `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13 | renvoi |
| cache de pipelines | `013-shaders-et-pipelines` | renvoi |
| export web | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` (P8) | renvoi |

## Demandes aux autres designs

Deux sortes : les **demandes aux designs brouillons** (017, 018, `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`), écrites et accordées
par leurs propriétaires ; les **précisions aux designs validés de P1** (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`,
`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`), écrites par un lot nommé de ce design dans le texte du design visé, sans retirer de
promesse (DEC-264, DEC-322), et relues par la conformité.

### Demandes accordées par les designs brouillons

| N° | À qui | Ce qui est accordé (texte du propriétaire) | Où | Lot de ce design qui l'emploie |
|----|-------|---------------------------------------------|----|--------------------------------|
| D-2 | 017 | `t3dd_io::net::https_client(&NetSettings) -> HttpsClient`, sous l'option `io-https` (dont `io-download` dépend) : même `rustls`, mêmes racines | 017, partie 014 §4.1 ; §13.3.2 de sa partie 015 ; lot `io-telechargement` | `jeu-livre-plantage-envoi`, `jeu-livre-mise-a-jour` |
| D-3 | 017 | montage paresseux et parallèle ; réglage `io.mount.max_parallel` (défaut 4) ; une demande attend son montage sans bloquer (état `Queued`) | 017, partie 010 §3.15 ; lot `io-socle` | `jeu-livre-demarrage` (essai `boot_mounts_only_used_containers` tenu par 017) |
| D-4 | 017 | `io.key.add {key_id, key}` (jamais journalisée ni relevée) ; montage en attente `waiting_key` lu par `io.status` | 017, partie 010 §3.15, partie 014 §9 ; lot `io-socle` | aucun (le jeu l'appelle) |
| D-5 | 018 (écrit), 017 (lu) | les 2 octets de bourrage de l'entrée du registre embarqué deviennent `container` (`u16`, rang dans la liste du manifeste) | 018, partie 013 §3.37 ; lots `registre-cuisson-format`, `registre-cuisson-livraison` | `jeu-livre-demarrage` |
| D-6 | 018 (écrit), 017 (lit `priority` et `role`) | `release_version`, `expires_unix_s`, `priority`, `role` par conteneur, section `app_files` ; `ManifestWriter` public (option `write`) ; réglage `cook.release.priorities` ; refus d'une version qui ne croît pas ; `release_version` et `expires_unix_s` ne servent qu'ici (refus d'un retour en arrière, partie 028 §3.19) | 018, partie 013 §3.37 ; 017, §13.3.2 | `jeu-livre-correctifs-outil`, `jeu-livre-mise-a-jour` |
| D-7 | 018 | classe d'étendue « démarrage » : drapeau `boot_class`, `cook.pack.boot_codec` (`lz4` par défaut, `none`), `cook.pack.boot_class_max_bytes`, classe forcée par asset, jamais un niveau ; rien à faire chez 017 | 018, partie 013 §3.34, partie 015 | aucun (018 l'écrit) |
| D-8 | 018 et 017 (DEC-360) | conteneur `patch` (bit 5 de `flags`) seul à pouvoir avoir `file_count > 1` ; section `bases` (nom et `content_root`) ; étendue réutilisée : drapeau `by_identity`, `file` = rang de sa base, `offset` = 0, `digest` ; 017 vérifie le `content_root` et trouve l'étendue par son empreinte dans la table de la base installée ; écrivain `ContainerWriter::new_patch(bases: &[PatchBaseSpec])` et `add_reused_extent(base, digest)` publics | 018, partie 013 §3.32, §3.36.1 ; 017, partie 010 §3.15 et F-3 ; lots `registre-cuisson-format`, `io-socle` | `jeu-livre-correctifs-outil` |
| D-9 | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | tenue (sa demande D-6 en réponse) : Pulley par défaut sous Apple, iOS et consoles ; `mods.execution` ; cache en `<cache>/<data_folder>/mods/` ; composants WIT, carburant, aucun état propre (DEC-353) ; `native` éteint par défaut (DEC-350) | `029-…/007-…`, demandes, D-6 ; lot `code-de-jeu-mods-hote` | `jeu-livre-signature-apple` (assemblage du droit) |
| D-11 | 017 | `decompress_with_prefix(dst, src, prefix, window_log_max)` et, sous `encode`, `compress_with_prefix(…)` dans `t3dd_zstd_c_bridge`, option `prefix`, **livrée avec le module `update` indépendamment du banc des décodeurs** ; aucun `unsafe` chez nous | 017, §13.3.2 ; lot `io-zstd-c`, essai `prefix_round_trips` | `jeu-livre-binaire-correctif` |
| D-14 | 017 | `MountLocation::PathAt { path, base_offset }` | 017, partie 014 §4.1, partie 010 §3.15 ; lot `io-socle` | `jeu-livre-mobiles` |

### Demandes neuves (à accorder par leurs propriétaires)

| N° | À qui | Ce qui est demandé | Pourquoi | Lot de ce design qui l'emploie |
|----|-------|--------------------|----------|--------------------------------|
| D-17 | 018 | rôle de conteneur `addon` (dans `role`, D-6) : identifiant du contenu additionnel, identifiant de boutique par canal ; table signée comme toute table ; réemploi d'étendues de la base par identité, comme une partie `patch` (D-8) | contenu additionnel (partie 028, §3.22.1) | `jeu-livre-contenu-additionnel` |
| D-18 | 017 | montage **à chaud** d'un conteneur `addon` au point de service, sans relance ; démontage au retrait du droit ; événement à chaque montage | ouvrir un achat tout de suite (règle XR-123 de Xbox) | `jeu-livre-contenu-additionnel` |
| D-19 | 017 | état de montage `pending_install` : conteneur connu du manifeste, que la plateforme installe encore ; une lecture attend en classe basse sans bloquer l'image ; montage à l'arrivée ; octets restants lus par `io.status` | paquets d'assets mobiles et morceaux des consoles (partie 028, §3.22.2, §3.22.3) | `jeu-livre-paquets-plateforme` |

Aucune demande refusée. D-12 est retirée (l'écriture passe par `t3dd_command::persist`, existant). D-13
n'était pas une demande : toutes les commandes prennent des verbes de la liste fermée de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`
§9.3 ; les domaines `crash` et `update` sont ceux de modules de même nom.

### Demandes reçues

| De | Demande | Réponse | Où |
|----|---------|---------|----|
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (`029-…/007-…`, D-3) | `t3dd_crash::report_hang(&HangContext)` : minidump de tous les fils sans arrêter le jeu, avec système, pas, dernières commandes ; rend quand le fichier est écrit | **accordée** ; les fils sont suspendus pendant l'écriture seulement (lecture d'un autre processus) ; durée publiée par `bench/plantage-minidump` | partie 030, §3.50.1 ; partie 031, §4.2 ; lot `jeu-livre-plantage` |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (D-6) | réponse à notre D-9 | tenue | ci-dessus |
| `028-reseau` (`011-…`, demandes) | une cible de livraison pour l'hôte `Server` (Linux x86-64 et arm64 d'abord), avec le contrôle du graphe des crates serveur de P1, sans commande neuve | **accordée** : cible `server` de `project.bundle.run` ; étape `verify` qui rejoue le contrôle de `core.md` §3.6 ; aucune fenêtre ; envoi des plantages par `crash.send.server_auto` | partie 027, §3.10 ; partie 030, §3.53 ; lot `jeu-livre-linux` |

### Précisions aux designs validés de P1, portées par un lot nommé

Chaque lot écrit le texte ci-dessous **à la place indiquée du design visé**, sur sa branche, puis le code
dans la crate du design visé, dont le propriétaire reste ce design ; aucune promesse n'est retirée
(DEC-264) ; la conformité relit le texte avec le code.

| N° | Design visé, place | Lot qui la porte | Fichiers de code touchés (lignes partagées) |
|----|--------------------|------------------|---------------------------------------------|
| D-1 a | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, fin de §3.7 (`001-socle-du-moteur-et-reglages/006-…`) | `jeu-livre-precision-demarrage` | `crates/t3dd_engine/src/boot/mod.rs` (le tableau des repères, une écriture par étape), `crates/t3dd_engine/src/events.rs` (le sujet `engine.boot.finished`), le champ `boot_phases_ns` d'`engine.info` |
| D-1 b | `core.md`, §3.7, lecture des arguments | `jeu-livre-precision-demarrage` | `crates/t3dd_engine/src/boot/arguments.rs` (deux drapeaux refusés quand la sortie est `production`) |
| D-1 c, D-16 | `core.md`, §3.6 (le `main` généré) | `jeu-livre-precision-main` | `crates/t3dd_project/src/generate.rs` (deux appels dans le `main` généré) ; fichier neuf `crates/t3dd_engine/src/boot/cpu_relaunch.rs` (la relance), sa ligne `mod` |
| D-10 | `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, partie 002 (règle de `dev.shipped_build.check`, décision 046 de son dossier) | `jeu-livre-socle-commande` | `xtask/src/shipped_build.rs` déplacé en fonction publique d'une crate d'outillage lue par `t3dd_bundle` (`crates/t3dd_project/src/shipped_rules.rs`, neuf), `xtask` l'appelle |
| D-15 | `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, registre des codes (§9) | `jeu-livre-socle-commande` | `crates/t3dd_command/src/codes.rs` (une ligne) et la porte des commandes (refus d'une commande hors liste appelée par du texte dans un jeu livré) |

**Texte des précisions** (à recopier tel quel par le lot) :

> **D-1 a (précision, jeu livré `023-…`).** La façade garde l'instant `MonotonicClock` de la fin de chacune
> des huit étapes de ce §3.7, celui de la fin du montage du conteneur de démarrage et celui de la première
> présentation, dans un tableau fixe de nombres, dans toute sortie ; elle les publie par l'événement
> `engine.boot.finished {phases_ns}` et par le champ `boot_phases_ns` d'`engine.info`. Aucune chaîne,
> aucune allocation après le démarrage. Essai `boot_phases_are_published_in_production`.
>
> **D-1 b (précision).** Dans une sortie « production », `--fact` et `--grant` sont des arguments inconnus,
> refusés et nommés comme les autres. Les sorties « test » et de développement ne changent pas.
>
> **D-1 c et D-16 (précision).** Le `main` généré d'un jeu appelle, dans cet ordre et avant la façade :
> la relance au niveau de processeur (`t3dd_engine::boot::relaunch_for_cpu_level`, présente seulement si le
> jeu livre plusieurs niveaux x86-64 ; partie 027 §3.9 de `023-…`) ; puis `t3dd_crash::enter_monitor_if_asked`
> si le module `crash` est pris. La relance pose `T3DD_CPU_LEVEL` et ne relance jamais deux fois (essai
> `relaunch_never_loops`).
>
> **D-10 (précision).** La règle de `dev.shipped_build.check` vit dans une fonction publique d'outillage,
> appelée par la commande du dépôt et par l'étape `verify` de la commande de production d'un jeu ; une seule
> écriture.
>
> **D-15 (précision).** Le code `command.not_open_to_player` : dans un jeu livré, une commande appelée par
> du texte (console, fichier de commandes, mod) et absente de la liste `project.bundle.player_commands` est
> refusée par la porte unique. Les appels du code du jeu ne changent pas.

## 2.7 Brevets

**Règle** (DEC-332, DEC-344) : aucune technique brevetée ; une autre voie, nommée. **Limite** : la
revendication 1 seule a été lue par la recherche (023 §6, 024 §5) ; ce n'est pas un avis juridique ; le
conseil (DEC-214) confirme. La liste du conseil reçoit ces onze entrées (Q-14) : les dix de la table de livraison et le brevet rANS de la dernière ligne.

| Brevet (titulaire, octroi) | Ce que couvre la revendication 1 | Notre voie, et pourquoi elle est autre |
|-----------------------------|----------------------------------|-----------------------------------------|
| US 11,709,810 B1 (Valve, 2023-07-25) | le client reçoit un morceau neuf sans le morceau commun, reçoit des décalages, **recompose** la version 2 du fichier | aucun décalage reçu pour l'ancien contenu ; aucun fichier recomposé : une étendue réutilisée est renvoyée par son empreinte et lue, au moment de la lecture, à la place que donne la table **installée** de la base (D-8) ; analyse élément par élément : partie 028, §3.16.2 |
| US 11,157,472 B1 (Valve, 2021-10-26) | un serveur génère un manifeste de décalages d'octets : portion de la version 1 contenue dans la version 2 et portion de la version 2 absente de la version 1 | ni serveur qui calcule, ni décalage d'une version ancienne : la table de la partie nomme une étendue réutilisée par son empreinte et l'identité de son conteneur ; les seuls décalages écrits sont ceux des étendues neuves dans la partie neuve ; aucune « version 2 » d'un même fichier n'existe ; analyse élément par élément : partie 028, §3.16.2 ; repli V2 par `project.patch.extent_reuse = off` |
| US 11,886,391 B2, US 12,443,570 B2 (Valve) | repérer dans une version des valeurs qui sont des décalages vers le même fichier, délimiter des portions autour | aucun repérage de pointeurs : l'index est séparé des données et écrit par la cuisson |
| US 11,070,618 B2 (Valve) | dictionnaires générés pour des portions de deux versions, différence comparée à un seuil | les dictionnaires de 018 sont entraînés par sorte sur un échantillon, jamais entre deux versions ; `--patch-from` prend l'ancien exécutable entier comme préfixe, sans seuil ni dictionnaire par portion |
| US 12,003,580 (Valve, 2024-06-04) | choix **par portion** entre « conversion » et « telle quelle » selon un seuil de similarité | le correctif de l'exécutable est un seul flux zstd sur le fichier entier ; aucune portion, aucun seuil ; les données ne sont jamais différenciées, seulement remplacées par étendue |
| US 11,307,841 B2, US 12,169,706 B2 (Sony) | concaténer, découper en morceaux de taille variable, compresser chaque morceau, découper en blocs fixes, chiffrer, envoyer | nos unités sont les étendues d'un asset écrites par la cuisson (018), pas des morceaux d'un flux concaténé ; aucun chiffrement par défaut ; un chiffrement facultatif est par étendue d'asset, sans découpage en blocs fixes |
| US 10,360,017 B1 (Microsoft) | un point de distribution reçoit un fichier de code et un fichier d'empreintes, compare au paquet précédent et **ajoute** au paquet précédent pour produire le paquet mis à jour | le serveur de notre canal est un hébergeur de fichiers statiques ; c'est l'outil de l'auteur, chez l'auteur, qui produit la partie de correctif et le manifeste ; le serveur ne compare ni n'assemble rien |
| US 2024/0082706 A1 (Activision, demande) | revendications non lues | rien de ce design ne s'en inspire ; **non vérifié** ; au conseil |
| US 11,234,023 B2 (Microsoft, rANS à deux phases) | décodeur rANS en deux phases | zstd code par FSE (tANS) et Huffman ; aucun décodeur rANS écrit ici |

**Ce qui reste au conseil** : familles, priorités et validité de ces brevets ; couverture hors des
États-Unis ; la demande d'Activision ; la lecture par le conseil du cache d'installation de 017 §3.40, que la
mise à jour emploie (le lot `jeu-livre-mise-a-jour` attend `io-telechargement`, qui attend cette lecture).

## 2.8 Les actions pilotables de la spec (§16), une par une

| Action ou état (spec §16) | Chez l'app de référence | Chez nous (règle n°3) |
|---------------------------|-------------------------|------------------------|
| produire l'application d'une cible | ligne de commande, bouton d'éditeur | `project.bundle.run` (terminal, MCP, UTCP, panneau) |
| choisir configuration, architecture, format, compression | réglages, ligne de commande | arguments `output`, `level` ; réglages `project.bundle.*` ; compression par `cook.pack.*` (018) |
| lire la progression | journal en texte | événements `project.bundle.progress`, `project.bundle.step_finished` ; `job.status` |
| annuler | interruption du processus | `job.cancel` : arbre des processus arrêté |
| lister les cibles et les appareils | ligne de commande | `project.bundle.target.list` |
| générer les symboles séparés | script, phase d'archive | étape `symbols` ; `project.symbol.list` |
| choisir identité, équipe, droits | fichier de configuration | réglages `project.bundle.macos.*`, `project.bundle.windows.signing.*` ; droits par module |
| archiver pour distribution | option de la commande | étape `archive` |
| notariser | **aucune** pour un jeu | étapes `notarize`, `staple` ; `project.notary.status`, `project.notary.read` |
| générer et tourner les clés | utilitaire | graines de 018 (`cook.release.key_seed`) ; clé de contenu par `io.key.add` (D-4) |
| lancer le jeu livré avec une ligne de commande | processus | options du §3.41 de la partie 030 |
| lister les archives montées | console de développement, absente en livraison | `io.status` de 017, dans toute sortie |
| monter ou démonter une archive | code, console | `io.mount`, `io.unmount` (017) |
| réagir à une erreur de signature | code de jeu, aucun traitement par défaut | refus du montage par 017 (`io.container_signature_invalid`), événement, paquet en échec nommé |
| lire où sont les données du joueur | code seulement | `crash.info`, `update.status` (champ `data_folder`) |
| dossier d'archives supplémentaire | ligne de commande hors livraison | aucun : un seul manifeste, contenu cherché par `project.bundle.content_locations` |
| interdire des arguments | build, inactif par défaut | tout argument inconnu refusé (existe) ; deux refus de plus en production (D-1 b) |
| envoi implicite d'un rapport | configuration | aucun envoi implicite ; `crash.report.approve`, `crash.report.reject`, `crash.send.always` |
| haute résolution d'un jeu Mac | deux endroits | déclarée d'office (§3.46 de la partie 030) |
| configuration binaire | réglage, éteint | table cuite des réglages, toujours (`reglages.md` §3.11) |
| hôtes du contenu à la demande | code ; ligne de commande hors livraison | `io.net.hosts` (017) ; `update.base_url` |

## 2.9 Les cas limites de la spec (§9)

| Cas | Réponse |
|-----|---------|
| `CL-1` jeu de développement ≠ jeu livré | DEC-300 point 1 garde le développement par défaut ; le niveau `test` donne le binaire livré en secondes |
| `CL-2` archives absentes | le jeu ne trouve aucun `game.t3dm` : fenêtre « contenu introuvable » qui dit où il a cherché, jamais un jeu vide |
| `CL-3` dossier de base d'un Mac | aucun fichier marqueur : le contenu est cherché par `content_locations` |
| `CL-4` chemins de recherche des bibliothèques | aucune bibliothèque dynamique du moteur ; rien à retirer |
| `CL-5` plusieurs architectures | aarch64 seul par défaut sous macOS (DEC-350) ; si l'auteur ajoute x86_64, `lipo` réunit deux exécutables compilés en parallèle ; poids publié (`bench/build-application`) |
| `CL-6` fichier de configuration nouveau | publié avec avertissement nommé (DEC-300 point 8) |
| `CL-7` fichier mal classé | la classification de `stage` est unique et listée au rapport |
| `CL-8` clé inconnue au montage | montage en attente nommé (`waiting_key`, D-4) |
| `CL-9` commandes en livraison | liste `project.bundle.player_commands`, vide par défaut |
| `CL-10` langues | cultures cuites contrôlées contre la table des langues (§3.45 de la partie 030) |
| `CL-11` clés qui changent | une graine de livraison neuve impose une fusion (tables neuves signées) ; la commande le dit (`project.patch.key_changed`) |
| `CL-12` sans Xcode | seuls les outils en ligne de commande d'Apple sont demandés |
| `CL-13` haute résolution | déclarée d'office |
| `CL-14` réseau sous bac à sable | droit réseau assemblé dès que `net` est pris (profil `store`) |
| `CL-15` réglages d'un joueur | seuls les réglages `writer = player` |
| `CL-16` fichier d'options orphelin | aucun fichier d'options écrit (EX-17) |
| `CL-17` sauvegarde coupée | écriture durable (renvoi, §3.44 de la partie 030) |

## 2.10 Les invariants de la spec (§8), tenus ou dépassés

| Invariant | Chez nous |
|-----------|-----------|
| `INV-1` la mise en place est la seule source du jeu livré | la liste `stage.json` est la seule source de `assemble` ; l'étape `verify` refuse un fichier absent de la liste |
| `INV-2` ordre fixe des étapes | graphe d'étapes à dépendances déclarées ; l'ordre n'est fixe que là où une étape lit la sortie d'une autre |
| `INV-3` le correctif l'emporte, le plus récent gagne | priorité explicite du manifeste, croissante (D-6) |
| `INV-4` livraison sans console, vérifications, journal ni profilage | sortie `production` : modules `test` absents ; le journal reste (socle) pour les rapports de plantage et les repères |
| `INV-5` configuration par listes | classification unique ; non classé publié avec avertissement (DEC-300 point 8) |
| `INV-6` archive chiffrée sans clé différée | montage en attente nommé (D-4) |
| `INV-7` chemins de développement absents en livraison | `dev.shipped_build.check` rejoué sur le jeu (D-10) ; `--fact`, `--grant` refusés en production (D-1 b) |
| `INV-8` aucun fichier libre lu quand des archives existent | aucun fichier libre dans un jeu livré, jamais (DEC-300 point 6) |

## 2.11 Ce que l'app de référence fait bien (spec §13), et comment nous passons la barre

| Ce qu'elle fait bien | Comment nous faisons mieux |
|----------------------|----------------------------|
| une commande, des étapes sautables | graphe d'étapes à empreintes : rien refait, étapes en parallèle, événements structurés |
| configurations tranchées à la compilation | sorties de DEC-113 par options du jeu ; preuve par la marque de construction et `dev.shipped_build.check` |
| priorités de lecture lisibles | priorité **écrite** dans le manifeste signé, jamais déduite d'un nom |
| archives partielles, montage différé par clé | montage paresseux de tout conteneur, pas seulement des chiffrés |
| signature de contenu, vérification paresseuse | signature **active par défaut** ; un bloc faux n'est jamais livré (017) |
| séparation des symboles, nom seul du fichier de symboles sous Windows | idem sous Windows ; aucun nom de fonction sous Mac ; format commun de Breakpad |
| rapport hors processus | idem, plus le repli en processus et Windows ARM64 |
| installation chez l'utilisateur | idem, sans nom de société figé |
| parties livrables | conteneurs de 018, montés au premier besoin |
| contenu à la demande adressé par empreinte | même principe par 017 ; fichiers du canal nommés par empreinte |
| exécutable générique pour un projet sans code | sans objet : tout jeu est un projet Rust (DEC-010) |
| compression par type de fichier | codec par sorte et par classe d'étendue (018, D-7) |
| dossier de mods sans manifeste | dossier `mods/` ; seul du WebAssembly (DEC-203) |
| repères de temps de démarrage | publiés **aussi** en production (D-1 a) |

## 2.12 Les comportements à ne pas reproduire (spec §12)

| Comportement relevé | Ce que nous faisons à la place |
|---------------------|--------------------------------|
| le jeu de développement par défaut, la distribution en variante | gardé par DEC-300 point 1 ; niveau `test` du binaire livré, en secondes |
| la clé qui protège le contenu dans l'exécutable | clé à l'activation (D-4) ; contrôle `content_key_in_binary` |
| aucune protection sans réglage | tables signées par défaut |
| texte exécutable et fichier de réglages libres en livraison | liste des commandes du joueur ; `writer = player` |
| un projet d'outil tiers généré à la volée | `.app` écrite par nous |
| un binaire supprimé puis refait par un autre outil | un binaire, compilé une fois par sortie |
| publier tout fichier non interdit | gardé par DEC-300 point 8, avec avertissement nommé et commande de classement |
| deux formats d'archive, trois lieux de stockage | un format (018) |
| un nom de société dans le chemin des données | `data_folder` choisi par l'auteur |
| « non haute résolution » par défaut | haute résolution déclarée d'office |
| un fichier de droits qui coupe le réseau | aucun bac à sable par défaut ; droit réseau assemblé avec `net` en profil `store` |
| un fichier que personne ne lit | aucun fichier d'options |
| une sauvegarde écrite sur place | écriture durable (renvoi) |
| monter les archives une par une au démarrage | montage paresseux et parallèle |

## 2.13 Les gains visés contre l'app de référence, en une table

| But | Gain visé | Banc | État |
|-----|-----------|------|------|
| jeu plus léger | zstd 19 à décodage égal ; sortie `production` sans `link`, sans textes, sans `toml_edit` ; option `send` éteinte sans adresse ; poids par module publié | `bench/build-application`, `bench/codecs-blocs` (017) | à mesurer |
| démarrage plus rapide | deux tables montées au démarrage ; classe « démarrage » brute ou LZ4 ; aucune bibliothèque dynamique ; petit paquet signé ; cible : la moitié du temps de l'app de référence sur le même contenu d'essai | `bench/demarrage-premier-lancement` | à mesurer |
| correctifs plus petits | étendues changées seulement, aucun fichier existant réécrit ; ≤ 1/4 d'une grille de 1 Mio pour un asset de 100 Kio | `bench/delta-livraison` | à mesurer |
| production plus courte | zéro `xcodebuild` ; contrôle local sans envoi ; rien refait sans changement | `bench/signature-mac`, `bench/build-application` | à mesurer |
| binaire illisible | 0 chemin de la machine, 0 nom de fonction | `bench/binaire-sans-trace` | à mesurer |
| plantages lisibles partout | 100 % des sortes d'essai ont un rapport, sur six couples système et architecture | `bench/plantage-minidump` | macOS et Linux ARM64 mesurables ici |
| toutes plateformes | même commande, même disposition par canal, mêmes contrôles ; consoles par le même trait | essais par plateforme | conçu sans être mesuré hors macOS |

## 2.14 La liste remise au conseil en brevets (Q-14)

1. US 11,709,810 B1 (Valve) ;
2. US 11,157,472 B1 (Valve) ;
3. US 11,886,391 B2 (Valve) ;
4. US 12,443,570 B2 (Valve) ;
5. US 11,070,618 B2 (Valve) ;
6. US 12,003,580 (Valve) ;
7. US 11,307,841 B2 (Sony) ;
8. US 12,169,706 B2 (Sony) ;
9. US 10,360,017 B1 (Microsoft) ;
10. US 2024/0082706 A1 (Activision, demande) ;
11. US 11,234,023 B2 (Microsoft, décodeur rANS).

Le conseil lit aussi, pour la mise à jour, le cache d'installation de 017 §3.40 contre les numéros 1 et 2.
