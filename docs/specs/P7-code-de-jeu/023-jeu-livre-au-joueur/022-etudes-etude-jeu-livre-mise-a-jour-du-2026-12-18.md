# Étude du jeu livré — mise à jour du 2026-12-18, partie 1/2 : démarrage, archives, compression, correctifs

Index : [001 spec de référence](001-etude-reference.md), section 14 · suite : [023 signature, plantage, réglages, brevets, questions](023-etudes-etude-jeu-livre-mise-a-jour-du-2026-12-18-signature-plantage-brevets.md).

Date : 2026-12-18. Agent : recherche (DEC-140, DEC-313, DEC-323). Chantier : P7 (jeu livré). Dépend de P4 (chargement : spec 017 ; préparation des assets : spec 018).

Marques : **source** (page lue pendant cette étude, avec sa date), **inférence** (mon calcul ou mon raisonnement), **non vérifié** (cherché, non lu ou non trouvé). Aucun chiffre n'est une mesure de notre moteur. Toutes les requêtes ont porté sur le sujet technique seul.

« L'app de référence » désigne Unreal, le concurrent à battre (DEC-069, DEC-323). Ses noms ne sont pas repris (DEC-071).

Les sources sont numérotées [S1] à [S29] ; la liste complète est à la fin du fichier 023.

## 1. Ce que le mainteneur a décidé, et ce que l'étude tranche

| Décision | Effet sur ce sujet |
|---|---|
| DEC-300 | Build de développement par défaut ; signature sans clé lisible ; commandes du joueur par liste ; sauvegarde jamais détruite ; notarisation dans la production ; un seul format d'archive ; symboles par version ; fichier de configuration non classé publié avec avertissement. |
| DEC-144 | La console est absente du jeu livré par défaut. |
| DEC-203 | Jeu livré statique ; mods en WebAssembly seulement. |
| DEC-332 | Jamais de technique brevetée : on s'en inspire pour faire mieux par une autre voie. |
| DEC-336, DEC-338 | Chargement : zstd en C si le banc le gagne ; téléchargement et étage froid attendent la lecture des brevets ; pas de mappage mémoire. |
| DEC-313, DEC-323 | État de l'art vérifié sur internet ; Unreal à battre ; aucun doublon. |

**Question que l'étude tranche.** Pour Q-6, Q-7, Q-8, Q-10, Q-11 et Q-12 de la section 14 de `001-etude-reference.md` : quelle option a les meilleures preuves publiées ?

**Ce que l'étude ne refait pas (renvois).**

| Sujet | Où il est traité |
|---|---|
| Format des étendues et des blocs, zstd, GDeflate, signature des tables, téléchargement par plages, cache d'installation | `P4-…/017-…/010-…` (§3.7, §3.13, §3.14) et `013-contenu-telecharge.md` |
| Lecture disque et décompression, état de l'art | `P4-…/017-…/005-…`, `006-…` |
| Cuisson déterministe, hermétique, incrémentale ; découpage par contenu (FastCDC) | `P4-…/018-…/003-…`, `007-…` |
| Cache de pipelines et de shaders au premier lancement | spec `shaders-et-pipelines` |
| Export web | `002-…` à `004-…` et `015-…` à `021-…` de ce dossier |
| Usages hors jeu, PNJ, modèles IA | `012-…` à `014-…`, `008-…` à `011-…`, `005-…` à `007-…` de ce dossier |

## 2. Réponses prouvées, d'un coup d'œil

