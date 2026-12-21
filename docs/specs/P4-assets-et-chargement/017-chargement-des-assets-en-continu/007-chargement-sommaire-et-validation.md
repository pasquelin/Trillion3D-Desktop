# Design — Le chargement des assets en continu : lecture des blocs, chargement des paquets, résidence, étage froid, contenu téléchargé

| | |
|---|---|
| **Chantier** | P4 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (réponses du mainteneur DEC-336, DEC-338 et la précision DEC-342 reportées le même jour) |
| **Specs d'entrée** | `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/001-etude-reference.md` (en entier, §14 à §16 compris) ; études `002-…` à `006-…` du même dossier (état de l'art du 2026-11-18, mis à jour le 2026-12-18) ; brief `docs/specs/P4-assets-et-chargement/000-presentation-du-chantier/001-chantier-assets.md` ; étude voisine `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/001-etude-reference.md` (frontière du format, §3.3 de la partie 008) |
| **Crates concernées** | `t3dd_io` (couche 2), `t3dd_streaming` (couche 3) ; lots de raccord dans `t3dd_metal_bridge`, `t3dd_renderer`, `t3dd_editor` ; trois crates-frontière neuves demandées (`t3dd_uring_bridge`, `t3dd_directstorage_bridge`, `t3dd_zstd_c_bridge`, §10) |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (mémoire, pression, pools, journal) ; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` ; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (géométrie dense, parties 013 à 016) ; en parallèle : le design de `018-registre-et-preparation-des-assets/` (à écrire), qui possède le format des paquets |

Sources de ce design, lues le 2026-12-18 : la spec et les cinq études ci-dessus en entier ; les
décisions DEC-142, DEC-148, DEC-167, DEC-214, DEC-295, DEC-313, DEC-320, DEC-323, DEC-327, DEC-328 et
DEC-329, DEC-331, DEC-336, DEC-338, DEC-342, DEC-360 (« Choix du mainteneur » des specs, texte dans les specs) ; les
règles `docs/regles/02` à `05` et `07` à `11` ; les designs validés listés ci-dessus, aux sections
citées dans la partie 008 ; les manifestes de `crates/t3dd_io`, `crates/t3dd_streaming`,
`crates/t3dd_asset` (vides : aucune ligne de code) et la table `tools/crates.tsv` ; le manifeste de
l'espace de travail (`Cargo.toml`, clés `blake3`, `ed25519-compact`, `hyper`, `tokio`, `rustix`,
`crossbeam-queue`), et l'API du socle (`BoundedQueue<T>`, `ContentHash`, `core.md` §3.4). Vérifié sur internet le 2026-12-18 (DEC-313) : licences et versions par l'interface
de crates.io (§10) ; état d'`io_uring` sous Android ; mesures publiques récentes de la file
d'entrées-sorties de Metal (§8, « État de l'art »). **Rien ici ne vient du source de l'app de
référence** : les constats sur elle sont ceux de la spec (`STR-F#`, `CL-#`, §4 à §13 de `001-…`).

**L'app de référence est le concurrent à battre, jamais un modèle** (DEC-069, DEC-323). Chaque choix
porte, dans sa partie, une table « elle fait X ; nous faisons Y ; gain attendu ; banc qui le prouve ».
Trois buts dominent : **aucune image bloquée**, **débit maximal du support**, **mémoire bornée**.

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers
sa partie.

| Partie | Contenu |
|---|---|
| [008-exigences-reponses-et-existant.md](008-exigences-reponses-et-existant.md) | 2. Exigences reprises des specs (EX-1 à EX-20, Q-1 à Q-13, questions Q1 à Q4 des études) ; ce qui existe déjà et que ce design réutilise ; la frontière avec la préparation des assets (018) |
| [009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md) | 3. Architecture : vue d'ensemble, crates et propriété des données, module ou socle (DEC-101), une image de bout en bout, petite et grosse machine, table des chemins (DEC-142, DEC-148), « elle fait, nous faisons » |
| [010-lecture-des-blocs-et-decompression.md](010-lecture-des-blocs-et-decompression.md) | 3.7 à 3.15 : `t3dd_io`, la file de lecture, les classes et l'attente bornée, les tampons, les chemins de lecture par plateforme, la décompression (processeur pendant le jeu, carte pendant les chargements), l'intégrité et le chiffrement |
| [011-chargement-des-paquets-et-rechargement.md](011-chargement-des-paquets-et-rechargement.md) | 3.16 à 3.24 : le chargeur de paquets, la clôture connue d'avance, les étapes, la publication sans ramasse-miettes, le déchargement, le chargement bloquant comme erreur nommée, les références imprévues, le rechargement à chaud |
| [012-residence-budget-et-etage-froid.md](012-residence-budget-et-etage-froid.md) | 3.25 à 3.35 : le gestionnaire de résidence unique, le budget qui suit la machine, la priorité, le repos, les textures à deux chemins, les maillages, les sons, la géométrie dense, la détection d'emballement, les traces rejouées, l'étage froid sur SSD |
| [013-contenu-telecharge.md](013-contenu-telecharge.md) | 3.36 à 3.42 : la source téléchargée, les plages fusionnées, les connexions, la reprise, le cache d'installation, l'installation d'avance, la sécurité du transport |
| [014-api-commandes-reglages-et-editeur.md](014-api-commandes-reglages-et-editeur.md) | 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur |
| [015-tests-bancs-risques-et-lots.md](015-tests-bancs-risques-et-lots.md) | 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ouvertes ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design rend disponible en mémoire, au bon moment et dans le budget, ce que le jeu référence. Il
établit, pour toutes les plateformes à égalité (DEC-148) :

- **la lecture des blocs** (`t3dd_io`) : une interface de lecture unique, à file profonde, à classes de
  priorité, à attente bornée, annulable, remplie par le chemin natif de chaque système (T-IO-1, T-IO-8),
  avec le repli par un groupe de fils de lecture partout ;
- **la décompression** des blocs : sur le processeur pendant le jeu, sur la carte graphique pendant les
  chargements, choisie par un microbanc au démarrage sur chaque machine (DEC-329, Q1) ;
- **le chargement des paquets** (`t3dd_streaming`) : demande depuis tout fil, clôture des dépendances
  connue à la cuisson, lectures lancées en un lot, préparation hors de l'image, installation au point de
  service, publication sans ramasse-miettes, déchargement déterministe ;
- **le gestionnaire de résidence unique** (T-IO-9) : textures, maillages, sons, pages de géométrie dense
  sous un seul budget par genre de mémoire, au repos quand rien ne change ;
