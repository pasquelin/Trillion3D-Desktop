# Étude de recherche : ombres classiques, ciel, nuages, brouillard, transparence et image finale (état de l'art au 2026-12-18)

| | |
|---|---|
| **Sujet** | ombres classiques (cascades, lumières locales, cache, filtrage, contact), ciel et atmosphère, nuages volumétriques, brouillard, transparence, image finale (exposition, tonalité, bloom, sortie HDR) |
| **Spec couverte** | `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/001-etude-reference.md` |
| **Chantier** | P3 (designs `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`) |
| **Étude écrite par** | agent de recherche (DEC-140, DEC-323) |
| **Date** | 2026-12-18 |
| **Statut** | brouillon pour les architectes et pour le mainteneur ; ni design, ni spec, ni code |
| **Budget** | environ 55 recherches web, environ 25 pages lues, 13 pages de brevets lues (revendication 1) |

## Parties du document

Le texte de ce document est rangé en parties ; ce fichier garde l'en-tête, la synthèse et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [003-etudes-etude-ombres-ciel-et-image-ombres-classiques.md](003-etudes-etude-ombres-ciel-et-image-ombres-classiques.md) | 157 | 1. Périmètre et renvois … 11. À la mode, mais ne convient pas : cascades, cache, filtrage, lumières locales, contact, translucides, loin |
| [004-etudes-etude-ombres-ciel-et-image-ciel-atmosphere-et-nuages.md](004-etudes-etude-ombres-ciel-et-image-ciel-atmosphere-et-nuages.md) | 192 | 1. Périmètre … 6. Nuages : modèles, chiffres, lune et étoiles, lumière du ciel, nuages |
| [005-etudes-etude-ombres-ciel-et-image-brouillard-et-transparence.md](005-etudes-etude-ombres-ciel-et-image-brouillard-et-transparence.md) | 137 | 1. Périmètre … 6. À la mode, mais ne convient pas : froxels, historique, transparence |
| [006-etudes-etude-ombres-ciel-et-image-image-finale.md](006-etudes-etude-ombres-ciel-et-image-image-finale.md) | 127 | 1. Périmètre … 9. À la mode, mais ne convient pas : HDR, courbe, exposition, bloom, bruit |
| [007-etudes-etude-ombres-ciel-et-image-brevets-bancs-et-non-verifie.md](007-etudes-etude-ombres-ciel-et-image-brevets-bancs-et-non-verifie.md) | 149 | 1. Brevets lus … 6. Sources : brevets, licences, bancs, non vérifié, sources |

**Les marques.** Chaque affirmation porte **source** (page ou papier nommé, daté dans la partie 5), **inférence** (mon raisonnement pour notre moteur) ou **non vérifié**. Aucun chiffre n'est une mesure de notre moteur. Les chiffres d'Unreal viennent de la lecture de son source dans `001` (calculs sur les formats), jamais d'une mesure. Unreal est le concurrent à battre, jamais un modèle (DEC-323, DEC-071).

## 1. Ce que le mainteneur a décidé, et la question que l'étude tranche

- **DEC-160** : toutes les lumières portent une ombre, à coût plafonné : atlas à cache, puis rayon stochastique sous budget ; ombre de contact en repli ; pages virtuelles pour le soleil et un nombre borné de lumières.
- **DEC-294** (sept choix) : (1) budget en temps et réserve de mémoire pour les ombres, repli ordonné ; (2) méthode d'ombre par lumière et par distance ; (3) soleil, ciel, nuages immobiles = aucune passe, seuil réglable ; (4) plusieurs couches de nuages, valeurs par niveau, historique rejeté si trop rapide ; (5) exposition connue sur la carte, sans relecture en retard, banc de saut de lumière ; (6) HDR lu sur l'écran, blanc du papier réglable ; (7) précalcul par la même interface.
- **DEC-163** : base de tonalité neutre à table 3D plus deux courbes prêtes dont une adaptée à la crête ; flou de mouvement, profondeur de champ, grain, éclats en modules éteints ; exposition, bloom et tonalité actifs ; aucun rejet d'historique par moyenne ± écart-type.
- **DEC-161, DEC-199** : un conseil en brevets relit les ombres (avant P10), les effets visuels et la transparence à voxels adaptatifs ; WBOIT est le repli (T-NON-34).
- **DEC-146 (2), DEC-149, DEC-148, DEC-071, DEC-313, DEC-323** : Voie lactée à nous ; pas de famille ReSTIR ; toutes les plateformes à égalité ; rien de l'app de référence ; recherche d'état de l'art à chaque design ; Unreal comme concurrent.
- Le point (3) « Moteur de ciel » de DEC-138 : atmosphère à diffusion multiple, perspective aérienne, nuages, heure du jour, soleil, lune, étoiles, brouillard, météo ; rien recalculé quand le ciel ne change pas.

