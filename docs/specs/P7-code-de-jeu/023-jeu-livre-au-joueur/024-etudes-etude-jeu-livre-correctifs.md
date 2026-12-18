# Étude du jeu livré — comparaison des méthodes de correctifs (Q-13), état au 2026-12-18

Index : [001 spec de référence](001-etude-reference.md), section 14 · [022 démarrage, archives, compression, correctifs](022-etudes-etude-jeu-livre-mise-a-jour-du-2026-12-18.md) §6 · [023 signature, plantage, brevets](023-etudes-etude-jeu-livre-mise-a-jour-du-2026-12-18-signature-plantage-brevets.md) §6.

Date : 2026-12-18. Agent : recherche (DEC-140, DEC-313, DEC-323). Question du mainteneur : « comment font les autres, quelles sont les meilleures techniques modernes et sûres ? »

Marques : **source** (page lue pendant cette étude), **inférence** (mon raisonnement), **communauté** (rétro-ingénierie ou forum, pas une documentation du fabricant), **non vérifié**. Aucun chiffre n'est une mesure de notre moteur. Les brevets : je lis la revendication 1 ; **ce n'est pas un avis juridique** ; le conseil en brevets tranche (DEC-214, DEC-332). Toutes les requêtes ont porté sur le sujet technique seul.

Ce fichier ne refait pas 022 §6 (Steam, Epic, Riot et Microsoft y sont résumés) : il ajoute les chiffres, la sécurité, les licences, les brevets, et les méthodes qui manquaient (Blizzard, PlayStation, Nintendo, outils ouverts). Sources : [A1] à [A24], en fin de fichier.

## 1. Deux familles, un point commun

| Famille | Idée | Exemples |
|---|---|---|
| **Delta binaire** | Un fichier de correctif dit comment passer de la version A à la version B d'un fichier | bsdiff, xdelta3, `zstd --patch-from`, Courgette, Zucchini, Puffin, Blizzard (fichier par fichier) |
| **Morceaux adressés par contenu** | Le jeu est découpé en morceaux nommés par leur empreinte ; le client télécharge les morceaux qui lui manquent | Steam, Epic, Riot, Xbox PC (MSIXVC2), MSIX, casync, desync, zchunk |
| **Recouvrement à la lecture** | Le correctif est un stockage à part ; une table dit, pour chaque plage, si elle vient de la base ou du correctif | Nintendo (BKTR), PlayStation 5 (carte de blocs) |

**Riot dit le compromis en clair** [A1, 2019-07-30, relu 2026-12-18] : un delta binaire donne le plus petit correctif, mais il oblige à garder un correctif par version de départ (Riot : les 8 dernières) ; les morceaux permettent de passer de **n'importe quelle** version à la dernière en un seul pas, de réparer une installation cassée et de revenir en arrière.

## 2. Tableau de comparaison

Légende : « ? » = non publié ou non lu. Les cases portent leur marque.

