# Design — Le jeu livré au joueur : commande de production, conteneurs livrés, correctifs, signature, démarrage, plantages

| | |
|---|---|
| **Chantier** | P7 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (réponses du mainteneur DEC-300, DEC-343, DEC-344, DEC-350 et DEC-353 appliquées à la lettre) |
| **Specs d'entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/001-etude-reference.md` (en entier, §14 à §16 compris) ; études du 2026-12-18 du même dossier : `022-…` (démarrage, archives, compression, correctifs), `023-…` (signature, plantage, brevets, questions), `024-…` (comparaison des correctifs) ; brief `docs/specs/P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md` (le design `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` qu'il demande, c'est celui-ci) |
| **Crates concernées** | `t3dd_bundle` (existe, vide : la commande de production, côté outil) ; neuves : `t3dd_crash` (module `crash`, côté jeu), `t3dd_update` (module `update`, côté jeu), `t3dd_crash_bridge` (crate-frontière, toutes plateformes) ; module `addon` (contenu additionnel) dans `t3dd_update` ; crates-frontière neuves `t3dd_steam_bridge` (droits de Steam), `t3dd_android_assets_bridge` (Play Asset Delivery), `t3dd_apple_assets_bridge` (Background Assets) ; lignes de raccord dans `t3dd_editor` (fiche d'identité, panneau) |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (ordre de démarrage, marque de construction, dossiers de la personne) ; `…/163-reglages-sommaire-et-validation.md` (droits `writer = player`, fichier du joueur en JSON, table cuite) ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (§3.2.3 : sorties « test » et « production », grammaire §9.3, travaux) ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` (profil `game-release`, `dev.shipped_build.check`, écarts DEC-067 et T-BUILD-2 renvoyés à P7) ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (écriture durable) ; brouillons : `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-…` à `015-…` (lecture, montage, téléchargement) et `…/018-registre-et-preparation-des-assets/008-…` à `016-…` (format des conteneurs, manifeste, cuisson de livraison) ; à écrire : `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (hôte des mods), `mecaniques-de-jeu.md` (sauvegarde) |

Sources de ce design, lues le 2026-12-18 : la spec et les trois études ci-dessus en entier ; les décisions
DEC-067, DEC-095, DEC-096, DEC-101, DEC-113, DEC-127, DEC-144, DEC-148, DEC-154, DEC-203, DEC-204, DEC-211
à DEC-214, DEC-224, DEC-300, DEC-313, DEC-322 à DEC-344, DEC-350, DEC-352, DEC-353 (« Choix du mainteneur » des specs, texte dans
les specs) ; les règles `docs/regles/02` à `05` et `07` à `11` ; les
designs listés ci-dessus, aux sections citées dans la partie 026 ; le code de `crates/t3dd_bundle`,
`crates/t3dd_user_folders`, `crates/t3dd_project/src/{build_mark,game_manifest}.rs`,
`crates/t3dd_editor/{build.rs,src/bundle.rs}`, `crates/t3dd_engine/src/boot/arguments.rs`, le
`Cargo.toml` racine (profils `release` et `game-release`), `deny.toml`, `rust-toolchain.toml` (1.100.0) et
`tools/crates.tsv`. Vérifié sur internet le 2026-12-18 (DEC-313) : la stabilité de `profile.trim-paths`
(Cargo 1.101), la durée des certificats d'Artifact Signing, la couverture de `minidump-writer` et de
`crash-handler`, l'interpréteur Pulley de Wasmtime, `MiniDumpWriteDump`, les versions et licences par
l'interface de crates.io (§8, « État de l'art » ; §10 de la partie 031). **Rien ici ne vient du source de
l'app de référence** : les constats sur elle sont ceux de la spec (`LVR-F#`, `CL-#`, §4 à §13 de `001-…`).

**L'app de référence est le concurrent à battre, jamais un modèle** (DEC-069, DEC-323). Chaque choix porte,
dans sa partie, une table « elle fait X ; nous faisons Y ; gain attendu ; banc qui le prouve ». Quatre buts
dominent : **jeu plus léger**, **démarrage plus rapide**, **correctifs plus petits**, **toutes plateformes
à égalité** (DEC-148).

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [026-exigences-reponses-et-existant.md](026-exigences-reponses-et-existant.md) | 2. Exigences reprises (EX-1 à EX-17), réponses aux questions (Q-1 à Q-19), décisions appliquées ; ce qui existe déjà et que ce design réutilise ; qui possède quoi ; demandes aux autres designs ; brevets |
| [027-architecture-crates-et-commande-de-production.md](027-architecture-crates-et-commande-de-production.md) | 3.1 à 3.12 : vue d'ensemble, crates, module ou socle, la commande de production (plan, étapes, travail, rien refait), sorties et niveaux de preuve, profils de compilation, niveaux de processeur, disposition livrée par plateforme, table des chemins, petite et grosse machine |
| [028-conteneurs-compression-et-correctifs.md](028-conteneurs-compression-et-correctifs.md) | 3.13 à 3.24 : index racine et index par partie, montage paresseux, compression livrée, parties de correctif lues par recouvrement, fusion rare, version croissante et expiration, mise à jour sur notre canal, livraison aux boutiques, contenu additionnel (§3.22.1), gros contenus sur mobile (§3.22.2), installation progressive sur console (§3.22.3), correctif de l'exécutable |
| [029-signature-notarisation-et-symboles.md](029-signature-notarisation-et-symboles.md) | 3.25 à 3.36 : signature et notarisation par plateforme (macOS, Windows, Linux, Android, iOS, consoles, web), droits par module, fiche d'identité, symboles séparés, chemins de la machine de build, magasin de symboles |
| [030-demarrage-donnees-mods-et-plantages.md](030-demarrage-donnees-mods-et-plantages.md) | 3.37 à 3.46 : du lancement à la première image, repères publiés, dossiers des données du joueur, options de lancement, réglages du joueur, commandes ouvertes au joueur, mods, sauvegarde, langues, haute résolution ; 3.47 à 3.56 : le module `crash`, le processus veilleur, le minidump nettoyé, le rapport lisible, l'accord du joueur, l'envoi, Windows et Linux sur ARM64, la lecture d'un rapport avec les symboles |
| [031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md) | 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur ; 10. Stack et dépendances ; Frontières non Rust ; 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ouvertes ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design fait d'un projet un jeu que le joueur reçoit, lance, met à jour, et dont les plantages se lisent.
Il établit, pour toutes les plateformes à égalité (DEC-148) :

