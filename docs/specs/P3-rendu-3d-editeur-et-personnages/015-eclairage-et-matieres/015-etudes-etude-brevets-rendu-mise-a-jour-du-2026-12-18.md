# Étude — brevets et rendu : mise à jour du 18 décembre 2026 — partie 3/3
Index : [etude-brevets-rendu.md](002-etudes-etude-brevets-rendu.md)

> **Avertissement.** Cette partie résume des textes publics (pages du bureau américain des brevets, lues par l'index d'un moteur de recherche). **Elle n'est pas un avis juridique.** Lire la revendication 1 ne dit pas si un logiciel y tombe. Pour un jeu vendu, la décision demande l'avis d'un conseil en propriété industrielle. Les dates d'expiration sont **mes calculs** (dépôt + 20 ans, ajustement non lu) sauf mention.

Marques : **source** (texte de la page ou du scan cité), **inférence** (mon raisonnement), **non vérifié**. Cette partie complète 003 et 004 ; elle ne répète pas ce qui y est juste. Elle sert d'entrée à [013](013-etudes-etude-matieres-eclairage-mise-a-jour-du-2026-12-18.md) et [014](014-etudes-etude-matieres-eclairage-mise-a-jour-du-2026-12-18-suite.md).

## 1. La question, et comment j'ai cherché

**Question.** Les techniques de rendu retenues ou envisagées pour 015 (lumières nombreuses, matières, textures, décalques, tampon de visibilité) tombent-elles sur des brevets accordés depuis le 18 novembre, ou sur des brevets que 003 et 004 n'avaient pas lus ?

**Méthode.** Environ 11 recherches sur le texte des brevets américains. Je lis le résumé et la revendication 1 quand l'extrait les donne. Les pages de Google Patents (503) et de Justia (403) refusent l'accès automatique ; les scans du bureau américain ne sont pas lisibles en texte. Je m'appuie donc sur les extraits des index de recherche qui reprennent le texte du bureau (`image-ppubs.uspto.gov`), et sur CapEdge pour une estimation d'échéance (source secondaire).

**Limites.**

- Je lis la revendication 1, rarement les autres revendications. Je ne lis ni l'historique des dossiers ni les renonciations terminales.
- Rien n'a été cherché sur Epic Games, Unity, Sony, Microsoft pour les lumières et les matières. Une absence de résultat ne prouve pas l'absence de brevet.
- Les brevets d'autres pays ne sont pas cherchés.

## 2. Brevets lus pendant cette mise à jour

