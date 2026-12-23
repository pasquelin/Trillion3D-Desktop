# registre et cuisson — 2. Exigences reprises des specs ; ce qui existe déjà ; qui possède quoi avec 017
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Les exigences de la spec (`001-etude-reference.md`, §14)

| Exigence | Source | Prise en compte |
|----------|--------|-----------------|
| `EX-1` identité stable qui survit au renommage, sans réécrire ni charger les référents | spec §14, DEC-145, DEC-328 | `AssetId` de 128 bits dans le fichier d'identité ; les références portent l'identité, jamais un chemin ; renommer change un chemin dans l'index (partie 011, §3.8, §3.9) ; essai `rename_touches_no_referrer` |
| `EX-2` références souples résolues sans balayage bloquant ; orpheline = état observable | spec §14 | résolution par l'index en mémoire (table identité → entrée, temps constant) ; une identité absente rend `asset.not_found` et l'état `orphan` dans `asset.get` et `asset.orphans.list` (partie 011, §3.10) |
| `EX-3` requêtes sans charger, lecteurs jamais bloqués, événements abonnables de l'extérieur | spec §14 | un écrivain, instantané publié ; sujet `asset.changed` (partie 011, §3.11, §3.12) ; essai `queries_never_wait_for_writer` |
| `EX-4` démarrage sans relire les inchangés ; fraîcheur prouvée par contenu ou identifiant robuste | spec §14 | index persistant ; date, taille, identifiant de fichier et règle de la même seconde ; empreinte en cas de doute (partie 011, §3.13, §3.14) |
| `EX-5` coût de démarrage sur le fil principal indépendant du nombre d'assets | spec §14 | l'éditeur ne parcourt rien : il reçoit l'instantané par le programme de cuisson, chargé en fond ; le fil principal ne fait qu'échanger un pointeur publié (partie 011, §3.11) ; `bench/index-assets` |
| `EX-6` dépendances typées (obligatoire, jeu ou éditeur, build, gestion) | spec §14 | `DepNature` : `hard`, `soft`, `editor_only`, `build`, `managed` (partie 011, §3.10) |
| `EX-7` registre embarqué filtré, chargé sans désérialisation lourde, en asynchrone | spec §14 | table du registre embarqué dans le paquet de démarrage, à disposition fixe, filtrée par une liste d'étiquettes par sorte (partie 013, §3.37) |
| `EX-8` donnée dérivée adressée par toutes ses entrées ; aucune version à la main ; aucune dépendance globale cachée | spec §14 | clé d'action = empreinte du code du cuiseur (calculée), réglages canoniques lus par le cuiseur, entrées tracées, plateforme ; un réglage lu passe par l'objet d'entrées et entre dans la trace (partie 012, §3.18 à §3.20) |
| `EX-9` fonctions pures, versionnées par empreinte, locales ou distantes | spec §14 | cuiseurs hermétiques, empreinte du code ; exécution locale sur travailleurs ; « distante » = sortie prise au cache d'équipe (partie 012, §3.21, §3.24) |
| `EX-10` deux niveaux de cache, politiques par requête, magasin lent coupé, vidable sans perte | spec §14 | magasin local et cache d'équipe ; politique par requête (`CachePolicy`) ; coupure au-delà de `cook.team_cache.slow_ms` ; un cache n'est jamais la vérité (partie 012, §3.22 à §3.24) |
| `EX-11` incrémental par défaut, adressé par contenu, un seul mécanisme, sûr par défaut, défaut livré incrémental | spec §14 | un seul mécanisme ; incrémental par défaut partout ; « sûr » par construction (hermétisme) et par preuve (mode vérifié) (partie 012) |
| `EX-12` dépendances captées automatiquement, vérifiables si déclarées | spec §14, DEC-328 | toute lecture passe par l'objet d'entrées et s'enregistre dans la trace ; aucune déclaration à la main ; le contrôle `cook-hermetic` refuse un accès ambiant (partie 012, §3.20, §3.21) |
| `EX-13` cuisson déterministe à l'octet, outil de comparaison | spec §14, DEC-328 | mode vérifié, classes de déterminisme, `cook.compare` (partie 012, §3.25, §3.26) |
| `EX-14` parallèle sans ramasse-miettes, mémoire bornée et libérée de façon déterministe | spec §14 | travailleurs, réserve par action, mémoire rendue à la fin de l'action (§6 de la tête) |
| `EX-15` un format par plateforme ; ajouter une plateforme n'invalide pas les autres | spec §14 | la plateforme est une entrée de la clé ; aucune action d'une plateforme ne lit une autre (partie 012, §3.18) |
| `EX-16` sortie = conteneur adressable, ordonné, compressé par blocs, chiffré et signé en option | spec §14 | livraison (partie 013) |
| `EX-17` collision d'identifiants détectée à la création | spec §14 | tirage de 128 bits, test contre l'index à la création ; contrôle complet `asset.ids.check` en CI (partie 011, §3.8) |
| `EX-18` cuisson à la volée avec shaders à la demande | spec §14 | un hôte de développement qui manque un paquet appelle `cook.request` par `cook_link` ; la cuisson le passe en tête ; les shaders par l'action de `t3dd_shader_build` (partie 012, §3.27) |
| `EX-19` import, réimport, rechargement hors du fil de jeu ; rechargement sans balayage du tas | spec §14 | importeurs à part ; permutation par poignées (017) (parties 012 §3.28, 014) |
| `EX-20` lien asset-source avec empreinte du contenu ; réimport sans passer par une date | spec §14 | fichier d'identité : empreinte BLAKE3 et taille de la source ; la date n'est qu'un raccourci (partie 011, §3.8, §3.14) |
| `EX-21` tout pilotable sans fenêtre | spec §14 | surface du §9 (partie 015) |
| `EX-22` cuisson reproductible et rejouable ; une session s'exporte en liste de commandes | spec §14 | `cook.session.export` écrit les commandes d'une session de cuisson ; rejouées, mêmes empreintes de sortie (partie 015, §9) |
| `EX-23` sortie décrite par un contrat commun ; rapport par asset (dans le paquet, hors du paquet) | spec §14 | contrat `CookKind` et classes de charges ; `cook.report` (partie 013, §3.38) |
| `EX-24` aucune donnée source brute dans un paquet livré ; plateforme sans rendu, son ou animation sans leur donnée | spec §14 | le paquet n'est écrit que de sorties de cuiseurs ; un profil de plateforme déclare ses domaines (`render`, `audio`, `animation`) ; un cuiseur d'un domaine absent n'est pas appelé, sauf exception déclarée par sorte (partie 013, §3.38) |
| `EX-25` charges en ligne, diffusées, optionnelles ; une optionnelle absente n'empêche rien | spec §14 | `PayloadClass` dans le contrat ; marque dans la table (partie 013, §3.32) |
| `EX-26` surveillance compactée, pertes et racine signalées, relecture bornée, pas de test synchrone par événement | spec §14 | partie 011, §3.15 |
| `EX-27` changements faits éditeur fermé retrouvés sans relire les inchangés | spec §14 | balayage des dates contre l'index ; règle de la même seconde (partie 011, §3.13, §3.14) |
| `EX-28` renommage apparié sans relecture si le système le permet | spec §14 | identifiant de fichier (volume, numéro), confirmé par taille et date (partie 011, §3.15.4) |
| `EX-29` fichier en cours d'écriture jamais importé ; immobilité prouvée ; délai réglable | spec §14, DEC-295 (4) | taille et date stables sur `watch.settle_ms`, contrôle avant et après lecture, accès exclusif sous Windows (partie 011, §3.16) |
| `EX-30` navigateur sur un index qui ne bloque jamais l'interface | spec §14 | requêtes sur la vue locale, en tâche de fond, résultats par lots ; entrées neuves sans saut (partie 015, « Dans l'éditeur ») |
| `EX-31` arbre, grille, vignettes, recherche qualifiée, filtres, collections, historique, tri | spec §14 | le navigateur existe (`009-editeur`) ; ce design lui donne la source de données, la recherche qualifiée (`asset.find`), les collections (partie 011, §3.17), les vignettes (partie 014, §3.49) |
| `EX-32` déposer un fichier importe sans bloquer ; refus visible avant le dépôt | spec §14 | `import.can_accept` (lecture, sans effet) avant le dépôt ; `import.files` en travail long (partie 015) |
| `EX-33` toute action du navigateur est une commande, son état lisible | spec §14 | `asset.*`, `import.*`, `thumb.*`, `asset.collection.*` ; l'état de vue reste aux commandes `editor.*` existantes (partie 015) |
| `EX-34` instance de matière : surcharges, lien parent, table de recherche ; parent manquant dit à la cuisson | spec §14 | contrat commun ; le cuiseur des matières (design des matières) ; ce design fournit l'erreur `cook.parent_missing` et la règle « parent dans la clôture dure » (partie 014, §3.50) |
| `EX-35` son en morceaux bornés, coupés aux blocs, premier morceau minimal ; durée en ligne réglable ; cache pour 32 voix | spec §14, DEC-329 | partie 014, §3.46 ; le cache de lecture est à 017 (`stream.sound.min_voices`) |
| `EX-36` collision cuite par plateforme, partagée, absence = erreur de cuisson | spec §14, DEC-298 | contrat commun et règle « identique partout » pour les modules qui prédisent ou rejouent ; le cuiseur est au design de la physique (P5) (partie 014, §3.50) |
| `EX-37` police : octets en ligne selon la politique, sinon fichier séparé | spec §14 | une face est une charge diffusée séparée, lue à la demande, ou en ligne selon `font.load_policy` (partie 014, §3.47) |
| `EX-38` textes par (espace de noms, clé), traductions par langue et par morceau (un morceau = un conteneur livré), version refusée si trop récente | spec §14, DEC-329 | partie 014, §3.48 |
| `EX-39` import : graphe neutre sans gros volumes, pile de recette, tâches de fond, messages typés, limite, annulation, pilotable | spec §14 | partie 014, §3.39 à §3.41 |
| `EX-40` réimport : source, empreinte, recette, nœud producteur ; trois stratégies ; retour à l'état d'avant | spec §14 | fichier d'identité et graphe gardé (partie 014, §3.41) |
| `EX-41` traducteur tiers hors du processus de l'éditeur par défaut | spec §14 | toujours : programme `t3dd-import` (partie 014, §3.39) |
| `EX-42` surveillance macOS : indices, relecture bornée, racine, montage, accalmie, racines bornées, propres écritures filtrées, réseau sondé | spec §14 | partie 011, §3.15.1 |
| `EX-43` rattrapage par index persistant ; historique du système en accélérateur seulement | spec §14 | partie 011, §3.13 ; l'historique de FSEvents n'est pas employé dans la première version (§13.1 de la partie 016) |
| `EX-44` cache de l'index sûr à plusieurs machines | spec §14 | un index par machine, dans le dossier de cache de la personne ; jamais dans le dépôt ni sur un partage (partie 011, §3.11) |
| `EX-45` chaque défaut à un seul endroit, lisible avec sa valeur effective et son origine | spec §14 | `t3dd_settings` : déclaration unique, `setting.get` rend valeur, origine et portée (partie 015, « Réglages ») |
| `EX-46` cache de découverte sur toutes les plateformes ; lancement à froid sans parcours sur le fil principal | spec §14 | l'index est ce cache, sur toutes les plateformes ; le balayage tourne dans le programme de cuisson, en fond (partie 011, §3.13) |

