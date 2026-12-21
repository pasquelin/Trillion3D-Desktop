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
| C-3 zéro compilation de pipeline | compteur de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` après la fin du chargement | `bench/chargement-niveau` | 0 |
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
| `sparse_and_placed_show_same_texels` | les deux chemins montrent les mêmes texels | `stream-textures-eparse` |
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
| Le mappage n'est pas « utilisable sur macOS » : il est interdit partout, par règle | lettre d'EX-3 | aucun mesuré ; `bench/io-mmap` le vérifie | décidé : DEC-336 |
| L'outil de conteneurs (EX-14) n'est pas dans ce design | EX-14 | aucun : il est à 018 | — (frontière, partie 008 §2.5) |
| La décompression de Metal IO n'est pas employée | lettre de T-IO-1 (« Metal IO ») : la lecture l'est, la décompression non | aucun attendu (★ §8 de la tête) ; `bench/io-lecture` le vérifie | — |
| `T-IO-10` (rétroaction) n'est pas livrée ici | SHOULD du chantier | appartient à la texture virtuelle (P10) | — |

### 13.2 Risques

| Id | Risque | Moyen de le lever |
|----|--------|-------------------|
| R-1 | Un brevet du chargement en flux (US 2024/0335746, US 10,987,579, et ceux de l'étage froid) couvre un mécanisme écrit ici | lots `io-telechargement` et `stream-etage-froid` gardés jusqu'à la lecture du conseil (DEC-214, DEC-329) ; revue du design après |
| R-2 | Metal IO, en lot, bat le groupe de fils sur une machine et perd sur une autre | le choix est par machine (calibration), pas par plateforme |
| R-3 | Le décodeur zstd le plus rapide est une préversion (`libzstd-rs-sys`) ou la version C | DEC-336 : une préversion n'est jamais livrée (le meilleur stable l'est) ; la version C est livrée si elle gagne, par `t3dd_zstd_c_bridge` |
| R-8 | La version C de zstd compilée par `cc` ne passe pas sur une cible (compilateur C absent d'une chaîne de console, web) | forme décidée : `zstd-sys` compilé par `cc` sur toutes les plateformes, comme `mimalloc` et `blake3` (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`, DEC-233) ; une cible où elle ne compile pas prend le meilleur décodeur en Rust, et le statut le dit |
| R-4 | Les tuiles éparses de Metal coûtent plus à lier que la recréation placée pour de petites textures | `bench/stream-montee-mips` ; `stream.path.force` et un seuil de taille par réglage si le banc le demande (une précision dans le texte du design, DEC-322) |
| R-5 | 018 refuse une exigence `F-#` | question au mainteneur ; ce design ne choisit pas pour 018 |
| R-6 | Les sources communautaires sur macOS (S76 à S79, ★) se trompent | tous les défauts qui en viennent sont `to_measure` |
| R-7 | La décompression sur la carte pendant un chargement prend un temps que l'écran de chargement montre mal | `stream.gpu.loading_fraction` ; `bench/decodage-carte` mesure les images de l'écran de chargement |

### 13.3 Ce que ce design demande aux autres designs

