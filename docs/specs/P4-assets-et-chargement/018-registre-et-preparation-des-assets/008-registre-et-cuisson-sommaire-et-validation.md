# Design — Le registre et la cuisson des assets : identité, index, surveillance, import, cuisson incrémentale et reproductible, caches, paquets livrés, rechargement, vignettes, traductions

| | |
|---|---|
| **Chantier** | P4 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 |
| **Specs d'entrée** | `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/001-etude-reference.md` (en entier, §14 à §16 compris) ; études `002-…` à `007-…` du même dossier (état de l'art du 2026-12-18) ; brief `docs/specs/P4-assets-et-chargement/000-presentation-du-chantier/001-chantier-assets.md` ; design brouillon voisin `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` et ses parties `008-…` à `015-…` (exigences F-1 à F-17, primitive `stream.replace`, frontière de la partie 008 §2.5) |
| **Crates concernées** | `t3dd_asset` (couche 3, bibliothèque : identités, format des paquets et des conteneurs, contrat par type) ; `t3dd_cook` (couche 5, outil : programme de cuisson `t3dd-cook`, index, surveillance, actions, magasin, cache d'équipe, livraison ; module `cook_link` des hôtes de développement ; vue de l'index pour l'éditeur) ; `t3dd_import` (couche 5, outil : programme d'import `t3dd-import`) ; une crate-frontière neuve demandée : `t3dd_texture_encode_bridge` (§10) ; le FBX se lit en Rust pur (`fbx-rs`, aucune frontière) ; lots de raccord dans `t3dd_editor` |
| **Designs dont celui-ci dépend** | `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (identités, `ContentHash`, `t3dd_user_folders`, `t3dd_process_transport`) ; `…/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; `…/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` ; `…/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` (forme résolue §3.17, `AssetRef` §3.10, `DocumentResolver`) ; `…/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (travaux longs, `job.progress`, `job.cancel`, sujets d'événements) ; `…/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` ; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (calcul sur la carte pour l'aperçu) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` (chaîne de compilation, cache des travaux, `notify` 9.0.0) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (`t3dd_geometry` : paquets, niveaux, hiérarchie) ; `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md` (navigateur, collections) ; en parallèle : le design brouillon de `017-chargement-des-assets-en-continu/` |

Sources de ce design, lues le 2026-12-18 : la spec et les six études ci-dessus en entier ; les
décisions DEC-145, DEC-167, DEC-295, DEC-298, DEC-313, DEC-323, DEC-327 à DEC-329, DEC-331,
DEC-332, DEC-334, DEC-336, DEC-338, DEC-342 (précision sur `AssetHandle`) et DEC-344 (C et C++ par `cc`, astc-encoder épinglé au commit du RDO, HDR en BC6H et ASTC HDR, programme de cuisson actif 30 min, `compress_to` fourni par 017) (« Choix du mainteneur » des specs, texte de DEC-323 et suivantes dans
les specs) ; les règles `docs/regles/02` à `05` et `07` à `11` ; les
designs ci-dessus, aux sections citées dans la partie 009 ; les manifestes vides de
`crates/t3dd_asset`, `crates/t3dd_cook`, `crates/t3dd_import` ; le code de `ContentHash`
(`crates/t3dd_collections/src/content_hash.rs`) et d'`AssetId` (`crates/t3dd_base/src/id.rs`) ;
`tools/crates.tsv` ; le manifeste de l'espace de travail (`Cargo.toml` : clés `blake3`, `rkyv`, `png`,
`gltf`, `ktx2`, `basis-universal`, `ed25519-compact`, `hyper`, `meshopt`). Vérifié sur internet le
2026-12-18 (DEC-313) : versions et licences par l'interface de crates.io (§10) ; dernières versions
d'astc-encoder et de Basis Universal par l'interface de GitHub ; l'arrivée du RDO dans astc-encoder
(★ §8) ; la licence de `bc7enc_rdo` (fichier `LICENSE` du dépôt) ; les licences de `rusty_dds`, `imgio` et `fbx-rs` (interface de GitHub et de crates.io) ; les brevets du RDO des textures et du choix de mode du BC7 (recherche du 2026-12-18, §8 « Brevets cherchés »).
**Rien ici ne vient du source de l'app de référence** : les constats sur elle sont ceux de la spec
(`AST-F#`, `CL-#`, flux 1 à 8) et des chiffres qu'Epic publie (étude `004-…` §1).

**L'app de référence est le concurrent à battre, jamais un modèle** (DEC-069, DEC-323). Chaque choix
porte, dans sa partie, une table « elle fait X ; nous faisons Y ; gain attendu ; banc qui le prouve ».
Trois buts dominent : **une cuisson à vide en temps quasi constant**, **un incrémental vrai** (seul ce
dont la sortie change se propage), **un éditeur qui n'attend jamais**.

## Parties du document

Le texte de ce design est rangé en parties ; cette tête garde le titre, la table, les sections tenues
par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers
sa partie.

| Partie | Contenu |
|---|---|
| [009-exigences-reponses-et-existant.md](009-exigences-reponses-et-existant.md) | 2. Exigences reprises (EX-1 à EX-46), réponses aux questions (Q-1 à Q-24, Q1 à Q6 des études), réponses aux exigences F-1 à F-17 de 017 ; ce qui existe déjà et que ce design réutilise ; qui possède quoi avec 017 ; ce que les autres designs attendent de celui-ci |
| [010-architecture-programmes-crates-et-chemins.md](010-architecture-programmes-crates-et-chemins.md) | 3.1 à 3.7 : vue d'ensemble, les trois programmes, crates et types, propriété des données, module ou socle, petite et grosse machine, table des chemins, « elle fait, nous faisons » |
| [011-identite-index-et-surveillance.md](011-identite-index-et-surveillance.md) | 3.8 à 3.17 : identité et fichier d'identité, nom lisible, renommage, index unique et ses vues, requêtes, événements, balayage, règle de la même seconde, surveillance par plateforme, fichier en cours d'écriture, dossiers protégés et volumes réseau, collections |
| [012-cuisson-actions-magasin-et-reproductibilite.md](012-cuisson-actions-magasin-et-reproductibilite.md) | 3.18 à 3.28 : action et clé, traces et coupure précoce, durabilité, travailleurs hermétiques, magasin local, éviction, cache d'équipe, classes de déterminisme, mode vérifié, livraison incrémentale (DEC-332), « pourquoi recuit ? », cuisson à la volée, rechargement à chaud ; 3.28.1 : règles de validation écrites par le projet |
| [013-format-des-paquets-et-conteneurs.md](013-format-des-paquets-et-conteneurs.md) | 3.29 à 3.38 : paquet, conteneur, table, étendues, recherche en temps constant, clôture, ordre sur le disque, compression, chiffrement, signature, table de développement, paquet de démarrage, manifeste, registre embarqué, préparation des textures (format), contrat par type |
| [014-cuiseurs-import-textures-et-traductions.md](014-cuiseurs-import-textures-et-traductions.md) | 3.39 à 3.50 : import par un seul chemin hors processus, import Alembic (3.39.1), graphe neutre et recette, réimport, textures à trois niveaux, encodeurs et RDO, maillages, scènes, sons, polices, traductions, vignettes, cuiseurs des autres chantiers |
| [015-api-commandes-reglages-et-editeur.md](015-api-commandes-reglages-et-editeur.md) | 4. API publique ; 9. Surface de commande ; Réglages ; Dans l'éditeur |
| [016-tests-bancs-risques-et-lots.md](016-tests-bancs-risques-et-lots.md) | 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ouvertes ; 14. Découpage en lots |

## 1. Objectifs et non-objectifs

Ce design fait passer le contenu d'un projet de sa forme **source** (fichiers des outils de création,
documents du moteur) à sa forme **cuite** (paquets lisibles sans désérialisation, rangés en
conteneurs), et garde cette correspondance vivante pendant que la personne édite. Il établit, pour
toutes les plateformes à égalité (DEC-148) :

- **l'identité** de chaque asset : un numéro de 128 bits invisible, jamais changé, et un nom lisible à
  part (DEC-328, DEC-145), porté par un **fichier d'identité** à côté de la source (partie 011) ;
- **un seul index** des assets, persistant, tenu par le programme de cuisson, lu par l'éditeur en vue
  locale sans attente (DEC-328, partie 011) ;
