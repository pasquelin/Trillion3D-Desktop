# Design — Éclairage et matières : une image différée sans G-buffer obligatoire, des matières en table, un arbre de lumières sans liste, des décalcomanies sans dessin

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | VALIDÉ (bloc « Validation ») |
| **Date** | 2026-12-18 (DEC-149, DEC-293, DEC-303, DEC-313, DEC-323, DEC-325, DEC-331, DEC-332, DEC-334, DEC-346, DEC-349, DEC-350 appliquées) |
| **Specs d'entrée** | `001-etude-reference.md` de ce dossier (Unreal 5.8 lu dans son source, §1 à §18) ; brief `../000-presentation-du-chantier/001-chantier-renderer.md` ; à connaître : `../000-presentation-du-chantier/003-chantier-image-complete.md`, `../000-presentation-du-chantier/004-chantier-personnages.md` |
| **Études d'entrée** | `002-` à `004-` (brevets, 2026-11-18), `005-` à `008-` (matières et éclairage, 2026-11-18), `009-` à `012-` (Trillion3D, lumière et reflets, lues en entier), `013-` et `014-` (mise à jour du 2026-12-18), `015-` (brevets, mise à jour du 2026-12-18) |
| **Crates concernées** | `t3dd_material` et `t3dd_lighting` (existantes, vides, couche 3) ; touchée : `t3dd_editor` (panneau « Éclairage », lignes d'inspecteur), par le lot de l'éditeur |
| **Designs dont celui-ci dépend** | `012-graphe-de-rendu` (validé), `013-shaders-et-pipelines` (validé), `014-rendu-de-la-scene` (validé : tampon de visibilité, sections, `surface.slang`, `shade_plain`) ; P2 : `010-carte-graphique`, `presentation`, `mires` ; brouillons voisins sans recouvrement : `024-ombres-ciel-et-image` (design brouillon en cours d'écriture le même jour, parties 009 à 018 lues), `032-image-temporelle-et-montee-en-resolution` (design brouillon), `P10-rendu-avance/022-eclairage-global` (spec) |

Sources de ce design, lues le 2026-12-18 : la spec `001` et les études `002` à `015` de ce dossier, en
entier ; les designs `012`, `013`, `014` (toutes les parties de `014`, géométrie dense comprise) ; le
design brouillon `032` (parties 007 et 008) ; la spec `024` (§14) et son design brouillon en cours (parties 010, 011 §3.10 et §3.19, 012 §3.30, 013, 016) ; la spec `P10/022` (§1, §2) ; les
manifestes des crates `t3dd_material`, `t3dd_lighting`, `t3dd_renderer` ; les décisions DEC-146 à
DEC-349 citées. Sur internet, pour ce design (DEC-313), le 2026-12-18 : la spécification OpenPBR
(F82-tint), l'article EON (JCGT 14(1), licence de l'article), la documentation d'Apple sur les
commandes de calcul encodées par la carte, la spécification de `VK_EXT_device_generated_commands`, la
littérature LTC (recherche de brevet), Harada 2012 et les brevets AMD US 10,803,655 (27 revendications
lues) et US 12,136,165 ; les arbres de lumières (Conty Estevez et Kulla 2018, Moreau et al. 2019, Lin et
Yuksel 2020) et leurs brevets ; les brevets du taux d'ombrage (Microsoft, Intel, NVIDIA, Qualcomm). Chaque source porte son lien et sa date à l'endroit où elle sert. Rien ne
vient du source d'Unreal : les constats sur lui sont ceux de la spec `001`.

## Parties du document

Cette tête garde le titre, la table, le résumé, §1, les sections tenues par les contrôles (§7, §8, §9
et « Dans l'éditeur », §11, §16) et le lien vers chaque partie.

| Partie | Contenu |
|---|---|
| [017-exigences-existant-et-frontieres.md](017-exigences-existant-et-frontieres.md) | 2. Exigences reprises (EX-1 à EX-17, Q-1 à Q-12, DEC-325 à DEC-334) ; 3.1 ce qui existe déjà et que ce design réutilise ; 3.2 qui possède quoi ; 3.3 modules ; 3.4 machines ; 3.5 table des chemins ; 3.6 face à Unreal |
| [018-structure-de-l-image-apres-la-geometrie.md](018-structure-de-l-image-apres-la-geometrie.md) | 3.7 l'ordre des passes ; 3.8 tuiles et classes ; 3.9 commandes de pixels ; 3.10 image intermédiaire par défaut, fusion mesurée ; 3.11 le contrat de l'image intermédiaire ; 3.12 taux d'ombrage en calcul ; 3.13 ce qui ne coûte rien quand rien ne change |
| [019-matieres-modele-table-et-parametres.md](019-matieres-modele-table-et-parametres.md) | 3.14 le modèle de surface ; 3.15 les formules et l'énergie ; 3.16 la table GPU des matières ; 3.17 jeux de matières ; 3.18 changer un paramètre ; 3.19 textures ; 3.20 programmes de matière et repli ; 3.20 bis diffusion sous la surface de toute matière ; 3.20 ter film mince ; 3.21 contrat d'import OpenPBR |
| [020-lumieres-arbre-et-eclairage-direct.md](020-lumieres-arbre-et-eclairage-direct.md) | 3.22 la lumière dans le monde ; 3.23 la table des lumières ; 3.24 le chemin des lumières : aucune liste, un arbre (lecture des brevets d'AMD) ; 3.25 l'éclairage d'un pixel ; 3.26 lumières à surface ; 3.27 la reconstruction du bruit (ondelette à trous) ; 3.28 l'arbre de lumières ; 3.29 ombres, ciel et exposition lus chez `024` ; 3.30 décalcomanies dans leur grille ; 3.31 profils de lumière ; 3.32 textures et motifs de lumière |
| [021-couts-cas-limites-api-execution-et-memoire.md](021-couts-cas-limites-api-execution-et-memoire.md) | 3.33 coûts lisibles et vues de débogage ; 3.34 cas limites ; 4. API publique ; 5. Modèle d'exécution ; 6. Mémoire |
| [022-reglages-stack-brevets-tests-et-mesures.md](022-reglages-stack-brevets-tests-et-mesures.md) | Réglages (§9) et constantes ; 10. Stack et dépendances ; frontières non Rust ; brevets et autres voies ; 12. Plan de tests et de mesures |
| [023-ecarts-demandes-questions-et-lots.md](023-ecarts-demandes-questions-et-lots.md) | 13. Écarts, risques, demandes aux autres designs, questions ; 14. Découpage en lots |

## Résumé pour le mainteneur (une page)

**Ce que c'est.** Après la géométrie (`014`), chaque pixel sait « quel triangle de quel objet ». Ce
design dit comment ce pixel prend sa couleur : sa matière (couleur, rugosité, métal, vernis), les
décalcomanies posées dessus, et la lumière de chaque lampe qui le touche.

**Ce qu'Unreal fait, et ce que nous faisons mieux.**

1. Unreal dessine **une passe par lumière** dans son chemin par défaut (une sphère, même pour un
   rectangle). Ici, **aucune passe par lumière** : un seul calcul par classe de tuile évalue toutes les
   lumières de la scène sous un seuil, sans tri, ou tire quelques lumières dans un arbre au-dessus. Aucune liste de
   lumières n'existe : les listes par tuile ou par pixel sont brevetées par AMD jusqu'en 2036 (§3.24).
2. Unreal **refait tout à chaque image** : tri, empaquetage, envoi, grille. Ici, la table des lumières
   et l'arbre vivent sur la carte avec un numéro de version. Rien ne repart quand rien ne change.
3. Unreal écrit un G-buffer de 20 à 80 octets par pixel, puis le relit pour chaque lumière. Ici, une
   image intermédiaire de **16 octets** par défaut (DEC-350), relue une seule fois pour toutes les
   lumières ; la matière et la lumière se calculent dans le même passage, sans image, là où le banc le
   montre plus rapide.
4. Unreal dessine **un cube par décalcomanie**. Ici, les décalcomanies sont rangées dans une grille
   d'écran et appliquées pendant le calcul de la matière : **zéro dessin**.
5. Unreal **perd des lumières** quand une case déborde, et le dit une fois. Ici, l'arbre tient toute la
   table : aucune lumière perdue ; son mode stochastique exige les rayons matériels, le nôtre non.

**Ce qui est tranché par vos réponses.** Pas de réservoirs (DEC-149, DEC-325) ; tampon de visibilité
de 64 bits, une classe de matière par tuile (DEC-331) ; décalcomanies dans la grille ; rien de couvert
par les brevets d'AMD n'est codé (DEC-346) ; soleil, `LightShadow` et `LightId` à `024` (DEC-349) ; table GPU unique
des matières ; coûts lisibles par commande et en vues de débogage ; image intermédiaire de 16 octets par
défaut, fusion mesurée par clé (DEC-332, DEC-346, DEC-350) ; arbre de lumières seul chemin, mode exact
sous 16 lumières (DEC-350) ; textures en formats ouverts avec RDO (DEC-334) ; aucune technique
brevetée, une autre voie (DEC-332).

**Ce qui reste à vous** (§13.4) : aucune question ; DEC-350 a tranché les trois dernières.

## 1. Objectifs et non-objectifs

**Objectifs dans P3.**

- **La structure de l'image après la géométrie** : ce que `014` §3.9 laisse à ce design (« décrit la
  structure de la frame après la géométrie ») : passes, ordre, sections remplies, faits du processeur.
- **Les matières** : un modèle de surface à nous, surensemble d'OpenPBR 1.1 (T-RND-21) ; une table GPU
  unique indexée par l'identifiant de 32 bits (DEC-325 Q-7) ; une classe de complexité par tuile
  (DEC-331) ; énergie conservée et multi-diffusion compensée partout (EX-15, T-RND-15).
- **Le shading en calcul** : un lancement indirect par classe et par programme de matière, rempli par
  la carte ; le processeur ne dépend pas du nombre de matières visibles (EX-7).
- **L'éclairage direct** : sous un seuil de lumières de vue, toutes évaluées sans bruit ; au-dessus, un
  arbre de lumières parfait, construit sur la carte, et un tirage par descente pour chaque pixel, sans
  liste ni réservoir (T-RND-4, DEC-303 (2), DEC-149, DEC-346) ; le même arbre sert l'opaque, le
  translucide, le brouillard et les effets (EX-12) ; lumières à surface par LTC (T-RND-20).
- **Les décalcomanies dans leur grille**, sur un seul niveau (DEC-325 Q-6, T-RND-27, T-NON-33).
- **Les profils de lumière et les motifs de lumière** sans passe par image (EX-16).
- **Les coûts lisibles** par commande et en vues de débogage (DEC-325 Q-8).
- Tout pilotable (`material.*`, `lighting.*`), tout réglable, deux modules et leurs sous-modules.

**Non-objectifs, et où ils sont traités.**

| Sujet | Où |
|-------|----|
| Tampon de visibilité, reconstruction des attributs (`surface.slang`), vitesse et masques, sections, lumière simple | `014` (validé) : ce design les lit, sans rien redéfinir (§3.1) |
| Ombres (cartes, masques, contact), ciel, atmosphère, brouillard, transparence, exposition et pré-exposition | `024-ombres-ciel-et-image` : ce design leur donne l'arbre et `sample_lights`, reçoit d'eux les astres, et lit leurs interfaces (§3.29) |
| Agrandissement, historique, gigue, biais de détail | `032` : ce design lui donne les masques par matière et un fait (§3.13) |
| Lumière indirecte de premier niveau : sondes, passes à l'écran, occlusion ambiante, reflets d'écran | `docs/specs/P3-rendu-3d-editeur-et-personnages/370-lumiere-indirecte/003-lumiere-indirecte-sommaire-et-validation.md` (chantier de l'image complète, `t3dd_indirect`) ; ce design lit son terme indirect (§3.29) |
| Illumination globale par rayons, reflets tracés | `P10-rendu-avance/022-eclairage-global` |
| Peau, cheveux, yeux, tissu (duvet) | chantier des personnages (DEC-159) : ce design leur réserve des classes (§3.8, §3.20) |
| Import des fichiers, cuisson et compression des textures | P4 (`018-registre-et-preparation-des-assets`, `017-chargement-des-assets-en-continu`) : ce design fixe le contrat (§3.19, §3.21) |
| Éditeur de graphe de matière | P8 (`editeur-complet.md`) : ce design fixe l'interface d'un programme (§3.20) |
| Niveaux de rendu (table des valeurs par palier) | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md` (P3) : chaque réglage d'ici y reçoit sa valeur par niveau |

**En quoi ce système fait mieux que l'app de référence.** Unreal est le concurrent à battre, jamais un
modèle (DEC-323). Chaque ligne a sa table « Unreal fait, nous faisons, gain, banc » au §3.6.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Aucune passe par lumière, aucune liste** : temps processeur de l'éclairage constant de 1 à 10⁴ lumières ; temps de la carte en S × log₂ N par pixel au-delà du seuil | SHG-F1, SHG-F2, SHG-F10 | `bench/eclairage-lumieres` (B-lum-2) ; `bench/cmp-eclairage` ; **C-10** |
| **Rien n'est refait quand rien ne change** : lumières, matières et arbre immobiles coûtent zéro octet envoyé et zéro passe | SHG-F3, SHG-F16 | `lights_still_send_nothing` ; `still_view_submits_none_of_its_passes` étendu ; **C-5** |
| **Image intermédiaire de 16 octets par pixel** par défaut, 0 sur les tuiles où la fusion gagne au banc, contre 20 (format « blendable ») à 80 (format adaptatif) chez Unreal | SHG-F10, SHG-F14 | `bench/matieres-fusion` (B-fusion) ; mémoire relevée par `material.status` |
| **Zéro dessin par décalcomanie** ; coût sur la carte proportionnel aux tuiles marquées | SHG-F9 | `bench/decalcomanies` (B9) |
| **Aucune lumière perdue** : l'arbre tient toute la table ; le budget baisse les tirages, jamais les lumières, et le dit | SHG-F4, CL-4 | `tree_holds_every_light` |
| **Énergie conservée partout**, un seul jeu de formules, four blanc automatique par lobe | SHG-F15, CL-15 | `bench/matieres-calibration` (B4) ; **C-11** |

**C-10 et C-11 ensemble (DEC-069).** **C-10** : le processeur sort de la boucle des lumières et des
matières ; la carte lit la profondeur et le tampon de visibilité une fois pour toutes les lumières ; la
bande passante d'un G-buffer disparaît des tuiles fusionnées ; les lumières à surface et les
décalcomanies ne coûtent aucun dessin. **C-11** : diffus rugueux qui conserve l'énergie (EON),
métaux à F82-tint (OpenPBR), multi-diffusion compensée, lumières à surface intégrées sans bruit
(LTC), aucune lumière perdue en silence, aucun bruit sous le seuil de lumières de vue. Rien ne
baisse la qualité pour gagner du temps : le mode qui échantillonne (l'arbre) ne prend la
main qu'au-delà d'un seuil réglable, lisible par commande et par vue de débogage. C-11 se mesure
avec l'image complète (DEC-074) ; d'ici là, les captures côte à côte et le banc B4 contre notre
intégrateur de référence.

## 2. Exigences reprises des specs

[017-exigences-existant-et-frontieres.md](017-exigences-existant-et-frontieres.md)

## 3. Architecture

[017-exigences-existant-et-frontieres.md](017-exigences-existant-et-frontieres.md) (3.1 à 3.6),
[018-structure-de-l-image-apres-la-geometrie.md](018-structure-de-l-image-apres-la-geometrie.md) (3.7 à 3.13),
[019-matieres-modele-table-et-parametres.md](019-matieres-modele-table-et-parametres.md) (3.14 à 3.21),
[020-lumieres-arbre-et-eclairage-direct.md](020-lumieres-arbre-et-eclairage-direct.md) (3.22 à 3.32),
[021-couts-cas-limites-api-execution-et-memoire.md](021-couts-cas-limites-api-execution-et-memoire.md) (3.33, 3.34).

## 4. API publique

[021-couts-cas-limites-api-execution-et-memoire.md](021-couts-cas-limites-api-execution-et-memoire.md)

## 5. Modèle d'exécution

[021-couts-cas-limites-api-execution-et-memoire.md](021-couts-cas-limites-api-execution-et-memoire.md)

## 6. Mémoire

[021-couts-cas-limites-api-execution-et-memoire.md](021-couts-cas-limites-api-execution-et-memoire.md)

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucun représentant de matière ni de lumière côté rendu : des tables plates indexées par identifiant (matière 32 bits, `LightId` 32 bits, nom de `024`, DEC-349) ; les lumières et les décalcomanies sont des composants de l'ECS ; aucun `Rc` ni `Arc` ; poignées générationnelles (`MaterialId`) | essai `stale_material_id_is_refused` ; revue : aucun `Rc`/`Arc` dans les deux crates (contrôle de conformité) |
| D2 | oui | Extraction des lumières et des décalcomanies en parallèle par blocs ; écriture des enregistrements changés par une passe découpable (`splittable`) ; aucun fil de rendu | `bench/eclairage-lumieres` scénario « 10⁴ lumières ajoutées » : temps et montée avec les workers |
| D3 | oui | Pas N+1, image N, carte N-1 ; aucune lecture de la carte dans l'image ; les compteurs de coût et de débordement se lisent au point de service, des images plus tard, jamais attendus | `lighting_image_never_waits_on_the_gpu` |
| D4 | oui | Zéro allocation par image : tables en blocs grandis au point de service ; arbre et grille des décalcomanies dimensionnés par règle, grandis hors image ; aucune allocation dans le chemin d'un paramètre changé | `lighting_allocates_nothing_once_warm`, `material_change_allocates_nothing` (allocateur qui compte, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| D5 | oui | `LightSource`, `ProjectedDecal`, `MaterialParams` réfléchis à la compilation (`t3dd_reflect`) ; toutes les structures partagées avec les shaders écrites en Slang et générées (`013` §3.7), empreinte vérifiée au chargement | `shared_structs_match_their_slang_source` |
| D6 | oui | Classes × modes de lumière × programmes, connus au chargement et demandés par la porte de `013` ; variante à branchements et matière neutre déclarées pour chaque passe (DEC-293 (1)) ; aucune compilation en jeu ; un programme de matière arrive avec son asset, préparé avant son premier dessin | `lighting_creates_no_pipeline_after_load` (compteur C-3, cause `on_demand` = 0) |
| D7 | oui | Aucun dessin par lumière, par matière ni par décalcomanie : un lancement indirect par classe et par programme, rempli par la carte ; les commandes enregistrées sont gardées par le graphe | `dispatch_count_does_not_grow_with_lights_or_materials` (1 à 10⁴ lumières, 10 à 10³ matières) |
| D8 | oui | Toutes les passes déclarées au graphe de rendu dans les sections de `014` §3.9, usages et étages compris ; aucune coupure écrite à la main | validation du graphe (`012`) ; `lighting_passes_declare_every_access` |
| D9 | non | Sans objet : aucun script ; un graphe de matière décrit une apparence, compilé en shader (DEC-052) | — |
| D10 | oui | Paramètres de matière changés à chaud sans recompiler ; programmes de matière rechargés par `013` ; tables LTC et d'énergie rechargeables par commande | `material_param_change_shows_next_image` ; `bench/shader-rechargement` de `013` |
| D11 | oui | Rien de ce design ne s'exécute hors du processus qui rend ; une section qui échoue est retirée par `014` §3.9, la vue reste (lumière simple de `014` §3.16 en repli) | `failed_lighting_section_falls_back_to_plain_light` |
| D12 | oui | Positions des lumières et des décalcomanies en deux flottants, rendues relatives à la caméra par soustraction des parties hautes d'abord (`014` §3.6) ; arbre relatif à son origine gardée en deux flottants | `light_far_from_origin_lights_the_same` (10⁷ m) |
| D13 | oui | Tables de matières, LTC et énergie en tableaux `Pod`, lues sans désérialisation, envoyées telles quelles | `material_record_bytes_are_upload_ready` |
| D14 | oui | Deux petites crates, aucun générique public, un trait objet pour la déclaration d'une classe par un autre module | `cargo build -p t3dd_lighting` mesuré par C-1 |
| D15 | oui | Aucune attente de la carte ; rien de ce design ne s'exécute entre le verrou de la caméra et la soumission ; aucun pic de frame à un changement de matière (une écriture, un envoi groupé) | `bench/latence` (C-7) avec 10³ lumières ; `material_storm_keeps_frame_time` (10⁴ paramètres changés par image) |
| D16 | oui | Table des lumières, arbre, table des matières et grille des décalcomanies gardés avec un numéro de version (DEC-325 Q-5) ; une vue immobile ne soumet aucune passe (`014` §3.17) ; une matière changée relance l'ombrage, pas l'arbre ; un profil ou un motif de lumière ne se redessine qu'à son changement | `lights_still_send_nothing` ; `tree_is_kept_when_only_a_material_changes` ; `light_pattern_redraws_only_on_change` |

Défauts locaux relevés par la spec `001` (§11) :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `SHG-F1` une passe de tramage par lumière et par vue | aucune passe par lumière : mode exact ou descente de l'arbre dans le calcul de la tuile (§3.25) | `dispatch_count_does_not_grow_with_lights_or_materials` ; B-lum-2 |
| `SHG-F2` quatre chemins d'éclairage direct | un seul chemin : `sample_lights`, en mode exact sous un seuil, par l'arbre au-dessus, choisi par vue avec un fondu, lisible (§3.24, §3.25) | `tree_sampling_is_unbiased` ; `exact_and_tree_modes_blend_without_a_jump` |
| `SHG-F3` rien n'est conservé pour les lumières | table persistante, mises à jour par différences, arbre gardé et versionné (§3.23, §3.28) | `lights_still_send_nothing` |
| `SHG-F4` limites de la grille mal signalées, paramètres fixes | aucune grille de lumières ; l'arbre tient toute la table ; le budget baisse les tirages et le dit ; la grille des décalcomanies replie ses cases pleines, dit à chaque point de service ; tous les paramètres sont des réglages (§3.28, §3.30) | `tree_holds_every_light` ; `decal_grid_overflow_loses_nothing` |
| `SHG-F5` shading classique piloté par le processeur, prépasse complète | aucun chemin classique : tout l'opaque passe par le tampon de visibilité de `014` (§3.7) | revue ; `014` `SHG-F5` |
| `SHG-F6` un lancement processeur par bac visible | un lancement par classe et par programme, toujours les mêmes, remplis par la carte (§3.9) | `dispatch_count_does_not_grow_with_lights_or_materials` |
| `SHG-F7` paramètre d'instance non regroupé, bloquant | écriture d'un mot et d'un bit sale, un seul envoi par image, aucune attente (§3.18) | `material_storm_keeps_frame_time` ; `material_change_allocates_nothing` |
| `SHG-F8` ordre de la frame = ordre du code | ordre par sections et ancres de `014` §3.9 et usages déclarés ; les options n'ajoutent aucune variante d'ordre (§3.7) | `frame_order_is_the_same_for_every_option` |
| `SHG-F9` décalcomanies une par une | dans leur grille, appliquées pendant la matière (§3.30) | `decal_count_draws_nothing` ; B9 |
| `SHG-F10` passes multipliées par type de tuile | une classe par tuile, un lancement par classe pour toutes les lumières (§3.8) | `dispatch_count_does_not_grow_with_lights_or_materials` |
| `SHG-F11` translucidité triée et éclairée à plein coût | hors de ce design (`024`) ; il lit le même arbre et `sample_lights` (§3.29) | revue de `024` |
| `SHG-F12` le mode stochastique garde un coût en lumières par case | coût en S × log₂ N par pixel, sans liste ; aucun rayon obligatoire (§3.28) | B-lum-2 |
| `SHG-F13` dimensions de permutation très larges | trois axes (classe, mode, décalcomanies), comptés à la préparation sous le budget de `013` (§3.9) | `shader_build.variants.list` ; `lighting_creates_no_pipeline_after_load` |
| `SHG-F14` G-buffer qui dépend de la configuration | un contrat unique de l'image intermédiaire, fixé ici et testé (§3.11) | `surface_contract_is_one` |
| `SHG-F15` deux familles de formules | un seul jeu de formules, énergie toujours conservée, aucun réglage de projet qui la coupe (§3.15) | `white_furnace_holds_for_every_lobe` |
| `SHG-F16` atlas de motifs de lumière redessiné chaque image | case redessinée seulement à son changement, capacité réglable, débordement dit (§3.32) | `light_pattern_redraws_only_on_change` |

## 8. Techniques appliquées

Le chemin de chaque plateforme et son état viennent de la table du §3.5
([017](017-exigences-existant-et-frontieres.md)).

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| T-RND-3 tampon de visibilité classé par matière | MUST | oui, pour sa part | lu dans `014` ; classe par tuile (DEC-331), commandes de pixels par programme (§3.8, §3.9) | à mesurer ici (`bench/matieres-commandes`) |
| T-RND-4 grille de lumières unique, arbre au-delà d'un seuil, un tirage par pixel sans réservoir | MUST | oui, sauf la grille | arbre au-delà d'un seuil, tirage par pixel sans réservoir ; la grille de lumières n'est pas écrite (US 10,803,655, §3.24 ; écart du §13.1) | à mesurer ici (B-lum-2) |
| T-RND-15 matières qui conservent l'énergie, couches | SHOULD ; MUST pour la multi-diffusion | oui | EON, GGX à multi-diffusion compensée, F82-tint, vernis (§3.15) | à mesurer ici (B4) |
| T-RND-20 lumières à surface par LTC, tables refaites par nous | SHOULD | oui | §3.26 | à mesurer ici (B4, B-lum-2) |
| T-RND-21 OpenPBR à l'import, modèle interne plus large, four blanc, identifiant 32 bits | MUST | oui | §3.14 à §3.16, §3.21 | à mesurer ici (B4) |
| T-RND-22, T-RND-23, T-RND-24, T-RND-25 peau, cheveux, yeux, tissu | SHOULD | réserve | classes réservées et interface de classe (§3.8, §3.20) ; écrits par le chantier des personnages | — |
| diffusion sous la surface de toute matière, film mince (couches d'OpenPBR 1.1) | — | oui | classes `subsurface` (profil tabulé à nous, éteinte jusqu'à l'avis du conseil, DEC-166) et `thin_film` (§3.20 bis, §3.20 ter) | à mesurer ici (B-sss, B4) |
| T-RND-26 surfaces mouillées | SHOULD | pour sa part | vernis d'eau paramétré par l'humidité, lu dans le champ météo du ciel (DEC-334) (§3.15) | à mesurer ici (B4) |
| T-RND-27 décalques sur un seul niveau de grille | SHOULD | oui | §3.30 | à mesurer ici (B9) |
| T-RND-28 banc de calibration permanent, table « capacité, chemin, repli » | MUST | oui | B4 (§12), §3.5 | à mesurer ici |
| T-RND-10 taux d'ombrage variable | SHOULD | oui, en calcul | décidé sur l'image courante seule (brevets de l'image d'avant évités, §3.12), demandé par `014` §13.6 | conçu, mesuré ici (B-VRCS) |
| T-RND-29, T-RND-30, T-RND-35 ombres | MUST, SHOULD | non ici | `024` ; ce design lit sa fonction de visibilité (§3.29) | — |
| T-RND-43 masques pour l'agrandisseur | MUST | pour sa part | réactivité et animation de pixel dans la table des matières (§3.16) | — |
| T-RND-50 scène immobile | MUST | pour sa part | §3.13 | à mesurer ici (`bench/scene-immobile-gpu`) |
| T-GPU-8 tuiles d'Apple | MUST (tuiles) | oui | image intermédiaire (le défaut) en mémoire de tuile quand la capacité est lue (DEC-293 (3), §3.10) | à mesurer ici (B2) |
| T-GPU-10, T-GPU-11 graphe compilé, pilotage niveau 1 | MUST | oui | lancements indirects à compte écrit par la carte (§3.9) | à mesurer ici |
| T-GPU-12 niveau 2 | SHOULD | oui, mesuré | commandes de calcul encodées par la carte sous Metal et sous Vulkan (`VK_EXT_device_generated_commands`), choisies par la table mesurée (§3.9) | Metal : à mesurer ici ; Vulkan : conçu sans être mesuré |
| T-IO-7 textures natives avec RDO | MUST (P4) | contrat | BC7, BC5, BC4 ; ASTC ; aucune compression neuronale (DEC-334, §3.19) | — |
| T-RND-14 compression neuronale | NICE | **non** | DEC-332, DEC-334 : aucune ; brevets US 12,802,279 et US 12,810,486 | — |
| T-NON-1, T-NON-2, T-NON-33 | interdits | respectés | aucun réservoir, aucun lot tiré par case, aucune liste de lumières, décalcomanies sur un seul niveau (§3.24, §3.27, §3.30 ; brevets : partie 022) | — |

### État de l'art

Recherche faite le 2026-12-18 (DEC-313), en plus de la mise à jour `013`, `014`, `015` du même jour.

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Commandes de pixels triées par (pipeline, tuile, matière), classes de tuiles de 32 × 32, mise à jour du G-buffer à part | id Software, GPC 2025 et GDC 2026 (étude `013` §2.2, [E7], [E9]) : passe opaque 9,43 → 7,5 ms, Xbox Series X, 1440p | C-10 : processeur indépendant des matières, moins de registres | oui (§3.8, §3.9) | B-cmd, B-tuiles |
| Fusion texture et lumière sans G-buffer | même source : « travail futur » chez id ; DEC-332 : mesurée au banc d'abord | C-10 : mémoire et bande passante | oui, mesurée (§3.10) | B-fusion |
| Arbre de lumières, tirage par descente selon l'importance | Conty Estevez, Kulla, HPG 2018, https://doi.org/10.1145/3233305 ; aucun brevet trouvé (2026-12-18) | C-10 : coût en log₂ N, hors des revendications d'AMD | oui, chemin unique au-delà du seuil (§3.24, §3.28) | B-lum-2 |
| Arbre parfait construit sur la carte par codes de Morton | Lin, Yuksel, I3D 2020, https://doi.org/10.1145/3384543 : 0,15 ms pour 12 146 lumières, 0,43 ms pour 10⁵, RTX 2080 | C-10 : construction sous la milliseconde, aucune sur le processeur | oui (§3.28) | B-lum-2 |
| Arbre à deux niveaux recalé | Moreau, Pharr, Clarberg, HPG 2019, https://doi.org/10.2312/hpg.20191191 : mise à jour 0,18 à 0,89 ms, erreur 8 à 30 fois sous le tirage uniforme | lumières mobiles nombreuses | option mesurée (§3.28) | B-lum-2 |
| Éclairage par tuiles « tolérant au débruiteur » (sous-tuiles brouillées) | Rock, Giesa, Selgrad, STAG 2026, https://files.jonasrock.net/rock2026dfts.pdf (étude `013` §2.1) | C-10 au-delà du seuil | **non** : il répartit une liste de lumières par tuile, couverte par US 10,803,655 (§3.24) | — |
| Arbre de lumières à importance gaussienne sphérique | Tokuyoshi et al. (AMD), SIGGRAPH Asia 2024, https://dl.acm.org/doi/10.1145/3680528.3687647 | qualité à temps égal | **non** pour l'instant : brevets d'AMD non cherchés sur cette méthode ; l'importance de Conty Estevez et Kulla à la place (§3.28) | B-lum-2 la comparera si le conseil l'admet |
| Éclairage direct stochastique d'Unreal (5,51 ms, PS5, 1080p, 941 lumières) | Narkowicz, Costa, SIGGRAPH 2025 (étude `013` §2.1, [E2]) | la barre à battre ; exige les rayons matériels, absents du M2 Max | non : liste reprojetée proche de US 11,948,246 ; rayons obligatoires | `bench/cmp-eclairage` |
| Fresnel à film mince préintégré (somme d'Airy, intégration spectrale en Fourier) | Belcour, Barla, ACM TOG 36(4), SIGGRAPH 2017, https://hal.archives-ouvertes.fr/hal-01518344v2 ; « currently recommended » par les notes d'OpenPBR, arXiv 2512.23696v2, 2026-01-14 | C-11 : irisation sans bandes ni scintillement | oui (§3.20 ter) | B4 contre la vérité spectrale |
| Ondelette « à trous » qui évite les bords, sans historique | Dammertz et al., HPG 2010 ; Hanika et al., Pacific Graphics 2011 | C-11 : bruit du mode arbre lissé sur 125 × 125 pixels en 25 lectures par passe | oui, défaut ; le bilatéral reste mesuré (§3.27) | B-lum-2 |
| Diffusion sous la surface : profil par marche aléatoire, tiré par une loi indépendante du profil | notre voie ; paramétrisation d'OpenPBR (libre parcours moyen), arXiv 2512.23696v2 | C-11 : cire, marbre, jade justes | oui, éteinte jusqu'à l'avis (§3.20 bis) | B-sss |
| Diffusion hybride tracée et réservoirs | Zhang, d'Eon (NVIDIA), SIGGRAPH 2025, Advances : 2,38 ms par noyau | — | **non** : réservoirs (DEC-149), rayons obligatoires | — |
| Métaux par F82-tint | OpenPBR 1.1.2, https://academysoftwarefoundation.github.io/OpenPBR (lu le 2026-12-18) : « the "F82-tint" model of [Kutz2021], which extends previous work by [Hoffman2019] » | C-11 : teinte de bord des métaux juste | oui (§3.15) | B4 |
| Diffus rugueux qui conserve l'énergie (EON) | Portsmouth, Kutz, Hill, JCGT 14(1), 2025, révisé le 2026-02-04, https://jcgt.org/published/0014/01/06/ ; article sous CC BY-ND 3.0 ; « chosen as the rough diffuse model used in [...] OpenPBR » | C-11 : diffus juste aux fortes rugosités, four blanc tenu | oui, écrit d'après les formules publiées (§3.15) | B4 contre Lambert et Chan |
| LTC pour GGX anisotrope | « Bringing Linearly Transformed Cosines to Anisotropic GGX », PACMCGIT 2022, https://dl.acm.org/doi/10.1145/3522612 (« a small 8⁴ look-up table », lu le 2026-12-18) | C-11 : lumières à surface sur métaux brossés | plus tard (avec la classe anisotrope) | B4 |
| Commandes de calcul encodées par la carte, pipeline choisi par commande | Apple, `MTLIndirectComputeCommand.setComputePipelineState`, macOS 11+, https://developer.apple.com/documentation/metal/mtlindirectcomputecommand/setcomputepipelinestate(_:) ; Khronos, `VK_EXT_device_generated_commands`, ensembles d'exécution indirects, https://docs.vulkan.org/spec/latest/chapters/device_generated_commands/generatedcommands.html (lus le 2026-12-18) | C-10 : aucun lancement vide pour un programme absent de l'image | oui, mesuré (§3.9) | B-cmd |
| Taux d'ombrage choisi par l'analyse de couleur d'une image précédente | Qualcomm, US 2023/0086288 A1 (demande, lue le 2026-12-18) | — | **non** : décision sur l'image courante seule (§3.12) | — |
| Taux d'ombrage variable en calcul | Fuller, Hammer, Graphics Programming Conference 2025 ; Microsoft, avril 2026, https://developer.microsoft.com/en-us/games/articles/2026/04/variable-rate-compute-shaders-doom-the-dark-ages/ : 1 à 2 ms ; brevets Microsoft US 10,388,063, Intel US 9,934,606, NVIDIA US 10,930,022 (lus le 2026-12-18) | C-10 | oui, décidé sur l'image courante seule ; éteint jusqu'au banc et au conseil (§3.12) | B-VRCS |
| Listes de lumières par tuile ou par grappe (tiled, clustered), culling 2,5D | Harada, SIGGRAPH Asia 2012, https://dl.acm.org/doi/10.1145/2407746.2407764 ; Olsson et al., HPG 2012 ; **brevets AMD US 10,803,655 (rev. 1 et 11, actif jusqu'au 2036-01-11, lu le 2026-12-18) et US 12,136,165** | moins de travail par pixel aux bords d'objets | **non** : couvert ; notre voie : l'arbre sans liste (§3.24) | — |
| Compression neuronale des textures | NVIDIA RTX NTC 0.10.1-beta ; brevets US 12,802,279 et US 12,810,486 (étude `015`) | mémoire | **non** (DEC-332, DEC-334) | — |
| Matières hybrides neuronales, ombrage inféré depuis le tampon de visibilité | EGSR 2026 ; arXiv 2612.25612 (étude `014` §2.5) | — | non : tracé de chemins, entraîné par scène | — |

### Notions tirées de Trillion3D

Études `009` à `012`, lues en entier. Ce que Trillion3D tient de l'app de référence (classe 1) ne se
reprend pas.

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que ce design en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| D-18 : surfaces éclairées sans source, ambiances en dur | **retenu** : seule une source déclarée éclaire ; la vue « sans lumière » est un mode de débogage (§3.33) | `no_light_no_light` |
| EX-10 de l'étude Trillion3D : GGX en `f32` à la rugosité plancher fait des anneaux (2 685 valeurs pour 5 000 directions) | **retenu** : la distribution se calcule par le produit vectoriel, testée à la rugosité plancher | `ggx_has_no_rings_at_the_floor_roughness` |
| EX-10 de l'étude Trillion3D : diffus rugueux conservatif, tables de compensation | **retenu** sous sa forme publiée (EON, Turquin), mesuré contre Lambert et Chan | B4 |
| D-33 : débordement des demi-flottants sans pré-exposition | **retenu** : toute écriture multipliée par la pré-exposition de `024`, bornée à la plus grande valeur finie du format | `exposure_jump_keeps_lighting_finite` |
| EX-9 de l'étude Trillion3D : tuiles classées en trois classes, programmes taillés par classe ; grille de 64 px et 32 tranches (classe 2) | **dépassé** : tuiles de 32 px, classes ouvertes à de nouveaux modèles ; lumières par un arbre, sans grille (brevet) ; tailles mesurées | B-tuiles, B-lum-2 |
| EX-8 de l'étude Trillion3D : unités de lumière, dont un « sans unité » | **dépassé** : unités physiques seulement (candela, lumen, lux, nit), aucun « sans unité » | `light_units_round_trip` |
| EX-11 de l'étude Trillion3D : ombre de surface, de transmission, de contact par lumière | **retenu** pour la forme de l'interface lue chez `024` (§3.29) | — |
| Lumières échantillonnées guidées par l'historique (module éteint ; Q-11 de l'étude) | **non** : guidage par l'historique proche de US 11,948,246 ; notre arbre n'a pas d'historique, et il est en P3 | — |
| D-34 : image trop longue, chien de garde de macOS | **porté par** `012` (bandes coupables) ; la construction de l'arbre est `splittable` | essai de `012` |

### Export web

| Fonction du système | À l'export web | Ce que fait l'export |
|---------------------|:---:|----------------------|
| Classes de tuiles, lancements indirects | gardée (chemin 2) | calcul WebGPU ; niveau 1 seul (aucun encodage par la carte) |
| Fusion ou image intermédiaire | gardée (chemin 2) | la table mesurée du navigateur choisit ; pas de mémoire de tuile |
| Arbre de lumières, mode exact | gardée (chemin 2) | mêmes passes ; tri par base en WebGPU |
| Lumières à surface (LTC) | gardée (chemin 2) | mêmes tables |
| Reconstruction du bruit | gardée (chemin 2) | même passe ; tirages réduits par le niveau de rendu |
| Taux d'ombrage en calcul | gardée (chemin 2) | même passe |
| Chemin 1 (le moteur de Trillion3D) | convertie | matières ramenées à son modèle ; lumières converties en ses types et unités ; décalcomanies à son équivalent s'il existe, sinon perdues et dites au rapport d'export (DEC-060) |

## 9. Surface de commande

Domaines `material` et `lighting` (un par module). Les sous-modules ajoutent leurs commandes sous le
même domaine ; elles n'existent que s'ils sont pris. Les composants (`LightSource`, `ProjectedDecal`,
`MaterialParams`) se posent par les commandes du monde (`entity.*`, `component.*`) : aucun second
chemin.

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `material.status` | — | module pris, classes déclarées, programmes, matières vivantes, octets de la table, envois de la dernière image, chemin de fusion par classe et sa raison | lecture | non | — |
| `material.list` | `page`, `filter?` (classe, programme, asset) | identifiants, noms, classe, programme | lecture | non | — |
| `material.get` | `material` | enregistrement complet, paramètres nommés, textures, classe, drapeaux, propriétaires | lecture | non | — |
| `material.create` | `base?`, `params` | `MaterialId` | crée une matière d'exécution (copie d'une matière ou paramètres donnés) | non | `material.created` |
| `material.destroy` | `material` | — | rendue après son dernier propriétaire et les images en vol | oui | `material.destroyed` |
| `material.param.set` | `material`, `name`, `value` | état relu | un mot écrit, envoyé à l'image suivante | non | — |
| `material.param.get` | `material`, `name` | valeur | lecture | non | — |
| `material.set.get`, `material.set.bind` | `set`, `slot`, `material` | état | lie une matière à un emplacement d'un jeu | non | — |
| `material.globals.set`, `material.globals.get` | `name`, `value` | état | paramètre global des matières (DEC-325 Q-7) | non | — |
| `material.class.list` | — | classes, module qui la déclare, coût mesuré, tuiles de la dernière image | lecture | non | — |
| `material.cost.read` | `view?`, `top?` | par classe et par programme : tuiles, pixels, temps de la carte ; par matière : pixels, sur demande, les `top` premières | lecture différée | non | — |
| `material.subsurface.status` (`material_subsurface`) | `view?` | sous-module pris, allumé ou non et pourquoi (avis du conseil attendu), tuiles de la classe, points par pixel, version de la table, temps de la carte | lecture différée | non | — |
| `material.import.openpbr` | `document` (paramètres OpenPBR) | `MaterialId` et écarts dits | convertit par le contrat du §3.21 | non | `material.created` |
| `material.tables.rebuild` | `table` (`energy`, `ltc`, `subsurface`, `thin_film`) | numéro | refait une table en fond, l'échange au point de service | non | `material.table_ready` |
| `lighting.status` | — | modules pris, lumières par sorte, mode de chaque vue et tirages, budget, astres posés par `024`, envois de la dernière image | lecture | non | — |
| `lighting.light.list` | `page`, `filter?` | entités, sorte, place, unités | lecture | non | — |
| `lighting.light.get` | `entity` | enregistrement, `LightId`, portée calculée, tirages reçus par vue (dernière image lue) | lecture | non | — |
| `lighting.tree.stats` | — | lumières, profondeur, octets, constructions et recalages par seconde, temps de la carte | lecture différée | non | — |
| `lighting.decals.grid.stats` (`lighting_decals`) | `view?`, `images?` | cases, entrées, maximum et moyenne par case, débordements, cases repliées | lecture différée | non | — |
| `lighting.cost.read` | `view?`, `top?` | par lumière : tirages ou pixels, coût estimé ; par mode : vues, temps de la carte | lecture différée | non | — |
| `lighting.debug.view` (`lighting_diag`) | `view`, `mode` (`none`, `light_samples`, `tree_depth`, `decal_cells`, `tile_class`, `light_mode`, `material_id`, `decal_count`, `surface {canal}`, `unlit`, `white_furnace`, `energy_loss`, `shading_rate`, `cost`, `resolve_filter`, `subsurface_radius`, `thin_film_thickness`) | état | une passe de diagnostic remplace `Lighting` | non | — |
| `lighting.policy.list`, `lighting.policy.set`, `lighting.policy.measure` | `device`, `key`, `value` | table : fusion par classe, ordre des pixels, encodage des lancements, forme de l'arbre | lecture, forçage, mesure en fond | non | `lighting.policy_measured` |
| `lighting.profile.list`, `lighting.pattern.list` | — | profils chargés, cases de l'atlas des motifs, versions | lecture | non | — |
| `lighting.decal.list`, `lighting.decal.get` (`lighting_decals`) | `page` ou `entity` | décalcomanies, ordre, cases touchées | lecture | non | — |

**Événements** : `material.created`, `material.destroyed`, `material.table_ready`,
`material.program_fallback`, `lighting.decals.grid_overflow`, `lighting.light_units_clamped`,
`lighting.pattern_atlas_full`, `lighting.policy_measured`, `lighting.section_fallback` ; émis
seulement s'il existe un abonné ; ceux qui se répètent sont regroupés par point de service.

**Codes** : `material.unknown`, `material.unknown_param`, `material.wrong_type`,
`material.class_unknown`, `material.set_slot_out_of_range`, `material.openpbr_unsupported` ;
`lighting.unknown_light`, `lighting.units_invalid`, `lighting.profile_invalid`,
`lighting.capability_missing`, `lighting.module_not_chosen`.

Les actions qu'Unreal n'expose que par code ou par l'éditeur (spec §16 : ordre des passes, politique de
tri, empaquetage, réglage d'une lumière précise, paramètre d'une instance) sont ici des commandes ou
des réglages. Rien n'est accessible seulement par l'interface graphique.

### Réglages

[022-reglages-stack-brevets-tests-et-mesures.md](022-reglages-stack-brevets-tests-et-mesures.md)

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| les lignes de `LightSource` (sorte, unité, intensité, couleur ou température, portée, forme, volets, profil, canaux) avec l'unité affichée et la conversion | lignes d'inspecteur (réflexion) | `t3dd_editor` | `eclairage-matieres-editeur` | `component.set` |
| les lignes de `ProjectedDecal` et sa boîte dans la vue | lignes d'inspecteur, aides de `014` §3.18 | `t3dd_editor` | `eclairage-matieres-editeur` | `component.set`, `render.helpers.draw` |
| la matière de l'objet choisi : paramètres nommés, classe, textures, programme | lignes d'inspecteur | `t3dd_editor` | `eclairage-matieres-editeur` | `material.get`, `material.param.set` |
| le panneau « Éclairage » : lumières par sorte, mode et tirages par vue, budget, arbre, débordements des décalcomanies, coûts par classe, par lumière, par matière, table de politique et bouton de mesure | panneau | `t3dd_editor` | `eclairage-matieres-editeur` | `lighting.status`, `lighting.tree.stats`, `lighting.decals.grid.stats`, `lighting.cost.read`, `material.cost.read`, `lighting.policy.*` |
| le menu de diagnostic de la vue (les modes de `lighting.debug.view`) | vue de diagnostic | `t3dd_editor` | `eclairage-matieres-editeur` | `lighting.debug.view` |

Rien n'est accessible seulement par ces panneaux : ils n'appellent que des commandes du tableau.

## 10. Stack et dépendances

[022-reglages-stack-brevets-tests-et-mesures.md](022-reglages-stack-brevets-tests-et-mesures.md)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| Une passe de tramage par lumière (le défaut d'Unreal) | simple, chaque lumière a son état | coût processeur et relectures linéaires en lumières (SHG-F1) ; aucun test de bornes de profondeur sur Apple8 (spec §17.3) |
| Grille de lumières en grappes, listes exactes par case (Olsson 2012), même sans masque de profondeur ; liste des lumières de la vue triée contre le cône | coût par case, sans bruit, éprouvée | toute liste d'indices de lumières qui affectent un pixel est dans les revendications 1 et 11 de US 10,803,655 (AMD, jusqu'en 2036) ; DEC-332, DEC-346 (§3.24) |
| Sous-tuiles brouillées sur une liste par tuile (DFTS) | divise le coût par pixel | repose sur une liste par tuile (même brevet) ; ensembles par subdivision proches de US 12,299,801 |
| Rééchantillonnage par réservoirs (DEC-303 (1)) | qualité par échantillon | brevets ; DEC-149 prime (DEC-325) |
| Liste de lumières visibles reprojetée d'une image à l'autre (la forme publiée d'Unreal) | bon guidage | proche de US 11,948,246 (étude `015` §3) ; DEC-149 |
| Variante « tête exacte, queue sous-échantillonnée » | moins de variance quand peu de lumières dominent | choisit un sous-ensemble selon un poids : proche de US 12,299,801 et US 11,663,773 (étude `015` §3) |
| Capacité de liste par tuile fixée en mémoire partagée | rapide, simple | proche de US 12,361,633 (« sous-ensemble dont les données tiennent dans le cache ») et liste par tuile (US 10,803,655) |
| Culling 2,5D par masque de profondeur de tuile | moins de lumières aux bords d'objets | brevets AMD US 10,803,655 et US 12,136,165 |
| Taux d'ombrage tiré de l'image d'avant (luminance reprojetée) | la forme publiée par id et Xbox | US 10,388,063 (Microsoft, jusqu'en 2037) ; décision sur l'image courante à la place (§3.12) |
| Grille hiérarchique pour les décalcomanies | construction plus rapide | US 12,064,688 (Activision), T-NON-33 ; un seul niveau (§3.30) |
| G-buffer large toujours écrit (format de matière en couches d'Unreal) | un seul chemin, simple à déboguer | 20 à 80 octets par pixel ; ici 16 octets par défaut, la fusion par clé quand le banc la montre plus rapide (DEC-350) |
| Un pipeline par matière | matière uniforme par vague, aucun branchement | lancements et pipelines croissants avec les matières (SHG-F6) ; un programme ne change que pour un graphe compilé (§3.9) |
| Pointeurs de tampons de constantes copiés dans des tables | modèle de liaison classique | état périmé (CL-9) ; ici, des indices dans une table unique |
| Compression neuronale des textures | mémoire divisée | brevets NVIDIA, AMD ; DEC-334 |
| Échantillonnage stochastique par rayons pour les lumières à surface | une méthode pour toutes les formes | bruit, rayons matériels absents d'Apple8 ; LTC sans bruit (§3.26) |
| Grille « deux niveaux » pour les décalcomanies | construction plus rapide | une liste fine tirée d'une grossière : US 12,064,688, T-NON-33 (§3.30) |
| Lambert seul pour le diffus | le moins cher | perd de l'énergie et l'aplatissement des surfaces rugueuses ; mesuré contre EON (B4) |

## 12. Plan de tests et de mesures

[022-reglages-stack-brevets-tests-et-mesures.md](022-reglages-stack-brevets-tests-et-mesures.md)

## 13. Écarts, risques, questions ouvertes

[023-ecarts-demandes-questions-et-lots.md](023-ecarts-demandes-questions-et-lots.md)

## 14. Découpage en lots

[023-ecarts-demandes-questions-et-lots.md](023-ecarts-demandes-questions-et-lots.md)

## 15. Précisions après validation

Une précision s'écrit dans le texte du design, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Manques vus à la relecture écrits avant validation.
