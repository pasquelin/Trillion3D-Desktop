# jeu livré — 3.13 à 3.24 : conteneurs livrés, compression, correctifs, mise à jour
Index : [jeu livré](025-jeu-livre-sommaire-et-validation.md)

Le format des conteneurs, de leur table et du manifeste du jeu appartient à 018 (partie 013) ; leur lecture
et leur montage à 017 (partie 010). Cette partie dit **comment le jeu livré les emploie** et **ce qu'elle
demande** à leurs propriétaires (demandes D-3, D-5 à D-8, D-11, D-14 de la partie 026). Elle ne redéfinit
aucun octet de leurs formats.

### 3.13 L'index racine et l'index par partie (Q-7, DEC-343)

DEC-343 retient « un petit index racine et un index par partie ». Les deux existent déjà dans 018 ; il
manque un seul lien entre eux.

| Rôle | Ce qui le tient (018) | Taille | Lu quand |
|------|-----------------------|--------|----------|
| **index racine** | le manifeste du jeu `game.t3dm` (liste des conteneurs, empreinte racine de chacun, taille, rôle, priorité, version de livraison) et le **registre embarqué** du paquet de démarrage (une entrée par asset : `AssetId`, `AssetPackageId`, sorte, étiquettes) | manifeste : environ 100 octets par conteneur (inférence de 022 §4.2) ; registre : 40 octets par asset | au démarrage, en une lecture chacun |
| **lien racine → partie** | **demandé (D-5)** : le rang du conteneur qui l'emporte, écrit dans les 2 octets de bourrage de l'entrée du registre (rien ne grandit) | 0 octet de plus | avec le registre |
| **index de partie** | la table du conteneur `.t3c` (en-tête de 256 octets, sections, recherche bornée par `max_probe`) | environ 11 Mio pour 10⁴ paquets de 10 étendues (018 §3.38.3) | au premier paquet demandé de ce conteneur (§3.14) |

**Pourquoi pas une structure neuve.** La recherche de l'étude (022 §4.3) proposait un hachage parfait
minimal (`ptr_hash`). 018 a déjà une recherche en temps borné dans la table (au plus `max_probe`
comparaisons, §3.31) et une dichotomie dans le registre. Une troisième structure serait un doublon. Si 018
veut comparer, le banc `prep-index-hachage-parfait` de 023 §7 lui revient.

**Index séparé des données.** Dans un conteneur de 018, la table est d'un seul tenant en tête du fichier
et chaque étendue est alignée sur `F_ALIGN` (16 384) : un changement de table ne déplace pas les données
tant que la table tient dans son bourrage. Une partie de correctif est un **fichier neuf** : aucune table
existante n'est jamais réécrite (§3.16). C'est la règle de Valve (« un index compact, au début ou à la
fin ») sans remplissage à 1 Mio (022 §6.3 [S11]).

**Android** (demande **D-14** à 017, §3.15) : les conteneurs sont rangés sans compression dans l'APK et
alignés sur 16 384 octets par notre écrivain de zip ; 017 monte un conteneur « à un décalage de base dans
un fichier » (`MountLocation::PathAt { path, base_offset }`) : le chemin de l'APK est lisible par le jeu
(`ApplicationInfo.sourceDir`), les décalages de la table s'ajoutent à `base_offset`. Conçu sans être
mesuré.

### 3.14 Le montage paresseux et parallèle (EX-15, demande D-3 à 017)

**Au démarrage**, le module `streaming` monte seulement :

1. le manifeste `game.t3dm` (une lecture, signature vérifiée par `io.trust.project_key`) ;
2. le conteneur de rôle `boot` (une lecture de table) ; son paquet de démarrage porte le registre embarqué.

**Ensuite**, à la première demande d'un paquet :

1. le registre donne `AssetPackageId` et le **rang du conteneur** (D-5) ;
2. si ce conteneur n'est pas monté, une tâche de fond le monte : lecture de la table, vérification de la
   signature, enregistrement à sa priorité ; la demande attend ce montage dans la classe de lecture qu'elle
   porte (017) ;
3. plusieurs montages tournent en parallèle, un par ouvrier libre ;
4. un conteneur que rien ne demande n'est jamais lu.

**Coût.** Le démarrage lit deux petites tables ; le reste est proportionnel aux conteneurs **utilisés**.

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| toutes les archives montées une par une, sur le fil de démarrage, deux index complets gardés par archive (§4.2 point 4, `LVR-F11`) | deux tables au démarrage, les autres au premier besoin, en parallèle | montage indépendant du nombre de fichiers des parties non utilisées | `bench/demarrage-premier-lancement` ; essai `boot_mounts_only_used_containers` |
| archive invalide : avertissement, contenu manquant en silence (§4.5) | conteneur invalide : `io.container_signature_invalid` (017), le paquet passe en échec nommé, l'événement part | une panne se lit | essai repris de 017 |

