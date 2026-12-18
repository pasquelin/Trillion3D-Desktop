# chargement — 12. Plan de tests et de mesures ; 13. Écarts, risques, questions ; 14. Lots
Index : [chargement](007-chargement-sommaire-et-validation.md)

## 12. Plan de tests et de mesures

### 12.1 Critères et bancs

Machine de mesure du moment : MacBook Pro M2 Max (DEC-148) ; chaque chiffre porte machine, commande et
commit ; ce qui ne tourne pas ici est « conçu sans être mesuré ». Règles de lecture : DEC-103, DEC-130.
Les bancs `prep-*` des études sont repris sous les noms ci-dessous.

| Critère | Comment il est mesuré | Banc ou test | Seuil |
|---------|-----------------------|--------------|-------|
| C-S2 chargement du niveau de référence | de `stream.load` à la première image complète, cache du système vidé, médiane de 5 | `bench/chargement-niveau` | < 2 s (brief) ; publié contre l'app de référence sur la même scène |
| C-3 zéro compilation de pipeline | compteur de `gpu.md` après la fin du chargement | `bench/chargement-niveau` | 0 |
| C-2 zéro allocation | allocateur qui compte, sur 1 000 images avec streaming actif | essais d'allocation ci-dessous | 0 |
| C-5 coût au repos | temps processeur et carte du streaming, scène immobile, 1 000 images | `bench/stream-repos` | aucune tâche, aucune lecture, aucun réveil ; temps sous la résolution de l'horloge |
| C-6 et « aucune image bloquée » | trajet de caméra scripté, textures 8K, 120 Hz : 99,9e centile du temps d'image streaming allumé contre éteint | `bench/stream-coupure` | allumé ≤ éteint + 0,5 ms ; aucun `stream.blocking_load` |
| C-10 avance sur l'app de référence | images par seconde moyenne et 1 % bas sur la traversée | `bench/cmp-traversee` (premier volet, brief) | plancher : strictement plus ; cible : le double ; lu face au C-11 de P3 |
| débit de lecture | Go/s par chemin, profondeur 1 à 16, blocs 256 Kio, 1 et 4 Mio, aligné ou non, avec et sans cache, cache froid, pendant un rendu à 120 Hz, sur chaque SSD présent ; temps processeur par Go | `bench/io-lecture` (ex-`prep-es-lecture`) | publié ; contre la lecture à profondeur 1 (forme de l'app de référence) : gain visé jusqu'à ×2,6 (à mesurer) |
| attente bornée (EX-13) | 99,9e centile de l'attente par classe sous charge saturante ; les trois ordres de file ; coût par opération à 10³, 10⁴, 10⁵ demandes | `bench/io-file-attente` | `visible` ≤ 50 ms (son plafond) ; coût de choix ≤ O(log n) mesuré |
| décodeurs | débit et taille par codec, par décodeur zstd (`libzstd-rs-sys`, `ruzstd`, `rusty_zstd`, `lamelle-zstd`, `shiguredo_zstd`, C en frontière de banc), 1, 2 et 4 blocs par trame, avec et sans dictionnaire, avec et sans préparation des textures (format à nous contre GACL 1.2), BC7, ASTC, géométrie, son, par type de cœur | `bench/codecs-blocs` (ex-`prep-codecs-blocs`, DEC-329, DEC-331) | le plus rapide à licence admise gagne ; taille finale publiée contre GACL |
| décodage sur la carte | même contenu, processeur contre carte, pendant un chargement et pendant un rendu à 120 Hz ; carte intégrée et séparée | `bench/decodage-carte` (ex-`prep-decompression-gpu-contre-cpu`) | Metal : mesuré ici ; ailleurs : conçu |
| mappage | lecture à froid de 8 Go : mappage (1 et 8 fils) contre lecture sans cache ; temps de blocage par page | `bench/io-mmap` (ex-`prep-mmap-contre-lecture`) | confirme ou infirme la règle ; un mappage plus rapide au-delà du bruit rouvre la question au mainteneur |
| BypassIO | état lu et affiché, écart avec et sans | `bench/bypassio-etat` (Windows, conçu) | — |
| réaction | images entre un changement de vue et le dépôt de la demande, et jusqu'à l'affichage | `bench/stream-reaction` | dépôt ≤ 1 image ; affichage publié |
| montée de mips | allocations, copies, temps de carte par mip, éparse contre placé | `bench/stream-montee-mips` | 0 allocation ; éparse sans copie de mips communs |
| pression | pression simulée `warning` et `critical` pendant un trajet ; temps d'image ; unités en retard ; dépassement du budget | `bench/stream-pression` (ex-`prep-streaming-pression`) | aucune image au-delà de la cible ; dépassement ≤ une unité |
| rechargement | délai « fichier cuit écrit → écran » ; images au-delà de la cible pendant la permutation | `bench/rechargement` (ex-`prep-rechargement`) | 0 image au-delà |
| étage froid | mémoire utilisable gagnée, temps de relecture contre recalcul, écritures par jour | `bench/etage-froid` | publié (après brevets) |
| téléchargement | §3.42.2 de la partie 013 | `bench/telechargement` | `visible` jamais derrière une installation |
| module éteint | coût de `stream.enabled = false` et du module absent ; taille du jeu livré avec et sans `io-download`, `stream-cold-tier` | essai `disabled_streaming_costs_nothing` ; mesure de taille | 0 tâche ; taille publiée |

### 12.2 Essais nommés

| Essai | Ce qu'il prouve | Lot |
|-------|-----------------|-----|
| `submit_allocates_nothing` | dépôt, choix, fin sans allocation | `io-socle` |
| `aging_bound_unit_is_milliseconds` | promotion exactement au plafond en ms (EX-13) | `io-socle` |
| `lowering_priority_reorders_queue` | la baisse se répercute (EX-16) | `io-socle` |
| `cancel_keeps_shared_reads` | une annulation ne retire que ce dont personne n'a besoin | `io-socle` |
| `corrupt_block_is_never_delivered` | empreinte, authentification : jamais livré (EX-17) | `io-socle` |
| `container_signature_refused_at_mount` | table mal signée refusée | `io-socle` |
| `io_threads_carry_their_class` | classe posée et relue, refus dit « dégradé » (EX-15) | `io-socle` |
| `uring_refused_falls_back_to_threads` | anneau refusé → repli, dit | `io-uring` |
| `every_path_reads_the_same_bytes` | chaque chemin disponible rend les mêmes octets que le repli | chaque lot de chemin |
| `zstd_decoders_match_reference` | chaque décodeur du banc rend les octets de la bibliothèque de référence | `io-codecs` |
| `conditioning_round_trips` | l'inversion de la préparation des textures rend les blocs BCn d'origine au bit près (vecteurs écrits par 018) | `io-codecs` |
| `decode_runs_on_all_workers` | le parallélisme suit les travailleurs, sans plafond (EX-19) | `io-codecs` |
| `gpu_decode_only_while_loading` | `loading_only` respecté (DEC-329) | `io-decodage-carte` |
| `no_loader_work_on_main_thread` | aucune étape sur le fil principal | `stream-chargeur` |
| `install_respects_budget` | installation bornée, reprise au point suivant | `stream-chargeur` |
| `install_allocates_nothing_in_frame` | aucune allocation dans la fenêtre d'image | `stream-chargeur` |
| `closure_reads_in_one_wave` | toutes les lectures de la clôture déposées au même point | `stream-chargeur` |
| `cycle_component_installs_together` | une composante s'installe d'un bloc | `stream-chargeur` |
| `events_follow_publication_order` | ordre des événements (EX-12) | `stream-chargeur` |
| `blocking_load_logs_named_error` | erreur nommée, demandeur, chaîne (DEC-327) | `stream-chargeur` |
| `soft_reference_never_blocks` | une référence imprévue part en fond (DEC-327) | `stream-chargeur` |
| `unload_is_deterministic` | même déroulé, même ordre de départ (EX-7) | `stream-chargeur` |
| `stalled_request_is_reported` | demande sans progrès dite | `stream-chargeur` |
| `reload_swaps_at_boundary` | poignée inchangée, version +1, ancien après images en vol (EX-8) | `stream-remplacement` |
| `idle_streaming_does_no_work` | repos : compteurs nuls (D16) | `stream-residence` |
| `residency_reads_previous_visible_set` | une image de retard voulue | `stream-residence` |
| `budget_overshoot_is_one_unit` | dépassement borné | `stream-residence` |
| `pressure_lowers_target` | pression → cible baissée, hystérésis | `stream-residence` |
| `thrash_raises_bias_and_reports` | emballement détecté, dégradation dite | `stream-residence` |
| `mip_raise_allocates_nothing` | aucun tampon par mip (EX-18), sur les deux chemins | `stream-textures` |
| `first_mips_are_copied_once` | `STR-F14` | `stream-textures` |
| `sparse_and_placed_show_same_texels` | les deux chemins montrent les mêmes texels | `stream-textures` |
| `install_cache_survives_crash` | journal rejoué après un arrêt | `io-telechargement` |
| `failing_host_is_set_aside` | score de santé | `io-telechargement` |
| `cold_block_corrupt_is_refetched` | étage froid vérifié | `stream-etage-froid` |
| `disabled_streaming_costs_nothing` | module éteint sans coût | `stream-chargeur` |
| `every_setting_has_an_effect` | EX-20 : une ligne par réglage de la partie 014 | chaque lot, pour ses réglages |

**Exemple exécutable** : `examples/p4-assets` (brief) — importer, cuire (018), monter, charger par
`stream.load`, lire l'état, voir les mips monter, modifier la source, voir le rechargement, le tout par
commandes ; ce design en livre la moitié « chargement » (lot `stream-exemple`).

## 13. Écarts, risques, questions ouvertes

### 13.1 Écarts

| Écart | À quoi | Coût | Décision demandée |
|-------|--------|------|-------------------|
| Le mappage n'est pas « utilisable sur macOS » : il est écarté partout, par règle | lettre d'EX-3 | aucun mesuré ; `bench/io-mmap` le vérifie | accepter la règle (question 4) |
| L'outil de conteneurs (EX-14) n'est pas dans ce design | EX-14 | aucun : il est à 018 | — (frontière, partie 008 §2.5) |
| La décompression de Metal IO n'est pas employée | lettre de T-IO-1 (« Metal IO ») : la lecture l'est, la décompression non | aucun attendu (★ §8 de la tête) ; `bench/io-lecture` le vérifie | — |
| `T-IO-10` (rétroaction) n'est pas livrée ici | SHOULD du chantier | appartient à la texture virtuelle (P10) | — |
| HTTPS attend la question 3 ; le lot livre HTTP avec intégrité signée | DEC-327 (« complet ») | confidentialité des métadonnées seulement | question 3 |

### 13.2 Risques

| Id | Risque | Moyen de le lever |
|----|--------|-------------------|
| R-1 | Un brevet du chargement en flux (US 2024/0335746, US 10,987,579, et ceux de l'étage froid) couvre un mécanisme écrit ici | lots `io-telechargement` et `stream-etage-froid` gardés jusqu'à la lecture du conseil (DEC-214, DEC-329) ; revue du design après |
| R-2 | Metal IO, en lot, bat le groupe de fils sur une machine et perd sur une autre | le choix est par machine (calibration), pas par plateforme |
| R-3 | Le décodeur zstd le plus rapide est une préversion (`libzstd-rs-sys`) ou la version C | DEC-329 dit « le plus rapide à licence admise gagne » ; exiger une version stable, ou garder la version C au banc, n'y est pas : questions 8 et 9 au mainteneur |
| R-4 | Les tuiles éparses de Metal coûtent plus à lier que la recréation placée pour de petites textures | `bench/stream-montee-mips` ; `stream.path.force` et un seuil de taille par réglage si le banc le demande (une précision dans le texte du design, DEC-322) |
| R-5 | 018 refuse une exigence `F-#` | question au mainteneur ; ce design ne choisit pas pour 018 |
| R-6 | Les sources communautaires sur macOS (S76 à S79, ★) se trompent | tous les défauts qui en viennent sont `to_measure` |
| R-7 | La décompression sur la carte pendant un chargement prend un temps que l'écran de chargement montre mal | `stream.gpu.loading_fraction` ; `bench/decodage-carte` mesure les images de l'écran de chargement |

### 13.3 Ce que ce design demande aux autres designs

| Design | Demande | Comment |
|--------|---------|---------|
| 018 (à écrire) | les exigences F-1 à F-17 (dont le jeu d'étendues témoin, F-17) ; `AssetHandle` ; la table d'enregistrement des types avec la moitié `RuntimeKind` ; l'événement « paquet réécrit » ; la cuisson des traces ; le format de préparation des textures et ses vecteurs d'essai | dans son design |
| `gpu.md` | ligne `[file_to_gpu]` : fonctions Metal IO dans `t3dd_metal_bridge`, DirectStorage vers la carte ; création placée hors fil de rendu, mip minimal dans la table des ressources (pour la recréation placée) | précision dans son texte, sur la branche du lot **`io-metal`** (la part Metal IO) et du lot **`stream-textures`** (création placée, mip minimal), relue par la conformité ; la ligne `[sparse]` suit `t3dd_virtual_texture` (question 11) |
| `renderer.md` (géométrie dense) | lecture par `t3dd_io`, codecs déplacés, réserve dans le budget unique (partie 012, §3.32) | précision dans son texte, lot `raccord-geometrie-dense` |
| `scene.md` | rien : la scène garde son interface de lecture (`DocumentFiles`, puis `StorageBackend`) ; le module `io` la remplit ; les poignées sont posées par un système de `streaming` (partie 011, §3.24.2) | lot `raccord-scene`, fichiers de `t3dd_io` et de `t3dd_streaming` seulement |
| `tools/crates.tsv` | rien tant que le mainteneur ne répond pas aux questions 10 et 11 | — |
| `tools/frontieres-autorisees.txt` | trois lignes neuves (`t3dd_uring_bridge`, `t3dd_directstorage_bridge`, `t3dd_zstd_reference_bridge`) et la mise à jour de l'entrée de `t3dd_metal_bridge` (Metal IO) : **demandées** par les lots `io-uring`, `io-windows`, `io-banc-zstd-c`, `io-metal`, écrites par l'agent qui conduit seul (DEC-086), dossier fait (§10 de la tête) | demande dans le rapport du lot |
| `interface-de-jeu` (`016-interface-en-jeu`, brouillon) | polices et images par le chargeur (brief P4) | dans son design, avant sa validation |
| audio (P6) | lire la source de morceaux du client « sons » | dans son design |

### 13.4 Questions pour le mainteneur

1. **Q — Valider ce design avant la lecture des brevets du chargement en flux ?** A (recommandé) : valider
   maintenant ; les lots `io-telechargement` et `stream-etage-froid` attendent la lecture, le reste part.
   B : tout attendre la lecture.
2. **Q — La moitié « runtime » du contrat d'un type d'asset et la table des résidents vivent dans
   `t3dd_streaming`, le type `AssetHandle` dans `t3dd_asset` (018) ?** A (recommandé) : oui, comme écrit
   en partie 008 §2.5. B : tout dans `t3dd_asset`.
3. **Q — HTTPS sans C : `rustls` + `rustls-graviola` (assembleur en Rust, `unsafe` interne) + racines du
   système ?** A (recommandé) : oui, après `cargo deny` de toute la chaîne. B : HTTP signé seulement
   (intégrité, pas de confidentialité des métadonnées). C : TLS du système par crates-frontière (trois
   systèmes à écrire).
4. **Q — Écarter le mappage partout, par règle, plutôt que le rendre « utilisable sur macOS » (EX-3) ?**
   A (recommandé) : oui, `bench/io-mmap` le confirme. B : l'offrir en réglage éteint.
5. **Q — La géométrie dense passe par `t3dd_io` et le budget unique par une précision dans le texte de
   son design validé ?** A (recommandé) : oui, lot `raccord-geometrie-dense`, conformité relue. B : la
   laisser à part jusqu'à P10.
6. **Q — `petunia-zstd` (MPL-2.0) au banc des décodeurs ?** A (recommandé) : non, la licence l'écarte
   (DEC-061) ; les cinq autres suffisent. B : une exception de banc seulement, jamais livrée.
7. **Q — Si le banc trouve le format de préparation de GACL nettement meilleur que le nôtre ?** A
   (recommandé) : garder le nôtre et reprendre l'idée qui gagne, sans son code (DEC-331). B : prendre le
   format de GACL (MIT) pour que DirectStorage l'inverse.

8. **Q — Si la version C de zstd gagne le banc, la livrer dans le jeu ?** A (recommandé) : non, la garder
   comme référence de banc et livrer le meilleur décodeur en Rust (règle « tout en Rust ») ; B : oui,
   DEC-329 à la lettre (« le plus rapide à licence admise gagne »), par `t3dd_zstd_reference_bridge`.
9. **Q — Livrer un décodeur en préversion (`libzstd-rs-sys` 0.0.1-prerelease.2) s'il gagne ?** A
   (recommandé) : non, attendre une version stable et livrer d'ici là le meilleur des stables ; B : oui.
10. **Q — `tools/crates.tsv` donne le rechargement à chaud à `t3dd_cook` : le garder ainsi ?** A
    (recommandé) : oui, l'orchestration dans `t3dd_cook`, la primitive `stream.replace` ici ; B : tout le
    rechargement dans `t3dd_streaming` (changer `crates.tsv`).
11. **Q — `tools/crates.tsv` donne le streaming des textures éparses à `t3dd_virtual_texture` (P10) :
    DEC-167 veut deux chemins dès P4.** A (recommandé) : déplacer ce chemin dans `t3dd_streaming` (changer
    `crates.tsv`), livré en P4 par le lot `stream-textures-eparse` ; B : le laisser en P10, et seulement la
    recréation placée en P4 (écart à DEC-167).

### 13.5 Ce qui n'a pas pu être vérifié

- Aucun chiffre n'est mesuré sur ce moteur ; la machine de mesure (M2 Max) n'est nommée par aucune source.
- Où Metal IO décompresse : deux sources communautaires (2026-11, 2026-12) disent « processeur » ; Apple
  ne le dit pas.
- La chaîne complète des licences de `hyper` client, `rustls-graviola`, `rustls-platform-verifier`,
  `aes-gcm` : lue au niveau de la crate seule ; `cargo deny` au lot.
- Les mesures du `BENCH.md` de `lamelle-zstd` (relu) portent sur des images de lames, pas sur nos données.
- La pratique réelle des réseaux de distribution pour l'indice de priorité de RFC 9218.
- Le coût de liaison des tuiles éparses sous Metal 4 contre Metal 3.
- Les interfaces de budget de Windows et de Vulkan au-delà de ce que `gpu.md` lit.

## 14. Découpage en lots

Chaque lot vit dans son arbre et sur sa branche (DEC-062) ; deux lots ne possèdent jamais le même fichier ;
un dossier `**` possédé par un lot ne contient aucun fichier d'un autre lot. `IO` = `crates/t3dd_io`,
`ST` = `crates/t3dd_streaming`, `R` = `crates/t3dd_renderer`. **Chaque lot a son fichier de réglages et son
fichier de commandes** ; le lot `io-socle` crée les deux points d'entrée (`IO/src/settings/mod.rs`,
`IO/src/commands/mod.rs`, et leurs pareils sous `ST` pour `stream-chargeur`) qui portent une ligne par
lot, écrite par le lot qui en a besoin (une ligne `mod`, sur le modèle de `renderer.md`). Le lot
`io-socle` met à jour la colonne design de `tools/crates.tsv` pour `t3dd_io` et `t3dd_streaming` vers la tête
de ce design. **`tools/frontieres-autorisees.txt` n'est écrit que par l'agent qui conduit** (DEC-086) : un
lot de frontière le **demande** dans son rapport, avec son dossier (§10 de la tête).

| Lot | Contenu | Fichiers possédés | Dépend de | Critère de fin |
|-----|---------|-------------------|-----------|----------------|
| `io-socle` | service, file `BoundedQueue`, files par classe, âge, ordres, partage, annulation, réserve, chemin `ThreadPool`, sources `LocalFile`, montage, intégrité (`ContentHash`, Ed25519, AEAD), calibration disque et son fichier, commandes `io.*` de base | `IO/Cargo.toml`, `IO/src/lib.rs`, `IO/src/service/**`, `IO/src/queue/**`, `IO/src/paths/mod.rs`, `IO/src/paths/thread_pool.rs`, `IO/src/sources/mod.rs`, `IO/src/sources/local.rs`, `IO/src/integrity/**`, `IO/src/calibration/**`, `IO/src/settings/mod.rs`, `IO/src/settings/socle.rs`, `IO/src/commands/mod.rs`, `IO/src/commands/socle.rs`, `IO/tests/socle/**`, ligne de `tools/crates.tsv` | designs validés de P1 et P2 ; 018 validé pour F-1 à F-11 | essais du §12.2 de ce lot ; `bench/io-lecture` (fils), `bench/io-file-attente` |
| `io-codecs` | décodage en tâches, LZ4, zstd (décodeurs au banc), dictionnaires, inversion de la préparation des textures | `IO/src/decode/mod.rs`, `IO/src/decode/tasks.rs`, `IO/src/decode/lz4.rs`, `IO/src/decode/zstd.rs`, `IO/src/condition/**`, `IO/src/settings/decode.rs`, `IO/tests/decode/**`, `bench/codecs-blocs/**` | `io-socle` | `bench/codecs-blocs` publié ; choix du décodeur écrit au rapport (questions 8 et 9 si besoin) |
| `io-banc-zstd-c` | crate-frontière de banc `t3dd_zstd_reference_bridge` (libzstd du système par `pkg-config`, aucun C compilé, aucun `unsafe` chez nous) | `crates/t3dd_zstd_reference_bridge/**`, sa ligne de `tools/hors-livre.tsv` ; **demande** sa ligne de `tools/frontieres-autorisees.txt` | `io-socle` | ses essais ; branchée dans `bench/codecs-blocs` par un fichier à elle, `bench/codecs-blocs/src/c_reference.rs` |
| `io-gdeflate` | décodeur GDeflate du rendu déplacé | `IO/src/decode/gdeflate/**` ; dans le rendu : `R/src/dense/gdeflate/mod.rs` (devient une réexportation) | `io-codecs`, `flux-gdeflate` du rendu | `gdeflate_matches_external_vectors` repris |
| `io-metal` | chemin `MetalQueue` ; précision `[file_to_gpu]` (part Metal IO) de `gpu.md` | `crates/t3dd_metal_bridge/src/io/**`, `IO/src/paths/metal.rs`, `IO/src/settings/metal.rs`, `IO/tests/metal/**` ; la ligne `[file_to_gpu]` de `010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` ; **demande** la mise à jour de l'entrée `t3dd_metal_bridge` de `tools/frontieres-autorisees.txt` | `io-socle` | `every_path_reads_the_same_bytes` ; `bench/io-lecture` (Metal IO contre fils) |
| `io-uring` | crate-frontière et chemin `Uring` | `crates/t3dd_uring_bridge/**`, `IO/src/paths/uring.rs` ; **demande** sa ligne de `tools/frontieres-autorisees.txt` | `io-socle` | essais sous Linux en CI ; conçu sans être mesuré |
| `io-windows` | crate-frontière, `WindowsRing`, `DirectStorage`, état BypassIO | `crates/t3dd_directstorage_bridge/**`, `IO/src/paths/windows_ring.rs`, `IO/src/paths/directstorage.rs`, `IO/src/settings/windows.rs`, `bench/bypassio-etat/**` ; **demande** sa ligne de `tools/frontieres-autorisees.txt` | `io-socle` | CI Windows ; conçu sans être mesuré |
| `io-decodage-carte` | décodage sur la carte pendant les chargements, sa calibration | `IO/src/gpu_decode/**`, `IO/tests/gpu_decode/**`, `bench/decodage-carte/**` | `io-gdeflate` ; file de fond de `gpu.md` | `gpu_decode_only_while_loading` ; banc Metal publié |
| `io-telechargement` | source `Download`, plages, connexions, hôtes, cache d'installation et son journal, plans, commandes `io.download.*` | `IO/src/sources/download/**`, `IO/src/settings/download.rs`, `IO/src/commands/download.rs`, `IO/tests/download/**`, `bench/telechargement/**` | `io-socle` ; **lecture des brevets** (DEC-214) ; question 3 pour HTTPS | essais du §12.2 ; `bench/telechargement` |
| `raccord-scene` | lecteur `IoDocumentFiles` qui remplit l'interface de lecture de la scène | `IO/src/scene_reader.rs`, `IO/tests/scene_reader.rs` | `io-socle` | essais de `scene.md` passent sur ce lecteur ; aucune tâche bloquante restante |
| `stream-chargeur` | chargeur, tickets, clôtures, préparation, installation, publication, déchargement, chargement bloquant, références imprévues, `AssetRefTracker`, événements, commandes du chargeur, module et options | `ST/Cargo.toml`, `ST/src/lib.rs`, `ST/src/loader/**`, `ST/src/resident/**`, `ST/src/kinds/**`, `ST/src/tracker/**`, `ST/src/settings/mod.rs`, `ST/src/settings/loader.rs`, `ST/src/commands/mod.rs`, `ST/src/commands/loader.rs`, `ST/tests/loader/**`, `bench/chargement-niveau/**` | `io-socle` ; 018 (`t3dd_asset` lu) | essais ; C-S2 mesuré |
| `stream-remplacement` | la primitive de permutation (`replace`, `stream.replace`) ; l'orchestration est un lot de 018 dans `t3dd_cook` | `ST/src/replace/**`, `ST/src/commands/replace.rs`, `ST/tests/replace/**`, `bench/rechargement/**` | `stream-chargeur` | `reload_swaps_at_boundary` ; banc (avec le lot de 018) |
| `stream-residence` | gestionnaire, budgets, pression, priorité, époques, emballement | `ST/src/residency/**`, `ST/src/settings/residency.rs`, `ST/src/commands/residency.rs`, `ST/tests/residency/**`, `bench/stream-repos/**`, `bench/stream-reaction/**`, `bench/stream-pression/**` | `stream-chargeur` | C-5 ; essais |
| `stream-textures` | client des textures, chemin recréation placée ; précision de `gpu.md` (création placée hors fil de rendu, mip minimal) | `ST/src/clients/textures/**`, `ST/src/settings/textures.rs`, `ST/tests/textures/**`, `bench/stream-montee-mips/**` ; le paragraphe « Placement et alias » de `010-carte-graphique/004-gpu-memoire-gpu-genres-tas-sous-allo.md` (précision) | `stream-residence` | `mip_raise_allocates_nothing` ; banc |
| `stream-textures-eparse` | chemin éparse | selon la question 11 : `ST/src/clients/textures_sparse/**` (A) ou `crates/t3dd_virtual_texture/src/mip_tiles/**` (B, après son design) ; la ligne `[sparse]` du fichier `003-gpu-table-des-chemins-…` de `gpu.md` | `stream-textures` ; question 11 | `sparse_and_placed_show_same_texels` |
| `stream-maillages` | client des maillages | `ST/src/clients/meshes/**`, `ST/tests/meshes/**` | `stream-residence` | essais |
| `stream-sons` | source de morceaux | `ST/src/clients/sounds/**`, `ST/src/settings/sounds.rs`, `ST/tests/sounds/**` | `stream-residence` | essais |
| `stream-traces` | enregistrement, repères, rejeu | `ST/src/traces/**`, `ST/src/commands/traces.rs`, `ST/tests/traces/**`, `bench/stream-coupure/**` | `stream-residence` | `bench/stream-coupure` |
| `stream-etage-froid` | étage froid, son index | `ST/src/cold/**`, `ST/src/settings/cold.rs`, `ST/src/commands/cold.rs`, `ST/tests/cold/**`, `bench/etage-froid/**` | `stream-residence` ; **lecture des brevets** (DEC-214, DEC-329) | essais ; banc |
| `raccord-geometrie-dense` | géométrie dense cliente | `R/src/dense/stream.rs`, `R/src/dense/stream_paths.rs`, `R/src/dense/residency.rs`, `R/src/settings/dense_stream.rs`, `R/tests/dense_stream.rs` ; précision du texte de `014-rendu-de-la-scene/014-geometrie-dense-parcours-residence-et-disque.md` §4.8 | `stream-residence`, `io-codecs`, `io-gdeflate` | ses essais d'origine passent ; `every_stream_path_decodes_the_same_bytes` |
| `stream-editeur` | panneaux de « Dans l'éditeur » | `crates/t3dd_editor/src/panels/streaming/**` | `stream-residence`, `stream-traces` | parité des commandes (PIL-11) |
| `stream-exemple` | moitié chargement de `examples/p4-assets` | `examples/p4-assets/src/loading.rs`, `examples/p4-assets/tests/loading.rs` | `stream-remplacement` | l'exemple se pilote au terminal |

Ordre conseillé : `io-socle` → (`io-codecs`, `io-metal`, `io-uring`, `io-windows`, `raccord-scene`,
`stream-chargeur` en parallèle) → `stream-residence` → clients et raccords en parallèle → `stream-editeur`,
`stream-exemple`. Les lots gardés par les brevets ou par une question partent à la réponse.
