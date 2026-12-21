# P2 — Couche GPU bindless, render graph, présentation à faible latence

| | |
|---|---|
| **But** | Une couche GPU fine et bindless, un render graph qui automatise barrières et mémoire transitoire, tous les pipelines compilés au chargement, et une présentation à faible latence. |
| **Specs d'entrée** | `rhi.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, `presentation-et-latence.md` |
| **Designs à produire** | `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P1 validé pour le code ; **les designs s'écrivent dès le 2026-11-27, pendant la fin de P1 (DEC-240)**, sur la neuvième place, dans l'ordre `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` ; **le code des seules crates-frontière de `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` part dès ce design validé, sur deux places de plus (DEC-242)** |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `etude-gpu-shaders.md` | modèle de liaison unique, graphe compilé et gardé, pilotage par le GPU en trois niveaux, pipelines en morceaux, second GPU dans l'API, débogage en trois étages (T-GPU-9 à T-GPU-17, DEC-155 à DEC-158) |
| `etude-affichage-latence.md` | pilote de rythme, attente du système, entrée sur fil dédié, plafond de fréquence variable, HDR par profil, interface de mode basse latence, reprojection de rotation, images rendues contre affichées (T-LAT-8 à T-LAT-16) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/002-etudes-etude-brevets-rendu.md` | rotation seule et module de génération d'images éteint, sans décalage de position avant avis (T-LAT-14, T-NON-4, T-NON-8) |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/002-etudes-etude-image-temporelle.md` | capacités de multiplication matricielle et point d'accroche de la génération d'images (T-RND-45) |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | capacités d'éparse, de retour d'échantillonnage, de file de copie, interface de lecture de fichiers de la plateforme (T-IO-8, T-IO-9) |
| `etude-p1-ordonnanceur-frame.md` | attente précise propre à Windows, mode `follow_sim` (T-CPU-17, T-CPU-21) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | détection des capacités de calcul GPU avec les deux chemins par effet, et module de tâches de calcul partagé avec la physique d'effets (T-PHY-9 ; DEC-174) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | file de calcul de fond à priorité et tampons persistants par plages pour le skinning et les foules (T-ANI-11) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | module `xr` (OpenXR et chemin visionOS, « vues » au pluriel, boucle de pose pilotée par l'horloge extérieure), entrées de suivi de caméra, reprojection de rotation seule, regard et mains jamais journalisés ; brevets du rendu fovéal relus avant le design (T-XR-1 à T-XR-7, T-NON-21 ; DEC-182, DEC-184) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | répartiteur : travaux audio à version GPU déclarée en fond, chemins à mémoire unifiée et séparée (T-AUD-9 ; DEC-173) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | lecture des réglages système d'accessibilité, manette, tactile, saisie de texte, HDR et blanc de papier pour l'interface (T-UI-7, T-UI-9) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | dessin indirect et lancement indirect portés partout, arguments écrits par le GPU, horodatages GPU par effet, tri stable par indice de naissance, calcul de fond à basse priorité, table des chemins par effet (T-EFX-1, T-EFX-24, T-EFX-28, T-EFX-29 ; DEC-201, DEC-202) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | interfaces d'entrée par plateforme derrière la couche d'intentions, échantillon d'entrée lu au dernier instant, licences des bibliothèques de manettes lues contre `deny.toml` (T-JEU-11, T-JEU-13, T-NON-47, T-NON-51 ; DEC-206) |
| `etude-editeur.md` | surface de présentation par fenêtre à rythme propre, export et import de surfaces partagées entre processus sur Metal, D3D12 et Vulkan, lecture du tampon d'identifiants, recompilation de shaders en fond (T-EDI-1, T-EDI-6, T-EDI-7, T-EDI-11 ; DEC-207) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | chemin 2 : réalisation WebGPU de la couche d'accès, limites demandées à l'ouverture, liaison bornée, une seule file, familles de pipelines par capacité, Slang vers WGSL validé par deux validateurs, refus nommé d'un shader à rayons, à mesh ou à tessellation ; chemin 1 : rien à écrire, Trillion3D fait le rendu (T-WEB-12 à T-WEB-14, T-NON-65 ; DEC-215) |

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` | API GPU bindless, modèle de threads, durée de vie des ressources, files multiples, lectures asynchrones, diagnostic ; les trois backends sont conçus et implémentés (DEC-148) | `t3dd_gpu`, `t3dd_gpu_metal`, `t3dd_gpu_vulkan`, `t3dd_gpu_d3d12` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` | Déclaration des passes, barrières automatiques, aliasing des ressources transitoires, ordonnancement du calcul asynchrone, enregistrement parallèle, graphe inchangé quand rien ne change | `t3dd_render_graph` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` | Deux langages de shader au choix, Slang et Rust, derrière une même forme intermédiaire ; ubershaders et spécialisation tardive, compilation de tous les pipelines au chargement, cache sur disque, compteur de compilations | `t3dd_shader` |
| `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` | Fenêtrage, entrées brutes lues au plus tard, late latching, frames en vol, limiteur de FPS, marqueurs de latence | `t3dd_platform`, `t3dd_input`, `t3dd_present` |

## Deux langages de shader (DEC-026)

Le brief imposait Slang. Le mainteneur admet deux langages, choisis par un réglage :

| Langage | Rôle | État |
|---------|------|------|
| Slang | langage des shaders du moteur (DEC-031), et choix par défaut d'un projet | mûr ; compile directement vers Metal, Vulkan et Direct3D |
| Rust | ouvert aux shaders d'un projet qui veut rester tout en Rust | l'outillage est expérimental et lié à une version précise du compilateur ; la sortie vers Metal passe par une conversion `[à vérifier en P2]` |

Ce que `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` doit établir :

- les deux langages aboutissent à la **même forme intermédiaire** ; tout ce qui suit
  (réflexion des données attendues, spécialisation, pipelines, cache) est commun ;
- les **mêmes garanties** valent pour les deux : aucun pipeline compilé après le
  chargement (C-3), aucune explosion de variantes (D6) ;
- le choix est un **réglage** (règle n°4), par projet et par shader, lisible et
  modifiable par commande ;
- le chemin Rust est mesuré sur la machine de référence avant d'être promis : temps de
  compilation, qualité du code généré, couverture des fonctions du GPU ;
- si le chemin Rust ne tient pas ces garanties sur Metal, le design le dit et propose
  quoi faire : c'est un risque suivi (R-20).

## Frontières non Rust (DEC-042)

Parler à Metal, à Vulkan, à Direct3D ou au compilateur de shaders, c'est appeler du code
qui n'est pas du Rust : Rust y impose le mot `unsafe`. Les designs de P2 demandent donc,
section « Frontières non Rust », les crates-frontière dont ils ont besoin. Chacune
n'enveloppe qu'une bibliothèque, n'abrite aucune logique du moteur, et n'existe qu'une
fois inscrite dans `tools/frontieres-autorisees.txt` par l'agent qui conduit le chantier,
dossier fait (DEC-083, DEC-086). Tout le reste de
P2 est du Rust sûr.

## Défauts visés

| Défaut | Ce que P2 doit montrer |
|--------|------------------------|
| D3 | Le troisième étage du pipeline (GPU N-1) est en place ; la simulation n'attend pas le rendu. |
| D6 | Zéro compilation de pipeline après le chargement, compteur à l'appui. |
| D7 | L'API de la couche GPU n'est pas centrée sur le draw individuel : elle rend le rendu piloté par le GPU naturel. |
| D8 | Aucune transition ni barrière écrite à la main par l'auteur d'une passe. |
| D4 | Pas d'allocation par commande ni par soumission. |
| D15 | Entrées lues au plus tard, deux frames en vol au plus, pacing régulier. |
| D16 | Rien n'est soumis au GPU quand rien ne change. |

## Techniques

| MUST dans la première version | SHOULD avant la fin du chantier |
|-------------------------------|---------------------------------|
| T-GPU-1, T-GPU-2, T-GPU-3, T-GPU-4, T-GPU-5, T-LAT-1, T-LAT-2, T-LAT-3, T-LAT-4, T-LAT-5, T-LAT-6 | T-GPU-6, T-GPU-7, T-GPU-8 (architecture à tuiles des GPU Apple, DEC-070) |

Statut sur la machine de mesure du moment : Metal est mesuré. Vulkan et D3D12 sont
implémentés et vérifiés en CI par des pilotes logiciels (Vulkan sous Linux, D3D12 sous
Windows), mesurés dès qu'une machine adaptée existe (DEC-148) ; Reflex et Anti-Lag 2 sont
conçus sans être mesurés (DEC-047 et DEC-048). T-LAT-5 n'a pas
d'équivalent Apple : la latence se mesure par les marqueurs du moteur.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| C-3 zéro compilation de pipeline | `bench/pipelines-chargement` | compteur lu par commande |
| C-5 scène immobile, côté GPU | `bench/scene-immobile-gpu` | seuil proposé dans `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` |
| C-6 régularité | `bench/pacing` | écart-type < 0,5 ms |
| C-7 latence entrée → affichage | `bench/latence` | protocole défini dans `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` |
| C-1, C-2, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p2-fenetre` — une fenêtre, un rendu bindless minimal, une caméra à
late latching, pilotable par commandes et lançable sans fenêtre.

