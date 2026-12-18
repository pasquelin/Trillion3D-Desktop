# registre et cuisson — 3.29 à 3.38 : format des paquets et des conteneurs
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

Ce que 017 exige du format (F-1 à F-17, partie 008 §2.6 de 017) est tenu ici, octet par octet. Tout
nombre est en petit-boutiste. Toute structure à disposition fixe se lit en place par `zerocopy`
(`FromBytes`, `KnownLayout`, `Immutable`) ; aucune n'a d'octet de remplissage non écrit : le bourrage
est explicite et écrit à zéro (une cause de non-reproductibilité de moins, `007-…` §2).

### 3.29 Le paquet : l'unité de cuisson (Q-3, DEC-328)

- **Un paquet** = un asset primaire et ses objets internes, sous une identité `AssetPackageId(u128)`
  (type de `t3dd_asset` ; le nom `PackageId` est pris par les paquets de shaders de `t3dd_shader`).
  Pour un asset d'un fichier ou d'un document, `AssetPackageId` a les 128 bits de son `AssetId`.
- **Un paquet généré** (cellule d'un monde, découpage) : `AssetPackageId` = 128 premiers bits de
  `ContentHash("t3dd.generated.v1", parent, clé du générateur)` ; le générateur est une action
  comme une autre, dont la sortie est la liste des paquets générés.
- **La sortie de l'action `assemble_package`** est un fichier du magasin : un **paquet seul**, au format
  d'un conteneur à un paquet (§3.30), dont les étendues sont déjà compressées. Livrer, c'est concaténer
  des étendues et écrire une table : la livraison ne recompresse rien (§3.34).

### 3.30 Le conteneur : en-tête (F-1, F-11, F-13)

Un fichier `<nom>.t3c`. L'en-tête fait 256 octets ; la table suit, d'un seul tenant, et se lit en une
lecture de `table_bytes` octets (F-1).

| Champ | Taille | Contenu |
|-------|-------:|---------|
| `magic` | 8 | `T3DDCTNR` |
| `format_version` | 2 | version du format ; une version inconnue est refusée (`asset.format_version_unknown`, F-11) |
| `flags` | 2 | `encrypted`, `signed`, `on_demand` (F-13), `dev_table`, `boot` |
| `alignment` | 4 | `F_ALIGN` = 16 384 (F-10) |
| `table_offset`, `table_bytes` | 8 + 4 | la table commence à 256 |
| `file_count` | 2 | nombre de fichiers de la liste (1 pour un conteneur livré) |
| `package_count`, `extent_count`, `asset_count` | 4 + 4 + 4 | comptes |
| `dict_count` | 2 | dictionnaires zstd (F-7) |
| `slot_capacity_log2`, `max_probe` | 1 + 1 | table de recherche (§3.31) |
| `platform` | 32 | empreinte du profil de plateforme |
| `key_id` | 2 | clé de chiffrement (0 = aucune) ; `seal_algorithm` (1) : 0 aucun, 1 AES-256-GCM, 2 ChaCha20-Poly1305 (F-8) |
| `on_demand_total_bytes` | 8 | taille totale de la source téléchargée (F-13) |
| `on_demand_url` | 4 + 4 | décalage et longueur, dans la réserve de chaînes, de l'adresse de la source (F-13) |
| `content_root` | 32 | `ContentHash` de la table (toutes les sections), qui contient l'empreinte de chaque étendue |
| `signature` | 64 | Ed25519 de (`content_root` ‖ les 128 premiers octets de l'en-tête) ; zéros si non signé (F-9) |
| `sections` | 9 × 8 | décalage (u32) et taille (u32) de chaque section dans la table |
| bourrage | reste | zéros |

**Sections de la table**, chacune alignée sur 16 octets :

| Section | Élément | Rôle |
|---------|---------|------|
| `files` | `FileEntry` (16 octets : rang du nom dans la réserve de chaînes, longueur, taille du fichier) | F-3 précisée : la liste des fichiers ; le fichier 0 est le conteneur lui-même |
| `slots` | `Slot` (24 octets : `AssetPackageId` 16, rang du paquet 4, bourrage 4) | recherche en temps constant (§3.31) |
| `packages` | `PackageEntry` (64 octets) | §3.32 |
| `assets` | `AssetEntryCooked` (32 octets : `AssetId` 16, sorte 4, première étendue de charges 4, compte 4, drapeaux 4) | charges par asset (F-5) |
| `extents` | `ExtentEntry` (96 octets) | §3.32 |
| `closure` | `u32` (rangs de paquets) | F-4 |
| `pipelines` | `PipelineRef` (32 octets : empreinte de la recette et des valeurs de ses axes, `013-shaders-et-pipelines`) | F-14 |
| `dicts` | `u32` (rang de l'étendue qui porte le dictionnaire) | F-7 |
| `strings` | octets UTF-8 | noms de fichiers, adresse de la source, noms de mise au point (jamais lus au chemin chaud) |

### 3.31 La recherche d'un paquet en temps constant (F-2)

Table à adressage ouvert : capacité `2^slot_capacity_log2` ≥ 2 × `package_count` ; position de départ
= 64 bits de poids faible de l'identité modulo la capacité (les identités sont aléatoires) ; sondage
linéaire. À l'écriture, si un sondage dépasse `cook.pack.max_probe` (défaut 16), la capacité double ;
`max_probe` écrit dans l'en-tête borne la recherche : **au plus `max_probe` comparaisons de 16 octets**,
quel que soit le nombre de paquets. Une case vide a l'identité 0 (aucune identité tirée ne vaut 0 :
le tirage la refuse). Essai `lookup_probes_at_most_max_probe`.

### 3.32 Le paquet et ses étendues (F-3, F-5, F-6, F-10, F-14, F-15, EX-25)

**`PackageEntry`** (64 octets) : `id` (16), `kind` (4), `flags` (4 : `generator`, `generated`,
`has_optional`, `scc_root`), `first_asset` (4), `asset_count` (4), `header_extent` (4 : l'étendue en
ligne qui porte les données riches du paquet), `first_extent` (4), `extent_count` (4), `closure_start`
(4), `closure_count` (4), `scc` (4 : numéro de composante fortement connexe), `pipelines_start` (4),
`pipelines_count` (4).

**`ExtentEntry`** (96 octets) :

| Champ | Taille | Contenu |
|-------|-------:|---------|
| `file` | 2 | rang dans la liste des fichiers (F-3 précisée ; 0 dans un conteneur livré) |
| `codec` | 1 | 0 aucun, 1 LZ4, 2 zstd, 3 zstd avec dictionnaire, 4 GDeflate, 255 réservé neuronal (refusé à la lecture, DEC-332) |
| `conditioning` | 1 | §3.37.1 |
| `payload_class` | 1 | 0 en ligne, 1 diffusée, 2 optionnelle (EX-25) |
| `memory_kind` | 1 | 0 processeur, 1 carte, 2 les deux (F-5) |
| `blocks` | 2 | nombre de blocs logiques de 64 Kio (F-6) |
| `offset` | 8 | décalage dans son fichier, multiple de `F_ALIGN` (F-10) |
| `disk_len` | 4 | octets sur le disque |
| `decoded_len` | 4 | octets décodés ; une étendue zstd ≤ 262 144 (F-6) |
| `mem_bytes` | 4 | octets en mémoire une fois installée (F-5 : le budget se calcule avant la lecture) |
| `asset` | 4 | rang de l'asset propriétaire |
| `level` | 2 | niveau de la charge : mip, niveau de détail, rang du morceau de son, page de géométrie dense |
| `dict` | 2 | rang du dictionnaire (codec 3) |
| `frame_blocks` | 1 | trame zstd : 1 à 4 blocs logiques (DEC-329) |
| `flags` | 1 | `calibration_probe` (F-17), `dense_group` (F-15) |
| bourrage | 2 | zéros |
| `digest` | 32 | BLAKE3 des octets sur le disque (après chiffrement s'il y en a) |
| `seal_tag` | 16 | étiquette d'authentification (F-8) ; zéros sans chiffrement |
| bourrage | 10 | zéros |

**Les classes de charges** (EX-25, Q-14) : la sorte décide de la classe de chaque charge par son
contrat (§3.38) ; la table l'écrit ; 017 la lit. Une charge **optionnelle** absente (partie non
installée) n'empêche jamais le chargement : son étendue porte `file` vers un fichier marqué absent.
Règles par défaut des sortes de P4 :

| Sorte | En ligne | Diffusée | Optionnelle |
|-------|----------|----------|-------------|
| `texture` | les plus petits mips jusqu'à `cook.texture.inline_max_texels` de côté (défaut 64 : ce que demande l'affichage sans attente, à mesurer) | les autres | au-delà de `cook.texture.optional_min_texels` (défaut 8 192 de côté) si le projet le demande |
| `mesh` | le niveau le plus simple | les autres niveaux | aucun par défaut |
| `sound` | le premier morceau (DEC-329) | les suivants | aucun |
| `font` | la face si `font.load_policy = inline` | sinon, la face | aucun |
| géométrie dense | la racine de la hiérarchie | les groupes (`dense_group`, F-15) | aucun |

**Les pipelines** d'un paquet (F-14) : l'action `compile_shaders` rend, pour chaque matière du paquet,
la liste de ses recettes et valeurs d'axes (la forme de l'inventaire de `013-shaders-et-pipelines`
§3.6) ; le paquet écrit leurs `PipelineRef`, triés.