- **l'étage froid sur SSD**, écrit dès P4 (DEC-329, Q3), après la lecture des brevets (DEC-214) ;
- **le contenu téléchargé pendant le jeu**, complet dans P4 : cache disque, installation d'avance,
  lecture par bloc avec priorité et annulation (DEC-327) ;
- **la primitive du rechargement à chaud d'un asset cuit**, au runtime, par permutation à la frontière
  d'image ; l'orchestration est à `t3dd_cook` (`tools/crates.tsv`) ;
- **les commandes, les événements et les réglages** de tout ce qui précède (règles n°3 et n°4).

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|---|---|
| Format des paquets et des conteneurs, écriture, ordre sur le disque, dictionnaires, clés, signature à l'écriture, registre, cuisson, import | design de `018-registre-et-preparation-des-assets/` (§3.3 de la partie 008 : ce que ce design exige du format) |
| Géométrie dense : format, hiérarchie, parcours, codage de disque | `014-rendu-de-la-scene/`, parties 013 à 016 (validées) ; ce design n'en reprend que la lecture et le budget (partie 012, §3.32) |
| Textures virtuelles : table de pages, rétroaction, échantillonneur | `P10-rendu-avance/031-textures-virtuelles/` ; ce design leur offre un client de résidence (partie 012, §3.29) |
| Lecture d'un son, mélangeur | design audio (P6) ; ce design livre la source de morceaux (partie 012, §3.31) |
| Cellules du monde, partition | design du monde (P6) ; il demande des paquets par ce chargeur |
| Compression neuronale | bloquée (DEC-167) ; le codec reste réservé (T-IO-6) |

**En quoi ce système fait mieux que l'app de référence.** Ce chantier ne change pas l'image (DEC-074) :
C-10 se lit face au C-11 de P3 (`docs/regles/05-criteres-chiffres.md`). Il apporte à C-10 l'absence
d'image bloquée par un chargement et un coût au repos nul ; il apporte à C-11 des textures et des
maillages au bon niveau plus tôt (moins de flou de chargement), mesuré par le compteur d'unités en
retard.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Débit de lecture sur macOS jusqu'à ×2,6 : file profonde (4 à 16 lectures en vol), lectures alignées sur la page lue au démarrage, sans cache du système | `STR-F5` (une lecture de 256 Kio à la fois, un fil) ; calcul de `005-…` §13.1, point 2 (à mesurer) | `bench/io-lecture` (ex-`prep-es-lecture`) : Go/s à profondeur 1 à 16, contre la même lecture à profondeur 1 |
| Aucune image bloquée par un chargement : 99,9e centile du temps d'image streaming allumé ≤ éteint + 0,5 ms | `STR-F2`, `STR-F3`, `STR-F4` ; `CL-1`, `CL-2` | `bench/stream-coupure` (ex-`prep-streaming-coupure`), C-6 |
| Réaction en au plus 2 images entre un changement de vue et la première lecture lancée ; zéro travail au repos | `STR-F12` (cycle d'au moins sept images, travail refait sans changement) | `bench/stream-reaction`, `bench/stream-repos` (C-5) |
| Attente bornée de chaque lecture : 99,9e centile de l'attente de la classe `visible` ≤ son plafond réglé, sous charge saturante | `STR-F17` (deux protections inopérantes), `STR-F20` | `bench/io-file-attente` ; essai `aging_bound_unit_is_milliseconds` |
| Mémoire bornée sans ramasse-miettes : dépassement du budget ≤ une unité, libération au point de service suivant le dernier usage GPU | `STR-F8`, `CL-7` | `bench/stream-pression` (ex-`prep-streaming-pression`) ; essai `unload_is_deterministic` |

## 2. Exigences reprises des specs
[008-exigences-reponses-et-existant.md](008-exigences-reponses-et-existant.md)
### Ce qui existe déjà et que ce design réutilise
[008-exigences-reponses-et-existant.md](008-exigences-reponses-et-existant.md)
### La frontière avec la préparation des assets (018)
[008-exigences-reponses-et-existant.md](008-exigences-reponses-et-existant.md)
## 3. Architecture
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.1 Vue d'ensemble
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.2 Module au choix ou socle (DEC-101)
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.3 Crates, types et propriété des données
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.4 Une image de bout en bout
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.5 Très petite et très grosse machine (DEC-105, DEC-141)
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.6 Table des chemins (DEC-142, DEC-148)
[009-architecture-crates-et-chemins.md](009-architecture-crates-et-chemins.md)
### 3.7 à 3.15 La lecture des blocs et la décompression
[010-lecture-des-blocs-et-decompression.md](010-lecture-des-blocs-et-decompression.md)
### 3.16 à 3.24 Le chargement des paquets et le rechargement à chaud
[011-chargement-des-paquets-et-rechargement.md](011-chargement-des-paquets-et-rechargement.md)
### 3.25 à 3.35 La résidence, le budget et l'étage froid
[012-residence-budget-et-etage-froid.md](012-residence-budget-et-etage-froid.md)
### 3.36 à 3.42 Le contenu téléchargé
[013-contenu-telecharge.md](013-contenu-telecharge.md)
## 4. API publique
[014-api-commandes-reglages-et-editeur.md](014-api-commandes-reglages-et-editeur.md)
## 5. Modèle d'exécution

Aucun fil n'est créé hors de l'ordonnanceur (`ordonnanceur.md` §3.11, `spawn_dedicated`). Aucun travail
de ce système ne tourne dans un nœud de graphe d'image, sauf le calcul de résidence (borné, parallèle,
partie 012 §3.27) et l'installation au lot de service (bornée).

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| dépôt d'une demande de chargement ou de lecture | le fil appelant, n'importe lequel | à la demande | une entrée dans une file multi-producteurs bornée `BoundedQueue<T>` du socle (`t3dd_collections`, `core.md` §3.4, EX-14 de sa spec) ; aucune allocation, aucun verrou ; anneau plein : refus `io.submit_full` rendu à l'appelant, compté |
| répartiteur de lecture | un fil dédié `t3dd-io-dispatch`, classe `io.thread.dispatch_class` (défaut `Prompt`) | réveillé par un dépôt, une fin de lecture ou une échéance d'attente | il possède seul les files par classe (aucun verrou) ; il dort sur l'attente du système quand rien n'est en vol |
| lectures bloquantes (repli) | groupe de fils dédiés `t3dd-io-read-N`, classe `io.thread.read_class` (défaut `Standard`) | une lecture par fil à la fois | un anneau par fil, rempli par le répartiteur |
| lectures natives (Metal IO, `io_uring`, anneau de Windows, DirectStorage, kit) | la file du système ; le répartiteur soumet et récolte | en continu | fins lues par le répartiteur (événement partagé, file de complétion) |
| décompression sur le processeur | tâches de fond en pas (`JobTask`, bande `Deferred`), prises par la famille de service, et par la famille d'image entre deux exécutions (`ordonnanceur.md` §3.13) | dès qu'un bloc lu attend | une tâche par bloc ou par trame ; elle rend la main entre deux blocs (`should_yield`) |
| décompression sur la carte | file de fond de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (`gpu.queue.background`) ou file de calcul | seulement pendant un chargement, par défaut (DEC-329) | fin par événement partagé ou barrière, lue au point de service |
| préparation d'un asset (décodage du format cuit, vérification, création des objets du processeur) | tâches de fond en pas | après la lecture de ses blocs | sortie possédée, rendue par la file de fin |
| installation d'un asset (création des objets du GPU déjà préparés, liens dans le monde, publication) | nœud exclusif du lot de service de la piste (`ordonnanceur.md` §3.12, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.8) | au point de service | budget `stream.install.budget_fraction` de la période d'image ; le reste attend le point suivant |
| calcul de résidence | nœud parallèle du graphe de service, une tranche par client | seulement si une entrée a changé (partie 012, §3.28) | sortie : une liste de demandes triée, déposée dans l'anneau de `t3dd_io` |
| écriture de l'étage froid, téléchargement, installation d'avance | classe de lecture `background` ; écriture par le même groupe de fils | quand la file des classes plus hautes est vide | plafonds de débit réglés |