| Q | Recommandation | Preuve principale | Détail |
|---|---|---|---|
| Q-6 niveau de compression | zstd **niveau 19** en production, niveau bas en test ; la vitesse de décodage ne dépend presque pas du niveau ; les assets du premier affichage vont en LZ4 ou bruts | zstd : « la vitesse de décompression reste à peu près la même à tous les réglages » [S16] ; Riot livre en niveau 19 [S14] | §5 |
| Q-7 index | **Un petit index racine** (lu en une fois) **et un index par partie**, chargé à la demande ; index séparé des données | Valve : un index éparpillé à décalages absolus force à télécharger plus de la moitié d'un fichier [S11] ; PtrHash : 3 bits par clé [S18] | §4 |
| Q-8 test sans signature | Un profil « test de distribution » : **même binaire**, signature locale, contrôles de Apple sans envoi ; envoi et agrafage seulement en production | `syspolicy_check` refait en local les contrôles du service de notarisation [S3] ; 75 envois par jour au plus, 5 à 15 minutes [S1] | 023 §2 |
| Q-10 envoi du rapport | Rapport local toujours ; **envoi seulement après accord du joueur, par plantage ou « toujours »** ; adresse vide par défaut | Mozilla demande à chaque plantage, sauf choix « toujours » [S22] ; un minidump peut contenir des secrets [S22] ; RGPD : le silence n'est pas un accord [S22] | 023 §4 |
| Q-11 profil Mac | **Direct par défaut** : Developer ID, runtime durci, notarisé, sans bac à sable ; profil « magasin » nommé à part | Le bac à sable n'est exigé que par le magasin d'Apple [S5] ; Steam ne lance pas une application sous bac à sable [S8] | 023 §2 |
| Q-12 réglages du joueur | **Liste blanche** : seuls les réglages déclarés modifiables sont lus | Des joueurs changent des réglages de rendu dans un fichier texte d'un jeu livré ; les forums d'Epic le disent [S23] | 023 §5 |

## 3. Le démarrage jusqu'à la première image

### 3.1 Ce qui coûte avant la première image

- **Chargement du binaire.** Apple mesure le lancement jusqu'à la première image dessinée. Chaque bibliothèque dynamique de plus allonge le lancement. Apple conseille peu de bibliothèques, aucun travail lourd dans les initialiseurs statiques, et le travail coûteux reporté après le premier affichage [S10, doc Apple, lue le 2026-12-18].
- **Édition de liens.** Apple dit que le chargement dynamique déplace un coût du build vers le lancement, et que le nombre de bibliothèques est le levier que le développeur contrôle [S10, WWDC22].
- **Contrôles du système au premier lancement.** Un jeu téléchargé passe par Gatekeeper : signature, ticket de notarisation, hachage du code. Le système lit les fichiers du paquet pour vérifier. Pour un gros paquet, la première ouverture peut durer de longues secondes à plusieurs minutes [S9, trois sources de 2025 et 2026, dont deux de communauté].
- **Chiffres publiés.** Une application de 1 Go avec 113 bibliothèques : 10,4 secondes entre le deuxième clic et la demande d'accord, sous macOS 26, en machine virtuelle sur un Mac mini M4 Pro [S9, Eclectic Light, 2025-09-28]. Sous macOS 26, la recherche de logiciels malveillants au premier lancement d'une application notariée est sautée [S9, même source]. Le coût vient surtout des signatures des bibliothèques.
- **Ce qu'Apple dit de la notarisation d'un gros contenu.** Éviter les fichiers de données énormes, surtout ceux qui changent souvent. Mettre les données non exécutables à côté du paquet notarisé, dans la même image disque [S1, doc Apple].

### 3.2 Comment battre Unreal sur le démarrage

D'après `001-etude-reference.md` (§4.2, §10) : l'app de référence monte les archives une par une au démarrage, garde deux index complets par archive, lit des couches de fichiers de configuration, ne publie aucun temps de démarrage en Shipping, et assemble l'application Mac avec trois lancements d'`xcodebuild`.