| Méthode | Taille typique d'un correctif | Temps d'application | Disque en plus | Reprise après coupure | Sécurité | Licence | Brevets (revendication 1) |
|---|---|---|---|---|---|---|---|
| **Steam (SteamPipe)** | Au moins un morceau d'environ 1 Mo par zone changée ; un pack mal rangé peut coûter plus de la moitié du fichier [A2, source] | Le client reconstruit toujours un fichier neuf complet : 25 Go pour un pack de 25 Go [A2, source] | Autant que le plus gros pack mis à jour [A2] | ? | Morceaux compressés et chiffrés ; manifeste par dépôt [A2, A3] | Fermé | Valve : 11,157,472 ; 11,709,810 ; 11,886,391 ; 12,443,570 ; 11,070,618 ; 12,003,580 (§5) |
| **Epic (BuildPatchTool)** | Exemple de la doc : « amélioration de 60 % » d'un delta A vers B optimisé (c'est un exemple de format, pas une mesure) [A4, source] | ? ; options pour construire les fichiers en mémoire et pour régler la taille des lots d'E/S [A4] | Réglable : supprimer ou tronquer les fichiers de morceaux au fur et à mesure pour minimiser le disque [A4, source] | ? | Hachages SHA-1 et SHA-256 des morceaux ; chiffrement de morceaux et de manifeste dans les niveaux de format [A4] | Fermé (code d'API public dans la doc) | **non vérifié** |
| **Riot (RMAN)** | Patch 9.9 de League : **68 Mo** (ancien système à deltas) contre **83 Mo** (morceaux), soit +22 % [A1, source, 2019] | **Moins de 40 s** en moyenne, téléchargement compris, contre plus de 8 min ; jusqu'à 14 fois plus vite selon la région [A1] | **Aucun** : mise à jour en place par tranches de 64 Mo au plus [A1] | **Oui** : une base SQLite note chaque tranche écrite ; l'installation reste dans un état connu [A1, source] | Le service de dépôt **signe** le manifeste ; le client ne charge qu'un manifeste signé [A1, source] | Fermé ; des outils tiers lisent le format [A5, communauté] | Voir §5 : recomposition de fichier avec morceaux locaux et neufs |
| **Blizzard (TACT, CASC)** | ? (aucun chiffre publié ; la page de 2014 le dit) [A6] | Binaire : bsdiff fichier par fichier (ZBSDIFF1) [A7, communauté, wiki lu le 2026-02-19] | Sans doublement du dossier (promesse de 2014, sans mesure) [A6, A8] | Réparation par l'agent ; détail ? | Clés = MD5 du contenu et du contenu encodé ; sommes MD5 par bloc [A7, communauté]. MD5 est cassé pour les collisions : **inférence** : intégrité contre la corruption, pas contre un attaquant | Fermé | **non vérifié** ; la méthode par fichier ne ressemble pas aux revendications 1 lues (§5, inférence) |
| **Microsoft MSIX** | Blocs fixes de 64 Ko, hachés en SHA-256 ; seuls les blocs changés se téléchargent ; marche d'une version à n'importe quelle autre [A9, source, 2026-10-12] | ? | ? | Gérée par Windows ; non lue | SHA-256 par bloc ; carte des blocs dans le paquet ; hors boutique : lecture de la carte par requêtes de plage [A9, réponse d'un employé, 2020-06-25] | Format publié | Microsoft : US 10,360,017 (serveur de distribution ; §5) |
| **Microsoft Xbox PC (MSIXVC2)** | Segments de taille variable découpés par contenu, dédoublonnés au dépôt ; l'ancien format exigeait un alignement fixe de 4 Ko [A10, source, GDK d'octobre 2026] | ? | ? | ? | Chaque segment compressé et chiffré seul [A10] | Fermé (kit GDK) | **non vérifié** |
| **PlayStation 5** | Exemple : 771 Mo, construit en environ 2 min ; une modification de 407 octets a remplacé 3 fichiers [A11, communauté] | La console fusionne le correctif dans le paquet installé, en place [A11, communauté] ; des joueurs rapportent des « copies » de plusieurs minutes [A12, forum, 2021-12-07] | ? ; copie complète rapportée par des joueurs [A12, communauté] | ? | CRC-32C par bloc de 64 Kio ; empreintes du paquet de base vérifiées ; un correctif n'est valable que pour la base exacte pour laquelle il a été fait [A11, communauté] | Fermé | Sony : 11,307,841 ; 12,169,706 (§5) |
| **Nintendo Switch** | ? (aucun chiffre public) | Lecture directe : une table de relocalisation, triée, cherche par dichotomie si la plage vient de la base ou du correctif [A13, source communautaire du wiki, 2026-11-23] | Aucun fichier recomposé : les deux images restent séparées [A13] | ? | Hachages SHA-256 ou SHA-3 par couche ; chiffrement AES-CTR par sous-section [A13, communauté] | Fermé | **non vérifié** |
| **`zstd --patch-from`** | 7,57 % de la taille du neuf en moyenne (zstd 1.5.7, niveau 21) ; bsdiff 8,17 % ; xdelta3 13,6 % [A14, banc de l'auteur d'un des outils, R9-7945HX] | **1 462 Mo/s** (bsdiff 146 Mo/s) [A14] | Vieux fichier + nouveau fichier en même temps (mémoire d'application 629 Mo, crête 2 306 Mo) [A14] | Tout ou rien : appliquer vers un fichier neuf, puis renommer | Aucune : l'intégrité est à ajouter (empreinte du résultat) | BSD ou GPLv2 [A15, source] | Voir §5 : pas de revendication 1 lue qui s'applique (inférence) |
| **bsdiff** | 8,17 % (idem) ; création 2,5 Mo/s, soit **de 6 à 20 fois plus lente** que `hdiffz` (14 à 52 Mo/s) [A14] | 146 Mo/s ; mémoire environ 17 fois le vieux fichier pour créer [A16, blog] | idem | idem | Aucune | BSD-2 (**non vérifié**) | **non vérifié** |
| **xdelta3** | 13,6 % ; 9,63 % avec grande fenêtre [A14] | 154 Mo/s [A14] | idem | idem | Aucune | **non vérifié** | **non vérifié** |
| **HDiffPatch** (`hdiffz`) | 7,74 % (mode bsdiff), 9,22 % (mode VCDIFF) ; création 14 à 52 Mo/s [A14] | 164 à 526 Mo/s [A14] | Mémoire d'application de 19 à 36 Mo [A14] | idem | Aucune | MIT [A14] | **non vérifié** |
| **casync** | Morceaux d'environ 64 Kio (découpage par contenu), chaque changement coûte un morceau [A17] | ? | Un fichier par morceau sur le serveur : des centaines de requêtes [A18, doc SWUpdate] | Oui par construction (morceaux adressés) | **L'index n'est pas signé** ; il faut le signer soi-même [A17, A18] | LGPL-2.1+ [A17] | Voir §5 |
| **desync** | Même modèle que casync | ? | Garde un magasin de morceaux local | Oui | SHA-512/256 ou SHA-256 ; zstd seul [A19, source] | **BSD-3** [A19] | Voir §5 |
| **zchunk** | Fichier autonome en morceaux zstd ; en-tête avec somme par morceau ; requêtes de plage groupées [A20] | ? | Fichier neuf = ancien + morceaux ; ? | Oui par morceau | Sommes fortes ; signature prévue, pas faite [A20] ; les fichiers changent tout si le dictionnaire change [A20, source] | **BSD-2** [A20] | Voir §5 |
| **Google Courgette, Zucchini** | Chrome 190.1 → 190.4 : complet 10 385 920 octets ; bsdiff 704 512 ; Courgette 78 848 [A21, page ancienne, hors période 2023-2026]. Firefox : bsdiff 5,17 Mo, Zucchini 1,94 Mo [A22, 2020] | Courgette environ 4 fois bsdiff ; Zucchini environ 2 fois bsdiff [A22, communauté] | Mémoire : des correctifs de plusieurs centaines de Mo ont causé des plantages par manque de mémoire, corrigés en 2026 [A23, source] | ? | Aucune propre | BSD-3 (**non vérifié**) | **non vérifié** |
| **Google Puffin** (Android, Chrome OS) | Mises à jour d'applications : en moyenne 65 % plus petites que l'application complète (bsdiff : 47 %) ; Netflix : 1,2 Mo contre 7,7 Mo [A24, 2016, ancien] | Environ 1 s par Mo pour recompresser sur un téléphone de 2015 ; durée × 2 quand la taille ÷ 2 [A24] | ? | ? | Octets identiques à ceux du magasin (la signature de l'application l'exige) [A24] | BSD-3 (**non vérifié**) | **non vérifié** |

Remarques de lecture :

- Le banc de `HDiffPatch` est celui de l'auteur d'un des outils : prudence [A14]. Le fabricant de zstd publie, pour `--patch-from`, une taille proche de bsdiff au niveau 19 et une application plus rapide [A15, 2020-05-22].
- Courgette, Zucchini et Puffin visent des **exécutables** et des archives d'applications : un jeu a surtout des données.

## 3. Ce que chacun fait de bien, et pourquoi on ne le copie pas tel quel

| Méthode | Ce qu'elle fait bien | Pourquoi pas telle quelle |
|---|---|---|
| **Riot** | Le meilleur bilan publié : 12 fois plus vite, 2,2 % à 0,3 % d'échecs, aucun disque en plus, reprise exacte [A1]. En 2023, l'auteur écrit qu'un outil de remise en ordre des archives du moteur concurrent a réduit les E/S disque de plus de 90 % et le temps de mise à jour de moitié pour VALORANT [A25, commentaire de l'auteur, 2023-03-27] | Revendication 1 de Valve (§5) ; le client recompose des fichiers avec des morceaux anciens et neufs |
| **Steam** | Prise en charge totale par la boutique ; talk de Valve de juillet 2025 : « répartir le contenu en dépôts et en fichiers de pack bien découpés réduit le delta » [A3, résumé de seconde main, 2025-08-13] | Reconstruit un fichier neuf complet ; notre mise en page doit lui plaire sans lui obéir |
| **Blizzard** | Stockage adressé par contenu ; delta par fichier avec liste de patchs triés du plus vieux au plus récent [A7] | Un patch par version de départ ; MD5 |
| **Microsoft** | Blocs de 64 Ko, **n'importe quelle version vers n'importe quelle autre**, marche aussi hors boutique par requêtes de plage [A9] ; segments par contenu sur Xbox PC [A10] | Revendication 1 de Valve peut s'appliquer au recomposage (inférence) ; format fermé |
| **Nintendo** | **Aucune recomposition** : une table triée dit d'où vient chaque plage ; recherche par dichotomie ; la base et le correctif restent séparés [A13] | Le format est chiffré et fermé ; seul le principe est reprenable |
| **PlayStation** | Une carte de blocs par version ; une empreinte CRC par bloc [A11] | Un correctif ne vaut que pour une base exacte [A11] ; copie des données rapportée [A12] |
| **`zstd --patch-from`** | Application à 1,4 Go/s ; déjà dans notre pile ; BSD [A14, A15] | Un seul fichier, une seule version de départ |
| **desync, zchunk** | Licences admises (BSD-3, BSD-2) ; serveur muet ; reprise ; zchunk garde l'index dans le fichier [A19, A20] | Dictionnaire à geler (zchunk) ; signature à ajouter ; mêmes revendications que Riot (§5) |