P2 branche aussi les zones GPU de Tracy, définies en P0.

## Préparer la comparaison avec l'app de référence (DEC-050, DEC-069)

P3 ouvre la comparaison ; elle se prépare ici, pendant que la couche GPU se construit.
Un agent de mesures écrit les fiches des bancs `cmp-objets-dynamiques` et
`cmp-geometrie-massive` selon `docs/regles/gabarits/banc.md` ; le mainteneur lance l'app de référence.

- Les scènes sont décrites sans ambiguïté, pour être reconstruites à l'identique des deux
  côtés : objets, triangles, lumières, trajectoire de caméra, résolution, durée.
- Le réglage de l'app de référence est écrit : son meilleur réglage raisonnable pour la scène, jamais
  bridé (`docs/regles/05-criteres-chiffres.md`, « L'app de référence est le minimum »).
- Les chiffres de l'app de référence sont relevés une première fois sur la machine de référence : ils
  fixent le minimum à dépasser (C-10) avant que le renderer existe, et la cible du double.
  Deux relevés par scène : sans ombres, ciel ni post-traitement, pour P3 (DEC-065), et
  sur image complète, pour P3c.
- Le rendu hors temps réel de l'app de référence, qui sert d'image de référence à C-11 à partir de P3c
  (DEC-075), est essayé sur la machine de référence. S'il n'y tourne pas, le rapport de P2
  le dit et le mainteneur choisit une autre référence. La mesure d'écart et la mesure de
  stabilité s'arrêtent dans `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` (question O-18).

## Surface de commande minimale

- device et fenêtre : lister les adaptateurs, créer et fermer une fenêtre, changer de
  mode de présentation, régler le limiteur et le nombre de frames en vol ;
- pipelines : lister, lire le compteur de compilations, vider et préchauffer le cache ;
- render graph : lire le graphe compilé, les passes, les ressources, les durées de vie ;
- mesure : lire les temps CPU et GPU par passe, les marqueurs de latence ;
- capture : enregistrer l'image d'une frame dans un fichier ;
- entrées : injecter un événement d'entrée (touche, souris, manette, toucher) par le même chemin
  que l'entrée réelle, pour les tests et les agents ; une IA doit pouvoir jouer (PIL-13, DEC-132).

## Machine de référence

- La machine annonce Metal 4 ; le brief dit Metal 3 (DEC-049).
- Metal n'a pas de familles de files comme Vulkan : la traduction de « plusieurs files
  avec timelines » est à établir.
- Pas de mode de présentation nommé Mailbox : l'équivalent est à construire.
- Écran à fréquence variable et résolution native élevée : fixer résolution et fréquence
  dans chaque fiche de banc.
- Les GPU Apple sont des GPU à tuiles. Le backend Mac de l'app de référence ne s'en sert pas : il ne
  se déclare pas « GPU à tuiles », n'emploie pas les cibles sans mémoire sur Mac, et ne
  fusionne donc pas ses passes (`specs/rhi.md`). `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` et `docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/001-render-graph-sommaire-et-validation.md` disent ce
  que le moteur en tire, mesure à l'appui (T-GPU-8) : c'est un des leviers de C-10.
- Le backend Metal de l'app de référence n'emploie aucune interface de Metal 4 (`specs/rhi.md`) : ce
  que Metal 4 apporte se mesure ici (DEC-049).

## Points d'attention tirés des specs

**Couche GPU de l'app de référence**
- Dans l'app de référence, les transitions d'état sont à la charge de l'appelant, et Metal en masque
  l'essentiel : du code correct sur Metal peut être faux sur D3D12 ou Vulkan. Une API
  conçue sur Mac seul risque le même piège.
- Le backend Metal de l'app de référence n'a qu'une file : pas de calcul asynchrone.
- Certaines lectures GPU vident tout le pipeline ; l'acquisition de l'image à présenter
  peut attendre sous verrou.
- Commandes polymorphes et allocations par soumission.

**Render graph**
- Le graphe de l'app de référence est jeté et reconstruit à chaque frame, même scène immobile.
- Il ne réordonne pas les passes : il élimine, regroupe et fractionne les barrières dans
  l'ordre d'ajout.
- Sur Metal, aucun allocateur transitoire avec recouvrement mémoire, et aucun calcul
  asynchrone : la lecture le confirme.
- L'auteur d'une passe déclare encore beaucoup à la main. La détection d'un accès non
  déclaré est éteinte dès que l'exécution parallèle est active, donc par défaut.
- Chaque système réimplémente à la main son cache « rien n'a changé ».

**Shaders et pipelines**
- L'explosion vient du produit des familles de shaders par les axes de permutation.
- Quand un pipeline n'est pas prêt au moment du draw, la soumission attend : c'est la
  source principale des saccades.
- Le précache est de meilleur effort et peut rester sans effet.

**Présentation**
- Au moins trois frames de retard par défaut quand le GPU limite.
- L'entrée est lue une fois par frame, sans ré-échantillonnage ; la mise à jour tardive
  n'existe que pour la réalité virtuelle.
- La mesure de latence de l'app de référence repose sur une technologie absente du Mac.
- Sur macOS, le clavier et la souris ordinaire sont vus une à deux frames plus tard ; la
  cadence de l'écran est supposée à 60 Hz ; une frame perdue faute d'image disponible
  n'est pas comptée.
- Bien fait chez l'app de référence, donc barre à dépasser : le limiteur attend avant le pompage des entrées.

## Déroulé

1. Relire les quatre specs ; lever les `[à vérifier]` qui pèsent sur un choix.
2. Vérifier dans la documentation Apple à jour chaque point marqué `[à vérifier en P2]`
   dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` et `08-machine-de-reference.md`.
3. Rédiger les quatre designs. `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` conçoit l'API pour les trois backends et les
   implémente tous les trois (DEC-148), plus l'interface que remplira un backend de
   console ; il prévoit plusieurs GPU et la mémoire séparée d'une carte graphique.
4. Relecture de conformité, puis **STOP-design** pour chacun.
5. Après validation : implémenter par lots, mesurer, rédiger
   `docs/specs/000-suivi/RAPPORT-P2.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] C-3 est tenu par un test bloquant ; C-5, C-6 et C-7 sont mesurés et publiés.
- [ ] Les zones GPU apparaissent dans Tracy.
- [ ] Les fiches des deux bancs de comparaison sont écrites ; les chiffres de l'app de référence sont
      relevés ; son rendu hors temps réel est essayé sur la machine de référence.
- [ ] L'exemple se pilote par commandes, avec et sans fenêtre.
- [ ] Le rapport liste ce qui n'a pas pu être mesuré sur la machine de référence.
