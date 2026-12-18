# Étude R&D — Interface en jeu : mise à jour de l'état de l'art du 2026-12-18

| | |
|---|---|
| **Sujet** | menus, HUD, panneaux dans le monde, texte et polices, mise en page, manette, focus, accessibilité, sous-titres, liaison avec l'état du jeu, localisation |
| **Dossier** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/` |
| **Entrées** | `024-etude-reference.md` (§ 14, § 18, § 19.7) ; études `025` à `037` ; `crates/t3dd_controls/` ; `crates/t3dd_input/` ; design de l'éditeur `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/` (sommaire, partie 010) |
| **Décisions** | DEC-191, DEC-313, DEC-323, DEC-329, DEC-332, DEC-343, DEC-352, DEC-356 |
| **Date** | 2026-12-18 |
| **Statut** | écrite, à relire ; complète les études `025` à `027` du 2026-11-18, sans les modifier |
| **Budget** | 14 recherches web, plus environ 45 lectures directes (registre des crates, dépôts, docs.rs, Google Patents, pages de normes). Les lectures directes ne comptent pas dans la limite de l'outil |

**Marques.** [source : page, date] = lu ce jour. [inférence] = mon raisonnement. [non vérifié] = lu ailleurs, de mémoire ou non relu.

**Règle de nom.** Le contrôle de vocabulaire interdit le nom de l'app de référence, même dans un lien. Cette étude la nomme « l'app de référence ». Ses pages sont citées par titre et par date, sans lien. Ses widgets sont nommés par leur rôle.

**Règle de chantier.** Aucun numéro de chantier à lettre. L'interface en jeu est le chantier P6, dossier 016. L'éditeur est le chantier P3.

---

## 1. Ce qui change depuis les études du 2026-11-18

| Point | Avant (025–027) | Maintenant [source] |
|---|---|---|
| Parley | 0.13.0, 2026-11-12 | **0.14.0, 2026-12-02**. Nouveau : recomposition des glyphes aux bords de ligne, coupure possible dans une ligature, réordonnancement bidi après la coupure, `unicode_range` dans Fontique. Version minimale de Rust : 1.96 [source : CHANGELOG de Parley, 2026-12-02 ; registre, 2026-12-18] |
| Taffy | 0.15.1 | **0.17.0, 2026-12-16**. Ajoute la disposition « grille en voies » (ex-« masonry »), derrière une option. Corrige plusieurs cas de flexbox et de flottants [source : CHANGELOG de Taffy] |
| Taffy et le cache | « le README ne parle pas de recalcul partiel » | L'API porte `mark_dirty`, un arbre à cache (`CacheTree`), `compute_layout_with_measure` et `enable_rounding` / `disable_rounding` [source : docs.rs `TaffyTree` 0.17.0, 2026-12-18]. Le recalcul partiel existe donc dans la bibliothèque |
| HarfRust | « à moins de 25 % de HarfBuzz » | Le README dit : « performances proches sur les textes latins courants ; aucun pourcentage ne vaut pour toutes les polices et écritures ». **Retirer le chiffre de 25 %** [source : README de HarfRust, lu 2026-12-18] |
| Slug | brevet versé le 2026-03-17 ; licence des shaders « MIT » | Dépôt de référence créé le 2026-03-13. Le vertex shader porte `MIT OR Apache-2.0`, le pixel shader « licence MIT », et GitHub affiche Apache-2.0 : licences permissives dans tous les cas. Le README **exige un crédit** dans tout logiciel distribué [source : dépôt EricLengyel/Slug, lu 2026-12-18] |
| HarfBuzz GPU | PR fusionnée, licence non lue | Bibliothèque `libharfbuzz-gpu` livrée en 14.0.0 (2026-04-01) ; anti-crénelage des petites tailles en 14.1.0 ; rendu des glyphes en couleur en 14.2.0 (2026-04-20) ; « API prête à se stabiliser » ; dernière version 15.2.0, avec budgets de travail de rendu. Licence « Old MIT » [source : notes de version HarfBuzz ; COPYING] |
| Brevet Loop-Blinn | expiration lue dans un fil de forum | US 7 564 459 B2 : **expiré le 2026-03-25** selon Google Patents [source : page du brevet, 2026-12-18] |
| Masonry / Xilem | 0.4 | **0.5.0, 2026-12-03** : sous-fenêtres (menus, bulles), cascade de propriétés, nouvelle mise en page proche de CSS, tests d'image avec `vello_cpu` [source : blog Linebender, 2026-12-03] |
| Vello | 0.12.0 ; `vello_gpu` 0.4 | `vello` 0.12.1 (2026-12-07), `vello_cpu` 0.5.0, `vello_gpu` 0.5.0, `glifo` 0.6.0 ; `vello_hybrid` 0.2.0 (2026-08-07) [source : registre, 2026-12-18] |
| AccessKit | adaptateurs, web « prévu » | `accesskit_winit` 0.34.3 (2026-12-06) ; Android 0.10.0 ; iOS 0.3.0 (saisie de texte, 2026-12-06) ; **sous-arbres greffés** depuis 0.23.0 (2026-01-15) [source : versions et PR 655 d'AccessKit] |
| egui | 0.37 | 0.38.1 (2026-12-15) ; coût de l'arbre accessible mesuré (§ 5) [source : registre ; issue 9054, 2026-12-07] |
| Noesis | non lu | 4.0 (2026-08-16), outil « Noesis Studio » ; 3.2.13 (2026-04-27) [source : notes de version Noesis] |
| Unity | 6.6 | 6.7 : « couvre la plupart des usages d'interface de jeu » ; `PanelRenderer` pour l'interface dans la scène (depuis 6.5) [source : fil « State of UI Toolkit in Unity 6.7 », 2026-09-16] |

---

## 2. Ce que le dépôt a déjà (rien à refaire)

| Fait dans le dépôt | Conséquence pour cette étude |
|---|---|
| `t3dd_controls` : tous les composants de l'éditeur (champ, liste, arbre, table, menu, onglets…), texte par Parley + HarfRust + Skrifa, cache de lignes et de glyphes au quart de pixel, SDF de boîtes arrondies et d'ombres sur CPU (`widgets/paint.rs`) [source : lecture de `crates/t3dd_controls/src/`] | Aucune recommandation ne réécrit un composant. Les écarts sont dits comme « étendre » |
| `t3dd_controls::widgets::table` : en-tête qui trie (trois états), colonnes qui tombent quand le tableau est étroit, lignes visibles seulement | EX-44 : il manque tri secondaire, quatre modes de largeur, menu des colonnes, mémoire des largeurs [source : lecture de `table.rs`] |
| `t3dd_input` : anneaux par producteur, enregistrements datés (`EventTime`), tableau d'état, injection | Q-20 et EX-33 : la date existe déjà par événement [source : lecture de `ring.rs`] |
| `t3dd_ui` : vide, en attente du design | Rien n'est écrit pour la mise en page, le focus ou le dessin |
| `Cargo.toml` : `parley = "=0.13.0"`, `skrifa = "=0.49.0"`, `winit 0.30.13`, `wgpu 30`, Rust 1.100 | Parley 0.14 exige Rust 1.96 : le dépôt est au-dessus. Parley 0.14 dépend de Skrifa 0.50, HarfRust 0.16.1 et ICU4X 2.4 : **monter Parley et Skrifa ensemble** [source : `Cargo.toml` de Parley 0.14.0 ; registre] |

---

## 3. État de l'art, sujet par sujet

### 3.1 Bibliothèques d'interface en Rust

| Projet | Version, date | Licence | Verdict pour nous [source : registre, 2026-12-18] |
|---|---|---|---|
| Parley + Fontique + HarfRust + Skrifa | 0.14.0 / 0.14.0 / 0.16.2 / 0.50.0 | Apache-2.0 OU MIT ; MIT | **Retenu**, déjà employé |
| Taffy | 0.17.0 | MIT | **Retenu** derrière nos types |
| Masonry / Xilem | 0.5.0 (2026-12-03) | Apache-2.0 | Référence d'architecture (passes séparées, sous-fenêtres). Pas une dépendance : versions 0.x, bascule à winit 0.31 en cours [source : suivi 1874 de Xilem, 2026-11-25] |
| egui | 0.38.1 | MIT OU Apache-2.0 | Mode immédiat : exclu du chemin du jeu (EX-1). Voir le coût d'accessibilité en § 5 |
| Iced | 0.14.0 (2025-12-07) | MIT | Pas de version depuis un an ; écarté |
| GPUI (Zed) | 0.3.0 (2026-12-09) | Apache-2.0 | Bon pour un éditeur de texte. Son rendu 2D « n'a pas tous les dégradés, mélanges et filtres » d'après Raph Levien [source : blog Linebender, 2026-11-21]. Écarté |
| Bevy UI | 0.20.1 (2026-10-28) | MIT OU Apache-2.0 | Même pile que nous (Taffy, Parley, AccessKit) : confirme le choix [source : étude `026`, relevé des dépendances du 2026-11-18, non refait ce jour] |
| Slint | 1.19.1 (2026-11-24) | GPL-3.0 OU licence maison OU commerciale | **Exclu** (DEC-061) |
| Blitz | 0.3.0-beta.8 (2026-12-17) | MIT OU Apache-2.0, mais dépend de `stylo` (MPL-2.0) | **Exclu** (DEC-061) [source : registre] |
| Clay | 0.4.0 (2025-06-03) | licence « non standard » | Écarté |
| Floem, Makepad | 0.2.0 (2024-11) ; 1.0.0 (2025-05) | MIT ; MIT OU Apache-2.0 | Pas de version récente ; écartés |

Avis de Raph Levien, 2026-11-21 : Parley et AccessKit « sont résolus » ; le mode immédiat passe mal à l'échelle ; un arbre accessible reconstruit à chaque image annule le gain du mode immédiat [source : blog Linebender « Advice for the next 100 Rust GUIs »].

**Battre l'app de référence.** Son cadre de bas niveau pose en principe : « préférer le sondage à la notification » et « les écrans larges ont des machines puissantes » [source : page « architecture du cadre d'interface », notes de l'app, 5.8]. Nous posons l'inverse : abonnement, drapeau sale, coût nul au repos. Gain attendu : EX-1 et EX-2, à mesurer.

### 3.2 Moteurs d'interface du commerce

| Produit | État | Ce qu'il fait bien | Pourquoi pas pour nous |
|---|---|---|---|
| Noesis 4.0 | C++, propriétaire ; XAML | Anticrénelage PPAA (contours étirés, plus rapide que MSAA selon l'éditeur) ; flou et ombre en un passage après un flou gaussien réduit/agrandi ; images Rive [source : doc Noesis, 2026-07-03 et 2026-08-08] | Fermé, pas en Rust, dépendance au kit des consoles |
| Coherent Gameface | C++, propriétaire ; HTML5 et JavaScript | Outil connu des studios [non vérifié : détails 2026 non relus] | Fermé, JavaScript |
| RmlUi 6.3 | C++ ; sorti 2026-08-22 ; variables RCSS, requêtes de média | Thèmes par variables [source : notes de version, 2026-08-22] | Pas en Rust. Licence non relue [non vérifié] |
| Unity UI Toolkit 6.7 | propriétaire | Maillage mis à jour par parties (jusqu'à ×3 selon la plateforme), styles hors du tas géré, texte sans allocation [source : fils Unity, 2026-04-15 et 2026-09-16] | Fermé. Notre barre : zéro allocation, prouvée par test |

**Battre l'app de référence.** Les moteurs du commerce gardent un maillage par panneau et le mettent à jour par parties. Nous gardons des instances par tuile sale, sans maillage généré sur le CPU (EX-6).

### 3.3 Texte : formes, polices, écritures

**Formation (shaping).** Parley 0.14 recompose les glyphes aux bords d'une ligne. Une coupure dans une ligature « fi » donne deux glyphes. L'arabe garde ses formes liées. Aucune césure automatique pour l'instant [source : CHANGELOG de Parley 0.14.0]. L'app de référence garde, pour le latin, un crénage seul sans ligatures (GUI-F53, § 18.5 de `024`).

**Rendu des glyphes en courbes exactes (Slug).**
- Le brevet US 10 373 352 est versé au domaine public depuis le 2026-03-17 [source : terathon.com, 2026-03-17].
- Les shaders de référence sont publics : deux textures (courbes RGBA16F ; bandes RG16U), dilatation dynamique d'un demi-pixel au sommet [source : dépôt Slug, README].
- HarfBuzz 14 fournit un encodeur de contours et des shaders en GLSL, WGSL, MSL et HLSL. Le shader MSL sert la machine de mesure (Metal) [source : notes HarfBuzz 14.0.0, 2026-04-01].
- Limites connues du codeur de couleur : au plus 32 767 opérations, groupes imbriqués sur 4 niveaux au plus [source : notes HarfBuzz 14.2.0, 2026-04-20].
- Une démonstration publique rend un éditeur de texte sans aucun bitmap de glyphe, dans un navigateur [source : filipkunc.com, 2026-06-10]. Aucun chiffre de coût lu.
- **Piège.** Pas de hinting : le texte de 12 à 16 px sur un écran de 100 à 140 ppp peut paraître plus mou qu'un atlas calé [inférence]. D'où le chemin à deux voies de DEC-191.

**Écritures sans espaces, langue et justification.** `icu_segmenter` 2.4.0 prend une langue de contenu pour les coupures de ligne (`content_locale`), une sévérité et une option de mot [source : docs.rs, 2026-12-18]. Parley 0.14 expose `Alignment::Justify` [source : docs.rs]. Le comportement de la justification n'est pas relu [non vérifié].

**Battre l'app de référence.**
- Elle rastérise les glyphes sur le fil de jeu et vide tout l'atlas quand il déborde (GUI-F9, CL-8). Nous formons le texte sur tâche de fond ; un glyphe absent se dessine d'abord en courbes ; un atlas plein n'invalide rien. Gain : zéro accroc au premier affichage [inférence, à mesurer par `prep-ui-texte`].
- Elle choisit la formation complète par une liste de plages écrite à la main (GUI-F53). Nous formons toujours en complet (EX-35).
- Elle coupe les lignes avec la langue du processus (GUI-F59). Nous passons la langue du texte à `icu_segmenter`.

### 3.4 Mise en page

- Taffy 0.17 suit les spécifications CSS : bloc, flexbox, grille, flottants. Il note ses écarts dans `docs/spec-deviations.md` [source : CHANGELOG 0.17.0].
- Banc publié par Taffy : MacBook Pro M1 Pro de 2021, calcul seul. « huge nested » à 10 000 nœuds et profondeur 4 : 2,6947 ms pour Taffy, 3,2892 ms pour Yoga [source : README de Taffy, lu 2026-12-18]. Ce chiffre est une mise en page **complète** ; le cache de Taffy sert à ne pas la refaire.
- Masonry 0.5 vise « plus près des moteurs CSS » : confirme la voie CSS [source : blog Linebender, 2026-12-03].
- La boucle de répartition d'une pile CSS gèle au moins un élément à chaque tour et sort quand tous sont gelés [source : W3C css-flexbox-1, § 9.7]. Elle se termine donc en au plus *n* tours [inférence].

**Battre l'app de référence.** Elle limite la répartition à cinq passes (GUI-F48), peint avant d'arranger (aucune position réutilisable pour le focus) et lit la taille de l'image précédente (GUI-F49). Taffy : une passe de taille, une passe de position, positions gardées pour le dessin, le choix du pointeur et la navigation (EX-11).

### 3.5 Formes, ombres, découpe

- **Boîte arrondie par coin.** La distance signée d'une boîte à quatre rayons s'écrit en quelques lignes de shader [source : article BestHub, 2022-06-15 ; billet de code, 2026-07-15]. Notre CPU fait déjà ce calcul (`paint.rs`). Version GPU : une instance par boîte.
- **Ombre calculée.** Le produit de deux intégrales gaussiennes d'une boîte a une forme fermée avec une fonction d'erreur approchée ; le code publié est CC0 [source : madebyevan.com, lu 2026-12-18]. Vello dessine déjà un rectangle arrondi flou, avec ombre intérieure depuis 0.12.0 (2026-11-11) [source : notes de Vello].
- **Flou d'arrière-plan.** Noesis le fait par réduction puis agrandissement avec un noyau gaussien [source : notes `RenderDevice` de Noesis, 2026-08-08].
- **Découpe.** Un rectangle aligné se découpe par scissor. Une découpe arrondie se calcule par la même distance signée dans le shader [source : billet de code, 2026-07-15]. **Piège de brevet : voir § 4, ligne US 10 628 995.**

**Battre l'app de référence.** Ses ombres sont des images à neuf cases (GUI-F54) ; ses découpes tournées passent par un pochoir et coupent le groupement (GUI-F50). Nous : une instance d'ombre calculée, une découpe arrondie dans le shader, un seul tirage par état.

### 3.6 Manette, focus, navigation spatiale

- **Normes.** XAG 112 : parcours logique et constant ; l'écran d'accessibilité est le premier écran ; le jeu respecte, dès le lancement, tous les XAG par défaut. XAG 113 : indicateur de focus très visible, jamais hors de l'écran ni sur un élément invisible ; dans une boîte de dialogue, le focus va au premier contrôle et ne peut pas sortir. XAG 107 : toute l'interface se navigue au numérique et à l'analogique, par touches simples non simultanées [source : pages XAG, mises à jour 2026-11-13 ; version 3.2 du 2023-06-08].
- **Norme du web.** « CSS Spatial Navigation Level 1 » reste un brouillon du 2019-11-26 [source : W3C]. Aucune norme ne fixe l'algorithme.
- **App de référence, version 5.8 (2026-06).** Elle corrige la navigation par proximité : la recherche s'arrêtait dès qu'un bord du cône quittait l'écran, et la direction haut avait un mauvais point d'ancrage. Elle ajoute un départage « centre le plus proche » en cas d'égalité [source : notes de version 5.8, section « Slate »]. L'algorithme spatial est donc fragile, même chez elle.
- **Brevets.** Quatre brevets actifs couvrent des variantes de la navigation par direction (§ 4).

**Battre l'app de référence.**
- Un seul score déterministe (distance et angle, centre à centre), des arêtes explicites **rares** (surcharges d'auteur), jamais une carte complète précalculée.
- Un test par propriétés : « aucun élément visible n'est inaccessible », « aucun saut hors écran », « haut puis bas revient » sur des milliers de dispositions tirées au hasard. Gain : les bogues corrigés en 5.8 ne peuvent pas naître [inférence].
- Le focus visible est un composant écrit une fois (DEC-292, DEC-265).

### 3.7 Accessibilité, lecteur d'écran, voix

- **AccessKit** : le toolkit pousse l'arbre en entier une fois, puis des mises à jour incrémentales ; seul l'adaptateur garde l'arbre complet [source : accesskit.dev/how-it-works]. Une mise à jour ne doit contenir que les nœuds neufs ou changés [source : docs.rs `TreeUpdate`].
- **Sous-arbres greffés** (0.23.0, 2026-01-15) : un nœud « greffe » porte un autre arbre ; les actions disent `target_tree`. Cela convient à un panneau du monde ou à une fenêtre d'aide [source : PR 655].
- **Coût mesuré, egui.** Fenêtre de texte de 20 000 lignes, Windows 11, version release, wgpu : 0,2 ms sans client d'accessibilité, **38 ms** avec un client ; image à 6,9 ms contre 60 à 64 ms ; coût linéaire en lignes ; beaucoup d'outils Windows attachent un client sans lecteur d'écran [source : issue 9054 d'egui, 2026-12-07].
- **Godot.** Lecteur d'écran sur Windows, macOS, Linux (4.6) ; Android en cours (PR, 2026-08-12). **Aucune base par défaut** : chaque nœud doit recevoir son nom à la main ; le rôle se déduit du type [source : doc Godot 4.6 ; blog imtoospexy, 2026-08-11]. La PR d'origine lit aussi le haut contraste, la réduction d'animation, la réduction de transparence et l'état du lecteur d'écran [source : PR 76829].
- **XAG 106.** Tout le texte d'interface se lit par le lecteur de la plateforme ou une synthèse vocale. Les listes, onglets, curseurs disent nom, type, état, rang (« Gamma, curseur, 38 %, 6 sur 9 »). Le rang peut se couper. Le jeu lit le réglage de plateforme « Let Games Read to Me » ; s'il ne le lit pas, la narration est active [source : XAG 106 et 112, 2026-11-13].
- **Voix en Rust.** `tts` 0.26.3 date du 2024-07-06 (MIT). `prismer` 0.1.7 (2026-11-20, MIT) enveloppe la bibliothèque C++ « prism » (SAPI, NVDA, JAWS, VoiceOver, speech-dispatcher, Android…). Elle exige C++23 et CMake : cela demande une crate-frontière (DEC-083) [source : registre ; README de `prismer`]. Licence de « prism » non relue [non vérifié].
- **Consoles.** Aucune API de voix publique lue [non vérifié].

**Battre l'app de référence.** Elle n'a aucun fournisseur sous Linux, rien par défaut, reparcourt tout l'arbre à chaque changement de parent (GUI-F42, F44, F47). Nous : AccessKit sur les trois systèmes, rôle et nom **dans le composant** (un composant muet ne se construit pas), mises à jour incrémentales par ligne visible, sous-arbres greffés pour les panneaux, coût zéro sans client. Preuve visée : banc `prep-ui-a11y` avec client attaché.

### 3.8 Sous-titres et légendes

- **XAG 104.** Sous-titres pour toute parole ; nom du locuteur à chaque changement de locuteur ; flèches « < » et « > » pour un locuteur hors champ ; « (à la radio) » ; légendes pour les sons importants, avec direction. La couleur seule ne suffit pas [source : XAG 104, 2026-11-13].
- **Game Accessibility Guidelines.** Texte d'au moins 46 px à 1080p ; fond plein ou semi-opaque, ombre en plus ; 40 caractères par ligne au plus ; 2 lignes (3 au plus, par exception) ; légendes activables **séparément** des sous-titres ; casse mixte [source : gameaccessibilityguidelines.com, pages consultées 2026-12-18]. 14 % des joueurs de « The Last Door » ont fini le jeu avec les légendes de sons [source : même site].
- **Par défaut.** Un guide de Unity (2026-10-20) dit que laisser les sous-titres actifs par défaut a « peu d'effet négatif » et cite une étude d'Ubisoft [source : unity.com/blog, 2026-10-20 ; chiffre de l'étude non relu : non vérifié]. Un guide de Tencent (2026-02-26) dit la même chose.
- Les valeurs de XAG 101 (26 px console, 18 px PC à 1080p) valent pour le texte courant ; les sous-titres demandent plus (46 px) [inférence : deux contextes].

**Battre l'app de référence.** Un composant « sous-titre » unique : file de lignes liée à l'audio par événement, fond et contour réglables, nom du locuteur automatique, flèche de direction calculée par la position du son dans la vue, légendes à part, **activés avant le premier son** (réglage de profil, lu de la plateforme). Contrôle automatique : taille, contraste, 40 × 2.

### 3.9 Panneaux dans le monde et réalité virtuelle

- **Meta.** Une couche du compositeur (quad, cylindre, cube) évite un premier échantillonnage ; elle se rafraîchit à la cadence du compositeur, jamais plus basse que celle de l'application ; on ne contrôle pas le pixel shader [source : doc Meta « Compositor layers », mise à jour 2026-08-28]. Taille de texte : 14 px au minimum, 18 px ou plus pour le confort ; police Inter conseillée ; pas d'italique [source : doc Meta « Typography »]. Android XR : 14 dp au moins [source : developer.android.com, 2026-10-09].
- **OpenXR.** Couches quad et cylindre standard (`XrCompositionLayerQuad`, extension cylindre) [source : spécification Khronos].
- **Unity.** Interface dans la scène par `PanelRenderer` (6.5), pixels par unité, entrée par une configuration dédiée [source : fil Unity 6.7 ; doc 6.6].
- **Noesis 4.0.** Améliore le rendu de l'interface du monde sous lissage temporel (TAA) [source : doc Noesis, 2026-08-19].
- **App de référence, 5.8.** Le panneau du monde se repeint à chaque image tant qu'il a été vu depuis une demi-seconde (GUI-F60). Une boîte de rétention coûte une cible de rendu en mémoire et affiche avec quelques images de retard [source : tutoriel de la communauté, 2026-11-01].
- **DEC-292 et EX-12.** Tension : DEC-292 dit « redessinés à chaque image » ; EX-12 et EX-41 disent « coût nul tant que rien ne change ». Lecture qui tient les deux : le quad se **compose** à chaque image (coût GPU minime) ; la texture se **repeint** seulement si une tuile est sale [inférence ; question 1 en § 11].

**Battre l'app de référence.** Trois modes (texture sale seulement, courbes directes, couche du compositeur), cadence bornée par réglage, dessin seulement si le panneau est vu. Dix panneaux immobiles coûtent dix compositions, zéro peinture.

### 3.10 Liaison avec l'état du jeu

- Le cadre MVVM de l'app de référence est entré en 5.1 ; une page tierce de 2026 dit que la documentation 5.8 le marque encore « bêta » [source : irurueta.com, non relu chez l'éditeur].
- Masonry sépare « passe d'actions » et passe de dessin [source : notes Masonry 0.5, 2026-12-03]. Noesis offre des liaisons de modèle de vue [source : notes Noesis 3.2.11, 2026-02-20].
- Notre ECS fournit déjà le suivi de changement par composant (étude `025`, § 5).

**Battre l'app de référence.** Liaison typée en Rust, abonnement au champ, valeur lue sur une vue en lecture seule de l'état répliqué ou prédit (DEC-136), jamais lue à chaque image (GUI-F5). Une liste de 100 liaisons coûte zéro à vide. Test : compteur de lectures à vide égal à zéro.

### 3.11 Localisation

- Fluent : `fluent` 0.17.0 sorti le 2025-05-23 ; aucune version depuis 19 mois. Dernier commit du dépôt : 2026-09-27, un correctif de lints [source : registre ; API GitHub, 2026-12-18]. Maintenance : faible mais active [inférence].
- ICU4X 2.4.0 (2026-10-22). **Pas de MessageFormat 2 dans le journal des changements d'ICU4X.** Des crates tierces existent (`mf2` 3.0.0, `message-format` 0.2.0) ; qualité non relue [non vérifié].
- **Battre l'app de référence.** Elle recharge tous les widgets quand les textes localisés changent (CL-9) et met en miroir à la main (GUI-F39). Nous : clés de texte, recalcul des seuls textes concernés, miroir par « début / fin » (EX-24 de `024`).

### 3.12 Image d'interface gardée, tuiles

- App de référence 5.8.3 : un tutoriel de la communauté (2026-11-01) mesure 16 graphiques à 1920 × 1080, plafond de 60 images par seconde. Temps du fil de jeu ajouté : au repos 1,0 ms sans cache, 0,4 ms avec cache de géométrie ; souris en mouvement 1,1 ms contre 0,4 ms. Matériel non donné [source : tutoriel, 2026-11-01]. Même avec cache, le coût n'est pas nul.
- YAUI, bibliothèque tierce pour Unity, mesure « grille sans changement » à +0,05 ms contre +0,84 ms pour UI Toolkit, sur Pixel 5 (§ 5). Un coût proche de zéro est donc atteignable avec un arbre retenu [source : benchmark de l'auteur, 2026-09-30 ; biais possible].
- Brevets de tuiles : § 4.

**Battre l'app de référence.** Grille de tuiles d'écran avec un bit sale par tuile ; une tuile propre ne coûte ni CPU ni envoi GPU ; mesure publiée avec le matériel.

### 3.13 Interfaces de jeux citées par les normes

Les pages XAG, mises à jour le 2026-11-13, citent ces jeux. Ils sont anciens (2019 à 2021) ; aucun jeu sorti en 2026 n'a été relu.

| Jeu | Ce que la page montre | Ce que nous reprenons |
|---|---|---|
| Forza Horizon 4 | La narration lit « Appuie sur A pour démarrer » et « Option 7 sur 8 » [source : XAG 106] | Texte des invites lu avec le nom de la touche réellement liée |
| Minecraft Dungeons | Premier écran = accessibilité ; lit le réglage de plateforme et lit l'écran à voix haute [source : XAG 112] | Écran d'accessibilité au premier lancement, réglages lus de la plateforme |
| Gears 5 | Sous-titre avec nom du locuteur et « (à la radio) » [source : XAG 104] | Nom et canal du locuteur dans la ligne de sous-titre |
| The Outer Worlds ; Fallout 76 | Focus = contour + fond contrasté + graisse + caractère animé [source : XAG 113] | Focus visible fait de plusieurs signes, jamais de la couleur seule |
| Sea of Thieves | Navigation constante dans tous les menus, au numérique comme à l'analogique [source : XAG 112] | Ordre de focus déterministe testé |
| Grounded | Tout se remappe ; flèches pour regarder sans souris [source : XAG 107] | Une table de raccourcis (DEC-356) |

### 3.14 Les cinq techniques qui battent l'app de référence

1. **Texte à deux voies**, courbes exactes sans hinting pour les grandes tailles, la perspective et la VR (§ 3.3).
2. **Coût zéro au repos prouvé**, tuiles sales et instances, sans maillage sur le CPU (§ 3.12).
3. **Navigation à score déterministe**, arêtes rares, test par propriétés, sans brevet actif (§ 3.6, § 4).
4. **Accessibilité d'origine** : arbre incrémental, sous-arbres greffés, composant muet refusé (§ 3.7).
5. **Panneaux du monde à trois modes**, composition chaque image, peinture si sale, couche du compositeur en VR (§ 3.9).

---

## 4. Brevets (DEC-332 : jamais une technique brevetée)

Méthode : Google Patents et textes de l'USPTO, lus le 2026-12-18. L'état « actif » vient de Google Patents, qui l'indique « sans analyse juridique ». **Aucune étude d'antériorité ni de droit hors des États-Unis.** À faire relire par un juriste avant de coder.

| Brevet | Titulaire ; état | Élément clé de la revendication 1 | Notre autre voie |
|---|---|---|---|
| US 10 373 352 | Lengyel ; domaine public depuis 2026-03-17 | courbes de glyphes évaluées dans le shader | Libre. Créditer l'auteur (README) |
| US 7 564 459 B2 | Microsoft ; expiré 2026-03-25 | courbes de Bézier cubiques par projection de texture (Loop-Blinn) | Non employé (Slug : quadratiques) |
| **US 10 628 995 B2** | Microsoft ; **actif jusqu'au 2037-06-15** | forme définie par une fonction ; **dérivées partielles de la fonction** entre fragments voisins pour repérer le bord ; transparence fixée d'après ces dérivées | Aucune dérivée de la fonction de forme dans nos shaders d'interface. Largeur de lissage = échelle connue (interface plane : 1 pixel) ou jacobien de projection calculé au sommet (comme la dilatation de Slug). Interdire `fwidth`, `dpdx`, `dpdy` sur la distance de forme [inférence] |
| **US 10 719 912 B2** | Microsoft ; **actif jusqu'au 2037-09-22** | primitive 3D mise à l'échelle **en gardant la taille d'un trait** (rayon de coin) | Rayon et taille sont des champs d'instance fixés par la mise en page, pas un quad mis à l'échelle. Un panneau du monde se met en page à sa taille cible |
| **US 10 592 070 B2** | Microsoft ; **actif jusqu'au 2038-05-05** | **carte de focus précalculée** (une entrée par élément focalisable, une cible par direction) **plus un drapeau de défilement précalculé** | Arêtes explicites rares, jamais une carte complète. Cible spatiale calculée à l'entrée. Défilement décidé au moment du déplacement [inférence] |
| **US 10 983 695 B2** | Sony / Kinoma ; **actif jusqu'au 2033-03-19** | sans frère dans la direction, le focus va à la **poignée de défilement** du parent ; règles de focus héritées par les descendants d'un groupe | Jamais de focus sur une poignée : le conteneur défile. Pas de règles de focus héritées |
| **US 8 281 258 B1** | Amazon ; **actif jusqu'au 2031-01-22** | partir d'un **point de bord** de l'objet focalisé ; test d'**alignement orthogonal** ; distance depuis le point de bord | Un score unique centre à centre (distance et angle), sans point de bord ni test d'alignement [inférence] |
| **US 12 754 648 B1** | FuboTV ; **actif** (délivré 2026-10-06, priorité 2025-04-23) | **base de focus interne**, indépendante du DOM, avec parents, enfants, frères, synchronisée avec le DOM ; transitions tirées de cette base | Le focus se lit dans l'arbre d'interface de l'ECS lui-même : pas de base à part, pas de DOM. À faire relire |
| US 7 631 278 B2 ; US 8 332 769 B2 ; US 6 892 360 B1 | Microsoft ; Microsoft ; Sun ; **expirés** (2025-12-08 ; ancien ; 2019-04-21) | région de sélection et score par distance ; moteur de rendu à focus directionnel | Libres : on peut s'en inspirer |
| **US 8 922 575 B2** ; **US 10 114 865 B2** | Microsoft ; **actifs** (2033-03-18 ; 2032-12-16) | cache de tuiles dont **l'ordre des cases suit l'ordre visuel**, avec réordonnancement | Nos tuiles : grille fixe d'écran, bit sale, **aucun ordre à tenir**, aucune case réordonnée |
| **US 9 235 873 B2** | Adobe ; **actif jusqu'au 2034-03-19** | cache de tuiles d'illustration **par niveau d'échelle**, choix du « meilleur rendu » | Pas de niveaux d'échelle en cache : une tuile est rendue à la résolution de l'écran |
| US 9 874 991 B2 | Apple ; « expiré (taxes) » | dessin anticipé d'éléments **hors écran**, compressés selon la distance | Pas de préchargement d'éléments hors champ |

**Ce que cela change pour les designs.** Le design 016 (§ 3.7) parle d'« arêtes explicites puis recherche spatiale » : garder les arêtes comme **surcharges éparses** [inférence]. Le design 016 (§ 3.11) parle d'une image d'interface gardée en tuiles : garder une grille fixe.

---

## 5. Bancs publiés (matériel, conditions, ce qu'ils prouvent)

| Banc | Matériel, version | Chiffre | Prouve | Ne prouve pas |
|---|---|---|---|---|
| Taffy, README | MacBook Pro M1 Pro, 2021 ; criterion | 10 000 nœuds, profondeur 4 : 2,6947 ms (Yoga 3,2892 ms) | Une mise en page complète tient dans une image | Un recalcul partiel ni le coût du texte |
| YAUI contre uGUI et UI Toolkit [source : ruccho.com/YAUI, 2026-09-30] | Pixel 5, Snapdragon 765G, Adreno 620, Android 14, Vulkan, 1080 × 2340, IL2CPP, Unity 6000.7.0b2, URP 17.7.0 ; 120 images de chauffe, 600 mesurées, 3 passes | Scène vide 2,54 ms. Grille sans changement : +0,05 / +0,69 / +0,84 ms. Grille, 10 % de texte changé : +4,98 / +4,85 / +13,09 ms. Liste, défilement : +0,64 / +4,72 / +1,10 ms. Liste, 10 % de mise en page : +11,71 / +78,63 / +6,90 ms (YAUI / uGUI / UI Toolkit) | Un arbre retenu sans changement coûte presque zéro. Le **changement de texte** coûte cher partout | Le matériel d'un PC ; l'auteur de YAUI a fait les mesures |
| Accessibilité d'egui, issue 9054 | Windows 11, release, wgpu, 144 Hz | 0,2 ms sans client ; 38 ms avec ; image 6,9 ms contre 60–64 ms | L'arbre accessible reconstruit à chaque image est un risque réel | Le coût d'AccessKit en mode retenu |
| Cache de géométrie, app de référence 5.8.3 | non donné ; 1920 × 1080, 60 images par seconde | au repos +1,0 → +0,4 ms | Un cache de peinture aide sans annuler le coût | Rien de reproductible sans le matériel |
| Texte, étude `027` § 2.12 | Ryzen 9 9900X (démonstration de gabdube) | 49 000 caractères formés et emballés à froid : 9,5 ms | L'ordre de grandeur de la formation | Le coût dans notre moteur |

**Vide à remplir.** Aucun banc public ne mesure une interface de jeu complète à 120 Hz sur Apple Silicon. Nos bancs `prep-ui-*` le font.

---

## 6. EX-26 à EX-44 : une recommandation prouvée par exigence

| Id | Recommandation en une ligne | Preuve |
|---|---|---|
| EX-26 | Taffy 0.17 fournit les trois règles de taille, minimum, maximum, alignements, marges ; « plié » et « caché » restent à nous | [source : CHANGELOG Taffy 0.17.0 ; § 9.7 de css-flexbox-1] |
| EX-27 | Pas de plafond de passes : la répartition CSS gèle au moins un élément par tour et se termine ; test par propriétés « la somme tient dans l'espace » | [source : css-flexbox-1 § 9.7] ; terminaison [inférence] |
| EX-28 | Largeur donnée à la mesure : `compute_layout_with_measure` reçoit l'espace disponible au moment de la répartition | [source : docs.rs `TaffyTree` 0.17.0] ; contenu exact de la fonction de mesure [non vérifié] |
| EX-29 | Découpe en quatre modes ; scissor pour un rectangle aligné arrondi au pixel ; distance signée dans le shader pour une découpe arrondie, **sans dérivée** (§ 4) ; mesurer les lots avec et sans découpe | [source : billet de code, 2026-07-15 ; US 10 628 995] |
| EX-30 | Primitives par instances : boîte à quatre rayons, cadre, image à neuf cases, dégradé, lignes et pointillés analytiques, flou par réduction et agrandissement, vue 3D comme image, dessin personnalisé hors des lots ; coût par élément mesuré | [source : BestHub, 2022-06-15 ; notes `RenderDevice` Noesis, 2026-08-08] |
| EX-31 | Lire le blanc papier du système au démarrage (Windows : `DISPLAYCONFIG_SDR_WHITE_LEVEL`), composer l'interface dans une passe dédiée, après la mise à l'échelle | [source : MS Learn, 2026-12-18] ; macOS et Linux [non vérifié] ; principe T-LAT-12 |
| EX-32 | Animations pilotées par l'horloge réelle ; facilités = courbes de Bézier CSS plus ressort amorti critique à formule fermée ; **animer seulement des propriétés de dessin** (transformation, opacité, couleur), qui ne touchent pas la mise en page ; chaque animation s'inscrit au planificateur | [source : notes d'optimisation de l'app 5.8 : animations « matière seule » les moins chères, animations de mise en page les plus chères] ; ressort fermé [inférence] |
| EX-33 | Deux curseurs ; mode relatif par `CursorGrabMode::Locked` ; sommes par image **et** événements datés, car `t3dd_input` date déjà chaque enregistrement | [source : docs.rs winit 0.30.13 ; `ring.rs`] |
| EX-34 | Garder la valeur : Windows donne des multiples ou fractions de 120 ; winit donne `LineDelta` ou `PixelDelta` ; le web distingue pixel, ligne, page. Porter un flottant et son unité ; pas par cran = réglage | [source : MS Learn `WM_MOUSEWHEEL` ; docs.rs winit ; MDN `deltaMode`] |
| EX-35 | Formation complète par défaut (HarfRust, cache par texte et style) ; pas de détecteur de plages ; un chemin rapide seulement si le banc `prep-ui-ecritures` prouve un gain et si un test de parité passe pour chaque écriture | [source : README HarfRust ; § 18.5 de `024`] ; gain d'un chemin rapide [non vérifié] |
| EX-36 | Formes de curseur : 36 formes dans winit 0.30.13 plus un curseur personnalisé ; reprendre cette liste (plus riche que les quinze lues) | [source : docs.rs `CursorIcon`, 2026-12-18] ; curseur personnalisé de winit [non vérifié ce jour] |
| EX-37 | Grille de Taffy (colonnes, `gap`) ; les seuils de largeur choisissent la case de chaque enfant ; les gouttières viennent de `gap`, donc entre les colonnes, pas doublées | [source : CHANGELOG Taffy 0.17.0] ; seuils [inférence] |
| EX-38 | Un « bail » nommé, rendu à sa chute (RAII) ; le registre dit qui le tient, depuis quand. Au repos : plus de dessin si aucune demande ; réglage pour éteindre | [inférence] ; défaut visé : GUI-F57 de `024` |
| EX-39 | Libérer le verrou du curseur sur l'événement « fenêtre sans focus » ; aucune tâche de fond | [source : docs.rs winit `CursorGrabMode` : `None`, `Confined`, `Locked`] ; événement de focus [non vérifié ce jour] |
| EX-40 | Passer la langue du texte à `icu_segmenter` ; justification aux deux bords : `Alignment::Justify` de Parley, qualité à tester | [source : docs.rs icu_segmenter 2.4.0 et parley 0.14.0] |
| EX-41 | Trois modes de panneau ; cadence bornée ; sous-arbre greffé AccessKit par panneau ; pointeur de visée à quatre sources ; panneau dessiné seulement s'il est vu | [source : Meta, 2026-08-28 ; PR 655 d'AccessKit ; § 19.5 de `024`] |
| EX-42 | Le pointeur dit « interactif, focalisable, répond au clic » ; double-clic généré avec le délai du système (`GetDoubleClickTime`, au plus 5 000 ms), réglage de repli | [source : MS Learn, 2026-12-18] ; macOS, Linux [non vérifié] |
| EX-43 | Lire la taille du curseur au système, par densité (`GetSystemMetricsForDpi`) ; jamais 16 × 16 en dur | [source : page MS Learn] ; indices exacts [non vérifié] ; macOS, Linux [non vérifié] |
| EX-44 | Étendre `t3dd_controls::widgets::table` : tri secondaire, quatre modes de largeur, menu des colonnes, mémoire des largeurs dans les réglages. Pas de nouveau composant | [source : lecture de `table.rs`] |

---

## 7. Q-17 à Q-26 : une recommandation prouvée par question

| Id | Statut | Recommandation | Preuve |
|---|---|---|---|
| Q-17 | tranchée (DEC-291) | Oui, valeur continue. Le système la donne déjà continue | [source : MS Learn `WM_MOUSEWHEEL` ; MDN ; winit] |
| Q-18 | ouverte | **Calculée** : une instance, forme fermée à fonction d'erreur, ombre intérieure en plus. Plus d'image par taille de coin | [source : madebyevan.com (CC0) ; notes Vello 0.12.0, 2026-11-11]. Brevet : aucun relevé dans mes recherches [non vérifié] |
| Q-19 | ouverte | Formation toujours complète, cache par texte ; pas de détecteur (voir EX-35) | [source : README HarfRust] |
| Q-20 | ouverte | Oui, dans l'éditeur aussi : `t3dd_input` date déjà chaque enregistrement, le coût de plus est nul | [source : `ring.rs`] |
| Q-21 | ouverte | Reprendre 0,15 / 0,05 / 0,1 / 0,25 s comme **réglages de départ** ; ajouter « réduire les mouvements » lu de la plateforme ; XAG 117 : pouvoir couper tout mouvement | [source : XAG 117 ; PR 76829 de Godot, qui lit la réduction d'animation]. Valeurs d'autres systèmes de conception [non vérifié : page Material non lisible sans script] |
| Q-22 | tranchée (DEC-292) | Appliquer DEC-292 à la **composition** ; repeindre la texture seulement si sale (§ 3.9). Voir question 1 en § 11 | [source : Meta, 2026-08-28] ; lecture des deux textes [inférence] |
| Q-23 | tranchée (DEC-292) | Offrir la justification aux deux bords via Parley | [source : docs.rs parley 0.14.0] ; qualité [non vérifié] |
| Q-24 | tranchée (DEC-292) | Langue du texte, passée à `icu_segmenter` | [source : docs.rs icu_segmenter 2.4.0] |
| Q-25 | ouverte | Oui dans l'éditeur ; dans un jeu, non par défaut. Une pause du jeu avec interface au repos arrête le rendu du monde (réglage) | [inférence] ; DEC-292 pour l'éditeur |
| Q-26 | tranchée (DEC-292) | Le monde continue ; seul son dessin ralentit ; l'éditeur dit qui le demande (EX-38) | [source : § 19.2 de `024`] |

---

## 8. Ce que les designs doivent prévoir

| Design, section | Prévoir |
|---|---|
| Design 016 (interface), § 3.7 navigation | Arêtes explicites éparses ; score unique centre à centre ; pas de carte précalculée ; pas de focus sur la poignée de défilement (§ 4) |
| Design 016, § 3.8 texte | Monter Parley 0.14 et Skrifa 0.50 ensemble ; crédit Slug dans les licences livrées ; encodeur de bandes écrit en Rust, HarfBuzz GPU seulement comme **oracle de test** |
| Design 016, shaders de forme | Règle : aucune dérivée de la fonction de forme (`fwidth`, `dpdx`) ; test de source qui la refuse |
| Design 016, § 3.14 panneaux du monde | Une racine par panneau, sous-arbre greffé AccessKit, composition chaque image, peinture si sale |
| Design 016, accessibilité | Mises à jour incrémentales par ligne visible pour les longs textes ; contrôle d'un composant muet à la construction ; réglages de plateforme lus (haut contraste, réduction d'animation, narration) |
| Design 016, sous-titres | Composant unique, légendes à part, profil utilisateur ; lien avec le chantier audio (020) par événement |
| Design 016, voix | Trait `Speech` en couche 2 ; sorties par APIs de plateforme ; `prismer` (C++) seulement via crate-frontière, après relecture de licence |
| Design de l'éditeur (P3, 009), partie 010 | Tableau : étendre `table.rs` (EX-44) ; ne pas dupliquer le composant |
| Design de `t3dd_input` | Aucun changement : horodatage et molette continus existent |

---

## 9. Bancs de préparation à ajouter ou à préciser

| Banc | Question | Mesure |
|---|---|---|
| `prep-ui-texte` (précisé) | Slug seul, atlas calé, ou les deux | netteté à 12, 14, 16, 24, 48 px à 100, 150, 200 % ; GPU ms pour 5 000 glyphes à 1080p et 4K ; première apparition ; **perspective et VR** |
| `prep-ui-navigation` (neuf) | Score centre à centre contre arêtes | 10 000 dispositions aléatoires ; propriétés d'accessibilité et de retour ; µs par déplacement |
| `prep-ui-a11y` (précisé) | Arbre incrémental, client attaché | 20 000 lignes de texte ; avec et sans client ; poussée complète contre incrémentale |
| `prep-ui-monde` (précisé) | Composition contre peinture | 1, 16, 64 panneaux, immobiles et animés ; GPU ms ; scintillement sous TAA |
| `prep-ui-reactivite` | Abonnement contre sondage | 10 000 liaisons, 1 % changent ; lectures à vide = 0 |
| `prep-ui-sous-titres` (neuf) | Respect des normes | contrôle de taille (46 px à 1080p), 40 × 2, contraste ; locuteur hors champ |
| `prep-ui-shader-forme` (neuf) | Coût et netteté d'une boîte arrondie sans dérivée | 10 000 boîtes ; erreur contre un rendu de référence à plusieurs échelles |

Chaque banc publie matériel, commande, commit. Machine de mesure du moment : MacBook Pro M2 Max (Metal). Les chemins Windows, Linux, Android, iOS, consoles et VR sont « conçus sans être mesurés ».

---

## 10. Ce qui n'est pas vérifié

- **Brevets** : aucune étude d'antériorité ; aucun brevet hors des États-Unis ; l'état « actif » vient de Google Patents sans analyse juridique. Voie « sans dérivée », « sans carte précalculée » et « sans point de bord » : mon raisonnement, pas un avis de droit.
- Licence de `prism` (C++), de RmlUi, de Coherent Gameface ; détails 2026 de Gameface.
- Chiffre d'Ubisoft sur les sous-titres actifs par défaut (cité par Unity, non relu).
- Valeurs de mouvement d'autres systèmes de conception (page non lisible sans script).
- État de MessageFormat 2 : aucune implémentation d'ICU4X ; qualité des crates tierces.
- Comportement de `Alignment::Justify` de Parley ; contenu exact de la fonction de mesure de Taffy.
- Lecture du blanc papier sur macOS et Linux ; taille du curseur, délai de double-clic sur macOS et Linux ; curseur personnalisé de winit 0.30.
- Écran de lecteur sur consoles : aucune API publique lue.
- Coût réel de Slug face à un atlas à 12–16 px : aucun chiffre public lu.
- Interaction de l'interface avec DLSS, FSR, XeSS ; HDR des panneaux du monde.
- Hardware autre qu'Apple Silicon : aucun chiffre reproductible dans notre moteur.
- **Budget** : 14 recherches web et environ 45 lectures ; la vérification brevet par brevet des quatre familles de tuiles et de navigation s'est arrêtée aux premiers résultats de chaque famille.

---

## 11. Questions pour le mainteneur

1. **Panneaux du monde : DEC-292 dit « redessinés à chaque image », EX-12 dit « coût nul au repos ». Lequel prime ?** A (recommandé) : composer le quad à chaque image, repeindre la texture seulement si sale (§ 3.9). B : repeindre à chaque image comme l'app de référence.
2. **Navigation : accepter de ne pas écrire de carte de focus précalculée (brevet US 10 592 070 actif jusqu'en 2038) ?** A (recommandé) : arêtes éparses et score spatial calculé à l'entrée. B : carte complète, avec licence à négocier.
3. **Texte : monter Parley 0.14 et Skrifa 0.50 maintenant ?** A (recommandé) : oui, ensemble, avec un banc avant et après. B : attendre le design validé.
4. **Slug : écrire notre encodeur en Rust, ou lier `libharfbuzz-gpu` (C++) par une crate-frontière ?** A (recommandé) : encodeur en Rust, `hb-gpu` comme oracle de test. B : crate-frontière.
5. **Voix : `prismer` (C++), APIs de plateforme directes, ou `tts` (sans mise à jour depuis 2024) ?** A (recommandé) : trait `Speech` et APIs de plateforme. B : `prismer` après relecture de licence.
6. **Sous-titres actifs par défaut, avant le premier son ?** A (recommandé) : oui, taille d'au moins 46 px à 1080p, fond semi-opaque, nom du locuteur. B : désactivés par défaut.
7. **Faire relire la liste de brevets (§ 4) par un juriste avant les lots de code ?** A (recommandé) : oui. B : continuer sur ma seule lecture.

---

## 12. Sources principales (consultées le 2026-12-18 sauf mention)

Registre crates.io (versions, dates, licences) ; CHANGELOG de Parley (2026-12-02), de Taffy (0.17.0), de Vello (2026-12-07) ; docs.rs : taffy 0.17.0, parley 0.14.0, icu_segmenter 2.4.0, winit 0.30.13 ; blog Linebender (2026-11-21, 2026-12-03) ; dépôt et blog de Slug (2026-03-13, 2026-03-17) ; notes HarfBuzz 14.0.0, 14.1.0, 14.2.0 ; accesskit.dev ; PR 655 d'AccessKit ; issue 9054 d'egui (2026-12-07) ; doc et blog Godot ; XAG 101, 102, 104, 106, 107, 112, 113, 117 (Microsoft, mises à jour 2026-11-13) ; gameaccessibilityguidelines.com ; blog Unity (2026-10-20) ; fils Unity 6.5 et 6.7 ; benchmark YAUI (2026-09-30) ; doc Noesis (2026-07 à 2026-08) ; doc Meta (compositor layers, 2026-08-28 ; typography) ; spécification OpenXR ; Android XR (2026-10-09) ; notes de version 5.8 et pages d'optimisation de l'app de référence (juin 2026, par titre) ; tutoriel communautaire (2026-11-01) ; Google Patents et USPTO (numéros cités en § 4) ; W3C css-flexbox-1 et css-nav-1 ; MS Learn (`WM_MOUSEWHEEL`, `GetDoubleClickTime`, `DISPLAYCONFIG_SDR_WHITE_LEVEL`) ; MDN `deltaMode` ; madebyevan.com ; filipkunc.com (2026-06-10).