### 2.2 Les questions de la spec (`001-etude-reference.md`, §14)

| Question | Réponse | Où |
|----------|---------|----|
| `Q-1` forme de l'identité | **Numéro de 128 bits aléatoire, invisible, jamais changé** (`AssetId`, `t3dd_base`), **et un nom lisible à part** (DEC-328) ; il vit dans le fichier d'identité à côté de la source, ou dans l'en-tête d'un document du moteur | partie 011, §3.8, §3.9 |
| `Q-2` référence souple après renommage sans redirecteur | la référence porte l'identité ; la table identité → chemin est l'index, reconstructible depuis les fichiers d'identité ; aucun redirecteur | partie 011, §3.10 |
| `Q-3` unité de cuisson | **le paquet** (DEC-328) : un asset primaire et ses objets ; un paquet générateur rend des paquets à identité dérivée | partie 013, §3.29 |
| `Q-4` dépendances sûres par défaut | **captées automatiquement** pendant la cuisson ; une sorte inconnue est recuite (DEC-328) : un cuiseur sans empreinte calculée ne s'enregistre pas | partie 012, §3.20, §3.21 |
| `Q-5` cache local et partagé, éviction, service | magasin local intégré au programme de cuisson ; cache d'équipe par protocole HTTP à nous (DEC-167) rempli par la CI ; éviction par taille et ancienneté | partie 012, §3.22 à §3.24 |
| `Q-6` copie optimisée pour l'éditeur | **aucune** (DEC-329) | — |
| `Q-7` format de développement distinct | tranchée : DEC-295 (1), deux états | — |
| `Q-8` cuisson d'équipe déterministe | **identique à l'octet d'une machine à l'autre, avec un outil de comparaison** (DEC-328) ; seules les sorties de classe « identique » entrent dans le cache d'équipe | partie 012, §3.25, §3.26 |
| `Q-9` pilotage de la cuisson | **progression, événements et annulation par commandes** (DEC-328) : `job.progress`, `job.cancel`, sujets `cook.*` | partie 015, §9 |
| `Q-10` un registre ou une vue sur le même index | **un seul index persistant, avec des vues ; aucune copie qui diverge** (DEC-328) : la vue de l'éditeur suit le journal numéroté de l'index | partie 011, §3.11 |
| `Q-11` rechargement et références tenues | **poignées qui suivent le remplacement**, aucun balayage de la mémoire (DEC-328) : primitive de 017, orchestration ici | partie 012, §3.28 |
| `Q-12` service local séparé ou intégré | **intégré au départ, derrière une interface qui permet de le séparer** (DEC-328) : le magasin vit dans le programme de cuisson derrière `ContentStore` | partie 012, §3.22 |
| `Q-13` source et cuit | tranchée : DEC-295 (1) | — |
| `Q-14` frontière en ligne, diffusée, optionnelle uniforme | **un contrat unique par type** (DEC-328) : `PayloadClass` décidée par la sorte, écrite dans la table | partie 013, §3.32, §3.38 |
| `Q-15` surveillance macOS | tranchée : DEC-295 (2) | partie 011, §3.15 |
| `Q-16` empreinte d'une source inchangée | tranchée : DEC-295 (3) et DEC-332 (règle de Git) | partie 011, §3.14 |
| `Q-17` navigateur sur le registre ou sur des sources abstraites | **sources abstraites** (DEC-328) : `BrowserSource` (trait objet) ; la source des assets lit la vue de l'index ; des dossiers virtuels se branchent | partie 015, « Dans l'éditeur » |
| `Q-18` vignettes | **cache hors paquet, adressé par contenu** (DEC-328) ; une vignette suit l'empreinte de sortie de son asset | partie 014, §3.49 |
| `Q-19` graphe neutre persistant ; où vivent les réglages | **graphe neutre gardé avec l'asset**, recette dans le fichier d'identité (DEC-328) | partie 014, §3.40 |
| `Q-20` un seul chemin d'import ; formats | **un seul chemin** (DEC-328) ; formats de la première version : PNG, JPEG, EXR, KTX2, DDS, glTF 2.0, FBX, OBJ, USD, WAV, FLAC, TTF, OTF, Fluent ; export web : glTF et Basis par l'export (P8) | partie 014, §3.39 |
| `Q-21` surveillance macOS, période d'accalmie | DEC-295 (2), (4) ; défaut `watch.settle_ms` = 500 ms (à mesurer, `bench/surveillance-pertes`) ; contrôle après lecture en plus | partie 011, §3.16 |
| `Q-22` collision cuite commune à toutes les architectures | tranchée pour les modules qui prédisent ou rejouent : DEC-298 (1) ; ici : le cuiseur de collision est déclaré de classe « identique » | partie 014, §3.50 |
| `Q-23` premier morceau d'un son | **dans le paquet par défaut** (DEC-329) | partie 014, §3.46 |
| `Q-24` traductions | **fichiers par langue et par morceau (un morceau = un conteneur livré), sans identifiant de paquet ; seules les langues voulues sont cuites** (DEC-329) | partie 014, §3.48 |