## 4. Ce que la liste des méthodes enseigne

1. **Le recouvrement à la lecture (Nintendo, PlayStation) évite la recomposition.** Aucun fichier n'est refait ; le coût d'application tombe à presque rien [A13, A11].
2. **Le delta binaire gagne en taille, perd en simplicité.** +22 % pour les morceaux chez Riot, mais 12 fois plus vite et 7 fois moins d'échecs [A1].
3. **La mise en page prime.** Valve, Epic et Riot disent la même chose : cuisson déterministe, ordre stable, index compact et relatif, peu de fichiers touchés [A2, A4, A25]. Epic ajoute : ne pas compresser l'archive et laisser la plateforme compresser le correctif [A26, forum d'Epic, 2025-05-27].
4. **La signature se met sur le manifeste, pas sur chaque morceau.** Riot signe le manifeste [A1] ; casync a dû ajouter la vérification de l'index à la main [A17, A18].
5. **Les morceaux de 64 Kio sont un standard de fait** : MSIX (blocs de 64 Ko [A9]), PlayStation (blocs de 64 Kio [A11]), Riot (environ 64 Ko [A1]), le bloc logique de 017 §3.7 (64 Kio).

## 5. Brevets : revendication 1, méthode par méthode

Texte lu le 2026-12-18 sur le site de l'office américain, Justia ou Patents.us. Les brevets de Valve et de Sony du fichier 023 §6 restent valables ; trois s'y ajoutent.