### 3.33 La clôture, les composantes, l'ordre (F-4, EX-16)

- **À la livraison**, pour chaque conteneur : graphe des liens `hard` entre paquets (index, §3.10 de la
  partie 011) ; composantes fortement connexes (ordre stable d'un graphe d'indices de
  `t3dd_collections`) ; pour chaque paquet, sa clôture transitive triée des feuilles vers la racine, une
  composante écrite d'un bloc et marquée par `scc`.
- **Une dépendance hors du conteneur** (dans un autre conteneur du même manifeste) est permise ; hors du
  manifeste, c'est une erreur de livraison (`cook.release_dependency_missing`).
- **Ordre sur le disque** : (1) les paquets du paquet de démarrage ; (2) l'ordre des traces de
  chargement enregistrées (`RequestTrace`, cuites comme des sources, partie 014 §3.50) : chaque paquet
  à sa première apparition ; (3) le reste, par composante, des feuilles vers la racine ; à égalité, par
  identité. Le même ordre donne les mêmes octets (essai `release_is_byte_identical_twice`).

### 3.34 La compression (F-6, F-7, EX-14 de 017)

- **À la cuisson**, chaque étendue est compressée par l'action `assemble_package`, avec le codec que le
  profil de plateforme et la sorte choisissent : textures et données riches en zstd (niveau
  `cook.pack.zstd_level`, défaut 19 en `final`, 3 en `preview` et `fast` ; à mesurer par
  `bench/codecs-blocs` de 017), géométrie dense selon `render.dense.disk_codec` (DEC-320), sons déjà
  encodés en `aucun`, petites tables en LZ4 si le profil lit plus vite le LZ4 (choix par
  `bench/codecs-blocs`).