- **la commande de production** (`project.bundle.run`, crate `t3dd_bundle`) : une commande, des étapes
  nommées, rejouables une à une, un travail suivi par événements et annulable, rien refait quand rien ne
  change (EX-1) ;
- **deux axes séparés et nommés** : la **sortie** de DEC-113 (`test` ou `production`, ce que contient le
  binaire) et le **niveau de preuve** de DEC-343 (`test`, `check`, `production` : comment le même binaire
  est signé et contrôlé) ;
- **ce qui est retiré de l'exécutable** : symboles, chemins de la machine de build, textes de diagnostic ;
  un test le prouve (EX-3) ; les symboles gardés par l'auteur, un dossier par version (DEC-300 point 7) ;
- **la disposition livrée** par plateforme, sans projet d'un outil tiers généré à la volée ;
- **la signature et la notarisation** dans la même commande, outils des plateformes enveloppés (DEC-343) ;
- **les correctifs** par parties immuables lues par recouvrement, racine signée, fusion rare ; le correctif
  binaire de l'exécutable seul (DEC-344) ;
- **le démarrage** jusqu'à la première image, mesuré et publié dans toute sortie (EX-9) ;
- **les données du joueur**, ses réglages, ses commandes, ses mods (EX-5, EX-7) ;
- **les plantages** : rapport local toujours écrit, envoi seulement après accord, sur toutes les
  architectures (DEC-343) ;
- **les commandes, les événements et les réglages** de tout ce qui précède (règles n°3 et n°4).

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| Format des conteneurs, de la table, du manifeste du jeu, du paquet de démarrage ; cuisson de livraison (`cook.release`, contrôle, scellé), compression, chiffrement, signature des tables | `018-registre-et-preparation-des-assets/`, partie 013 (§3.29 à §3.38) ; ce design ne fait qu'**y demander** quatre champs (partie 026, §2.6) |
| Lecture, montage, vérification des tables, téléchargement, cache d'installation, transport HTTPS | `017-chargement-des-assets-en-continu/`, parties 010 et 013 ; ce design les **emploie** |
| Hôte des mods (Wasmtime, interface, limites) | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` (P7, à écrire) ; ce design fixe le dossier et le droit d'Apple (partie 030, §3.43) |
| Écriture d'une sauvegarde de partie | `mecaniques-de-jeu.md` (P7, module de sauvegarde) sur l'écriture durable de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (§3.13 de sa partie 005) ; ce design fixe le dossier (partie 030, §3.44) |
| Cache de pipelines livré, préparation au chargement | `013-shaders-et-pipelines/` ; la liste du premier écran est dans le paquet de démarrage (018, §3.37) |
| Export web | P8 (`docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, études `002-…` à `004-…` et `015-…` à `021-…` de ce dossier) ; ce design dit seulement ce que la commande de production renvoie à l'export (§8, « Export web ») |
| Modèles d'IA, PNJ, usages hors jeu | études `005-…` à `014-…` de ce dossier, sujets à part : rien ici |
| Ordre de démarrage du moteur, lecture des arguments | `core.md` §3.7 ; ce design y **demande** des repères de phase et deux refus en sortie « production » (partie 026, §2.6) |