### 2.3 Les questions des études (`002-…` §8), tranchées par DEC-332

| Question | Réponse du mainteneur | Où ce design l'applique |
|----------|------------------------|-------------------------|
| Q1 démon séparé ou module de l'éditeur | « un programme à part, qui garde son index » | programme `t3dd-cook`, un par projet et par machine (partie 010, §3.1) |
| Q2 livraison incrémentale | « permise si une cuisson complète de contrôle donne les mêmes octets » | `cook.release` exige un contrôle à jour et égal (partie 012, §3.26) |
| Q3 encodeurs C et C++ | « par pont natif ; crate-frontière avec son dossier d'`unsafe` » | `t3dd_texture_encode_bridge` (§10 de la tête), compilée par `cc` (DEC-344) ; le FBX se lit en Rust pur (`fbx-rs`) ; isolation par travailleurs |
| Q4 « cas de doute » | « règle de Git : un fichier modifié dans la même seconde que sa lecture est relu » | partie 011, §3.14 |
| Q5 aperçu des textures | « trois niveaux : aperçu sur GPU, rapide, final en fond » | partie 014, §3.42 |
| Q6 projets sous macOS | « hors des dossiers protégés ; l'état de la surveillance reste visible » | partie 011, §3.16.2 |

Et DEC-334 : « formats ouverts avec RDO : BC7, BC5, BC4 sur PC et consoles, ASTC sur Apple et mobiles ;
aucune compression neuronale » (partie 014, §3.43).

### 2.4 Ce que le brief demande ici

| Demande | Source | Prise en compte |
|---------|--------|-----------------|
| cook incrémental adressé par contenu, formats sans désérialisation, rechargement à chaud | brief P4, « But » | parties 012, 013 |
| niveaux de détail et simplificateur à nous, chaîne lisible sans désérialisation, cuisson incrémentale par réglage | brief P4 | **déjà conçus** par `014-rendu-de-la-scene` (`t3dd_geometry`, validé) ; ce design les appelle par le cuiseur des maillages, et la clé contient les réglages du simplificateur : changer un réglage ne recuit que les maillages touchés (partie 014, §3.44) |
| `bench/cook-incremental` : durée d'un recook après modification, seuil proposé ici | brief, « Critères » | partie 016, §12.1 : seuil proposé |
| surface minimale : import, cook, registre, événements | brief | partie 015, §9 |
| « Dans l'éditeur » : navigateur, glisser-déposer, état du cook, dépendances | brief | partie 015 |
| format cuit d'une scène conçu ici depuis le document de P1 | brief | partie 014, §3.45 ; choix du format par `bench/cuisson-formats` (T-DOC-7) |
| raccorder `t3dd_ui` (polices, images) au pipeline | brief | cuiseur des polices et des images d'interface (partie 014, §3.47) ; le raccord du côté `t3dd_ui` est une demande à son design (§2.8) |
| études d'entrée obligatoires (DEC-150) | brief, table | chaque technique retenue est rangée : T-IO-3 à T-IO-7, T-IO-11 (§8 de la tête) ; cuisson des cheveux, collisions, animation, navigation, monde, audio, effets : contrat par type ici, cuiseur dans le design de chaque domaine (partie 014, §3.50) ; T-EDI-10 (partie 011) ; T-CAO-1 (partie 014) ; T-WEB-15, T-WEB-16 : export (P8) |

### 2.13 Demandes reçues des autres designs