**La question que l'étude tranche.** Pour ces six sujets, quelles techniques battent Unreal sur le temps d'image, la mémoire, la beauté et le « rien recalculé », sans refaire `025`, `032`, `015`, `014` ? Et quels brevets touchent ces techniques ?

## 2. Les huit techniques qui battent Unreal

| # | Technique | Gain attendu (calcul ou inférence, jamais mesure) | Source | Marque | Partie |
|---|-----------|----------------------------------------------------|--------|--------|--------|
| 1 | **Gel total à l'arrêt** : cache de cascade allumé d'office à défilement, région sale par lumière, grille de lumière des nuages, froxels convergés, exposition | zéro passe d'ombre, de ciel et de nuage quand rien ne change. Unreal redessine les cascades, recalcule les tables du ciel, trace 1/16 des pixels des nuages et recalcule la grille de brouillard à chaque image (`001 §4.10`) | `001`, [S2], [S14], [S24] | inférence | 1, 2, 3 |
| 2 | **Nuages : grille de lumière en voxels + saut du vide par champ de distance + profils 2,5D pour le ciel lointain** | de 80 échantillons d'ombre par pas à 2 ou 3 : environ 25 à 40 fois moins ; mémoire 0,54 Mo (2,5D) contre 25,2 Mo (voxels) par paysage ; PS5, 960 × 540, vue du sol : 10 → 2,2 ms dans la scène de Guerrilla | [S14] (notes de tiers) | **source secondaire** ; gain pour nous : inférence | 2 |
| 3 | **Ciel : transmittance du soleil par pixel et en couleur, tables étalées, Mie par la théorie, perspective aérienne non linéaire, un seul milieu pour tout voile** | pas de pic à 3,5 ms lors d'un changement de milieu (3,50 → 0,22 ms par image sur Xbox One, 2016) ; couchers de soleil par altitude ; étoiles et lune rougies par l'air ; poussières et planètes | [S2], [S6], [S7] | source (principes) ; inférence (gain pour nous) | 2 |
| 4 | **Ombres : budget par priorité non uniforme, pénombre en unités du monde, contact Bend pleine résolution** | coût plafonné sans le facteur commun du brevet d'Activision ; pénombre stable d'une tranche à l'autre ; plus de scintillement de contact à l'arrêt | [S22], [S24], [P1] | inférence ; avis du conseil | 1, 5 |
| 5 | **HDR : crête lue à chaque image + courbe de sortie à crête paramétrée + exposition dans un tampon GPU** | crête vraie contre deux crêtes figées (1 000 et 2 000 nits) ; aucune copie vers le processeur (jusqu'à 4 en attente chez Unreal) ; retard réduit à une image sur la marge de plage | [S31], [S32] | source (API, idée) ; inférence (conception) | 4 |
| 6 | **Brouillard : un seul volume de froxels pour brouillard, perspective aérienne, volumes locaux ; grille de l'ordre de 160 × 90 × 64** | environ 7,4 Mo par volume contre environ 33 Mo (calcul sur le même format) ; un seul voile lointain ; historique sans écart-type | [S19], `001 §4.7` | inférence (calcul) ; qualité à mesurer | 3 |
| 7 | **Transparence : mémoire de tuile exacte sur GPU à tuiles, WBOIT ailleurs ; brouillard et ombres lus par pixel** | ordre exact sans mémoire globale sur Apple ; plus de brouillard par sommet | [S37], `015 §2.11` | source (existence) ; gain à mesurer | 3 |
| 8 | **Bloom pyramidal à poids normalisés, bruit de lissage bleu CC0** | moins de bande passante qu'une chaîne de six gaussiennes à 25 à 100 % de l'écran ; pas de bandes | [S33], [S35] | inférence | 4 |

**Pourquoi des techniques à la mode ne conviennent pas** (détail dans chaque partie) : nuages relumés par réseau de neurones (PSNR de 22 dB, 3,7 ms) ; inférence neuronale du transport de lumière (RTX 5090) ; cartes d'ombre échantillonnées par réservoirs (DEC-149) ; RTX HDR (conversion SDR vers HDR après coup) ; marche uniforme à travers brouillard et nuages (aucun gel possible).

## 3. Ce qui relève d'un autre sujet

| Sujet | Où | Ce que cette étude en retient |
|-------|----|-------------------------------|
| Ombres virtuelles, pages, atomiques 32 bits, atlas HypeHype, SDSM, débruiteurs, rayons, champ de distance, cheveux, foule de lumières, grands mondes | `P10-rendu-avance/025-ombres-detaillees/003-…` et `004-…` | rien refait ; trois papiers de 2026 et trois brevets ajoutés |
| Image temporelle, agrandissement, flou de mouvement, profondeur de champ, bloom pyramidal, histogramme, courbes de tonalité, grain, éclats, budget 8,33 ms | `P3-…/032-image-temporelle-et-montee-en-resolution/` | rien refait ; HDR, courbe à crête, exposition sans CPU ajoutés |
| Brevets du rendu (images extrapolées, cartes virtuelles, matières, transparence) | `P3-…/015-eclairage-et-matieres/002-…` à `004-…` | verdicts conservés ; P2 semble de la même famille que la demande Warner notée en §4.2 de `015/003` (inférence : même intitulé et même résumé) |
| Matières, transparence sans ordre, brouillard local, tuiles de lumières | `015/007-…` §2.11 et §2.13 | conclusion reprise sans la refaire |
| Rendu de la scène, premier cadre | `P3-…/014-rendu-de-la-scene/` | aucun doublon |
| Particules, fumée, météo | `P6-…/026-particules/` | météo **non cherchée** |
| Lumière indirecte (le ciel comme source) | `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (P3), `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` (P10) | seulement le seuil de recapture |

## 4. Brevets : le résumé

Détail, revendications et dates : partie 5 §1. **Pas d'avis juridique.** Je n'ai lu que la revendication 1.

| Id | Brevet | Touche | Gravité (inférence) |
|----|--------|--------|---------------------|
| P1 | US 12,746,467 B2, Activision, accordé 2026-09-29 : facteur d'échelle **commun** appliqué aux cartes d'ombre de toutes les lumières quand le total dépasse un pourcentage de la mémoire | DEC-294 (1) | **haute** si le repli est un facteur commun ; basse s'il est ordonné par lumière |
| P2 | US 12,315,068 B2, Warner Bros, accordé 2025-05-27 : cartes à résolutions différentes par lumière, **comprimées par quantification**, lues par un groupe de fils par tuiles | atlas de DEC-160 | **moyenne**, à faire lire |
| P3 | US 11,810,241 B2, Electronic Arts, accordé 2023-11-07 : carte d'ombre, puis **rayon seulement aux pixels de bord proches d'un occulteur** | ombres hybrides, contact | **moyenne**, à faire lire |
| P4 | US 11,308,684 B2, NVIDIA : exposition par **posemètres virtuels tracés par rayons** | exposition | basse (nous n'en faisons pas) |
| P5 | US 9,582,929 B2, Confetti : accumulation de profondeur pondérée par trois formules données | nuages, transparence | basse |
| P6, P7 | Sony, demandes publiées 2026-02-04 : **agrandir une grille de froxels par interpolation**, ou par réseau | brouillard | basse à moyenne (demandes) |

**Règle de travail** (inférence, en attendant le conseil) : le design évite ces voies. Il ne prend pas pour acquis que le brevet est valide, ni qu'il couvre notre variante.

## 5. Ce que les designs doivent prévoir

**`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`** (P3)
- Cache de cascade **allumé d'office**, défilement par texels entiers, compteur de version, région sale par lumière (partie 1 §3, §5).
- Budget d'ombres : repli **ordonné par lumière**, jamais un facteur commun (P1) ; réserve de mémoire et budget de temps (DEC-294 (1)).
- Pénombre en unités du monde ; ombres moments candidates pour le lointain ; ombre de contact stable (Bend, Apache-2.0) ; transmittance colorée des translucides.
- Éviter les voies de P2 et P3 jusqu'à l'avis du conseil.

**`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`** (P3)
- **Un milieu** décrit atmosphère, brouillard de hauteur et volumes locaux ; tables du milieu versionnées et étalées sur plusieurs images ; tables de vue refaites seulement au-delà d'un seuil (DEC-294 (3)).
- Transmittance du soleil **par pixel**, **en trois canaux** ; perspective aérienne non linéaire ; phases tabulées par Mie en option de réalisme.
- Lune, étoiles, Voie lactée composées derrière l'atmosphère avec cette transmittance. **Licence des données avant tout choix** (Q3).
- Nuages : plusieurs couches ; 2,5D pour le lointain, voxels et grille de lumière pour les nuages « héros » (Q2) ; valeurs par niveau ; gel à l'arrêt.
- On écrit à partir de l'**article** de Hillaire (2020), jamais du code d'Epic (DEC-071) ; le code de Bruneton (BSD-3) est admissible.

**`docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`** (P3)
- **Écart avec DEC-294 (6)** : sur Mac, le blanc du papier est celui du système et la crête est une **marge relative**. Le réglage du moteur n'y est qu'un gain relatif. Le design décrit la crête en nits (Windows) et en marge (Mac). Une **courbe de sortie analytique** (crête en paramètre) s'ajoute à la table d'étalonnage stable.
- Exposition dans un tampon GPU lu par l'éclairage ; valeur a priori par ciel et sondes ; l'image affichée n'a aucun retard, la marge de plage en a au plus un. **Écart avec `EX-15` de `001`** : « sans retard sur les historiques » est tenu pour l'image affichée ; une image de retard sur la marge de plage reste.
- Bloom pyramidal normalisé ; bruit bleu après l'agrandisseur.
- Transparence : mémoire de tuile exacte sur GPU à tuiles, WBOIT en repli ; brouillard et ombres lus par pixel.

**Aux designs voisins.** Présentation de P2 (`presentation-et-latence`) : une requête par écran de la crête (marge EDR sur Mac, luminance maximale et blanc SDR sur Windows) avec notification de changement. **inférence** : la capacité `set_hdr_metadata` existe déjà (P2) ; la lecture de la crête n'a pas été trouvée dans mes lectures de P2.

## 6. Où le reste se range

| Chantier | Contenu |
|----------|---------|
| P2 | lecture de la crête et du blanc SDR par écran ; changement d'écran en cours de jeu |
| P3 (`032`) | agrandisseur, flou, profondeur de champ, bloom, courbes, grain |
| P3 (`024`) | ce dossier : ombres classiques, ciel, nuages, brouillard, transparence, image finale |
| P4 | cuisson des tables et des bruits à nous ; données d'étoiles après lecture de licence |
| P6 | météo, fumée, pluie ; éphéméride si elle n'est pas dans `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` |
| P10 | ombres virtuelles, foule de lumières, rendu de référence (jackknife, `T-RND-18`) |

## 7. Questions pour le mainteneur

**Q1 — Faut-il étendre la lecture des brevets (DEC-161, DEC-199) aux ombres classiques, au brouillard, aux nuages et à l'exposition de P3 ?**
A (recommandé) : oui ; le conseil lit P1 à P7 (partie 5 §1) avant `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md` et `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` ; le design évite les voies listées en attendant.
B : non ; on suit seulement les voies d'évitement de l'étude, sans lecture.

**Q2 — Quelle représentation des nuages en P3 ?** (DEC-294 (4) fixe plusieurs couches et des valeurs par niveau, pas la représentation.)
A (recommandé) : couches 2,5D pour le ciel lointain ; voxels avec champ de distance et grille de lumière pour les nuages « héros » aux niveaux hauts ; bruit et données à nous.
B : 2,5D seul en P3 ; voxels en P10.

**Q3 — Quelle règle pour les licences des données du ciel (étoiles, Voie lactée, coefficients) ?**
A (recommandé) : n'accepter que des données dont la licence est lue et admise par le conseil (ni « non commercial », ni « partage à l'identique ») ; en attendant, étoiles et Voie lactée procédurales et à nous (DEC-146 (2)).
B : accepter « partage à l'identique » pour les données seules, pas pour le code.

## 8. Ce qui n'est pas vérifié

Détail : partie 5 §5. Les points qui pèsent le plus :
- L'article de Hillaire (2020), les diapositives de Nubis³ et de Gran Turismo 7 n'ont pas été lus (PDF illisibles). Les chiffres de Nubis³ sont de seconde main.
- Aucun coût en ms de l'ombre de contact de Bend, des ombres moments, du bloom pyramidal sur la machine de mesure.
- Les licences de Prague (données), de GT7 (code), de Gaia et de la NASA (étoiles), des masques de bruit spatio-temporels.
- Les revendications 2 et suivantes de tous les brevets ; l'état juridique de tous ; les brevets de Dolby, de cascades et de nuages.
- Éphéméride, météo, exposition locale, HDR hors macOS : non cherchés ou non vérifiés.
- Aucun banc lancé. Les bancs `B-oci-1` à `B-oci-12` sont à écrire avant de choisir (partie 5 §4).