| Levier | Ce que nous faisons | Preuve ou inférence |
|---|---|---|
| Un exécutable, aucune bibliothèque dynamique à nous | Rust lie statiquement ; la seule exception admise est une bibliothèque de plateforme (Steam, DirectStorage) | [S10] pour le coût ; **inférence** : le moteur n'ajoute aucun dylib |
| Aucun initialiseur statique lourd | Un test refuse tout travail d'E/S avant `main` | [S10, WWDC22 : « pas d'E/S ni de réseau dans un initialiseur statique »] |
| Montage en O(parties utilisées) | Index racine + index par partie (§4) | **inférence** ; cf. EX-15 de 001 |
| Premier affichage avant le reste | Fenêtre et premier écran d'abord ; le reste du chargement derrière | [S10] « ne faire que le travail utile au premier affichage » |
| Temps de démarrage mesuré et publié | Repères de phase dans le journal et dans un fichier local de rapport, présents aussi en livraison | [S10] : Apple publie le temps jusqu'à la première image comme mesure de référence ; l'app de référence ne l'expose pas en Shipping (001 §4.2 point 8) |
| Données lourdes hors du paquet signé (Mac, profil direct) | L'application ne contient que l'exécutable et des ressources légères ; les parties de données vivent dans le dossier du jeu ou dans le dossier de données de l'utilisateur | **inférence** à partir de [S1] et [S9] : le coût de vérification croît avec la taille du paquet |
| Cache de pipelines livré avec le jeu | Voir `shaders-et-pipelines` ; Valve livre déjà des caches de pipelines précalculés avec les jeux Steam, par une bibliothèque sous licence MIT [S27] | **source** : sert de preuve que la pratique existe ; la décision reste à l'autre spec |

**Limite des données hors du paquet.** Le profil « magasin » garde les données dans le paquet par prudence (**inférence**, **non vérifié** : le magasin d'Apple livre une application seule et le bac à sable limite l'accès aux dossiers ; aucune règle précise lue). **Non vérifié** : le temps réel de vérification d'un paquet de 20 Go sur le Mac de mesure.

**Un point que 001 ne voit pas.** Le délai de vérification se paie une fois par version, sur la machine du joueur, et le joueur ne le voit pas dans nos mesures de développement : une application signée en local, sans mise en quarantaine, ne passe pas par ce chemin (source : issue de communauté [S9], « inférence » pour la généralisation). Le banc `prep-demarrage-premier-lancement` (023 §7) mesure donc l'application **téléchargée**, sur une machine neuve ou un instantané de machine virtuelle [S3, procédure d'Apple].

## 4. Archives et index (Q-7)

### 4.1 Ce que les autres font

| Qui | Index | Ce que la source dit |
|---|---|---|
| Valve (Steam) | Conseil aux studios : un seul index, au début ou à la fin du fichier, à décalages **relatifs** ; garder des fichiers de pack d'environ 1 à 2 Go ; ajouter un pack neuf pour du contenu neuf au lieu de réécrire un gros ; ne pas mélanger l'ordre des assets [S11] | Un index à décalages absolus éparpillé dans le fichier a « des effets catastrophiques » : changer quelques petits assets oblige à télécharger plus de la moitié du fichier [S11, texte de Valve lu le 2026-12-18] |
| Godot | Archives de ressources (PCK) et archives de correctif qui ne contiennent que les ressources changées [S17] | Un correctif peut s'empiler sur un autre ; chaque couche de delta allonge le chargement de la ressource [S17] |
| Riot | Environ 300 000 morceaux regroupés en moins de 5 000 paquets pour que le téléchargement complet ne dépasse pas 5 000 requêtes ; chaque version partage plus de 85 % de ses paquets avec la précédente | **non vérifié** : chiffres d'une source secondaire [S14 secondaire] ; l'article de Riot lui-même parle de découpage par contenu et de zstd niveau 19 [S14] |
| Microsoft (GDK) | Des **segments** découpés par contenu ; déplacer un fichier inchangé d'un groupe à un autre ne le fait pas retélécharger ; l'ancien format PC exigeait un alignement fixe de 4 Ko [S13, octobre 2026] | |
| Unreal | Deux index complets par archive ; élagage jamais actif par défaut ; montage séquentiel ; priorité portée par le nom (001 §4.2, §7) | |

### 4.2 Les trois options de Q-7

| Option | Pour | Contre |
|---|---|---|
| **A** Un seul index global lu en une fois | Une lecture ; simple | Démarrage et mémoire proportionnels au nombre total de fichiers (défaut `LVR-F11` de 001) ; toute modification réécrit l'index entier, donc tout le delta se déplace [S11] |
| **B** Un index racine minuscule + un index par partie | Montage proportionnel aux parties **utilisées** ; une partie inchangée garde son index inchangé ; le delta reste local | Plus de fichiers à ouvrir ; un défaut de cohérence entre racine et parties à vérifier |
| **C** Index fondu dans les données de chaque partie | Un fichier de moins par partie | Un changement d'index décale les données ou oblige à réserver de la place ; Valve conseille l'index « au début ou à la fin » *et compact* [S11] |