| Demande | De | Réponse | Où et comment |
|---------|----|---------|---------------|
| D-5 : rang du conteneur dans chaque entrée du registre embarqué | `023-jeu-livre-au-joueur/026-…` | **accordée** | les 2 octets de bourrage de l'entrée deviennent `container` (`u16`, rang dans la liste du manifeste) ; partie 013, §3.37 ; lot `registre-cuisson-format` (format), `registre-cuisson-livraison` (écriture) |
| D-6 : `release_version`, `expires_unix_s`, `priority` et `role` par conteneur, section `app_files` écrite par `t3dd_bundle` | 023 | **accordée** | partie 013, §3.37 ; `ManifestWriter` public (option `write`) ; `cook.release.priorities` ; refus d'une version qui ne croît pas ; mêmes lots |
| D-7 : classe d'étendue « démarrage » (`cook.pack.boot_codec`, `cook.pack.boot_class_max_bytes`, classe forcée par asset, jamais un niveau) | 023 | **accordée** | partie 013, §3.34 ; drapeau `boot_class` de l'étendue ; réglages partie 015 ; lot `registre-cuisson-livraison` |
| D-8 : conteneur de correctif à plusieurs fichiers, étendues `by_identity`, écrivain de table exposé à `t3dd_bundle` | 023, DEC-360 | **accordée** | drapeau `patch`, section `bases`, drapeau `by_identity`, `ContainerWriter::new_patch` et `add_reused_extent` publics ; exception à « `file` = 0 » écrite (partie 013, §3.32, §3.36.1) ; lot `registre-cuisson-format` |
| D-2, D-3, D-4, D-11, D-14 | 023 | sans objet ici | adressées à 017 (connecteur HTTPS, montage paresseux, clés, préfixe zstd, montage à décalage) |
| (1) morceaux d'un son coupés aux limites des paquets Opus ; (2) fiche cuite d'un son : forme de lecture, tête décodée, descripteurs de sonie, en charge en ligne ; (3) cuiseur « son » par le contrat par type | `020-audio/011-…` | **accordées** | (1) la règle du §3.46 de la partie 014 coupe « aux frontières de trames du codec » : pour l'Opus, ce sont les limites de paquets ; (2) la fiche est une donnée riche de la sorte `sound`, écrite par le cuiseur de l'audio dans l'étendue d'en-tête du paquet (en ligne), sous son type ; ce design n'en fixe pas les champs ; (3) `CookKind` (partie 013, §3.38) ; le cuiseur de l'audio (lot `audio-cuisson`) remplace la sorte `sound` PCM de ce design par une version neuve du même `KindId` |
| R-PTC-8 : sortes `effect`, `effect_scaling`, `effect_cache`, `effect_screen` et métadonnées de planche ; import de `.particles.json` de Trillion3D et de VDB | `026-particules/019-…` | **accordée** | les quatre sortes s'enregistrent par `KindTable::register_cook` depuis le design des particules ; leurs métadonnées de planche sont des étiquettes et des données riches de leur sorte ; deux traducteurs neufs dans `t3dd-import` (`I/src/translators/particles_json.rs`, `I/src/translators/vdb.rs`, possédés par le lot `particules-caches` de 026) et une ligne chacun dans `I/src/translators/mod.rs` (ligne partagée, partie 016 §14.0) ; lecteur VDB en Rust : `vdb-rs` 0.6.0 (MIT, crates.io lu le 2026-12-18) au banc de 026 ; OpenVDB en C++ reste exclu (T-NON-29) |

## Ce qui existe déjà et que ce design réutilise

Rien de ce qui suit n'est réécrit ici. Chaque ligne nomme le fichier et la section qui fait foi.