| Design | Demande | Comment |
|--------|---------|---------|
| 018 (à écrire) | les exigences F-1 à F-17 (dont le jeu d'étendues témoin, F-17) ; réexporter `t3dd_ecs::AssetHandle` sans le redéfinir (DEC-342) ; le champ `file` de F-3 et la table de développement (acceptés, lot `io-table-developpement`) ; appeler `t3dd_zstd_c_bridge::compress_to` (fourni par le lot `io-zstd-c`) ; réutiliser `t3dd_io::Conditioning { None, BcnV1, AstcV1, Gacl }` au lieu de le déclarer (l'agent qui conduit le dit à 018) ; la table d'enregistrement des types avec la moitié `RuntimeKind` ; l'événement « paquet réécrit » ; la cuisson des traces ; le format de préparation des textures et ses vecteurs d'essai | dans son design |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | ligne `[file_to_gpu]` (Metal IO, DirectStorage vers la carte) et ligne `[sparse]` (liaison de tuiles groupée) de `010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` ; création placée hors fil de rendu et mip minimal dans la table des ressources (paragraphe « Placement et alias » de `004-gpu-memoire-gpu-genres-tas-sous-allo.md`) | précisions dans son texte, toutes portées par **un seul lot, `p4-espace-de-travail`**, relues par la conformité |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (géométrie dense), DEC-336 | lecture par `t3dd_io`, codecs déplacés, réserve dans le budget unique (partie 012, §3.32) | **précision à écrire** par le lot `raccord-geometrie-dense`, sur sa branche, dans `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/014-geometrie-dense-parcours-residence-et-disque.md`, **point 4.8**, à la fin du point, texte ci-dessous (§13.3.1) ; relue par la conformité |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md` (vues) | publier à chaque image le `ViewSet` (vues, vitesse, poids) et la `VisibleSetVersion` après son tri des visibles, par `ResidencyManager::publish_views` ; aucune allocation | précision dans son texte, lot **`raccord-rendu-vues`** |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | rien : l'étape 2 de son §3.12 lit par `StorageBackend` (asynchrone), que le module `io` remplit (`IoStorageBackend`) ; les poignées sont posées par un système de `streaming` (partie 011, §3.24.2) | lot `raccord-scene`, fichiers de `t3dd_io` et de `t3dd_streaming` seulement |
| `tools/crates.tsv`, `docs/regles/16-decoupage-en-crates.md` | colonne design de `t3dd_io` et `t3dd_streaming` vers la tête de ce design ; trois lignes neuves (`t3dd_uring_bridge`, `t3dd_directstorage_bridge`, `t3dd_zstd_c_bridge`) dans les deux fichiers ; **ligne 83** de `crates.tsv` (`t3dd_virtual_texture`) : retirer « and sparse texture streaming », et la description de `t3dd_streaming` : « Priority streaming by distance and visibility, sparse texture mip streaming » (DEC-336) ; la ligne 62 (`t3dd_cook`) ne change pas | lot `p4-espace-de-travail` ; la précision de la ligne 83 est portée par l'agent qui conduit, qui conduit ce lot |
| `tools/frontieres-autorisees.txt` | trois lignes neuves (`t3dd_uring_bridge`, `t3dd_directstorage_bridge`, `t3dd_zstd_c_bridge`, cette dernière livrée si la version C gagne, DEC-336) et la mise à jour de l'entrée de `t3dd_metal_bridge` (Metal IO) : **demandées** par les lots `io-uring`, `io-windows`, `io-zstd-c`, `io-metal`, écrites par l'agent qui conduit seul (DEC-086), dossier fait (§10 de la tête) | demande dans le rapport du lot |
| `interface-de-jeu` (`016-interface-en-jeu`, brouillon) | polices et images par le chargeur (brief P4) | dans son design, avant sa validation |
| audio (P6) | lire la source de morceaux du client « sons » | dans son design |

### 13.3.2 Demandes reçues de 023 (`P7-code-de-jeu/023-jeu-livre-au-joueur/026-…`, table des demandes)