**Place dans l'enchaînement simulation, rendu, carte (D3).** Le calcul de résidence de l'image N lit la
liste visible publiée par le rendu de l'image N−1 (une image de retard, voulue : aucune attente) et les
vues de l'image N. Les lectures partent dans la même image. Les installations se font au point de
service ; la carte voit une ressource neuve à partir de l'image qui suit la fin de sa copie (barrière
de `gpu.md` §3.9).

## 6. Mémoire

- **Aucune allocation sur le chemin d'une demande** (EX-10, C-2) : les demandes vivent dans des `Pool`
  plats réservés au démarrage (`core.md` §3.3, `PoolLayout::Flat`, `PoolOverflow::Refuse`) ; leurs
  tailles sont des réglages (`io.queue.capacity`, `stream.requests.capacity`).
- **Tampons de lecture** : une réserve de `io.read.buffers` tampons de `io.read.buffer_bytes`, alignés
  sur la page lue au démarrage (`MachineMemoryFacts::page_bytes`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), alloués une fois ; aucun
  tampon par requête, aucun tampon par mip (EX-18).
- **Décodage en place** : un bloc se décode droit dans sa destination (tranche de l'anneau d'envoi de
  `gpu.md` §3.8, tas de streaming, tampon possédé par l'asset) ; un bloc intermédiaire n'existe que pour
  le décodage sur la carte.
- **Tas de streaming du GPU** : des blocs de `stream.gpu.heap_block_bytes`, sous-alloués par
  l'allocateur à deux niveaux de `gpu.md` §3.8 ; marqués « évinçables » (le cas que `gpu.md` §3.8 réserve
  au chargement progressif de P4).
- **Comptes** : chaque octet est porté par un `MemoryAccount` (`io`, `stream.cpu`, `stream.gpu`,
  `stream.cold`, `io.download`) : la mémoire se lit par compte (`memory.status`).
- **Durée de vie** : une donnée GPU retirée n'est rendue qu'après la dernière image en vol qui la lit
  (`gpu.md` §3.8, « durée de vie ») ; une donnée du processeur, au point de service qui suit son dernier
  détenteur. Aucun ramasse-miettes (D1).
- **Au repos** : aucune allocation, aucune lecture, aucun réveil ; une comparaison d'époque par image
  (partie 012, §3.28).