### 3.15 La compression livrée (Q-6, DEC-343)

**Ce qui existe (018 §3.34) et que ce design garde tel quel** : zstd niveau 19 en livraison
(`cook.pack.zstd_level`), 3 en aperçu ; trame de 1 à 4 blocs de 64 Kio ; une étendue n'est gardée
compressée que si elle gagne `cook.pack.min_gain_bytes` et `cook.pack.min_gain_ratio` ; codeur libzstd
épinglé, `nbWorkers` = 1, version dans l'empreinte du cuiseur ; aucune recompression d'une étendue
inchangée (le magasin de la cuisson garde ses octets).

**Ce qui est demandé (D-7)** : la **classe « démarrage »**. La cuisson marque « démarrage » les étendues du
paquet de démarrage et celles des paquets lus avant la première image dans les traces enregistrées
(`RequestTrace`, 018 §3.33) ; ces étendues prennent `cook.pack.boot_codec` (`lz4` par défaut, ou `none`),
jusqu'au plafond `cook.pack.boot_class_max_bytes` (défaut `auto` = 2 % de la taille totale des conteneurs,
valeur de départ à fixer par `bench/demarrage-premier-lancement`). L'auteur peut forcer la classe d'un asset
par sa recette ; il ne règle jamais un niveau par asset.

**Pourquoi.** Le niveau coûte du temps de cuisson, pas de décodage (022 §5.1 [S16, S17]). Le premier
affichage lit peu ; brut ou LZ4 (3 850 Mo/s par cœur [S16]), il sort le décodage zstd du chemin critique.

| L'app de référence fait (spec §4.1 point 5) | Nous faisons | Gain attendu | Banc |
|---------------------------------------------|--------------|--------------|------|
| Oodle Kraken niveau 7 en distribution, 4 ailleurs, blocs de 64 Kio, codec fermé | zstd 19 par étendue, LZ4 ou brut pour la classe « démarrage » ; codec ouvert | fichiers plus petits à décodage égal ; première image plus tôt | `bench/codecs-blocs` (017) ; `bench/demarrage-premier-lancement` |
| compression gardée si elle gagne 1 Kio et 5 % | mêmes seuils de départ (018), réglables | — | — |

### 3.16 La partie de correctif (DEC-344)

**Définition.** Une partie de correctif est un **conteneur de 018**, de drapeau `patch` (D-8), écrit une
fois, jamais modifié. Elle porte :

- **les paquets qui ont changé** entre la livraison N−1 et la livraison N, chacun avec une entrée de paquet
  complète ;
- pour chaque étendue d'un paquet changé : si elle est **neuve**, elle est **écrite dans la partie**
  (`file` = 0, décalage **dans la partie**) ; si une étendue de **même empreinte** existe dans un conteneur de
  base, l'entrée la **renvoie par identité** : drapeau `by_identity`, rang du conteneur de base dans la liste
  `files`, empreinte BLAKE3 de l'étendue, champ `offset` à zéro. **Aucun décalage d'une version ancienne
  n'est écrit ni envoyé** ;
- dans sa liste `files`, les conteneurs de base qu'elle renvoie, chacun nommé par son nom et son
  `content_root` (identité du conteneur, pas une position) ;
- le paquet de démarrage neuf si le registre a changé (un rang de conteneur au moins change dès qu'un
  paquet passe dans la partie).

**Lecture par recouvrement.** La partie est montée avec une priorité plus haute que la base (champ
`priority` du manifeste, D-6 ; `MountSpec::priority` de 017). Pour un paquet présent dans les deux, la
partie répond. Pour une étendue renvoyée par identité, 017 cherche l'empreinte dans la table du conteneur de
base **installé chez le joueur** (index trié des préfixes d'empreinte de ses étendues, bâti au montage, 12
octets par étendue, empreinte entière comparée ensuite) et lit l'étendue à la place que **cette table-là**
donne. La position vient de la base installée, écrite par la cuisson de la livraison de base ; la partie ne
la porte pas.
Aucun fichier n'est recomposé ; aucune donnée n'est copiée ; aucun octet existant n'est réécrit.

**Granularité.** L'unité de changement est l'**étendue** (64 Kio à 256 Kio décodés, 018 §3.32) ; l'unité de
recherche est le **paquet**. Un asset de 100 Kio dont un mip change coûte une étendue et une entrée de
paquet, pas l'asset entier.

**Ce que la partie ne fait jamais** (DEC-344, §2.7 de la partie 026) : aucun manifeste de décalages entre
deux versions d'un même fichier ; aucun morceau de taille variable d'un flux concaténé ; aucun fichier
reconstruit chez le joueur ; aucun assemblage par le serveur.