| N° | Demande | Réponse | Où, comment |
|----|---------|---------|-------------|
| D-2 | connecteur HTTPS public, `https_client(settings) -> HttpsClient` | **accordée** | `t3dd_io::net::https_client` (partie 014, §4.1), sous l'option `io-https` (dont `io-download` dépend) : le même `rustls` et les mêmes racines, aucune copie ; lot `io-telechargement` |
| D-3 | montage paresseux et parallèle | **accordée** | partie 010, §3.15 ; réglage `io.mount.max_parallel` ; lot `io-socle` |
| D-4 | `io.key.add`, montage en attente `waiting_key` | **accordée** | partie 010, §3.15 ; commande au §9 ; lot `io-socle` |
| D-5 | rang du conteneur dans le registre embarqué (018) | **lue ici**, écrite par 018 | le montage paresseux s'en sert |
| D-6 | `release_version`, `expires_unix_s`, `priority`, `role` du manifeste (018) | **lus ici**, écrits par 018 | `priority` → `MountSpec::priority` ; `role` = `patch` ouvre la règle des fichiers multiples ; `release_version` et `expires_unix_s` restent à 023 (refus d'un retour en arrière), aucun usage ici |
| D-7 | classe d'étendue « démarrage » (018) | **rien à faire ici** | le lecteur lit tout codec ; aucune règle de plus |
| D-8 | conteneur de correctif à plusieurs fichiers, étendues `by_identity`, `content_root` vérifié, index des préfixes d'empreinte | **accordée** (DEC-360) | partie 010, §3.15 ; F-3 (exception à `file` = 0) ; lot `io-socle` |
| D-11 | `decompress_with_prefix(dst, src, prefix, window_log_max)` ; sous `encode`, `compress_with_prefix(…)` | **accordée** | `t3dd_zstd_c_bridge`, option `prefix` prise par le module `update` de 023 : livrée avec lui, **indépendamment du banc des décodeurs** (ce n'est pas le décodeur des assets) ; même dossier DEC-083 (la crate `zstd` l'offre, aucun `unsafe` chez nous) ; lot `io-zstd-c`, essai `prefix_round_trips` |
| D-14 | `MountLocation::PathAt { path, base_offset }` | **accordée** | partie 014, §4.1 ; partie 010, §3.15 ; lot `io-socle` |

Aucune demande refusée.

### 13.3.3 Autres demandes reçues

| De | Demande | Réponse |
|----|---------|---------|
| 367 (séquenceur et film) | `stream.view.settled {view}` | **accordée** : commande `observe` au §9 de la partie 014, calcul par le gestionnaire de résidence sur la liste des unités voulues par la vue ; lot `stream-residence`, essai `view_settles_when_all_wanted_levels_are_resident` |
| 028 (réseau) | `rustls-platform-verifier` 0.7.1 tire `webpki-root-certs` (CDLA) sur `wasm32` | **évité sans avis à demander** : cette dépendance n'est tirée que sous `cfg(target_arch = "wasm32")` ; notre clé est héritée sous `cfg(not(target_arch = "wasm32"))`, le web passant par `fetch` ; `cargo deny` sur la cible `wasm32` le prouve (essai du lot `p4-espace-de-travail`) |
| 018 | `first_tile` sur 32 bits partout | **demande à 018** : sa table (partie 013) le range sur 2 octets à la position 38 ; ce design le lit en `u32` ; 018 le passe sur 4 octets (par exemple aux octets 88 à 91, pris sur le réservé) ; l'agent qui conduit le dit à 018 |

### 13.3.1 Texte de la précision de `014-rendu-de-la-scene` (DEC-336)

À ajouter à la fin du point 4.8 de `014-geometrie-dense-parcours-residence-et-disque.md`, par le lot
`raccord-geometrie-dense`, sans changer aucune promesse du point :

> **Précision (DEC-336, chargement en continu `017-…`).** Les lectures de la géométrie dense passent par
> l'interface de lecture unique de `t3dd_io` : classe `visible` pour un groupe demandé par le parcours,
> `soon` pour la prédiction ; le regroupement des lectures voisines devient la fusion de `t3dd_io`, que
> `render.dense.read_merge_gap_kib` règle pour ses sources. Les codecs `lz4_flex`, `ruzstd` et GDeflate
> vivent dans `t3dd_io` ; le codage de disque propre à la géométrie reste ici. La réserve GPU de la
> géométrie dense compte dans le budget unique du gestionnaire de résidence (`017-…`, partie 012, §3.26) ;
> `render.dense.stream_ms_per_image` reste son plafond propre, additionné au budget de temps du streaming.
> Le format (DEC-320), la variante Apple, la règle de fermeture et l'ordre « plage prise, bloc écrit, case
> résidente » ne changent pas ; les essais de ce point passent sur chaque chemin de `t3dd_io`.

### 13.4 Questions pour le mainteneur

Aucune ouverte. Tranchées par DEC-336 : validation avant la lecture des brevets (téléchargement et étage
froid attendent), HTTPS par `rustls`, mappage interdit, géométrie dense par `t3dd_io` et le budget unique,
version C de zstd livrée si elle gagne, aucune préversion livrée, rechargement à chaud dans `t3dd_cook`,
textures éparses dans `t3dd_streaming` dès P4. Tranchées par DEC-338 et précisées par DEC-342 :
`AssetHandle` est `t3dd_ecs::AssetHandle`, que `t3dd_asset` réexporte ; table des résidents et moitié
d'exécution du contrat par type dans `t3dd_streaming` ; `petunia-zstd` hors du
banc ; si GACL bat nettement notre format au banc, on prend le format de GACL.

### 13.5 Ce qui n'a pas pu être vérifié

- Aucun chiffre n'est mesuré sur ce moteur ; la machine de mesure (M2 Max) n'est nommée par aucune source.
- Où Metal IO décompresse : deux sources communautaires (2026-11, 2026-12) disent « processeur » ; Apple
  ne le dit pas.
- La chaîne complète des licences de `hyper` client, `rustls-graviola`, `rustls-platform-verifier`,
  `aes-gcm` : lue au niveau de la crate seule ; `cargo deny` au lot.
- Les mesures du `BENCH.md` de `lamelle-zstd` (relu) portent sur des images de lames, pas sur nos données.
- La pratique réelle des réseaux de distribution pour l'indice de priorité de RFC 9218.
- Le coût de liaison des tuiles éparses sous Metal 4 contre Metal 3.
- Les interfaces de budget de Windows et de Vulkan au-delà de ce que `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lit.

## 14. Découpage en lots

Chaque lot vit dans son arbre et sur sa branche (DEC-062). **Fichiers possédés** : à lui seul ; un dossier
`**` ne contient aucun fichier d'un autre lot. **Lignes partagées** : les lignes qu'il ajoute dans un
fichier possédé par un autre lot (une ligne `mod`, une variante d'énumération, une clé de dépendance), sur
le modèle de `014-rendu-de-la-scene/011-decoupage-en-lots.md`. `IO` = `crates/t3dd_io`, `ST` =
`crates/t3dd_streaming`, `R` = `crates/t3dd_renderer`. Chaque lot qui déclare des réglages ou des commandes a son fichier de réglages ou de commandes ; un lot
sans commande (chemins, codecs, frontières) n'en a pas : ses états se lisent par `io.status`. **`tools/frontieres-autorisees.txt` n'est écrit que par l'agent qui conduit** (DEC-086) : un
lot de frontière le demande dans son rapport, avec son dossier (§10 de la tête).

| Lot | Contenu | Fichiers possédés | Lignes partagées | Dépend de | Critère de fin |
|-----|---------|-------------------|------------------|-----------|----------------|
| `p4-espace-de-travail` | clés de dépendance du `Cargo.toml` racine pour tous les lots ; membres neufs ; lignes de `tools/crates.tsv` et de `docs/regles/16-decoupage-en-crates.md` (§13.3) ; toutes les précisions de `gpu.md` : lignes `[file_to_gpu]` (Metal IO et DirectStorage) et `[sparse]` de la table des chemins, paragraphe « Placement et alias » | `Cargo.toml` (racine), `tools/crates.tsv` (les lignes nommées au §13.3), `docs/regles/16-decoupage-en-crates.md` (les mêmes lignes), `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` (les deux lignes), `…/004-gpu-memoire-gpu-genres-tas-sous-allo.md` (le paragraphe) | — | designs validés de P1 et P2 | `cargo deny` passe ; conformité relue |
| `io-socle` | service, `BoundedQueue`, files par classe, âge, ordres, partage, annulation, réserve, chemin `ThreadPool`, sources `LocalFile`, montage, intégrité (`ContentHash`, Ed25519, AEAD), calibration et son fichier, commandes `io.*` de base | `IO/Cargo.toml`, `IO/src/lib.rs`, `IO/src/service/**`, `IO/src/queue/**`, `IO/src/paths/mod.rs`, `IO/src/paths/thread_pool.rs`, `IO/src/sources/mod.rs`, `IO/src/sources/local.rs`, `IO/src/integrity/**`, `IO/src/calibration/**`, `IO/src/settings/mod.rs`, `IO/src/settings/socle.rs`, `IO/src/commands/mod.rs`, `IO/src/commands/socle.rs`, `IO/tests/socle/**` | — | `p4-espace-de-travail` ; 018 validé pour F-1 à F-11 | essais du §12.2, plus `patch_extent_found_by_digest`, `patch_base_mismatch_refused`, `lazy_mounts_run_in_parallel`, `missing_key_waits_then_resumes`, `path_at_adds_base_offset` (demandes D-3, D-4, D-8, D-14 de 023) ; `bench/io-lecture` (fils), `bench/io-file-attente` |
| `io-codecs` | décodage en tâches, LZ4, zstd en Rust (décodeurs au banc), dictionnaires, préparation des textures (format à nous, ou celui de GACL, DEC-338) | `IO/src/decode/mod.rs`, `IO/src/decode/tasks.rs`, `IO/src/decode/lz4.rs`, `IO/src/decode/zstd.rs`, `IO/src/condition/**`, `IO/src/settings/decode.rs`, `IO/tests/decode/**`, `bench/codecs-blocs/Cargo.toml`, `bench/codecs-blocs/src/main.rs`, `bench/codecs-blocs/src/rust_decoders.rs`, `bench/codecs-blocs/src/conditioning.rs` | `IO/src/lib.rs` (`mod decode`, `mod condition`), `IO/src/settings/mod.rs`, `IO/Cargo.toml` (`lz4_flex`, `ruzstd`, décodeurs du banc) | `io-socle` | `bench/codecs-blocs` publié ; verdicts écrits au rapport (décodeur, GACL) |
| `io-zstd-c` | crate-frontière `t3dd_zstd_c_bridge` (`zstd-sys` compilé par `cc`, aucun `unsafe` chez nous) : décompression au banc, livrée si elle gagne (DEC-336) ; **compression `compress_to`** (option `encode`) pour le cuiseur de 018, gardée dans tous les cas, jamais dans le jeu livré | `crates/t3dd_zstd_c_bridge/**`, `IO/src/decode/zstd_c.rs`, `bench/codecs-blocs/src/c_reference.rs` ; **demande** sa ligne de `tools/frontieres-autorisees.txt` | `IO/src/decode/mod.rs` (`mod zstd_c`, la variante), `IO/Cargo.toml` (la dépendance), `bench/codecs-blocs/src/main.rs` (`mod c_reference`), `bench/codecs-blocs/Cargo.toml` | `io-codecs` | `zstd_decoders_match_reference` ; `prefix_round_trips` (D-11) ; `compress_to_is_byte_identical` (mêmes octets sur deux machines, ARM et x86-64, et sur deux exécutions) ; `compress_to_round_trips_with_every_decoder` ; `encode_is_absent_from_game_builds` ; banc publié |
| `io-gdeflate` | décodeur GDeflate du rendu déplacé | `IO/src/decode/gdeflate/**`, `R/src/dense/gdeflate/mod.rs` (devient une réexportation) | `IO/src/decode/mod.rs` (`mod gdeflate`) | `io-codecs`, `flux-gdeflate` du rendu | `gdeflate_matches_external_vectors` repris |
| `io-metal` | chemin `MetalQueue` | `crates/t3dd_metal_bridge/src/io/**`, `IO/src/paths/metal.rs`, `IO/src/settings/metal.rs`, `IO/tests/metal/**` ; **demande** la mise à jour de l'entrée `t3dd_metal_bridge` de `tools/frontieres-autorisees.txt` | `IO/src/paths/mod.rs` (variante `MetalQueue`), `IO/src/settings/mod.rs`, `crates/t3dd_metal_bridge/src/lib.rs` (`mod io`), `IO/Cargo.toml` (cible Apple) | `io-socle` | `every_path_reads_the_same_bytes` ; `bench/io-lecture` |
| `io-uring` | crate-frontière et chemin `Uring` | `crates/t3dd_uring_bridge/**`, `IO/src/paths/uring.rs` ; **demande** sa ligne de frontière | `IO/src/paths/mod.rs` (variante `Uring`), `IO/Cargo.toml` (cible Linux) | `io-socle` | essais sous Linux en CI |
| `io-windows` | crate-frontière, `WindowsRing`, `DirectStorage`, état BypassIO | `crates/t3dd_directstorage_bridge/**`, `IO/src/paths/windows_ring.rs`, `IO/src/paths/directstorage.rs`, `IO/src/settings/windows.rs`, `bench/bypassio-etat/**` ; **demande** sa ligne de frontière | `IO/src/paths/mod.rs` (deux variantes), `IO/src/settings/mod.rs`, `IO/Cargo.toml` (cible Windows) | `io-socle` | CI Windows ; conçu sans être mesuré |
| `io-decodage-carte` | décodage sur la carte pendant les chargements | `IO/src/gpu_decode/**`, `IO/tests/gpu_decode/**`, `bench/decodage-carte/**` | `IO/src/lib.rs` (`mod gpu_decode`) | `io-gdeflate` | `gpu_decode_only_while_loading` ; banc Metal |
| `io-telechargement` | source `Download`, plages, connexions, hôtes, cache d'installation et son journal, plans, commandes `io.download.*` | `IO/src/sources/download/**`, `IO/src/settings/download.rs`, `IO/src/commands/download.rs`, `IO/tests/download/**`, `bench/telechargement/**` | `IO/src/sources/mod.rs` (`mod download`), `IO/src/settings/mod.rs`, `IO/src/commands/mod.rs`, `IO/Cargo.toml` (`hyper`, `rustls`…) | `io-socle` ; **lecture des brevets** (DEC-214, DEC-336) | essais du §12.2 ; `bench/telechargement` |
| `io-table-developpement` | montage d'une table de développement de 018, liste de fichiers, ouverture à la demande, remontage à la génération neuve (demande de 018) | `IO/src/sources/dev_table.rs`, `IO/tests/dev_table.rs`, `IO/src/settings/dev_table.rs` | `IO/src/sources/mod.rs` (`mod dev_table`), `IO/src/settings/mod.rs` | `io-socle` ; F-3 précisée par 018 | `dev_table_opens_files_on_demand`, `dev_table_new_generation_swaps_at_service_point`, `file_rank_out_of_list_is_refused` |
| `raccord-scene` | `IoStorageBackend`, qui remplit `StorageBackend` pour l'étape 2 du §3.12 de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `IO/src/storage_backend.rs`, `IO/tests/storage_backend.rs` | `IO/src/lib.rs` (`mod storage_backend`), `IO/Cargo.toml` (`t3dd_command`) | `io-socle` | essais de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` passent sur ce backend ; aucune tâche bloquante restante |
| `stream-chargeur` | chargeur, tickets, clôtures, préparation, installation, publication, déchargement, chargement bloquant, références imprévues, `AssetRefTracker`, événements, copie publiée de la table des résidents, commandes du chargeur | `ST/Cargo.toml`, `ST/src/lib.rs`, `ST/src/loader/**`, `ST/src/resident/**`, `ST/src/kinds/**`, `ST/src/tracker/**`, `ST/src/settings/mod.rs`, `ST/src/settings/loader.rs`, `ST/src/commands/mod.rs`, `ST/src/commands/loader.rs`, `ST/tests/loader/**`, `bench/chargement-niveau/**` | — | `io-socle` ; 018 (`t3dd_asset`) | essais ; C-S2 mesuré |
| `stream-remplacement` | la primitive `replace` (`stream.replace`) ; l'orchestration est à `t3dd_cook` (018) | `ST/src/replace/**`, `ST/src/commands/replace.rs`, `ST/tests/replace/**`, `bench/rechargement/**` | `ST/src/lib.rs`, `ST/src/commands/mod.rs` | `stream-chargeur` | `reload_swaps_at_boundary` |
| `stream-residence` | gestionnaire, budgets, pression, priorité, époques, emballement ; commande `stream.stress` | `ST/src/residency/**`, `ST/src/settings/residency.rs`, `ST/src/commands/residency.rs`, `ST/tests/residency/**`, `bench/stream-repos/**`, `bench/stream-reaction/**`, `bench/stream-pression/**` | `ST/src/lib.rs`, `ST/src/settings/mod.rs`, `ST/src/commands/mod.rs` | `stream-chargeur` | C-5 ; essais |
| `stream-textures` | client des textures, recréation placée ; commandes `stream.paths.get` et `stream.path.force` | `ST/src/clients/mod.rs`, `ST/src/clients/textures/**`, `ST/src/settings/textures.rs`, `ST/src/commands/texture_paths.rs`, `ST/tests/textures/**`, `bench/stream-montee-mips/**` | `ST/src/lib.rs` (`mod clients`), `ST/src/settings/mod.rs`, `ST/src/commands/mod.rs` (`mod texture_paths`) | `stream-residence` ; précision de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (`p4-espace-de-travail`) | `mip_raise_allocates_nothing` ; banc |
| `stream-textures-eparse` | chemin éparse, livré dès P4 (DEC-336) | `ST/src/clients/textures_sparse/**`, `ST/tests/textures_sparse/**` | `ST/src/clients/mod.rs` | `stream-textures` ; `p4-espace-de-travail` (ligne `[sparse]`, ligne 83 de `crates.tsv`) | `sparse_and_placed_show_same_texels` |
| `stream-maillages` | client des maillages ; réglage `stream.mesh.max_error_px` | `ST/src/clients/meshes/**`, `ST/src/settings/meshes.rs`, `ST/tests/meshes/**` | `ST/src/clients/mod.rs`, `ST/src/settings/mod.rs` | `stream-residence` | essais |
| `stream-sons` | source de morceaux | `ST/src/clients/sounds/**`, `ST/src/settings/sounds.rs`, `ST/tests/sounds/**` | `ST/src/clients/mod.rs`, `ST/src/settings/mod.rs` | `stream-residence` | essais |
| `stream-traces` | enregistrement, repères, rejeu | `ST/src/traces/**`, `ST/src/commands/traces.rs`, `ST/tests/traces/**`, `bench/stream-coupure/**` | `ST/src/lib.rs`, `ST/src/commands/mod.rs` | `stream-residence` | `bench/stream-coupure` |
| `stream-etage-froid` | étage froid, son index | `ST/src/cold/**`, `ST/src/settings/cold.rs`, `ST/src/commands/cold.rs`, `ST/tests/cold/**`, `bench/etage-froid/**` | `ST/src/lib.rs`, `ST/src/settings/mod.rs`, `ST/src/commands/mod.rs` | `stream-residence` ; **lecture des brevets** (DEC-214, DEC-336) | essais ; banc |
| `raccord-geometrie-dense` | géométrie dense cliente ; la précision du §13.3.1 dans le point 4.8 du design du rendu (DEC-336) | `R/src/dense/stream.rs`, `R/src/dense/stream_paths.rs`, `R/src/settings/dense_stream.rs`, `R/tests/dense_stream.rs` ; la fin du point 4.8 de `014-rendu-de-la-scene/014-geometrie-dense-parcours-residence-et-disque.md` | `R/src/dense/mod.rs` : la ligne `mod stream_paths` disparaît au profit d'une ligne `pub(crate) use t3dd_io::paths`, et **`R/src/dense/stream_paths.rs` est supprimé** (DEC-131 : ses chemins vivent dans `t3dd_io`) (les chemins de lecture viennent de `t3dd_io`) ; `R/src/settings/mod.rs` : la ligne `mod dense_stream` garde son nom, ses réglages de chemin (`render.dense.disk_codec` hors codage propre) renvoient à ceux de `t3dd_io` ; `R/src/dense/residency.rs` : la source des blocs (aujourd'hui les tâches bloquantes de la famille de service) devient un `ResidencyClient` qui dépose des `ExtentRead` dans `t3dd_io`, et sa réserve GPU est comptée par le gestionnaire de résidence ; sa règle de fermeture et ses cases ne changent pas ; `R/Cargo.toml` (`t3dd_io`, `t3dd_streaming`) | `stream-residence`, `io-codecs`, `io-gdeflate` | ses essais d'origine passent ; `every_stream_path_decodes_the_same_bytes` |
| `stream-editeur` | panneaux de « Dans l'éditeur » | `crates/t3dd_editor/src/panels/streaming/**` ; `crates/t3dd_editor/src/panels/mod.rs` **s'il n'existe pas** à l'ouverture du lot (aucun design ne le crée aujourd'hui) | `crates/t3dd_editor/src/panels/mod.rs` (`mod streaming`) s'il existe déjà, au lot de l'éditeur qui le possède | `stream-residence`, `stream-traces` | parité des commandes (PIL-11) |
| `raccord-rendu-vues` | le rendu publie `ViewSet` et `VisibleSetVersion` ; précision dans le texte du design du rendu (`014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`, fin de la section des vues) | `R/src/view/streaming_feed.rs`, `R/tests/streaming_feed.rs` ; la précision du texte de `004-vues-et-niveaux-de-detail.md` | `R/src/view/mod.rs` (`mod streaming_feed`), `R/src/cull/mod.rs` (un appel à `streaming_feed::publish` après le tri des visibles), `R/Cargo.toml` (`t3dd_streaming`) | `stream-residence` ; `rendu-L2` du rendu (`014-rendu-de-la-scene/011-decoupage-en-lots.md`, qui crée `R/src/cull/mod.rs` et les fichiers de `R/src/view/`) | essai `views_are_published_once_per_image_without_allocation` |
| `stream-exemple` | moitié chargement de `examples/p4-assets` | `examples/p4-assets/src/loading.rs`, `examples/p4-assets/tests/loading.rs` | `examples/p4-assets/src/main.rs` (`mod loading`) | `stream-remplacement` | l'exemple se pilote au terminal |

Ordre conseillé : `p4-espace-de-travail` → `io-socle` → (`io-codecs`, `io-metal`, `io-uring`, `io-windows`,
`raccord-scene`, `stream-chargeur` en parallèle) → `stream-residence` → clients et raccords en parallèle →
`stream-editeur`, `stream-exemple`. Les lots `io-telechargement` et `stream-etage-froid` attendent la
lecture des brevets (DEC-336) ; le reste avance.