| Brevet | Titulaire, octroi | Revendication 1, en bref | Méthodes touchées (inférence) |
|---|---|---|---|
| US 11,709,810 B1 | Valve, 2023-07-25 | Le client reçoit un morceau neuf, **sans** recevoir un morceau commun ; reçoit des **décalages** ; **recompose** la version 2 du fichier avec le morceau neuf, le morceau commun lu dans la version 1 et les décalages [A27] | Steam ; **Riot** (recompose en place) ; Epic ; MSIX ; casync, desync, zchunk quand le client refait un fichier |
| US 11,157,472 B1 | Valve, 2021-10-26 | Un serveur génère un manifeste de décalages : portion de la version 1 contenue dans la 2 et portion de la 2 absente de la 1 ; il envoie le manifeste et la portion neuve au client qui a l'ancienne [023 §6] | idem, côté serveur |
| **US 12,003,580** | Valve, 2024-06-04 (**nouveau**) | Un système distant compare des portions de deux versions ; une portion « similaire » (différence sous un seuil) est envoyée sous forme de **conversion** ; une portion « non similaire » est envoyée **telle quelle** ; le tout dans un fichier de correctif [A28] | Un delta qui choisit **par portion** entre « différence » et « données brutes » selon un seuil. Un `zstd --patch-from` sur un fichier entier ne compare pas de seuil par portion : **non concerné** (inférence) |
| US 11,886,391 B2, 12,443,570 B2, 11,070,618 B2 | Valve | Voir 023 §6 | Découpage conscient des pointeurs ; dictionnaires par portion |
| **US 11,307,841 B2** | Sony, 2022-04-19 (**nouveau**) | Concaténer des données non compressées, les **diviser en morceaux de taille variable**, **compresser chaque morceau**, diviser en blocs fixes, **chiffrer** les blocs, envoyer ; la revendication 4 ajoute « plus de 64 Ko » [A29] | Découpage par contenu + compression + chiffrement par bloc ; Steam (chiffre) ; Epic (si chiffrement) ; Xbox PC (chiffre par segment) |
| US 12,169,706 B2 | Sony, 2024-12-17 | Même chaîne, données compressées ou non ou mêlées ; **stocker ou envoyer** [023 §6, A29] | idem |
| **US 10,360,017 B1** | Microsoft, 2019-07-23 (**nouveau**) | Un **point de distribution** reçoit d'un développeur un fichier de code et un fichier d'empreintes (carte des unités de code et un hachage par unité) ; il récupère le paquet précédent, compare les hachages, **ajoute** le fichier au paquet précédent pour produire un paquet mis à jour, et le distribue [A30] | Une boutique qui **construit** le paquet neuf à partir de l'ancien côté serveur. **Attention : notre voie V2 ajoute une partie au paquet précédent** ; elle n'est pas concernée si le serveur reste un simple hébergeur et que l'outil de l'auteur, pas le serveur de distribution, produit la partie (inférence ; à confirmer) |
| Nintendo, PlayStation (hors Sony ci-dessus), Blizzard, Epic | — | **non vérifié** | — |