- **la surveillance des fichiers** avec passage de rattrapage borné, règle de la même seconde,
  attente d'un fichier en cours d'écriture, état visible des dossiers protégés (DEC-295, DEC-332) ;
- **l'import** par un seul chemin, dans des processus à part, avec un graphe neutre et une recette
  gardés avec l'asset (DEC-328, partie 014) ;
- **la cuisson** par paquet, en actions adressées par contenu, avec traces des dépendances captées,
  **coupure précoce** sur la sortie et niveaux de durabilité (partie 012) ;
- **la reproductibilité à l'octet** d'une machine à l'autre, prouvée par un mode vérifié, et la
  **livraison incrémentale** permise quand une cuisson complète de contrôle donne les mêmes octets
  (DEC-328, DEC-332, partie 012) ;
- **le magasin local** des sorties et **le cache d'équipe** par un petit protocole HTTP à nous (DEC-167,
  T-IO-5) ;
- **le format des paquets et des conteneurs** que le chargeur de 017 lit (F-1 à F-17), la préparation
  des textures avant zstd (DEC-331), le registre embarqué et le manifeste du jeu (partie 013) ;
- **les textures** en trois niveaux, dont un aperçu sur la carte, en BC7, BC5, BC4 et ASTC avec RDO
  (DEC-332, DEC-334, partie 014) ;
- **l'orchestration du rechargement à chaud** au-dessus de la primitive `stream.replace` de 017
  (DEC-336, partie 012) ;
- **les vignettes** dans un cache hors paquet, adressé par contenu (DEC-328), et **les traductions** en
  fichiers par langue et par conteneur (DEC-329) ;
- **les règles de validation écrites par le projet** : une règle en Rust par sorte, lancée comme une
  action de la cuisson à l'enregistrement, à la livraison et en intégration continue (partie 012, §3.28.1) ;
- **l'import Alembic** (cache de géométrie, maillage à os ajustés, cheveux) par un lecteur à nous en Rust
  (partie 014, §3.39.1) ;
- **les commandes, les événements, les réglages** de tout ce qui précède (règles n°3 et n°4), et le
  panneau de l'éditeur.

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| Lecture des blocs, décompression, chargement, résidence, inversion de la préparation des textures, étage froid, téléchargement, primitive de permutation | `017-chargement-des-assets-en-continu/` |
| Découpage en paquets de triangles, simplificateur, chaîne de niveaux, hiérarchie de la géométrie dense, codage de disque de la géométrie dense | `014-rendu-de-la-scene/` (validé ; `t3dd_geometry`) : ce design l'appelle à la cuisson, sans le réécrire |
| Compilation des shaders, paquets de shaders signés, inventaire des pipelines | `013-shaders-et-pipelines/` (validé ; `t3dd_shader_build`) : la cuisson l'appelle comme une action |
| Graphe de matière et sa traduction en source Slang | design des matières (`015-eclairage-et-matieres/`) ; ce design en cuit les instances par le contrat commun |
| Contenu des cuiseurs de collision, d'animation, de navigation, de terrain, de cellules du monde, de son encodé | designs de P5 et P6 ; ils branchent leur cuiseur par le contrat par type de ce design (§3.29, partie 013) |
| Navigateur complet, éditeurs d'assets spécialisés, écran des conflits | éditeur complet (P8) ; ce design livre la source de données du navigateur existant et son panneau d'état |
| Format universel des textures pour le web (Basis) et paquets du web | export web (P8, DEC-214) ; ce design réserve le profil de plateforme |

