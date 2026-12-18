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
- **Un paquet généré** (cellule d'un monde, découpage) : `AssetPackageId` = 128 bits lus en petit-boutiste dans les 16 premiers octets de `ContentHasher` sur (`"t3dd.generated.v1"`, puis l'identité du paquet parent en 16 octets petit-boutistes, puis la longueur de la clé du générateur en `u32` petit-boutiste et la clé) ; un résultat nul est refusé (`cook.generated_id_zero`) ; le
  générateur est une action comme une autre, dont la sortie est la liste des paquets générés.
- **La sortie de l'action `assemble_package`** est un fichier du magasin : un **paquet seul**, au format
  d'un conteneur à un paquet (§3.30), dont les étendues sont déjà compressées. Livrer, c'est concaténer
  des étendues et écrire une table : la livraison ne recompresse rien (§3.34).

### 3.30 Le conteneur : en-tête (F-1, F-9, F-11, F-13)

Un fichier `<nom>.t3c`. L'en-tête fait **512 octets** ; la table suit à `table_offset` = 512, d'un seul
tenant, et se lit en une lecture de `table_bytes` octets (F-1). Chaque champ est à un décalage multiple
de sa taille (aucun accès non aligné) ; une identité de 128 bits s'écrit en deux `u64` (poids faible
d'abord), alignés sur 8, pour que les structures qui la portent n'exigent pas un alignement de 16.

| Décalage | Taille | Champ | Contenu |
|---------:|-------:|-------|---------|
| 0 | 8 | `magic` | `T3DDCTNR` |
| 8 | 2 | `format_version` | version du format ; inconnue = refus `asset.format_version_unknown` (F-11) |
| 10 | 2 | `flags` | bit 0 `encrypted`, 1 `signed`, 2 `on_demand` (F-13), 3 `dev_table`, 4 `boot`, 5 `patch` (DEC-360) ; autres bits à zéro |
| 12 | 4 | `alignment` | `F_ALIGN` = 16 384 (F-10) |
| 16 | 8 | `table_offset` | 512 |
| 24 | 8 | `on_demand_total_bytes` | taille totale de la source téléchargée (F-13), 0 sinon |
| 32 | 4 | `table_bytes` | taille de la table |
| 36 | 4 | `package_count` | paquets |
| 40 | 4 | `extent_count` | étendues |
| 44 | 4 | `asset_count` | assets |
| 48 | 2 | `file_count` | fichiers de la liste (1 dans un conteneur livré) |
| 50 | 2 | `dict_count` | dictionnaires zstd (F-7) |
| 52 | 2 | `key_id` | clé de chiffrement, 0 = aucune (F-8) |
| 54 | 1 | `slot_capacity_log2` | capacité de la table de recherche (§3.31) |
| 55 | 1 | `max_probe` | borne du sondage (§3.31) |
| 56 | 16 | `platform` | 128 premiers bits de l'empreinte du profil de plateforme |
| 72 | 4 | `on_demand_url_offset` | décalage de l'adresse de la source dans la section `strings` (F-13) |
| 76 | 4 | `on_demand_url_len` | longueur de cette adresse |
| 80 | 1 | `seal_algorithm` | 0 aucun, 1 AES-256-GCM, 2 ChaCha20-Poly1305 (F-8) |
| 81 | 7 | réservé | zéros |
| 88 | 128 | `sections` | 16 couples (`offset: u32`, `bytes: u32`), décalages relatifs au début de la table ; rangs ci-dessous |
| 216 | 32 | `content_root` | `ContentHash` de toute la table, qui contient l'empreinte de chaque étendue (F-9) |
| 248 | 8 | réservé | zéros |
| 256 | 64 | `signature` | Ed25519 des octets **0 à 255** de l'en-tête (tout l'en-tête utile : champs, table des sections, `content_root`) ; zéros si non signé (F-9) |
| 320 | 192 | réservé | zéros |

**Sections de la table** (rang dans `sections`), chacune alignée sur 16 octets :