**Une piste de validité (inférence, pour le conseil).** casync a été annoncé en juin 2017 (premier dépôt en janvier 2017) [A17] ; rsync et zsync sont plus anciens [A1, mention de Riot]. La demande de Valve la plus ancienne que j'ai lue a été déposée le 2019-01-10 [023 §6]. Une famille plus ancienne n'est pas exclue : je n'ai pas lu les priorités. C'est une question de validité, pas de liberté d'usage : seul le conseil la tranche.

### Lesquelles évitent les brevets de Valve et de Sony déjà relevés

| Méthode | Évite Valve (recomposition) | Évite Sony (découpage, compression, chiffrement) | Dit en une ligne |
|---|---|---|---|
| Recouvrement à la lecture (Nintendo ; notre voie V2) | **Oui** (inférence) : aucun fichier recomposé, aucun décalage de morceau commun | **Oui** : pas de morceaux de taille variable d'un flux concaténé | Voie la plus sûre |
| Delta binaire sur un fichier entier (`--patch-from`, bsdiff, xdelta3, HDiffPatch, Courgette, Zucchini, Puffin) | **Oui** sur 11,709,810 et 11,157,472 (pas de morceaux avec décalages) ; **à confirmer** sur 12,003,580 si on choisit par portion un seuil entre différence et brut | **Oui** | Sûre pour l'exécutable |
| Blizzard (delta par fichier, adressé par contenu) | Probablement oui (par fichier) ; non vérifié | Oui (pas de découpage par contenu) | À ne pas copier : un patch par version |
| MSIX (blocs de 64 Ko) | **Non assuré** : le client reconstruit avec des blocs anciens et neufs | Oui (pas de chiffrement par bloc, pas de morceaux variables) | Risque modéré |
| Morceaux par contenu à la Steam, Epic, Riot, casync, desync, zchunk | **Non** : c'est le cas décrit par 11,709,810 | **Non** s'il y a chiffrement par bloc après compression de morceaux variables | À proscrire sur notre canal tant que le conseil n'a pas lu (DEC-332) |