| Ce qui existe | Où (fichier, section) | Ce que ce design en prend |
|---------------|-----------------------|---------------------------|
| `AssetId(u128)`, forme textuelle de 32 chiffres hexadécimaux | `crates/t3dd_base/src/id.rs` ; `001-socle-…/011-core-api-publique.md` | l'identité d'un asset, telle quelle |
| `ContentHash` (BLAKE3, 32 octets), `ContentHasher` sans allocation, empreinte d'un long contenu en parties jointes | `crates/t3dd_collections/src/content_hash.rs` ; `core.md` §3.4 | toutes les empreintes (sources, sorties, clés d'actions) ; le hachage parallèle des grosses sources |
| `BoundedQueue<T>`, `SequencedRing`, ordre stable d'un graphe d'indices | `t3dd_collections` (`core.md` §3.4) | file de la surveillance, publication de l'instantané, ordre de la clôture et de ses composantes |
| `AssetHandle` (poignée générationnelle, `define_handle!`) | `crates/t3dd_ecs/src/identity/mod.rs` (design validé `004-monde-entites-et-composants/`) ; DEC-338, précision de DEC-342 | réexportée par `t3dd_asset`, jamais redéfinie (F-12) |
| Dossiers de la personne (configuration, données, cache, exécution) | `t3dd_user_folders` | l'index et le magasin vivent sous le cache de la personne |
| Lancement de processus enfants, arbre arrêté, fin sans sondage, transport de commandes par processus (`ChildTransport`), lancements ponctuels (`ToolRuns`) | `t3dd_process_transport` ; `013-shaders-et-pipelines/004-…` §3.11 (demande à `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, lot `core-lancements-ponctuels`) | travailleurs, importeurs, programme de cuisson servi comme fournisseur de commandes |
| Ordonnanceur, fils dédiés, travaux de fond en pas | `005-ordonnanceur-de-taches/` (§3.11, §3.13) | les fils du programme de cuisson ; le balayage |
| Réglages déclarés une fois, portées, valeur effective et origine | `001-socle-…/163-reglages-sommaire-et-validation.md` | tous les réglages (partie 015) |
| Commandes, classes `observe`, `control`, `persist`, `destroy`, `external`, travaux longs (`Entry::Background`, `job.progress`, `job.cancel`, `job.pause`), sujets d'événements, essai à blanc | `007-commandes-et-pilotage/005-…` §3.7, §3.8 ; `004-…` (classes) | toute la surface (partie 015) |
| Forme résolue d'un document : à plat, à jour, déterministe, ses dépendances, une empreinte par objet | `006-scenes-et-sauvegarde/006-editions-annulation-et-reglages-de-scene.md`, §3.17 | l'entrée du cuiseur des scènes (partie 014, §3.45) |
| `AssetRef(AssetId)` dans les composants ; chemin refusé ; état « non chargé » | `006-…/004-identites-compositions-et-documents.md`, §3.10 | les liens que la cuisson suit (dépendances dures) |
| `DocumentResolver`, index des documents remplacé en P4 par le registre | même fichier, §3.10 ; `013-risques-reponses-et-attendus.md`, « Attendu des designs à venir » | la vue de l'index le réalise (partie 011, §3.11.3) |
| Clé du cache local de la forme décodée (empreinte du fichier, formes et versions des types, version du format) | `006-…/005-projection-chargement-et-enregistrement.md`, §3.12 | la clé de l'action « scène cuite » la contient (partie 014, §3.45) |
| `t3dd_geometry` : paquets de triangles, simplificateur, chaîne de niveaux, hiérarchie, codage de disque de la géométrie dense ; « même code à la cuisson de P4 » | `014-rendu-de-la-scene/003-architecture.md`, §3.7 ; `013-…`, `015-…` (lot `geometrie-compacte`) | le cuiseur des maillages l'appelle (partie 014, §3.44) |
| Chaîne des shaders : clé d'un travail par contenu, cache des travaux, paquet signé, service de rechargement, `notify` 9.0.0 | `013-shaders-et-pipelines/004-…`, §3.11, §3.12 | la compilation des shaders est **une action** de la cuisson (partie 012, §3.19) ; la surveillance générale reprend `notify` 9.0.0, comme ce design le demandait (§13.6 de `013-…`) |
| Codeur et décodeur GDeflate à nous (lot `flux-gdeflate`, déplacés dans `t3dd_io` par 017) | `014-rendu-de-la-scene/015-…` ; `017-…/010-…` §3.13 | codeur GDeflate pour les étendues que le profil demande en GDeflate |
| Navigateur de contenu de l'éditeur (dossiers, liste, tuiles, fil d'Ariane, collections `editor.collection.create`) | `009-editeur/011-editeur-surface-de-commande.md`, `018-editeur-calibreur-et-document-de-scene.md` point 3 | ce design le nourrit par la source `asset` (partie 015) |
| Calcul sur la carte, file de calcul, temps GPU | `010-carte-graphique/` | aperçu N0 des textures (partie 014, §3.42) |
| Signature Ed25519, clé de développement de la machine, graine de livraison | `013-…/004-…` §3.11 (`machine_key`, `shader_build.key.release_seed`) | même mécanisme pour la signature des tables de conteneurs : profil de développement = clé de la machine, livraison = graine nommée par `cook.release.key_seed` |
| `project.create` : fichiers ignorés, LFS verrouillable, pilote de fusion (DEC-145) | `t3dd_project` | les motifs des fichiers d'identité et des graphes gardés (demande au §2.8) |

## Qui possède quoi avec le chargement (017)

### 2.5 Partage

Cette table reprend celle de 017 (partie 008 §2.5) et la complète. Aucune ligne n'est possédée deux
fois.

| Sujet | 018 (ce design) | 017 |
|-------|-----------------|-----|
| Identité (`AssetId`, `AssetPackageId`), nom lisible | définit (`AssetPackageId` dans `t3dd_asset`) | lit |
| Format du paquet, de la table d'un conteneur, de l'en-tête | définit, écrit ; offre l'interface de lecture dans `t3dd_asset` (`ContainerTable`, `AssetPackageView`) | lit par cette interface |
| Compression : codec par étendue, niveau, trame zstd, dictionnaires | choisit et écrit | décode ; mesure les décodeurs |
| Chiffrement, signature | écrit (clés du projet) | déchiffre, vérifie |
| Ordre des paquets sur le disque | écrit, d'après les traces | fournit les traces (`RequestTrace`) |
| Classes de charges (en ligne, diffusées, optionnelles) | décide par sorte, écrit dans la table | lit |
| Premier morceau d'un son dans le paquet | écrit | lit d'abord |
| Préparation des textures avant zstd | définit le format (`t3dd_asset::conditioning`), transforme à la cuisson, écrit les vecteurs d'essai | inverse au chargement ; mesure contre GACL |
| `AssetHandle` (type) | réexporte dans `t3dd_asset` le type de `t3dd_ecs` (DEC-338, DEC-342) | possède la table des résidents |
| Contrat par type | possède la table des sortes (`KindTable`) et la moitié « cuisson » (`CookKind`) | possède la moitié « runtime » (`RuntimeKind`), enregistrée dans la même entrée |
| Détection d'un changement de source, recuisson, événement `cook.package_written`, orchestration du rechargement | possède (module `cook_link`) | possède la primitive `stream.replace` |
| Magasin local de cuisson, table de développement | possède, écrit | lit comme sources `LocalFile` montées par la table de développement |
| Jeu d'étendues témoin de la calibration (F-17) | choisit (traces), écrit dans le paquet de démarrage | lit et mesure |
| Manifeste du jeu (conteneurs, paquet de démarrage, ordre d'installation des téléchargements) | écrit | lit |
| Clé publique de confiance (`io.trust.project_key`) | écrit dans le projet | lit |
| Cache d'installation, étage froid, téléchargement | — | possède |
| Registre embarqué | écrit dans le paquet de démarrage | aucune requête au runtime chaud ; le jeu le lit par `t3dd_asset` |

### 2.6 Les exigences du chargeur sur le format (`F-1` à `F-17`)

Toutes sont **prises**. Aucune n'est refusée : aucune question ne remonte au mainteneur (risque R-5 de
017 levé). Deux sont précisées, dans ce texte, sans retirer de promesse.

| Id | Réponse | Où |
|----|---------|----|
| F-1 | table lue en une lecture : en-tête fixe de 512 octets (décalages au §3.30 de la partie 013), puis seize sections à disposition fixe (`zerocopy`), alignées sur 16 octets, taille totale dans l'en-tête | partie 013, §3.30 |
| F-2 | recherche en temps constant : table à adressage ouvert, capacité en puissance de deux ≥ 2 × paquets, sondage linéaire de longueur bornée (`max_probe` écrit dans l'en-tête, ≤ `cook.pack.max_probe`, défaut 16) | partie 013, §3.31 |
| F-3 | étendues : décalage, taille sur disque, taille décodée, codec, empreinte BLAKE3, nombre de blocs ; **précisions** : un champ `file: u16` (rang dans la liste des fichiers de la table ; 0 = le fichier de la table) sert la table de développement ; dans un conteneur livré, toujours 0 ; un drapeau `tiled` et un champ `first_tile: u32` disent quelles tuiles d'une texture éparse couvre l'étendue (partie 013, §3.32 ; partie 014, disposition des mips) | partie 013, §3.32, §3.35 ; demande à 017 (§2.8) |
| F-4 | clôture dure par paquet, triée des feuilles vers la racine, composantes fortement connexes marquées | partie 013, §3.33 |
| F-5 | charges diffusées par asset, en étendues séparées, avec la taille en mémoire par genre | partie 013, §3.32 |
| F-6 | ensemble fermé de codecs ; trame zstd de 1 à 4 blocs logiques ; ≤ 256 Kio décodés | partie 013, §3.34 |
| F-7 | dictionnaires rangés en étendues, référencés par numéro | partie 013, §3.34 |
| F-8 | chiffrement facultatif par conteneur, AES-256-GCM ou ChaCha20-Poly1305, étiquette par étendue | partie 013, §3.36 |
| F-9 | signature Ed25519 de la table, empreintes des étendues dans la partie signée | partie 013, §3.36 |
| F-10 | `F_ALIGN` = 16 384 octets ; bourrage compté dans le rapport de livraison | partie 013, §3.32 |
| F-11 | version du format dans l'en-tête ; inconnue = refus nommé | partie 013, §3.30 |
| F-12 | `AssetHandle` de `t3dd_ecs` (déjà écrit, `define_handle!`), réexporté par `t3dd_asset` (DEC-338, précision de DEC-342), sans donnée derrière | partie 013, §3.38 ; API partie 015 |
| F-13 | marque « à la demande » d'un conteneur, adresse de sa source, taille totale | partie 013, §3.30 |
| F-14 | liste des pipelines par paquet (identifiants de recettes et valeurs, venus de l'action des shaders) | partie 013, §3.32 |
| F-15 | les étendues de la géométrie dense (un bloc par groupe, DEC-320) sont des étendues de taille variable comme les autres | partie 013, §3.32 |
| F-16 | étiquette `Conditioning` de `t3dd_io` (017, partie 014 : `None`, `BcnV1`, `AstcV1`, `Gacl`), reprise telle quelle dans l'étendue ; 018 en possède le format et la transformation ; **précision** : la version 1 est la séparation des octets par position dans le bloc, sans perte ; l'ASTC n'entre que si le banc y trouve un gain | partie 013, §3.37.1 |
| F-17 | jeu d'étendues témoin : 8 à 32 étendues réelles par sorte et par codec, choisies parmi les plus fréquentes des traces, marquées `calibration_probe` dans la table du paquet de démarrage | partie 013, §3.37 |

### 2.7 « Elle fait, nous faisons » : vue d'ensemble

| L'app de référence fait | Nous faisons | Gain attendu | Banc qui le prouve |
|-------------------------|--------------|--------------|--------------------|
| cuisson à vide de 28 s (Lyra), 68 s (City Sample), 30 min (Fortnite) ; évaluation des dépendances en série (`004-…` §1.2) | programme de cuisson vivant, révisions et durabilité : « rien n'a changé » = un test | cuisson à vide ≤ 50 ms chaud, ≤ 1 s froid à 4 000 assets (cible) | `bench/cuisson-vide` |
| incrémental opt-in, liste d'autorisation de classes, recuisson complète par défaut (`AST-F3`) | incrémental par défaut, hermétique par construction, coupure précoce | aucune recuisson par prudence ; un tiers de recuisson évité sur un changement typique | `bench/cuisson-coupure-precoce`, `bench/cook-incremental` |
| « ne livrez pas en incrémental » | livraison incrémentale si le contrôle complet donne les mêmes octets (DEC-332) | tout le gain de l'incrémental jusqu'à la livraison | `bench/cuisson-reproductibilite` |
| cuisson et import sur le fil de jeu, objets d'éditeur, collectes (`AST-F1`, `AST-F10`) | travailleurs et importeurs à part ; aucun ramasse-miettes | éditeur fluide ; débit qui suit les cœurs | `bench/import-isole`, `bench/cmp-cuisson` |
| reparcours de l'arbre à chaque lancement sous macOS (`AST-F4`) | index persistant partout, balayage de fond borné | démarrage indépendant de la taille | `bench/balayage-demarrage` |
| pertes d'événements écartées en silence (`AST-F15`) | relecture bornée sur chaque signal de perte | jamais un « à jour » faux | `bench/surveillance-pertes` |
| hachage complet des sources (`AST-F16`) | date et taille, règle de la même seconde | lecture seulement en cas de doute | `bench/date-taille-meme-seconde` |
| « Fast » puis « Final » sur le processeur, aspect qui change en silence (`005-…` §1) | aperçu sur la carte, rapide, final ; niveau affiché | aperçu en millisecondes, niveau dit | `bench/encodeurs-textures` |
| bibliothèque FBX dans l'éditeur, panne fatale (`AST-F22`) | importeur à part, `fbx-rs` en Rust pur | panne isolée ; import plus court | `bench/import-isole` |
| éviction par âge seul (§6 de la spec) | taille et ancienneté | disque borné | `bench/cuisson-cache` |
| redirecteurs matérialisés (`AST-F6`) | identité dans le fichier d'identité | renommer ne touche aucun référent | essai `rename_touches_no_referrer` |

### 2.8 Ce que ce design demande aux autres designs

| Design | Demande | Comment |
|--------|---------|---------|
| 017 (brouillon) | (a) lire le champ `file`, le drapeau `tiled` et le champ `first_tile` de l'étendue (F-3 précisée ; le chemin éparse s'en sert pour savoir quelles tuiles une étendue couvre) et monter la **table de développement** comme une source à plusieurs fichiers ; (b) ajouter à `t3dd_zstd_c_bridge` la fonction `compress_to(dst, src, level, dict)` (une trame, paramètres figés pour l'identité : `nbWorkers` = 1) et la garder **même si la version C ne gagne pas le banc des décodeurs**, car elle est le codeur de la cuisson ; (c) dans un hôte de développement, l'échec `stream.dependency_missing` part en événement que `cook_link` écoute (il l'est déjà : `stream.load_failed`) | (a) et (b) **accordées par DEC-344** (`compress_to` sous l'option `encode` de `t3dd_zstd_c_bridge`, jamais dans le jeu livré) ; précision dans le texte de 017, avant sa validation |
| 017 (brouillon), contrat par type | déclarer dans `t3dd_streaming` `pub struct RuntimeKindRef(pub &'static dyn RuntimeKind)`, qui réalise `t3dd_asset::RuntimeKindSlot` (`as_any`), et l'enregistrer par `KindTable::register_runtime` au démarrage du module `streaming` ; le relire par `downcast_ref::<RuntimeKindRef>()` (partie 015, §4.1) ; emplacement : `ST/src/kinds/**`, lot `stream-chargeur` de 017 | précision dans le texte de 017 (partie 014 de 017, §4.2), avant sa validation |
| 017 (brouillon), espace de travail | le lot `p4-espace-de-travail` de 017, seul propriétaire du `Cargo.toml` racine pour P4, écrit aussi les clés de ce design : `zerocopy` (si absente), `file-id`, `redb`, `notify` (déjà), `reflink-copy`, `zune-jpeg`, `zune-png`, `exr`, `ddsfile`, `tobj`, `openusd`, `fbx-rs`, `hound`, `claxon`, `intel_tex_2`, `cc`, `aes-gcm`, `chacha20poly1305`, avec les versions et options du §10 de la tête, et le membre neuf `t3dd_texture_encode_bridge` dans l'espace de travail ; la **ligne de `tools/crates.tsv`** d'une crate neuve est écrite par le lot qui la crée (DEC-226), pas par ce lot | précision dans le texte de 017 (partie 015 de 017, §14) ; les lots de ce design en dépendent |
| `013-shaders-et-pipelines` (validé) | tenir sa promesse du §3.12 (« ce service passera alors par elle ») : (1) le service des shaders **s'abonne** à la surveillance de P4 (`watch.subscribe`) : un seul `notify`, un seul réglage d'accalmie (`watch.settle_ms`), un seul repli par sondage ; `shader_build.service.settle_ms`, `.fallback_poll_ms`, `.watch_fallback` et sa dépendance `notify` sont retirés (partie 011, §3.15.5) ; (2) ses travaux compilés vont dans le magasin (`cook.store.lookup`, `.stage`, `.commit`) : `shader_build.job_cache.dir` devient le magasin, et son dossier partagé en lecture devient `cook.store.shared_read_dir`, la même promesse (partie 012, §3.23.1) ; (3) la compilation d'une recette demandée par la cuisson est l'action `compile_shaders` | précision écrite aux §3.11 et §3.12 de `013-shaders-et-pipelines/004-chaine-de-compilation-et-rechargement.md`, et les fichiers de `t3dd_shader_build` qu'elle touche, par le lot `registre-cuisson-raccord-shaders` (partie 016, §14) |
| `006-scenes-et-sauvegarde` | (a) le registre réalise `DocumentResolver` (vue de l'index) ; (b) `scene.open {mode: "play"}` d'un hôte de développement lit d'abord la scène cuite par `cook.output.get` sous la clé de §3.12 ; (c) l'`AssetId` d'un document du moteur est sa `DocumentKey` (mêmes 128 bits), sans second champ | précision dans son texte par le lot `registre-cuisson-scenes` |
| `009-editeur` | le navigateur lit une `BrowserSource` (trait objet) ; la source `asset` de ce design s'y branche ; `editor.collection.create` appelle `asset.collection.create` et ne garde que la place de la collection dans la colonne : un seul écrivain du nom et du fichier (partie 011, §3.17) | précision dans son texte par le lot `registre-cuisson-editeur` |
| `008-modules-et-compilation` (workspace) | une règle du contrôle de conformité : dans les fichiers de `crates/t3dd_cook/src/kinds/**` et `crates/t3dd_import/src/translators/**`, aucun appel à `std::fs`, `std::env`, `std::time`, `std::process`, `std::net`, ni aux fonctions transcendantes des flottants (`sin`, `cos`, `exp`, `pow`, `ln`…) : `libm` seulement | demande à l'agent qui conduit, qui écrit seul dans `tools/` ; d'ici là, l'essai `kinds_name_no_ambient_call` de `t3dd_cook` lit ces fichiers |
| `t3dd_project` (`project.create`, DEC-145) | ajouter aux fichiers créés : `*.t3dd` en texte avec le pilote de fusion du moteur, `*.t3dd-graph` en binaire ; les sources lourdes en LFS verrouillable (déjà) | précision portée par le lot `registre-cuisson-identite-et-index` |
| `016-interface-en-jeu` (brouillon) | polices et images d'interface par les sortes `font` et `texture` de ce design | dans son design, avant sa validation |
| design de la physique (P5), de l'animation, de l'audio, du monde, des effets, de la navigation (P6) | brancher leurs cuiseurs par `CookKind` ; classe de déterminisme déclarée ; DEC-298 pour la collision | dans leurs designs |
| design des matières (`015-eclairage-et-matieres`) | cuiseur des matières et de leurs instances par `CookKind` ; parent dans la clôture dure ; erreur `cook.parent_missing` | dans son texte |
| export web (P8) | cuiseur Basis pour le profil `web` ; demande des sources triangulées par `cook.output.get` | dans son design |

### 2.9 Les cas limites de la spec (`CL-1` à `CL-35`)

| Cas limite | Réponse du design | Où |
|------------|-------------------|----|
| `CL-1` résolution d'un chemin renommé qui balaie sous verrou | aucune résolution par chemin ; identité dans l'index en mémoire ; inconnue = état `orphan` | partie 011, §3.9 |
| `CL-2` renommage et redirecteurs, coût par référent | renommer = deux renommages, aucun référent ouvert | partie 011, §3.9 |
| `CL-3` date comme preuve | date, taille, identifiant de fichier, règle de la même seconde | partie 011, §3.14 |
| `CL-4` cache froid, écriture différée, travail perdu au plantage | journal durable avant chaque réponse ; instantané compacté en fond | partie 011, §3.10 |
| `CL-5` fichiers d'un transfert non fiable | un fichier qui échoue au contrôle après lecture revient en attente ; trois échecs : état `failed` dit | partie 011, §3.16.1 |
| `CL-6` paquets qui se multiplient (un fichier par objet) | index de 160 octets par entrée ; requêtes par sorte et par dossier sans parcours ; `bench/index-assets` à 10⁶ | partie 011, §3.10 |
| `CL-7` dépendance découverte tard | suspension de l'action, reprise avec l'entrée fournie | partie 012, §3.20 |
| `CL-8` clé qui dépend d'un réglage global | tout réglage lu passe par `CookInputs::setting` et entre dans la trace | partie 012, §3.20 |
| `CL-9` version écrite à la main | empreinte calculée du code | partie 012, §3.19 |
| `CL-10` valeurs non déterministes | classes de déterminisme ; mode vérifié | partie 012, §3.25, §3.26 |
| `CL-11` sorties avec journaux libres | un cuiseur n'émet que des messages typés (`CookOutputs::message`), déterministes, gardés avec le résultat | partie 015, §4.2 |
| `CL-12` latence du magasin partagé | coupure au-delà de `cook.team_cache.slow_ms`, dite | partie 012, §3.24 |
| `CL-13` paquets générateurs, garanties d'ordre | le générateur est une action ; ses paquets générés sont ses sorties ; aucun ordre de travailleur imposé | partie 013, §3.29 |
| `CL-14` pression mémoire, collectes | aucune collecte ; réserve en octets par travailleur ; une action attend sa mémoire et c'est dit | §6 de la tête |
| `CL-15` sauvegarde occupée par les shaders | la compilation des shaders est une action à part, en parallèle ; le paquet référence les pipelines | partie 013, §3.32 |
| `CL-16` collision d'identifiants à la livraison | 128 bits aléatoires, refusés à la création ; doublon dans un manifeste = erreur nommée avant toute écriture | partie 011, §3.8 |
| `CL-17` cuisson « sans version » | chaque paquet porte la version de son format ; le lecteur refuse une version inconnue (F-11) ; la forme résolue liste versions et formes des types | partie 013, §3.30 |
| `CL-18` références cachées non repointées au rechargement | poignées générationnelles ; aucune référence brute ; version lue par les détenteurs | partie 012, §3.28 ; 017 §3.23 |
| `CL-19` deux domaines source et optimisé | aucune copie optimisée (DEC-329) | — |
| `CL-20` événements perdus ou rejoués | relecture bornée ; rattrapage au démarrage par l'index | partie 011, §3.13, §3.15 |
| `CL-21` renommage vu comme suppression et ajout | appariement par identifiant de fichier | partie 011, §3.15.4 |
| `CL-22` fichier pas fini d'écrire | accalmie, stabilité, contrôle après lecture, accès exclusif sous Windows | partie 011, §3.16.1 |
| `CL-23` dossier surveillé absent | une racine absente est un état (`root_missing`) ; elle est reprise quand elle apparaît (son parent est surveillé) | partie 011, §3.15 |
| `CL-24` matière sans shader valide | l'échec de compilation fait échouer l'action `compile_shaders` ; le paquet n'est pas écrit ; erreur nommée | partie 013, §3.32 |
| `CL-25` plateforme sans donnée audiovisuelle | domaines du profil ; exceptions déclarées par sorte | partie 013, §3.38 |
| `CL-26` texture non diffusable | la sorte décide ; une texture cube ou de volume que le profil ne sait pas diffuser écrit tout en ligne, dit au rapport | partie 013, §3.32 |
| `CL-27` instance de matière sans parent | erreur de cuisson `cook.parent_missing` | partie 014, §3.50 |
| `CL-28` collision de navigation non cuite | profil qui exige le cuit sans la donnée = erreur de cuisson, jamais au chargement | partie 014, §3.50 |
| `CL-29` son d'un seul morceau, son très long | un seul morceau : tout en ligne ; au-delà de `cook.sound.chunk_warn` : avertissement | partie 014, §3.46 |
| `CL-30` face de police imbriquée | une face est toujours une charge à part, en ligne ou diffusée, quelle que soit sa place dans la source | partie 014, §3.47 |
| `CL-31` ressource de langue trop récente | refusée, jamais lue comme ancienne | partie 014, §3.48 |
| `CL-32` import qui refuse | messages typés par cas, les autres fichiers continuent | partie 014, §3.39 |
| `CL-33` « relire » sur un ancêtre | relecture bornée de l'ancêtre, étalée ; coût mesuré par `bench/surveillance-pertes` | partie 011, §3.15.1 |
| `CL-34` cache du registre sur un partage | un index par machine, hors du dépôt ; volume réseau toujours comparé par empreinte | partie 011, §3.10, §3.14 |
| `CL-35` valeur du code et valeur livrée | un seul défaut, déclaré dans `t3dd_settings`, lu avec son origine | partie 015, « Réglages » |

### 2.10 Les invariants de la spec (`INV-1` à `INV-12`)

| Invariant | Tenu par |
|-----------|----------|
| `INV-1` nom unique, insensible à la casse | l'identité est le numéro ; deux chemins qui ne diffèrent que par la casse sont signalés (`asset.path_case_clash`) pour les systèmes de fichiers sensibles à la casse |
| `INV-2` asset = (paquet, nom) | asset = `AssetId` ; un objet interne = (`AssetId`, chemin stable de l'objet, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.8) |
| `INV-3` une référence souple ne force pas le chargement | lien `soft` : jamais dans la clôture ; chargé en fond par 017 |
| `INV-4` le registre ne tient aucune référence forte | l'index ne tient que des identités et des empreintes |
| `INV-5` aucun événement sous verrou ni hors du fil voulu | événements émis par `cook-plan` après publication |
| `INV-6` une clé n'identifie qu'une valeur | clé statique + trace vérifiée ; une sortie est nommée par son empreinte |
| `INV-7` fonction pure, version qui suit le comportement | hermétisme ; empreinte calculée du code |
| `INV-8` un cache n'est jamais la vérité | tout se reconstruit depuis le projet ; `cook.store.clear` sans perte |
| `INV-9` paquet écrit après toutes ses préparations | `assemble_package` ne part qu'avec toutes ses entrées fournies |
| `INV-10` dépendances normalisées, triées, sans doublon | la trace est triée par entrée avant le hachage du résultat |
| `INV-11` paquet partiellement chargé jamais sauvegardé | sans objet : aucun paquet n'est « chargé » puis sauvegardé ; une sortie est écrite une fois |
| `INV-12` aucune valeur non déterministe dans un paquet | classes, contrôle d'hermétisme, mode vérifié |

### 2.11 Les trous de pilotage de la spec (§16)

| Trou relevé chez l'app de référence | Commande ici |
|-------------------------------------|--------------|
| annuler une cuisson, vider ses résultats : aucune commande | `job.cancel` du travail de `cook.run` ; `cook.store.clear` |
| progression et statistiques seulement au journal | `job.progress`, `cook.status`, `cook.store.status`, `cook.team_cache.status` |
| aucun abonnement aux événements du registre ni de la cuisson | sujets `asset.changed`, `asset.scan`, `cook.*`, `watch.*` |
| requêtes de registre non exposées hors code annoté | `asset.get`, `asset.list`, `asset.find`, `asset.deps`, `asset.referrers` |
| réglages de la surveillance et de l'import par interface seulement | `setting.*` sur `watch.*`, `scan.*`, `import.*` ; `import.recipe.set` |
| lister et traiter les changements de sources en attente | `watch.pending.list`, `watch.rescan` |
| importer, réimporter sans commande générique | `import.files`, `import.reimport` |
| lire la progression et les résultats d'un import | `job.progress`, événements `import.done`, `import.failed` |
| filtrer, chercher, changer d'échelle dans le navigateur | `asset.find` ; l'échelle et la vue restent aux commandes `editor.*` existantes |
| latence, options et nombre de racines de la surveillance fixés dans le code | `watch.latency_ms`, `watch.max_roots`, `watch.settle_ms` |

### 2.12 Ce que ce design ne reprend pas de l'app de référence (spec §12)

| Comportement discutable | Ce que ce design fait à la place |
|-------------------------|----------------------------------|
| redirecteur comme objet de contenu | aucun redirecteur : la référence porte l'identité |
| identité fondée sur un nom qui porte aussi le chemin | numéro invisible et nom lisible à part (DEC-328) |
| clés par concaténation de textes et de versions écrites à la main | empreinte BLAKE3 de champs à longueur écrite, code compris |
| date comme seule preuve de fraîcheur | règle de la même seconde |
| cuisson qui retient un graphe d'objets d'éditeur | actions pures, aucun objet gardé |
| trois formats de livraison | un seul conteneur |
| mode « itératif » à base de dates | un seul mécanisme incrémental |
| évènements seulement sur le fil de jeu | sujets abonnables de partout, émis dans l'ordre des numéros |
