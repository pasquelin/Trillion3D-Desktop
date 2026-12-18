# Suivi du tour de recherche (DEC-150)

Le mainteneur veut savoir, pour chaque fonctionnalité, ce qui se fait de mieux. Il veut que
l'étude reprenne chaque spec et chaque module, mécaniques de jeu comprises, avec pour but
120 images par seconde et une image réaliste. La meilleure solution doit ensuite être
inscrite et verrouillée.

Chaque ligne donne une étude de `docs/references/`. Les specs couvertes se trouvent dans
`docs/specs/`. Une étude est **verrouillée** quand trois conditions sont remplies :
- chaque recommandation retenue est entrée dans `docs/regles/03-techniques-de-pointe.md`, avec son
  chantier et sa mesure ;
- l'étude est inscrite comme entrée obligatoire dans le brief du chantier ;
- les questions qu'elle pose au mainteneur sont tranchées dans `docs/specs/000-etudes/suivi/decisions.md`.

Dès lors, la relecture de conformité refuse tout design qui l'ignore.

| Vague | Étude | Specs et modules couverts | Chantiers | État |
|:---:|-------|---------------------------|:---:|------|
| — | `etude-multijoueur.md` | `reseau.md` ; serveurs, canaux | P1, P9, P9b | écrite, décisions DEC-136, DEC-137 et DEC-147 |
| — | `etude-debug.md` | outils de débogage dans l'éditeur et dans le jeu | P1, P8 | écrite, décision DEC-144 |
| — | `etude-equipe.md` | travail en équipe par git | P1, P4, P8 | écrite, décisions DEC-143 et DEC-145 |
| — | `etude-rendu.md` | `illumination-globale.md`, `geometrie-virtualisee.md` ; ciel, LOD, HLOD, végétation | P3, P3c, P4, P6c, P10 | écrite, décisions DEC-138, DEC-142 et DEC-146 |
| — | `etude-brevets-lumiere.md` | brevets de la lumière indirecte | P3c, P10 | écrite, décision DEC-149 |
| — | `etude-modeles-ia.md` | modèles d'IA | P8c | écrite |
| 1 | `etude-p1-socle-memoire.md` | `core.md`, `core-memoire-conteneurs.md`, `modules-et-build.md` | P1 | verrouillée (DEC-151 à DEC-154) |
| 1 | `etude-p1-ordonnanceur-frame.md` | `core-taches-threads.md`, `core-boucle-de-frame.md` | P1 | verrouillée (DEC-151 à DEC-154) |
| 1 | `etude-p1-ecs.md` | `core-modele-objet.md` | P1 | verrouillée (DEC-151 à DEC-154) |
| 1 | `etude-p1-commandes-reglages-scene.md` | `pilotage-et-automatisation.md` | P1 | verrouillée (DEC-151 à DEC-154) |
| 2 | `etude-gpu-shaders.md` | `rhi.md`, `shaders-et-pipelines.md`, `render-graph.md` ; plusieurs GPU | P2, P3 | verrouillée (DEC-155 à DEC-158); brevets « non tranchés » à finir |
| 2 | `etude-affichage-latence.md` | `presentation-et-latence.md` ; HDR, fréquence variable, régularité | P2 | verrouillée (DEC-155 à DEC-158); brevets « non tranchés » à finir |
| 2 | `etude-matieres-eclairage.md` | `renderer-scene-et-culling.md`, `renderer-shading-et-eclairage.md` ; peau, cheveux, yeux, tissu, eau, nombreuses lumières | P3, P3c, P3d, P4, P6b | verrouillée (DEC-159 à DEC-162); brevets « non tranchés » à finir |
| 2 | `etude-ombres.md` | `ombres-virtuelles.md` | P3, P3c, P10 | verrouillée (DEC-159 à DEC-162); brevets « non tranchés » à finir |
| 2 | `etude-image-temporelle.md` | `upscaling-temporel.md` ; anti-crénelage, génération d'images, flou, profondeur de champ, tonalité | P3, P3c | verrouillée (DEC-163, DEC-165) ; brevets à faire relire (trois brevets NVIDIA cités par T-NON-5) |
| 2 | `etude-brevets-rendu.md` | brevets des études GPU, affichage, matières et ombres (génération d'images, reprojection, ombres à pages, peau, cheveux, transparence, tirage de lumières) | P2, P3, P3c, P10 | verrouillée (DEC-166, DEC-167); brevets « non tranchés » à finir |
| 3 | `etude-assets-streaming.md` | `assets-registre-et-cook.md`, `assets-chargement-et-streaming.md`, `texturing-virtuel.md` ; compression des textures, entrées-sorties | P4 | verrouillée (DEC-167); brevets « non tranchés » à finir |
| 3 | `etude-physique.md` | `physique.md` ; personnage, véhicules, destruction, tissu, fluides | P5 | verrouillée (DEC-174 à DEC-176) ; brevets à faire relire |
| 3 | `etude-animation.md` | `animation.md` ; motion matching, cinématique inverse, visages | P6b | verrouillée (DEC-178 à DEC-180) ; brevets à faire relire |
| 3 | `etude-audio.md` | `audio.md` ; son spatial, propagation, mixage | P6b | verrouillée (DEC-185 à DEC-187) ; brevets à faire relire |
| 3 | `etude-interface-jeu.md` | `interface-en-jeu.md` ; texte, mise en page, accessibilité | P6b | verrouillée (DEC-191 et DEC-192) ; brevet Loop-Blinn à confirmer, brevets à faire relire |
| 4 | `etude-pnj-navigation.md` | PNJ et IA de jeu, perception, navigation, foules (O-3) | P6d | verrouillée (DEC-170 à DEC-172) ; brevets à lire |
| 4 | `etude-monde-ouvert.md` | `monde.md` ; grands mondes, streaming, génération procédurale, terrain, eau | P6, P6c | verrouillée (DEC-195 à DEC-198) ; brevets à faire relire |
| 4 | `etude-effets-visuels.md` | particules, effets, décalques, destruction visuelle | P1, P2, P3, P3c, P4, P5, P6b, P6c, P6e, P9, P10 | verrouillée (DEC-199 à DEC-202) ; brevets à faire relire |
| 4 | `etude-code-de-jeu.md` | `script-et-code-de-jeu.md` ; rechargement à chaud, mécaniques courantes (caméra, contrôleur, inventaire, sauvegarde, dialogues, quêtes) | P7 | verrouillée (DEC-203 à DEC-206) ; brevets à faire relire |
| 4 | `etude-editeur.md` | `editeur.md` ; séquenceur et cinématiques | P3b, P8 | verrouillée (DEC-207 à DEC-210) ; brevets à faire relire |
| 4 | `etude-usages-hors-jeu.md` | séquenceur et cinéma (rendu image par image, export vidéo, passes de composition), architecture et industrie (CAO, BIM, USD, configurateurs, jumeaux numériques), production virtuelle et télévision (murs LED, suivi de caméra, code temporel, incrustation, sorties vidéo), réalité virtuelle et augmentée (OpenXR) | P1 pour ce qu'il doit prévoir ; P6e, P9c, P11 (DEC-182) | verrouillée (DEC-181 à DEC-184) ; brevets à faire relire |
| 5 | `etude-export-web.md` | WebGPU, WebAssembly, export vers Trillion3D | P8b | verrouillée (DEC-211 à DEC-215) ; brevets à faire relire |
| — | `etude-herbe.md` | `terrain-et-vegetation.md` (flux D, herbe) ; herbe en brins sur GPU, profils jeu et cinéma, interface | P6c, P3c, P6b, P10 | écrite (2026-12-15) ; à verrouiller par décision du mainteneur |
| 5 | `etat-de-l-art.md` | la carte complète : sujet par sujet, la meilleure technique, sa source, son chantier | tous | écrite ; carte, pas de recommandation nouvelle |
| — | `etude-arbres.md` | `terrain-et-vegetation.md` (flux E, feuillage) ; arbres et buissons : assemblages, lointain continu, vent hiérarchique, taille réelle, profils jeu et cinéma, interface | P6c, P3, P3b, P3c, P6e, P10 | écrite (2026-12-15) ; à verrouiller par décision du mainteneur |