## 6. La meilleure méthode sûre et moderne

### 6.1 Recommandation

**Un recouvrement à la lecture, fait de parties de correctif immuables, avec un index séparé et une racine signée** (voie V2 de 022 §6.4), et, pour l'exécutable seul, un delta binaire `zstd --patch-from`.

Les éléments :

1. **Unité = l'étendue** (64 Kio à 256 Kio décodés, 017 §3.7), pas un morceau de taille variable ; l'asset est l'unité logique.
2. **Partie de correctif** : un fichier neuf, immuable, qui ne porte que les étendues changées ; la racine signée lui donne une priorité explicite ; la table des étendues dit pour chaque asset la partie qui l'emporte. C'est le principe de la table de relocalisation de Nintendo, par asset [A13].
3. **« Rebase »** rare : remplace des parties de base entières (téléchargement de fichiers neufs vérifiés), quand l'espace mort dépasse un seuil ou à chaque version majeure.
4. **Racine signée** (Ed25519, 017 §3.14) avec un numéro de version qui ne décroît jamais et une expiration ; c'est le rôle du manifeste signé de Riot [A1] et des idées contre le retour en arrière de TUF (023 §5.2). Chaque étendue porte son empreinte BLAKE3.
5. **Serveur muet** : fichiers statiques et requêtes de plage ; l'outil de l'auteur produit les parties, pas le serveur (évite le cas de 10,360,017).
6. **Reprise par construction** : une étendue reçue est vérifiée puis écrite dans une partie temporaire ; la racine ne change qu'à la fin par un échange atomique ; une coupure laisse l'ancien état intact. **Inférence** ; même but que la base SQLite de Riot [A1].
7. **Pour les boutiques** (Steam, Epic, Xbox, Blizzard-like) : livrer des fichiers ordinaires, déterministes, d'ordre stable ; la boutique fait son delta avec ses propres brevets [A2, A4, A10].

### 6.2 Gain prouvé et gain attendu

| Point | Preuve publiée | Ce que cela donne pour nous |
|---|---|---|
| Pas de recomposition ni de disque en plus | Riot : mise à jour en place, aucun disque en plus ; Steam : fichier neuf de 25 Go pour un pack de 25 Go [A1, A2] | **Prouvé pour le principe.** V2 n'écrit que des fichiers neufs, jamais en place : disque en plus = espace mort (inférence) |
| Vitesse d'application | Riot : moins de 40 s contre plus de 8 min, avec +22 % de volume [A1] ; `--patch-from` : 1 462 Mo/s contre 146 Mo/s pour bsdiff [A14] | Le recouvrement évite le coût de recomposition (inférence) ; chiffre **à mesurer** (`prep-delta-livraison`) |
| Taille | Morceaux d'environ 64 Ko chez Riot : +22 % contre un delta binaire [A1]. Steam : au moins 1 Mo [A2] | Étendue de 64 à 256 Kio : même ordre que Riot, **environ 4 à 16 fois moins** qu'un morceau de 1 Mo pour un asset de petite taille (**inférence**, calcul 1 Mo ÷ 64 à 256 Kio) |
| Sécurité | Manifeste signé [A1] ; index non signé de casync, point faible reconnu [A17, A18] | Signature de la racine ; intégrité par étendue (017 §3.39) |
| Mise en page | Riot : remise en ordre des archives, E/S disque −90 %, durée ÷ 2 [A25] | La cuisson stable de 018/007 donne le même effet **par construction** |
| Brevets | §5 | Voie la plus sûre de la comparaison |