- **Une étendue n'est gardée compressée** que si elle gagne au moins `cook.pack.min_gain_bytes`
  (défaut 1 024) **et** `cook.pack.min_gain_ratio` (défaut 0,05) ; sinon `aucun` (valeurs de départ :
  celles de l'app de référence, `001-…` flux 1 point 9, à mesurer).
- **Trame zstd** : 1 à 4 blocs logiques de 64 Kio (DEC-329) ; `cook.pack.zstd_frame_blocks` par sorte,
  fixé par le banc de 017.
- **Codeur** : libzstd par `t3dd_zstd_c_bridge` (demande de `compress_to` à 017, partie 009 §2.8),
  version épinglée, `nbWorkers` = 1 : mêmes octets partout pour une même version (`007-…` §3.2) ; la
  version entre dans l'empreinte du cuiseur.
- **Dictionnaires** (F-7) : éteints par défaut (`cook.pack.dictionaries = off`) ; allumés, une action
  `train_dictionary` par sorte et par profil, sur un échantillon tiré par graine, produit un
  dictionnaire ; il est une entrée tracée des paquets qui l'emploient et une étendue du conteneur.
- **GDeflate** : le codeur à nous du lot `flux-gdeflate` (déplacé dans `t3dd_io` par 017), pour les
  étendues que le profil demande en GDeflate (décompression sur la carte pendant un chargement).

### 3.35 La table de développement (AST-F18, matérialisation différée)

Pendant le développement, **rien n'est copié** vers un dossier cuit : le service écrit, par plateforme,
`<magasin>/dev/<plateforme>.t3dt`, un conteneur de drapeau `dev_table` dont :

- la liste des fichiers nomme les **fichiers du magasin** (paquets seuls, §3.29), par chemin relatif au
  magasin ;
- chaque étendue porte le rang de son fichier et son décalage dans ce fichier ;
- la table est réécrite d'un bloc (fichier temporaire, renommage) à chaque lot de paquets écrits ;
  son numéro de génération part avec `cook.package_written`.

017 la monte comme une source à plusieurs fichiers (demande au §2.8 de la partie 009) et l'ouvre
fichier par fichier, à la demande. Coût d'un changement : la réécriture de la table (O(paquets) octets,
environ 200 octets par paquet), jamais des données.