**Recommandation : B**, avec l'index de chaque partie dans un fichier **séparé** des données (**inférence**).

Raisons :

1. L'index racine ne porte que la liste des parties : nom, taille, empreinte, étiquettes, priorité explicite (EX-11 de 001), signature (017 §3.14). Pour 60 parties, le calcul donne quelques kilo-octets (**inférence** : 60 × environ 100 octets).
2. Un index par partie est lu à la première demande d'un asset de cette partie. Une partie jamais utilisée ne coûte rien (EX-15 de 001).
3. Les données d'une partie ne bougent jamais quand l'index change : l'index vit dans son fichier. C'est la réponse directe au défaut que Valve décrit [S11].
4. DEC-336 interdit le mappage mémoire : chaque index se lit par une lecture ordinaire dans un tampon, en une fois, par la file de lecture de 017 §3.9.

### 4.3 Chercher un asset : hachage parfait minimal

- **Ce que c'est.** Une fonction qui associe à chaque clé connue (ici le hachage du chemin de l'asset) un rang unique de 0 à n−1, sans stocker les clés. Elle sert une table figée, construite une fois à la cuisson.
- **Preuve.** PtrHash (crate `ptr_hash`, licence MIT, version 2.1.5, mise à jour le 2026-11-16) : 2,15 à 3,0 bits par clé ; 1,5 à 8,5 ns par recherche selon le variant et la taille de 100 000 à 100 millions de clés, sur un i7-10750H à 3,6 GHz [S18, README lu le 2026-12-18]. Le papier de PTHash donne 2 à 4 fois mieux en temps de recherche que l'état de l'art d'alors [S18, SIGIR 2021].
- **Calcul (inférence).** 1 million d'assets × 3 bits = environ 375 Ko pour la fonction. Le reste de l'index est la table des entrées : un identifiant d'étendue, une position, des tailles.
- **Piège de licence.** La crate `pthash` (liaison Rust de la version C++) est sous **GPL-3.0-or-later** [S18] : refusée (DEC-061). `ptr_hash` est sous MIT : à vérifier par `cargo deny` avec toute sa chaîne. **Non vérifié** : les dépendances de `ptr_hash`.
- **Collision et clé inconnue.** Une fonction parfaite renvoie un rang pour toute clé, même inconnue [S18]. L'index stocke donc un court contrôle par entrée (empreinte du chemin) pour refuser un chemin absent. **Inférence.**

### 4.4 Comment cela bat Unreal

| Unreal (001) | Nous | Gain attendu | Banc |
|---|---|---|---|
| Montage séquentiel, deux index complets par archive | Racine lue d'un coup ; index de partie chargés à la demande, en parallèle | Coût de montage indépendant du nombre de fichiers des parties non utilisées (EX-15) | `prep-montage-index` (023 §7) |
| Priorité portée par le nom du fichier | Priorité explicite dans la racine signée | Fin des erreurs de nommage (EX-11) | essai de montage |
| Index mélangé aux données | Index séparé | Un correctif ne déplace aucun octet de données | `prep-delta-livraison` (023 §7) |

## 5. Compression livrée (Q-6)

### 5.1 Ce que disent les mesures publiées

| Codec | Taux | Compression | Décompression | Matériel |
|---|---|---|---|---|
| zstd 1.5.7 niveau 1 | 2,896 | 510 Mo/s | 1 550 Mo/s | i7-9700K, Silesia, lzbench [S16, README] |
| zstd 1.5.7 `--fast=4` | 2,146 | 665 Mo/s | 2 050 Mo/s | idem |
| LZ4 1.10.0 | 2,101 | 675 Mo/s | 3 850 Mo/s | idem |