**En quoi ce système fait mieux que l'app de référence.** Ce chantier ne change pas l'image (DEC-074) :
C-10 et C-11 se lisent aux chantiers du rendu. Il apporte à C-10 un démarrage sans compilation ni montage
séquentiel, et un jeu dont rien ne tourne quand il attend (D16). Il apporte à C-11 une fenêtre à la
résolution native de l'écran par défaut (EX-14), là où l'app de référence dessine au quart des pixels sur un
écran Retina (`LVR-F8`).

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Montage proportionnel aux parties **utilisées**, en parallèle, hors du chemin de la première image : temps entre le lancement et la première image ≤ celui de l'app de référence sur le même contenu d'essai, cible la moitié | `LVR-F11` (montage séquentiel, deux index complets par archive) ; §4.2 point 4 de la spec | `bench/demarrage-premier-lancement` (application téléchargée, mise en quarantaine, machine neuve ; nos deux mesures et celle d'un jeu d'essai de l'app de référence, DEC-068) |
| Correctif d'un asset changé de l'ordre de la taille de ses étendues, sans recomposition de fichier ni disque en double : octets téléchargés ≤ 1/4 d'une grille de 1 Mio pour un asset de 100 Kio | §4.7 (correctif = archive de paquets entiers, priorité par le nom) ; 022 §6 [S11] | `bench/delta-livraison` (1 asset, 1 % des assets, réordonnancement ; voies : recouvrement, grille fixe, paquets entiers) |
| Application macOS produite, signée, notarisée et agrafée en **une** commande, sans projet d'Xcode, avec un contrôle local qui refait les contrôles du service sans envoi | `LVR-F5`, `LVR-F9`, `LVR-F15` | `bench/signature-mac` (durée de chaque étape) ; essai `production_mac_passes_syspolicy_check` |
| Exécutable livré sans aucun nom de fonction du moteur ni chemin de la machine de build (0 sur chaque plateforme) | `LVR-F1`, DEC-067 (68 chemins en P0) | `bench/binaire-sans-trace` ; essai `shipped_binary_has_no_build_paths` |
| Rapport de plantage écrit dans 100 % des cas d'essai, y compris le plantage sans surveillance, sur x86-64 et ARM64 de Windows, Linux et macOS ; aucun octet envoyé sans accord | `LVR-F12` | `bench/plantage-minidump` ; essais `crash_report_written_for_every_kind`, `nothing_sent_without_consent` |

## 2. Exigences reprises des specs
[026-exigences-reponses-et-existant.md](026-exigences-reponses-et-existant.md)
### Ce qui existe déjà et que ce design réutilise
[026-exigences-reponses-et-existant.md](026-exigences-reponses-et-existant.md)
### Qui possède quoi
[026-exigences-reponses-et-existant.md](026-exigences-reponses-et-existant.md)
### Demandes aux autres designs
[026-exigences-reponses-et-existant.md](026-exigences-reponses-et-existant.md)
## 3. Architecture
[027-architecture-crates-et-commande-de-production.md](027-architecture-crates-et-commande-de-production.md)
### 3.1 à 3.12 Crates, commande de production, sorties, profils, disposition, table des chemins
[027-architecture-crates-et-commande-de-production.md](027-architecture-crates-et-commande-de-production.md)
### 3.13 à 3.24 Conteneurs livrés, compression, correctifs, mise à jour
[028-conteneurs-compression-et-correctifs.md](028-conteneurs-compression-et-correctifs.md)
### 3.25 à 3.36 Signature, notarisation, symboles
[029-signature-notarisation-et-symboles.md](029-signature-notarisation-et-symboles.md)
### 3.37 à 3.46 Démarrage, données, réglages, mods
[030-demarrage-donnees-mods-et-plantages.md](030-demarrage-donnees-mods-et-plantages.md)
### 3.47 à 3.56 Plantages et rapports
[030-demarrage-donnees-mods-et-plantages.md](030-demarrage-donnees-mods-et-plantages.md)
## 4. API publique
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)

## 5. Modèle d'exécution

Deux mondes séparés : **l'outil** (la commande de production, dans le programme `t3dd` et dans l'éditeur)
et **le jeu livré** (modules `crash` et `update`, le processus veilleur). Aucun fil n'est créé hors de
l'ordonnanceur dans le jeu (`ordonnanceur.md` §3.11, `spawn_dedicated`) ; le processus veilleur n'est pas
le jeu : il ne démarre pas le moteur.

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| la commande de production | un travail de fond de `t3dd_command` (`job.*`, `commandes.md` §3.4) dans l'outil `t3dd` ou l'éditeur | à la demande | étapes en graphe ; les étapes indépendantes en parallèle (compilations par cible et par niveau de processeur, signatures de fichiers, symboles par binaire) ; progression en événements `project.bundle.progress` ; annulation par `job.cancel` |
| les programmes externes (Cargo, outils d'Apple, `signtool`, `apksigner`, conteneur du SDK de Steam) | processus enfants, par `t3dd_process_transport` (arbre de processus arrêté entier à l'annulation) | dans leur étape | sortie lue ligne à ligne, jamais en attente active |
| le gestionnaire de plantage | contexte du signal ou de l'exception, dans le jeu | au plantage | aucun verrou, aucune allocation : il remplit un tampon réservé au démarrage et réveille le veilleur par le canal déjà ouvert (partie 030) |
| le processus veilleur | le binaire du jeu relancé en mode veilleur, un fil | du démarrage du jeu à sa fin | il dort sur son canal ; il écrit le minidump d'un processus **externe** (le jeu) |
| la mise à jour sur notre canal | tâches de fond du module `update` ; lectures par la classe `Background` de `t3dd_io` | quand le jeu le demande, hors du chemin d'une image | le manifeste neuf ne devient actif qu'au lancement suivant, par un échange atomique (partie 028, §3.21) |
| les repères de démarrage | la façade (demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, partie 026) | aux huit étapes de `core.md` §3.7 et à la première présentation | horloge monotone de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; rien d'écrit sur le chemin d'une image |