### 3.36 Chiffrement et signature (F-8, F-9, EX-16)

- **Chiffrement** (option du profil de livraison, `cook.release.encrypt`, défaut faux) : par étendue,
  AES-256-GCM (défaut, AES matériel sur ARMv8 et x86-64) ou ChaCha20-Poly1305. **Nonce** déterministe :
  96 premiers bits de `ContentHash(clé dérivée, digest des octets clairs, rang de l'étendue)` ; deux
  étendues de même contenu au même rang donnent les mêmes octets (reproductibilité), et une même paire
  (clé, nonce) ne chiffre jamais deux contenus différents. La clé vient de `cook.release.key_file`
  (hors du dépôt) ; son identifiant (`key_id`) seul est écrit.
- **Signature** : Ed25519 (`ed25519-compact`) sur l'empreinte de la table et l'en-tête (§3.30) ; profil
  de développement : clé de la machine (`machine_key`, la même que celle des shaders,
  `013-…/004-…` §3.11) ; livraison : graine de `cook.release.key_seed`, jamais la clé de développement
  (`dev.shipped_build.check` existe déjà). La clé publique du projet est écrite dans les réglages du
  projet (`io.trust.project_key`, lu par 017).

### 3.37 Paquet de démarrage, manifeste, registre embarqué, étendues témoin (EX-7, F-17)

**Le manifeste du jeu** (`game.t3dm`, conteneur sans paquet, table propre) : la liste des conteneurs
(nom, empreinte racine, taille, `on_demand`, ordre d'installation conseillé : le premier niveau, puis
l'ordre des niveaux du projet), le conteneur et le paquet de démarrage, les cultures cuites, la clé
publique attendue.

**Le paquet de démarrage** (drapeau `boot`) porte :

1. **le registre embarqué** (EX-7) : une étendue en ligne, disposition fixe : en-tête (comptes),
   entrées triées par `AssetId` (`AssetId` 16, `AssetPackageId` 16, sorte 4, rang des étiquettes 4,
   compte 2, bourrage 2), réserve d'étiquettes (clé 8 = `name_head`, valeur 8 ou rang dans une réserve
   de chaînes). **Filtre** : une liste d'étiquettes permises par sorte (`cook.release.registry_tags`),
   vide par défaut (seuls identité, paquet et sorte) ; aucune dépendance (la clôture est dans la table) ;
   aucune étiquette d'éditeur. Lu en place, sans désérialisation, par `EmbeddedRegistryView` ;
   recherche par dichotomie sur l'identité ;
2. **le jeu d'étendues témoin** (F-17) : pour chaque sorte (BC7, ASTC, géométrie, son) et chaque codec
   que le projet écrit, de `cook.release.probe_min` (8) à `cook.release.probe_max` (32) étendues **réelles**,
   choisies parmi les plus demandées dans les traces (à défaut de trace : tirage par graine), marquées
   `calibration_probe` ;
3. les traces de chargement, les plus petits mips des textures « racines », les pipelines du premier
   écran (liste de 017, partie 011 §3.24.2 de 017).

#### 3.37.1 La préparation des textures avant zstd (F-16, DEC-331, DEC-338)