### 6.3 Ce que cette méthode coûte, honnêtement

- Espace mort entre deux « rebases » : à mesurer sur des jeux d'essai réels.
- Un index à plusieurs couches ; la recherche d'un asset passe par la racine, puis par l'index de la partie qui l'emporte : un seul accès de plus (inférence).
- Un joueur très en retard télécharge plusieurs parties de correctif, ou fait un « rebase » : Riot résout ce cas par « n'importe quelle version vers la dernière en un pas » [A1] ; chez nous, le « rebase » joue ce rôle, avec un coût plus élevé pour les retardataires. **Non mesuré.**
- La taille des correctifs de V2 est un pari tant que `prep-delta-livraison` n'a pas tourné (022 §6.4, 023 §7).

## 7. Ce que les designs doivent prévoir

| Où | À prévoir |
|---|---|
| 018 (format des paquets, cuisson) | Partie de correctif, priorité explicite, « rebase », espace mort mesuré, cuisson stable (aucune dépendance au nom de fichier) |
| 017 §3.40 (cache d'installation par empreintes) | Relire avec 11,709,810 et 11,157,472 avant de coder ; garder V2 comme chemin sans recomposition |
| Réglages | `delivery.patch.rebase_dead_fraction`, `delivery.patch.max_layers` (valeurs de départ à fixer par banc) |
| Commandes | `delivery.patch.build`, `delivery.patch.verify`, `delivery.patch.rebase` ; événements de progression structurés |

## 8. Bancs de préparation

| Banc | Mesure | Décide |
|---|---|---|
| `prep-delta-livraison` (022 §6.4, 023 §7) | Deux versions réelles d'un jeu d'essai ; octets par changement (1 asset, 1 %, réordonnancement) pour : V2 ; delta binaire entier ; grille fixe de 1 Mio ; **découpage par contenu à titre d'étalon seulement (jamais livré)** ; espace mort ; coût d'un « rebase » | Q-13 |
| `prep-reprise-coupure` | Coupure forcée à chaque étape de la mise à jour ; état final ; temps de reprise | Atomicité de la racine |
| `prep-retardataire` | Joueur en retard de 1, 5 et 20 correctifs ; octets et temps ; seuil de « rebase » | Valeur de `max_layers` |

## 9. Ce qui n'est pas vérifié

- **Aucune mesure sur notre moteur ni sur le Mac de mesure.** Tous les chiffres sont d'autres systèmes, d'autres machines, d'autres dates (Courgette et Puffin sont anciens, hors 2023-2026).
- **Steam** : taille réelle des correctifs de jeux publics ; algorithme exact de découpage.
- **Epic** : taille des morceaux, temps, reprise ; brevets. **Blizzard** : tailles, brevets.
- **Xbox** : seule la page du kit GDK a été lue. **Nintendo** et **PlayStation** : uniquement des descriptions de la communauté, à valeur indicative ; aucun chiffre officiel ; les brevets de Nintendo n'ont pas été cherchés.
- **Licences** non relues : bsdiff, xdelta3, Courgette, Zucchini, Puffin (la mention BSD vient du dépôt Chromium d'après mes lectures, non relue).
- **Priorités et validité** des brevets de Valve et de Sony ; couverture hors États-Unis.
- **MSIX** : sécurité de la signature de paquet, temps d'application.
- **Budget web** : environ 8 recherches de plus pour cette partie, soit environ 38 opérations au total, lectures directes comprises. Le contexte de la session limite la recherche.

## 10. Question pour le mainteneur

**Q-13 (reformulée avec les preuves) — Quelle méthode de correctif sur notre propre canal ?**
A (recommandé) : **parties de correctif immuables avec recouvrement à la lecture**, racine signée et « rebase » rare ; `zstd --patch-from` pour l'exécutable ; fichiers ordinaires pour Steam, Epic, Xbox. Gain : aucune recomposition de fichier ni disque en plus (Riot : mise à jour en place, moins de 40 s contre plus de 8 min [A1]) ; étendues de 64 à 256 Kio contre 1 Mo chez Steam (inférence ×4 à ×16) ; sans revendication 1 connue de Valve ni de Sony (§5). B : morceaux par contenu à la Riot, avec recomposition — le plus éprouvé (2,2 % à 0,3 % d'échecs [A1]) ; **interdit** tant que le conseil n'a pas lu les brevets (DEC-332). C : remplacement de partie entière — le plus simple ; correctifs gros.

## 11. Sources

Pages lues le 2026-12-18 ; la date de chaque source est celle qu'elle porte.

- [A1] Riot Games, « Supercharging Data Delivery: The New League Patcher », 2019-07-30 (chiffres du patch 9.9, SQLite, manifeste signé).
- [A2] Valve, Steamworks, « Uploading to Steam » (lu directement) ; GameNewsLine, 2026-11-06 et 2026-11-17 (secondaire).
- [A3] GameMakers, résumé de la présentation de Valve « 2025 Steam Dev Talks: Depots and Packs », 2025-08-13 (secondaire).
- [A4] Epic, documentation de BuildPatch Tool (1.5 à 1.8.8) et API de chunks (versions 5.8 et 5.9).
- [A5] Issue GitHub uklans/cache-domains n° 209 (2022-11-04, réponse d'un ingénieur de Riot ; communauté).
- [A6] syntaqx.com, « Patching & Content Delivery », 2026-10-27 (cite l'annonce de Blizzard du 2014-04-03 ; secondaire).
- [A7] wowdev.wiki, « NGDP » (2026-02-19), « TACT » (2026-10-30), « Patching Files » (communauté).
- [A8] wowdev.wiki, « CASC », « BLTE » (2026-02-19).
- [A9] Microsoft Learn, « Differential updates for MSIX app packages » (2026-10-12) ; « App package updates » (2022-06-03) ; issue MicrosoftDocs/msix-docs n° 142 (2020).
- [A10] Microsoft Learn, « Measure PC content updates », GDK d'octobre 2026.
- [A11] Dépôt GitHub amithm3/ps5-fpkg-update-rebuild ; psdevwiki.com, « Delta Package File » et « Online Connections » (2026-10-20) (communauté, rétro-ingénierie).
- [A12] ResetEra, « The PS5 Update File Copying… », 2021-12-07 (forum).
- [A13] Switchbrew, « NCA », 2026-11-23 ; dépôts `hactool`, `mkbktr` (communauté).
- [A14] sisong/HDiffPatch (README ; zstd 1.5.7 ; R9-7945HX).
- [A15] facebook/zstd, version 1.4.5 (2020-05-22) et README (licence BSD ou GPLv2).
- [A16] BlazingCDN, « Delta Updates: Shipping Patches Without Full Downloads » (blog).
- [A17] systemd/casync (README ; licence LGPL-2.1+ d'après Sparkles) ; Sparkles, « Content addressing, chunking, and deduplication », mesures du 2026-08-26.
- [A18] SWUpdate, « Delta Update », 2026.05 (critique de casync).
- [A19] folbricht/desync (README ; BSD-3).
- [A20] zchunk/zchunk (README ; BSD-2) ; J. Dieter, 2018-04-30 et 2018-05-31.
- [A21] Chromium, « Software Updates: Courgette » (page ancienne).
- [A22] Mozilla, bogue 1632374 (comparaison Zucchini), vers 2020.
- [A23] Chromium, commit « Use mmap for large Zucchini outputs » (2026) ; dépôt `third_party/puffin`.
- [A24] Android Developers Blog, « Saving Data: Reducing the size of App Updates by 65% », 2016-12-06.
- [A25] Hacker News, commentaire de l'auteur de [A1], 2023-03-27 (communauté).
- [A26] Forum d'Epic, « Question about PAK files, chunking », 2025-05-27.
- [A27] USPTO, US 11,709,810 (Justia et office), lu en entier pour la revendication 1.
- [A28] Patents.us, US 12,003,580 (Valve), 2024-06-04.
- [A29] USPTO / Justia, US 11,307,841 et US 12,169,706 (Sony).
- [A30] USPTO, US 10,360,017 (Microsoft), 2019-07-23.