**Place dans l'enchaînement simulation, rendu, carte (D3).** Rien de ce design ne tourne dans le graphe
d'un pas. La mise à jour lit par la classe la plus basse de `t3dd_io` ; la lecture d'une étendue visible
n'attend jamais derrière elle (017, partie 013, §3.38).

## 6. Mémoire

- **Jeu livré, au repos** : le module `crash` garde un tampon réservé au démarrage
  (`crash.context.reserve_bytes`, règle lue sur la machine : 64 Kio par fil de l'ordonnanceur, plus
  64 Kio) et une pile de secours par fil pour le signal ; aucune allocation après le démarrage.
- **Le veilleur** : quelques Mio de résident (bibliothèque standard et `minidump-writer`) ; mesure publiée
  par `bench/plantage-minidump`. Il ne charge ni le moteur ni le contenu.
- **Le montage paresseux** (partie 028, §3.14) : seules les tables des conteneurs utilisés sont en mémoire ;
  la racine (manifeste et registre embarqué) pèse 2 octets de plus par asset (le rang du conteneur, dans le
  bourrage déjà présent de l'entrée du registre de 018).
- **La mise à jour** : aucune donnée en mémoire au-delà des tampons de `t3dd_io` ; les étendues reçues vont
  au cache d'installation de 017 ; le correctif de l'exécutable s'applique en flux (fenêtre de zstd réglée,
  partie 028, §3.24).
- **L'outil** : la commande de production ne garde en mémoire que le plan et l'empreinte de chaque étape ;
  les fichiers passent d'un disque à l'autre par flux.