- **Source :** « La vitesse de décompression est préservée et reste à peu près la même à tous les réglages » [S16].
- **Source :** Godot recommande au plus le niveau 19 ; au-delà, il faut plus de mémoire pour très peu de gain ; « toute valeur positive a la même vitesse de décompression » [S17, documentation lue le 2026-12-18].
- **Source :** Riot compresse chaque morceau en zstd niveau 19 : « de très bons taux en gardant des décompressions rapides ; LZMA compresse mieux mais coûte bien plus de processeur » [S14, 2019-07-30].
- **Voir aussi 017.** Un cœur décode environ 1,3 Gio/s en zstd niveau 6 ; Epic a choisi zstd niveau 6 par défaut pour ses propres outils (017/006 [S86], 2026-04-10) ; l'écart de vitesse avec Kraken est d'environ 10 % ; Kraken est fermé.

### 5.2 Conséquence pour le niveau par défaut

1. **Le niveau coûte du temps de cuisson, pas du temps de démarrage** [S16, S17]. Le niveau livré peut donc être le plus élevé que la cuisson supporte, sans pénaliser le joueur.
2. **Le débit du disque compte.** Les mesures publiées donnent 1,3 Go/s en moyenne et 3,7 Go/s en pointe pour un jeu en flux continu sur NVMe (017/006 [S90], 2026-11-14) et 6,6 Go/s en lecture brute sur M1 Max (017/005 [S76], communauté). Un cœur décode environ 1,3 Gio/s (017/006 [S86]). Il faut donc plusieurs cœurs pour suivre un NVMe rapide (**inférence** : 6,6 ÷ 1,3 ≈ 5 cœurs).
3. **Le premier affichage lit peu.** Les assets du premier affichage sont peu nombreux. Les ranger bruts ou en LZ4 (3 850 Mo/s par cœur [S16]) coûte peu de disque et retire le décodage zstd du chemin critique (**inférence**).

### 5.3 Recommandation pour Q-6

- **Par défaut en production : zstd niveau 19**, trames de 256 Kio au plus, dictionnaire par type (017 §3.13). Niveau bas (3) en test et en développement (cuisson rapide).
- **Qui décide quand le démarrage prime : le moteur, par une classe d'étendue.** La cuisson marque « démarrage » toute étendue lue avant la première image, d'après la trace enregistrée (rejeu de traces, 017/006 T7). Une étendue « démarrage » est brute ou LZ4. L'auteur peut forcer la classe d'un asset ; il ne règle pas un niveau par asset.
- **Réglages** (règle n°4) : `delivery.compression.level` (défaut 19), `delivery.compression.boot_codec` (défaut `lz4`), plafond de taille de la classe démarrage. Les valeurs de départ sont des paris à fixer par banc.
- **Pourquoi pas Oodle ni LZMA.** Kraken est fermé ; seules les licences de la liste blanche passent (DEC-061). LZMA décode plus lentement [S14].
- **Le codeur doit être épinglé.** Le fabricant de zstd écrit que le même codeur, les mêmes paramètres et la même version donnent les mêmes octets sur toute machine de même largeur de pointeur, mais que la sortie peut changer entre deux versions, même corrective [S16, en-tête public de la bibliothèque zstd, lu le 2026-12-18]. **Conséquence** : la cuisson garde une table « empreinte du contenu + paramètres + version du codeur → octets compressés » et ne recompresse pas ce qui n'a pas changé. Sans cela, une mise à jour du codeur change tous les octets et tout le correctif.

### 5.4 Comment cela bat Unreal

| Unreal (001 §4.1) | Nous | Gain attendu |
|---|---|---|
| Niveau 7 en distribution, 4 hors distribution ; blocs de 64 Kio ; codec fermé | Niveau 19 en distribution ; décodage identique ; la classe « démarrage » sort du chemin critique | Fichiers plus petits à décodage égal ; premier affichage plus tôt (**à mesurer**) |
| Compression activée par fichier, valeur de configuration | Classe décidée par la trace de démarrage | Aucune main : la classe suit le jeu |

## 6. Correctifs et livraison par blocs

### 6.1 Ce que font les boutiques

La comparaison complète (Steam, Epic, Riot, Blizzard, Microsoft, PlayStation, Nintendo, outils ouverts), avec tailles, temps, disque, reprise, sécurité, licences et brevets, est dans [024](024-etudes-etude-jeu-livre-correctifs.md).