| Réf. | Numéro | Titulaire | Dates | Objet (revendication 1, en mots simples) | Lu |
|------|--------|-----------|-------|------------------------------------------|----|
| B1 | US 11,663,773 B2 | NVIDIA (déjà dans 003 § 7) | accordé 2023-05-30 | choisir un ensemble de lumières avec un premier facteur aléatoire, puis un sous-ensemble avec un second facteur aléatoire, **de taille inférieure à la mémoire prévue disponible dans un cache**, et éclairer un pixel avec | revendication 1 (**source**) |
| B2 | **US 12,361,633 B2** | même titre et mêmes dessins que B1 : **continuation** (titulaire non affiché dans l'extrait ; **inférence** : NVIDIA) | accordé 2025-07-15 | choisir un ensemble de lumières, puis **un sous-ensemble propre dont les données tiennent dans le cache prévu**, et éclairer des pixels avec. **Plus de « facteur aléatoire » dans la revendication 1.** | revendication 1 (**source**) |
| B3 | US 9,659,404 B2 | Disney | accordé 2017-05-23 ; Google Patents : « actif, expire le **2035-03-24** » | profil de diffusion normalisé (déjà 003 § 5.2) | page Google lue par un extrait (**source**) |
| B4 | US 12,299,801 B2 | NVIDIA (003 § 7) | accordé 2025-05-13 | pour chaque subdivision de la scène, tirer un premier ensemble de lumières selon leur **contribution**, le ranger dans une case ; puis tirer un second ensemble **dans** celui-ci pour éclairer un pixel | revendication 1 lue en entier (**source**) ; 003 ne l'avait lue que par résumé |
| B5 | US 12,064,688 B2 (+ demande US 2024/0408486 A1) | Activision | accordé 2024-08-20 ; demande de continuation publiée 2024-12-12 | diviser le champ de vision en unités de plus en plus fines ; à chaque niveau, ne tester que les décalques du niveau grossier. **Limité à un jeu multijoueur exécuté par un serveur** | revendication 1 lue (**source**) ; P6 026 ne l'avait lue que par description |
| B6 | **US 12,777,173 B2** | AMD | accordé 2026-10-27 ; déposé 2025-03-24 ; échéance estimée 2045-03-24 (CapEdge) | deux réseaux : l'un prédit les extrémités d'un bloc, l'autre les valeurs non compressées ; en déduire les indices de poids d'un format BC | revendication 1 (**source**) |
| B7 | **US 12,802,279 B2** (demande US 2024/0378792 A1) | NVIDIA | accordé **2026-11-17** ; déposé 2024-05-10 | accéder à une représentation unique d'un **jeu de textures** ; **transcoder par un réseau de neurones** une partie de cette représentation en une partie des textures **dans un format de compression pris en charge par le matériel** | revendication 1 (début lu, **source**) |
| B8 | **US 12,810,486 B2** (demande US 2024/0257405 A1) | NVIDIA | accordé **2026-11-24** ; déposé 2024-01-23 | compresser ensemble les textures d'un jeu par une fonction non linéaire et une quantification ; la représentation est une **pyramide de niveaux, chacun à deux grilles** (une plus fine) | revendication 1 (**source**) |
| B9 | US 2024/0378759 A1 | NVIDIA (même famille que B7, B8 ; **inférence**) | demande publiée 2024-11-14 | décompresser une partie d'une représentation unique d'un jeu de textures en textures du jeu | revendication 1 (**source**) ; état d'octroi **non vérifié** |
| B10 | US 2025/0278885 A1 | Arm | demande publiée 2025-09-04 ; déposée 2024-02-29 | circuit de réseau de neurones dans le processeur graphique qui décompresse les textures lues dans un format neuronal | résumé et début de la revendication 1 |
| B11 | US 2025/0278864 A1 | Arm | demande publiée 2025-09-04 | compresser plusieurs textures différentes avec **le même réseau** ; filtrage de texture par réseau | revendication 1 (**source**) |
| B12 | US 10,930,020 B2 | Electronic Arts (Wihlidal) | accordé 2021-02-23 ; déposé 2018-08-09 (échéance ≈ 2038-08, mon calcul) | un réseau choisit les paramètres de compression de chaque région d'une texture | résumé (**source**) |
| B13 | US 2026/0212581 A1 | non lu | demande publiée 2026-07-23 | stocker des textures neuronales compressées et le réseau comme fonction d'inférence ; l'exécuter à la demande pour texturer l'objet | extrait de la revendication 1 |
| B14 | US 2024/0412442 A1 | non affiché dans l'extrait (**inférence** : AMD, le texte parle d'« APU ») | demande publiée 2024-12-12 | **contexte matériel de tuiles** : repérer les primitives visibles d'une tuile ; **générer l'ombrage des attributs dans le fragment shader** pour ces primitives | revendication 1 (**source**) |
| B15 | US 12,154,208 B2 | non lu | accordé 2024-11-26 | « ombrage découplé dans l'espace objet » : système de couches de matière, allocation éparse hiérarchique de l'espace d'ombrage, répartiteur de travail, résolveur de ratés, répartition sur plusieurs images | description (**source**) ; revendications **non lues** |
| B16 | US 11,922,556 B2 | NVIDIA (**inférence**) | accordé 2024-03-05 | rééchantillonnage de lumières par rayons avec visibilité en espace écran | revendication 1 (**source**) |

**Faux amis (source : résumés lus).** Les brevets US 9,087,410, US 9,286,649, US 12,079,897, US 11,869,115 et US 10,672,182 portent sur le **flux de visibilité du matériel de tuiles** (binning matériel) ou sur des bits de visibilité de primitives. Ils ne portent pas sur un tampon de visibilité logiciel au sens de Burns et Hunt. Titulaires non relevés.

## 3. Verdicts mis à jour