- **Sous pression** : l'étape `trim` du module (`core.md` §6.4) rend les unités au-delà du budget
  réduit, puis les blocs libres des réserves ; elle ne parcourt aucun cache sous pression critique au-delà
  de ce que la consigne d'Apple admet (`006-…` §17 : réduire les caches neufs, ne pas parcourir les
  anciens dans le gestionnaire de pression) : le parcours se fait au lot de service suivant, borné.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun ramasse-miettes : un asset vit tant qu'un compte de détenteurs n'est pas nul ; à zéro, il entre dans la liste des non tenus et part au point de service quand le budget le demande ou après `stream.unref_keep_ms` ; la mémoire GPU part après les images en vol (partie 011, §3.20). Données de jeu par poignées générationnelles, ni `Rc` ni `Arc`. | essai `unload_is_deterministic` (ordre et image de libération rejoués à l'identique) ; revue : aucun `Rc`/`Arc` dans `t3dd_streaming` |
| D2 | oui | Lecture, décompression, préparation : hors du fil principal, sur l'ordonnanceur ; aucun travail par objet sur un fil unique ; l'installation est bornée au lot de service. | essai `no_loader_work_on_main_thread` ; `bench/stream-coupure` |
| D3 | oui | Une image de retard voulue entre le visible publié et la résidence ; aucune attente entre étages (§5). | revue du graphe de service ; essai `residency_reads_previous_visible_set` |
| D4 | oui | Demandes, tampons, tas réservés au démarrage ; décodage en place ; aucune allocation par mip ni par requête. | essais `submit_allocates_nothing`, `mip_raise_allocates_nothing` (allocateur qui compte, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; C-2 |
| D5 | non | Sans objet : aucune réflexion au runtime ici ; le format cuit se lit sans désérialisation (018). | — |
| D6 | oui | Les pipelines qu'un paquet demande viennent de sa liste cuite (018, T-IO-11) et se préparent à son étape de préparation, avant sa publication ; aucune compilation à l'affichage. | C-3 lu après chargement par `bench/chargement-niveau` |
| D7 | non | Sans objet : ce système ne dessine pas. | — |
| D8 | oui | Copies et décodages sur la carte passent par les files et les coupures de `gpu.md` (§3.9) ; aucune synchronisation écrite à la main ici. | revue ; essai `block_is_written_before_its_slot_is_resident` (repris de la géométrie dense) |
| D9 | non | Sans objet : aucun script. | — |
| D10 | oui | Rechargement à chaud d'un asset cuit au runtime : la primitive de permutation à la frontière d'image est ici, l'orchestration dans `t3dd_cook` (`tools/crates.tsv`, partie 011, §3.23). | `bench/rechargement` (ex-`prep-rechargement`) ; essai `reload_swaps_at_boundary` |
| D11 | non | Sans objet : le mode Play est à P8 ; ce système vit dans le processus du jeu. | — |
| D12 | oui | Le chargeur sert les cellules du monde par les mêmes demandes ; aucune hypothèse d'un seul niveau ; identités de 128 bits. | revue ; essai `many_packages_load_concurrently` |
| D13 | oui | Lecture asynchrone partout, format lu sans désérialisation (018), décompression sur la carte pendant les chargements ; un chargement bloquant est une erreur nommée (DEC-327). | essai `blocking_load_logs_named_error` ; `bench/chargement-niveau` (C-S2) |
| D14 | oui | Deux crates, aucun générique dans leurs API publiques (traits objets, identifiants) ; les chemins natifs en crates-frontière séparées. | revue ; C-1 |
| D15 | oui | Aucune image bloquée ; budget en fraction de période ; dégradation douce avant l'échec ; attente bornée des lectures. | `bench/stream-coupure` (99,9e centile), C-6 |
| D16 | oui | Au repos : aucun calcul de résidence, aucune lecture, aucun réveil du répartiteur (partie 012, §3.28). | `bench/stream-repos` (C-5) ; essai `idle_streaming_does_no_work` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `STR-F1` désérialisation par recopie | le format cuit se lit en place (`zerocopy` pour le chaud, `rkyv` validé pour le riche, 018) ; la préparation ne copie que ce que le GPU doit recevoir | `bench/chargement-niveau` ; revue de 018 |
| `STR-F2` création sans point d'interruption | préparation en `JobTask` en pas, `should_yield` au moins à chaque objet (`ordonnanceur.md` §3.13) ; installation bornée au lot de service, reprise au point suivant | essai `install_respects_budget` |
| `STR-F3` post-initialisation sur le fil de jeu | aucune étape « sur le fil de jeu » : préparation sur l'ordonnanceur, installation au lot de service borné | essai `no_loader_work_on_main_thread` |
| `STR-F4` chargement bloquant courant | permis, mais erreur nommée avec le demandeur, restreint à la clôture, mesuré (DEC-327) | essai `blocking_load_logs_named_error` |
| `STR-F5` E/S macOS à profondeur 1 | groupe de fils `pread` à profondeur réglée par la mesure au démarrage, sans cache du système, aligné ; Metal IO derrière la même interface | `bench/io-lecture` |
| `STR-F6` mappage indisponible sur Mac | le mappage est écarté **par règle**, partout, sur le chemin du streaming (`005-…` §13.5) : aucune différence de plateforme ; la table d'un conteneur se lit une fois en mémoire | `bench/io-mmap` (ex-`prep-mmap-contre-lecture`) |
| `STR-F7` décompression CPU, quatre zones | autant de décodages en parallèle que de travailleurs que l'ordonnanceur donne ; carte pendant les chargements | `bench/codecs-blocs`, `bench/decodage-carte` |
| `STR-F8` déchargement par ramasse-miettes | comptes de détenteurs, libération au point de service | essai `unload_is_deterministic` |
| `STR-F9` pas de rechargement d'un cuit | rechargement par permutation (partie 011, §3.23) | `bench/rechargement` |
| `STR-F10` allocations nombreuses | réserves fixes, essais d'allocation | C-2 |
| `STR-F11` recréation de texture par mip | éparse matérielle là où elle existe ; ailleurs recréation placée dans un tas déjà réservé, copie sur la file de copie, aucun tampon par mip | essai `mip_raise_allocates_nothing` ; `bench/stream-montee-mips` |
| `STR-F12` travail refait sans changement | époques de changement ; rien ne tourne au repos ; réaction ≤ 2 images | `bench/stream-repos`, `bench/stream-reaction` |
| `STR-F13` visibilité par horodatage | liste visible publiée par le rendu (version), plus prédiction par le mouvement, plus traces rejouées | `bench/stream-coupure` (compteur d'unités en retard) |
| `STR-F14` double copie des mips initiaux | décodage droit dans la tranche de l'anneau d'envoi ou dans le tas | essai `first_mips_are_copied_once` |
| `STR-F15` deux chargeurs, deux formats | un seul chargeur (cuit) ; l'éditeur lit la source sans copie optimisée (DEC-329, 018 Q-6) par le même chemin de lecture | revue |
| `STR-F16` réglages dispersés | tous déclarés une fois (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`) | C-9 |
| `STR-F17` aucune protection contre l'inanition | promotion par âge, active par défaut, unité prouvée par essai ; l'ordre par place sur le disque n'est jamais annulé par la protection | essai `aging_bound_unit_is_milliseconds`, `bench/io-file-attente` |
| `STR-F18` aucune classe de service sur Apple | classe de chaque fil par réglage, posée et relue par l'ordonnanceur (`ordonnanceur.md` §3.4) | essai `io_threads_carry_their_class` |
| `STR-F19` signature de bloc non bloquante | un bloc dont l'empreinte diffère n'est jamais livré : la lecture échoue, l'événement `io.integrity_failed` part | essai `corrupt_block_is_never_delivered` |
| `STR-F20` file linéaire sous un verrou | tas par classe à coût logarithmique, possédés par un seul fil, sans verrou | `bench/io-file-attente` (coût par opération) |
| `STR-F21` réglages sans effet | chaque réglage a un essai d'effet (EX-20) | essai `every_setting_has_an_effect` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 009, §3.6).
Identifiants de `docs/regles/03-techniques-de-pointe/00-sommaire.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-IO-1` E/S natives (`io_uring`, DirectStorage avec GDeflate, Metal IO) | MUST | oui | derrière l'interface unique de `t3dd_io` ; repli par fils partout (partie 010) | Metal IO : mesuré ici ; `io_uring`, DirectStorage : conçus sans être mesurés |
| `T-IO-2` formats lisibles sans désérialisation, streaming par priorité de distance et de visibilité | MUST | oui (pour sa part) | lecture en place : 018 ; priorité par taille projetée et visibilité : partie 012 | mesurable |
| `T-IO-6` conteneur à blocs de 64 Kio, un codec par bloc, sans Oodle | MUST | oui (lecture) | lecteur d'étendues (offset, taille, codec) ; bloc de 64 Kio = unité d'adresse ; trame zstd de 1 à 4 blocs (DEC-329, Q2) ; l'écart de la géométrie dense (DEC-320) lu tel quel | mesurable |
| `T-IO-8` interface de lecture unique, file profonde, priorités, annulation | MUST | oui | partie 010, §3.7 à §3.11 | mesuré ici (fils, Metal IO) ; autres conçus |
| `T-IO-9` gestionnaire de résidence unique, budget en millisecondes, texture à deux chemins | MUST | oui (les deux chemins dans `t3dd_streaming`, livrés en P4, DEC-336 ; écart à `tools/crates.tsv` ligne 83, §13.3 de la partie 015) | partie 012 ; deux chemins de texture : éparse matérielle, recréation placée ; la texture virtuelle (P10) en client | éparse Metal : mesurable ici (Apple6 et plus) ; D3D12, Vulkan : conçus |
| `T-IO-10` rétroaction à coût nul au repos | SHOULD | plus tard (P10) | appartient à la texture virtuelle (`031-…`) ; ce design livre l'entrée « demandes du GPU » du client (partie 012, §3.29) et le repos par époques | conçu |
| `T-IO-11` rechargement par poignées, permutation à la frontière, libération par compte d'images | SHOULD | oui | partie 011, §3.23 | mesurable |
| `T-CPU-7` grandes pages pour les gros tas d'assets | SHOULD | oui (réglage éteint) | les tas de streaming du processeur demandent les grandes pages quand `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` les offre (`memory.large_pages`) | conçu ; Apple : sans grandes pages exposées (`T-CPU-7`) |
| `T-RND-8` texture virtuelle à deux chemins dès P4 | SHOULD | oui (pour sa part) | les deux chemins de la texture ordinaire (partie 012, §3.29) ; la table de pages : P10 | éparse Metal mesurable |
| `T-RND-14` compression neuronale | NICE | non | bloquée (DEC-167) ; le codec `reserved_neural` est refusé à la lecture avec un code nommé | — |
| `T-NON-71` ne pas écrire les procédés des brevets du chargement en flux avant leur lecture | — | oui | les lots `io-telechargement` et `stream-etage-froid` attendent la lecture du conseil (DEC-214, DEC-329) ; partie 015 | — |

### État de l'art

Règle : DEC-070, DEC-313. Les études du dossier ont fait la recherche le 2026-11-18 et le 2026-12-18 ;
ce design la reprend, la recoupe et l'a complétée le 2026-12-18 (trois points neufs, marqués ★).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Groupe de fils `pread` sans cache du système, 4 à 8 lectures en vol, alignées sur 16 Kio (Apple) | `005-…` §13.1 : [S76] 2026-05-02, [S77] 2026-12-09, [S79] 2026-10-09 (communauté) | débit ×2,6 au plus contre une lecture à la fois (calcul) ; moins d'images en retard (C-11) | oui | `bench/io-lecture` |
| ★ File d'entrées-sorties de Metal en lot : 23,67 Gio/s (cache chaud) en lot de 16 lectures, contre 6,29 Gio/s en une seule ; sa décompression va à la vitesse du décodeur du processeur | exemples `fast-weight-loader` et `compressed-weight-stream` du module Go `github.com/tmc/apple` (pkg.go.dev ; dernière version v0.7.4 du 2026-12-17, lue au proxy Go le 2026-12-18), M4 Max, macOS 26.6.2 ; `github.com/shunnag/KaitoAccelLab` (2026-11-05) : « l'expansion de MTLIO tourne sur le processeur seul » ; communauté, non recoupé | lot de lectures natif sans copie dans un tampon partagé ; décompression laissée à nos tâches (aucune perte) | oui (en lot, sans sa décompression) | `bench/io-lecture` (Metal IO contre fils, cache froid) |
| DirectStorage 1.4 et GACL 1.2 (zstd sur processeur ou carte ; mélange des textures BCn) | `005-…` §13.2, [S82] 2026-12-01 | 13,7 à 23,5 Go/s disque vers carte avec GDeflate sur carte séparée ; risque de 18 à 25 % sur le 1 % bas pendant le jeu | oui, carte pendant les chargements seulement (DEC-329) | `bench/decodage-carte` (conçu sans être mesuré hors Metal) |
| Diagnostic BypassIO de Windows | `005-…` §13.2, [S92] 2026-11-24 | lecture sans filtres ; diagnostic affiché | oui | `bench/bypassio-etat` (conçu) |
| `io_uring` avec tampons et fichiers enregistrés, sans interrogation | `005-…` §13.3, [S71] 2026-06-30, [S72] 2023-05-31 | file profonde sans cœur bloqué | oui (Linux) | conçu sans être mesuré |
| ★ `io_uring` interdit aux applications Android (filtre seccomp depuis Android 12, d'après `kernel-internals.org` ; règle SELinux « jamais d'inode anonyme pour une application non fiable », d'après AOSP `app_neverallows.te`, [S74] de `005-…` §13.4) ; Linux 7.0 ajoute des restrictions par tâche (CVE-2026-80713 corrigée en 7.1.8) | `005-…` §13.4 [S74] ; `kernel-internals.org/io-uring/security` (lu le 2026-12-18) ; `mustafaerbay.com.tr`, 2026-09-10 ; `libxev` commit `d398cba`, 2026-03-09 | aucun : le repli par fils est la voie Android ; la lecture de l'état au démarrage décide aussi sous Linux | oui (repli obligatoire, essai de création au démarrage) | essai `uring_refused_falls_back_to_threads` |
| Mappage mémoire 2 à 20 fois plus lent qu'une lecture explicite une fois le cache plein | `005-…` §13.5, [S75] CIDR 2022 ; [S76], [S78] | aucun blocage de page, aucun `SIGBUS` | oui (règle : aucun mappage sur le chemin du streaming) | `bench/io-mmap` |
| Décodeurs zstd en Rust : `libzstd-rs-sys` (quelques % sous C), `rusty_zstd` (1,2 à 2,4 fois plus lent que C), `ruzstd` | `005-…` §14.5, [S89] 2026-06-01 et 2026-10-19 ; ★ crates.io lu le 2026-12-18 : `libzstd-rs-sys` sous **BSD-3-Clause**, seulement en préversion `0.0.1-prerelease.2` ; `rusty_zstd` 0.5.2 (2026-12-09, MIT OU Apache-2.0, sans dépendance) | débit de décompression ; moins de cœurs occupés | oui, choisi par banc (DEC-329, Q4) | `bench/codecs-blocs` |
| Décodeurs zstd en Rust récents : `lamelle-zstd` (sortie vérifiée contre libzstd ; noyaux en assembleur et vecteurs choisis à l'exécution sur x86-64 et aarch64 : ×1,15 à ×1,39 de libzstd 1.6.0 sur EPYC 7R13, ×1,08 à ×1,36 sur Graviton3 ; son code portable sûr : ×0,57 à ×0,74 ; images de lames, pas nos données), `shiguredo_zstd` (sans `unsafe`, sans dépendance) ; `petunia-zstd` (MPL-2.0 ; ×0,77 à ×0,98 de libzstd dans la même mesure) | DEC-331 ; `BENCH.md` de `lamelle-zstd` (dépôt `AzAvalon/lamelle-zstd`, relu le 2026-12-18 : AWS m6a.2xlarge et m7g.2xlarge, Rust 1.99.0, un cœur, médiane de 7 tours) ; Trifecta Tech, 2026-06-01 ; crates.io lu le 2026-12-18 (versions du 2026-12-08 et du 2026-12-14) | débit de décompression sans C ; aucun `unsafe` dans notre code (celui de `lamelle-zstd` est interne, comme `zerocopy`) | oui au banc (les deux premiers) ; `petunia-zstd` non (licence) | `bench/codecs-blocs` |
| Préparation sans perte des textures BCn avant zstd (réordonner les champs des blocs) ; GACL 1.2 en étalon | DEC-331 ; Microsoft DirectX blog, 2026-12-01 ([S82]) : jusqu'à −10 % contre zstd seul (chiffre du vendeur) | disque plus petit, donc moins à lire par image | oui, format à nous (018), inversion ici, au banc | `bench/codecs-blocs` (taille après zstd, débit d'inversion, contre GACL) |
| Trame zstd de 1 à 4 blocs logiques (≤ 256 Kio décompressés par requête) | `005-…` §13.6, [S82] | taux de compression meilleur que la trame de 64 Kio, unité d'adresse gardée | oui (DEC-329, Q2) | `bench/codecs-blocs` |
| Le SSD comme étage de mémoire (*Gears of War: E-Day*) | `006-…` §16.1, [S90] 2026-10-01 et 2026-11-14 | environ 1 Go de mémoire utilisable pour quelques Go de SSD (studio) | oui (DEC-329, Q3), après les brevets | `bench/etage-froid` |
| Rejeu de demandes enregistrées avant une coupure de caméra (chez elle : expérimental jusqu'en 5.7) | `006-…` §16.2, [S91] 2026-02-11 | zéro image floue à la coupure | oui, de base | `bench/stream-coupure` |
| Ensembles de résidence de Metal, signal de pression mémoire | `006-…` §17, [S81] ; `gpu.md` §3.2 P-9 | budget qui suit le système, sans parcours sous pression | oui (par `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | `bench/stream-pression` |

### Notions tirées de Trillion3D

Sans objet : le dossier de cette spec ne contient aucune étude de Trillion3D. Le brief cite
`docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md` pour les formats que le web accepte : ce point appartient à 018 et à l'export
(P8).

### Export web

Le moteur natif n'est jamais bridé : c'est l'export qui réduit.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| lecture des blocs par file native | réduite | chemin 1 (Trillion3D) : le chargeur de Trillion3D, les paquets convertis par l'outil d'assets ; chemin 2 (WebGPU) : `fetch` du navigateur derrière la même interface (`ReadPathKind::BrowserFetch`) |
| décompression sur la carte | perdue | décodage par le processeur (WebAssembly) |
| file à classes, attente bornée | gardée | chemin 2 : la même file ; chemin 1 : conversion des priorités, avertissement si une classe n'a pas d'équivalent |
| gestionnaire de résidence | réduite | chemin 2 : gardé, sans éparse matérielle (repli recréation placée) ; chemin 1 : selon Trillion3D |
| étage froid | perdue | le stockage du navigateur n'offre pas le grain voulu ; l'export l'éteint et le dit |
| contenu téléchargé | gardée | c'est le cas normal du web : la source téléchargée sert le chemin 2 |
| rechargement à chaud | perdue | jeu exporté figé |

## 9. Surface de commande
[014-api-commandes-reglages-et-editeur.md](014-api-commandes-reglages-et-editeur.md)
### Réglages
[014-api-commandes-reglages-et-editeur.md](014-api-commandes-reglages-et-editeur.md)
### Dans l'éditeur
[014-api-commandes-reglages-et-editeur.md](014-api-commandes-reglages-et-editeur.md)
## 10. Stack et dépendances

`t3dd_io` dépend de `t3dd_base`, `t3dd_alloc`, `t3dd_collections`, `t3dd_tasks`, `t3dd_journal`,
`t3dd_settings`, `t3dd_command` (aussi pour l'interface asynchrone `StorageBackend`, que `IoStorageBackend` remplit pour l'étape 2 du §3.12 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`), `t3dd_gpu` (destinations de la carte, couche 2 comme lui), et des
crates tierces ci-dessous. `t3dd_streaming` dépend de `t3dd_io`, `t3dd_asset` (lecture du format, 018),
`t3dd_gpu`, `t3dd_frame`, `t3dd_ecs` (poignées dans les composants), et des mêmes crates du socle.

**Choix entre candidates (DEC-102).**

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| décodeur zstd sans C (P4 ; la géométrie dense l'emploie déjà) | `libzstd-rs-sys` : vitesse de C à quelques % ; préversion seulement, `unsafe` interne | `rusty_zstd`, `lamelle-zstd`, `shiguredo_zstd` : Rust pur, sans dépendance (DEC-331) | le banc tranche (DEC-329, Q4 ; DEC-331) ; `ruzstd` (déjà dans l'espace de travail par le rendu) reste le défaut tant que le banc n'a pas parlé |
| décodeur LZ4 | `lz4_flex` 0.14.2 (déjà pris par le rendu, options sûres) | — | — |
| GDeflate sur le processeur | notre codeur et décodeur du lot `flux-gdeflate` du rendu, déplacés dans `t3dd_io` (le design du rendu le prévoit) | `gdeflate` 0.4.1 (lie du C) : refusé | — |
| empreinte d'un bloc | `blake3` (déjà dans l'espace de travail) | — | — |
| signature de la table d'un conteneur | `ed25519-compact` (déjà dans l'espace de travail, signature des paquets de shaders, `gpu.md` §3.14) | — | — |
| chiffrement par bloc | `aes-gcm` 0.11.1 (AES matériel des processeurs ARMv8 et x86-64) | `chacha20poly1305` 0.11.0 | le choix de l'algorithme appartient à l'écriture (018) ; la lecture offre les deux, banc de débit |
| client HTTP pour le téléchargement (partie 013) | `hyper` 1.13 en client (déjà en serveur dans l'espace de travail) + `hyper-util` | — | ajout des options `client`, `http1`, `http2` |
| chiffrement du transport | `rustls` 0.23.49 + fournisseur `rustls-graviola` 0.4.6 (sans C) + `rustls-platform-verifier` 0.7.1 (racines du système) | `ring` et `aws-lc-rs` : refusés par DEC-336 (« `rustls`, sans C ») ; `webpki-roots` : CDLA, refusé (DEC-061) | `rustls` retenu (DEC-336), après `cargo deny` de toute la chaîne |

**Licences, sur toute la chaîne, avec les options retenues** (DEC-061). Lu sur crates.io le 2026-12-18 ;
la chaîne complète se vérifie par `cargo deny` au lot qui ajoute la clé.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `lz4_flex` | 0.14.2 | `std`, `safe-encode`, `safe-decode`, `checked-decode` | MIT | aucune dépendance (rendu, lu le 2026-12-14) | admise (déjà prise) |
| `ruzstd` | 0.9.1 | `std` | MIT | aucune dépendance | admise (déjà prise) |
| `rusty_zstd` | 0.5.2 | défaut (sans dépendance) | MIT OU Apache-2.0 | aucune | admise, au banc |
| `lamelle-zstd` | 0.1.0 | défaut (décodeur seul) | MIT OU Apache-2.0 | aucune dépendance (crates.io, 2026-12-18) | admise, au banc |
| `shiguredo_zstd` | 2026.1.0 | défaut | Apache-2.0 | aucune dépendance ; sans `unsafe` (README) | admise, au banc |
| `petunia-zstd` | 0.1.2 | — | **MPL-2.0** | aucune | **refusée** (DEC-061) ; hors du banc, même pour un banc (DEC-338) |
| `libzstd-rs-sys` | 0.0.1-prerelease.2 | décompression | BSD-3-Clause | à lire au lot | admise si la chaîne passe ; préversion : **jamais livrée** (DEC-336) ; au banc seulement, livrable à sa version stable |
| `blake3` | 1.8.7 (clé de l'espace de travail) | `std` | CC0-1.0 OU Apache-2.0 | dans la liste blanche (clé existante) | admise |
| `ed25519-compact` | 2.6.1 (clé existante) | aucune | MIT | dans la liste blanche | admise |
| `aes-gcm` | 0.11.1 | `aes`, `alloc` éteinte | Apache-2.0 OU MIT | famille RustCrypto, à lire au lot | admise sous réserve du lot |
| `chacha20poly1305` | 0.11.0 | — | Apache-2.0 OU MIT | famille RustCrypto | admise sous réserve du lot |
| `hyper` | 1.13.1 | `client`, `http1`, `http2` | MIT | `h2`, `http`, `httparse`… : à lire au lot | admise sous réserve du lot |
| `hyper-util` | 0.1.22 | `client-legacy`, `tokio`, `http1`, `http2` | MIT | idem | admise sous réserve du lot |
| `rustls` | 0.23.49 | sans fournisseur par défaut | Apache-2.0 OU ISC OU MIT | `rustls-webpki` (ISC), `subtle`, `zeroize` | admise (DEC-336), sous réserve de `cargo deny` |
| `rustls-graviola` | 0.4.6 | — | Apache-2.0 OU ISC OU MIT-0 | `graviola` (même licence) ; assembleur en `core::arch`, `unsafe` interne | admise (DEC-336), sous réserve de `cargo deny` |
| `rustls-platform-verifier` | 0.7.1 | — ; **jamais sur `wasm32`** : la clé est héritée sous `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` (le web lit par `fetch`) | MIT OU Apache-2.0 | `security-framework` (Apple), `jni` (Android), `rustls-native-certs` (Unix), `windows-sys` ; `webpki-root-certs` (CDLA, refusé) **seulement** sous `cfg(target_arch = "wasm32")` (dépendances lues sur crates.io le 2026-12-18), donc jamais tiré, signalé par 028 | admise (DEC-336), sous réserve de `cargo deny` |
| `io-uring` | 0.7.17 | — | MIT OU Apache-2.0 | `libc`, `bitflags` | admise, dans la crate-frontière seulement |
| `zstd` (version C) | 0.14.5 | défaut : `zstd-sys` 2.2.0+zstd.1.6.0 **compilé par `cc`**, sur toutes les plateformes, comme le C tiers que `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` admet déjà (DEC-233 : `mimalloc`, `blake3`) ; ni bibliothèque précompilée, ni `pkg-config` | BSD-3-Clause | `zstd-safe` 8.4.0 (BSD-3-Clause), `zstd-sys` (**BSD-3-Clause AND BSD-2-Clause**, les deux dans la liste blanche de `deny.toml`, lignes 27 et 28, lu le 2026-12-18), `cc` (MIT OU Apache-2.0) | admise dans `t3dd_zstd_c_bridge` ; **livrée dans le jeu si elle gagne le banc** (DEC-336) |
| `windows` | 0.101.0 (famille déjà tirée par `gdt-cpus`) | `Win32_Storage_FileSystem` (anneau d'E/S) | MIT OU Apache-2.0 | dans la liste blanche | admise, dans la crate-frontière seulement |

Aucune dépendance de streaming n'est sous GPL, LGPL, MPL ou CDLA. `memmap2` n'est **pas** employée
(aucun mappage, §7).

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_metal_bridge` (existe ; lot `io-metal`, fichiers neufs `src/io/**`) | file d'entrées-sorties de Metal (`MTLIOCommandQueue`, `MTLIOFileHandle`, `MTLIOCommandBuffer`, événement partagé) | `objc2-metal` 0.3.2 (lu le 2026-12-18) : les appels portent des octets, des tailles et une synchronisation marqués `unsafe` (`003-…` §2.8, [S68]) ; aucune enveloppe sûre trouvée | la frontière Metal existe déjà (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` §10) ; une seconde frontière Metal doublerait la propriété des objets natifs | créer la file, ouvrir un fichier, encoder `load_buffer`, `load_texture`, `load_bytes`, valider, annuler, lire l'état |
| `t3dd_uring_bridge` (neuve) | `io_uring` du noyau Linux, par la crate `io-uring` 0.7.17 | `compio` 0.19.2 (MIT, lu le 2026-12-18) : porte l'`unsafe` lui-même, mais impose son exécuteur un fil par cœur, contraire à l'ordonnanceur unique (`07-conventions-rust.md` : aucun fil hors de l'ordonnanceur) ; `rustix` 1.1.6 : ses appels `io_uring` restent `unsafe` ; `io-uring` : chaque soumission est `unsafe` ([S23]) | aucune enveloppe sûre compatible avec un répartiteur à nous | créer l'anneau (et lire son refus), enregistrer tampons et fichiers, soumettre une lecture, récolter, annuler |
| `t3dd_zstd_c_bridge` (neuve ; sa **décompression** est livrée dans le jeu si elle gagne le banc, DEC-336 ; sa **compression** `compress_to` sert le cuiseur de 018 et reste donc **même si la décompression perd**, hors du jeu livré (option `encode`, éteinte dans les builds du jeu, prise par `t3dd_cook`) ; demande de 018, partie 009 §2.8 ; 018 appelle, ce design fournit) ; lot `io-zstd-c` ; sa ligne de `tools/frontieres-autorisees.txt` est **demandée** à l'agent qui conduit (DEC-086) | libzstd 1.6.0 (C), par la crate `zstd` 0.14.5 et `zstd-sys` compilé par `cc` sur toutes les plateformes (la forme que `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` admet pour le C tiers, DEC-233) | DEC-083, recherche du 2026-12-18 sur crates.io et dans les dépôts : cinq décodeurs en Rust existent (`ruzstd`, `rusty_zstd`, `lamelle-zstd`, `shiguredo_zstd`, `libzstd-rs-sys`, lus §10) ; ils **sont** la solution sans C ; la version C est demandée par DEC-329 Q4 et livrée si elle gagne (DEC-336) | aucune piste en Rust n'est la bibliothèque C elle-même : DEC-329 la nomme ; la crate `zstd` offre une API sûre : **aucun `unsafe` dans notre crate**, la frontière n'existe que pour isoler le C compilé | `decompress_to(dst, src, dict)` (une trame), `decoder_with_dict(dict)` ; sous l'option `encode` : `compress_to(dst, src, level, dict) -> Result<usize, ZstdError>` (une trame ; paramètres figés pour l'identité des octets : `nbWorkers` = 1, aucune option dépendante de la machine ; mise à jour du dossier DEC-083 du 2026-12-18 : aucun codeur zstd en Rust ne donne les octets de libzstd à niveau égal — `rusty_zstd` et `shiguredo_zstd` codent à leur façon, `lamelle-zstd` et `ruzstd` décodent seulement ou à niveaux rapides ; la cuisson reproductible de 018 veut un codeur unique, celui-ci) ; sous l'option `prefix` (demande D-11 de 023, prise par son module `update`, livrée avec lui) : `decompress_with_prefix(dst, src, prefix, window_log_max)` et, sous `encode`, `compress_with_prefix(dst, src, prefix, level, window_log)` (la référence de préfixe de libzstd, offerte par la crate `zstd` : aucun `unsafe` chez nous) ; rien d'autre |
| `t3dd_directstorage_bridge` (neuve, Windows et Xbox) | DirectStorage 1.4 (bibliothèque chargée au lancement, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` table `[file_to_gpu]`) et l'anneau d'E/S de Windows | `windows` 0.101 : appels COM `unsafe` ; aucune crate sûre de DirectStorage trouvée (recherche « directstorage rust crate safe », 2026-12-18) | interface COM seule | fabrique, file, requête vers tampon, vers texture, état BypassIO, statut ; anneau : créer, soumettre, récolter |

Les crates tierces à `unsafe` interne admises : `zerocopy`, `graviola` (transport, DEC-336),
`libzstd-rs-sys` (si le banc le prend) ; chacune est une dépendance publiée, testée par son auteur,
comme `zerocopy` (`003-…` §2.3).

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Un fil unique de chargement qui crée et désérialise (comme l'app de référence) | simple, ordre garanti | `STR-F2`, `CL-1` : un paquet lourd occupe le fil ; un fil de moins pour la machine ; nos tâches en pas prennent tous les cœurs libres |
| Graphe de dépendances bâti à l'exécution, attentes transitives répétées | aucune donnée de plus à la cuisson | coût par paquet, cycles à l'exécution ; la clôture cuite (EX-5) le supprime |
| Mappage des fichiers de conteneurs (interdit par règle, DEC-336) | zéro copie apparente | 2 à 20 fois plus lent une fois le cache plein, blocages de page, `SIGBUS`, `unsafe` ([S75]) |
| Décompression sur la carte par défaut pendant le jeu | débit brut | perte de 18 à 25 % sur le 1 % bas sur une partie des cartes ([S83]) ; DEC-329 |
| Décompression intégrée de Metal IO (format `.mtlio` propre) | moins de code | ★ va à la vitesse du décodeur du processeur (mesures de 2026-11 et 2026-12, communauté), impose une variante du conteneur (écart à T-IO-6), interdit zstd ; nos tâches font aussi bien sans variante |
| Pool de textures à 70 % de la mémoire graphique | valeur éprouvée | c'est la valeur de l'app de référence (`006-…` §18) ; elle ignore la pression du système et les autres processus ; notre budget lit celui que le système donne |
| Cycle de calcul en tranches sur plusieurs images | lisse le coût | sept images de latence et travail au repos (`STR-F12`) ; nos époques ne recalculent que ce qui change |
| Recréer une texture par mip avec un tampon temporaire par mip | portable | `STR-F11` ; nos deux chemins s'en passent |
| Trier les lectures par place sur le disque toujours | utile sur disque à plateau | sur SSD la place compte peu dès 4 lectures en vol ([S76]) ; DEC-327 : réglage choisi par banc |
| Interrogation d'`io_uring` (`SQPOLL`) et passage direct NVMe | millions de lectures par seconde | brûle des cœurs que le rendu veut ([S71], `005-…` §13.3) |
| Une file d'attente par niveau de priorité avec un seul verrou | structure connue | `STR-F20` ; nos tas par classe sont possédés par un seul fil |
| Abaisser la priorité seulement à la hausse | simple | `CL-15` ; EX-16 exige la baisse |
| Livrer un bloc dont l'empreinte diffère avec un événement | souple | `STR-F19`, EX-17 |
| `petunia-zstd` au banc des décodeurs (DEC-331 l'y nomme) | décodeur Rust pur récent | licence MPL-2.0, hors liste blanche (DEC-061) : la règle « licences lues d'abord » l'écarte ; DEC-338 : hors du banc |
| Garder notre format de préparation des textures quand GACL le bat nettement | moins de dépendance à un format d'un autre | DEC-338 : si GACL bat nettement notre format au banc, on prend le format de GACL (MIT), que DirectStorage inverse aussi |
| `webpki-roots` pour les racines du transport | sans dépendance du système | licence CDLA, refusée (DEC-061) |
| `ring` ou `aws-lc-rs` pour le transport chiffré | fournisseurs par défaut de `rustls` | ils compilent du C : refusés |
| Un étage froid seulement par crochet, sans code en P4 | moins de risque | DEC-329 : écrit dès P4 (choix du mainteneur) |
| Variante du conteneur par plateforme | ce que fait la géométrie dense sous Apple (DEC-320) | aucun gain mesuré sans la décompression de Metal IO ; un seul conteneur partout (T-IO-6) ; l'écart de la géométrie dense reste le sien |

## 12. Plan de tests et de mesures
[015-tests-bancs-risques-et-lots.md](015-tests-bancs-risques-et-lots.md)
## 13. Écarts, risques, questions ouvertes
[015-tests-bancs-risques-et-lots.md](015-tests-bancs-risques-et-lots.md)
## 14. Découpage en lots
[015-tests-bancs-risques-et-lots.md](015-tests-bancs-risques-et-lots.md)

## 15. Précisions après validation

Aucune à ce jour. Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de
promesse repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet ; aucun point grave.