| Qui | Mécanisme | Source |
|---|---|---|
| **Steam** | Chaque fichier est découpé en morceaux d'environ 1 Mo, compressés et chiffrés avant l'envoi ; le build cherche les morceaux de la version précédente et ne crée de neuf que ce qui change ; le client ne télécharge que ces morceaux [S11, page de Valve, lue le 2026-12-18]. Mélanger l'ordre des assets d'un pack peut transformer un petit correctif en téléchargement presque complet [S11]. Pour mettre à jour un pack de 25 Go, le client reconstruit toujours un fichier neuf de 25 Go [S11]. | **source** |
| **Epic Games Store** | Les binaires sont découpés en morceaux avec un manifeste ; un mode d'optimisation produit un correctif direct entre deux versions précises (exemple de sortie de la doc : « amélioration 60 % » ; c'est un exemple de format, pas une mesure) [S12]. Epic recommande des outils de correctif binaire externes plutôt que ses archives de correctif intégrées ; pour des correctifs efficaces : peu de changement dans les paquets et ordre stable des fichiers ; souvent ne pas compresser l'archive et laisser la plateforme compresser [S12, forum d'Epic, 2025-05-27]. | **source** |
| **Xbox, PC (GDK)** | `/msixvc2` : segments de taille variable découpés par contenu, hachés, dédoublonnés au dépôt ; chaque segment est compressé et chiffré seul [S13, octobre 2026]. L'ancien format demandait un alignement fixe de 4 Ko [S13]. | **source** |
| **Riot** | Découpage par contenu (basé sur FastCDC, plus de 1 Go/s par cœur), chaque morceau en zstd niveau 19 ; le compromis : un octet changé dans un morceau oblige à retélécharger le morceau [S14, 2019-07-30]. | **source** |
| **PlayStation, Switch** | Rien de public lu. | **non vérifié** |

### 6.2 Correctifs binaires (pour l'exécutable)

| Outil | Taille moyenne du correctif | Vitesse de création | Vitesse d'application | Licence |
|---|---|---|---|---|
| `zstd --patch-from` (1.5.7, niveau 21) | 7,57 % | 5,5 Mo/s | 1 462 Mo/s | BSD ou GPLv2 [S16] |
| bsdiff | 8,17 % | 2,5 Mo/s | 146 Mo/s | BSD-2 [S15, non relue] |
| HDiffPatch `-BSD` | 7,74 % | 14,3 Mo/s | 164 Mo/s | MIT [S15] |
| xdelta3 | 13,60 % | 6,7 Mo/s | 154 Mo/s | **non vérifié** |

Source : README de HDiffPatch, banc de son auteur (R9-7945HX, Windows 11, zstd 1.5.7) [S15, lu le 2026-12-18]. Le banc est celui de l'auteur d'un des outils : prudence. Un autre banc (zstd 1.4.5, tarballs de code) place `--patch-from` niveau 19 au niveau de bsdiff pour la taille, environ 7 fois plus vite [S15, Meta, 2020-05-22]. Un outil qui connaît le format du binaire (Zucchini, `presage`) fait de 5 à 137 fois mieux que bsdiff sur des exécutables [S15, `presage`, banc de son auteur].

**Recommandation pour l'exécutable : `zstd --patch-from`** (déjà dans la pile, BSD, application la plus rapide). Un exécutable de moteur pèse peu face aux données ; l'outil à connaître le format reste un pari à mesurer plus tard.

### 6.3 Ce qu'un correctif de données exige de la mise en page

Les règles de Valve et d'Epic disent la même chose [S11, S12] :

1. La cuisson est **déterministe** : mêmes entrées, mêmes octets (018/007).
2. L'**ordre** des assets dans une partie ne change pas d'une version à l'autre.
3. Les **index** sont compacts, à décalages relatifs, séparés des données (§4).
4. Du contenu neuf va dans une **partie neuve** ; on ne réécrit pas une grosse partie (Valve : « ajouter un pack neuf pour du contenu neuf » [S11]).
5. La compression est **par asset**, jamais à travers des assets [S11, S12].