| Rang | Section | Élément | Rôle |
|-----:|---------|---------|------|
| 0 | `files` | `ContainerFileEntry` (16 octets : `name_offset` u32 à 0, `name_len` u32 à 4, `file_bytes` u64 à 8) ; nom choisi pour ne pas doubler `FileEntry` de `t3dd_settings` | F-3 précisée : la liste des fichiers ; le fichier 0 est le conteneur lui-même |
| 1 | `slots` | `Slot` (24 octets : `id_lo` u64 à 0, `id_hi` u64 à 8, `package` u32 à 16 — `u32::MAX` = case vide —, réservé u32 à 20) | recherche en temps constant (§3.31) |
| 2 | `packages` | `PackageEntry` (64 octets) | §3.32 |
| 3 | `assets` | `CookedAssetEntry` (32 octets : `id_lo` u64 à 0, `id_hi` u64 à 8, `kind` u32 à 16, `first_payload` u32 à 20, `payload_count` u32 à 24, `flags` u32 à 28) | charges par asset (F-5) |
| 4 | `extents` | `ExtentEntry` (96 octets) | §3.32 |
| 5 | `closure` | `u32` (rangs de paquets) | F-4 |
| 6 | `pipelines` | `PipelineRef` (32 octets : empreinte de la recette et des valeurs de ses axes, `013-shaders-et-pipelines`) | F-14 |
| 7 | `dicts` | `u32` (rang de l'étendue qui porte le dictionnaire) | F-7 |
| 8 | `strings` | octets UTF-8 | noms de fichiers, adresse de la source, noms de mise au point (jamais lus au chemin chaud) |
| 9 | `vt_pages` | réservée aux textures virtuelles (P10) ; vide en P4 (`offset` = `bytes` = 0) | partie 014, §3.43.1 |
| 10 | `bases` | `PatchBase` (48 octets : `name_offset` u32 à 0, `name_len` u32 à 4, `content_root` 32 octets à 8, réservé 8 à 40) ; une entrée par fichier 1 à n d'un conteneur de correctif, dans l'ordre de `files` ; vide sinon | §3.36.1 |
| 11 à 15 | réservées | `offset` = `bytes` = 0 | une section neuve d'une version future |


### 3.31 La recherche d'un paquet en temps constant (F-2)

Table à adressage ouvert : capacité `2^slot_capacity_log2` ≥ 2 × `package_count` ; sondage linéaire.
**Case de départ par mélange des 128 bits** : les identités ne sont pas toutes aléatoires (celle d'un
document du moteur est sa `DocumentKey` = `StableId::from_parts(session, rang)`, `crates/t3dd_base/src/id.rs`,
dont les bits de poids faible se suivent d'un objet au suivant) ; la case de départ est donc
`((id_lo ^ id_hi.rotate_left(32)).wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> (64 − slot_capacity_log2)`
(hachage multiplicatif de Fibonacci, D. Knuth, *The Art of Computer Programming*, vol. 3, §6.4 : le
multiplicateur est ⌊2⁶⁴/φ⌋ ; les bits hauts du produit dépendent de tous les bits de l'entrée), puis
sondage linéaire. À l'écriture, si un sondage dépasse `cook.pack.max_probe` (défaut 16), la capacité
double ; `max_probe` écrit dans l'en-tête borne la recherche : **au plus `max_probe` comparaisons de 16
octets**, quel que soit le nombre de paquets. **Une case vide** porte `package` = `u32::MAX` (aucune
identité n'est réservée comme marque de vide). Essais `lookup_probes_at_most_max_probe` et
`sequential_document_keys_spread` (10⁵ `DocumentKey` d'une même session : sondage moyen ≤ 2).

### 3.32 Le paquet et ses étendues (F-3, F-5, F-6, F-10, F-14, F-15, EX-25)

**`PackageEntry`** (64 octets) :

| Décalage | Taille | Champ |
|---------:|-------:|-------|
| 0 | 8 + 8 | `id_lo`, `id_hi` (`AssetPackageId`) |
| 16 | 4 | `kind` (rang dans la table des sortes gelée) |
| 20 | 4 | `flags` : bit 0 `generator`, 1 `generated`, 2 `has_optional`, 3 `scc_root` |
| 24 | 4 | `first_asset` |
| 28 | 4 | `asset_count` |
| 32 | 4 | `header_extent` (l'étendue en ligne des données riches du paquet) |
| 36 | 4 | `first_extent` |
| 40 | 4 | `extent_count` |
| 44 | 4 | `closure_start` |
| 48 | 4 | `closure_count` |
| 52 | 4 | `scc` (numéro de composante fortement connexe) |
| 56 | 4 | `pipelines_start` |
| 60 | 4 | `pipelines_count` |

**`ExtentEntry`** (96 octets ; les noms de F-3 de 017 entre parenthèses) :

| Décalage | Taille | Champ | Contenu |
|---------:|-------:|-------|---------|
| 0 | 8 | `offset` | décalage dans son fichier, multiple de `F_ALIGN` (F-10) |
| 8 | 4 | `disk_len` | octets sur le disque (taille sur disque) |
| 12 | 4 | `decoded_len` | octets décodés (taille décodée) ; une étendue zstd ≤ 262 144 (F-6) |
| 16 | 4 | `mem_bytes` | octets en mémoire une fois installée (F-5 : budget avant lecture) |
| 20 | 4 | `asset` | rang de l'asset propriétaire |
| 24 | 2 | `file` | rang dans la liste des fichiers (F-3 précisée) ; 0 dans un conteneur livré, **sauf dans un conteneur de correctif** (drapeau `patch`, DEC-360) : là, une étendue `by_identity` porte le rang de sa base (§3.36.1) |
| 26 | 2 | `level` | niveau de la charge : mip, niveau de détail, rang du morceau de son, page de géométrie dense |
| 28 | 2 | `dict` | rang du dictionnaire (codec 3) |
| 30 | 2 | `blocks` | nombre de blocs logiques de 64 Kio (F-3, F-6) ; pour une étendue en tuiles : nombre de tuiles, 1 à 4 |
| 32 | 1 | `codec` | 0 aucun, 1 LZ4, 2 zstd, 3 zstd avec dictionnaire, 4 GDeflate, 255 réservé neuronal (valeur sur le disque de `t3dd_io::BlockCodec` ; 255 refusé à la lecture, DEC-332) |
| 33 | 1 | `conditioning` | valeur sur le disque de `t3dd_io::Conditioning` (§3.37.1) |
| 34 | 1 | `payload_class` | 0 en ligne, 1 diffusée, 2 optionnelle (EX-25) |
| 35 | 1 | `memory_kind` | 0 processeur, 1 carte, 2 les deux (F-5) |
| 36 | 1 | `frame_blocks` | trame zstd : 1 à 4 blocs logiques (DEC-329) |
| 37 | 1 | `flags` | bit 0 `calibration_probe` (F-17), 1 `dense_group` (F-15), 2 `tiled` (§3.43.1 de la partie 014), 3 `by_identity` (conteneur de correctif, §3.36.1), 4 `boot_class` (§3.34) |
| 38 | 2 | réservé | zéros |
| 40 | 32 | `digest` | BLAKE3 des octets sur le disque, après chiffrement s'il y en a (F-3, F-9) |
| 72 | 16 | `seal_tag` | étiquette d'authentification (F-8) ; zéros sans chiffrement |
| 88 | 4 | `first_tile` | `u32`, comme 017 : pour une étendue `tiled`, rang de sa première tuile dans le mip (tuiles par lignes) ; 0 sinon |
| 92 | 4 | réservé | zéros |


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
  (défaut 16 384 = `F_ALIGN` : chaque étendue commence sur une frontière de 16 Kio, donc un gain plus
  petit qu'un bloc d'alignement ne raccourcit souvent ni le fichier ni la lecture, et coûte un décodage)
  **et** `cook.pack.min_gain_ratio` (défaut 0 : désactivé ; `reasoning:` la règle d'un bloc d'alignement suffit, car
  pour la plus grande étendue permise, 262 144 octets décodés (F-6), un bloc de 16 384 octets gagné vaut
  déjà 16 384 ÷ 262 144 = 6,25 % ; une part en plus ne garderait rien de plus) ; sinon `aucun` (bornes affinées par
  `bench/codecs-blocs` de 017).
- **Trame zstd** : 1 à 4 blocs logiques de 64 Kio (DEC-329) ; `cook.pack.zstd_frame_blocks` par sorte,
  fixé par le banc de 017.
- **Codeur** : libzstd par `t3dd_zstd_c_bridge` (demande de `compress_to` à 017, partie 009 §2.8),
  version épinglée, `nbWorkers` = 1 : mêmes octets partout pour une même version (`007-…` §3.2) ; la
  version entre dans l'empreinte du cuiseur.
- **Classe « démarrage »** (demande D-7 de 023, accordée ; DEC-343) : les étendues du paquet de
  démarrage et des paquets lus avant la première image dans les traces enregistrées prennent le codec
  `cook.pack.boot_codec` (défaut `lz4`, choix `none` ; `reasoning:` le décodage LZ4 est le plus rapide
  des codecs admis, au premier écran le temps compte plus que les octets), sous le plafond
  `cook.pack.boot_class_max_bytes` (défaut 64 Mio, à mesurer par `bench/chargement-niveau` de 017) ;
  au-delà, les plus tardives dans les traces gardent leur codec ordinaire. L'auteur force la classe d'un
  asset par sa recette (`pack_class = "boot"`), jamais un niveau de compression. Drapeau `boot_class` de
  l'étendue (§3.32).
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
- **Signature** : Ed25519 (`ed25519-compact`) sur les octets 0 à 255 de l'en-tête, qui portent la table des sections et `content_root`, l'empreinte de toute la table (§3.30) ; profil
  de développement : clé de la machine (`machine_key`, la même que celle des shaders,
  `013-…/004-…` §3.11) ; livraison : graine de `cook.release.key_seed`, jamais la clé de développement
  (`dev.shipped_build.check` existe déjà). La clé publique du projet est écrite dans les réglages du
  projet (`io.trust.project_key`, lu par 017).

#### 3.36.1 Le conteneur de correctif (DEC-360, demande D-8 de 023)

DEC-360 : « correctif à plusieurs fichiers : permis pour les seuls conteneurs de correctif ; 017 et 018
écrivent l'exception à `file` = 0 ». Le texte de ce design la tient ainsi :

- Un conteneur livré porte `file_count` = 1 **sauf** s'il a le drapeau `patch` (bit 5 de `flags`).
- Dans un conteneur `patch`, le fichier 0 est lui-même ; les fichiers 1 à n sont des **conteneurs de
  base**, nommés dans `files` et décrits dans la section `bases` (nom et `content_root` attendus).
- Une étendue **réutilisée** de la base porte le drapeau `by_identity`, `file` = rang de sa base,
  `offset` = 0 et le `digest` de l'étendue dans la base ; 017 la trouve par son empreinte dans la table
  de la base installée (son index trié des préfixes d'empreinte, bâti au montage), après avoir vérifié
  le `content_root` de la base. Une étendue neuve porte `file` = 0 comme partout.
- Aucun décalage d'une version ancienne n'est écrit ; aucun fichier n'est recomposé (DEC-344).
- **L'écrivain** : `ContainerWriter` (option `write` de `t3dd_asset`) est public, et `t3dd_bundle`
  (023) l'appelle au scellé par `ContainerWriter::new_patch(bases: &[PatchBaseSpec])` et
  `add_reused_extent(base, digest)` ; aucune seconde écriture de la table.
- Essai `patch_container_reuses_by_identity` (lot `registre-cuisson-format`).

### 3.37 Paquet de démarrage, manifeste, registre embarqué, étendues témoin (EX-7, F-17)

**Le manifeste du jeu** (`game.t3dm`, conteneur sans paquet, table propre) : la liste des conteneurs
(nom, empreinte racine, taille, `on_demand`, ordre d'installation conseillé : le premier niveau, puis
l'ordre des niveaux du projet), le conteneur et le paquet de démarrage, les cultures cuites, la clé
publique attendue. **Demande D-6 de 023, accordée** : le manifeste porte aussi `release_version` (`u64`,
croissant d'une livraison à l'autre ; `cook.release` refuse une valeur qui ne croît pas, code
`cook.release_version_not_increasing`), `expires_unix_s` (`u64`, 0 = jamais), et, par conteneur,
`priority` (`i16`, explicite, écrit par `cook.release.priorities`) et `role` (`base`, `patch`, `boot`) ;
une section `app_files` (chemin relatif, taille, empreinte BLAKE3, sorte `executable` ou `resource`,
correctifs offerts : empreinte de départ → nom du fichier `.zst`) est **écrite par `t3dd_bundle`** au
scellé, par l'écrivain public du manifeste (`ManifestWriter`, option `write` de `t3dd_asset`) : la
cuisson la laisse vide, l'assemblage du jeu la remplit, une seule écriture du format.

**Le paquet de démarrage** (drapeau `boot`) porte :

1. **le registre embarqué** (EX-7) : une étendue en ligne, disposition fixe : en-tête (comptes),
   entrées triées par `AssetId` (`AssetId` 16, `AssetPackageId` 16, sorte 4, rang des étiquettes 4,
   compte 2, **rang du conteneur** 2 : son rang dans la liste du manifeste, demande D-5 de 023, accordée), réserve d'étiquettes (clé 8 = `name_head`, valeur 8 ou rang dans une réserve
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
| `determinism(step) -> CookDeterminism` | `identical` ou `tolerant` (§3.25 de la partie 012) |
| `domains()` | domaines du profil requis : `render`, `audio`, `animation`, `physics` ; un profil sans le domaine n'appelle pas la sorte, sauf les domaines que rend `keep_on_platform_without() -> DomainSet` (le mouvement racine d'une animation sur un serveur, EX-24, CL-25) |
| `levels()` | niveaux de qualité qu'elle connaît |
| `memory(step, inputs: &InputSizes) -> u64` | mémoire prévue d'une action (réserve des travailleurs) |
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
| bloc gardé compressé s'il gagne 1 Kio et 5 % ; un seul groupe ; Oodle (flux 1 point 9) | gardé compressé s'il gagne au moins un bloc d'alignement de 16 Kio (16 384 octets, F-10), règle à nous, réglable ; zstd, LZ4, GDeflate ouverts ; préparation des textures | taille comparable sans codec fermé ; à mesurer | `bench/codecs-blocs` (017), `bench/cmp-cuisson` |

### 3.38.1 Un paquet seul, octet par octet (sortie de `assemble_package`)

Exemple : une texture couleur 4 096², BC7, profil `windows-d3d12`, niveau `final`.

| Plage dans le fichier | Contenu |
|-----------------------|---------|
| 0 à 511 | en-tête de conteneur (§3.30) : `file_count` = 1, `package_count` = 1, sans signature (le paquet seul n'est jamais signé ; la table de livraison l'est) |
| 512 à fin de table | `files` (1), `slots` (2 cases), `packages` (1), `assets` (1), `extents` (88), `closure` (vide), `pipelines` (vide), `strings` ; `vt_pages` vide |
| bourrage jusqu'à 16 384 | zéros |
| 16 384 | étendue 0 : données riches du paquet (`rkyv` validé : description de la texture, format, taille, nombre de mips, usage, niveau), en ligne, LZ4 |
| suivantes, chacune à un multiple de 16 384 | étendue 1 : la **queue de mips** (mips 5 à 12 : 128² et moins, plus petits qu'une tuile de 256² ; voir partie 014 §3.43.1), **en ligne** ; puis les mips diffusés **4 à 0** (256² à 4 096²), rangés tuile après tuile, **au plus 4 tuiles par étendue** (≤ 256 Kio décodés, F-6) : mip 4 = 1 tuile, 1 étendue ; mip 3 = 4 tuiles, 1 étendue ; mip 2 = 16 tuiles, 4 étendues ; mip 1 = 64 tuiles, 16 étendues ; mip 0 = 256 tuiles, 64 étendues ; soit 86 étendues diffusées, chacune une trame zstd, préparée `bcn_v1` si plus petite |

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
chacun et une clôture moyenne de 20 : environ 12 Mio de table, lus en une lecture au montage (F-1).
Ces nombres sont publiés par `cook.release.report` pour chaque conteneur.

### 3.38.4 Changer de format

Un champ neuf, une section neuve, une taille de structure changée : **version neuve** du format. Le
lecteur de 017 lit la version courante et refuse les autres ; la cuisson recuit tout (la version entre
dans l'empreinte du cuiseur `assemble_package`) : aucun lecteur de compatibilité n'est gardé pour le
cuit, qui se refait toujours depuis les sources (DEC-295 (1) : deux états).