`conditioning` de l'étendue (valeur sur le disque de l'étiquette `t3dd_io::Conditioning`, le seul type, 017 partie 014 ; 018 possède le format et la transformation, DEC-331) :

| Valeur | Nom | Transformation à la cuisson (sans perte) |
|-------:|-----|------------------------------------------|
| 0 | aucune | — |
| 1 | `bcn_v1` | blocs BC de `b` octets (8 pour BC4, 16 pour BC5, BC6H, BC7), N blocs : l'étendue devient `b` plans de N octets, le plan `k` réunissant l'octet `k` de chaque bloc, dans l'ordre des blocs |
| 2 | `astc_v1` | même règle sur les blocs de 16 octets de l'ASTC ; **n'est écrit que si** `bench/codecs-blocs` montre un gain au-delà du bruit (`005-…` de 017, DEC-331) |
| 16 à 31 | réservé | une version de préparation à champs (extrémités et indices séparés selon le mode du bloc), si le banc la trouve meilleure |
| 32 | `gacl` | réservé au format de préparation de GACL 1.2 (MIT) : **DEC-338** : « si le format de GACL bat nettement le nôtre au banc, on prend le format de GACL » ; écrit seulement après ce verdict, par une précision de ce texte |

- La transformation et son inverse de référence vivent dans `t3dd_asset::conditioning` (inverse de
  référence pour les essais ; l'inverse rapide, droit dans la destination, est à 017).
- **Choix par étendue** (`cook.texture.conditioning`, défaut `auto`) : la cuisson compresse l'étendue
  avec et sans préparation et garde la plus petite (une compression de plus par étendue ; coût publié
  par `bench/cook-incremental`).
- **Vecteurs d'essai** : `crates/t3dd_asset/tests/data/conditioning/**` : pour chaque format (BC4, BC5,
  BC7, ASTC 4×4, ASTC 6×6), un fichier de blocs et son fichier préparé ; 017 les lit dans
  `conditioning_round_trips`.

### 3.38 Le contrat par type (Q-14, EX-23, EX-24, DEC-328)

**Une entrée de la `KindTable` par sorte** porte les deux moitiés du contrat : `CookKind` (ce design)
et `RuntimeKind` (017). Un module qui déclare une sorte enregistre les deux, ou seulement la moitié
runtime dans un jeu (le jeu n'a pas les cuiseurs).

Ce que déclare `CookKind` (partie 015, §4) :

| Déclaration | Rôle |
|-------------|------|
| `kind()`, `steps()` | nom de la sorte et ses pas (`translate`, `encode`, `assemble_package`…) |
| `fingerprint(step)` | empreinte calculée du code (§3.19 de la partie 012) |
| `determinism(step)` | `identical` ou `tolerant` (§3.25 de la partie 012) |
| `domains()` | domaines du profil requis : `render`, `audio`, `animation`, `physics` ; un profil sans le domaine n'appelle pas la sorte, sauf `keep_on_platform_without(domain)` déclaré (le mouvement racine d'une animation sur un serveur, EX-24, CL-25) |
| `levels()` | niveaux de qualité qu'elle connaît |
| `memory(inputs)` | mémoire prévue d'une action (réserve des travailleurs) |
| `run(step, inputs, outputs)` | l'exécution, dans un travailleur |
| `payload_rules()` | les classes de charges par défaut (§3.32), surchargeables par la recette |

**Le rapport de cuisson** (`cook.report`, EX-23) se lit dans la table : rien ne dépend d'un code propre
à la sorte pour dire ce qui est en ligne, diffusé, optionnel (`AST-F14`).