**Le remplissage à 1 Mio d'Unreal n'est pas un modèle.** Valve conseille d'aligner le remplissage et le bloc de l'archive d'Unreal sur 1 Mio pour que les décalages tombent sur la grille de ses morceaux [S11]. Le prix : un asset de 100 Ko occupe 1 Mio. **Inférence** : jusqu'à 10 fois plus de place pour des petits assets. Notre voie évite ce prix (§6.4).

### 6.4 La voie que nous recommandons pour notre propre canal

Trois voies pour un canal de livraison à nous (site, lanceur, hors boutique) :

| Voie | Principe | Taille du téléchargement | Brevets (revendication 1 lue, 023 §6) |
|---|---|---|---|
| **V1** remplacement de partie entière | Le client télécharge toute partie dont l'empreinte a changé | Grosse (toute la partie) | Aucun risque connu **(inférence)** |
| **V2** parties de correctif additives | Un correctif est une **partie neuve** qui ne contient que les étendues changées ; la racine signée lui donne une priorité explicite ; une reconstruction rare (« rebase ») remplace les parties de base entières | Fine (étendues changées + index) | Pas de réassemblage d'un fichier : **à confirmer par le conseil** |
| **V3** morceaux adressés par contenu, fichier réassemblé chez le client à partir d'anciens et de nouveaux morceaux, avec décalages | Le modèle de Steam et de Riot | La plus fine | **Interdite tant que le conseil n'a pas lu** les brevets de Valve et de Sony (023 §6, DEC-332) |

**Recommandation : V2 sur notre canal ; sur Steam, Epic et Xbox, livrer des fichiers ordinaires et laisser la boutique calculer le delta** (elles le font déjà, avec leurs propres chaînes [S11, S12, S13]).

Ce que V2 exige :

- une partie de correctif est **immuable** ; le client ne modifie jamais un fichier de partie existant ;
- l'index de la racine dit, pour chaque asset, la partie qui l'emporte (priorité explicite, EX-11) ;
- les étendues recouvertes restent sur disque, comme espace mort, jusqu'au prochain « rebase » ;
- le « rebase » est un téléchargement de parties de base neuves, rare (par version majeure ou quand l'espace mort dépasse un seuil réglable) ;
- le client vérifie chaque étendue par empreinte (017 §3.14, §3.39) ; la racine porte une signature Ed25519 et un numéro de version croissant (023 §5).

**Gain attendu (inférence).** Pour un changement dans un asset de 100 Ko, le correctif V2 pèse environ 100 Ko plus l'index. SteamPipe, avec des morceaux d'environ 1 Mo, retélécharge au moins 1 Mo [S11]. L'ordre de grandeur est 10 fois ; il dépend de la taille des assets et reste à mesurer.

**Ce que V2 coûte :** de l'espace mort sur disque entre deux « rebases » ; un index à plusieurs couches. Le défaut de chargement (Godot : chaque couche allonge le chargement de la ressource [S17]) vient du *delta* de fichier ; V2 ne fait pas de delta, il remplace par étendue, donc le chargement reste une seule lecture. **Inférence.**

### 6.5 Comment cela bat Unreal

| Unreal | Nous | Gain attendu |
|---|---|---|
| Archive de correctif = fichier de plus, priorité par le nom, contient les paquets entiers changés ; Epic conseille de préférer un outil externe [S12] | Partie de correctif à priorité explicite, par **étendue** ; reconstruction rare ; livraison de fichiers ordinaires aux boutiques | Correctifs au plus de l'ordre des assets changés, pas des paquets |
| Remplissage à 1 Mio conseillé pour Steam [S11] | Aucun remplissage ; ordre et index stables ; cuisson déterministe | Pas de perte de place ; delta stable |
| Compression d'archive qui traverse les assets (selon les options) | Compression par étendue, codeur épinglé, octets réutilisés | Une étendue inchangée garde ses octets |

La table complète des bancs est en 023 §7. La suite (signature, plantage, réglages, brevets, questions, non vérifié, sources) est dans le fichier 023.