| Sujet | Verdict de 003/004 | Verdict mis à jour | Pourquoi |
|-------|--------------------|--------------------|----------|
| Peau : profil de Burley | à écarter (2035-03) | **inchangé** | Google Patents : « actif », échéance ajustée 2035-03-24 (**source**, B3) |
| Lumières : listes déterministes par tuile, sans tirage | libre | **libre (provisoire)** ; **réserve nouvelle** sur B2 | B2 couvre « un sous-ensemble dont les données tiennent dans le cache » sans facteur aléatoire (**source**) ; une liste par tuile dont la capacité est fixée par la mémoire partagée peut s'en approcher (**inférence**) |
| Lumières : sous-tuiles brouillées (DFTS) | n'existait pas | **à contourner avec prudence ; non tranché** | l'étage 1 est « toutes les lumières qui touchent la tuile », sans tirage selon la contribution : loin de B4 (**inférence**). L'étage 2 répartit par pas fixe, sans tirage ni réservoir. Reste B2 (capacité de tuile) |
| Lumières : variante « tête exacte, queue sous-échantillonnée » | n'existait pas | **non tranché ; plus près de B4 et B1** | elle choisit un sous-ensemble selon un poids estimé (**inférence**) |
| Lumières : liste de lumières visibles par tuile reprojetée (MegaLights) | n'existait pas | **à écarter** | garde un choix de lumières d'une image à l'autre (famille US 11,948,246, 003/P10 022) ; nous ne la copions pas |
| Lumières : arbre de lumières à importance gaussienne sphérique | libre | **libre (provisoire)** | publication AMD 2024, code MIT ; aucun brevet cherché sur l'importance sphérique : **non vérifié** |
| Textures : codec neuronal « à la charge » (transcodage vers BC) | non cherché | **à écarter jusqu'à l'avis du conseil** | B7 couvre le transcodage neuronal d'un jeu de textures vers un format matériel (**source**) |
| Textures : compression d'un jeu en grilles de traits à deux niveaux | non cherché | **à écarter jusqu'à l'avis** | B8, revendication 1 (**source**) ; arXiv 2612.12666 est de cette famille d'idées (**inférence**) |
| Textures : NTBC d'AMD | non cherché | **à écarter** | B6 (**source**) |
| Textures : BCn/ASTC avec RDO, sans réseau | non cherché | **libre (provisoire)** | aucun brevet trouvé sur ce chemin ; **non vérifié** (RDO classique) |
| Décalques : un seul niveau de grille | à éviter la subdivision hiérarchique | **inchangé** ; revendication 1 lue | B5 est limitée à un jeu multijoueur sur serveur (**source**) ; la continuation 2024/0408486 garde cette limite dans sa revendication 1 (**source**) ; **à ne pas dériver une cellule fine d'une cellule grossière** (inférence) |
| Tampon de visibilité, interpolation différée | libre | **libre (provisoire) ; à surveiller** | B14 (demande d'AMD) décrit un ombrage différé des attributs dans un contexte de tuiles matérielles ; revendication 1 liée au processeur graphique à tuiles (**source**) ; **non tranché** pour du calcul |
| Ombrage découplé dans l'espace objet, atlas d'ombrage mis en cache | non cherché | **à éviter** | B15 : un système à plusieurs étages (**source**, description) ; nous n'écrivons ni cache de texels d'ombrage ni plusieurs images de travail partagé ; FastAtlas et Amulet (arXiv) ne sont donc pas retenus |
| LTC, sheen LTC | non tranché | **non tranché ; aucun brevet trouvé** (une recherche) | **non vérifié** |
| OIT (WBOIT, MBOIT, AVBOIT) | libre (provisoire) | **inchangé** ; aucune recherche nouvelle ne renverse | une recherche de plus (2026-12-18), aucun brevet d'Activision sur AVBOIT trouvé : **non vérifié** |
| Matières : OpenPBR, EON, four blanc | non cherché | **non cherché** | |

## 4. Ce que cela change dans les recommandations

1. **`014-… § 3` et T-RND-14.** Geler le chemin « à la charge » et tout codec neuronal. Garder BCn/ASTC avec RDO. Le codec reste « réservé dans le conteneur » (DEC-167). Deux des brevets sont accordés les 17 et 24 novembre 2026 : l'étude du 18 novembre ne pouvait pas tous les connaître.
2. **Plafonds de lumières par tuile ou par cellule.** Définir le plafond en **nombre de lumières réglable** (EX-4, EX-16). Ne jamais écrire « sous-ensemble dimensionné d'après la taille d'un cache » dans un design, un commentaire ou un nom. Faire lire B2 par le conseil avant l'écriture du code de plafond (voir question 3).
3. **Pas de liste de lumières visibles reprojetée** ; pas de lot de lumières rangé par case ; pas de réservoir (DEC-149).
4. **Décalques.** Garder la règle de DEC-199. Ajouter : la grille de décalques est construite **directement** à la résolution fine, même si la grille des lumières a deux niveaux.
5. **Ombrage découplé.** Aucun cache d'ombrage en espace objet ou en espace texture dans le plan de P3.

## 5. Ce qui reste à faire lire ou à chercher

À faire lire par le conseil en brevets :

1. **US 12,361,633** (B2) : revendication 1 sans facteur aléatoire ; question : une liste de tuile en mémoire partagée avec capacité fixe la touche-t-elle ?
2. **US 12,299,801** (B4) : revendication 1 lue ; question : la répartition par sous-tuile (DFTS) échappe-t-elle à « tirer un second ensemble dans le premier » ?
3. **US 12,802,279, US 12,810,486, US 12,777,173** et les demandes d'Arm : seulement si le mainteneur veut un jour un codec neuronal.
4. **US 2024/0412442** (B14) et **US 12,154,208** (B15) : titulaire de B15 et revendications à lire.

À chercher (budget non utilisé) : brevets d'Epic Games sur le tri par bacs de matières, la classification de tuiles, MegaLights et Substrate ; brevets sur la conservation d'énergie (EON, multi-diffusion) ; brevets Sony et Microsoft sur le taux de nuançage en calcul.

## 6. Bancs de préparation proposés

Aucun banc ne prouve la légalité. Ils départagent des solutions.

| Banc | Mesure | Sert à |
|------|--------|--------|
| B-lum-2 (013, 014 § 7) | ms, erreur, stabilité, mémoire | choisir entre boucle exacte, sous-tuiles brouillées, tête/queue, arbre ; **les variantes les plus proches des brevets sont mesurées en dernier** |
| B-textures (014 § 7) | octets, FLIP | montrer qu'un chemin BCn/ASTC avec RDO suffit sans codec neuronal |

## 7. Ce qui n'est pas vérifié

- Les revendications autres que la première, pour presque tous les brevets du tableau.
- Titulaires de B2, B13, B15, B16 : déduits ou non lus.
- Statut d'octroi de B9, B10, B11, B13 (demandes publiées).
- Échéances : calculées sans ajustement ; celle d'AMD vient de CapEdge.
- Aucun brevet d'Epic Games, d'Unity ou de Sony n'a été cherché.
- L'index de recherche peut manquer des brevets : l'absence de résultat n'est pas une preuve.
- **Pas un avis juridique.**

## 8. Questions pour le mainteneur (recommandation en premier)

1. **Textures neuronales : geler le chemin « à la charge » de T-RND-14 ?** *Oui, jusqu'à l'avis du conseil.* Autre : le garder en module éteint, écrit.
2. **Les décalques se rangent-ils directement dans une grille fine, même si les lumières ont deux niveaux ?** *Oui.* Autre : un niveau pour tout.
3. **Ajouter US 12,361,633 et US 12,299,801 à la liste du conseil, avant le design de l'éclairage ?** *Oui.* Autre : écrire sans lecture, plafond en nombre de lumières.

## 9. Sources

Liens : `https://image-ppubs.uspto.gov/dirsearch-public/print/downloadPdf/<numéro>` (numéro sans virgules ni espaces), lus par extraits d'index le 2026-12-18.

- [B1] US 11,663,773 B2 ; [B2] US 12,361,633 B2 ; [B3] US 9,659,404 B2 (aussi https://patents.google.com/patent/US9659404B2/en) ; [B4] US 12,299,801 B2 ; [B5] US 12,064,688 B2 et US 2024/0408486 A1 ; [B6] US 12,777,173 B2 (CapEdge : https://capedge.com/company/2488/patents/12777173) ; [B7] US 12,802,279 B2 et US 2024/0378792 A1 ; [B8] US 12,810,486 B2 et US 2024/0257405 A1 ; [B9] US 2024/0378759 A1 ; [B10] US 2025/0278885 A1 ; [B11] US 2025/0278864 A1 ; [B12] US 10,930,020 B2 ; [B13] US 2026/0212581 A1 ; [B14] US 2024/0412442 A1 ; [B15] US 12,154,208 B2 ; [B16] US 11,922,556 B2.
- Faux amis : US 9,087,410 ; US 9,286,649 ; US 12,079,897 ; US 11,869,115 ; US 10,672,182.
- Études du dépôt : `003-…`, `004-…`, `P10-rendu-avance/022-eclairage-global/002-etudes-etude-brevets-lumiere.md`, `P6-…/026-particules/002-…`.