**Fabrication** (`project.patch.generate`, crate `t3dd_bundle::patch`, chez l'auteur) :

1. lire le manifeste et les tables de la livraison N−1 (gardée dans `<sortie>/releases/<version>/`, 018
   garde les manifestes des `cook.release.keep` dernières livraisons) et ceux de la livraison N (sortie de
   `cook.release.seal`) ;
2. bâtir l'ensemble des empreintes d'étendues des conteneurs de base (`ContentHash` → rang du conteneur), sans aucune position ;
3. pour chaque paquet de N dont la liste d'empreintes diffère de N−1 : écrire son entrée et ses étendues
   comme dit plus haut ;
4. écrire la partie par l'écrivain de table de 018 (`ContainerWriter`, D-8), la signer par la graine de
   livraison (`cook.release.key_seed`, 018 §3.36) ;
5. écrire le manifeste N : il garde les conteneurs de base, ajoute la partie avec la priorité
   `max(priorités) + 1`, son rôle `patch`, la `release_version` N, l'expiration ; le signer ;
6. rendre le rapport : octets écrits dans la partie, octets renvoyés par identité, espace mort ajouté,
   couches de correctif empilées.

**Déterminisme.** Deux fabrications des mêmes entrées donnent les mêmes octets (essai
`patch_is_byte_identical_twice`) : l'ordre des paquets est celui de la table de N, l'ordre des étendues
écrites celui des paquets.

#### 3.16.2 La voie par identité face aux revendications 1 relevées (analyse, pas un avis juridique)

Revendications résumées par la recherche (023 §6, 024 §5, texte de l'office américain lu le 2026-12-18).

| Élément de la revendication 1 | US 11,157,472 (Valve) | Notre voie |
|-------------------------------|------------------------|------------|
| (a) un serveur qui produit | un **serveur** génère le manifeste | l'outil de l'auteur, chez l'auteur ; le serveur héberge des fichiers statiques (§3.18) |
| (b) un manifeste de **décalages d'octets** | le manifeste porte des décalages | la table de la partie ne porte **aucun décalage d'une version ancienne** : une étendue réutilisée est nommée par son empreinte et l'identité de son conteneur ; les seuls décalages écrits sont ceux des étendues neuves **dans la partie neuve** |
| (c) décalages d'une portion de la version 1 contenue dans la version 2, et d'une portion de la version 2 absente de la version 1 | positions des deux portions dans les deux versions d'un **même fichier** | il n'existe pas de « version 2 du fichier » : la partie est un fichier neuf, la base un autre, inchangé ; aucune position de la base n'est calculée ni transmise |
| (d) envoi du manifeste et de la portion neuve à un client qui a la portion ancienne | oui | le client reçoit la partie et le manifeste du jeu ; il trouve lui-même la position d'une étendue dans **sa** table installée, comme pour toute lecture |

| Élément de la revendication 1 | US 11,709,810 (Valve) | Notre voie |
|-------------------------------|------------------------|------------|
| le client reçoit un morceau neuf sans le morceau commun | oui | oui pour les étendues neuves : élément présent |
| le client reçoit des **décalages** | oui | **non** : aucune position reçue pour l'ancien contenu |
| le client **recompose** le fichier de la version 2 avec le morceau neuf, le morceau commun et les décalages | oui | **non** : aucun fichier n'est écrit ni recomposé ; chaque lecture va à l'étendue là où elle est |

**Conclusion de l'analyse** : au moins un élément de chaque revendication 1 manque (b et c pour la
première, les deux derniers pour la seconde). Le conseil (DEC-214) confirme avant toute vente. **Repli
écrit** : le réglage `project.patch.extent_reuse` (`by_identity` par défaut, `off`) ; `off` est la voie V2 de
023 §6.4 (partie neuve complète : chaque paquet changé y est écrit avec **toutes** ses étendues, aucun
renvoi vers la base). Basculer ne demande aucun code de plus : les essais couvrent les deux valeurs.

#### 3.16.1 Un correctif, chiffre par chiffre (exemple de calcul, pas une mesure)

Livraison N−1 : un conteneur de base `world.t3c` de 2 Gio, 10⁴ paquets, environ 10⁵ étendues. Livraison N :
une texture couleur de 4 096² change (mip 0 retouché) et un son neuf est ajouté.

| Élément | Dans la partie de correctif | Renvoyé dans la base |
|---------|-----------------------------|----------------------|
| entrée du paquet de la texture (64 octets) et ses 14 entrées d'étendues (96 octets chacune) | oui | — |
| étendue du mip 0 changé (256 Kio décodés, environ 180 Kio sur le disque après zstd 19, valeur d'exemple) | oui | — |
| 13 autres étendues de la texture | — | oui (renvoi par identité : rang de `world.t3c` et empreinte, aucun décalage) |
| paquet du son neuf, ses étendues | oui | — |
| paquet de démarrage (registre : deux rangs de conteneur changés) | oui (quelques centaines de Kio pour 10⁴ assets) | — |
| manifeste N | fichier à part, quelques Ko | — |

Le joueur télécharge la partie (de l'ordre du Mio) et le manifeste ; la base de 2 Gio ne bouge pas. Une
boutique qui découpe nos fichiers en morceaux de 1 Mio voit un fichier neuf d'environ un Mio et deux petits
fichiers changés. Le banc `bench/delta-livraison` remplace ces valeurs d'exemple par des mesures.

### 3.17 Ce qu'un petit correctif exige de la mise en page

Les règles de Valve, d'Epic et de Riot (022 §6.3 ; 024 §4) sont tenues par construction :

| Règle | Qui la tient |
|-------|--------------|
| cuisson déterministe | 018 (`cook.release.control`, octets identiques, DEC-328, DEC-332) |
| ordre stable des assets | 018 §3.33 (ordre des traces, puis composantes, puis identité) |
| index compact, séparé, relatif | table d'un seul tenant, étendues alignées (018) ; partie neuve plutôt que table réécrite (§3.16) |
| contenu neuf dans une partie neuve | §3.16 : un paquet neuf va dans la partie, jamais dans un conteneur de base |
| compression par asset, jamais à travers des assets | 018 : une trame zstd par étendue |
| aucun remplissage pour une grille de boutique | aucun : la partie additive donne déjà un petit delta (§3.22) |

### 3.18 Le serveur de notre canal : un hébergeur muet

Le canal direct est un **dossier de fichiers statiques** servi par HTTPS (ou HTTP, l'intégrité ne dépend pas
du transport, 017 §3.42). La commande `project.patch.generate` écrit ce dossier ; le serveur ne calcule
rien (voie hors de US 10,360,017, partie 026 §2.7).

```
<racine du canal>/
  channels/<canal>/game.t3dm            manifeste signé courant du canal (petit, jamais mis en cache longtemps)
  containers/<content_root en hex>.t3c  conteneurs de base et parties, nommés par leur empreinte : immuables
  app/<plateforme>/<empreinte>.<ext>    fichiers de l'application (exécutable, fiche, ressources)
  app/<plateforme>/patches/<de>-<vers>.zst   correctifs de l'exécutable (§3.24)
```

- **Nom par empreinte** : un fichier une fois publié ne change jamais ; un cache de réseau peut le garder
  sans limite.
- **Canaux** : `project.patch.channels` (défaut `["stable"]`) ; un joueur suit un canal
  (`update.channel`, défaut `stable`).

### 3.19 Version croissante et expiration (idées du cadre TUF)

Le manifeste porte `release_version` (u64) et `expires_unix_s` (D-6). Le client `update` :

- **refuse** un manifeste dont la version est **plus basse ou égale** à la version active
  (`update.manifest_not_newer`) : aucune attaque par retour en arrière (TUF 1.0.37, 023 §5.2 [S24]) ;
- **refuse** un manifeste **expiré** (`update.manifest_expired`) : aucune attaque par gel ; l'expiration
  par défaut d'un manifeste publié est `project.patch.manifest_lifetime_days` (défaut 365) ;
- **refuse** un manifeste dont la signature ne vérifie pas par `io.trust.project_key`
  (`update.manifest_signature_invalid`) ;
- ne prend aucune dépendance de plus : `ed25519-compact` et `blake3` sont déjà dans l'espace de travail.

Un jeu installé par une boutique ne prend pas le module `update` : la boutique tient la version.

### 3.20 La fusion rare

Les parties s'empilent. Une fusion remplace la base et ses parties par des **conteneurs de base neufs**
(la sortie complète de `cook.release`), qui deviennent la base de la livraison suivante.

| Déclencheur | Réglage | Défaut, et d'où il vient |
|-------------|---------|--------------------------|
| espace mort (octets de base recouverts) au-delà d'une part du total | `project.patch.rebase_dead_fraction` | 0,25 — pari de départ, fixé par `bench/delta-livraison` et `prep-retardataire` |
| couches de correctif empilées | `project.patch.max_layers` | 8 — pari de départ, même banc (chaque couche est une table de plus à monter) |
| version majeure neuve | `project.bundle.version` | toujours |
| demande de l'auteur | `project.patch.generate {mode: rebase}` | — |

**Coût pour le joueur.** Une fusion télécharge la base neuve ; le client garde l'ancienne jusqu'à ce que la
neuve soit installée et vérifiée, puis efface ce qu'aucun manifeste actif ne nomme. Un joueur très en
retard reçoit plusieurs parties, ou la base fusionnée si elle pèse moins (le client compare les octets à
télécharger des deux chemins et prend le plus petit).

#### 3.20.1 Le choix du client : parties ou base fusionnée

Le client `update` connaît la version installée `v` et lit le manifeste du canal. Il calcule :

1. `parties` = somme des tailles des conteneurs de rôle `patch` de version > `v` qu'il n'a pas, plus les
   fichiers de l'application changés ;
2. `base` = taille des conteneurs de base neufs, si le canal a fusionné depuis `v`, plus les fichiers de
   l'application ;
3. il prend le plus petit ; à égalité, la base (moins de couches à monter) ;
4. si l'espace mort local dépasserait `update.dead_space_max_fraction` après installation des parties, il
   prend la base même plus grosse ;
5. il vérifie la place libre avant de commencer (`update.no_space` sinon, avec les octets qui manquent).

### 3.21 La mise à jour sur notre canal (module `update`)

Le module `update` vit dans le jeu, éteint au repos. Ses états :

| État | Ce qui se passe | Sortie |
|------|-----------------|--------|
| `idle` | rien | `update.run` |
| `fetching` | lecture du manifeste du canal par le connecteur HTTPS de 017 (D-2), classe `Background` | octets reçus |
| `verifying` | signature, version, expiration (§3.19) | refus nommé ou `planning` |
| `planning` | liste des conteneurs et des fichiers de l'application absents du cache d'installation ; comparaison « parties » contre « base fusionnée » (§3.20) | plan : octets, fichiers |
| `installing` | chaque conteneur à télécharger est monté comme source téléchargée de 017 (`MountLocation::Url`) et son contenu entier est mis dans le **plan d'installation d'avance** de 017 (§3.41 de 017) ; les fichiers de l'application suivent §3.23 | `update.progress` |
| `ready` | tout est là et vérifié ; le manifeste neuf est écrit **à côté** de l'actif (`game.t3dm.next`) par `t3dd_command::persist` (`crates/t3dd_command/src/persist.rs` : `StorageCalls::write` puis `StorageCalls::rename` sur `NativeFiles`, fichiers temporaires synchronisés, dossiers synchronisés, renommages) | `update.ready` |
| `active` (au lancement suivant) | la façade trouve `game.t3dm.next` valide, l'échange avec `game.t3dm` (renommage durable), garde l'ancien sous `game.t3dm.previous` | `update.applied` |

- **Reprise** : une coupure à toute étape laisse l'ancien état actif ; le cache d'installation de 017 rejoue
  son journal (017 §3.40) ; `update.run` reprend où il en était.
- **Retour** : si le lancement qui suit l'échange échoue avant la première image deux fois de suite
  (compteur écrit dans `<data>/<data_folder>/update/state.json`), le lancement suivant reprend
  `game.t3dm.previous` et le dit (`update.rolled_back`). Réglage `update.rollback_after_failed_boots`
  (défaut 2).
- **Pendant le jeu** : débit plafonné par 017 (`io.download.install_share_in_play`) ; aucune image ne
  l'attend (D15).
- **Quand** : `update.check_policy` (`on_launch` par défaut : une lecture du manifeste au lancement, en
  fond ; `manual` : seulement par `update.run`).
- **Attente des brevets** : le lot `jeu-livre-mise-a-jour` emploie la source téléchargée et le cache
  d'installation de 017, dont le lot `io-telechargement` attend la lecture du conseil (DEC-214, DEC-336).

### 3.22 La livraison aux boutiques (Steam, Epic, Xbox PC, consoles)

Les boutiques calculent leur propre delta, sous leurs propres brevets (024 §6.1 point 7). Nous leur
livrons des **fichiers ordinaires** : le dossier de §3.10 de la partie 027, avec les conteneurs de base et
les parties de correctif côte à côte, et `game.t3dm`.

- **La même mise en page sert les deux canaux.** Une partie de correctif est un fichier **neuf** : pour la
  boutique, le delta d'une livraison est ce fichier, le manifeste et le paquet de démarrage ; aucun fichier
  existant ne change. La boutique n'a rien à découper dans un gros fichier modifié.
- **Aucun remplissage** pour une grille de boutique (022 §6.3).
- **Une fusion** change les fichiers de base : elle se fait rarement, à une version majeure de préférence.
- Le module `update` n'est pas pris (marque du projet par canal : `project.bundle.channel` vaut `direct`,
  `steam`, `epic`, `xbox_pc`, `store`, ou le nom d'une console ; un canal de boutique retire `update` du
  binaire par `project.module.set` au moment de la préparation, si l'auteur l'a pris).

| L'app de référence fait | Nous faisons | Gain attendu | Banc |
|-------------------------|--------------|--------------|------|
| archive de correctif nommée, priorité par le nom, paquets entiers changés ; une boutique lui conseille un remplissage à 1 Mio et un outil externe (022 §6.1 [S11, S12]) | partie neuve à priorité explicite, étendues changées seulement, aucun remplissage | delta de boutique et delta de notre canal de l'ordre des étendues changées | `bench/delta-livraison` : octets du delta d'une boutique simulé (grille fixe de 1 Mio sur nos fichiers) et de notre canal |

### 3.22.1 Le contenu additionnel (DLC)

Un **contenu additionnel** est une **partie signée** de plus : un conteneur de 018 de rôle `addon`
(demande D-17). Il se monte comme une partie de correctif, au-dessus de la base. Un **droit d'achat** de la
boutique l'ouvre.

**Fabriquer** (chez l'auteur, `project.addon.build`) :
1. L'auteur nomme le contenu additionnel (`project.addon.list` : identifiant, paquets, identifiant de la
   boutique par canal).
2. La commande cuit les paquets nommés par `cook.release` (018), dans **un** conteneur `addon`.
3. Elle signe sa table par la clé des tables (Ed25519, 018 §3.36). La clé publique est déjà dans le jeu.
4. Elle l'ajoute au manifeste du canal, avec sa priorité, sa version et l'identifiant de la boutique.
5. Les étendues déjà présentes dans la base ne sont pas recopiées : réemploi par identité (D-8, §3.16).

**Ouvrir chez le joueur** (module `addon`, dans `t3dd_update`, éteint au repos) :
1. Au lancement, et à l'événement d'achat de la boutique, le module lit les **droits** par la source de
   droits du canal (`EntitlementSource`).
2. Un contenu sans droit reste **non monté**. Ses assets sont absents du registre vu par le jeu.
3. Un contenu avec droit est monté **à chaud**, au point de service de 017, sans relancer le jeu
   (demande D-18). L'événement `addon.mounted` le dit au jeu.
4. Un contenu absent du disque se télécharge par le chemin de la plateforme : 017 (canal `direct`),
   boutique (Steam, consoles), §3.22.2 (mobiles).
5. Hors ligne, le dernier droit lu reste valable `addon.offline_grace_days` jours. Il est gardé signé
   dans le dossier des données (partie 030, §3.40).

**Les sources de droits** (trait `EntitlementSource`, une par canal) :

| Canal | Source | Comment |
|-------|--------|---------|
| `direct` | fichier de droit signé | le serveur de l'auteur signe (Ed25519) le couple compte et contenu ; le module vérifie la signature, sans réseau |
| `steam` | Steamworks, interface C plate | `BIsDlcInstalled` (interface des applications de Steam) côté jeu ; `CheckAppOwnership` côté serveur de l'auteur (documentation de Steamworks, https://partner.steamgames.com/doc/api/ISteamApps) ; crate-frontière `t3dd_steam_bridge` |
| `xbox_pc`, consoles | SDK de la plateforme | trait documenté pour les dépôts privés, comme `BundlePlatform` (§3.10 de la partie 027) ; Xbox : licence vérifiée avant de monter (`XStoreIsLicenseValid`), https://devdocs.xbox.com/publishing/xstore-commerce/xstore-dlc |
| `store` Apple, Google | achat intégré de la plateforme | voir l'écart de §13.1 de la partie 031 : leurs interfaces d'achat récentes ne s'appellent pas depuis Rust seul |

**Coût.** Un contenu non acheté ne coûte rien : ni montage, ni table en mémoire. Un contenu monté coûte sa
table, comme toute partie (§3.14).

**État de l'art** (recherche du 2026-12-19) :
- Steam conseille de livrer le contenu avec le jeu et de l'ouvrir par `BIsDlcInstalled`
  (https://partner.steamgames.com/doc/store/application/dlc).
- Xbox exige d'ouvrir un contenu additionnel **sans relancer** le jeu (règle XR-123,
  https://learn.microsoft.com/en-us/gaming/gdk/_content/gc/policies/xr/xr123). Notre montage à chaud la
  tient sur toutes les plateformes.
- **Brevets** : aucun brevet trouvé sur l'ouverture d'un paquet monté par un droit (recherche du
  2026-12-19) ; l'absence n'est pas prouvée. Les procédés de téléchargement restent sous la garde de 017
  (T-NON-71, DEC-214). **Licence** : Steamworks est un SDK fermé, lié seulement dans la sortie du canal
  `steam`, hors de `deny.toml` comme les outils de plateforme.

**Face à l'app de référence** : la spec (`001-…`) ne relève pas son contenu additionnel ; le constat reste
à lire par la spec. **Nous faisons** une partie signée, montée à chaud, sans recopier ce que la base
contient. **Défauts touchés** : D10 (rien de recuit ni de recopié), D13 (aucun montage au chemin de
l'image), D16 (contenu non acheté : coût nul). **Gain attendu** : contenu plus petit
(étendues réemployées) ; ouverture sans relance. **Banc** : `bench/delta-livraison`, cas « contenu
additionnel » (octets du contenu, temps du montage à chaud).

### 3.22.2 Gros contenus sur mobile : Play Asset Delivery (Android) et Background Assets (Apple)

Un jeu mobile dépasse vite la taille permise du paquet de la boutique. Les deux plateformes livrent alors
des **paquets d'assets** à part. Nous les branchons sur le téléchargement de 017, sans second chargeur.

**La règle commune.** Un **paquet d'assets** de plateforme porte un ou plusieurs **conteneurs de 018**,
sans les changer. 017 les monte par `MountLocation::PathAt` (D-14), à l'endroit que la plateforme donne.
Le jeu ne voit aucune différence avec un conteneur du disque.

**Android : Play Asset Delivery** (https://developer.android.com/guide/playcore/asset-delivery) :
- Trois modes : `install-time` (avec le jeu), `fast-follow` (juste après l'installation), `on-demand` (à la
  demande du jeu).
- `project.bundle.android.asset_packs` range chaque conteneur dans un mode. Défaut : le paquet de démarrage
  et le premier niveau en `install-time`, le reste du plan d'installation d'avance (017 §3.41) en
  `fast-follow`, les contenus additionnels en `on-demand`.
- Limites lues le 2026-12-19 : 1 Go pour tous les paquets `install-time`, 512 Mo par paquet `fast-follow`
  ou `on-demand`, 50 paquets (page d'aide de Google Play, https://support.google.com/googleplay/android-developer/answer/9859372).
  La commande refuse un découpage hors limites (`project.bundle.asset_pack_too_large`), avant tout envoi.
- Le module `update` demande les paquets par l'interface native de Play Core (fonctions C
  `AssetPackManager_*`), dans une crate-frontière Android (`t3dd_android_assets_bridge`).

**Apple : Background Assets** :
- Le système télécharge des paquets d'assets avant le premier lancement et en fond. Depuis la génération 26,
  Apple les héberge et les met à jour lui-même (WWDC25, séance 325,
  https://developer.apple.com/videos/play/wwdc2025/325 ; aide d'App Store Connect,
  https://developer.apple.com/help/app-store-connect/manage-asset-packs/overview-of-apple-hosted-asset-packs).
- **Notre voie** : l'interface Objective-C de Background Assets (`BADownloadManager`, paquets hébergés par
  l'auteur), par `objc2-background-assets` 0.3.2 (Zlib OU Apache-2.0 OU MIT, crates.io, lu le
  2026-12-19). L'extension de téléchargement s'écrit en Rust (`define_class!` d'`objc2`).
- **Limite** : l'interface des paquets hébergés par Apple (`AssetPackManager`) n'existe qu'en Swift. Rust
  ne l'appelle pas sans code Swift : écart de §13.1 de la partie 031.
- `project.bundle.ios.asset_packs` range les conteneurs comme sous Android (`essential` avant le premier
  lancement, `prefetch`, `on_demand`).

**Le lien avec 017.** Un conteneur dont la plateforme n'a pas fini le téléchargement est monté en état
`pending_install` (demande D-19). Une lecture qui le vise attend en classe basse, sans bloquer l'image ;
l'asset garde son ticket en attente. À l'arrivée du paquet, 017 le monte et sert les demandes.

**Coût.** Aucun fil de plus : les rappels de la plateforme réveillent la tâche de fond du module `update`.
**Défauts touchés** : D13 et D15 (aucune attente au chemin de l'image), D16 (rien au repos). **Banc** :
`bench/demarrage-premier-lancement`, cas « paquets de plateforme » (temps au premier écran avec les seuls
paquets `install-time` ou `essential` ; conçu sans être mesuré sur téléphone). **Brevets** : la livraison
des paquets est celle de la plateforme ; nous montons des fichiers posés. **Licences** : Play Core native,
conditions de Google, liée seulement dans la sortie Android qui range des paquets ; `objc2-background-assets`
dans la liste blanche.

### 3.22.3 Installation progressive sur console : jouer avant la fin du téléchargement

Les consoles installent un jeu par **morceaux** et le lancent dès le premier morceau :
- Xbox : « Streaming Install », morceaux et caractéristiques, contenu absent géré par le jeu (règle XR-129,
  https://learn.microsoft.com/en-us/gaming/gdk/_content/gc/packaging/overviews/streaming_install-intelligent_delivery).
- PlayStation : PlayGo, morceaux téléchargés en fond après le premier (wiki des développeurs de PS4,
  https://psdevwiki.com/ps4/PlayGo ; aucune règle publique de PS5 lue).

**Notre voie.**
1. **Un morceau = un ou plusieurs conteneurs de 018.** La commande de production écrit la carte des
   morceaux depuis le plan d'installation d'avance du manifeste (017 §3.41) : le paquet de démarrage et le
   premier niveau dans le morceau 0, puis les niveaux dans leur ordre.
2. `project.bundle.console.chunk_order` change cet ordre. `project.bundle.console.first_chunk_max_bytes`
   borne le morceau 0 ; la commande refuse un morceau 0 plus gros (`project.bundle.first_chunk_too_large`).
3. Au lancement, la façade monte les conteneurs présents. Les autres sont en état `pending_install`
   (D-19), comme sur mobile.
4. Le jeu lit l'état d'un niveau par `addon.status` ou `io.status` : `installed`, `pending_install`
   (octets restants, durée estimée par la plateforme). Il montre un écran d'attente **seulement** pour un
   niveau absent.
5. La plateforme peut avancer un morceau à la demande du jeu (Xbox : demande d'installation d'un morceau).
   Le module `update` passe cette demande par la source de plateforme.

**Coût.** Rien de plus au repos. La découpe ne change pas les conteneurs : les correctifs (§3.16) restent
valables.

**Brevets** : le découpage et le téléchargement par morceaux sont ceux de la console, sous ses propres
brevets ; nous ne livrons qu'une carte des morceaux. Une demande de Sony décrit un jeu en nuage remplacé
par la copie locale en cours d'installation : nous ne faisons rien de tel. **Licence** : SDK des consoles,
dépôts privés seulement (§3.10 de la partie 027).

**Face à l'app de référence** : la spec (`001-…`) ne relève pas son installation progressive ; le constat
reste à lire par la spec. **Nous faisons** la carte des morceaux tirée du plan d'installation, vérifiée
par la commande. **Défauts touchés** : D13 et D15 (une lecture d'un morceau absent n'arrête jamais
l'image). **Gain attendu** :
temps du téléchargement au premier écran jouable égal à celui du morceau 0. **Banc** :
`bench/demarrage-premier-lancement`, cas « installation progressive » (simulé hors console : conteneurs
retenus puis livrés ; conçu sans être mesuré sur console).

### 3.23 Les fichiers de l'application sur notre canal

Le manifeste porte la liste `app_files` (demande D-6, champ ajouté au manifeste de 018) : pour chaque
fichier de l'application de la plateforme, chemin relatif, taille, empreinte BLAKE3, sorte (`executable`,
`resource`), et la liste des correctifs offerts (`from` empreinte → fichier `.zst`).

Ordre d'application, dans l'état `installing` :

1. télécharger chaque fichier dont l'empreinte a changé : le correctif s'il existe pour l'empreinte
   installée, sinon le fichier entier ;
2. reconstruire dans un **dossier neuf** à côté de l'application (`<Nom>.app.next/` ou `<nom>.next/`) ;
   vérifier l'empreinte de chaque fichier obtenu contre `app_files` ; une erreur jette le dossier neuf ;
3. à `ready`, l'échange se fait par renommages : l'application courante devient `.previous`, la neuve
   prend sa place ; sous Windows, l'exécutable en cours se renomme (le système le permet), jamais il ne
   s'écrase ;
4. la signature du système reste valable : le fichier obtenu a **les mêmes octets** que le fichier signé et
   notarisé de la livraison N (son empreinte le prouve) ; aucun fichier n'est signé chez le joueur.

### 3.24 Le correctif de l'exécutable (DEC-344)

- **Fabrication** (chez l'auteur, `project.patch.generate`) : pour chaque exécutable, et pour chacune des
  `project.patch.exe_from_versions` dernières livraisons (défaut 3), un correctif `zstd` qui prend
  l'ancien fichier comme **préfixe de référence** (le mécanisme de `zstd --patch-from`), niveau
  `project.patch.exe_level` (défaut 19 ; l'étude mesure 7,57 % de la taille au niveau 21, 022 §6.2 [S15]),
  fenêtre `window_log` = log2 de la taille de l'exécutable arrondie au-dessus ; par `compress_with_prefix`
  de `t3dd_zstd_c_bridge` sous l'option `encode` (D-11, accordée par 017).
- **Application** (chez le joueur, `update`) : `decompress_with_prefix` (D-11), en flux, mémoire bornée par
  la fenêtre (§3.12 de la partie 027) ; résultat vérifié par BLAKE3.
- **Repli** : un correctif absent ou une empreinte fausse → le fichier entier.
- **Aucune portion, aucun seuil** : un seul flux sur le fichier entier (hors de US 12,003,580).
- **Gain attendu** : la taille d'un correctif d'exécutable est publiée par `bench/delta-livraison` ; seuil
  visé : ≤ 15 % de l'exécutable entre deux versions correctives d'un même jeu d'essai (pari, à mesurer).