**Règle « aucune source brute » (EX-24)** : `assemble_package` n'accepte que des sorties de pas
déclarés « cuits » par la sorte ; une sortie de `translate` (graphe, charges brutes) ne peut pas entrer
dans un paquet (`cook.raw_output_refused`).

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Essai ou banc |
|--------------------------------|--------------|--------------|---------------|
| chaque type écrit sa sortie cuite à sa façon ; retraits dispersés (`AST-F14`) | un contrat, une table qui dit tout | rapport sans code par type ; une sorte neuve n'écrit que ses pas | `cook_report_lists_inline_streamed_optional` |
| un mode de référence au cache de données dérivées, éteint ; octets recopiés dans chaque paquet (`AST-F18`) | table de développement qui désigne le magasin ; livraison par concaténation | aucun octet recopié en développement | `dev_table_points_into_store` |
| identifiant de 64 bits par empreinte du nom, collision fatale à la livraison (`AST-F8`) | 128 bits aléatoires, recherche bornée par `max_probe` | aucune livraison en échec par collision | `lookup_probes_at_most_max_probe` |
| bloc gardé compressé s'il gagne 1 Kio et 5 % ; un seul groupe ; Oodle (flux 1 point 9) | mêmes seuils de départ, réglables ; zstd, LZ4, GDeflate ouverts ; préparation des textures | taille comparable sans codec fermé ; à mesurer | `bench/codecs-blocs` (017), `bench/cmp-cuisson` |

### 3.38.1 Un paquet seul, octet par octet (sortie de `assemble_package`)

Exemple : une texture couleur 4 096², BC7, profil `windows-d3d12`, niveau `final`.

| Plage dans le fichier | Contenu |
|-----------------------|---------|
| 0 à 255 | en-tête de conteneur (§3.30) : `file_count` = 1, `package_count` = 1, sans signature (le paquet seul n'est jamais signé ; la table de livraison l'est) |
| 256 à fin de table | `files` (1), `slots` (2 cases), `packages` (1), `assets` (1), `extents` (14), `closure` (vide), `pipelines` (vide), `strings` |
| bourrage jusqu'à 16 384 | zéros |
| 16 384 | étendue 0 : données riches du paquet (`rkyv` validé : description de la texture, format, taille, nombre de mips, usage, niveau), en ligne, LZ4 |
| suivantes, chacune à un multiple de 16 384 | mips 12 à 7 (64² à 2 048²… selon `cook.texture.inline_max_texels`) en ligne, puis mips 6 à 0 diffusés, un par étendue ; chacun zstd, préparé `bcn_v1` si plus petit |

La livraison recopie ces étendues dans le conteneur (offsets recalculés, `file` = 0) ; leurs empreintes
ne changent pas (elles portent sur les octets sur le disque, avant chiffrement si le conteneur n'est
pas chiffré). Avec chiffrement, l'empreinte est recalculée sur les octets chiffrés et l'étiquette
écrite.

### 3.38.2 Les erreurs de format

| Code | Quand |
|------|-------|
| `asset.format_magic_bad` | le fichier n'est pas un conteneur |
| `asset.format_version_unknown` | version plus récente que le lecteur (F-11) |
| `asset.format_section_out_of_range` | une section dépasse `table_bytes` |
| `asset.format_extent_out_of_range` | une étendue dépasse son fichier, ou son `file` dépasse la liste |
| `asset.format_alignment_bad` | une étendue n'est pas alignée sur `F_ALIGN` |
| `asset.format_probe_overflow` | une identité est hors de sa fenêtre de `max_probe` |
| `asset.format_signature_invalid` | la signature ne vérifie pas (F-9) |
| `asset.format_codec_reserved` | codec réservé (255) |

Chaque refus porte le fichier et le décalage. La lecture valide ces règles une fois, au montage, en
O(table) ; ensuite, toutes les vues lisent sans contrôle de plus.

### 3.38.3 Taille de la table

Par paquet : 64 octets d'entrée, 48 octets de cases (deux cases de 24), 32 octets par asset, 96 octets
par étendue, 4 octets par paquet de sa clôture, 32 par pipeline. Un niveau de 10⁴ paquets à 10 étendues
chacun et une clôture moyenne de 20 : environ 11 Mio de table, lus en une lecture au montage (F-1).
Ces nombres sont publiés par `cook.release.report` pour chaque conteneur.

### 3.38.4 Changer de format

Un champ neuf, une section neuve, une taille de structure changée : **version neuve** du format. Le
lecteur de 017 lit la version courante et refuse les autres ; la cuisson recuit tout (la version entre
dans l'empreinte du cuiseur `assemble_package`) : aucun lecteur de compatibilité n'est gardé pour le
cuit, qui se refait toujours depuis les sources (DEC-295 (1) : deux états).