**En quoi ce système fait mieux que l'app de référence.** Ce chantier ne change pas l'image
(DEC-074) : C-10 se lit face au C-11 de P3. Ce design apporte à C-10 des paquets cuits sans travail à
l'image (D13) et des pipelines connus à la cuisson (D6) ; il apporte à C-11 des textures finales avec
RDO dans le même budget disque (plus de qualité à taille égale), mesurées par FLIP et PSNR.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| Cuisson à vide en temps quasi constant : programme de cuisson chaud, ≤ 50 ms à 4 000, 32 000 et 10⁶ assets ; programme froid, ≤ 1 s à 4 000 assets (cible, à mesurer) | 28 s pour Lyra (4 000 paquets), 68 s pour City Sample, 30 min pour Fortnite ; le coût suit le nombre de paquets (étude `004-…` §1.2) ; `AST-F3`, `AST-F4` | `bench/cuisson-vide` : pente du temps selon le nombre d'assets, programme chaud et froid ; plancher : strictement moins qu'Unreal à nombre de paquets égal |
| Incrémental vrai : un changement de source dont la sortie ne change pas rejoue **une** action, zéro en aval ; aucune classe recuite par prudence | 611 000 paquets recuits par un changement typique de Fortnite ; 2 500 paquets de classes non sautables recuits à chaque fois (`004-…` §1.2) ; `AST-F2`, `AST-F3` | `bench/cuisson-coupure-precoce` (actions rejouées = 1) ; `bench/cook-incremental` (brief : durée d'une recuisson après une modification) |
| Livraison incrémentale permise quand une cuisson complète de contrôle donne les mêmes octets ; taux d'identité publié par cuiseur, ARM contre x86-64 | Epic déconseille l'incrémental pour livrer (`004-…` §1.2) ; `AST-F3` | `bench/cuisson-reproductibilite` : 100 % d'identité pour chaque cuiseur de classe « identique » |
| L'éditeur n'attend jamais : aucun import, encodage ou cuisson sur un fil de l'éditeur ; un importeur qui plante n'arrête pas l'éditeur ; texture visible en aperçu sur la carte en quelques millisecondes | `AST-F1`, `AST-F10`, `AST-F20`, `AST-F22` ; « Fast » sur le processeur dans l'éditeur (`005-…` §1) | `bench/import-isole` : aucune image de l'éditeur au-delà de sa cible pendant l'import de 10³ assets ; panne simulée ; `bench/encodeurs-textures` (délai de l'aperçu) |
| Démarrage de l'éditeur sans parcours de l'arbre ; aucun changement perdu en silence sous macOS | reparcours complet à chaque lancement sous macOS, pertes d'événements écartées (`AST-F4`, `AST-F15`, `AST-F19`) | `bench/balayage-demarrage`, `bench/surveillance-pertes`, `bench/date-taille-meme-seconde` |

## 2. Exigences reprises des specs
[009-exigences-reponses-et-existant.md](009-exigences-reponses-et-existant.md)
### Ce qui existe déjà et que ce design réutilise
[009-exigences-reponses-et-existant.md](009-exigences-reponses-et-existant.md)
### Qui possède quoi avec le chargement (017)
[009-exigences-reponses-et-existant.md](009-exigences-reponses-et-existant.md)
## 3. Architecture
[010-architecture-programmes-crates-et-chemins.md](010-architecture-programmes-crates-et-chemins.md)
### 3.1 Vue d'ensemble
[010-architecture-programmes-crates-et-chemins.md](010-architecture-programmes-crates-et-chemins.md)
### 3.2 Module au choix ou socle (DEC-101)
[010-architecture-programmes-crates-et-chemins.md](010-architecture-programmes-crates-et-chemins.md)
### 3.3 à 3.5 Crates, types, propriété ; petite et grosse machine
[010-architecture-programmes-crates-et-chemins.md](010-architecture-programmes-crates-et-chemins.md)
### 3.6 Table des chemins (DEC-142, DEC-148)
[010-architecture-programmes-crates-et-chemins.md](010-architecture-programmes-crates-et-chemins.md)
### 3.8 à 3.17 Identité, index et surveillance
[011-identite-index-et-surveillance.md](011-identite-index-et-surveillance.md)
### 3.18 à 3.28 Cuisson, actions, magasin et reproductibilité
[012-cuisson-actions-magasin-et-reproductibilite.md](012-cuisson-actions-magasin-et-reproductibilite.md)
### 3.29 à 3.38 Format des paquets et des conteneurs
[013-format-des-paquets-et-conteneurs.md](013-format-des-paquets-et-conteneurs.md)
### 3.39 à 3.50 Cuiseurs, import, textures et traductions
[014-cuiseurs-import-textures-et-traductions.md](014-cuiseurs-import-textures-et-traductions.md)
## 4. API publique
[015-api-commandes-reglages-et-editeur.md](015-api-commandes-reglages-et-editeur.md)
## 5. Modèle d'exécution

Trois sortes de processus. Aucun travail de ce système ne tourne sur un fil de l'éditeur ou dans un
nœud du graphe d'image d'un jeu, sauf la lecture des événements de cuisson par le module `cook_link`
(une file bornée lue au lot de service) et la mise à jour de la vue de l'index dans l'éditeur (bornée).

| Travail | Où | Quand | Synchronisation |
|---------|----|-------|-----------------|
| index, surveillance, planification des actions, magasin, cache d'équipe | le **programme de cuisson** `t3dd-cook`, un par projet et par machine (verrou de fichier) ; ses fils viennent de l'ordonnanceur (`t3dd_tasks`, `spawn_dedicated`) | lancé par le premier client (éditeur, `t3dd`, CI) ; vit tant qu'un client est relié, puis `cook.service.idle_exit_s` | les tables de l'index et des actions n'ont qu'un écrivain : le fil `cook-plan` ; les lectures passent par un instantané publié (`SequencedRing`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| fil de surveillance | fil de `notify` 9.0.0 (créé par la bibliothèque, comme dans `t3dd_shader_build`) | à chaque événement du système | il ne fait que déposer un chemin dans une file bornée (`BoundedQueue`) et réveiller `cook-plan` ; aucun travail sur ce fil |
| balayage de rattrapage | tâches de fond du programme de cuisson, au plus `scan.threads` | au démarrage du programme, après une perte signalée, sur un dossier sans événements (période `scan.poll_s`) | lots de résultats rendus par la file de fin à `cook-plan` |
| exécution d'une action (cuiseur) | un **travailleur** : processus `t3dd-cook --worker`, au plus `cook.workers.count` ; relié par le transport commun (`t3dd_process_transport`, `ChildTransport`) | dès qu'une action est prête et qu'un travailleur est libre | le travailleur ne lit que ses entrées (empreintes du magasin), écrit ses sorties dans un dossier de dépôt, rend leurs empreintes ; `cook-plan` vérifie et range |
| traduction d'un fichier source | un **importeur** : processus `t3dd-import`, au plus `import.workers.count` | à un import, un réimport, une source changée | même forme que le travailleur ; une panne n'emporte que lui (`import.translator_crashed`) |
| aperçu d'une texture sur la carte (niveau N0) | travailleur dont l'appareil de calcul est ouvert (`t3dd_gpu`, file de calcul), un seul par machine | à l'import ou au changement d'une texture, si `cook.texture.preview_gpu` | sortie rangée comme toute autre ; jamais partagée |
| vue de l'index dans l'éditeur | l'éditeur, tâche de fond qui applique le journal reçu ; requêtes du navigateur sur l'instantané publié | à chaque lot d'événements `asset.changed` | aucune requête n'attend le programme de cuisson ; un trou dans les numéros recharge l'instantané en fond |
| vignettes 3D | l'éditeur, vue hors écran du rendu, au repos de la vue principale | sous `editor.thumbnails.budget_ms` par image | rendues, puis rangées par `thumb.put` |
| rechargement à chaud | module `cook_link` d'un hôte de développement (éditeur, jeu lancé par l'éditeur) | à l'événement `cook.package_written` | appelle `stream.replace` (017) au lot de service |

**Place dans l'enchaînement simulation, rendu, carte (D3).** Ce système vit hors des images. Dans un
hôte de développement, `cook_link` ne coûte qu'une lecture de file au lot de service ; la permutation
est celle de 017 (partie 011 de 017, §3.23).

## 6. Mémoire

- **Programme de cuisson** : l'index tient en mémoire (environ 160 octets par asset plus les chaînes
  partagées : 10⁶ assets ≈ 200 Mio, à mesurer par `bench/index-assets`) ; il est borné par
  `registry.memory_max_bytes` (règle : un huitième de `memory.allowed_bytes`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; au-delà, les
  étiquettes rares sont relues du disque à la demande, et c'est dit (`registry.memory_spilled`).
- **Travailleurs** : chacun a un plafond `cook.workers.memory_max_bytes` (règle : mémoire permise ÷
  nombre de travailleurs, au moins 2 Gio) ; une action déclare sa mémoire prévue (taille des entrées ×
  facteur déclaré par le cuiseur) ; `cook-plan` ne la lance que si la réserve du travailleur la tient,
  sinon elle attend un travailleur libre (EX-14 : mémoire bornée, sans ramasse-miettes). Un travailleur
  rend sa mémoire à la fin de chaque action (aucun état gardé entre deux actions, sauf ses tables
  d'encodeurs en lecture seule).
- **Magasin** : sur disque, borné par `cook.store.max_bytes` ; éviction par taille et ancienneté
  d'usage (partie 012, §3.23).
- **Éditeur** : la vue de l'index coûte la même taille que l'index (copie publiée, aucune autre) ; les
  vignettes visibles vivent dans un atlas de `editor.thumbnails.atlas_slots` places, réservé une fois.
- **Hôte de développement** : `cook_link` réserve une file de `cook_link.queue_slots` événements ;
  aucune allocation par événement (C-2).
- **Au repos** : aucun fil ne se réveille ; aucun balayage ; aucune écriture (D16).

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun ramasse-miettes : la cuisson n'est pas un graphe d'objets d'éditeur chargés puis collectés (`AST-F1`) ; chaque action reçoit ses entrées par empreinte, rend ses sorties, et son travailleur libère tout à la fin. La poignée d'asset (`AssetHandle`, de `t3dd_ecs`, réexportée) est générationnelle, sans `Rc` ni `Arc`. | essai `worker_holds_nothing_between_actions` ; revue : aucun `Rc`/`Arc` dans `t3dd_asset` |
| D2 | oui | Index, surveillance et planification dans un programme à part ; actions sur N travailleurs ; aucune étape d'import sur un fil de l'éditeur (`AST-F10`, `AST-F20`). | `bench/import-isole` (images de l'éditeur pendant l'import) ; essai `editor_runs_no_import_step` |
| D3 | non | Sans objet : ce système vit hors des images ; le rechargement passe par la permutation de 017. | — |
| D4 | oui | Hôte de développement : `cook_link` sans allocation par événement ; vue de l'index : capacité réservée, doublée hors image. Le programme de cuisson est un outil : ses allocations sont bornées en octets, mesurées, jamais dans une image. | essai `cook_link_allocates_nothing` (allocateur qui compte, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| D5 | oui | Aucune réflexion lourde au runtime : le cuit se lit en place (`zerocopy`, `rkyv` validé) ; les réglages des recettes passent par la réflexion à la compilation (`t3dd_reflect`). | revue ; `bench/cuisson-formats` |
| D6 | oui | Chaque paquet liste ses pipelines (F-14), donnés par la cuisson des matières et des shaders (`t3dd_shader_build` appelé comme action). | C-3 lu par `bench/chargement-niveau` (017) sur un niveau cuit ici |
| D7 | non | Sans objet : ce système ne dessine pas (les vignettes 3D passent par le rendu existant). | — |
| D8 | non | Sans objet : l'aperçu sur la carte passe par le graphe et les files de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` ; aucune barrière écrite ici. | — |
| D9 | non | Sans objet : aucune étape d'import n'est un script ; les étapes de recette sont du Rust (partie 014). | — |
| D10 | oui | Cuisson adressée par contenu, coupure précoce, durabilité, cuisson à vide en temps quasi constant, rechargement à chaud orchestré, aperçu de texture en millisecondes. | `bench/cuisson-vide`, `bench/cuisson-coupure-precoce`, `bench/cook-incremental`, `bench/rechargement` (017) |
| D11 | oui | Un importeur ou un encodeur qui plante n'emporte que son processus (`AST-F22`) ; le travail est rendu en échec nommé, l'éditeur continue. | essai `translator_crash_leaves_editor_running` ; `bench/import-isole` (panne simulée) |
| D12 | oui | Paquets générés (cellules, partitions) par le même contrat : identité dérivée, clôture et ordre calculés à la livraison ; aucun « un seul niveau » supposé. | essai `generated_packages_get_derived_ids` |
| D13 | oui | Le format cuit se lit sans désérialisation (F-1, F-2) ; clôture cuite (F-4) ; registre embarqué lu en place. | `bench/chargement-niveau` (017), `bench/cuisson-formats` |
| D14 | oui | Trois crates à API sans générique (identifiants, traits objets) ; les encodeurs natifs dans des crates-frontière à part, compilées une fois. | revue ; C-1 |
| D15 | oui | Aucun travail de cuisson dans une image d'un hôte ; le rechargement permute au lot de service sous le budget de 017. | `bench/rechargement` (017) : 0 image au-delà de sa cible |
| D16 | oui | Au repos : aucun balayage, aucun réveil, aucune écriture ; « rien n'a changé » = un test de numéro de révision. | essai `idle_service_does_no_work` ; `bench/cuisson-vide` |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `AST-F1` cuisson sur un fil, objets d'éditeur, collectes | actions pures sur N travailleurs, mémoire rendue à chaque action (§6, partie 012 §3.21) | `bench/cmp-cuisson`, `bench/cuisson-vide` |
| `AST-F2` clés à versions écrites à la main, dépendances cachées | clé = empreinte du code du cuiseur (calculée, jamais écrite à la main), des réglages canoniques, des entrées tracées, de la plateforme ; cuiseurs hermétiques (partie 012 §3.18 à §3.21) | essai `cook_fingerprint_follows_source` ; contrôle `cook-hermetic` (§13) |
| `AST-F3` deux incrémentaux, recuisson complète par défaut, liste de classes | un seul mécanisme, actif par défaut, sûr par construction ; un cuiseur sans empreinte calculée n'existe pas (partie 012) | `bench/cuisson-coupure-precoce` ; `bench/cuisson-reproductibilite` |
| `AST-F4` démarrage dominé par le parcours, pas de cache de découverte sous macOS | index persistant sur toutes les plateformes, programme de cuisson qui reste vivant, balayage groupé en fond (partie 011 §3.13) | `bench/balayage-demarrage` |
| `AST-F5` verrou unique sur le registre | un écrivain (`cook-plan`), lecteurs sur instantané publié, sans verrou | essai `queries_never_wait_for_writer` |
| `AST-F6` identité liée au chemin, redirecteurs | identité de 128 bits dans le fichier d'identité ; renommer ne touche aucun référent (partie 011 §3.8) | essai `rename_touches_no_referrer` |
| `AST-F7` rechargement par parcours du tas | poignées et permutation (017) ; événement émis seulement si la sortie change | `bench/rechargement` (017) |
| `AST-F8` identifiant de paquet par empreinte du nom | identité aléatoire de 128 bits, collision testée à la création (EX-17) et à la livraison | essai `duplicate_id_refused_at_creation` |
| `AST-F9` sauvegarde qui attend les shaders | la cuisson d'un paquet référence les pipelines par empreinte ; la compilation est une action à part, en parallèle | revue ; `bench/cmp-cuisson` |
| `AST-F10`, `AST-F20` import sur le fil de jeu | importeurs hors processus, aucune étape sur un fil de l'éditeur | `bench/import-isole` |
| `AST-F11` copie optimisée des sources pour l'éditeur | aucune (DEC-329) : le format source se lit sans conversion | revue |
| `AST-F12` configuration du cache dispersée | réglages déclarés une fois (`t3dd_settings`), valeur effective et origine lues par `setting.get` (EX-45) | C-9 |
| `AST-F13` événements sans abonnement hors processus | sujets d'événements de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` (`asset.changed`, `cook.*`, `watch.*`) | parité des commandes (C-8) |
| `AST-F14` sortie décrite par chaque type | un contrat commun par type (partie 013 §3.38) ; rapport de cuisson par asset (EX-23) | essai `cook_report_lists_inline_streamed_optional` |
| `AST-F15`, `AST-F19` surveillance macOS sans pertes traitées | événements spéciaux jamais filtrés ; relecture bornée ; racine surveillée (partie 011 §3.14) | `bench/surveillance-pertes` ; essai `rescan_flag_triggers_bounded_rescan` |
| `AST-F16` hachage complet des sources | date et taille, règle de la même seconde, empreinte seulement en cas de doute (DEC-295, DEC-332) | `bench/date-taille-meme-seconde` |
| `AST-F17` navigateur lourd sur le fil de l'interface | requêtes sur l'instantané local en fond ; résultats par lots (partie 015, « Dans l'éditeur ») | essai `browser_query_off_ui_thread` |
| `AST-F18` donnée de texture recopiée dans chaque paquet | une sortie existe une fois dans le magasin ; la table de développement la désigne en place (partie 013 §3.35) | essai `dev_table_points_into_store` |
| `AST-F21` deux chemins d'import | un seul chemin (DEC-328) | revue |
| `AST-F22` traducteur tiers dans le processus de l'éditeur | importeurs en processus à part par défaut et toujours | essai `translator_crash_leaves_editor_running` |
| `AST-F23` chaîne source dans chaque paquet | le paquet ne garde que (espace de noms, clé) ; les textes vivent dans les fichiers par langue (partie 014 §3.48) | essai `cooked_text_holds_no_source_string` |
| `AST-F24` premier morceau d'un son hors paquet | premier morceau dans le paquet par défaut (DEC-329) | essai `first_sound_chunk_inline_by_default` |
| `AST-F25` instance de matière sans parent, repli silencieux | parent manquant = erreur de cuisson nommée (`cook.parent_missing`) | essai `missing_parent_fails_cook` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table des chemins (partie 010, §3.6).
Identifiants de `docs/regles/03-techniques-de-pointe/00-sommaire.md`.

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-IO-2` formats lisibles sans désérialisation, adressés par contenu | MUST | oui (écriture) | paquets à disposition fixe (`zerocopy`), données riches `rkyv` validées, actions adressées par contenu (parties 012, 013) | mesurable |
| `T-IO-3` identité indépendante du chemin, 128 bits, index reconstruit, collision testée | MUST | oui | fichier d'identité, index reconstructible depuis les fichiers d'identité (partie 011) | mesurable |
| `T-IO-4` cuisson hermétique vérifiée, BLAKE3, identique sur ARM et x86-64 | MUST | oui | travailleurs qui ne lisent que par empreinte ; contrôle de conformité des crates de cuiseurs ; mode vérifié (partie 012) | ARM mesuré ici ; x86-64 par la CI |
| `T-IO-5` cache à deux niveaux, protocole HTTP à nous, rempli par la CI | SHOULD | oui | magasin local ; cache d'équipe en forme de carte d'actions et stockage par contenu (partie 012 §3.24) | mesurable (serveur local du banc) |
| `T-IO-6` conteneur à blocs de 64 Kio, codec par bloc, sans Oodle | MUST | oui (écriture) | étendues alignées sur 16 Kio, trames zstd de 1 à 4 blocs (DEC-329), LZ4, GDeflate (partie 013) | mesurable |
| `T-IO-7` textures natives BC ou ASTC avec RDO, encodeurs sous licence admise | MUST | oui | BC7, BC5, BC4 avec RDO (`bc7enc_rdo`), ASTC avec RDO (astc-encoder) par pont natif (DEC-332, DEC-334, partie 014) | mesurable |
| `T-IO-11` rechargement par poignées, liste de pipelines écrite à la cuisson | SHOULD | oui (orchestration et F-14) | `cook_link` appelle `stream.replace` ; événement seulement si la sortie change | mesurable |
| `T-DOC-7` format cuit choisi en P4 sur mesures | SHOULD | oui | `bench/cuisson-formats` (blocs bruts alignés, `rkyv`, `bitcode`, `wincode`, `postcard`) sur de vraies scènes résolues ; `rkyv` en défaut jusque-là | mesurable |
| `T-EDI-10` index persistant, instantané immuable, vignettes en fond, projet utilisable avant la fin de l'indexation | MUST | oui | partie 011 ; vignettes en partie 014 §3.49 | mesurable |
| `T-CAO-1` import glTF 2.0 et OpenUSD | MUST | oui | importeurs `gltf` et `usd` (`openusd` 0.9.0, MIT) dans `t3dd-import` | mesurable |
| `T-AUD-5` transcodage au cook, segments audio dans le conteneur | MUST | pour sa part | contrat des morceaux et premier morceau dans le paquet ici ; codeur Opus : design audio (P6) | conçu |
| `T-UI-10` localisation (Fluent, ICU4X) | SHOULD | pour sa part | fichiers par langue et par conteneur (partie 014 §3.48) ; lecture des messages : `t3dd_ui` | mesurable |
| `T-WEB-15` textures universelles pour le chemin 2 du web | MUST (P8) | plus tard (P8) | profil de plateforme `web` réservé ; cuiseur Basis écrit par l'export | — |
| `T-MON-7` cuisson par cellule, clé de contenu des règles | MUST (P6) | pour sa part | mêmes actions, même cache ; paquets générés (partie 013 §3.29) | conçu |
| `T-RND-14` compression neuronale | NICE | non | exclue (DEC-332, DEC-334) : aucun codec neuronal écrit ; le code réservé du conteneur reste refusé à la lecture (017) | — |

### État de l'art

Règle : DEC-070, DEC-313. Les études du dossier ont fait la recherche le 2026-12-18 ; ce design la
reprend, la recoupe le même jour par l'interface de crates.io et de GitHub, et la complète de trois
points neufs (★).

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Planificateur suspensif + traces constructives + coupure précoce (« Cloud Shake ») | Mokhov, Mitchell, Peyton Jones, *Build systems à la carte*, JFP 2020-04-21 (étude `003-…` [B1]) | cuisson à vide en O(changements) | oui | `bench/cuisson-vide`, `bench/cuisson-coupure-precoce` |
| Niveaux de durabilité (Salsa) : une requête qui ne lit que des entrées durables n'est pas revalidée | Salsa 0.29.0 (crates.io, 2026-12-16) ; M. Kladov, « Durable Incrementality », 2023-07-24 (`003-…` [B14]) | « rien n'a changé » = un test de révision | oui (le modèle, pas la crate : étiquetée expérimentale, valeurs en mémoire) | `bench/cuisson-vide` |
| Carte d'actions + stockage par contenu, BLAKE3 dans REAPI, vérification de complétude | dépôt `bazelbuild/remote-apis` (`003-…` [B6]) ; bazel-remote, éviction par taille et ancienneté (`003-…` [B8]) | cache d'équipe remplaçable par un serveur ouvert | oui (forme) | `bench/cuisson-cache` |
| Reproductibilité à grande échelle : 93 % à l'octet malgré le bac à sable (Nix 2024) | Malka, Zacchiroli, Zimmermann, 2026-05-22 (`003-…` [B11]) | preuve qu'il faut un mode vérifié, pas seulement l'hermétisme | oui | `bench/cuisson-reproductibilite` |
| astc-encoder invariant à l'octet entre compilateurs et processeurs ; version 5.7.1 | dépôt Arm, `Docs/Building.md` ; publication 5.7.1 du 2026-11-03 (interface de GitHub, lue le 2026-12-18) | cache d'ASTC valable entre ARM et x86-64 | oui | `bench/encodeurs-textures` (identité M2 Max contre x86-64) |
| ★ RDO de l'ASTC dans astc-encoder (« LZ-RDO », drapeau `ASTCENC_FLG_USE_LZ_RDO`, `lz_rdo_lambda`, 20 conseillé en départ, 10 ou moins pour les normales ; LDR seulement) | J. Olick, « LZ-RDO lands in ARM's astc-encoder », 2026-11-17 ; PR #776 et #781 du dépôt Arm ; en-tête public du codec dans le dépôt Arm (branche principale, lue le 2026-12-18) ; **pas encore dans une version publiée** | taille après zstd plus petite à qualité visible égale (C-11 à taille égale) | oui : ASTC avec RDO (DEC-334), astc-encoder épinglé au commit qui porte le RDO (DEC-344) ; brevets : §8 « Brevets cherchés » | `bench/encodeurs-textures` (taille après zstd, FLIP, PSNR, identité à l'octet avec RDO : à mesurer) |
| bc7e (Apache-2.0) et RDO du BC par `bc7enc_rdo` (MIT au choix, `bc7e.ispc` sous Apache-2.0) | dépôts `BinomialLLC/bc7e`, `richgel999/bc7enc_rdo` (fichier `LICENSE` lu le 2026-12-18) | BC7, BC4, BC5 avec RDO sans Oodle | oui | `bench/encodeurs-textures` |
| Encodeur BC7 analytique (bc7f), sur la carte en 0,147 ms pour 1024² (RTX 4070, test tiers) | Basis Universal, wiki « Analytical Real-Time Encoders » ; shader.jp, 2026-12-12 (`005-…` [T4]) | aperçu N0 en millisecondes | en partie : l'aperçu sur la carte est retenu, à **mode fixe** (encodeur à nous en Slang) ; le choix du mode par modèle d'erreur est écarté (« Brevets cherchés » ci-dessous) | `bench/encodeurs-textures` (délai N0 sur Metal) |
| Lecteur FBX en Rust pur `fbx-rs` 0.1.4 (MIT OU Apache-2.0, 2026-11-02), « vérifié contre ufbx » (identique sur 340 fichiers, 2,2 fois les instructions d'ufbx) ; ufbx : 6,8 s contre 159 s pour le SDK propriétaire sur 2 Go (M4 Max, banc tiers) | crates.io et dépôt `Tavrin/fbx-rs` (licence lue le 2026-12-18) ; A. Pranckevičius, `test-fbx-parsers`, 2025-05-08 (`005-…` [T11]) | import sans C ni `unsafe` ; panne isolée | oui | `bench/import-isole` (temps contre les chiffres publiés d'ufbx) |
| `getattrlistbulk` sous macOS : −38 à −42 % de CPU d'un balayage | bootandy/dust#649, 2026-11-09 ; rbox-core, 2026-07-12 (`006-…` [W6]) | balayage plus court | plus tard : après `bench/balayage-demarrage` (il demande une crate-frontière) | `bench/balayage-demarrage` |
| Règle de la même seconde de Git (« racy git ») | documentation `racy-git` ; deux anomalies de novembre 2026 (`006-…` [W7]) | aucun faux « inchangé » | oui (DEC-332) | `bench/date-taille-meme-seconde` |
| Démon de surveillance : 0,59 s pour 10⁶ fichiers, mais perdant sous 4 100 fichiers | GitHub Blog, 2022-06-29 ; banc `riftri`, 2026-10-08 (`006-…` [W4]) | démarrage indépendant de la taille | oui (programme de cuisson vivant, DEC-332) | `bench/balayage-demarrage` |
| ★ redb passe en version 5.0.1 (2026-12-02, MIT OU Apache-2.0 ; dépendance `libc` seulement, options `log`, `uuid`) | crates.io, lu le 2026-12-18 (l'étude citait 4.4.0) | écritures atomiques de l'index sans format à nous | au banc contre l'instantané + journal à nous | `bench/index-assets` |
| ★ `openusd` 0.9.0, lecteur USD en Rust (MIT, 2026-11-20) | crates.io, lu le 2026-12-18 | import USD sans C++ (T-CAO-1) | oui | essai d'import sur des scènes publiques |
| Travailleurs d'import hors processus, 25 % des cœurs (Unity) | documentation « Parallel Import » (`004-…` [M4]) | éditeur réactif pendant l'import | oui (défaut à mesurer) | `bench/import-isole` |
| Matérialisation différée : l'éditeur lit la sortie en place dans le magasin | Buck2, « Deferred Materialization » (`003-…` [B2]) | pas de copie vers un dossier cuit | oui | essai `dev_table_points_into_store` |
| Restauration par clonage (`clonefile`, `FICLONE`) | crate `reflink-copy` 0.1.34 (crates.io, 2026-12-05, MIT OU Apache-2.0) | export et paquetage sans copie sur APFS, btrfs, XFS | oui (option), au banc | `bench/cuisson-cache` |
| Découpage par contenu (FastCDC) pour le cache d'équipe | crate `fastcdc` 5.0.0 (MIT, crates.io lu le 2026-12-18) | envoi des seuls morceaux changés | non pour la première version : une sortie compressée change tout son voisinage ; essai au banc seulement | `bench/cuisson-cache` |
| Compression neuronale des textures | étude `005-…` §7 ; DEC-332, DEC-334 | — | non (décision) | — |
| ★ Validation comme action à part, qui ne retarde pas les sorties (« validation actions ») | <https://bazel.build/extending/rules>, section « Validation Actions », lue le 2026-12-19 | règles du projet revalidées seulement sur ce qui change, hors de l'éditeur | oui (partie 012, §3.28.1) | `bench/validation-assets` |
| ★ Alembic 1.8.13 (BSD-3-Clause, 2026-12-12) ; `ogawa-rs` 0.4.0 (2023-04-14, lecture partielle) | <https://github.com/alembic/alembic> (fichier `LICENSE.txt`, version lus le 2026-12-19) ; crates.io, lu le 2026-12-19 | import des caches, des grooms, des maillages animés sans C++ lié | oui : lecteur Ogawa à nous en Rust, bibliothèque C++ en outil de test externe (partie 014, §3.39.1) | `bench/import-alembic` |
| ★ Décomposition en peau lisse à os rigides (SSDR) ; Dem Bones d'Electronic Arts (BSD-3-Clause) | Le et Deng, SIGGRAPH Asia 2012 ; <https://github.com/electronicarts/dem-bones>, lus le 2026-12-19 | un cache animé joué comme un personnage à os, mémoire bornée | oui (partie 014, §3.39.1, `as = skinned`) | `bench/import-alembic` (erreur en mm) |

### Brevets cherchés (DEC-332)

DEC-332 : « on n'emploie jamais une technique brevetée ; on peut s'en inspirer pour faire mieux par une
autre voie ». Recherche du 2026-12-18 sur les bases publiques des brevets (USPTO, Google Patents,
Patentscope), une ligne par technique. Les revendications sont lues en mots simples ; un doute part au
conseil en brevets avant le lot qui écrit la technique (comme T-NON-71 pour 017).

| Technique | Brevets ou demandes relevés | Ce que disent leurs revendications | Voie retenue ici | Garde |
|-----------|-----------------------------|------------------------------------|------------------|-------|
| RDO du BC (BC7, BC4, BC5) | US 12,725,311 B2 (Sony, délivré le 2026-09-01) ; demande US 2024/0378756 (Nintendo, publiée le 2024-11-14) | Sony : stocker des blocs BC7 en mode 6 avec des indices de moindre précision, choisie par débit et distorsion, puis les **transcoder** vers le BC7 standard au chargement. Nintendo : encoder chaque bloc de plusieurs façons, découper les flux en morceaux contigus de tailles variables, **détecter les collisions** entre ces morceaux, former des **chaînes de correspondance** et choisir les meilleures par un hyperparamètre | blocs **BC standard** écrits tels quels, aucun format réduit ni transcodage au chargement (hors de Sony) ; RDO par la transformation de réduction d'entropie de `bc7enc_rdo` (module `ert`, publié sous MIT en 2021, avant le dépôt de Nintendo en 2023) : fenêtre glissante sur les blocs déjà écrits, substitution d'octets dans un bloc, coût distorsion + λ × octets estimés ; aucune recherche de collisions entre morceaux de tous les candidats, aucune chaîne | lecture des revendications par le conseil avant le lot `registre-cuisson-encodeurs-natifs` ; si un doute reste, `cook.texture.bc_rdo` passe à faux par défaut et le RDO du BC attend l'avis |
| RDO de l'ASTC (LZ-RDO d'astc-encoder) | même demande US 2024/0378756 (Nintendo) ; US 10,075,716 B2 (affinage des poids en parallèle) | voir ci-dessus ; US 10,075,716 : affiner en parallèle un indice de poids et ses voisins dans une grille réduite | astc-encoder épinglé (DEC-344) : histoires de valeurs récentes par déplacement en tête pour les extrémités et les poids, substitution d'extrémités et greffe de poids, coût distorsion pondérée + λ × bits estimés (description de son auteur, 2026-11-17) ; pas de collisions entre morceaux de tous les candidats ; l'affinage des poids d'astcenc est séquentiel par bloc | même lecture par le conseil ; repli : ASTC sans RDO, dit au rapport |
| Encodeur BC7 « analytique » (choix du mode par un modèle d'erreur) | demande US 2026/0030798 (« Efficient compression mode selection for BC7 texture encoding », publiée le 2026-01-29) ; demandes US 2025/0014231 et WO 2025/014616 (choix du mode par apprentissage), US 2025/0014226 (choix de partition par gradients) | choisir le mode BC7 d'un bloc en **modélisant trois erreurs** (projection, quantification des extrémités, quantification des indices) et en prenant la plus petite somme ; ou par un modèle appris ; ou la partition par gradients | **aucune sélection de mode par modèle d'erreur** dans l'aperçu N0 : un **mode fixe** par usage (BC7 mode 6 pour la couleur, mode 5 si opacité ; BC4, BC5 par extrémités minimum et maximum ; ASTC 4×4 une partition, un plan), extrémités sur l'axe principal, un affinage ; ce sont des encodeurs rapides publiés de longue date ; le N0 perd un peu de qualité, ce que le niveau suivant rattrape | essai `preview_uses_fixed_mode` ; lecture par le conseil avant le lot `registre-cuisson-textures` |
| Ajustement d'os à une déformation (import Alembic `skinned`) | US 9,928,663 B2 (Technische Universiteit Delft, priorité 2015-07-27), **éteint faute de paiement** selon Google Patents (lu le 2026-12-19) | optimiser les articulations d'un squelette par échantillonnage de poses | algorithme publié de Le et Deng (2012) ; aucune revendication active relevée | lecture par le conseil avant le lot `registre-cuisson-import-alembic` |
| Préparation des textures avant zstd (`bcn_v1`) | — (aucun relevé) ; GACL de Microsoft publié sous MIT (DEC-331, DEC-338) | — | séparation sans perte des octets par position dans le bloc ; aucun format réduit | — |

### Notions tirées de Trillion3D

Sans objet comme étude : le dossier de cette spec ne contient aucune étude de Trillion3D. Le brief
de P4 en tire deux notions, que ce design reprend :

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Compilateur d'assets en Rust, déterministe, à cache adressé par contenu (brief P4, « Notions ») | retenu, et dépassé : coupure précoce, durabilité, mode vérifié ARM contre x86-64, livraison incrémentale (partie 012) | `bench/cuisson-reproductibilite` |
| L'export web a besoin des sources triangulées (brief P4) | retenu : la sortie triangulée de l'import (charge de maillage du graphe neutre) reste dans le magasin et se désigne par empreinte ; l'export la demande par `cook.output.get` | essai `triangulated_source_kept_for_export` |

### Export web

Le moteur natif n'est jamais bridé : c'est l'export qui réduit.

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| index, surveillance, import, cuisson | gardée | elles tournent sur la machine de la personne ; l'export appelle la cuisson pour le profil `web` |
| textures BC et ASTC | réduite | chemin 2 : format universel (Basis) par un cuiseur de l'export (DEC-214) ; chemin 1 : formats de l'outil d'assets de Trillion3D |
| conteneurs, clôture, ordre | réduite | chemin 2 : unités adressées par contenu, manifeste lisible sans système de fichiers (T-WEB-16) ; chemin 1 : conversion par l'outil d'assets |
| chiffrement des conteneurs | perdue | le navigateur reçoit des unités en clair ; l'export le dit |
| rechargement à chaud | perdue | jeu exporté figé |
| traductions par langue | gardée | mêmes fichiers, servis comme unités |

## 9. Surface de commande
[015-api-commandes-reglages-et-editeur.md](015-api-commandes-reglages-et-editeur.md)
### Réglages
[015-api-commandes-reglages-et-editeur.md](015-api-commandes-reglages-et-editeur.md)
### Dans l'éditeur
[015-api-commandes-reglages-et-editeur.md](015-api-commandes-reglages-et-editeur.md)
## 10. Stack et dépendances

`t3dd_asset` dépend de `t3dd_base`, `t3dd_collections`, `t3dd_scene` (couche 1 : `DocumentKey`, pour la conversion avec `AssetId`), `t3dd_ecs` (couche 1 : la poignée `AssetHandle` réexportée, DEC-338, DEC-342), `t3dd_io` (couche 2 : le type d'étiquette `Conditioning`, un seul pour les deux designs), `t3dd_gpu_words` (formats de texture),
`zerocopy`, `rkyv` (clé existante), et, sous son option `write`, de `ed25519-compact`, `aes-gcm`,
`chacha20poly1305`. `t3dd_cook` dépend de `t3dd_asset`, `t3dd_tasks`, `t3dd_settings`, `t3dd_command`,
`t3dd_journal`, `t3dd_process_transport`, `t3dd_user_folders`, `t3dd_scene` (forme résolue,
`DocumentResolver`), `t3dd_geometry`, `t3dd_shader_build` (option `compile`, la chaîne des shaders),
`t3dd_gpu` (aperçu sur la carte, option `preview_gpu`), `notify`, `file-id`, `redb` (au banc), `hyper`
(cache d'équipe), et de la crate-frontière `t3dd_texture_encode_bridge`. `t3dd_import` dépend de
`t3dd_asset`, `t3dd_process_transport` et des lecteurs ci-dessous.

**Choix entre candidates (DEC-102).**

| Besoin du moteur (et le chantier où il arrive) | Candidate A | Candidate B | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|-------------|-------------|-----------------------------------------------|
| persistance de l'index (P4, P8 : 10⁶ assets) | instantané immuable + journal, format à nous (aucune dépendance) | `redb` 5.0.1 (B-arbre, transactions) | le banc `bench/index-assets` tranche ; l'interface `IndexStore` (trait objet) cache le choix |
| surveillance (P4) | `notify` 9.0.0 (déjà admise par le design des shaders) | `notify-debouncer-full` 0.8.0 | nos règles (compaction, événements spéciaux, appariement) sont écrites au-dessus de `notify` : B ne sert pas |
| identifiant de fichier (appariement des renommages) | `file-id` 0.2.3 (API sûre ; Windows par `windows-sys`) | `std::os::unix::fs::MetadataExt` (Unix seulement) | A sous Windows, B ailleurs |
| ASTC avec RDO (P4) | astc-encoder (C++, Apache-2.0), par pont natif (DEC-332) | `astcenc-rs` 0.2.0 : licence Unlicense seule, hors liste blanche | aucun |
| BC7, BC4, BC5 avec RDO (P4) | `bc7enc_rdo` (C++, MIT au choix) et `bc7e.ispc` (Apache-2.0), par pont natif | `intel_tex_2` 0.5.0 (MIT OU Apache-2.0, noyaux ISPC précompilés par `ispc_rt` 2.0.4) | B porte BC6H (textures HDR, DEC-344) ; le banc compare les deux pour le BC7 |
| lecture des images | `png` 0.18.1 (clé existante), `zune-jpeg` 0.5.17, `exr` 1.74.3 (BSD-3-Clause, sans `unsafe`), `ktx2` 0.5.0 (clé existante), `ddsfile` 0.6.0 | `zune-png` 0.5.3 | le banc d'import choisit le lecteur PNG |
| lecture des modèles | `gltf` 1.4.1 (clé existante), `tobj` 4.0.5, `openusd` 0.9.0 | FBX : `fbx-rs` 0.1.4 (Rust pur, MIT OU Apache-2.0) ; `ufbx` par pont natif refusé (DEC-083 : une voie sans `unsafe` existe) | FBX : `fbx-rs` est jeune (0.1.4) ; si son banc d'import échoue, la question revient avec la mesure |
| lecture des sons sources | `hound` 3.5.1 (WAV), `claxon` 0.4.3 (FLAC) | `symphonia` : MPL-2.0, refusée (DEC-061, DEC-167) | — |
| clonage de fichiers | `reflink-copy` 0.1.34 | copie | option `cook.store.clone` |
| codeur zstd à la cuisson | libzstd par `t3dd_zstd_c_bridge` (crate-frontière de 017), `compress_to` (option `encode`, jamais dans le jeu livré), accordé par DEC-344 | — | sans elle, aucun codeur zstd sûr de qualité égale n'existe en Rust pur sous licence admise (les candidats de 017 sont des décodeurs) |
| transport du cache d'équipe | `hyper` 1.13.1 (clé existante en serveur), client et serveur | — | — |

**Licences, sur toute la chaîne, avec les options retenues** (DEC-061). Lu sur crates.io le
2026-12-18 ; la chaîne complète se vérifie par `cargo deny` au lot qui ajoute la clé.

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `notify` | `=9.0.0` | défaut (`macos_fsevent`) | CC0-1.0 | contrôlée par le design des shaders (« licenses ok », 2026-12-14) | admise (déjà prise) |
| `file-id` | 0.2.3 | défaut, sans `serde` | MIT OU Apache-2.0 | `windows-sys` (MIT OU Apache-2.0) | admise |
| `redb` | 5.0.1 | sans `log` ni `uuid` | MIT OU Apache-2.0 | `libc` | admise, au banc |
| `zerocopy` | 0.8.66 | `derive` | BSD-2-Clause OU Apache-2.0 OU MIT | `zerocopy-derive` (même licence) | admise (déjà prise par 017) |
| `rkyv` | 0.8.18 | `bytecheck` | MIT | `bytecheck`, `rancor`, `munge`… : à lire au lot | admise sous réserve du lot (clé existante) |
| `aes-gcm`, `chacha20poly1305` | 0.11.1, 0.11.0 | défaut | Apache-2.0 OU MIT | famille RustCrypto | admise sous réserve du lot (mêmes que 017) |
| `ed25519-compact` | 2.6.1 | `random` sous `write` | MIT | `getrandom` (déjà contrôlée) | admise (clé existante) |
| `zune-jpeg` | 0.5.17 | défaut | MIT OU Apache-2.0 OU Zlib | `zune-core` (même licence) | admise |
| `exr` | 1.74.3 | sans `rayon` | BSD-3-Clause | `bit_field`, `half`, `lebe`, `miniz_oxide`, `multiversion`, `smallvec`, `zune-inflate` : à lire au lot | admise sous réserve du lot |
| `ddsfile` | 0.6.0 | défaut | MIT | à lire au lot | admise sous réserve du lot |
| `gltf` | 1.4.1 | sans `image` | MIT OU Apache-2.0 | `gltf-json`, `serde_json`, `byteorder`, `lazy_static` | admise (clé existante) |
| `tobj` | 4.0.5 | sans `async`, sans `tokio` | MIT | options seulement | admise |
| `openusd` | 0.9.0 | sans `mmap` | MIT | `zip`, `logos`, `derive_more`, `strum`, `regex-lite`, `lz4_flex`, `zmij` : à lire au lot ; l'option `memmap2` reste éteinte (DEC-336 : aucun mappage) | admise sous réserve du lot |
| `hound`, `claxon` | 3.5.1, 0.4.3 | défaut | Apache-2.0 | aucune dépendance | admise |
| `skrifa` | `=0.49.0` (clé existante, prise par l'éditeur) | défaut | MIT OU Apache-2.0 | contrôlée par le design de l'éditeur | admise (déjà prise) ; lecture des tables des polices dans l'importeur |
| `reflink-copy` | 0.1.34 | défaut | MIT OU Apache-2.0 | `rustix`, `libc`, `cfg-if`, `windows-sys` | admise |
| `fbx-rs` | 0.1.4 | sans `serde`, `serde_json`, `sha2` | MIT OU Apache-2.0 | `miniz_oxide` (MIT OU Zlib OU Apache-2.0) | admise |
| `intel_tex_2` | 0.5.0 | défaut (objets précompilés) | MIT OU Apache-2.0 | `ispc_rt` 2.0.4 (MIT), `libc`, `num_cpus` | admise, dans `t3dd_texture_encode_bridge` seulement |
| astc-encoder (source C++) | commit épinglé après 5.7.1 (LZ-RDO) | invariance allumée (défaut de son build), aucune option `ISA` non invariante | Apache-2.0 | aucune bibliothèque tierce dans le codec | admise, dans `t3dd_texture_encode_bridge` |
| `bc7enc_rdo` (source C++) | commit épinglé | `rgbcx`, `bc7enc`, `ert`, `rdo_bc_encoder` ; sans `lodepng` (lecture PNG à nous) | MIT (alternative A) ; `bc7e.ispc` Apache-2.0 | aucune | admise, dans `t3dd_texture_encode_bridge` |
| `hyper` | 1.13.1 | `server`, `client`, `http1`, `http2` | MIT | `h2`, `http`, `httparse`… : à lire au lot (comme 017) | admise sous réserve du lot |
| `ktx2` | 0.5 (clé existante) | défaut | Apache-2.0 | à lire au lot | admise (clé existante) ; lecture des conteneurs KTX 2.0 à l'import |
| `basis-universal` | 0.3 (clé existante) | défaut | MIT OU Apache-2.0 | source C++ de Basis Universal (Apache-2.0) : à lire au lot | admise sous réserve du lot (clé existante) ; cuiseur Basis du profil `web`, écrit par l'export web (P8, DEC-214) |

Aucune dépendance de ce design n'est sous GPL, LGPL, MPL ou CDLA. `symphonia` (MPL-2.0) et
`astcenc-rs` (Unlicense seule) sont refusées.

### Frontières non Rust

| Crate-frontière demandée | Bibliothèque enveloppée | Recherche sur le web d'une solution sans `unsafe` (sources, date) | Pourquoi aucune piste trouvée ne convient | Appels enveloppés |
|--------------------------|-------------------------|---------------------------------------------------------------------|--------------------------------------------|-------------------|
| `t3dd_texture_encode_bridge` (neuve, couche 5, jamais dans un jeu ; liée par les travailleurs seuls) ; sa ligne de `tools/frontieres-autorisees.txt` est **demandée** à l'agent qui conduit (DEC-086) | astc-encoder (C++, commit épinglé, invariance allumée), `bc7enc_rdo` (C++ : `rgbcx`, `bc7enc`, `ert`), `intel_tex_2` (objets ISPC précompilés) | DEC-083, recherche du 2026-12-18, sources lues ce jour : <https://crates.io/crates/texture-compressor>, <https://docs.rs/texture-compressor/latest/texture_compressor>, <https://github.com/Remade-With-Rust/rusty_dds>, <https://crates.io/crates/rusty_dds>, <https://github.com/qbart/imgio>, <https://crates.io/crates/imgio>, <https://crates.io/crates/block_compression>, <https://crates.io/crates/astcenc-rs>, <https://crates.io/crates/intel_tex_2>. Encodeurs en Rust pur : `texture-compressor` 0.2.4 (MIT OU Apache-2.0, BC1 à BC7, « déterministe ») : 4 à 20 fois plus lent d'après sa propre doc (`005-…` §5), sans ASTC ni RDO ; `rusty_dds` 0.11.6 (licence **MIT**, lue sur crates.io et sur le dépôt `Remade-With-Rust/rusty_dds` le 2026-12-18 : admise) : ASTC en Rust, 0,3 à 0,4 fois le débit d'astcenc 5.7.1 d'après sa propre mesure (`005-…` §5), et sans le RDO de l'ASTC que DEC-334 demande ; `imgio` 0.2.0 (licence **Apache-2.0 ET MIT**, lue le 2026-12-18 : admise) : portages annoncés de bc7e, bc7f, astcenc 6.0 et Basis 2.50 dans une version 0.2, sans mesure ni essai de conformité publiés, aucune trace du RDO de l'ASTC ; licences admises, **écartés sur le fond** (vitesse, RDO absent, maturité) ; `block_compression` 0.11.0 (MIT, shaders `wgpu` : pas notre couche GPU, sans RDO) ; DEC-332 tranche : pont natif | aucune piste en Rust ne porte l'ASTC avec RDO ni le RDO du BC à la qualité d'astcenc et de bc7enc ; DEC-332 demande le pont natif contre WebAssembly | `astc_encode(image, block, preset, lz_rdo_lambda, out)`, `bc7_encode(image, profile, out)`, `bc4_encode`, `bc5_encode`, `bc_rdo(blocks, format, lambda, out)`, `bc6h_encode` ; rien d'autre ; aucun pointeur hors de la crate |


**Comment le C et le C++ se construisent** : par `cc` dans le script de build de la crate-frontière,
depuis une source épinglée par commit, hors du dépôt (choix du mainteneur, 2026-12-21 : aucun fichier C ou C++ n'entre dans le dépôt, le contrôle de conformité les refuse sans exception ; `mimalloc` le fait déjà ainsi pour le
socle, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/006-workspace-lot-outillage-precisions.md`, §15.27). Le design de 017
écrit au contraire « aucun script de build ne compile de C » pour sa bibliothèque zstd : les deux
lectures se contredisaient ; **DEC-344 tranche** : C et C++ compilés par `cc` dans leur crate-frontière, comme `mimalloc`.

Les crates tierces à `unsafe` interne admises : `zerocopy`, `rkyv`, `redb`, `reflink-copy` (par
`rustix`), `file-id` (par `windows-sys`), `notify` ; chacune est publiée, testée par son auteur, et
offre une interface sûre.

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Cuisson dans le processus de l'éditeur (comme l'app de référence) | un processus de moins | DEC-332 ; l'index et la surveillance mourraient avec la fenêtre ; une panne d'encodeur emporterait l'éditeur (`AST-F1`, `AST-F22`) |
| Encodeurs en WebAssembly (recommandation de l'étude) | identité à l'octet, isolation, aucun `unsafe` | DEC-332 tranche pour le pont natif ; l'isolation vient des travailleurs en processus à part |
| Encodeurs en Rust pur | aucun `unsafe` | 4 à 20 fois plus lents, sans ASTC ni RDO (`005-…` §5) |
| Trace constructive profonde (seules les entrées terminales comptent) | test rapide | aucune coupure précoce (`003-…` §2) : la faute de Godot (`004-…` §3) |
| Salsa comme bibliothèque | coupure précoce et durabilité éprouvées | étiquetée expérimentale, API mouvante, valeurs en mémoire seulement (`003-…` §7) ; on prend le modèle |
| Exécution distante complète (REAPI avec travailleurs distants) | parallélisme d'une ferme | les entrées sont de gros fichiers, une action tient sur une machine (`003-…` §13) ; le cache d'équipe suffit, la forme reste compatible |
| Liste d'autorisation de classes pour l'incrémental | sûr par défaut chez l'app de référence | aucun gain tant que le projet n'autorise rien (`AST-F3`) ; nos cuiseurs sont hermétiques par construction |
| Version de cuiseur écrite à la main | simple | oubliée, contenu périmé (`CL-9`) ; l'empreinte est calculée |
| Fichier d'identité en binaire | lecture plus rapide | illisible dans un diff, mauvaise fusion git (DEC-145) ; TOML canonique comme les scènes |
| Identité dans les métadonnées du système de fichiers (attributs étendus) | invisible | perdue par git, par une archive, par un autre système |
| Historique de FSEvents ou journal NTFS comme source de vérité | rattrapage sans balayage | consultatif (Apple) ou réservé à l'administrateur (`006-…` §2) ; accélérateur seulement, et pas dans la première version |
| Délai d'immobilité seul (3 s) pour un fichier en cours d'écriture | simple | `CL-22` : un export lent est pris trop tôt ; DEC-295 (4) veut taille et date stables, plus le contrôle après lecture |
| Hachage complet de chaque fichier changé de date | sûr | `AST-F16` ; DEC-295 (3) : date et taille, empreinte en cas de doute |
| Copie des sorties vers un dossier « cuit » pour l'éditeur | forme habituelle | double espace disque et temps (`AST-F18`) ; matérialisation différée (`003-…` §3) |
| Format de paquet unique pour source et cuit | un format de moins | DEC-295 (1) : deux états |
| Copie optimisée des sources pour l'éditeur | ouverture plus rapide | DEC-329 : aucune ; le format source se lit sans conversion |
| Éviction par âge seul, sans plafond de taille | défaut de l'app de référence (§6 de la spec) | un disque peut se remplir ; taille et ancienneté (bazel-remote) |
| Découpage par contenu (FastCDC) dans le cache d'équipe dès P4 | envoi de deltas | une sortie compressée change son voisinage ; gain incertain ; au banc seulement |
| Graphe d'import reconstruit à chaque réimport | aucun fichier de plus | DEC-328 : gardé avec l'asset pour réimporter sans relire la source et comparer avec les retouches |
| Vignettes dans le fichier source | une vignette suit son asset | DEC-328 : cache à part ; un paquet source ne grossit pas, une vignette se refait quand sa sortie change |
| Chaîne source gardée avec la clé dans chaque paquet | repli simple | `AST-F23` ; la langue source est un fichier de langue comme les autres |
| Lecteur FBX ufbx par pont natif | le plus éprouvé, le plus rapide publié | `fbx-rs` lit le FBX en Rust pur sous licence admise : DEC-083 n'admet pas un `unsafe` quand une voie sans lui existe |
| Encodeur BC7 analytique qui choisit le mode par un modèle d'erreur, pour l'aperçu | meilleur aperçu à coût égal | voie proche des revendications de la demande US 2026/0030798 ; mode fixe à la place (§8, « Brevets cherchés ») |
| Projet dans Documents, Bureau ou Téléchargements sous macOS | habitude des personnes | DEC-332 : hors des dossiers protégés ; état visible si on force |

## 12. Plan de tests et de mesures
[016-tests-bancs-risques-et-lots.md](016-tests-bancs-risques-et-lots.md)
## 13. Écarts, risques, questions ouvertes
[016-tests-bancs-risques-et-lots.md](016-tests-bancs-risques-et-lots.md)
## 14. Découpage en lots
[016-tests-bancs-risques-et-lots.md](016-tests-bancs-risques-et-lots.md)

## 15. Précisions après validation

Aucune à ce jour. Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de
promesse repasse par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264).

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