- **Comptes** : `crash`, `update` (`MemoryAccount`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), lus par `memory.status`.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | non | Sans objet : aucun graphe d'objets ; le module `crash` n'a pas d'état de jeu, `update` tient un état de machine à états simple, sans `Rc` ni `Arc`. | revue : aucun `Rc`/`Arc` dans `t3dd_crash`, `t3dd_update` |
| D2 | oui | Côté outil : les étapes indépendantes tournent en parallèle (cibles, niveaux de processeur, signatures, symboles) ; côté jeu : la mise à jour en tâches de fond, jamais sur le fil principal. | essai `independent_steps_run_in_parallel` ; essai `update_never_runs_on_main_thread` |
| D3 | non | Sans objet : rien de ce système n'entre dans l'enchaînement simulation, rendu, carte. | — |
| D4 | oui | Le gestionnaire de plantage n'alloue jamais (tampon réservé, écriture d'octets dans un tableau fixe) ; la mise à jour n'alloue rien par étendue (tampons de `t3dd_io`). | essai `crash_handler_allocates_nothing` (allocateur qui compte, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; C-2 |
| D5 | non | Sans objet : aucune réflexion au runtime ici ; le registre des réglages du jeu livré est la table cuite de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`. | — |
| D6 | oui | Le démarrage ne compile aucun pipeline : la liste du premier écran est cuite dans le paquet de démarrage (018 §3.37) et préparée avant la première image ; la commande de production refuse un jeu dont l'inventaire des pipelines manque (`project.bundle.pipelines_missing`). | C-3 mesuré par `bench/demarrage-premier-lancement` (compte des compilations = 0) |
| D7 | non | Sans objet : ce système ne dessine pas. | — |
| D8 | non | Sans objet : aucune synchronisation de la carte. | — |
| D9 | oui | Le jeu livré est du Rust compilé ; les mods sont du WebAssembly (DEC-203), interprété par Pulley sous Apple faute du droit de compilation à la volée (DEC-343) : l'interprétation ne touche que les mods, jamais la logique du jeu. | revue ; essai `shipped_game_has_no_jit_entitlement_by_default` |
| D10 | oui | La commande de production ne refait que les étapes dont une entrée a changé (empreinte par étape) ; la cuisson est incrémentale (018) ; un correctif ne réécrit aucune donnée existante. | `bench/build-application` (rebuild sans changement < 5 % du build complet) ; essai `unchanged_bundle_reruns_nothing` |
| D11 | oui | Le gestionnaire de plantage vit dans le jeu, le minidump est écrit par un autre processus ; un plantage du jeu lancé par l'éditeur ne touche pas l'éditeur (DEC-340 pour les SDK fermés). | essai `crash_report_written_for_every_kind` (le veilleur survit au jeu) |
| D12 | non | Sans objet : ni monde, ni réseau de jeu ici ; les réglages d'équité restent ceux de `reglages.md` (§3.17). | — |
| D13 | oui | Montage paresseux et parallèle, tables lues en une lecture par 017, aucun texte de configuration analysé au démarrage (table cuite des réglages) ; étendues du démarrage brutes ou LZ4 (demande à 018). | `bench/demarrage-premier-lancement` ; essai `boot_mounts_only_used_containers` |
| D14 | oui | `t3dd_bundle` est un outil, jamais lié par un jeu ; les modules `crash` et `update` sont de petites crates sans générique dans leurs API publiques ; chaque plateforme dans son module. | revue ; C-1 ; `dev.crate_graph.check` |
| D15 | oui | Aucune étape de ce design ne prend le fil de l'image ; la mise à jour lit en classe `Background` avec plafond de débit pendant le jeu (017). | `bench/stream-coupure` de 017 rejoué pendant une mise à jour (99,9e centile inchangé à 0,5 ms près) |
| D16 | oui | Au repos, `crash` et `update` ne font rien : aucun réveil, aucune lecture ; le veilleur dort sur son canal. | essai `idle_shipped_modules_do_no_work` ; C-5 |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `LVR-F1` symboles Mac partiellement retirés | `strip = "symbols"` sur toute plateforme (profil `game-release`, déjà au manifeste), fichier de débogage séparé gardé par l'auteur (partie 029, §3.32) | `bench/binaire-sans-trace` ; essai `shipped_binary_has_no_engine_symbol` |
| `LVR-F2` contenu non protégé, clé dans l'exécutable | tables signées par défaut (018 §3.36, clé publique seule dans le jeu) ; chiffrement facultatif dont la clé **arrive à l'activation**, jamais compilée (DEC-300 point 2 ; demande `io.key.add` à 017, partie 026) | essai `shipped_binary_holds_no_content_key` |
| `LVR-F3` commandes et réglages ouverts en livraison | seules les commandes de la liste de l'auteur (`project.bundle.player_commands`) et les réglages `writer = player` (`reglages.md` §3.8) ; console absente par défaut (DEC-144) | essai `production_game_refuses_unlisted_command` |
| `LVR-F4` jeu de développement par défaut | **gardé**, par décision du mainteneur (DEC-300 point 1) : le build essayé par défaut est celui du développement ; la livraison se demande. Mieux : le niveau de preuve `test` donne en secondes le binaire **livré** à essayer (partie 027, §3.6) | essai `test_level_runs_the_shipped_binary` |
| `LVR-F5` trois `xcodebuild`, binaire supprimé puis refait | aucune dépendance au projet d'Xcode : `.app` assemblée par nous, outils d'Apple seulement pour signer, notariser, agrafer, contrôler (DEC-343) | `bench/signature-mac` |
| `LVR-F6` fichier de configuration non classé publié | **gardé**, par décision du mainteneur (DEC-300 point 8) : publié avec avertissement ; mieux : l'avertissement nomme le fichier, sa taille et la commande qui le classe, et le rapport de production le liste | essai `unclassified_file_is_published_with_named_warning` |
| `LVR-F7` nom de société figé dans le chemin des données | dossier sous le nom choisi par l'auteur (`project.bundle.identity.data_folder`), aucun nom figé (partie 030, §3.40) | essai `data_folder_follows_project_name` |
| `LVR-F8` fenêtre non compatible haute résolution | fiche d'identité qui déclare la haute résolution ; fenêtre native par défaut (EX-14) | essai `info_plist_declares_high_resolution` |
| `LVR-F9` notarisation absente | étape de la commande, runtime durci et Developer ID dès le niveau `check` | essai `production_mac_passes_syspolicy_check` |
| `LVR-F10` deux formats de stockage | un seul format (018), DEC-300 point 6 | revue |
| `LVR-F11` montage séquentiel, index complets | montage paresseux et parallèle (partie 028, §3.14) | `bench/demarrage-premier-lancement` |
| `LVR-F12` rapport absent sans client | rapport local toujours écrit par un veilleur à nous, sur toute architecture | `bench/plantage-minidump` |
| `LVR-F14` fichier de réglages posé chez le joueur | seuls les réglages `writer = player` s'y appliquent (`reglages.md` §3.8) ; les autres sont gardés non appliqués et signalés | essai repris de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` : `player_file_keeps_unapplied_entries` ; essai `player_file_cannot_raise_author_setting` |
| `LVR-F15` jeu Mac muet par défaut | profil « direct » sans bac à sable par défaut ; le profil « magasin » assemble le droit réseau quand le module `net` est pris | essai `store_profile_adds_network_client_when_net_is_taken` |
| `LVR-F16` fichier de ligne de commande écrit sans être lu | aucun fichier d'options n'est écrit dans le paquet (EX-17) | essai `bundle_writes_no_unread_launch_file` |
| `LVR-F17` identifiant d'équipe en dur | identifiant d'équipe en réglage du projet, sans défaut ; niveau `check` refusé sans lui | essai `check_level_refuses_missing_team` |
| `LVR-F18` sauvegarde écrite sur place | renvoi : écriture durable de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`, module de sauvegarde (`mecaniques-de-jeu.md`) | renvoi |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 027, §3.11).
Identifiants de `docs/regles/03-techniques-de-pointe/00-sommaire.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-BUILD-1` profil livré, `panic = "unwind"` pour le jeu (DEC-204) | MUST | oui | la commande compile au profil `game-release` du manifeste racine, jamais au profil `release` | mesurable |
| `T-BUILD-2` builds par niveau de processeur, sélection au lancement (DEC-154, écart reçu de P0, DEC-096) | MUST | oui | Apple : un exécutable au plancher `apple-m1` ; x86-64 : niveau de base et `x86-64-v3` livrés côte à côte, le premier relance le second par la même commande si la machine le porte (partie 027, §3.9) | Apple : mesurable ; x86-64 : conçu sans être mesuré |
| `T-BUILD-3` PGO à partir des scènes de banc | SHOULD | oui, défaut tranché par la mesure (partie 027, §3.8.1) | étapes `profile_guided` (PGO, toutes plateformes) et `layout_optimize` (BOLT, Linux) ; profils relevés sur les scènes du jeu d'essai et les bancs de P3 ; `project.bundle.pgo` et `project.bundle.bolt` valent `auto` : actifs là où le banc `prep-pgo-bolt`, lancé **avant P7**, publie un gain sans perte au 99e centile | à mesurer (`prep-pgo-bolt` : macOS mesuré pour PGO ; Linux par la CI pour BOLT) |
| `T-JEU-1` jeu livré statique, aucun rechargeur | MUST | oui | les modules marqués `development` sont absents des deux sorties (`core.md` §3.2) ; `dev.shipped_build.check` le prouve | mesurable |
| `T-JEU-10` mods par WebAssembly seulement | MUST | oui (pour sa part) | dossier des mods et droit d'Apple fixés ici ; l'hôte est à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | conçu |
| `T-NON-42` aucun code chargé à l'exécution là où la plateforme l'interdit | — | oui | iOS et consoles : mods interprétés (Pulley) ou absents ; aucun droit de compilation à la volée par défaut | conçu |
| `T-NON-43` aucun code natif d'un tiers | — | oui | le dossier des mods ne charge que des modules WebAssembly | revue |
| `T-NON-71` procédés des brevets du chargement en flux | — | oui | la mise à jour sur notre canal emploie le téléchargement de 017 : le lot `jeu-livre-mise-a-jour` attend le lot `io-telechargement`, donc la lecture du conseil (DEC-214) | — |
| `T-IO-6` conteneur à blocs, sans Oodle | MUST | oui (par 018) | aucun autre format ; une partie de correctif est un conteneur de 018 | mesurable |
| `T-IO-11` rechargement par poignées | SHOULD | non ici | un correctif s'applique au lancement suivant, jamais à chaud dans un jeu livré (DEC-203) | — |

### État de l'art

Règle : DEC-070, DEC-313. Les études du dossier ont fait la recherche le 2026-12-18 (022, 023, 024) ; ce
design la reprend, la recoupe et l'a complétée le 2026-12-18 (points neufs marqués ★).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| ★ `profile.trim-paths` stable dans Cargo 1.101 (2026-12-24) : chemins des sources remplacés dans les binaires (`"object"`), fichier `*.trim-paths.json` de correspondance à ne pas livrer ; sous macOS, `split-debuginfo = "packed"` garde les entrées OSO hors de l'exécutable | Cargo Book, « Profiles », et CHANGELOG de Cargo 1.101 (doc.rust-lang.org, lus le 2026-12-18) ; PR rust-lang/cargo #17488 (fusionnée le 2026-10-06) | 0 chemin de la machine de build dans le binaire (DEC-067) ; aucun effet sur les images par seconde | oui (DEC-350) : la toolchain passe à 1.101 et `trim-paths = "object"` entre au profil `game-release` au premier lot qui compile un jeu livré (`jeu-livre-socle-commande`) | `bench/binaire-sans-trace` |
| ★ Certificats d'Azure Artifact Signing valables trois jours ; horodatage `http://timestamp.acs.microsoft.com` indispensable ; `signtool` 10.0.2261.755 au moins, bibliothèque `Azure.CodeSigning.Dlib.dll` par `/dlib` et `/dmdf` | Microsoft Learn, « Set up signing integrations to use Artifact Signing » (2026-05-16) ; paquet NuGet `Microsoft.ArtifactSigning.Client` (lus le 2026-12-18) ; tranche l'écart 24 h contre 72 h de 023 §2.5 : **72 h** | signature sans clé matérielle chez l'auteur | oui, une des deux voies (DEC-343) | essai `windows_signing_command_line_per_way` |
| Notarisation : Developer ID, runtime durci, horodatage, 75 envois par jour, 5 à 15 min ; `syspolicy_check` refait les contrôles en local | 023 §2.1 [S1, S3, S4] | contrôle en dizaines de secondes au lieu d'un envoi | oui (niveaux `check` et `production`) | `bench/signature-mac` |
| Données lourdes hors du paquet signé (vérification proportionnelle au paquet) | 022 §3.1 [S1, S9] | première ouverture plus courte | oui, profil Mac « direct » (DEC-343) | `bench/demarrage-premier-lancement` (paquet 0,1 / 1 / 20 Go, données dedans et dehors) |
| zstd niveau 19 en livraison ; décodage presque indépendant du niveau | 022 §5 [S14, S16, S17] ; déjà le défaut de 018 (`cook.pack.zstd_level`) | jeu plus léger à décodage égal | oui, par 018 | `bench/codecs-blocs` (017) |
| Recouvrement à la lecture (pas de recomposition) | 024 §1, §4 [A11, A13] | correctif sans disque en double ni temps d'application | oui (DEC-344) | `bench/delta-livraison` |
| Manifeste signé, version qui ne décroît pas, expiration (idées du cadre TUF 1.0.37) | 024 §6.1 [A1] ; 023 §5.2 [S24] | refus d'un retour en arrière d'un correctif | oui, sans dépendance | essai `older_manifest_is_refused` |
| `zstd --patch-from` pour l'exécutable : 7,57 % de la taille, application 1 462 Mo/s | 022 §6.2 [S15] (banc d'un auteur d'outil : prudence) | correctif de l'exécutable petit et rapide | oui (DEC-344) | `bench/delta-livraison` (part de l'exécutable) |
| Rapport hors processus (`crash-handler` 0.8.1, `minidumper` 0.11.0, `minidump-writer` 0.15.0) ; ★ `crash-handler` ne couvre pas Windows ARM64 (README, lu le 2026-12-18) ; `minidump-writer` : aarch64 Windows non écrit, aarch64 Linux « non testé » | crates.io et dépôts `EmbarkStudios/crash-handling`, `rust-minidump/minidump-writer` (lus le 2026-12-18) | rapport sur toute architecture | oui ; Windows ARM64 par une crate-frontière à nous (DEC-343) | `bench/plantage-minidump` |
| ★ `MiniDumpWriteDump` à appeler depuis un autre processus ; DbgHelp à un seul fil | Microsoft Learn, en-tête de l'API des minidumps (2024-02-21, lu le 2026-12-18) | minidump fiable sur Windows ARM64 | oui, dans le veilleur | essai `windows_arm64_monitor_writes_dump` (conçu sans être mesuré) |
| ★ Pulley, interpréteur de Wasmtime : ni `allow-jit` ni `allow-unsigned-executable-memory` ; environ 10 fois plus lent que Cranelift | docs.wasmtime.dev, « Portable Interpretation » et « Platform Support » ; ramaproxy.org, mesure sur M4 Max, Wasmtime 49.0.3 (2026-10-16) (lus le 2026-12-18) | mods sans affaiblir le runtime durci | oui, défaut des mods sous Apple (DEC-343) ; demande à `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | banc de `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` |
| PGO de `rustc` (`-Cprofile-generate`, `-Cprofile-use`) et BOLT sur ELF x86-64 et ARM64 | livre de `rustc`, https://doc.rust-lang.org/rustc/profile-guided-optimization.html ; documentation de BOLT ; EuroLLVM 2025 (lus le 2026-12-19) | temps d'image plus court du binaire livré | oui, activés par la mesure (partie 027, §3.8.1) | `prep-pgo-bolt` |
| Paquets d'assets des plateformes mobiles (Play Asset Delivery ; Background Assets, hébergés par Apple depuis la génération 26) | developer.android.com, « Play Asset Delivery » ; WWDC25, séance 325 (lus le 2026-12-19) | jeu mobile au-delà de la taille du paquet de boutique | oui (partie 028, §3.22.2) ; paquets hébergés par Apple : écart (Swift seul) | `bench/demarrage-premier-lancement` |
| Installation progressive des consoles (Xbox Streaming Install, PlayGo) | Microsoft Learn, « Streaming Installation and Intelligent Delivery » ; psdevwiki, « PlayGo » (lus le 2026-12-19) | jouer avant la fin du téléchargement | oui, carte des morceaux (partie 028, §3.22.3) | `bench/demarrage-premier-lancement` |
| Contenu additionnel ouvert sans relancer (règle XR-123 de Xbox) | Microsoft Learn, XR-123 (lu le 2026-12-19) | achat utilisable tout de suite | oui, montage à chaud (partie 028, §3.22.1) | `bench/delta-livraison` |
| ★ Symboles portables au format de Breakpad (`dump_syms` 2.3.9, MIT/Apache-2.0) lus par `minidump-processor` 0.28.1 (MIT) | crates.io (lus le 2026-12-18) | un format de symboles pour toutes les plateformes, lisible hors de la machine de build | oui | essai `crash_report_reads_with_kept_symbols` |
| Accord explicite par plantage, « toujours » révocable ; minidump nettoyé | 023 §4 [S21, S22] | vie privée prouvée | oui (DEC-343) | essai `nothing_sent_without_consent` |

### Notions tirées de Trillion3D

Les études `015-…` à `021-…` de ce dossier portent sur l'export web de Trillion3D ; leur sujet est l'export
(P8), pas le jeu livré natif. Ce design n'en retient que deux notions.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Le jeu web n'a ni signature d'application ni dossier de données de la personne au sens natif (études `018-…`, `020-…`) | sans objet en natif ; la commande de production renvoie la cible `web` à l'export (P8) et le dit | essai `web_target_is_sent_to_export` |
| Le jeu web n'a pas de rapport de plantage natif | sans objet en natif ; l'export dit ce qu'il perd (ci-dessous) | — |

### Export web

Le moteur natif n'est jamais bridé : c'est l'export qui réduit.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| commande de production | réduite | la cible `web` de `project.bundle.run` appelle l'export de P8 et rend son plan ; aucune étape native |
| signature et notarisation | perdue | le navigateur ne signe pas une page ; l'intégrité des conteneurs reste (tables signées de 018) |
| correctifs par recouvrement | gardée | les parties de correctif sont des fichiers servis comme les autres ; la racine signée reste |
| rapport de plantage natif | perdue | l'export le dit ; la panique est rendue à la page par le profil web (`panic = "abort"`, T-WEB-2) |
| dossier des données du joueur | réduite | stockage du navigateur (`WebStorage`, `reglages.md` §3.20) |
| mods | réduite | même interface WebAssembly ; décision de l'export |

## 9. Surface de commande
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)
### Réglages
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)
### Dans l'éditeur
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)
## 10. Stack et dépendances
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)
### Frontières non Rust
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Générer un projet d'Xcode et laisser `xcodebuild` assembler et signer (comme l'app de référence) | chemin officiel d'Apple, archive prête pour le magasin | trois lancements par livraison, binaire supprimé puis refait, dépendance d'un projet regénéré (`LVR-F5`) ; une `.app` est un dossier documenté qu'on assemble en Rust ; `codesign` signe sans projet |
| `rcodesign` (signature, notarisation, agrafage sans macOS) | production depuis Linux | licence MPL-2.0, hors liste blanche (DEC-061) ; DEC-343 : outils d'Apple enveloppés |
| Morceaux adressés par contenu recomposés chez le joueur (modèle de Steam, Riot, Epic) | correctifs les plus fins, très éprouvés | revendication 1 de US 11,709,810 et US 11,157,472 (Valve) ; DEC-344 : aucune voie de ces brevets |
| Découpage par contenu d'un flux concaténé, compression puis chiffrement par bloc | dédoublonnage | revendication 1 de US 11,307,841 et US 12,169,706 (Sony) ; DEC-344 |
| Serveur de distribution qui construit le paquet neuf depuis l'ancien | client simple | revendication 1 de US 10,360,017 (Microsoft) ; chez nous l'outil de l'auteur produit les parties, le serveur ne fait qu'héberger (partie 028, §3.18) |
| Delta binaire choisi par portion selon un seuil (différence ou données brutes) | delta fin sur les données | revendication 1 de US 12,003,580 (Valve) ; `zstd --patch-from` sur l'exécutable entier, sans seuil par portion |
| Remplissage des archives à 1 Mio pour plaire à la grille d'une boutique | conseil d'une boutique pour l'app de référence | jusqu'à 10 fois la place pour de petits assets (022 §6.3) ; notre ordre stable et nos parties additives donnent de petits deltas sans remplissage |
| Index global unique lu en une fois | une lecture | coût proportionnel au total des fichiers (`LVR-F11`) ; toute modification déplace l'index entier |
| Fonction de hachage parfait minimal (`ptr_hash`) pour l'index | 3 bits par clé | 018 a déjà une recherche bornée par `max_probe` dans la table d'un conteneur et une dichotomie dans le registre : une seconde structure serait un doublon ; le gain se mesure par 018 (`prep-index-hachage-parfait`, demande facultative) |
| Bac à sable par défaut sur macOS | recommandé par Apple | exigé seulement par le magasin ; Steam ne lance pas une application sous bac à sable (023 §2.3 [S8]) ; DEC-343 : « direct » par défaut |
| Lanceur d'amorçage à la racine (Windows, Linux) | porte les arguments et le choix du binaire | un exécutable de plus à signer et à tenir ; notre exécutable de base fait lui-même la relance vers le niveau `x86-64-v3` (partie 027, §3.9) |
| Crashpad (C++) | éprouvé, envoi intégré | C++ interdit dans le dépôt ; ne démarre pas sous bac à sable (023 §4.1 [S21]) |
| SDK de Sentry et serveur de Sentry | envoi prêt | serveur sous FSL (source disponible, hors liste blanche) ; nous n'imposons aucun serveur (DEC-343) |
| Envoi automatique des rapports, retrait possible | plus de rapports | le silence ne vaut pas accord (RGPD, considérant 32) ; un dump peut contenir des secrets (023 §4.2) |
| Écrire le minidump depuis le processus qui plante | un processus de moins | « par nature peu fiable » (README de `minidump-writer`) ; Microsoft conseille un autre processus |
| AppImage ou Flatpak comme forme Linux par défaut | un fichier unique | Steam veut un dossier ordinaire dans son conteneur (023 §2.6 [S20]) ; AppImage peu portable ; Flatpak non étudié pour les jeux |
| Velopack ou Sparkle pour la mise à jour de l'application | outils prêts | notre racine signée et le téléchargement de 017 font déjà le travail ; une seconde chaîne de mise à jour serait un doublon ; Sparkle non relu |
| Compilation à la volée des mods par défaut sur Mac | 10 fois plus rapide | droit `allow-jit` qui rend Gatekeeper plus strict ; DEC-343 : interprétés par défaut |

## 12. Plan de tests et de mesures
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)
## 13. Écarts, risques, questions ouvertes
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)
## 14. Découpage en lots
[031-api-commandes-reglages-tests-et-lots.md](031-api-commandes-reglages-tests-et-lots.md)

## 15. Précisions après validation

Aucune à ce jour. Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de
promesse repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
